//! DigitalRust #62 on Rune: ImpactView. It explores a host's [`Graph`] from a focus: inbound,
//! outbound or both, to a depth, by edge type, with an optional comparison of two snapshots.
//! Picking a node highlights every shortest path to it from the focus. Traversal, comparison and
//! layout are [`dionysus_visualization::impact`]'s; the drawing is the client's one graph renderer
//! ([`crate::graph_view`]).
//!
//! Read-only. The host owns the graph and says what is affected: a node it gave no
//! [`Assessments`] for shows "impact unknown".
//!
//! A host holds an [`ImpactView`] and gives it through [`HasImpactView`]. When a person moves the
//! focus, [`HasImpactView::focus_on`] asks the host, which answers with [`ImpactView::load`] (or
//! refuses, and the view stays as it is).

use std::collections::BTreeSet;

use crate::graph_view::{self, GraphView, Hooks, Rows, ring};
use crate::render::Skin;
use dionysus_visualization::impact::{self, Assessments, Comparison, Direction, Projection, Query, Route, Traversal};
use dionysus_visualization::{EdgeLabel, Graph, Item, Point, Viewport, hit, labels, pt};
use rune::{Drag, El, Icon, Key, KeyEvent, LiveRegion, Phase, Tx, WheelEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

const STEP: f32 = 40.0;
/// One zoom step, by key or by a host's button.
pub const ZOOM_STEP: f32 = 1.25;
/// The most hops the depth control follows.
pub const MAX_DEPTH: usize = 6;

/// The picked item's stable id in the host's graph; kept while it is still shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Node(String),
    Edge(String),
}

/// How the view draws what it found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawing {
    /// Boxes in one column per hop, noted with how each was reached.
    #[default]
    Columns,
    /// A compact tree of one-line nodes ([`Projection::as_tree`]), with the link names or not.
    Tree { names: bool },
}

/// The impact view's state: the host's graph and assessments, what is followed, and the drawing.
#[derive(Clone, Debug)]
pub struct ImpactView {
    baseline: Graph,
    comparison: Option<Comparison>,
    compare: bool,
    host: Assessments,
    query: Query,
    /// Edge types not followed.
    hidden: BTreeSet<String>,
    /// The first focus: where the view returns when its focus is not in the snapshot shown.
    home: String,
    /// Earlier focuses, for Back.
    back: Vec<String>,
    traversal: Traversal,
    shown: Projection,
    drawing: Drawing,
    /// How a tree draws each shown edge; empty for columns.
    routes: Vec<Route>,
    labels: Vec<EdgeLabel>,
    view: Viewport,
    picked: Option<Picked>,
    /// What the renderer highlights: the picked item and, for a node, its paths from the focus.
    highlight: Vec<Item>,
    grab: Point,
    /// Who assesses the impact, as the view names it.
    pub assessor: &'static str,
}

/// A host state that holds an impact view.
pub trait HasImpactView: 'static {
    fn impact(&self) -> &ImpactView;
    fn impact_mut(&mut self) -> &mut ImpactView;
    /// A person asked for `id` as the focus: load it with [`ImpactView::load`] and answer `true`,
    /// or answer `false` to leave the view as it is.
    fn focus_on(&mut self, id: &str) -> bool;
    /// A person chose which way to follow the links: a host that gives a different graph for each
    /// direction loads it here.
    fn follow(&mut self, d: Direction) {
        self.impact_mut().direction(d);
    }
    /// The icon of node `id`, for a tree and the list of nodes.
    fn icon(&self, _id: &str, _k: &Skin) -> Option<&'static Icon> {
        None
    }
    /// A person picked an item or cleared the pick.
    fn picked(&mut self) {}
}

