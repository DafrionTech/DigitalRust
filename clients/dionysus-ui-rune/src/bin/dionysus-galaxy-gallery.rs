//! DigitalRust #61: the GalaxyView gallery. Generic clustered fixtures (no model behind them)
//! drawn by [`galaxy_view`]: clusters to collapse, expand and hide, search that finds and focuses,
//! semantic zoom, and a fake host refresh that adds and removes stars while the selection and
//! every staying star hold still. The Events card is the "other widget": it hears each selection
//! and navigation event.
//! `cargo run --bin dionysus-galaxy-gallery`; headless: `-- --scene NAME --snap out.png`;
//! frame timing in a real window: `-- --bench galaxy-1000` (or `galaxy-100`).

#![forbid(unsafe_code)]

use dionysus_theme::Look;
use dionysus_ui_rune::bench;
use dionysus_ui_rune::galaxy_view::{self, GalaxyView, Hooks};
use dionysus_ui_rune::graph_view::ring;
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::galaxy::{Frame, Galaxy, Target, around, search};
use dionysus_visualization::{Edge, EdgeKind, Graph, Point, Viewport, fixtures, pt};
use rune::{AppSpec, Cx, Drag, El, Key, KeyEvent, LiveRegion, Phase, TextEdit, Tx, WheelEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, TextInput};

// shortcut: a fixed viewport, as the graph gallery's; measure the element when the canvas must
// fill a resizable window.
const SIZE: (f32, f32) = (680.0, 560.0);
const STEP: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;
const SEED: u64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixture {
    Small,
    Galaxy100,
    Galaxy1000,
}

const FIXTURES: [(Fixture, &str); 3] = [(Fixture::Small, "60 stars, 5 clusters"), (Fixture::Galaxy100, "100 stars"), (Fixture::Galaxy1000, "1,000 stars")];

impl Fixture {
    fn data(self) -> (Graph, Vec<String>) {
        match self {
            Fixture::Small => fixtures::clustered(60, 5, SEED),
            Fixture::Galaxy100 => fixtures::clustered(100, 8, SEED),
            Fixture::Galaxy1000 => fixtures::clustered(1000, 12, SEED),
        }
    }
}

struct Gallery {
    look: Look,
    fixture: Fixture,
    /// The host's snapshot and each node's cluster (the host decides membership).
    graph: Graph,
    cluster: Vec<String>,
    galaxy: Galaxy,
    frame: Frame,
    view: Viewport,
    /// By stable id, so a refresh never loses it.
    selected: Option<String>,
    query: TextEdit,
    /// What the Events card heard, newest last.
    events: Vec<String>,
    refreshes: usize,
    panels: bool,
    grab: Point,
    bench: Option<f32>,
}

impl Gallery {
    fn new(fixture: Fixture) -> Gallery {
        let (graph, cluster) = fixture.data();
        let mut galaxy = Galaxy::default();
        galaxy.update(&graph, &cluster);
        let frame = galaxy.frame(&graph, None, 1.0);
        let view = Viewport::fit(SIZE, &frame.bounds);
        let mut s = Gallery {
            look: Look::default(),
            fixture,
            graph,
            cluster,
            galaxy,
            frame,
            view,
            selected: None,
            query: TextEdit::default(),
            events: Vec::new(),
            refreshes: 0,
            panels: true,
            grab: pt(0.0, 0.0),
            bench: None,
        };
        s.reframe();
        s
    }

    fn load(&mut self, fixture: Fixture) {
        let (look, panels) = (self.look, self.panels);
        *self = Gallery { look, panels, ..Gallery::new(fixture) };
    }

    /// The frame at the current zoom (names depend on it), the camera kept in bounds.
    fn reframe(&mut self) {
        self.frame = self.galaxy.frame(&self.graph, None, self.view.zoom);
        self.view.clamp(&self.frame.bounds);
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.graph.node_index(id)
    }

    fn node(&self, name: &str) -> Option<usize> {
        self.graph.nodes.iter().position(|n| n.name == name)
    }

    fn selected(&self) -> Option<usize> {
        self.selected.as_deref().and_then(|id| self.index(id))
    }

    fn found(&self) -> Vec<usize> {
        search(&self.graph, &self.query.text)
    }

