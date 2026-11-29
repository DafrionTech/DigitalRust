//! DUK §8 on Rune: the Filmology model diagram, a handwritten view drawn with Rune's own shapes.
//! Graph, layout, hit-testing, selection and camera come from `dionysus-visualization`; the
//! colours from the look's tokens. Selection, zoom and pan are this view's own state. Commands
//! go to the view's one controller ([`DIAGRAM`]) as gestures and route by action key; the view
//! changes nothing in the model (read-only).

use crate::app::{DIAGRAM, kind_of_type};
use crate::render::{PRIMARY, Skin, Ui, heading};
use digitalrust_client_core::controller::Gesture;
use digitalrust_conformance::filmology::MODEL;
use dionysus_visualization::{EdgeKind, EdgeLabel, Graph, Item, Layout, Part, Point, Rect, Selection, Viewport, labels, layout, marker, pt};
use rune::{Drag, El, Key, KeyEvent, LineCap, LiveRegion, Phase, Shape, TextStyle, Tx, WheelEvent, canvas, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

/// The drawing's size in points.
// shortcut: a fixed viewport, so layout, fit and limits need no measured size; measure the
// element (Rune's layout callbacks) when the diagram must fill a resizable pane.
pub const SIZE: (f32, f32) = (600.0, 480.0);
const STEP: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;

pub struct Diagram {
    pub graph: Graph,
    pub layout: Layout,
    pub labels: Vec<EdgeLabel>,
    pub view: Viewport,
    pub selection: Selection,
    /// The list alternative instead of the drawing.
    pub as_list: bool,
    /// The pan when a drag began.
    grab: Point,
}

impl Default for Diagram {
    fn default() -> Self {
        Self::new()
    }
}

impl Diagram {
    pub fn new() -> Diagram {
        let graph = Graph::from_model(&MODEL);
        let layout = layout(&graph);
        let view = Viewport::fit(SIZE, &layout.bounds);
        let labels = labels(&graph, &layout);
        Diagram { graph, layout, labels, view, selection: Selection::default(), as_list: false, grab: pt(0.0, 0.0) }
    }

    pub fn node(&self, name: &str) -> Option<usize> {
        self.graph.nodes.iter().position(|n| n.name == name)
    }

    /// An edge by its name and the type at its lower end ("extends" has several).
    pub fn edge(&self, name: &str, to: &str) -> Option<usize> {
        self.graph.edges.iter().position(|e| e.name == name && self.graph.nodes[e.to].name == to)
    }

    /// Where `item` is drawn, in world points: a node's box, an edge's name label.
    fn world_rect(&self, item: Item) -> Rect {
        match item {
            Item::Node(i) => self.layout.nodes[i],
            Item::Edge(i) => self.labels.iter().find(|l| l.edge == i && l.part == Part::Name).map_or(self.layout.bounds, |l| l.rect),
        }
    }

    pub fn reveal(&mut self, item: Item) {
        let r = self.world_rect(item);
        self.view.reveal(&r, &self.layout.bounds);
    }

    pub fn select(&mut self, item: Option<Item>) {
        self.selection.0 = item;
        if let Some(i) = item {
            self.reveal(i);
        }
    }

    pub fn zoom(&mut self, factor: f32) {
        self.view.zoom_at(factor, pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &self.layout.bounds);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.layout.bounds);
    }

    pub fn fit(&mut self) {
        self.view = Viewport::fit(SIZE, &self.layout.bounds);
    }

    /// Keys on the drawing or any of its elements: arrows pan, + and - zoom, 0 fits, Escape
    /// clears the selection. Tab, Return and Space stay Rune's (focus and press).
    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        match &ev.key {
            Key::Left => self.pan(STEP, 0.0),
            Key::Right => self.pan(-STEP, 0.0),
            Key::Up => self.pan(0.0, STEP),
            Key::Down => self.pan(0.0, -STEP),
            Key::Escape if self.selection.0.is_some() => self.selection.0 = None,
            Key::Text(t) if t == "+" || t == "=" => self.zoom(ZOOM_STEP),
            Key::Text(t) if t == "-" => self.zoom(1.0 / ZOOM_STEP),
            Key::Text(t) if t == "0" => self.fit(),
            _ => return false,
        }
        true
    }
}

fn wheel(s: &mut Ui, e: WheelEvent, _: &mut Tx) -> bool {
    let d = &mut s.diagram;
    if e.precise || e.touch {
        d.pan(e.dx, e.dy);
    } else {
        d.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &d.layout.bounds);
    }
    true
}

