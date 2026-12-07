//! ADR-023 step 8 in the Rune client: a flowchart or swimlane linked to the model on a server,
//! edited in place. A [`FlowSession`] opens a saved diagram (its members as the model has them,
//! and its view state), keeps a [`FlowEditor`] and the canvas drawing it, and talks to the
//! server through [`FlowServer`]: in process ([`Local`]) or over HTTP ([`Remote`]).
//!
//! View edits (drag a step to another cell, hide it, show hidden ones, add an existing
//! element) change only this diagram and are kept by Save; Reopen reads it all back. Model edits
//! (connect two steps, add a new step, relabel one) are proposals the host answers; the diagram
//! changes only once the host accepts, and says why when it refuses.

use std::collections::BTreeMap;
use std::sync::Arc;

use digitalrust_client_http::{DiagramCallError, Http};
use digitalrust_view::{
    DIAGRAM_WIRE_SCHEMA_VERSION, DiagramMembersAddRequest, DiagramMembersRead, DiagramModelRead, DiagramRead, ModelProposalV1, read_diagram, DiagramStateRead, DiagramStateUpdateRequest, DiagramStore, DiagramViewState, ModelElementV1,
    ModelProposalAnswer, ModelProposalRequest, ModelSource, add_diagram_members, propose_model_change, read_diagram_members, read_diagram_model, read_diagram_state, update_diagram_state,
};
use dionysus_visualization::Point;
use dionysus_visualization::editing::{DiagramEditor, Dropped, LinkedEditor};
use dionysus_visualization::flow_edit::FlowEditor;
use dionysus_visualization::architecture::Source;
use rune::{El, LiveRegion, TextEdit, col, row, text};
use rune_kit::{Button, ButtonVariant, TextInput};

use crate::architecture_view::{ArchitectureView, HasArchitectureView};
use crate::render::Skin;

/// What went wrong talking to the server, in words; a conflict is told apart so it can reload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerError {
    /// Saved meanwhile by someone else.
    Conflict,
    /// Anything else, said.
    Other(String),
}

/// The server a linked diagram reads and saves through.
pub trait FlowServer {
    fn read_diagram(&self, iri: &str) -> Result<DiagramRead, ServerError>;
    fn read_model(&self, iri: &str) -> Result<DiagramModelRead, ServerError>;
    fn read_members(&self, iri: &str) -> Result<DiagramMembersRead, ServerError>;
    fn read_state(&self, iri: &str) -> Result<DiagramStateRead, ServerError>;
    fn save_state(&self, request: &DiagramStateUpdateRequest) -> Result<String, ServerError>;
    fn add_members(&self, request: &DiagramMembersAddRequest) -> Result<DiagramMembersRead, ServerError>;
    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, ServerError>;
    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, ServerError>;
}

/// The host's own store and model, in this process.
pub struct Local {
    pub store: Arc<dyn DiagramStore>,
    pub source: Arc<dyn ModelSource>,
}

fn other(e: impl std::fmt::Display) -> ServerError {
    ServerError::Other(e.to_string())
}

impl FlowServer for Local {
    fn read_diagram(&self, iri: &str) -> Result<DiagramRead, ServerError> {
        read_diagram(self.store.as_ref(), iri).map_err(other)
    }
    fn read_model(&self, iri: &str) -> Result<DiagramModelRead, ServerError> {
        read_diagram_model(self.store.as_ref(), self.source.as_ref(), iri).map_err(other)
    }
    fn read_members(&self, iri: &str) -> Result<DiagramMembersRead, ServerError> {
        read_diagram_members(self.store.as_ref(), iri).map_err(other)
    }
    fn read_state(&self, iri: &str) -> Result<DiagramStateRead, ServerError> {
        read_diagram_state(self.store.as_ref(), iri).map_err(other)
    }
    fn save_state(&self, request: &DiagramStateUpdateRequest) -> Result<String, ServerError> {
        match update_diagram_state(self.store.as_ref(), request) {
            Ok(r) => Ok(r.version),
            Err(digitalrust_view::DiagramStateError::Conflict { .. }) => Err(ServerError::Conflict),
            Err(e) => Err(other(e)),
        }
    }
    fn add_members(&self, request: &DiagramMembersAddRequest) -> Result<DiagramMembersRead, ServerError> {
        match add_diagram_members(self.store.as_ref(), self.source.as_ref(), request) {
            Err(digitalrust_view::DiagramMembersError::Conflict { .. }) => Err(ServerError::Conflict),
            r => r.map_err(other),
        }
    }
    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, ServerError> {
        self.source.search(text, limit).map_err(other)
    }
    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, ServerError> {
        propose_model_change(self.store.as_ref(), self.source.as_ref(), request).map_err(other)
    }
}

