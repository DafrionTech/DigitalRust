//! SemanticCompass: one focused node and what it is related to, by direction (#60).
//!
//! DigitalRust #60: the renderer-independent half. The focus stays in the middle; its neighbours
//! stand above, below, left and right of it in the [`Group`]s the host describes. A group says
//! which relationships it takes, which way, to nodes of which role, how many hops deep, and what
//! it is called. Nothing here knows what a relationship means.
//!
//! Placement depends only on the snapshot, the groups and the view's own choices (filter, pins,
//! expanded groups), never on the order of the nodes: [`canonical`] gives the same text each time.
//!
//! Moving about writes nothing. [`Compass`] never changes its [`Snapshot`]; what a person did is a
//! list of [`CompassEvent`]s for the host ([`Compass::take_events`]). Only the two explicit
//! gestures, [`Compass::connect`] and [`Compass::edit`], ask for a change, only where the host
//! switched them on, and the host answers with a new snapshot ([`Compass::load`]) or not at all.
//!
//! ```
//! use dionysus_visualization::compass::{Compass, by_relationship, papers};
//! use dionysus_visualization::edit::{Revision, Snapshot};
//!
//! let snapshot = Snapshot { revision: Revision(1), graph: papers() };
//! let mut compass = Compass::new(snapshot, by_relationship(), "survey").expect("the fixture has it");
//! assert!(compass.recentre("layered"));
//! assert!(compass.back());
//! assert_eq!(compass.focus(), "survey");
//! ```

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write;

use crate::edit::{ItemId, Proposal, Revision, Snapshot};
use crate::impact::Direction;
use crate::select::Dir;
use crate::{Edge, EdgeKind, EdgeLabel, Graph, Item, Layout, Node, Property, Rect, labels, node_size, route};

/// How many neighbours a group shows per hop before the rest wait behind its heading.
pub const LIMIT: usize = 6;
/// World points between the focus and a group, and between two groups.
pub const GROUP_GAP: f32 = 56.0;
/// World points between two nodes of a group.
const CELL_GAP: f32 = 12.0;
/// World points between a group's edge and its nodes.
const PAD: f32 = 12.0;
/// The height of a group's heading.
const HEADING: f32 = 24.0;

/// Which relationships a [`Group`] takes, seen from the node they are followed from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// The relationship's name ([`Edge::name`]); `None` takes every relationship.
    pub relationship: Option<String>,
    /// Outbound along the edge, inbound against it, or both.
    pub way: Direction,
    /// The role of the node at the other end ([`Node::note`]); `None` takes every role.
    pub role: Option<String>,
}

impl Rule {
    fn takes(&self, e: &Edge, outbound: bool, other: &Node) -> bool {
        let way = match self.way {
            Direction::Both => true,
            Direction::Outbound => outbound,
            Direction::Inbound => !outbound,
        };
        way && self.relationship.as_ref().is_none_or(|r| *r == e.name) && self.role.as_ref().is_none_or(|r| *r == other.note)
    }
}

/// One direction of the compass, as the host describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// Stable and unique among the groups: an expanded group stays expanded by it.
    pub key: String,
    /// The heading, such as "Cited by".
    pub label: String,
    /// Where it stands. Groups on one side stand next to each other, in the host's order.
    pub side: Dir,
    /// How many hops its rules are followed; 0 is read as 1.
    pub depth: usize,
    /// Which of the renderer's tones it is drawn in. The heading says the same in words.
    pub tone: usize,
    /// What it takes: a relationship any of these admits.
    pub rules: Vec<Rule>,
}

/// What a person did, for the host and for other widgets.
#[derive(Clone, Debug, PartialEq)]
pub enum CompassEvent {
    /// Another item is selected, or none.
    Selected(Option<ItemId>),
    /// Another node is the focus.
    Recentred {
        /// The focus before.
        from: String,
        /// The focus now.
        to: String,
    },
    /// Open this item where the host shows such things.
    Open(ItemId),
    /// Show this item's details.
    Inspect(ItemId),
    /// A person asks to edit this item. The host opens its editor, or not.
    Edit(ItemId),
    /// A proposed change, to answer as the host answers any other.
    Proposed {
        /// The change.
        proposal: Box<Proposal>,
        /// The revision it was made against.
        at: Revision,
    },
}

/// A [`Group`] that has something to show, where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Index into the host's groups.
    pub group: usize,
    /// The whole area, in world points.
    pub panel: Rect,
    /// The heading, inside the area.
    pub heading: Rect,
    /// The heading's words: the label, how many are shown and what a press on it does.
    pub title: String,
    /// The nodes shown, nearest hop first, as indices into [`Frame::graph`].
    pub members: Vec<usize>,
    /// How many it holds, shown or not. What lies behind a node that is not shown is not counted.
    pub found: usize,
    /// Every neighbour is shown because a person asked for it.
    pub expanded: bool,
}

impl Placed {
    /// Whether some neighbours wait behind the heading.
    pub fn overflows(&self) -> bool {
        self.found > self.members.len()
    }
}

