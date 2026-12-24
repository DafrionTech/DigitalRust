//! ArchitectureCanvas creation: host metamodel, toolbox, quicklinks and a reference host (#63).
//!
//! ArchitectureCanvas creation and editing (DigitalRust #63), renderer-independent. A host describes its
//! [`Metamodel`]: the element kinds it allows, the scope kinds each may be created in, and the
//! link kinds with the element kinds they may join. From it the canvas offers only what is valid:
//! [`toolbox`] says, per element kind, where a new one would go in the current context or why it
//! cannot; [`quicklinks`] lists, from a selected element, every link it may start or end with a
//! new or an existing element. A choice becomes a typed [`CanvasEdit`] proposal; the host checks
//! it ([`Metamodel::check`] plus its own rules), applies it and publishes a new revision, after
//! which the canvas lays the whole figure out again. [`CanvasHost`] is a reference host for the
//! gallery and tests, not part of the widget. An existing element or link, named by its stable
//! id, is edited the same way: [`CanvasEdit::Set`] changes its name, tag or note (a link's
//! label), [`CanvasEdit::Move`] puts an element in another scope, [`CanvasEdit::Delete`] removes
//! it. [`inverse`] gives each edit's undo as another proposal ([`History`]); a delete's is
//! [`CanvasEdit::Restore`].

use crate::architecture::{Component, Landscape, Link, Scope};
use std::collections::BTreeMap;

use crate::edit::{HostAnswer, ItemId, ProposalId, Revision};

/// The top level: where an element kind may be created outside any scope.
pub const TOP: &str = "";

/// A kind of element the host's metamodel allows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ElementKind {
    /// What [`Component::kind`], [`Scope::kind`] and the ends of a [`LinkKind`] hold.
    pub id: String,
    /// What a person calls it: "Service".
    pub name: String,
    /// Creates a scope (a zone, a phase, a tier) rather than a component.
    pub scope: bool,
    /// The scope kinds it may be created in; [`TOP`] for outside any scope.
    pub inside: Vec<String>,
    /// The tag a new one shows: "POD", "client".
    pub tag: String,
}

/// A kind of link the host's metamodel allows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkKind {
    /// What [`Link::kind`] holds.
    pub id: String,
    /// What the link says on the drawing: "calls", "SQL".
    pub name: String,
    /// The element kinds it may start at.
    pub from: Vec<String>,
    /// The element kinds it may end at.
    pub to: Vec<String>,
    /// New links of this kind are drawn dashed.
    pub dashed: bool,
}

/// What a host allows. Nothing here decides an edit: the host answers every proposal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metamodel {
    /// The element kinds, in the order [`toolbox`] lists them.
    pub elements: Vec<ElementKind>,
    /// The link kinds, in the order [`quicklinks`] tries them.
    pub links: Vec<LinkKind>,
}

/// What [`CanvasEdit::Set`] changes. A link has only its label, which is its [`Field::Name`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The name of an element, or the label of a link.
    Name,
    /// An element's tag.
    Tag,
    /// An element's note.
    Note,
}

impl Field {
    /// Every field.
    pub const ALL: [Field; 3] = [Field::Name, Field::Tag, Field::Note];

    /// The field in a word, as titles and refusals say it.
    pub fn word(self) -> &'static str {
        match self {
            Field::Name => "name",
            Field::Tag => "tag",
            Field::Note => "note",
        }
    }
}

/// `field` of the element or link `id` in `l`; `None` when there is no such thing or a link
/// has no such field.
pub fn value(l: &Landscape, id: &str, field: Field) -> Option<String> {
    if let Some(s) = l.scope(id) {
        return Some(match field {
            Field::Name => s.name.clone(),
            Field::Tag => s.tag.clone(),
            Field::Note => s.note.clone(),
        });
    }
    if let Some(c) = l.component(id) {
        return Some(match field {
            Field::Name => c.name.clone(),
            Field::Tag => c.tag.clone(),
            Field::Note => c.note.clone(),
        });
    }
    l.links.iter().find(|k| k.id == id).filter(|_| field == Field::Name).map(|k| k.label.clone())
}

/// Where element `id` is: a component's scope or a scope's parent; `None` at the top level.
pub fn place_of(l: &Landscape, id: &str) -> Option<String> {
    l.scope(id).and_then(|s| s.parent.clone()).or_else(|| l.component(id).and_then(|c| c.scope.clone()))
}

/// A change the canvas proposes. A creation carries the ids it chose ([`fresh`]) so the canvas
/// can select the new element once the host accepts; an edit names its target by stable id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanvasEdit {
    /// A new element of `kind` in the scope `parent` (`None`: the top level).
    Create {
        /// The new element's [`ElementKind::id`].
        kind: String,
        /// The id it gets: not in use yet.
        id: String,
        /// The name it gets: not blank.
        name: String,
        /// The scope it goes in.
        parent: Option<String>,
    },
    /// A new element and, in one step, a link between it and `anchor`: what a quicklink makes.
    /// `outward`: the link runs from `anchor` to the new element; otherwise into `anchor`.
    CreateLinked {
        /// The new element's [`ElementKind::id`].
        kind: String,
        /// The id it gets: not in use yet.
        id: String,
        /// The name it gets: not blank.
        name: String,
        /// The scope it goes in; `None` is the top level.
        parent: Option<String>,
        /// The new link's [`LinkKind::id`].
        link_kind: String,
        /// The id the link gets: not in use yet, and not `id`.
        link_id: String,
        /// The existing element at the link's other end, by id.
        anchor: String,
        /// Which way the link runs.
        outward: bool,
    },
    /// A link of `link_kind` between two existing elements.
    Connect {
        /// The new link's [`LinkKind::id`].
        link_kind: String,
        /// The id it gets: not in use yet.
        link_id: String,
        /// The element it starts at, by id.
        from: String,
        /// The element it points at, by id; not `from`.
        to: String,
    },
    /// `field` of the element or link `id` set to `value`.
    Set {
        /// The element or link.
        id: String,
        /// What changes; a link has only [`Field::Name`].
        field: Field,
        /// The new text; an element's name cannot be blank.
        value: String,
    },
    /// Element `id` put in the scope `parent` (`None`: the top level).
    Move {
        /// The component or scope.
        id: String,
        /// Where it goes: not itself, nor a scope inside it.
        parent: Option<String>,
    },
    /// Element or link `id` removed; a component takes its links with it, a scope must be empty.
    Delete {
        /// The element or link.
        id: String,
    },
    /// Puts back what a delete removed, at the indices it had: the undo of [`CanvasEdit::Delete`].
    Restore {
        /// (index in [`Landscape::scopes`], scope), ascending.
        scopes: Vec<(usize, Scope)>,
        /// (index in [`Landscape::components`], component), ascending.
        components: Vec<(usize, Component)>,
        /// (index in [`Landscape::links`], link), ascending.
        links: Vec<(usize, Link)>,
    },
}

