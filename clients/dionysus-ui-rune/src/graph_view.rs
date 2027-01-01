//! DUK §8 on Rune: the one graph renderer. It draws a laid-out [`Graph`] (lines and heads in one
//! `Shape` under absolutely placed node and edge-label elements) in the look's tokens, and leaves
//! state, gestures and keys to the view that owns it: the Filmology model diagram and the
//! graph-engine gallery both draw through here, so there is one way a graph looks and reads.
//! Elements are laid out in [`tab_order`], so Tab follows the engine's order; their keys are
//! `node-{id}` and `edge-{index}`.
//!
//! [`GraphEditor`] is the editing state an owning view keeps over a host's graph: the shown
//! snapshot, presentation moves, the selection, waiting proposals and the name field. The graph
//! gallery and the showcase both use it, so edits behave one way.

use crate::render::Skin;
use std::collections::BTreeSet;

use digitalrust_view::{DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramViewState, DiagramViewStateFields, ViewId};
use dionysus_visualization::edit::{EditEvent, GraphHost, HostAnswer, ItemId, Moves, Proposal, ProposalId, Proposals, Snapshot, refresh};
use dionysus_visualization::select::{Mods, MultiSelection, tab_order};
use dionysus_visualization::{CLASS_HEADER, Edge, EdgeKind, EdgeLabel, Graph, Item, Layout, Node, Part, Point, Rect, Viewport, class_rows, dashes, heads, labels, layout, pt};
use rune::{Drag, El, LineCap, LiveRegion, Phase, Shape, TextEdit, TextStyle, Tx, canvas, col, row, text};

/// Editing a host's graph by stable id. A node drag is a presentation move kept in this view
/// ([`Moves`]); rename, connect and delete are proposals the host answers
/// ([`GraphEditor::answer_waiting`]), after which the selection follows the ids.
pub struct GraphEditor {
    pub host: GraphHost,
    /// The host's snapshot this view draws.
    pub shown: Snapshot,
    /// The layout before presentation moves.
    pub base: Layout,
    pub layout: Layout,
    pub labels: Vec<EdgeLabel>,
    pub view: Viewport,
    pub selection: MultiSelection,
    pub moves: Moves,
    pub proposals: Proposals,
    /// The name field: the primary item's name, to rename it.
    pub name: TextEdit,
    /// The pan, or the dragged node's corner, when a drag began.
    pub grab: Point,
    /// The dragged node's move before the drag, put back on cancel.
    pub before: Option<Point>,
    /// Moves to take back, newest last: the node and where it was moved to before (`None`: where
    /// the layout put it). Only presentation moves: the host owns what its accepted changes undo to.
    pub undo: Vec<Step>,
    /// Moves taken back, to make again.
    pub redo: Vec<Step>,
}

/// A node's id and its move before the step.
pub type Step = (String, Option<Point>);

impl GraphEditor {
    /// `graph` owned by a new reference host, fitted into `size`.
    pub fn new(graph: Graph, size: (f32, f32)) -> GraphEditor {
        let host = GraphHost::new(graph);
        let shown = host.current.clone();
        let base = layout(&shown.graph);
        let labels = labels(&shown.graph, &base);
        let view = Viewport::fit(size, &base.bounds);
        GraphEditor { host, shown, layout: base.clone(), base, labels, view, selection: MultiSelection::default(), moves: Moves::default(), proposals: Proposals::default(), name: TextEdit::default(), grab: pt(0.0, 0.0), before: None, undo: Vec::new(), redo: Vec::new() }
    }

    /// The pins as a diagram view state in Dafrion's format (ADR-023), keyed by each node's
    /// occurrence in `view`; a node's IRI is `urn:digitalrust:<component>:<kind>:<id>`, `kind`
    /// naming what the graph's nodes are (an entity type, for a model diagram). Fails only on
    /// more pins than a view state holds.
    pub fn view_state(&self, view: &ViewId, component: &str, kind: &str) -> Result<DiagramViewState, String> {
        DiagramViewState::new(DiagramViewStateFields { schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION, pins: self.moves.pins(view, component, kind), collapsed: BTreeSet::new(), hidden: BTreeSet::new() }).map_err(|e| e.to_string())
    }

