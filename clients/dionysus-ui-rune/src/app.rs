//! The client of one application description: its controllers, action keys and the request
//! queue between the runtime and the transport. Renderer-free: nothing here names the renderer.

use crate::description::{UNDO, noun};
pub use crate::description::{AppDescription, Editor, Hint, Kind, Offer, RoleAction};
use crate::http::{DiagramAnswer, DiagramJob, Remote, Told, Wake};
use digitalrust_view::{DiagramStore, MemoryDiagramStore, read_diagram_state, update_diagram_state};
use digitalrust_client_http::DiagramCallError;
use crate::transport::{COMPONENT, InProcess, related, show};
use digitalrust_client_core::Clock;
use digitalrust_client_core::controller::{Action, Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{Answer, Call, Invalid, Outcome, Refused, Transport, Unreachable};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget, views};
use digitalrust_client_runtime::{Client, Dispatched, Keys, Location, RequestId, Status};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::Restriction;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{FieldType, Operation};
use std::collections::{BTreeMap, BTreeSet};
use digitalrust_runtime::watch::Signal;
use std::ops::Deref;
use std::sync::{Arc, mpsc};

pub use crate::filmology::KINDS;

/// How often the view is read again, in app seconds, while the server does not tell what changes:
/// it is older than ADR-035, or the stream is broken.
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

/// What the server says this person may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum May {
    /// These operations and no other (ADR-035).
    Only(BTreeSet<String>),
    /// Every operation, by a server that says only that no permission is configured.
    Everything,
    /// It did not say. An operation is offered once a call shows that the server allowed it.
    Unknown,
}

/// A delete the server can undo, from the press on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gone {
    pub id: Id,
    /// The controller of its type.
    client: &'static str,
    pub name: String,
    /// What the server deleted with it, in words: "Its poster film-one.png".
    pub with: Vec<String>,
}

