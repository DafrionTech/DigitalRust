//! ArchitectureCanvas's read-only core and the structure and architecture diagrams (#63, #81–#88).
//!
//! The read-only core of ArchitectureCanvas (DigitalRust #63) and the structure and architecture
//! diagrams of the catalogue (#74): architecture (#81), IT current state (#82), high level
//! (#83), deployment (#84), nested (#85), layer stack (#86), architecture delta (#87) and
//! medallion (#88). A host gives a [`Landscape`] (scopes, components and links, by stable id);
//! [`figure`] lays it out for one [`Notation`], and [`delta`] compares two. The result is a
//! [`Figure`]: a renderer-independent display list of blocks, wires and text runs, with its
//! legend and any over-budget notes. Renderers (Rune, [`svg`]) only paint it, so they agree.
//! Conventions follow diagram-design (MIT, Cathryn Lavery); no artwork is copied. Read-only:
//! the host owns the model and nothing here proposes an edit.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::class::xml;
use crate::ink::{Fill, Hue};
use crate::{Point, Rect, pt};

/// A catalogue diagram type: what a [`Figure`] is drawn as. The two class diagram styles are not
/// notations but [`crate::class::ClassStyle`]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notation {
    /// Components in their zones and the requests or data between them (#81).
    Architecture,
    /// An IT landscape as it stands: phases as zones, hand-offs and pain points (#82).
    CurrentState,
    /// A platform's phases and the data flowing through them, inside one cluster (#83).
    HighLevel,
    /// What runs where: infrastructure nodes in zones, their artifacts and network paths (#84).
    Deployment,
    /// Scopes inside scopes; links are noted, not drawn (#85).
    Nested,
    /// One full-width layer per top-level scope; components and links are not drawn (#86).
    Layers,
    /// Two snapshots compared: before, the change ledger, after (#87); drawn by [`delta`].
    Delta,
    /// Data tiers and the promotions between them; components are not drawn (#88).
    Medallion,
    /// A data platform's sources, core and consumers, each wire its protocol (#102).
    Integration,
    /// Species and processes in a compartment, every arc with its role (#104).
    Sbgn,
    /// Stocks, the flows that fill and drain them, and the influences on those rates: a
    /// system dynamics model's structure. Not in the #74 tracker, so [`Notation::issue`] is 0.
    StockFlow,
    /// Tables, typed columns and column-to-column foreign keys, from a class model (#99).
    Schema,
    /// Packages ranked by depth, fan-in counted, one cycle marked (#100).
    Dependency,
    /// Source, requirement, design and verification, one row per requirement (#101).
    Trace,
    /// Who may do what: components by roles, each cell a permission (#103).
    Matrix,    /// Decisions and steps from start to end (#89).
    Flowchart,
    /// A flow across lanes, one per actor (#90).
    Swimlane,
    /// Numbered steps in sequence, each with its actor (#91).
    Process,
    /// Entities, processes and stores, every flow named by its data (#92).
    DataFlow,
    /// Messages between participants over time (#93).
    Sequence,
    /// States and the events that move between them (#94).
    StateMachine,
    /// Customer, frontstage, backstage and support on one grid (#95).
    ServiceBlueprint,
    /// Screens, commands, events and read models along a timeline (#96).
    EventModeling,
    /// Parent to children (#105).
    Tree,
    /// Who reports to whom, with roles and vacancies (#106).
    OrgChart,
    /// A ranked hierarchy, or drop-off between stages (#107).
    Pyramid,
    /// Two or three sets and their overlaps (#108).
    Venn,
    /// Part of a whole by area (#109).
    Treemap,
    /// Grouped causes of one effect (#110).
    Fishbone,
    /// A reinforcing cycle around a hub (#111).
    Flywheel,
    /// Events on a time axis (#112).
    Timeline,
    /// Tasks and phases on a calendar (#113).
    Gantt,
    /// Activities, critical path and float (#114).
    ScheduleNetwork,
    /// Work in progress by state (#115).
    Kanban,
    /// Backbone activities by release slices (#116).
    StoryMap,
    /// Numbered stages on one rail (#117).
    Steps,
    /// Branches, commits, merges and tags (#118).
    GitGraph,
    /// Stages, actions and sentiment (#119).
    UserJourney,
    /// Categories compared by length (#120).
    Bar,
    /// Trends over an ordered axis (#121).
    Line,
    /// Two measures per item (#122).
    Scatter,
    /// Several axes compared at once (#123).
    Radar,
    /// A magnitude around a cycle (#124).
    Polar,
    /// A running total and its signed steps (#125).
    Waterfall,
    /// A value per row and column (#126).
    Heatmap,
    /// Quantities that split and merge (#127).
    Sankey,
    /// Equal units, counted by category (#128).
    UnitGrid,
    /// Items on two axes, four quadrants (#129).
    Quadrant,
    /// A value chain by evolution (#130).
    Wardley,
    /// Parts pulled apart on one axis (#131).
    Exploded,
    /// Rooms on one plate, seen from above at an angle (#132).
    Plan,
}

impl Notation {
    /// Every notation, group by group ([`Notation::group`]).
    pub const ALL: [Notation; 51] = [
        Notation::Architecture,
        Notation::CurrentState,
        Notation::HighLevel,
        Notation::Deployment,
        Notation::Nested,
        Notation::Layers,
        Notation::Delta,
        Notation::Medallion,
        Notation::Integration,
        Notation::Sbgn,
        Notation::StockFlow,
        Notation::Schema,
        Notation::Dependency,
        Notation::Trace,
        Notation::Matrix,
        Notation::Flowchart,
        Notation::Swimlane,
        Notation::Process,
        Notation::DataFlow,
        Notation::Sequence,
        Notation::StateMachine,
        Notation::ServiceBlueprint,
        Notation::EventModeling,
        Notation::Tree,
        Notation::OrgChart,
        Notation::Pyramid,
        Notation::Venn,
        Notation::Treemap,
        Notation::Fishbone,
        Notation::Flywheel,
        Notation::Timeline,
        Notation::Gantt,
        Notation::ScheduleNetwork,
        Notation::Kanban,
        Notation::StoryMap,
        Notation::Steps,
        Notation::GitGraph,
        Notation::UserJourney,
        Notation::Bar,
        Notation::Line,
        Notation::Scatter,
        Notation::Radar,
        Notation::Polar,
        Notation::Waterfall,
        Notation::Heatmap,
        Notation::Sankey,
        Notation::UnitGrid,
        Notation::Quadrant,
        Notation::Wardley,
        Notation::Exploded,
        Notation::Plan,
    ];

    /// Laid out from a [`Landscape`] by [`figure`]; the others draw their own snapshot
    /// ([`crate::models`]).
    pub fn of_landscape(self) -> bool {
        matches!(self, Notation::Architecture | Notation::CurrentState | Notation::HighLevel | Notation::Deployment | Notation::Nested | Notation::Layers | Notation::Delta | Notation::Medallion | Notation::Integration | Notation::Sbgn | Notation::StockFlow)
    }

    /// A stable kebab-case key: scene names, export file names.
    pub fn key(self) -> &'static str {
        match self {
            Notation::Architecture => "architecture",
            Notation::CurrentState => "current-state",
            Notation::HighLevel => "high-level",
            Notation::Deployment => "deployment",
            Notation::Nested => "nested",
            Notation::Layers => "layers",
            Notation::Delta => "delta",
            Notation::Medallion => "medallion",
            Notation::Integration => "integration",
            Notation::Sbgn => "sbgn",
            Notation::StockFlow => "stock-flow",
            Notation::Schema => "schema",
            Notation::Dependency => "dependency",
            Notation::Trace => "trace",
            Notation::Matrix => "matrix",
            Notation::Flowchart => "flowchart",
            Notation::Swimlane => "swimlane",
            Notation::Process => "process",
            Notation::DataFlow => "data-flow",
            Notation::Sequence => "sequence",
            Notation::StateMachine => "state-machine",
            Notation::ServiceBlueprint => "service-blueprint",
            Notation::EventModeling => "event-model",
            Notation::Tree => "tree",
            Notation::OrgChart => "org-chart",
            Notation::Pyramid => "pyramid",
            Notation::Venn => "venn",
            Notation::Treemap => "treemap",
            Notation::Fishbone => "fishbone",
            Notation::Flywheel => "loop",
            Notation::Timeline => "timeline",
            Notation::Gantt => "gantt",
            Notation::ScheduleNetwork => "schedule-network",
            Notation::Kanban => "kanban",
            Notation::StoryMap => "story-map",
            Notation::Steps => "steps",
            Notation::GitGraph => "git-graph",
            Notation::UserJourney => "user-journey",
            Notation::Bar => "bar",
            Notation::Line => "line",
            Notation::Scatter => "scatter",
            Notation::Radar => "radar",
            Notation::Polar => "polar",
            Notation::Waterfall => "waterfall",
            Notation::Heatmap => "heatmap",
            Notation::Sankey => "sankey",
            Notation::UnitGrid => "unit-grid",
            Notation::Quadrant => "quadrant",
            Notation::Wardley => "wardley",
            Notation::Exploded => "exploded",
            Notation::Plan => "plan",
        }
    }

    /// Its issue in the diagram catalogue tracker (#74), or 0 for a notation added after it
    /// ([`Notation::StockFlow`]).
    pub fn issue(self) -> u32 {
        match self {
            Notation::Architecture => 81,
            Notation::CurrentState => 82,
            Notation::HighLevel => 83,
            Notation::Deployment => 84,
            Notation::Nested => 85,
            Notation::Layers => 86,
            Notation::Delta => 87,
            Notation::Medallion => 88,
            Notation::Integration => 102,
            Notation::Sbgn => 104,
            Notation::StockFlow => 0,
            Notation::Schema => 99,
            Notation::Dependency => 100,
            Notation::Trace => 101,
            Notation::Matrix => 103,
            Notation::Flowchart => 89,
            Notation::Swimlane => 90,
            Notation::Process => 91,
            Notation::DataFlow => 92,
            Notation::Sequence => 93,
            Notation::StateMachine => 94,
            Notation::ServiceBlueprint => 95,
            Notation::EventModeling => 96,
            Notation::Tree => 105,
            Notation::OrgChart => 106,
            Notation::Pyramid => 107,
            Notation::Venn => 108,
            Notation::Treemap => 109,
            Notation::Fishbone => 110,
            Notation::Flywheel => 111,
            Notation::Timeline => 112,
            Notation::Gantt => 113,
            Notation::ScheduleNetwork => 114,
            Notation::Kanban => 115,
            Notation::StoryMap => 116,
            Notation::Steps => 117,
            Notation::GitGraph => 118,
            Notation::UserJourney => 119,
            Notation::Bar => 120,
            Notation::Line => 121,
            Notation::Scatter => 122,
            Notation::Radar => 123,
            Notation::Polar => 124,
            Notation::Waterfall => 125,
            Notation::Heatmap => 126,
            Notation::Sankey => 127,
            Notation::UnitGrid => 128,
            Notation::Quadrant => 129,
            Notation::Wardley => 130,
            Notation::Exploded => 131,
            Notation::Plan => 132,
        }
    }

    /// Its group in the diagram catalogue (#74).
    pub fn group(self) -> &'static str {
        match self {
            Notation::Architecture | Notation::CurrentState | Notation::HighLevel | Notation::Deployment | Notation::Nested | Notation::Layers | Notation::Delta | Notation::Medallion => "Structure and architecture",
            Notation::Integration | Notation::Sbgn | Notation::StockFlow | Notation::Schema | Notation::Dependency | Notation::Trace | Notation::Matrix => "Models and dependencies",
            Notation::Flowchart => "Flow and process",
            Notation::Swimlane => "Flow and process",
            Notation::Process => "Flow and process",
            Notation::DataFlow => "Flow and process",
            Notation::Sequence => "Flow and process",
            Notation::StateMachine => "Flow and process",
            Notation::ServiceBlueprint => "Flow and process",
            Notation::EventModeling => "Flow and process",
            Notation::Tree => "Hierarchy and sets",
            Notation::OrgChart => "Hierarchy and sets",
            Notation::Pyramid => "Hierarchy and sets",
            Notation::Venn => "Hierarchy and sets",
            Notation::Treemap => "Hierarchy and sets",
            Notation::Fishbone => "Hierarchy and sets",
            Notation::Flywheel => "Hierarchy and sets",
            Notation::Timeline => "Planning and time",
            Notation::Gantt => "Planning and time",
            Notation::ScheduleNetwork => "Planning and time",
            Notation::Kanban => "Planning and time",
            Notation::StoryMap => "Planning and time",
            Notation::Steps => "Planning and time",
            Notation::GitGraph => "Planning and time",
            Notation::UserJourney => "Planning and time",
            Notation::Bar => "Data charts",
            Notation::Line => "Data charts",
            Notation::Scatter => "Data charts",
            Notation::Radar => "Data charts",
            Notation::Polar => "Data charts",
            Notation::Waterfall => "Data charts",
            Notation::Heatmap => "Data charts",
            Notation::Sankey => "Data charts",
            Notation::UnitGrid => "Data charts",
            Notation::Quadrant => "Strategy and spatial",
            Notation::Wardley => "Strategy and spatial",
            Notation::Exploded => "Strategy and spatial",
            Notation::Plan => "Strategy and spatial",
        }
    }

    /// What a person calls it: "layer stack". [`svg`]'s title and refusals use it.
    pub fn word(self) -> &'static str {
        match self {
            Notation::Architecture => "architecture",
            Notation::CurrentState => "IT current state",
            Notation::HighLevel => "high level",
            Notation::Deployment => "deployment",
            Notation::Nested => "nested",
            Notation::Layers => "layer stack",
            Notation::Delta => "architecture delta",
            Notation::Medallion => "medallion",
            Notation::Integration => "data platform integration",
            Notation::Sbgn => "SBGN process description",
            Notation::StockFlow => "stock and flow diagram",
            Notation::Schema => "database schema",
            Notation::Dependency => "dependency graph",
            Notation::Trace => "requirement traceability",
            Notation::Matrix => "security matrix",
            Notation::Flowchart => "flowchart",
            Notation::Swimlane => "swimlane",
            Notation::Process => "process",
            Notation::DataFlow => "data flow",
            Notation::Sequence => "sequence",
            Notation::StateMachine => "state machine",
            Notation::ServiceBlueprint => "service blueprint",
            Notation::EventModeling => "event model",
            Notation::Tree => "tree",
            Notation::OrgChart => "org chart",
            Notation::Pyramid => "pyramid or funnel",
            Notation::Venn => "Venn",
            Notation::Treemap => "treemap",
            Notation::Fishbone => "fishbone",
            Notation::Flywheel => "loop",
            Notation::Timeline => "timeline",
            Notation::Gantt => "Gantt",
            Notation::ScheduleNetwork => "schedule network",
            Notation::Kanban => "kanban",
            Notation::StoryMap => "story map",
            Notation::Steps => "steps",
            Notation::GitGraph => "git graph",
            Notation::UserJourney => "user journey",
            Notation::Bar => "bar chart",
            Notation::Line => "line chart",
            Notation::Scatter => "scatter plot",
            Notation::Radar => "radar chart",
            Notation::Polar => "polar chart",
            Notation::Waterfall => "waterfall",
            Notation::Heatmap => "heatmap",
            Notation::Sankey => "Sankey",
            Notation::UnitGrid => "unit grid",
            Notation::Quadrant => "quadrant",
            Notation::Wardley => "Wardley map",
            Notation::Exploded => "exploded axonometric",
            Notation::Plan => "axonometric plan",
        }
    }
}

// ---- The host's snapshot ----

/// A region: a zone, a phase, a tier, a layer, a trust boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// Stable and not empty; unique among the landscape's scopes, components and links.
    pub id: String,
    /// Its heading.
    pub name: String,
    /// The host metamodel's element kind ([`crate::canvas::Metamodel`]); empty when untyped.
    pub kind: String,
    /// The enclosing scope; `None` at the top. Only the nested notation draws more than one level.
    pub parent: Option<String>,
    /// A short tag: a layer's index ("L3"), a tier's bucket.
    pub tag: String,
    /// Weaker words beside or under its name; empty for none.
    pub note: String,
    /// Labelled facts, as a medallion tier's tool, format and writer.
    pub facts: Vec<(String, String)>,
    /// Outside our responsibility (a source zone, a cold tier): dashed.
    pub external: bool,
    /// The point that matters, drawn in the accent: the view's emphasis, not the host's
    /// ([`figure_with`]; fixtures set it directly).
    pub(crate) focal: bool,
}

/// A thing that runs or holds data: a service, a store, a host, a tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Component {
    /// Stable and not empty; unique among the landscape's scopes, components and links.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// The host metamodel's element kind; empty when untyped.
    pub kind: String,
    /// Its scope; `None` puts it in no zone (architecture, deployment) or makes it a
    /// cross-cutting bar under the figure (current state, high level).
    pub scope: Option<String>,
    /// A short type tag: "POD", "VM", "MANAGED", a role.
    pub tag: String,
    /// A weaker line under its name; empty for none.
    pub note: String,
    /// What is deployed on it: (name, version).
    pub artifacts: Vec<(String, String)>,
    /// Each artifact's element id, by position, as its chip's source reference (ADR-023);
    /// missing or empty: the chip refers to this component.
    pub artifact_ids: Vec<String>,
    /// Copies running; 0 or 1 shows no badge.
    pub replicas: u32,
    /// A pain point, in words.
    pub flag: String,
    /// Outside our responsibility: dashed, and said in its block's name.
    pub external: bool,
    /// The view's emphasis, as [`Scope`]'s.
    pub(crate) focal: bool,
}

/// A directed connection between two components or two scopes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// Stable and not empty; unique among the landscape's scopes, components and links.
    pub id: String,
    /// The host metamodel's link kind; empty when untyped.
    pub kind: String,
    /// The component or scope it starts at, by id.
    pub from: String,
    /// The component or scope it points at, by id.
    pub to: String,
    /// What travels: "CSV", "HTTPS:443", "AGGREGATE".
    pub label: String,
    /// Async, optional, read-back, external or lifecycle.
    pub dashed: bool,
    /// The view's emphasis, as [`Scope`]'s.
    pub(crate) focal: bool,
}

/// A host's snapshot for [`figure`] and [`delta`]. [`Scope`], [`Component`] and [`Link`] have a
/// private field (the view's emphasis), so code outside this crate cannot write them as struct
/// literals: start from their `default()` and assign the public fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Landscape {
    /// The figure's title.
    pub title: String,
    /// The layer stack's direction ("abstraction ↑") or the high level's cluster name.
    pub axis: String,
    /// Every region at every depth; a nested one names its parent.
    pub scopes: Vec<Scope>,
    /// Every component, in a scope or in none.
    pub components: Vec<Component>,
    /// The connections between them.
    pub links: Vec<Link>,
}

impl Landscape {
    /// The scope with this id.
    pub fn scope(&self, id: &str) -> Option<&Scope> {
        self.scopes.iter().find(|s| s.id == id)
    }

