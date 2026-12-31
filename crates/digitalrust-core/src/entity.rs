//! Entity and relationship descriptors, roles and kinds (Aphrodites 1.2–1.7).
//!
//! Descriptors are `'static` so generated code can declare a whole model as constants.

use crate::concept::Value;
use crate::id::Id;
use crate::validation::{Refusal, check_value};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Text,
    Integer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restriction {
    /// Text of at most this many characters.
    MaxChars(usize),
    /// A non-negative whole number written with exactly this many digits.
    Digits(usize),
}

/// A default written in a descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literal {
    Text(&'static str),
    Integer(i64),
}

impl Literal {
    pub fn to_value(self) -> Value {
        match self {
            Self::Text(t) => Value::text(t),
            Self::Integer(i) => Value::Int(i),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueDescriptor {
    pub name: &'static str,
    pub ty: ValueType,
    pub read_only: bool,
    pub restrictions: &'static [Restriction],
    /// Used when construction gives no value. Without one: empty text, or zero.
    pub default: Option<Literal>,
}

impl ValueDescriptor {
    pub const fn text(name: &'static str) -> Self {
        Self::new(name, ValueType::Text)
    }

    pub const fn integer(name: &'static str) -> Self {
        Self::new(name, ValueType::Integer)
    }

    const fn new(name: &'static str, ty: ValueType) -> Self {
        Self {
            name,
            ty,
            read_only: false,
            restrictions: &[],
            default: None,
        }
    }

    pub const fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub const fn restricted(mut self, restrictions: &'static [Restriction]) -> Self {
        self.restrictions = restrictions;
        self
    }

    pub const fn default(mut self, default: Literal) -> Self {
        self.default = Some(default);
        self
    }

    pub fn default_value(&self) -> Value {
        match (self.default, self.ty) {
            (Some(literal), _) => literal.to_value(),
            (None, ValueType::Text) => Value::text(""),
            (None, ValueType::Integer) => Value::Int(0),
        }
    }
}

/// Shows `value` of the entity reached through the to-one `role`. It has no setter (1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueReference {
    pub name: &'static str,
    pub role: &'static str,
    pub value: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityType {
    pub name: &'static str,
    pub extends: Option<&'static str>,
    pub is_abstract: bool,
    pub values: &'static [ValueDescriptor],
    pub value_references: &'static [ValueReference],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Composition,
    Aggregation,
    Association,
}

/// One end of a relationship: the entities found there and how many one entity on the other end has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub entity_type: &'static str,
    pub role: &'static str,
    pub min: u32,
    pub max: Option<u32>,
    /// Whether this end can be reached from the other one.
    pub navigable: bool,
}

/// For an association, `parent` and `child` are only its two ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub name: &'static str,
    pub kind: Kind,
    pub parent: End,
    pub child: End,
}

/// A relationship seen from one entity type: `far` is the end its role names.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub relationship: &'static Relationship,
    /// True when the entity on this side is the relationship's parent.
    pub near_is_parent: bool,
    pub near: &'static End,
    pub far: &'static End,
}

#[derive(Debug)]
pub struct Model {
    pub types: &'static [EntityType],
    pub relationships: &'static [Relationship],
}

