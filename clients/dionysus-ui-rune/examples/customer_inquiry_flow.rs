//! ADR-023 step 8, proven on one real diagram: Customer Inquiry's inquiry flow, drawn from the
//! GenApp model elements of Dafrion's EuroCom twin, as a flowchart and as a swimlane whose every
//! step and arrow is a model element or relationship on the server.
//!
//! `cargo run --example customer_inquiry_flow` starts a server on a local port: the model
//! source (`digitalrust_conformance::customer_inquiry_model`), a diagram store, and the routes
//! `/diagrams/state`, `/diagrams/members`, `/diagrams/model`, `/model/search` and
//! `/model/proposals`; the client edits through them over HTTP. `-- --in-process` calls the same
//! operations without HTTP. Saved diagrams and the model's accepted changes are kept in files
//! (`FileDiagramStore`, `model.json`) under `$XDG_DATA_HOME/digitalrust/customer-inquiry-flow`
//! (or `~/.local/share/...`), so they outlive a restart; `-- --data DIR` keeps them elsewhere,
//! `-- --memory` nowhere. Delete the folder to start again from the twin's model. Headless: `-- --scene NAME --snap out.png`, NAME one of [`SCENES`].
//!
//! Try: drag LGICDB01 to another cell; select a rule and Remove from diagram; search "customer"
//! and add Customer Record and CUSTOMER; Save, then Reopen. Select the CICS service, Connect from
//! selected, select LGICUS01, Connect to selected: the twin has no such link, and the host
//! accepts it. Connecting a step to itself is refused, with the host's reason.

#![forbid(unsafe_code)]

use std::sync::Arc;

use digitalrust_axum::{Callers, DiagramAccess, ModelAccess};
use digitalrust_conformance::customer_inquiry_model::{self as ci, OWNED_OPERATION, daf, rel};
use digitalrust_runtime::iam::Caller;
use std::path::{Path, PathBuf};

use digitalrust_view::{DIAGRAM_WIRE_SCHEMA_VERSION, DiagramCreateRequest, DiagramStore, FileDiagramStore, FileModelSource, MemoryDiagramStore, ModelSource, create_diagram, read_diagram};
use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::flow_editor::{self, FlowServer, FlowSession, HasFlowSession, Local, Remote};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::Point;
use dionysus_visualization::architecture::Notation;
use dionysus_visualization::flow::StepKind;
use dionysus_visualization::flow_edit::{FlowBinding, LaneRule};
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (980.0, 520.0);
const TOKEN: &str = "inquiry-editor-token";
/// The two saved diagrams.
pub const FLOWCHART: &str = ci::FLOW_VIEW;
pub const SWIMLANE: &str = "urn:digitalrust:customer-inquiry:diagram:inquiry-lanes";

/// How the Customer Inquiry model reads as a flow: the CICS service starts it, programs are
/// steps, their rules decisions, the record and table data; in a swimlane each program is a lane
/// with the rules it owns, and the service and the data have lanes of their own.
pub fn binding(n: Notation) -> FlowBinding {
    FlowBinding {
        notation: n,
        steps: vec![(daf("dPhysicalService"), StepKind::Start), (daf("dController"), StepKind::Action), (daf("dRule"), StepKind::Decision), (daf("dModelClass"), StepKind::Data), (daf("dTable"), StepKind::Store)],
        lanes: (n == Notation::Swimlane).then(|| LaneRule { owners: vec![daf("dController")], owns: OWNED_OPERATION.into(), others: vec![(daf("dPhysicalService"), "CICS".into()), (daf("dModelClass"), "Data".into()), (daf("dTable"), "Data".into())], other: "Other".into() }),
        new_link_kind: rel("dActionKey"),
        new_step_kind: daf("dController"),
    }
}

/// Where the proof keeps its diagrams and model by default: `$XDG_DATA_HOME` (or
/// `~/.local/share`) `/digitalrust/customer-inquiry-flow`.
pub fn default_data() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("digitalrust/customer-inquiry-flow"))
}

