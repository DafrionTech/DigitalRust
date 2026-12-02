//! Every diagram and widget of the Dionysus Rune client in one window, client only: no server,
//! no application behind it. The fixtures are the galleries' own (dionysus-visualization) and
//! the editable diagrams answer through in-memory hosts, as the galleries do.
//! `cargo run --example showcase`; headless: `-- --scene NAME --snap out.png` with NAME one of
//! the page keys in [`SCENES`].
//! The galleries (`--bin dionysus-*-gallery`) stay the place for each view's full interaction
//! (keyboard pan and zoom, drags, search, benchmarks); this page only shows and selects.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::class_editor::{self, ClassEditor, HasClassEditor};
use dionysus_ui_rune::galaxy_view::{self, GalaxyView};
use dionysus_ui_rune::graph_view::{self, GraphView, ring};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::architecture::{self as fx, Figure, Notation, delta, figure, order_flow};
use dionysus_visualization::canvas::{CanvasHost, no_rule, typed_web_shop, web_shop_metamodel};
use dionysus_visualization::class::{ClassEdit, ClassModel, ClassStyle, MemoryHost, Palette, checkout, order_management, order_palette, order_rule, shop_entities, shop_schema};
use dionysus_visualization::edit::{GraphHost, HostAnswer, ItemId, Moves, Proposal, ProposalId, Proposals, Snapshot, refresh};
use dionysus_visualization::select::{Mods, MultiSelection};
use dionysus_visualization::galaxy::{Frame, Galaxy};
use dionysus_visualization::impact::{self, Direction, Projection, Query};
use dionysus_visualization::{EdgeKind, EdgeLabel, Graph, Item, Layout, Point, Rect, Viewport, fixtures, labels, layout, models, pt};
use rune::{AppSpec, Cx, Drag, El, Phase, TextEdit, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, Card, Checkbox, Progress, SegmentedControl, Select, SelectAppearance, Slider, Spinner, Switch, TextArea, TextInput};