    /// The component with this id.
    pub fn component(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    /// This snapshot without the components whose ids are in `hidden` and the links touching
    /// them: what one diagram draws after they were removed from it, not from the model
    /// (ADR-023). Scopes always stay.
    pub fn without(&self, hidden: &BTreeSet<String>) -> Landscape {
        let mut l = self.clone();
        l.components.retain(|c| !hidden.contains(&c.id));
        l.links.retain(|k| !hidden.contains(&k.from) && !hidden.contains(&k.to));
        l
    }

    pub(crate) fn name(&self, id: &str) -> String {
        self.component(id).map(|c| c.name.clone()).or_else(|| self.scope(id).map(|s| s.name.clone())).unwrap_or_else(|| id.to_owned())
    }

    /// A host's snapshot is outside data: every id unique and not empty, every scope, parent
    /// and link end known, and no scope inside itself.
    pub fn check(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for id in self.scopes.iter().map(|s| &s.id).chain(self.components.iter().map(|c| &c.id)).chain(self.links.iter().map(|l| &l.id)) {
            if id.is_empty() || !ids.insert(id.as_str()) {
                return Err(format!("the id \"{id}\" is empty or used twice"));
            }
        }
        for s in &self.scopes {
            let (mut at, mut steps) = (s.parent.as_deref(), 0);
            while let Some(p) = at {
                let parent = self.scope(p).ok_or_else(|| format!("scope {} is inside an unknown scope {p}", s.name))?;
                steps += 1;
                if steps > self.scopes.len() {
                    return Err(format!("scope {} is inside itself", s.name));
                }
                at = parent.parent.as_deref();
            }
        }
        for c in &self.components {
            if let Some(s) = &c.scope
                && self.scope(s).is_none()
            {
                return Err(format!("component {} is in an unknown scope {s}", c.name));
            }
        }
        for l in &self.links {
            for end in [&l.from, &l.to] {
                if self.component(end).is_none() && self.scope(end).is_none() {
                    return Err(format!("link {} ends at an unknown {end}", l.id));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn accents(&self) -> usize {
        self.scopes.iter().filter(|s| s.focal).count() + self.components.iter().filter(|c| c.focal).count() + self.links.iter().filter(|l| l.focal).count()
    }
}

// ---- The display list ----

/// Where a [`Run`]'s text sits across its `rect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// At the left edge.
    Start,
    /// Centred.
    Middle,
    /// At the right edge.
    End,
}

/// How strongly a [`Run`] is said. The renderer picks the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Main text: names and values.
    Strong,
    /// Secondary text: tags, notes, axis labels.
    Weak,
    /// A pain point or a change: also said in words.
    Warn,
    /// On a data mark's fill: the renderer picks whichever text colour reads on that fill.
    OnFill,
}

/// One line of text in a box `rect`, in world points at size `size`.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The line's box: the text is centred on its height and aligned across its width.
    pub rect: Rect,
    /// The words, one line, never wrapped again.
    pub text: String,
    /// Font size in world points.
    pub size: f32,
    /// Drawn in a bold weight.
    pub bold: bool,
    /// Where the text sits across `rect`.
    pub align: Align,
    /// How strongly it is said.
    pub tone: Tone,
}

/// What kind of mark a [`Block`] is: its painting layer ([`Role::under`]) and how its
/// [`Block::depth`] is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A region: zone, phase, cluster, panel, nested level. Painted before wires.
    Scope,
    /// A full-width band: a layer, a tier card, a cross-cutting bar, a phase banner. Painted
    /// before wires.
    Band,
    /// An element's box, or a label over the wires.
    Node,
    /// An artifact inside a node.
    Chip,
    /// A line of the architecture delta's change ledger.
    Ledger,
    /// A data mark: a bar, a dot, a wedge, a set, a face. Painted over wires, which may meet
    /// it; marks may overlap each other where the notation means them to (a Venn's sets).
    Mark,
}

impl Role {
    /// Scopes and bands sit under the wires; the rest over them.
    pub fn under(self) -> bool {
        matches!(self, Role::Scope | Role::Band)
    }
}

/// What a drawn item shows (ADR-023): a model element or relationship, by the host's id, or a
/// mark of the view itself (a frame, a band, a ledger line, an axis).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// A model element, by id.
    Element(String),
    /// A model relationship, by id.
    Relationship(String),
    /// Nothing in the model: the view's own mark.
    #[default]
    ViewOnly,
}

impl Source {
    /// The model element or relationship's id; `None` for a view-only mark.
    pub fn id(&self) -> Option<&str> {
        match self {
            Source::Element(id) | Source::Relationship(id) => Some(id),
            Source::ViewOnly => None,
        }
    }
}

/// One drawn shape with its text: a frame, a card, a data mark or a label.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The outline drawn for it; its `rect` is always the bounding box.
    pub shape: Outline,
    /// This occurrence's key, unique in its figure: the element's id where it is drawn once; a
    /// chip: its node's id, "/", its index; the delta: "before/" or "after/" and the id.
    pub id: String,
    /// The model element it shows; several occurrences may show the same one.
    pub source: Source,
    /// Its kind of mark: painting layer and fill.
    pub role: Role,
    /// The bounding box, in world points.
    pub rect: Rect,
    /// Its text, line by line, already placed.
    pub runs: Vec<Run>,
    /// Nesting depth: deeper scopes are filled a step stronger. For a [`Role::Node`], its level: 1
    /// is filled stronger and 2 weaker than 0. For a [`Role::Mark`], its shade: 1 is the
    /// strongest, then 0, 2 and 3.
    pub depth: usize,
    /// Outside our scope, or removed: a dashed outline and no fill.
    pub dashed: bool,
    /// Drawn in the accent colour: the point that matters.
    pub accent: bool,
    /// What assistive technology says for it.
    pub name: String,
}

/// One drawn line: a relationship, an axis, a grid line, a lifeline or a chart's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// This occurrence's key, unique in its figure.
    pub id: String,
    /// The relationship it shows, or [`Source::ViewOnly`] for an axis.
    pub source: Source,
    /// A polyline in world points, orthogonal where the notation routes it; `head` says which of
    /// its ends has a mark.
    pub points: Vec<Point>,
    /// Drawn dashed.
    pub dashed: bool,
    /// Drawn in the accent colour.
    pub accent: bool,
    /// Its label on an opaque pill, if it has one.
    pub label: Option<Run>,
    /// What assistive technology says for it.
    pub name: String,
    /// What its ends show.
    pub head: Head,
}

/// A block's outline. Text runs stay inside the bounding box, so a shaped block's runs are
/// placed where its shape has room.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Outline {
    /// A rectangle with rounded corners.
    #[default]
    Box,
    /// A stadium: a flowchart's start or end, a state, a step.
    Pill,
    /// A diamond: a decision.
    Diamond,
    /// An ellipse in the box: a set, a dot, a commit, an initial state.
    Ellipse,
    /// A closed polygon in world points: a wedge, a band, a trapezoid, a face.
    Polygon(Vec<Point>),
    /// No outline and no fill: a text label only.
    Text,
}

impl Outline {
    /// A stadium's end radius: half its height, at most 22 points, so a tall one is a well
    /// rounded box and keeps its room for text.
    pub fn pill_end(at: &Rect) -> f32 {
        (at.h / 2.0).min(at.w / 2.0).min(22.0)
    }

    /// The outline as a closed polygon around `at` (ellipses and pills in short segments),
    /// or `None` for a plain box or bare text.
    pub fn polygon(&self, at: &Rect) -> Option<Vec<Point>> {
        let c = at.center();
        match self {
            Outline::Box | Outline::Text => None,
            Outline::Diamond => Some(vec![pt(c.x, at.y), pt(at.x + at.w, c.y), pt(c.x, at.y + at.h), pt(at.x, c.y)]),
            Outline::Ellipse => Some((0..48).map(|i| {
                let t = (i as f32 * 7.5).to_radians();
                pt(c.x + at.w / 2.0 * t.cos(), c.y + at.h / 2.0 * t.sin())
            }).collect()),
            Outline::Pill => {
                // Four quarter arcs: a stadium while the radius is half the height.
                let rad = Outline::pill_end(at);
                let corner = |cx: f32, cy: f32, from: f32| (0..=6).map(move |i| {
                    let t = (from + 15.0 * i as f32).to_radians();
                    pt(cx + rad * t.cos(), cy + rad * t.sin())
                });
                let (l, rt, t, b) = (at.x + rad, at.x + at.w - rad, at.y + rad, at.y + at.h - rad);
                Some(corner(rt, t, -90.0).chain(corner(rt, b, 0.0)).chain(corner(l, b, 90.0)).chain(corner(l, t, 180.0)).collect())
            }
            Outline::Polygon(p) => Some(p.clone()),
        }
    }
}

/// What a wire's ends show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Head {
    /// A filled arrowhead at the last point.
    #[default]
    Arrow,
    /// Arrowheads at both ends: reversible.
    Both,
    /// An open circle at the last point: modulation.
    Circle,
    /// No head: an axis, a grid line, a lifeline, a chart's line.
    None,
}

/// A legend entry's mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swatch {
    /// A solid line.
    Line,
    /// A dashed line.
    Dashed,
    /// A solid line in the accent colour.
    AccentLine,
    /// A plain box.
    Box,
    /// A dashed box with no fill.
    DashedBox,
    /// A box in the accent colour.
    AccentBox,
    /// A filled node: a stronger level, said in words too.
    StrongBox,
    /// A lightly filled node: a weaker level, said in words too.
    WeakBox,
    /// A line ending in an open circle.
    CircleLine,
    /// A data mark of this depth (a series or level, said in words too).
    Mark(usize),
    /// The icon of [`Figure::types`] at this index: a type decorator ([`crate::decorate`]).
    Type(usize),
    /// A box in a [`Reach`] tone.
    Reach(Reach),
}

/// The view's two-tone emphasis around a selection (#177): what the selection uses and what
/// uses it. Each renderer gives the two its own theme colour; block names say it in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The selection uses it.
    Uses,
    /// It uses the selection.
    UsedBy,
}

/// A laid-out diagram as a display list, in world points: everything a renderer paints. Colours
/// are the renderer's, by role, depth, tone and accent; only a type icon carries its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// What it is drawn as.
    pub notation: Notation,
    /// What the figure is called; [`svg`] writes it in the document's title.
    pub title: String,
    /// Painting order: [`Role::under`] blocks, then wires, then the other blocks, then wire labels.
    pub blocks: Vec<Block>,
    /// In painting order.
    pub wires: Vec<Wire>,
    /// Only what this figure uses, except the delta, whose vocabulary is always listed.
    pub legend: Vec<(Swatch, String)>,
    /// Where it exceeds its notation's budget, or what it did not draw; empty when all is well.
    pub notes: Vec<String>,
    /// The rectangle the figure fills, in world points: what [`crate::Viewport::fit`] takes.
    pub bounds: Rect,
    /// The model types its decorators show, in legend order; empty when undecorated.
    pub types: Vec<crate::decorate::TypeIcon>,
    /// Type decorators, painted over their blocks ([`crate::decorate::decorate`]).
    pub decorations: Vec<crate::decorate::Decoration>,
    /// Blocks, by id, in a [`Reach`] tone; empty when the view emphasises nothing that way.
    pub reach: BTreeMap<String, Reach>,
    /// Blocks and wires, by id, painted in a series hue and weight of their own instead of by
    /// role ([`crate::ink`]); empty for every notation but a study's cards, whose ground is white
    /// in a light theme.
    pub ink: BTreeMap<String, crate::ink::Ink>,
    /// What belongs to the figure and is not drawn in it, one paragraph each: caveats, sources,
    /// what the marks mean. [`svg`] carries them in the document's description; a view shows them
    /// beside the drawing.
    pub details: Vec<(Tone, String)>,
}

impl Figure {
    /// The block with this id.
    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }
}

// ---- Measures (world points; widths estimated, as for the class diagram) ----

pub(crate) const PAD: f32 = 12.0;
const EYEBROW: f32 = 16.0;
const TITLE: f32 = 20.0;
const LINE: f32 = 16.0;
const CHIP: f32 = 24.0;
const CHIP_GAP: f32 = 6.0;
const ROW_GAP: f32 = 40.0;
pub(crate) const SCOPE_PAD: f32 = 24.0;
pub(crate) const SCOPE_TOP: f32 = 36.0;
/// The canvas shape a nested figure is laid out for (width over height): a workbench's figure area.
/// shortcut: fixed, as `figure` takes no canvas size; pass the host's size if one is far off it.
const NESTED_ASPECT: f32 = 4.0 / 3.0;
pub(crate) const LABEL_H: f32 = 16.0;
const PORT: f32 = 18.0;
const LANE: f32 = 18.0;

fn width(text: &str, per_char: f32) -> f32 {
    text.chars().count() as f32 * per_char
}

/// Estimated width of `text` at `size` points: the one measure layout and checks share.
pub fn text_w(text: &str, size: f32, bold: bool) -> f32 {
    width(text, size * if bold { 0.62 } else { 0.56 })
}

/// A closer measure than [`text_w`], and never a wider one: narrow letters count as narrow. It is
/// still no less than the text takes in the fonts the renderers use (Inter, Arial).
pub(crate) fn close_w(text: &str, size: f32, bold: bool) -> f32 {
    let em: f32 = text
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | 'I' | ' ' | '.' | ',' | ':' | '·' | '\'' => 0.33,
            'f' | 'r' | 't' | '/' | '|' | '(' | ')' => 0.4,
            'm' | 'w' => 0.88,
            'M' | 'W' | '→' | '€' | '%' | '‖' => 1.02,
            'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.56,
            'a' | 'c' | 'e' => 0.58,
            c if c.is_uppercase() => 0.78,
            c if c.is_lowercase() => 0.61,
            _ => 0.65,
        })
        .sum();
    (em * size * if bold { 1.03 } else { 1.0 }).min(text_w(text, size, bold))
}

pub(crate) fn label_w(text: &str) -> f32 {
    text_w(text, 9.0, true) + 14.0
}

pub(crate) fn run(rect: Rect, text: impl Into<String>, size: f32, bold: bool, align: Align, tone: Tone) -> Run {
    Run { rect, text: text.into(), size, bold, align, tone }
}

pub(crate) fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

pub(crate) fn union(a: Rect, b: Rect) -> Rect {
    a.union(&b)
}

pub(crate) fn upper(s: &str) -> String {
    s.to_uppercase()
}

/// Words of `text` in lines of at most `chars` characters (a longer word stands alone).
pub(crate) fn wrap(text: &str, chars: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= chars => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

// ---- Nodes ----

/// The lines under a node's name: its note, then its pain point.
fn node_lines(c: &Component) -> Vec<(String, Tone)> {
    let mut v = Vec::new();
    if !c.note.is_empty() {
        v.push((c.note.clone(), Tone::Weak));
    }
    if !c.flag.is_empty() {
        v.push((format!("⚠ {}", c.flag), Tone::Warn));
    }
    v
}

/// The top-right badge: replicas, then a delta status.
fn badge(c: &Component, status: &str) -> String {
    let replicas = if c.replicas > 1 { format!("×{}", c.replicas) } else { String::new() };
    [replicas.as_str(), status].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

pub(crate) fn node_size(c: &Component, status: &str) -> (f32, f32) {
    let b = badge(c, status);
    let head = text_w(&upper(&c.tag), 9.0, true) + text_w(&b, 9.0, true) + if c.tag.is_empty() || b.is_empty() { 0.0 } else { 16.0 };
    let lines = node_lines(c).iter().map(|(l, _)| text_w(l, 10.0, false)).fold(0.0, f32::max);
    let chips = c.artifacts.iter().map(|(n, v)| text_w(n, 11.0, false) + text_w(v, 9.0, false) + 28.0).fold(0.0, f32::max);
    let w = [head, text_w(&c.name, 12.5, true), lines, chips].into_iter().fold(0.0, f32::max) + 2.0 * PAD;
    let has_head = !c.tag.is_empty() || !b.is_empty();
    let h = 2.0 * PAD + if has_head { EYEBROW } else { 0.0 } + TITLE + node_lines(c).len() as f32 * LINE + c.artifacts.len() as f32 * (CHIP + CHIP_GAP);
    (w.max(140.0), h)
}

/// A node and its chips, drawn at `at`.
pub(crate) fn node_blocks(c: &Component, at: Rect, status: &str, removed: bool) -> Vec<Block> {
    let b = badge(c, status);
    let mut y = at.y + PAD;
    let mut runs = Vec::new();
    if !c.tag.is_empty() || !b.is_empty() {
        let inner = r(at.x + PAD, y, at.w - 2.0 * PAD, EYEBROW);
        if !c.tag.is_empty() {
            runs.push(run(inner, upper(&c.tag), 9.0, true, Align::Start, Tone::Weak));
        }
        if !b.is_empty() {
            runs.push(run(inner, b.clone(), 9.0, true, Align::End, if status.is_empty() { Tone::Weak } else { Tone::Warn }));
        }
        y += EYEBROW;
    }
    runs.push(run(r(at.x + PAD, y, at.w - 2.0 * PAD, TITLE), c.name.clone(), 12.5, true, Align::Middle, Tone::Strong));
    y += TITLE;
    for (l, tone) in node_lines(c) {
        runs.push(run(r(at.x + PAD, y, at.w - 2.0 * PAD, LINE), l, 10.0, false, Align::Middle, tone));
        y += LINE;
    }
    let mut words = vec![c.name.clone()];
    words.extend([&c.tag, &c.note].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()));
    if c.replicas > 1 {
        words.push(format!("{} replicas", c.replicas));
    }
    if !c.artifacts.is_empty() {
        words.push(format!("runs {}", c.artifacts.iter().map(|(n, v)| format!("{n} {v}").trim().to_owned()).collect::<Vec<_>>().join(", ")));
    }
    if !c.flag.is_empty() {
        words.push(format!("pain point: {}", c.flag));
    }
    for (on, w) in [(c.external, "external"), (c.focal, "focal"), (!status.is_empty(), status)] {
        if on {
            words.push(w.to_owned());
        }
    }
    let mut out = vec![Block { shape: Outline::Box, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: at, runs, depth: 0, dashed: c.external || removed, accent: c.focal, name: words.join(", ") }];
    for (i, (n, v)) in c.artifacts.iter().enumerate() {
        let chip = r(at.x + PAD, y + CHIP_GAP / 2.0 + i as f32 * (CHIP + CHIP_GAP), at.w - 2.0 * PAD, CHIP);
        let inner = r(chip.x + 8.0, chip.y, chip.w - 16.0, CHIP);
        out.push(Block {
            shape: Outline::Box,
            id: format!("{}/{i}", c.id), source: Source::Element(c.artifact_ids.get(i).filter(|a| !a.is_empty()).unwrap_or(&c.id).clone()),
            role: Role::Chip,
            rect: chip,
            runs: vec![run(inner, n.clone(), 11.0, false, Align::Start, Tone::Strong), run(inner, v.clone(), 9.0, false, Align::End, Tone::Weak)],
            depth: 1,
            dashed: false,
            accent: false,
            name: format!("{n} {v} on {}", c.name).replace("  ", " "),
        });
    }
    out
}

/// The width a scope's heading needs: its name as an eyebrow, then its note.
fn scope_min_w(s: &Scope) -> f32 {
    let note = if s.note.is_empty() { 0.0 } else { text_w(&s.note, 9.0, false) + 16.0 };
    text_w(&upper(&s.name), 9.0, true) + 8.0 + note + 24.0
}

/// A scope's frame: its name as an eyebrow at the top left, its note beside it.
pub(crate) fn scope_block(s: &Scope, at: Rect, depth: usize, dashed: bool) -> Block {
    let name_w = text_w(&upper(&s.name), 9.0, true) + 8.0;
    let mut runs = vec![run(r(at.x + 12.0, at.y + 8.0, name_w, EYEBROW), upper(&s.name), 9.0, true, Align::Start, Tone::Weak)];
    if !s.note.is_empty() {
        let x = at.x + 12.0 + name_w + 16.0;
        runs.push(run(r(x, at.y + 8.0, (at.x + at.w - 12.0 - x).max(0.0), EYEBROW), s.note.clone(), 9.0, false, Align::Start, Tone::Weak));
    }
    let what = if s.external { ", external" } else { "" };
    let focal = if s.focal { ", focal" } else { "" };
    let note = if s.note.is_empty() { String::new() } else { format!(", {}", s.note) };
    Block { shape: Outline::Box, id: s.id.clone(), source: Source::Element(s.id.clone()), role: Role::Scope, rect: at, runs, depth, dashed, accent: s.focal, name: format!("{}{note}{what}{focal}", s.name) }
}

// ---- Columns: architecture, current state, high level, deployment, the delta ----

/// Where a component or scope landed and in which column.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub(crate) rect: Rect,
    pub(crate) col: usize,
}

