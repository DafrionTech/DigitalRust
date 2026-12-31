//! Presentation edits stay local; semantic changes are proposals the host answers.
//!
//! DUK §8 editing. The host owns meaning: moving a node is presentation and stays in this view
//! ([`Moves`]); a semantic change is a typed [`Proposal`] the host validates and answers with a
//! new revision, a refusal, or "stale". Items are tracked by id, because indices change between
//! snapshots and ids do not. [`EditEvent`]s say what happened in plain sentences.

use std::collections::BTreeMap;
use std::fmt;

use digitalrust_view::{ElementId, Point as ViewPoint, ViewId, ViewNodeId};

use crate::canvas::CanvasEdit;
use crate::class::ClassEdit;
use crate::{Edge, EdgeKind, Graph, Item, Layout, Point, Property, node_size};

/// The host's model version. Only the host makes a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(pub u64);

/// The graph as the host published it at `revision`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The host's model version this graph shows.
    pub revision: Revision,
    /// The model at that revision.
    pub graph: Graph,
}

/// An [`Item`] by id, so it survives a new snapshot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemId {
    /// A node, by [`crate::Node::id`].
    Node(String),
    /// An edge, by [`Edge::id`].
    Edge(String),
}

impl ItemId {
    /// `None` when the index is not in `g`.
    pub fn of(item: Item, g: &Graph) -> Option<ItemId> {
        match item {
            Item::Node(i) => g.nodes.get(i).map(|n| ItemId::Node(n.id.clone())),
            Item::Edge(i) => g.edges.get(i).map(|e| ItemId::Edge(e.id.clone())),
        }
    }

    /// `None` when the id is gone from `g`.
    pub fn find(&self, g: &Graph) -> Option<Item> {
        match self {
            ItemId::Node(id) => g.node_index(id).map(Item::Node),
            ItemId::Edge(id) => g.edge_index(id).map(Item::Edge),
        }
    }

    /// The name a person reads; the id when the item is gone.
    fn name(&self, g: &Graph) -> String {
        match self {
            ItemId::Node(id) => node_name(g, id),
            ItemId::Edge(id) => g.edge_index(id).map_or_else(|| id.clone(), |i| g.edges[i].name.clone()),
        }
    }
}

fn node_name(g: &Graph, id: &str) -> String {
    g.node_index(id).map_or_else(|| id.to_owned(), |i| g.nodes[i].name.clone())
}

/// The occurrence of element `id` (of `kind`, in `component`) drawn once in `view` (ADR-023):
/// its IRI `urn:digitalrust:<component>:<kind>:<id>`, its occurrence id derived as Dafrion
/// derives a native diagram's. `None` only for an id no IRI can hold (an empty part).
pub fn occurrence(view: &ViewId, component: &str, kind: &str, id: &str) -> Option<ViewNodeId> {
    ElementId::digitalrust(component, kind, id).and_then(|e| ViewNodeId::of_element(view, &e)).ok()
}

/// Presentation edits: node id → top-left in world points. Never sent to the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves(pub BTreeMap<String, Point>);

impl Moves {
    /// Records the move and returns its event; `None` (and nothing recorded) for an unknown id.
    pub fn move_node(&mut self, g: &Graph, id: &str, to: Point) -> Option<EditEvent> {
        let i = g.node_index(id)?;
        self.0.insert(id.to_owned(), to);
        Some(EditEvent::Moved { name: g.nodes[i].name.clone(), to })
    }

    /// The pins as a view state holds them: by occurrence ([`occurrence`]) of each moved id.
    pub fn pins(&self, view: &ViewId, component: &str, kind: &str) -> BTreeMap<ViewNodeId, ViewPoint> {
        self.0.iter().filter_map(|(id, p)| Some((occurrence(view, component, kind, id)?, ViewPoint::new(f64::from(p.x), f64::from(p.y)).ok()?))).collect()
    }

