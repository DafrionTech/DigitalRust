//! ADR-023 step 9's proof: every catalogue diagram editable, linked to a model on a server.
//!
//! `cargo run --example catalogue_editor` starts a server on a local port whose model is the
//! EuroCom reference twin as Dafrion Core drew it (`examples/eurocom`, captured at one revision),
//! Customer Inquiry's GenApp model, and labelled fixtures; it saves one diagram per catalogue
//! type, each with its role bindings, and the client edits them over HTTP. A diagram is drawn from
//! EuroCom wherever EuroCom asserts what it needs; otherwise from Customer Inquiry (the swimlane and
//! data flow) or a fixture, and the page says which, and why. `-- --in-process` skips HTTP;
//! diagrams and the model's accepted changes are kept under
//! `$XDG_DATA_HOME/digitalrust/catalogue-editor` (or `~/.local/share/...`), `-- --data DIR`
//! elsewhere, `-- --memory` nowhere. Changes go to this demonstration's copy of the models, never
//! to the twin. Headless: `-- --memory --scene KEY --snap out.png`.
//!
//! On every page: select a mark, then Edit values (what it shows: a column, a date, a value, a
//! position) and Propose values; Connect from/to selected (Link as: which relationship);
//! Propose new element (New as: which kind); Propose label; Delete from model; Remove from diagram,
//! Show removed, Add existing; Save, Reopen. Flow steps also drag to another cell.

#![forbid(unsafe_code)]

#[path = "eurocom/mod.rs"]
#[allow(dead_code)]
mod eurocom;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use digitalrust_axum::{Callers, DiagramAccess, ModelAccess};
use digitalrust_conformance::customer_inquiry_model as ci;
use digitalrust_runtime::iam::Caller;
use digitalrust_view::{
    BindingDirection, BindingSpec, CustomBinding, DIAGRAM_WIRE_SCHEMA_VERSION, DiagramCreateRequest, DiagramModelRead, DiagramStore, FileDiagramStore, FileModelSource, MemoryDiagramStore,
    MemoryModel, ModelElementV1, ModelRelationshipV1, ModelSource, RoleName, ViewId, allow_all, create_diagram, read_diagram,
};
use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::flow_editor::{self, FlowServer, FlowSession, HasFlowSession, LinkedSession, Local, Remote};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::Point;
use dionysus_visualization::architecture::Notation;
use dionysus_visualization::editing::{DiagramEditor, LinkedEditor};
use dionysus_visualization::flow::StepKind;
use dionysus_visualization::flow_edit::{FlowBinding, FlowEditor, LaneRule};
use dionysus_visualization::linked_fixtures::{self, Fixture};
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (900.0, 520.0);
const TOKEN: &str = "catalogue-editor-token";
const DAF_MODEL: &str = "https://freetakteam.github.io/DAF/model#";
const DAF_PROPERTY: &str = "https://freetakteam.github.io/DAF/property#";
const DAF_REL: &str = "https://freetakteam.github.io/DAF/relationship#";
const GROUPS: [&str; 7] = ["Structure and architecture", "Flow and process", "Models and dependencies", "Hierarchy and sets", "Planning and time", "Data charts", "Strategy and spatial"];

fn daf(c: &str) -> String {
    format!("{DAF_MODEL}{c}")
}
fn dprop(p: &str) -> String {
    format!("{DAF_PROPERTY}{p}")
}
fn drel(k: &str) -> String {
    format!("{DAF_REL}{k}")
}

/// Where a diagram's data comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The EuroCom twin as Core drew it, at this revision.
    EuroCom(String),
    CustomerInquiry,
    /// A fixture, with why EuroCom could not draw it.
    Fixture(String),
}

impl Origin {
    pub fn word(&self) -> &'static str {
        match self {
            Origin::EuroCom(_) => "EuroCom",
            Origin::CustomerInquiry => "Customer Inquiry",
            Origin::Fixture(_) => "fixture",
        }
    }
}

/// One saved diagram of the proof.
#[derive(Clone, Debug)]
pub struct Spec {
    pub notation: Notation,
    pub iri: String,
    pub title: String,
    pub bindings: Vec<CustomBinding>,
    pub parameters: BTreeMap<String, String>,
    pub members: Vec<String>,
    pub origin: Origin,
}

fn res(role: &str, classes: &[String]) -> CustomBinding {
    CustomBinding { role: RoleName::new(role).expect("snake_case"), class_iris: classes.to_vec(), binding: BindingSpec::Resource {} }
}
fn prop(role: &str, classes: &[String], p: &str) -> CustomBinding {
    CustomBinding { role: RoleName::new(role).expect("snake_case"), class_iris: classes.to_vec(), binding: BindingSpec::Property { predicate: dprop(p) } }
}
fn rel(role: &str, classes: &[String], kind: &str, out: bool) -> CustomBinding {
    CustomBinding { role: RoleName::new(role).expect("snake_case"), class_iris: classes.to_vec(), binding: BindingSpec::Relationship { relationship_type: drel(kind), direction: if out { BindingDirection::Outgoing } else { BindingDirection::Incoming } } }
}

