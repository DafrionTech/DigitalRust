//! Entities and their links in memory, kept as the model says (Aphrodites 1.1, 1.4–1.7).
//!
//! Every operation either applies whole or is refused and leaves the graph as it was.

use crate::concept::Value;
use crate::entity::{Entity, Kind, Model, Side};
use crate::id::Id;
use crate::validation::Refusal;
use std::collections::{BTreeMap, BTreeSet};

/// How deep defaults may build defaults of their own before construction is refused (1.7).
const MAX_DEFAULT_DEPTH: usize = 8;

/// A related entity given at creation.
#[derive(Clone, Debug)]
pub enum Related {
    Existing(Id),
    /// A new entity of the role's type with these values, created through this one.
    New(Vec<(&'static str, Value)>),
}

/// One link of a relationship, between its parent end and its child end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Link {
    pub relationship: &'static str,
    pub parent: Id,
    pub child: Id,
}

/// A deleted entity set aside so that it can be brought back (ADR-035): the entity, the children it
/// owned, and every link they had. None of it is in the graph's live entities and links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deleted {
    /// The entity the delete was asked for.
    pub id: Id,
    /// When, in milliseconds since the Unix epoch, UTC.
    pub at: i64,
    /// `id`'s entity and the owned children deleted with it. Empty when a store could no longer
    /// read them, such as after a change of the model: they cannot come back, only be erased.
    pub entities: Vec<Entity>,
    pub links: BTreeSet<Link>,
}

#[derive(Clone, Debug)]
pub struct Graph {
    model: &'static Model,
    entities: BTreeMap<Id, Entity>,
    links: BTreeSet<Link>,
    deleted: BTreeMap<Id, Deleted>,
}

impl Graph {
    pub fn new(model: &'static Model) -> Self {
        Self {
            model,
            entities: BTreeMap::new(),
            links: BTreeSet::new(),
            deleted: BTreeMap::new(),
        }
    }

    /// Rebuilds a graph from what a store holds. The store's adapter has already checked the values.
    pub fn restore(
        model: &'static Model,
        entities: impl IntoIterator<Item = Entity>,
        links: impl IntoIterator<Item = Link>,
    ) -> Self {
        Self {
            model,
            entities: entities.into_iter().map(|e| (e.id().clone(), e)).collect(),
            links: links.into_iter().collect(),
            deleted: BTreeMap::new(),
        }
    }

    /// With what a store kept of deleted entities ([`Graph::set_aside`]).
    pub fn with_deleted(mut self, deleted: impl IntoIterator<Item = Deleted>) -> Self {
        self.deleted = deleted.into_iter().map(|d| (d.id.clone(), d)).collect();
        self
    }

    /// The deleted entities set aside, which a store keeps beside the live ones.
    pub fn deleted(&self) -> impl Iterator<Item = &Deleted> {
        self.deleted.values()
    }

