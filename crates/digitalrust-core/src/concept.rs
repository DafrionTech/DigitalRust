//! Concepts: independent units of owned state with typed actions (concept design, arXiv 2508.14511;
//! see docs/Concepts_and_Synchronization.md). A concept never calls another concept or reads its state.

use std::collections::BTreeMap;
use std::fmt;

/// A plain value carried between a concept and the synchronization engine.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Value {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }
}

/// Renders the literal form used in rule files: `true`, `42`, `"text"`.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(b) => write!(f, "{b}"),
            Self::Int(i) => write!(f, "{i}"),
            Self::Text(t) => {
                f.write_str("\"")?;
                for c in t.chars() {
                    match c {
                        '"' => f.write_str("\\\"")?,
                        '\\' => f.write_str("\\\\")?,
                        '\n' => f.write_str("\\n")?,
                        c => write!(f, "{c}")?,
                    }
                }
                f.write_str("\"")
            }
        }
    }
}

/// Named values: an action's input or output as the engine sees it.
pub type Fields = BTreeMap<String, Value>;

/// How an action ended without completing, as the engine sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionError {
    /// Stable code a rule can match, for example `no_recipients`.
    pub code: String,
    /// True when the same action may succeed if tried again (busy, contention).
    pub retryable: bool,
}

impl ActionError {
    pub fn new(code: impl Into<String>, retryable: bool) -> Self {
        Self {
            code: code.into(),
            retryable,
        }
    }
}

/// A concept: private state, typed actions, testable pre- and postconditions.
///
/// One action is one transaction: [`perform`] restores the state from before the action
/// when the precondition, the action or the postcondition fails.
pub trait Concept: Clone {
    type Action;
    type Output;
    type Error;

    /// Refuses an action before it runs. The state is not touched.
    fn precondition(&self, _action: &Self::Action) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Runs the action on this concept's own state only.
    fn execute(&mut self, action: &Self::Action) -> Result<Self::Output, Self::Error>;

    /// Checks the state after a successful action against the state before it.
    fn postcondition(
        &self,
        _before: &Self,
        _action: &Self::Action,
        _output: &Self::Output,
    ) -> bool {
        true
    }
}

/// Why [`perform`] did not complete an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure<E> {
    /// The precondition or the action refused it.
    Error(E),
    /// The action returned but broke its postcondition; the state was restored.
    Postcondition,
}

/// Runs one action as one transaction: all of its state change, or none.
pub fn perform<C: Concept>(
    concept: &mut C,
    action: &C::Action,
) -> Result<C::Output, Failure<C::Error>> {
    concept.precondition(action).map_err(Failure::Error)?;
    let before = concept.clone();
    match concept.execute(action) {
        Ok(output) if concept.postcondition(&before, action, &output) => Ok(output),
        Ok(_) => {
            *concept = before;
            Err(Failure::Postcondition)
        }
        Err(error) => {
            *concept = before;
            Err(Failure::Error(error))
        }
    }
}

/// The generated glue between a typed concept and the synchronization engine:
/// names, the field mapping of its actions and its read-only queries.
pub trait ConceptBinding: Concept + 'static {
    /// Name used in rule files, for example `checklist`.
    const NAME: &'static str;
    /// Traceability identifier of the model element this concept was generated from.
    const TRACE: &'static str = "";
    /// Actions a rule may name.
    const ACTIONS: &'static [&'static str];
    /// Queries a rule's `where` may name.
    const QUERIES: &'static [&'static str] = &[];

    /// Builds a typed action from its name and input fields; `Err` names what is wrong.
    fn decode(action: &str, input: &Fields) -> Result<Self::Action, String>;
    /// The output fields a rule can read.
    fn encode(output: &Self::Output) -> Fields;
    /// The code a rule can match, and whether a retry may help.
    fn error(error: &Self::Error) -> ActionError;
    /// Answers a read-only query over this concept's own state.
    fn query(&self, name: &str, _args: &Fields) -> Result<Value, String> {
        Err(format!("unknown query {name}"))
    }
}

/// Reads a text field, naming the field when it is absent or not text.
pub fn text_field<'a>(fields: &'a Fields, name: &str) -> Result<&'a str, String> {
    match fields.get(name) {
        Some(Value::Text(t)) => Ok(t),
        Some(_) => Err(format!("field {name} is not text")),
        None => Err(format!("field {name} is missing")),
    }
}

/// Reads an integer field, naming the field when it is absent or not an integer.
pub fn int_field(fields: &Fields, name: &str) -> Result<i64, String> {
    match fields.get(name) {
        Some(Value::Int(i)) => Ok(*i),
        Some(_) => Err(format!("field {name} is not an integer")),
        None => Err(format!("field {name} is missing")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Counter {
        value: i64,
        cap: i64,
    }

    enum Step {
        Add(i64),
        /// Changes the state, then fails: must be rolled back.
        AddThenFail(i64),
        /// Breaks the postcondition: must be rolled back.
        Corrupt,
    }

    impl Concept for Counter {
        type Action = Step;
        type Output = i64;
        type Error = &'static str;

        fn precondition(&self, action: &Step) -> Result<(), &'static str> {
            match action {
                Step::Add(n) if self.value + n > self.cap => Err("over_cap"),
                _ => Ok(()),
            }
        }

        fn execute(&mut self, action: &Step) -> Result<i64, &'static str> {
            match action {
                Step::Add(n) => self.value += n,
                Step::AddThenFail(n) => {
                    self.value += n;
                    return Err("failed");
                }
                Step::Corrupt => self.value = -100,
            }
            Ok(self.value)
        }

        fn postcondition(&self, before: &Self, _: &Step, output: &i64) -> bool {
            self.value >= before.value && *output == self.value
        }
    }

    #[test]
    fn an_action_commits_its_change() {
        let mut c = Counter { value: 0, cap: 10 };
        assert_eq!(perform(&mut c, &Step::Add(3)), Ok(3));
        assert_eq!(c.value, 3);
    }

    #[test]
    fn a_refused_precondition_leaves_the_state_unchanged() {
        let mut c = Counter { value: 9, cap: 10 };
        assert_eq!(
            perform(&mut c, &Step::Add(5)),
            Err(Failure::Error("over_cap"))
        );
        assert_eq!(c.value, 9);
    }

    #[test]
    fn a_failed_action_is_rolled_back() {
        let mut c = Counter { value: 1, cap: 10 };
        assert_eq!(
            perform(&mut c, &Step::AddThenFail(2)),
            Err(Failure::Error("failed"))
        );
        assert_eq!(c.value, 1);
    }

    #[test]
    fn a_broken_postcondition_is_rolled_back() {
        let mut c = Counter { value: 4, cap: 10 };
        assert_eq!(perform(&mut c, &Step::Corrupt), Err(Failure::Postcondition));
        assert_eq!(c.value, 4);
    }

    #[test]
    fn text_literals_are_escaped() {
        assert_eq!(Value::text("a\"b\\c").to_string(), r#""a\"b\\c""#);
        assert_eq!(Value::Int(-2).to_string(), "-2");
    }
}