impl Model {
    pub fn entity_type(&self, name: &str) -> Result<&'static EntityType, Refusal> {
        self.types
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| Refusal::UnknownType(name.to_owned()))
    }

    /// `ty` itself followed by every type it extends.
    pub fn lineage(&self, ty: &str) -> impl Iterator<Item = &'static EntityType> + '_ {
        let types = self.types;
        let mut next = types.iter().find(|t| t.name == ty);
        std::iter::from_fn(move || {
            let current = next?;
            next = current
                .extends
                .and_then(|parent| types.iter().find(|t| t.name == parent));
            Some(current)
        })
    }

    pub fn is_a(&self, ty: &str, ancestor: &str) -> bool {
        self.lineage(ty).any(|t| t.name == ancestor)
    }

    /// Own and inherited values (1.6).
    pub fn values(&self, ty: &str) -> impl Iterator<Item = &'static ValueDescriptor> + '_ {
        self.lineage(ty).flat_map(|t| t.values.iter())
    }

    pub fn value_reference(&self, ty: &str, name: &str) -> Option<&'static ValueReference> {
        self.value_references(ty).find(|r| r.name == name)
    }

    /// Own and inherited value references.
    pub fn value_references(&self, ty: &str) -> impl Iterator<Item = &'static ValueReference> + '_ {
        self.lineage(ty).flat_map(|t| t.value_references.iter())
    }

    /// Every relationship an entity of `ty` takes part in, own and inherited.
    pub fn sides(&self, ty: &str) -> impl Iterator<Item = Side> + '_ {
        let ty = ty.to_owned();
        self.relationships.iter().flat_map(move |relationship| {
            let as_parent = self
                .is_a(&ty, relationship.parent.entity_type)
                .then_some(Side {
                    relationship,
                    near_is_parent: true,
                    near: &relationship.parent,
                    far: &relationship.child,
                });
            let as_child = self
                .is_a(&ty, relationship.child.entity_type)
                .then_some(Side {
                    relationship,
                    near_is_parent: false,
                    near: &relationship.child,
                    far: &relationship.parent,
                });
            as_parent.into_iter().chain(as_child)
        })
    }

    pub fn side(&self, ty: &str, role: &str) -> Result<Side, Refusal> {
        self.sides(ty)
            .find(|s| s.far.role == role)
            .ok_or_else(|| Refusal::UnknownRole {
                entity_type: ty.to_owned(),
                role: role.to_owned(),
            })
    }

    /// Constructs an entity in memory: concrete type, known values, every check passed, defaults filled (1.1–1.3, 1.6).
    pub fn construct<'a>(
        &self,
        ty: &str,
        given: impl IntoIterator<Item = (&'a str, Value)>,
    ) -> Result<Entity, Refusal> {
        let entity_type = self.entity_type(ty)?;
        if entity_type.is_abstract {
            return Err(Refusal::AbstractType(ty.to_owned()));
        }
        let mut values = BTreeMap::new();
        for (name, value) in given {
            let descriptor = self.descriptor(ty, name)?;
            check_value(descriptor, &value)?;
            values.insert(descriptor.name.to_owned(), value);
        }
        for descriptor in self.values(ty) {
            if !values.contains_key(descriptor.name) {
                let value = descriptor.default_value();
                check_value(descriptor, &value)?;
                values.insert(descriptor.name.to_owned(), value);
            }
        }
        Ok(Entity {
            id: Id::generate(),
            entity_type: entity_type.name,
            values,
        })
    }

    /// Rebuilds a stored entity: a concrete type and every value present and valid.
    /// Read-only values may be restored; nothing is defaulted.
    pub fn restore(
        &self,
        ty: &str,
        id: Id,
        mut stored: BTreeMap<String, Value>,
    ) -> Result<Entity, Refusal> {
        let entity_type = self.entity_type(ty)?;
        if entity_type.is_abstract {
            return Err(Refusal::AbstractType(ty.to_owned()));
        }
        let mut values = BTreeMap::new();
        for descriptor in self.values(ty) {
            let value = stored
                .remove(descriptor.name)
                .ok_or_else(|| Refusal::UnknownValue {
                    entity_type: ty.to_owned(),
                    value: descriptor.name.to_owned(),
                })?;
            check_value(descriptor, &value)?;
            values.insert(descriptor.name.to_owned(), value);
        }
        if let Some(extra) = stored.into_keys().next() {
            return Err(Refusal::UnknownValue {
                entity_type: ty.to_owned(),
                value: extra,
            });
        }
        Ok(Entity {
            id,
            entity_type: entity_type.name,
            values,
        })
    }

    /// Changes one value. A refusal leaves the entity as it was (1.2, 1.3).
    pub fn set(&self, entity: &mut Entity, name: &str, value: Value) -> Result<(), Refusal> {
        let descriptor = self.descriptor(entity.entity_type, name)?;
        if descriptor.read_only {
            return Err(Refusal::ReadOnly {
                value: name.to_owned(),
            });
        }
        check_value(descriptor, &value)?;
        entity.values.insert(name.to_owned(), value);
        Ok(())
    }

    fn descriptor(&self, ty: &str, name: &str) -> Result<&'static ValueDescriptor, Refusal> {
        if self.value_reference(ty, name).is_some() {
            return Err(Refusal::ValueReference {
                value: name.to_owned(),
            });
        }
        self.values(ty)
            .find(|d| d.name == name)
            .ok_or_else(|| Refusal::UnknownValue {
                entity_type: ty.to_owned(),
                value: name.to_owned(),
            })
    }
}

/// An entity's own values. Only [`Model::construct`] makes one and only [`Model::set`] changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    id: Id,
    entity_type: &'static str,
    values: BTreeMap<String, Value>,
}

impl Entity {
    pub fn id(&self) -> &Id {
        &self.id
    }

    pub fn entity_type(&self) -> &'static str {
        self.entity_type
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }
}