/// EuroCom as one model: every element and relationship Core drew, their asserted values merged.
pub fn eurocom_model() -> MemoryModel {
    let mut elements: BTreeMap<&str, ModelElementV1> = BTreeMap::new();
    let mut relationships: BTreeMap<&str, ModelRelationshipV1> = BTreeMap::new();
    for c in eurocom::CAPTURES {
        for n in c.nodes {
            let e = elements.entry(n.iri).or_insert_with(|| ModelElementV1 { iri: n.iri.into(), kind: daf(n.class), label: n.label.into(), properties: BTreeMap::new() });
            for (k, v) in n.values {
                e.properties.insert(dprop(k), (*v).into());
            }
        }
        for l in c.links {
            relationships.entry(l.iri).or_insert_with(|| ModelRelationshipV1 { iri: l.iri.into(), kind: drel(l.kind), source: l.source.into(), target: l.target.into(), label: words(l.kind), properties: BTreeMap::new() });
        }
    }
    MemoryModel { elements: elements.into_values().collect(), relationships: relationships.into_values().collect() }
}

/// "dGoalAggregatesGoal" → "goal aggregates goal".
fn words(kind: &str) -> String {
    let mut s = String::new();
    for (i, ch) in kind.trim_start_matches('d').chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            s.push(' ');
        }
        s.extend(ch.to_lowercase());
    }
    s
}

/// How a EuroCom capture reads as `n`: its bindings and parameters, from the roles Core gave.
fn eurocom_binding(n: Notation) -> Option<(Vec<CustomBinding>, BTreeMap<String, String>)> {
    let c = eurocom::capture(n.key())?;
    let classes = |role: &str| -> Vec<String> { c.nodes.iter().filter(|x| role.is_empty() || x.role == role).map(|x| daf(x.class)).collect::<BTreeSet<_>>().into_iter().collect() };
    let kinds: Vec<&str> = c.links.iter().map(|l| l.kind).collect::<BTreeSet<_>>().into_iter().collect();
    let all = classes("");
    let links = |role: &str, from: &[String], out: bool| kinds.iter().map(|k| rel(role, from, k, out)).collect::<Vec<_>>();
    let p = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<BTreeMap<_, _>>();
    use Notation::*;
    let b = match n {
        Architecture | CurrentState | HighLevel => {
            let mut b = vec![res("component", &all)];
            b.extend(links("link", &all, true));
            if n == CurrentState {
                b.push(prop("group", &all, "ApplicationType"));
            }
            (b, p(&[]))
        }
        Deployment => (vec![res("scope", &classes("zone")), res("component", &classes("host")), rel("contains", &classes("zone"), "dLocationHostsNode", true), rel("artifact", &classes("host"), "dApplicationRunsInNode", true)], p(&[])),
        Nested => (vec![res("scope", &classes("container")), res("component", &classes("member")), rel("contains", &classes("container"), "dNetworkContainsNode", true)], p(&[])),
        Dependency => {
            let mut b = vec![res("node", &all)];
            b.extend(links("depends", &all, true));
            (b, p(&[]))
        }
        Schema => (vec![res("table", &all)], p(&[])),
        Tree => (vec![res("node", &all), rel("parent", &all, "dGoalAggregatesGoal", false)], p(&[])),
        OrgChart => (vec![res("node", &all), rel("parent", &classes("member"), "dRoleisAssociatedToOrganization", true)], p(&[])),
        Pyramid => (vec![res("level", &all), prop("rank", &all, "Priority")], p(&[])),
        Venn => (vec![res("set", &classes("set")), res("member", &classes("member")), rel("in_set", &classes("member"), "dResourceSupportsCapability", true)], p(&[])),
        Treemap => (vec![res("part", &all), prop("value", &all, "amount")], p(&[("unit", "FTE")])),
        Flywheel => (vec![res("stage", &all)], p(&[])),
        Timeline => (vec![res("event", &all), prop("date", &all, "startDate")], p(&[])),
        Gantt => (vec![res("task", &classes("item")), prop("start", &classes("item"), "startDate"), prop("end", &classes("item"), "finishDate"), rel("lane", &classes("item"), "dInitiativeIncreasesMaturityOf", true)], p(&[])),
        Kanban => (vec![res("card", &all), prop("column", &all, "status")], p(&[])),
        Bar => (vec![res("category", &all), prop("value", &all, "amount")], p(&[("unit", "FTE")])),
        Scatter | Quadrant => (vec![res("item", &all), prop("x", &all, "Criticality"), prop("y", &all, "Risk")], p(&[])),
        Heatmap => (vec![res("row", &all), prop("value", &all, "Criticality"), prop("value", &all, "Risk")], p(&[])),
        _ => return None,
    };
    Some(b)
}

