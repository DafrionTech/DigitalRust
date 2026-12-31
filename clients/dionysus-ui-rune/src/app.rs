//! The client of one application description: its controllers, action keys and the request
//! queue between the runtime and the transport. Renderer-free: nothing here names the renderer.

pub use crate::description::{AppDescription, Editor, Hint, Kind, Offer, RoleAction};
use crate::http::{DiagramAnswer, DiagramJob, Remote, Wake};
use digitalrust_view::{DiagramStore, MemoryDiagramStore, read_diagram_state, update_diagram_state};
use digitalrust_client_http::DiagramCallError;
use crate::transport::{InProcess, MOVIE_CHANGED, related, show};
use digitalrust_client_core::Clock;
use digitalrust_client_core::controller::{Action, Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{Answer, Call, Invalid, Outcome, Refused, Transport, Unreachable};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget, views};
use digitalrust_client_runtime::{Client, Dispatched, Keys, Location, RequestId, Status, Target};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::Restriction;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{FieldType, Operation};
use std::collections::{BTreeMap, BTreeSet};
use digitalrust_runtime::events::Event;
use std::ops::Deref;
use std::sync::{Arc, mpsc};

pub use crate::filmology::KINDS;

/// HTTP mode has no event wire: it reads the view again this often, in app seconds.
// shortcut: poll instead of events over HTTP; Dionysus specifies no client event wire. Replace
// with a subscription once Aphrodites names one (SSE, WebSocket or the mesh).
pub const POLL: f64 = 5.0;

/// The wall clock, or the Unix second in `DIONYSUS_CLOCK` when set: reference screenshots of
/// earlier data show a time, and a fixed one keeps their bytes the same from run to run.
pub struct AppClock;

impl Clock for AppClock {
    fn now(&self) -> std::time::SystemTime {
        match std::env::var("DIONYSUS_CLOCK").ok().and_then(|s| s.parse().ok()) {
            Some(secs) => std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs),
            None => std::time::SystemTime::now(),
        }
    }
}

/// The model diagram's controller (DUK §8). Read-only: its keys lead only to client views, never
/// to a server operation, because the model changes through the twin, not from the diagram.
pub const DIAGRAM: &str = "ModelDiagram";

/// Governs the diagram view: turns its gestures into actions, as every controller does.
pub struct DiagramController;

impl Controller for DiagramController {
    fn name(&self) -> &'static str {
        DIAGRAM
    }

    fn raise(&self, gesture: Gesture) -> Result<Action, digitalrust_core::validation::Refusal> {
        let (name, entity, input) = match gesture {
            Gesture::Choose { action, entity } => (action, entity, Fields::new()),
            Gesture::Submit { action, entity, draft } => (action, entity, draft),
        };
        Ok(Action { controller: DIAGRAM, name, entity, input })
    }
}

/// The hand-written Filmology description's kind of `ty`.
pub fn kind_of_type(ty: &str) -> Option<&'static Kind> {
    crate::filmology::description().kind_of_type(ty)
}

/// The hand-written Filmology description's action keys.
pub fn keys() -> Keys {
    crate::filmology::description().keys()
}

/// Reads change nothing; every other operation is a change, after which the view is read again.
pub fn is_change(method: &str) -> bool {
    !(method.starts_with("read") || method.starts_with("list_"))
}

/// What a picker fills: a relationship offer, or an identifier input of the create form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Role(&'static str, Offer),
    Field(String),
}

/// One input of a form. A form has editable values only: read-only values and value references
/// are shown on the Object Page, never in a form, and never sent.
#[derive(Clone, Debug)]
pub struct FormField {
    pub name: String,
    pub ty: FieldType,
    /// What the widget says about the value: its kind and declared restrictions.
    pub about: String,
    /// For an identifier: the type it picks.
    pub far: Option<&'static Kind>,
    /// The description's presentation hint for it, if any.
    pub hint: Option<&'static Hint>,
}

/// A rule an input of the form on screen breaks, by the client's check (Dionysus 2.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub field: String,
    /// The check's name, as the server names its own: `wrong_type`, `restriction`, `format`,
    /// `choice` or `pattern`.
    pub check: &'static str,
    pub message: String,
}

/// The server this process started, in process or behind `--http`; none with `--server`.
pub struct Local(Option<Arc<InProcess>>);

impl Deref for Local {
    type Target = InProcess;
    /// Only Filmology's scenes and tests reach the in-process server; every request path checks
    /// [`State::remote`] first.
    fn deref(&self) -> &InProcess {
        self.0.as_deref().expect("an in-process server: the client was not started with --server")
    }
}

