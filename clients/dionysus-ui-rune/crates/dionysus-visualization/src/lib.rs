//! DUK §2 and §8: renderer-independent diagram data and interaction algorithms. A [`Graph`] of
//! nodes and edges (built here from a DAF [`Model`]), a deterministic layered [`layout`], ports,
//! hit-testing, selection, a zoom and pan [`Viewport`] with limits, and the property view model
//! an inspector shows. Coordinates are points: world points in the layout, screen points in
//! the viewport. Nothing here names a renderer.
//!
//! This crate is the published part of the [Dionysus UI Kit] in [DigitalRust]. It holds no
//! drawing code: a renderer (the Rune client in the DigitalRust repository, or your own) paints
//! what these functions return. Every diagram of the catalogue is built from a typed snapshot
//! into an [`architecture::Figure`], a display list of blocks, wires, legend and notes, which
//! [`architecture::svg`] also writes as SVG.
//!
//! # Quick start
//!
//! A graph, its layout, a viewport that fits it, and a click:
//!
//! ```
//! use dionysus_visualization::{Item, Selection, Viewport, fixtures, layout};
//!
//! let graph = fixtures::small();
//! let placed = layout(&graph);
//! assert_eq!(placed.nodes.len(), graph.nodes.len());
//!
//! // Fit the diagram into an 800 × 600 window, then press on the first node's centre.
//! let view = Viewport::fit((800.0, 600.0), &placed.bounds);
//! let mut selection = Selection::default();
//! let centre = view.to_screen(placed.nodes[0].center());
//! assert_eq!(selection.press(&placed, &view, centre), Some(Item::Node(0)));
//! // The inspector's rows for what was pressed.
//! let _rows = graph.properties(Item::Node(0));
//! ```
//!
//! A catalogue diagram, from its built-in example data, as SVG:
//!
//! ```
//! use dionysus_visualization::architecture::{Notation, svg};
//! use dionysus_visualization::models::example;
//!
//! let figure = example(Notation::Flowchart).expect("every notation has an example");
//! let drawing = svg(&figure);
//! assert!(drawing.starts_with("<svg"));
//! // `figure.notes` says where a figure exceeds its notation's budget or left something out.
//! ```
//!
//! # Where to start
//!
//! - Model and class diagrams: [`Graph::from_model`], [`layout`], [`labels`], [`heads`], and
//!   [`class`] for the editable UML class model.
//! - The diagram catalogue: [`architecture::Notation::ALL`] lists every notation;
//!   [`models::example`] gives each one's example figure; the modules [`flow`], [`hierarchy`],
//!   [`planning`], [`charts`], [`strategy`], [`board`] and [`models`] build figures from your
//!   own snapshots.
//! - Interaction: [`hit`], [`Selection`], [`Viewport`], [`select`] for multi-selection and
//!   keyboard navigation, [`edit`] and [`editing`] for edits the host answers.
//! - Large graphs and analysis: [`galaxy`], [`impact`], [`matrix`], [`crate_map`].
//! - Moving from element to element along their relationships: [`compass`].
//! - Maps and situational awareness: [`map`], [`situation`].
//! - System dynamics results linked to their model: [`study`].
//!
//! # The public API
//!
//! Everything a host or a renderer needs falls in one of five areas. None of them names a
//! renderer, a window or a network.
//!
//! ## Diagram input
//!
//! The host hands over a snapshot of its own model, by stable id; the crate fetches nothing. The
//! types for each family of diagrams:
//!
//! | Diagrams | Snapshot | Built by |
//! |---|---|---|
//! | Any graph of nodes and edges | [`Graph`] of [`Node`] and [`Edge`], or [`Graph::from_model`] | [`layout`], [`impact::project`], [`galaxy::Galaxy`], [`compass::Compass`] |
//! | UML class and ER diagrams | [`class::ClassModel`] | [`class::ClassModel::graph_as`], then [`layout`] |
//! | Structure and architecture, data platform, SBGN, stock and flow | [`architecture::Landscape`] | [`architecture::figure`], [`architecture::delta`] |
//! | Database schema, dependency graph, traceability, security matrix | [`class::ClassModel`], [`Graph`], [`models::Trace`], [`models::Matrix`] | [`models`] |
//! | Flowchart, swimlane, process, data flow, state machine, sequence | [`flow::Flow`], [`flow::Sequence`] | [`flow::flow`], [`flow::sequence`] |
//! | Kanban, story map, service blueprint, event model | [`board::Board`] | [`board::board`] |
//! | Tree, org chart, pyramid, funnel, Venn, treemap, fishbone, loop | [`hierarchy::Tree`], [`hierarchy::Ranked`], [`hierarchy::Venn`], [`hierarchy::Treemap`], [`hierarchy::Fishbone`], [`hierarchy::Cycle`] | [`hierarchy`] |
//! | Timeline, Gantt, schedule network, steps, git graph, user journey | [`planning::Timeline`], [`planning::Gantt`], [`planning::Network`], [`planning::Steps`], [`planning::GitGraph`], [`planning::Journey`] | [`planning`] |
//! | Data charts | [`charts::Chart`], [`charts::Scatter`], [`charts::Heat`], [`charts::Sankey`], [`charts::Units`] | [`charts`] |
//! | Quadrant, Wardley map, exploded and plan axonometrics | [`strategy::Quadrant`], [`strategy::Wardley`], [`strategy::Exploded`], [`strategy::Plan`] | [`strategy`] |
//! | Two sets compared cell by cell | [`matrix::MatrixData`] | [`matrix::figure`] |
//! | A workspace's crates | [`crate_map::CrateMap`] | [`crate_map::figure`] |
//! | A system dynamics study: scenarios over time and the model behind them | [`study::Study`] | [`study::compare`], [`study::treatment`] |
//! | A team, events and markers on a map | [`situation::Situation`], [`map::BaseMap`] | [`map::Camera::fit`], [`situation::marks`] |
//! | A saved diagram of model elements | [`linked::Roles`] and [`linked::Model`], or [`flow_edit::FlowBinding`] | [`linked::build`], [`flow_edit::FlowEditor`] |
//!
//! The catalogue's builders check what they are given and return `Err` with a reason a person can
//! read; [`crate_map::CrateMap::from_json`] checks a crate map as it is read. A [`Graph`] is not
//! checked, by [`layout`] or [`models::dependency`]: its edges name nodes by index, which must be
//! in range.
//!
//! ## Layout
//!
//! Two results, both in world points with y growing downward, and both the same for the same
//! input:
//!
//! - [`Layout`]: a box per node and a line per edge of a [`Graph`], from [`layout`]. [`labels`]
//!   places the edge labels and [`class_rows`] the rows of a class box.
//! - [`architecture::Figure`]: a finished display list, from every catalogue builder. Its
//!   [`notes`](architecture::Figure::notes) say where it is over its notation's budget or left
//!   something out.
//!
//! Text is not measured: widths are estimated ([`architecture::text_w`]), so no font is needed to
//! lay out, and a wide font may overrun its box.
//!
//! ## Rendering adapters
//!
//! There is no trait to implement. An adapter walks a [`Figure`](architecture::Figure) and paints
//! it through a [`Viewport`], in this order:
//!
//! 1. the [`blocks`](architecture::Figure::blocks) whose role is
//!    [`under`](architecture::Role::under) the wires;
//! 2. the [`wires`](architecture::Figure::wires), each with its [`Head`](architecture::Head)
//!    ([`architecture::arrow`] gives an arrowhead's corners);
//! 3. the other blocks;
//! 4. the [`decorations`](architecture::Figure::decorations), if the figure has any;
//! 5. the wires' labels;
//! 6. the legend and the notes, wherever the view has room for them.
//!
//! A [`Block`](architecture::Block) carries its [`Outline`](architecture::Outline), its placed
//! text [`Run`](architecture::Run)s and what to say to assistive technology; the adapter chooses
//! colours from its role, depth, tone and accent. [`architecture::svg`] is such an adapter, and
//! [`class::svg`] one for a [`Graph`] with its [`Layout`], whose edges take their dashes from
//! [`EdgeKind::dash`] and their ends from [`heads`]. [`galaxy::Frame`] is the display list of
//! GalaxyView.
//!
//! ```
//! use dionysus_visualization::architecture::{Block, Figure, Notation};
//! use dionysus_visualization::{Rect, Viewport, models::example};
//!
//! /// Calls `fill` for each box and `text` for each line of text, back to front, in screen points.
//! fn paint(f: &Figure, view: &Viewport, mut fill: impl FnMut(Rect), mut text: impl FnMut(Rect, &str)) {
//!     let mut block = |b: &Block| {
//!         fill(view.rect(&b.rect));
//!         b.runs.iter().for_each(|t| text(view.rect(&t.rect), &t.text));
//!     };
//!     f.blocks.iter().filter(|b| b.role.under()).for_each(&mut block);
//!     // Here: a line through each wire's points, and its head.
//!     f.blocks.iter().filter(|b| !b.role.under()).for_each(&mut block);
//!     for label in f.wires.iter().filter_map(|w| w.label.as_ref()) {
//!         text(view.rect(&label.rect), &label.text);
//!     }
//! }
//!
//! let figure = example(Notation::Swimlane)?;
//! let view = Viewport::fit((800.0, 600.0), &figure.bounds);
//! let (mut boxes, mut words) = (0, Vec::new());
//! paint(&figure, &view, |_| boxes += 1, |_, t| words.push(t.to_owned()));
//! assert_eq!(boxes, figure.blocks.len());
//! assert!(words.iter().any(|w| w == "Place order"));
//! # Ok::<(), String>(())
//! ```
//!
//! ## Interaction
//!
//! State is plain data the view owns; nothing listens for events. The view passes in points and
//! keys and gets the new state back.
//!
//! - [`Viewport`]: fit, zoom, pan and reveal, for any world bounds.
//! - [`hit`], [`Selection`] and [`Graph::properties`]: what is under a point of a [`Layout`], and
//!   the inspector's rows for it.
//! - [`select`]: [`MultiSelection`](select::MultiSelection), rubber band, tab order and moving
//!   along relationships.
//! - A figure has no hit function: a [`Block`](architecture::Block)'s rectangle is its target, and
//!   its [`Source`](architecture::Source) says which model element or relationship it shows.
//! - [`galaxy::Frame::hit`], [`matrix::MatrixData::step`] and [`impact::Traversal::paths_to`] serve
//!   their own views.
//!
//! ## Editing
//!
//! The host owns the model. A presentation edit, such as moving a node ([`edit::Moves`]) or hiding
//! an element from one diagram, stays in the view. A change of meaning is a proposal made against
//! the revision the view shows. The host answers it: accepted, with the new revision; refused, with
//! a reason; or stale, because the model moved on ([`edit::HostAnswer`]).
//!
//! - [`edit::Proposal`] is the typed change, [`edit::Proposals`] the log of those made and their
//!   answers, and [`edit::refresh`] what to call when the host publishes a new
//!   [`Snapshot`](edit::Snapshot).
//! - [`class::ClassEdit`] and [`canvas::CanvasEdit`] are the changes to a class model and to an
//!   architecture canvas. Their `History` types give undo as another proposal.
//! - [`editing::DiagramEditor`] edits a saved diagram linked to model elements, through
//!   [`editing::LinkedEditor`] or [`flow_edit::FlowEditor`]. Its proposals are
//!   `digitalrust-view`'s `ModelProposalRequest`, which that crate's model source accepts or
//!   refuses.
//!
//! ```
//! use dionysus_visualization::edit::{GraphHost, HostAnswer, ItemId, Proposal, Proposals, Revision, refresh};
//! use dionysus_visualization::{Item, fixtures};
//!
//! // A reference host in memory; yours owns the real model.
//! let mut host = GraphHost::new(fixtures::small());
//! let seen = host.current.clone();
//! let router = ItemId::Node("n-04".into());
//!
//! // Propose, let the host answer, record the answer.
//! let mut proposals = Proposals::default();
//! let rename = Proposal::Rename { item: router.clone(), to: "Dispatcher".into() };
//! let id = proposals.propose(rename.clone(), &seen);
//! assert_eq!(seen.graph.nodes[3].name, "Router", "nothing changed yet");
//! let answer = host.answer(&rename, seen.revision);
//! assert_eq!(answer, HostAnswer::Accepted { revision: Revision(2) });
//! proposals.answer(id, answer)?;
//!
//! // Move to the new snapshot; the selection follows its ids.
//! let selected = refresh(&seen.graph, &host.current, &[Item::Node(3)], &mut proposals);
//! assert_eq!(selected, [Item::Node(3)]);
//! assert_eq!(host.current.graph.nodes[3].name, "Dispatcher");
//!
//! // A host's rule refuses; a proposal about something changed since is stale.
//! let blank = Proposal::Rename { item: router.clone(), to: " ".into() };
//! assert!(matches!(host.answer(&blank, Revision(2)), HostAnswer::Refused { .. }));
//! let late = Proposal::Delete { item: router };
//! assert_eq!(host.answer(&late, seen.revision), HostAnswer::Stale { current: Revision(2) });
//! # Ok::<(), dionysus_visualization::edit::EditError>(())
//! ```
//!
//! ## Support and example data
//!
//! These are public for galleries, tests and first steps, not parts of a diagram:
//!
//! - [`fixtures`] and [`linked_fixtures`]: example graphs and models, invented.
//! - In the family modules, the functions that take no argument and return a snapshot, such as
//!   [`flow::support_triage`]: invented too. [`models::example`] draws one for each notation.
//! - [`edit::GraphHost`], [`class::MemoryHost`] and [`canvas::CanvasHost`]: reference hosts in
//!   memory, which show how to answer proposals.
//!
//! [`decorate`] supports every figure: it adds icons that say an element's model type.
//!
//! # Stability
//!
//! The public API is a semver commitment (ADR-026): breaking changes come only with a
//! new minor version while the version is 0.x. That covers every public item, the support items
//! above included.
//!
//! - The enums are exhaustive and most structs can be written as literals, so a new variant (a new
//!   [`architecture::Notation`], for one) or a new public field is a breaking change too.
//! - `digitalrust-core` and `digitalrust-view` types appear in signatures here, such as
//!   [`Graph::from_model`] and [`editing::DiagramEditor`]. A breaking version of either is a
//!   breaking change of this crate.
//! - Every public item is documented; the `missing_docs` lint fails the build otherwise.
//!
//! [Dionysus UI Kit]: https://github.com/DafrionTech/DigitalRust/blob/main/docs/Dionysus_UI_Kit_Specification.md
//! [DigitalRust]: https://github.com/DafrionTech/DigitalRust