/// The compass as drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The nodes shown, the focus first, and the relationships followed between them.
    pub graph: Graph,
    /// Where they are; the focus is centred on the origin.
    pub layout: Layout,
    /// Every relationship's name, placed. A view shows those it needs.
    pub labels: Vec<EdgeLabel>,
    /// Each node's distance from the focus, by its index in `graph`.
    pub hops: Vec<usize>,
    /// The groups that hold something, in the host's order.
    pub groups: Vec<Placed>,
    /// Relationships of the focus that no group takes, so that none is left out unsaid.
    pub ungrouped: usize,
}

impl Frame {
    /// The group node `i` stands in; `None` for the focus.
    pub fn group_of(&self, i: usize) -> Option<&Placed> {
        self.groups.iter().find(|p| p.members.contains(&i))
    }
}

/// The compass: a host's snapshot, the host's groups, and where a person is in it.
#[derive(Clone, Debug)]
pub struct Compass {
    shown: Snapshot,
    groups: Vec<Group>,
    focus: String,
    back: Vec<String>,
    forward: Vec<String>,
    hidden: BTreeSet<String>,
    expanded: BTreeSet<String>,
    pins: Vec<String>,
    limit: usize,
    selected: Option<ItemId>,
    connecting: Option<String>,
    events: Vec<CompassEvent>,
    frame: Frame,
    /// The relationship a connect gesture proposes; `None` offers no such gesture.
    pub connect_as: Option<(EdgeKind, String)>,
    /// Whether the edit gesture is offered.
    pub editable: bool,
}

impl Compass {
    /// `snapshot` seen from the node `focus`, read-only; `None` when there is no such node.
    pub fn new(snapshot: Snapshot, groups: Vec<Group>, focus: &str) -> Option<Compass> {
        snapshot.graph.node_index(focus)?;
        let mut c = Compass {
            shown: snapshot,
            groups,
            focus: focus.into(),
            back: Vec::new(),
            forward: Vec::new(),
            hidden: BTreeSet::new(),
            expanded: BTreeSet::new(),
            pins: Vec::new(),
            limit: LIMIT,
            selected: None,
            connecting: None,
            events: Vec::new(),
            frame: Frame::default(),
            connect_as: None,
            editable: false,
        };
        c.refresh();
        Some(c)
    }

    /// The host's new snapshot. The focus, history, pins and selection follow their ids; what is
    /// gone leaves them. A focus that is gone gives way to the one before it, else to the first
    /// node. `false`, changing nothing, for a snapshot without nodes.
    pub fn load(&mut self, snapshot: Snapshot) -> bool {
        let g = &snapshot.graph;
        let Some(first) = g.nodes.first().map(|n| n.id.clone()) else { return false };
        let ids: HashSet<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        for list in [&mut self.back, &mut self.forward, &mut self.pins] {
            list.retain(|id| ids.contains(id.as_str()));
            list.dedup();
        }
        self.connecting.take_if(|id| !ids.contains(id.as_str()));
        if !ids.contains(self.focus.as_str()) {
            let to = self.back.pop().unwrap_or(first);
            let from = std::mem::replace(&mut self.focus, to.clone());
            self.events.push(CompassEvent::Recentred { from, to });
        }
        // A step to the focus itself would do nothing.
        self.back.pop_if(|id| *id == self.focus);
        self.forward.pop_if(|id| *id == self.focus);
        self.shown = snapshot;
        self.refresh();
        true
    }

    /// Other groups for the same snapshot, such as another classification or another person's.
    pub fn regroup(&mut self, groups: Vec<Group>) {
        self.groups = groups;
        self.refresh();
    }

    /// The host's snapshot, as given.
    pub fn snapshot(&self) -> &Snapshot {
        &self.shown
    }

    /// The host's groups.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// The focused node's id.
    pub fn focus(&self) -> &str {
        &self.focus
    }

    /// What to draw.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Earlier focuses, the latest last.
    pub fn earlier(&self) -> &[String] {
        &self.back
    }

    /// Focuses gone back from, the next one last.
    pub fn later(&self) -> &[String] {
        &self.forward
    }

    /// The name of node `id`, else the id.
    pub fn name<'a>(&'a self, id: &'a str) -> &'a str {
        let g = &self.shown.graph;
        g.node_index(id).map_or(id, |i| &g.nodes[i].name)
    }

    /// Makes node `id` the focus, a neighbour or any other node. `false` when it is the focus
    /// already or is not in the snapshot.
    pub fn recentre(&mut self, id: &str) -> bool {
        if id == self.focus || self.shown.graph.node_index(id).is_none() {
            return false;
        }
        self.back.push(self.focus.clone());
        self.forward.clear();
        self.go(id.to_owned());
        true
    }

    /// Back to the focus before this one; `false` when there is none.
    pub fn back(&mut self) -> bool {
        let Some(id) = self.back.pop() else { return false };
        self.forward.push(self.focus.clone());
        self.go(id);
        true
    }

    /// Forward again after [`Compass::back`]; `false` when there is nothing to go to.
    pub fn forward(&mut self) -> bool {
        let Some(id) = self.forward.pop() else { return false };
        self.back.push(self.focus.clone());
        self.go(id);
        true
    }

