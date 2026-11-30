//! DigitalRust #62: the ImpactView gallery. A generic dependency graph of twelve services (no app
//! behind it) explored from a focus: inbound, outbound or both, to a depth, by edge type, with a
//! node limit. Picking a node highlights every shortest path to it from the focus and shows it
//! in the inspector. What a node's impact is comes from an in-memory host: here it has an
//! opinion only about a change to Orders DB, so every other focus shows "impact unknown".
//! "Compare with proposed" draws the baseline and a proposed snapshot in one graph and marks what
//! was added, removed or changed. Drawn by the client's one graph renderer ([`graph_view`]).
//! `cargo run --bin dionysus-impact-gallery`; headless: `-- --scene NAME --snap out.png`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use dionysus_theme::Look;
use dionysus_ui_rune::graph_view::{self, GraphView, Hooks, ring};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::impact::{self, Assessments, Comparison, Direction, Projection, Query, Traversal};
use dionysus_visualization::{EdgeLabel, Graph, Item, Viewport, hit, labels, pt};
use rune::{AppSpec, Cx, Drag, El, Key, KeyEvent, LiveRegion, Phase, Tx, WheelEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

const SIZE: (f32, f32) = (720.0, 540.0);
const STEP: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;
const MAX_DEPTH: usize = 6;
/// The small limit the "Limit" toggle sets, to show truncation on a twelve-node fixture.
const SMALL_LIMIT: usize = 3;

/// The host: it owns the graphs and says what a change to a focus affects. Its judgement is its
/// own; this gallery only knows about Orders DB.
fn assess(focus: &str) -> Assessments {
    if focus == "db" { impact::orders_db_assessment() } else { Assessments::new() }
}

struct Gallery {
    look: Look,
    baseline: Graph,
    comparison: Comparison,
    compare: bool,
    query: Query,
    /// Edge types not followed.
    hidden: BTreeSet<String>,
    host: Assessments,
    traversal: Traversal,
    shown: Projection,
    labels: Vec<EdgeLabel>,
    view: Viewport,
    /// The picked item's stable id: a node or an edge of the source graph. Kept across refreshes.
    picked: Option<Picked>,
    /// What the renderer highlights: the picked item and, for a node, its paths from the focus.
    highlight: Vec<Item>,
    /// Earlier focuses, for Back.
    back: Vec<String>,
    panels: bool,
    grab: dionysus_visualization::Point,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Picked {
    Node(String),
    Edge(String),
}

impl Gallery {
    fn new() -> Gallery {
        let baseline = impact::dependencies();
        let comparison = impact::compare(&baseline, &impact::dependencies_proposed());
        let query = Query { focus: "db".into(), direction: Direction::Inbound, depth: 2, types: BTreeSet::new(), limit: usize::MAX };
        let traversal = impact::traverse(&baseline, &query).expect("the fixture has Orders DB");
        let host = assess(&query.focus);
        let shown = impact::project(&baseline, &traversal, &host, None);
        let labels = labels(&shown.graph, &shown.layout);
        let view = Viewport::fit(SIZE, &shown.layout.bounds);
        let mut s = Gallery {
            look: Look::default(),
            baseline,
            comparison,
            compare: false,
            query,
            hidden: BTreeSet::new(),
            host,
            traversal,
            shown,
            labels,
            view,
            picked: None,
            highlight: Vec::new(),
            back: Vec::new(),
            panels: true,
            grab: pt(0.0, 0.0),
        };
        s.refresh();
        s
    }

    fn source(&self) -> &Graph {
        if self.compare { &self.comparison.graph } else { &self.baseline }
    }

    /// Everything after a change of focus, direction, depth, filter, limit or snapshot: the
    /// traversal, the drawing and a fitted camera. The pick follows its id; it is dropped when
    /// no longer shown.
    fn refresh(&mut self) {
        if self.source().node_index(&self.query.focus).is_none() {
            // The focus exists only in the proposed snapshot: back to the default.
            self.query.focus = "db".into();
        }
        let all = impact::types(self.source());
        self.query.types = if self.hidden.is_empty() { BTreeSet::new() } else { all.difference(&self.hidden).cloned().collect() };
        self.host = assess(&self.query.focus);
        let g = self.source();
        let t = impact::traverse(g, &self.query).expect("the focus is in the graph");
        let shown = impact::project(g, &t, &self.host, self.compare.then_some(&self.comparison));
        self.labels = labels(&shown.graph, &shown.layout);
        self.view = Viewport::fit(SIZE, &shown.layout.bounds);
        (self.traversal, self.shown) = (t, shown);
        self.rehighlight();
    }

    fn rehighlight(&mut self) {
        let g = if self.compare { &self.comparison.graph } else { &self.baseline };
        let (t, p) = (&self.traversal, &self.shown);
        self.highlight = match &self.picked {
            Some(Picked::Node(id)) => match g.node_index(id).and_then(|i| p.node(i).map(|at| (i, at))) {
                Some((i, at)) => std::iter::once(Item::Node(at)).chain(t.paths_to(g, i).into_iter().filter_map(|k| p.edge(k)).map(Item::Edge)).collect(),
                None => Vec::new(),
            },
            Some(Picked::Edge(id)) => g.edge_index(id).and_then(|k| p.edge(k)).map(Item::Edge).into_iter().collect(),
            None => Vec::new(),
        };
        if self.highlight.is_empty() {
            self.picked = None;
        }
    }

    /// Picks a drawn item: inspected, and a node's paths from the focus highlighted.
    fn pick(&mut self, item: Item) {
        let g = &self.shown.graph;
        self.picked = match item {
            Item::Node(i) => g.nodes.get(i).map(|n| Picked::Node(n.id.clone())),
            Item::Edge(k) => g.edges.get(k).map(|e| Picked::Edge(e.id.clone())),
        };
        self.rehighlight();
    }

    fn pick_node(&mut self, id: &str) {
        if let Some(i) = self.shown.graph.node_index(id) {
            self.pick(Item::Node(i));
            self.reveal(Item::Node(i));
        }
    }

    /// The picked node becomes the focus; the old focus goes on the Back list.
    fn focus_picked(&mut self) {
        let Some(Picked::Node(id)) = self.picked.clone() else { return };
        if id == self.query.focus {
            return;
        }
        self.back.push(std::mem::replace(&mut self.query.focus, id));
        self.refresh();
    }

    fn go_back(&mut self) {
        if let Some(id) = self.back.pop() {
            self.query.focus = id;
            self.refresh();
        }
    }

    fn direction(&mut self, d: Direction) {
        self.query.direction = d;
        self.refresh();
    }

    fn depth(&mut self, by: isize) {
        self.query.depth = self.query.depth.saturating_add_signed(by).clamp(1, MAX_DEPTH);
        self.refresh();
    }

    fn toggle_type(&mut self, ty: &str) {
        if !self.hidden.remove(ty) {
            self.hidden.insert(ty.to_owned());
        }
        self.refresh();
    }

    fn toggle_limit(&mut self) {
        self.query.limit = if self.query.limit == usize::MAX { SMALL_LIMIT } else { usize::MAX };
        self.refresh();
    }

    fn toggle_compare(&mut self) {
        self.compare ^= true;
        self.refresh();
    }

    fn clear(&mut self) {
        self.picked = None;
        self.highlight.clear();
    }

    fn reveal(&mut self, item: Item) {
        let r = match item {
            Item::Node(i) => self.shown.layout.nodes.get(i).copied(),
            Item::Edge(i) => self.labels.iter().find(|l| l.edge == i).map(|l| l.rect),
        };
        if let Some(r) = r {
            self.view.reveal(&r, &self.shown.layout.bounds);
        }
    }

    fn zoom(&mut self, factor: f32) {
        self.view.zoom_at(factor, pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &self.shown.layout.bounds);
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.shown.layout.bounds);
    }

    fn focus_name(&self) -> String {
        let g = self.source();
        g.node_index(&self.query.focus).map_or_else(|| self.query.focus.clone(), |i| g.nodes[i].name.clone())
    }
}

fn key(s: &mut Gallery, ev: &KeyEvent, _: &mut Tx) -> bool {
    match &ev.key {
        Key::Left => s.pan(STEP, 0.0),
        Key::Right => s.pan(-STEP, 0.0),
        Key::Up => s.pan(0.0, STEP),
        Key::Down => s.pan(0.0, -STEP),
        Key::Escape if s.picked.is_some() => s.clear(),
        Key::Backspace if !s.back.is_empty() => s.go_back(),
        Key::Text(t) if t == "f" => s.focus_picked(),
        Key::Text(t) if t == "]" => s.depth(1),
        Key::Text(t) if t == "[" => s.depth(-1),
        Key::Text(t) if t == "+" || t == "=" => s.zoom(ZOOM_STEP),
        Key::Text(t) if t == "-" => s.zoom(1.0 / ZOOM_STEP),
        Key::Text(t) if t == "0" => s.view = Viewport::fit(SIZE, &s.shown.layout.bounds),
        _ => return false,
    }
    true
}

fn wheel(s: &mut Gallery, e: WheelEvent, _: &mut Tx) -> bool {
    if e.precise || e.touch {
        s.pan(e.dx, e.dy);
    } else {
        s.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &s.shown.layout.bounds);
    }
    true
}