use digitalrust_core::entity::{End, Kind, Model};

pub mod fixtures;
pub mod edit;
pub mod select;
pub mod class;
pub mod galaxy;
pub mod impact;
pub mod compass;
pub mod architecture;
pub mod decorate;
pub mod ink;
/// DAF 7's stereotype icons (generated; EPL-2.0), given out by [`decorate::daf_types`].
mod daf_icons;
pub mod canvas;
pub mod models;
pub(crate) mod kit;
pub mod flow;
pub mod flow_edit;
pub mod linked;
pub mod linked_fixtures;
pub mod editing;
pub mod board;
pub mod hierarchy;
pub mod planning;
pub mod charts;
pub mod strategy;
pub mod crate_map;
pub mod matrix;
pub mod map;
pub mod situation;
pub mod study;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
/// A point: world points in a [`Layout`], screen points after [`Viewport::to_screen`].
pub struct Point {
    /// Rightward.
    pub x: f32,
    /// Downward.
    pub y: f32,
}

/// Shorthand for a [`Point`].
pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
/// An axis-aligned rectangle: top-left corner, width and height.
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Whether `p` is inside or on the edge.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    /// The centre.
    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The port an edge toward `toward` attaches at: where the line from the centre to `toward`
    /// leaves this rectangle.
    pub fn port(&self, toward: Point) -> Point {
        let c = self.center();
        let (dx, dy) = (toward.x - c.x, toward.y - c.y);
        if dx == 0.0 && dy == 0.0 {
            return c;
        }
        let t = (self.w / 2.0 / dx.abs()).min(self.h / 2.0 / dy.abs());
        pt(c.x + dx * t, c.y + dy * t)
    }

    /// The smallest rectangle holding both.
    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
}