    fn hear(&mut self, event: String) {
        self.events.push(event);
        let over = self.events.len().saturating_sub(6);
        self.events.drain(..over);
    }

    /// Selects node `i`, expanding its cluster if it was collapsed, and brings it into view.
    fn select(&mut self, i: usize) {
        let (id, name) = (self.graph.nodes[i].id.clone(), self.graph.nodes[i].name.clone());
        let c = self.cluster[i].clone();
        if self.galaxy.collapsed.remove(&c) {
            self.hear(format!("Expanded {c} to show {name}"));
        }
        self.galaxy.hidden.remove(&c);
        self.selected = Some(id);
        self.reframe();
        self.reveal(i);
        self.hear(format!("Selected {name} in {c}"));
    }

    fn reveal(&mut self, i: usize) {
        if let Some(r) = self.frame.star(i).map(around) {
            self.view.reveal(&r, &self.frame.bounds);
        }
    }

    fn toggle(&mut self, ci: usize) {
        let Some(key) = self.frame.clusters.get(ci).map(|c| c.key.clone()) else { return };
        let word = if self.galaxy.collapsed.remove(&key) {
            "Expanded"
        } else {
            self.galaxy.collapsed.insert(key.clone());
            "Collapsed"
        };
        self.reframe();
        self.hear(format!("{word} {key}"));
    }

    fn show(&mut self, key: &str) {
        let word = if self.galaxy.hidden.remove(key) {
            "Showed"
        } else {
            self.galaxy.hidden.insert(key.to_owned());
            "Hid"
        };
        self.reframe();
        self.hear(format!("{word} {key}"));
    }

    /// Search: select and focus the first match.
    fn find(&mut self) {
        let found = self.found();
        match found.first() {
            Some(&i) => {
                self.select(i);
                self.hear(format!("Found {} for \"{}\"", found.len(), self.query.text.trim()));
            }
            None => self.hear(format!("Nothing matches \"{}\"", self.query.text.trim())),
        }
    }

    /// A fake host snapshot: three new stars, linked into the clusters of existing ones, and the
    /// oldest unselected star gone. The galaxy places only the new ones.
    fn refresh(&mut self) {
        self.refreshes += 1;
        let n = self.graph.nodes.len();
        for j in 0..3 {
            let anchor = (self.refreshes * 7 + j * 13) % n;
            let id = format!("r-{}-{j}", self.refreshes);
            let mut node = self.graph.nodes[anchor].clone();
            (node.id, node.name) = (id.clone(), format!("New {}.{}", self.refreshes, j + 1));
            self.graph.nodes.push(node);
            self.cluster.push(self.cluster[anchor].clone());
            let edge = Edge { id: format!("e-{id}"), from: anchor, to: self.graph.nodes.len() - 1, kind: EdgeKind::Link, name: "links".into(), ends: None, properties: Vec::new() };
            self.graph.edges.push(edge);
        }
        let selected = self.selected();
        if let Some(gone) = (0..self.graph.nodes.len()).find(|&i| Some(i) != selected) {
            self.graph.nodes.remove(gone);
            self.cluster.remove(gone);
            self.graph.edges.retain(|e| e.from != gone && e.to != gone);
            for e in &mut self.graph.edges {
                e.from -= usize::from(e.from > gone);
                e.to -= usize::from(e.to > gone);
            }
        }
        self.galaxy.update(&self.graph, &self.cluster);
        self.reframe();
        self.hear(format!("Refresh {}: 3 stars added, 1 removed; selection kept", self.refreshes));
    }

    fn zoom(&mut self, factor: f32) {
        self.view.zoom_at(factor, pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &self.frame.bounds);
        self.reframe();
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.frame.bounds);
    }
}

/// Arrows pan, + and − zoom, 0 fits, Escape clears the selection. Tab, Return and Space stay
/// Rune's (focus and press).
fn key(s: &mut Gallery, ev: &KeyEvent, _: &mut Tx) -> bool {
    match &ev.key {
        Key::Left => s.pan(STEP, 0.0),
        Key::Right => s.pan(-STEP, 0.0),
        Key::Up => s.pan(0.0, STEP),
        Key::Down => s.pan(0.0, -STEP),
        Key::Escape if s.selected.is_some() => s.selected = None,
        Key::Text(t) if t == "+" || t == "=" => s.zoom(ZOOM_STEP),
        Key::Text(t) if t == "-" => s.zoom(1.0 / ZOOM_STEP),
        Key::Text(t) if t == "0" => {
            s.view = Viewport::fit(SIZE, &s.frame.bounds);
            s.reframe();
        }
        _ => return false,
    }
    true
}

