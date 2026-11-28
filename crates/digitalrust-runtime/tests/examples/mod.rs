//! Example concepts for the synchronization tests. Each stands alone: it knows nothing of the others.
//! Hand-written here; a generator would emit the `ConceptBinding` impls (docs/Concepts_and_Synchronization.md).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use digitalrust_core::concept::{
    ActionError, Concept, ConceptBinding, Fields, Value, int_field, text_field,
};

fn fields<const N: usize>(pairs: [(&str, Value); N]) -> Fields {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

// ---- Workflow 1: model validation, then report generation ----

/// Validates models; remembers each model's last result.
#[derive(Clone, Debug, Default)]
pub struct Validation {
    pub results: BTreeMap<String, bool>,
}

pub struct Validate {
    pub model: String,
    pub errors: i64,
}

#[derive(Debug, PartialEq)]
pub struct Verdict {
    pub model: String,
    pub valid: bool,
}

#[derive(Debug, PartialEq)]
pub enum ValidationError {
    EmptyModel,
}

impl Concept for Validation {
    type Action = Validate;
    type Output = Verdict;
    type Error = ValidationError;

    fn precondition(&self, a: &Validate) -> Result<(), ValidationError> {
        if a.model.is_empty() {
            Err(ValidationError::EmptyModel)
        } else {
            Ok(())
        }
    }

    fn execute(&mut self, a: &Validate) -> Result<Verdict, ValidationError> {
        let valid = a.errors == 0;
        self.results.insert(a.model.clone(), valid);
        Ok(Verdict {
            model: a.model.clone(),
            valid,
        })
    }

    fn postcondition(&self, _: &Self, a: &Validate, out: &Verdict) -> bool {
        self.results.get(&a.model) == Some(&out.valid)
    }
}

impl ConceptBinding for Validation {
    const NAME: &'static str = "validation";
    const TRACE: &'static str = "model:concept-validation";
    const ACTIONS: &'static [&'static str] = &["validate"];

    fn decode(action: &str, input: &Fields) -> Result<Validate, String> {
        match action {
            "validate" => Ok(Validate {
                model: text_field(input, "model")?.to_owned(),
                errors: int_field(input, "errors")?,
            }),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn encode(out: &Verdict) -> Fields {
        let status = if out.valid { "valid" } else { "invalid" };
        fields([
            ("model", Value::text(&out.model)),
            ("status", Value::text(status)),
        ])
    }

    fn error(e: &ValidationError) -> ActionError {
        match e {
            ValidationError::EmptyModel => ActionError::new("empty_model", false),
        }
    }
}

/// Generates reports. `busy` counts injected transient store failures; it is shared
/// with the test because it stands for an outside resource, not concept state.
#[derive(Clone, Debug, Default)]
pub struct Reports {
    pub reports: Vec<String>,
    pub busy: Rc<Cell<u32>>,
}

pub struct Generate {
    pub model: String,
}

#[derive(Debug, PartialEq)]
pub enum ReportError {
    StoreBusy,
}

impl Concept for Reports {
    type Action = Generate;
    type Output = String;
    type Error = ReportError;

    fn execute(&mut self, a: &Generate) -> Result<String, ReportError> {
        self.reports.push(a.model.clone());
        if self.busy.get() > 0 {
            self.busy.set(self.busy.get() - 1);
            return Err(ReportError::StoreBusy);
        }
        Ok(format!("report-{}", self.reports.len()))
    }

    fn postcondition(&self, before: &Self, _: &Generate, _: &String) -> bool {
        self.reports.len() == before.reports.len() + 1
    }
}

impl ConceptBinding for Reports {
    const NAME: &'static str = "reports";
    const TRACE: &'static str = "model:concept-reports";
    const ACTIONS: &'static [&'static str] = &["generate"];

    fn decode(action: &str, input: &Fields) -> Result<Generate, String> {
        match action {
            "generate" => Ok(Generate {
                model: text_field(input, "model")?.to_owned(),
            }),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn encode(out: &String) -> Fields {
        fields([("report", Value::text(out))])
    }

    fn error(e: &ReportError) -> ActionError {
        match e {
            ReportError::StoreBusy => ActionError::new("store_busy", true),
        }
    }
}

// ---- Workflow 2: checklist task completed, then team notification ----

/// Tasks, each assigned to a team, open or done.
#[derive(Clone, Debug, Default)]
pub struct Checklist {
    pub tasks: BTreeMap<String, (String, bool)>,
}

pub enum ChecklistAction {
    Add { task: String, team: String },
    Complete { task: String },
    Reopen { task: String },
}

#[derive(Debug, PartialEq)]
pub enum ChecklistError {
    Exists,
    Unknown,
    AlreadyDone,
    NotDone,
}

impl ChecklistAction {
    fn task(&self) -> &str {
        match self {
            Self::Add { task, .. } | Self::Complete { task } | Self::Reopen { task } => task,
        }
    }
}

impl Concept for Checklist {
    type Action = ChecklistAction;
    type Output = (String, String);
    type Error = ChecklistError;

    fn precondition(&self, a: &ChecklistAction) -> Result<(), ChecklistError> {
        let state = self.tasks.get(a.task()).map(|(_, done)| *done);
        match (a, state) {
            (ChecklistAction::Add { .. }, Some(_)) => Err(ChecklistError::Exists),
            (ChecklistAction::Add { .. }, None) => Ok(()),
            (_, None) => Err(ChecklistError::Unknown),
            (ChecklistAction::Complete { .. }, Some(true)) => Err(ChecklistError::AlreadyDone),
            (ChecklistAction::Reopen { .. }, Some(false)) => Err(ChecklistError::NotDone),
            _ => Ok(()),
        }
    }

    fn execute(&mut self, a: &ChecklistAction) -> Result<(String, String), ChecklistError> {
        let done = match a {
            ChecklistAction::Add { task, team } => {
                self.tasks.insert(task.clone(), (team.clone(), false));
                false
            }
            ChecklistAction::Complete { .. } => true,
            ChecklistAction::Reopen { .. } => false,
        };
        let entry = self
            .tasks
            .get_mut(a.task())
            .ok_or(ChecklistError::Unknown)?;
        entry.1 = done;
        Ok((a.task().to_owned(), entry.0.clone()))
    }

    fn postcondition(&self, _: &Self, a: &ChecklistAction, _: &(String, String)) -> bool {
        let done = self.tasks.get(a.task()).map(|(_, d)| *d);
        done == Some(matches!(a, ChecklistAction::Complete { .. }))
    }
}

impl ConceptBinding for Checklist {
    const NAME: &'static str = "checklist";
    const TRACE: &'static str = "model:concept-checklist";
    const ACTIONS: &'static [&'static str] = &["add", "complete", "reopen"];

    fn decode(action: &str, input: &Fields) -> Result<ChecklistAction, String> {
        let task = text_field(input, "task")?.to_owned();
        match action {
            "add" => Ok(ChecklistAction::Add {
                task,
                team: text_field(input, "team")?.to_owned(),
            }),
            "complete" => Ok(ChecklistAction::Complete { task }),
            "reopen" => Ok(ChecklistAction::Reopen { task }),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn encode((task, team): &(String, String)) -> Fields {
        fields([("task", Value::text(task)), ("team", Value::text(team))])
    }

    fn error(e: &ChecklistError) -> ActionError {
        let code = match e {
            ChecklistError::Exists => "task_exists",
            ChecklistError::Unknown => "unknown_task",
            ChecklistError::AlreadyDone => "already_done",
            ChecklistError::NotDone => "not_done",
        };
        ActionError::new(code, false)
    }
}

/// Team members and the notifications sent to teams.
#[derive(Clone, Debug, Default)]
pub struct Notify {
    pub members: BTreeMap<String, BTreeSet<String>>,
    pub sent: Vec<(String, String)>,
}

pub enum NotifyAction {
    Join { team: String, member: String },
    Send { team: String, task: String },
}

#[derive(Debug, PartialEq)]
pub enum NotifyError {
    NoRecipients,
}

impl Notify {
    fn has_members(&self, team: &str) -> bool {
        self.members.get(team).is_some_and(|m| !m.is_empty())
    }
}

impl Concept for Notify {
    type Action = NotifyAction;
    type Output = usize;
    type Error = NotifyError;

    fn precondition(&self, a: &NotifyAction) -> Result<(), NotifyError> {
        match a {
            NotifyAction::Send { team, .. } if !self.has_members(team) => {
                Err(NotifyError::NoRecipients)
            }
            _ => Ok(()),
        }
    }

    fn execute(&mut self, a: &NotifyAction) -> Result<usize, NotifyError> {
        match a {
            NotifyAction::Join { team, member } => {
                self.members
                    .entry(team.clone())
                    .or_default()
                    .insert(member.clone());
                Ok(self.members[team].len())
            }
            NotifyAction::Send { team, task } => {
                self.sent.push((team.clone(), task.clone()));
                Ok(self.members[team].len())
            }
        }
    }
}

impl ConceptBinding for Notify {
    const NAME: &'static str = "notify";
    const TRACE: &'static str = "model:concept-notify";
    const ACTIONS: &'static [&'static str] = &["join", "send"];
    const QUERIES: &'static [&'static str] = &["has_members"];

    fn decode(action: &str, input: &Fields) -> Result<NotifyAction, String> {
        let team = text_field(input, "team")?.to_owned();
        match action {
            "join" => Ok(NotifyAction::Join {
                team,
                member: text_field(input, "member")?.to_owned(),
            }),
            "send" => {
                text_field(input, "text")?;
                Ok(NotifyAction::Send {
                    team,
                    task: text_field(input, "task")?.to_owned(),
                })
            }
            other => Err(format!("unknown action {other}")),
        }
    }

    fn encode(recipients: &usize) -> Fields {
        fields([(
            "recipients",
            Value::Int(i64::try_from(*recipients).unwrap_or(i64::MAX)),
        )])
    }

    fn error(e: &NotifyError) -> ActionError {
        match e {
            NotifyError::NoRecipients => ActionError::new("no_recipients", false),
        }
    }

    fn query(&self, name: &str, args: &Fields) -> Result<Value, String> {
        match name {
            "has_members" => Ok(Value::Bool(self.has_members(text_field(args, "team")?))),
            other => Err(format!("unknown query {other}")),
        }
    }
}

// ---- A generic concept for engine edge cases ----

/// Records labels; `ping` echoes `n + 1`; `fail` always fails.
#[derive(Clone, Debug, Default)]
pub struct Echo {
    pub log: Vec<String>,
}

pub enum EchoAction {
    Ping(i64),
    Tag(String),
    Fail,
}

impl Concept for Echo {
    type Action = EchoAction;
    type Output = Fields;
    type Error = ();

    fn execute(&mut self, a: &EchoAction) -> Result<Fields, ()> {
        match a {
            EchoAction::Ping(n) => {
                self.log.push(format!("ping {n}"));
                Ok(fields([("n", Value::Int(n + 1))]))
            }
            EchoAction::Tag(label) => {
                self.log.push(label.clone());
                Ok(Fields::new())
            }
            EchoAction::Fail => Err(()),
        }
    }
}

impl ConceptBinding for Echo {
    const NAME: &'static str = "echo";
    const ACTIONS: &'static [&'static str] = &["ping", "tag", "fail"];

    fn decode(action: &str, input: &Fields) -> Result<EchoAction, String> {
        match action {
            "ping" => Ok(EchoAction::Ping(int_field(input, "n")?)),
            "tag" => Ok(EchoAction::Tag(text_field(input, "label")?.to_owned())),
            "fail" => Ok(EchoAction::Fail),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn encode(out: &Fields) -> Fields {
        out.clone()
    }

    fn error(_: &()) -> ActionError {
        ActionError::new("broken", false)
    }
}

pub fn input<const N: usize>(pairs: [(&str, Value); N]) -> Fields {
    fields(pairs)
}