    /// Takes the pins of `ids`' occurrences from a view state's `pins`; pins of anything else
    /// (another view, an element no longer here) are skipped. Returns how many it took.
    pub fn load_pins<'a>(&mut self, pins: &BTreeMap<ViewNodeId, ViewPoint>, ids: impl IntoIterator<Item = &'a str>, view: &ViewId, component: &str, kind: &str) -> usize {
        let mut taken = 0;
        for id in ids {
            if let Some(p) = occurrence(view, component, kind, id).and_then(|at| pins.get(&at)) {
                self.0.insert(id.to_owned(), Point { x: p.x() as f32, y: p.y() as f32 });
                taken += 1;
            }
        }
        taken
    }

    /// Places moved nodes, re-ports every edge touching one (parallel edges stay side by side)
    /// and recomputes the bounds. Moves of ids no longer in `g` are ignored, so they outlive a
    /// snapshot harmlessly.
    pub fn apply(&self, g: &Graph, l: &mut Layout) {
        let mut moved = vec![false; l.nodes.len()];
        for (id, p) in &self.0 {
            if let Some(i) = g.node_index(id).filter(|&i| i < l.nodes.len()) {
                (l.nodes[i].x, l.nodes[i].y) = (p.x, p.y);
                moved[i] = true;
            }
        }
        for ((e, ends), lane) in g.edges.iter().zip(l.edges.iter_mut()).zip(crate::lanes(g)) {
            if let (Some(&a), Some(&b)) = (l.nodes.get(e.from), l.nodes.get(e.to))
                && (moved[e.from] || moved[e.to])
            {
                *ends = crate::line(&a, &b, lane);
            }
        }
        l.bounds = l.nodes.iter().skip(1).fold(l.nodes.first().copied().unwrap_or_default(), |b, r| b.union(r));
    }
}

/// A semantic change, by id. The host decides whether it happens.
#[derive(Clone, Debug, PartialEq)]
pub enum Proposal {
    /// Gives a node or an edge another name; its id stays.
    Rename {
        /// What is renamed.
        item: ItemId,
        /// The new name.
        to: String,
    },
    /// Adds an edge between two nodes. The host chooses its id.
    Connect {
        /// The id of the node it starts at.
        from: String,
        /// The id of the node it points at.
        to: String,
        /// What the edge means.
        kind: EdgeKind,
        /// The edge's name.
        name: String,
    },
    /// Removes a node with every edge touching it, or one edge.
    Delete {
        /// What is removed.
        item: ItemId,
    },
    /// A class-model change (#59); `title` is written by the editor, which knows the members.
    Class {
        /// The change.
        edit: ClassEdit,
        /// What a person reads for it.
        title: String,
    },
    /// An ArchitectureCanvas creation (#63); `title` is written by the canvas, which knows the
    /// host's metamodel.
    Canvas {
        /// The change.
        edit: CanvasEdit,
        /// What a person reads for it.
        title: String,
    },
}

impl Proposal {
    /// "Rename Router to Dispatcher", with names as `g` has them.
    pub fn title(&self, g: &Graph) -> String {
        match self {
            Proposal::Rename { item, to } => format!("Rename {} to {to}", item.name(g)),
            Proposal::Connect { from, to, .. } => format!("Connect {} to {}", node_name(g, from), node_name(g, to)),
            Proposal::Delete { item } => format!("Delete {}", item.name(g)),
            Proposal::Class { title, .. } | Proposal::Canvas { title, .. } => title.clone(),
        }
    }

    fn touches(&self) -> Vec<ItemId> {
        match self {
            Proposal::Rename { item, .. } | Proposal::Delete { item } => vec![item.clone()],
            Proposal::Connect { from, to, .. } => vec![ItemId::Node(from.clone()), ItemId::Node(to.clone())],
            Proposal::Class { edit, .. } => edit.touches(),
            Proposal::Canvas { edit, .. } => edit.touches(),
        }
    }
}

/// The host's answer to one [`Proposal`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostAnswer {
    /// Applied and published.
    Accepted {
        /// The model's new revision.
        revision: Revision,
    },
    /// Not applied; the model is as it was.
    Refused {
        /// Why, in words a person reads.
        reason: String,
    },
    /// The proposal was made against an older model; nothing changed.
    Stale {
        /// The model's revision now.
        current: Revision,
    },
}

/// A proposal's index in [`Proposals::entries`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProposalId(pub usize);