    pub fn model(&self) -> &'static Model {
        self.model
    }

    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }

    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.iter()
    }

    pub fn read(&self, id: &Id) -> Option<&Entity> {
        self.entities.get(id)
    }

    /// Creates an entity with the given related entities, then a default for everything else it needs (1.7).
    pub fn create<'a>(
        &mut self,
        ty: &str,
        values: impl IntoIterator<Item = (&'a str, Value)>,
        related: Vec<(&str, Related)>,
    ) -> Result<Id, Refusal> {
        let entity = self.model.construct(ty, values)?;
        self.apply(|next| {
            let mut touched = BTreeSet::new();
            let id = next.insert(entity, related, 0, &mut touched)?;
            next.check_all(&touched)?;
            Ok(id)
        })
    }

    /// Changes one value of a stored entity.
    pub fn update(&mut self, id: &Id, name: &str, value: Value) -> Result<(), Refusal> {
        let model = self.model;
        let entity = self.entity_mut(id)?;
        model.set(entity, name, value)
    }

    /// Deletes an entity and the children it owns. Refused when another entity would lose one it needs (1.5).
    pub fn delete(&mut self, id: &Id) -> Result<(), Refusal> {
        self.entity(id)?;
        self.apply(|next| next.take(id).map(drop))
    }

    /// [`Graph::delete`], with everything deleted set aside at the time `at`, so that
    /// [`Graph::bring_back`] can undo it (ADR-035).
    pub fn set_aside(&mut self, id: &Id, at: i64) -> Result<(), Refusal> {
        self.entity(id)?;
        self.apply(|next| {
            let (entities, links) = next.take(id)?;
            let deleted = Deleted {
                id: id.clone(),
                at,
                entities,
                links,
            };
            next.deleted.insert(id.clone(), deleted);
            Ok(())
        })
    }

    /// Undoes [`Graph::set_aside`] of `id`: the entity, its owned children and their links are as
    /// they were. Refused when an end would then hold fewer or more than the model allows. A link
    /// to an entity that is itself set aside comes back with that one; a link to one that is gone
    /// is left out.
    pub fn bring_back(&mut self, id: &Id) -> Result<(), Refusal> {
        self.apply(|next| {
            let back = next
                .deleted
                .remove(id)
                .filter(|d| !d.entities.is_empty())
                .ok_or_else(|| Refusal::NoSuchEntity(id.clone()))?;
            let mut touched = BTreeSet::new();
            for entity in back.entities {
                touched.insert(entity.id().clone());
                next.entities.insert(entity.id().clone(), entity);
            }
            for link in back.links {
                let Some(gone) = [&link.parent, &link.child]
                    .into_iter()
                    .find(|end| !next.entities.contains_key(*end))
                    .cloned()
                else {
                    touched.extend([link.parent.clone(), link.child.clone()]);
                    next.links.insert(link);
                    continue;
                };
                let waiting = next
                    .deleted
                    .values_mut()
                    .find(|d| d.entities.iter().any(|e| *e.id() == gone));
                if let Some(other) = waiting {
                    other.links.insert(link);
                }
            }
            next.check_all(&touched)
        })
    }

    /// Erases for good what was set aside before the time `before`, and returns it.
    pub fn erase_deleted(&mut self, before: i64) -> Vec<Deleted> {
        let old: Vec<Id> = self
            .deleted
            .values()
            .filter(|d| d.at < before)
            .map(|d| d.id.clone())
            .collect();
        old.iter()
            .filter_map(|id| self.deleted.remove(id))
            .collect()
    }

    /// Takes `id`, the children it owns and all their links out of the graph.
    fn take(&mut self, id: &Id) -> Result<(Vec<Entity>, BTreeSet<Link>), Refusal> {
        let mut doomed = vec![id.clone()];
        let mut i = 0;
        while let Some(current) = doomed.get(i).cloned() {
            doomed.extend(self.owned_children(&current));
            i += 1;
        }
        let doomed: BTreeSet<Id> = doomed.into_iter().collect();
        let mut touched = BTreeSet::new();
        let (gone, kept): (BTreeSet<Link>, BTreeSet<Link>) = std::mem::take(&mut self.links)
            .into_iter()
            .partition(|link| doomed.contains(&link.parent) || doomed.contains(&link.child));
        self.links = kept;
        for link in &gone {
            for end in [&link.parent, &link.child] {
                if !doomed.contains(end) {
                    touched.insert(end.clone());
                }
            }
        }
        let entities = doomed
            .iter()
            .filter_map(|id| self.entities.remove(id))
            .collect();
        self.check_all(&touched)?;
        Ok((entities, gone))
    }

    /// Links an existing entity on `role`. Owned children cannot be attached (1.5).
    pub fn attach(&mut self, id: &Id, role: &str, other: &Id) -> Result<(), Refusal> {
        let side = self.changeable_side(id, role, other)?;
        self.apply(|next| {
            next.links.insert(link(&side, id, other));
            next.check_all(&BTreeSet::from([id.clone(), other.clone()]))
        })
    }

    /// Unlinks an entity on `role`. Owned children cannot be detached (1.5).
    pub fn detach(&mut self, id: &Id, role: &str, other: &Id) -> Result<(), Refusal> {
        let side = self.changeable_side(id, role, other)?;
        self.apply(|next| {
            next.links.remove(&link(&side, id, other));
            next.check_all(&BTreeSet::from([id.clone(), other.clone()]))
        })
    }

    /// Replaces whatever `role` holds with `other`, as one change.
    pub fn replace(&mut self, id: &Id, role: &str, other: &Id) -> Result<(), Refusal> {
        let side = self.changeable_side(id, role, other)?;
        self.apply(|next| {
            let mut touched = BTreeSet::from([id.clone(), other.clone()]);
            for old in next.related_on(&side, id) {
                next.links.remove(&link(&side, id, &old));
                touched.insert(old);
            }
            next.links.insert(link(&side, id, other));
            next.check_all(&touched)
        })
    }

    /// The entities `role` leads to from `id`.
    pub fn related(&self, id: &Id, role: &str) -> Result<Vec<Id>, Refusal> {
        let side = self.model.side(self.entity(id)?.entity_type(), role)?;
        if !side.far.navigable {
            return Err(Refusal::NotNavigable {
                role: role.to_owned(),
            });
        }
        Ok(self.related_on(&side, id))
    }

    /// Entities of `ty`, or of a type extending it, whose value `name` equals `value`.
    pub fn find(&self, ty: &str, name: &str, value: &Value) -> Vec<Id> {
        self.entities
            .values()
            .filter(|e| self.model.is_a(e.entity_type(), ty) && e.get(name) == Some(value))
            .map(|e| e.id().clone())
            .collect()
    }

    /// Entities of `ty` related on `role` to an entity whose value `name` equals `value` (1.8).
    pub fn find_related(
        &self,
        ty: &str,
        role: &str,
        name: &str,
        value: &Value,
    ) -> Result<Vec<Id>, Refusal> {
        let side = self.model.side(ty, role)?;
        Ok(self
            .entities
            .values()
            .filter(|e| self.model.is_a(e.entity_type(), ty))
            .filter(|e| {
                self.related_on(&side, e.id())
                    .iter()
                    .any(|r| self.entities.get(r).and_then(|r| r.get(name)) == Some(value))
            })
            .map(|e| e.id().clone())
            .collect())
    }

    /// A value of the entity, or the value a value reference shows (1.2).
    pub fn value(&self, id: &Id, name: &str) -> Result<Option<Value>, Refusal> {
        let entity = self.entity(id)?;
        let Some(reference) = self.model.value_reference(entity.entity_type(), name) else {
            return Ok(entity.get(name).cloned());
        };
        let target = self.related(id, reference.role)?;
        Ok(target
            .first()
            .and_then(|t| self.entities.get(t))
            .and_then(|t| t.get(reference.value))
            .cloned())
    }

    /// Runs `change` on a copy and keeps it only if it succeeds.
    // shortcut: copies the whole graph per change; fine for Filmology-sized data, replace with an undo log when stores grow.
    fn apply<T>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let mut next = self.clone();
        let out = change(&mut next)?;
        *self = next;
        Ok(out)
    }

    fn insert(
        &mut self,
        entity: Entity,
        related: Vec<(&str, Related)>,
        depth: usize,
        touched: &mut BTreeSet<Id>,
    ) -> Result<Id, Refusal> {
        if depth > MAX_DEFAULT_DEPTH {
            return Err(Refusal::DefaultCycle(entity.entity_type().to_owned()));
        }
        let id = entity.id().clone();
        let ty = entity.entity_type();
        self.entities.insert(id.clone(), entity);
        touched.insert(id.clone());
        for (role, given) in related {
            let side = self.model.side(ty, role)?;
            match given {
                Related::Existing(other) => {
                    self.check_target(&side, &other)?;
                    if side.relationship.kind == Kind::Composition && side.near_is_parent {
                        return Err(Refusal::Composition {
                            role: role.to_owned(),
                        });
                    }
                    self.links.insert(link(&side, &id, &other));
                    touched.insert(other);
                }
                Related::New(values) => {
                    if side.relationship.kind == Kind::Association {
                        return Err(Refusal::NotCreatable {
                            role: role.to_owned(),
                        });
                    }
                    let child = self.model.construct(side.far.entity_type, values)?;
                    self.insert_through(child, &side, &id, depth, touched)?;
                }
            }
        }
        // Defaults for every end that still has fewer than it needs.
        for side in self.model.sides(ty).collect::<Vec<_>>() {
            let missing = (side.far.min as usize).saturating_sub(self.related_on(&side, &id).len());
            for _ in 0..missing {
                let default = self.model.construct(side.far.entity_type, [])?;
                self.insert_through(default, &side, &id, depth, touched)?;
            }
        }
        Ok(id)
    }

    /// Inserts `entity` linked back to `near` on the far end of `side`.
    fn insert_through(
        &mut self,
        entity: Entity,
        side: &Side,
        near: &Id,
        depth: usize,
        touched: &mut BTreeSet<Id>,
    ) -> Result<Id, Refusal> {
        let back = vec![(side.near.role, Related::Existing(near.clone()))];
        self.insert(entity, back, depth + 1, touched)
    }

    fn related_on(&self, side: &Side, id: &Id) -> Vec<Id> {
        self.links
            .iter()
            .filter(|l| l.relationship == side.relationship.name)
            .filter_map(|l| match side.near_is_parent {
                true if &l.parent == id => Some(l.child.clone()),
                false if &l.child == id => Some(l.parent.clone()),
                _ => None,
            })
            .collect()
    }

    fn owned_children(&self, id: &Id) -> Vec<Id> {
        self.links
            .iter()
            .filter(|l| &l.parent == id)
            .filter(|l| {
                self.model
                    .relationships
                    .iter()
                    .any(|r| r.name == l.relationship && r.kind == Kind::Composition)
            })
            .map(|l| l.child.clone())
            .collect()
    }

    fn changeable_side(&self, id: &Id, role: &str, other: &Id) -> Result<Side, Refusal> {
        let side = self.model.side(self.entity(id)?.entity_type(), role)?;
        if side.relationship.kind == Kind::Composition {
            return Err(Refusal::Composition {
                role: role.to_owned(),
            });
        }
        self.check_target(&side, other)?;
        Ok(side)
    }

    fn check_target(&self, side: &Side, other: &Id) -> Result<(), Refusal> {
        let found = self.entity(other)?.entity_type();
        if !self.model.is_a(found, side.far.entity_type) {
            return Err(Refusal::WrongRelatedType {
                role: side.far.role.to_owned(),
                expected: side.far.entity_type.to_owned(),
                found: found.to_owned(),
            });
        }
        Ok(())
    }

    /// Every relationship end of every touched entity holds as many as the model allows (1.3, 1.4).
    fn check_all(&self, touched: &BTreeSet<Id>) -> Result<(), Refusal> {
        for id in touched {
            let Some(entity) = self.entities.get(id) else {
                continue;
            };
            for side in self.model.sides(entity.entity_type()) {
                let count = self.related_on(&side, id).len() as u32;
                if count < side.far.min || side.far.max.is_some_and(|max| count > max) {
                    return Err(Refusal::Multiplicity {
                        entity: id.clone(),
                        role: side.far.role.to_owned(),
                        min: side.far.min,
                        max: side.far.max,
                    });
                }
            }
        }
        Ok(())
    }

    fn entity(&self, id: &Id) -> Result<&Entity, Refusal> {
        self.entities
            .get(id)
            .ok_or_else(|| Refusal::NoSuchEntity(id.clone()))
    }

    fn entity_mut(&mut self, id: &Id) -> Result<&mut Entity, Refusal> {
        self.entities
            .get_mut(id)
            .ok_or_else(|| Refusal::NoSuchEntity(id.clone()))
    }
}

fn link(side: &Side, near: &Id, far: &Id) -> Link {
    let (parent, child) = if side.near_is_parent {
        (near.clone(), far.clone())
    } else {
        (far.clone(), near.clone())
    };
    Link {
        relationship: side.relationship.name,
        parent,
        child,
    }
}
