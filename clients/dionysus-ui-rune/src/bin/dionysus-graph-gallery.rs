//! DigitalRust #58: the graph engine gallery. Generic fixtures only (no model behind them) drawn
//! by the client's one graph renderer ([`graph_view`]), read-only or editable. In editable mode
//! a node drag is a presentation move kept in this view; Connect, Delete and Rename are
//! proposals an in-memory [`Host`] answers with a new revision, a refusal or "stale".
//! `cargo run --bin dionysus-graph-gallery`; headless: `-- --scene NAME --snap out.png`;
//! frame timing in a real window: `-- --bench stress-1000` (or `stress-100`).

#![forbid(unsafe_code)]

use dionysus_theme::Look;
use dionysus_ui_rune::bench;
use dionysus_ui_rune::graph_view::{self, Custom, GraphEditor, GraphView, Hooks, ring};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::edit::{ItemId, Proposal};
use dionysus_visualization::select::{Dir, Mods, along};
use dionysus_visualization::{Edge, EdgeKind, Graph, Item, Node, Point, Rect, Viewport, dashes, fixtures, hit, pt};
use rune::{AppSpec, Cx, Drag, El, Key, KeyEvent, LineCap, LiveRegion, Phase, Shape, TextStyle, Tx, WheelEvent, col, row, text};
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
    SmallCustom,
    Stress100,
    Stress1000,
}

const FIXTURES: [(Fixture, &str); 5] = [
    (Fixture::SmallReadOnly, "Small model, read-only"),
    (Fixture::SmallEditable, "Small model, editable"),
    (Fixture::SmallCustom, "Custom drawing"),
    (Fixture::Stress100, "Stress 100"),
    (Fixture::Stress1000, "Stress 1,000"),
];

impl Fixture {
    fn graph(self) -> Graph {
        match self {
            Fixture::SmallReadOnly | Fixture::SmallEditable | Fixture::SmallCustom => fixtures::small(),
            Fixture::Stress100 => fixtures::stress(100, SEED),
            Fixture::Stress1000 => fixtures::stress(1000, SEED),
        }
    }

    fn editable(self) -> bool {
        self == Fixture::SmallEditable
    }
}

/// A host's own node: its kind as a band of the accent over its name.
fn banded(n: &Node, r: &Rect, z: f32, on: bool, k: &Skin) -> El {
    let word = if on { format!("{} · selected", n.note) } else { n.note.clone() };
    col()
        .size(r.w, r.h)
        .child(row().w_full().h(18.0 * z).center().fill(k.c.bg_accent.alpha(0.25)).child(text(word).font(TextStyle::new(10.0 * z, 600.0)).color(k.c.text_strong)))
        .child(row().w_full().grow(1.0).center().child(text(n.name.clone()).font(TextStyle::new(13.0 * z, 600.0)).color(k.c.text_strong)))
}

/// A host's own edge: dotted, ending in a dot instead of an arrow.
fn dotted(mut shape: Shape, _: &Edge, a: Point, b: Point, on: bool, k: &Skin) -> Shape {
    let colour = if on { k.c.bg_accent } else { k.c.text_weak };
    for [p, q] in dashes(a, b, 2.0, 5.0) {
        shape = shape.line([p.x, p.y], [q.x, q.y], if on { 3.5 } else { 2.0 }, LineCap::Butt, colour);
    }
    let dot: Vec<_> = (0..12).map(|i| (i as f32 * std::f32::consts::TAU / 12.0).sin_cos()).map(|(s, c)| [b.x + 4.0 * c, b.y + 4.0 * s]).collect();
    shape.fill(dot, colour)
}

// ---- The view ----


struct Gallery {
    look: Look,
    fixture: Fixture,
    /// The host's graph, its presentation and the selection: shared with the showcase.
    ed: GraphEditor,
    panels: bool,
    /// Pan direction while benchmarking; `None` otherwise.
    bench: Option<f32>,
}

impl Gallery {
    fn new(fixture: Fixture) -> Gallery {
        Gallery { look: Look::default(), fixture, ed: GraphEditor::new(fixture.graph(), SIZE), panels: true, bench: None }
    }