impl ImpactView {
    /// `graph` explored from `focus`, two hops inbound, on a canvas `size` points large; `None`
    /// when the graph has no such node.
    pub fn new(graph: Graph, focus: &str, host: Assessments, size: (f32, f32)) -> Option<ImpactView> {
        let query = Query { focus: focus.into(), direction: Direction::Inbound, depth: 2, types: BTreeSet::new(), limit: usize::MAX };
        let traversal = impact::traverse(&graph, &query)?;
        let shown = impact::project(&graph, &traversal, &host, None).with_label_room(&traversal);
        let labels = labels(&shown.graph, &shown.layout);
        let view = Viewport::fit(size, &shown.layout.bounds);
        Some(ImpactView {
            baseline: graph,
            comparison: None,
            compare: false,
            host,
            query,
            hidden: BTreeSet::new(),
            home: focus.into(),
            back: Vec::new(),
            traversal,
            shown,
            drawing: Drawing::default(),
            routes: Vec::new(),
            labels,
            view,
            picked: None,
            highlight: Vec::new(),
            grab: pt(0.0, 0.0),
            assessor: "the host",
        })
    }

    /// Adds a proposed snapshot, so the view can show it against the baseline.
    pub fn with_proposed(mut self, proposed: &Graph) -> ImpactView {
        self.comparison = Some(impact::compare(&self.baseline, proposed));
        self
    }

    /// The host's answer to a focus: its graph around `focus` and its assessments. What is
    /// followed (direction, depth, types, limit) stays. `false`, changing nothing, when the
    /// snapshot shown has no such node. A comparison is kept as it is, so a host that uses
    /// [`ImpactView::with_proposed`] loads the same baseline each time.
    pub fn load(&mut self, graph: Graph, focus: &str, host: Assessments) -> bool {
        let source = if self.compare { self.comparison.as_ref().map_or(&graph, |c| &c.graph) } else { &graph };
        if source.node_index(focus).is_none() {
            return false;
        }
        self.baseline = graph;
        self.query.focus = focus.into();
        self.host = host;
        self.refresh();
        true
    }

    /// The graph explored: the baseline, or both snapshots in one.
    pub fn source(&self) -> &Graph {
        match &self.comparison {
            Some(c) if self.compare => &c.graph,
            _ => &self.baseline,
        }
    }