/// What an [`Edge`] means, which decides its line, its head and whether it ranks the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    /// From the supertype to the subtype.
    Inheritance,
    /// From the interface to the class that implements it; dashed, with inheritance's triangle.
    Realization,
    /// A generic directed link from `from` to `to`, for graphs that are not class models; it
    /// ranks like inheritance (`from` above `to`).
    Link,
    /// From the whole to a part it owns; a filled diamond at the whole.
    Composition,
    /// From the whole to a part it shares; an open diamond at the whole.
    Aggregation,
    /// A plain relationship; an open arrow only when navigable at one end.
    Association,
    /// From the class that uses to the class it uses; dashed, with an open arrow at `to`.
    Dependency,
}

impl EdgeKind {
    /// The kind in words, as labels and assistive technology say it.
    pub fn word(self) -> &'static str {
        match self {
            EdgeKind::Inheritance => "inheritance",
            EdgeKind::Composition => "composition",
            EdgeKind::Aggregation => "aggregation",
            EdgeKind::Association => "association",
            EdgeKind::Link => "link",
            EdgeKind::Realization => "realization",
            EdgeKind::Dependency => "dependency",
        }
    }

    /// Inheritance or realization: a supertype above, no name and no ends.
    pub fn generalizes(self) -> bool {
        matches!(self, EdgeKind::Inheritance | EdgeKind::Realization)
    }

    /// The dash and gap lengths of a dashed kind, in world points; `None` is a solid line.
    pub fn dash(self) -> Option<(f32, f32)> {
        match self {
            EdgeKind::Realization => Some((5.0, 4.0)),
            EdgeKind::Dependency => Some((4.0, 3.0)),
            _ => None,
        }
    }
}

