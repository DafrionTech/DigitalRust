//! Conventional view descriptors derived from the server's model (DUK §3; Dionysus 1.1–1.3, 2.6).

use digitalrust_core::entity::{
    EntityType, Kind, Model, Side, ValueDescriptor, ValueReference, ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ViewKind {
    List,
    Detail,
    Edit,
    /// The model diagram (DUK §8): a handwritten view of the model itself, with no descriptor
    /// generated from an entity type. Its controller still routes by action key.
    Diagram,
}

/// DUK semantic component chosen for one widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    TextField,
    IntegerField,
    ReadOnlyField,
    ValueReference,
    Composition,
    Aggregation,
    Association,
}

/// What a relationship widget may offer by kind and multiplicity, before permissions (Dionysus 2.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// Create a new related entity through this role.
    pub add: bool,
    /// Delete an owned child.
    pub remove: bool,
    /// Pick an existing entity.
    pub select: bool,
    /// Leave the role empty.
    pub clear: bool,
    pub attach: bool,
    pub detach: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Source {
    Value(&'static ValueDescriptor),
    ValueReference(&'static ValueReference),
    /// One relationship role; `far.role` names it.
    Role(Side),
}

#[derive(Clone, Copy, Debug)]
pub struct Widget {
    /// The value name or the role name.
    pub name: &'static str,
    pub component: Component,
    pub editable: bool,
    pub offers: Offers,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub struct ViewDescriptor {
    pub entity_type: &'static str,
    pub kind: ViewKind,
    /// Exactly one governing client controller (Dionysus 3.1).
    pub controller: &'static str,
    pub widgets: Vec<Widget>,
}

impl ViewDescriptor {
    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.name == name)
    }
}

/// Why views could not be generated. Generation stops; nothing falls back silently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagnostic {
    UnknownType(String),
    /// The reference's role is not a readable to-one role, or its value is not on the far type.
    UnresolvedValueReference {
        entity_type: &'static str,
        name: &'static str,
    },
}

/// List, detail and edit views of `ty`, governed by `controller`.
/// Abstract types and types without a public read get none (Dionysus 1.1).
pub fn views(
    model: &Model,
    ty: &str,
    controller: &'static str,
    public_read: bool,
) -> Result<Vec<ViewDescriptor>, Vec<Diagnostic>> {
    let entity_type = model
        .entity_type(ty)
        .map_err(|_| vec![Diagnostic::UnknownType(ty.to_owned())])?;
    if entity_type.is_abstract || !public_read {
        return Ok(Vec::new());
    }
    let lineage = std::iter::successors(Some(entity_type), |t: &&'static EntityType| {
        t.extends.and_then(|p| model.entity_type(p).ok())
    });
    let mut diagnostics = Vec::new();
    let references: Vec<_> = lineage
        .flat_map(|t| t.value_references.iter())
        .filter(|r| {
            let resolved = model.side(ty, r.role).is_ok_and(|s| {
                s.far.navigable
                    && s.far.max == Some(1)
                    && model.values(s.far.entity_type).any(|v| v.name == r.value)
            });
            if !resolved {
                diagnostics.push(Diagnostic::UnresolvedValueReference {
                    entity_type: entity_type.name,
                    name: r.name,
                });
            }
            resolved
        })
        .collect();
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let view = |kind: ViewKind| {
        let values = model.values(ty).map(|d| value_widget(d, kind));
        let refs = references.iter().map(|&r| Widget {
            name: r.name,
            component: Component::ValueReference,
            editable: false,
            offers: Offers::default(),
            source: Source::ValueReference(r),
        });
        let roles = model
            .sides(ty)
            .filter(|s| s.far.navigable && kind != ViewKind::List)
            .map(role_widget);
        ViewDescriptor {
            entity_type: entity_type.name,
            kind,
            controller,
            widgets: values.chain(refs).chain(roles).collect(),
        }
    };
    Ok(vec![
        view(ViewKind::List),
        view(ViewKind::Detail),
        view(ViewKind::Edit),
    ])
}

