//! DigitalRust #58: the graph engine gallery. Generic fixtures only (no model behind them) drawn
//! by the client's one graph renderer ([`graph_view`]), read-only or editable. In editable mode
//! a node drag is a presentation move kept in this view; Connect, Delete and Rename are
//! proposals an in-memory [`Host`] answers with a new revision, a refusal or "stale".
//! `cargo run --bin dionysus-graph-gallery`; headless: `-- --scene NAME --snap out.png`;
//! frame timing in a real window: `-- --bench stress-1000` (or `stress-100`).

#![forbid(unsafe_code)]

use std::sync::Mutex;

use dionysus_theme::Look;
use dionysus_ui_rune::graph_view::{self, GraphView, Hooks, ring};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::edit::{HostAnswer, ItemId, Moves, Proposal, ProposalId, Proposals, Revision, Snapshot, refresh};
use dionysus_visualization::select::{Dir, Mods, MultiSelection, along};
use dionysus_visualization::{Edge, EdgeKind, EdgeLabel, Graph, Item, Layout, Point, Property, Viewport, fixtures, hit, labels, layout, pt};
use rune::{AppSpec, Cx, Drag, El, FrameEncoded, FrameOutcome, Key, KeyEvent, LiveRegion, Phase, TextEdit, Tx, WheelEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, TextInput};

/// The drawing's size in points.
// shortcut: a fixed viewport, as the Filmology diagram's; measure the element when the canvas
// must fill a resizable window.
const SIZE: (f32, f32) = (640.0, 520.0);
const STEP: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;
const SEED: u64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixture {
    SmallReadOnly,
    SmallEditable,
    Stress100,
    Stress1000,
}

const FIXTURES: [(Fixture, &str); 4] = [
    (Fixture::SmallReadOnly, "Small model, read-only"),
    (Fixture::SmallEditable, "Small model, editable"),
    (Fixture::Stress100, "Stress 100"),
    (Fixture::Stress1000, "Stress 1,000"),
];

impl Fixture {
    fn graph(self) -> Graph {
        match self {
            Fixture::SmallReadOnly | Fixture::SmallEditable => fixtures::small(),
            Fixture::Stress100 => fixtures::stress(100, SEED),
            Fixture::Stress1000 => fixtures::stress(1000, SEED),
        }
    }

    fn editable(self) -> bool {
        self == Fixture::SmallEditable
    }
}

// ---- The host ----

/// Same rule as the fixtures' node size, so a renamed node fits its name.
// shortcut: duplicates the visualization crate's private `node_size`; export it there when a
// second caller needs it.
fn node_size(name: &str) -> (f32, f32) {
    ((name.chars().count() as f32 * 8.0 + 28.0).max(132.0), 46.0)
}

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
fn apply(g: &mut Graph, p: &Proposal, at: Revision) -> Result<(), String> {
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
    }
    Ok(())
}

/// A host in memory: it owns the graph, validates proposals and publishes revisions. Links must
/// stay acyclic.
struct Host {
    current: Snapshot,
    /// Every earlier snapshot, to judge a proposal made against one.
    past: Vec<Snapshot>,
}

impl Host {
    fn new(graph: Graph) -> Host {
        Host { current: Snapshot { revision: Revision(1), graph }, past: Vec::new() }
    }

    fn publish(&mut self, graph: Graph) {
        let next = Snapshot { revision: Revision(self.current.revision.0 + 1), graph };
        self.past.push(std::mem::replace(&mut self.current, next));
    }

