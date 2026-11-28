//! Calling one public server operation and the typed ways it ends (Aphrodites 1.14; Dionysus 1.4).
//! No wire format: the HTTP and mesh adapters map their answers onto these types.

use digitalrust_core::concept::Fields;
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;
use std::collections::BTreeMap;
use std::future::Future;

/// One public operation: a server controller and its method.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationRef {
    pub controller: &'static str,
    pub method: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub operation: OperationRef,
    pub entity: Option<Id>,
    pub input: Fields,
}

/// An entity as the server's answer has it, value references included, with the entities each
/// navigable role leads to.
// shortcut: related entities by identifier only, no labels; add labels when an object page lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: Id,
    pub entity_type: String,
    pub values: Fields,
    pub related: BTreeMap<String, Vec<Id>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    One(Record),
    Many(Vec<Record>),
    /// An identifier, such as the one a create gives.
    Id(Id),
    /// Completed with nothing to show, such as a delete.
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    InvalidInput(Invalid),
    NotAllowed,
    UnknownOperation,
}

/// An invalid input as the server names it, so a form shows it next to the widget (Dionysus 2.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    /// Stable code of the check, such as `restriction` or `required`.
    pub check: String,
    /// The value or role it concerns, where it has one.
    pub field: Option<String>,
    pub message: String,
}

/// Exactly one per request. `Found` and `NotFound` are both results; a failure carries no detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Found(Answer),
    NotFound,
    Refused(Refused),
    Failed,
}

/// No answer arrived: the server may or may not have done the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreachable;

/// Calls one public operation. Executor-agnostic: the application polls the future on its own runtime.
pub trait Transport {
    fn call(&self, call: Call) -> impl Future<Output = Result<Outcome, Unreachable>> + Send;
}

/// The value or role an early, local refusal concerns, so a form shows it next to that widget (Dionysus 2.7).
pub fn refused_field(refusal: &Refusal) -> Option<&str> {
    match refusal {
        Refusal::UnknownValue { value, .. }
        | Refusal::WrongType { value, .. }
        | Refusal::Restriction { value, .. }
        | Refusal::ReadOnly { value }
        | Refusal::ValueReference { value } => Some(value),
        Refusal::UnknownRole { role, .. }
        | Refusal::NotNavigable { role }
        | Refusal::WrongRelatedType { role, .. }
        | Refusal::Multiplicity { role, .. }
        | Refusal::Composition { role }
        | Refusal::NotCreatable { role } => Some(role),
        Refusal::UnknownType(_)
        | Refusal::AbstractType(_)
        | Refusal::NoSuchEntity(_)
        | Refusal::DefaultCycle(_)
        | Refusal::OutOfScope { .. }
        | Refusal::RuleCycle(_) => None,
    }
}