fn value_widget(d: &'static ValueDescriptor, kind: ViewKind) -> Widget {
    // No wildcard arm: a value type the kit does not support fails to compile here (DUK §3).
    let component = match d.ty {
        _ if d.read_only => Component::ReadOnlyField,
        ValueType::Text => Component::TextField,
        ValueType::Integer => Component::IntegerField,
    };
    Widget {
        name: d.name,
        component,
        editable: kind == ViewKind::Edit && !d.read_only,
        offers: Offers::default(),
        source: Source::Value(d),
    }
}

fn role_widget(side: Side) -> Widget {
    let far = side.far;
    // Exactly n related entities leaves nothing to add, remove, attach or detach.
    let fixed = far.max == Some(far.min);
    let (component, offers) = match side.relationship.kind {
        Kind::Composition => (
            Component::Composition,
            Offers {
                add: side.near_is_parent && !fixed,
                remove: side.near_is_parent && !fixed,
                ..Offers::default()
            },
        ),
        // Many at both ends: no field selects it, so it is attached and detached like an
        // association (Dionysus 2.6, AssociationWidget).
        Kind::Aggregation if far.max != Some(1) && side.near.max != Some(1) => (
            Component::Aggregation,
            Offers {
                attach: !fixed,
                detach: !fixed,
                ..Offers::default()
            },
        ),
        Kind::Aggregation => (
            Component::Aggregation,
            // From either end: pick among every existing entity, or create a new one (Aphrodites 1.5).
            Offers {
                add: true,
                select: true,
                // Either end, clearing leaves the child without this parent.
                clear: side.relationship.parent.min == 0,
                ..Offers::default()
            },
        ),
        Kind::Association => (
            Component::Association,
            Offers {
                attach: !fixed,
                detach: !fixed,
                ..Offers::default()
            },
        ),
    };
    Widget {
        name: far.role,
        component,
        editable: false,
        offers,
        source: Source::Role(side),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_conformance::filmology::MODEL;
    use digitalrust_core::entity::{End, EntityType, Relationship, ValueReference};

    fn movie(kind: ViewKind) -> ViewDescriptor {
        views(&MODEL, "Movie", "MovieClient", true)
            .unwrap()
            .into_iter()
            .find(|v| v.kind == kind)
            .unwrap()
    }

    #[test]
    fn movie_views_follow_the_widget_conventions() {
        let all = views(&MODEL, "Movie", "MovieClient", true).unwrap();
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|v| v.controller == "MovieClient"));

        let edit = movie(ViewKind::Edit);
        let w = |n| *edit.widget(n).unwrap_or_else(|| panic!("no widget {n}"));
        // Own and inherited values.
        assert_eq!(w("alias").component, Component::TextField);
        assert_eq!(w("runtime").component, Component::IntegerField);
        assert!(w("name").editable && w("lastEditor").editable);
        assert_eq!(w("created").component, Component::ReadOnlyField);
        assert!(!w("created").editable);
        assert_eq!(w("directorName").component, Component::ValueReference);
        assert!(!w("directorName").editable);

        // Two roles to Date are two widgets with their own offers.
        let release = w("releaseDate");
        let premiere = w("premiereDate");
        assert_eq!(release.component, Component::Aggregation);
        assert_eq!(premiere.component, Component::Aggregation);
        assert!(release.offers.select && release.offers.add && !release.offers.clear);
        assert!(
            w("director").offers.add,
            "a new director can be created from the movie"
        );
        assert!(premiere.offers.select && premiere.offers.clear);

        let poster = w("primaryPoster");
        assert_eq!(poster.component, Component::Composition);
        assert_eq!(poster.offers, Offers::default(), "no detach, no remove");
        let cast = w("cast");
        assert_eq!(cast.component, Component::Association);
        assert!(cast.offers.attach && cast.offers.detach);
        assert!(!w("director").offers.clear);
    }

    /// Dionysus 2.6, DUK-07: the cast association offers attach and detach from the actor's end too.
    #[test]
    fn the_actors_appears_in_offers_what_the_movies_cast_offers() {
        let actor = views(&MODEL, "Actor", "ActorClient", true).unwrap();
        let detail = actor.iter().find(|v| v.kind == ViewKind::Detail).unwrap();
        let appears_in = detail
            .widget("appearsIn")
            .expect("the actor's end is a widget");
        assert_eq!(appears_in.component, Component::Association);
        assert_eq!(
            appears_in.offers,
            movie(ViewKind::Detail).widget("cast").unwrap().offers
        );
        assert!(appears_in.offers.attach && appears_in.offers.detach);
    }

    #[test]
    fn detail_shows_without_editing_and_list_has_no_roles() {
        let detail = movie(ViewKind::Detail);
        assert!(detail.widgets.iter().all(|w| !w.editable));
        assert!(detail.widget("cast").is_some());
        let list = movie(ViewKind::List);
        assert!(list.widget("name").is_some() && list.widget("cast").is_none());
    }

    #[test]
    fn abstract_and_unread_types_get_no_views() {
        for ty in ["EntityBase", "EntityBaseExtended", "Person", "Image"] {
            assert!(views(&MODEL, ty, "X", true).unwrap().is_empty(), "{ty}");
        }
        // Poster has no public operation: shown only inside the movie.
        assert!(
            views(&MODEL, "Poster", "PosterClient", false)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            views(&MODEL, "Nope", "X", true).unwrap_err(),
            vec![Diagnostic::UnknownType("Nope".into())]
        );
    }

    /// An aggregation that is to-many at both ends has no field to select it: it is attached and
    /// detached from either end, like an association.
    #[test]
    fn a_many_to_many_aggregation_attaches_and_detaches() {
        const fn ty(name: &'static str) -> EntityType {
            EntityType {
                name,
                extends: None,
                is_abstract: false,
                values: &[],
                value_references: &[],
            }
        }
        const fn end(entity_type: &'static str, role: &'static str) -> End {
            End {
                entity_type,
                role,
                min: 0,
                max: None,
                navigable: true,
            }
        }
        static TAGS: Model = Model {
            types: &[ty("Genre"), ty("Movie")],
            relationships: &[Relationship {
                name: "Genre_Movie",
                kind: Kind::Aggregation,
                parent: end("Genre", "genre"),
                child: end("Movie", "movie"),
            }],
        };
        for (near, role) in [("Movie", "genre"), ("Genre", "movie")] {
            let edit = views(&TAGS, near, "X", true).unwrap().pop().unwrap();
            let w = edit.widget(role).unwrap();
            assert_eq!(w.component, Component::Aggregation);
            let expected = Offers {
                attach: true,
                detach: true,
                ..Offers::default()
            };
            assert_eq!(w.offers, expected, "{near}.{role}");
        }
    }

    #[test]
    fn an_unresolved_value_reference_is_a_diagnostic() {
        static BROKEN: Model = Model {
            types: &[EntityType {
                name: "Thing",
                extends: None,
                is_abstract: false,
                values: &[],
                value_references: &[ValueReference {
                    name: "ownerName",
                    role: "owner",
                    value: "name",
                }],
            }],
            relationships: &[],
        };
        assert_eq!(
            views(&BROKEN, "Thing", "ThingClient", true).unwrap_err(),
            vec![Diagnostic::UnresolvedValueReference {
                entity_type: "Thing",
                name: "ownerName"
            }]
        );
    }

    /// DUK-04: the contracts depend on the shared model only, never on a renderer or runtime.
    #[test]
    fn depends_on_digitalrust_core_only() {
        let manifest = include_str!("../Cargo.toml");
        let deps = manifest
            .split("[dependencies]")
            .nth(1)
            .and_then(|s| s.split('[').next())
            .unwrap();
        let names: Vec<_> = deps
            .lines()
            .filter_map(|l| l.split(['=', '.']).next())
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        assert_eq!(names, ["digitalrust-core"]);
    }
}
