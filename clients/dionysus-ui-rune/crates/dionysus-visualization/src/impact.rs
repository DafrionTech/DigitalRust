//! Dependency traversal, host impact assessments and snapshot comparison (#62).
//!
//! DigitalRust #62: ImpactView's renderer-independent half. From a focus node it follows edges
//! out (what the focus reaches) and in (what reaches the focus) to a depth, counts the shortest
//! paths to each node, marks edges that lie on a cycle and says what a limit cut off. It never
//! decides what is affected: the host's [`Assessment`] of each node (direct, indirect,
//! unaffected or unknown, severity, evidence) is shown as given, and a node the host said
//! nothing about is "unknown". [`compare`] puts a baseline and a proposed snapshot into one
//! graph, by stable id, and marks what was added, removed or changed: a structural difference,
//! not a cause. [`project`] draws a traversal in columns: inbound hops to the left of the focus,
//! outbound hops to the right, one column per hop (Dafrion's Impact star, one hop deep, taken
//! to any depth).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{Edge, EdgeKind, Graph, Layout, Node, Point, Property, Rect, node_size, pt};

/// Which way to follow edges from the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Against the edges: what reaches the focus.
    Inbound,
    /// Along the edges: what the focus reaches.
    Outbound,
    /// Both of these, each on its own side of the focus.
    Both,
}

impl Direction {
    /// The direction in words.
    pub fn word(self) -> &'static str {
        match self {
            Direction::Inbound => "inbound",
            Direction::Outbound => "outbound",
            Direction::Both => "both directions",
        }
    }
}

/// Which side of the focus a node is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    /// Left: it reaches the focus.
    In,
    /// Right: the focus reaches it.
    Out,
}

/// What to follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    /// The focus node's stable id.
    pub focus: String,
    /// Which way to follow them.
    pub direction: Direction,
    /// Hops from the focus, at least 1.
    pub depth: usize,
    /// Edge types (an edge's name) to follow; empty follows every type.
    pub types: BTreeSet<String>,
    /// At most this many nodes each way besides the focus; the rest is cut off.
    pub limit: usize,
}

/// How a node was reached on one side: hops on the shortest path, and how many shortest paths
/// there are (parallel edges count as separate paths).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hop {
    /// Edges from the focus; 0 for the focus itself.
    pub depth: usize,
    /// At least 1.
    pub paths: usize,
}

/// What [`traverse`] found; every index is into the graph it was given.
#[derive(Clone, Debug, PartialEq)]
pub struct Traversal {
    /// The focus node.
    pub focus: usize,
    /// The direction asked for.
    pub direction: Direction,
    /// Per node: how it was reached along the edges; `None` when it was not, or when that way was
    /// not asked for.
    pub out: Vec<Option<Hop>>,
    /// Per node: how it was reached against the edges, likewise.
    pub inb: Vec<Option<Hop>>,
    /// Per node: followable edges to nodes not shown, cut off by the depth or the node limit.
    pub beyond: Vec<usize>,
    /// Whether the node limit cut anything off.
    pub truncated: bool,
    /// Per edge: of a followed type.
    pub follow: Vec<bool>,
    /// Per edge: followed and on a cycle (its ends reach each other along followed edges).
    pub cyclic: Vec<bool>,
}

impl Traversal {
    /// Where node `i` is drawn: the side it is nearer on (outbound on a tie), or `None` for the
    /// focus and for nodes not reached.
    pub fn side(&self, i: usize) -> Option<(Side, Hop)> {
        if i == self.focus {
            return None;
        }
        match (self.inb[i], self.out[i]) {
            (Some(a), Some(b)) if a.depth < b.depth => Some((Side::In, a)),
            (_, Some(b)) => Some((Side::Out, b)),
            (Some(a), None) => Some((Side::In, a)),
            (None, None) => None,
        }
    }

    /// Whether node `i` is drawn: the focus, or reached on a side.
    pub fn shown(&self, i: usize) -> bool {
        i == self.focus || self.side(i).is_some()
    }

    /// The edges on every shortest path between the focus and `target`, on each side it was
    /// reached on: what to highlight when `target` is picked.
    pub fn paths_to(&self, g: &Graph, target: usize) -> BTreeSet<usize> {
        let mut edges = BTreeSet::new();
        for (hops, side) in [(&self.out, Side::Out), (&self.inb, Side::In)] {
            if hops[target].is_none() || target == self.focus {
                continue;
            }
            let mut work = vec![target];
            let mut seen = BTreeSet::from([target]);
            while let Some(v) = work.pop() {
                let Some(dv) = hops[v].map(|h| h.depth) else {
                    continue;
                };
                for (k, e) in g.edges.iter().enumerate().filter(|(k, _)| self.follow[*k]) {
                    // The neighbour one hop nearer the focus, along this side's direction.
                    let u = match side {
                        Side::Out if e.to == v => e.from,
                        Side::In if e.from == v => e.to,
                        _ => continue,
                    };
                    if hops[u].is_some_and(|h| h.depth + 1 == dv) {
                        edges.insert(k);
                        if seen.insert(u) {
                            work.push(u);
                        }
                    }
                }
            }
        }
        edges
    }

    /// Nodes shown besides the focus.
    pub fn reached(&self) -> usize {
        (0..self.out.len())
            .filter(|&i| self.side(i).is_some())
            .count()
    }
}

/// Every edge type in `g`, for a filter.
pub fn types(g: &Graph) -> BTreeSet<String> {
    g.edges.iter().map(|e| e.name.clone()).collect()
}