/// The flows: EuroCom's processes, Customer Inquiry's lanes, and a fixture state machine.
fn flow_binding(n: Notation) -> FlowBinding {
    let ci_lanes = || LaneRule { owners: vec![ci::daf("dController")], owns: ci::OWNED_OPERATION.into(), others: vec![(ci::daf("dPhysicalService"), "CICS".into()), (ci::daf("dModelClass"), "Data".into()), (ci::daf("dTable"), "Data".into())], other: "Other".into() };
    match n {
        Notation::Swimlane => FlowBinding { notation: n, steps: vec![(ci::daf("dPhysicalService"), StepKind::Start), (ci::daf("dController"), StepKind::Action), (ci::daf("dRule"), StepKind::Decision), (ci::daf("dModelClass"), StepKind::Data), (ci::daf("dTable"), StepKind::Store)], lanes: Some(ci_lanes()), new_link_kind: ci::rel("dActionKey"), new_step_kind: ci::daf("dController") },
        Notation::DataFlow => FlowBinding { notation: n, steps: vec![(ci::daf("dPhysicalService"), StepKind::Entity), (ci::daf("dController"), StepKind::Process), (ci::daf("dRule"), StepKind::Process), (ci::daf("dModelClass"), StepKind::Store), (ci::daf("dTable"), StepKind::Store)], lanes: Some(ci_lanes()), new_link_kind: ci::rel("dActionKey"), new_step_kind: ci::daf("dController") },
        Notation::StateMachine => FlowBinding { notation: n, steps: vec![(linked_fixtures::class("initial"), StepKind::Initial), (linked_fixtures::class("state"), StepKind::State), (linked_fixtures::class("final"), StepKind::Final)], lanes: None, new_link_kind: linked_fixtures::rel("transition"), new_step_kind: linked_fixtures::class("state") },
        _ => FlowBinding { notation: n, steps: eurocom::capture(n.key()).map(|c| c.nodes.iter().map(|x| daf(x.class)).collect::<BTreeSet<_>>().into_iter().map(|k| (k, StepKind::Action)).collect()).unwrap_or_default(), lanes: None, new_link_kind: drel("dProcessFlowsToProcess"), new_step_kind: daf("dBusinessProcess") },
    }
}

/// A fixture state machine: placed, paid, shipped.
fn state_machine_fixture() -> MemoryModel {
    let e = |slug: &str, c: &str, label: &str| ModelElementV1 { iri: format!("urn:fixture:state-machine:{slug}"), kind: linked_fixtures::class(c), label: label.into(), properties: BTreeMap::new() };
    let t = |a: &str, b: &str, label: &str| ModelRelationshipV1 { iri: format!("urn:fixture:state-machine:rel:{a}:{b}"), kind: linked_fixtures::rel("transition"), source: format!("urn:fixture:state-machine:{a}"), target: format!("urn:fixture:state-machine:{b}"), label: label.into(), properties: BTreeMap::new() };
    MemoryModel { elements: vec![e("init", "initial", ""), e("placed", "state", "Placed"), e("paid", "state", "Paid"), e("shipped", "state", "Shipped"), e("done", "final", "")], relationships: vec![t("init", "placed", ""), t("placed", "paid", "pay"), t("paid", "shipped", "ship"), t("shipped", "done", "")] }
}

/// The proof's model: EuroCom, Customer Inquiry and the fixtures, in one source.
pub fn model() -> MemoryModel {
    let mut m = eurocom_model();
    let ci = ci::model();
    m.elements.extend(ci.elements);
    m.relationships.extend(ci.relationships);
    let sm = state_machine_fixture();
    m.elements.extend(sm.elements);
    m.relationships.extend(sm.relationships);
    for n in Notation::ALL {
        if let Some(fx) = linked_fixtures::fixture(n) {
            m.elements.extend(fx.model.elements);
            m.relationships.extend(fx.model.relationships);
        }
    }
    m
}

/// Whether `bindings` over `members` of `model` draw `n`, or why not.
fn draws(n: Notation, title: &str, bindings: &[CustomBinding], parameters: &BTreeMap<String, String>, members: &[String], model: &MemoryModel) -> Result<(), String> {
    let elements: Vec<ModelElementV1> = members.iter().filter_map(|m| model.element(m).cloned()).collect();
    let set: BTreeSet<&str> = members.iter().map(String::as_str).collect();
    let relationships = model.relationships.iter().filter(|r| set.contains(r.source.as_str()) && set.contains(r.target.as_str())).cloned().collect();
    let read = DiagramModelRead { schema_version: "1.0".into(), view_iri: format!("urn:digitalrust:catalogue:diagram:{}", n.key()), members_version: String::new(), revision: "1".into(), elements, relationships, unresolved: Vec::new() };
    let view = ViewId::new(read.view_iri.as_str()).map_err(|e| e.to_string())?;
    let figure = if is_flow(n) {
        let mut ed = FlowEditor::new(title, FlowBinding::from_definition(&definition(n, bindings, parameters, members)?)?, view);
        ed.load_model(&read);
        ed.figure
    } else {
        let mut ed = LinkedEditor::open(title, view, &definition(n, bindings, parameters, members)?)?;
        DiagramEditor::load_model(&mut ed, &read);
        ed.figure
    };
    match figure.notes.iter().find(|x| ["Not drawn", "Nothing to draw", "Not placed yet"].iter().any(|s| x.starts_with(s))) {
        Some(why) => Err(why.trim_start_matches("Not drawn: ").trim_start_matches("Not placed yet: ").trim_end_matches('.').to_owned()),
        None if figure.blocks.is_empty() => Err("nothing drawn".into()),
        None => Ok(()),
    }
}