    /// Takes the pins of this graph's nodes from a view state, and lays out again.
    pub fn load_view_state(&mut self, state: &DiagramViewState, view: &ViewId, component: &str, kind: &str) {
        let ids: Vec<String> = self.shown.graph.nodes.iter().map(|n| n.id.clone()).collect();
        self.moves.load_pins(state.pins(), ids.iter().map(String::as_str), view, component, kind);
        self.undo.clear();
        self.redo.clear();
        self.relayout();
    }

    pub fn relayout(&mut self) {
        self.layout = self.base.clone();
        self.moves.apply(&self.shown.graph, &mut self.layout);
        self.labels = labels(&self.shown.graph, &self.layout);
    }

    /// A new snapshot from the host: the selection follows its ids, waiting proposals whose
    /// items changed go stale, moves stay (by id), and the camera stays where it was.
    pub fn adopt(&mut self, next: Snapshot) {
        self.selection.items = refresh(&self.shown.graph, &next, &self.selection.items, &mut self.proposals);
        self.shown = next;
        self.base = layout(&self.shown.graph);
        self.relayout();
        self.view.clamp(&self.layout.bounds);
        self.load_name();
    }

    /// Queues `p` against the shown revision.
    pub fn propose(&mut self, p: Proposal) -> ProposalId {
        self.proposals.propose(p, &self.shown)
    }

    /// The host answers every waiting proposal, oldest first; each accepted one publishes a
    /// revision the view adopts before the next is answered.
    pub fn answer_waiting(&mut self) {
        let ids: Vec<ProposalId> = self.proposals.waiting().map(|(id, _)| id).collect();
        for id in ids {
            // An earlier answer's refresh may have marked this one stale.
            let Some(e) = self.proposals.get(id).filter(|e| e.answer.is_none()) else { continue };
            let answer = self.host.answer(&e.proposal.clone(), e.at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            // The entry was just found waiting, so the answer is taken.
            if self.proposals.answer(id, answer).is_ok() && accepted {
                self.adopt(self.host.current.clone());
            }
        }
    }

    /// Selects `item` (Ctrl toggles, Shift adds); the name field shows the primary item's name.
    pub fn select(&mut self, item: Option<Item>, mods: Mods) {
        self.selection.press(item, mods);
        self.load_name();
    }

    fn load_name(&mut self) {
        let g = &self.shown.graph;
        let name = match self.selection.primary() {
            Some(Item::Node(i)) => g.nodes.get(i).map(|n| n.name.clone()),
            Some(Item::Edge(i)) => g.edges.get(i).map(|e| e.name.clone()),
            None => None,
        };
        self.name = TextEdit::new(name.unwrap_or_default());
    }

    pub fn primary_id(&self) -> Option<ItemId> {
        ItemId::of(self.selection.primary()?, &self.shown.graph)
    }

    /// The first two selected nodes, in the order picked.
    pub fn pair(&self) -> Option<(String, String)> {
        let mut ids = self.selection.items.iter().filter_map(|&it| match it {
            Item::Node(i) => self.shown.graph.nodes.get(i).map(|n| n.id.clone()),
            Item::Edge(_) => None,
        });
        Some((ids.next()?, ids.next()?))
    }

    pub fn connect(&mut self) {
        if let Some((from, to)) = self.pair() {
            self.propose(Proposal::Connect { from, to, kind: EdgeKind::Link, name: "links".into() });
        }
    }

    pub fn delete(&mut self) {
        if let Some(item) = self.primary_id() {
            self.propose(Proposal::Delete { item });
        }
    }

    /// Proposes the name field's text for the primary item.
    pub fn rename(&mut self) {
        let to = self.name.text.as_str().trim().to_owned();
        if let Some(item) = self.primary_id().filter(|_| !to.is_empty()) {
            self.propose(Proposal::Rename { item, to });
        }
    }

    /// A presentation move of node `id` to `to`, logged.
    pub fn move_node(&mut self, id: &str, to: Point) {
        let before = self.moves.0.get(id).copied();
        if let Some(ev) = self.moves.move_node(&self.shown.graph, id, to) {
            self.proposals.log.push(ev);
            self.undo.push((id.to_owned(), before));
            self.redo.clear();
        }
        self.relayout();
    }

    /// Takes back the last presentation move, logged; nothing is sent to the host.
    pub fn undo_move(&mut self) {
        if let Some(step) = self.step_from(|ed| &mut ed.undo) {
            self.redo.push(step);
        }
    }

    /// Makes the last move taken back again.
    pub fn redo_move(&mut self) {
        if let Some(step) = self.step_from(|ed| &mut ed.redo) {
            self.undo.push(step);
        }
    }

    /// Applies the newest step whose node is still in the graph, and returns the one reversing it.
    fn step_from(&mut self, steps: fn(&mut GraphEditor) -> &mut Vec<Step>) -> Option<Step> {
        while let Some((id, to)) = steps(self).pop() {
            let Some(i) = self.shown.graph.node_index(&id) else { continue };
            let was = self.put(&id, to);
            self.relayout();
            let at = self.layout.nodes[i];
            self.proposals.log.push(EditEvent::Moved { name: self.shown.graph.nodes[i].name.clone(), to: pt(at.x, at.y) });
            return Some((id, was));
        }
        None
    }

    /// Sets or clears the move of `id`; returns the one it had.
    fn put(&mut self, id: &str, at: Option<Point>) -> Option<Point> {
        match at {
            Some(p) => self.moves.0.insert(id.to_owned(), p),
            None => self.moves.0.remove(id),
        }
    }

    /// Dragging node `i` moves it in this view only, logged when it ends; a cancelled drag puts
    /// back where it was before, an earlier move included.
    pub fn drag_node(&mut self, i: usize, g: &Drag) {
        let (Some(id), Some(r)) = (self.shown.graph.nodes.get(i).map(|n| n.id.clone()), self.layout.nodes.get(i).copied()) else { return };
        let z = self.view.zoom;
        let to = pt(self.grab.x + g.dx / z, self.grab.y + g.dy / z);
        match g.phase {
            Phase::Down => (self.grab, self.before) = (pt(r.x, r.y), self.moves.0.get(&id).copied()),
            Phase::Move => {
                self.moves.0.insert(id, to);
                self.relayout();
            }
            Phase::Up if g.cancelled() => {
                self.put(&id, self.before);
                self.relayout();
            }
            Phase::Up if g.dx.abs() >= 4.0 || g.dy.abs() >= 4.0 => {
                // One step from before the drag, not from its last frame.
                self.put(&id, self.before);
                self.move_node(&id, to);
            }
            Phase::Up => {}
        }
    }
}

/// What to draw: a graph where `layout` put it, through `view`'s camera.
pub struct GraphView<'a> {
    pub graph: &'a Graph,
    pub layout: &'a Layout,
    pub labels: &'a [EdgeLabel],
    pub view: Viewport,
    pub selected: &'a [Item],
    /// One-line nodes on bent lines; `None` for boxes on straight ones.
    pub rows: Option<Rows<'a>>,
}