    fn go(&mut self, to: String) {
        let from = std::mem::replace(&mut self.focus, to.clone());
        self.expanded.clear();
        self.events.push(CompassEvent::Recentred { from, to });
        self.refresh();
    }

    /// Whether relationships named `ty` are followed.
    pub fn follows(&self, ty: &str) -> bool {
        !self.hidden.contains(ty)
    }

    /// Follows relationships named `ty`, or stops. [`crate::impact::types`] lists the names.
    pub fn toggle_type(&mut self, ty: &str) {
        if !self.hidden.remove(ty) {
            self.hidden.insert(ty.to_owned());
        }
        self.refresh();
    }

    /// Shows all of the group with this key, or at most [`Compass::limit`] per hop again.
    pub fn toggle_group(&mut self, key: &str) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.to_owned());
        }
        self.refresh();
    }

    /// How many neighbours a group shows per hop until it is expanded.
    pub fn limit(&mut self, limit: usize) {
        self.limit = limit;
        self.refresh();
    }

    /// Pinned ids, in the order pinned.
    pub fn pins(&self) -> &[String] {
        &self.pins
    }

    /// Pins node `id`, or unpins it. A pinned node stays in [`Compass::pins`] wherever the focus
    /// goes, and stands first in its group, so it is the last to wait behind the heading.
    pub fn toggle_pin(&mut self, id: &str) {
        match self.pins.iter().position(|p| p == id) {
            Some(at) => drop(self.pins.remove(at)),
            None if self.shown.graph.node_index(id).is_some() => self.pins.push(id.to_owned()),
            None => return,
        }
        self.refresh();
    }

    /// The selected item, by id.
    pub fn selected(&self) -> Option<&ItemId> {
        self.selected.as_ref()
    }

    /// The selected item in [`Compass::frame`].
    pub fn selected_item(&self) -> Option<Item> {
        self.selected.as_ref()?.find(&self.frame.graph)
    }

    /// Selects an item of [`Compass::frame`], or nothing.
    pub fn select(&mut self, item: Option<Item>) {
        let id = item.and_then(|it| ItemId::of(it, &self.frame.graph));
        if id != self.selected {
            self.selected = id.clone();
            self.events.push(CompassEvent::Selected(id));
        }
    }

    /// Selects the node nearest in direction `dir` from the selected one (from the focus when no
    /// node is selected) and returns its index in [`Compass::frame`]; `None` when there is none.
    pub fn step(&mut self, dir: Dir) -> Option<usize> {
        let at = match self.selected_item() {
            Some(Item::Node(i)) => i,
            _ => 0,
        };
        let c = self.frame.layout.nodes.get(at)?.center();
        let to = self
            .frame
            .layout
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let p = r.center();
                let (dx, dy) = (p.x - c.x, p.y - c.y);
                let (ahead, across) = match dir {
                    Dir::Right => (dx, dy),
                    Dir::Left => (-dx, dy),
                    Dir::Down => (dy, dx),
                    Dir::Up => (-dy, dx),
                };
                // Sideways counts double, so a step keeps to its row or column.
                (ahead > 1.0).then_some((ahead + 2.0 * across.abs(), i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?
            .1;
        self.select(Some(Item::Node(to)));
        Some(to)
    }

    /// Asks the host to open the selected item.
    pub fn open(&mut self) {
        self.events.extend(self.selected.clone().map(CompassEvent::Open));
    }

    /// Asks the host for the selected item's details.
    pub fn inspect(&mut self) {
        self.events.extend(self.selected.clone().map(CompassEvent::Inspect));
    }

    /// Asks the host to edit the selected item, where [`Compass::editable`].
    pub fn edit(&mut self) {
        if self.editable {
            self.events.extend(self.selected.clone().map(CompassEvent::Edit));
        }
    }

    /// The node a connect gesture started at.
    pub fn connecting(&self) -> Option<&str> {
        self.connecting.as_deref()
    }

    /// The connect gesture, where [`Compass::connect_as`] is set: the first time it takes the
    /// selected node as the start, the second time it proposes the relationship from there to the
    /// node selected then. A person may move the focus in between. On the start itself it stops.
    pub fn connect(&mut self) {
        let (Some((kind, name)), Some(ItemId::Node(to))) = (self.connect_as.clone(), self.selected.clone()) else { return };
        match self.connecting.take() {
            None => self.connecting = Some(to),
            Some(from) if from == to => {}
            Some(from) => self.events.push(CompassEvent::Proposed { proposal: Box::new(Proposal::Connect { from, to, kind, name }), at: self.shown.revision }),
        }
    }

    /// Stops a connect gesture; `false` when there was none.
    pub fn stop_connecting(&mut self) -> bool {
        self.connecting.take().is_some()
    }

    /// What happened since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<CompassEvent> {
        std::mem::take(&mut self.events)
    }

    fn refresh(&mut self) {
        let g = &self.shown.graph;
        // Every caller keeps the focus in the snapshot.
        let Some(focus) = g.node_index(&self.focus) else { return };
        self.frame = self.build(g, focus);
        if self.selected.is_some() && self.selected_item().is_none() {
            self.select(None);
        }
    }

    fn build(&self, g: &Graph, focus: usize) -> Frame {
        // Per group: the nodes shown at each hop, and how many it holds.
        let mut hops: Vec<Vec<Vec<usize>>> = vec![Vec::new(); self.groups.len()];
        let mut found = vec![0; self.groups.len()];
        let mut seen = HashSet::from([focus]);
        let mut followed = BTreeSet::new();
        let deepest = self.groups.iter().map(|d| d.depth.max(1)).max().unwrap_or(0);
        for hop in 0..deepest {
            for (gi, group) in self.groups.iter().enumerate().filter(|(_, d)| hop < d.depth.max(1)) {
                let from: HashSet<usize> = if hop == 0 { HashSet::from([focus]) } else { hops[gi][hop - 1].iter().copied().collect() };
                let mut next = Vec::new();
                for (k, e) in g.edges.iter().enumerate().filter(|(_, e)| e.from != e.to && self.follows(&e.name)) {
                    for (near, far, outbound) in [(e.from, e.to, true), (e.to, e.from, false)] {
                        if from.contains(&near) && group.rules.iter().any(|r| r.takes(e, outbound, &g.nodes[far])) {
                            followed.insert(k);
                            if seen.insert(far) {
                                next.push(far);
                            }
                        }
                    }
                }
                found[gi] += next.len();
                next.sort_by_cached_key(|&i| {
                    let n = &g.nodes[i];
                    (self.pins.iter().position(|p| *p == n.id).unwrap_or(usize::MAX), n.name.to_lowercase(), n.id.clone())
                });
                if !self.expanded.contains(&group.key) {
                    next.truncate(self.limit);
                }
                hops[gi].push(next);
            }
        }
        let ungrouped = g
            .edges
            .iter()
            .enumerate()
            .filter(|(k, e)| e.from != e.to && (e.from == focus || e.to == focus) && self.follows(&e.name) && !followed.contains(k))
            .count();

        let mut f = Frame { ungrouped, hops: vec![0], ..Frame::default() };
        f.graph.nodes.push(g.nodes[focus].clone());
        let mut at = vec![None; g.nodes.len()];
        at[focus] = Some(0);
        // Each group's nodes by hop, now as indices into the frame.
        let mut blocks = Vec::new();
        for (gi, lines) in hops.into_iter().enumerate().filter(|&(gi, _)| found[gi] > 0) {
            let group = &self.groups[gi];
            let mut placed = Vec::new();
            for (hop, ids) in lines.into_iter().enumerate().filter(|(_, ids)| !ids.is_empty()) {
                let start = f.graph.nodes.len();
                for i in ids {
                    at[i] = Some(f.graph.nodes.len());
                    f.graph.nodes.push(g.nodes[i].clone());
                    f.hops.push(hop + 1);
                }
                placed.push((start..f.graph.nodes.len()).collect::<Vec<usize>>());
            }
            let members: Vec<usize> = placed.concat();
            let expanded = self.expanded.contains(&group.key);
            let title = if members.len() < found[gi] {
                format!("{} · {} of {}, show all", group.label, members.len(), found[gi])
            } else if expanded {
                format!("{} · {}, show fewer", group.label, found[gi])
            } else {
                format!("{} · {}", group.label, found[gi])
            };
            blocks.push(Block::new(group.side, &f.graph, placed, title.chars().count() as f32 * 7.0 + 16.0));
            f.groups.push(Placed { group: gi, panel: Rect::default(), heading: Rect::default(), title, members, found: found[gi], expanded });
        }
        f.graph.edges = followed.into_iter().filter_map(|k| Some(Edge { from: at[g.edges[k].from]?, to: at[g.edges[k].to]?, ..g.edges[k].clone() })).collect();
        place(&mut f, &blocks);
        f
    }
}

