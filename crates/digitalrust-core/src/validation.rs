//! Validation component: in-memory checks of values, relationships and input (Aphrodites 1.2–1.4, 1.13, 1.19).

use crate::concept::Value;
use crate::entity::{Restriction, ValueDescriptor, ValueType};
use crate::id::Id;
use std::fmt;

/// Why a construction or change was refused. Each case names the check and the field.
/// A refused change leaves the entities as they were (1.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownType(String),
    AbstractType(String),
    UnknownValue {
        entity_type: String,
        value: String,
    },
    WrongType {
        value: String,
        expected: ValueType,
    },
    Restriction {
        value: String,
        restriction: Restriction,
    },
    ReadOnly {
        value: String,
    },
    ValueReference {
        value: String,
    },
    UnknownRole {
        entity_type: String,
        role: String,
    },
    NotNavigable {
        role: String,
    },
    WrongRelatedType {
        role: String,
        expected: String,
        found: String,
    },
    /// The entity would have fewer or more related entities on `role` than the model allows.
    Multiplicity {
        entity: Id,
        role: String,
        min: u32,
        max: Option<u32>,
    },
    /// An existing entity cannot be attached as, or detached from, an owned child (1.5).
    Composition {
        role: String,
    },
    /// Related entities can be created through this role only as owned or aggregated children.
    NotCreatable {
        role: String,
    },
    NoSuchEntity(Id),
    /// Building the defaults an entity needs did not end (1.7).
    DefaultCycle(String),
    /// A rule would read or change an entity it does not declare (1.16).
    OutOfScope {
        rule: String,
        entity: String,
    },
    /// Rules kept triggering each other past the bound.
    RuleCycle(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownType(t) => write!(f, "unknown entity type `{t}`"),
            Self::AbstractType(t) => write!(f, "`{t}` is abstract and cannot be constructed"),
            Self::UnknownValue { entity_type, value } => {
                write!(f, "`{entity_type}` has no value `{value}`")
            }
            Self::WrongType { value, expected } => write!(f, "`{value}` must be {expected:?}"),
            Self::Restriction { value, restriction } => {
                write!(f, "`{value}` breaks {restriction:?}")
            }
            Self::ReadOnly { value } => write!(f, "`{value}` is read-only"),
            Self::ValueReference { value } => {
                write!(f, "`{value}` is a value reference and cannot be set")
            }
            Self::UnknownRole { entity_type, role } => {
                write!(f, "`{entity_type}` has no role `{role}`")
            }
            Self::NotNavigable { role } => write!(f, "role `{role}` cannot be followed"),
            Self::WrongRelatedType {
                role,
                expected,
                found,
            } => {
                write!(f, "role `{role}` needs `{expected}`, not `{found}`")
            }
            Self::Multiplicity {
                entity,
                role,
                min,
                max,
            } => match max {
                Some(max) => write!(f, "`{entity}` needs {min} to {max} on `{role}`"),
                None => write!(f, "`{entity}` needs at least {min} on `{role}`"),
            },
            Self::Composition { role } => {
                write!(
                    f,
                    "`{role}` is an owned child and cannot be attached or detached"
                )
            }
            Self::NotCreatable { role } => write!(f, "entities cannot be created through `{role}`"),
            Self::NoSuchEntity(id) => write!(f, "no entity `{id}`"),
            Self::DefaultCycle(t) => write!(f, "the defaults of `{t}` do not end"),
            Self::OutOfScope { rule, entity } => {
                write!(f, "rule `{rule}` does not declare `{entity}`")
            }
            Self::RuleCycle(rule) => write!(f, "rule `{rule}` keeps triggering rules"),
        }
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    /// A stable code for the check that refused, for answers on the network (1.22).
    pub fn check(&self) -> &'static str {
        match self {
            Self::UnknownType(_) => "unknown_type",
            Self::AbstractType(_) => "abstract_type",
            Self::UnknownValue { .. } => "unknown_value",
            Self::WrongType { .. } => "wrong_type",
            Self::Restriction { .. } => "restriction",
            Self::ReadOnly { .. } => "read_only",
            Self::ValueReference { .. } => "value_reference",
            Self::UnknownRole { .. } => "unknown_role",
            Self::NotNavigable { .. } => "not_navigable",
            Self::WrongRelatedType { .. } => "wrong_related_type",
            Self::Multiplicity { .. } => "multiplicity",
            Self::Composition { .. } => "composition",
            Self::NotCreatable { .. } => "not_creatable",
            Self::NoSuchEntity(_) => "no_such_entity",
            Self::DefaultCycle(_) => "default_cycle",
            Self::OutOfScope { .. } => "out_of_scope",
            Self::RuleCycle(_) => "rule_cycle",
        }
    }

    /// The value or role the refusal concerns, where it has one.
    pub fn field(&self) -> Option<&str> {
        match self {
            Self::UnknownValue { value, .. }
            | Self::WrongType { value, .. }
            | Self::Restriction { value, .. }
            | Self::ReadOnly { value }
            | Self::ValueReference { value } => Some(value),
            Self::UnknownRole { role, .. }
            | Self::NotNavigable { role }
            | Self::WrongRelatedType { role, .. }
            | Self::Multiplicity { role, .. }
            | Self::Composition { role }
            | Self::NotCreatable { role } => Some(role),
            Self::UnknownType(_)
            | Self::AbstractType(_)
            | Self::NoSuchEntity(_)
            | Self::DefaultCycle(_)
            | Self::OutOfScope { .. }
            | Self::RuleCycle(_) => None,
        }
    }
}

/// Checks one value against its declared type and restrictions.
pub fn check_value(descriptor: &ValueDescriptor, value: &Value) -> Result<(), Refusal> {
    let name = || descriptor.name.to_owned();
    match (descriptor.ty, value) {
        (ValueType::Text, Value::Text(_)) | (ValueType::Integer, Value::Int(_)) => {}
        _ => {
            return Err(Refusal::WrongType {
                value: name(),
                expected: descriptor.ty,
            });
        }
    }
    for &restriction in descriptor.restrictions {
        let passes = match (restriction, value) {
            (Restriction::MaxChars(max), Value::Text(text)) => text.chars().count() <= max,
            (Restriction::Digits(n), Value::Int(i)) => *i >= 0 && i.to_string().len() == n,
            _ => false,
        };
        if !passes {
            return Err(Refusal::Restriction {
                value: name(),
                restriction,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_type_and_restrictions() {
        let year = ValueDescriptor::integer("year").restricted(&[Restriction::Digits(4)]);
        assert_eq!(check_value(&year, &Value::Int(1927)), Ok(()));
        assert!(matches!(
            check_value(&year, &Value::Int(927)),
            Err(Refusal::Restriction { .. })
        ));
        assert!(matches!(
            check_value(&year, &Value::text("1927")),
            Err(Refusal::WrongType { .. })
        ));
        let alias = ValueDescriptor::text("alias").restricted(&[Restriction::MaxChars(3)]);
        assert_eq!(check_value(&alias, &Value::text("äöü")), Ok(()));
        assert!(check_value(&alias, &Value::text("abcd")).is_err());
    }
}