/// The dashes of a line from `a` to `b`: `on` long, `off` apart, the last one cut at `b`.
pub fn dashes(a: Point, b: Point, on: f32, off: f32) -> Vec<[Point; 2]> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    let step = (on + off).max(0.5);
    let at = |d: f32| pt(a.x + dx * d / len, a.y + dy * d / len);
    (0..).map(|i| i as f32 * step).take_while(|&d| d < len).map(|d| [at(d), at((d + on).min(len))]).collect()
}

/// One row of the inspector: the property view model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    /// The row's label.
    pub name: &'static str,
    /// The row's value, in words.
    pub value: String,
}

/// A node of a [`Graph`]: an entity type, a class, or any element of a generic graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Stable across snapshots: selection, moved positions and edits follow it, never the index.
    pub id: String,
    /// The first line of the box.
    pub name: String,
    /// A short second line: "abstract" or "concrete" for a class, any word for other graphs.
    pub note: String,
    /// Width and height in world points; see [`node_size`] and [`ClassBox::size`].
    pub size: (f32, f32),
    /// The inspector's rows.
    pub properties: Vec<Property>,
    /// Drawn as a UML class box when set; a plain node otherwise.
    pub class: Option<ClassBox>,
}

/// A node's UML class box: the name compartment, then one compartment of rows each (attributes,
/// operations), in UML notation. Geometry is [`class_rows`]'s, so every renderer agrees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassBox {
    /// The name in italics, with «abstract» above it unless `tag` says otherwise.
    pub is_abstract: bool,
    /// «interface» above the name.
    pub is_interface: bool,
    /// Only the name compartment is shown; the rows stay in the model.
    pub collapsed: bool,
    /// The member rows, one list per compartment, in UML notation.
    pub compartments: Vec<Vec<String>>,
    /// Words above the name in place of «interface» or «abstract», such as "ENTITY"; empty for
    /// UML's own.
    pub tag: String,
    /// The diagram's focal element: drawn in the accent, and its `tag` says why.
    pub focal: bool,
}

/// World points of a class box's name compartment.
pub const CLASS_HEADER: f32 = 44.0;
/// World points of each member row of a class box.
pub const CLASS_ROW: f32 = 16.0;
/// World points of padding above and below each compartment's rows.
pub const CLASS_PAD: f32 = 4.0;

impl ClassBox {
    /// The box's size for a class called `name`: wide enough for the name (13 pt, bold) and the
    /// longest row (11 pt), tall enough for every row, an empty compartment one row high.
    pub fn size(&self, name: &str) -> (f32, f32) {
        let rows = if self.collapsed { 0 } else { self.compartments.iter().flatten().map(|r| r.chars().count()).max().unwrap_or(0) };
        let w = (name.chars().count() as f32 * 8.0).max(rows as f32 * 6.6) + 28.0;
        let h = CLASS_HEADER + if self.collapsed { 0.0 } else { self.compartments.iter().map(|c| c.len().max(1) as f32 * CLASS_ROW + 2.0 * CLASS_PAD).sum() };
        (w.max(150.0), h)
    }
}

/// Where `class`'s rows are in a box drawn at `r`: (compartment, row, rectangle), in order, and
/// the y of each divider line above a compartment. Nothing when collapsed.
pub fn class_rows(r: &Rect, class: &ClassBox) -> (Vec<(usize, usize, Rect)>, Vec<f32>) {
    let (mut rows, mut dividers) = (Vec::new(), Vec::new());
    if class.collapsed {
        return (rows, dividers);
    }
    let mut y = r.y + CLASS_HEADER;
    for (c, comp) in class.compartments.iter().enumerate() {
        dividers.push(y);
        for i in 0..comp.len() {
            rows.push((c, i, Rect { x: r.x + 10.0, y: y + CLASS_PAD + i as f32 * CLASS_ROW, w: r.w - 20.0, h: CLASS_ROW }));
        }
        y += comp.len().max(1) as f32 * CLASS_ROW + 2.0 * CLASS_PAD;
    }
    (rows, dividers)
}

/// A relationship end as the diagram labels it: its role and how many.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndLabel {
    /// The role name at this end.
    pub role: String,
    /// How many, as [`multiplicity`] writes it.
    pub multiplicity: String,
    /// Whether the relationship can be followed to this end. An association navigable at only
    /// one end gets an open arrow there.
    pub navigable: bool,
}

/// An edge of a [`Graph`], between two nodes by index.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    /// Stable across snapshots, like [`Node::id`].
    pub id: String,
    /// The upper end: the parent, or the supertype.
    pub from: usize,
    /// The lower end: the child, or the subtype.
    pub to: usize,
    /// What it means.
    pub kind: EdgeKind,
    /// The relationship's name, or "extends".
    pub name: String,
    /// The labels at `from` and at `to`; none for inheritance.
    pub ends: Option<(EndLabel, EndLabel)>,
    /// The inspector's rows.
    pub properties: Vec<Property>,
}

impl Edge {
    /// What the edge says in words, for its label and for assistive technology.
    pub fn title(&self, g: &Graph) -> String {
        let (a, b) = (&g.nodes[self.from].name, &g.nodes[self.to].name);
        match &self.ends {
            None if self.kind == EdgeKind::Inheritance => format!("{b} extends {a}"),
            None if self.kind == EdgeKind::Realization => format!("{b} implements {a}"),
            None => format!("{a} {} {b}", self.name),
            Some((p, c)) => format!("{} {}: {a} {} {}, {b} {} {}", self.name, self.kind.word(), p.role, p.multiplicity, c.role, c.multiplicity),
        }
    }
}

/// Nodes and edges: the input of [`layout`], [`labels`] and the interaction functions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    /// In declared order; edges and items refer to them by index.
    pub nodes: Vec<Node>,
    /// In declared order; items and labels refer to them by index.
    pub edges: Vec<Edge>,
}