    /// Another fixture, from scratch; the look and the panels stay.
    fn load(&mut self, fixture: Fixture) {
        let (look, panels) = (self.look, self.panels);
        *self = Gallery { look, panels, ..Gallery::new(fixture) };
    }





    /// Someone else renames the node the oldest waiting proposal touches (else the primary
    /// node, else the first), so the stale path shows.
    fn change_elsewhere(&mut self) {
        let waiting = self.ed.proposals.waiting().find_map(|(_, e)| match &e.proposal {
            Proposal::Rename { item: ItemId::Node(id), .. } | Proposal::Delete { item: ItemId::Node(id) } | Proposal::Connect { from: id, .. } => Some(id.clone()),
            _ => None,
        });
        let g = &self.ed.shown.graph;
        let primary = match self.ed.selection.primary() {
            Some(Item::Node(i)) => g.nodes.get(i).map(|n| n.id.clone()),
            _ => None,
        };
        let Some(id) = waiting.or(primary).or_else(|| g.nodes.first().map(|n| n.id.clone())) else { return };
        if self.ed.host.rename_elsewhere(&id) {
            self.ed.adopt(self.ed.host.current.clone());
        }
    }







    fn node(&self, name: &str) -> Option<usize> {
        self.ed.shown.graph.nodes.iter().position(|n| n.name == name)
    }

    fn select(&mut self, item: Item, mods: Mods) {
        self.ed.select(Some(item), mods);
        self.reveal(item);
    }

    fn reveal(&mut self, item: Item) {
        let r = match item {
            Item::Node(i) => self.ed.layout.nodes.get(i).copied(),
            Item::Edge(i) => self.ed.labels.iter().find(|l| l.edge == i).map(|l| l.rect),
        };
        if let Some(r) = r {
            self.ed.view.reveal(&r, &self.ed.layout.bounds);
        }
    }

    fn zoom(&mut self, factor: f32) {
        self.ed.view.zoom_at(factor, pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &self.ed.layout.bounds);
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.ed.view.pan_by(dx, dy, &self.ed.layout.bounds);
    }
}

fn mods(tx: &Tx) -> Mods {
    let m = tx.mods();
    Mods { shift: m.shift, ctrl: m.ctrl || m.cmd }
}

/// Arrows pan, Alt+arrows follow an edge from the primary node, + and − zoom, 0 fits, Escape
/// clears; Ctrl+Z takes back a move and Ctrl+Shift+Z makes it again. Tab, Return and Space stay Rune's (focus and press).
fn key(s: &mut Gallery, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let dir = match &ev.key {
        Key::Left => Some(Dir::Left),
        Key::Right => Some(Dir::Right),
        Key::Up => Some(Dir::Up),
        Key::Down => Some(Dir::Down),
        _ => None,
    };
    if let Some(dir) = dir.filter(|_| ev.mods.alt) {
        let Some(Item::Node(n)) = s.ed.selection.primary() else { return false };
        if let Some(j) = along(&s.ed.shown.graph, &s.ed.layout, n, dir) {
            s.select(Item::Node(j), Mods::default());
            tx.focus(format!("node-{}", s.ed.shown.graph.nodes[j].id), true);
        }
        return true;
    }
    match &ev.key {
        Key::Left => s.pan(STEP, 0.0),
        Key::Right => s.pan(-STEP, 0.0),
        Key::Up => s.pan(0.0, STEP),
        Key::Down => s.pan(0.0, -STEP),
        Key::Command('z') if s.fixture.editable() && ev.mods.shift => s.ed.redo_move(),
        Key::Command('z') if s.fixture.editable() => s.ed.undo_move(),
        Key::Escape if !s.ed.selection.items.is_empty() => s.ed.selection.clear(),
        Key::Text(t) if t == "+" || t == "=" => s.zoom(ZOOM_STEP),
        Key::Text(t) if t == "-" => s.zoom(1.0 / ZOOM_STEP),
        Key::Text(t) if t == "0" => s.ed.view = Viewport::fit(SIZE, &s.ed.layout.bounds),
        _ => return false,
    }
    true
}