pub struct State {
    /// The application the client shows.
    pub desc: &'static AppDescription,
    pub client: Client<AppClock>,
    pub server: Local,
    /// Set in HTTP mode: calls go over HTTP on a worker thread.
    pub remote: Option<Remote>,
    /// Where saved diagrams are kept when nothing goes over HTTP; in HTTP mode the server's.
    // shortcut: in memory, as the in-process Filmology server's own data is; give it a file store
    // when that server's data outlives the process.
    pub diagram_store: Option<Arc<dyn DiagramStore>>,
    /// Diagram answers the in-process store gave, not yet taken.
    pub(crate) diagram_inbox: Vec<DiagramAnswer>,
    pub controllers: Vec<EntityController>,
    pub views: Vec<ViewDescriptor>,
    pub operations: Vec<Operation>,
    /// Sent calls and when the (simulated) answer is due, in app seconds.
    pub inflight: Vec<(RequestId, Call, f64)>,
    /// How long the server takes to answer, in seconds (reference check 1.b).
    pub delay: f64,
    pub now: f64,
    /// Input a client controller refused before sending, by the form it was in (Dionysus 2.4).
    pub early: Option<(Location, Invalid)>,
    /// Off only for reviewer check 4: the server, not the controller, refuses the year.
    pub early_checks: bool,
    pub picking: Option<Pick>,
    /// A related entity's create form opened from a form's widget: (that form, the widget's input,
    /// the create form). Its success selects the new entity in the first form's draft and returns there.
    pub returning: Option<(Location, String, Location)>,
    /// The entity a delete waits on the person's confirmation for (Dionysus 2.8).
    pub confirm: Option<Id>,
    /// A composed child that Remove deletes once the person confirms: (the parent's role, the child).
    pub removing: Option<(&'static str, Id)>,
    /// A create form's identifier input set from the parent it is created for, by composition:
    /// (the form, the input). It shows the parent and cannot be changed there.
    pub fixed: Option<(Location, String)>,
    /// Events from the in-process server's bus, taken at the next delivery. None over HTTP.
    events: Option<mpsc::Receiver<Event>>,
    /// Over HTTP: when the view is read again next (see [`POLL`]).
    pub next_poll: f64,
    /// The form the person is filling: its inputs edited so far, and whether Save was tried.
    /// A field shows its problem only once edited, or after a Save attempt.
    pub checks: Option<(Location, BTreeSet<String>, bool)>,
    /// The description's patterns, compiled once, by their regex.
    patterns: BTreeMap<&'static str, regex::Regex>,
}

impl State {
    pub fn new(server: InProcess) -> Self {
        Self::in_process(Arc::new(server), keys())
    }

    /// A client of `server` in this process with the action keys `keys`. Several may share one
    /// server: each subscribes to its events (reference check 4.a).
    pub fn in_process(server: Arc<InProcess>, keys: Keys) -> Self {
        let (tx, rx) = mpsc::channel();
        server.bus.subscribe(MOVIE_CHANGED, move |e| tx.send(e.clone()).map_err(|_| "client closed".to_owned()));
        let mut s = Self::with(crate::filmology::description(), Local(Some(server)), None, keys);
        s.events = Some(rx);
        s.diagram_store = Some(Arc::new(MemoryDiagramStore::default()));
        s
    }

    /// `server` served over HTTP on a local port, called as `caller` (Work step 2).
    pub fn over_http(server: InProcess, caller: &str) -> Self {
        let server = Arc::new(server);
        let desc = crate::filmology::description();
        let remote = Remote::serve(desc, server.clone(), caller, Arc::new(MemoryDiagramStore::default()));
        Self::with(desc, Local(Some(server)), Some(remote), desc.keys())
    }

    /// The application `desc` on an already running server at `authority` (`host:port`), over
    /// HTTP. Nothing runs in this process: an unreachable server shows as out of reach.
    pub fn external(desc: &'static AppDescription, authority: &str) -> Self {
        let remote = Remote::connect(desc, authority);
        Self::with(desc, Local(None), Some(remote), desc.keys())
    }