impl CanvasEdit {
    /// The existing elements it depends on: what goes stale when someone else changes them first.
    pub fn touches(&self) -> Vec<ItemId> {
        match self {
            CanvasEdit::Create { parent, .. } => parent.iter().map(|p| ItemId::Node(p.clone())).collect(),
            CanvasEdit::CreateLinked { parent, anchor, .. } => parent.iter().chain([anchor]).map(|p| ItemId::Node(p.clone())).collect(),
            CanvasEdit::Connect { from, to, .. } => vec![ItemId::Node(from.clone()), ItemId::Node(to.clone())],
            CanvasEdit::Set { id, .. } | CanvasEdit::Delete { id } => vec![ItemId::Node(id.clone())],
            CanvasEdit::Move { id, parent } => std::iter::once(id).chain(parent).map(|p| ItemId::Node(p.clone())).collect(),
            CanvasEdit::Restore { scopes, components, links } => scopes.iter().filter_map(|(_, s)| s.parent.clone()).chain(components.iter().filter_map(|(_, c)| c.scope.clone())).chain(links.iter().flat_map(|(_, k)| [k.from.clone(), k.to.clone()])).map(ItemId::Node).collect(),
        }
    }

    /// The element it creates, if any.
    pub fn created(&self) -> Option<&str> {
        match self {
            CanvasEdit::Create { id, .. } | CanvasEdit::CreateLinked { id, .. } => Some(id),
            // What a restore puts back is selected again: the element, else the link.
            CanvasEdit::Restore { scopes, components, links } => scopes.first().map(|(_, s)| s.id.as_str()).or(components.first().map(|(_, c)| c.id.as_str())).or(links.first().map(|(_, k)| k.id.as_str())),
            _ => None,
        }
    }
}

/// An element's kind in `l`: a scope's or a component's.
pub fn kind_of<'a>(l: &'a Landscape, id: &str) -> Option<&'a str> {
    l.scope(id).map(|s| s.kind.as_str()).or_else(|| l.component(id).map(|c| c.kind.as_str()))
}

fn name_of(l: &Landscape, id: &str) -> String {
    l.scope(id).map(|s| s.name.clone()).or_else(|| l.component(id).map(|c| c.name.clone())).unwrap_or_else(|| id.to_owned())
}

/// The first `prefix-N` no scope, component or link of `l` uses.
pub fn fresh(l: &Landscape, prefix: &str) -> String {
    let used = |id: &str| l.scopes.iter().any(|s| s.id == id) || l.components.iter().any(|c| c.id == id) || l.links.iter().any(|k| k.id == id);
    (1..).map(|n| format!("{prefix}-{n}")).find(|id| !used(id)).unwrap_or_default()
}

/// "Service 3": the kind's name and the first number no element of `l` is called.
pub fn name_for(l: &Landscape, kind: &ElementKind) -> String {
    (1..).map(|n| format!("{} {n}", kind.name)).find(|name| !l.scopes.iter().any(|s| &s.name == name) && !l.components.iter().any(|c| &c.name == name)).unwrap_or_default()
}

impl Metamodel {
    /// The element kind with this id.
    pub fn element(&self, id: &str) -> Option<&ElementKind> {
        self.elements.iter().find(|k| k.id == id)
    }

    /// The link kind with this id.
    pub fn link(&self, id: &str) -> Option<&LinkKind> {
        self.links.iter().find(|k| k.id == id)
    }

    /// Whether a `kind` may be created in `parent` (`None`: the top level), and why not.
    pub fn placeable(&self, l: &Landscape, kind: &str, parent: Option<&str>) -> Result<(), String> {
        let k = self.element(kind).ok_or_else(|| format!("this host has no element kind {kind}"))?;
        let where_ = match parent {
            None => TOP,
            Some(p) => {
                let s = l.scope(p).ok_or_else(|| format!("{} cannot hold elements", name_of(l, p)))?;
                &s.kind
            }
        };
        if k.inside.iter().any(|i| i == where_) {
            return Ok(());
        }
        let place = parent.map_or_else(|| "the top level".to_owned(), |p| name_of(l, p));
        let allowed: Vec<String> = k.inside.iter().map(|i| if i == TOP { "the top level".to_owned() } else { self.element(i).map_or_else(|| i.clone(), |e| format!("a {}", e.name.to_lowercase())) }).collect();
        Err(format!("a {} cannot go in {place}; it goes in {}", k.name.to_lowercase(), allowed.join(" or ")))
    }