/// A server reached over HTTP with [`Http`].
// shortcut: each call blocks the UI thread until the server answers or `Http`'s timeout passes;
// move the calls to a worker (as `diagram_saving` does) before pointing this at a remote host.
pub struct Remote {
    http: Http,
    runtime: tokio::runtime::Runtime,
}

impl Remote {
    /// A client of the server at `address` (`host:port`), as the caller `token` proves.
    pub fn new(address: impl Into<String>, token: Option<&str>) -> Result<Remote, String> {
        let mut http = Http::new(address.into());
        if let Some(t) = token {
            http = http.token(t);
        }
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        Ok(Remote { http, runtime })
    }
}

fn call<T>(r: Result<T, DiagramCallError>) -> Result<T, ServerError> {
    r.map_err(|e| match e {
        DiagramCallError::Conflict { .. } => ServerError::Conflict,
        DiagramCallError::Unreachable => ServerError::Other("the server did not answer".into()),
        DiagramCallError::NotAllowed => ServerError::Other("not allowed".into()),
        DiagramCallError::Refused(m) => ServerError::Other(m),
    })
}

impl FlowServer for Remote {
    fn read_diagram(&self, iri: &str) -> Result<DiagramRead, ServerError> {
        call(self.runtime.block_on(self.http.read_diagram(iri)))
    }
    fn read_model(&self, iri: &str) -> Result<DiagramModelRead, ServerError> {
        call(self.runtime.block_on(self.http.read_diagram_model(iri)))
    }
    fn read_members(&self, iri: &str) -> Result<DiagramMembersRead, ServerError> {
        call(self.runtime.block_on(self.http.read_diagram_members(iri)))
    }
    fn read_state(&self, iri: &str) -> Result<DiagramStateRead, ServerError> {
        call(self.runtime.block_on(self.http.read_diagram_state(iri)))
    }
    fn save_state(&self, request: &DiagramStateUpdateRequest) -> Result<String, ServerError> {
        call(self.runtime.block_on(self.http.update_diagram_state(request))).map(|r| r.version)
    }
    fn add_members(&self, request: &DiagramMembersAddRequest) -> Result<DiagramMembersRead, ServerError> {
        call(self.runtime.block_on(self.http.add_diagram_members(request)))
    }
    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, ServerError> {
        call(self.runtime.block_on(self.http.search_model(text, limit))).map(|r| r.elements)
    }
    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, ServerError> {
        call(self.runtime.block_on(self.http.propose_model_change(request)))
    }
}

/// An open linked diagram of any catalogue notation.
pub struct Session<E: DiagramEditor> {
    pub editor: E,
    pub av: ArchitectureView,
    pub server: Box<dyn FlowServer>,
    /// The saved view state's version and the membership's, as read.
    pub state_version: String,
    pub members_version: String,
    /// The view edits as last saved or read.
    pub saved: Option<DiagramViewState>,
    pub search: TextEdit,
    /// Search results not yet in the diagram.
    pub found: Vec<ModelElementV1>,
    pub new_step: TextEdit,
    pub relabel: TextEdit,
    pub link_label: TextEdit,
    /// The step an arrow will start from.
    pub connect_from: Option<String>,
    /// What happened last, said.
    pub notice: String,
    /// Which of the editor's link and element kinds a new link or element proposes.
    pub link_kind: usize,
    pub element_kind: usize,
    /// The inspector: the element whose bound values are being edited, and each (role,
    /// property, edit).
    pub values_of: Option<String>,
    pub values: Vec<(String, String, TextEdit)>,
}

/// A flowchart, swimlane, process, data flow or state machine.
pub type FlowSession = Session<FlowEditor>;
/// Any other catalogue diagram.
pub type LinkedSession = Session<LinkedEditor>;