/// A diagram element: what is selected, hit or focused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A node, by index in [`Graph::nodes`].
    Node(usize),
    /// An edge, by index in [`Graph::edges`].
    Edge(usize),
}

/// A relationship end's multiplicity in UML notation: `1`, `0..1`, `1..*`.
pub fn multiplicity(e: &End) -> String {
    match (e.min, e.max) {
        (a, Some(b)) if a == b => a.to_string(),
        (a, Some(b)) => format!("{a}..{b}"),
        (a, None) => format!("{a}..*"),
    }
}

fn end_text(e: &End) -> String {
    format!("{} as {}, {}{}", e.entity_type, e.role, multiplicity(e), if e.navigable { "" } else { ", not navigable" })
}

fn end_label(e: &End) -> EndLabel {
    EndLabel { role: e.role.to_owned(), multiplicity: multiplicity(e), navigable: e.navigable }
}

/// Approximate node width for `name` at 13 pt (the renderer scales text and boxes together).
pub fn node_size(name: &str) -> (f32, f32) {
    ((name.chars().count() as f32 * 8.0 + 28.0).max(132.0), 46.0)
}

impl Graph {
    /// Entity types as nodes; inheritance and relationships as edges, in model order.
    pub fn from_model(model: &Model) -> Graph {
        let index = |name: &str| model.types.iter().position(|t| t.name == name).expect("an entity type of the model");
        let nodes = model
            .types
            .iter()
            .map(|t| {
                let own: Vec<String> = t
                    .values
                    .iter()
                    .map(|v| {
                        let mut s = format!("{} ({}", v.name, if v.ty == digitalrust_core::entity::ValueType::Integer { "whole number" } else { "text" });
                        if v.read_only {
                            s.push_str(", read-only");
                        }
                        for r in v.restrictions {
                            s.push_str(&match r {
                                digitalrust_core::entity::Restriction::MaxChars(n) => format!(", at most {n} characters"),
                                digitalrust_core::entity::Restriction::Digits(n) => format!(", {n} digits"),
                            });
                        }
                        s + ")"
                    })
                    .collect();
                let inherited: Vec<&str> = model.values(t.name).skip(t.values.len()).map(|v| v.name).collect();
                let lineage: Vec<&str> = std::iter::successors(t.extends, |p| model.entity_type(p).ok().and_then(|p| p.extends)).collect();
                let roles: Vec<String> = model.sides(t.name).map(|s| format!("{} ({} {}, {})", s.far.role, s.far.entity_type, multiplicity(s.far), s.relationship.name)).collect();
                let refs: Vec<String> = model.value_references(t.name).map(|r| format!("{} ({}.{})", r.name, r.role, r.value)).collect();
                let list = |v: Vec<String>| if v.is_empty() { "none".to_owned() } else { v.join("; ") };
                let note = if t.is_abstract { "abstract" } else { "concrete" };
                Node {
                    id: t.name.to_owned(),
                    name: t.name.to_owned(),
                    note: note.to_owned(),
                    size: node_size(t.name),
                    class: None,
                    properties: vec![
                        Property { name: "Entity type", value: t.name.to_owned() },
                        Property { name: "Kind", value: note.to_owned() },
                        Property { name: "Extends", value: if lineage.is_empty() { "nothing".into() } else { lineage.join(" → ") } },
                        Property { name: "Own values", value: list(own) },
                        Property { name: "Inherited values", value: list(inherited.iter().map(|s| s.to_string()).collect()) },
                        Property { name: "Value references", value: list(refs) },
                        Property { name: "Roles", value: list(roles) },
                    ],
                }
            })
            .collect();
        let inheritance = model.types.iter().filter_map(|t| {
            let sup = t.extends?;
            Some(Edge {
                id: format!("extends:{}", t.name),
                from: index(sup),
                to: index(t.name),
                kind: EdgeKind::Inheritance,
                name: "extends".to_owned(),
                ends: None,
                properties: vec![
                    Property { name: "Edge", value: "inheritance".into() },
                    Property { name: "Subtype", value: t.name.into() },
                    Property { name: "Supertype", value: sup.into() },
                ],
            })
        });
        let relationships = model.relationships.iter().map(|r| {
            let kind = match r.kind {
                Kind::Composition => EdgeKind::Composition,
                Kind::Aggregation => EdgeKind::Aggregation,
                Kind::Association => EdgeKind::Association,
            };
            let (parent, child) = if kind == EdgeKind::Association { ("First end", "Second end") } else { ("Parent end", "Child end") };
            Edge {
                id: r.name.to_owned(),
                from: index(r.parent.entity_type),
                to: index(r.child.entity_type),
                kind,
                name: r.name.to_owned(),
                ends: Some((end_label(&r.parent), end_label(&r.child))),
                properties: vec![
                    Property { name: "Relationship", value: r.name.into() },
                    Property { name: "Kind", value: kind.word().into() },
                    Property { name: parent, value: end_text(&r.parent) },
                    Property { name: child, value: end_text(&r.child) },
                ],
            }
        });
        Graph { nodes, edges: inheritance.chain(relationships).collect() }
    }

    /// This graph without the nodes whose ids are in `hidden` and the edges touching them: the
    /// elements removed from one diagram, not from the model (ADR-023). The rest keep their
    /// order.
    pub fn without(&self, hidden: &std::collections::BTreeSet<String>) -> Graph {
        let mut at = vec![None; self.nodes.len()];
        let mut nodes = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if !hidden.contains(&n.id) {
                at[i] = Some(nodes.len());
                nodes.push(n.clone());
            }
        }
        let edges = self.edges.iter().filter_map(|e| Some(Edge { from: at[e.from]?, to: at[e.to]?, ..e.clone() })).collect();
        Graph { nodes, edges }
    }

    /// The index of the node with this id.
    pub fn node_index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    /// The index of the edge with this id.
    pub fn edge_index(&self, id: &str) -> Option<usize> {
        self.edges.iter().position(|e| e.id == id)
    }

    /// The inspector's rows for `item`.
    pub fn properties(&self, item: Item) -> &[Property] {
        match item {
            Item::Node(i) => &self.nodes[i].properties,
            Item::Edge(i) => &self.edges[i].properties,
        }
    }
}