    /// Whether a `link` may run from an element of kind `from` to one of kind `to`, and why not.
    pub fn linkable(&self, link: &str, from: &str, to: &str) -> Result<(), String> {
        let k = self.link(link).ok_or_else(|| format!("this host has no link kind {link}"))?;
        let name = |id: &str| self.element(id).map_or_else(|| if id.is_empty() { "an untyped element".to_owned() } else { id.to_owned() }, |e| e.name.to_lowercase());
        if !k.from.iter().any(|f| f == from) {
            return Err(format!("\"{}\" cannot start at a {}", k.name, name(from)));
        }
        if !k.to.iter().any(|t| t == to) {
            return Err(format!("\"{}\" cannot end at a {}", k.name, name(to)));
        }
        Ok(())
    }

    /// Whether `e` is valid against `l`: known kinds, a valid place, valid ends, fresh ids and
    /// a name. A host calls this and then applies its own rules.
    pub fn check(&self, l: &Landscape, e: &CanvasEdit) -> Result<(), String> {
        let taken = |id: &str| id.is_empty() || l.scopes.iter().any(|s| s.id == id) || l.components.iter().any(|c| c.id == id) || l.links.iter().any(|k| k.id == id);
        match e {
            CanvasEdit::Create { kind, id, name, parent } => {
                if taken(id) || name.trim().is_empty() {
                    return Err("a new element needs a fresh id and a name".into());
                }
                self.placeable(l, kind, parent.as_deref())
            }
            CanvasEdit::CreateLinked { kind, id, name, parent, link_kind, link_id, anchor, outward } => {
                if taken(id) || taken(link_id) || id == link_id || name.trim().is_empty() {
                    return Err("a new element and its link need fresh ids and a name".into());
                }
                self.placeable(l, kind, parent.as_deref())?;
                let a = kind_of(l, anchor).ok_or_else(|| format!("there is no element {anchor}"))?;
                if *outward { self.linkable(link_kind, a, kind) } else { self.linkable(link_kind, kind, a) }
            }
            CanvasEdit::Connect { link_kind, link_id, from, to } => {
                if taken(link_id) {
                    return Err("a new link needs a fresh id".into());
                }
                let (Some(a), Some(b)) = (kind_of(l, from), kind_of(l, to)) else { return Err("a link needs two existing elements".into()) };
                if from == to {
                    return Err("an element cannot link to itself".into());
                }
                self.linkable(link_kind, a, b)
            }
            CanvasEdit::Set { id, field, value: v } => {
                let element = kind_of(l, id).is_some();
                let now = value(l, id, *field).ok_or_else(|| if l.links.iter().any(|k| &k.id == id) { "a link has only a label".to_owned() } else { format!("there is no element or link {id}") })?;
                if *field == Field::Name && element && v.trim().is_empty() {
                    return Err("an element needs a name".into());
                }
                if now == *v {
                    return Err(format!("the {} of {} is already that", field.word(), name_of(l, id)));
                }
                Ok(())
            }
            CanvasEdit::Move { id, parent } => {
                let kind = kind_of(l, id).ok_or_else(|| format!("there is no element {id}"))?;
                if place_of(l, id) == *parent {
                    return Err(format!("{} is already there", name_of(l, id)));
                }
                // A scope cannot go into itself or into one of its own scopes.
                let mut up = parent.clone();
                while let Some(p) = up {
                    if &p == id {
                        return Err(format!("{} cannot go inside itself", name_of(l, id)));
                    }
                    up = l.scope(&p).and_then(|s| s.parent.clone());
                }
                self.placeable(l, kind, parent.as_deref())
            }
            CanvasEdit::Restore { scopes, components, links } => {
                let ids: Vec<&str> = scopes.iter().map(|(_, s)| s.id.as_str()).chain(components.iter().map(|(_, c)| c.id.as_str())).chain(links.iter().map(|(_, k)| k.id.as_str())).collect();
                if ids.is_empty() {
                    return Err("there is nothing to restore".into());
                }
                if let Some(id) = ids.iter().find(|id| taken(id)) {
                    return Err(format!("{id} is in use again; it cannot be restored"));
                }
                Ok(())
            }
            CanvasEdit::Delete { id } => {
                if l.links.iter().any(|k| &k.id == id) || l.component(id).is_some() {
                    return Ok(());
                }
                l.scope(id).ok_or_else(|| format!("there is no element or link {id}"))?;
                if l.scopes.iter().any(|s| s.parent.as_deref() == Some(id)) || l.components.iter().any(|c| c.scope.as_deref() == Some(id)) {
                    return Err(format!("{} still holds elements; move or delete them first", name_of(l, id)));
                }
                Ok(())
            }
        }
    }