    /// Stale when the revision is unknown or an item `p` touches changed since then (the view's
    /// own [`refresh`] rule); otherwise applied as a new revision, or refused with the reason.
    fn answer(&mut self, p: &Proposal, at: Revision) -> HostAnswer {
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
    fn rename_elsewhere(&mut self, id: &str) -> bool {
        let mut g = self.current.graph.clone();
        let Some(i) = g.node_index(id) else { return false };
        let name = format!("{} (renamed)", g.nodes[i].name);
        (g.nodes[i].size, g.nodes[i].name) = (node_size(&name), name);
        self.publish(g);
        true
    }
}

// ---- The view ----

/// Frame timing for `--bench`: (frame start, build + encode ms) of each drawn frame.
static FRAMES: Mutex<Vec<(std::time::Instant, f64)>> = Mutex::new(Vec::new());
const BENCH_FRAMES: usize = 300;

struct Gallery {
    look: Look,
    fixture: Fixture,
    host: Host,
    /// The host's snapshot this view draws.
    shown: Snapshot,
    /// The layout before presentation moves.
    base: Layout,
    layout: Layout,
    labels: Vec<EdgeLabel>,
    view: Viewport,
    selection: MultiSelection,
    moves: Moves,
    proposals: Proposals,
    rename: TextEdit,
    panels: bool,
    /// The pan, or the dragged node's corner, when a drag began.
    grab: Point,
    /// The dragged node's move before the drag, put back on cancel.
    before: Option<Point>,
    /// Pan direction while benchmarking; `None` otherwise.
    bench: Option<f32>,
}

impl Gallery {
    fn new(fixture: Fixture) -> Gallery {
        let host = Host::new(fixture.graph());
        let shown = host.current.clone();
        let base = layout(&shown.graph);
        let labels = labels(&shown.graph, &base);
        let view = Viewport::fit(SIZE, &base.bounds);
        Gallery {
            look: Look::default(),
            fixture,
            host,
            shown,
            layout: base.clone(),
            base,
            labels,
            view,
            selection: MultiSelection::default(),
            moves: Moves::default(),
            proposals: Proposals::default(),
            rename: TextEdit::default(),
            panels: true,
            grab: pt(0.0, 0.0),
            before: None,
            bench: None,
        }
    }

    /// Another fixture, from scratch; the look and the panels stay.
    fn load(&mut self, fixture: Fixture) {
        let (look, panels) = (self.look, self.panels);
        *self = Gallery { look, panels, ..Gallery::new(fixture) };
    }

    fn relayout(&mut self) {
        self.layout = self.base.clone();
        self.moves.apply(&self.shown.graph, &mut self.layout);
        self.labels = labels(&self.shown.graph, &self.layout);
    }

    /// A new snapshot from the host: the selection follows its ids, waiting proposals whose
    /// items changed go stale, moves stay (by id), and the camera stays where it was.
    fn adopt(&mut self, next: Snapshot) {
        self.selection.items = refresh(&self.shown.graph, &next, &self.selection.items, &mut self.proposals);
        self.shown = next;
        self.base = layout(&self.shown.graph);
        self.relayout();
        self.view.clamp(&self.layout.bounds);
    }

    fn propose(&mut self, p: Proposal) -> ProposalId {
        self.proposals.propose(p, &self.shown)
    }