/// Where everything is, in world points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Each node's box, by the node's index.
    pub nodes: Vec<Rect>,
    /// Each edge from its `from` port to its `to` port.
    pub edges: Vec<[Point; 2]>,
    /// The union of the node boxes.
    pub bounds: Rect,
}

/// World points between nodes of one layer.
pub const GAP_X: f32 = 48.0;
/// World points between layers.
pub const GAP_Y: f32 = 110.0;
/// Space between parallel edges of the same two nodes.
const PARALLEL: f32 = 18.0;

/// A deterministic layered layout (`digitalrust_view::layout_graph_with`, ADR-023): supertypes
/// above subtypes and composition parents above their parts; aggregations and associations do
/// not rank, so the diagram stays shallow, but still order the layers and widen gaps for their
/// labels. Each layer is centred.
// shortcut: no dummy nodes for edges that skip layers, so a long edge may pass under a node;
// add them (Sugiyama) when a model's diagram shows it.
pub fn layout(g: &Graph) -> Layout {
    use digitalrust_view::{GraphLayoutDirection, GraphLayoutEdge, GraphLayoutNode, GraphLayoutOptions, LAYOUT_EDGE_CEILING, LAYOUT_NODE_CEILING, MAX_LAYOUT_NODE_EXTENT, MIN_LAYOUT_NODE_EXTENT};
    if g.nodes.is_empty() {
        return Layout::default();
    }
    // Input position as the occurrence id keeps the declared order where nothing else decides.
    let id = |i: usize| format!("{i:06}");
    let extent = |v: f32| f64::from(v).clamp(MIN_LAYOUT_NODE_EXTENT, MAX_LAYOUT_NODE_EXTENT);
    let nodes: Vec<GraphLayoutNode> = g.nodes.iter().enumerate().map(|(i, n)| GraphLayoutNode { id: id(i), width: extent(n.size.0), height: extent(n.size.1) }).collect();
    let edges: Vec<GraphLayoutEdge> = g
        .edges
        .iter()
        .map(|e| GraphLayoutEdge {
            source: id(e.from),
            target: id(e.to),
            ranks: matches!(e.kind, EdgeKind::Inheritance | EdgeKind::Realization | EdgeKind::Composition | EdgeKind::Dependency | EdgeKind::Link),
            label_width: f64::from(label_texts(e).iter().map(|t| t.2).sum::<f32>() + 16.0).min(MAX_LAYOUT_NODE_EXTENT),
        })
        .collect();
    let options = GraphLayoutOptions { direction: GraphLayoutDirection::TopToBottom, margin: 0.0, rank_gap: f64::from(GAP_Y), node_gap: f64::from(GAP_X), max_nodes: LAYOUT_NODE_CEILING, max_edges: LAYOUT_EDGE_CEILING, max_rank_size: 0 };
    // shortcut: past 2000 nodes or 10000 edges every node sits at the origin; page or cluster
    // such a model before drawing it.
    let placed = digitalrust_view::layout_graph_with(&nodes, &edges, &options).unwrap_or_default();
    let mut nodes: Vec<Rect> = (0..g.nodes.len()).map(|i| placed.get(&id(i)).map_or_else(Rect::default, |b| Rect { x: b.x() as f32, y: b.y() as f32, w: b.width() as f32, h: b.height() as f32 })).collect();
    // Centre each layer on x = 0, and centre each node vertically in its layer.
    let mut layers: std::collections::BTreeMap<u32, Vec<usize>> = std::collections::BTreeMap::new();
    for (i, r) in nodes.iter().enumerate() {
        layers.entry(r.y.to_bits()).or_default().push(i);
    }
    for row in layers.values() {
        let left = row.iter().map(|&i| nodes[i].x).fold(f32::INFINITY, f32::min);
        let right = row.iter().map(|&i| nodes[i].x + nodes[i].w).fold(f32::NEG_INFINITY, f32::max);
        let height = row.iter().map(|&i| nodes[i].h).fold(0.0, f32::max);
        for &i in row {
            nodes[i].x -= (left + right) / 2.0;
            nodes[i].y += (height - nodes[i].h) / 2.0;
        }
    }
    let edges = route(g, &nodes);
    let bounds = nodes.iter().skip(1).fold(nodes.first().copied().unwrap_or_default(), |b, r| b.union(r));
    Layout { nodes, edges, bounds }
}

/// Each edge from port to port of `nodes`; parallel edges of one pair spread side by side.
pub(crate) fn route(g: &Graph, nodes: &[Rect]) -> Vec<[Point; 2]> {
    g.edges.iter().zip(lanes(g)).map(|(e, lane)| line(&nodes[e.from], &nodes[e.to], lane)).collect()
}

/// Each edge's offset from the line between its nodes' centres, for [`line`]: the edges of one
/// pair lie side by side in model order, whichever way each points.
pub(crate) fn lanes(g: &Graph) -> Vec<f32> {
    let pair = |e: &Edge| (e.from.min(e.to), e.from.max(e.to));
    let mut pairs: std::collections::BTreeMap<(usize, usize), Vec<usize>> = std::collections::BTreeMap::new();
    for (k, e) in g.edges.iter().enumerate() {
        pairs.entry(pair(e)).or_default().push(k);
    }
    let mut lanes = vec![0.0; g.edges.len()];
    for edges in pairs.values() {
        for (rank, &k) in edges.iter().enumerate() {
            let lane = (rank as f32 - (edges.len() as f32 - 1.0) / 2.0) * PARALLEL;
            // `line` offsets to one side of the edge's own direction, so an edge that points
            // against its pair's first one takes the opposite sign to lie on the same side.
            lanes[k] = if g.edges[k].from == g.edges[edges[0]].from { lane } else { -lane };
        }
    }
    lanes
}

