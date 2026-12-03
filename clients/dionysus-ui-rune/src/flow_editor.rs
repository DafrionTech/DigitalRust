//! ADR-023 step 8 in the Rune client: a flowchart or swimlane linked to the model on a server,
//! edited in place. A [`FlowSession`] opens a saved diagram (its members as the model has them,
//! and its view state), keeps a [`FlowEditor`] and the canvas drawing it, and talks to the
//! server through [`FlowServer`]: in process ([`Local`]) or over HTTP ([`Remote`]).
//!
//! View edits (drag a step to another cell, hide it, show hidden ones, add an existing
//! element) change only this diagram and are kept by Save; Reopen reads it all back. Model edits
//! (connect two steps, add a new step, relabel one) are proposals the host answers; the diagram
//! changes only once the host accepts, and says why when it refuses.

use std::sync::Arc;

use digitalrust_client_http::{DiagramCallError, Http};
use digitalrust_view::{
    DIAGRAM_WIRE_SCHEMA_VERSION, DiagramMembersAddRequest, DiagramMembersRead, DiagramModelRead, DiagramRead, ModelProposalV1, read_diagram, DiagramStateRead, DiagramStateUpdateRequest, DiagramStore, DiagramViewState, ModelElementV1,
    ModelProposalAnswer, ModelProposalRequest, ModelSource, add_diagram_members, propose_model_change, read_diagram_members, read_diagram_model, read_diagram_state, update_diagram_state,
};
use dionysus_visualization::Point;
use dionysus_visualization::flow_edit::{FlowBinding, FlowEditor};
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

/// An open linked diagram.
pub struct FlowSession {
    pub editor: FlowEditor,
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
}

pub trait HasFlowSession: 'static {
    fn flow(&self) -> &FlowSession;
    fn flow_mut(&mut self) -> &mut FlowSession;
}

impl FlowSession {
    /// Opens saved diagram `iri` from `server`: its type and bindings from its saved definition.
    pub fn open_saved(iri: &str, title: &str, server: Box<dyn FlowServer>, size: (f32, f32)) -> Result<FlowSession, String> {
        let read = server.read_diagram(iri).map_err(|e| say(&e))?;
        let definition = read.definition.ok_or_else(|| format!("diagram {iri} is not defined"))?;
        let binding = FlowBinding::from_definition(&definition)?;
        let view = digitalrust_view::ViewId::new(iri).map_err(|e| e.to_string())?;
        Ok(FlowSession::open(FlowEditor::new(title, binding, view), server, size))
    }

    /// Opens `editor`'s diagram from `server`.
    pub fn open(editor: FlowEditor, server: Box<dyn FlowServer>, size: (f32, f32)) -> FlowSession {
        let mut av = ArchitectureView::new(editor.figure.clone(), size);
        av.movable = true;
        let mut s = FlowSession { editor, av, server, state_version: String::new(), members_version: String::new(), saved: None, search: TextEdit::default(), found: Vec::new(), new_step: TextEdit::default(), relabel: TextEdit::default(), link_label: TextEdit::default(), connect_from: None, notice: String::new() };
        s.reopen();
        s.av.fit();
        s
    }