    /// The graph without a comparison, as the host gave it.
    pub fn baseline(&self) -> &Graph {
        &self.baseline
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn traversal(&self) -> &Traversal {
        &self.traversal
    }

    pub fn shown(&self) -> &Projection {
        &self.shown
    }

    pub fn viewport(&self) -> &Viewport {
        &self.view
    }

    pub fn picked(&self) -> Option<&Picked> {
        self.picked.as_ref()
    }

    /// The picked item and the edges of its paths, in the drawing ([`ImpactView::shown`]).
    pub fn highlight(&self) -> &[Item] {
        &self.highlight
    }

    /// Earlier focuses, the latest last.
    pub fn back(&self) -> &[String] {
        &self.back
    }

    pub fn comparing(&self) -> bool {
        self.compare
    }

    /// The name of node `id` in the graph explored, else the id.
    fn name(&self, id: &str) -> String {
        let g = self.source();
        g.node_index(id).map_or_else(|| id.to_owned(), |i| g.nodes[i].name.clone())
    }

    pub fn focus_name(&self) -> String {
        self.name(&self.query.focus)
    }

    /// Everything after a change of focus, direction, depth, filter, limit or snapshot: the
    /// traversal, the drawing and a fitted camera. The pick follows its id; it is dropped when
    /// no longer shown.
    fn refresh(&mut self) {
        let all = impact::types(self.source());
        // A type the new graph lacks is not a filter on it, and hiding all would follow all.
        let followed: BTreeSet<String> = all.difference(&self.hidden).cloned().collect();
        if followed.is_empty() && !all.is_empty() {
            self.hidden.clear();
        }
        self.query.types = if followed.len() == all.len() { BTreeSet::new() } else { followed };
        let g = self.source();
        // The callers keep the focus in the graph; without it the drawing stays.
        let Some(t) = impact::traverse(g, &self.query) else { return };
        let changes = self.comparison.as_ref().filter(|_| self.compare);
        let shown = impact::project(g, &t, &self.host, changes);
        let (shown, routes) = match self.drawing {
            Drawing::Columns => (shown.with_label_room(&t), Vec::new()),
            Drawing::Tree { names } => shown.as_tree(&t, &self.host, changes, names),
        };
        self.labels = match self.drawing {
            Drawing::Tree { names: false } => Vec::new(),
            _ => labels(&shown.graph, &shown.layout),
        };
        self.labels.retain(|l| routes.get(l.edge).is_none_or(|r| r.hangs.is_some()));
        self.routes = routes;
        self.view = Viewport::fit(self.view.size, &shown.layout.bounds);
        (self.traversal, self.shown) = (t, shown);
        self.rehighlight();
    }

    fn rehighlight(&mut self) {
        let (g, t, p) = (self.source(), &self.traversal, &self.shown);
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
    pub fn pick(&mut self, item: Item) {
        let g = &self.shown.graph;
        self.picked = match item {
            Item::Node(i) => g.nodes.get(i).map(|n| Picked::Node(n.id.clone())),
            Item::Edge(k) => g.edges.get(k).map(|e| Picked::Edge(e.id.clone())),
        };
        self.rehighlight();
    }

    /// Picks node `id`, if it is shown, and brings it into view.
    pub fn pick_node(&mut self, id: &str) {
        if let Some(i) = self.shown.graph.node_index(id) {
            self.pick(Item::Node(i));
            self.reveal(Item::Node(i));
        }
    }

    pub fn clear(&mut self) {
        self.picked = None;
        self.highlight.clear();
    }

    pub fn direction(&mut self, d: Direction) {
        self.query.direction = d;
        self.refresh();
    }

    /// Whether edges of type `ty` are followed.
    pub fn follows(&self, ty: &str) -> bool {
        !self.hidden.contains(ty)
    }

    pub fn drawing(&self) -> Drawing {
        self.drawing
    }

    pub fn draw_as(&mut self, d: Drawing) {
        if self.drawing != d {
            self.drawing = d;
            self.refresh();
        }
    }

    /// Follows `by` more hops (fewer when negative), within 1 and [`MAX_DEPTH`].
    pub fn depth(&mut self, by: isize) {
        self.query.depth = self.query.depth.saturating_add_signed(by).clamp(1, MAX_DEPTH);
        self.refresh();
    }

    /// Shows at most `limit` nodes each way; `usize::MAX` for all.
    pub fn limit(&mut self, limit: usize) {
        self.query.limit = limit;
        self.refresh();
    }

    pub fn toggle_type(&mut self, ty: &str) {
        if !self.hidden.remove(ty) {
            self.hidden.insert(ty.to_owned());
        }
        self.refresh();
    }

    /// The canvas takes `size` points; the drawing is fitted again when that changed.
    pub fn resize(&mut self, size: (f32, f32)) {
        if (size.0 - self.view.size.0).abs() >= 1.0 || (size.1 - self.view.size.1).abs() >= 1.0 {
            self.view = Viewport::fit(size, &self.shown.layout.bounds);
        }
    }

    pub fn fit(&mut self) {
        self.view = Viewport::fit(self.view.size, &self.shown.layout.bounds);
    }

    pub fn zoom(&mut self, factor: f32) {
        let (w, h) = self.view.size;
        self.view.zoom_at(factor, pt(w / 2.0, h / 2.0), &self.shown.layout.bounds);
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.shown.layout.bounds);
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
}

/// The picked node becomes the focus, if the host agrees; the old focus goes on the Back list.
pub fn focus_picked<S: HasImpactView>(s: &mut S) {
    let v = s.impact();
    let Some(Picked::Node(id)) = v.picked.clone() else { return };
    let old = v.query.focus.clone();
    if id != old && s.focus_on(&id) {
        s.impact_mut().back.push(old);
    }
}

/// Back to the focus before this one, if the host agrees.
pub fn go_back<S: HasImpactView>(s: &mut S) {
    let Some(id) = s.impact().back.last().cloned() else { return };
    if s.focus_on(&id) {
        s.impact_mut().back.pop();
    }
}

/// Shows the baseline alone, or both snapshots. A focus the snapshot lacks gives way to the first.
pub fn toggle_compare<S: HasImpactView>(s: &mut S) {
    let v = s.impact_mut();
    v.compare ^= v.comparison.is_some();
    if v.source().node_index(&v.query.focus).is_some() {
        v.refresh();
        return;
    }
    let home = v.home.clone();
    if !s.focus_on(&home) {
        s.impact_mut().compare ^= true;
    }
}

/// Makes node `id` the focus, as a double press on it does.
fn focus_node<S: HasImpactView>(s: &mut S, id: &str) {
    pick_node(s, id);
    focus_picked(s);
}

fn pick_node<S: HasImpactView>(s: &mut S, id: &str) {
    s.impact_mut().pick_node(id);
    s.picked();
}

fn key<S: HasImpactView>(s: &mut S, ev: &KeyEvent, _: &mut Tx) -> bool {
    let v = s.impact_mut();
    match &ev.key {
        Key::Left => v.pan(STEP, 0.0),
        Key::Right => v.pan(-STEP, 0.0),
        Key::Up => v.pan(0.0, STEP),
        Key::Down => v.pan(0.0, -STEP),
        Key::Escape if v.picked.is_some() => {
            v.clear();
            s.picked();
        }
        Key::Backspace if !v.back.is_empty() => go_back(s),
        Key::Text(t) if t == "f" => focus_picked(s),
        Key::Text(t) if t == "]" => v.depth(1),
        Key::Text(t) if t == "[" => v.depth(-1),
        Key::Text(t) if t == "+" || t == "=" => v.zoom(ZOOM_STEP),
        Key::Text(t) if t == "-" => v.zoom(1.0 / ZOOM_STEP),
        Key::Text(t) if t == "0" => v.fit(),
        _ => return false,
    }
    true
}

fn wheel<S: HasImpactView>(s: &mut S, e: WheelEvent, _: &mut Tx) -> bool {
    let v = s.impact_mut();
    if e.precise || e.touch {
        v.pan(e.dx, e.dy);
    } else {
        v.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &v.shown.layout.bounds);
    }
    true
}

fn drag<S: HasImpactView>(s: &mut S, g: &mut Drag, _: &mut Tx) {
    let v = s.impact_mut();
    match g.phase {
        Phase::Down => v.grab = v.view.pan,
        Phase::Move => {
            v.view.pan = pt(v.grab.x + g.dx, v.grab.y + g.dy);
            v.view.clamp(&v.shown.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            match hit(&v.shown.layout, v.view.to_world(pt(g.x, g.y)), 6.0 / v.view.zoom) {
                Some(item) => v.pick(item),
                None => v.clear(),
            }
            s.picked();
        }
        Phase::Up => {}
    }
}

/// A toggle shows its state in words (a check mark), not only in its fill.
fn button(label: impl Into<String>, on: bool) -> Button {
    let label = label.into();
    Button::new(if on { format!("✓ {label}") } else { label }).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Outline })
}