    /// The host answers every waiting proposal, oldest first; each accepted one publishes a
    /// revision the view adopts before the next is answered.
    fn answer_waiting(&mut self) {
        let ids: Vec<ProposalId> = self.proposals.waiting().map(|(id, _)| id).collect();
        for id in ids {
            // An earlier answer's refresh may have marked this one stale.
            let Some(e) = self.proposals.get(id).filter(|e| e.answer.is_none()) else { continue };
            let answer = self.host.answer(&e.proposal.clone(), e.at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            if let Err(err) = self.proposals.answer(id, answer) {
                // Unreachable: the entry was just found waiting. Said rather than dropped.
                eprintln!("graph gallery: {err}");
                continue;
            }
            if accepted {
                self.adopt(self.host.current.clone());
            }
        }
    }

    /// Someone else renames the node the oldest waiting proposal touches (else the primary
    /// node, else the first), so the stale path shows.
    fn change_elsewhere(&mut self) {
        let waiting = self.proposals.waiting().find_map(|(_, e)| match &e.proposal {
            Proposal::Rename { item: ItemId::Node(id), .. } | Proposal::Delete { item: ItemId::Node(id) } | Proposal::Connect { from: id, .. } => Some(id.clone()),
            _ => None,
        });
        let g = &self.shown.graph;
        let primary = match self.selection.primary() {
            Some(Item::Node(i)) => g.nodes.get(i).map(|n| n.id.clone()),
            _ => None,
        };
        let Some(id) = waiting.or(primary).or_else(|| g.nodes.first().map(|n| n.id.clone())) else { return };
        if self.host.rename_elsewhere(&id) {
            self.adopt(self.host.current.clone());
        }
    }

    fn primary_id(&self) -> Option<ItemId> {
        ItemId::of(self.selection.primary()?, &self.shown.graph)
    }

    /// The first two selected nodes, in the order picked.
    fn pair(&self) -> Option<(String, String)> {
        let mut ids = self.selection.items.iter().filter_map(|&it| match it {
            Item::Node(i) => self.shown.graph.nodes.get(i).map(|n| n.id.clone()),
            Item::Edge(_) => None,
        });
        Some((ids.next()?, ids.next()?))
    }

    fn connect(&mut self) {
        if let Some((from, to)) = self.pair() {
            self.propose(Proposal::Connect { from, to, kind: EdgeKind::Link, name: "links".into() });
        }
    }

    fn delete(&mut self) {
        if let Some(item) = self.primary_id() {
            self.propose(Proposal::Delete { item });
        }
    }

    fn rename(&mut self) {
        let to = self.rename.text.as_str().trim().to_owned();
        if let Some(item) = self.primary_id().filter(|_| !to.is_empty()) {
            self.propose(Proposal::Rename { item, to });
        }
    }

    /// A presentation move of node `id` to `to`, logged.
    fn move_node(&mut self, id: &str, to: Point) {
        if let Some(ev) = self.moves.move_node(&self.shown.graph, id, to) {
            self.proposals.log.push(ev);
        }
        self.relayout();
    }

    fn node(&self, name: &str) -> Option<usize> {
        self.shown.graph.nodes.iter().position(|n| n.name == name)
    }

    fn select(&mut self, item: Item, mods: Mods) {
        self.selection.press(Some(item), mods);
        self.reveal(item);
    }

    fn reveal(&mut self, item: Item) {
        let r = match item {
            Item::Node(i) => self.layout.nodes.get(i).copied(),
            Item::Edge(i) => self.labels.iter().find(|l| l.edge == i).map(|l| l.rect),
        };
        if let Some(r) = r {
            self.view.reveal(&r, &self.layout.bounds);
        }
    }

    fn zoom(&mut self, factor: f32) {
        self.view.zoom_at(factor, pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &self.layout.bounds);
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.layout.bounds);
    }
}

fn mods(tx: &Tx) -> Mods {
    let m = tx.mods();
    Mods { shift: m.shift, ctrl: m.ctrl || m.cmd }
}

/// Arrows pan, Alt+arrows follow an edge from the primary node, + and − zoom, 0 fits, Escape
/// clears. Tab, Return and Space stay Rune's (focus and press).
fn key(s: &mut Gallery, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let dir = match &ev.key {
        Key::Left => Some(Dir::Left),
        Key::Right => Some(Dir::Right),
        Key::Up => Some(Dir::Up),
        Key::Down => Some(Dir::Down),
        _ => None,
    };
    if let Some(dir) = dir.filter(|_| ev.mods.alt) {
        let Some(Item::Node(n)) = s.selection.primary() else { return false };
        if let Some(j) = along(&s.shown.graph, &s.layout, n, dir) {
            s.select(Item::Node(j), Mods::default());
            tx.focus(format!("node-{}", s.shown.graph.nodes[j].id), true);
        }
        return true;
    }
    match &ev.key {
        Key::Left => s.pan(STEP, 0.0),
        Key::Right => s.pan(-STEP, 0.0),
        Key::Up => s.pan(0.0, STEP),
        Key::Down => s.pan(0.0, -STEP),
        Key::Escape if !s.selection.items.is_empty() => s.selection.clear(),
        Key::Text(t) if t == "+" || t == "=" => s.zoom(ZOOM_STEP),
        Key::Text(t) if t == "-" => s.zoom(1.0 / ZOOM_STEP),
        Key::Text(t) if t == "0" => s.view = Viewport::fit(SIZE, &s.layout.bounds),
        _ => return false,
    }
    true
}

fn wheel(s: &mut Gallery, e: WheelEvent, _: &mut Tx) -> bool {
    if e.precise || e.touch {
        s.pan(e.dx, e.dy);
    } else {
        s.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &s.layout.bounds);
    }
    true
}