/// Follows `q` through `g`; `None` when the focus is not in `g`.
pub fn traverse(g: &Graph, q: &Query) -> Option<Traversal> {
    let focus = g.node_index(&q.focus)?;
    let n = g.nodes.len();
    let follow: Vec<bool> = g
        .edges
        .iter()
        .map(|e| q.types.is_empty() || q.types.contains(&e.name))
        .collect();
    let followed: Vec<(usize, usize)> = g
        .edges
        .iter()
        .zip(&follow)
        .filter(|(_, f)| **f)
        .map(|(e, _)| (e.from, e.to))
        .collect();
    let comp = components(n, &followed);
    let cyclic = g
        .edges
        .iter()
        .zip(&follow)
        .map(|(e, f)| *f && comp[e.from] == comp[e.to])
        .collect();
    let (mut beyond, mut truncated) = (vec![0; n], false);
    let mut walk = |side: Side| {
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &(a, b) in &followed {
            match side {
                Side::Out => adj[a].push(b),
                Side::In => adj[b].push(a),
            }
        }
        bfs(
            &adj,
            focus,
            q.depth.max(1),
            q.limit,
            &mut beyond,
            &mut truncated,
        )
    };
    let none = vec![None; n];
    let out = if q.direction == Direction::Inbound {
        none.clone()
    } else {
        walk(Side::Out)
    };
    let inb = if q.direction == Direction::Outbound {
        none
    } else {
        walk(Side::In)
    };
    Some(Traversal {
        focus,
        direction: q.direction,
        out,
        inb,
        beyond,
        truncated,
        follow,
        cyclic,
    })
}

/// Breadth first from `focus`, counting shortest paths; a neighbour past `depth` or past
/// `limit` new nodes is counted in `beyond` of the node it was seen from.
fn bfs(
    adj: &[Vec<usize>],
    focus: usize,
    depth: usize,
    limit: usize,
    beyond: &mut [usize],
    truncated: &mut bool,
) -> Vec<Option<Hop>> {
    let mut hop: Vec<Option<Hop>> = vec![None; adj.len()];
    hop[focus] = Some(Hop { depth: 0, paths: 1 });
    let (mut queue, mut count) = (VecDeque::from([focus]), 0);
    while let Some(u) = queue.pop_front() {
        let Some(Hop {
            depth: du,
            paths: pu,
        }) = hop[u]
        else {
            continue;
        };
        for &v in &adj[u] {
            match &mut hop[v] {
                Some(h) if h.depth == du + 1 => h.paths = h.paths.saturating_add(pu),
                Some(_) => {}
                None if du == depth => beyond[u] += 1,
                None if count == limit => {
                    beyond[u] += 1;
                    *truncated = true;
                }
                slot @ None => {
                    *slot = Some(Hop {
                        depth: du + 1,
                        paths: pu,
                    });
                    count += 1;
                    queue.push_back(v);
                }
            }
        }
    }
    hop
}

/// Strongly connected components (Kosaraju, iterative): the component of each node.
pub(crate) fn components(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let (mut out, mut inn) = (vec![Vec::new(); n], vec![Vec::new(); n]);
    for &(a, b) in edges {
        out[a].push(b);
        inn[b].push(a);
    }
    let (mut seen, mut order) = (vec![false; n], Vec::with_capacity(n));
    for s in 0..n {
        if std::mem::replace(&mut seen[s], true) {
            continue;
        }
        let mut stack = vec![(s, 0usize)];
        while let Some(&(v, i)) = stack.last() {
            match out[v].get(i) {
                Some(&w) => {
                    if let Some(top) = stack.last_mut() {
                        top.1 += 1;
                    }
                    if !std::mem::replace(&mut seen[w], true) {
                        stack.push((w, 0));
                    }
                }
                None => {
                    order.push(v);
                    stack.pop();
                }
            }
        }
    }
    let mut comp = vec![usize::MAX; n];
    for (c, &s) in order.iter().rev().enumerate() {
        if comp[s] != usize::MAX {
            continue;
        }
        comp[s] = c;
        let mut stack = vec![s];
        while let Some(v) = stack.pop() {
            for &w in &inn[v] {
                if comp[w] == usize::MAX {
                    comp[w] = c;
                    stack.push(w);
                }
            }
        }
    }
    comp
}

// ---- The host's word ----

/// What the host says about a node. The widget shows it and never works it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Affected itself.
    Direct,
    /// Affected through something else.
    Indirect,
    /// Not affected.
    Unaffected,
    /// The host said nothing, or said it does not know.
    Unknown,
}

impl Status {
    /// The status in words.
    pub fn word(self) -> &'static str {
        match self {
            Status::Direct => "direct impact",
            Status::Indirect => "indirect impact",
            Status::Unaffected => "not affected",
            Status::Unknown => "impact unknown",
        }
    }
}

/// The host's word on one node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assessment {
    /// Whether it is affected.
    pub status: Status,
    /// How badly, in the host's own words; `None` when it did not say.
    pub severity: Option<String>,
    /// What the host bases it on; may be empty.
    pub evidence: Vec<String>,
}

/// The host's assessments by node id, for one focus.
pub type Assessments = BTreeMap<String, Assessment>;

static UNKNOWN: Assessment = Assessment {
    status: Status::Unknown,
    severity: None,
    evidence: Vec::new(),
};

/// What the host says of node `id`; [`Status::Unknown`] when it said nothing.
pub fn assessment<'a>(host: &'a Assessments, id: &str) -> &'a Assessment {
    host.get(id).unwrap_or(&UNKNOWN)
}

// ---- Baseline and proposed ----

/// What a proposed snapshot does to one node or edge of the baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// In both, with the same name (and, for an edge, the same ends).
    Same,
    /// Only in the proposed snapshot.
    Added,
    /// Only in the baseline.
    Removed,
    /// Same id, another name (or, for an edge, other ends).
    Changed,
}

impl Change {
    /// The change in words; `None` for [`Change::Same`].
    pub fn word(self) -> Option<&'static str> {
        match self {
            Change::Same => None,
            Change::Added => Some("added in proposed"),
            Change::Removed => Some("removed in proposed"),
            Change::Changed => Some("changed in proposed"),
        }
    }
}

/// Both snapshots in one graph: the proposed one, then what only the baseline has.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The proposed nodes and edges, then the removed ones.
    pub graph: Graph,
    /// Per node of `graph`.
    pub nodes: Vec<Change>,
    /// Per edge of `graph`.
    pub edges: Vec<Change>,
}

