//! ArchitectureCanvas creation (DigitalRust #63), renderer-independent. A host describes its
//! [`Metamodel`]: the element kinds it allows, the scope kinds each may be created in, and the
//! link kinds with the element kinds they may join. From it the canvas offers only what is valid:
//! [`toolbox`] says, per element kind, where a new one would go in the current context or why it
//! cannot; [`quicklinks`] lists, from a selected element, every link it may start or end with a
//! new or an existing element. A choice becomes a typed [`CanvasEdit`] proposal; the host checks
//! it ([`Metamodel::check`] plus its own rules), applies it and publishes a new revision, after
//! which the canvas lays the whole figure out again. [`CanvasHost`] is a reference host for the
//! gallery and tests, not part of the widget.

use crate::architecture::{Component, Landscape, Link, Scope};
use crate::edit::{HostAnswer, ItemId, Revision};

/// The top level: where an element kind may be created outside any scope.
pub const TOP: &str = "";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ElementKind {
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkKind {
    pub id: String,
    /// What the link says on the drawing: "calls", "SQL".
    pub name: String,
    /// The element kinds it may start at.
    pub from: Vec<String>,
    /// The element kinds it may end at.
    pub to: Vec<String>,
    pub dashed: bool,
}

/// What a host allows. Nothing here decides an edit: the host answers every proposal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metamodel {
    pub elements: Vec<ElementKind>,
    pub links: Vec<LinkKind>,
}

/// A creation the canvas proposes, with the ids it chose ([`fresh`]) so it can select the new
/// element once the host accepts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanvasEdit {
    /// A new element of `kind` in the scope `parent` (`None`: the top level).
    Create { kind: String, id: String, name: String, parent: Option<String> },
    /// A new element and, in one step, a link between it and `anchor`: what a quicklink makes.
    /// `outward`: the link runs from `anchor` to the new element; otherwise into `anchor`.
    CreateLinked { kind: String, id: String, name: String, parent: Option<String>, link_kind: String, link_id: String, anchor: String, outward: bool },
    /// A link of `link_kind` between two existing elements.
    Connect { link_kind: String, link_id: String, from: String, to: String },
}

impl CanvasEdit {
    /// The existing elements it depends on: what goes stale when someone else changes them first.
    pub fn touches(&self) -> Vec<ItemId> {
        match self {
            CanvasEdit::Create { parent, .. } => parent.iter().map(|p| ItemId::Node(p.clone())).collect(),
            CanvasEdit::CreateLinked { parent, anchor, .. } => parent.iter().chain([anchor]).map(|p| ItemId::Node(p.clone())).collect(),
            CanvasEdit::Connect { from, to, .. } => vec![ItemId::Node(from.clone()), ItemId::Node(to.clone())],
        }
    }

    /// The element it creates, if any.
    pub fn created(&self) -> Option<&str> {
        match self {
            CanvasEdit::Create { id, .. } | CanvasEdit::CreateLinked { id, .. } => Some(id),
            CanvasEdit::Connect { .. } => None,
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
    pub fn element(&self, id: &str) -> Option<&ElementKind> {
        self.elements.iter().find(|k| k.id == id)
    }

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
        }
    }
}

/// One toolbox entry: an element kind, and where a new one would go or why it cannot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub kind: ElementKind,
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
    pub link_kind: String,
    pub target_kind: String,
    /// The link runs from the anchor to the target; otherwise from the target to the anchor.
    pub outward: bool,
    pub parent: Option<String>,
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
    pub landscape: Landscape,
    pub metamodel: Metamodel,
    pub revision: Revision,
    pub rule: fn(&Landscape, &CanvasEdit) -> Result<(), String>,
}

impl CanvasHost {
    pub fn new(landscape: Landscape, metamodel: Metamodel, rule: fn(&Landscape, &CanvasEdit) -> Result<(), String>) -> CanvasHost {
        CanvasHost { landscape, metamodel, revision: Revision(1), rule }
    }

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
}