pub(crate) struct Grid {
    pub(crate) at: BTreeMap<String, Placed>,
    /// Each column's left and right.
    pub(crate) cols: Vec<(f32, f32)>,
    /// Each top-level scope's frame, by scope index.
    pub(crate) frames: Vec<(usize, Rect)>,
    /// The tallest group's bottom.
    pub(crate) bottom: f32,
}

/// Longest path along component-to-component links, a cycle in one rank (ADR-023).
fn ranks(l: &Landscape) -> BTreeMap<&str, usize> {
    let ids: Vec<&str> = l.components.iter().map(|c| c.id.as_str()).collect();
    let links: Vec<(&str, &str)> = l.links.iter().map(|k| (k.from.as_str(), k.to.as_str())).collect();
    digitalrust_view::graph_ranks(&ids, &links)
}

/// Groups left to right: each top-level scope with its members, and each unscoped component
/// alone (with `bars`, unscoped components are left out for bars). `by_flow` orders groups by
/// their members' lowest rank, else as declared; `split` puts a group's members in one column
/// per rank, else in one column. Columns are centred in the tallest group; `sizes` per id.
fn grid(l: &Landscape, by_flow: bool, split: bool, bars: bool, bordered: &dyn Fn(&Scope) -> bool, sizes: &BTreeMap<String, (f32, f32)>, gap: f32) -> Grid {
    let flow = ranks(l);
    let mut groups: Vec<(Option<usize>, Vec<&Component>)> = l.scopes.iter().enumerate().filter(|(_, s)| s.parent.is_none()).map(|(i, _)| (Some(i), Vec::new())).collect();
    for c in &l.components {
        match &c.scope {
            Some(s) => {
                if let Some(g) = groups.iter_mut().find(|g| g.0.is_some_and(|i| l.scopes[i].id == *s)) {
                    g.1.push(c);
                }
            }
            // Split (architecture, delta): the unscoped components are one group the layout engine
            // arranges; otherwise each stands alone.
            None if !bars && split => match groups.iter_mut().find(|g| g.0.is_none()) {
                Some(g) => g.1.push(c),
                None => groups.push((None, vec![c])),
            },
            None if !bars => groups.push((None, vec![c])),
            None => {}
        }
    }
    // A component no link touches says nothing about flow: it must not pull its zone to the
    // front (a newly created one would reorder the whole figure). It joins its group's last
    // column.
    let linked = |c: &Component| l.links.iter().any(|k| k.from == c.id || k.to == c.id);
    let rank: BTreeMap<&str, usize> = groups
        .iter()
        .flat_map(|(_, members)| {
            let last = members.iter().filter(|c| linked(c)).map(|c| flow[c.id.as_str()]).max().unwrap_or(0);
            let flow = &flow;
            members.iter().map(move |c| (c.id.as_str(), if linked(c) { flow[c.id.as_str()] } else { last }))
        })
        .collect();
    if by_flow {
        // By the mean rank of a group's linked members: one new element at the start of the
        // flow cannot swing a whole zone ahead of the others. Unlinked groups go last, in order.
        let mean = |g: &(Option<usize>, Vec<&Component>)| {
            let r: Vec<f32> = g.1.iter().filter(|c| linked(c)).map(|c| rank[c.id.as_str()] as f32).collect();
            if r.is_empty() { f32::INFINITY } else { r.iter().sum::<f32>() / r.len() as f32 }
        };
        groups.sort_by(|a, b| mean(a).total_cmp(&mean(b)));
    }
    let size = |id: &str| sizes.get(id).copied().unwrap_or((140.0, 60.0));
    // Each group's columns, members in declared order.
    let columns: Vec<Vec<Vec<&Component>>> = groups
        .iter()
        .map(|(scope, members)| {
            if !split {
                return if members.is_empty() { Vec::new() } else { vec![members.clone()] };
            }
            if scope.is_none() && members.len() > 1 {
                return engine_columns(members, l, &size);
            }
            let levels: BTreeSet<usize> = members.iter().map(|c| rank[c.id.as_str()]).collect();
            levels.iter().map(|lv| members.iter().filter(|c| rank[c.id.as_str()] == *lv).copied().collect()).collect()
        })
        .collect();
    let col_h = |col: &Vec<&Component>| col.iter().map(|c| size(&c.id).1).sum::<f32>() + ROW_GAP * col.len().saturating_sub(1) as f32;
    let inner_h = columns.iter().flatten().map(col_h).fold(60.0, f32::max);
    let mut g = Grid { at: BTreeMap::new(), cols: Vec::new(), frames: Vec::new(), bottom: SCOPE_TOP + inner_h + SCOPE_PAD };
    let mut x = 0.0;
    for ((scope, _), cols) in groups.iter().zip(&columns) {
        let framed = scope.is_some_and(|i| bordered(&l.scopes[i]));
        let start = x;
        x += if framed { SCOPE_PAD } else { 0.0 };
        if cols.is_empty() {
            x += 160.0 - if framed { 2.0 * SCOPE_PAD } else { 0.0 };
        }
        for (k, col) in cols.iter().enumerate() {
            if k > 0 {
                x += gap;
            }
            let w = col.iter().map(|c| size(&c.id).0).fold(0.0, f32::max);
            let mut y = SCOPE_TOP + (inner_h - col_h(col)) / 2.0;
            for c in col {
                let (cw, ch) = size(&c.id);
                g.at.insert(c.id.clone(), Placed { rect: r(x + (w - cw) / 2.0, y, cw, ch), col: g.cols.len() });
                y += ch + ROW_GAP;
            }
            g.cols.push((x, x + w));
            x += w;
        }
        x += if framed { SCOPE_PAD } else { 0.0 };
        // A frame at least as wide as its heading; its columns stay where they are.
        if let Some(i) = scope.filter(|_| framed) {
            x = x.max(start + scope_min_w(&l.scopes[i]));
        }
        if let Some(i) = scope {
            let frame = r(start, 0.0, x - start, g.bottom);
            g.frames.push((*i, frame));
            // A drawn zone is a link end too (a deployment's further hosting location), at its last column.
            if framed && !cols.is_empty() {
                g.at.insert(l.scopes[*i].id.clone(), Placed { rect: frame, col: g.cols.len() - 1 });
            }
        }
        x += gap;
    }
    g
}

/// The unscoped components as the layout engine places them (ADR-023): its ranks are the
/// columns and its crossing-reduced order is the order down each column. A group with no links
/// at all wraps into a near-square block instead of one tall column.
fn engine_columns<'a>(members: &[&'a Component], l: &Landscape, size: &dyn Fn(&str) -> (f32, f32)) -> Vec<Vec<&'a Component>> {
    use digitalrust_view::{GraphLayoutDirection, GraphLayoutEdge, GraphLayoutNode, GraphLayoutOptions, MAX_LAYOUT_NODE_EXTENT, MIN_LAYOUT_NODE_EXTENT};
    let extent = |v: f32| f64::from(v).clamp(MIN_LAYOUT_NODE_EXTENT, MAX_LAYOUT_NODE_EXTENT);
    let nodes: Vec<GraphLayoutNode> = members.iter().map(|c| GraphLayoutNode { id: c.id.clone(), width: extent(size(&c.id).0), height: extent(size(&c.id).1) }).collect();
    let inside = |id: &str| members.iter().any(|c| c.id == id);
    let edges: Vec<GraphLayoutEdge> = l.links.iter().filter(|k| inside(&k.from) && inside(&k.to)).map(|k| GraphLayoutEdge { source: k.from.clone(), target: k.to.clone(), ranks: true, label_width: 0.0 }).collect();
    // Wrapping a linked rank would make its links skip columns and route over the top, so only
    // a group without links wraps.
    let wrap = if edges.is_empty() { (members.len() as f64).sqrt().ceil().max(3.0) as usize } else { 0 };
    let options = GraphLayoutOptions { direction: GraphLayoutDirection::LeftToRight, margin: 0.0, rank_gap: 80.0, node_gap: 24.0, max_rank_size: wrap, ..GraphLayoutOptions::default() };
    let Ok(placed) = digitalrust_view::layout_graph_with(&nodes, &edges, &options) else {
        // Past the engine's limits: one column per component, as before.
        return members.iter().map(|c| vec![*c]).collect();
    };
    let mut cols: BTreeMap<u64, Vec<(f64, &'a Component)>> = BTreeMap::new();
    for c in members {
        if let Some(b) = placed.get(&c.id) {
            cols.entry(b.x().to_bits()).or_default().push((b.y(), *c));
        }
    }
    // f64 bits of non-negative x sort as the values do.
    cols.into_values()
        .map(|mut col| {
            col.sort_by(|a, b| a.0.total_cmp(&b.0));
            col.into_iter().map(|(_, c)| c).collect()
        })
        .collect()
}

/// Every link's wire. A link to the neighbouring column (either way) runs as a Z through the gap
/// between them; one within a column brackets out to its right; any other (skipping columns, or
/// backward past a neighbour) leaves and enters by the facing sides and runs over the top, in the
/// column gaps and its own lane above `ceiling`, `pad` outside the columns (clear of a zone's
/// heading and icon); with `pad` and both ends in the lower half it runs under the bottom instead,
/// so it does not cross the wires between those columns' middles. Several wires on one side of a
/// box fan out.
fn route(links: &[(&Link, String)], at: &BTreeMap<String, Placed>, cols: &[(f32, f32)], ceiling: f32, pad: f32, names: &dyn Fn(&str) -> String) -> Vec<Wire> {
    #[derive(Clone, Copy, PartialEq)]
    enum Way {
        Z,
        Bracket,
        Over,
    }
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Side {
        Left,
        Right,
    }
    let ways: Vec<Option<(Way, Placed, Placed)>> = links
        .iter()
        .map(|(k, _)| {
            let (a, b) = (*at.get(&k.from)?, *at.get(&k.to)?);
            Some((if b.col == a.col + 1 || a.col == b.col + 1 { Way::Z } else if a.col == b.col { Way::Bracket } else { Way::Over }, a, b))
        })
        .collect();
    let sides = |w: Way, a: &Placed, b: &Placed| match w {
        Way::Z if b.col < a.col => (Side::Left, Side::Right),
        Way::Z => (Side::Right, Side::Left),
        Way::Bracket => (Side::Right, Side::Right),
        Way::Over if b.col < a.col => (Side::Left, Side::Right),
        Way::Over => (Side::Right, Side::Left),
    };
    // Who attaches where: (box id, side) -> wires, ordered by where the other end is.
    // Each wire at a box's side: where its other end is, which wire, and whether it leaves here.
    type Attached = Vec<(f32, usize, bool)>;
    let mut ports: BTreeMap<(String, Side), Attached> = BTreeMap::new();
    for (i, w) in ways.iter().enumerate() {
        let Some((way, a, b)) = w else { continue };
        let (sa, sb) = sides(*way, a, b);
        ports.entry((links[i].0.from.clone(), sa)).or_default().push((b.rect.center().y, i, true));
        ports.entry((links[i].0.to.clone(), sb)).or_default().push((a.rect.center().y, i, false));
    }
    let mut port: BTreeMap<(usize, bool), Point> = BTreeMap::new();
    for ((id, side), mut list) in ports {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let rect = at[&id].rect;
        let n = list.len() as f32;
        for (j, (_, i, out)) in list.into_iter().enumerate() {
            let y = (rect.center().y + (j as f32 - (n - 1.0) / 2.0) * PORT).clamp(rect.y + 6.0, rect.y + rect.h - 6.0);
            port.insert((i, out), pt(if side == Side::Left { rect.x } else { rect.x + rect.w }, y));
        }
    }
    let (mut over, mut under, mut bracket): (usize, usize, BTreeMap<usize, usize>) = (0, 0, BTreeMap::new());
    let floor = at.values().map(|p| p.rect.y + p.rect.h).fold(0.0, f32::max);
    let mut wires = Vec::new();
    for (i, w) in ways.iter().enumerate() {
        let Some((way, a, b)) = w else { continue };
        let (k, label) = (links[i].0, &links[i].1);
        let (p, q) = (port[&(i, true)], port[&(i, false)]);
        let (points, centre, beside) = match way {
            Way::Z => {
                let gx = (cols[a.col.min(b.col)].1 + cols[a.col.max(b.col)].0) / 2.0;
                (vec![p, pt(gx, p.y), pt(gx, q.y), q], pt(gx, p.y), false)
            }
            Way::Bracket => {
                let lane = bracket.entry(a.col).or_insert(0);
                let x = cols[a.col].1 + 16.0 + *lane as f32 * 10.0;
                *lane += 1;
                (vec![p, pt(x, p.y), pt(x, q.y), q], pt(x, (p.y + q.y) / 2.0), true)
            }
            Way::Over => {
                let low = pad > 0.0 && p.y > floor / 2.0 && q.y > floor / 2.0;
                let lane = if low { &mut under } else { &mut over };
                *lane += 1;
                let y = if low { floor + *lane as f32 * (LANE + LABEL_H) } else { ceiling - *lane as f32 * (LANE + LABEL_H) };
                // Close to the column edge: a label pill in a gap starts at least 16 points out.
                let off = (2.0 + *lane as f32 * 4.0).min(14.0);
                // `pad` past the column edge; a zone end's port is already outside its column, so start from it.
                let (xa, xb) = if b.col < a.col { ((cols[a.col].0 - pad).min(p.x) - off, (cols[b.col].1 + pad).max(q.x) + off) } else { ((cols[a.col].1 + pad).max(p.x) + off, (cols[b.col].0 - pad).min(q.x) - off) };
                (vec![p, pt(xa, p.y), pt(xa, y), pt(xb, y), pt(xb, q.y), q], pt((xa + xb) / 2.0, y), false)
            }
        };
        wires.push(wire(k, label, points, centre, if beside { 1.0 } else { 0.0 }, names));
    }
    wires
}

/// A label `w` wide centred on `centre` (`beside` > 0: right of it, < 0: left).
fn label_at(centre: Point, beside: f32, w: f32) -> Rect {
    let x = if beside > 0.0 { centre.x + 4.0 } else if beside < 0.0 { centre.x - 4.0 - w } else { centre.x - w / 2.0 };
    r(x, centre.y - LABEL_H / 2.0, w, LABEL_H)
}

/// `k`'s wire along `points`, its label centred on `centre` (`beside` > 0: right of it, < 0: left).
fn wire(k: &Link, label: &str, mut points: Vec<Point>, centre: Point, beside: f32, names: &dyn Fn(&str) -> String) -> Wire {
    points.dedup_by(|x, y| (x.x - y.x).abs() < 0.01 && (x.y - y.y).abs() < 0.01);
    let says = if label.is_empty() { String::new() } else { format!(": {label}") };
    let label = (!label.is_empty()).then(|| run(label_at(centre, beside, label_w(label)), label.to_owned(), 9.0, k.focal, Align::Middle, Tone::Strong));
    let manner = if k.dashed { ", dashed" } else { "" };
    let focal = if k.focal { ", focal" } else { "" };
    Wire { id: k.id.clone(), source: Source::Relationship(k.id.clone()), points, dashed: k.dashed, accent: k.focal, label, name: format!("{} to {}{says}{manner}{focal}", names(&k.from), names(&k.to)), head: Head::Arrow }
}

/// Do the orthogonal segments a–b and c–d lie on one line and share more than half a point of it?
pub(crate) fn along(a: Point, b: Point, c: Point, d: Point) -> bool {
    let len = |p: f32, q: f32, s: f32, t: f32| p.max(q).min(s.max(t)) - p.min(q).max(s.min(t));
    let (v, h) = (|p: Point, q: Point| (p.x - q.x).abs() < 0.01, |p: Point, q: Point| (p.y - q.y).abs() < 0.01);
    (v(a, b) && v(c, d) && (a.x - c.x).abs() < 0.5 && len(a.y, b.y, c.y, d.y) > 0.5) || (h(a, b) && h(c, d) && (a.y - c.y).abs() < 0.5 && len(a.x, b.x, c.x, d.x) > 0.5)
}