/// What became of a delete or of its undo, for the window to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Deleted(Gone),
    /// Undo did not bring this back, why, and whether it can be tried again.
    StillGone(Gone, String, bool),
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
    /// What the in-process server tells, taken at the next delivery. None over HTTP.
    signals: Option<mpsc::Receiver<Signal>>,
    /// Over HTTP: the server's stream of changes is open.
    pub live: bool,
    /// Over HTTP and not [`State::live`]: when the view is read again next (see [`POLL`]).
    pub next_poll: f64,
    /// What the view shows has changed on the server since it was last asked for.
    stale: bool,
    /// The deletes that can be undone, by what they deleted.
    gone: BTreeMap<Id, Gone>,
    /// What the window has not said yet.
    pub news: Vec<News>,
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
    /// server: each watches it (reference check 4.a).
    pub fn in_process(server: Arc<InProcess>, keys: Keys) -> Self {
        let signals = server.signals();
        let mut s = Self::with(crate::filmology::description(), Local(Some(server)), None, keys);
        s.signals = Some(signals);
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
        let mut client = Client::new(AppClock, keys, start);
        permit(&mut client, &remote.as_ref().map_or_else(|| server.may(), |r| r.may.clone()));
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
            signals: None,
            live: false,
            next_poll: POLL,
            stale: false,
            gone: BTreeMap::new(),
            news: Vec::new(),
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
        self.stale = false;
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
        let signals: Vec<Signal> = self.signals.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        delivered |= !signals.is_empty();
        for signal in signals {
            match signal {
                Signal::Changed(change) if self.server.sees(&change) => {
                    let event = change.event(COMPONENT);
                    self.changed(&event.source, event.id.as_str(), &change.id, change.types.first().copied().unwrap_or_default());
                }
                Signal::Changed(_) => {}
                Signal::Permissions => self.permitted(&self.server.may()),
            }
        }
        let told: Vec<_> = self.remote.as_ref().map(Remote::told).unwrap_or_default();
        delivered |= !told.is_empty();
        for told in told {
            match told {
                Told::Changed { source, event, id, entity_type } => self.changed(&source, &event, &Id::from_text(id), &entity_type),
                Told::May(may) => self.permitted(&may),
                // It says nothing of what changed before, so the view is read once more.
                Told::Live => (self.live, self.stale) = (true, true),
                Told::Broken => (self.live, self.next_poll) = (false, now + POLL),
            }
        }
        if self.polls() && now >= self.next_poll {
            self.next_poll = now + POLL;
            if self.client.pending().values().all(|p| p.lost) && self.location().view != ViewKind::Edit {
                self.reread();
            }
        }
        // Not while a request of this view is on its way: a read may have been answered before the
        // change, so one follows it; however many changes came, one is enough. And not over a
        // refusal, whose message would go from under what the person typed.
        let at = self.location();
        if self.stale && self.refusal().is_none() && !self.client.pending().values().any(|p| p.origin == *at && !p.lost) {
            self.reread();
            delivered = true;
        }
        delivered
    }

    /// Whether the client has to look for changes itself.
    fn polls(&self) -> bool {
        self.remote.is_some() && !self.live
    }

    /// The server's new answer on what this person may do. What is on screen is asked for again:
    /// it may have been refused before, or be no longer theirs to see.
    fn permitted(&mut self, may: &May) {
        permit(&mut self.client, may);
        self.stale = true;
    }

    /// The server told that the entity `id`, of type `ty`, changed: taken once per source and
    /// identifier (Dionysus 4.1). It says only that; the client reads what it shows of the entity
    /// from its owner, the server (4.2).
    pub fn changed(&mut self, source: &str, event: &str, id: &Id, ty: &str) {
        if self.client.event(source, event) && self.shows(id, ty) {
            self.stale = true;
        }
    }

    /// Whether the view on screen shows the entity `id` of type `ty`: itself, or its label in
    /// another that is related to it.
    fn shows(&self, id: &Id, ty: &str) -> bool {
        let at = self.location();
        let relates = |shown: &Id| shown == id || self.client.entity(shown).is_some_and(|r| r.data.related.values().flatten().any(|far| far == id));
        match at.view {
            ViewKind::Diagram => false,
            ViewKind::List => {
                let kind = self.kind().ty;
                self.desc.model.lineage(ty).any(|t| t.name == kind) || self.client.list(at).is_some_and(|l| l.data.iter().any(relates))
            }
            ViewKind::Detail | ViewKind::Edit => at.entity.as_ref().is_some_and(relates),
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
        let undone = self.tell_of_delete(id, &answer);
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
        match undone {
            // The person may be anywhere by now, a picker or a form open: only the data is read again.
            Some(true) => self.stale = true,
            // The window says why; the view it was asked for from shows its data again.
            Some(false) => self.reread(),
            None if *self.location() != before || changed => self.refresh(),
            None => {}
        }
    }

    /// Keeps for [`State::news`] how a delete that can be undone, or the undo of one, ended.
    /// For an undo that was answered: whether it brought the entity back.
    fn tell_of_delete(&mut self, id: RequestId, answer: &Result<Outcome, Unreachable>) -> Option<bool> {
        let call = &self.client.pending().get(&id)?.call;
        let (method, entity) = (call.operation.method, call.entity.clone()?);
        // A lost answer: neither done nor not done (Dionysus 4.4). The view it was sent from says so.
        let answer = answer.as_ref().ok()?;
        if self.desc.kinds.iter().any(|k| k.delete == method) {
            match answer {
                Outcome::Found(_) => self.news.extend(self.gone.get(&entity).cloned().map(News::Deleted)),
                _ => drop(self.gone.remove(&entity)),
            }
            return None;
        }
        let undoes = |k: &Kind| method.strip_prefix(UNDO) == Some(k.delete);
        self.desc.kinds.iter().find(|k| undoes(k))?;
        let gone = self.gone.remove(&entity)?;
        let (why, again) = match answer {
            Outcome::Found(_) => return Some(true),
            Outcome::NotFound => ("The server no longer has it.".to_owned(), false),
            Outcome::Refused(Refused::InvalidInput(invalid)) if invalid.check == "no_such_entity" => ("The server no longer has it, or it is back already.".to_owned(), false),
            // What it needs may be brought back first: a movie's director, deleted after it.
            Outcome::Refused(Refused::InvalidInput(invalid)) => (invalid.message.clone(), true),
            Outcome::Refused(Refused::NotAllowed) => ("You are not allowed to bring it back.".to_owned(), false),
            Outcome::Refused(Refused::UnknownOperation) => ("The server cannot bring it back.".to_owned(), false),
            Outcome::Failed => ("The server failed.".to_owned(), true),
        };
        if again {
            self.gone.insert(entity, gone.clone());
        }
        self.news.push(News::StillGone(gone, why, again));
        Some(false)
    }

    /// When the next answer is due, if one is awaited.
    pub fn next_due(&self) -> Option<f64> {
        let poll = self.polls().then_some(self.next_poll);
        self.inflight.iter().map(|(_, _, at)| *at).chain(poll).reduce(f64::min)
    }

    /// The inputs of the form on screen: the Edit view's widgets, or the create operation's inputs.
    pub fn form_fields(&self) -> Vec<FormField> {
        let k = self.kind();
        let desc = self.desc;
        let hint = |name: &str| desc.hint_of(k.ty, name);
        let about = |name: &str, ty: FieldType| {
            let mut words = vec![match (ty, hint(name).and_then(|h| h.editor.as_ref())) {
                (FieldType::Integer, Some(e @ Editor::Switch)) => editor_words(e),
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
                    let what = noun(far.entity_type);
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

    /// The problems the form shows: of the inputs edited, or all of them after a Save attempt. A date still
    /// without its time is not wrong yet, so it waits for the attempt.
    pub fn shown_problems(&self) -> Vec<Problem> {
        let Some((form, edited, attempted)) = &self.checks else { return Vec::new() };
        if form != self.location() {
            return Vec::new();
        }
        self.problems().into_iter().filter(|p| *attempted || (edited.contains(&p.field) && p.check != "unfinished")).collect()
    }

    /// Whether a change sent from the view on screen has no answer yet.
    pub fn sending(&self) -> bool {
        matches!(self.client.status(self.location()), Status::Pending(p) if is_change(p.call.operation.method))
    }

    /// Where a switch of a new entity stands before anyone turns it: at the model's default, else at no.
    fn switch_start(&self, f: &FormField) -> Option<Value> {
        if f.hint.and_then(|h| h.editor.as_ref()) != Some(&Editor::Switch) {
            return None;
        }
        let default = self.desc.model.values(self.kind().ty).find(|v| v.name == f.name).and_then(|v| v.default);
        Some(match (default, f.ty) {
            (Some(default), _) => default.to_value(),
            (None, FieldType::Integer) => Value::Int(0),
            (None, _) => Value::text("false"),
        })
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
        // A new entity's switch stands at yes or no from the start, so it is sent as it stands.
        if at.entity.is_none() {
            for f in &fields {
                if let Some(v) = self.switch_start(f) {
                    draft.entry(f.name.clone()).or_insert(v);
                }
            }
        }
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

    /// Whether the server lets this person undo a delete of the type whose delete is `method`.
    fn undoes(&self, method: &str) -> Option<&'static Kind> {
        self.desc.kinds.iter().find(|k| k.delete == method).filter(|k| self.client.permission(k.client, "undelete").offered())
    }

    /// Whether [`State::delete`] of the entity on screen is done at once, because it can be undone.
    pub fn delete_can_be_undone(&self) -> bool {
        self.undoes(self.kind().delete).is_some()
    }

    /// Whether [`State::remove`] in `role` is done at once, because it can be undone.
    pub fn remove_can_be_undone(&self, role: &str) -> bool {
        self.remove_action(role).is_some_and(|a| self.undoes(a.operation.method).is_some())
    }

    fn remove_action(&self, role: &str) -> Option<&'static RoleAction> {
        self.desc.role_action(self.location().controller, role, Offer::Remove)
    }

    /// Remove on the composed child `child` of the parent's end `role`: at once when it can be
    /// undone, else once the person confirms.
    pub fn remove(&mut self, role: &'static str, child: Id) {
        if self.remove_can_be_undone(role) { self.send_remove(role, child) } else { self.removing = Some((role, child)) }
    }

    /// The confirmed Remove.
    pub fn confirm_remove(&mut self) {
        if let Some((role, child)) = self.removing.take() {
            self.send_remove(role, child);
        }
    }

    /// One request, the far type's delete of the child (Dionysus 2.6).
    fn send_remove(&mut self, role: &'static str, child: Id) {
        let Some(a) = self.remove_action(role) else { return };
        if let Some(kind) = self.undoes(a.operation.method) {
            // What it is called, as the parent's panel lists it.
            let name = self.related_label(role, &child).unwrap_or_else(|| noun(kind.ty));
            self.gone.insert(child.clone(), Gone { id: child.clone(), client: kind.client, name, with: Vec::new() });
        }
        self.gesture(self.location().controller, Gesture::Choose { action: a.action, entity: Some(child) });
    }

    /// What the entity `far` is called in the role `role` of the entity on screen.
    pub fn related_label(&self, role: &str, far: &Id) -> Option<String> {
        let record = &self.client.entity(self.location().entity.as_ref()?)?.data;
        let label = related(record, role)?.into_iter().find(|(id, _)| id == far)?.1;
        let ty = self.desc.model.side(self.kind().ty, role).ok()?.far.entity_type;
        Some(self.desc.short_label(ty, &label))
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

    /// [`State::cascade`] in words, a line for each role that has children or may have, and whether
    /// it speaks of several: "Its poster film-one.png", "Its 2 notes (first, second)". "Its poster"
    /// alone when the server's answer does not say.
    pub fn owned(&self) -> Vec<(String, bool)> {
        let ty = self.kind().ty;
        let record = self.location().entity.as_ref().and_then(|id| self.client.entity(id)).map(|r| &r.data);
        let words = |role: &'static str| {
            let far = self.desc.model.side(ty, role).map_or(role, |side| side.far.entity_type);
            let Some(children) = record.and_then(|r| related(r, role)) else { return Some((format!("Its {role}"), false)) };
            let children: Vec<String> = children.into_iter().map(|(_, l)| self.desc.short_label(far, &l)).collect();
            match children.len() {
                0 => None,
                1 => Some((format!("Its {} {}", noun(far), children[0]), false)),
                n => Some((format!("Its {n} {} ({})", self.desc.caption(ty, role).to_lowercase(), children.join(", ")), true)),
            }
        };
        self.cascade().into_iter().filter_map(words).collect()
    }

    /// Deletes the entity on screen: at once when it can be undone (ADR-034), else once the person
    /// confirms (Dionysus 2.8).
    pub fn delete(&mut self) {
        let id = self.location().entity.clone();
        if self.delete_can_be_undone() { self.send_delete(id) } else { self.confirm = id }
    }

    /// The confirmed delete.
    pub fn confirm_delete(&mut self) {
        let id = self.confirm.take();
        self.send_delete(id);
    }

    fn send_delete(&mut self, id: Option<Id>) {
        let Some(id) = id else { return };
        let kind = self.kind();
        if self.delete_can_be_undone() {
            let name = self.client.entity(&id).and_then(|r| self.desc.label(&r.data)).map_or_else(|| noun(kind.ty), |l| self.desc.short_label(kind.ty, &l));
            let with = self.owned().into_iter().map(|(words, _)| words).collect();
            self.gone.insert(id.clone(), Gone { id: id.clone(), client: kind.client, name, with });
        }
        self.gesture(self.location().controller, Gesture::Choose { action: "delete", entity: Some(id) });
    }

    /// Undo: one request that brings back what the delete of `id` took away.
    pub fn undo(&mut self, id: &str) {
        if let Some(gone) = self.gone.get(&Id::from_text(id)) {
            self.gesture(gone.client, Gesture::Choose { action: "undelete", entity: Some(gone.id.clone()) });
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
                    let v = draft.and_then(|d| d.get(&f.name)).or_else(|| record.and_then(|r| r.get(&f.name))).cloned();
                    let v = v.or_else(|| at.entity.is_none().then(|| self.switch_start(&f)).flatten());
                    (f.name, v.as_ref().map(show).unwrap_or_default())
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

/// Takes the server's answer on what the person may do.
fn permit(client: &mut Client<AppClock>, may: &May) {
    match may {
        May::Only(operations) => client.set_permissions(|method| operations.contains(method)),
        // A server that says no more has no operation that undoes a delete.
        May::Everything => client.set_permissions(|method| !method.starts_with("undelete_")),
        May::Unknown => {}
    }
}

/// What a hinted text input takes, as its widget says it.
pub(crate) fn editor_words(editor: &Editor) -> String {
    match editor {
        Editor::Multiline => "multi-line text".into(),
        Editor::RichText => "text with formatting".into(),
        Editor::Date => "date, YYYY-MM-DD".into(),
        Editor::File => "path of a file on this computer".into(),
        Editor::Link => "link".into(),
        Editor::Secret => "secret text".into(),
        Editor::Choice(values) => format!("one of {}", values.join(", ")),
        Editor::Switch => "yes or no".into(),
        Editor::Decimal(0) => "number".into(),
        Editor::Decimal(n) => format!("number, up to {n} decimals"),
        Editor::DateTime => "date and time, no time zone".into(),
        Editor::Text | Editor::Reference => "text".into(),
    }
}