/// How a compact drawing shows its graph: each node on one line, after its icon.
pub struct Rows<'a> {
    /// Per edge, the line from its `from` node to its `to` node; empty when it is not drawn.
    pub routes: &'a [Vec<Point>],
    /// The icon of the node with this id.
    pub icon: &'a dyn Fn(&str) -> Option<&'static rune::Icon>,
}

/// Opens node `usize` for editing in place: its name (`None`) or a member row (compartment, row).
pub type Open<S> = fn(&mut S, usize, Option<(usize, usize)>, &mut Tx);

/// What the owning view does when a person acts on an element. Plain function pointers, so the
/// renderer holds no state of its own.
pub struct Hooks<S> {
    /// A node or an edge label pressed, by pointer or by Return or Space; `Tx::mods` says
    /// whether Ctrl or Shift was held.
    pub press: fn(&mut S, Item, &mut Tx),
    /// An element took focus: the view reveals it.
    pub focus: fn(&mut S, Item),
    /// A node dragged; `None` for a read-only view (a node then only presses).
    pub drag_node: Option<fn(&mut S, usize, &mut Drag, &mut Tx)>,
    /// A node double-pressed (`None`; for a class box, its name), or one of a class box's member
    /// rows pressed (the compartment and row): the view edits or opens it. `None` for a read-only view, whose
    /// rows are then plain text.
    pub open: Option<Open<S>>,
}