fn wheel(s: &mut Gallery, e: WheelEvent, _: &mut Tx) -> bool {
    if e.precise || e.touch {
        s.pan(e.dx, e.dy);
    } else {
        s.ed.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &s.ed.layout.bounds);
    }
    true
}

/// Dragging the background pans; a press that does not move selects what it hits (Ctrl
/// toggles, Shift adds), or clears on empty space.
fn drag(s: &mut Gallery, g: &mut Drag, tx: &mut Tx) {
    match g.phase {
        Phase::Down => s.ed.grab = s.ed.view.pan,
        Phase::Move => {
            s.ed.view.pan = pt(s.ed.grab.x + g.dx, s.ed.grab.y + g.dy);
            s.ed.view.clamp(&s.ed.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            let at = hit(&s.ed.layout, s.ed.view.to_world(pt(g.x, g.y)), 6.0 / s.ed.view.zoom);
            s.ed.selection.press(at, mods(tx));
        }
        Phase::Up => {}
    }
}

/// Editable mode: dragging node `i` moves it in this view only; the move is logged when it ends.
fn drag_node(s: &mut Gallery, i: usize, g: &mut Drag, _: &mut Tx) {
    s.ed.drag_node(i, g);
}

fn button(label: impl Into<String>, k: &Skin, f: fn(&mut Gallery)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return()
}

fn field(name: &'static str, value: String, k: &Skin) -> El {
    col().gap(1.0).child(text(name).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap())
}

/// The primary item: name, stable id, ports and position; the edit commands when editable.
fn selection_panel(s: &Gallery, k: &Skin) -> El {
    let (g, n) = (&s.ed.shown.graph, s.ed.selection.items.len());
    let mut body = col().gap(k.s(8.0));
    match s.ed.selection.primary() {
        None => body = body.child(text("Select a node or an edge. Ctrl or Shift adds to the selection.").color(k.c.text_weak).wrap()),
        Some(Item::Node(i)) => {
            let (node, r) = (&g.nodes[i], s.ed.layout.nodes[i]);
            let ports: Vec<String> = g
                .edges
                .iter()
                .zip(&s.ed.layout.edges)
                .filter_map(|(e, [a, b])| match (e.from == i, e.to == i) {
                    (true, _) => Some(format!("{} to {} at ({:.0}, {:.0})", e.name, g.nodes[e.to].name, a.x, a.y)),
                    (_, true) => Some(format!("{} from {} at ({:.0}, {:.0})", e.name, g.nodes[e.from].name, b.x, b.y)),
                    _ => None,
                })
                .collect();
            let moved = if s.ed.moves.0.contains_key(&node.id) { ", moved in this view" } else { "" };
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
        let input = TextInput::new(&s.ed.name).label("New name").placeholder("New name").width(None).on_edit(|s: &mut Gallery| &mut s.ed.name).build(k);
        let some = s.ed.selection.primary().is_some();
        let act = |label: &'static str, on: bool, f: fn(&mut Gallery)| Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(f).build(k).press_on_return();
        body = body
            .child(row().gap(k.s(8.0)).flex_wrap().child(act("Connect", s.ed.pair().is_some(), |s: &mut Gallery| s.ed.connect())).child(act("Delete", some, |s: &mut Gallery| s.ed.delete())))
            .child(row().gap(k.s(8.0)).flex_wrap().child(act("Undo move", !s.ed.undo.is_empty(), |s: &mut Gallery| s.ed.undo_move())).child(act("Redo move", !s.ed.redo.is_empty(), |s: &mut Gallery| s.ed.redo_move())))
            .child(row().gap(k.s(8.0)).center_y().child(input.grow(1.0)).child(act("Rename", some, |s: &mut Gallery| s.ed.rename())));
    }
    Card::new().title("Selection", None).child(body).build(k).key("selection").w(380.0)
}

fn events_panel(s: &Gallery, k: &Skin) -> El {
    let lines = s.ed.proposals.log.iter().map(|e| text(e.describe()).color(k.c.text_strong).wrap());
    let mut body = col().gap(k.s(6.0));
    body = if s.ed.proposals.log.is_empty() {
        body.child(text(if s.fixture.editable() { "No edits yet. Drag a node, or select one and propose a change." } else { "Read-only: nothing to edit." }).color(k.c.text_weak).wrap())
    } else {
        body.child(col().role("list").label("Edit events").gap(k.s(4.0)).children(lines).live_region(LiveRegion::Polite))
    };
    if s.fixture.editable() {
        let waiting = s.ed.proposals.waiting().count();
        let answer = Button::new(format!("Let the host answer ({waiting} waiting)")).variant(ButtonVariant::Outline).disabled(waiting == 0).on_press(|s: &mut Gallery| s.ed.answer_waiting()).build(k).press_on_return();
        body = body.child(row().gap(k.s(8.0)).flex_wrap().child(answer).child(button("Simulate a change by someone else", k, Gallery::change_elsewhere)));
    }
    Card::new().title(format!("Edit events, revision {}", s.ed.shown.revision.0), None).child(body).build(k).key("events").w(380.0)
}

/// Measured with `--bench` in a release build (EVIDENCE.md, graph engine gallery): the worst of
/// three runs, frame interval p95 while panning and peak RSS. Not measured live by this process.
const PERF: [(&str, &str, &str); 2] = [("100 nodes", "17.0 ms", "64.7 MB"), ("1,000 nodes", "72.8 ms", "129.1 MB")];
const PERF_NOTE: &str = "Measured 2026-12-31, release build, Linux, Intel Arc (MTL), 60 Hz display, with --bench.";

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
    let g = &s.ed.shown.graph;
    let gv = GraphView { graph: g, layout: &s.ed.layout, labels: &s.ed.labels, view: s.ed.view, selected: &s.ed.selection.items, rows: None };
    let drag_node = s.fixture.editable().then_some(drag_node as fn(&mut Gallery, usize, &mut Drag, &mut Tx));
    let hooks = Hooks { press: |s: &mut Gallery, item, tx| s.select(item, mods(tx)), focus: Gallery::reveal, drag_node, open: None };
    let mode = if s.fixture.editable() { "editable" } else { "read-only" };
    let label = format!("Graph, {mode}: {} nodes, {} edges, revision {}", g.nodes.len(), g.edges.len(), s.ed.shown.revision.0);
    let custom = if s.fixture == Fixture::SmallCustom { Custom { node: Some(banded), edge: Some(dotted) } } else { Custom::default() };
    let canvas = ring(k, graph_view::drawing_with(&gv, k, label, hooks, &custom).on_key(key).on_wheel(wheel).on_drag(drag));
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(canvas);
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(selection_panel(s, k)).child(events_panel(s, k)).child(perf_panel(k)));
    }
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(tools)
        .child(main)
        .child(
            text("Tab moves between nodes and edges; Return selects; arrows pan, + and − zoom, 0 fits. Ctrl or Shift adds to the selection, Alt+arrows follow an edge, Escape clears; Ctrl+Z takes back a move.")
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
            let r = s.ed.layout.nodes[i];
            let id = s.ed.shown.graph.nodes[i].id.clone();
            s.ed.move_node(&id, pt(r.x + 60.0, r.y + 50.0));
        }
        s.ed.propose(Proposal::Connect { from: "n-01".into(), to: "n-06".into(), kind: EdgeKind::Link, name: "links".into() });
        s.ed.propose(Proposal::Connect { from: "n-08".into(), to: "n-01".into(), kind: EdgeKind::Link, name: "links".into() });
        s.ed.answer_waiting();
        s.ed.propose(Proposal::Rename { item: ItemId::Node("n-05".into()), to: "Archive".into() });
        for name in ["Router", "Store"] {
            if let Some(i) = s.node(name) {
                s.select(Item::Node(i), Mods { shift: true, ctrl: false });
            }
        }
    }),
    // A waiting rename, then someone else renames the same node: the proposal goes stale.
    ("small-editable-stale", |s| {
        s.load(Fixture::SmallEditable);
        s.ed.propose(Proposal::Rename { item: ItemId::Node("n-04".into()), to: "Dispatcher".into() });
        s.change_elsewhere();
    }),
    ("small-custom", |s| {
        s.load(Fixture::SmallCustom);
        if let Some(i) = s.node("Router") {
            s.select(Item::Node(i), Mods::default());
        }
    }),
    ("stress-100", |s| s.load(Fixture::Stress100)),
    ("stress-1000", |s| s.load(Fixture::Stress1000)),
];