/// Dragging the background pans; a press that does not move selects what it hits, or clears.
fn drag(s: &mut Ui, g: &mut Drag, _: &mut Tx) {
    let d = &mut s.diagram;
    match g.phase {
        Phase::Down => d.grab = d.view.pan,
        Phase::Move => {
            d.view.pan = pt(d.grab.x + g.dx, d.grab.y + g.dy);
            d.view.clamp(&d.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            let (l, v) = (&d.layout, d.view);
            d.selection.press(l, &v, pt(g.x, g.y));
        }
        Phase::Up => {}
    }
}

/// The diagram page: tools, the drawing (or its list alternative) and the inspector.
pub fn page(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let tool = |label: &'static str, f: fn(&mut Ui)| Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return();
    let tools = row()
        .w_full()
        .gap(k.s(8.0))
        .center_y()
        .flex_wrap()
        .child(heading("Filmology model", k).grow(1.0))
        .child(tool("Zoom in", |s| s.diagram.zoom(ZOOM_STEP)))
        .child(tool("Zoom out", |s| s.diagram.zoom(1.0 / ZOOM_STEP)))
        .child(tool("Fit", |s| s.diagram.fit()))
        .child(tool(if d.as_list { "Show as diagram" } else { "Show as list" }, |s| s.diagram.as_list ^= true));
    let main = if d.as_list { list(s, k) } else { drawing(s, k) };
    col()
        .key("diagram-page")
        .w_full()
        .gap(k.s(12.0))
        .child(tools)
        .child(row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(main).child(inspector(s, k)))
        .child(
            text("Tab moves between nodes and edges; Return or Space selects. Arrow keys pan, + and − zoom, 0 fits, Escape clears. Drag to pan; the wheel zooms.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}


/// Lines and heads in one shape, under the nodes. Composition: a filled diamond at the parent;
/// aggregation: a hollow diamond; inheritance: a hollow triangle at the supertype; association:
/// a plain thin line. The kind is also written on every edge's label.
fn edges_shape(d: &Diagram, k: &Skin) -> Shape {
    let v = d.view;
    let (line, chosen, hollow) = (k.c.text_weak, k.c.bg_accent, k.c.layer_01);
    let mut shape = Shape::new();
    for (i, (e, [a, b])) in d.graph.edges.iter().zip(&d.layout.edges).enumerate() {
        let sel = d.selection.0 == Some(Item::Edge(i));
        let (a, b) = (v.to_screen(*a), v.to_screen(*b));
        let colour = if sel { chosen } else { line };
        let width = if sel { 3.5 } else if e.kind == EdgeKind::Association { 1.0 } else { 1.5 };
        shape = shape.line([a.x, a.y], [b.x, b.y], width, LineCap::Butt, colour);
        let head: Vec<[f32; 2]> = marker(e.kind, a, b, 7.0 * v.zoom.max(0.6)).iter().map(|p| [p.x, p.y]).collect();
        if head.is_empty() {
            continue;
        }
        let fill = if e.kind == EdgeKind::Composition { colour } else { hollow };
        let mut outline = head.clone();
        outline.push(head[0]);
        shape = shape.fill(head, fill).stroke(outline, width.max(1.5), colour);
    }
    shape
}

fn ring(k: &Skin, e: El) -> El {
    let g = k.look.theme.geometry();
    e.focus_ring(g.focus_width, g.focus_offset, k.c.border_focus)
}

fn drawing(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let v = d.view;
    let z = v.zoom;
    let sel = d.selection.0;
    let mut nodes: Vec<usize> = (0..d.graph.nodes.len()).collect();
    // Reading order: top to bottom, left to right.
    nodes.sort_by(|&a, &b| {
        let (ra, rb) = (d.layout.nodes[a], d.layout.nodes[b]);
        ra.y.total_cmp(&rb.y).then(ra.x.total_cmp(&rb.x))
    });
    let node_els = nodes.into_iter().map(|i| {
        let n = &d.graph.nodes[i];
        let r = v.rect(&d.layout.nodes[i]);
        let on = sel == Some(Item::Node(i));
        let note = if on { format!("{} · selected", n.note) } else { n.note.to_owned() };
        let e = col()
            .key(format!("node-{}", n.name))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .gap(2.0 * z)
            .radius(6.0 * z)
            .fill(k.c.layer_02)
            // Selected: a three-point accent border and the word, not the colour alone.
            .border(if on { 3.0 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .child(text(n.name).font(TextStyle::new(13.0 * z, 600.0)).color(k.c.text_strong))
            .child(text(note).font(TextStyle::new(10.5 * z, if on { 600.0 } else { 400.0 })).color(k.c.text_weak))
            .role("button")
            .label(format!("{}, {}{}", n.name, n.note, if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press(move |s: &mut Ui| s.diagram.select(Some(Item::Node(i))))
            .press_on_return()
            .on_focus_change(move |s: &mut Ui, focused, _: &mut Tx| {
                if focused {
                    s.diagram.reveal(Item::Node(i));
                }
            });
        ring(k, e)
    });
    let mut ends = Vec::new();
    let mut pills = Vec::new();
    for l in &d.labels {
        let (i, r) = (l.edge, v.rect(&l.rect));
        let e = &d.graph.edges[i];
        let on = sel == Some(Item::Edge(i));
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
            .fill(k.c.bg_base)
            .border(if on { 2.5 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .child(text(l.text.clone()).font(TextStyle::new(10.0 * z, weight)).color(k.c.text_strong))
            .role("button")
                .label(format!("{}{}", e.title(&d.graph), if on { ", selected" } else { "" }))
                .focusable(true)
                .focus_selected(on)
                .on_press(move |s: &mut Ui| s.diagram.select(Some(Item::Edge(i))))
                .press_on_return()
                .on_focus_change(move |s: &mut Ui, focused, _: &mut Tx| {
                    if focused {
                        s.diagram.reveal(Item::Edge(i));
                    }
                });
        pills.push(ring(k, pill));
    }
    let shape = edges_shape(d, k);
    let zoom = row().absolute(8.0, SIZE.1 - 26.0).px(6.0).py(2.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(format!("Zoom {:.0} %", z * 100.0)).font(k.ty.small).color(k.c.text_weak)).live_region(LiveRegion::Polite);
    let group = col()
        .key("diagram")
        .size(SIZE.0, SIZE.1)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .role("group")
        .label(format!("Filmology model diagram: {} entity types, {} edges", d.graph.nodes.len(), d.graph.edges.len()))
        .focusable(true)
        .on_key(|s: &mut Ui, ev: &KeyEvent, _: &mut Tx| s.diagram.key(ev))
        .on_wheel(wheel)
        .on_drag(drag)
        .child(canvas(shape).absolute(0.0, 0.0).size(SIZE.0, SIZE.1).a11y_hidden())
        .children(ends)
        .children(node_els)
        .children(pills)
        .child(zoom);
    ring(k, group)
}

/// The list alternative: every node and edge as a named, pressable row, same selection.
fn list(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let sel = d.selection.0;
    let entry = |item: Item, words: String| {
        let on = sel == Some(item);
        Button::new(if on { format!("{words} (selected)") } else { words })
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Ui| s.diagram.select(Some(item)))
            .build(k)
            .press_on_return()
    };
    let types = d.graph.nodes.iter().enumerate().map(|(i, n)| {
        let parent = d.graph.edges.iter().find(|e| e.kind == EdgeKind::Inheritance && e.to == i).map(|e| format!(", extends {}", d.graph.nodes[e.from].name)).unwrap_or_default();
        entry(Item::Node(i), format!("{}: {}{parent}", n.name, n.note))
    });
    let edges = d.graph.edges.iter().enumerate().map(|(i, e)| entry(Item::Edge(i), e.title(&d.graph)));
    col()
        .key("diagram-list")
        .w(SIZE.0)
        .gap(k.s(6.0))
        .child(text("Entity types").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Entity types").gap(k.s(2.0)).children(types))
        .child(text("Inheritance and relationships").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Inheritance and relationships").gap(k.s(2.0)).children(edges))
}

/// The selection's properties, and the model-driven commands it offers.
fn inspector(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let mut body = col().gap(k.s(8.0));
    let title = match d.selection.0 {
        None => {
            body = body.child(text("Select a node or an edge to see its properties.").color(k.c.text_weak).wrap());
            "Nothing selected".to_owned()
        }
        Some(item) => {
            for p in d.graph.properties(item) {
                body = body.child(col().gap(1.0).child(text(p.name).font(k.ty.small).color(k.c.text_weak)).child(text(p.value.clone()).color(k.c.text_strong).wrap()));
            }
            match item {
                Item::Node(i) => {
                    let n = &d.graph.nodes[i];
                    body = match kind_of_type(n.name) {
                        // Model-driven: the type's own List Report, through the diagram's controller.
                        Some(kind) => body.child(
                            Button::new(format!("Open the {} list", kind.plural.to_lowercase()))
                                .variant(PRIMARY)
                                .on_press(move |s: &mut Ui| s.app.gesture(DIAGRAM, Gesture::Choose { action: kind.list, entity: None }))
                                .build(k)
                                .press_on_return(),
                        ),
                        None if n.note == "abstract" => body.child(text("Abstract: it has no list of its own; its concrete subtypes do.").color(k.c.text_weak).wrap()),
                        None => body.child(text("No list: the server offers no public operation for this type.").color(k.c.text_weak).wrap()),
                    };
                    format!("Entity type {}", n.name)
                }
                Item::Edge(i) => {
                    let e = &d.graph.edges[i];
                    for end in [e.from, e.to] {
                        body = body.child(
                            Button::new(format!("Select {}", d.graph.nodes[end].name))
                                .variant(ButtonVariant::Outline)
                                .on_press(move |s: &mut Ui| s.diagram.select(Some(Item::Node(end))))
                                .build(k)
                                .press_on_return(),
                        );
                    }
                    e.title(&d.graph)
                }
            }
        }
    };
    Card::new()
        .title("Inspector", None)
        .child(text(title).font(k.ty.body_medium).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite))
        .child(body)
        .build(k)
        .key("inspector")
        .w(300.0)
}