pub trait HasFlowSession<E: DiagramEditor = FlowEditor>: 'static {
    fn flow(&self) -> &Session<E>;
    fn flow_mut(&mut self) -> &mut Session<E>;
}

impl<E: DiagramEditor> Session<E> {
    /// Opens saved diagram `iri` from `server`: its type and bindings from its saved definition.
    pub fn open_saved(iri: &str, title: &str, server: Box<dyn FlowServer>, size: (f32, f32)) -> Result<Session<E>, String> {
        let read = server.read_diagram(iri).map_err(|e| say(&e))?;
        let definition = read.definition.ok_or_else(|| format!("diagram {iri} is not defined"))?;
        let view = digitalrust_view::ViewId::new(iri).map_err(|e| e.to_string())?;
        Ok(Session::open(E::open(title, view, &definition)?, server, size))
    }

    /// Opens `editor`'s diagram from `server`.
    pub fn open(editor: E, server: Box<dyn FlowServer>, size: (f32, f32)) -> Session<E> {
        let mut av = ArchitectureView::new(editor.figure().clone(), size);
        av.movable = true;
        let mut s = Session { editor, av, server, state_version: String::new(), members_version: String::new(), saved: None, search: TextEdit::default(), found: Vec::new(), new_step: TextEdit::default(), relabel: TextEdit::default(), link_label: TextEdit::default(), connect_from: None, notice: String::new(), link_kind: 0, element_kind: 0, values_of: None, values: Vec::new() };
        s.reopen();
        s.av.fit();
        s
    }

    fn iri(&self) -> String {
        self.editor.view().to_string()
    }

    /// Reads the diagram again: its members as the model has them now, and its saved view
    /// state. Unsaved view edits are dropped.
    pub fn reopen(&mut self) {
        let iri = self.iri();
        let read = self.server.read_model(&iri).and_then(|m| Ok((m, self.server.read_state(&iri)?)));
        match read {
            Ok((model, state)) => {
                self.editor.load_model(&model);
                self.members_version = model.members_version;
                match DiagramViewState::try_from(&state.state) {
                    Ok(vs) => {
                        self.editor.load_view_state(&vs);
                        self.saved = Some(vs);
                        self.state_version = state.version;
                        self.notice = format!("Opened {} elements from the model, revision {}.", self.editor.elements().len(), self.editor.revision());
                    }
                    Err(e) => self.notice = format!("The saved view state could not be read: {e}."),
                }
            }
            Err(e) => self.notice = format!("Could not open the diagram: {}.", say(&e)),
        }
        self.sync();
    }

    /// Reads only the model again (after the host accepted a change), keeping view edits.
    fn refresh_model(&mut self) {
        match self.server.read_model(&self.iri()) {
            Ok(model) => {
                self.members_version = model.members_version.clone();
                self.editor.load_model(&model);
                self.sync();
            }
            Err(e) => self.notice = format!("Could not read the model: {}.", say(&e)),
        }
    }

    /// The canvas draws the editor's figure, keeping the zoom, pan and selection.
    fn sync(&mut self) {
        // A diagram that was wholly in view stays so as it grows or shrinks; one a person had
        // zoomed into keeps their zoom and pan.
        let whole = self.av.view.rect(&self.av.figure.bounds);
        let was_whole = whole.x >= -1.0 && whole.y >= -1.0 && whole.x + whole.w <= self.av.size.0 + 1.0 && whole.y + whole.h <= self.av.size.1 + 1.0;
        self.av.figure = self.editor.figure().clone();
        if self.values_of.as_ref().is_some_and(|e| !self.editor.elements().iter().any(|x| x.iri == *e)) {
            (self.values_of, self.values) = (None, Vec::new());
        }
        if was_whole {
            self.av.fit();
        }
        if self.av.selected.as_ref().is_some_and(|id| self.av.figure.block(id).is_none() && !self.av.figure.wires.iter().any(|w| w.id == *id)) {
            self.av.selected = None;
        }
    }

    /// View edits not saved yet.
    pub fn unsaved(&self) -> bool {
        self.editor.view_state().ok() != self.saved
    }