/// One proposal and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What was proposed.
    pub proposal: Proposal,
    /// The revision it was made against.
    pub at: Revision,
    /// Captured when proposed, so the log still reads right after a rename or delete lands.
    pub title: String,
    /// `None` while waiting for the host.
    pub answer: Option<HostAnswer>,
}

/// Why [`Proposals::answer`] recorded nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    /// There is no proposal with this id.
    UnknownProposal(ProposalId),
    /// Already answered, or marked stale locally by [`refresh`].
    AlreadyAnswered(ProposalId),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::UnknownProposal(ProposalId(i)) => write!(f, "no proposal {i}"),
            EditError::AlreadyAnswered(ProposalId(i)) => write!(f, "proposal {i} is already answered"),
        }
    }
}

impl std::error::Error for EditError {}

/// What the gallery's "Edit events" panel lists.
#[derive(Clone, Debug, PartialEq)]
pub enum EditEvent {
    /// A node was moved in this view; no proposal was made.
    Moved {
        /// The node's name.
        name: String,
        /// Its new top-left corner, in world points.
        to: Point,
    },
    /// A proposal was made.
    Sent {
        /// The proposal's title.
        title: String,
        /// The revision it was made against.
        at: Revision,
    },
    /// The host answered a proposal, or [`refresh`] marked it stale.
    Answered {
        /// The proposal's title.
        title: String,
        /// What the answer was.
        answer: HostAnswer,
    },
    /// The model moved on while proposals were waiting.
    Refreshed {
        /// The revision the view moved to.
        revision: Revision,
    },
}

impl EditEvent {
    /// The event as sentences a person reads.
    pub fn describe(&self) -> String {
        match self {
            EditEvent::Moved { name, to } => format!("Moved {name} to ({:.0}, {:.0}). Kept in this view. Not sent to the host.", to.x, to.y),
            EditEvent::Sent { title, at } => format!("{title}. Sent at revision {}. Waiting for the host.", at.0),
            EditEvent::Answered { title, answer } => match answer {
                HostAnswer::Accepted { revision } => format!("{title}. Committed as revision {}.", revision.0),
                HostAnswer::Refused { reason } => format!("{title}. Refused: {}. Nothing changed.", reason.trim_end_matches('.')),
                HostAnswer::Stale { current } => format!("{title}. Stale: the model is at revision {}. Nothing changed.", current.0),
            },
            EditEvent::Refreshed { revision } => format!("The model moved to revision {} while you edited.", revision.0),
        }
    }
}

/// Proposals in the order made, with the event log they write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposals {
    /// In the order made; a [`ProposalId`] is the index.
    pub entries: Vec<Entry>,
    /// What happened, oldest first. A move is in it only when the caller adds the event
    /// [`Moves::move_node`] returned.
    pub log: Vec<EditEvent>,
}

impl Proposals {
    /// Queues `p` against `on`: its revision is what staleness is judged by, its graph names
    /// the items in the log.
    pub fn propose(&mut self, p: Proposal, on: &Snapshot) -> ProposalId {
        let title = p.title(&on.graph);
        self.log.push(EditEvent::Sent { title: title.clone(), at: on.revision });
        self.entries.push(Entry { proposal: p, at: on.revision, title, answer: None });
        ProposalId(self.entries.len() - 1)
    }

    /// Records and logs the host's answer to `id`. Changes nothing for an unknown id or one already
    /// answered.
    pub fn answer(&mut self, id: ProposalId, answer: HostAnswer) -> Result<(), EditError> {
        let e = self.entries.get_mut(id.0).ok_or(EditError::UnknownProposal(id))?;
        if e.answer.is_some() {
            return Err(EditError::AlreadyAnswered(id));
        }
        self.log.push(EditEvent::Answered { title: e.title.clone(), answer: answer.clone() });
        e.answer = Some(answer);
        Ok(())
    }

    /// The proposal with this id.
    pub fn get(&self, id: ProposalId) -> Option<&Entry> {
        self.entries.get(id.0)
    }

    /// The proposals without an answer, in the order made.
    pub fn waiting(&self) -> impl Iterator<Item = (ProposalId, &Entry)> {
        self.entries.iter().enumerate().filter(|(_, e)| e.answer.is_none()).map(|(i, e)| (ProposalId(i), e))
    }
}

