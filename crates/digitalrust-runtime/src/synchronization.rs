//! Synchronization engine: runs declarative rules over action completions, so concepts
//! coordinate without calling each other (concept design, arXiv 2508.14511;
//! see docs/Concepts_and_Synchronization.md).

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use digitalrust_core::concept::{self, ActionError, ConceptBinding, Failure, Fields, Value};
use digitalrust_core::sync_rule::{
    Call, FieldRef, Operand, Outcome, RuleError, Subject, SyncRule, SyncRules,
};

/// Stops runaway chains: rules that trigger each other forever, or one flow that fans out too far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most rule hops from the root action of a flow.
    pub max_depth: u32,
    /// Most rule-invoked actions in one flow.
    pub max_steps: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_depth: 8,
            max_steps: 256,
        }
    }
}

/// Remembers which completions were already handled, so a repeat changes nothing.
///
/// A durable adapter must commit `first_time` in the same unit of work as the concept
/// state the completion changed (see the transaction boundary in the docs).
pub trait Ledger {
    /// Records `id`; false when it was recorded before.
    fn first_time(&mut self, id: &str) -> bool;
}

impl Ledger for BTreeSet<String> {
    fn first_time(&mut self, id: &str) -> bool {
        self.insert(id.to_owned())
    }
}

/// One action that ran, and how it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// Unique and stable: the caller's id for a root action, `<cause>><rule>` for a rule's.
    pub id: String,
    /// Correlates every completion of one flow.
    pub flow: String,
    /// The completion whose rule invoked this action.
    pub cause: Option<String>,
    /// The rule that invoked this action.
    pub rule: Option<String>,
    pub concept: String,
    pub action: String,
    pub input: Fields,
    pub outcome: Result<Fields, ActionError>,
    /// Rule hops from the root action.
    pub depth: u32,
    pub attempts: u32,
}

/// What happened during one flow, in order. This is the engine's observability record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Completed(Completion),
    /// A completion id already in the ledger: nothing ran.
    Duplicate {
        id: String,
    },
    /// A retryable failure; the action runs again.
    Retried {
        id: String,
        attempt: u32,
        code: String,
    },
    /// A rule matched but could not run: a condition or a binding failed. Other rules continue.
    Skipped {
        rule: String,
        cause: String,
        reason: String,
    },
    /// A rule matched but a limit stopped it.
    LimitReached {
        rule: String,
        cause: String,
        limit: &'static str,
    },
}

/// The events of one call to [`Engine::invoke`] or [`Engine::deliver`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub events: Vec<Event>,
}

impl Report {
    pub fn completions(&self) -> impl Iterator<Item = &Completion> {
        self.events.iter().filter_map(|e| match e {
            Event::Completed(c) => Some(c),
            _ => None,
        })
    }
}

/// A rule file that does not fit the registered concepts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    Syntax(RuleError),
    Unbound { rule: String, message: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => e.fmt(f),
            Self::Unbound { rule, message } => write!(f, "rule {rule}: {message}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Whether a registered concept accepts actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Running,
    Stopped,
}

trait Slot {
    fn invoke(&mut self, action: &str, input: &Fields) -> Result<Fields, ActionError>;
    fn query(&self, name: &str, args: &Fields) -> Result<Value, String>;
    fn actions(&self) -> &'static [&'static str];
    fn queries(&self) -> &'static [&'static str];
    fn as_any(&self) -> &dyn Any;
}

struct Bound<C>(C);

impl<C: ConceptBinding> Slot for Bound<C> {
    fn invoke(&mut self, action: &str, input: &Fields) -> Result<Fields, ActionError> {
        let typed =
            C::decode(action, input).map_err(|_| ActionError::new("invalid_input", false))?;
        match concept::perform(&mut self.0, &typed) {
            Ok(output) => Ok(C::encode(&output)),
            Err(Failure::Error(e)) => Err(C::error(&e)),
            Err(Failure::Postcondition) => Err(ActionError::new("postcondition_failed", false)),
        }
    }
    fn query(&self, name: &str, args: &Fields) -> Result<Value, String> {
        self.0.query(name, args)
    }
    fn actions(&self) -> &'static [&'static str] {
        C::ACTIONS
    }
    fn queries(&self) -> &'static [&'static str] {
        C::QUERIES
    }
    fn as_any(&self) -> &dyn Any {
        &self.0
    }
}

struct Entry {
    slot: Box<dyn Slot>,
    lifecycle: Lifecycle,
}

/// Owns the registered concepts and the loaded rules, and runs flows one at a time.
pub struct Engine<L: Ledger = BTreeSet<String>> {
    concepts: BTreeMap<String, Entry>,
    rules: Vec<SyncRule>,
    limits: Limits,
    ledger: L,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Limits::default(), BTreeSet::new())
    }
}