/// The wires `route` cannot draw because an end is a cross-cutting bar (ADR-023: every link is
/// drawn). A box drops to the top bar at its column: straight down from the lowest box, else out
/// of its bottom and down beside its column. A lower bar is met on its outer side, past the top
/// bar. Bar to bar brackets out to the right. A link with an end drawn as neither is noted.
/// `drawn` are the figure's other wires and `blocks` its boxes and frames: a box's port and lane
/// move on until the wire shares no end, stretch of line or label with them or an earlier bar
/// wire, and its label goes on the first stretch of its own where it covers no wire, box or frame line.
pub(crate) fn bar_wires(links: &[(&Link, String)], g: &Grid, bars: &[(&str, Rect)], drawn: &[Wire], blocks: &[Block], names: &dyn Fn(&str) -> String, notes: &mut Vec<String>) -> Vec<Wire> {
    let bar = |id: &str| bars.iter().find(|(b, _)| *b == id).map(|(_, at)| *at);
    let mut wires = Vec::new();
    let mut out = 0usize;
    // What is on the page so far: every stretch of wire, every wire end and every label.
    let mut segs: Vec<(Point, Point)> = drawn.iter().flat_map(|w| w.points.windows(2).map(|s| (s[0], s[1]))).collect();
    let mut ends: Vec<Point> = drawn.iter().flat_map(|w| w.points.first().into_iter().chain(w.points.last())).copied().collect();
    let mut pills: Vec<Rect> = drawn.iter().filter_map(|w| w.label.as_ref().map(|l| l.rect)).collect();
    let meets = |a: &Rect, b: &Rect| a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01 && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01;
    // From box `p` down to bar `b`, out of its bottom `i` ports right of its middle (10 points
    // apart) and, unless it is the lowest box, down lane `li` beside its column (4 points apart):
    // the points, the label's centre and side.
    let down = |p: &Placed, b: Rect, out: usize, i: usize, li: usize| {
        let (n, top) = (p.rect, bars[0].1);
        let x0 = n.center().x + i as f32 * 10.0;
        let lowest = g.at.values().all(|o| o.col != p.col || o.rect.y + o.rect.h <= n.y + n.h + 0.01);
        let mut v = vec![pt(x0, n.y + n.h)];
        let x = if lowest {
            x0
        } else {
            // An outer lane steps out higher, so wires from one box nest without crossing.
            let y = n.y + n.h + ROW_GAP / 2.0 - li as f32 * 4.0;
            // Past an arrowhead (7 points) at the column edge, short of a gap's label pill (16).
            let x = g.cols[p.col].1 + 12.0 + li as f32 * 4.0;
            v.extend([pt(x0, y), pt(x, y)]);
            x
        };
        let from = v.last().unwrap().y;
        if b == top {
            v.push(pt(x, b.y));
            return (v, pt(x, (from + b.y) / 2.0), 1.0);
        }
        // Under the grid, clear of the top bar, then down its outer side; each lane its own port.
        let y = g.bottom + 4.0 + (out % 3) as f32 * 4.0;
        let left = x < top.center().x;
        let xo = if left { top.x - 16.0 - out as f32 * 10.0 } else { top.x + top.w + 16.0 + out as f32 * 10.0 };
        let cy = b.center().y + (out % 3) as f32 * 8.0 - 8.0;
        v.extend([pt(x, y), pt(xo, y), pt(xo, cy), pt(if left { b.x } else { b.x + b.w }, cy)]);
        (v, pt(xo, (y + cy) / 2.0), if left { -1.0 } else { 1.0 })
    };
    for (k, label) in links {
        if g.at.contains_key(&k.from) && g.at.contains_key(&k.to) {
            continue;
        }
        let free = |v: &[Point]| {
            let tips = [v[0], v[v.len() - 1]];
            v.windows(2).all(|s| segs.iter().all(|t| !along(s[0], s[1], t.0, t.1)) && pills.iter().all(|q| !crate::kit::hits(s[0], s[1], q)))
                && ends.iter().all(|e| tips.iter().all(|p| (p.x - e.x).abs() >= 0.5 || (p.y - e.y).abs() >= 0.5))
        };
        // The first port and lane that keep the wire clear, else the first.
        let mut search = |p: &Placed, b: Rect| {
            let found = (0..6).flat_map(|i| (0..6).map(move |li| (i, li))).map(|(i, li)| down(p, b, out, i, li)).find(|c| free(&c.0)).unwrap_or_else(|| down(p, b, out, 0, 0));
            out += usize::from(b != bars[0].1);
            found
        };
        let (points, centre, beside) = match (bar(&k.from), bar(&k.to), g.at.get(&k.from), g.at.get(&k.to)) {
            (Some(a), Some(b), ..) => {
                let x = a.x + a.w + 16.0 + out as f32 * 10.0;
                let dy = (out % 3) as f32 * 8.0 - 8.0;
                out += 1;
                // A bar's link to itself leaves above its middle and returns below.
                let d = if a == b { 9.0 } else { 0.0 };
                let (ya, yb) = (a.center().y + dy - d, b.center().y + dy + d);
                (vec![pt(a.x + a.w, ya), pt(x, ya), pt(x, yb), pt(b.x + b.w, yb)], pt(x, (ya + yb) / 2.0), 1.0)
            }
            (None, Some(b), Some(p), _) => search(p, b),
            (Some(a), None, _, Some(p)) => {
                let (mut v, c, s) = search(p, a);
                v.reverse();
                (v, c, s)
            }
            _ => {
                notes.push(format!("{} to {} ({}) is not drawn: an end is not a box or bar here.", names(&k.from), names(&k.to), k.id));
                continue;
            }
        };
        // The label where it was meant to go if that is clear, else on the middle of the first
        // stretch of its own wire long enough to carry it, on the line or either side of it.
        let w = label_w(label);
        let clear = |at: &Rect| {
            blocks.iter().all(|b| !meets(at, &b.rect) || b.role == Role::Scope && at.x > b.rect.x + 1.0 && at.y > b.rect.y + 1.0 && at.x + at.w < b.rect.x + b.rect.w - 1.0 && at.y + at.h < b.rect.y + b.rect.h - 1.0)
                && segs.iter().all(|s| !crate::kit::hits(s.0, s.1, at))
                && pills.iter().all(|q| !meets(at, q))
        };
        let stretches = points.windows(2).filter(|s| (s[0].x - s[1].x).abs().max((s[0].y - s[1].y).abs()) >= if s[0].x == s[1].x { LABEL_H } else { w } + 8.0);
        let mids = stretches.flat_map(|s| [0.0, 1.0, -1.0].map(|side| (pt((s[0].x + s[1].x) / 2.0, (s[0].y + s[1].y) / 2.0), side)));
        let (centre, beside) = if label.is_empty() { (centre, beside) } else { std::iter::once((centre, beside)).chain(mids).find(|(c, s)| clear(&label_at(*c, *s, w))).unwrap_or((centre, beside)) };
        let made = wire(k, label, points, centre, beside, names);
        segs.extend(made.points.windows(2).map(|s| (s[0], s[1])));
        ends.extend([made.points[0], made.points[made.points.len() - 1]]);
        pills.extend(made.label.as_ref().map(|l| l.rect));
        wires.push(made);
    }
    wires
}

/// The gap between columns: room for the widest label, and at least 64 points.
fn gap_for<'a>(labels: impl Iterator<Item = &'a str>) -> f32 {
    labels.map(|t| label_w(t) + 32.0).fold(64.0, f32::max)
}

fn sizes(l: &Landscape, status: &dyn Fn(&str) -> String) -> BTreeMap<String, (f32, f32)> {
    l.components.iter().map(|c| (c.id.clone(), node_size(c, &status(&c.id)))).collect()
}

/// Full-width bars under everything: the unscoped components of a current state or a high level.
pub(crate) fn bars(l: &Landscape, x: f32, w: f32, mut y: f32, out: &mut Vec<Block>) {
    for c in l.components.iter().filter(|c| c.scope.is_none()) {
        y += 16.0;
        let at = r(x, y, w, 40.0);
        let inner = r(x + 16.0, y, w - 32.0, 40.0);
        let mut runs = vec![run(inner, c.name.clone(), 12.0, true, Align::Start, Tone::Strong)];
        if !c.note.is_empty() {
            runs.push(run(inner, c.note.clone(), 10.0, false, Align::End, Tone::Weak));
        }
        out.push(Block { shape: Outline::Box, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Band, rect: at, runs, depth: 1, dashed: c.external, accent: c.focal, name: format!("{}, cross-cutting{}", c.name, if c.note.is_empty() { String::new() } else { format!(", {}", c.note) }) });
        y += 40.0;
    }
}

pub(crate) fn budget(notes: &mut Vec<String>, what: &str, have: usize, max: usize, then: &str) {
    if have > max {
        notes.push(format!("{have} {what}, over the {max} this diagram reads well with; {then}."));
    }
}

/// `l` laid out as `n`, with the scopes, components and links whose ids are in `focal` drawn in
/// the accent (ADR-023: emphasis belongs to the view; the host's snapshot carries none). Ids
/// not in `l` are ignored.
pub fn figure_with(n: Notation, l: &Landscape, focal: &BTreeSet<String>) -> Result<Figure, String> {
    let mut l = l.clone();
    for s in &mut l.scopes {
        s.focal |= focal.contains(&s.id);
    }
    for c in &mut l.components {
        c.focal |= focal.contains(&c.id);
    }
    for k in &mut l.links {
        k.focal |= focal.contains(&k.id);
    }
    figure(n, &l)
}

/// `l` laid out as `n`. The host's snapshot is checked first. [`Notation::Delta`] compares
/// two snapshots, so here it draws `l` as it stands; use [`delta`].
pub fn figure(n: Notation, l: &Landscape) -> Result<Figure, String> {
    l.check()?;
    let mut f = match n {
        Notation::Architecture | Notation::Delta => columns(n, l),
        Notation::CurrentState | Notation::HighLevel | Notation::Deployment => columns(n, l),
        Notation::Nested => nested(l),
        Notation::Layers => layers(l),
        Notation::Medallion => medallion(l),
        Notation::Integration => crate::models::integration(l),
        Notation::Sbgn => crate::models::sbgn(l)?,
        Notation::StockFlow => crate::models::stock_flow(l)?,
        _ => return Err(format!("a {} is not drawn from a landscape", n.word())),
    };
    let mut notes = Vec::new();
    let top = || l.scopes.iter().filter(|s| s.parent.is_none()).count();
    match n {
        Notation::Architecture | Notation::Delta => {
            budget(&mut notes, "zones", top(), 3, "use a swimlane, or split the diagram");
            budget(&mut notes, "components", l.components.len(), 8, "split it by subsystem");
        }
        Notation::CurrentState => {
            budget(&mut notes, "zones", top(), 4, "group the phases more coarsely");
            for s in &l.scopes {
                budget(&mut notes, &format!("components in {}", s.name), l.components.iter().filter(|c| c.scope.as_deref() == Some(&s.id)).count(), 5, "show the ones that carry the story");
            }
            budget(&mut notes, "cross-cutting bars", l.components.iter().filter(|c| c.scope.is_none()).count(), 3, "keep the concerns that matter");
        }
        Notation::HighLevel => {
            budget(&mut notes, "phases", top(), 6, "merge neighbouring phases");
            for c in &l.components {
                budget(&mut notes, &format!("connections out of {}", c.name), l.links.iter().filter(|k| k.from == c.id).count(), 3, "make it an explicit hub");
            }
        }
        Notation::Deployment => {
            budget(&mut notes, "zones", top(), 3, "draw one deployment diagram per environment");
            budget(&mut notes, "infrastructure nodes", l.components.len(), 6, "draw one deployment diagram per environment");
            budget(&mut notes, "artifacts", l.components.iter().map(|c| c.artifacts.len()).sum(), 9, "draw one deployment diagram per environment");
            budget(&mut notes, "network paths", l.links.len(), 8, "draw one deployment diagram per environment");
        }
        Notation::Nested => {
            let depth = l.scopes.iter().map(|s| std::iter::successors(Some(s), |s| s.parent.as_deref().and_then(|p| l.scope(p))).count()).max().unwrap_or(0);
            budget(&mut notes, "levels", depth, 6, "information disappears inward; split it");
            if !l.links.is_empty() {
                notes.push(format!("{} links are not drawn: containment is the claim here; draw them as an architecture.", l.links.len()));
            }
        }
        Notation::Layers => {
            budget(&mut notes, "layers", top(), 6, "merge layers or split the stack");
            if l.components.len() + l.links.len() > 0 {
                notes.push("components and links are not drawn: a layer stack shows layers only.".into());
            }
        }
        Notation::Integration => {
            let side = |id: &str| l.components.iter().filter(|c| c.scope.as_deref() == Some(id)).count();
            budget(&mut notes, "sources", side("sources"), 6, "group the sources by protocol");
            budget(&mut notes, "consumers", side("consumers"), 6, "group the consumers by surface");
        }
        Notation::Sbgn => {
            let kind = |k: &str| l.components.iter().filter(|c| c.kind == k).count();
            budget(&mut notes, "species", kind("macromolecule") + kind("simple chemical"), 7, "split the map into an overview and one family");
            budget(&mut notes, "processes", kind("process"), 6, "split the map into an overview and one family");
            budget(&mut notes, "compartments", l.scopes.len(), 1, "draw one map per compartment");
            budget(&mut notes, "arcs", l.links.len(), 16, "split the map into an overview and one family");
        }
        Notation::StockFlow => {
            let kind = |k: &str| l.components.iter().filter(|c| c.kind == k).count();
            budget(&mut notes, "stocks", kind("stock"), 8, "split the model by sector");
            budget(&mut notes, "flows", kind("flow"), 12, "split the model by sector");
            budget(&mut notes, "sectors", l.scopes.len(), 1, "draw one diagram per sector");
            budget(&mut notes, "links", l.links.len(), 24, "split the model by sector");
        }
        Notation::Medallion => {
            budget(&mut notes, "tiers", top(), 6, "merge tiers");
            if !l.components.is_empty() {
                notes.push(format!("{} components are not drawn: a medallion shows tiers and promotions.", l.components.len()));
            }
        }
        _ => {}
    }
    // A focal node and the edges into it read as one accent group, except in a nested or layer stack.
    let one = matches!(n, Notation::Nested | Notation::Layers);
    budget(&mut notes, "accent elements", l.accents(), if one { 1 } else { 2 }, "keep the accent for the point that matters");
    f.notes.extend(notes);
    Ok(f)
}

pub(crate) fn finish(n: Notation, title: &str, blocks: Vec<Block>, wires: Vec<Wire>, legend: Vec<(Swatch, String)>) -> Figure {
    let mut bounds: Option<Rect> = None;
    let mut add = |x: Rect| bounds = Some(bounds.map_or(x, |b| union(b, x)));
    for b in &blocks {
        add(b.rect);
    }
    for w in &wires {
        for p in &w.points {
            add(r(p.x, p.y, 0.0, 0.0));
        }
        if let Some(l) = &w.label {
            add(l.rect);
        }
    }
    Figure { notation: n, title: title.to_owned(), blocks, wires, legend, notes: Vec::new(), bounds: bounds.unwrap_or_default(), types: Vec::new(), decorations: Vec::new(), reach: BTreeMap::new(), ink: BTreeMap::new(), details: Vec::new() }
}

/// The legend entries a figure uses, from its notation's vocabulary.
fn legend_for(n: Notation, blocks: &[Block], wires: &[Wire]) -> Vec<(Swatch, String)> {
    let words: [(&str, &str, &str, &str, &str); 8] = [
        ("request or data flow", "async, optional or return flow", "focal", "external system", "zone or trust boundary"),
        ("hand-off", "external or manual hand-off", "bottleneck or pain point", "outside our scope", ""),
        ("data flow", "query or read-back", "focal store", "external sources", "the cluster"),
        ("network path", "async or replication path", "single point of failure or newly introduced", "external", "zone: an environment or network boundary"),
        ("", "", "the innermost focus", "", "scope"),
        ("", "", "the layer under discussion", "", ""),
        ("", "", "", "", ""),
        ("promotion", "lifecycle", "focal tier", "cold tier", ""),
    ];
    let (line, dashed, accent, outside, scope) = Notation::ALL.iter().position(|x| *x == n).and_then(|i| words.get(i)).copied().unwrap_or(("", "", "", "", ""));
    let mut v = Vec::new();
    let mut add = |on: bool, s: Swatch, w: &str| {
        if on && !w.is_empty() {
            v.push((s, w.to_owned()));
        }
    };
    add(wires.iter().any(|w| !w.dashed && !w.accent), Swatch::Line, line);
    add(wires.iter().any(|w| w.dashed), Swatch::Dashed, dashed);
    add(blocks.iter().any(|b| b.accent) || wires.iter().any(|w| w.accent), Swatch::AccentBox, accent);
    add(blocks.iter().any(|b| b.dashed && b.role != Role::Scope), Swatch::DashedBox, outside);
    // In a high level only the external sources zone is dashed; the cluster is solid.
    add(blocks.iter().any(|b| b.role == Role::Scope && b.dashed), Swatch::DashedBox, if n == Notation::HighLevel { outside } else { scope });
    add(blocks.iter().any(|b| b.role == Role::Scope && !b.dashed), Swatch::Box, scope);
    v
}

fn columns(n: Notation, l: &Landscape) -> Figure {
    // A high level with no phases has nothing to be cross-cutting over: its components and
    // their connections are laid out as an architecture's unscoped ones (ADR-023).
    let plain = n == Notation::HighLevel && l.scopes.is_empty();
    let gap = gap_for(l.links.iter().map(|k| k.label.as_str()));
    let sz = sizes(l, &|_| String::new());
    let bordered: &dyn Fn(&Scope) -> bool = match n {
        Notation::HighLevel => &|s: &Scope| s.external,
        _ => &|_: &Scope| true,
    };
    let (by_flow, split, with_bars) = match n {
        _ if plain => (true, true, false),
        Notation::Architecture | Notation::Delta => (true, true, false),
        Notation::Deployment => (false, false, false),
        _ => (false, false, true),
    };
    let g = grid(l, by_flow, split, with_bars, bordered, &sz, gap);
    let mut blocks = Vec::new();
    let (zones_dashed, banner) = match n {
        _ if plain => (false, false),
        Notation::Architecture | Notation::Delta | Notation::Deployment => (true, false),
        Notation::HighLevel => (false, true),
        _ => (false, false),
    };
    let mut ceiling = 0.0;
    if banner {
        // The phase banner over the columns, and the cluster around every in-house phase.
        for (i, at) in &g.frames {
            let s = &l.scopes[*i];
            blocks.push(Block {
                shape: Outline::Box,
                id: format!("{}/phase", s.id), source: Source::Element(s.id.clone()),
                role: Role::Band,
                rect: r(at.x, -44.0, at.w, 28.0),
                runs: vec![run(r(at.x + 8.0, -44.0, at.w - 16.0, 28.0), upper(&s.name), 9.5, true, Align::Middle, Tone::Strong)],
                depth: 1,
                dashed: false,
                accent: s.focal,
                name: format!("Phase {}", s.name),
            });
        }
        let inside: Vec<Rect> = g.frames.iter().filter(|(i, _)| !l.scopes[*i].external).map(|(_, at)| *at).collect();
        if let Some(first) = inside.first() {
            let all = inside.iter().fold(*first, |a, b| union(a, *b));
            let at = r(all.x - 16.0, all.y, all.w + 32.0, all.h);
            let name = if l.axis.is_empty() { "Cluster".to_owned() } else { l.axis.clone() };
            blocks.push(Block { source: Source::ViewOnly, ..scope_block(&Scope { id: "cluster".into(), name, ..Scope::default() }, at, 0, false) });
        }
        ceiling = -44.0;
    }
    for (i, at) in &g.frames {
        let s = &l.scopes[*i];
        if bordered(s) {
            blocks.push(scope_block(s, *at, 1, zones_dashed || s.external));
        }
    }
    for c in &l.components {
        if let Some(p) = g.at.get(&c.id) {
            blocks.extend(node_blocks(c, p.rect, "", false));
        }
    }
    if with_bars {
        let all = blocks.iter().fold(r(0.0, 0.0, 0.0, g.bottom), |a, b| union(a, b.rect));
        bars(l, all.x, all.w, g.bottom, &mut blocks);
    }
    let links: Vec<(&Link, String)> = l.links.iter().map(|k| (k, k.label.clone())).collect();
    // A deployment's zones are all framed: its over-the-top wires climb outside them.
    let pad = if n == Notation::Deployment { SCOPE_PAD } else { 0.0 };
    let mut wires = route(&links, &g.at, &g.cols, ceiling, pad, &|id| l.name(id));
    let bar_at: Vec<(&str, Rect)> = blocks.iter().filter(|b| b.role == Role::Band && l.component(&b.id).is_some()).map(|b| (b.id.as_str(), b.rect)).collect();
    let mut notes = Vec::new();
    let more = bar_wires(&links, &g, &bar_at, &wires, &blocks, &|id| l.name(id), &mut notes);
    wires.extend(more);
    let legend = legend_for(n, &blocks, &wires);
    Figure { notes, ..finish(n, &l.title, blocks, wires, legend) }
}