/// Whether `id` was removed or changed between `old` and `new`: a node's name, note or class
/// box; an edge's name, kind, ends or endpoints.
fn changed(id: &ItemId, old: &Graph, new: &Graph) -> bool {
    match (id.find(old), id.find(new)) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(Item::Node(a)), Some(Item::Node(b))) => {
            let (na, nb) = (&old.nodes[a], &new.nodes[b]);
            na.name != nb.name || na.note != nb.note || na.class != nb.class
        }
        (Some(Item::Edge(a)), Some(Item::Edge(b))) => {
            let (ea, eb) = (&old.edges[a], &new.edges[b]);
            let ends = |g: &Graph, from: usize, to: usize| (g.nodes.get(from).map(|n| n.id.clone()), g.nodes.get(to).map(|n| n.id.clone()));
            ea.name != eb.name || ea.kind != eb.kind || ea.ends != eb.ends || ends(old, ea.from, ea.to) != ends(new, eb.from, eb.to)
        }
        _ => true,
    }
}

/// Moves to a new snapshot: the selection follows its ids (vanished items dropped, order kept),
/// and waiting proposals made at an older revision whose items were removed or changed go stale.
pub fn refresh(old: &Graph, new: &Snapshot, items: &[Item], proposals: &mut Proposals) -> Vec<Item> {
    let kept = items.iter().filter_map(|&i| ItemId::of(i, old)?.find(&new.graph)).collect();
    let stale: Vec<usize> = proposals
        .waiting()
        .filter(|(_, e)| e.at < new.revision && e.proposal.touches().iter().any(|id| changed(id, old, &new.graph)))
        .map(|(id, _)| id.0)
        .collect();
    if !stale.is_empty() {
        proposals.log.push(EditEvent::Refreshed { revision: new.revision });
    }
    let answer = HostAnswer::Stale { current: new.revision };
    for i in stale {
        let e = &mut proposals.entries[i];
        proposals.log.push(EditEvent::Answered { title: e.title.clone(), answer: answer.clone() });
        e.answer = Some(answer.clone());
    }
    kept
}

// ---- A reference graph host ----


/// Whether `goal` is reachable from `start` along links (a node reaches itself).
fn reaches(g: &Graph, start: usize, goal: usize) -> bool {
    let (mut seen, mut stack) = (vec![false; g.nodes.len()], vec![start]);
    while let Some(i) = stack.pop() {
        if i == goal {
            return true;
        }
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        stack.extend(g.edges.iter().filter(|e| e.kind == EdgeKind::Link && e.from == i).map(|e| e.to));
    }
    false
}

/// `p` applied to `g`, or why not. New edges are named after the revision they make, so ids
/// stay unique.
pub fn apply(g: &mut Graph, p: &Proposal, at: Revision) -> Result<(), String> {
    let gone = || "it is no longer there".to_owned();
    match p {
        Proposal::Rename { item, to } => {
            let to = to.trim();
            if to.is_empty() {
                return Err("a name cannot be empty".into());
            }
            match item.find(g).ok_or_else(gone)? {
                Item::Node(i) => (g.nodes[i].name, g.nodes[i].size) = (to.to_owned(), node_size(to)),
                Item::Edge(i) => g.edges[i].name = to.to_owned(),
            }
        }
        Proposal::Delete { item } => match item.find(g).ok_or_else(gone)? {
            Item::Node(i) => {
                g.nodes.remove(i);
                g.edges.retain(|e| e.from != i && e.to != i);
                for e in &mut g.edges {
                    e.from -= usize::from(e.from > i);
                    e.to -= usize::from(e.to > i);
                }
            }
            Item::Edge(i) => {
                g.edges.remove(i);
            }
        },
        Proposal::Connect { from, to, kind, name } => {
            let (a, b) = (g.node_index(from).ok_or_else(gone)?, g.node_index(to).ok_or_else(gone)?);
            if *kind == EdgeKind::Link && reaches(g, b, a) {
                return Err("a cycle is not allowed here".into());
            }
            let id = format!("e-r{}", at.0);
            let properties = vec![Property { name: "Stable id", value: id.clone() }, Property { name: "Kind", value: kind.word().to_owned() }];
            g.edges.push(Edge { id, from: a, to: b, kind: *kind, name: name.clone(), ends: None, properties });
        }
        Proposal::Class { .. } => return Err("this graph has no classes".into()),
        Proposal::Canvas { .. } => return Err("this graph is not an architecture canvas".into()),
    }
    Ok(())
}