impl<L: Ledger> Engine<L> {
    pub fn new(limits: Limits, ledger: L) -> Self {
        Self {
            concepts: BTreeMap::new(),
            rules: Vec::new(),
            limits,
            ledger,
        }
    }

    /// Registers a running concept. A second concept with the same name replaces the first.
    pub fn register<C: ConceptBinding>(&mut self, concept: C) {
        let entry = Entry {
            slot: Box::new(Bound(concept)),
            lifecycle: Lifecycle::Running,
        };
        self.concepts.insert(C::NAME.to_owned(), entry);
    }

    /// Sets a concept's lifecycle; false when no concept has that name.
    pub fn set_lifecycle(&mut self, name: &str, lifecycle: Lifecycle) -> bool {
        self.concepts
            .get_mut(name)
            .map(|e| e.lifecycle = lifecycle)
            .is_some()
    }

    /// Reads a concept's state, for its owner and for tests. Rules never do this.
    pub fn concept<C: ConceptBinding>(&self) -> Option<&C> {
        self.concepts.get(C::NAME)?.slot.as_any().downcast_ref()
    }

    /// Replaces the rules with a parsed and checked rule file. On any error the old rules stay.
    pub fn load_rules(&mut self, text: &str) -> Result<(), LoadError> {
        let mut rules = SyncRules::parse(text).map_err(LoadError::Syntax)?.rules;
        for rule in &rules {
            self.check(rule).map_err(|message| LoadError::Unbound {
                rule: rule.id.clone(),
                message,
            })?;
        }
        // Deterministic order, independent of how rule files were merged.
        rules.sort_by(|a, b| a.id.cmp(&b.id));
        self.rules = rules;
        Ok(())
    }

    fn check(&self, rule: &SyncRule) -> Result<(), String> {
        let slot = |name: &str| {
            self.concepts
                .get(name)
                .map(|e| &e.slot)
                .ok_or_else(|| format!("unknown concept {name}"))
        };
        let action = |concept: &str, action: &str| {
            if slot(concept)?.actions().contains(&action) {
                Ok(())
            } else {
                Err(format!("unknown action {concept}.{action}"))
            }
        };
        action(&rule.when_concept, &rule.when_action)?;
        action(&rule.then.concept, &rule.then.name)?;
        for c in &rule.conditions {
            if let Subject::Query(q) = &c.subject {
                if !slot(&q.concept)?.queries().contains(&q.name.as_str()) {
                    return Err(format!("unknown query {}.{}", q.concept, q.name));
                }
            }
        }
        Ok(())
    }