    fn with(desc: &'static AppDescription, server: Local, remote: Option<Remote>, keys: Keys) -> Self {
        let start = match desc.kinds.first() {
            Some(first) => Location { controller: first.client, view: ViewKind::List, entity: None },
            // A model with no entity type to list: the model diagram, in the shell with its
            // standard functions.
            None => Location { controller: DIAGRAM, view: ViewKind::Diagram, entity: None },
        };
        let mut client = Client::new(AppClock, keys.clone(), start);
        // The only permission answer the server gives: no permission is configured for the
        // component, so every operation is allowed. Otherwise each stays unknown, offered only
        // once a call shows the server allowed it (the answer's shape is Dionysus open decision 3).
        let unrestricted = match &remote {
            Some(r) => r.unrestricted == Ok(true),
            None => server.unrestricted(),
        };
        if unrestricted {
            for target in keys.values() {
                if let Target::Server { operation, .. } = target {
                    client.set_permission(*operation, true);
                }
            }
        }
        let mut all = Vec::new();
        let mut controllers = Vec::new();
        for k in &desc.kinds {
            all.extend(views(desc.model, k.ty, k.client, true).expect("the description's views generate"));
            controllers.push(EntityController { name: k.client, entity_type: k.ty, model: desc.model });
        }
        let operations = desc.operations.clone();
        // An invalid pattern checks nothing here: `run` refuses the description before this.
        let patterns = desc.hints.iter().filter_map(|(_, _, h)| h.pattern).filter_map(|p| Some((p.regex, crate::validation::compile(&p).ok()?))).collect();
        let mut s = State {
            desc,
            client,
            server,
            remote,
            diagram_store: None,
            diagram_inbox: Vec::new(),
            controllers,
            views: all,
            operations,
            inflight: Vec::new(),
            delay: 0.0,
            now: 0.0,
            early: None,
            early_checks: true,
            picking: None,
            returning: None,
            confirm: None,
            removing: None,
            fixed: None,
            events: None,
            next_poll: POLL,
            checks: None,
            patterns,
        };
        s.refresh();
        s
    }

    /// Reads or saves a diagram's view state: over HTTP in HTTP mode, else in this process's
    /// store. The answer comes from [`State::diagram_answers`].
    pub fn send_diagram(&mut self, job: DiagramJob) {
        if let Some(remote) = &self.remote {
            return remote.send_diagram(job);
        }
        let refused = |e: digitalrust_view::DiagramStateError| match e {
            digitalrust_view::DiagramStateError::Conflict { current, .. } => DiagramCallError::Conflict { current_version: current },
            other => DiagramCallError::Refused(other.to_string()),
        };
        let answer = match (&self.diagram_store, job) {
            (None, DiagramJob::Read(_)) => DiagramAnswer::Read(Err(DiagramCallError::Refused("this client keeps no diagrams".into()))),
            (None, DiagramJob::Update(_)) => DiagramAnswer::Updated(Err(DiagramCallError::Refused("this client keeps no diagrams".into()))),
            (Some(store), DiagramJob::Read(iri)) => DiagramAnswer::Read(read_diagram_state(store.as_ref(), &iri).map_err(refused)),
            (Some(store), DiagramJob::Update(request)) => DiagramAnswer::Updated(update_diagram_state(store.as_ref(), &request).map_err(refused)),
        };
        self.diagram_inbox.push(answer);
    }

    /// The diagram answers that arrived since this was last asked.
    pub fn diagram_answers(&mut self) -> Vec<DiagramAnswer> {
        let mut answers = std::mem::take(&mut self.diagram_inbox);
        if let Some(remote) = &self.remote {
            answers.extend(remote.diagram_answers());
        }
        answers
    }

    pub fn set_wake(&self, wake: Wake) {
        if let Some(r) = &self.remote {
            r.set_wake(wake);
        }
    }

    pub fn location(&self) -> &Location {
        self.client.current()
    }

    pub fn kind(&self) -> &'static Kind {
        self.desc.kind_of_client(self.location().controller)
    }

    /// The descriptor of the view the person is on.
    pub fn view(&self) -> &ViewDescriptor {
        self.view_of(self.location().view)
    }

    pub fn view_of(&self, kind: ViewKind) -> &ViewDescriptor {
        let entity_type = self.kind().ty;
        self.views.iter().find(|v| v.entity_type == entity_type && v.kind == kind).expect("a view for every location")
    }