/// What is followed: direction, depth and edge types; then the host's `extra` buttons, the
/// comparison (when there is one), the focus and Back.
pub fn controls<S: HasImpactView>(v: &ImpactView, k: &Skin, extra: Vec<El>) -> El {
    let dirs = [Direction::Inbound, Direction::Outbound, Direction::Both].map(|d| {
        let on = v.query.direction == d;
        let word = d.word();
        button(word, on).on_press(move |s: &mut S| s.follow(d)).build(k).press_on_return().label(format!("Follow {word}{}", if on { ", chosen" } else { "" }))
    });
    let depth = row()
        .gap(k.s(6.0))
        .center_y()
        .child(button("Fewer hops", false).disabled(v.query.depth <= 1).on_press(|s: &mut S| s.impact_mut().depth(-1)).build(k).press_on_return())
        .child(text(format!("Depth {}", v.query.depth)).color(k.c.text_strong).live_region(LiveRegion::Polite))
        .child(button("More hops", false).disabled(v.query.depth >= MAX_DEPTH).on_press(|s: &mut S| s.impact_mut().depth(1)).build(k).press_on_return());
    let all = impact::types(v.source());
    let followed = all.difference(&v.hidden).count();
    let types = all.iter().map(|ty| {
        let on = !v.hidden.contains(ty);
        // The last followed type cannot be hidden: an empty filter would follow everything.
        let last = on && followed == 1;
        let owned = ty.clone();
        button(ty.clone(), on)
            .disabled(last)
            .on_press(move |s: &mut S| s.impact_mut().toggle_type(&owned))
            .build(k)
            .press_on_return()
            .label(format!("Follow {ty} edges, {}", if on { "on" } else { "off" }))
    });
    let compare = v.comparison.as_ref().map(|_| {
        button("Compare with proposed", v.compare).on_press(toggle_compare::<S>).build(k).press_on_return().label(format!("Compare with proposed, {}", if v.compare { "on" } else { "off" }))
    });
    let back = v.back.last().map_or_else(|| "Back".to_owned(), |id| format!("Back to {}", v.name(id)));
    col()
        .gap(k.s(8.0))
        .child(row().gap(k.s(8.0)).flex_wrap().center_y().children(dirs).child(depth))
        .child(row().gap(k.s(6.0)).flex_wrap().center_y().child(text("Edge types").font(k.ty.small).color(k.c.text_weak)).children(types))
        .child(
            row()
                .gap(k.s(8.0))
                .flex_wrap()
                .children(extra)
                .children(compare)
                .child(button("Focus on picked", false).disabled(!matches!(&v.picked, Some(Picked::Node(id)) if *id != v.query.focus)).on_press(focus_picked::<S>).build(k).press_on_return())
                .child(button(back, false).disabled(v.back.is_empty()).on_press(go_back::<S>).build(k).press_on_return()),
        )
}