/// What a node's box holds, given its screen rectangle, the zoom and whether it is selected.
pub type NodeLook = fn(&Node, &Rect, f32, bool, &Skin) -> El;
/// Draws one edge between two screen points onto the shape, given whether it is selected.
pub type EdgeLook = fn(Shape, &Edge, Point, Point, bool, &Skin) -> Shape;

/// A host's own look for nodes and edges, each `None` for the plain one. Places, selection, focus
/// and what assistive technology hears stay the renderer's.
#[derive(Clone, Copy, Default)]
pub struct Custom {
    pub node: Option<NodeLook>,
    pub edge: Option<EdgeLook>,
}

/// Below this zoom a class box shows its name only (semantic zoom); its rows stay in the model.
pub const ROWS_FROM_ZOOM: f32 = 0.4;

/// The look's focus ring around `e`.
/// A legend inside its drawing: `rows` on an opaque panel in the bottom-left corner, so the
/// drawing can take the legend's room. `None` without rows. The zoom badge is top-left.
pub fn legend_panel(key: &str, label: &str, rows: Vec<El>, frame_h: f32, k: &Skin) -> Option<El> {
    const PAD: f32 = 6.0;
    let n = rows.len() as f32;
    if n == 0.0 {
        return None;
    }
    let gap = k.s(2.0);
    let h = n * k.ty.small.line_height.max(14.0) + (n - 1.0) * gap + 2.0 * PAD + 2.0;
    Some(col().key(key).absolute(8.0, (frame_h - h - 8.0).max(8.0)).padding(PAD).gap(gap).radius(4.0).fill(k.c.page).border(1.0, k.c.border_base).role("list").label(label).children(rows))
}

/// The height [`legend_panel`] takes with `rows` rows, and its gap, for Fit to keep clear.
/// shortcut: a 16-point line assumed (small text in every theme today); measure if one differs.
pub fn legend_room(rows: usize) -> f32 {
    if rows == 0 { 0.0 } else { rows as f32 * 18.0 + 24.0 }
}

/// Fits `bounds` above a legend of `rows` rows at the bottom of a `size` drawing.
pub fn fit_above_legend(size: (f32, f32), bounds: &Rect, rows: usize) -> Viewport {
    let room = legend_room(rows).min(size.1 / 2.0);
    Viewport { size, ..Viewport::fit((size.0, size.1 - room), bounds) }
}

pub fn ring(k: &Skin, e: El) -> El {
    let g = k.look.theme.geometry();
    e.focus_ring(g.focus_width, g.focus_offset, k.c.border_focus)
}

/// One edge from `a` to `b` (screen points) onto `shape`: its line, dashed for realization and
/// dependency, and its heads `size` long. Shared by the drawing and by legends.
#[allow(clippy::too_many_arguments)]
pub fn edge_onto(mut shape: Shape, e: &Edge, a: Point, b: Point, width: f32, size: f32, colour: rune::Color, hollow: rune::Color) -> Shape {
    match e.kind.dash() {
        Some((on, off)) => {
            let z = size / 7.0;
            for [p, q] in dashes(a, b, on * z, off * z) {
                shape = shape.line([p.x, p.y], [q.x, q.y], width, LineCap::Butt, colour);
            }
        }
        None => shape = shape.line([a.x, a.y], [b.x, b.y], width, LineCap::Butt, colour),
    }
    for (head, filled) in heads(e, a, b, size) {
        let head: Vec<[f32; 2]> = head.iter().map(|p| [p.x, p.y]).collect();
        let mut outline = head.clone();
        outline.push(head[0]);
        shape = shape.fill(head, if filled { colour } else { hollow }).stroke(outline, width.max(1.5), colour);
    }
    shape
}