/// The server's state: one model and one store, in memory or in `data` (diagrams under
/// `diagrams/`, the model in `model.json`). A diagram never saved is seeded with the inquiry's
/// service, programs and rules (the record and the table are left for "Add existing"); one
/// already saved is left as it is.
pub fn seeded_in(data: Option<&Path>) -> (Arc<dyn DiagramStore>, Arc<dyn ModelSource>) {
    let (store, source): (Arc<dyn DiagramStore>, Arc<dyn ModelSource>) = match data {
        Some(dir) => (Arc::new(FileDiagramStore::new(dir.join("diagrams"))), Arc::new(FileModelSource::open(dir.join("model.json"), ci::model, ci::NAMESPACE, ci::rule).expect("the saved model is readable"))),
        None => (Arc::new(MemoryDiagramStore::default()), Arc::new(ci::source())),
    };
    for (view, n) in [(FLOWCHART, Notation::Flowchart), (SWIMLANE, Notation::Swimlane)] {
        if read_diagram(store.as_ref(), view).expect("the store is readable").definition.is_some() {
            continue;
        }
        // The diagram's type and bindings are saved with it (ADR-023 step 9).
        let (bindings, parameters) = binding(n).saved().expect("a valid binding");
        let request = DiagramCreateRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: view.into(), diagram_type: FlowBinding::diagram_type(n), resources: [ci::SERVICE, ci::LGICUS01, ci::RULE_104, ci::LGICDB01, ci::RULE_140, ci::RULE_192].map(String::from).to_vec(), bindings, parameters };
        create_diagram(store.as_ref(), source.as_ref(), &request).expect("the seed members are in the model");
    }
    (store, source)
}

/// [`seeded_in`] in memory.
pub fn seeded() -> (Arc<dyn DiagramStore>, Arc<dyn ModelSource>) {
    seeded_in(None)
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

/// How the client reaches the server.
#[derive(Clone)]
pub enum Link {
    Http(String),
    InProcess(Arc<dyn DiagramStore>, Arc<dyn ModelSource>),
}

impl Link {
    fn server(&self) -> Box<dyn FlowServer> {
        match self {
            Link::Http(address) => Box::new(Remote::new(address.clone(), Some(TOKEN)).expect("a client runtime")),
            Link::InProcess(store, source) => Box::new(Local { store: Arc::clone(store), source: Arc::clone(source) }),
        }
    }
}

/// Opens one of the two diagrams.
pub fn open(link: &Link, n: Notation) -> FlowSession {
    let (title, iri) = if n == Notation::Swimlane { ("Customer Inquiry by program", SWIMLANE) } else { ("Customer Inquiry", FLOWCHART) };
    let mut s = FlowSession::open_saved(iri, title, link.server(), SIZE).expect("the diagram is defined");
    s.av.export_name = if n == Notation::Swimlane { "customer-inquiry-swimlane".into() } else { "customer-inquiry-flowchart".into() };
    s
}

pub struct Proof {
    pub look: Look,
    pub link: Link,
    pub flowchart: FlowSession,
    pub swimlane: FlowSession,
    pub showing: Notation,
    /// Where diagrams and model are kept; `None` in memory.
    pub data: Option<PathBuf>,
}

impl Proof {
    pub fn new(link: Link) -> Proof {
        Proof { look: Look::default(), flowchart: open(&link, Notation::Flowchart), swimlane: open(&link, Notation::Swimlane), link, showing: Notation::Flowchart, data: None }
    }
}

impl HasFlowSession for Proof {
    fn flow(&self) -> &FlowSession {
        if self.showing == Notation::Swimlane { &self.swimlane } else { &self.flowchart }
    }
    fn flow_mut(&mut self) -> &mut FlowSession {
        if self.showing == Notation::Swimlane { &mut self.swimlane } else { &mut self.flowchart }
    }
}

impl HasArchitectureView for Proof {
    fn arch(&self) -> &ArchitectureView {
        &self.flow().av
    }
    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.flow_mut().av
    }
    fn dropped_at(&mut self, block: &str, id: &str, from: Point, at: Point) -> bool {
        self.flow_mut().dropped(block, id, from, at)
    }
}