/// Dragging the background pans; a press that does not move selects what it hits (Ctrl
/// toggles, Shift adds), or clears on empty space.
fn drag(s: &mut Gallery, g: &mut Drag, tx: &mut Tx) {
    match g.phase {
        Phase::Down => s.grab = s.view.pan,
        Phase::Move => {
            s.view.pan = pt(s.grab.x + g.dx, s.grab.y + g.dy);
            s.view.clamp(&s.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            let at = hit(&s.layout, s.view.to_world(pt(g.x, g.y)), 6.0 / s.view.zoom);
            s.selection.press(at, mods(tx));
        }
        Phase::Up => {}
    }
}

/// Editable mode: dragging node `i` moves it in this view only; the move is logged when it ends.
fn drag_node(s: &mut Gallery, i: usize, g: &mut Drag, _: &mut Tx) {
    let Some(id) = s.shown.graph.nodes.get(i).map(|n| n.id.clone()) else { return };
    let Some(r) = s.layout.nodes.get(i).copied() else { return };
    let z = s.view.zoom;
    let to = pt(s.grab.x + g.dx / z, s.grab.y + g.dy / z);
    match g.phase {
        Phase::Down => (s.grab, s.before) = (pt(r.x, r.y), s.moves.0.get(&id).copied()),
        Phase::Move => {
            s.moves.0.insert(id, to);
            s.relayout();
        }
        Phase::Up if g.cancelled() => {
            match s.before {
                Some(p) => s.moves.0.insert(id, p),
                None => s.moves.0.remove(&id),
            };
            s.relayout();
        }
        Phase::Up if g.dx.abs() >= 4.0 || g.dy.abs() >= 4.0 => s.move_node(&id, to),
        Phase::Up => {}
    }
}

fn button(label: impl Into<String>, k: &Skin, f: fn(&mut Gallery)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return()
}

fn field(name: &'static str, value: String, k: &Skin) -> El {
    col().gap(1.0).child(text(name).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap())
}

/// The primary item: name, stable id, ports and position; the edit commands when editable.
fn selection_panel(s: &Gallery, k: &Skin) -> El {
    let (g, n) = (&s.shown.graph, s.selection.items.len());
    let mut body = col().gap(k.s(8.0));
    match s.selection.primary() {
        None => body = body.child(text("Select a node or an edge. Ctrl or Shift adds to the selection.").color(k.c.text_weak).wrap()),
        Some(Item::Node(i)) => {
            let (node, r) = (&g.nodes[i], s.layout.nodes[i]);
            let ports: Vec<String> = g
                .edges
                .iter()
                .zip(&s.layout.edges)
                .filter_map(|(e, [a, b])| match (e.from == i, e.to == i) {
                    (true, _) => Some(format!("{} to {} at ({:.0}, {:.0})", e.name, g.nodes[e.to].name, a.x, a.y)),
                    (_, true) => Some(format!("{} from {} at ({:.0}, {:.0})", e.name, g.nodes[e.from].name, b.x, b.y)),
                    _ => None,
                })
                .collect();
            let moved = if s.moves.0.contains_key(&node.id) { ", moved in this view" } else { "" };
            body = body
                .child(field("Node", node.name.clone(), k))
                .child(field("Stable id", node.id.clone(), k))
                .child(field("Ports", if ports.is_empty() { "none".into() } else { ports.join("; ") }, k))
                .child(field("Presentation position", format!("({:.0}, {:.0}){moved}", r.x, r.y), k));
        }
        Some(Item::Edge(i)) => {
            let e = &g.edges[i];
            body = body
                .child(field("Edge", format!("{} {}", e.name, e.kind.word()), k))
                .child(field("Stable id", e.id.clone(), k))
                .child(field("Ends", format!("{} to {}", g.nodes[e.from].name, g.nodes[e.to].name), k));
        }
    }
    if n > 1 {
        body = body.child(text(format!("{n} selected; this is the last one picked.")).font(k.ty.small).color(k.c.text_weak));
    }
    if s.fixture.editable() {
        let input = TextInput::new(&s.rename).label("New name").placeholder("New name").width(None).on_edit(|s: &mut Gallery| &mut s.rename).build(k);
        let some = s.selection.primary().is_some();
        let act = |label: &'static str, on: bool, f: fn(&mut Gallery)| Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(f).build(k).press_on_return();
        body = body
            .child(row().gap(k.s(8.0)).flex_wrap().child(act("Connect", s.pair().is_some(), Gallery::connect)).child(act("Delete", some, Gallery::delete)))
            .child(row().gap(k.s(8.0)).center_y().child(input.grow(1.0)).child(act("Rename", some, Gallery::rename)));
    }
    Card::new().title("Selection", None).child(body).build(k).key("selection").w(380.0)
}

fn events_panel(s: &Gallery, k: &Skin) -> El {
    let lines = s.proposals.log.iter().map(|e| text(e.describe()).color(k.c.text_strong).wrap());
    let mut body = col().gap(k.s(6.0));
    body = if s.proposals.log.is_empty() {
        body.child(text(if s.fixture.editable() { "No edits yet. Drag a node, or select one and propose a change." } else { "Read-only: nothing to edit." }).color(k.c.text_weak).wrap())
    } else {
        body.child(col().role("list").label("Edit events").gap(k.s(4.0)).children(lines).live_region(LiveRegion::Polite))
    };
    if s.fixture.editable() {
        let waiting = s.proposals.waiting().count();
        let answer = Button::new(format!("Let the host answer ({waiting} waiting)")).variant(ButtonVariant::Outline).disabled(waiting == 0).on_press(Gallery::answer_waiting).build(k).press_on_return();
        body = body.child(row().gap(k.s(8.0)).flex_wrap().child(answer).child(button("Simulate a change by someone else", k, Gallery::change_elsewhere)));
    }
    Card::new().title(format!("Edit events, revision {}", s.shown.revision.0), None).child(body).build(k).key("events").w(380.0)
}

/// Measured with `--bench` in a release build (EVIDENCE.md, graph engine gallery): the worse of
/// two runs, frame interval p95 while panning and peak RSS. Not measured live by this process.
const PERF: [(&str, &str, &str); 2] = [("100 nodes", "17.0 ms", "59.5 MB"), ("1,000 nodes", "51.1 ms", "114.8 MB")];
const PERF_NOTE: &str = "Measured 2026-11-30, release build, Linux, Intel Arc (MTL), 60 Hz display, with --bench.";

fn perf_panel(k: &Skin) -> El {
    let cell = |t: &str, strong: bool| text(t.to_owned()).color(if strong { k.c.text_strong } else { k.c.text_weak }).w(110.0);
    let line = |a: &str, b: &str, c: &str, strong: bool| row().gap(k.s(8.0)).child(cell(a, strong)).child(cell(b, strong)).child(cell(c, strong));
    let rows = PERF.iter().map(|(a, b, c)| line(a, b, c, true));
    Card::new().title("Performance", None).child(col().gap(k.s(4.0)).child(line("Fixture", "Frame p95", "Memory", false)).children(rows).child(text(PERF_NOTE).font(k.ty.small).color(k.c.text_weak).wrap())).build(k).key("performance").w(380.0)
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let pick = FIXTURES.iter().map(|&(f, label)| {
        let on = f == s.fixture;
        Button::new(label)
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Gallery| s.load(f))
            .build(k)
            .press_on_return()
            .label(format!("{label}{}", if on { ", shown" } else { "" }))
    });
    let tools = row()
        .w_full()
        .gap(k.s(8.0))
        .center_y()
        .flex_wrap()
        .child(heading("Graph engine gallery", k).grow(1.0))
        .children(pick)
        .child(button(if s.panels { "Hide panels" } else { "Show panels" }, k, |s| s.panels ^= true));
    let g = &s.shown.graph;
    let gv = GraphView { graph: g, layout: &s.layout, labels: &s.labels, view: s.view, selected: &s.selection.items };
    let drag_node = s.fixture.editable().then_some(drag_node as fn(&mut Gallery, usize, &mut Drag, &mut Tx));
    let hooks = Hooks { press: |s: &mut Gallery, item, tx| s.select(item, mods(tx)), focus: Gallery::reveal, drag_node, open: None };
    let mode = if s.fixture.editable() { "editable" } else { "read-only" };
    let label = format!("Graph, {mode}: {} nodes, {} edges, revision {}", g.nodes.len(), g.edges.len(), s.shown.revision.0);
    let canvas = ring(k, graph_view::drawing(&gv, k, label, hooks).on_key(key).on_wheel(wheel).on_drag(drag));
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(canvas);
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(selection_panel(s, k)).child(events_panel(s, k)).child(perf_panel(k)));
    }
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(tools)
        .child(main)
        .child(
            text("Tab moves between nodes and edges; Return selects; arrows pan, + and − zoom, 0 fits. Ctrl or Shift adds to the selection, Alt+arrows follow an edge, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

// ---- Scenes and the benchmark ----

/// Named states for headless evidence (`--scene NAME`).
type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    ("small-readonly", |s| {
        if let Some(i) = s.node("Router") {
            s.select(Item::Node(i), Mods::default());
        }
    }),
    // One move kept local, one proposal accepted, one refused (a cycle), one waiting.
    ("small-editable-events", |s| {
        s.load(Fixture::SmallEditable);
        if let Some(i) = s.node("Cache") {
            let r = s.layout.nodes[i];
            let id = s.shown.graph.nodes[i].id.clone();
            s.move_node(&id, pt(r.x + 60.0, r.y + 50.0));
        }
        s.propose(Proposal::Connect { from: "n-01".into(), to: "n-06".into(), kind: EdgeKind::Link, name: "links".into() });
        s.propose(Proposal::Connect { from: "n-08".into(), to: "n-01".into(), kind: EdgeKind::Link, name: "links".into() });
        s.answer_waiting();
        s.propose(Proposal::Rename { item: ItemId::Node("n-05".into()), to: "Archive".into() });
        for name in ["Router", "Store"] {
            if let Some(i) = s.node(name) {
                s.select(Item::Node(i), Mods { shift: true, ctrl: false });
            }
        }
    }),
    // A waiting rename, then someone else renames the same node: the proposal goes stale.
    ("small-editable-stale", |s| {
        s.load(Fixture::SmallEditable);
        s.propose(Proposal::Rename { item: ItemId::Node("n-04".into()), to: "Dispatcher".into() });
        s.change_elsewhere();
    }),
    ("stress-100", |s| s.load(Fixture::Stress100)),
    ("stress-1000", |s| s.load(Fixture::Stress1000)),
];

/// `--bench`: pans to and fro every frame and wakes at once, so the window draws back to back.
fn poll(s: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    let Some(dir) = s.bench else { return false };
    let drawn = FRAMES.lock().map_or(0, |f| f.len());
    if drawn >= BENCH_FRAMES {
        tx.close_window();
        return false;
    }
    let before = s.view.pan;
    s.pan(dir * 12.0, dir * 4.0);
    if s.view.pan == before {
        s.bench = Some(-dir);
    }
    tx.wake_at(now);
    true
}

fn record(f: &FrameEncoded) {
    let (Some(start), Some(build), Some(encode)) = (f.started(), f.update_ms(), f.encode_ms()) else { return };
    if f.outcome() != FrameOutcome::Drawn {
        return;
    }
    let Ok(mut frames) = FRAMES.lock() else { return };
    frames.push((start, build + encode));
    if frames.len() == BENCH_FRAMES {
        report(&frames);
    }
}

fn percentile(mut v: Vec<f64>, p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(f64::NAN)
}

/// Peak resident memory, from the kernel's own count.
fn peak_rss() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmHWM:")).map_or_else(|| "unknown".into(), |v| v.trim().to_owned())
}