/// The drawing, at the view's size.
pub fn canvas<S: HasImpactView>(s: &S, k: &Skin) -> El {
    let v = s.impact();
    // A link outside the tree shows for a picked node only: its own, and those on its paths.
    let picked = v.highlight.first();
    let routes: Vec<Vec<Point>> = v
        .routes
        .iter()
        .zip(&v.shown.graph.edges)
        .enumerate()
        .map(|(i, (r, e))| {
            let on = r.hangs.is_some() || v.highlight.contains(&Item::Edge(i)) || [e.from, e.to].iter().any(|&n| picked == Some(&Item::Node(n)));
            if on { r.points.clone() } else { Vec::new() }
        })
        .collect();
    let icon = |id: &str| s.icon(id, k);
    let rows = matches!(v.drawing, Drawing::Tree { .. }).then_some(Rows { routes: &routes, icon: &icon });
    let gv = GraphView { graph: &v.shown.graph, layout: &v.shown.layout, labels: &v.labels, view: v.view, selected: &v.highlight, rows };
    let hooks = Hooks {
        press: |s: &mut S, item, _: &mut Tx| {
            s.impact_mut().pick(item);
            s.picked();
        },
        focus: |s: &mut S, item| s.impact_mut().reveal(item),
        drag_node: None,
        open: Some(|s: &mut S, i, _, _: &mut Tx| {
            if let Some(id) = s.impact().shown.graph.nodes.get(i).map(|n| n.id.clone()) {
                focus_node(s, &id);
            }
        }),
    };
    let snapshot = if v.compare { "baseline and proposed" } else { "baseline" };
    let label = format!("Impact of {}, {}, depth {}, {snapshot}: {} nodes shown", v.focus_name(), v.query.direction.word(), v.query.depth, v.shown.graph.nodes.len());
    ring(k, graph_view::drawing(&gv, k, label, hooks).on_key(key::<S>).on_wheel(wheel::<S>).on_drag(drag::<S>))
}

fn field(name: &str, value: String, k: &Skin) -> El {
    col().gap(1.0).child(text(name.to_owned()).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap())
}

