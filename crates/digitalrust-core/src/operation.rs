//! Operation input, output and the ways a request ends (Aphrodites 1.12, 1.14).
//!
//! Input, output and ending are plain values, so any interface or a remote worker can carry them (spec §2).

use crate::concept::Value;
use crate::graph::Graph;
use crate::id::Id;
use crate::validation::Refusal;
use std::collections::BTreeMap;

/// The type of one input field. An identifier travels as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    Text,
    Integer,
    Id,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
    pub required: bool,
}

impl Field {
    pub fn required(name: impl Into<String>, ty: FieldType) -> Self {
        Self {
            name: name.into(),
            ty,
            required: true,
        }
    }

    pub fn optional(name: impl Into<String>, ty: FieldType) -> Self {
        Self {
            required: false,
            ..Self::required(name, ty)
        }
    }
}

/// What a successful operation gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputType {
    Nothing,
    Id,
    /// One entity of this type, or "not found".
    Entity(&'static str),
    /// Every entity of this type that matches, possibly none.
    Entities(&'static str),
}

/// An operation: a name unique in its component, typed input and output (1.12).
/// Its one method is registered with it, under the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operation {
    pub name: String,
    pub input: Vec<Field>,
    pub output: OutputType,
}

pub type Input = BTreeMap<String, Value>;

impl Operation {
    /// Checks input against the declared types before the method runs (1.13).
    pub fn check(&self, input: &Input) -> Result<(), Refused> {
        let invalid = |check, field: &str, message: String| {
            Err(Refused::InvalidInput(Invalid::new(
                check,
                Some(field),
                message,
            )))
        };
        for name in input.keys() {
            if !self.input.iter().any(|f| &f.name == name) {
                let message = format!("`{}` has no input `{name}`", self.name);
                return invalid("unknown_input", name, message);
            }
        }
        for field in &self.input {
            let name = &field.name;
            match (input.get(name), field.ty) {
                (None, _) if field.required => {
                    return invalid("required", name, format!("`{name}` is required"));
                }
                (None, _)
                | (Some(Value::Text(_)), FieldType::Text | FieldType::Id)
                | (Some(Value::Int(_)), FieldType::Integer) => {}
                (Some(_), ty) => {
                    return invalid("wrong_type", name, format!("`{name}` must be {ty:?}"));
                }
            }
        }
        Ok(())
    }
}

/// Reads an identifier field from checked input.
pub fn id(input: &Input, name: &str) -> Option<Id> {
    match input.get(name) {
        Some(Value::Text(t)) => Some(Id::from_text(t.clone())),
        _ => None,
    }
}

/// An entity as an operation gives it: its values, the values its value references show, and
/// the entities each navigable role leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub id: Id,
    pub entity_type: &'static str,
    pub values: BTreeMap<String, Value>,
    pub related: BTreeMap<String, Vec<Id>>,
}

impl View {
    /// `None` when no entity has this identifier.
    pub fn of(graph: &Graph, id: &Id) -> Option<Self> {
        let entity = graph.read(id)?;
        let model = graph.model();
        let ty = entity.entity_type();
        let mut values: BTreeMap<String, Value> = model
            .values(ty)
            .filter_map(|d| Some((d.name.to_owned(), entity.get(d.name)?.clone())))
            .collect();
        for reference in model.value_references(ty) {
            if let Ok(Some(v)) = graph.value(id, reference.name) {
                values.insert(reference.name.to_owned(), v);
            }
        }
        let related = model
            .sides(ty)
            .filter(|s| s.far.navigable)
            .filter_map(|s| Some((s.far.role.to_owned(), graph.related(id, s.far.role).ok()?)))
            .collect();
        Some(Self {
            id: id.clone(),
            entity_type: ty,
            values,
            related,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Nothing,
    Id(Id),
    /// `None` is the outcome "not found", a result and not a failure (1.14).
    Entity(Option<View>),
    /// An empty list is a result too; a failing store is a failure, never an empty list (1.10).
    Entities(Vec<View>),
}

/// Input refused as invalid: which check refused it, the value or role it concerns, and a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    /// A stable code, such as `restriction` or `required` (Dionysus 2.7).
    pub check: &'static str,
    pub field: Option<String>,
    pub message: String,
}

impl Invalid {
    pub fn new(check: &'static str, field: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            check,
            field: field.map(str::to_owned),
            message: message.into(),
        }
    }
}

impl From<Refusal> for Invalid {
    fn from(refusal: Refusal) -> Self {
        Self::new(refusal.check(), refusal.field(), refusal.to_string())
    }
}

/// The three refusals of 1.14. A refusal changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    InvalidInput(Invalid),
    NotAllowed,
    UnknownOperation(String),
}

/// Exactly one of these ends every request (1.14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Result(Output),
    Refused(Refused),
    /// Undoes the request and carries no stored data and no technical detail.
    Failure,
    /// A failure that may pass when tried again, named by a stable outcome such as `contention` or
    /// `holder_unavailable` (Policy Inquiry reference §2). Like [`Ending::Failure`] it undoes the request.
    Unavailable(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_must_fit_the_declared_fields() {
        let op = Operation {
            name: "create_date".into(),
            input: vec![
                Field::optional("year", FieldType::Integer),
                Field::required("id", FieldType::Id),
            ],
            output: OutputType::Id,
        };
        let input = |pairs: &[(&str, Value)]| -> Input {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect()
        };
        assert_eq!(op.check(&input(&[("id", Value::text("x"))])), Ok(()));
        for bad in [
            input(&[]),
            input(&[("id", Value::Int(1))]),
            input(&[("id", Value::text("x")), ("year", Value::text("1927"))]),
            input(&[("id", Value::text("x")), ("other", Value::Int(1))]),
        ] {
            assert!(matches!(op.check(&bad), Err(Refused::InvalidInput(_))));
        }
    }
}