fn definition(n: Notation, bindings: &[CustomBinding], parameters: &BTreeMap<String, String>, members: &[String]) -> Result<digitalrust_view::DiagramDefinition, String> {
    let (store, source) = (MemoryDiagramStore::default(), digitalrust_view::MemoryModelSource::new(model(), "urn:digitalrust:catalogue", allow_all));
    let iri = format!("urn:digitalrust:catalogue:probe:{}", n.key());
    let request = DiagramCreateRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: iri.clone(), diagram_type: n.key().replace('-', "_"), resources: members.to_vec(), bindings: bindings.to_vec(), parameters: parameters.clone() };
    create_diagram(&store, &source, &request).map_err(|e| e.to_string())?.definition.ok_or_else(|| "no definition".to_owned())
}

pub fn is_flow(n: Notation) -> bool {
    matches!(n, Notation::Flowchart | Notation::Swimlane | Notation::Process | Notation::DataFlow | Notation::StateMachine)
}

/// One saved diagram per catalogue type but the delta: EuroCom where it draws, else the rest.
pub fn specs() -> Vec<Spec> {
    let model = model();
    let revision = eurocom::CAPTURES.first().map_or(String::new(), |c| c.revision[..12].to_owned());
    let mut out = Vec::new();
    for n in Notation::ALL.into_iter().filter(|n| *n != Notation::Delta) {
        let iri = format!("urn:digitalrust:catalogue:diagram:{}", n.key());
        let title = format!("EuroCom — {}", n.word());
        let eurocom_members = eurocom::capture(n.key()).map(|c| c.nodes.iter().map(|x| x.iri.to_owned()).collect::<Vec<_>>());
        if is_flow(n) {
            let (members, origin, title) = match n {
                Notation::Swimlane | Notation::DataFlow => ([ci::SERVICE, ci::LGICUS01, ci::RULE_104, ci::LGICDB01, ci::RULE_140, ci::RULE_192, ci::RECORD, ci::TABLE].map(String::from).to_vec(), Origin::CustomerInquiry, format!("Customer Inquiry — {}", n.word())),
                Notation::StateMachine => (state_machine_fixture().elements.iter().map(|e| e.iri.clone()).collect(), Origin::Fixture("EuroCom asserts no states or transitions".into()), "Order lifecycle (fixture)".into()),
                _ => (eurocom_members.clone().unwrap_or_default(), Origin::EuroCom(revision.clone()), title.clone()),
            };
            let (bindings, parameters) = flow_binding(n).saved().expect("a valid flow binding");
            out.push(Spec { notation: n, iri, title, bindings, parameters, members, origin });
            continue;
        }
        let tried = match (eurocom_binding(n), &eurocom_members) {
            (Some((b, p)), Some(members)) => match draws(n, &title, &b, &p, members, &model) {
                Ok(()) => Some(Spec { notation: n, iri: iri.clone(), title: title.clone(), bindings: b, parameters: p, members: members.clone(), origin: Origin::EuroCom(revision.clone()) }),
                Err(why) => Some(fixture_spec(n, &iri, format!("EuroCom does not draw it: {why}"))),
            },
            _ => None,
        };
        let why = eurocom::native_gap(n.key()).unwrap_or_else(|| match n {
            Notation::StoryMap => "EuroCom's activities, use cases and stories carry no column or release value to place them by".into(),
            _ => "EuroCom asserts nothing this diagram needs".into(),
        });
        out.push(tried.unwrap_or_else(|| fixture_spec(n, &iri, why)));
    }
    out
}

fn fixture_spec(n: Notation, iri: &str, why: String) -> Spec {
    let Fixture { title, bindings, parameters, model, .. } = linked_fixtures::fixture(n).expect("a fixture for every linked notation");
    Spec { notation: n, iri: iri.into(), title, bindings, parameters, members: model.elements.iter().map(|e| e.iri.clone()).collect(), origin: Origin::Fixture(why) }
}

/// The server's store and model, in memory or in `data`, each diagram defined once.
pub fn seeded_in(data: Option<&Path>, specs: &[Spec]) -> (Arc<dyn DiagramStore>, Arc<dyn ModelSource>) {
    let (store, source): (Arc<dyn DiagramStore>, Arc<dyn ModelSource>) = match data {
        Some(dir) => (Arc::new(FileDiagramStore::new(dir.join("diagrams"))), Arc::new(FileModelSource::open(dir.join("model.json"), model, "urn:digitalrust:catalogue", allow_all).expect("the saved model is readable"))),
        None => (Arc::new(MemoryDiagramStore::default()), Arc::new(digitalrust_view::MemoryModelSource::new(model(), "urn:digitalrust:catalogue", allow_all))),
    };
    for s in specs {
        if read_diagram(store.as_ref(), &s.iri).expect("the store is readable").definition.is_some() {
            continue;
        }
        let request = DiagramCreateRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: s.iri.clone(), diagram_type: s.notation.key().replace('-', "_"), resources: s.members.clone(), bindings: s.bindings.clone(), parameters: s.parameters.clone() };
        create_diagram(store.as_ref(), source.as_ref(), &request).unwrap_or_else(|e| panic!("{}: {e}", s.notation.word()));
    }
    (store, source)
}