// ---- Nested ----

fn nested(l: &Landscape) -> Figure {
    let mut blocks = Vec::new();
    // Lays out `s`'s content at (x, y), at least `min_w` wide: its scopes, then its components, in a grid
    // whose column count makes the scope's frame fit a NESTED_ASPECT canvas at the largest zoom.
    // Every element of one level takes the width of the widest (owner rule).
    fn place(l: &Landscape, s: &Scope, x: f32, y: f32, depth: usize, min_w: f32, out: &mut Vec<Block>) -> Rect {
        let at = out.len();
        out.push(Block { shape: Outline::Box, id: String::new(), source: Source::ViewOnly, role: Role::Scope, rect: Rect::default(), runs: Vec::new(), depth, dashed: false, accent: false, name: String::new() });
        let top = SCOPE_TOP;
        let scopes: Vec<&Scope> = l.scopes.iter().filter(|c| c.parent.as_deref() == Some(&s.id)).collect();
        let parts: Vec<&Component> = l.components.iter().filter(|c| c.scope.as_deref() == Some(&s.id)).collect();
        let sizes = measure(l, &scopes, &parts, depth + 1);
        let widest = sizes.iter().map(|z| z.0).fold(0.0, f32::max);
        let n = sizes.len();
        // Each row's height for `cols` columns.
        let rows = |cols: usize| sizes.chunks(cols).map(|row| row.iter().map(|z| z.1).fold(0.0, f32::max)).collect::<Vec<f32>>();
        // The frame for `cols` columns, before `min_w`: the choice ignores it so a dry run and the real one agree.
        let frame = |cols: usize| {
            let k = cols.min(n) as f32;
            let rows = rows(cols);
            let w = k * widest + 16.0 * (k - 1.0).max(0.0);
            let h = rows.iter().sum::<f32>() + 16.0 * (rows.len() as f32 - 1.0).max(0.0);
            ((w + 2.0 * SCOPE_PAD).max(scope_min_w(s)).max(160.0), (h + top + SCOPE_PAD).max(SCOPE_TOP + 16.0))
        };
        // The zoom a frame fits the canvas at goes as 1 / max(w, h * aspect); ties keep fewer columns.
        let cost = |cols: usize| {
            let (w, h) = frame(cols);
            w.max(h * NESTED_ASPECT)
        };
        let cols = (1..=n.max(1)).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(1);
        let mut row_y = y + top;
        for (row, height) in rows(cols).into_iter().enumerate() {
            for i in row * cols..((row + 1) * cols).min(n) {
                let cx = x + SCOPE_PAD + (i - row * cols) as f32 * (widest + 16.0);
                match scopes.get(i) {
                    Some(child) => {
                        place(l, child, cx, row_y, depth + 1, widest, out);
                    }
                    None => out.extend(node_blocks(parts[i - scopes.len()], r(cx, row_y, widest, sizes[i].1), "", false)),
                }
            }
            row_y += height + 16.0;
        }
        let (w, h) = frame(cols);
        let rect = r(x, y, w.max(min_w), h);
        out[at] = scope_block(s, rect, depth, s.external);
        rect
    }
    // One level's natural sizes, scopes (measured by a dry run) then components.
    // shortcut: each level is measured once per ancestor, so cost doubles with depth; memoise if views nest past ~10 levels.
    fn measure(l: &Landscape, scopes: &[&Scope], parts: &[&Component], depth: usize) -> Vec<(f32, f32)> {
        let s = scopes.iter().map(|c| place(l, c, 0.0, 0.0, depth, 0.0, &mut Vec::new())).map(|r| (r.w, r.h));
        s.chain(parts.iter().map(|c| node_size(c, ""))).collect()
    }
    let roots: Vec<&Scope> = l.scopes.iter().filter(|s| s.parent.is_none()).collect();
    let widest = measure(l, &roots, &[], 0).iter().map(|z| z.0).fold(0.0, f32::max);
    let mut x = 0.0;
    for s in roots {
        let got = place(l, s, x, 0.0, 0, widest, &mut blocks);
        x += got.w + 32.0;
    }
    let mut y_free = 0.0;
    for c in l.components.iter().filter(|c| c.scope.is_none()) {
        let size = node_size(c, "");
        blocks.extend(node_blocks(c, r(x, y_free, size.0, size.1), "", false));
        y_free += size.1 + 16.0;
    }
    let legend = legend_for(Notation::Nested, &blocks, &[]);
    finish(Notation::Nested, &l.title, blocks, Vec::new(), legend)
}

// ---- Layer stack ----

fn layers(l: &Landscape) -> Figure {
    let top: Vec<&Scope> = l.scopes.iter().filter(|s| s.parent.is_none()).collect();
    let tag_w = top.iter().map(|s| text_w(&upper(&s.tag), 9.0, true)).fold(0.0, f32::max) + 24.0;
    let name_w = top.iter().map(|s| text_w(&s.name, 14.0, true)).fold(0.0, f32::max) + 24.0;
    let note_w = top.iter().map(|s| text_w(&s.note, 10.0, false)).fold(0.0, f32::max) + 16.0;
    let w = (tag_w + name_w + note_w + 32.0).max(520.0);
    let h = 60.0;
    let x = 0.0;
    let mut blocks = Vec::new();
    for (i, s) in top.iter().enumerate() {
        let y = i as f32 * h;
        let at = r(x, y, w, h);
        let mut runs = vec![run(r(x + 16.0, y, tag_w, h), upper(&s.tag), 9.0, true, Align::Start, Tone::Weak), run(r(x + 16.0 + tag_w, y, name_w, h), s.name.clone(), 14.0, true, Align::Start, Tone::Strong)];
        if !s.note.is_empty() {
            runs.push(run(r(x + w - 16.0 - note_w, y, note_w, h), s.note.clone(), 10.0, false, Align::End, Tone::Weak));
        }
        let mut name = format!("Layer {} of {}", i + 1, top.len());
        for part in [&s.tag, &s.name, &s.note] {
            if !part.is_empty() {
                let _ = write!(name, ", {part}");
            }
        }
        if s.focal {
            name.push_str(", focal");
        }
        blocks.push(Block { shape: Outline::Box, id: s.id.clone(), source: Source::Element(s.id.clone()), role: Role::Band, rect: at, runs, depth: i % 2, dashed: s.external, accent: s.focal, name });
    }
    let mut wires = Vec::new();
    if !l.axis.is_empty() && !top.is_empty() {
        let (lo, hi) = (pt(x - 24.0, top.len() as f32 * h - 8.0), pt(x - 24.0, 8.0));
        let down = l.axis.contains('↓');
        let points = if down { vec![hi, lo] } else { vec![lo, hi] };
        let lw = label_w(&l.axis);
        let label = run(r(x - 24.0 - lw / 2.0, -26.0, lw, LABEL_H), l.axis.clone(), 9.0, true, Align::Middle, Tone::Weak);
        wires.push(Wire { id: "axis".into(), source: Source::ViewOnly, points, dashed: false, accent: false, label: Some(label), name: format!("Direction: {}", l.axis), head: Head::Arrow });
    }
    let legend = legend_for(Notation::Layers, &blocks, &[]);
    finish(Notation::Layers, &l.title, blocks, wires, legend)
}

// ---- Medallion ----

fn medallion(l: &Landscape) -> Figure {
    let tiers: Vec<&Scope> = l.scopes.iter().filter(|s| s.parent.is_none()).collect();
    let tier_w = tiers.iter().flat_map(|s| s.facts.iter().map(|(_, v)| text_w(v, 10.5, false)).chain([text_w(&s.name, 13.0, true), text_w(&s.tag, 9.0, false)])).fold(0.0, f32::max).max(148.0) + 2.0 * PAD;
    let facts = tiers.iter().map(|s| s.facts.len()).max().unwrap_or(0);
    let head = 48.0;
    let h = head + facts as f32 * 34.0 + PAD;
    let promotions: Vec<&Link> = l.links.iter().filter(|k| l.scope(&k.from).is_some() && l.scope(&k.to).is_some()).collect();
    let gap = gap_for(promotions.iter().map(|k| k.label.as_str()));
    let mut blocks = Vec::new();
    let mut at = BTreeMap::new();
    let mut cols = Vec::new();
    for (i, s) in tiers.iter().enumerate() {
        let x = i as f32 * (tier_w + gap);
        let card = r(x, 0.0, tier_w, h);
        let inner = |y: f32, hh: f32| r(x + PAD, y, tier_w - 2.0 * PAD, hh);
        let mut runs = vec![run(inner(8.0, 20.0), s.name.clone(), 13.0, true, Align::Start, Tone::Strong)];
        if !s.tag.is_empty() {
            runs.push(run(inner(26.0, 14.0), s.tag.clone(), 9.0, false, Align::Start, Tone::Weak));
        }
        for (k, (label, value)) in s.facts.iter().enumerate() {
            let y = head + k as f32 * 34.0;
            runs.push(run(inner(y, 14.0), upper(label), 8.0, true, Align::Start, Tone::Weak));
            runs.push(run(inner(y + 14.0, 16.0), value.clone(), 10.5, false, Align::Start, Tone::Strong));
        }
        let facts: Vec<String> = s.facts.iter().map(|(a, b)| format!("{a}: {b}")).collect();
        let kind = if s.focal { ", focal" } else if s.external { ", cold" } else { "" };
        blocks.push(Block { shape: Outline::Box, id: s.id.clone(), source: Source::Element(s.id.clone()), role: Role::Band, rect: card, runs, depth: 0, dashed: s.external, accent: s.focal, name: format!("Tier {} of {}, {}{}{kind}, {}", i + 1, tiers.len(), s.name, if s.tag.is_empty() { String::new() } else { format!(" ({})", s.tag) }, facts.join("; ")) });
        // Promotions attach just under the header band.
        at.insert(s.id.clone(), Placed { rect: r(x, head - 12.0, tier_w, 24.0), col: i });
        cols.push((x, x + tier_w));
    }
    let links: Vec<(&Link, String)> = promotions.iter().map(|k| (*k, k.label.clone())).collect();
    let wires = route(&links, &at, &cols, 0.0, 0.0, &|id| l.name(id));
    let legend = legend_for(Notation::Medallion, &blocks, &wires);
    finish(Notation::Medallion, &l.title, blocks, wires, legend)
}

// ---- Architecture delta ----

/// What happened to one object between the two snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The component's or link's id. One id may have several entries: changed and moved.
    pub id: String,
    /// "ADDED", "REMOVED", "CHANGED", "MOVED" or "REWIRED".
    pub change: &'static str,
    /// Its name and what differs, in words.
    pub text: String,
}

fn symbol(change: &str) -> &'static str {
    match change {
        "ADDED" => "+",
        "REMOVED" => "−",
        "CHANGED" => "Δ",
        "MOVED" => "→",
        _ => "↻",
    }
}

fn signature(c: &Component) -> Vec<(&'static str, String)> {
    let chips = c.artifacts.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(", ");
    vec![("name", c.name.clone()), ("tag", c.tag.clone()), ("note", c.note.clone()), ("artifacts", chips), ("replicas", c.replicas.to_string())]
}

/// The change ledger, by stable id: components first, then links, each in snapshot order.
/// A component is moved when its scope differs; a link rewired when its ends differ; changed
/// when anything else that it says differs. Positions are never compared: they are derived.
pub fn ledger(before: &Landscape, after: &Landscape) -> Vec<Entry> {
    let mut out = Vec::new();
    let scope_name = |l: &Landscape, s: &Option<String>| s.as_deref().map_or_else(|| "no zone".to_owned(), |s| l.name(s));
    for c in &after.components {
        match before.component(&c.id) {
            None => out.push(Entry { id: c.id.clone(), change: "ADDED", text: c.name.clone() }),
            Some(b) => {
                let diffs: Vec<String> = signature(b).into_iter().zip(signature(c)).filter(|(x, y)| x.1 != y.1).map(|(x, y)| format!("{} {} → {}", x.0, if x.1.is_empty() { "none" } else { &x.1 }, if y.1.is_empty() { "none" } else { &y.1 })).collect();
                if !diffs.is_empty() {
                    out.push(Entry { id: c.id.clone(), change: "CHANGED", text: format!("{}: {}", c.name, diffs.join("; ")) });
                }
                if b.scope != c.scope {
                    out.push(Entry { id: c.id.clone(), change: "MOVED", text: format!("{}: {} → {}", c.name, scope_name(before, &b.scope), scope_name(after, &c.scope)) });
                }
            }
        }
    }
    for c in before.components.iter().filter(|c| after.component(&c.id).is_none()) {
        out.push(Entry { id: c.id.clone(), change: "REMOVED", text: c.name.clone() });
    }
    let ends = |l: &Landscape, k: &Link| format!("{} → {}", l.name(&k.from), l.name(&k.to));
    let title = |k: &Link| if k.label.is_empty() { k.id.clone() } else { k.label.clone() };
    for k in &after.links {
        match before.links.iter().find(|b| b.id == k.id) {
            None => out.push(Entry { id: k.id.clone(), change: "ADDED", text: format!("{}: {}", title(k), ends(after, k)) }),
            Some(b) => {
                if (b.label.as_str(), b.dashed) != (k.label.as_str(), k.dashed) {
                    let manner = |k: &Link| format!("{}{}", k.label, if k.dashed { " (dashed)" } else { "" });
                    out.push(Entry { id: k.id.clone(), change: "CHANGED", text: format!("{}: {} → {}", title(k), manner(b), manner(k)) });
                }
                if (&b.from, &b.to) != (&k.from, &k.to) {
                    out.push(Entry { id: k.id.clone(), change: "REWIRED", text: format!("{}: {} becomes {}", title(k), ends(before, b), ends(after, k)) });
                }
            }
        }
    }
    for k in before.links.iter().filter(|k| !after.links.iter().any(|a| a.id == k.id)) {
        out.push(Entry { id: k.id.clone(), change: "REMOVED", text: format!("{}: {}", title(k), ends(before, k)) });
    }
    out
}

/// Before · changes · after. One layout holds both snapshots, so a component that stays where
/// it was is drawn at the same place in both panels; a moved one has a slot in each of its
/// zones. Every change is in the ledger, as a word and a symbol on its object, never colour
/// alone; a removed object is dashed.
pub fn delta(before: &Landscape, after: &Landscape) -> Result<Figure, String> {
    before.check().map_err(|e| format!("before: {e}"))?;
    after.check().map_err(|e| format!("after: {e}"))?;
    let entries = ledger(before, after);
    let status = |id: &str| entries.iter().filter(|e| e.id == id).map(|e| format!("{} {}", symbol(e.change), e.change)).collect::<Vec<_>>().join(" · ");
    let moved: BTreeSet<&str> = entries.iter().filter(|e| e.change == "MOVED").map(|e| e.id.as_str()).collect();
    let ghost = |id: &str| format!("{id}@before");
    // The union: every scope and component once (a moved component also as its ghost in its
    // old scope), and every link of either snapshot, so the layout sees both flows.
    let mut u = Landscape { title: after.title.clone(), ..Landscape::default() };
    for s in after.scopes.iter().chain(before.scopes.iter()) {
        if u.scope(&s.id).is_none() {
            u.scopes.push(s.clone());
        }
    }
    for c in after.components.iter().chain(before.components.iter().filter(|c| after.component(&c.id).is_none())) {
        u.components.push(c.clone());
    }
    for id in &moved {
        if let Some(b) = before.component(id) {
            u.components.push(Component { id: ghost(id), ..b.clone() });
        }
    }
    let key = |l: &Landscape, id: &str, old: bool| if old && moved.contains(id) && l.component(id).is_some() { ghost(id) } else { id.to_owned() };
    for (l, old) in [(after, false), (before, true)] {
        for k in &l.links {
            if !u.links.iter().any(|x| x.id == k.id && x.from == key(l, &k.from, old) && x.to == key(l, &k.to, old)) {
                u.links.push(Link { id: format!("{}@{}", k.id, u.links.len()), from: key(l, &k.from, old), to: key(l, &k.to, old), ..k.clone() });
            }
        }
    }
    let labelled = |k: &Link| {
        let s = status(&k.id);
        if s.is_empty() { k.label.clone() } else { format!("{} {}", s.split(' ').next().unwrap_or(""), k.label).trim().to_owned() }
    };
    let gap = gap_for(before.links.iter().chain(&after.links).map(labelled).collect::<Vec<_>>().iter().map(String::as_str));
    let sz: BTreeMap<String, (f32, f32)> = u.components.iter().map(|c| (c.id.clone(), node_size(c, &status(c.id.trim_end_matches("@before"))))).collect();
    let g = grid(&u, true, true, false, &|_| true, &sz, gap);

    // One snapshot's blocks and wires, at the union's coordinates shifted by `dx`.
    let panel = |l: &Landscape, old: bool, dx: f32| -> (Vec<Block>, Vec<Wire>) {
        let shift = |x: Rect| r(x.x + dx, x.y, x.w, x.h);
        let mut blocks = Vec::new();
        for (i, at) in &g.frames {
            if let Some(s) = l.scope(&u.scopes[*i].id) {
                blocks.push(scope_block(s, shift(*at), 1, true));
            }
        }
        let mut at: BTreeMap<String, Placed> = BTreeMap::new();
        for c in &l.components {
            let k = key(l, &c.id, old);
            let Some(p) = g.at.get(&k) else { continue };
            let st = status(&c.id);
            let removed = entries.iter().any(|e| e.id == c.id && e.change == "REMOVED");
            blocks.extend(node_blocks(c, shift(p.rect), &st, removed));
            at.insert(c.id.clone(), Placed { rect: shift(p.rect), col: p.col });
        }
        let cols: Vec<(f32, f32)> = g.cols.iter().map(|(a, b)| (a + dx, b + dx)).collect();
        let links: Vec<(Link, String)> = l
            .links
            .iter()
            .map(|k| {
                let removed = entries.iter().any(|e| e.id == k.id && e.change == "REMOVED");
                (Link { dashed: k.dashed || removed, ..k.clone() }, labelled(k))
            })
            .collect();
        let refs: Vec<(&Link, String)> = links.iter().map(|(k, s)| (k, s.clone())).collect();
        let mut wires = route(&refs, &at, &cols, 0.0, 0.0, &|id| l.name(id));
        for w in &mut wires {
            let st = status(&w.id);
            if !st.is_empty() {
                w.name = format!("{}, {st}", w.name);
            }
        }
        (blocks, wires)
    };
    let extent = |blocks: &[Block], wires: &[Wire]| {
        let f = finish(Notation::Delta, "", blocks.to_vec(), wires.to_vec(), Vec::new());
        f.bounds
    };
    let (b0, w0) = panel(before, true, 0.0);
    let (a0, wa0) = panel(after, false, 0.0);
    let both = union(extent(&b0, &w0), extent(&a0, &wa0));
    let (pw, ph) = (both.w + 32.0, both.h + 32.0 + SCOPE_TOP);
    let ledger_w = 300.0;
    let lines: Vec<(Entry, Vec<String>)> = entries.iter().map(|e| (e.clone(), wrap(&format!("{} {} {}", symbol(e.change), e.change, e.text), 40))).collect();
    let ledger_h = lines.iter().map(|(_, ls)| ls.len() as f32 * LINE + 10.0).sum::<f32>();
    let ph = ph.max(ledger_h + SCOPE_TOP + 16.0);
    // Panel frames: the topology at (16, SCOPE_TOP + 16) inside each.
    let origin = |px: f32| (px + 16.0 - both.x, SCOPE_TOP + 16.0 - both.y);
    let after_x = pw + 32.0 + ledger_w + 32.0;
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    let frame = |id: &str, name: &str, x: f32, w: f32| Block { source: Source::ViewOnly, ..scope_block(&Scope { id: id.into(), name: name.into(), ..Scope::default() }, r(x, 0.0, w, ph), 0, false) };
    let title = |l: &Landscape, word: &str| if l.title.is_empty() { word.to_owned() } else { format!("{word} · {}", l.title) };
    blocks.push(frame("before", &title(before, "Before"), 0.0, pw));
    blocks.push(frame("changes", "Changes", pw + 32.0, ledger_w));
    blocks.push(frame("after", &title(after, "After"), after_x, pw));
    for (panel_x, l, old) in [(0.0, before, true), (after_x, after, false)] {
        let (dx, dy) = origin(panel_x);
        let (bs, ws) = panel(l, old, dx);
        // Each panel's ids are its own, as its wires' are: a retained object is in both.
        let side = if old { "before" } else { "after" };
        blocks.extend(bs.into_iter().map(|mut b| {
            b.id = format!("{side}/{}", b.id);
            b.rect.y += dy;
            for run in &mut b.runs {
                run.rect.y += dy;
            }
            b
        }));
        wires.extend(ws.into_iter().map(|mut w| {
            for p in &mut w.points {
                p.y += dy;
            }
            if let Some(l) = &mut w.label {
                l.rect.y += dy;
            }
            w.id = format!("{side}/{}", w.id);
            w
        }));
    }
    let mut y = SCOPE_TOP + 8.0;
    for (i, (e, ls)) in lines.iter().enumerate() {
        let h = ls.len() as f32 * LINE + 6.0;
        let at = r(pw + 32.0 + 12.0, y, ledger_w - 24.0, h);
        let runs = ls.iter().enumerate().map(|(k, t)| run(r(at.x + 6.0, at.y + 3.0 + k as f32 * LINE, at.w - 12.0, LINE), t.clone(), 10.0, k == 0, Align::Start, Tone::Strong)).collect();
        blocks.push(Block { shape: Outline::Box, id: format!("ledger/{i}"), source: Source::ViewOnly, role: Role::Ledger, rect: at, runs, depth: 0, dashed: e.change == "REMOVED", accent: false, name: format!("{} {}", e.change.to_lowercase(), e.text) });
        y += h + 4.0;
    }
    let legend = vec![
        (Swatch::Box, "+ ADDED: only in after".to_owned()),
        (Swatch::DashedBox, "− REMOVED: only in before, dashed".to_owned()),
        (Swatch::Box, "Δ CHANGED: same id, other attributes".to_owned()),
        (Swatch::Box, "→ MOVED: same id, another zone".to_owned()),
        (Swatch::Dashed, "↻ REWIRED: same link, other ends".to_owned()),
    ];
    let mut f = finish(Notation::Delta, &after.title, blocks, wires, legend);
    let ids = |f: &dyn Fn(&Landscape) -> Vec<String>| f(before).into_iter().chain(f(after)).collect::<BTreeSet<_>>().len();
    let comps = ids(&|l| l.components.iter().map(|c| c.id.clone()).collect());
    let rels = ids(&|l| l.links.iter().map(|k| k.id.clone()).collect());
    budget(&mut f.notes, "components", comps, 8, "split the migration into subsystems or phases");
    budget(&mut f.notes, "relationships", rels, 10, "split the migration into subsystems or phases");
    budget(&mut f.notes, "ledger entries", entries.len(), 8, "split the migration into subsystems or phases");
    if entries.is_empty() {
        f.notes.push("The two snapshots are the same: there is no change to show.".into());
    }
    Ok(f)
}