fn drag(s: &mut Gallery, g: &mut Drag, _: &mut Tx) {
    match g.phase {
        Phase::Down => s.grab = s.view.pan,
        Phase::Move => {
            s.view.pan = pt(s.grab.x + g.dx, s.grab.y + g.dy);
            s.view.clamp(&s.shown.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            match hit(&s.shown.layout, s.view.to_world(pt(g.x, g.y)), 6.0 / s.view.zoom) {
                Some(item) => s.pick(item),
                None => s.clear(),
            }
        }
        Phase::Up => {}
    }
}

/// A toggle shows its state in words (a check mark), not only in its fill.
fn button(label: impl Into<String>, on: bool) -> Button {
    let label = label.into();
    Button::new(if on { format!("✓ {label}") } else { label }).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Outline })
}

fn controls(s: &Gallery, k: &Skin) -> El {
    let dirs = [Direction::Inbound, Direction::Outbound, Direction::Both].map(|d| {
        let on = s.query.direction == d;
        let word = d.word();
        button(word, on).on_press(move |s: &mut Gallery| s.direction(d)).build(k).press_on_return().label(format!("Follow {word}{}", if on { ", chosen" } else { "" }))
    });
    let depth = row()
        .gap(k.s(6.0))
        .center_y()
        .child(button("Fewer hops", false).disabled(s.query.depth <= 1).on_press(|s: &mut Gallery| s.depth(-1)).build(k).press_on_return())
        .child(text(format!("Depth {}", s.query.depth)).color(k.c.text_strong).live_region(LiveRegion::Polite))
        .child(button("More hops", false).disabled(s.query.depth >= MAX_DEPTH).on_press(|s: &mut Gallery| s.depth(1)).build(k).press_on_return());
    let all = impact::types(s.source());
    let types = all.iter().map(|ty| {
        let on = !s.hidden.contains(ty);
        // The last followed type cannot be hidden: an empty filter would follow everything.
        let last = on && all.len() - s.hidden.len() == 1;
        let owned = ty.clone();
        button(ty.clone(), on)
            .disabled(last)
            .on_press(move |s: &mut Gallery| s.toggle_type(&owned))
            .build(k)
            .press_on_return()
            .label(format!("Follow {ty} edges, {}", if on { "on" } else { "off" }))
    });
    let limited = s.query.limit != usize::MAX;
    let back = s.back.last().map(|id| s.source().node_index(id).map_or(id.clone(), |i| s.source().nodes[i].name.clone()));
    col()
        .gap(k.s(8.0))
        .child(row().gap(k.s(8.0)).flex_wrap().center_y().children(dirs).child(depth))
        .child(row().gap(k.s(6.0)).flex_wrap().center_y().child(text("Edge types").font(k.ty.small).color(k.c.text_weak)).children(types))
        .child(
            row()
                .gap(k.s(8.0))
                .flex_wrap()
                .child(button(format!("Limit to {SMALL_LIMIT} each way"), limited).on_press(Gallery::toggle_limit).build(k).press_on_return().label(format!("Limit to {SMALL_LIMIT} nodes each way, {}", if limited { "on" } else { "off" })))
                .child(button("Compare with proposed", s.compare).on_press(Gallery::toggle_compare).build(k).press_on_return().label(format!("Compare with proposed, {}", if s.compare { "on" } else { "off" })))
                .child(button("Focus on picked", false).disabled(!matches!(&s.picked, Some(Picked::Node(id)) if *id != s.query.focus)).on_press(Gallery::focus_picked).build(k).press_on_return())
                .child(button(back.map_or_else(|| "Back".to_owned(), |n| format!("Back to {n}")), false).disabled(s.back.is_empty()).on_press(Gallery::go_back).build(k).press_on_return()),
        )
}