/// `proposed` against `baseline`, by stable id.
pub fn compare(baseline: &Graph, proposed: &Graph) -> Comparison {
    let mut graph = proposed.clone();
    let mut nodes: Vec<Change> = proposed
        .nodes
        .iter()
        .map(|n| match baseline.node_index(&n.id) {
            None => Change::Added,
            Some(b) if baseline.nodes[b].name != n.name => Change::Changed,
            Some(_) => Change::Same,
        })
        .collect();
    for n in baseline
        .nodes
        .iter()
        .filter(|n| proposed.node_index(&n.id).is_none())
    {
        graph.nodes.push(n.clone());
        nodes.push(Change::Removed);
    }
    let ends = |g: &Graph, e: &Edge| (g.nodes[e.from].id.clone(), g.nodes[e.to].id.clone());
    let mut edges: Vec<Change> = proposed
        .edges
        .iter()
        .map(
            |e| match baseline.edge_index(&e.id).map(|b| &baseline.edges[b]) {
                None => Change::Added,
                Some(b) if b.name != e.name || ends(baseline, b) != ends(proposed, e) => {
                    Change::Changed
                }
                Some(_) => Change::Same,
            },
        )
        .collect();
    for e in baseline
        .edges
        .iter()
        .filter(|e| proposed.edge_index(&e.id).is_none())
    {
        let (a, b) = ends(baseline, e);
        let (Some(from), Some(to)) = (graph.node_index(&a), graph.node_index(&b)) else {
            continue;
        };
        graph.edges.push(Edge {
            from,
            to,
            ..e.clone()
        });
        edges.push(Change::Removed);
    }
    Comparison {
        graph,
        nodes,
        edges,
    }
}

// ---- Drawing ----

/// A traversal ready for the graph renderer: the shown nodes and edges as a [`Graph`] whose
/// notes and properties say how each was reached and what the host said, laid out in columns.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    /// What is shown, with indices of its own.
    pub graph: Graph,
    /// Where it goes, by those indices.
    pub layout: Layout,
    /// The source graph's index of each shown node, ascending.
    pub nodes: Vec<usize>,
    /// The source graph's index of each shown edge, ascending.
    pub edges: Vec<usize>,
}

impl Projection {
    /// The same drawing with its columns far enough apart for the widest link name, for a view
    /// that writes the names on the lines; `t` is the traversal projected.
    pub fn with_label_room(mut self, t: &Traversal) -> Projection {
        let widest = self
            .graph
            .edges
            .iter()
            .flat_map(crate::label_texts)
            .map(|(_, _, w)| w)
            .fold(0.0, f32::max);
        let gap = COLUMN_GAP.max(widest + LABEL_ROOM);
        self.layout = columns(&self.graph, t, &self.nodes, gap);
        self
    }

    /// The same drawing as a compact tree: one-line nodes, each under the node it was reached
    /// from, inbound to the left of the focus and outbound to the right, on lines that share a
    /// trunk. A long run of leaves wraps into columns. Notes keep the host's word where it gave
    /// one, not the hops, which the tree shows. `names` leaves room for the link names. `t`,
    /// `host` and `changes` are those projected.
    pub fn as_tree(
        mut self,
        t: &Traversal,
        host: &Assessments,
        changes: Option<&Comparison>,
        names: bool,
    ) -> (Projection, Vec<Route>) {
        for (n, &i) in self.graph.nodes.iter_mut().zip(&self.nodes) {
            let a = assessment(host, &n.id);
            let mut parts = Vec::new();
            if i != t.focus && a.status != Status::Unknown {
                parts.push(a.status.word().to_owned());
                parts.extend(a.severity.clone());
            }
            parts.extend(changes.and_then(|c| c.nodes[i].word()).map(str::to_owned));
            if t.beyond[i] > 0 {
                parts.push(format!("+{} more", t.beyond[i]));
            }
            n.note = parts.join(" · ");
            let (name, note) = (n.name.chars().count(), n.note.chars().count());
            let note = if note == 0 { 0.0 } else { note as f32 * 6.0 + 8.0 };
            n.size = (name as f32 * 8.0 + note + 44.0, TREE_ROW);
        }
        let widest = self
            .graph
            .edges
            .iter()
            .flat_map(crate::label_texts)
            .map(|(_, _, w)| w)
            .fold(0.0, f32::max);
        let stub = if names { widest + LABEL_ROOM } else { TRUNK };
        let (layout, routes) = tree(&self.graph, t, &self.nodes, stub);
        self.layout = layout;
        (self, routes)
    }

    /// The shown index of the source graph's node `i`.
    pub fn node(&self, i: usize) -> Option<usize> {
        self.nodes.iter().position(|&n| n == i)
    }

    /// The shown index of the source graph's edge `k`.
    pub fn edge(&self, k: usize) -> Option<usize> {
        self.edges.iter().position(|&e| e == k)
    }
}

/// How a tree draws one edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// From the edge's `from` node to its `to` node.
    pub points: Vec<Point>,
    /// The node this edge hangs in the tree. An edge with none links nodes the tree already
    /// holds: a view shows it for a picked node only, so the tree stays readable.
    pub hangs: Option<usize>,
}

/// World points a tree's node is high.
const TREE_ROW: f32 = 28.0;
/// World points between two rows of a tree.
const TREE_GAP: f32 = 6.0;
/// World points from a node to the trunk of its children, and from the trunk to them.
const TRUNK: f32 = 16.0;

/// A tree being placed, one side of the focus at a time, growing to the right.
struct Tree<'a> {
    g: &'a Graph,
    kids: Vec<Vec<usize>>,
    stub: f32,
    rects: Vec<Rect>,
    /// Per node: the line from its parent.
    lines: Vec<Vec<Point>>,
}