/// A reference host in memory, for galleries and tests: it owns a generic graph, validates
/// proposals and publishes revisions. Links must stay acyclic.
pub struct GraphHost {
    /// The model now.
    pub current: Snapshot,
    /// Every earlier snapshot, to judge a proposal made against one.
    pub past: Vec<Snapshot>,
}

impl GraphHost {
    /// A host at revision 1.
    pub fn new(graph: Graph) -> GraphHost {
        GraphHost { current: Snapshot { revision: Revision(1), graph }, past: Vec::new() }
    }

    fn publish(&mut self, graph: Graph) {
        let next = Snapshot { revision: Revision(self.current.revision.0 + 1), graph };
        self.past.push(std::mem::replace(&mut self.current, next));
    }

    /// Stale when the revision is unknown or an item `p` touches changed since then (the view's
    /// own [`refresh`] rule); otherwise applied as a new revision, or refused with the reason.
    pub fn answer(&mut self, p: &Proposal, at: Revision) -> HostAnswer {
        let current = self.current.revision;
        let stale = match std::iter::once(&self.current).chain(&self.past).find(|s| s.revision == at) {
            None => true,
            Some(then) => {
                let mut probe = Proposals::default();
                probe.propose(p.clone(), then);
                refresh(&then.graph, &self.current, &[], &mut probe);
                probe.waiting().next().is_none()
            }
        };
        if stale {
            return HostAnswer::Stale { current };
        }
        let mut g = self.current.graph.clone();
        let next = Revision(current.0 + 1);
        match apply(&mut g, p, next) {
            Ok(()) => {
                self.publish(g);
                HostAnswer::Accepted { revision: next }
            }
            Err(reason) => HostAnswer::Refused { reason },
        }
    }

    /// Someone else renames node `id`; `false` when there is no such node.
    pub fn rename_elsewhere(&mut self, id: &str) -> bool {
        let mut g = self.current.graph.clone();
        let Some(i) = g.node_index(id) else { return false };
        let name = format!("{} (renamed)", g.nodes[i].name);
        (g.nodes[i].size, g.nodes[i].name) = (node_size(&name), name);
        self.publish(g);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edge, Node, layout, pt};

    fn node(id: &str, name: &str) -> Node {
        Node { id: id.into(), name: name.into(), note: String::new(), size: (100.0, 40.0), properties: Vec::new(), class: None }
    }

    fn edge(id: &str, from: usize, to: usize) -> Edge {
        Edge { id: id.into(), from, to, kind: EdgeKind::Link, name: id.into(), ends: None, properties: Vec::new() }
    }

    /// Router → Parser → Store, Router → Cache.
    fn graph() -> Graph {
        Graph {
            nodes: vec![node("r", "Router"), node("p", "Parser"), node("s", "Store"), node("c", "Cache")],
            edges: vec![edge("rp", 0, 1), edge("ps", 1, 2), edge("rc", 0, 3)],
        }
    }

    fn snap(rev: u64, graph: Graph) -> Snapshot {
        Snapshot { revision: Revision(rev), graph }
    }

    #[test]
    fn a_move_changes_the_layout_and_proposes_nothing() {
        let g = graph();
        let mut l = layout(&g);
        let before = l.clone();
        let (mut moves, proposals) = (Moves::default(), Proposals::default());
        let ev = moves.move_node(&g, "c", pt(420.0, 452.0)).expect("a known node");
        assert_eq!(ev.describe(), "Moved Cache to (420, 452). Kept in this view. Not sent to the host.");
        assert!(moves.move_node(&g, "gone", pt(0.0, 0.0)).is_none());
        moves.apply(&g, &mut l);
        assert_eq!((l.nodes[3].x, l.nodes[3].y), (420.0, 452.0));
        assert_eq!(l.edges[2], [l.nodes[0].port(l.nodes[3].center()), l.nodes[3].port(l.nodes[0].center())]);
        assert_eq!(l.edges[0], before.edges[0], "an edge not touching the moved node keeps its ends");
        assert!(l.bounds.contains(pt(520.0, 492.0)));
        assert_eq!(proposals.waiting().count(), 0);
    }