/// The straight edge from `a` to `b`, port to port, `lane` world points beside the line between
/// their centres.
pub(crate) fn line(a: &Rect, b: &Rect, lane: f32) -> [Point; 2] {
    let (ca, cb) = (a.center(), b.center());
    let (dx, dy) = (cb.x - ca.x, cb.y - ca.y);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (ox, oy) = (-dy / len * lane, dx / len * lane);
    let (ca, cb) = (pt(ca.x + ox, ca.y + oy), pt(cb.x + ox, cb.y + oy));
    [shifted(a, ca, cb), shifted(b, cb, ca)]
}

/// The port on `r` of the line from `from` (inside `r`) toward `to`: where it leaves `r`.
fn shifted(r: &Rect, from: Point, to: Point) -> Point {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let exit = |p: f32, d: f32, lo: f32, hi: f32| if d > 0.0 { (hi - p) / d } else if d < 0.0 { (lo - p) / d } else { f32::INFINITY };
    let t = exit(from.x, dx, r.x, r.x + r.w).min(exit(from.y, dy, r.y, r.y + r.h));
    if !t.is_finite() {
        return from;
    }
    pt((from.x + dx * t).clamp(r.x, r.x + r.w), (from.y + dy * t).clamp(r.y, r.y + r.h))
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.x + t * dx - p.x, a.y + t * dy - p.y);
    (cx * cx + cy * cy).sqrt()
}

/// What is at world point `p`: a node (they are drawn over edges), else the nearest edge
/// within `tolerance` world points.
pub fn hit(l: &Layout, p: Point, tolerance: f32) -> Option<Item> {
    if let Some(i) = l.nodes.iter().rposition(|r| r.contains(p)) {
        return Some(Item::Node(i));
    }
    l.edges
        .iter()
        .enumerate()
        .map(|(i, [a, b])| (distance_to_segment(p, *a, *b), i))
        .filter(|(d, _)| *d <= tolerance)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| Item::Edge(i))
}

/// The selection: at most one item. A press selects what it hits and clears on empty space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection(pub Option<Item>);

impl Selection {
    /// A press at `screen`: selects what it hits, or clears on empty space, and returns it.
    pub fn press(&mut self, l: &Layout, v: &Viewport, screen: Point) -> Option<Item> {
        // Edges are thin: a few screen points either side, whatever the zoom.
        self.0 = hit(l, v.to_world(screen), 6.0 / v.zoom);
        self.0
    }
}

/// A head drawn at `tip` for an edge arriving from `from`: a diamond (composition and
/// aggregation, at the parent), a triangle (inheritance and realization, at the supertype) or
/// an open arrow (link and dependency, at `to`), as a polygon.
pub fn marker(kind: EdgeKind, tip: Point, from: Point, size: f32) -> Vec<Point> {
    let (dx, dy) = (from.x - tip.x, from.y - tip.y);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let at = |along: f32, across: f32| pt(tip.x + ux * along + nx * across, tip.y + uy * along + ny * across);
    match kind {
        EdgeKind::Composition | EdgeKind::Aggregation => vec![tip, at(size, size * 0.5), at(size * 2.0, 0.0), at(size, -size * 0.5)],
        EdgeKind::Inheritance | EdgeKind::Realization => vec![tip, at(size * 1.4, size * 0.7), at(size * 1.4, -size * 0.7)],
        // An open arrow; the caller passes the `to` end as `tip`.
        EdgeKind::Link | EdgeKind::Dependency => vec![tip, at(size * 1.4, size * 0.6), at(size * 1.4, -size * 0.6)],
        EdgeKind::Association => Vec::new(),
    }
}

/// Every head of edge `e` drawn from `a` (its `from` port) to `b`: (polygon, filled). A diamond
/// or triangle at `from`, a link's arrow at `to`, and an association's open arrow at the one
/// end it is navigable to, when only one is.
pub fn heads(e: &Edge, a: Point, b: Point, size: f32) -> Vec<(Vec<Point>, bool)> {
    let one = |tip, tail| (marker(e.kind, tip, tail, size), e.kind == EdgeKind::Composition);
    match (e.kind, &e.ends) {
        // A link with ends is an ER relationship: a plain line, cardinality at each end.
        (EdgeKind::Link, Some(_)) => Vec::new(),
        (EdgeKind::Link | EdgeKind::Dependency, _) => vec![one(b, a)],
        (EdgeKind::Association, Some((p, c))) if p.navigable != c.navigable => {
            let (tip, tail) = if c.navigable { (b, a) } else { (a, b) };
            vec![(marker(EdgeKind::Link, tip, tail, size), false)]
        }
        (EdgeKind::Association, _) => Vec::new(),
        _ => vec![one(a, b)],
    }
}

/// Which label of an edge: its name and kind on the line, or the role and multiplicity at an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The name and kind, on the line.
    Name,
    /// The role and multiplicity at the `from` end.
    From,
    /// The role and multiplicity at the `to` end.
    To,
}

/// A placed edge label, as [`labels`] returns it.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLabel {
    /// The edge, by index.
    pub edge: usize,
    /// Which of its labels.
    pub part: Part,
    /// The words.
    pub text: String,
    /// World points, at 10 pt text.
    pub rect: Rect,
}

/// The area two rectangles share.
fn cover(a: &Rect, b: &Rect) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    w.max(0.0) * h.max(0.0)
}

/// An edge's labels before placement: which, the words, and the width at 10 pt (estimated).
fn label_texts(e: &Edge) -> Vec<(Part, String, f32)> {
    let name = match e.kind {
        EdgeKind::Inheritance => "extends".to_owned(),
        EdgeKind::Realization => "implements".to_owned(),
        // A link's arrow already says what it is; its name is its type.
        EdgeKind::Link => e.name.clone(),
        _ => format!("{} {}", e.name, e.kind.word()),
    };
    let width = |t: &str, per_char: f32, pad: f32| t.chars().count() as f32 * per_char + pad;
    let mut out = vec![(Part::Name, name.clone(), width(&name, 6.2, 14.0))];
    if let Some((p, c)) = &e.ends {
        for (part, end) in [(Part::From, p), (Part::To, c)] {
            let t = format!("{} {}", end.role, end.multiplicity).trim().to_owned();
            out.push((part, t.clone(), width(&t, 5.6, 0.0)));
        }
    }
    out
}