impl Tree<'_> {
    /// Places `s` with its left edge at `x`, and what is under it, from `y` down; the height taken.
    fn place(&mut self, s: usize, x: f32, y: f32) -> f32 {
        let w = self.g.nodes[s].size.0;
        let trunk = x + w + TRUNK;
        let (leaves, branches): (Vec<usize>, Vec<usize>) = std::mem::take(&mut self.kids[s])
            .into_iter()
            .partition(|&k| self.kids[k].is_empty());
        // Each child with the trunk it hangs on, when that is not the first.
        let mut hung: Vec<(usize, Option<f32>)> = Vec::new();
        let mut below = y;
        for b in branches {
            below += self.place(b, trunk + self.stub, below) + TREE_GAP;
            hung.push((b, None));
        }
        let bus = below;
        if !leaves.is_empty() {
            let step = TREE_ROW + TREE_GAP;
            let wide = leaves.iter().map(|&l| self.g.nodes[l].size.0).sum::<f32>()
                / leaves.len() as f32
                + self.stub
                + TRUNK;
            // Rows for a group about as wide as a screen is.
            let rows = ((leaves.len() as f32 * wide / (step * 1.6)).sqrt().ceil() as usize).max(8);
            if leaves.len() > rows {
                below += TREE_GAP;
            }
            let mut at = trunk;
            for (c, column) in leaves.chunks(rows).enumerate() {
                let left = at + self.stub;
                let mut right = left;
                for (r, &l) in column.iter().enumerate() {
                    let w = self.g.nodes[l].size.0;
                    self.rects[l] = Rect {
                        x: left,
                        y: below + r as f32 * step,
                        w,
                        h: TREE_ROW,
                    };
                    right = right.max(left + w);
                    hung.push((l, (c > 0).then_some(at)));
                }
                at = right + TRUNK;
            }
            below += rows.min(leaves.len()) as f32 * step;
        }
        let height = (below - TREE_GAP - y).max(TREE_ROW);
        let mid = y + height / 2.0;
        self.rects[s] = Rect {
            x,
            y: mid - TREE_ROW / 2.0,
            w,
            h: TREE_ROW,
        };
        for (k, other) in hung {
            let r = self.rects[k];
            let row = r.center().y;
            let mut line = vec![pt(x + w, mid), pt(trunk, mid)];
            // A later column's trunk is reached over the top of the leaves.
            line.extend(other.into_iter().flat_map(|at| [pt(trunk, bus), pt(at, bus)]));
            line.extend([pt(other.unwrap_or(trunk), row), pt(r.x, row)]);
            self.lines[k] = line;
        }
        height
    }
}

/// The tree's layout and how each edge is drawn. An edge of the tree is held in the layout by its
/// last stretch, the one no other edge shares, so that is where it is pressed and named; any
/// other edge by a point inside its `from` node, so it is not pressed where it is not drawn.
fn tree(g: &Graph, t: &Traversal, src: &[usize], stub: f32) -> (Layout, Vec<Route>) {
    let n = g.nodes.len();
    let side = |s: usize| t.side(src[s]);
    let focus = src.iter().position(|&i| i == t.focus).unwrap_or(0);
    // The node each was reached from: one step nearer, on the same side.
    let mut parent: Vec<Option<usize>> = vec![None; n];
    for e in &g.edges {
        for (child, near, way) in [(e.to, e.from, Side::Out), (e.from, e.to, Side::In)] {
            let Some((s, h)) = side(child).filter(|(s, _)| *s == way) else {
                continue;
            };
            let nearer = match side(near) {
                None => h.depth == 1,
                Some((other, o)) => other == s && o.depth + 1 == h.depth,
            };
            if nearer && parent[child].is_none() {
                parent[child] = Some(near);
            }
        }
    }
    let mut tree = Tree {
        g,
        kids: vec![Vec::new(); n],
        stub,
        rects: vec![Rect::default(); n],
        lines: vec![Vec::new(); n],
    };
    let mut roots: [Vec<usize>; 2] = Default::default();
    for s in (0..n).filter(|&s| s != focus) {
        // One reached only through the other side stands by the focus, with its edges drawn.
        match parent[s].filter(|&p| p != focus) {
            Some(p) => tree.kids[p].push(s),
            None => roots[matches!(side(s), Some((Side::In, _))) as usize].push(s),
        }
    }
    let half = g.nodes.get(focus).map_or(0.0, |f| f.size.0 / 2.0);
    for (way, kids) in [Side::Out, Side::In].into_iter().zip(roots) {
        tree.kids[focus] = kids;
        let mid = tree.place(focus, -half, 0.0) / 2.0;
        for s in (0..n).filter(|&s| side(s).is_some_and(|(at, _)| at == way)) {
            let r = &mut tree.rects[s];
            r.y -= mid;
            for p in &mut tree.lines[s] {
                p.y -= mid;
            }
            if way == Side::In {
                r.x = -(r.x + r.w);
                for p in &mut tree.lines[s] {
                    p.x = -p.x;
                }
            }
        }
    }
    let Tree {
        rects: mut nodes,
        lines,
        ..
    } = tree;
    if let Some(r) = nodes.get_mut(focus) {
        r.y = -TREE_ROW / 2.0;
    }
    let straight = crate::route(g, &nodes);
    let (mut edges, mut routes) = (Vec::new(), Vec::new());
    for (e, direct) in g.edges.iter().zip(straight) {
        let child = [(e.to, e.from), (e.from, e.to)]
            .into_iter()
            .find(|&(c, p)| parent[c] == Some(p))
            .map(|(c, _)| c);
        let Some(child) = child else {
            let loose = |s: &usize| *s != focus && parent[*s].is_none();
            edges.push([nodes[e.from].center(); 2]);
            routes.push(Route {
                points: direct.to_vec(),
                hangs: [e.to, e.from].into_iter().find(loose),
            });
            continue;
        };
        let mut points = lines[child].clone();
        let mut last = [points[points.len() - 2], points[points.len() - 1]];
        if child == e.from {
            points.reverse();
            last.reverse();
        }
        edges.push(last);
        routes.push(Route {
            points,
            hangs: Some(child),
        });
    }
    let bounds = nodes
        .iter()
        .skip(1)
        .fold(nodes.first().copied().unwrap_or_default(), |b, r| {
            b.union(r)
        });
    (
        Layout {
            nodes,
            edges,
            bounds,
        },
        routes,
    )
}

/// World points between two columns.
pub const COLUMN_GAP: f32 = 96.0;
/// Beyond the widest link name, so its line shows at both ends.
const LABEL_ROOM: f32 = 24.0;
/// World points between two nodes of one column.
pub const ROW_GAP: f32 = 22.0;

fn hops_text(h: Hop) -> String {
    let hops = if h.depth == 1 {
        "1 hop".to_owned()
    } else {
        format!("{} hops", h.depth)
    };
    if h.paths == 1 {
        hops
    } else {
        format!("{hops}, {} paths", h.paths)
    }
}