    /// Applies `e` to `l` if [`Metamodel::check`] allows it; otherwise says why and changes
    /// nothing. New elements carry their kind's tag; new links their kind's name and dash.
    pub fn apply(&self, l: &mut Landscape, e: &CanvasEdit) -> Result<(), String> {
        self.check(l, e)?;
        let add = |l: &mut Landscape, kind: &str, id: &str, name: &str, parent: &Option<String>| {
            let k = self.element(kind).cloned().unwrap_or_default();
            if k.scope {
                l.scopes.push(Scope { id: id.into(), name: name.into(), kind: kind.into(), parent: parent.clone(), tag: k.tag, ..Scope::default() });
            } else {
                l.components.push(Component { id: id.into(), name: name.into(), kind: kind.into(), scope: parent.clone(), tag: k.tag, ..Component::default() });
            }
        };
        let link = |kind: &str, id: &str, from: &str, to: &str| {
            let k = self.link(kind).cloned().unwrap_or_default();
            Link { id: id.into(), kind: kind.into(), from: from.into(), to: to.into(), label: k.name, dashed: k.dashed, focal: false }
        };
        match e {
            CanvasEdit::Create { kind, id, name, parent } => add(l, kind, id, name, parent),
            CanvasEdit::CreateLinked { kind, id, name, parent, link_kind, link_id, anchor, outward } => {
                add(l, kind, id, name, parent);
                let (from, to) = if *outward { (anchor.as_str(), id.as_str()) } else { (id.as_str(), anchor.as_str()) };
                l.links.push(link(link_kind, link_id, from, to));
            }
            CanvasEdit::Connect { link_kind, link_id, from, to } => l.links.push(link(link_kind, link_id, from, to)),
            CanvasEdit::Set { id, field, value } => {
                if let Some(s) = l.scopes.iter_mut().find(|s| &s.id == id) {
                    set(field, &mut s.name, &mut s.tag, &mut s.note, value);
                } else if let Some(c) = l.components.iter_mut().find(|c| &c.id == id) {
                    set(field, &mut c.name, &mut c.tag, &mut c.note, value);
                } else if let Some(k) = l.links.iter_mut().find(|k| &k.id == id) {
                    k.label = value.clone();
                }
            }
            CanvasEdit::Move { id, parent } => {
                if let Some(s) = l.scopes.iter_mut().find(|s| &s.id == id) {
                    s.parent = parent.clone();
                } else if let Some(c) = l.components.iter_mut().find(|c| &c.id == id) {
                    c.scope = parent.clone();
                }
            }
            CanvasEdit::Restore { scopes, components, links } => {
                // Ascending indices, so each lands where it was.
                for (i, x) in scopes {
                    l.scopes.insert((*i).min(l.scopes.len()), x.clone());
                }
                for (i, x) in components {
                    l.components.insert((*i).min(l.components.len()), x.clone());
                }
                for (i, x) in links {
                    l.links.insert((*i).min(l.links.len()), x.clone());
                }
            }
            CanvasEdit::Delete { id } => {
                l.scopes.retain(|s| &s.id != id);
                l.components.retain(|c| &c.id != id);
                l.links.retain(|k| &k.id != id && &k.from != id && &k.to != id);
            }
        }
        Ok(())
    }

    /// Where a new `kind` goes near `context` (a selected element): in it if it is a scope that
    /// may hold one, else in the context's own scope, else at the top level, else in the first
    /// scope of `l` that may hold one. `Err` says why none can.
    pub fn place(&self, l: &Landscape, kind: &str, context: Option<&str>) -> Result<Option<String>, String> {
        let around = context.and_then(|c| if l.scope(c).is_some() { Some(c.to_owned()) } else { l.component(c).and_then(|x| x.scope.clone()) });
        let candidates = around.into_iter().map(Some).chain([None]).chain(l.scopes.iter().map(|s| Some(s.id.clone())));
        let mut first_err = None;
        for p in candidates {
            match self.placeable(l, kind, p.as_deref()) {
                Ok(()) => return Ok(p),
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        Err(first_err.unwrap_or_else(|| format!("this host has no element kind {kind}")))
    }

    /// A title for the log, with names as `l` has them: "Create Service 1 in Services".
    pub fn title(&self, l: &Landscape, e: &CanvasEdit) -> String {
        let kind = |k: &str| self.element(k).map_or_else(|| k.to_owned(), |e| e.name.to_lowercase());
        let link = |k: &str| self.link(k).map_or_else(|| k.to_owned(), |e| e.name.clone());
        let place = |p: &Option<String>| p.as_deref().map_or_else(String::new, |p| format!(" in {}", name_of(l, p)));
        match e {
            CanvasEdit::Create { kind: k, name, parent, .. } => format!("Create {} {name}{}", kind(k), place(parent)),
            CanvasEdit::CreateLinked { kind: k, name, parent, link_kind, anchor, outward, .. } => {
                let (a, b) = if *outward { (name_of(l, anchor), name.clone()) } else { (name.clone(), name_of(l, anchor)) };
                format!("Create {} {name}{} and link {a} \"{}\" {b}", kind(k), place(parent), link(link_kind))
            }
            CanvasEdit::Connect { link_kind, from, to, .. } => format!("Link {} \"{}\" {}", name_of(l, from), link(link_kind), name_of(l, to)),
            CanvasEdit::Set { id, field: Field::Name, value } if kind_of(l, id).is_some() => format!("Rename {} to {value}", name_of(l, id)),
            CanvasEdit::Set { id, field, value } => match l.links.iter().find(|k| &k.id == id) {
                Some(k) => format!("Set the label of the link from {} to {} to \"{value}\"", name_of(l, &k.from), name_of(l, &k.to)),
                None => format!("Set the {} of {} to \"{value}\"", field.word(), name_of(l, id)),
            },
            CanvasEdit::Move { id, parent } => format!("Move {} to {}", name_of(l, id), parent.as_deref().map_or_else(|| "the top level".to_owned(), |p| name_of(l, p))),
            CanvasEdit::Delete { id } => match l.links.iter().find(|k| &k.id == id) {
                Some(k) => format!("Delete the link from {} to {}", name_of(l, &k.from), name_of(l, &k.to)),
                None => match l.links.iter().filter(|k| &k.from == id || &k.to == id).count() {
                    0 => format!("Delete {}", name_of(l, id)),
                    1 => format!("Delete {} and its link", name_of(l, id)),
                    n => format!("Delete {} and its {n} links", name_of(l, id)),
                },
            },
            CanvasEdit::Restore { scopes, components, links } => {
                let names: Vec<&str> = scopes.iter().map(|(_, s)| s.name.as_str()).chain(components.iter().map(|(_, c)| c.name.as_str())).collect();
                match (names.first(), links.len()) {
                    (Some(n), 0) => format!("Restore {n}"),
                    (Some(n), 1) => format!("Restore {n} and its link"),
                    (Some(n), k) => format!("Restore {n} and its {k} links"),
                    (None, _) => links.first().map_or_else(|| "Restore nothing".to_owned(), |(_, k)| format!("Restore the link from {} to {}", name_of(l, &k.from), name_of(l, &k.to))),
                }
            }
        }
    }
}

/// The edit that undoes `e`, judged against `l` before `e` is applied; `None` when `e` would
/// change nothing it can name.
pub fn inverse(l: &Landscape, e: &CanvasEdit) -> Option<CanvasEdit> {
    Some(match e {
        CanvasEdit::Create { id, .. } | CanvasEdit::CreateLinked { id, .. } => CanvasEdit::Delete { id: id.clone() },
        CanvasEdit::Connect { link_id, .. } => CanvasEdit::Delete { id: link_id.clone() },
        CanvasEdit::Set { id, field, .. } => CanvasEdit::Set { id: id.clone(), field: *field, value: value(l, id, *field)? },
        CanvasEdit::Move { id, .. } => {
            kind_of(l, id)?;
            CanvasEdit::Move { id: id.clone(), parent: place_of(l, id) }
        }
        CanvasEdit::Delete { id } => {
            let scopes: Vec<(usize, Scope)> = l.scopes.iter().enumerate().filter(|(_, s)| &s.id == id).map(|(i, s)| (i, s.clone())).collect();
            let components: Vec<(usize, Component)> = l.components.iter().enumerate().filter(|(_, c)| &c.id == id).map(|(i, c)| (i, c.clone())).collect();
            let links: Vec<(usize, Link)> = l.links.iter().enumerate().filter(|(_, k)| &k.id == id || &k.from == id || &k.to == id).map(|(i, k)| (i, k.clone())).collect();
            if scopes.is_empty() && components.is_empty() && links.is_empty() {
                return None;
            }
            CanvasEdit::Restore { scopes, components, links }
        }
        CanvasEdit::Restore { scopes, components, links } => {
            // Undoing a restore deletes it again: the element (its links go with it), else the link.
            let id = scopes.first().map(|(_, s)| &s.id).or(components.first().map(|(_, c)| &c.id)).or(links.first().map(|(_, k)| &k.id))?;
            CanvasEdit::Delete { id: id.clone() }
        }
    })
}

/// Undo as proposals: the inverse of each edit is kept while it waits, and becomes undoable once
/// the host accepts it. Undoing proposes that inverse, which the host may refuse like any other;
/// an undo is not itself undone, so undoing again steps further back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    waiting: BTreeMap<ProposalId, CanvasEdit>,
    /// Most recent last.
    pub undo: Vec<CanvasEdit>,
}

impl History {
    /// `e` was proposed as `id` against `l`.
    pub fn sent(&mut self, id: ProposalId, e: &CanvasEdit, l: &Landscape) {
        if let Some(inv) = inverse(l, e) {
            self.waiting.insert(id, inv);
        }
    }