/// A group's nodes in lines across its direction, before it has a place.
struct Block {
    side: Dir,
    /// The nodes of each line, the nearest line first.
    lines: Vec<Vec<usize>>,
    /// The largest node's width and height.
    cell: (f32, f32),
    /// The whole area's width and height.
    size: (f32, f32),
}

fn upright(side: Dir) -> bool {
    matches!(side, Dir::Up | Dir::Down)
}

impl Block {
    fn new(side: Dir, g: &Graph, hops: Vec<Vec<usize>>, heading: f32) -> Block {
        let cell = hops.iter().flatten().map(|&i| g.nodes[i].size).fold((0.0f32, 0.0f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        // Three side by side above and below, four on top of each other at the sides; a big hop
        // is as many lines deep as it is wide.
        let least = if upright(side) { 3 } else { 4 };
        let lines: Vec<Vec<usize>> = hops.iter().flat_map(|h| h.chunks(least.max((h.len() as f32).sqrt().ceil() as usize)).map(<[usize]>::to_vec)).collect();
        let longest = lines.iter().map(Vec::len).max().unwrap_or(0);
        let (columns, rows) = if upright(side) { (longest, lines.len()) } else { (lines.len(), longest) };
        let extent = |n: usize, of: f32| n as f32 * (of + CELL_GAP) - CELL_GAP;
        let size = (extent(columns, cell.0).max(heading) + 2.0 * PAD, extent(rows, cell.1) + HEADING + 2.0 * PAD);
        Block { side, lines, cell, size }
    }

    /// The length along the side it stands on.
    fn along(&self) -> f32 {
        if upright(self.side) { self.size.0 } else { self.size.1 }
    }
}

/// Puts the focus on the origin and each block on its side: left and right beside the focus, up
/// and down clear of those, so no two areas overlap whatever their sizes.
fn place(f: &mut Frame, blocks: &[Block]) {
    let sizes: Vec<(f32, f32)> = f.graph.nodes.iter().map(|n| n.size).collect();
    let (w, h) = sizes[0];
    let mut nodes = vec![Rect { x: -w / 2.0, y: -h / 2.0, w, h }; sizes.len()];
    let length = |side: Dir| {
        let on = blocks.iter().filter(|b| b.side == side);
        on.map(|b| b.along() + GROUP_GAP).sum::<f32>() - GROUP_GAP
    };
    let clear_y = h.max(length(Dir::Left)).max(length(Dir::Right)) / 2.0 + GROUP_GAP;
    let clear_x = w / 2.0 + GROUP_GAP;
    for side in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
        let mut start = -length(side) / 2.0;
        for (b, p) in blocks.iter().zip(&mut f.groups).filter(|(b, _)| b.side == side) {
            let (x, y) = match side {
                Dir::Up => (start, -clear_y - b.size.1),
                Dir::Down => (start, clear_y),
                Dir::Left => (-clear_x - b.size.0, start),
                Dir::Right => (clear_x, start),
            };
            start += b.along() + GROUP_GAP;
            p.panel = Rect { x, y, w: b.size.0, h: b.size.1 };
            // Below, the heading is under the nodes: the lines from the focus come in at the top.
            let (heading, top) = if side == Dir::Down { (y + b.size.1 - PAD / 2.0 - HEADING, 0.0) } else { (y + PAD / 2.0, HEADING) };
            p.heading = Rect { x: x + PAD, y: heading, w: b.size.0 - 2.0 * PAD, h: HEADING };
            let inside = Rect { x: x + PAD, y: y + PAD + top, w: b.size.0 - 2.0 * PAD, h: b.size.1 - 2.0 * PAD - HEADING };
            let (cw, ch) = b.cell;
            for (li, line) in b.lines.iter().enumerate() {
                for (j, &i) in line.iter().enumerate() {
                    // From the middle of the line, and from the edge that faces the focus.
                    let middle = j as f32 - (line.len() as f32 - 1.0) / 2.0;
                    let out = li as f32 + 0.5;
                    let gaps = li as f32 * CELL_GAP;
                    let c = inside.center();
                    let (cx, cy) = match side {
                        Dir::Up => (c.x + middle * (cw + CELL_GAP), inside.y + inside.h - out * ch - gaps),
                        Dir::Down => (c.x + middle * (cw + CELL_GAP), inside.y + out * ch + gaps),
                        Dir::Left => (inside.x + inside.w - out * cw - gaps, c.y + middle * (ch + CELL_GAP)),
                        Dir::Right => (inside.x + out * cw + gaps, c.y + middle * (ch + CELL_GAP)),
                    };
                    let (w, h) = sizes[i];
                    nodes[i] = Rect { x: cx - w / 2.0, y: cy - h / 2.0, w, h };
                }
            }
        }
    }
    let bounds = f.groups.iter().fold(nodes[0], |b, p| b.union(&p.panel));
    let edges = route(&f.graph, &nodes);
    f.layout = Layout { nodes, edges, bounds };
    f.labels = labels(&f.graph, &f.layout);
}

/// The frame as text, two decimals, so two runs compare byte for byte.
pub fn canonical(f: &Frame) -> String {
    let mut out = String::new();
    for (n, r) in f.graph.nodes.iter().zip(&f.layout.nodes) {
        let _ = writeln!(out, "node\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}", n.id, r.x, r.y, r.w, r.h);
    }
    let mut edges: Vec<&str> = f.graph.edges.iter().map(|e| e.id.as_str()).collect();
    edges.sort_unstable();
    for id in edges {
        let _ = writeln!(out, "edge\t{id}");
    }
    for p in &f.groups {
        let _ = writeln!(out, "group\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}", p.group, p.title, p.panel.x, p.panel.y, p.panel.w, p.panel.h);
    }
    out
}

/// An invented shelf of papers, people, topics and data sets, for the gallery and tests. "Graph
/// drawing survey" (`survey`) is cited by 24 papers, more than a group shows at once.
pub fn papers() -> Graph {
    const NODES: [(&str, &str, &str); 17] = [
        ("survey", "Graph drawing survey", "paper"),
        ("layered", "Layered layouts", "paper"),
        ("force", "Force layouts", "paper"),
        ("crossings", "Edge crossings", "paper"),
        ("springs", "Spring models", "paper"),
        ("ranking", "Node ranking", "paper"),
        ("ada", "Ada Quill", "person"),
        ("ben", "Ben Osei", "person"),
        ("chen", "Chen Rowan", "person"),
        ("editor", "Dana Voss", "person"),
        ("layout", "Layout", "topic"),
        ("reading", "Readability", "topic"),
        ("maths", "Graph theory", "topic"),
        ("corpus", "Rome corpus", "data set"),
        ("north", "North corpus", "data set"),
        ("timings", "Timing log", "data set"),
        ("journal", "Journal of Shapes", "journal"),
    ];
    const LINKS: [(&str, &str, &str); 23] = [
        ("survey", "cites", "layered"),
        ("survey", "cites", "force"),
        ("survey", "cites", "crossings"),
        ("layered", "cites", "ranking"),
        ("layered", "cites", "crossings"),
        ("force", "cites", "springs"),
        ("survey", "written by", "ada"),
        ("survey", "written by", "ben"),
        ("layered", "written by", "ada"),
        ("force", "written by", "chen"),
        ("crossings", "written by", "chen"),
        ("survey", "reviewed by", "editor"),
        ("survey", "about", "layout"),
        ("survey", "about", "reading"),
        ("layered", "about", "layout"),
        ("force", "about", "layout"),
        ("ranking", "about", "maths"),
        ("survey", "uses", "corpus"),
        ("survey", "uses", "north"),
        ("force", "uses", "timings"),
        ("layered", "uses", "corpus"),
        ("survey", "published in", "journal"),
        ("force", "published in", "journal"),
    ];
    let node = |id: String, name: String, role: &str| Node {
        size: node_size(&name),
        properties: vec![Property { name: "Name", value: name.clone() }, Property { name: "Role", value: role.into() }, Property { name: "Stable id", value: id.clone() }],
        note: role.into(),
        class: None,
        id,
        name,
    };
    let mut g = Graph { nodes: NODES.iter().map(|&(id, name, role)| node(id.into(), name.into(), role)).collect(), edges: Vec::new() };
    let mut links: Vec<(String, &str, String)> = LINKS.iter().map(|&(a, r, b)| (a.into(), r, b.into())).collect();
    for i in 1..=24 {
        g.nodes.push(node(format!("study-{i:02}"), format!("Field study {i:02}"), "paper"));
        links.push((format!("study-{i:02}"), "cites", "survey".into()));
    }
    for (k, (from, name, to)) in links.into_iter().enumerate() {
        let at = |id: &str| g.node_index(id).expect("a node of this fixture");
        let (from, to) = (at(&from), at(&to));
        let properties = vec![
            Property { name: "Relationship", value: name.into() },
            Property { name: "From", value: g.nodes[from].name.clone() },
            Property { name: "To", value: g.nodes[to].name.clone() },
        ];
        g.edges.push(Edge { id: format!("l{:02}", k + 1), from, to, kind: EdgeKind::Link, name: name.into(), ends: None, properties });
    }
    g
}

fn group(key: &str, label: &str, side: Dir, depth: usize, tone: usize, rules: Vec<Rule>) -> Group {
    Group { key: key.into(), label: label.into(), side, depth, tone, rules }
}

/// Groups for [`papers`] by relationship and its direction; citations two hops deep.
pub fn by_relationship() -> Vec<Group> {
    let rule = |name: &str, way| vec![Rule { relationship: Some(name.into()), way, role: None }];
    let either = |name: &str| Rule { relationship: Some(name.into()), way: Direction::Both, role: None };
    vec![
        group("cited-by", "Cited by", Dir::Up, 1, 0, rule("cites", Direction::Inbound)),
        group("cites", "Cites", Dir::Down, 2, 1, rule("cites", Direction::Outbound)),
        group("people", "Written or reviewed", Dir::Left, 1, 2, vec![either("written by"), either("reviewed by")]),
        group("about", "About", Dir::Right, 1, 3, vec![either("about")]),
        group("uses", "Uses", Dir::Right, 1, 4, vec![either("uses")]),
    ]
}

/// Groups for [`papers`] by the role of the node at the other end, whatever the relationship.
pub fn by_role() -> Vec<Group> {
    let role = |role: &str| vec![Rule { relationship: None, way: Direction::Both, role: Some(role.into()) }];
    vec![
        group("topics", "Topics", Dir::Up, 1, 3, role("topic")),
        group("papers", "Papers", Dir::Down, 1, 0, role("paper")),
        group("persons", "People", Dir::Left, 1, 2, role("person")),
        group("data", "Data sets", Dir::Right, 1, 4, role("data set")),
        group("journals", "Journals", Dir::Right, 1, 5, role("journal")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{GraphHost, HostAnswer};
    use crate::impact::types;

    fn snap(graph: Graph) -> Snapshot {
        Snapshot { revision: Revision(1), graph }
    }

    fn compass(groups: Vec<Group>) -> Compass {
        Compass::new(snap(papers()), groups, "survey").expect("the fixture has the survey")
    }

    /// The ids a group shows, in order.
    fn shows<'a>(c: &'a Compass, key: &str) -> Vec<&'a str> {
        let f = c.frame();
        let p = f.groups.iter().find(|p| c.groups()[p.group].key == key);
        p.map_or_else(Vec::new, |p| p.members.iter().map(|&i| f.graph.nodes[i].id.as_str()).collect())
    }

    fn node(c: &Compass, id: &str) -> Item {
        Item::Node(c.frame().graph.node_index(id).expect("shown"))
    }

    fn apart(a: &Rect, b: &Rect) -> bool {
        a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
    }

    #[test]
    fn placement_does_not_depend_on_the_order_of_the_snapshot() {
        let g = papers();
        let n = g.nodes.len();
        let mut turned = Graph { nodes: g.nodes.iter().rev().cloned().collect(), edges: g.edges.iter().rev().cloned().collect() };
        for e in &mut turned.edges {
            (e.from, e.to) = (n - 1 - e.from, n - 1 - e.to);
        }
        for groups in [by_relationship(), by_role()] {
            let mut a = compass(groups.clone());
            let mut b = Compass::new(snap(turned.clone()), groups, "survey").unwrap();
            assert_eq!(canonical(a.frame()), canonical(b.frame()));
            assert!(a.recentre("layered") && b.recentre("layered"));
            assert_eq!(canonical(a.frame()), canonical(b.frame()));
        }
    }

    #[test]
    fn groups_stand_on_their_side_and_nothing_overlaps() {
        let mut c = compass(by_relationship());
        for id in ["survey", "layered", "force", "ada", "journal"] {
            c.recentre(id);
            for key in ["", "cited-by"] {
                c.toggle_group(key);
                let f = c.frame();
                let boxes = &f.layout.nodes;
                assert_eq!(boxes[0].center(), crate::pt(0.0, 0.0));
                for (i, a) in boxes.iter().enumerate() {
                    assert!(boxes[i + 1..].iter().all(|b| apart(a, b)), "{id}: nodes overlap");
                }
                for (i, p) in f.groups.iter().enumerate() {
                    assert!(f.groups[i + 1..].iter().all(|q| apart(&p.panel, &q.panel)) && apart(&p.panel, &boxes[0]), "{id}: groups overlap");
                    assert!(p.members.iter().all(|&m| p.panel.union(&boxes[m]) == p.panel && apart(&p.heading, &boxes[m])), "{id}: a node outside its group");
                    let at = p.panel.center();
                    assert!(match c.groups()[p.group].side {
                        Dir::Up => at.y < 0.0,
                        Dir::Down => at.y > 0.0,
                        Dir::Left => at.x < 0.0,
                        Dir::Right => at.x > 0.0,
                    });
                }
            }
        }
    }

    #[test]
    fn the_host_s_groups_decide_direction_depth_and_what_is_left_out() {
        let mut c = compass(by_relationship());
        assert_eq!(shows(&c, "cites"), ["crossings", "force", "layered", "ranking", "springs"], "two hops");
        assert_eq!(c.frame().hops[c.frame().graph.node_index("springs").unwrap()], 2);
        assert_eq!(shows(&c, "people"), ["ada", "ben", "editor"]);
        assert_eq!(c.frame().ungrouped, 1, "no group takes \"published in\", and that is said");
        c.regroup(by_role());
        assert_eq!(shows(&c, "journals"), ["journal"]);
        assert_eq!(c.frame().ungrouped, 0);
        assert_eq!(c.frame().groups.iter().find(|p| p.title.starts_with("Papers")).unwrap().found, 27, "cited and citing alike");
    }

    #[test]
    fn recentring_and_history() {
        let mut c = compass(by_relationship());
        assert!(!c.recentre("survey") && !c.recentre("nobody") && !c.back() && !c.forward());
        assert!(c.recentre("layered"));
        assert_eq!(shows(&c, "cited-by"), ["survey"], "the old focus is a neighbour now");
        let before = canonical(c.frame());
        assert!(c.recentre("ada") && c.back());
        assert_eq!(canonical(c.frame()), before, "back shows the same picture");
        assert!(c.forward());
        assert_eq!((c.focus(), c.earlier().len(), c.later().len()), ("ada", 2, 0));
        assert!(c.back() && c.back() && c.recentre("force"));
        assert_eq!((c.earlier(), c.later().len()), (&["survey".to_owned()][..], 0), "a new way forgets the old one");
    }

    #[test]
    fn the_filter_works_under_each_classification() {
        for (groups, people, papers) in [(by_relationship(), "people", "cites"), (by_role(), "persons", "papers")] {
            let mut c = compass(groups);
            c.toggle_type("written by");
            assert_eq!(shows(&c, people), ["editor"], "only the reviewer is left");
            c.toggle_type("cites");
            assert!(shows(&c, papers).is_empty());
            assert!(c.frame().graph.edges.iter().all(|e| c.follows(&e.name)));
            c.recentre("force");
            assert!(shows(&c, papers).is_empty(), "the filter outlives a change of focus");
            for ty in types(&c.snapshot().graph.clone()) {
                if c.follows(&ty) {
                    c.toggle_type(&ty);
                }
            }
            assert_eq!(c.frame().graph.nodes.len(), 1, "the focus alone");
        }
    }

    #[test]
    fn a_large_group_overflows_expands_and_keeps_its_pins_in_sight() {
        let mut c = compass(by_relationship());
        let cited = |c: &Compass| c.frame().groups[0].clone();
        assert_eq!((cited(&c).members.len(), cited(&c).found, cited(&c).overflows()), (LIMIT, 24, true));
        assert_eq!(cited(&c).title, "Cited by · 6 of 24, show all");
        c.toggle_pin("study-20");
        c.toggle_pin("nobody");
        assert_eq!(c.pins(), ["study-20"]);
        assert_eq!(shows(&c, "cited-by")[..2], ["study-20", "study-01"]);
        c.toggle_group("cited-by");
        assert_eq!((cited(&c).members.len(), cited(&c).overflows()), (24, false));
        assert_eq!(cited(&c).title, "Cited by · 24, show fewer");
        c.toggle_group("cited-by");
        c.limit(2);
        assert_eq!(shows(&c, "cited-by"), ["study-20", "study-01"]);
        c.recentre("ada");
        assert_eq!(c.pins(), ["study-20"], "a pin stays wherever the focus goes");
        c.toggle_pin("study-20");
        assert!(c.pins().is_empty());
    }

    #[test]
    fn arrows_reach_every_node() {
        let mut c = compass(by_relationship());
        let (mut reached, mut todo) = (HashSet::from([0]), vec![0]);
        while let Some(i) = todo.pop() {
            for dir in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
                c.select(Some(Item::Node(i)));
                if let Some(j) = c.step(dir)
                    && reached.insert(j)
                {
                    todo.push(j);
                }
            }
        }
        assert_eq!(reached.len(), c.frame().graph.nodes.len());
    }