/// Serves `store` and `source` on a free local port, on a thread of its own; its address.
pub fn serve(store: Arc<dyn DiagramStore>, source: Arc<dyn ModelSource>) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        runtime.block_on(async move {
            let named = |caller: &Caller| matches!(caller, Caller::Named(_));
            let access: DiagramAccess = Arc::new(move |caller, _, _| named(caller));
            let model: ModelAccess = Arc::new(move |caller, _| named(caller));
            let app: axum::Router = digitalrust_axum::diagrams(Arc::clone(&store), Arc::clone(&access)).merge(digitalrust_axum::diagram_model(store, source, access, model)).layer(axum::Extension(Callers::default().with(TOKEN, "editor")));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a local port");
            tx.send(listener.local_addr().expect("an address").to_string()).expect("the client waits");
            axum::serve(listener, app).await.expect("the server runs");
        });
    });
    rx.recv().expect("the server starts")
}

#[derive(Clone)]
pub enum Link {
    Http(String),
    InProcess(Arc<dyn DiagramStore>, Arc<dyn ModelSource>),
}

impl Link {
    fn server(&self) -> Box<dyn FlowServer> {
        match self {
            Link::Http(a) => Box::new(Remote::new(a.clone(), Some(TOKEN)).expect("a client runtime")),
            Link::InProcess(store, source) => Box::new(Local { store: Arc::clone(store), source: Arc::clone(source) }),
        }
    }
}

/// The open page's session.
pub enum Open {
    Flow(Box<FlowSession>),
    Linked(Box<LinkedSession>),
    Failed(String, Box<ArchitectureView>),
}

pub struct Editor {
    pub look: Look,
    pub link: Link,
    pub specs: Vec<Spec>,
    pub page: usize,
    pub open: Open,
    pub data: Option<PathBuf>,
}

/// Opens `spec` from the server.
pub fn open(link: &Link, spec: &Spec) -> Open {
    let failed = |e: String| Open::Failed(e, Box::new(ArchitectureView::new(dionysus_visualization::models::example(Notation::Architecture).expect("an example"), SIZE)));
    if is_flow(spec.notation) {
        match FlowSession::open_saved(&spec.iri, &spec.title, link.server(), SIZE) {
            Ok(s) => Open::Flow(Box::new(s)),
            Err(e) => failed(e),
        }
    } else {
        match LinkedSession::open_saved(&spec.iri, &spec.title, link.server(), SIZE) {
            Ok(s) => Open::Linked(Box::new(s)),
            Err(e) => failed(e),
        }
    }
}

impl Editor {
    pub fn new(link: Link, specs: Vec<Spec>) -> Editor {
        let open = open(&link, &specs[0]);
        Editor { look: Look::default(), link, specs, page: 0, open, data: None }
    }

    pub fn show(&mut self, page: usize) {
        self.page = page;
        self.open = open(&self.link, &self.specs[page]);
    }

    pub fn show_key(&mut self, key: &str) {
        if let Some(i) = self.specs.iter().position(|s| s.notation.key() == key) {
            self.show(i);
        }
    }

    pub fn linked(&mut self) -> &mut LinkedSession {
        match &mut self.open {
            Open::Linked(s) => s,
            _ => panic!("the open page is not a linked diagram"),
        }
    }
}

impl HasFlowSession<FlowEditor> for Editor {
    fn flow(&self) -> &FlowSession {
        match &self.open {
            Open::Flow(s) => s,
            _ => unreachable!("only a flow page's controls reach its session"),
        }
    }
    fn flow_mut(&mut self) -> &mut FlowSession {
        match &mut self.open {
            Open::Flow(s) => s,
            _ => unreachable!("only a flow page's controls reach its session"),
        }
    }
}

impl HasFlowSession<LinkedEditor> for Editor {
    fn flow(&self) -> &LinkedSession {
        match &self.open {
            Open::Linked(s) => s,
            _ => unreachable!("only a linked page's controls reach its session"),
        }
    }
    fn flow_mut(&mut self) -> &mut LinkedSession {
        match &mut self.open {
            Open::Linked(s) => s,
            _ => unreachable!("only a linked page's controls reach its session"),
        }
    }
}