/// `--bench`: pans to and fro every frame and wakes at once, so the window draws back to back.
fn poll(s: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    let Some(dir) = s.bench else { return false };
    let drawn = bench::drawn();
    if drawn >= bench::FRAMES {
        tx.close_window();
        return false;
    }
    let before = s.ed.view.pan;
    s.pan(dir * 12.0, dir * 4.0);
    if s.ed.view.pan == before {
        s.bench = Some(-dir);
    }
    tx.wake_at(now);
    true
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
    bench::start();
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("Graph engine gallery", (1120.0, 800.0), init, view) };
    rune::App::new(spec).on_frame_encoded(bench::record).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_visualization::edit::{GraphHost, HostAnswer, Revision};
    use dionysus_visualization::edit::EditEvent;
    use rune::{Env, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new(Fixture::SmallReadOnly);
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn said(s: &Gallery) -> Vec<String> {
        s.ed.proposals.log.iter().map(EditEvent::describe).collect()
    }

    fn connect(from: &str, to: &str) -> Proposal {
        Proposal::Connect { from: from.into(), to: to.into(), kind: EdgeKind::Link, name: "links".into() }
    }

    #[test]
    fn the_host_refuses_a_cycle_and_accepts_otherwise() {
        let mut h = GraphHost::new(fixtures::small());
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
        let mut h = GraphHost::new(fixtures::small());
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
        let mut h = GraphHost::new(fixtures::small());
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
        let moved = s.ed.moves.0.get("n-06").copied().expect("Cache moved");
        assert_eq!(said(&s), [
            format!("Moved Cache to ({:.0}, {:.0}). Kept in this view. Not sent to the host.", moved.x, moved.y).as_str(),
            "Connect Source to Cache. Sent at revision 1. Waiting for the host.",
            "Connect Reporter to Source. Sent at revision 1. Waiting for the host.",
            "Connect Source to Cache. Committed as revision 2.",
            "Connect Reporter to Source. Refused: a cycle is not allowed here. Nothing changed.",
            "Rename Store to Archive. Sent at revision 2. Waiting for the host.",
        ]);
        assert_eq!(s.ed.shown.revision, Revision(2));
        // The move survived the new snapshot, by id.
        let cache = s.node("Cache").expect("Cache");
        assert_eq!((s.ed.layout.nodes[cache].x, s.ed.layout.nodes[cache].y), (moved.x, moved.y));
        assert_eq!(s.ed.selection.items.len(), 2);
    }

    #[test]
    fn an_external_change_keeps_selection_and_moves_by_id_and_marks_stale() {
        let mut s = Gallery::new(Fixture::SmallEditable);
        let store = s.node("Store").expect("Store");
        s.select(Item::Node(store), Mods::default());
        s.ed.move_node("n-05", pt(500.0, 40.0));
        s.ed.propose(Proposal::Rename { item: ItemId::Node("n-04".into()), to: "Dispatcher".into() });
        s.change_elsewhere();
        assert_eq!(s.ed.shown.revision, Revision(2));
        assert_eq!(s.ed.shown.graph.nodes[3].name, "Router (renamed)");
        assert_eq!(s.ed.selection.items, [Item::Node(store)]);
        assert_eq!((s.ed.layout.nodes[store].x, s.ed.layout.nodes[store].y), (500.0, 40.0));
        assert_eq!(said(&s)[2..], ["The model moved to revision 2 while you edited.", "Rename Router to Dispatcher. Stale: the model is at revision 2. Nothing changed."]);
        // The host has nothing left to answer.
        s.ed.answer_waiting();
        assert_eq!(s.ed.proposals.log.len(), 4);
    }

    #[test]
    fn deleting_the_selected_node_drops_it_from_the_selection() {
        let mut s = Gallery::new(Fixture::SmallEditable);
        let (router, store) = (s.node("Router").expect("Router"), s.node("Store").expect("Store"));
        s.select(Item::Node(store), Mods::default());
        s.select(Item::Node(router), Mods { shift: true, ctrl: false });
        s.ed.delete();
        s.ed.answer_waiting();
        assert_eq!(said(&s).last().map(String::as_str), Some("Delete Router. Committed as revision 2."));
        let store = s.node("Store").expect("Store");
        assert_eq!(s.ed.selection.items, [Item::Node(store)]);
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

    /// Through Rune: a drag that Escape cancels puts the node back where it was before that
    /// drag, keeping an earlier move.
    #[test]
    fn a_cancelled_drag_keeps_the_earlier_move() {
        let mut rt = runtime(Gallery::new(Fixture::SmallEditable));
        let (ox, oy) = origin(&rt);
        let i = rt.state.ed.shown.graph.node_index("n-01").unwrap();
        let at = |rt: &Runtime<Gallery>| rt.state.ed.view.to_screen(rt.state.ed.layout.nodes[i].center());
        let drag = |rt: &mut Runtime<Gallery>, dx: f32, cancel: bool| {
            let c = at(rt);
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_move(ox + c.x + dx / 2.0, oy + c.y);
            rt.pointer_move(ox + c.x + dx, oy + c.y);
            if cancel {
                rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
            }
            rt.pointer_up(ox + c.x + dx, oy + c.y);
            rt.frame(1.0);
        };
        drag(&mut rt, 60.0, false);
        let moved = rt.state.ed.moves.0.get("n-01").copied().expect("the first drag moved it");
        drag(&mut rt, 80.0, true);
        assert_eq!(rt.state.ed.moves.0.get("n-01").copied(), Some(moved), "back where the first drag left it");
    }

    /// Through Rune: Ctrl+Z puts a dragged node back where it was before the drag, step by step,
    /// Ctrl+Shift+Z moves it again, a new move ends the redo, and no step reaches the host.
    #[test]
    fn moves_are_undone_and_redone_in_the_view_only() {
        let mut rt = runtime(Gallery::new(Fixture::SmallEditable));
        let (ox, oy) = origin(&rt);
        let i = rt.state.ed.shown.graph.node_index("n-01").unwrap();
        let laid_out = rt.state.ed.layout.clone();
        let drag = |rt: &mut Runtime<Gallery>, dx: f32| {
            let c = rt.state.ed.view.to_screen(rt.state.ed.layout.nodes[i].center());
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_move(ox + c.x + dx / 2.0, oy + c.y);
            rt.pointer_move(ox + c.x + dx, oy + c.y);
            rt.pointer_up(ox + c.x + dx, oy + c.y);
            rt.frame(1.0);
            rt.state.ed.layout.clone()
        };
        let z = |rt: &mut Runtime<Gallery>, shift: bool| {
            rt.key(KeyEvent { key: Key::Command('z'), mods: rune::Mods { ctrl: true, cmd: true, shift, ..Default::default() } });
            rt.frame(1.0);
            rt.state.ed.layout.clone()
        };
        let first = drag(&mut rt, 60.0);
        let second = drag(&mut rt, 40.0);
        assert!(first != laid_out && second != first);
        assert_eq!(z(&mut rt, false), first);
        assert_eq!(z(&mut rt, false), laid_out);
        assert_eq!(z(&mut rt, false), laid_out, "nothing left to undo");
        assert_eq!(z(&mut rt, true), first);
        assert_eq!(z(&mut rt, true), second);
        z(&mut rt, false);
        let other = drag(&mut rt, -50.0);
        assert_eq!(z(&mut rt, true), other, "a new move ends the redo");
        assert!(rt.state.ed.proposals.entries.is_empty(), "nothing was sent to the host");
        assert_eq!(rt.state.ed.shown.revision, Revision(1));
    }

    /// A step whose node the host has since deleted is passed over.
    #[test]
    fn undo_skips_a_node_that_is_gone() {
        let mut s = Gallery::new(Fixture::SmallEditable);
        s.ed.move_node("n-01", pt(500.0, 40.0));
        s.ed.move_node("n-04", pt(300.0, 40.0));
        s.ed.propose(Proposal::Delete { item: ItemId::Node("n-04".into()) });
        s.ed.answer_waiting();
        s.ed.undo_move();
        assert!(!s.ed.moves.0.contains_key("n-01"), "the older move was taken back");
        assert_eq!(s.ed.redo.len(), 1);
    }

    /// Custom drawing changes the look only: the same elements, names and places as the plain one.
    #[test]
    fn custom_drawing_keeps_names_places_and_selection() {
        let seen = |f: Fixture| {
            let mut rt = runtime(Gallery::new(f));
            rt.state.select(Item::Node(3), Mods::default());
            rt.frame(1.0);
            let (ox, oy) = origin(&rt);
            rt.elements()
                .into_iter()
                .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("node-") || k.starts_with("edge-")))
                .map(|e| (e.key, e.label, [e.rect[0] - ox, e.rect[1] - oy, e.rect[2], e.rect[3]].map(|v| v.round() as i32)))
                .collect::<Vec<_>>()
        };
        let plain = seen(Fixture::SmallReadOnly);
        assert_eq!(plain.len(), 8 + fixtures::small().edges.len());
        assert_eq!(seen(Fixture::SmallCustom), plain);
    }

    /// Through Rune: a node drag in editable mode moves it and logs once; Ctrl+press adds;
    /// Alt+Down follows an edge; Escape clears. Read-only: the same drag moves nothing.
    #[test]
    fn the_mouse_and_keys_drive_the_drawing() {
        for editable in [true, false] {
            let mut rt = runtime(Gallery::new(if editable { Fixture::SmallEditable } else { Fixture::SmallReadOnly }));
            let (ox, oy) = origin(&rt);
            let i = rt.state.node("Cache").expect("Cache");
            let c = rt.state.ed.view.to_screen(rt.state.ed.layout.nodes[i].center());
            let before = rt.state.ed.layout.nodes[i];
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_move(ox + c.x + 20.0, oy + c.y + 10.0);
            rt.pointer_move(ox + c.x + 40.0, oy + c.y + 20.0);
            rt.pointer_up(ox + c.x + 40.0, oy + c.y + 20.0);
            rt.frame(1.0 / 60.0);
            let after = rt.state.ed.layout.nodes[i];
            let z = rt.state.ed.view.zoom;
            if editable {
                assert!((after.x - before.x - 40.0 / z).abs() < 0.5 && (after.y - before.y - 20.0 / z).abs() < 0.5, "{before:?} -> {after:?}");
                assert_eq!(rt.state.ed.proposals.log.len(), 1);
                assert!(rt.state.ed.proposals.waiting().next().is_none(), "a move proposes nothing");
            } else {
                assert_eq!(after, before);
                assert!(rt.state.ed.proposals.log.is_empty());
            }
        }
        let mut rt = runtime(Gallery::new(Fixture::SmallReadOnly));
        let (ox, oy) = origin(&rt);
        let click = |rt: &mut Runtime<Gallery>, name: &str| {
            let i = rt.state.node(name).expect("a node");
            let c = rt.state.ed.view.to_screen(rt.state.ed.layout.nodes[i].center());
            rt.pointer_down(ox + c.x, oy + c.y);
            rt.pointer_up(ox + c.x, oy + c.y);
            rt.frame(1.0 / 60.0);
            i
        };
        let source = click(&mut rt, "Source");
        assert_eq!(rt.state.ed.selection.items, [Item::Node(source)]);
        // Alt+Down from Source follows "feeds" to Parser.
        rt.key(KeyEvent { key: Key::Down, mods: rune::Mods { alt: true, ..Default::default() } });
        rt.frame(1.0 / 60.0);
        let parser = rt.state.node("Parser").expect("Parser");
        assert_eq!(rt.state.ed.selection.items, [Item::Node(parser)]);
        rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.ed.selection.items.is_empty());
    }
}