fn view(s: &Proof, cx: &mut Cx<Proof>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let tab = |n: Notation, label: &str| {
        let on = s.showing == n;
        Button::new(label).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost }).on_press(move |s: &mut Proof| s.showing = n).build(k).press_on_return().label(format!("{label}{}", if on { ", shown" } else { "" }))
    };
    let where_ = match &s.link {
        Link::Http(a) => format!("Linked to the Customer Inquiry model on the server at http://{a}."),
        Link::InProcess(..) => "Linked to the Customer Inquiry model in this process.".to_owned(),
    };
    let kept = match &s.data {
        Some(dir) => format!(" Diagrams and model are kept in {}, so they outlive a restart.", dir.display()),
        None => " Nothing is kept on disk (--memory).".to_owned(),
    };
    let where_ = format!("{where_}{kept}");
    let fs = s.flow();
    let f = &fs.av.figure;
    let label = format!("{}: {}, {} steps, {} arrows, editable", if s.showing == Notation::Swimlane { "Swimlane" } else { "Flowchart" }, f.title, fs.editor.elements.len() - fs.editor.hidden.len(), f.wires.len());
    col()
        .key("proof")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(heading("Customer Inquiry, linked to the model", k))
        .child(text(where_).font(k.ty.small).color(k.c.text_weak))
        .child(row().gap(k.s(8.0)).child(tab(Notation::Flowchart, "Flowchart")).child(tab(Notation::Swimlane, "Swimlane")).child(Button::new(format!("Theme: {}", s.look.name())).variant(ButtonVariant::Outline).on_press(|s: &mut Proof| s.look = s.look.next()).build(k).press_on_return()))
        .child(flow_editor::toolbar::<Proof, _>(fs, k))
        .child(architecture_view::toolbar::<Proof>(&fs.av, k))
        .child(architecture_view::main::<Proof>(&fs.av, k, label))
}

/// `--memory` keeps nothing on disk; `--data DIR` keeps diagrams and model in DIR; otherwise
/// [`default_data`].
fn data_from_args() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--memory") {
        return None;
    }
    args.iter().position(|a| a == "--data").and_then(|i| args.get(i + 1)).map(PathBuf::from).or_else(default_data)
}

fn link_from_args() -> (Link, Option<PathBuf>) {
    let data = data_from_args();
    let (store, source) = seeded_in(data.as_deref());
    let link = if std::env::args().any(|a| a == "--in-process") { Link::InProcess(store, source) } else { Link::Http(serve(store, source)) };
    (link, data)
}

fn init() -> Proof {
    let (link, data) = link_from_args();
    let mut p = Proof::new(link);
    p.data = data;
    p
}

type Scene = fn(&mut Proof);

/// The first edits a person makes: LGICDB01 moved, a rule removed, the record added, the
/// missing service call proposed and accepted.
fn edit(s: &mut Proof) {
    let fs = s.flow_mut();
    let (c, r) = fs.editor.cell_of(ci::LGICDB01).expect("drawn");
    fs.editor.move_to(ci::LGICDB01, (c + 1, r));
    fs.editor.hide(ci::RULE_140);
    fs.add(ci::RECORD);
    fs.av.select(Some(ci::SERVICE.into()));
    fs.connect_from_selected();
    fs.av.select(Some(ci::LGICUS01.into()));
    fs.link_label = rune::TextEdit::new("invokes");
    fs.connect_to_selected();
    fs.av.select(Some(ci::LGICUS01.into()));
}