    /// Between two lines, wherever they are closest: 0 when one lies on the other or they cross.
    fn gap(a: [Point; 2], b: [Point; 2]) -> f32 {
        let at = |[p, q]: [Point; 2], t: f32| pt(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t);
        (0..=20).map(|i| crate::distance_to_segment(at(a, i as f32 / 20.0), b[0], b[1])).fold(f32::INFINITY, f32::min)
    }

    /// Two edges from Router to Parser and one back, in every order.
    fn parallel() -> Vec<Graph> {
        let (one, two, back) = (edge("one", 0, 1), edge("two", 0, 1), edge("back", 1, 0));
        let orders = [[&one, &two, &back], [&one, &back, &two], [&back, &one, &two]];
        orders.into_iter().map(|o| Graph { edges: o.into_iter().cloned().collect(), ..graph() }).collect()
    }

    fn assert_apart(l: &Layout, when: &str) {
        for (i, a) in l.edges.iter().enumerate() {
            for b in &l.edges[..i] {
                let d = gap(*a, *b);
                assert!(d > 12.0, "{when}: {a:?} and {b:?} are {d} apart");
            }
        }
    }

    #[test]
    fn edges_that_point_opposite_ways_are_drawn_apart() {
        for g in parallel() {
            assert_apart(&layout(&g), "laid out");
        }
    }

    #[test]
    fn parallel_edges_stay_apart_when_a_node_moves() {
        for g in parallel() {
            for (id, to) in [("p", pt(420.0, 300.0)), ("p", pt(-300.0, 0.0)), ("r", pt(0.0, 500.0))] {
                let mut l = layout(&g);
                let mut moves = Moves::default();
                moves.move_node(&g, id, to).expect("a known node");
                moves.apply(&g, &mut l);
                assert_apart(&l, "moved");
            }
        }
    }

    #[test]
    fn a_move_to_where_a_node_is_changes_no_edge() {
        for g in parallel() {
            let before = layout(&g);
            let mut l = before.clone();
            let mut moves = Moves::default();
            moves.move_node(&g, "p", pt(before.nodes[1].x, before.nodes[1].y)).expect("a known node");
            moves.apply(&g, &mut l);
            assert_eq!(l, before);
        }
    }

    #[test]
    fn answers_update_state_and_log() {
        let s = snap(14, graph());
        let mut q = Proposals::default();
        let rename = q.propose(Proposal::Rename { item: ItemId::Node("r".into()), to: "Dispatcher".into() }, &s);
        let connect = q.propose(Proposal::Connect { from: "p".into(), to: "s".into(), kind: EdgeKind::Link, name: "writes".into() }, &s);
        let cycle = q.propose(Proposal::Connect { from: "s".into(), to: "r".into(), kind: EdgeKind::Link, name: "back".into() }, &s);
        assert_eq!(q.log[0].describe(), "Rename Router to Dispatcher. Sent at revision 14. Waiting for the host.");
        assert_eq!(q.waiting().count(), 3);

        q.answer(connect, HostAnswer::Accepted { revision: Revision(15) }).expect("first answer");
        q.answer(cycle, HostAnswer::Refused { reason: "a cycle is not allowed here".into() }).expect("first answer");
        q.answer(rename, HostAnswer::Stale { current: Revision(15) }).expect("first answer");
        assert_eq!(q.get(connect).and_then(|e| e.answer.clone()), Some(HostAnswer::Accepted { revision: Revision(15) }));
        assert_eq!(q.waiting().count(), 0);
        let said: Vec<String> = q.log[3..].iter().map(EditEvent::describe).collect();
        assert_eq!(said, [
            "Connect Parser to Store. Committed as revision 15.",
            "Connect Store to Router. Refused: a cycle is not allowed here. Nothing changed.",
            "Rename Router to Dispatcher. Stale: the model is at revision 15. Nothing changed.",
        ]);

        assert_eq!(q.answer(connect, HostAnswer::Refused { reason: "late".into() }), Err(EditError::AlreadyAnswered(connect)));
        assert_eq!(q.answer(ProposalId(9), HostAnswer::Refused { reason: "x".into() }), Err(EditError::UnknownProposal(ProposalId(9))));
        assert_eq!(q.log.len(), 6, "a rejected answer logs nothing");
    }