impl HasArchitectureView for Editor {
    fn arch(&self) -> &ArchitectureView {
        match &self.open {
            Open::Flow(s) => &s.av,
            Open::Linked(s) => &s.av,
            Open::Failed(_, av) => av,
        }
    }
    fn arch_mut(&mut self) -> &mut ArchitectureView {
        match &mut self.open {
            Open::Flow(s) => &mut s.av,
            Open::Linked(s) => &mut s.av,
            Open::Failed(_, av) => av,
        }
    }
    fn dropped_at(&mut self, block: &str, id: &str, from: Point, at: Point) -> bool {
        match &mut self.open {
            Open::Flow(s) => s.dropped(block, id, from, at),
            Open::Linked(s) => s.dropped(block, id, from, at),
            Open::Failed(..) => false,
        }
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn view(s: &Editor, cx: &mut Cx<Editor>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let mut nav = col().gap(k.s(2.0));
    for g in GROUPS {
        nav = nav.child(text(g.to_uppercase()).font(k.ty.small_medium).color(k.c.text_weak).role("heading"));
        for (i, spec) in s.specs.iter().enumerate().filter(|(_, sp)| sp.notation.group() == g) {
            let on = i == s.page;
            let label = format!("{} · {}", capitalised(spec.notation.word()), spec.origin.word());
            nav = nav.child(Button::new(label.clone()).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost }).on_press(move |s: &mut Editor| s.show(i)).build(k).press_on_return().label(format!("{label}{}", if on { ", shown" } else { "" })));
        }
    }
    let sidebar = col()
        .key("nav")
        .w(k.s(260.0))
        .h_full()
        .padding(k.s(12.0))
        .gap(k.s(8.0))
        .fill(k.chrome)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(heading("Editable catalogue", k))
        .child(text(format!("{} diagrams linked to the model on the server; the architecture delta compares two revisions and is drawn, not edited.", s.specs.len())).font(k.ty.small).color(k.c.text_weak).wrap())
        .child(Button::new(format!("Theme: {}", s.look.name())).variant(ButtonVariant::Outline).on_press(|s: &mut Editor| s.look = s.look.next()).build(k).press_on_return())
        .child(nav);
    let spec = &s.specs[s.page];
    let origin = match &spec.origin {
        Origin::EuroCom(r) => format!("From the EuroCom reference twin as Dafrion Core drew it (revision {r}…); changes go to this demonstration's copy, never the twin."),
        Origin::CustomerInquiry => "From Customer Inquiry's GenApp model (Dafrion's EuroCom twin, PSM).".to_owned(),
        Origin::Fixture(why) => format!("Fixture data, not anyone's architecture. {why}."),
    };
    let kept = match (&s.link, &s.data) {
        (Link::Http(a), Some(d)) => format!("Server http://{a}; kept in {}.", d.display()),
        (Link::Http(a), None) => format!("Server http://{a}; nothing kept on disk."),
        (Link::InProcess(..), Some(d)) => format!("In process; kept in {}.", d.display()),
        (Link::InProcess(..), None) => "In process; nothing kept on disk.".to_owned(),
    };
    let label = format!("{} diagram: {}, editable", capitalised(spec.notation.word()), spec.title);
    let body = match &s.open {
        Open::Flow(fs) => col().gap(k.s(12.0)).child(flow_editor::toolbar::<Editor, FlowEditor>(fs, k)).child(architecture_view::toolbar::<Editor>(&fs.av, k)).child(architecture_view::main::<Editor>(&fs.av, k, label)),
        Open::Linked(ls) => col().gap(k.s(12.0)).child(flow_editor::toolbar::<Editor, LinkedEditor>(ls, k)).child(architecture_view::toolbar::<Editor>(&ls.av, k)).child(architecture_view::main::<Editor>(&ls.av, k, label)),
        Open::Failed(e, _) => col().child(text(format!("Could not open: {e}")).font(k.ty.body_medium).color(k.c.warning.fg).wrap()),
    };
    let main = col()
        .key("page")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .padding(k.s(20.0))
        .gap(k.s(10.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(text(match spec.notation.issue() {
            0 => spec.title.to_string(),
            i => format!("{} · issue #{i}", spec.title),
        }).font(k.ty.body_medium).color(k.c.text_strong).role("heading").key("title"))
        .child(text(origin).key("origin").font(k.ty.small).color(k.c.text_weak).wrap())
        .child(text(kept).font(k.ty.small).color(k.c.text_weak).wrap())
        .child(body);
    rune_kit::root(row().key("shell").w_full().h_full().fill(k.c.page).items_stretch().child(sidebar).child(main), Vec::new())
}

pub fn default_data() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("digitalrust/catalogue-editor"))
}

fn init() -> Editor {
    let args: Vec<String> = std::env::args().collect();
    let data = if args.iter().any(|a| a == "--memory") { None } else { args.iter().position(|a| a == "--data").and_then(|i| args.get(i + 1)).map(PathBuf::from).or_else(default_data) };
    let specs = specs();
    let (store, source) = seeded_in(data.as_deref(), &specs);
    let link = if args.iter().any(|a| a == "--in-process") { Link::InProcess(store, source) } else { Link::Http(serve(store, source)) };
    let mut e = Editor::new(link, specs);
    e.data = data;
    e
}

type Scene = fn(&mut Editor);