    /// A gesture in a view goes to that view's one governing controller (Dionysus 3.1, DUK-04).
    pub fn gesture(&mut self, controller: &'static str, gesture: Gesture) {
        let c: &dyn Controller = if controller == DIAGRAM { &DiagramController } else { self.controllers.iter().find(|c| c.name() == controller).expect("a view's controller exists") };
        let action = match (gesture, self.early_checks) {
            // Reviewer check 4 only: past the controller, so the server's own check answers.
            (Gesture::Submit { action, entity, draft }, false) => Action { controller, name: action, entity, input: draft },
            (gesture, _) => match c.raise(gesture) {
                Ok(action) => action,
                Err(refusal) => {
                    // Nothing is sent; the form shows why, next to the widget (Dionysus 2.4).
                    let invalid = Invalid { check: refusal.check().into(), field: refusal.field().map(str::to_owned), message: refusal.to_string() };
                    self.early = Some((self.location().clone(), invalid));
                    return;
                }
            },
        };
        self.early = None;
        match self.client.dispatch(action) {
            Dispatched::Stay => {}
            Dispatched::Navigated => self.refresh(),
            Dispatched::Call(id, call) => match &self.remote {
                Some(remote) => remote.send(id, call),
                None => self.inflight.push((id, call, self.now + self.delay)),
            },
        }
    }

    pub fn back(&mut self) {
        // Cancelling a create form opened from a widget returns to its form, the draft unchanged.
        self.returning = None;
        if self.client.back() {
            self.refresh();
        }
    }

    /// Asks the server for what the new view shows: the list, or the entity. A create form reads nothing.
    fn refresh(&mut self) {
        self.picking = None;
        self.confirm = None;
        self.removing = None;
        self.fixed = None;
        self.reread();
    }

    /// Reads what the view shows again, leaving open pickers and dialogs as they are.
    fn reread(&mut self) {
        let at = self.location().clone();
        let action = match (at.view, &at.entity) {
            (ViewKind::List, _) => "load",
            (_, Some(_)) => "read",
            (_, None) => return,
        };
        self.gesture(at.controller, Gesture::Choose { action, entity: at.entity });
    }

    /// Makes the server answer `delay` seconds after a call, calls already sent included.
    pub fn set_delay(&mut self, delay: f64) {
        self.delay = delay;
        for (_, _, due) in &mut self.inflight {
            *due = self.now + delay;
        }
    }