/// Lines and heads in one shape, under the nodes. Composition: a filled diamond at the parent;
/// aggregation: a hollow diamond; inheritance: a hollow triangle at the supertype; realization:
/// the same triangle on a dashed line; link and dependency (dashed): an open arrow at the `to`
/// end; association: a plain thin line, with an open arrow at the one end it is navigable to,
/// if only one. The kind is also written on every edge's label.
fn edges_shape(gv: &GraphView, k: &Skin, custom: &Custom) -> Shape {
    let v = gv.view;
    let (line, chosen, hollow) = (k.c.text_weak, k.c.bg_accent, k.c.layer_01);
    let mut shape = Shape::new();
    if let Some(rows) = &gv.rows {
        // The selected lines last: they share stretches with others.
        for chosen_ones in [false, true] {
            for (i, (e, r)) in gv.graph.edges.iter().zip(rows.routes).enumerate() {
                let sel = gv.selected.contains(&Item::Edge(i));
                let ([p0, p1, ..], [.., q0, q1]) = (r.as_slice(), r.as_slice()) else { continue };
                if sel != chosen_ones {
                    continue;
                }
                let (colour, width) = if sel { (chosen, 3.0) } else { (line, 1.2) };
                for w in r.windows(2) {
                    let (a, b) = (v.to_screen(w[0]), v.to_screen(w[1]));
                    shape = shape.line([a.x, a.y], [b.x, b.y], width, LineCap::Round, colour);
                }
                // Each head sits on the stretch it ends, so one computed there has its tip there.
                let ends = [(*p0, *p1, *p0), (*q0, *q1, *q1)];
                for (a, b, tip) in ends {
                    let (a, b, tip) = (v.to_screen(a), v.to_screen(b), v.to_screen(tip));
                    for (head, filled) in heads(e, a, b, 5.0 * v.zoom.max(0.6)) {
                        if head.first() != Some(&tip) {
                            continue;
                        }
                        let head: Vec<[f32; 2]> = head.iter().map(|p| [p.x, p.y]).collect();
                        let mut outline = head.clone();
                        outline.push(head[0]);
                        shape = shape.fill(head, if filled { colour } else { hollow }).stroke(outline, 1.2, colour);
                    }
                }
            }
        }
        return shape;
    }
    for (i, (e, [a, b])) in gv.graph.edges.iter().zip(&gv.layout.edges).enumerate() {
        let sel = gv.selected.contains(&Item::Edge(i));
        if let Some(f) = custom.edge {
            shape = f(shape, e, v.to_screen(*a), v.to_screen(*b), sel, k);
            continue;
        }
        let colour = if sel { chosen } else { line };
        let width = if sel { 3.5 } else if e.kind == EdgeKind::Association || (e.kind == EdgeKind::Link && e.ends.is_some()) { 1.0 } else { 1.5 };
        shape = edge_onto(shape, e, v.to_screen(*a), v.to_screen(*b), width, 7.0 * v.zoom.max(0.6), colour, hollow);
    }
    shape
}

/// A node's contents as a UML class box: the name compartment («interface» or «abstract» above
/// the name, "selected" under it when selected), then a divider and the rows of each
/// compartment, as [`class_rows`] places them. Rows are pressable when the view edits them.
fn class_box<S: 'static>(n: &Node, i: usize, r: &Rect, z: f32, on: bool, k: &Skin, open: Option<Open<S>>) -> Vec<El> {
    let Some(c) = &n.class else { return Vec::new() };
    let mut head = col().absolute(0.0, 0.0).size(r.w, CLASS_HEADER * z).center().gap(1.0 * z);
    // A lit theme bands the name compartment in the accent, as the design's class headers are.
    if k.depth != dionysus_theme::Depth::Flat {
        head = head.fill(k.accent.alpha(if on { 0.16 } else { 0.08 })).corners([6.0 * z, 6.0 * z, 0.0, 0.0]);
    }
    if !c.tag.is_empty() {
        // The tag line also says "selected", so the header keeps two lines and fits.
        head = head.child(text(if on { format!("{} · selected", c.tag) } else { c.tag.clone() }).font(TextStyle::new(9.0 * z, 650.0)).color(k.c.text_weak));
    } else if c.is_interface {
        head = head.child(text("«interface»").font(TextStyle::new(10.0 * z, 400.0)).color(k.c.text_weak));
    } else if c.is_abstract {
        head = head.child(text("«abstract»").font(TextStyle::new(10.0 * z, 400.0)).color(k.c.text_weak));
    }
    head = head.child(text(n.name.clone()).font(TextStyle::new(13.0 * z, 650.0)).color(k.c.text_strong));
    if on && c.tag.is_empty() {
        head = head.child(text("selected").font(TextStyle::new(10.0 * z, 600.0)).color(k.c.text_weak));
    }
    let mut els = vec![head.a11y_hidden()];
    if z < ROWS_FROM_ZOOM {
        return els;
    }
    let world = Rect { x: 0.0, y: 0.0, w: r.w / z, h: r.h / z };
    let (rows, dividers) = class_rows(&world, c);
    for y in dividers {
        els.push(row().absolute(0.0, y * z).size(r.w, 1.0).fill(k.c.border_base).a11y_hidden());
    }
    for (ci, ri, rr) in rows {
        let words = c.compartments[ci][ri].clone();
        let what = if ci == 0 { "Attribute" } else { "Operation" };
        let mut e = text(words.clone()).font(TextStyle::new(11.0 * z, 400.0)).color(k.c.text_strong).absolute(rr.x * z, rr.y * z).size(rr.w * z, rr.h * z).center_y();
        e = match open {
            Some(f) => ring(
                k,
                e.key(format!("member-{}-{ci}-{ri}", n.id))
                    .role("button")
                    .label(format!("{what} {words} of {}, press to edit", n.name))
                    .focusable(true)
                    .on_press_tx(move |s: &mut S, tx: &mut Tx| f(s, i, Some((ci, ri)), tx))
                    .press_on_return(),
            ),
            None => e.label(format!("{what} {words} of {}", n.name)),
        };
        els.push(e);
    }
    els
}