/// The picked item's properties and paths, or how to pick one; `w` points wide.
pub fn inspector(v: &ImpactView, k: &Skin, w: f32) -> El {
    let g = &v.shown.graph;
    let picked = v.highlight.first().copied();
    let mut body = col().gap(k.s(8.0));
    match picked {
        None => body = body.child(text(format!("Pick a node to see its paths from the focus and what {} says about it.", v.assessor)).color(k.c.text_weak).wrap()),
        Some(item) => {
            for p in g.properties(item) {
                body = body.child(field(p.name, p.value.clone(), k));
            }
            if let Item::Node(_) = item {
                let n = v.highlight.len() - 1;
                body = body.child(field("Highlighted", format!("{n} edge{} on the shortest paths from the focus", if n == 1 { "" } else { "s" }), k));
            }
        }
    }
    Card::new().title("Inspector", None).child(body).build(k).key("inspector").w(w)
}

/// Every shown node in reading order (focus, then by side and hops), as buttons that pick it, or
/// focus on it when pressed twice. Of a tree, each says the links it hangs from: `→` to the node, `←` from it.
pub fn entries<S: HasImpactView>(s: &S, k: &Skin) -> El {
    let v = s.impact();
    let (p, t) = (&v.shown, &v.traversal);
    let mut order: Vec<usize> = (0..p.graph.nodes.len()).collect();
    order.sort_by_key(|&i| (t.side(p.nodes[i]).map(|(side, h)| (side, h.depth)), p.nodes[i]));
    let mut links = vec![Vec::new(); p.graph.nodes.len()];
    for (r, e) in v.routes.iter().zip(&p.graph.edges) {
        if let Some(i) = r.hangs {
            links[i].push(format!("{} {}", if e.to == i { "→" } else { "←" }, e.name));
        }
    }
    let items = order.into_iter().map(|i| {
        let n = &p.graph.nodes[i];
        links[i].extend(Some(n.note.clone()).filter(|w| !w.is_empty()));
        let note = links[i].join(" · ");
        let on = v.highlight.first() == Some(&Item::Node(i));
        let (id, twice) = (n.id.clone(), n.id.clone());
        // Two lines, name over note, so a long note wraps inside the card.
        let words = |e: El| {
            let note = (!note.is_empty()).then(|| text(note.clone()).font(k.ty.small).color(k.c.text_weak).wrap());
            e.child(text(n.name.clone()).color(k.c.text_strong)).children(note)
        };
        let entry = match s.icon(&id, k) {
            Some(i) => row().center_y().gap(k.s(8.0)).child(rune::icon(i, k.s(16.0)).a11y_hidden()).child(words(col().grow(1.0).min_w(0.0))),
            None => words(col()),
        };
        let entry = entry
            .key(format!("shown-{id}"))
            .w_full()
            .px(k.s(8.0))
            .py(k.s(4.0))
            .radius(k.radius.md)
            .fill(if on { k.c.layer_02 } else { k.c.page })
            .border(if on { 2.0 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .role("button")
            .label(format!("{}, {note}{}", n.name, if on { ", picked" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(move |s: &mut S, _: &mut Tx| pick_node(s, &id))
            .on_double_press_tx(move |s: &mut S, _: &mut Tx| focus_node(s, &twice))
            .press_on_return();
        ring(k, entry)
    });
    col().role("list").label("Shown nodes").gap(k.s(2.0)).children(items)
}

/// [`entries`] in a card, with how many there are; `w` points wide.
pub fn affected<S: HasImpactView>(s: &S, k: &Skin, w: f32) -> El {
    let v = s.impact();
    let (g, p, t) = (v.source(), &v.shown, &v.traversal);
    let mut summary = format!("{} of {} nodes shown", p.graph.nodes.len(), g.nodes.len());
    if t.truncated {
        summary.push_str("; the node limit cut some off");
    }
    let body = col()
        .gap(k.s(4.0))
        .child(text(summary).font(k.ty.small).color(k.c.text_weak).wrap().live_region(LiveRegion::Polite))
        .child(entries(s, k))
        .child(text(format!("Impact is {}'s word: reaching a node does not mean the change affects it.", v.assessor)).font(k.ty.small).color(k.c.text_weak).wrap());
    Card::new().title(format!("From {}, {}", v.focus_name(), v.query.direction.word()), None).child(body).build(k).key("affected").w(w)
}