    /// The host answered proposal `id`: once accepted, its inverse can be undone; refused or stale,
    /// it is dropped.
    pub fn answered(&mut self, id: ProposalId, answer: &HostAnswer) {
        if let (Some(inv), HostAnswer::Accepted { .. }) = (self.waiting.remove(&id), answer) {
            self.undo.push(inv);
        }
    }
}

/// Sets `field` among an element's name, tag and note.
fn set(field: &Field, name: &mut String, tag: &mut String, note: &mut String, value: &str) {
    *match field {
        Field::Name => name,
        Field::Tag => tag,
        Field::Note => note,
    } = value.to_owned();
}

/// One toolbox entry: an element kind, and where a new one would go or why it cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// What it creates.
    pub kind: ElementKind,
    /// The scope a new one would go in (`None`: the top level), or why it cannot be created.
    pub place: Result<Option<String>, String>,
}

/// Every element kind of `m`, in its order, placed for `context` ([`Metamodel::place`]).
pub fn toolbox(m: &Metamodel, l: &Landscape, context: Option<&str>) -> Vec<Tool> {
    m.elements.iter().map(|k| Tool { kind: k.clone(), place: m.place(l, &k.id, context) }).collect()
}

/// One quicklink: a link of `link_kind` between the anchor and either a new element of
/// `target_kind` (placed at `parent`) or the existing element `existing`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quicklink {
    /// The link's [`LinkKind::id`].
    pub link_kind: String,
    /// The other end's [`ElementKind::id`].
    pub target_kind: String,
    /// The link runs from the anchor to the target; otherwise from the target to the anchor.
    pub outward: bool,
    /// For a new element, the scope it goes in; `None` is the top level. Unused when `existing` is
    /// set.
    pub parent: Option<String>,
    /// The existing element's id; `None` creates a new one.
    pub existing: Option<String>,
    /// What a person reads: "calls → new Service", "SQL → Orders database".
    pub label: String,
}

/// Every valid link from or to `anchor`: first those that create a new element (only where one
/// may be placed), then those to existing elements not already joined to it by that link kind.
pub fn quicklinks(m: &Metamodel, l: &Landscape, anchor: &str) -> Vec<Quicklink> {
    let Some(a) = kind_of(l, anchor) else { return Vec::new() };
    let mut new = Vec::new();
    let mut existing = Vec::new();
    for k in &m.links {
        for outward in [true, false] {
            let (here, there) = if outward { (&k.from, &k.to) } else { (&k.to, &k.from) };
            if !here.iter().any(|h| h == a) {
                continue;
            }
            // Outward reads "calls → new Service"; inward "← calls from new Service".
            let arrow = |target: &str| if outward { format!("{} → {target}", k.name) } else { format!("← {} from {target}", k.name) };
            for t in there {
                if let (Some(e), Ok(parent)) = (m.element(t), m.place(l, t, Some(anchor))) {
                    new.push(Quicklink { link_kind: k.id.clone(), target_kind: t.clone(), outward, parent, existing: None, label: arrow(&format!("new {}", e.name)) });
                }
            }
            let ids = l.scopes.iter().map(|s| (s.id.as_str(), s.kind.as_str(), s.name.as_str())).chain(l.components.iter().map(|c| (c.id.as_str(), c.kind.as_str(), c.name.as_str())));
            for (id, kind, name) in ids {
                let (from, to) = if outward { (anchor, id) } else { (id, anchor) };
                let joined = l.links.iter().any(|x| x.kind == k.id && x.from == from && x.to == to);
                if id != anchor && there.iter().any(|t| t == kind) && !joined {
                    existing.push(Quicklink { link_kind: k.id.clone(), target_kind: kind.to_owned(), outward, parent: None, existing: Some(id.to_owned()), label: arrow(name) });
                }
            }
        }
    }
    new.extend(existing);
    new
}