/// The drawing: a focusable group (key `diagram`, named `label`) holding the edges, the end
/// labels, the nodes, the edge pills and the zoom badge, in that order. The caller adds its own
/// key, wheel and background drag handlers, then [`ring`].
// shortcut: every node and label is an element each frame, on screen or not, so 1,000 nodes pan at
// about 18 frames a second (EVIDENCE.md); cull to the viewport, keeping off-screen items
// reachable by Tab, when large graphs must hold 60 Hz.
pub fn drawing<S: 'static>(gv: &GraphView, k: &Skin, label: String, hooks: Hooks<S>) -> El {
    drawing_with(gv, k, label, hooks, &Custom::default())
}

/// [`drawing`] with the host's own node and edge looks. Not for a compact drawing's edges
/// ([`Rows`] draws those).
pub fn drawing_with<S: 'static>(gv: &GraphView, k: &Skin, label: String, hooks: Hooks<S>, custom: &Custom) -> El {
    let (g, v) = (gv.graph, gv.view);
    let z = v.zoom;
    let (press, focus, drag_node, open) = (hooks.press, hooks.focus, hooks.drag_node, hooks.open);
    let pressed = move |item: Item| move |s: &mut S, tx: &mut Tx| press(s, item, tx);
    let focused = move |item: Item| {
        move |s: &mut S, on: bool, _: &mut Tx| {
            if on {
                focus(s, item);
            }
        }
    };
    let nodes = tab_order(g, gv.layout).into_iter().filter_map(|it| if let Item::Node(i) = it { Some(i) } else { None });
    let node_els = nodes.map(|i| {
        let n = &g.nodes[i];
        let r = v.rect(&gv.layout.nodes[i]);
        let on = gv.selected.contains(&Item::Node(i));
        let note = if on { format!("{} · selected", n.note) } else { n.note.to_owned() };
        let focal = n.class.as_ref().is_some_and(|c| c.focal);
        let mut e = col()
            .key(format!("node-{}", n.id))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .radius(6.0 * z)
            .fill(k.c.layer_02)
            // Selected: a three-point accent border and the word, not the colour alone.
            .border(if on { 3.0 } else if focal { 2.0 } else { 1.0 }, if on || focal { k.c.bg_accent } else { k.c.border_base });
        e = k.card(e, k.c.layer_02, if on { 3.0 } else { 1.0 }, [r.w, r.h, 6.0 * z], on);
        e = if let Some(f) = custom.node {
            e.child(f(n, &r, z, on, k))
        } else if let Some(rows) = &gv.rows {
            let icon = (rows.icon)(&n.id).map(|i| rune::icon(i, 16.0 * z).a11y_hidden());
            let note = (!n.note.is_empty()).then(|| text(n.note.clone()).font(TextStyle::new(10.5 * z, 400.0)).color(k.c.text_weak));
            let name = text(n.name.clone()).font(TextStyle::new(13.0 * z, 600.0)).color(k.c.text_strong);
            e.center().child(row().center_y().gap(6.0 * z).children(icon).child(name).children(note))
        } else if n.class.is_some() {
            e.children(class_box(n, i, &r, z, on, k, open))
        } else {
            e.center()
                .gap(2.0 * z)
                .child(text(n.name.clone()).font(TextStyle::new(13.0 * z, 600.0)).color(k.c.text_strong))
                .child(text(note).font(TextStyle::new(10.5 * z, if on { 600.0 } else { 400.0 })).color(k.c.text_weak))
        };
        let collapsed = if n.class.as_ref().is_some_and(|c| c.collapsed) { ", collapsed" } else { "" };
        let mut e = e
            .role("button")
            .label(format!("{}, {}{collapsed}{}", n.name, n.note, if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(pressed(Item::Node(i)))
            .press_on_return()
            .on_focus_change(focused(Item::Node(i)));
        if let Some(f) = drag_node {
            e = e.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| f(s, i, d, tx));
        }
        // A double press on the box (not on a row) edits the class name, or opens the node.
        if let Some(f) = open {
            e = e.on_double_press_tx(move |s: &mut S, tx: &mut Tx| f(s, i, None, tx));
        }
        ring(k, e)
    });
    let mut ends = Vec::new();
    let mut pills = Vec::new();
    for l in gv.labels {
        let (i, r) = (l.edge, v.rect(&l.rect));
        let e = &g.edges[i];
        let on = gv.selected.contains(&Item::Edge(i));
        let weight = if on { 700.0 } else { 400.0 };
        if l.part != Part::Name {
            // Role and multiplicity beside each end; read out in the edge's own name.
            ends.push(text(l.text.clone()).font(TextStyle::new(10.0 * z, weight)).color(k.c.text_weak).absolute(r.x, r.y).size(r.w, r.h).center().a11y_hidden());
            continue;
        }
        // Selected: a thick accent line, a heavier border and bold words, not the colour alone.
        let pill = row()
            .key(format!("edge-{i}"))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .radius(r.h / 2.0)
            .fill(k.c.page)
            .border(if on { 2.5 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .child(text(l.text.clone()).font(TextStyle::new(10.0 * z, weight)).color(k.c.text_strong))
            .role("button")
            .label(format!("{}{}", e.title(g), if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(pressed(Item::Edge(i)))
            .press_on_return()
            .on_focus_change(focused(Item::Edge(i)));
        pills.push(ring(k, pill));
    }
    let (w, h) = v.size;
    let zoom = row().absolute(8.0, 8.0).px(6.0).py(2.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(format!("Zoom {:.0} %", z * 100.0)).font(k.ty.small).color(k.c.text_weak)).live_region(LiveRegion::Polite);
    k.field(col().key("diagram").size(w, h).fill(k.c.layer_01), w, h, &v)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .role("group")
        .label(label)
        .focusable(true)
        .child(canvas(edges_shape(gv, k, custom)).absolute(0.0, 0.0).size(w, h).a11y_hidden())
        .children(ends)
        .children(node_els)
        .children(pills)
        .child(zoom)
}

#[cfg(test)]
mod view_state_tests {
    use super::*;
    use dionysus_visualization::fixtures::small;

    #[test]
    fn model_diagram_pins_round_trip_through_a_view_state() {
        let view = ViewId::new("urn:digitalrust:filmology:diagram:model").unwrap();
        let mut ed = GraphEditor::new(small(), (800.0, 600.0));
        let id = ed.shown.graph.nodes[2].id.clone();
        ed.moves.0.insert(id.clone(), pt(-40.0, 75.25));
        ed.relayout();
        let state = ed.view_state(&view, "filmology", "EntityType").unwrap();
        assert_eq!(state.pins().len(), 1);
        let mut again = GraphEditor::new(small(), (800.0, 600.0));
        again.load_view_state(&state, &view, "filmology", "EntityType");
        assert_eq!(again.moves, ed.moves);
        assert_eq!((again.layout.nodes[2].x, again.layout.nodes[2].y), (-40.0, 75.25));
        // The same pins under another type are another element's: nothing applies.
        let mut other = GraphEditor::new(small(), (800.0, 600.0));
        other.load_view_state(&state, &view, "filmology", "Class");
        assert!(other.moves.0.is_empty());
    }
}