    #[test]
    fn refresh_follows_ids_and_marks_touching_proposals_stale() {
        let old = graph();
        let s14 = snap(14, old.clone());
        let mut q = Proposals::default();
        let on_cache = q.propose(Proposal::Rename { item: ItemId::Node("c".into()), to: "Memo".into() }, &s14);
        let on_parser = q.propose(Proposal::Connect { from: "p".into(), to: "s".into(), kind: EdgeKind::Link, name: "w".into() }, &s14);
        // Revision 15: Cache removed, nodes reordered (Store first), so every index shifts.
        let new = Graph { nodes: vec![node("s", "Store"), node("r", "Router"), node("p", "Parser")], edges: vec![edge("ps", 2, 0), edge("rp", 1, 2)] };
        let s15 = snap(15, new);
        let selected = [Item::Node(2), Item::Node(3), Item::Edge(1), Item::Edge(2)];
        let kept = refresh(&old, &s15, &selected, &mut q);
        assert_eq!(kept, [Item::Node(0), Item::Edge(0)], "Store and ps follow their ids; Cache and rc are gone");
        assert_eq!(q.get(on_cache).and_then(|e| e.answer.clone()), Some(HostAnswer::Stale { current: Revision(15) }));
        assert_eq!(q.waiting().map(|(id, _)| id).collect::<Vec<_>>(), [on_parser]);
        assert_eq!(q.log[2].describe(), "The model moved to revision 15 while you edited.");
        assert_eq!(q.log[3].describe(), "Rename Cache to Memo. Stale: the model is at revision 15. Nothing changed.");
    }

    /// What a host saves and exports: the same bytes whatever order the moves were made in, and the
    /// saved layout, read back, lays out the same.
    #[test]
    fn a_saved_layout_and_its_drawing_are_the_same_bytes_every_time() {
        use digitalrust_view::{DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramViewState, DiagramViewStateFields};
        let g = crate::fixtures::small();
        let view = ViewId::new("urn:digitalrust:test:diagram:small").expect("a view id");
        let to = [("n-01", pt(10.5, -20.0)), ("n-04", pt(300.0, 40.25)), ("n-06", pt(-7.0, 90.0))];
        let made = |order: &[usize]| {
            let mut m = Moves::default();
            for &i in order {
                m.move_node(&g, to[i].0, to[i].1).expect("a known node");
            }
            m
        };
        let json = |m: &Moves| {
            let fields = DiagramViewStateFields { schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION, pins: m.pins(&view, "test", "Node"), collapsed: Default::default(), hidden: Default::default() };
            serde_json::to_string(&DiagramViewState::new(fields).expect("within limits")).expect("serializes")
        };
        let drawn = |m: &Moves| {
            let mut l = layout(&g);
            m.apply(&g, &mut l);
            crate::class::svg(&g, &l, &crate::labels(&g, &l))
        };
        let (a, b) = (made(&[0, 1, 2]), made(&[2, 0, 1]));
        assert_eq!(json(&a), json(&b));
        assert_eq!(drawn(&a), drawn(&b));

        let state: DiagramViewState = serde_json::from_str(&json(&a)).expect("reads back");
        let mut again = Moves::default();
        assert_eq!(again.load_pins(state.pins(), g.nodes.iter().map(|n| n.id.as_str()), &view, "test", "Node"), 3);
        assert_eq!(again, a);
        assert_eq!(json(&again), json(&a));
        assert_eq!(drawn(&again), drawn(&a));
    }

    #[test]
    fn a_renamed_node_makes_a_waiting_proposal_stale() {
        let old = graph();
        let mut q = Proposals::default();
        let id = q.propose(Proposal::Delete { item: ItemId::Node("r".into()) }, &snap(3, old.clone()));
        let mut new = old.clone();
        new.nodes[0].name = "Dispatcher".into();
        refresh(&old, &snap(4, new), &[], &mut q);
        assert!(q.get(id).is_some_and(|e| matches!(e.answer, Some(HostAnswer::Stale { .. }))));
    }
}