const SCENES: &[(&str, Scene)] = &[
    ("flowchart", |_| {}),
    ("swimlane", |s| s.showing = Notation::Swimlane),
    ("flowchart-edited", edit),
    ("swimlane-edited", |s| {
        s.showing = Notation::Swimlane;
        edit(s);
    }),
];

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Customer Inquiry, linked to the model", (1100.0, 980.0), init, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_view::ModelProposalAnswer;
    use rune::{Env, Runtime};

    fn proof(http: bool) -> (Proof, Link) {
        let (store, source) = seeded();
        let link = if http { Link::Http(serve(store, source)) } else { Link::InProcess(store, source) };
        (Proof::new(link.clone()), link)
    }

    /// The whole loop over HTTP: every step is a model element; move, hide and add are saved
    /// and come back in a client that opens the diagram afresh.
    #[test]
    fn view_edits_are_saved_on_the_server_and_reopen() {
        let (mut p, link) = proof(true);
        let fs = &mut p.flowchart;
        assert_eq!(fs.editor.elements.len(), 6, "{}", fs.notice);
        for b in fs.av.figure.blocks.iter().filter(|b| b.role == dionysus_visualization::architecture::Role::Node) {
            assert!(b.source.id().is_some_and(|id| id.starts_with("urn:dafrion:demo:genapp:")), "{} links to a model element", b.name);
        }
        assert!(fs.av.figure.wires.iter().any(|w| w.source.id() == Some("urn:dafrion:demo:genapp:relationship:call:LGICUS01:LGICDB01")));
        // Drop LGICDB01 one column to the right: it snaps there.
        let (c, r) = fs.editor.cell_of(ci::LGICDB01).unwrap();
        let target = (fs.editor.cells.slots[c].1 + 30.0, (fs.editor.cells.ranks[r].0 + fs.editor.cells.ranks[r].1) / 2.0);
        assert!(fs.moved(ci::LGICDB01, Point { x: target.0, y: target.1 }));
        assert_eq!(fs.editor.cell_of(ci::LGICDB01), Some((c + 1, r)));
        fs.av.select(Some(ci::RULE_140.into()));
        fs.hide_selected();
        fs.search = rune::TextEdit::new("customer");
        fs.find();
        assert!(fs.found.iter().any(|e| e.iri == ci::RECORD) && !fs.found.iter().any(|e| e.iri == ci::SERVICE), "only what the diagram lacks");
        fs.add(ci::RECORD);
        assert!(fs.editor.elements.iter().any(|e| e.iri == ci::RECORD));
        assert!(fs.unsaved());
        fs.save();
        assert!(!fs.unsaved(), "{}", fs.notice);
        // Another client opens it from the server: the same cells, the same removed rule, the
        // record a member.
        let again = open(&link, Notation::Flowchart);
        assert_eq!(again.editor.cell_of(ci::LGICDB01), Some((c + 1, r)));
        assert!(again.editor.hidden.contains(ci::RULE_140) && again.av.figure.block(ci::RULE_140).is_none());
        assert!(again.editor.elements.iter().any(|e| e.iri == ci::RECORD));
        assert_eq!(again.av.figure, p.flowchart.av.figure);
        // The swimlane is another diagram: untouched.
        assert!(open(&link, Notation::Swimlane).editor.hidden.is_empty());
    }

    /// Model changes are the host's: an accepted relationship appears as a model relationship;
    /// a refused one changes nothing and says why; a new step and a new label arrive the same way.
    #[test]
    fn model_edits_wait_for_the_host() {
        let (mut p, _) = proof(true);
        let fs = &mut p.flowchart;
        let arrows = fs.av.figure.wires.len();
        fs.av.select(Some(ci::SERVICE.into()));
        fs.connect_from_selected();
        fs.av.select(Some(ci::SERVICE.into()));
        assert!(!fs.connect_to_selected(), "not to itself");
        fs.connect_from_selected();
        fs.av.select(Some(ci::LGICUS01.into()));
        assert!(fs.connect_to_selected(), "{}", fs.notice);
        assert_eq!(fs.av.figure.wires.len(), arrows + 1);
        let new = fs.editor.links.iter().find(|l| l.source == ci::SERVICE && l.target == ci::LGICUS01).expect("the new relationship");
        assert!(new.iri.starts_with(ci::NAMESPACE) && fs.av.figure.wires.iter().any(|w| w.source.id() == Some(new.iri.as_str())));
        // A refusal from the host's rule: the proposal reaches the host, which says why.
        let refused = fs.server.propose(&fs.editor.propose_link(ci::LGICUS01, ci::LGICUS01, "")).unwrap();
        assert!(matches!(refused, ModelProposalAnswer::Refused { ref reason, .. } if reason.contains("not related to itself")));
        fs.new_step = rune::TextEdit::new("LGICDB02");
        assert!(fs.add_new_step(), "{}", fs.notice);
        let step = fs.editor.elements.iter().find(|e| e.label == "LGICDB02").expect("drawn once accepted").iri.clone();
        assert!(fs.av.figure.block(&step).is_some());
        fs.av.select(Some(step.clone()));
        fs.relabel = rune::TextEdit::new("LGICDB02 (new)");
        assert!(fs.relabel_selected());
        assert_eq!(fs.editor.label(&step), "LGICDB02 (new)");
        // Made against an old revision: the host refuses and nothing changes.
        let mut stale = fs.editor.propose_label(&step, "x");
        stale.expected_revision = "1".into();
        assert!(matches!(fs.server.propose(&stale).unwrap(), ModelProposalAnswer::Refused { .. }));
        assert_eq!(fs.editor.label(&step), "LGICDB02 (new)");
    }

    /// A restart: the server and the client stop; a new server on the same folder serves the
    /// saved diagram, and the model the host accepted changes into.
    #[test]
    fn saved_diagrams_and_accepted_changes_outlive_a_restart() {
        let dir = std::env::temp_dir().join(format!("customer-inquiry-restart-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let (cell, step) = {
            let (store, source) = seeded_in(Some(&dir));
            let link = Link::Http(serve(store, source));
            let mut fs = open(&link, Notation::Flowchart);
            let (c, r) = fs.editor.cell_of(ci::LGICDB01).unwrap();
            assert!(fs.editor.move_to(ci::LGICDB01, (c + 1, r)));
            fs.editor.hide(ci::RULE_140);
            fs.add(ci::TABLE);
            fs.av.select(Some(ci::SERVICE.into()));
            fs.connect_from_selected();
            fs.av.select(Some(ci::LGICUS01.into()));
            assert!(fs.connect_to_selected(), "{}", fs.notice);
            fs.new_step = rune::TextEdit::new("LGICDB02");
            assert!(fs.add_new_step(), "{}", fs.notice);
            fs.save();
            assert!(!fs.unsaved(), "{}", fs.notice);
            let step = fs.editor.elements.iter().find(|e| e.label == "LGICDB02").unwrap().iri.clone();
            ((c + 1, r), step)
        };
        // Everything in memory is gone; only the folder is left.
        let (store, source) = seeded_in(Some(&dir));
        let link = Link::Http(serve(store, source));
        let fs = open(&link, Notation::Flowchart);
        assert_eq!(fs.editor.cell_of(ci::LGICDB01), Some(cell));
        assert!(fs.editor.hidden.contains(ci::RULE_140));
        assert!(fs.editor.elements.iter().any(|e| e.iri == ci::TABLE), "the added member");
        assert!(fs.editor.elements.iter().any(|e| e.iri == step), "the step the host created");
        assert!(fs.editor.links.iter().any(|l| l.source == ci::SERVICE && l.target == ci::LGICUS01), "the relationship the host accepted");
        assert!(fs.editor.unresolved.is_empty());
        assert_eq!(fs.editor.revision, "3", "the model's revision carries on");
        // Not seeded again over what was saved; the other diagram is still the seeded one.
        assert_eq!(open(&link, Notation::Swimlane).editor.elements.len(), 6);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Deleting from the model: a step, with the host's approval, leaves both saved diagrams;
    /// an arrow's relationship goes alone.
    #[test]
    fn deleting_from_the_model_leaves_every_diagram() {
        let (store, source) = seeded();
        let link = Link::InProcess(store, source);
        let mut fs = open(&link, Notation::Flowchart);
        let steps = |b: &FlowBinding| b.steps.iter().map(|(t, k)| (t.clone(), k.role())).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(steps(&fs.editor.binding), steps(&binding(Notation::Flowchart)), "read from the saved definition");
        assert_eq!(fs.editor.binding.new_link_kind, binding(Notation::Flowchart).new_link_kind);
        fs.editor.hide(ci::RULE_192);
        fs.av.select(Some(ci::RULE_140.into()));
        assert!(fs.delete_selected(), "{}", fs.notice);
        assert!(fs.notice.contains("removed from 2 saved diagrams") && fs.notice.ends_with("Unsaved changes to this diagram were dropped."), "{}", fs.notice);
        assert!(!fs.editor.elements.iter().any(|e| e.iri == ci::RULE_140));
        assert!(!open(&link, Notation::Swimlane).editor.elements.iter().any(|e| e.iri == ci::RULE_140), "the other diagram too");
        let call = "urn:dafrion:demo:genapp:relationship:call:LGICUS01:LGICDB01";
        fs.av.select(Some(call.into()));
        assert!(fs.delete_selected(), "{}", fs.notice);
        assert!(!fs.av.figure.wires.iter().any(|w| w.source.id() == Some(call)));
        assert_eq!(fs.editor.elements.len(), 5, "both programs stay");
    }

    /// Two people with the same diagram open: the second save is told, and gets the first one's.
    #[test]
    fn a_stale_save_reopens_instead_of_overwriting() {
        let (store, source) = seeded();
        let link = Link::InProcess(store, source);
        let (mut a, mut b) = (open(&link, Notation::Flowchart), open(&link, Notation::Flowchart));
        a.editor.hide(ci::RULE_192);
        a.save();
        b.editor.hide(ci::RULE_104);
        b.save();
        assert!(b.notice.contains("Someone saved"), "{}", b.notice);
        assert!(b.editor.hidden.contains(ci::RULE_192) && !b.editor.hidden.contains(ci::RULE_104));
    }

    /// The swimlane: each rule sits in its program's lane; a step moves along its lane only.
    #[test]
    fn swimlane_lanes_are_the_programs() {
        let (mut p, _) = proof(false);
        let fs = &mut p.swimlane;
        let lane = |fs: &FlowSession, id: &str| fs.editor.cell_of(id).unwrap().1;
        assert_eq!(lane(fs, ci::RULE_104), lane(fs, ci::LGICUS01));
        assert_eq!(lane(fs, ci::RULE_140), lane(fs, ci::LGICDB01));
        assert!(fs.av.figure.block(&format!("lane-{}", ci::LGICDB01)).is_some());
        let (c, r) = fs.editor.cell_of(ci::RULE_192).unwrap();
        assert!(fs.editor.move_to(ci::RULE_192, (c + 2, 0)));
        assert_eq!(fs.editor.cell_of(ci::RULE_192), Some((c + 2, r)));
    }

    /// Through Rune: dragging a step's box drops it in another cell, and the toolbar is there.
    #[test]
    fn dragging_a_step_moves_it_through_rune() {
        let (p, _) = proof(false);
        let mut rt = Runtime::new(p, view, (1100.0, 980.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
        for k in ["flow-save", "flow-hide", "flow-connect-from", "flow-new-step", "flow-find"] {
            assert!(keys.iter().any(|x| x == k), "{k}");
        }
        let (c, r) = rt.state.flowchart.editor.cell_of(ci::LGICDB01).unwrap();
        let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("arch-{}", ci::LGICDB01))).expect("LGICDB01 drawn");
        let (x, y) = (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + el.rect[3] / 2.0);
        let z = rt.state.flowchart.av.view.zoom;
        let cells = &rt.state.flowchart.editor.cells;
        let dx = (cells.slots[c].1 - cells.slots[c].0 + 60.0) * z;
        rt.pointer_down(x, y);
        for i in 1..=4 {
            rt.pointer_move(x + dx * i as f32 / 4.0, y);
        }
        rt.pointer_up(x + dx, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.flowchart.editor.cell_of(ci::LGICDB01), Some((c + 1, r)), "{}", rt.state.flowchart.notice);
        assert!(rt.state.flowchart.unsaved());
    }
}