    /// Delivers every answer due by `now`. True when one arrived.
    pub fn deliver(&mut self, now: f64) -> bool {
        self.now = now;
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.inflight).into_iter().partition(|(_, _, at)| *at <= now);
        self.inflight = waiting;
        let mut delivered = !due.is_empty();
        for (id, call, _) in due {
            let answer = crate::transport::block_on(self.server.call(call));
            self.answered(id, answer);
        }
        let remote: Vec<_> = self.remote.as_ref().map(Remote::answers).unwrap_or_default();
        delivered |= !remote.is_empty();
        for (id, answer) in remote {
            self.answered(id, answer);
        }
        let events: Vec<Event> = self.events.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for event in &events {
            self.take_event(event);
        }
        if self.remote.is_some() && now >= self.next_poll {
            self.next_poll = now + POLL;
            // Not an Edit Form: a reread would replace a server refusal's message under the draft.
            if self.client.pending().values().all(|p| p.lost) && self.location().view != ViewKind::Edit {
                self.reread();
            }
        }
        delivered || !events.is_empty()
    }

    /// An event from the server: taken once per source and identifier (Dionysus 4.1). It says only
    /// that a movie changed, so the client reads what it shows of that movie again from its owner,
    /// the server, and ignores the event's data otherwise (4.2).
    pub fn take_event(&mut self, event: &Event) {
        if !self.client.event(&event.source, event.id.as_str()) {
            return;
        }
        let Some(Value::Text(movie)) = event.data.get("id") else { return };
        let at = self.location().clone();
        let shown = at.controller == "MovieClient" && (at.view == ViewKind::List || at.entity.as_ref().is_some_and(|e| e.as_str() == movie));
        // A read already on its way answers with the change too.
        let reading = self.client.pending().values().any(|p| p.origin == at && !p.lost && !is_change(p.call.operation.method));
        if shown && !reading {
            self.reread();
        }
    }

    pub(crate) fn answered(&mut self, id: RequestId, answer: Result<Outcome, Unreachable>) {
        let Some((operation, origin)) = self.client.pending().get(&id).map(|p| (p.call.operation, p.origin.clone())) else { return };
        let created = match &answer {
            Ok(Outcome::Found(Answer::Id(new))) => Some(new.clone()),
            _ => None,
        };
        // What the server did with this caller's call is its answer on the operation (Dionysus 2.1).
        match &answer {
            Ok(Outcome::Refused(Refused::NotAllowed)) => self.client.set_permission(operation, false),
            Ok(Outcome::Found(_) | Outcome::NotFound | Outcome::Refused(Refused::InvalidInput(_))) => self.client.set_permission(operation, true),
            _ => {}
        }
        let before = self.location().clone();
        let changed = is_change(operation.method) && matches!(answer, Ok(Outcome::Found(_)));
        let lost_read = !is_change(operation.method) && answer == Err(Unreachable);
        self.client.complete(id, answer);
        // A lost read is given up: its view shows its earlier data, marked. A lost change stays
        // waiting and is never sent again (Dionysus 4.4).
        if lost_read {
            self.client.abandon(id);
        }
        if let (Some(new), Some((to, field, form))) = (created, self.returning.clone())
            && origin == form
        {
            // The create went through and opened the new entity; back to the form it was for.
            self.returning = None;
            self.client.back();
            self.client.draft_mut(&to).insert(field, Value::text(new.as_str()));
            self.refresh();
            // The new entity's label, from the same list a Select shows (a read, so the draft stays).
            self.gesture(to.controller, Gesture::Choose { action: self.desc.kind_of_client(form.controller).pick, entity: None });
            return;
        }
        // After a change the client shows the entity as the server has it: it reads it again (2.5).
        if *self.location() != before || changed {
            self.refresh();
        }
    }

    /// When the next answer is due, if one is awaited.
    pub fn next_due(&self) -> Option<f64> {
        let poll = self.remote.is_some().then_some(self.next_poll);
        self.inflight.iter().map(|(_, _, at)| *at).chain(poll).reduce(f64::min)
    }

    /// The inputs of the form on screen: the Edit view's widgets, or the create operation's inputs.
    pub fn form_fields(&self) -> Vec<FormField> {
        let k = self.kind();
        let desc = self.desc;
        let hint = |name: &str| desc.hint_of(k.ty, name);
        let about = |name: &str, ty: FieldType| {
            let mut words = vec![match (ty, hint(name).and_then(|h| h.editor.as_ref())) {
                (FieldType::Integer, _) => "whole number".to_owned(),
                (FieldType::Text, Some(e)) => editor_words(e),
                (FieldType::Text, None) => "text".to_owned(),
                (FieldType::Id, _) => "one existing entity".to_owned(),
            }];
            for r in desc.model.values(k.ty).filter(|d| d.name == name).flat_map(|d| d.restrictions) {
                words.push(match r {
                    Restriction::MaxChars(n) => format!("at most {n} characters"),
                    Restriction::Digits(n) => format!("{n} digits"),
                });
            }
            words.join(", ")
        };
        if self.location().entity.is_some() {
            let update = self.operation(k.update);
            return self
                .view()
                .widgets
                .iter()
                .filter(|w| if matches!(w.source, Source::Role(_)) { self.to_one_input(w, &update.input) } else { w.editable })
                .filter(|w| !desc.hidden(k.ty, w.name))
                .map(|w| {
                    if let Source::Role(side) = w.source {
                        return FormField { name: w.name.to_owned(), ty: FieldType::Id, about: about(w.name, FieldType::Id), far: desc.kind_of_type(side.far.entity_type), hint: hint(w.name) };
                    }
                    let ty = if w.component == Component::IntegerField { FieldType::Integer } else { FieldType::Text };
                    FormField { name: w.name.to_owned(), ty, about: about(w.name, ty), far: None, hint: hint(w.name) }
                })
                // The owned child's values the update takes (`primaryPoster.fileName`): scenario step 5.
                // shortcut: the answer carries no child values, so these start empty, name the child's
                // label, and only typed text is sent; prefill them once Record carries the child's values.
                .chain(update.input.iter().filter(|f| f.name.contains('.')).map(|f| {
                    let role = f.name.split('.').next().unwrap_or_default();
                    let now = self.location().entity.as_ref().and_then(|id| self.client.entity(id)).and_then(|r| related(&r.data, role)).and_then(|l| l.into_iter().next()).map(|(_, l)| l);
                    let about = match now {
                        Some(l) => format!("{}; its {role} now: {l}", about(&f.name, f.ty)),
                        None => about(&f.name, f.ty),
                    };
                    FormField { name: f.name.clone(), ty: f.ty, about, far: None, hint: None }
                }))
                .collect();
        }
        let read_only = |name: &str| desc.model.values(k.ty).any(|d| d.name == name && d.read_only);
        self.operation(k.create)
            .input
            .iter()
            .filter(|f| !read_only(&f.name) && !desc.hidden(k.ty, &f.name))
            .map(|f| FormField {
                name: f.name.clone(),
                ty: f.ty,
                about: about(&f.name, f.ty),
                far: (f.ty == FieldType::Id).then(|| desc.model.side(k.ty, &f.name).ok().and_then(|s| desc.kind_of_type(s.far.entity_type))).flatten(),
                hint: hint(&f.name),
            })
            .collect()
    }

    /// A to-one role widget, of whatever relationship kind, the update operation takes an
    /// identifier for: the form selects it. (The generic update takes none for a composition.)
    fn to_one_input(&self, w: &Widget, input: &[digitalrust_core::operation::Field]) -> bool {
        matches!(w.source, Source::Role(side) if side.far.max == Some(1)) && input.iter().any(|f| f.name == w.name && f.ty == FieldType::Id)
    }

    /// Whether the edit form of the entity on screen selects for the role widget `role`.
    pub fn form_selects(&self, role: &str) -> bool {
        let input = &self.operation(self.kind().update).input;
        self.view_of(ViewKind::Edit).widget(role).is_some_and(|w| self.to_one_input(w, input))
    }

    /// Whether the form on screen's identifier input `name` was set by the parent it is created for.
    pub fn is_fixed(&self, name: &str) -> bool {
        self.fixed.as_ref().is_some_and(|(form, input)| form == self.location() && input == name)
    }

    /// Whether the server allowed creating a `far` (PermissionGuard).
    pub fn can_create(&self, far: &Kind) -> bool {
        self.client.permission(far.client, "create").offered()
    }

    /// New… on the form's widget `field`: opens `far`'s create form; its success comes back here.
    pub fn new_related(&mut self, field: &str, far: &'static Kind) {
        let at = self.location().clone();
        self.gesture(at.controller, Gesture::Choose { action: far.new, entity: None });
        let form = self.location().clone();
        if form != at {
            self.returning = Some((at, field.to_owned(), form));
        }
    }

    /// New… on the parent's end `role` of the entity on screen: the child's create form, with this
    /// entity already set in its draft (and not changeable there, for a composition: the child is
    /// created as this one's part). Its create is the usual one request.
    pub fn new_child(&mut self, role: &str, far: &'static Kind) {
        let at = self.location().clone();
        let (Some(near), Ok(side)) = (at.entity.clone(), self.desc.model.side(self.kind().ty, role)) else { return };
        self.gesture(at.controller, Gesture::Choose { action: far.new, entity: None });
        let form = self.location().clone();
        if form != at {
            *self.client.draft_mut(&form) = Fields::from([(side.near.role.to_owned(), Value::text(near.as_str()))]);
            if side.relationship.kind == digitalrust_core::entity::Kind::Composition {
                self.fixed = Some((form, side.near.role.to_owned()));
            }
        }
    }

    pub fn operation(&self, name: &str) -> &Operation {
        self.operations.iter().find(|o| o.name == name).expect("an operation the server describes")
    }

    /// The person typed `text` into the form's input `name`; the draft holds it as its value.
    pub fn set_text(&mut self, name: &str, text: &str) {
        let integer = self.form_fields().iter().any(|f| f.name == name && f.ty == FieldType::Integer);
        // Text that is not a whole number stays text, so the controller says why it is refused.
        let value = match text.trim().parse() {
            Ok(i) if integer => Value::Int(i),
            _ => Value::text(text),
        };
        let at = self.location().clone();
        self.client.draft_mut(&at).insert(name.to_owned(), value);
        match &mut self.checks {
            Some((form, edited, _)) if *form == at => {
                edited.insert(name.to_owned());
            }
            _ => self.checks = Some((at, BTreeSet::from([name.to_owned()]), false)),
        }
    }

    /// Every rule an editable value of the form on screen breaks, in the form's order: the
    /// model's type and restrictions, a date hint's calendar date, a choice's values and a
    /// hint's pattern (one pure function each, in [`crate::validation`]).
    pub fn problems(&self) -> Vec<Problem> {
        if self.location().view != ViewKind::Edit {
            return Vec::new();
        }
        let ty = self.kind().ty;
        let shown = self.shown_values();
        let at = self.location();
        self.form_fields()
            .into_iter()
            .filter_map(|f| {
                if f.ty == FieldType::Id {
                    // A required end (minimum 1) left empty: the client says so, rather than
                    // letting the server create a default entity for it (Aphrodites 1.7).
                    let far = self.desc.model.side(ty, &f.name).ok().filter(|s| self.desc.choose_required && s.far.min >= 1)?.far;
                    let chosen = self.client.draft(at).is_some_and(|d| d.get(&f.name).is_some_and(|v| *v != Value::text("")));
                    let current = at.entity.as_ref().and_then(|id| self.client.entity(id)).and_then(|r| related(&r.data, &f.name)).is_some_and(|l| !l.is_empty());
                    let what = crate::description::noun(far.entity_type);
                    let article = if what.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
                    return (!chosen && !current).then(|| Problem { field: f.name, check: "required", message: format!("Choose {article} {what}") });
                }
                let restrictions = self.desc.model.values(ty).find(|d| d.name == f.name).map_or(&[][..], |d| d.restrictions);
                let pattern = f.hint.and_then(|h| h.pattern).and_then(|p| Some((self.patterns.get(p.regex)?, p.message)));
                let rules = crate::validation::Rules { integer: f.ty == FieldType::Integer, restrictions, editor: f.hint.and_then(|h| h.editor.as_ref()), pattern };
                let (check, message) = crate::validation::check(&rules, shown.get(&f.name).map_or("", String::as_str))?;
                Some(Problem { field: f.name, check, message })
            })
            .collect()
    }

    /// Whether Save was tried on the form on screen since it was opened or last sent.
    pub fn attempted(&self) -> bool {
        matches!(&self.checks, Some((form, _, true)) if form == self.location())
    }

    /// The problems the form shows: of the inputs edited, or all of them after a Save attempt.
    pub fn shown_problems(&self) -> Vec<Problem> {
        let Some((form, edited, attempted)) = &self.checks else { return Vec::new() };
        if form != self.location() {
            return Vec::new();
        }
        self.problems().into_iter().filter(|p| *attempted || edited.contains(&p.field)).collect()
    }

    /// Whether a change sent from the view on screen has no answer yet.
    pub fn sending(&self) -> bool {
        matches!(self.client.status(self.location()), Status::Pending(p) if is_change(p.call.operation.method))
    }

    /// Sends the form: one request to one public operation (Dionysus 2.3). While one is under way
    /// another press sends nothing.
    pub fn submit(&mut self) {
        if self.sending() {
            return;
        }
        let at = self.location().clone();
        let fields = self.form_fields();
        let mut draft: Fields = self.client.draft(&at).cloned().unwrap_or_default();
        // An emptied whole number is left out, not sent as text.
        draft.retain(|name, v| !(*v == Value::text("") && fields.iter().any(|f| &f.name == name && f.ty == FieldType::Integer)));
        // The client's checks first: with a problem nothing is sent, and every field shows its own.
        // Off only for reviewer check 4, with the controller's, so the server's check answers.
        let problems = self.early_checks && !self.problems().is_empty();
        match &mut self.checks {
            Some((form, _, attempted)) if *form == at => *attempted = problems,
            _ => self.checks = Some((at.clone(), BTreeSet::new(), problems)),
        }
        if problems {
            self.early = None;
            return;
        }
        let action = if at.entity.is_some() { "save" } else { "create" };
        self.gesture(at.controller, Gesture::Submit { action, entity: at.entity, draft });
    }

    /// Opens the picker for `pick`: the far type's list is asked for at this view.
    pub fn pick(&mut self, pick: Pick, far: &'static Kind) {
        self.picking = Some(pick);
        let at = self.location().clone();
        self.gesture(at.controller, Gesture::Choose { action: far.pick, entity: None });
    }

    /// The person chose `far` in the open picker.
    pub fn picked(&mut self, far: Id) {
        let at = self.location().clone();
        match self.picking.take() {
            Some(Pick::Field(name)) => {
                self.client.draft_mut(&at).insert(name, Value::text(far.as_str()));
            }
            Some(Pick::Role(role, offer)) => self.relate(role, offer, Some(far)),
            None => {}
        }
    }

    /// Performs a relationship offer on the entity on screen: one request (Dionysus 2.3, 2.6).
    pub fn relate(&mut self, role: &str, offer: Offer, far: Option<Id>) {
        let at = self.location().clone();
        let Some(a) = self.desc.role_action(at.controller, role, offer) else { return };
        let (entity, draft) = match a.near {
            // From the parent's end: one request on the chosen far entity, naming this one.
            Some(input) => (far, at.entity.map(|id| (input.to_owned(), Value::text(id.as_str()))).into_iter().collect()),
            None => (at.entity, a.far.zip(far).map(|(input, id)| (input.to_owned(), Value::text(id.as_str()))).into_iter().collect()),
        };
        self.gesture(at.controller, Gesture::Submit { action: a.action, entity, draft });
    }

    /// Remove on the composed child `child` of the parent's end `role`: waits for confirmation.
    pub fn ask_remove(&mut self, role: &'static str, child: Id) {
        self.removing = Some((role, child));
    }

    /// The confirmed Remove: one request, the far type's delete of the child (Dionysus 2.6).
    pub fn confirm_remove(&mut self) {
        let Some((role, child)) = self.removing.take() else { return };
        let at = self.location().clone();
        let Some(a) = self.desc.role_action(at.controller, role, Offer::Remove) else { return };
        self.gesture(at.controller, Gesture::Choose { action: a.action, entity: Some(child) });
    }

    /// What a delete of the entity on screen takes with it: each child it owns by composition.
    pub fn cascade(&self) -> Vec<&'static str> {
        self.view_of(ViewKind::Detail)
            .widgets
            .iter()
            .filter_map(|w| match w.source {
                Source::Role(side) if w.component == Component::Composition && side.near_is_parent => Some(w.name),
                _ => None,
            })
            .collect()
    }

    pub fn ask_delete(&mut self) {
        self.confirm = self.location().entity.clone();
    }

    pub fn confirm_delete(&mut self) {
        if let Some(id) = self.confirm.take() {
            let controller = self.location().controller;
            self.gesture(controller, Gesture::Choose { action: "delete", entity: Some(id) });
        }
    }

    /// The refusal the form on screen shows: the client's first problem after a Save attempt,
    /// else the controller's, else the server's; true when early (nothing was sent).
    pub fn refusal(&self) -> Option<(Invalid, bool)> {
        let at = self.location();
        if self.attempted()
            && let Some(p) = self.problems().into_iter().next()
        {
            return Some((Invalid { check: p.check.into(), field: Some(p.field), message: p.message }, true));
        }
        if let Some((loc, invalid)) = &self.early
            && loc == at
        {
            return Some((invalid.clone(), true));
        }
        match self.client.status(at) {
            digitalrust_client_runtime::Status::Ended(digitalrust_client_runtime::Ending::Refused(Refused::InvalidInput(invalid))) => Some((invalid.clone(), false)),
            _ => None,
        }
    }

    /// The shown text of each value widget or form input on screen, by name.
    pub fn shown_values(&self) -> BTreeMap<String, String> {
        let at = self.location();
        let record = at.entity.as_ref().and_then(|id| self.client.entity(id)).map(|r| &r.data.values);
        if at.view == ViewKind::Edit {
            if at.entity.is_some() && record.is_none() {
                return BTreeMap::new();
            }
            let draft = self.client.draft(at);
            return self
                .form_fields()
                .into_iter()
                .filter(|f| f.ty != FieldType::Id)
                .map(|f| {
                    let v = draft.and_then(|d| d.get(&f.name)).or_else(|| record.and_then(|r| r.get(&f.name)));
                    (f.name, v.map(show).unwrap_or_default())
                })
                .collect();
        }
        let Some(record) = record else { return BTreeMap::new() };
        let ty = self.kind().ty;
        self.view()
            .widgets
            .iter()
            .filter(|w| !matches!(w.source, Source::Role(_)) && !self.desc.hidden(ty, w.name))
            .map(|w| (w.name.to_owned(), record.get(w.name).map(show).unwrap_or_default()))
            .collect()
    }

    pub fn open(&mut self, controller: &'static str, kind: &Kind, entity: Id) {
        self.gesture(controller, Gesture::Choose { action: kind.open, entity: Some(entity) });
    }
}

/// What a hinted text input takes, as its widget says it.
pub(crate) fn editor_words(editor: &Editor) -> String {
    match editor {
        Editor::Multiline => "multi-line text".into(),
        Editor::RichText => "multi-line text, shown plain".into(),
        Editor::Date => "date, YYYY-MM-DD".into(),
        Editor::File => "path of a file on this computer".into(),
        Editor::Link => "link".into(),
        Editor::Secret => "secret text".into(),
        Editor::Choice(values) => format!("one of {}", values.join(", ")),
        Editor::Text | Editor::Reference => "text".into(),
    }
}