    #[test]
    fn moving_about_writes_nothing() {
        let mut c = compass(by_relationship());
        (c.connect_as, c.editable) = (Some((EdgeKind::Link, "cites".into())), true);
        let given = c.snapshot().clone();
        c.select(Some(node(&c, "ada")));
        c.step(Dir::Right);
        c.toggle_type("uses");
        c.toggle_pin("ada");
        c.toggle_group("cited-by");
        c.recentre("layered");
        c.back();
        c.forward();
        c.regroup(by_role());
        c.select(Some(node(&c, "ada")));
        c.open();
        c.inspect();
        assert_eq!(*c.snapshot(), given);
        let events = c.take_events();
        assert!(events.contains(&CompassEvent::Open(ItemId::Node("ada".into()))) && events.contains(&CompassEvent::Inspect(ItemId::Node("ada".into()))));
        assert!(events.contains(&CompassEvent::Recentred { from: "survey".into(), to: "layered".into() }));
        assert!(!events.iter().any(|e| matches!(e, CompassEvent::Proposed { .. } | CompassEvent::Edit(_))));
        assert!(c.take_events().is_empty());
    }

    #[test]
    fn connect_and_edit_are_the_host_s_to_allow_and_to_answer() {
        let mut c = compass(by_relationship());
        c.select(Some(node(&c, "ben")));
        c.take_events();
        c.connect();
        c.edit();
        assert!(c.connecting().is_none() && c.take_events().is_empty(), "read-only until the host says otherwise");

        (c.connect_as, c.editable) = (Some((EdgeKind::Link, "written by".into())), true);
        c.edit();
        assert_eq!(c.take_events(), [CompassEvent::Edit(ItemId::Node("ben".into()))]);
        c.recentre("force");
        c.select(Some(node(&c, "force")));
        c.connect();
        assert_eq!(c.connecting(), Some("force"));
        c.connect();
        assert!(c.connecting().is_none(), "on the start itself it stops");
        c.connect();
        c.recentre("survey");
        c.select(Some(node(&c, "ben")));
        c.take_events();
        c.connect();
        let events = c.take_events();
        let [CompassEvent::Proposed { proposal, at }] = &events[..] else { panic!("one proposal, not {events:?}") };
        let mut host = GraphHost::new(papers());
        assert_eq!(c.snapshot().graph, host.current.graph, "nothing changed yet");
        assert_eq!(host.answer(proposal, *at), HostAnswer::Accepted { revision: Revision(2) });
        assert!(c.load(host.current.clone()));
        c.recentre("force");
        assert_eq!(shows(&c, "people"), ["ben", "chen"]);
    }

    #[test]
    fn a_new_snapshot_keeps_the_place_by_id() {
        let mut c = compass(by_relationship());
        c.recentre("layered");
        c.recentre("ranking");
        c.toggle_pin("ranking");
        c.select(Some(node(&c, "ranking")));
        c.take_events();
        assert!(!c.load(Snapshot::default()));
        assert_eq!(c.focus(), "ranking");
        let without = |ids: &[&str]| snap(papers().without(&ids.iter().map(|s| (*s).to_owned()).collect()));
        c.load(without(&["force"]));
        assert_eq!((c.focus(), c.earlier().len()), ("ranking", 2));
        assert!(c.selected().is_some() && c.take_events().is_empty());
        c.load(without(&["ranking"]));
        assert_eq!((c.focus(), c.earlier()), ("layered", &["survey".to_owned()][..]));
        assert!(c.pins().is_empty() && c.selected().is_none());
        assert_eq!(c.take_events(), [CompassEvent::Recentred { from: "ranking".into(), to: "layered".into() }, CompassEvent::Selected(None)]);
        c.load(without(&["layered", "survey"]));
        assert_eq!(c.focus(), "force", "no earlier focus is left: the first node");
    }
}