fn report(frames: &[(std::time::Instant, f64)]) {
    // The first frames build the tree and upload glyphs; steady panning is what is measured.
    let steady = &frames[frames.len().min(30)..];
    let cost: Vec<f64> = steady.iter().map(|f| f.1).collect();
    let gaps: Vec<f64> = steady.windows(2).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
    println!(
        "bench: {} frames; build+encode ms p50 {:.2} p95 {:.2}; frame interval ms p50 {:.2} p95 {:.2}; peak RSS {}",
        steady.len(),
        percentile(cost.clone(), 0.5),
        percentile(cost, 0.95),
        percentile(gaps.clone(), 0.5),
        percentile(gaps, 0.95),
        peak_rss()
    );
}

fn init() -> Gallery {
    let args = rune::extra_args();
    let bench = args.iter().position(|a| a == "--bench").map(|i| args.get(i + 1).map(String::as_str));
    match bench {
        Some(Some("stress-100")) => Gallery { bench: Some(1.0), ..Gallery::new(Fixture::Stress100) },
        Some(_) => Gallery { bench: Some(1.0), ..Gallery::new(Fixture::Stress1000) },
        None => Gallery::new(Fixture::SmallReadOnly),
    }
}

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("Graph engine gallery", (1120.0, 800.0), init, view) };
    rune::App::new(spec).on_frame_encoded(record).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_visualization::edit::EditEvent;
    use rune::{Env, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new(Fixture::SmallReadOnly);
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn said(s: &Gallery) -> Vec<String> {
        s.proposals.log.iter().map(EditEvent::describe).collect()
    }

    fn connect(from: &str, to: &str) -> Proposal {
        Proposal::Connect { from: from.into(), to: to.into(), kind: EdgeKind::Link, name: "links".into() }
    }

    #[test]
    fn the_host_refuses_a_cycle_and_accepts_otherwise() {
        let mut h = Host::new(fixtures::small());
        // Source (n-01) reaches Reporter (n-08), so Reporter → Source closes a cycle; so does a self loop.
        for p in [connect("n-08", "n-01"), connect("n-03", "n-03")] {
            assert_eq!(h.answer(&p, Revision(1)), HostAnswer::Refused { reason: "a cycle is not allowed here".into() });
        }
        assert_eq!(h.current.revision, Revision(1), "a refusal changes nothing");
        // An association may close a loop: only links must stay acyclic.
        let assoc = Proposal::Connect { from: "n-08".into(), to: "n-01".into(), kind: EdgeKind::Association, name: "x".into() };
        assert_eq!(h.answer(&assoc, Revision(1)), HostAnswer::Accepted { revision: Revision(2) });
        assert_eq!(h.answer(&connect("n-01", "n-06"), Revision(2)), HostAnswer::Accepted { revision: Revision(3) });
        let g = &h.current.graph;
        assert_eq!(g.edges.len(), 12);
        assert_eq!(g.edges.last().map(|e| (e.id.as_str(), e.from, e.to)), Some(("e-r3", 0, 5)));
        assert_eq!(h.past.iter().map(|s| s.revision.0).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn the_host_renames_deletes_and_reindexes() {
        let mut h = Host::new(fixtures::small());
        let rename = Proposal::Rename { item: ItemId::Node("n-04".into()), to: "  Dispatcher ".into() };
        assert_eq!(h.answer(&rename, Revision(1)), HostAnswer::Accepted { revision: Revision(2) });
        assert_eq!(h.current.graph.nodes[3].name, "Dispatcher");
        let blank = Proposal::Rename { item: ItemId::Node("n-04".into()), to: " ".into() };
        assert_eq!(h.answer(&blank, Revision(2)), HostAnswer::Refused { reason: "a name cannot be empty".into() });
        // Deleting Parser (index 1) drops its three edges and shifts every later index down.
        assert_eq!(h.answer(&Proposal::Delete { item: ItemId::Node("n-02".into()) }, Revision(2)), HostAnswer::Accepted { revision: Revision(3) });
        let g = &h.current.graph;
        assert_eq!((g.nodes.len(), g.edges.len()), (7, 7));
        assert!(g.edges.iter().all(|e| e.from < 7 && e.to < 7));
        let validator = g.node_index("n-03").expect("Validator stays");
        assert!(g.edges.iter().any(|e| e.id == "e-03" && e.from == validator && g.nodes[e.to].id == "n-04"));
    }

    #[test]
    fn a_proposal_goes_stale_after_someone_else_changes_its_node() {
        let mut h = Host::new(fixtures::small());
        let rename = Proposal::Rename { item: ItemId::Node("n-04".into()), to: "Dispatcher".into() };
        assert!(h.rename_elsewhere("n-04"));
        assert_eq!(h.answer(&rename, Revision(1)), HostAnswer::Stale { current: Revision(2) });
        // Made at the old revision but on an untouched node: still fine.
        assert_eq!(h.answer(&connect("n-01", "n-06"), Revision(1)), HostAnswer::Accepted { revision: Revision(3) });
        assert_eq!(h.answer(&rename, Revision(9)), HostAnswer::Stale { current: Revision(3) }, "an unknown revision");
        assert!(!h.rename_elsewhere("nobody"));
    }

    #[test]
    fn the_events_scene_logs_a_move_an_accept_a_refusal_and_a_wait() {
        let s = scene("small-editable-events");
        let moved = s.moves.0.get("n-06").copied().expect("Cache moved");
        assert_eq!(said(&s), [
            format!("Moved Cache to ({:.0}, {:.0}). Kept in this view. Not sent to the host.", moved.x, moved.y).as_str(),
            "Connect Source to Cache. Sent at revision 1. Waiting for the host.",
            "Connect Reporter to Source. Sent at revision 1. Waiting for the host.",
            "Connect Source to Cache. Committed as revision 2.",
            "Connect Reporter to Source. Refused: a cycle is not allowed here. Nothing changed.",
            "Rename Store to Archive. Sent at revision 2. Waiting for the host.",
        ]);
        assert_eq!(s.shown.revision, Revision(2));
        // The move survived the new snapshot, by id.
        let cache = s.node("Cache").expect("Cache");
        assert_eq!((s.layout.nodes[cache].x, s.layout.nodes[cache].y), (moved.x, moved.y));
        assert_eq!(s.selection.items.len(), 2);
    }

    #[test]
    fn an_external_change_keeps_selection_and_moves_by_id_and_marks_stale() {
        let mut s = Gallery::new(Fixture::SmallEditable);
        let store = s.node("Store").expect("Store");
        s.select(Item::Node(store), Mods::default());
        s.move_node("n-05", pt(500.0, 40.0));
        s.propose(Proposal::Rename { item: ItemId::Node("n-04".into()), to: "Dispatcher".into() });
        s.change_elsewhere();
        assert_eq!(s.shown.revision, Revision(2));
        assert_eq!(s.shown.graph.nodes[3].name, "Router (renamed)");
        assert_eq!(s.selection.items, [Item::Node(store)]);
        assert_eq!((s.layout.nodes[store].x, s.layout.nodes[store].y), (500.0, 40.0));
        assert_eq!(said(&s)[2..], ["The model moved to revision 2 while you edited.", "Rename Router to Dispatcher. Stale: the model is at revision 2. Nothing changed."]);
        // The host has nothing left to answer.
        s.answer_waiting();
        assert_eq!(s.proposals.log.len(), 4);
    }

    #[test]
    fn deleting_the_selected_node_drops_it_from_the_selection() {
        let mut s = Gallery::new(Fixture::SmallEditable);
        let (router, store) = (s.node("Router").expect("Router"), s.node("Store").expect("Store"));
        s.select(Item::Node(store), Mods::default());
        s.select(Item::Node(router), Mods { shift: true, ctrl: false });
        s.delete();
        s.answer_waiting();
        assert_eq!(said(&s).last().map(String::as_str), Some("Delete Router. Committed as revision 2."));
        let store = s.node("Store").expect("Store");
        assert_eq!(s.selection.items, [Item::Node(store)]);
        assert!(s.node("Router").is_none());
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1120.0, 800.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn origin(rt: &Runtime<Gallery>) -> (f32, f32) {
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("diagram")).expect("the drawing");
        (e.rect[0], e.rect[1])
    }

    /// Through Rune: a node drag in editable mode moves it and logs once; Ctrl+press adds;
    /// Alt+Down follows an edge; Escape clears. Read-only: the same drag moves nothing.
    #[test]
    fn the_mouse_and_keys_drive_the_drawing() {
        for editable in [true, false] {
            let mut rt = runtime(Gallery::new(if editable { Fixture::SmallEditable } else { Fixture::SmallReadOnly }));
            let (ox, oy) = origin(&rt);
            let i = rt.state.node("Cache").expect("Cache");
            let c = rt.state.view.to_screen(rt.state.layout.nodes[i].center());
            let before = rt.state.layout.nodes[i];
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_move(ox + c.x + 20.0, oy + c.y + 10.0);
            rt.pointer_move(ox + c.x + 40.0, oy + c.y + 20.0);
            rt.pointer_up(ox + c.x + 40.0, oy + c.y + 20.0);
            rt.frame(1.0 / 60.0);
            let after = rt.state.layout.nodes[i];
            let z = rt.state.view.zoom;
            if editable {
                assert!((after.x - before.x - 40.0 / z).abs() < 0.5 && (after.y - before.y - 20.0 / z).abs() < 0.5, "{before:?} -> {after:?}");
                assert_eq!(rt.state.proposals.log.len(), 1);
                assert!(rt.state.proposals.waiting().next().is_none(), "a move proposes nothing");
            } else {
                assert_eq!(after, before);
                assert!(rt.state.proposals.log.is_empty());
            }
        }
        let mut rt = runtime(Gallery::new(Fixture::SmallReadOnly));
        let (ox, oy) = origin(&rt);
        let click = |rt: &mut Runtime<Gallery>, name: &str| {
            let i = rt.state.node(name).expect("a node");
            let c = rt.state.view.to_screen(rt.state.layout.nodes[i].center());
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_up(ox + c.x, oy + c.y);
            rt.frame(1.0 / 60.0);
            i
        };
        let source = click(&mut rt, "Source");
        assert_eq!(rt.state.selection.items, [Item::Node(source)]);
        // Alt+Down from Source follows "feeds" to Parser.
        rt.key(KeyEvent { key: Key::Down, mods: rune::Mods { alt: true, ..Default::default() } });
        rt.frame(1.0 / 60.0);
        let parser = rt.state.node("Parser").expect("Parser");
        assert_eq!(rt.state.selection.items, [Item::Node(parser)]);
        rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.selection.items.is_empty());
    }
}