    /// Runs a root action of a new flow, then every rule it triggers.
    /// `id` must be unique per request; a repeated `id` runs nothing.
    #[cfg_attr(
        feature = "telemetry",
        tracing::instrument(
            name = "digitalrust.synchronize.invoke",
            target = "digitalrust.telemetry",
            skip_all
        )
    )]
    pub fn invoke(
        &mut self,
        id: &str,
        flow: &str,
        concept: &str,
        action: &str,
        input: Fields,
    ) -> Report {
        let mut report = Report::default();
        if !self.ledger.first_time(id) {
            report.events.push(Event::Duplicate { id: id.to_owned() });
            return report;
        }
        let (outcome, attempts) = self.run(id, concept, action, &input, 0, &mut report);
        let root = Completion {
            id: id.to_owned(),
            flow: flow.to_owned(),
            cause: None,
            rule: None,
            concept: concept.to_owned(),
            action: action.to_owned(),
            input,
            outcome,
            depth: 0,
            attempts,
        };
        self.propagate(root, report)
    }

    /// Runs the rules triggered by a completion observed elsewhere, such as an event
    /// relayed from another machine. A repeated completion id runs nothing.
    #[cfg_attr(
        feature = "telemetry",
        tracing::instrument(
            name = "digitalrust.synchronize.deliver",
            target = "digitalrust.telemetry",
            skip_all
        )
    )]
    pub fn deliver(&mut self, completion: Completion) -> Report {
        let mut report = Report::default();
        if !self.ledger.first_time(&completion.id) {
            report.events.push(Event::Duplicate { id: completion.id });
            return report;
        }
        self.propagate(completion, report)
    }

    fn propagate(&mut self, root: Completion, mut report: Report) -> Report {
        let mut queue = VecDeque::from([root]);
        let mut steps = 0u32;
        while let Some(done) = queue.pop_front() {
            report.events.push(Event::Completed(done.clone()));
            for i in 0..self.rules.len() {
                let rule = &self.rules[i];
                if !matches(rule, &done) {
                    continue;
                }
                let skip = |reason: String| Event::Skipped {
                    rule: rule.id.clone(),
                    cause: done.id.clone(),
                    reason,
                };
                let limit = |limit| Event::LimitReached {
                    rule: rule.id.clone(),
                    cause: done.id.clone(),
                    limit,
                };
                // Conditions first, so a limit is only reported for a rule that would have run.
                match self.conditions_hold(rule, &done) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(reason) => {
                        report.events.push(skip(reason));
                        continue;
                    }
                }
                if done.depth >= self.limits.max_depth {
                    report.events.push(limit("max_depth"));
                    continue;
                }
                if steps >= self.limits.max_steps {
                    report.events.push(limit("max_steps"));
                    continue;
                }
                let input = match bind(&rule.then.args, &done) {
                    Ok(input) => input,
                    Err(reason) => {
                        report.events.push(skip(reason));
                        continue;
                    }
                };
                let id = format!("{}>{}", done.id, rule.id);
                if !self.ledger.first_time(&id) {
                    report.events.push(Event::Duplicate { id });
                    continue;
                }
                steps += 1;
                let (then, retries, rule_id) = (rule.then.clone(), rule.retries, rule.id.clone());
                let (outcome, attempts) =
                    self.run(&id, &then.concept, &then.name, &input, retries, &mut report);
                queue.push_back(Completion {
                    id,
                    flow: done.flow.clone(),
                    cause: Some(done.id.clone()),
                    rule: Some(rule_id),
                    concept: then.concept,
                    action: then.name,
                    input,
                    outcome,
                    depth: done.depth + 1,
                    attempts,
                });
            }
        }
        report
    }

    /// Runs one action, retrying a retryable failure up to `retries` more times.
    // shortcut: retries run back to back with no delay; add backoff when the dispatcher is async.
    fn run(
        &mut self,
        id: &str,
        concept: &str,
        action: &str,
        input: &Fields,
        retries: u32,
        report: &mut Report,
    ) -> (Result<Fields, ActionError>, u32) {
        let mut attempt = 1;
        loop {
            let outcome = match self.concepts.get_mut(concept) {
                None => Err(ActionError::new("unknown_concept", false)),
                Some(e) if e.lifecycle == Lifecycle::Stopped => {
                    Err(ActionError::new("concept_stopped", false))
                }
                Some(e) => e.slot.invoke(action, input),
            };
            match outcome {
                Err(e) if e.retryable && attempt <= retries => {
                    report.events.push(Event::Retried {
                        id: id.to_owned(),
                        attempt,
                        code: e.code,
                    });
                    attempt += 1;
                }
                outcome => return (outcome, attempt),
            }
        }
    }

    fn conditions_hold(&self, rule: &SyncRule, done: &Completion) -> Result<bool, String> {
        for c in &rule.conditions {
            let actual = match &c.subject {
                Subject::Field(f) => field(f, done)?,
                Subject::Query(q) => self.query(q, done)?,
            };
            if actual != c.expected {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn query(&self, q: &Call, done: &Completion) -> Result<Value, String> {
        let entry = self
            .concepts
            .get(&q.concept)
            .ok_or_else(|| format!("unknown concept {}", q.concept))?;
        if entry.lifecycle == Lifecycle::Stopped {
            return Err(format!("concept {} is stopped", q.concept));
        }
        entry.slot.query(&q.name, &bind(&q.args, done)?)
    }
}

fn matches(rule: &SyncRule, done: &Completion) -> bool {
    rule.when_concept == done.concept
        && rule.when_action == done.action
        && match (&rule.outcome, &done.outcome) {
            (Outcome::Ok, Ok(_)) => true,
            (Outcome::Err(None), Err(_)) => true,
            (Outcome::Err(Some(code)), Err(e)) => *code == e.code,
            _ => false,
        }
}

fn field(f: &FieldRef, done: &Completion) -> Result<Value, String> {
    let (fields, name, side) = match f {
        FieldRef::Input(n) => (Some(&done.input), n, "input"),
        FieldRef::Output(n) => (done.outcome.as_ref().ok(), n, "output"),
    };
    fields
        .and_then(|fs| fs.get(name))
        .cloned()
        .ok_or_else(|| format!("{side}.{name} is missing"))
}

fn bind(args: &[(String, Operand)], done: &Completion) -> Result<Fields, String> {
    args.iter()
        .map(|(name, op)| {
            let value = match op {
                Operand::Field(f) => field(f, done)?,
                Operand::Literal(v) => v.clone(),
            };
            Ok((name.clone(), value))
        })
        .collect()
}