    /// Saves the view edits; when the diagram was saved meanwhile elsewhere, reopens it instead.
    pub fn save(&mut self) {
        let state = match self.editor.view_state() {
            Ok(s) => s,
            Err(e) => {
                self.notice = format!("Not saved: {e}.");
                return;
            }
        };
        let request = DiagramStateUpdateRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: self.iri(), expected_version: self.state_version.clone(), state: (&state).into() };
        match self.server.save_state(&request) {
            Ok(version) => {
                self.state_version = version;
                self.saved = Some(state);
                self.notice = "Saved.".into();
            }
            Err(ServerError::Conflict) => {
                self.reopen();
                self.notice = "Someone saved this diagram after you opened it; it is reopened as they saved it, and your unsaved changes are gone.".into();
            }
            Err(e) => self.notice = format!("Not saved: {}.", say(&e)),
        }
    }

    /// The model element the selected mark shows, if it shows one.
    pub fn selected_step(&self) -> Option<String> {
        match self.editor.source_of(self.av.selected.as_deref()?)? {
            Source::Element(iri) if self.editor.elements().iter().any(|e| e.iri == iri) => Some(iri),
            _ => None,
        }
    }

    /// The model relationship the selected link shows, if it shows one.
    pub fn selected_link(&self) -> Option<String> {
        match self.editor.source_of(self.av.selected.as_deref()?)? {
            Source::Relationship(iri) if self.editor.links().iter().any(|l| l.iri == iri) => Some(iri),
            _ => None,
        }
    }

    /// Mark `block`, showing element `iri`, dropped at world point `at`. A flow step snaps to the
    /// cell there; a board card asks the host for the column and row there, and a chart mark
    /// for the value there; anything else stays where the model puts it.
    pub fn dropped(&mut self, block: &str, iri: &str, from: Point, at: Point) -> bool {
        let changed = match self.editor.drop_at(block, iri, from, at) {
            Dropped::Moved(said) => {
                self.notice = said;
                true
            }
            Dropped::Propose(proposal, what) => {
                let request = self.editor.propose(proposal);
                return self.propose(request, &what);
            }
            Dropped::Nothing => {
                self.notice = "Nothing changed: this mark's place is where the model puts it.".into();
                false
            }
        };
        self.sync();
        changed
    }

    /// A flow step, dropped at world point `at`, snaps to the cell there.
    pub fn moved(&mut self, iri: &str, at: Point) -> bool {
        self.dropped(iri, iri, at, at)
    }

    pub fn hide_selected(&mut self) {
        if let Some(iri) = self.selected_step().filter(|i| self.editor.hide(i)) {
            self.notice = format!("Removed {} from this diagram; the model keeps it. Save keeps this.", self.editor.label(&iri));
            self.sync();
        }
    }

    pub fn show_hidden(&mut self) {
        let n = self.editor.show_hidden();
        self.notice = format!("Showing {n} removed steps again.");
        self.sync();
    }

    /// Finds model elements not yet in the diagram.
    pub fn find(&mut self) {
        match self.server.search(self.search.text.trim(), 20) {
            Ok(found) => {
                self.found = found.into_iter().filter(|e| !self.editor.elements().iter().any(|m| m.iri == e.iri)).collect();
                self.notice = format!("{} elements found that this diagram does not draw.", self.found.len());
            }
            Err(e) => self.notice = format!("Could not search: {}.", say(&e)),
        }
    }

    /// Adds existing element `iri` to the diagram: a membership change, saved at once.
    pub fn add(&mut self, iri: &str) {
        let request = DiagramMembersAddRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: self.iri(), expected_version: self.members_version.clone(), resources: vec![iri.to_owned()] };
        match self.server.add_members(&request) {
            Ok(m) => {
                self.members_version = m.version;
                self.found.retain(|e| e.iri != iri);
                self.refresh_model();
                self.notice = format!("Added {} to the diagram.", self.editor.label(iri));
            }
            Err(ServerError::Conflict) => {
                self.reopen();
                self.notice = "The diagram's members changed elsewhere; it is reopened. Add it again.".into();
            }
            Err(e) => self.notice = format!("Not added: {}.", say(&e)),
        }
    }

    /// Sends `request` to the host and says its answer; an accepted change is read back, and a
    /// created element is added to this diagram.
    fn propose(&mut self, request: ModelProposalRequest, what: &str) -> bool {
        match self.server.propose(&request) {
            Ok(ModelProposalAnswer::Accepted { created, removed_from, .. }) => {
                // What adding or reopening has to say follows the acceptance, not replaced by it.
                self.notice.clear();
                if let Some(iri) = created.filter(|_| matches!(request.proposal, ModelProposalV1::CreateElement { .. })) {
                    self.add(&iri);
                } else {
                    // A deletion changed this diagram's saved definition and view state too.
                    if removed_from.is_empty() {
                        self.refresh_model();
                    } else {
                        let unsaved = self.unsaved();
                        self.reopen();
                        if unsaved {
                            self.notice = "Unsaved changes to this diagram were dropped.".into();
                        }
                    }
                }
                let also = if removed_from.is_empty() { String::new() } else { format!(" It was removed from {} saved diagrams.", removed_from.len()) };
                self.notice = format!("The host accepted {what}.{also} {}", self.notice).trim_end().to_owned();
                true
            }
            Ok(ModelProposalAnswer::Refused { reason, .. }) => {
                self.notice = format!("The host refused {what}: {reason}.");
                false
            }
            Err(e) => {
                self.notice = format!("Could not ask the host about {what}: {}.", say(&e));
                false
            }
        }
    }

    /// The selected step becomes the start of the next arrow.
    pub fn connect_from_selected(&mut self) {
        if let Some(iri) = self.selected_step() {
            self.notice = format!("Connecting from {}: select the step the arrow goes to, then Connect to selected.", self.editor.label(&iri));
            self.connect_from = Some(iri);
        }
    }

    /// The link kind a new link proposes: (role, relationship type).
    pub fn link_kind(&self) -> Option<(String, String)> {
        let kinds = self.editor.link_kinds();
        kinds.get(self.link_kind % kinds.len().max(1)).cloned()
    }

    /// The element kind a new element proposes: (role, element type).
    pub fn element_kind(&self) -> Option<(String, String)> {
        let kinds = self.editor.element_kinds();
        kinds.get(self.element_kind % kinds.len().max(1)).cloned()
    }

    pub fn next_link_kind(&mut self) {
        self.link_kind = (self.link_kind + 1) % self.editor.link_kinds().len().max(1);
    }

    pub fn next_element_kind(&mut self) {
        self.element_kind = (self.element_kind + 1) % self.editor.element_kinds().len().max(1);
    }

    /// Proposes a link of the chosen kind from the start chosen to the selected element.
    pub fn connect_to_selected(&mut self) -> bool {
        let (Some(from), Some(to), Some((role, ty))) = (self.connect_from.clone(), self.selected_step(), self.link_kind()) else { return false };
        let label = self.link_label.text.trim().to_owned();
        let request = self.editor.propose(ModelProposalV1::CreateRelationship { relationship_kind: ty, source: from.clone(), target: to.clone(), label });
        let what = format!("a {} relationship from {} to {}", role.replace('_', " "), self.editor.label(&from), self.editor.label(&to));
        self.connect_from = None;
        self.propose(request, &what)
    }

    /// Proposes a new element of the chosen kind, named as typed; once accepted it is added.
    pub fn add_new_step(&mut self) -> bool {
        let label = self.new_step.text.trim().to_owned();
        let Some((role, kind)) = self.element_kind() else { return false };
        if label.is_empty() {
            self.notice = "Type the new element's name first.".into();
            return false;
        }
        let ok = self.propose(self.editor.propose(ModelProposalV1::CreateElement { element_kind: kind, label: label.clone() }), &format!("a new {} \"{label}\"", role.replace('_', " ")));
        if ok {
            self.new_step = TextEdit::default();
        }
        ok
    }

    /// Proposes deleting the selected element from the model, or the selected link's
    /// relationship.
    pub fn delete_selected(&mut self) -> bool {
        if let Some(id) = self.selected_step() {
            let what = format!("deleting {} from the model", self.editor.label(&id));
            return self.propose(self.editor.propose(ModelProposalV1::DeleteElement { element: id }), &what);
        }
        if let Some(l) = self.selected_link().and_then(|id| self.editor.links().iter().find(|l| l.iri == id).cloned()) {
            let what = format!("deleting the relationship from {} to {}", self.editor.label(&l.source), self.editor.label(&l.target));
            return self.propose(self.editor.propose(ModelProposalV1::DeleteRelationship { relationship: l.iri }), &what);
        }
        false
    }

    /// Proposes the typed label for the selected element.
    pub fn relabel_selected(&mut self) -> bool {
        let Some(iri) = self.selected_step() else { return false };
        let label = self.relabel.text.trim().to_owned();
        let what = format!("renaming {} to \"{label}\"", self.editor.label(&iri));
        let ok = self.propose(self.editor.propose(ModelProposalV1::SetProperty { element: iri, property: "label".into(), value: label }), &what);
        if ok {
            self.relabel = TextEdit::default();
        }
        ok
    }

    /// Opens the selected element's bound values in the inspector.
    pub fn edit_values(&mut self) {
        let Some(iri) = self.selected_step() else { return };
        self.values = self.editor.values(&iri).into_iter().map(|(role, p, now)| (role, p, TextEdit::new(&now))).collect();
        self.notice = if self.values.is_empty() { format!("{} has no values this diagram shows.", self.editor.label(&iri)) } else { format!("Editing what {} shows; Propose values asks the host.", self.editor.label(&iri)) };
        self.values_of = Some(iri);
    }

    /// Proposes the inspector's values, all at once: the host sets all or none.
    pub fn propose_values(&mut self) -> bool {
        let Some(iri) = self.values_of.clone() else { return false };
        let now: BTreeMap<String, String> = self.editor.values(&iri).into_iter().map(|(_, p, v)| (p, v)).collect();
        let changed: BTreeMap<String, String> = self.values.iter().filter(|(_, p, e)| now.get(p) != Some(&e.text)).map(|(_, p, e)| (p.clone(), e.text.trim().to_owned())).collect();
        if changed.is_empty() {
            self.notice = "Nothing changed.".into();
            return false;
        }
        let what = format!("{} new values for {}", changed.len(), self.editor.label(&iri));
        let ok = self.propose(self.editor.propose(ModelProposalV1::SetProperties { element: iri.clone(), values: changed }), &what);
        if ok {
            // Keep what `propose` said, a failed model read included; editing the values again only prompts.
            let said = std::mem::take(&mut self.notice);
            self.values_of = Some(iri);
            self.edit_values();
            self.notice = said;
        }
        ok
    }
}