// ---- SVG ----

/// The figure as SVG 1.1, black on white, then its legend and notes under it; its
/// [`Figure::details`] are the document's description. Deterministic.
pub fn svg(f: &Figure) -> String {
    // A figure with inks is a finished card in the design's own colours, margins and font.
    let inked = !f.ink.is_empty();
    let m = if inked { 0.0 } else { 16.0 };
    let legend_y = f.bounds.y + f.bounds.h + 28.0;
    let below = r(f.bounds.x, legend_y, 420.0, (f.legend.len() + f.notes.len()) as f32 * 16.0);
    let b = if inked && f.legend.is_empty() && f.notes.is_empty() { f.bounds } else { union(f.bounds, below) };
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="{:.1} {:.1} {:.1} {:.1}" width="{:.0}" height="{:.0}" font-family="{}"><title>{}</title>"#,
        b.x - m,
        b.y - m,
        b.w + 2.0 * m,
        b.h + 2.0 * m,
        b.w + 2.0 * m,
        b.h + 2.0 * m,
        if inked { "Arial, sans-serif" } else { "sans-serif" },
        xml(&format!("{}: {}", f.notation.word(), f.title))
    );
    if !f.details.is_empty() {
        let _ = writeln!(out, "<desc>{}</desc>", xml(&f.details.iter().map(|d| d.1.as_str()).collect::<Vec<_>>().join("\n")));
    }
    let _ = writeln!(out, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="white"/>"#, b.x - m, b.y - m, b.w + 2.0 * m, b.h + 2.0 * m);
    let dashed = |d: Option<(f32, f32)>| d.map_or(String::new(), |(on, off)| format!(r#" stroke-dasharray="{on} {off}""#));
    let text = |out: &mut String, t: &Run, hue: Option<Hue>| {
        let (x, anchor) = match t.align {
            Align::Start => (t.rect.x, "start"),
            Align::Middle => (t.rect.x + t.rect.w / 2.0, "middle"),
            Align::End => (t.rect.x + t.rect.w, "end"),
        };
        let fill = match t.tone {
            Tone::Warn => "#a33",
            _ if hue.is_some() => hue.unwrap_or_default().light(),
            Tone::Strong | Tone::OnFill => if inked { Hue::Ink.light() } else { "#111" },
            Tone::Weak => if inked { Hue::Muted.light() } else { "#555" },
        };
        let weight = if t.bold { r#" font-weight="bold""# } else { "" };
        let _ = writeln!(out, r#"<text x="{x:.1}" y="{:.1}" font-size="{}" text-anchor="{anchor}"{weight} fill="{fill}">{}</text>"#, t.rect.y + t.rect.h / 2.0 + t.size * 0.35, t.size, xml(&t.text));
    };
    let block = |out: &mut String, k: &Block| {
        let (fill, stroke) = match (k.accent, k.dashed, k.role) {
            (true, _, _) => ("#fbe9e3", "#c4502f"),
            _ if f.reach.contains_key(&k.id) => reach_svg(f.reach[&k.id]),
            (_, true, _) => ("none", "#777"),
            (_, _, Role::Scope) => (if k.depth.is_multiple_of(2) { "#fafafa" } else { "#f3f3f3" }, "#aaa"),
            (_, _, Role::Chip) => ("#f1f1f1", "#999"),
            (_, _, Role::Node) if k.depth == 1 => ("#dcdcdc", "#333"),
            (_, _, Role::Node) if k.depth == 2 => ("#f3f3f3", "#333"),
            (_, _, Role::Mark) => (["#bdbdbd", "#7a7a7a", "#e6e6e6", "#ffffff"][k.depth.min(3)], "#333"),
            _ => ("white", "#333"),
        };
        let ink = f.ink.get(&k.id);
        let dash = if k.dashed || (k.role == Role::Scope && k.depth > 0 && !k.accent && fill == "none") { r#" stroke-dasharray="4,4""# } else { "" };
        let corner = if k.role == Role::Mark { 2.0 } else { 6.0 };
        let (fill, stroke, width, dash, corner) = match ink {
            None => (fill.to_owned(), stroke, 1.2, dash.to_owned(), corner),
            Some(i) => {
                let hue = i.hue.light();
                let inside = match i.fill {
                    Fill::None => "none".to_owned(),
                    Fill::Paper => "#ffffff".to_owned(),
                    Fill::Tint(p) => crate::ink::tint(hue, "#ffffff", p),
                    Fill::Solid => hue.to_owned(),
                    // The opacity is an attribute of its own: not every reader knows #rrggbbaa.
                    Fill::Wash(p) => format!("{hue}\" fill-opacity=\"{:.2}", f32::from(p) / 100.0),
                };
                // Emphasis keeps its own colour.
                let marked = k.accent || f.reach.contains_key(&k.id);
                let edge = if marked { stroke } else if i.width > 0.0 { hue } else { "none" };
                (inside, edge, if marked { i.width.max(2.0) } else { i.width }, dashed(i.dash), i.radius)
            }
        };
        let _ = match (&k.shape, k.shape.polygon(&k.rect)) {
            // Words and pictograms have no outline to colour: emphasis on a card is a frame.
            (Outline::Text, _) if inked && (k.accent || f.reach.contains_key(&k.id)) => writeln!(out, r#"<g><title>{}</title><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="3" fill="none" stroke="{stroke}" stroke-width="2"/>"#, xml(&k.name), k.rect.x - 2.0, k.rect.y - 2.0, k.rect.w + 4.0, k.rect.h + 4.0),
            (Outline::Text, _) => writeln!(out, r#"<g><title>{}</title>"#, xml(&k.name)),
            (_, Some(p)) => writeln!(out, r#"<g><title>{}</title><polygon points="{}" fill="{fill}" stroke="{stroke}" stroke-width="{width}"{dash}/>"#, xml(&k.name), p.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" ")),
            _ => writeln!(out, r#"<g><title>{}</title><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{corner}" fill="{fill}" stroke="{stroke}" stroke-width="{width}"{dash}/>"#, xml(&k.name), k.rect.x, k.rect.y, k.rect.w, k.rect.h),
        };
        let words = ink.filter(|_| k.shape == Outline::Text).map(|i| i.hue);
        for t in &k.runs {
            text(out, t, words);
        }
        out.push_str("</g>\n");
    };
    for k in f.blocks.iter().filter(|k| k.role.under()) {
        block(&mut out, k);
    }
    for w in &f.wires {
        let pts = w.points.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" ");
        let colour = if w.accent { "#c4502f" } else { f.reach.get(&w.id).map_or("#333", |t| reach_svg(*t).1) };
        if let Some(i) = f.ink.get(&w.id) {
            let marked = w.accent || f.reach.contains_key(&w.id);
            let colour = if marked { colour } else { i.hue.light() };
            let round = r#"stroke-linejoin="round" stroke-linecap="round""#;
            let _ = writeln!(out, r#"<polyline points="{pts}" fill="none" stroke="{colour}" stroke-width="{}" {round}{}><title>{}</title></polyline>"#, i.width, dashed(i.dash), xml(&w.name));
            let mut head = |a: Point, b: Point| {
                if i.fill == Fill::Solid {
                    let _ = writeln!(out, r#"<polygon points="{}" fill="{colour}"/>"#, crate::ink::barb(a, b, i.width).iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" "));
                    return;
                }
                let _ = writeln!(out, r#"<polyline points="{}" fill="none" stroke="{colour}" stroke-width="1.5" {round}/>"#, crate::ink::chevron(a, b, 1.0).iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" "));
            };
            if let ([a, b, ..], [.., c, d]) = (w.points.as_slice(), w.points.as_slice()) {
                if matches!(w.head, Head::Arrow | Head::Both) {
                    head(*c, *d);
                }
                if w.head == Head::Both {
                    head(*b, *a);
                }
            }
            continue;
        }
        let dash = if w.dashed { r#" stroke-dasharray="4,3""# } else { "" };
        let _ = writeln!(out, r#"<polyline points="{pts}" fill="none" stroke="{colour}" stroke-width="1.2"{dash}><title>{}</title></polyline>"#, xml(&w.name));
        let poly = |out: &mut String, a: Point, b: Point| {
            let head = arrow(a, b, 7.0);
            let _ = writeln!(out, r#"<polygon points="{}" fill="{colour}"/>"#, head.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" "));
        };
        if let [.., a, b] = w.points.as_slice() {
            match w.head {
                Head::Circle => {
                    let _ = writeln!(out, r#"<circle cx="{:.1}" cy="{:.1}" r="5" fill="white" stroke="{colour}" stroke-width="1.2"/>"#, b.x, b.y);
                }
                Head::None => {}
                _ => poly(&mut out, *a, *b),
            }
        }
        if let (Head::Both, [a, b, ..]) = (w.head, w.points.as_slice()) {
            poly(&mut out, *b, *a);
        }
    }
    for k in f.blocks.iter().filter(|k| !k.role.under()) {
        block(&mut out, k);
    }
    for d in &f.decorations {
        svg_icon(&mut out, &f.types[d.kind], d.rect, f.ink.get(&d.block).map(|i| i.hue));
    }
    for (w, l) in f.wires.iter().filter_map(|w| Some((w, w.label.as_ref()?))) {
        if f.ink.contains_key(&w.id) {
            let _ = writeln!(out, r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="3" fill="#ffffff"/>"##, l.rect.x, l.rect.y, l.rect.w, l.rect.h);
            text(&mut out, l, None);
            continue;
        }
        let _ = writeln!(out, r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="8" fill="white" stroke="#bbb"/>"##, l.rect.x, l.rect.y, l.rect.w, l.rect.h);
        text(&mut out, l, None);
    }
    for (i, (swatch, words)) in f.legend.iter().enumerate() {
        let y = legend_y + i as f32 * 16.0 + 8.0;
        let x = f.bounds.x;
        let _ = match swatch {
            Swatch::Type(t) => {
                svg_icon(&mut out, &f.types[*t], r(x + 11.0, y - 7.0, 14.0, 14.0), None);
                Ok(())
            }
            Swatch::Line | Swatch::Dashed | Swatch::AccentLine | Swatch::CircleLine => {
                let dash = if *swatch == Swatch::Dashed { r#" stroke-dasharray="4,3""# } else { "" };
                let c = if *swatch == Swatch::AccentLine { "#c4502f" } else { "#333" };
                let end = if *swatch == Swatch::CircleLine { format!(r#"<circle cx="{:.1}" cy="{y:.1}" r="4" fill="white" stroke="{c}"/>"#, x + 36.0) } else { String::new() };
                writeln!(out, r#"<line x1="{x:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="{c}" stroke-width="1.2"{dash}/>{end}"#, x + 36.0)
            }
            _ => {
                let (fill, stroke, dash) = match swatch {
                    Swatch::AccentBox => ("#fbe9e3", "#c4502f", ""),
                    Swatch::DashedBox => ("none", "#777", r#" stroke-dasharray="4,3""#),
                    Swatch::StrongBox => ("#dcdcdc", "#333", ""),
                    Swatch::WeakBox => ("#f3f3f3", "#333", ""),
                    Swatch::Mark(d) => (["#bdbdbd", "#7a7a7a", "#e6e6e6", "#ffffff"][(*d).min(3)], "#333", ""),
                    Swatch::Reach(t) => {
                        let (fill, stroke) = reach_svg(*t);
                        (fill, stroke, "")
                    }
                    _ => ("white", "#333", ""),
                };
                writeln!(out, r#"<rect x="{:.1}" y="{:.1}" width="36" height="10" rx="2" fill="{fill}" stroke="{stroke}"{dash}/>"#, x, y - 5.0)
            }
        };
        let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="10" fill="#333">{}</text>"##, x + 46.0, y + 3.5, xml(words));
    }
    for (i, n) in f.notes.iter().enumerate() {
        let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="10" fill="#a33">{}</text>"##, f.bounds.x, legend_y + (f.legend.len() + i) as f32 * 16.0 + 11.5, xml(n));
    }
    out.push_str("</svg>\n");
    out
}

/// A [`Reach`] tone's fill and stroke in the export: amber for what the selection uses, green for
/// what uses it.
fn reach_svg(t: Reach) -> (&'static str, &'static str) {
    match t {
        Reach::Uses => ("#fdf1dc", "#b45309"),
        Reach::UsedBy => ("#e3f4e5", "#2e7d32"),
    }
}

/// A type decorator's icon in `at`: its cells or vector parts scaled into it, or its letters in a
/// ring. With a `hue` a vector icon is a stencil of it, without a frame ([`crate::ink::Ink`]).
fn svg_icon(out: &mut String, t: &crate::decorate::TypeIcon, at: Rect, hue: Option<Hue>) {
    use crate::decorate::{Icon, Rgba};
    let _ = writeln!(out, r#"<g><title>{}</title>"#, xml(&t.name));
    match &t.icon {
        Icon::Cells { size, cells } => {
            let k = at.w / size.max(1.0);
            for (c, Rgba(red, g, b, a)) in cells.iter().filter(|(_, Rgba(.., a))| *a > 0) {
                let _ = writeln!(out, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#{red:02x}{g:02x}{b:02x}" fill-opacity="{:.2}"/>"##, at.x + c.x * k, at.y + c.y * k, c.w * k, c.h * k, *a as f32 / 255.0);
            }
        }
        Icon::Vector { size, parts } => {
            let inset = if hue.is_some() { 0.0 } else { 1.0 };
            if let Some(Rgba(fr, fg, fb, _)) = crate::decorate::frame(parts).filter(|_| hue.is_none()) {
                let _ = writeln!(out, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="none" stroke="#{fr:02x}{fg:02x}{fb:02x}" stroke-width="0.75"/>"##, at.x + 0.375, at.y + 0.375, at.w - 0.75, at.h - 0.75);
            }
            let _ = writeln!(out, r#"<g transform="translate({:.2} {:.2}) scale({:.4})" stroke-linecap="round" stroke-linejoin="round">"#, at.x + inset, at.y + inset, (at.w - 2.0 * inset) / size.max(1.0));
            for p in parts {
                let paint = |c: Option<Rgba>| match (c, hue) {
                    (None, _) => "none".to_owned(),
                    (Some(Rgba(255, 255, 255, _)), Some(_)) => "#ffffff".to_owned(),
                    (Some(_), Some(h)) => h.light().to_owned(),
                    (Some(Rgba(red, g, b, _)), None) => format!("#{red:02x}{g:02x}{b:02x}"),
                };
                let (stroke, width) = p.stroke.map_or((None, 0.0), |(c, w)| (Some(c), w));
                let dash = if p.dashed { r#" stroke-dasharray="3 2.25""# } else { "" };
                let _ = writeln!(out, r#"<path d="{}" fill="{}" stroke="{}" stroke-width="{width}"{dash}/>"#, xml(&p.d), paint(p.fill), paint(stroke));
            }
            out.push_str("</g>\n");
        }
        Icon::Letters(l) => {
            let c = at.center();
            let _ = writeln!(out, r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="white" stroke="#333"/><text x="{:.1}" y="{:.1}" font-size="{:.1}" font-weight="bold" text-anchor="middle" fill="#111">{}</text>"##, c.x, c.y, at.w / 2.0 - 0.5, c.x, c.y + at.h * 0.18, if l.chars().count() > 1 { 6.5 } else { 8.5 }, xml(l));
        }
    }
    out.push_str("</g>\n");
}

/// A filled arrowhead at `tip` for a segment arriving from `from`.
pub fn arrow(from: Point, tip: Point, size: f32) -> [Point; 3] {
    let (dx, dy) = (from.x - tip.x, from.y - tip.y);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (ux, uy) = (dx / len, dy / len);
    let at = |along: f32, across: f32| pt(tip.x + ux * along - uy * across, tip.y + uy * along + ux * across);
    [tip, at(size * 1.4, size * 0.6), at(size * 1.4, -size * 0.6)]
}

// ---- Fixtures: one generic example per notation, no app behind them ----

fn scope(id: &str, name: &str, note: &str) -> Scope {
    Scope { id: id.into(), name: name.into(), note: note.into(), ..Scope::default() }
}

fn comp(id: &str, name: &str, scope: &str, tag: &str, note: &str) -> Component {
    Component { id: id.into(), name: name.into(), scope: (!scope.is_empty()).then(|| scope.into()), tag: tag.into(), note: note.into(), ..Component::default() }
}

fn link(id: &str, from: &str, to: &str, label: &str) -> Link {
    Link { id: id.into(), from: from.into(), to: to.into(), label: label.into(), ..Link::default() }
}

/// #81: a web shop: clients, an edge zone, services and data, one focal store.
pub fn web_shop() -> Landscape {
    Landscape {
        title: "Web shop".into(),
        scopes: vec![scope("edge", "Edge", "public"), scope("app", "Services", "private network"), scope("data", "Data", "private network")],
        components: vec![
            Component { external: true, ..comp("browser", "Browser", "", "client", "customers") },
            comp("gateway", "API gateway", "edge", "", "TLS · rate limits"),
            comp("orders", "Orders service", "app", "", "Rust · REST"),
            comp("catalog", "Catalog service", "app", "", "Rust · REST"),
            Component { focal: true, ..comp("db", "Orders database", "data", "", "PostgreSQL") },
            comp("search", "Search index", "data", "", "OpenSearch"),
        ],
        links: vec![
            link("l1", "browser", "gateway", "HTTPS"),
            link("l2", "gateway", "orders", "REST"),
            link("l3", "gateway", "catalog", "REST"),
            Link { focal: true, ..link("l4", "orders", "db", "SQL") },
            Link { dashed: true, ..link("l5", "catalog", "search", "index") },
        ],
        ..Landscape::default()
    }
}

/// #82: a statistics office before its data platform.
pub fn statistics_office() -> Landscape {
    Landscape {
        title: "Statistics office, before the platform".into(),
        scopes: vec![scope("collect", "Collection", ""), scope("process", "Processing", ""), scope("publish", "Dissemination", "")],
        components: vec![
            comp("survey", "Survey tool", "collect", "", "CAPI · PostgreSQL"),
            Component { external: true, ..comp("registry", "Civil registry", "collect", "", "external · CRVS") },
            Component { focal: true, flag: "no version control".into(), ..comp("drive", "Shared drive", "process", "", "Windows file share") },
            comp("desktops", "Analyst desktops", "process", "", "SPSS · Stata · Excel"),
            Component { flag: "manual uploads".into(), ..comp("portal", "Legacy portal", "publish", "", "static pages") },
            Component { external: true, ..comp("ministries", "Ministries", "publish", "", "about six partners") },
            comp("identity", "Identity", "", "", "Active Directory · LDAP"),
        ],
        links: vec![
            link("c1", "survey", "drive", "CSV"),
            Link { dashed: true, ..link("c2", "registry", "drive", "EXCEL") },
            Link { focal: true, ..link("c3", "drive", "desktops", "COPY") },
            link("c4", "desktops", "portal", "EXCEL"),
            Link { dashed: true, ..link("c5", "portal", "ministries", "CSV") },
        ],
        ..Landscape::default()
    }
}

/// #83: an analytics stack on a cluster: sources, ingestion, storage, analysis, dashboards.
pub fn analytics_stack() -> Landscape {
    Landscape {
        title: "Analytics stack".into(),
        axis: "Kubernetes cluster".into(),
        scopes: vec![Scope { external: true, ..scope("sources", "Sources", "") }, scope("ingest", "Ingestion", ""), scope("store", "Storage", ""), scope("analyse", "Analysis", ""), scope("show", "Visualization", "")],
        components: vec![
            comp("pg", "PostgreSQL", "sources", "db", ""),
            comp("sftp", "SFTP drop", "sources", "ftp", ""),
            comp("nifi", "NiFi", "ingest", "collect", ""),
            Component { focal: true, ..comp("minio", "MinIO", "store", "store", "object storage") },
            comp("trino", "Trino", "store", "query", ""),
            comp("notebooks", "Notebooks", "analyse", "analyse", "Jupyter"),
            comp("superset", "Superset", "show", "dashboards", ""),
            comp("airflow", "Orchestration", "", "", "Airflow"),
            comp("keycloak", "Identity", "", "", "Keycloak · OIDC"),
        ],
        links: vec![
            link("h1", "pg", "nifi", ""),
            link("h2", "sftp", "nifi", ""),
            Link { focal: true, ..link("h3", "nifi", "minio", "") },
            link("h4", "minio", "notebooks", ""),
            Link { dashed: true, ..link("h5", "notebooks", "trino", "query") },
            link("h6", "notebooks", "superset", ""),
        ],
    }
}

/// #84: production in one region: an edge zone, an application zone and a data zone.
pub fn production() -> Landscape {
    let chips = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    Landscape {
        title: "Production, eu-west-1".into(),
        scopes: vec![scope("edge", "Edge", "public"), scope("app", "Application", "prod · eu-west-1"), scope("data", "Data", "private subnets")],
        components: vec![
            Component { artifacts: chips(&[("cdn-config", "v12")]), ..comp("cdn", "CDN", "edge", "CDN", "") },
            Component { replicas: 3, artifacts: chips(&[("web", "v2.4.1"), ("envoy", "v1.30")]), ..comp("web", "web pods", "app", "POD", "") },
            Component { replicas: 2, artifacts: chips(&[("worker", "v2.4.1")]), ..comp("worker", "worker pods", "app", "POD", "") },
            Component { focal: true, artifacts: chips(&[("postgres", "16.3")]), ..comp("primary", "DB primary", "data", "MANAGED", "") },
            Component { artifacts: chips(&[("postgres", "16.3")]), ..comp("standby", "DB standby", "data", "MANAGED", "") },
        ],
        links: vec![
            link("d1", "cdn", "web", "HTTPS:443"),
            link("d2", "web", "primary", "TLS:5432"),
            link("d3", "worker", "primary", "TLS:5432"),
            Link { dashed: true, focal: true, ..link("d4", "primary", "standby", "replication") },
        ],
        ..Landscape::default()
    }
}

/// #85: blast radius: an organisation, an account, a network, a subnet, one workload.
pub fn blast_radius() -> Landscape {
    let inside = |id: &str, name: &str, parent: &str, note: &str| Scope { parent: Some(parent.into()), ..scope(id, name, note) };
    Landscape {
        title: "Blast radius".into(),
        scopes: vec![
            scope("org", "Organisation", "policies"),
            inside("account", "Production account", "org", "billing · IAM"),
            inside("vpc", "VPC", "account", "10.0.0.0/16"),
            Scope { focal: true, ..inside("subnet", "Private subnet", "vpc", "10.0.1.0/24") },
            inside("logs", "Log archive account", "org", "write once"),
        ],
        components: vec![comp("api", "Orders API", "subnet", "compute", "")],
        ..Landscape::default()
    }
}

/// #86: an application stack, top to bottom.
pub fn app_stack() -> Landscape {
    let layer = |id: &str, tag: &str, name: &str, note: &str| Scope { tag: tag.into(), ..scope(id, name, note) };
    Landscape {
        title: "Application stack".into(),
        axis: "abstraction ↑".into(),
        scopes: vec![
            layer("ui", "L5", "User interface", "Rune widgets"),
            layer("app", "L4", "Application", "controllers · views"),
            Scope { focal: true, ..layer("domain", "L3", "Domain", "concepts · synchronizations") },
            layer("store", "L2", "Storage", "SeaORM · SQLite"),
            layer("os", "L1", "Platform", "Linux · Android"),
        ],
        ..Landscape::default()
    }
}

/// #87: an order flow before and after a queue is introduced: every change kind once.
pub fn order_flow() -> (Landscape, Landscape) {
    let before = Landscape {
        title: "v1".into(),
        scopes: vec![scope("front", "Front", ""), scope("core", "Core", ""), scope("async", "Async", "")],
        components: vec![
            comp("shop", "Storefront", "front", "", ""),
            comp("api", "Orders API", "core", "", "v1 · dispatch"),
            comp("dispatcher", "Dispatcher", "core", "", "legacy"),
            comp("worker", "Fulfilment worker", "core", "", ""),
            comp("store", "Order store", "async", "", "PostgreSQL"),
        ],
        links: vec![link("submit", "shop", "api", "submit"), link("dispatch", "api", "dispatcher", "dispatch"), link("fulfil", "dispatcher", "worker", "fulfil"), link("save", "api", "store", "SQL")],
        ..Landscape::default()
    };
    let after = Landscape {
        title: "v2".into(),
        scopes: before.scopes.clone(),
        components: vec![
            comp("shop", "Storefront", "front", "", ""),
            comp("api", "Orders API", "core", "", "v2 · enqueue"),
            Component { focal: true, ..comp("queue", "Order queue", "async", "", "durable") },
            comp("worker", "Fulfilment worker", "async", "", ""),
            comp("store", "Order store", "async", "", "PostgreSQL"),
        ],
        links: vec![link("submit", "shop", "api", "submit"), link("enqueue", "api", "queue", "enqueue"), link("fulfil", "queue", "worker", "fulfil"), link("save", "api", "store", "SQL")],
        ..Landscape::default()
    };
    (before, after)
}

/// #88: survey data through five tiers.
pub fn survey_tiers() -> Landscape {
    let tier = |id: &str, name: &str, bucket: &str, tool: &str, format: &str, writer: &str| Scope {
        tag: bucket.into(),
        facts: [("Tool", tool), ("Format", format), ("Writer", writer)].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        ..scope(id, name, "")
    };
    Landscape {
        title: "Survey data tiers".into(),
        scopes: vec![
            tier("raw", "Raw", "raw-bucket", "NiFi · raw write", "CSV · JSON", "Data engineer"),
            tier("anon", "Anonymised", "anon-bucket", "Trino INSERT", "Iceberg", "Data engineer"),
            tier("staging", "Staging", "staging-bucket", "Trino · notebooks", "Iceberg · cleaned", "Data scientist"),
            Scope { focal: true, ..tier("agg", "Aggregated", "agg-bucket", "Trino INSERT", "Iceberg · indicators", "Data scientist") },
            Scope { external: true, ..tier("archive", "Archive", "archive-bucket", "lifecycle rule", "cold · immutable", "Administrator") },
        ],
        links: vec![
            link("p1", "raw", "anon", "PII REMOVE"),
            link("p2", "anon", "staging", "CLEAN"),
            Link { focal: true, ..link("p3", "staging", "agg", "AGGREGATE") },
            Link { dashed: true, ..link("p4", "agg", "archive", "LIFECYCLE") },
        ],
        ..Landscape::default()
    }
}

/// Every notation's fixture, laid out.
pub fn gallery() -> Vec<Figure> {
    let (b, a) = order_flow();
    let mut v: Vec<Figure> = [
        (Notation::Architecture, web_shop()),
        (Notation::CurrentState, statistics_office()),
        (Notation::HighLevel, analytics_stack()),
        (Notation::Deployment, production()),
        (Notation::Nested, blast_radius()),
        (Notation::Layers, app_stack()),
    ]
    .iter()
    .map(|(n, l)| figure(*n, l).expect("fixtures are well formed"))
    .collect();
    v.push(delta(&b, &a).expect("fixtures are well formed"));
    v.push(figure(Notation::Medallion, &survey_tiers()).expect("fixtures are well formed"));
    v
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn meets(a: &Rect, b: &Rect) -> bool {
        a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01 && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01
    }

    pub(crate) fn inside(a: &Rect, b: &Rect) -> bool {
        a.x >= b.x - 0.01 && a.y >= b.y - 0.01 && a.x + a.w <= b.x + b.w + 0.01 && a.y + a.h <= b.y + b.h + 0.01
    }

    /// Does the orthogonal segment p–q pass through the inside of `b` (shrunk a little)?
    pub(crate) fn crosses(p: Point, q: Point, b: &Rect) -> bool {
        crate::kit::hits(p, q, &r(b.x + 2.0, b.y + 2.0, b.w - 4.0, b.h - 4.0))
    }

    // The geometry test of every structure and architecture issue: at 100 % nothing that should
    // stand apart overlaps, every text run fits its block, every label stays clear, and no wire
    // runs through a node.
    #[test]
    fn every_figure_has_no_overlap_and_no_clipped_text() {
        for f in gallery() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{} is within budget: {:?}", f.notation.word(), f.notes);
            assert!(!f.legend.is_empty() || f.notation == Notation::Nested, "{} has a legend", f.notation.word());
        }
    }

    // ADR-023: every drawn item names what it shows, and what it names is in the host's snapshot;
    // frames, bands, ledger lines and the axis are the view's own.
    #[test]
    fn every_drawn_item_refers_to_a_model_element_or_is_view_only() {
        let (b, a) = order_flow();
        let known = |id: &str| [&b, &a].iter().chain([&web_shop(), &statistics_office(), &analytics_stack(), &production(), &blast_radius(), &app_stack(), &survey_tiers()].iter()).any(|l| l.component(id).is_some() || l.scope(id).is_some() || l.links.iter().any(|k| k.id == id));
        for f in gallery() {
            for (key, source) in f.blocks.iter().map(|x| (&x.id, &x.source)).chain(f.wires.iter().map(|w| (&w.id, &w.source))) {
                match source {
                    Source::Element(id) | Source::Relationship(id) => assert!(known(id), "{key} in the {} shows unknown {id}", f.notation.word()),
                    Source::ViewOnly => assert!(!known(key) || f.notation == Notation::Delta, "{key} in the {} is a model element drawn as view-only", f.notation.word()),
                }
            }
        }
    }

    #[test]
    fn emphasis_comes_from_the_view() {
        let plain = figure(Notation::Architecture, &web_shop()).unwrap();
        assert!(!plain.block("orders").unwrap().accent);
        let f = figure_with(Notation::Architecture, &web_shop(), &BTreeSet::from(["orders".to_owned(), "nowhere".to_owned()])).unwrap();
        assert!(f.block("orders").unwrap().accent && f.block("orders").unwrap().name.contains("focal"));
        assert_eq!(f.blocks.len(), plain.blocks.len(), "emphasis adds and removes nothing");
    }

    // Every creation is followed by a fresh layout: the grown figure must stay as clean as the
    // fixtures, whatever the canvas added and wherever.
    #[test]
    fn creating_elements_lays_the_figure_out_again_cleanly() {
        use crate::canvas::{CanvasHost, no_rule, quicklinks, toolbox, typed_web_shop, web_shop_metamodel};
        let mut h = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
        let steps: [(&str, &str); 4] = [("orders", "SQL → new Store"), ("orders", "calls → new Service"), ("store-1", "← index from new Service"), ("browser", "HTTPS → new Gateway")];
        for (anchor, label) in steps {
            let q = quicklinks(&h.metamodel, &h.landscape, anchor).into_iter().find(|q| q.label == label).unwrap_or_else(|| panic!("{anchor}: {label}"));
            let e = q.edit(&h.metamodel, &h.landscape, anchor);
            assert!(matches!(h.answer(&e, h.revision), crate::edit::HostAnswer::Accepted { .. }), "{label}");
            let f = figure(Notation::Architecture, &h.landscape).unwrap();
            assert_clean(&f);
            assert!(f.block(e.created().unwrap()).is_some(), "the new element is drawn");
        }
        // An unlinked store from the toolbox keeps the zones in flow order (it must not pull
        // the data zone to the front) and sits in its zone's last column.
        let order = |f: &Figure| ["edge", "app", "data"].map(|z| f.block(z).unwrap().rect.x);
        let before = order(&figure(Notation::Architecture, &h.landscape).unwrap());
        let e = crate::canvas::CanvasEdit::Create { kind: "store".into(), id: "lone".into(), name: "Lone store".into(), parent: Some("data".into()) };
        assert!(matches!(h.answer(&e, h.revision), crate::edit::HostAnswer::Accepted { .. }));
        let f = figure(Notation::Architecture, &h.landscape).unwrap();
        let after = order(&f);
        assert!(after[0] < after[1] && after[1] < after[2], "zones still flow edge, services, data: {after:?} (before {before:?})");
        assert!(f.block("lone").unwrap().rect.x >= f.block("store-1").unwrap().rect.x, "in the last column");
        assert_clean(&f);
        // A zone from the toolbox, then a store into it when it is the context.
        let zone = toolbox(&h.metamodel, &h.landscape, None).into_iter().find(|t| t.kind.id == "data-zone").unwrap();
        let e = crate::canvas::CanvasEdit::Create { kind: zone.kind.id.clone(), id: "z".into(), name: "Archive".into(), parent: zone.place.unwrap() };
        assert!(matches!(h.answer(&e, h.revision), crate::edit::HostAnswer::Accepted { .. }));
        assert_eq!(toolbox(&h.metamodel, &h.landscape, Some("z")).into_iter().find(|t| t.kind.id == "store").unwrap().place, Ok(Some("z".into())));
        assert_clean(&figure(Notation::Architecture, &h.landscape).unwrap());
    }

    pub(crate) fn assert_clean(f: &Figure) {
        {
            let what = f.notation.word();
            let solid: Vec<&Block> = f.blocks.iter().filter(|b| matches!(b.role, Role::Node | Role::Band | Role::Ledger)).collect();
            for (i, a) in solid.iter().enumerate() {
                for b in &solid[i + 1..] {
                    // A cross-cutting bar or banner never meets a node; nodes never meet each other.
                    assert!(!meets(&a.rect, &b.rect), "{what}: {} and {} overlap", a.name, b.name);
                }
            }
            for b in &f.blocks {
                for t in &b.runs {
                    assert!(inside(&t.rect, &b.rect), "{what}: \"{}\" sticks out of {}", t.text, b.name);
                    assert!(close_w(&t.text, t.size, t.bold) <= t.rect.w + 1.0, "{what}: \"{}\" is wider than its room", t.text);
                }
            }
            for b in f.blocks.iter().filter(|b| b.role == Role::Chip) {
                let node = b.id.split('/').next().and_then(|id| f.block(id)).or_else(|| f.block(b.id.rsplit_once('/')?.0)).expect("a chip's node");
                assert!(inside(&b.rect, &node.rect), "{what}: chip {} outside its node", b.name);
            }
            let labels: Vec<&Run> = f.wires.iter().filter_map(|w| w.label.as_ref()).collect();
            for (i, l) in labels.iter().enumerate() {
                for b in solid.iter().filter(|b| b.role != Role::Band || f.notation != Notation::Layers) {
                    assert!(!meets(&l.rect, &b.rect), "{what}: label \"{}\" covers {}", l.text, b.name);
                }
                for m in &labels[i + 1..] {
                    assert!(!meets(&l.rect, &m.rect), "{what}: labels \"{}\" and \"{}\" overlap", l.text, m.text);
                }
            }
            for w in &f.wires {
                for s in w.points.windows(2) {
                    for b in f.blocks.iter().filter(|b| b.role == Role::Node) {
                        // A shaped node is met on its outline, inside its box: test its middle.
                        let core = if b.shape == Outline::Box { b.rect } else { crate::kit::inner(&b.shape, b.rect) };
                        assert!(!crosses(s[0], s[1], &core), "{what}: wire {} runs through {}", w.name, b.name);
                    }
                }
            }
        }
    }

    /// The wires `ids` (to or from a cross-cutting bar) share no stretch of line, end point or
    /// arrowhead with any other wire nor run under its label, and their labels sit on no other
    /// wire, box or frame line.
    pub(crate) fn assert_bar_wires_clear(f: &Figure, ids: &[&str]) {
        let near = |a: Point, b: Point| (a.x - b.x).abs() < 0.5 && (a.y - b.y).abs() < 0.5;
        for w in f.wires.iter().filter(|w| ids.contains(&w.id.as_str())) {
            let ends = [w.points[0], *w.points.last().unwrap()];
            for o in f.wires.iter().filter(|o| o.id != w.id) {
                for e in [o.points[0], *o.points.last().unwrap()] {
                    assert!(ends.iter().all(|p| !near(*p, e)), "{} and {} attach at one point {e:?}", w.id, o.id);
                }
                for s in w.points.windows(2) {
                    for t in o.points.windows(2) {
                        assert!(!along(s[0], s[1], t[0], t[1]), "{} runs along {}: {:?} and {:?}", w.id, o.id, s, t);
                    }
                    if let Some(l) = &o.label {
                        assert!(!crate::kit::hits(s[0], s[1], &l.rect), "{} runs under label \"{}\" of {}", w.id, l.text, o.id);
                    }
                }
                if let Some(l) = &w.label {
                    assert!(o.points.windows(2).all(|t| !crate::kit::hits(t[0], t[1], &l.rect)), "label \"{}\" of {} sits on {}", l.text, w.id, o.id);
                }
            }
            let Some(l) = &w.label else { continue };
            for b in &f.blocks {
                let clear = if b.role == Role::Scope { !meets(&l.rect, &b.rect) || inside(&l.rect, &r(b.rect.x + 1.0, b.rect.y + 1.0, b.rect.w - 2.0, b.rect.h - 2.0)) } else { !meets(&l.rect, &b.rect) };
                assert!(clear, "label \"{}\" of {} sits on {}", l.text, w.id, b.name);
            }
        }
    }

    #[test]
    fn layout_is_deterministic_and_svg_is_complete() {
        assert_eq!(gallery(), gallery());
        for f in gallery() {
            let s = svg(&f);
            assert_eq!(s, svg(&f));
            assert!(s.starts_with("<svg") && s.ends_with("</svg>\n"));
            for b in f.blocks.iter().filter(|b| b.role == Role::Node) {
                assert!(s.contains(&xml(&b.name)), "{} names {} for assistive technology", f.notation.word(), b.name);
            }
        }
    }

    #[test]
    fn nodes_sit_in_their_scopes_and_scopes_nest() {
        for (n, l) in [(Notation::Architecture, web_shop()), (Notation::CurrentState, statistics_office()), (Notation::Deployment, production()), (Notation::Nested, blast_radius())] {
            let f = figure(n, &l).unwrap();
            for c in &l.components {
                if let Some(s) = &c.scope
                    && let (Some(node), Some(zone)) = (f.block(&c.id), f.block(s))
                {
                    assert!(inside(&node.rect, &zone.rect), "{}: {} is inside {}", n.word(), c.name, s);
                }
            }
            for s in &l.scopes {
                if let (Some(p), Some(a), Some(b)) = (&s.parent, f.block(&s.id), s.parent.as_deref().and_then(|p| f.block(p))) {
                    assert!(inside(&a.rect, &b.rect), "{} inside {p}", s.name);
                }
            }
        }
        // Flow runs left to right: the browser is left of the gateway, the gateway of the services.
        let f = figure(Notation::Architecture, &web_shop()).unwrap();
        let x = |id: &str| f.block(id).unwrap().rect.x;
        assert!(x("browser") < x("gateway") && x("gateway") < x("orders") && x("orders") < x("db"));
        // Layers stack top to bottom in the given order; medallion tiers left to right.
        let f = figure(Notation::Layers, &app_stack()).unwrap();
        let ys: Vec<f32> = app_stack().scopes.iter().map(|s| f.block(&s.id).unwrap().rect.y).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]));
        let f = figure(Notation::Medallion, &survey_tiers()).unwrap();
        let xs: Vec<f32> = survey_tiers().scopes.iter().map(|s| f.block(&s.id).unwrap().rect.x).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]));
    }

    // The screenshot's case: nine model classes three scopes deep wrap into a grid shaped like
    // the canvas instead of one row; two wide classes stack, as a column fits a 4:3 canvas larger.
    #[test]
    fn nested_cards_wrap_into_a_grid_shaped_like_the_canvas() {
        let nest = |id: &str, parent: &str| Scope { parent: Some(parent.into()), ..scope(id, id, "") };
        let names = ["DiagramCreateRequest", "DiagramMembersAddRequest", "DiagramMembersRead", "DiagramModelRead", "DiagramRead", "ModelSearchResult", "DiagramStateRead", "DiagramStateUpdateRequest", "DiagramStateUpdateResult"];
        let l = Landscape {
            title: "Inside".into(),
            scopes: vec![scope("component", "digitalrust-client-http", ""), nest("function", "component"), nest("http", "function")],
            components: names.iter().map(|n| comp(n, n, "http", "", "")).collect(),
            ..Landscape::default()
        };
        let f = figure(Notation::Nested, &l).unwrap();
        assert_clean(&f);
        let http = f.block("http").unwrap().rect;
        let ys: BTreeSet<i32> = names.iter().map(|n| f.block(n).unwrap().rect.y as i32).collect();
        assert!(ys.len() > 1, "one row: {ys:?}");
        for n in names {
            assert!(inside(&f.block(n).unwrap().rect, &http), "{n} outside its scope");
        }
        // One row was about 9:1; the grid is within a factor of 1.5 of the canvas's shape.
        let ratio = f.bounds.w / f.bounds.h;
        assert!((ratio / NESTED_ASPECT).ln().abs() < 0.4, "aspect {ratio}");
        let two = Landscape { components: l.components[..2].to_vec(), ..l };
        let f = figure(Notation::Nested, &two).unwrap();
        assert_eq!(f.block(names[0]).unwrap().rect.x, f.block(names[1]).unwrap().rect.x);
    }

    #[test]
    fn a_nested_level_takes_the_width_of_its_widest_element() {
        let l = blast_radius();
        let f = figure(Notation::Nested, &l).unwrap();
        let width = |id: &str| f.block(id).unwrap().rect.w;
        let parents: Vec<Option<&str>> = l.scopes.iter().map(|s| s.parent.as_deref()).chain(l.components.iter().map(|c| c.scope.as_deref())).collect();
        for p in parents {
            let level: Vec<f32> = l.scopes.iter().filter(|s| s.parent.as_deref() == p).map(|s| width(&s.id)).chain(l.components.iter().filter(|c| p.is_some() && c.scope.as_deref() == p).map(|c| width(&c.id))).collect();
            assert!(level.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "level {p:?}: {level:?}");
        }
    }

    #[test]
    fn the_delta_names_every_change_and_keeps_the_mental_map() {
        let (b, a) = order_flow();
        let entries: Vec<(String, &str)> = ledger(&b, &a).into_iter().map(|e| (e.id, e.change)).collect();
        let want = [("api", "CHANGED"), ("queue", "ADDED"), ("worker", "MOVED"), ("dispatcher", "REMOVED"), ("enqueue", "ADDED"), ("fulfil", "REWIRED"), ("dispatch", "REMOVED")];
        assert_eq!(entries, want.iter().map(|(i, c)| (i.to_string(), *c)).collect::<Vec<_>>());
        let f = delta(&b, &a).unwrap();
        // Before's then After's, each panel's ids prefixed with its side.
        let at = |id: &str| ["before", "after"].iter().filter_map(|side| f.block(&format!("{side}/{id}")).filter(|x| x.role == Role::Node)).map(|x| x.rect).collect::<Vec<_>>();
        // Retained and unmoved: the same place in both panels, up to the panel offset.
        let (s, api, store) = (at("shop"), at("api"), at("store"));
        assert_eq!(s.len(), 2);
        let dx = s[1].x - s[0].x;
        for v in [&api, &store] {
            assert_eq!((v[1].x - v[0].x, v[1].y), (dx, v[0].y));
        }
        let w = at("worker");
        assert_ne!(w[1].x - w[0].x, dx, "the moved worker is elsewhere after");
        assert!(f.blocks.iter().any(|x| x.id == "before/dispatcher" && x.dashed), "the removed dispatcher is dashed");
        assert!(f.blocks.iter().filter(|x| x.role == Role::Ledger).count() == 7);
        assert!(f.block("after/queue").unwrap().name.contains("+ ADDED") && f.block("after/api").unwrap().name.contains("Δ CHANGED"));
        assert!(f.wires.iter().any(|w| w.id == "after/fulfil" && w.name.contains("↻ REWIRED")));
        let ids: Vec<&str> = f.blocks.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len(), "every block id is unique");
        // ADR-023: a retained component is drawn twice, under two keys, showing one element.
        let api: Vec<&str> = f.blocks.iter().filter(|x| x.role == Role::Node && x.source == Source::Element("api".into())).map(|x| x.id.as_str()).collect();
        assert_eq!(api, ["before/api", "after/api"]);
        let same = delta(&a, &a).unwrap();
        assert_eq!(same.notes, vec!["The two snapshots are the same: there is no change to show.".to_owned()]);
    }

    #[test]
    fn a_high_level_without_phases_draws_components_and_connections() {
        let mut l = analytics_stack();
        l.scopes.clear();
        l.components.iter_mut().for_each(|c| c.scope = None);
        let f = figure(Notation::HighLevel, &l).unwrap();
        assert_clean(&f);
        assert!(f.blocks.iter().all(|b| b.role != Role::Band && b.role != Role::Scope), "no bars, banners or invented cluster");
        assert_eq!(f.blocks.iter().filter(|b| b.role == Role::Node).count(), l.components.len());
        assert_eq!(f.wires.len(), l.links.len(), "every connection is drawn");
        assert!(f.wires.iter().all(|w| w.source == Source::Relationship(w.id.clone())));
    }

    #[test]
    fn a_high_level_with_phases_draws_links_to_its_bars() {
        let base = figure(Notation::HighLevel, &analytics_stack()).unwrap();
        let mut l = analytics_stack();
        let new = [("b1", "notebooks", "airflow"), ("b2", "keycloak", "superset"), ("b3", "minio", "airflow"), ("b4", "airflow", "keycloak")];
        l.links.extend(new.iter().map(|(id, a, b)| link(id, a, b, "")));
        l.links.push(Link { label: "auth".into(), ..link("b5", "keycloak", "notebooks", "") });
        l.links.push(link("x", "nifi", "ingest", ""));
        let f = figure(Notation::HighLevel, &l).unwrap();
        assert_clean(&f);
        assert_bar_wires_clear(&f, &["b1", "b2", "b3", "b4", "b5"]);
        let on_edge = |p: Point, b: &Rect| (((p.x - b.x).abs() < 0.01 || (p.x - b.x - b.w).abs() < 0.01) && b.y - 0.01 <= p.y && p.y <= b.y + b.h + 0.01) || (((p.y - b.y).abs() < 0.01 || (p.y - b.y - b.h).abs() < 0.01) && b.x - 0.01 <= p.x && p.x <= b.x + b.w + 0.01);
        for (id, from, to) in new.iter().copied().chain([("b5", "keycloak", "notebooks")]) {
            let w = f.wires.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("{id} is drawn"));
            assert_eq!(w.source, Source::Relationship(id.into()));
            assert!(on_edge(w.points[0], &f.block(from).unwrap().rect), "{id} leaves {from}: {:?}", w.points);
            assert!(on_edge(*w.points.last().unwrap(), &f.block(to).unwrap().rect), "{id} ends on {to}: {:?}", w.points);
            let bars: Vec<Rect> = f.blocks.iter().filter(|b| b.role == Role::Band && l.component(&b.id).is_some()).map(|b| b.rect).collect();
            for s in w.points.windows(2) {
                assert!(bars.iter().all(|b| !crosses(s[0], s[1], b)), "{id} runs through no bar");
            }
        }
        // The lowest box in its column meets the top bar straight down at its column.
        let b1 = &f.wires.iter().find(|w| w.id == "b1").unwrap().points;
        assert!(b1.len() == 2 && (b1[0].x - b1[1].x).abs() < 0.01 && b1[1].y == f.block("airflow").unwrap().rect.y, "{b1:?}");
        assert_eq!(f.notes, vec!["NiFi to Ingestion (x) is not drawn: an end is not a box or bar here.".to_owned()]);
        assert_eq!(f.blocks, base.blocks, "the blocks stay where they were");
        assert_eq!(f.wires.iter().filter(|w| base.wires.iter().any(|b| b.id == w.id)).collect::<Vec<_>>(), base.wires.iter().collect::<Vec<_>>(), "the other wires stay");
    }

    #[test]
    fn an_artifact_carries_its_element_id() {
        let mut l = production();
        l.components[1].artifact_ids = vec!["app:web".into()];
        let f = figure(Notation::Deployment, &l).unwrap();
        assert_eq!(f.block("web/0").unwrap().source, Source::Element("app:web".into()));
        assert_eq!(f.block("web/1").unwrap().source, Source::Element("web".into()), "no id: the host node");
        assert_eq!(f, figure(Notation::Deployment, &production()).map(|mut g| {
            g.blocks.iter_mut().filter(|b| b.id == "web/0").for_each(|b| b.source = Source::Element("app:web".into()));
            g
        }).unwrap(), "only the reference changes");
    }

    #[test]
    fn a_zone_to_node_hosting_link_is_drawn_with_its_id_and_direction() {
        let mut l = production();
        l.links.push(link("h1", "edge", "web", "hosts"));
        l.links.push(link("h2", "data", "cdn", "hosts"));
        l.links.push(link("h3", "data", "web", "hosts"));
        let f = figure(Notation::Deployment, &l).unwrap();
        for (id, zone, node) in [("h1", "edge", "web"), ("h2", "data", "cdn"), ("h3", "data", "web")] {
            let w = f.wires.iter().find(|w| w.id == id).unwrap();
            assert_eq!(w.source, Source::Relationship(id.into()));
            let (z, n, (a, b)) = (f.block(zone).unwrap().rect, f.block(node).unwrap().rect, (w.points[0], *w.points.last().unwrap()));
            assert!((a.x - z.x).abs() < 0.01 || (a.x - z.x - z.w).abs() < 0.01, "{id} leaves its zone's side");
            assert!((b.x - n.x).abs() < 0.01 || (b.x - n.x - n.w).abs() < 0.01, "{id} ends at its node");
            assert!(w.points.iter().skip(1).all(|p| !(z.x < p.x && p.x < z.x + z.w)), "{id} does not run back into its zone");
            assert_eq!(w.label.as_ref().unwrap().text, "hosts");
        }
        // To a neighbouring column, from either side: a direct Z, never over the zones.
        for id in ["h1", "h3"] {
            let w = f.wires.iter().find(|w| w.id == id).unwrap();
            assert!(w.points.len() <= 4 && w.points.iter().all(|p| p.y >= 0.0), "{id} is direct: {:?}", w.points);
        }
        // EuroCom's shape: two zones host the node between them, and a node-to-node link joins
        // the lower nodes of the outer zones. It runs under the bottom, crossing neither.
        let l = Landscape {
            scopes: vec![scope("a", "A", ""), scope("b", "B", ""), scope("c", "C", "")],
            components: vec![comp("a1", "A1", "a", "", ""), comp("a2", "A2", "a", "", ""), comp("a3", "A3", "a", "", ""), comp("x", "X", "b", "", ""), comp("c1", "C1", "c", "", ""), comp("c2", "C2", "c", "", "")],
            links: vec![link("n", "c2", "a3", ""), link("ha", "a", "x", "hosts"), link("hc", "c", "x", "hosts")],
            ..Landscape::default()
        };
        let e = figure(Notation::Deployment, &l).unwrap();
        let wire = |id: &str| e.wires.iter().find(|w| w.id == id).unwrap();
        let box_of = |a: Point, b: Point| (a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
        let touch = |p: (f32, f32, f32, f32), q: (f32, f32, f32, f32)| p.0 <= q.1 && q.0 <= p.1 && p.2 <= q.3 && q.2 <= p.3;
        for id in ["ha", "hc"] {
            assert!(wire(id).points.len() <= 4 && wire(id).points.iter().all(|p| p.y >= 0.0), "{id} is direct");
            for s in wire(id).points.windows(2) {
                assert!(wire("n").points.windows(2).all(|t| !touch(box_of(s[0], s[1]), box_of(t[0], t[1]))), "{id} does not meet n");
            }
        }
        // Only the shared ports fan out: the layout and every other wire's identity stay.
        let base = figure(Notation::Deployment, &production()).unwrap();
        let ids = |f: &Figure| f.wires.iter().filter(|w| !w.id.starts_with('h')).map(|w| (w.id.clone(), w.label.as_ref().map(|r| r.text.clone()))).collect::<Vec<_>>();
        assert_eq!((&f.blocks, ids(&f)), (&base.blocks, ids(&base)), "nothing else changes");
    }

    #[test]
    fn bad_snapshots_are_refused_and_budgets_are_noted() {
        let mut l = web_shop();
        l.links.push(link("bad", "browser", "nowhere", ""));
        assert_eq!(figure(Notation::Architecture, &l).map(|_| ()), Err("link bad ends at an unknown nowhere".into()));
        let mut l = blast_radius();
        l.scopes[0].parent = Some("subnet".into());
        assert_eq!(figure(Notation::Nested, &l).map(|_| ()), Err("scope Organisation is inside itself".into()));
        let mut l = web_shop();
        l.components[1].id = "orders".into();
        assert!(figure(Notation::Architecture, &l).is_err());
        let mut l = production();
        for i in 0..3 {
            l.components.push(comp(&format!("extra{i}"), &format!("Extra {i}"), "app", "VM", ""));
        }
        let f = figure(Notation::Deployment, &l).unwrap();
        assert_eq!(f.notes, vec!["8 infrastructure nodes, over the 6 this diagram reads well with; draw one deployment diagram per environment.".to_owned()]);
        let mut l = app_stack();
        l.links.push(link("x", "ui", "os", ""));
        assert!(figure(Notation::Layers, &l).unwrap().notes.iter().any(|n| n.contains("not drawn")));
    }
}