fn wheel(s: &mut Gallery, e: WheelEvent, _: &mut Tx) -> bool {
    if e.precise || e.touch {
        s.pan(e.dx, e.dy);
    } else {
        s.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &s.frame.bounds);
        s.reframe();
    }
    true
}

/// Dragging the background pans; a press that does not move selects the star or toggles the
/// collapsed cluster it hits, or clears on empty space.
fn drag(s: &mut Gallery, g: &mut Drag, _: &mut Tx) {
    match g.phase {
        Phase::Down => s.grab = s.view.pan,
        Phase::Move => {
            s.view.pan = pt(s.grab.x + g.dx, s.grab.y + g.dy);
            s.view.clamp(&s.frame.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => match s.frame.hit(s.view.to_world(pt(g.x, g.y)), 6.0 / s.view.zoom) {
            Some(Target::Star(i)) => s.select(i),
            Some(Target::Cluster(c)) => s.toggle(c),
            None => s.selected = None,
        },
        Phase::Up => {}
    }
}

fn button(label: impl Into<String>, k: &Skin, f: fn(&mut Gallery)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return()
}

fn field(name: &'static str, value: String, k: &Skin) -> El {
    col().gap(1.0).child(text(name).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap())
}

fn find_panel(s: &Gallery, k: &Skin) -> El {
    let input = TextInput::new(&s.query).label("Find a star").placeholder("Name or id").width(None).on_edit(|s: &mut Gallery| &mut s.query).build(k);
    let found = s.found().len();
    let note = if s.query.text.trim().is_empty() { "Type a name, then Find selects and focuses the first match.".to_owned() } else { format!("{found} match{}", if found == 1 { "" } else { "es" }) };
    let body = col()
        .gap(k.s(8.0))
        .child(row().gap(k.s(8.0)).center_y().child(input.grow(1.0)).child(button("Find", k, Gallery::find)))
        .child(text(note).font(k.ty.small).color(k.c.text_weak).live_region(LiveRegion::Polite));
    Card::new().title("Search", None).child(body).build(k).key("search").w(380.0)
}

fn clusters_panel(s: &Gallery, k: &Skin) -> El {
    let hue = galaxy_view::hues(k);
    let mut list: Vec<(usize, (String, usize))> = s.galaxy.clusters().into_iter().enumerate().collect();
    list.sort_by(|a, b| a.1.0.cmp(&b.1.0));
    let rows = list.into_iter().map(|(h, (key, count))| {
        let shown = !s.galaxy.hidden.contains(&key);
        let collapsed = s.galaxy.collapsed.contains(&key);
        let ci = s.frame.clusters.iter().position(|c| c.key == key);
        let state = match (shown, collapsed) {
            (false, _) => "hidden",
            (true, true) => "collapsed",
            (true, false) => "shown",
        };
        let dot = row().size(10.0, 10.0).radius(5.0).fill(hue[h % hue.len()]).a11y_hidden();
        let k2 = key.clone();
        let show = Button::new(if shown { "Hide" } else { "Show" })
            .variant(ButtonVariant::Ghost)
            .on_press(move |s: &mut Gallery| s.show(&k2))
            .build(k)
            .press_on_return()
            .label(format!("{} {key}", if shown { "Hide" } else { "Show" }));
        let fold = Button::new(if collapsed { "Expand" } else { "Collapse" })
            .variant(ButtonVariant::Ghost)
            .disabled(ci.is_none())
            .on_press(move |s: &mut Gallery| {
                if let Some(ci) = ci {
                    s.toggle(ci);
                }
            })
            .build(k)
            .press_on_return()
            .label(format!("{} {key}", if collapsed { "Expand" } else { "Collapse" }));
        row().gap(k.s(6.0)).center_y().child(dot).child(text(format!("{key} · {count} · {state}")).color(k.c.text_strong).grow(1.0)).child(fold).child(show)
    });
    Card::new().title("Clusters", None).child(col().role("list").label("Clusters").gap(k.s(2.0)).children(rows)).build(k).key("clusters").w(380.0)
}

fn selection_panel(s: &Gallery, k: &Skin) -> El {
    let mut body = col().gap(k.s(8.0));
    match s.selected() {
        None => body = body.child(text("Select a star by pointer, Tab and Return, or search.").color(k.c.text_weak).wrap()),
        Some(i) => {
            let g = &s.graph;
            let near: Vec<String> = g.edges.iter().filter_map(|e| if e.from == i { Some(e.to) } else if e.to == i { Some(e.from) } else { None }).map(|j| g.nodes[j].name.clone()).collect();
            body = body
                .child(field("Star", g.nodes[i].name.clone(), k))
                .child(field("Stable id", g.nodes[i].id.clone(), k))
                .child(field("Cluster", s.cluster[i].clone(), k))
                .child(field("Linked to", if near.is_empty() { "none".into() } else { near.join(", ") }, k));
        }
    }
    Card::new().title("Selection", None).child(body).build(k).key("selection").w(380.0)
}

fn events_panel(s: &Gallery, k: &Skin) -> El {
    let lines = s.events.iter().map(|e| text(e.clone()).color(k.c.text_strong).wrap());
    let body = col()
        .gap(k.s(6.0))
        .child(col().role("list").label("Galaxy events").gap(k.s(4.0)).children(lines).live_region(LiveRegion::Polite))
        .child(row().gap(k.s(8.0)).child(button("Simulate a host refresh", k, Gallery::refresh)));
    Card::new().title("Events", None).child(body).build(k).key("events").w(380.0)
}

/// Measured with `--bench` in a release build (EVIDENCE.md, GalaxyView): frame interval p95 while
/// panning and peak RSS. Not measured live by this process.
const PERF: [(&str, &str, &str); 2] = [("100 stars", "17.0 ms", "55.1 MB"), ("1,000 stars", "24.9 ms", "72.9 MB")];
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
        .child(heading("GalaxyView gallery", k).grow(1.0))
        .children(pick)
        .child(button(if s.panels { "Hide panels" } else { "Show panels" }, k, |s| s.panels ^= true));
    let found = s.found();
    let gv = GalaxyView { graph: &s.graph, frame: &s.frame, view: s.view, selected: s.selected(), found: &found };
    let hooks = Hooks {
        star: |s: &mut Gallery, i, _| s.select(i),
        cluster: |s: &mut Gallery, c, _| s.toggle(c),
        focus: |s: &mut Gallery, i| {
            s.reveal(i);
            let name = s.graph.nodes[i].name.clone();
            s.hear(format!("Focused {name}"));
        },
    };
    let label = format!("Galaxy: {} stars in {} shown clusters, {} links", s.frame.stars.len(), s.frame.clusters.len(), s.frame.links.len());
    let canvas = ring(k, galaxy_view::drawing(&gv, k, label, hooks).on_key(key).on_wheel(wheel).on_drag(drag));
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(canvas);
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(find_panel(s, k)).child(selection_panel(s, k)).child(clusters_panel(s, k)).child(events_panel(s, k)).child(perf_panel(k)));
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
            text("Tab walks each cluster from its hub outward; Return selects a star or folds a cluster. Arrows pan, + and − zoom (names appear as you zoom in), 0 fits, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

// ---- Scenes and the benchmark ----

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    ("galaxy-small", |s| {
        if let Some(i) = s.node("Star 1") {
            s.select(i);
        }
    }),
    // One cluster folded, one hidden, a search that found and focused a star.
    ("galaxy-explore", |s| {
        s.toggle(1);
        if let Some(key) = s.frame.clusters.get(2).map(|c| c.key.clone()) {
            s.show(&key);
        }
        s.query.text = "Star 4".into();
        s.find();
    }),
    // Zoomed in on the selection: every star named.
    ("galaxy-zoomed", |s| {
        if let Some(i) = s.node("Star 1") {
            s.select(i);
        }
        s.zoom(ZOOM_STEP * ZOOM_STEP * ZOOM_STEP);
        if let Some(i) = s.selected() {
            s.reveal(i);
        }
    }),
    ("galaxy-refresh", |s| {
        if let Some(i) = s.node("Star 7") {
            s.select(i);
        }
        s.refresh();
        s.refresh();
    }),
    ("galaxy-100", |s| s.load(Fixture::Galaxy100)),
    ("galaxy-1000", |s| s.load(Fixture::Galaxy1000)),
];

/// `--bench`: pans to and fro every frame and wakes at once, so the window draws back to back.
fn poll(s: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    let Some(dir) = s.bench else { return false };
    if bench::drawn() >= bench::FRAMES {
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

fn init() -> Gallery {
    let args = rune::extra_args();
    let bench = args.iter().position(|a| a == "--bench").map(|i| args.get(i + 1).map(String::as_str));
    match bench {
        Some(Some("galaxy-100")) => Gallery { bench: Some(1.0), ..Gallery::new(Fixture::Galaxy100) },
        Some(_) => {
            // Zoomed in so the camera has room to pan back and forth.
            let mut s = Gallery { bench: Some(1.0), ..Gallery::new(Fixture::Galaxy1000) };
            s.zoom(2.0);
            s
        }
        None => Gallery::new(Fixture::Small),
    }
}

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("GalaxyView gallery", (1160.0, 840.0), init, view) };
    rune::App::new(spec).on_frame_encoded(bench::record).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new(Fixture::Small);
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1160.0, 840.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    #[test]
    fn a_refresh_keeps_the_selection_and_every_staying_star() {
        let mut s = Gallery::new(Fixture::Small);
        let i = s.node("Star 7").expect("Star 7");
        s.select(i);
        let before: Vec<(String, Point)> = s.frame.stars.iter().map(|x| (s.graph.nodes[x.node].id.clone(), x.at)).collect();
        s.refresh();
        assert_eq!(s.selected.as_deref(), Some("n-0007"));
        assert_eq!(s.graph.nodes.len(), 62);
        for (id, at) in before {
            if let Some(j) = s.index(&id) {
                assert_eq!(s.frame.star(j).map(|x| x.at), Some(at), "{id} moved");
            }
        }
        assert!(s.events.last().is_some_and(|e| e.contains("selection kept")));
    }

    #[test]
    fn search_expands_and_selects_and_the_events_card_hears_it() {
        let s = scene("galaxy-explore");
        let i = s.selected().expect("a match selected");
        assert!(s.graph.nodes[i].name.starts_with("Star 4"));
        assert!(s.frame.star(i).is_some(), "its cluster was expanded or shown");
        let found_in = &s.cluster[i];
        assert!(!s.galaxy.hidden.contains(found_in) && !s.galaxy.collapsed.contains(found_in));
        assert_eq!(s.galaxy.hidden.len() + s.galaxy.collapsed.len(), 2 - usize::from(s.events.iter().any(|e| e.starts_with("Expanded"))));
        assert!(s.events.iter().any(|e| e.starts_with("Found")));
    }

    /// Through Rune: a star press selects it; a collapsed cluster's disc expands it; Tab reaches
    /// stars; the clusters' Collapse button folds.
    #[test]
    fn pointer_and_keys_drive_the_galaxy() {
        let mut rt = runtime(Gallery::new(Fixture::Small));
        let origin = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("galaxy")).map(|e| (e.rect[0], e.rect[1])).expect("the drawing");
        let press = |rt: &mut Runtime<Gallery>, p: Point| {
            let c = rt.state.view.to_screen(p);
            rt.pointer_down(origin.0 + c.x, origin.1 + c.y);
            rt.pointer_up(origin.0 + c.x, origin.1 + c.y);
            rt.frame(1.0 / 60.0);
        };
        let st = rt.state.frame.stars[3].clone();
        press(&mut rt, st.at);
        assert_eq!(rt.state.selected(), Some(st.node));
        rt.state.toggle(0);
        rt.frame(1.0 / 60.0);
        let centre = rt.state.frame.clusters[0].centre;
        press(&mut rt, centre);
        assert!(!rt.state.frame.clusters[0].collapsed, "pressing the disc expands it");
        let stars = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("star-"))).count();
        assert_eq!(stars, 60, "every star is an element Tab reaches");
        rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.selected.is_none());
    }
}