fn field(name: &str, value: String, k: &Skin) -> El {
    col().gap(1.0).child(text(name.to_owned()).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap())
}

fn inspector(s: &Gallery, k: &Skin) -> El {
    let g = &s.shown.graph;
    let picked = s.highlight.first().copied();
    let mut body = col().gap(k.s(8.0));
    match picked {
        None => body = body.child(text("Pick a node to see its paths from the focus and what the host says about it.").color(k.c.text_weak).wrap()),
        Some(item) => {
            for p in g.properties(item) {
                body = body.child(field(p.name, p.value.clone(), k));
            }
            if let Item::Node(_) = item {
                let n = s.highlight.len() - 1;
                body = body.child(field("Highlighted", format!("{n} edge{} on the shortest paths from the focus", if n == 1 { "" } else { "s" }), k));
            }
        }
    }
    Card::new().title("Inspector", None).child(body).build(k).key("inspector").w(380.0)
}

/// Every shown node in reading order (focus, then by side and hops), as buttons that pick it.
fn affected(s: &Gallery, k: &Skin) -> El {
    let (g, p, t) = (s.source(), &s.shown, &s.traversal);
    let mut order: Vec<usize> = (0..p.graph.nodes.len()).collect();
    order.sort_by_key(|&i| (t.side(p.nodes[i]).map(|(side, h)| (side, h.depth)), p.nodes[i]));
    let items = order.into_iter().map(|i| {
        let n = &p.graph.nodes[i];
        let on = s.highlight.first() == Some(&Item::Node(i));
        let id = n.id.clone();
        // Two lines, name over note, so a long note wraps inside the card.
        let entry = col()
            .key(format!("shown-{id}"))
            .w_full()
            .px(k.s(8.0))
            .py(k.s(4.0))
            .radius(k.radius.md)
            .fill(if on { k.c.layer_02 } else { k.c.bg_base })
            .border(if on { 2.0 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .child(text(n.name.clone()).color(k.c.text_strong))
            .child(text(n.note.clone()).font(k.ty.small).color(k.c.text_weak).wrap())
            .role("button")
            .label(format!("{}, {}{}", n.name, n.note, if on { ", picked" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(move |s: &mut Gallery, _: &mut Tx| s.pick_node(&id))
            .press_on_return();
        ring(k, entry)
    });
    let mut summary = format!("{} of {} nodes shown", p.graph.nodes.len(), g.nodes.len());
    if t.truncated {
        summary.push_str("; the node limit cut some off");
    }
    let body = col()
        .gap(k.s(4.0))
        .child(text(summary).font(k.ty.small).color(k.c.text_weak).wrap().live_region(LiveRegion::Polite))
        .child(col().role("list").label("Shown nodes").gap(k.s(2.0)).children(items))
        .child(text("Impact is the host's word: reaching a node does not mean the change affects it.").font(k.ty.small).color(k.c.text_weak).wrap());
    Card::new().title(format!("From {}, {}", s.focus_name(), s.query.direction.word()), None).child(body).build(k).key("affected").w(380.0)
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let tools = row()
        .w_full()
        .gap(k.s(8.0))
        .center_y()
        .child(heading("Impact view gallery", k).grow(1.0))
        .child(Button::new(if s.panels { "Hide panels" } else { "Show panels" }).variant(ButtonVariant::Ghost).on_press(|s: &mut Gallery| s.panels ^= true).build(k).press_on_return());
    let gv = GraphView { graph: &s.shown.graph, layout: &s.shown.layout, labels: &s.labels, view: s.view, selected: &s.highlight };
    let hooks = Hooks {
        press: |s: &mut Gallery, item, _: &mut Tx| s.pick(item),
        focus: Gallery::reveal,
        drag_node: None,
        open: None,
    };
    let snapshot = if s.compare { "baseline and proposed" } else { "baseline" };
    let label = format!("Impact of {}, {}, depth {}, {snapshot}: {} nodes shown", s.focus_name(), s.query.direction.word(), s.query.depth, s.shown.graph.nodes.len());
    let canvas = ring(k, graph_view::drawing(&gv, k, label, hooks).on_key(key).on_wheel(wheel).on_drag(drag));
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(canvas);
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(inspector(s, k)).child(affected(s, k)));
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
        .child(controls(s, k))
        .child(main)
        .child(
            text("Inbound columns are left of the focus, outbound right, one per hop. Tab moves between nodes and edges, Return picks; F focuses the picked node, Backspace goes back, [ and ] change the depth; arrows pan, + and − zoom, 0 fits, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    // What depends on Orders DB, two hops in; Web shop picked: both its routes lit.
    ("db-inbound", |s| s.pick_node("web")),
    // What Web shop depends on, three hops out; Orders DB picked.
    ("web-outbound", |s| {
        s.query.focus = "web".into();
        s.direction(Direction::Outbound);
        s.depth(1);
        s.pick_node("db");
    }),
    // Order API both ways: Payments on a cycle with it, Catalogue and Search not reached.
    ("api-both", |s| {
        s.query.focus = "api".into();
        s.direction(Direction::Both);
        s.pick_node("pay");
    }),
    // Only "calls" followed, four hops from Web shop.
    ("calls-only", |s| {
        s.query.focus = "web".into();
        s.query.depth = 4;
        s.query.direction = Direction::Outbound;
        for ty in ["consumes", "publishes", "reads", "writes"] {
            s.hidden.insert(ty.into());
        }
        s.refresh();
    }),
    ("truncated", |s| {
        s.query.focus = "web".into();
        s.query.direction = Direction::Outbound;
        s.query.depth = 3;
        s.toggle_limit();
    }),
    // Baseline against proposed: Fraud check added, Reporting's queue link removed.
    ("compare", |s| {
        s.toggle_compare();
        s.pick_node("fraud");
    }),
    // A focus the host has no opinion on: everything "impact unknown".
    ("unknown", |s| {
        s.pick_node("api");
        s.focus_picked();
        s.direction(Direction::Both);
    }),
];

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Impact view gallery", (1180.0, 860.0), Gallery::new, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new();
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn shown_ids(s: &Gallery) -> Vec<&str> {
        let mut v: Vec<&str> = s.shown.graph.nodes.iter().map(|n| n.id.as_str()).collect();
        v.sort();
        v
    }

    fn lit_edges(s: &Gallery) -> Vec<&str> {
        s.highlight.iter().filter_map(|it| if let Item::Edge(k) = it { Some(s.shown.graph.edges[*k].id.as_str()) } else { None }).collect()
    }

    #[test]
    fn every_scene_shows_what_it_says() {
        let s = scene("db-inbound");
        assert_eq!(shown_ids(&s), ["api", "db", "ledger", "pay", "report", "web"]);
        assert_eq!(lit_edges(&s), ["d01", "d06", "d07"], "Web shop's two shortest routes, via Order API's read and write");
        let s = scene("web-outbound");
        assert_eq!(s.query.depth, 3);
        assert_eq!(lit_edges(&s), ["d01", "d06", "d07"]);
        let s = scene("api-both");
        let pay = &s.shown.graph.nodes[s.shown.graph.node_index("pay").expect("pay")];
        assert!(pay.note.contains("cycle"), "{}", pay.note);
        assert!(!shown_ids(&s).contains(&"search"));
        let s = scene("calls-only");
        assert_eq!(shown_ids(&s), ["api", "auth", "cat", "ledger", "pay", "search", "web"]);
        assert!(s.shown.graph.edges.iter().all(|e| e.name.starts_with("calls")));
        let s = scene("truncated");
        assert!(s.traversal.truncated);
        assert_eq!(s.shown.graph.nodes.len(), 1 + SMALL_LIMIT);
        let s = scene("compare");
        let fraud = &s.shown.graph.nodes[s.shown.graph.node_index("fraud").expect("fraud")];
        assert!(fraud.note.ends_with("added in proposed"), "{}", fraud.note);
        assert!(s.shown.graph.edges.iter().any(|e| e.id == "d21" && e.name.ends_with("added in proposed")));
        let s = scene("unknown");
        assert_eq!((s.query.focus.as_str(), s.back.as_slice()), ("api", ["db".to_owned()].as_slice()));
        assert!(s.shown.graph.nodes.iter().filter(|n| n.id != "api").all(|n| n.note.contains("impact unknown")));
    }

    #[test]
    fn the_pick_survives_a_refresh_and_goes_when_its_node_does() {
        let mut s = scene("db-inbound");
        s.depth(-1);
        assert!(s.picked.is_none(), "Web shop is two hops away: no longer shown, so no longer picked");
        s.pick_node("api");
        s.direction(Direction::Both);
        s.depth(2);
        assert_eq!(s.picked, Some(Picked::Node("api".into())));
        assert_eq!(s.highlight.first().map(|&it| s.shown.graph.properties(it)[0].value.clone()), Some("Order API".into()));
        s.toggle_compare();
        s.pick_node("fraud");
        s.toggle_compare();
        assert!(s.picked.is_none(), "Fraud check exists only in the proposed snapshot");
        s.toggle_compare();
        s.pick_node("fraud");
        s.focus_picked();
        s.toggle_compare();
        assert_eq!(s.query.focus, "db", "a focus missing from the baseline falls back to Orders DB");
    }

    #[test]
    fn depth_and_types_stay_in_range() {
        let mut s = Gallery::new();
        for _ in 0..10 {
            s.depth(1);
        }
        assert_eq!(s.query.depth, MAX_DEPTH);
        for _ in 0..10 {
            s.depth(-1);
        }
        assert_eq!(s.query.depth, 1);
        s.toggle_type("reads");
        assert!(!s.query.types.contains("reads") && s.query.types.contains("writes"));
        s.toggle_type("reads");
        assert!(s.query.types.is_empty(), "all types followed again");
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1180.0, 860.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    #[test]
    fn the_mouse_picks_and_keys_focus_go_back_and_change_depth() {
        let mut rt = runtime(Gallery::new());
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("diagram")).expect("the drawing");
        let (ox, oy) = (e.rect[0], e.rect[1]);
        let i = rt.state.shown.graph.node_index("api").expect("api");
        let c = rt.state.view.to_screen(rt.state.shown.layout.nodes[i].center());
        rt.pointer_down(ox + c.x, oy + c.y);
        rt.pointer_up(ox + c.x, oy + c.y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.picked, Some(Picked::Node("api".into())));
        assert_eq!(rt.state.highlight.len(), 3, "Order API and both its edges into Orders DB");
        let press = |rt: &mut Runtime<Gallery>, t: &str| {
            rt.key(KeyEvent { key: Key::Text(t.into()), mods: rune::Mods::default() });
            rt.frame(1.0 / 60.0);
        };
        press(&mut rt, "f");
        assert_eq!(rt.state.query.focus, "api");
        press(&mut rt, "]");
        assert_eq!(rt.state.query.depth, 3);
        rt.key(KeyEvent { key: Key::Backspace, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.query.focus, "db");
        assert!(rt.state.back.is_empty());
        rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.picked.is_none());
    }
}