/// The diagrams' size until the first layout says how much room the page has.
const SIZE: (f32, f32) = (760.0, 540.0);
/// Never smaller than this, however small the window: the page scrolls instead.
const MIN: (f32, f32) = (320.0, 240.0);
const CHOICES: [&str; 3] = ["Draft", "Published", "Archived"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Widgets,
    Notation(Notation),
    Canvas,
    Class(ClassKind),
    Graph,
    Galaxy,
    Impact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClassKind {
    Order,
    Uml,
    Er,
}

/// The notation's fixture, laid out (same table as the architecture gallery's).
fn fixture(n: Notation) -> Figure {
    let made = match n {
        Notation::Architecture => figure(n, &fx::web_shop()),
        Notation::CurrentState => figure(n, &fx::statistics_office()),
        Notation::HighLevel => figure(n, &fx::analytics_stack()),
        Notation::Deployment => figure(n, &fx::production()),
        Notation::Nested => figure(n, &fx::blast_radius()),
        Notation::Layers => figure(n, &fx::app_stack()),
        Notation::Delta => {
            let (b, a) = order_flow();
            delta(&b, &a)
        }
        Notation::Medallion => figure(n, &fx::survey_tiers()),
        Notation::Integration => figure(n, &models::data_platform()),
        Notation::Sbgn => figure(n, &models::carotenoid_cleavage()),
        Notation::Schema => models::schema("Shop schema", &shop_schema()),
        Notation::Dependency => Ok(models::dependency("Service packages", &models::packages())),
        Notation::Trace => models::trace(&models::account_access()),
        Notation::Matrix => models::matrix(&models::platform_access()),
    };
    made.expect("the fixtures are well formed")
}

fn allow(_: &ClassModel, _: &ClassEdit) -> Result<(), String> {
    Ok(())
}

struct Showcase {
    look: Look,
    page: Page,
    arch: ArchitectureView,
    /// The editable canvas's host; `None` while a read-only notation is shown.
    canvas: Option<CanvasHost>,
    class_host: MemoryHost,
    editor: ClassEditor,
    graph: GraphPage,
    galaxy: (Graph, Vec<String>, Galaxy, Frame, Viewport, Option<usize>),
    impact: (Graph, Projection, Vec<EdgeLabel>, Viewport, Vec<Item>),
    // The widgets page's values.
    name: TextEdit,
    secret: TextEdit,
    date: TextEdit,
    notes: TextEdit,
    status: Option<&'static str>,
    status_open: bool,
    check: bool,
    switch: bool,
    level: f32,
    segment: usize,
    /// The diagrams' size: the page's free area below its toolbar, from the last layout.
    size: (f32, f32),
    /// The page's rect, its padding, and the toolbar's rect when the page has one.
    page_rect: [f32; 4],
    pad: f32,
    bar: Option<[f32; 4]>,
    /// The pan when a background drag began (graph, galaxy and impact pages).
    grab: Point,
}

impl HasArchitectureView for Showcase {
    fn arch(&self) -> &ArchitectureView {
        &self.arch
    }
    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.arch
    }
    /// The in-memory host answers each proposal at once.
    fn proposed(&mut self) {
        let (Some(host), Some(ed)) = (&mut self.canvas, &self.arch.editing) else { return };
        let waiting: Vec<_> = ed.proposals.waiting().map(|(id, e)| (id, e.proposal.clone(), e.at)).collect();
        for (id, p, at) in waiting {
            let Proposal::Canvas { edit, .. } = p else { continue };
            let answer = host.answer(&edit, at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            self.arch.answer(id, answer);
            if accepted {
                self.arch.adopt(host.revision, host.landscape.clone());
            }
        }
    }
}

impl HasClassEditor for Showcase {
    fn editor(&self) -> &ClassEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut ClassEditor {
        &mut self.editor
    }
}

impl Showcase {
    fn new() -> Showcase {

        let (stars, cluster) = fixtures::clustered(60, 5, 7);
        let mut galaxy = Galaxy::default();
        galaxy.update(&stars, &cluster);
        let frame = galaxy.frame(&stars, None, 1.0);
        let sv = Viewport::fit(SIZE, &frame.bounds);

        let baseline = impact::dependencies();
        let query = Query { focus: "db".into(), direction: Direction::Inbound, depth: 2, types: BTreeSet::new(), limit: usize::MAX };
        let t = impact::traverse(&baseline, &query).expect("the fixture has Orders DB");
        let shown = impact::project(&baseline, &t, &impact::orders_db_assessment(), None);
        let il = labels(&shown.graph, &shown.layout);
        let iv = Viewport::fit(SIZE, &shown.layout.bounds);

        let (class_host, editor) = class(ClassKind::Order, SIZE);
        Showcase {
            look: Look::default(),
            page: Page::Widgets,
            arch: ArchitectureView::new(fixture(Notation::Architecture), SIZE),
            canvas: None,
            class_host,
            editor,
            graph: GraphPage::new(fixtures::small()),
            galaxy: (stars, cluster, galaxy, frame, sv, None),
            impact: (baseline, shown, il, iv, Vec::new()),
            name: TextEdit::default(),
            secret: TextEdit::default(),
            date: TextEdit::default(),
            notes: TextEdit::default(),
            status: None,
            status_open: false,
            check: true,
            switch: false,
            level: 40.0,
            segment: 0,
            size: SIZE,
            page_rect: [0.0, 0.0, SIZE.0, SIZE.1],
            pad: 0.0,
            bar: None,
            grab: pt(0.0, 0.0),
        }
    }

    fn show(&mut self, page: Page) {
        self.page = page;
        // The new page's toolbar (if any) reports its rect on its first layout.
        self.bar = None;
        self.resize();
        match page {
            Page::Notation(n) => (self.arch, self.canvas) = (ArchitectureView::new(fixture(n), self.size), None),
            Page::Canvas => {
                let host = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
                self.arch = ArchitectureView::editable(host.landscape.clone(), Notation::Architecture, host.revision, host.metamodel.clone(), self.size).expect("the web shop is well formed");
                self.canvas = Some(host);
            }
            Page::Class(c) => (self.class_host, self.editor) = class(c, self.size),
            _ => {}
        }
    }

    /// Fits every diagram to the page's free area: its width inside the padding, and its height
    /// from below the toolbar (or the top padding) to the bottom padding.
    fn resize(&mut self) {
        let [_, y, w, h] = self.page_rect;
        // 8 points for the focus ring and the canvas frame, so the page does not scroll.
        let top = self.bar.map_or(y + self.pad, |b| b[1] + b[3] + self.pad * 0.6);
        // The editable canvas and the graph have an inspector column (220 points and a gap) beside them.
        let side = if matches!(self.page, Page::Canvas | Page::Graph) { 220.0 + self.pad * 0.8 } else { 0.0 };
        let size = ((w - 2.0 * self.pad - side - 8.0).max(MIN.0), (y + h - self.pad - top - 8.0).max(MIN.1));
        if size == self.size {
            return;
        }
        self.size = size;
        self.arch.size = size;
        self.arch.fit();
        self.editor.size = size;
        self.editor.fit();
        self.graph.view = Viewport::fit(size, &self.graph.layout.bounds);
        self.impact.3 = Viewport::fit(size, &self.impact.1.layout.bounds);
        let (stars, _, galaxy, frame, view, _) = &mut self.galaxy;
        *view = Viewport::fit(size, &galaxy.frame(stars, None, 1.0).bounds);
        *frame = galaxy.frame(stars, None, view.zoom);
        view.clamp(&frame.bounds);
    }

    /// The class host answers every waiting proposal, oldest first.
    fn answer_classes(&mut self) -> bool {
        let ids: Vec<ProposalId> = self.editor.proposals.waiting().map(|(id, _)| id).collect();
        for &id in &ids {
            let Some(e) = self.editor.proposals.get(id).filter(|e| e.answer.is_none()) else { continue };
            let Proposal::Class { edit, .. } = e.proposal.clone() else { continue };
            let answer = self.class_host.answer(&edit, e.at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            self.editor.answer(id, answer);
            if accepted {
                self.editor.adopt(self.class_host.revision, self.class_host.model.clone());
            }
        }
        !ids.is_empty()
    }

    /// Picks an impact node: it and every shortest path to it from the focus.
    fn pick_impact(&mut self, item: Item) {
        let (g, p, ..) = &self.impact;
        let t = impact::traverse(g, &Query { focus: "db".into(), direction: Direction::Inbound, depth: 2, types: BTreeSet::new(), limit: usize::MAX }).expect("the fixture has Orders DB");
        let highlight = match item {
            Item::Node(at) => match g.node_index(&p.graph.nodes[at].id) {
                Some(i) => std::iter::once(item).chain(t.paths_to(g, i).into_iter().filter_map(|k| p.edge(k)).map(Item::Edge)).collect(),
                None => vec![item],
            },
            Item::Edge(_) => vec![item],
        };
        self.impact.4 = highlight;
    }

    fn toggle_cluster(&mut self, ci: usize) {
        let (stars, _, galaxy, frame, view, _) = &mut self.galaxy;
        let Some(key) = frame.clusters.get(ci).map(|c| c.key.clone()) else { return };
        if !galaxy.collapsed.remove(&key) {
            galaxy.collapsed.insert(key);
        }
        *frame = galaxy.frame(stars, None, view.zoom);
        view.clamp(&frame.bounds);
    }
}

/// The editable graph: the shared reference host ([`GraphHost`]) owns the graph and answers each
/// proposal at once; this page keeps the selection, the presentation moves (a dragged node, kept
/// in this view only) and the inspector's name field. Every item is named by its stable id.
struct GraphPage {
    host: GraphHost,
    shown: Snapshot,
    /// The layout before presentation moves.
    base: Layout,
    layout: Layout,
    labels: Vec<EdgeLabel>,
    view: Viewport,
    selection: MultiSelection,
    moves: Moves,
    proposals: Proposals,
    name: TextEdit,
    /// The dragged node's corner when its drag began.
    grab: Point,
}

impl GraphPage {
    fn new(graph: Graph) -> GraphPage {
        let host = GraphHost::new(graph);
        let shown = host.current.clone();
        let base = layout(&shown.graph);
        let labels = labels(&shown.graph, &base);
        let view = Viewport::fit(SIZE, &base.bounds);
        GraphPage { host, shown, layout: base.clone(), base, labels, view, selection: MultiSelection::default(), moves: Moves::default(), proposals: Proposals::default(), name: TextEdit::default(), grab: pt(0.0, 0.0) }
    }

    fn relayout(&mut self) {
        self.layout = self.base.clone();
        self.moves.apply(&self.shown.graph, &mut self.layout);
        self.labels = labels(&self.shown.graph, &self.layout);
    }

    /// The host's new snapshot: the selection follows its ids, moves stay, the camera stays.
    fn adopt(&mut self, next: Snapshot) {
        self.selection.items = refresh(&self.shown.graph, &next, &self.selection.items, &mut self.proposals);
        self.shown = next;
        self.base = layout(&self.shown.graph);
        self.relayout();
        self.view.clamp(&self.layout.bounds);
        self.load_name();
    }

    /// Proposes `p`; the host answers at once and each accepted answer is adopted.
    fn propose(&mut self, p: Proposal) {
        self.proposals.propose(p, &self.shown);
        let ids: Vec<ProposalId> = self.proposals.waiting().map(|(id, _)| id).collect();
        for id in ids {
            let Some(e) = self.proposals.get(id).filter(|e| e.answer.is_none()) else { continue };
            let answer = self.host.answer(&e.proposal.clone(), e.at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            if self.proposals.answer(id, answer).is_ok() && accepted {
                self.adopt(self.host.current.clone());
            }
        }
    }

    fn select(&mut self, item: Item, mods: Mods) {
        self.selection.press(Some(item), mods);
        self.load_name();
    }

    /// The name field shows the primary item's name.
    fn load_name(&mut self) {
        let g = &self.shown.graph;
        let name = match self.selection.primary() {
            Some(Item::Node(i)) => g.nodes.get(i).map(|n| n.name.clone()),
            Some(Item::Edge(i)) => g.edges.get(i).map(|e| e.name.clone()),
            None => None,
        };
        self.name = TextEdit::new(name.unwrap_or_default());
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

    fn rename(&mut self) {
        let to = self.name.text.trim().to_owned();
        if let Some(item) = self.primary_id().filter(|_| !to.is_empty()) {
            self.propose(Proposal::Rename { item, to });
        }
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

    /// Dragging node `i` moves it in this view only (presentation), logged when it ends; a
    /// cancelled drag puts it back.
    fn drag_node(&mut self, i: usize, d: &Drag) {
        let (Some(id), Some(r)) = (self.shown.graph.nodes.get(i).map(|n| n.id.clone()), self.layout.nodes.get(i).copied()) else { return };
        let to = pt(self.grab.x + d.dx / self.view.zoom, self.grab.y + d.dy / self.view.zoom);
        match d.phase {
            Phase::Down => self.grab = pt(r.x, r.y),
            Phase::Move => {
                self.moves.0.insert(id, to);
                self.relayout();
            }
            Phase::Up if d.cancelled() => {
                self.moves.0.remove(&id);
                self.relayout();
            }
            Phase::Up if d.dx.abs() >= 4.0 || d.dy.abs() >= 4.0 => {
                if let Some(ev) = self.moves.move_node(&self.shown.graph, &id, to) {
                    self.proposals.log.push(ev);
                }
                self.relayout();
            }
            Phase::Up => {}
        }
    }
}

/// The graph's inspector: the selection's stable id, its name to rename, Connect for two
/// selected nodes, Delete, and the last thing that happened.
fn graph_inspector(gp: &GraphPage, k: &Skin) -> El {
    let g = &gp.shown.graph;
    let (id, what) = match gp.selection.primary() {
        Some(Item::Node(i)) => (g.nodes[i].id.clone(), format!("Node {}", g.nodes[i].name)),
        Some(Item::Edge(i)) => (g.edges[i].id.clone(), format!("Edge {} {}", g.edges[i].name, g.edges[i].kind.word())),
        None => (String::new(), "Select a node or an edge. Ctrl or Shift adds to the selection; select two nodes to connect them. Drag a node to move it in this view.".to_owned()),
    };
    let some = gp.selection.primary().is_some();
    let act = |label: &'static str, on: bool, key: &'static str, f: fn(&mut GraphPage)| Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(move |s: &mut Showcase| f(&mut s.graph)).build(k).press_on_return().key(key);
    let mut panel = col().key("graph-inspector").w(220.0).gap(k.s(8.0)).role("group").label("Inspector").child(text("Inspector").font(k.ty.body_medium).color(k.c.text_strong).role("heading"));
    if some {
        panel = panel.child(text(format!("ID {id}")).font(k.ty.small_medium).color(k.c.text_strong).key("graph-id"));
    }
    panel = panel.child(text(what).font(k.ty.small).color(k.c.text_weak).wrap());
    if some {
        panel = panel
            .child(text("Name").font(k.ty.small).color(k.c.text_weak))
            .child(TextInput::new(&gp.name).label("Name").placeholder("required").width(None).on_edit(|s: &mut Showcase| &mut s.graph.name).on_submit(|s: &mut Showcase, _: &mut Tx| s.graph.rename()).build(k).key("graph-name"))
            .child(row().gap(k.s(8.0)).flex_wrap().child(act("Rename", true, "graph-rename", GraphPage::rename)).child(act("Delete", true, "graph-delete", GraphPage::delete)));
    }
    panel = panel.child(act("Connect", gp.pair().is_some(), "graph-connect", GraphPage::connect));
    if let Some(e) = gp.proposals.log.last() {
        panel = panel.child(text(e.describe()).font(k.ty.small).color(k.c.text_weak).wrap().live_region(rune::LiveRegion::Polite));
    }
    panel
}

/// A class host's own rule.
type Rule = fn(&ClassModel, &ClassEdit) -> Result<(), String>;

fn class(kind: ClassKind, size: (f32, f32)) -> (MemoryHost, ClassEditor) {
    let (model, rule): (_, Rule) = match kind {
        ClassKind::Order => (order_management(), order_rule),
        ClassKind::Uml => (checkout(), allow),
        ClassKind::Er => (shop_entities(), allow),
    };
    let host = MemoryHost::new(model, rule);
    // The host's palette (value types and relation kinds) makes each editable.
    let palette = Some(match kind {
        ClassKind::Order => order_palette(),
        ClassKind::Uml => Palette { types: ["String", "Integer", "Boolean", "Date", "Money", "Decimal"].map(String::from).to_vec(), kinds: vec![EdgeKind::Association, EdgeKind::Aggregation, EdgeKind::Composition, EdgeKind::Inheritance, EdgeKind::Realization, EdgeKind::Dependency] },
        ClassKind::Er => Palette { types: ["UUID", "String", "Integer", "Date", "Decimal"].map(String::from).to_vec(), kinds: vec![EdgeKind::Association, EdgeKind::Composition] },
    });
    let style = if kind == ClassKind::Er { ClassStyle::Er } else { ClassStyle::Uml };
    let editor = ClassEditor::new(host.model.clone(), host.revision, palette, size, None).with_style(style);
    (host, editor)
}

/// Every page, in sidebar order: (key, label).
fn pages() -> Vec<(Page, String)> {
    let mut v = vec![(Page::Widgets, "Widgets".to_owned())];
    v.extend(Notation::ALL.iter().map(|&n| (Page::Notation(n), capitalised(n.word()))));
    v.push((Page::Canvas, "Editable canvas".into()));
    v.push((Page::Class(ClassKind::Order), "Class editor".into()));
    v.push((Page::Class(ClassKind::Uml), "UML class".into()));
    v.push((Page::Class(ClassKind::Er), "ER data model".into()));
    v.push((Page::Graph, "Graph".into()));
    v.push((Page::Galaxy, "Galaxy".into()));
    v.push((Page::Impact, "Impact".into()));
    v
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn view(s: &Showcase, cx: &mut Cx<Showcase>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let mut layer = Vec::new();
    let nav = pages().into_iter().map(|(p, label)| {
        let on = p == s.page;
        Button::new(label.clone())
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Showcase| s.show(p))
            .build(k)
            .press_on_return()
            .label(format!("{label}{}", if on { ", shown" } else { "" }))
    });
    let sidebar = col()
        .key("nav")
        .w(k.s(200.0))
        .h_full()
        .padding(k.s(12.0))
        .gap(k.s(2.0))
        .fill(k.chrome)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(heading("Showcase", k))
        .child(Button::new(format!("Theme: {}", s.look.name())).variant(ButtonVariant::Outline).on_press(|s: &mut Showcase| s.look = s.look.next()).build(k).press_on_return())
        .children(nav);
    let page = match s.page {
        Page::Widgets => widgets(s, k, &mut layer),
        Page::Notation(_) | Page::Canvas => {
            let f = &s.arch.figure;
            let label = format!("{} diagram: {}, {} elements, {} connections", capitalised(f.notation.word()), f.title, f.blocks.len(), f.wires.len());
            col().gap(k.s(12.0)).child(bar(s, architecture_view::toolbar::<Showcase>(&s.arch, k))).child(architecture_view::main::<Showcase>(&s.arch, k, label))
        }
        Page::Class(_) => {
            let ed = &s.editor;
            let label = format!("Class diagram: {} classes, {} relations", ed.graph.nodes.len(), ed.graph.edges.len());
            col()
                .gap(k.s(12.0))
                .child(bar(s, class_editor::toolbar::<Showcase>(ed, k, "Class diagram")))
                .child(class_editor::main::<Showcase>(ed, k, label))
                .child(class_editor::edit_panel::<Showcase>(ed, k))
        }
        Page::Graph => {
            let gp = &s.graph;
            let g = &gp.shown.graph;
            let gv = GraphView { graph: g, layout: &gp.layout, labels: &gp.labels, view: gp.view, selected: &gp.selection.items };
            let hooks = graph_view::Hooks {
                press: |s: &mut Showcase, item, tx: &mut Tx| {
                    let m = tx.mods();
                    s.graph.select(item, Mods { shift: m.shift, ctrl: m.ctrl || m.cmd });
                },
                focus: |_, _| {},
                drag_node: Some(|s: &mut Showcase, i, d: &mut Drag, _: &mut Tx| s.graph.drag_node(i, d)),
                open: None,
            };
            let canvas = ring(
                k,
                graph_view::drawing(&gv, k, format!("Graph, editable: {} nodes, {} edges, revision {}", g.nodes.len(), g.edges.len(), gp.shown.revision.0), hooks).on_drag(|s: &mut Showcase, d: &mut Drag, _: &mut Tx| {
                    let gp = &mut s.graph;
                    if pan(&mut gp.view, &mut s.grab, d, &gp.layout.bounds) {
                        gp.selection.press(None, Mods::default());
                        gp.load_name();
                    }
                }),
            );
            row().gap(k.s(16.0)).align_y(rune::Align::Start).child(graph_inspector(gp, k)).child(canvas)
        }
        Page::Galaxy => {
            let (g, _, _, frame, v, sel) = &s.galaxy;
            let gv = GalaxyView { graph: g, frame, view: *v, selected: *sel, found: &[] };
            let hooks = galaxy_view::Hooks { star: |s: &mut Showcase, i, _| s.galaxy.5 = Some(i), cluster: |s: &mut Showcase, c, _| s.toggle_cluster(c), focus: |_, _| {} };
            ring(
                k,
                galaxy_view::drawing(&gv, k, format!("Galaxy: {} stars in {} clusters", frame.stars.len(), frame.clusters.len()), hooks).on_drag(|s: &mut Showcase, d: &mut Drag, _: &mut Tx| {
                    let (_, _, _, frame, view, sel) = &mut s.galaxy;
                    if pan(view, &mut s.grab, d, &frame.bounds) {
                        *sel = None;
                    }
                }),
            )
        }
        Page::Impact => {
            let (_, p, il, v, sel) = &s.impact;
            let gv = GraphView { graph: &p.graph, layout: &p.layout, labels: il, view: *v, selected: sel };
            let hooks = graph_view::Hooks { press: |s: &mut Showcase, item, _: &mut Tx| s.pick_impact(item), focus: |_, _| {}, drag_node: None, open: None };
            ring(
                k,
                graph_view::drawing(&gv, k, format!("Impact of Orders DB, inbound, depth 2: {} nodes", p.graph.nodes.len()), hooks).on_drag(|s: &mut Showcase, d: &mut Drag, _: &mut Tx| {
                    if pan(&mut s.impact.3, &mut s.grab, d, &s.impact.1.layout.bounds) {
                        s.impact.4.clear();
                    }
                }),
            )
        }
    };
    let pad = k.s(20.0);
    let main = col()
        .key("page")
        .on_layout(move |s: &mut Showcase, rect| {
            (s.page_rect, s.pad) = (rect, pad);
            s.resize();
        })
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .padding(pad).gap(k.s(12.0)).scroll(rune::ScrollSpec { stick_bottom: false }).child(page);
    let body = row().key("shell").w_full().h_full().fill(k.c.page).items_stretch().child(sidebar).child(main);
    rune_kit::root(body, layer)
}

/// Dragging the background pans `view` within `bounds`; true for a press that did not move
/// (a click on empty space, which clears the selection), as in the galleries.
fn pan(view: &mut Viewport, grab: &mut Point, d: &Drag, bounds: &Rect) -> bool {
    match d.phase {
        Phase::Down => *grab = view.pan,
        Phase::Move => {
            view.pan = pt(grab.x + d.dx, grab.y + d.dy);
            view.clamp(bounds);
        }
        Phase::Up => return !d.cancelled() && d.dx.abs() < 4.0 && d.dy.abs() < 4.0,
    }
    false
}

/// A page's toolbar, measured: the diagram takes the room below it. Keyed by page, so each
/// page's toolbar reports on its first layout.
fn bar(s: &Showcase, toolbar: El) -> El {
    col()
        .key(format!("bar-{:?}", s.page))
        .w_full()
        .on_layout(|s: &mut Showcase, rect| {
            s.bar = Some(rect);
            s.resize();
        })
        .child(toolbar)
}

/// The controls the client's forms, lists and status are built from, with the look's tokens.
fn widgets(s: &Showcase, k: &Skin, layer: &mut Vec<El>) -> El {
    let buttons = [ButtonVariant::Neutral, ButtonVariant::Submit, ButtonVariant::Outline, ButtonVariant::Ghost, ButtonVariant::Warning, ButtonVariant::Danger, ButtonVariant::Loading]
        .into_iter()
        .map(|v| Button::new(format!("{v:?}")).variant(v).on_press(|_: &mut Showcase| {}).build(k));
    let inputs = col()
        .gap(k.s(12.0))
        .child(TextInput::new(&s.name).label("Text").placeholder("empty").width(None).on_edit(|s: &mut Showcase| &mut s.name).build(k))
        .child(TextInput::new(&s.secret).label("Secret").placeholder("empty").secure().width(None).on_edit(|s: &mut Showcase| &mut s.secret).build(k))
        .child(TextInput::new(&s.date).label("Date").placeholder("YYYY-MM-DD").invalid(!s.date.text.is_empty() && dionysus_ui_rune::civil::Date::parse(&s.date.text).is_none()).width(None).on_edit(|s: &mut Showcase| &mut s.date).build(k))
        .child(TextArea::new(&s.notes).label("Multiline").placeholder("empty").auto_grow(3, 8).width(None).on_edit(|s: &mut Showcase| &mut s.notes).build(k))
        .child(
            Select::new("status", &CHOICES)
                .label("Choice")
                .placeholder("none chosen")
                .current(s.status)
                .appearance(SelectAppearance::Field)
                .fill()
                .open(s.status_open)
                .on_toggle(|s: &mut Showcase| s.status_open ^= true)
                .on_close(|s: &mut Showcase| s.status_open = false)
                .on_choose(|s: &mut Showcase, v: &str, _: &mut Tx| (s.status, s.status_open) = (CHOICES.iter().copied().find(|c| *c == v), false))
                .build(k, layer),
        );
    let toggles = col()
        .gap(k.s(12.0))
        .child(Checkbox::new(s.check).label("Checkbox").on_toggle(|s: &mut Showcase| s.check ^= true).build(k))
        .child(Switch::new(s.switch).label("Switch").on_toggle(|s: &mut Showcase| s.switch ^= true).build(k))
        .child(Slider::new("level", s.level).range(0.0..=100.0).step(1.0).label("Slider").on_change(|s: &mut Showcase, v, _| s.level = v).build(k))
        .child(SegmentedControl::new(&["List", "Detail", "Edit"], Some(s.segment)).label("Segmented").on_pick(|s: &mut Showcase, i, _| s.segment = i).build(k))
        .child(Progress::new(Some(s.level / 100.0)).label("Progress").show_value().build(k))
        .child(row().gap(k.s(8.0)).center_y().child(Spinner::new().build(k)).child(Badge::new("Neutral").build(k)).child(Badge::new("Accent").variant(BadgeVariant::Accent).build(k)).child(Badge::new("Subtle").variant(BadgeVariant::Subtle).build(k)));
    col()
        .gap(k.s(16.0))
        .child(Card::new().title("Buttons", None).child(row().gap(k.s(8.0)).flex_wrap().children(buttons)).build(k))
        .child(row().gap(k.s(16.0)).flex_wrap().align_y(rune::Align::Start).child(Card::new().title("Form fields", None).child(inputs).build(k).w(380.0)).child(Card::new().title("Toggles and status", None).child(toggles).build(k).w(380.0)))
        .child(text("The client's own forms, lists and pickers need an application's data; run `cargo run --bin dionysus-gallery` for those.").font(k.ty.small).color(k.c.text_weak).wrap())
}

/// The class host answers what the editor proposed since the last frame.
fn poll(s: &mut Showcase, _: f64, _: &mut Tx) -> bool {
    s.answer_classes()
}

type Scene = fn(&mut Showcase);

macro_rules! scenes {
    ($($name:literal => $page:expr;)*) => { &[$(($name, |s: &mut Showcase| s.show($page)),)*] };
}

const SCENES: &[(&str, Scene)] = scenes! {
    "widgets" => Page::Widgets;
    "architecture" => Page::Notation(Notation::Architecture);
    "current-state" => Page::Notation(Notation::CurrentState);
    "high-level" => Page::Notation(Notation::HighLevel);
    "deployment" => Page::Notation(Notation::Deployment);
    "nested" => Page::Notation(Notation::Nested);
    "layers" => Page::Notation(Notation::Layers);
    "delta" => Page::Notation(Notation::Delta);
    "medallion" => Page::Notation(Notation::Medallion);
    "integration" => Page::Notation(Notation::Integration);
    "sbgn" => Page::Notation(Notation::Sbgn);
    "schema" => Page::Notation(Notation::Schema);
    "dependency" => Page::Notation(Notation::Dependency);
    "trace" => Page::Notation(Notation::Trace);
    "matrix" => Page::Notation(Notation::Matrix);
    "canvas" => Page::Canvas;
    "class" => Page::Class(ClassKind::Order);
    "uml" => Page::Class(ClassKind::Uml);
    "er" => Page::Class(ClassKind::Er);
    "graph" => Page::Graph;
    "galaxy" => Page::Galaxy;
    "impact" => Page::Impact;
};

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("Dionysus showcase", (1180.0, 860.0), Showcase::new, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    /// Every page has a scene, so each can be snapped headless.
    #[test]
    fn every_page_has_a_scene() {
        assert_eq!(super::pages().len(), super::SCENES.len());
    }

    use super::*;
    use rune::{Env, Runtime};

    fn runtime(page: Page) -> Runtime<Showcase> {
        let mut s = Showcase::new();
        s.show(page);
        let mut rt = Runtime::new(s, view, (1180.0, 860.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt.frame(0.5);
        rt
    }

    fn text_of(rt: &Runtime<Showcase>, key: &str) -> String {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).and_then(|e| e.text.or(e.label)).unwrap_or_default()
    }

    /// The graph is edited by stable id through the shared host: rename, connect two selected
    /// nodes, delete an edge; a dragged node moves in this view only and is never sent.
    #[test]
    fn the_graph_page_edits_by_id() {
        let mut gp = GraphPage::new(fixtures::small());
        let node = |gp: &GraphPage, id: &str| gp.shown.graph.node_index(id).unwrap();
        gp.select(Item::Node(node(&gp, "n-04")), Mods::default());
        assert_eq!(gp.name.text, "Router", "the field shows the name");
        gp.name = TextEdit::new("Dispatcher");
        gp.rename();
        assert_eq!(gp.host.current.graph.nodes[node(&gp, "n-04")].name, "Dispatcher");
        assert_eq!(gp.primary_id(), Some(ItemId::Node("n-04".into())), "the selection follows the id");
        gp.select(Item::Node(node(&gp, "n-01")), Mods::default());
        gp.select(Item::Node(node(&gp, "n-06")), Mods { shift: true, ctrl: false });
        let edges = gp.host.current.graph.edges.len();
        gp.connect();
        let g = &gp.host.current.graph;
        assert_eq!(g.edges.len(), edges + 1);
        assert!(g.edges.iter().any(|e| g.nodes[e.from].id == "n-01" && g.nodes[e.to].id == "n-06"));
        let e = gp.shown.graph.edges.len() - 1;
        gp.select(Item::Edge(e), Mods::default());
        gp.delete();
        assert_eq!(gp.host.current.graph.edges.len(), edges, "{:?}", gp.proposals.log.last().map(|e| e.describe()));
        // A cycle is refused with the host's reason.
        let revision = gp.host.current.revision;
        gp.select(Item::Node(node(&gp, "n-08")), Mods::default());
        gp.select(Item::Node(node(&gp, "n-01")), Mods { shift: true, ctrl: false });
        gp.connect();
        assert_eq!(gp.host.current.revision, revision);
        assert!(gp.proposals.log.last().unwrap().describe().contains("a cycle is not allowed here"));
    }

    /// The inspectors name the selection's stable id: the graph's and the class editor's.
    #[test]
    fn inspectors_show_the_id() {
        let mut rt = runtime(Page::Graph);
        rt.update(|s, _| {
            let i = s.graph.shown.graph.node_index("n-04").unwrap();
            s.graph.select(Item::Node(i), Mods::default());
        });
        rt.frame(1.0);
        assert!(text_of(&rt, "graph-id").contains("n-04"), "{}", text_of(&rt, "graph-id"));
        let mut rt = runtime(Page::Class(ClassKind::Er));
        rt.update(|s, _| {
            let i = s.editor.node("Customer").unwrap();
            s.editor.select(Some(Item::Node(i)), Mods::default());
        });
        rt.frame(1.0);
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("class-id")), "the class inspector names the id");
    }

    /// UML and ER are editable: an edit is proposed, the host answers, the model changes.
    #[test]
    fn uml_and_er_pages_are_editable() {
        for (kind, class) in [(ClassKind::Uml, "Order"), (ClassKind::Er, "Customer")] {
            let mut s = Showcase::new();
            s.show(Page::Class(kind));
            assert!(s.editor.editable(), "{kind:?}");
            let i = s.editor.node(class).unwrap_or_else(|| panic!("{kind:?} has {class}"));
            s.editor.select(Some(Item::Node(i)), Mods::default());
            let id = s.editor.primary_class().unwrap().id.clone();
            let before = s.class_host.model.classes.iter().find(|c| c.id == id).unwrap().is_abstract;
            s.editor.toggle_abstract();
            assert!(s.answer_classes());
            assert_ne!(s.class_host.model.classes.iter().find(|c| c.id == id).unwrap().is_abstract, before, "{kind:?}");
        }
    }
}