macro_rules! scenes {
    ($($k:literal),*) => { &[$(($k, |s: &mut Editor| s.show_key($k)),)*] };
}

const SCENES: &[(&str, Scene)] = scenes!("architecture", "flowchart", "swimlane", "kanban", "gantt", "tree", "bar", "quadrant", "sankey", "wardley", "venn", "timeline");

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Editable catalogue", (1280.0, 1000.0), init, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime, TextEdit};

    fn editor(http: bool) -> Editor {
        let specs = specs();
        let (store, source) = seeded_in(None, &specs);
        Editor::new(if http { Link::Http(serve(store, source)) } else { Link::InProcess(store, source) }, specs)
    }

    /// All 50 editable types are saved diagrams on the server, and each opens over HTTP and is
    /// drawn; EuroCom backs every one it can draw, and a fixture says why EuroCom could not.
    #[test]
    fn every_type_opens_from_the_server_and_is_drawn() {
        let mut e = editor(true);
        assert_eq!(e.specs.len(), 50);
        let eurocom = e.specs.iter().filter(|s| matches!(s.origin, Origin::EuroCom(_))).count();
        assert!(eurocom >= 15, "{eurocom} drawn from EuroCom");
        for i in 0..e.specs.len() {
            e.show(i);
            let n = e.specs[i].notation;
            let f = &e.arch().figure;
            assert!(!f.blocks.is_empty(), "{} draws", n.word());
            assert!(f.notes.iter().all(|x| !x.starts_with("Not drawn") && !x.starts_with("Nothing to draw") && !x.starts_with("Not placed yet")), "{}: {:?}", n.word(), f.notes);
            if let Origin::Fixture(why) = &e.specs[i].origin {
                assert!(!why.is_empty() && e.specs[i].title.ends_with("(fixture)") || n == Notation::StateMachine, "{} says it is a fixture and why", n.word());
            }
        }
    }

    /// The selected card's status is what puts it in its column: editing the value, with the
    /// host's approval, moves the card on EuroCom's kanban.
    #[test]
    fn a_kanban_card_moves_column_when_its_status_changes() {
        let mut e = editor(true);
        e.show_key("kanban");
        assert!(matches!(e.specs[e.page].origin, Origin::EuroCom(_)));
        let s = e.linked();
        let card = s.editor.figure.blocks.iter().find(|b| b.role == dionysus_visualization::architecture::Role::Node && b.source.id().is_some()).unwrap().id.clone();
        let before = s.editor.figure.block(&card).unwrap().rect.x;
        let columns: Vec<String> = s.editor.figure.blocks.iter().filter(|b| b.id.starts_with("column-")).map(|b| b.name.clone()).collect();
        s.av.select(Some(card.clone()));
        s.edit_values();
        assert_eq!(s.values.len(), 1, "{}", s.notice);
        let now = s.values[0].2.text.clone();
        let other = columns.iter().map(|c| c.trim_start_matches("Column ").split(',').next().unwrap_or_default().to_owned()).find(|c| *c != now && !c.is_empty()).unwrap_or_else(|| format!("{now} (next)"));
        s.values[0].2 = TextEdit::new(&other);
        assert!(s.propose_values(), "{}", s.notice);
        assert_ne!(s.editor.figure.block(&card).unwrap().rect.x, before, "the card moved to {other}");
    }

    /// A Gantt task's dates, a bar's value and a tree's parent link, each through the host.
    #[test]
    fn values_and_relationships_change_through_the_host() {
        let mut e = editor(false);
        e.show_key("gantt");
        let s = e.linked();
        let task = s.editor.elements.iter().find(|x| !s.editor.values(&x.iri).is_empty()).unwrap().iri.clone();
        let bar_before = s.editor.figure.block(&task).map(|b| b.rect);
        s.av.select(Some(task.clone()));
        s.edit_values();
        for v in s.values.iter_mut() {
            if v.1.ends_with("startDate") {
                v.2 = TextEdit::new("2024-01-01");
            }
        }
        assert!(s.propose_values(), "{}", s.notice);
        assert_ne!(s.editor.figure.block(&task).map(|b| b.rect), bar_before, "the bar moved");

        e.show_key("bar");
        let s = e.linked();
        let cat = s.editor.elements[0].iri.clone();
        let height = |s: &LinkedSession| s.editor.figure.blocks.iter().find(|b| b.id.starts_with("bar-") && b.source.id() == Some(cat.as_str())).map(|b| b.rect.h).unwrap();
        let h0 = height(s);
        s.av.select(Some(s.editor.figure.blocks.iter().find(|b| b.id.starts_with("bar-") && b.source.id() == Some(cat.as_str())).unwrap().id.clone()));
        s.edit_values();
        let v: f64 = s.values[0].2.text.parse().unwrap();
        s.values[0].2 = TextEdit::new(&format!("{}", v * 2.0 + 1.0));
        assert!(s.propose_values(), "{}", s.notice);
        assert!(height(s) > h0, "the bar grew");

        e.show_key("tree");
        let s = e.linked();
        let wire = s.editor.figure.wires.iter().find(|w| w.source.id().is_some()).unwrap().id.clone();
        s.av.select(Some(wire));
        let links = s.editor.links.len();
        assert!(s.delete_selected(), "{}", s.notice);
        assert_eq!(s.editor.links.len(), links - 1, "the parent link is gone");
    }

    /// A new element has no value yet: the chart stays, the element waits in a box under it, and
    /// setting its value from there draws it.
    #[test]
    fn a_new_element_waits_under_the_chart_until_its_value_is_set() {
        let mut e = editor(false);
        e.show_key("bar");
        let s = e.linked();
        let bars = |s: &LinkedSession| s.editor.figure.blocks.iter().filter(|b| b.id.starts_with("bar-")).count();
        let before = bars(s);
        s.new_step = TextEdit::new("New team");
        assert!(s.add_new_step(), "{}", s.notice);
        let new = s.editor.elements.iter().find(|x| x.label == "New team").unwrap().iri.clone();
        assert_eq!(bars(s), before, "{:?}", s.editor.figure.notes);
        s.av.select(Some(s.editor.figure.blocks.iter().find(|b| b.source.id() == Some(new.as_str())).unwrap().id.clone()));
        s.edit_values();
        s.values[0].2 = TextEdit::new("3");
        assert!(s.propose_values(), "{}", s.notice);
        assert_eq!(bars(s), before + 1, "{:?}", s.editor.figure.notes);
    }

    /// View edits on a linked diagram outlive the client: hidden and saved, reopened as saved.
    #[test]
    fn hidden_marks_are_saved_and_reopened() {
        let mut e = editor(true);
        e.show_key("venn");
        let s = e.linked();
        let member = s.editor.elements.iter().find(|x| s.editor.figure.blocks.iter().any(|b| b.source.id() == Some(x.iri.as_str()))).unwrap().iri.clone();
        let mark = s.editor.figure.blocks.iter().find(|b| b.source.id() == Some(member.as_str())).unwrap().id.clone();
        s.av.select(Some(mark));
        s.hide_selected();
        s.save();
        assert!(!s.unsaved(), "{}", s.notice);
        let page = e.page;
        e.show(page);
        assert!(e.linked().editor.hidden.contains(&member));
    }

    /// Drags `key`'s mark by (dx, dy) screen points through Rune, as a person would.
    fn drag(rt: &mut Runtime<Editor>, key: &str, dx: f32, dy: f32) {
        let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key} drawn"));
        let (x, y) = (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + el.rect[3] / 2.0);
        rt.pointer_down(x, y);
        for i in 1..=4 {
            rt.pointer_move(x + dx * i as f32 / 4.0, y + dy * i as f32 / 4.0);
        }
        rt.pointer_up(x + dx, y + dy);
        rt.frame(1.0 / 60.0);
    }

    /// Through Rune: dragging a EuroCom bar up asks the host for the value there, and the bar
    /// grows once it accepts; dragging a board card onto the next column moves it there.
    #[test]
    fn dragging_a_bar_or_a_card_changes_its_value_through_the_host() {
        let mut e = editor(false);
        e.show_key("bar");
        let mut rt = Runtime::new(e, view, (1280.0, 1000.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        let bar = rt.state.linked().editor.figure.blocks.iter().find(|b| b.id.starts_with("bar-0-")).unwrap().clone();
        drag(&mut rt, &format!("arch-{}", bar.id), 0.0, -60.0);
        let after = rt.state.linked().editor.figure.block(&bar.id).unwrap().rect;
        assert!(after.h > bar.rect.h + 20.0, "{} → {}: {}", bar.rect.h, after.h, rt.state.linked().notice);
        assert!(rt.state.linked().notice.starts_with("The host accepted setting"), "{}", rt.state.linked().notice);

        rt.update(|s, _| s.show_key("service-blueprint"));
        rt.frame(1.0);
        let s = rt.state.linked();
        let card = "urn:fixture:service-blueprint:in";
        let (r, next) = (s.editor.figure.block(card).unwrap().rect, s.editor.figure.block("column-1").unwrap().rect);
        let z = s.av.view.zoom;
        drag(&mut rt, &format!("arch-{card}"), (next.center().x - r.center().x) * z, 0.0);
        let s = rt.state.linked();
        let moved = s.editor.figure.block(card).unwrap().rect;
        let col = s.editor.figure.block("column-1").unwrap().rect;
        assert!(moved.x >= col.x - 1.0 && moved.x + moved.w <= col.x + col.w + 1.0, "{}", s.notice);
    }

    /// Through Rune: a linked page draws its toolbar with the values inspector.
    #[test]
    fn the_toolbar_offers_value_editing() {
        let mut e = editor(false);
        e.show_key("quadrant");
        let mut rt = Runtime::new(e, view, (1280.0, 1000.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        let keys: Vec<String> = rt.elements().into_iter().filter_map(|x| x.key).collect();
        for k in ["flow-edit-values", "flow-delete", "flow-connect-from", "flow-new-step", "origin"] {
            assert!(keys.iter().any(|x| x == k), "{k}");
        }
    }
}