impl Quicklink {
    /// The proposal this quicklink makes from `anchor`, with fresh ids and a fresh name.
    pub fn edit(&self, m: &Metamodel, l: &Landscape, anchor: &str) -> CanvasEdit {
        let link_id = fresh(l, &self.link_kind);
        match &self.existing {
            Some(other) => {
                let (from, to) = if self.outward { (anchor, other.as_str()) } else { (other.as_str(), anchor) };
                CanvasEdit::Connect { link_kind: self.link_kind.clone(), link_id, from: from.into(), to: to.into() }
            }
            None => {
                let kind = m.element(&self.target_kind).cloned().unwrap_or_default();
                let id = fresh(l, &self.target_kind);
                // The element and its link need distinct ids even when the prefixes coincide.
                let link_id = if link_id == id { format!("{link_id}-link") } else { link_id };
                CanvasEdit::CreateLinked { kind: kind.id.clone(), id, name: name_for(l, &kind), parent: self.parent.clone(), link_kind: self.link_kind.clone(), link_id, anchor: anchor.into(), outward: self.outward }
            }
        }
    }
}

/// A reference host: it owns a [`Landscape`], answers each proposal against its metamodel and an
/// extra `rule`, and publishes a revision per accepted edit. A proposal made at an older
/// revision is stale.
#[derive(Clone, Debug)]
pub struct CanvasHost {
    /// The model at `revision`.
    pub landscape: Landscape,
    /// What it checks each edit against.
    pub metamodel: Metamodel,
    /// Starts at 1; one more for each accepted edit.
    pub revision: Revision,
    /// The host's own rule, asked before the metamodel; its `Err` is the reason for a refusal.
    pub rule: fn(&Landscape, &CanvasEdit) -> Result<(), String>,
}

impl CanvasHost {
    /// A host at revision 1.
    pub fn new(landscape: Landscape, metamodel: Metamodel, rule: fn(&Landscape, &CanvasEdit) -> Result<(), String>) -> CanvasHost {
        CanvasHost { landscape, metamodel, revision: Revision(1), rule }
    }

    /// Stale when `at` is older than the current revision, whatever changed since; otherwise applied
    /// as a new revision, or refused with the reason and nothing changed.
    pub fn answer(&mut self, e: &CanvasEdit, at: Revision) -> HostAnswer {
        if at < self.revision {
            return HostAnswer::Stale { current: self.revision };
        }
        let mut next = self.landscape.clone();
        match (self.rule)(&self.landscape, e).and_then(|()| self.metamodel.apply(&mut next, e)).and_then(|()| next.check()) {
            Ok(()) => {
                self.landscape = next;
                self.revision = Revision(self.revision.0 + 1);
                HostAnswer::Accepted { revision: self.revision }
            }
            Err(reason) => HostAnswer::Refused { reason },
        }
    }
}

/// A host with no rules beyond its metamodel.
pub fn no_rule(_: &Landscape, _: &CanvasEdit) -> Result<(), String> {
    Ok(())
}

// ---- Fixture ----

/// The web shop's metamodel: edge, service and data zones at the top level; a client outside
/// any zone, a gateway in an edge zone, services in a service zone, stores in a data zone;
/// clients request gateways, gateways route to services, services call services, and services
/// query (SQL) or index (dashed) stores.
pub fn web_shop_metamodel() -> Metamodel {
    let el = |id: &str, name: &str, scope: bool, inside: &[&str], tag: &str| ElementKind { id: id.into(), name: name.into(), scope, inside: inside.iter().map(|s| s.to_string()).collect(), tag: tag.into() };
    let ln = |id: &str, name: &str, from: &[&str], to: &[&str], dashed: bool| LinkKind { id: id.into(), name: name.into(), from: from.iter().map(|s| s.to_string()).collect(), to: to.iter().map(|s| s.to_string()).collect(), dashed };
    Metamodel {
        elements: vec![
            el("edge-zone", "Edge zone", true, &[TOP], ""),
            el("service-zone", "Service zone", true, &[TOP], ""),
            el("data-zone", "Data zone", true, &[TOP], ""),
            el("client", "Client", false, &[TOP], "client"),
            el("gateway", "Gateway", false, &["edge-zone"], ""),
            el("service", "Service", false, &["service-zone"], ""),
            el("store", "Store", false, &["data-zone"], ""),
        ],
        links: vec![
            ln("request", "HTTPS", &["client"], &["gateway"], false),
            ln("route", "REST", &["gateway"], &["service"], false),
            ln("call", "calls", &["service"], &["service"], false),
            ln("query", "SQL", &["service"], &["store"], false),
            ln("index", "index", &["service"], &["store"], true),
        ],
    }
}