    fn iri(&self) -> String {
        self.editor.view.to_string()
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
                        self.notice = format!("Opened {} steps from the model, revision {}.", self.editor.elements.len(), self.editor.revision);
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
        self.av.figure = self.editor.figure.clone();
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

    /// The selected step's element IRI, if a step is selected.
    pub fn selected_step(&self) -> Option<String> {
        self.av.selected.clone().filter(|id| self.editor.elements.iter().any(|e| e.iri == *id))
    }

    /// A step dropped at world point `at` snaps to the cell there.
    pub fn moved(&mut self, iri: &str, at: Point) -> bool {
        let cell = self.editor.cells.cell_at(at);
        if !self.editor.move_to(iri, cell) {
            self.sync();
            return false;
        }
        let (c, r) = self.editor.cell_of(iri).unwrap_or(cell);
        self.notice = format!("Moved {} to column {}, row {}. Save keeps it.", self.editor.label(iri), c + 1, r + 1);
        self.sync();
        true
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
                self.found = found.into_iter().filter(|e| !self.editor.elements.iter().any(|m| m.iri == e.iri)).collect();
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
                self.notice = format!("The host accepted {what}.{also}");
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

    /// Proposes an arrow from the start chosen to the selected step.
    pub fn connect_to_selected(&mut self) -> bool {
        let (Some(from), Some(to)) = (self.connect_from.clone(), self.selected_step()) else { return false };
        let label = self.link_label.text.clone();
        let request = self.editor.propose_link(&from, &to, &label);
        let what = format!("a relationship from {} to {}", self.editor.label(&from), self.editor.label(&to));
        self.connect_from = None;
        self.propose(request, &what)
    }

    /// Proposes a new step named as typed.
    pub fn add_new_step(&mut self) -> bool {
        let label = self.new_step.text.trim().to_owned();
        if label.is_empty() {
            self.notice = "Type the new step's name first.".into();
            return false;
        }
        let ok = self.propose(self.editor.propose_step(&label), &format!("a new step \"{label}\""));
        if ok {
            self.new_step = TextEdit::default();
        }
        ok
    }

    /// Proposes deleting the selected step from the model, or the selected arrow's relationship.
    pub fn delete_selected(&mut self) -> bool {
        let Some(id) = self.av.selected.clone() else { return false };
        if self.editor.elements.iter().any(|e| e.iri == id) {
            let what = format!("deleting {} from the model", self.editor.label(&id));
            return self.propose(self.editor.propose(ModelProposalV1::DeleteElement { element: id }), &what);
        }
        if let Some(l) = self.editor.links.iter().find(|l| l.iri == id).cloned() {
            let what = format!("deleting the relationship from {} to {}", self.editor.label(&l.source), self.editor.label(&l.target));
            return self.propose(self.editor.propose(ModelProposalV1::DeleteRelationship { relationship: l.iri }), &what);
        }
        false
    }

    /// Proposes the typed label for the selected step.
    pub fn relabel_selected(&mut self) -> bool {
        let Some(iri) = self.selected_step() else { return false };
        let label = self.relabel.text.trim().to_owned();
        let what = format!("renaming {} to \"{label}\"", self.editor.label(&iri));
        let ok = self.propose(self.editor.propose_label(&iri, &label), &what);
        if ok {
            self.relabel = TextEdit::default();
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

fn act<S: HasFlowSession + HasArchitectureView>(label: &str, key: &str, on: bool, k: &Skin, f: fn(&mut FlowSession)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(move |s: &mut S| f(s.flow_mut())).build(k).press_on_return().key(key.to_owned())
}

/// The editing controls: view edits, model proposals, saving, and what happened last.
pub fn toolbar<S: HasFlowSession + HasArchitectureView>(fs: &FlowSession, k: &Skin) -> El {
    let sel = fs.selected_step();
    let selected = sel.as_deref().map(|i| fs.editor.label(i));
    let view_edits = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .child(act::<S>(if fs.unsaved() { "Save" } else { "Saved" }, "flow-save", fs.unsaved(), k, FlowSession::save))
        .child(act::<S>("Reopen", "flow-reopen", true, k, FlowSession::reopen))
        .child(act::<S>("Remove from diagram", "flow-hide", sel.is_some(), k, FlowSession::hide_selected))
        .child(act::<S>(&format!("Show {} removed", fs.editor.hidden.len()), "flow-show", !fs.editor.hidden.is_empty(), k, FlowSession::show_hidden));
    let field = |edit: &TextEdit, label: &str, placeholder: &str, pick: fn(&mut S) -> &mut TextEdit| TextInput::new(edit).label(label).placeholder(placeholder).width(Some(220.0)).on_edit(pick).build(k);
    let model_edits = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .center_y()
        .child(act::<S>("Connect from selected", "flow-connect-from", sel.is_some(), k, FlowSession::connect_from_selected))
        .child(field(&fs.link_label, "Arrow label", "optional", |s| &mut s.flow_mut().link_label))
        .child(act::<S>("Connect to selected", "flow-connect-to", fs.connect_from.is_some() && sel.is_some() && fs.connect_from != sel, k, |f| {
            f.connect_to_selected();
        }))
        .child(field(&fs.new_step, "New step", "its name", |s| &mut s.flow_mut().new_step))
        .child(act::<S>("Propose new step", "flow-new-step", true, k, |f| {
            f.add_new_step();
        }))
        .child(field(&fs.relabel, "New label", "for the selected step", |s| &mut s.flow_mut().relabel))
        .child(act::<S>("Propose label", "flow-relabel", sel.is_some(), k, |f| {
            f.relabel_selected();
        }))
        .child(act::<S>("Delete from model", "flow-delete", fs.av.selected.as_ref().is_some_and(|id| fs.editor.elements.iter().any(|e| e.iri == *id) || fs.editor.links.iter().any(|l| l.iri == *id)), k, |f| {
            f.delete_selected();
        }));
    let found = fs.found.iter().map(|e| {
        let iri = e.iri.clone();
        Button::new(format!("Add {}", e.label)).variant(ButtonVariant::Ghost).on_press(move |s: &mut S| s.flow_mut().add(&iri)).build(k).press_on_return().label(format!("Add {} ({}) to the diagram", e.label, e.iri))
    });
    let add = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .center_y()
        .child(TextInput::new(&fs.search).label("Add existing").placeholder("search the model").width(Some(220.0)).on_edit(|s: &mut S| &mut s.flow_mut().search).on_submit(|s: &mut S, _| s.flow_mut().find()).build(k))
        .child(act::<S>("Find", "flow-find", true, k, FlowSession::find))
        .children(found);
    let status = format!(
        "{}{}{}",
        fs.notice,
        selected.map_or(String::new(), |l| format!(" Selected: {l}.")),
        fs.connect_from.as_deref().map_or(String::new(), |f| format!(" Arrow from {}.", fs.editor.label(f)))
    );
    col()
        .key("flow-toolbar")
        .gap(k.s(8.0))
        .child(text("View: drag a step to another cell; remove or show steps; add existing elements. Save keeps them in this diagram only.").font(k.ty.small).color(k.c.text_weak).wrap())
        .child(view_edits)
        .child(add)
        .child(text("Model: the host approves or refuses each change.").font(k.ty.small).color(k.c.text_weak).wrap())
        .child(model_edits)
        .child(text(status).key("flow-notice").font(k.ty.small).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite))
}