/// Every edge's labels, placed greedily in edge order: each takes the first candidate spot along
/// its edge that covers no node and no label placed before it, else the one that covers least.
/// Deterministic; widths are estimated for 10 pt text.
pub fn labels(g: &Graph, l: &Layout) -> Vec<EdgeLabel> {
    let mut placed: Vec<EdgeLabel> = Vec::new();
    for (i, e) in g.edges.iter().enumerate() {
        let [a, b] = l.edges[i];
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let (nx, ny) = (-dy / len, dx / len);
        for (part, text, w) in label_texts(e) {
            let ts: &[f32] = match part {
                Part::Name => &[0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8],
                Part::From => &[0.12, 0.22, 0.32, 0.42],
                Part::To => &[0.88, 0.78, 0.68, 0.58],
            };
            let h = 16.0;
            // The name sits on the line; an end label beside it, on either side.
            let sides: &[f32] = if part == Part::Name { &[0.0] } else { &[1.0, -1.0] };
            let spots: Vec<Rect> = ts
                .iter()
                .flat_map(|t| sides.iter().map(move |s| (t, s)))
                .map(|(t, s)| {
                    // Clear of the line and of the name pill centred on it.
                    let off = s * (h + 2.0 + (w / 2.0) * nx.abs());
                    let c = pt(a.x + dx * t + nx * off, a.y + dy * t + ny * off);
                    Rect { x: c.x - w / 2.0, y: c.y - h / 2.0, w, h }
                })
                .collect();
            // Covering a node costs more than covering a label; the first spot wins a tie.
            let cost = |r: &Rect| l.nodes.iter().map(|n| 4.0 * cover(r, n)).chain(placed.iter().map(|p| cover(r, &p.rect))).sum::<f32>();
            let rect = spots.iter().copied().min_by(|a, b| cost(a).total_cmp(&cost(b))).expect("at least one spot");
            placed.push(EdgeLabel { edge: i, part, text, rect });
        }
    }
    placed
}

/// The smallest zoom a [`Viewport`] allows.
pub const MIN_ZOOM: f32 = 0.25;
/// The largest zoom a [`Viewport`] allows.
pub const MAX_ZOOM: f32 = 3.0;
/// Screen points of the diagram that always stay in view, so it cannot be panned away.
pub const KEEP: f32 = 48.0;

/// The camera: screen = world × zoom + pan, in a viewport of `size` screen points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Screen points per world point, between [`MIN_ZOOM`] and [`MAX_ZOOM`].
    pub zoom: f32,
    /// Where the world origin is on screen.
    pub pan: Point,
    /// The viewport's width and height in screen points.
    pub size: (f32, f32),
}

impl Viewport {
    /// A world point on screen.
    pub fn to_screen(&self, p: Point) -> Point {
        pt(p.x * self.zoom + self.pan.x, p.y * self.zoom + self.pan.y)
    }

    /// A screen point in the world.
    pub fn to_world(&self, s: Point) -> Point {
        pt((s.x - self.pan.x) / self.zoom, (s.y - self.pan.y) / self.zoom)
    }

    /// A world rectangle on screen.
    pub fn rect(&self, r: &Rect) -> Rect {
        let p = self.to_screen(pt(r.x, r.y));
        Rect { x: p.x, y: p.y, w: r.w * self.zoom, h: r.h * self.zoom }
    }

    /// The whole of `bounds`, centred, with a margin; zoom held between the limits and at most 1.
    pub fn fit(size: (f32, f32), bounds: &Rect) -> Viewport {
        let margin = 24.0;
        let zoom = ((size.0 - 2.0 * margin) / bounds.w).min((size.1 - 2.0 * margin) / bounds.h).clamp(MIN_ZOOM, 1.0);
        let c = bounds.center();
        Viewport { zoom, pan: pt(size.0 / 2.0 - c.x * zoom, size.1 / 2.0 - c.y * zoom), size }
    }

    /// Zooms by `factor` keeping the world point under `anchor` (screen) where it is.
    pub fn zoom_at(&mut self, factor: f32, anchor: Point, bounds: &Rect) {
        let world = self.to_world(anchor);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = pt(anchor.x - world.x * self.zoom, anchor.y - world.y * self.zoom);
        self.clamp(bounds);
    }

    /// Pans by screen points, then keeps the diagram in view ([`Viewport::clamp`]).
    pub fn pan_by(&mut self, dx: f32, dy: f32, bounds: &Rect) {
        self.pan = pt(self.pan.x + dx, self.pan.y + dy);
        self.clamp(bounds);
    }

    /// Keeps at least [`KEEP`] points of `bounds` on screen on each axis.
    pub fn clamp(&mut self, bounds: &Rect) {
        let b = self.rect(bounds);
        let axis = |pan: f32, start: f32, len: f32, size: f32| {
            let keep = KEEP.min(len);
            // start + len >= keep and start <= size - keep
            pan + (keep - (start + len)).max(0.0) - (start - (size - keep)).max(0.0)
        };
        self.pan = pt(axis(self.pan.x, b.x, b.w, self.size.0), axis(self.pan.y, b.y, b.h, self.size.1));
    }

    /// Pans the least needed so `r` (world) is wholly in view with a margin, when it fits.
    pub fn reveal(&mut self, r: &Rect, bounds: &Rect) {
        let s = self.rect(r);
        let margin = 12.0;
        let axis = |start: f32, len: f32, size: f32| {
            if start < margin {
                margin - start
            } else if start + len > size - margin {
                ((size - margin) - (start + len)).max(margin - start)
            } else {
                0.0
            }
        };
        self.pan_by(axis(s.x, s.w, self.size.0), axis(s.y, s.h, self.size.1), bounds);
    }
}

#[cfg(test)]
mod tests;