/// The web shop with every element and link typed by [`web_shop_metamodel`].
pub fn typed_web_shop() -> Landscape {
    let mut l = crate::architecture::web_shop();
    for (id, kind) in [("edge", "edge-zone"), ("app", "service-zone"), ("data", "data-zone")] {
        if let Some(s) = l.scopes.iter_mut().find(|s| s.id == id) {
            s.kind = kind.into();
        }
    }
    for c in &mut l.components {
        c.kind = match c.id.as_str() {
            "browser" => "client",
            "gateway" => "gateway",
            "orders" | "catalog" => "service",
            _ => "store",
        }
        .into();
    }
    for k in &mut l.links {
        k.kind = match k.id.as_str() {
            "l1" => "request",
            "l2" | "l3" => "route",
            "l4" => "query",
            _ => "index",
        }
        .into();
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool<'a>(tb: &'a [Tool], kind: &str) -> &'a Result<Option<String>, String> {
        &tb.iter().find(|t| t.kind.id == kind).expect("a tool").place
    }

    #[test]
    fn the_toolbox_offers_only_what_fits_the_context() {
        let (m, l) = (web_shop_metamodel(), typed_web_shop());
        // Nothing selected: zones and clients at the top level; the rest in their first zone.
        let tb = toolbox(&m, &l, None);
        assert_eq!(tool(&tb, "edge-zone"), &Ok(None));
        assert_eq!(tool(&tb, "client"), &Ok(None));
        assert_eq!(tool(&tb, "service"), &Ok(Some("app".into())));
        assert_eq!(tool(&tb, "store"), &Ok(Some("data".into())));
        // The data zone selected: a store goes in it; a service still goes in the service zone.
        let tb = toolbox(&m, &l, Some("data"));
        assert_eq!(tool(&tb, "store"), &Ok(Some("data".into())));
        assert_eq!(tool(&tb, "service"), &Ok(Some("app".into())));
        // With no service zone at all, a service cannot be created anywhere, and says why.
        let mut bare = l.clone();
        bare.scopes.retain(|s| s.id != "app");
        bare.components.retain(|c| c.scope.as_deref() != Some("app"));
        bare.links.retain(|k| bare.components.iter().any(|c| c.id == k.from) && bare.components.iter().any(|c| c.id == k.to));
        assert_eq!(tool(&toolbox(&m, &bare, None), "service"), &Err("a service cannot go in the top level; it goes in a service zone".into()));
    }

    #[test]
    fn quicklinks_offer_only_valid_links_new_or_existing() {
        let (m, l) = (web_shop_metamodel(), typed_web_shop());
        let labels: Vec<String> = quicklinks(&m, &l, "orders").into_iter().map(|q| q.label).collect();
        assert_eq!(
            labels,
            // In the metamodel's link order; the gateway already routes to Orders and Orders
            // already queries its database, so neither is offered again.
            [
                "← REST from new Gateway",
                "calls → new Service",
                "← calls from new Service",
                "SQL → new Store",
                "index → new Store",
                "calls → Catalog service",
                "← calls from Catalog service",
                "SQL → Search index",
                "index → Orders database",
                "index → Search index",
            ]
        );
        // A client has one move: request a gateway, new or the existing one; it is already
        // joined to that one, so only the new one is offered.
        let labels: Vec<String> = quicklinks(&m, &l, "browser").into_iter().map(|q| q.label).collect();
        assert_eq!(labels, ["HTTPS → new Gateway"]);
        // A store starts nothing; a new service may query it, placed in the service zone.
        let q = quicklinks(&m, &l, "db");
        assert!(q.iter().all(|q| !q.outward));
        assert_eq!(q[0].parent.as_deref(), Some("app"));
    }

    #[test]
    fn the_host_accepts_valid_creations_and_refuses_the_rest() {
        let mut h = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
        let at = h.revision;
        let q = quicklinks(&h.metamodel, &h.landscape, "orders").into_iter().find(|q| q.label == "SQL → new Store").unwrap();
        let e = q.edit(&h.metamodel, &h.landscape, "orders");
        assert_eq!(h.metamodel.title(&h.landscape, &e), "Create store Store 1 in Data and link Orders service \"SQL\" Store 1");
        assert_eq!(h.answer(&e, at), HostAnswer::Accepted { revision: Revision(2) });
        let made = h.landscape.component("store-1").expect("the new store");
        assert_eq!((made.scope.as_deref(), made.kind.as_str()), (Some("data"), "store"));
        assert!(h.landscape.links.iter().any(|k| k.from == "orders" && k.to == "store-1" && k.label == "SQL"));
        // Made at the old revision: stale. Then the refusals, each saying why.
        assert_eq!(h.answer(&e, at), HostAnswer::Stale { current: Revision(2) });
        let now = h.revision;
        let refused = [
            (CanvasEdit::Create { kind: "store".into(), id: "x".into(), name: "X".into(), parent: Some("app".into()) }, "a store cannot go in Services; it goes in a data zone"),
            (CanvasEdit::Create { kind: "store".into(), id: "x".into(), name: "X".into(), parent: Some("orders".into()) }, "Orders service cannot hold elements"),
            (CanvasEdit::Create { kind: "robot".into(), id: "x".into(), name: "X".into(), parent: None }, "this host has no element kind robot"),
            (CanvasEdit::Create { kind: "client".into(), id: "orders".into(), name: "X".into(), parent: None }, "a new element needs a fresh id and a name"),
            (CanvasEdit::Connect { link_kind: "query".into(), link_id: "k".into(), from: "db".into(), to: "orders".into() }, "\"SQL\" cannot start at a store"),
            (CanvasEdit::Connect { link_kind: "call".into(), link_id: "k".into(), from: "orders".into(), to: "orders".into() }, "an element cannot link to itself"),
        ];
        for (e, why) in refused {
            assert_eq!(h.answer(&e, now), HostAnswer::Refused { reason: why.into() }, "{e:?}");
        }
        assert_eq!(h.revision, now, "refusals change nothing");
    }

    /// Every element and link is edited by its stable id: set a field, move into another
    /// scope, delete; each title says what in names, and every refusal says why.
    #[test]
    fn the_host_edits_elements_and_links_by_id() {
        let mut h = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
        let m = h.metamodel.clone();
        let ok = |h: &mut CanvasHost, e: CanvasEdit, title: &str| {
            assert_eq!(m.title(&h.landscape, &e), title);
            let at = h.revision;
            assert_eq!(h.answer(&e, at), HostAnswer::Accepted { revision: Revision(at.0 + 1) }, "{e:?}");
        };
        let set = |id: &str, field: Field, v: &str| CanvasEdit::Set { id: id.into(), field, value: v.into() };
        ok(&mut h, set("orders", Field::Name, "Order service"), "Rename Orders service to Order service");
        ok(&mut h, set("orders", Field::Tag, "POD"), "Set the tag of Order service to \"POD\"");
        ok(&mut h, set("app", Field::Note, "k8s"), "Set the note of Services to \"k8s\"");
        ok(&mut h, set("l4", Field::Name, "SQL:5432"), "Set the label of the link from Order service to Orders database to \"SQL:5432\"");
        let c = h.landscape.component("orders").unwrap();
        assert_eq!((c.name.as_str(), c.tag.as_str(), h.landscape.scope("app").unwrap().note.as_str()), ("Order service", "POD", "k8s"));
        assert_eq!(value(&h.landscape, "l4", Field::Name).as_deref(), Some("SQL:5432"));
        ok(&mut h, CanvasEdit::Create { kind: "service-zone".into(), id: "zone2".into(), name: "Back office".into(), parent: None }, "Create service zone Back office");
        ok(&mut h, CanvasEdit::Move { id: "orders".into(), parent: Some("zone2".into()) }, "Move Order service to Back office");
        assert_eq!(place_of(&h.landscape, "orders").as_deref(), Some("zone2"));
        ok(&mut h, CanvasEdit::Delete { id: "l5".into() }, "Delete the link from Catalog service to Search index");
        ok(&mut h, CanvasEdit::Delete { id: "orders".into() }, "Delete Order service and its 2 links");
        assert!(h.landscape.component("orders").is_none() && !h.landscape.links.iter().any(|k| k.from == "orders" || k.to == "orders"));
        ok(&mut h, CanvasEdit::Delete { id: "zone2".into() }, "Delete Back office");
        let now = h.revision;
        let refused = [
            (set("gateway", Field::Name, " "), "an element needs a name"),
            (set("gateway", Field::Name, "API gateway"), "the name of API gateway is already that"),
            (set("l1", Field::Tag, "x"), "a link has only a label"),
            (set("nothing", Field::Name, "x"), "there is no element or link nothing"),
            (CanvasEdit::Move { id: "catalog".into(), parent: Some("data".into()) }, "a service cannot go in Data; it goes in a service zone"),
            (CanvasEdit::Move { id: "catalog".into(), parent: Some("app".into()) }, "Catalog service is already there"),
            (CanvasEdit::Move { id: "app".into(), parent: Some("app".into()) }, "Services cannot go inside itself"),
            (CanvasEdit::Delete { id: "data".into() }, "Data still holds elements; move or delete them first"),
            (CanvasEdit::Delete { id: "nothing".into() }, "there is no element or link nothing"),
        ];
        for (e, why) in refused {
            assert_eq!(h.answer(&e, now), HostAnswer::Refused { reason: why.into() }, "{e:?}");
        }
        assert_eq!(h.revision, now, "refusals change nothing");
    }

    /// Every edit's inverse, proposed after it, puts the landscape back exactly: element and
    /// link order included, so the layout is the same as before.
    #[test]
    fn each_inverse_puts_the_landscape_back() {
        let set = |id: &str, field: Field, v: &str| CanvasEdit::Set { id: id.into(), field, value: v.into() };
        let edits = [
            CanvasEdit::Create { kind: "service-zone".into(), id: "zone2".into(), name: "Back office".into(), parent: None },
            CanvasEdit::Move { id: "catalog".into(), parent: Some("zone2".into()) },
            set("orders", Field::Name, "Order service"),
            set("l4", Field::Name, "SQL:5432"),
            CanvasEdit::Connect { link_kind: "call".into(), link_id: "k9".into(), from: "orders".into(), to: "catalog".into() },
            CanvasEdit::Delete { id: "orders".into() },
            CanvasEdit::Delete { id: "l1".into() },
        ];
        let mut h = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
        let original = h.landscape.clone();
        let mut history = History::default();
        for (i, e) in edits.iter().enumerate() {
            history.sent(ProposalId(i), e, &h.landscape);
            let answer = h.answer(e, h.revision);
            history.answered(ProposalId(i), &answer);
            assert!(matches!(answer, HostAnswer::Accepted { .. }), "{e:?}: {answer:?}");
        }
        assert_eq!(history.undo.len(), edits.len());
        let restore = history.undo.last().unwrap().clone();
        assert_eq!(h.metamodel.title(&h.landscape, &restore), "Restore the link from Browser to API gateway");
        while let Some(inv) = history.undo.pop() {
            let answer = h.answer(&inv, h.revision);
            assert!(matches!(answer, HostAnswer::Accepted { .. }), "{inv:?}: {answer:?}");
        }
        assert_eq!(h.landscape, original, "every undo put the landscape back exactly");
        // A refused edit is not undoable; an id taken again cannot be restored.
        let mut history = History::default();
        history.sent(ProposalId(0), &CanvasEdit::Delete { id: "data".into() }, &h.landscape);
        history.answered(ProposalId(0), &h.answer(&CanvasEdit::Delete { id: "data".into() }, h.revision));
        assert!(history.undo.is_empty());
        let restore = inverse(&h.landscape, &CanvasEdit::Delete { id: "search".into() }).unwrap();
        assert_eq!(h.metamodel.title(&h.landscape, &restore), "Restore Search index and its link");
        assert_eq!(h.answer(&restore, h.revision), HostAnswer::Refused { reason: "search is in use again; it cannot be restored".into() });
    }
}