/// The note under a node's name: where it was reached, then the host's word, then any change.
fn note(t: &Traversal, i: usize, a: &Assessment, change: Change, cycle: bool) -> String {
    let mut parts = vec![match t.side(i) {
        None => "focus".to_owned(),
        Some((Side::In, h)) => format!("in {}", hops_text(h)),
        Some((Side::Out, h)) => format!("out {}", hops_text(h)),
    }];
    if i != t.focus {
        parts.push(match &a.severity {
            Some(s) => format!("{}, {s}", a.status.word()),
            None => a.status.word().to_owned(),
        });
    }
    if cycle {
        parts.push("cycle".into());
    }
    if let Some(w) = change.word() {
        parts.push(w.into());
    }
    if t.beyond[i] > 0 {
        parts.push(format!("+{} not shown", t.beyond[i]));
    }
    parts.join(" · ")
}

/// The shown part of `g` (with `changes` of a [`compare`]d graph, if any), noted and laid out.
/// Deterministic: the same inputs give the same projection.
pub fn project(
    g: &Graph,
    t: &Traversal,
    host: &Assessments,
    changes: Option<&Comparison>,
) -> Projection {
    let src_nodes: Vec<usize> = (0..g.nodes.len()).filter(|&i| t.shown(i)).collect();
    let src_edges: Vec<usize> = (0..g.edges.len())
        .filter(|&k| t.follow[k] && t.shown(g.edges[k].from) && t.shown(g.edges[k].to))
        .collect();
    let node_change = |i: usize| changes.map_or(Change::Same, |c| c.nodes[i]);
    let edge_change = |k: usize| changes.map_or(Change::Same, |c| c.edges[k]);
    let on_cycle = |i: usize| {
        src_edges
            .iter()
            .any(|&k| t.cyclic[k] && (g.edges[k].from == i || g.edges[k].to == i))
    };
    let nodes: Vec<Node> = src_nodes
        .iter()
        .map(|&i| {
            let n = &g.nodes[i];
            let a = assessment(host, &n.id);
            let note = note(t, i, a, node_change(i), on_cycle(i));
            let (w, h) = node_size(&n.name);
            let reach = |hop: Option<Hop>, word: &str| {
                hop.filter(|_| i != t.focus)
                    .map(|h| format!("{word} {}", hops_text(h)))
            };
            let reached = [reach(t.inb[i], "inbound"), reach(t.out[i], "outbound")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
            let mut properties = vec![
                Property {
                    name: "Node",
                    value: n.name.clone(),
                },
                Property {
                    name: "Stable id",
                    value: n.id.clone(),
                },
                Property {
                    name: "Reached",
                    value: if i == t.focus {
                        "the focus".into()
                    } else {
                        reached.join("; ")
                    },
                },
            ];
            if i != t.focus {
                properties.push(Property {
                    name: "Host says",
                    value: a.status.word().into(),
                });
                properties.push(Property {
                    name: "Severity",
                    value: a.severity.clone().unwrap_or_else(|| "not given".into()),
                });
                properties.push(Property {
                    name: "Evidence",
                    value: if a.evidence.is_empty() {
                        "none given".into()
                    } else {
                        a.evidence.join("; ")
                    },
                });
            }
            if let Some(w) = node_change(i).word() {
                properties.push(Property {
                    name: "Comparison",
                    value: w.into(),
                });
            }
            if t.beyond[i] > 0 {
                properties.push(Property {
                    name: "Not shown",
                    value: format!("{} links past the depth or node limit", t.beyond[i]),
                });
            }
            // Room for the " · selected" the renderer adds to a picked node's note.
            let size = (w.max((note.chars().count() + 11) as f32 * 6.0 + 24.0), h);
            Node {
                id: n.id.clone(),
                name: n.name.clone(),
                size,
                note,
                properties,
                class: None,
            }
        })
        .collect();
    let at = |i: usize| src_nodes.binary_search(&i).expect("a shown node");
    let edges: Vec<Edge> = src_edges
        .iter()
        .map(|&k| {
            let e = &g.edges[k];
            let mut name = e.name.clone();
            let mut properties = vec![
                Property {
                    name: "Edge",
                    value: format!("{} {} {}", g.nodes[e.from].name, e.name, g.nodes[e.to].name),
                },
                Property {
                    name: "Stable id",
                    value: e.id.clone(),
                },
            ];
            if t.cyclic[k] {
                name.push_str(" · cycle");
                properties.push(Property {
                    name: "Cycle",
                    value: "its ends reach each other along followed edges".into(),
                });
            }
            if let Some(w) = edge_change(k).word() {
                name = format!("{name} · {w}");
                properties.push(Property {
                    name: "Comparison",
                    value: w.into(),
                });
            }
            Edge {
                id: e.id.clone(),
                from: at(e.from),
                to: at(e.to),
                kind: e.kind,
                name,
                ends: None,
                properties,
            }
        })
        .collect();
    let graph = Graph { nodes, edges };
    let layout = columns(&graph, t, &src_nodes, COLUMN_GAP);
    Projection {
        graph,
        layout,
        nodes: src_nodes,
        edges: src_edges,
    }
}

/// Column `0` holds the focus, `-d` the inbound nodes `d` hops away, `+d` the outbound ones.
/// Columns are filled outward from the focus; within one, nodes are ordered by the mean row of
/// their neighbours in the column nearer the focus, ties by graph order.
// shortcut: edges between nodes of one column, or that skip columns, are straight lines and may
// cross a node; route them around when a fixture shows it matters.
fn columns(g: &Graph, t: &Traversal, src: &[usize], gap: f32) -> Layout {
    let col = |s: usize| match t.side(src[s]) {
        None => 0i64,
        Some((Side::In, h)) => -(h.depth as i64),
        Some((Side::Out, h)) => h.depth as i64,
    };
    let mut by_col: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for s in 0..g.nodes.len() {
        by_col.entry(col(s)).or_default().push(s);
    }
    let mut row = vec![0.0f32; g.nodes.len()];
    let lo = by_col.keys().next().copied().unwrap_or(0);
    let hi = by_col.keys().last().copied().unwrap_or(0);
    let outward = (1..=hi).chain((lo..=-1).rev());
    for c in std::iter::once(0).chain(outward) {
        let Some(members) = by_col.get_mut(&c) else {
            continue;
        };
        let nearer = c - c.signum();
        let mut keyed: Vec<(f32, usize)> = members
            .iter()
            .map(|&s| {
                let near: Vec<f32> = g
                    .edges
                    .iter()
                    .filter_map(|e| {
                        if e.from == s {
                            Some(e.to)
                        } else if e.to == s {
                            Some(e.from)
                        } else {
                            None
                        }
                    })
                    .filter(|&j| c != 0 && col(j) == nearer)
                    .map(|j| row[j])
                    .collect();
                (
                    if near.is_empty() {
                        f32::MAX
                    } else {
                        near.iter().sum::<f32>() / near.len() as f32
                    },
                    s,
                )
            })
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        *members = keyed.into_iter().map(|(_, s)| s).collect();
        for (r, &s) in members.iter().enumerate() {
            row[s] = r as f32;
        }
    }
    let mut nodes = vec![Rect::default(); g.nodes.len()];
    let mut x = 0.0;
    // Columns left to right; the focus column is centred on x = 0 afterwards.
    let mut focus_mid = 0.0;
    for (&c, members) in &by_col {
        let w = members
            .iter()
            .map(|&s| g.nodes[s].size.0)
            .fold(0.0, f32::max);
        let h: f32 = members.iter().map(|&s| g.nodes[s].size.1).sum::<f32>()
            + ROW_GAP * members.len().saturating_sub(1) as f32;
        let mut y = -h / 2.0;
        for &s in members {
            let (nw, nh) = g.nodes[s].size;
            nodes[s] = Rect {
                x: x + (w - nw) / 2.0,
                y,
                w: nw,
                h: nh,
            };
            y += nh + ROW_GAP;
        }
        if c == 0 {
            focus_mid = x + w / 2.0;
        }
        x += w + gap;
    }
    for r in &mut nodes {
        r.x -= focus_mid;
    }
    let edges = crate::route(g, &nodes);
    let bounds = nodes
        .iter()
        .skip(1)
        .fold(nodes.first().copied().unwrap_or_default(), |b, r| {
            b.union(r)
        });
    Layout {
        nodes,
        edges,
        bounds,
    }
}

// ---- A generic fixture ----

fn fixture_node(id: &str, name: &str) -> Node {
    Node {
        id: id.into(),
        name: name.into(),
        note: String::new(),
        size: node_size(name),
        properties: Vec::new(),
        class: None,
    }
}

fn graph(nodes: &[(&str, &str)], edges: &[(&str, &str, &str, &str)]) -> Graph {
    let nodes: Vec<Node> = nodes
        .iter()
        .map(|(id, name)| fixture_node(id, name))
        .collect();
    let index = |id: &str| {
        nodes
            .iter()
            .position(|n| n.id == id)
            .expect("a fixture node")
    };
    let edges = edges
        .iter()
        .map(|&(id, from, ty, to)| Edge {
            id: id.into(),
            from: index(from),
            to: index(to),
            kind: EdgeKind::Link,
            name: ty.into(),
            ends: None,
            properties: Vec::new(),
        })
        .collect();
    Graph { nodes, edges }
}

const SERVICES: [(&str, &str); 12] = [
    ("web", "Web shop"),
    ("api", "Order API"),
    ("auth", "Auth"),
    ("cat", "Catalogue"),
    ("search", "Search"),
    ("pay", "Payments"),
    ("ledger", "Ledger"),
    ("db", "Orders DB"),
    ("queue", "Event queue"),
    ("mail", "Mailer"),
    ("report", "Reporting"),
    ("cfg", "Config"),
];

/// `a depends on b`, by type. Two cycles (Order API and Payments call each other; Catalogue and
/// Search too), duplicate paths (Order API both reads and writes Orders DB) and several routes
/// to Orders DB and Config.
const DEPENDS: [(&str, &str, &str, &str); 19] = [
    ("d01", "web", "calls", "api"),
    ("d02", "web", "calls", "auth"),
    ("d03", "web", "calls", "cat"),
    ("d04", "api", "calls", "auth"),
    ("d05", "api", "calls", "pay"),
    ("d06", "api", "writes", "db"),
    ("d07", "api", "reads", "db"),
    ("d08", "api", "publishes", "queue"),
    ("d09", "pay", "calls", "ledger"),
    ("d10", "pay", "calls", "api"),
    ("d11", "ledger", "writes", "db"),
    ("d12", "mail", "consumes", "queue"),
    ("d13", "report", "reads", "db"),
    ("d14", "report", "consumes", "queue"),
    ("d15", "cat", "calls", "search"),
    ("d16", "search", "reads", "cat"),
    ("d17", "api", "reads", "cfg"),
    ("d18", "auth", "reads", "cfg"),
    ("d19", "pay", "reads", "cfg"),
];

/// A dependency graph of twelve services (an edge `a → b`: a depends on b), with no app behind it.
pub fn dependencies() -> Graph {
    graph(&SERVICES, &DEPENDS)
}

/// The same services with a proposed change: a fraud check between Payments and Orders DB,
/// and Reporting no longer consuming the event queue.
pub fn dependencies_proposed() -> Graph {
    let mut nodes = SERVICES.to_vec();
    nodes.push(("fraud", "Fraud check"));
    let mut edges: Vec<_> = DEPENDS.iter().copied().filter(|e| e.0 != "d14").collect();
    edges.extend([
        ("d20", "pay", "calls", "fraud"),
        ("d21", "fraud", "reads", "db"),
    ]);
    graph(&nodes, &edges)
}

/// What a host might say about a change to Orders DB: its own judgement, not the widget's.
pub fn orders_db_assessment() -> Assessments {
    let a = |status, severity: Option<&str>, evidence: &[&str]| Assessment {
        status,
        severity: severity.map(Into::into),
        evidence: evidence.iter().map(|s| s.to_string()).collect(),
    };
    BTreeMap::from([
        (
            "api".into(),
            a(
                Status::Direct,
                Some("high"),
                &["writes every order", "reads order status"],
            ),
        ),
        (
            "ledger".into(),
            a(Status::Direct, Some("medium"), &["writes settlements"]),
        ),
        (
            "report".into(),
            a(Status::Direct, Some("low"), &["nightly read only"]),
        ),
        (
            "web".into(),
            a(
                Status::Indirect,
                Some("high"),
                &["checkout goes through Order API"],
            ),
        ),
        ("pay".into(), a(Status::Indirect, None, &[])),
        (
            "cfg".into(),
            a(Status::Unaffected, None, &["no schema link"]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(focus: &str, direction: Direction, depth: usize) -> Query {
        Query {
            focus: focus.into(),
            direction,
            depth,
            types: BTreeSet::new(),
            limit: usize::MAX,
        }
    }

    fn ids(g: &Graph, t: &Traversal, side: Side) -> Vec<(String, usize, usize)> {
        let mut v: Vec<_> = (0..g.nodes.len())
            .filter_map(|i| {
                t.side(i)
                    .filter(|(s, _)| *s == side)
                    .map(|(_, h)| (g.nodes[i].id.clone(), h.depth, h.paths))
            })
            .collect();
        v.sort();
        v
    }

    fn t3(id: &str, d: usize, p: usize) -> (String, usize, usize) {
        (id.into(), d, p)
    }

    #[test]
    fn outbound_follows_edges_counts_paths_and_stops_at_depth() {
        let g = dependencies();
        let t = traverse(&g, &q("web", Direction::Outbound, 1)).expect("web");
        assert_eq!(
            ids(&g, &t, Side::Out),
            [t3("api", 1, 1), t3("auth", 1, 1), t3("cat", 1, 1)]
        );
        assert!(ids(&g, &t, Side::In).is_empty());
        let web = g.node_index("web").expect("web");
        assert_eq!(
            t.beyond[web], 0,
            "every neighbour of the focus is shown at depth 1"
        );
        assert_eq!(
            t.beyond[g.node_index("api").expect("api")],
            5,
            "Order API: Payments, Orders DB twice, Event queue, Config; Auth is shown"
        );
        let t = traverse(&g, &q("web", Direction::Outbound, 2)).expect("web");
        // Orders DB two ways from Order API (reads and writes): two shortest paths; Config via
        // Order API and via Auth.
        assert_eq!(
            ids(&g, &t, Side::Out),
            [
                t3("api", 1, 1),
                t3("auth", 1, 1),
                t3("cat", 1, 1),
                t3("cfg", 2, 2),
                t3("db", 2, 2),
                t3("pay", 2, 1),
                t3("queue", 2, 1),
                t3("search", 2, 1)
            ]
        );
        assert!(!t.truncated);
    }

    #[test]
    fn inbound_goes_against_the_edges() {
        let g = dependencies();
        let t = traverse(&g, &q("db", Direction::Inbound, 3)).expect("db");
        assert_eq!(
            ids(&g, &t, Side::In),
            [
                t3("api", 1, 2),
                t3("ledger", 1, 1),
                t3("pay", 2, 3),
                t3("report", 1, 1),
                t3("web", 2, 2)
            ]
        );
        assert!(ids(&g, &t, Side::Out).is_empty());
        let t = traverse(&g, &q("db", Direction::Outbound, 3)).expect("db");
        assert_eq!(t.reached(), 0, "Orders DB depends on nothing");
    }

    #[test]
    fn both_directions_place_a_node_on_its_nearer_side() {
        let g = dependencies();
        let t = traverse(&g, &q("api", Direction::Both, 1)).expect("api");
        let pay = g.node_index("pay").expect("pay");
        // Payments calls Order API and Order API calls Payments: one hop both ways, drawn outbound.
        assert_eq!(t.side(pay), Some((Side::Out, Hop { depth: 1, paths: 1 })));
        assert_eq!(t.inb[pay], Some(Hop { depth: 1, paths: 1 }));
        assert_eq!(ids(&g, &t, Side::In), [t3("web", 1, 1)]);
    }

    #[test]
    fn cycles_are_marked_on_followed_edges_only() {
        let g = dependencies();
        let t = traverse(&g, &q("web", Direction::Outbound, 4)).expect("web");
        let cyclic: Vec<&str> = g
            .edges
            .iter()
            .zip(&t.cyclic)
            .filter(|(_, c)| **c)
            .map(|(e, _)| e.id.as_str())
            .collect();
        assert_eq!(cyclic, ["d05", "d10", "d15", "d16"]);
        let only_calls = Query {
            types: BTreeSet::from(["calls".to_owned()]),
            ..q("web", Direction::Outbound, 4)
        };
        let t = traverse(&g, &only_calls).expect("web");
        let cyclic: Vec<&str> = g
            .edges
            .iter()
            .zip(&t.cyclic)
            .filter(|(_, c)| **c)
            .map(|(e, _)| e.id.as_str())
            .collect();
        assert_eq!(
            cyclic,
            ["d05", "d10"],
            "Search reads Catalogue: not a followed type, so no cycle"
        );
        assert!(
            !t.shown(g.node_index("db").expect("db")),
            "Orders DB is reached only by reads and writes"
        );
    }

    #[test]
    fn the_node_limit_truncates_and_says_so() {
        let g = dependencies();
        let t = traverse(
            &g,
            &Query {
                limit: 2,
                ..q("web", Direction::Outbound, 3)
            },
        )
        .expect("web");
        assert_eq!(t.reached(), 2);
        assert!(t.truncated);
        assert_eq!(
            t.beyond[g.node_index("web").expect("web")],
            1,
            "Catalogue did not fit"
        );
        assert!(traverse(&g, &q("nobody", Direction::Both, 1)).is_none());
    }

    #[test]
    fn paths_to_a_node_cover_every_shortest_route_and_nothing_else() {
        let g = dependencies();
        let t = traverse(&g, &q("web", Direction::Outbound, 3)).expect("web");
        let db = g.node_index("db").expect("db");
        let ids: Vec<&str> = t
            .paths_to(&g, db)
            .into_iter()
            .map(|k| g.edges[k].id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["d01", "d06", "d07"],
            "web→api, then api reads and writes db; not via Payments, a hop longer"
        );
        let t = traverse(&g, &q("db", Direction::Inbound, 3)).expect("db");
        let web = g.node_index("web").expect("web");
        let ids: Vec<&str> = t
            .paths_to(&g, web)
            .into_iter()
            .map(|k| g.edges[k].id.as_str())
            .collect();
        assert_eq!(ids, ["d01", "d06", "d07"]);
        assert!(t.paths_to(&g, t.focus).is_empty());
    }

    #[test]
    fn the_host_says_what_is_affected_and_silence_is_unknown() {
        let g = dependencies();
        let host = orders_db_assessment();
        let t = traverse(&g, &q("db", Direction::Inbound, 2)).expect("db");
        let p = project(&g, &t, &host, None);
        let note = |id: &str| {
            p.graph.nodes[p.graph.node_index(id).expect("shown")]
                .note
                .clone()
        };
        assert_eq!(note("db"), "focus");
        assert_eq!(
            note("api"),
            "in 1 hop, 2 paths · direct impact, high · cycle"
        );
        assert_eq!(note("pay"), "in 2 hops, 3 paths · indirect impact · cycle");
        assert_eq!(note("web"), "in 2 hops, 2 paths · indirect impact, high");
        // Reporting is one hop away, but nothing here infers more than the host said.
        assert_eq!(note("report"), "in 1 hop · direct impact, low");
        let host = Assessments::new();
        let p = project(&g, &t, &host, None);
        assert!(
            p.graph
                .nodes
                .iter()
                .filter(|n| n.id != "db")
                .all(|n| n.note.contains("impact unknown"))
        );
    }

    #[test]
    fn comparison_marks_additions_removals_without_claiming_causes() {
        let c = compare(&dependencies(), &dependencies_proposed());
        let change = |id: &str| c.nodes[c.graph.node_index(id).expect("in the union")];
        assert_eq!(change("fraud"), Change::Added);
        assert_eq!(change("db"), Change::Same);
        let edge = |id: &str| c.edges[c.graph.edge_index(id).expect("in the union")];
        assert_eq!(
            (edge("d14"), edge("d20"), edge("d21"), edge("d01")),
            (Change::Removed, Change::Added, Change::Added, Change::Same)
        );
        let d14 = &c.graph.edges[c.graph.edge_index("d14").expect("kept")];
        assert_eq!(
            (
                c.graph.nodes[d14.from].id.as_str(),
                c.graph.nodes[d14.to].id.as_str()
            ),
            ("report", "queue")
        );
        let t = traverse(&c.graph, &q("db", Direction::Inbound, 2)).expect("db");
        let p = project(&c.graph, &t, &orders_db_assessment(), Some(&c));
        let fraud = &p.graph.nodes[p.graph.node_index("fraud").expect("shown")];
        assert_eq!(fraud.note, "in 1 hop · impact unknown · added in proposed");
        let words: String = p
            .graph
            .nodes
            .iter()
            .map(|n| n.note.clone())
            .chain(p.graph.edges.iter().map(|e| e.name.clone()))
            .collect();
        for claim in ["caused", "because", "will break"] {
            assert!(!words.contains(claim), "{claim}");
        }
    }

    #[test]
    fn columns_put_inbound_left_and_outbound_right_deterministically() {
        let g = dependencies();
        let t = traverse(&g, &q("api", Direction::Both, 2)).expect("api");
        let p = project(&g, &t, &Assessments::new(), None);
        assert_eq!(p, project(&g, &t, &Assessments::new(), None));
        let x = |id: &str| {
            p.layout.nodes[p.graph.node_index(id).expect("shown")]
                .center()
                .x
        };
        assert!(x("api").abs() < 0.5, "the focus is centred");
        assert!(x("web") < 0.0 && x("db") > 0.0 && x("ledger") > x("pay"));
        for (a, b) in p
            .layout
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(i, a)| p.layout.nodes[i + 1..].iter().map(move |b| (a, b)))
        {
            let apart =
                a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
        assert_eq!(p.graph.edges.len(), p.edges.len());
        assert!(
            p.edges
                .iter()
                .all(|&k| t.shown(g.edges[k].from) && t.shown(g.edges[k].to))
        );
    }

    #[test]
    fn a_tree_is_compact_and_every_node_hangs_from_the_focus() {
        // A hub with 60 leaves, one of which has a leaf of its own; and the services both ways.
        let names: Vec<String> = (0..62).map(|i| format!("n{i}")).collect();
        let nodes: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), n.as_str())).collect();
        let mut edges: Vec<_> = (1..61)
            .map(|i| (names[i].as_str(), names[i].as_str(), "owned by", "n0"))
            .collect();
        edges.push(("x", "n61", "owned by", "n60"));
        for (g, focus) in [(graph(&nodes, &edges), "n0"), (dependencies(), "api")] {
            let t = traverse(&g, &q(focus, Direction::Both, 3)).expect("the focus");
            let flat = project(&g, &t, &Assessments::new(), None);
            let area = |l: &Layout| l.bounds.w * l.bounds.h;
            for names in [false, true] {
                let (p, routes) = flat.clone().as_tree(&t, &Assessments::new(), None, names);
                assert!(names || area(&p.layout) < area(&flat.layout) / 2.0);
                let rects = &p.layout.nodes;
                for (i, a) in rects.iter().enumerate() {
                    for b in &rects[i + 1..] {
                        let apart = a.x + a.w <= b.x
                            || b.x + b.w <= a.x
                            || a.y + a.h <= b.y
                            || b.y + b.h <= a.y;
                        assert!(apart, "{a:?} overlaps {b:?}");
                    }
                }
                let on = |r: &Rect, p: &Point| {
                    (r.x - 0.1..=r.x + r.w + 0.1).contains(&p.x)
                        && (r.y - 0.1..=r.y + r.h + 0.1).contains(&p.y)
                };
                let mut linked = BTreeSet::new();
                for (e, r) in p.graph.edges.iter().zip(&routes) {
                    let ends = (r.points.first().expect("a line"), r.points.last().expect("one"));
                    assert!(on(&rects[e.from], ends.0) && on(&rects[e.to], ends.1), "{}", e.id);
                    if r.hangs.is_some() {
                        linked.extend([e.from, e.to]);
                        let bent = |w: &[Point]| w[0].x != w[1].x && w[0].y != w[1].y;
                        assert!(r.points.len() == 2 || !r.points.windows(2).any(bent));
                    }
                }
                assert_eq!(linked.len(), p.graph.nodes.len(), "no node is left hanging");
                assert!(p.graph.nodes.iter().all(|n| !n.note.contains("hop")));
            }
        }
    }
}