fn say(e: &ServerError) -> String {
    match e {
        ServerError::Conflict => "it changed elsewhere".into(),
        ServerError::Other(m) => m.clone(),
    }
}

fn short(iri: &str) -> &str {
    iri.rsplit(['#', '/', ':']).next().unwrap_or(iri)
}

fn act<S: HasFlowSession<E> + HasArchitectureView, E: DiagramEditor + 'static>(label: &str, key: &str, on: bool, k: &Skin, f: fn(&mut Session<E>)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(move |s: &mut S| f(s.flow_mut())).build(k).press_on_return().key(key.to_owned())
}

/// The editing controls: view edits, model proposals, the values inspector, saving, and what
/// happened last.
pub fn toolbar<S: HasFlowSession<E> + HasArchitectureView, E: DiagramEditor + 'static>(fs: &Session<E>, k: &Skin) -> El {
    let sel = fs.selected_step();
    let selected = sel.as_deref().map(|i| fs.editor.label(i));
    let movable = fs.editor.link_kinds().iter().any(|(r, _)| r == "flow");
    let view_edits = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .child(act::<S, E>(if fs.unsaved() { "Save" } else { "Saved" }, "flow-save", fs.unsaved(), k, Session::save))
        .child(act::<S, E>("Reopen", "flow-reopen", true, k, Session::reopen))
        .child(act::<S, E>("Remove from diagram", "flow-hide", sel.is_some(), k, Session::hide_selected))
        .child(act::<S, E>(&format!("Show {} removed", fs.editor.hidden().len()), "flow-show", !fs.editor.hidden().is_empty(), k, Session::show_hidden));
    let field = |edit: &TextEdit, label: &str, placeholder: &str, pick: fn(&mut S) -> &mut TextEdit| TextInput::new(edit).label(label).placeholder(placeholder).width(Some(220.0)).on_edit(pick).build(k);
    let kind_word = |k: Option<(String, String)>| k.map_or_else(|| "none".to_owned(), |(r, t)| format!("{} ({})", r.replace('_', " "), short(&t)));
    let mut model_edits = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .center_y()
        .child(act::<S, E>("Connect from selected", "flow-connect-from", sel.is_some() && fs.link_kind().is_some(), k, Session::connect_from_selected));
    if fs.editor.link_kinds().len() > 1 {
        model_edits = model_edits.child(act::<S, E>(&format!("Link as: {}", kind_word(fs.link_kind())), "flow-link-kind", true, k, Session::next_link_kind));
    }
    model_edits = model_edits
        .child(field(&fs.link_label, "Link label", "optional", |s| &mut s.flow_mut().link_label))
        .child(act::<S, E>("Connect to selected", "flow-connect-to", fs.connect_from.is_some() && sel.is_some() && fs.connect_from != sel, k, |f| {
            f.connect_to_selected();
        }));
    if fs.editor.element_kinds().len() > 1 {
        model_edits = model_edits.child(act::<S, E>(&format!("New as: {}", kind_word(fs.element_kind())), "flow-element-kind", true, k, Session::next_element_kind));
    }
    model_edits = model_edits
        .child(field(&fs.new_step, "New element", "its name", |s| &mut s.flow_mut().new_step))
        .child(act::<S, E>("Propose new element", "flow-new-step", fs.element_kind().is_some(), k, |f| {
            f.add_new_step();
        }))
        .child(field(&fs.relabel, "New label", "for the selected element", |s| &mut s.flow_mut().relabel))
        .child(act::<S, E>("Propose label", "flow-relabel", sel.is_some(), k, |f| {
            f.relabel_selected();
        }))
        .child(act::<S, E>("Delete from model", "flow-delete", sel.is_some() || fs.selected_link().is_some(), k, |f| {
            f.delete_selected();
        }));
    // The inspector: what the selected element shows, edited as text, proposed all at once.
    let mut inspector = row().gap(k.s(8.0)).flex_wrap().center_y().child(act::<S, E>("Edit values", "flow-edit-values", sel.as_ref().is_some_and(|i| !fs.editor.values(i).is_empty()), k, Session::edit_values));
    for (i, (role, p, edit)) in fs.values.iter().enumerate() {
        inspector = inspector.child(
            TextInput::new(edit)
                .label(format!("{} ({})", role.replace('_', " "), short(p)))
                .placeholder("value")
                .width(Some(160.0))
                .on_edit(move |s: &mut S| &mut s.flow_mut().values[i].2)
                .build(k)
                .key(format!("flow-value-{i}")),
        );
    }
    if !fs.values.is_empty() {
        inspector = inspector.child(act::<S, E>("Propose values", "flow-propose-values", true, k, |f| {
            f.propose_values();
        }));
    }
    let found = fs.found.iter().map(|e| {
        let iri = e.iri.clone();
        Button::new(format!("Add {}", e.label)).variant(ButtonVariant::Ghost).on_press(move |s: &mut S| s.flow_mut().add(&iri)).build(k).press_on_return().label(format!("Add {} ({}) to the diagram", e.label, e.iri))
    });
    let add = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .center_y()
        .child(TextInput::new(&fs.search).label("Add existing").placeholder("search the model").width(Some(220.0)).on_edit(|s: &mut S| &mut s.flow_mut().search).on_submit(|s: &mut S, _| s.flow_mut().find()).build(k))
        .child(act::<S, E>("Find", "flow-find", true, k, Session::find))
        .children(found);
    let status = format!(
        "{}{}{}",
        fs.notice,
        selected.map_or(String::new(), |l| format!(" Selected: {l}.")),
        fs.connect_from.as_deref().map_or(String::new(), |f| format!(" Link from {}.", fs.editor.label(f)))
    );
    let view_help = if movable { "View: drag a step to another cell; remove or show elements; add existing ones. Save keeps them in this diagram only." } else { "View: remove or show elements; add existing ones. Save keeps them in this diagram only. Dragging a board card or a chart mark asks the host to change its value." };
    col()
        .key("flow-toolbar")
        .gap(k.s(8.0))
        .child(text(view_help).font(k.ty.small).color(k.c.text_weak).wrap())
        .child(view_edits)
        .child(add)
        .child(text("Model: the host approves or refuses each change.").font(k.ty.small).color(k.c.text_weak).wrap())
        .child(model_edits)
        .child(inspector)
        .child(text(status).key("flow-notice").font(k.ty.small).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite))
}
