//! The Filmology client: its controllers, action keys and the request queue between the
//! runtime and the transport. Renderer-free: nothing here names the renderer.

use crate::http::{Remote, Wake};
use crate::transport::{InProcess, LISTS, MOVIE_CHANGED, related, show};
use digitalrust_client_core::Clock;
use digitalrust_client_core::controller::{Action, Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{Answer, Call, Invalid, OperationRef, Outcome, Refused, Transport, Unreachable};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget, views};
use digitalrust_client_runtime::{Client, ClientTarget, Dispatched, Keys, Location, RequestId, Target};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::Restriction;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{FieldType, Operation};
use std::collections::BTreeMap;
use digitalrust_runtime::events::Event;
use std::sync::{Arc, mpsc};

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

/// One entity type with views: its client controller, its server controller and operations, and
/// the actions that open one of its entities and list its entities for a picker, from any view.
// shortcut: written by hand from the operation descriptors' naming (`read_movie`, ...); the
// generator emits it (DUK §7).
#[derive(Debug)]
pub struct Kind {
    pub ty: &'static str,
    pub client: &'static str,
    pub server: &'static str,
    pub read: &'static str,
    pub list: &'static str,
    pub create: &'static str,
    pub update: &'static str,
    pub delete: &'static str,
    pub open: &'static str,
    pub pick: &'static str,
    /// Opens this type's create form from any view, to create one for a relationship widget.
    pub new: &'static str,
    pub plural: &'static str,
}

/// Poster has no public operation, so no views (reference section 4).
pub const KINDS: [Kind; 4] = [
    Kind { ty: "Movie", client: "MovieClient", server: "MovieController", read: "read_movie", list: LISTS[0].0, create: "create_movie", update: "update_movie", delete: "delete_movie", open: "open_movie", pick: "pick_movie", new: "new_movie", plural: "Movies" },
    Kind { ty: "Date", client: "DateClient", server: "CatalogueController", read: "read_date", list: LISTS[1].0, create: "create_date", update: "update_date", delete: "delete_date", open: "open_date", pick: "pick_date", new: "new_date", plural: "Dates" },
    Kind { ty: "Director", client: "DirectorClient", server: "CatalogueController", read: "read_director", list: LISTS[2].0, create: "create_director", update: "update_director", delete: "delete_director", open: "open_director", pick: "pick_director", new: "new_director", plural: "Directors" },
    Kind { ty: "Actor", client: "ActorClient", server: "CatalogueController", read: "read_actor", list: LISTS[3].0, create: "create_actor", update: "update_actor", delete: "delete_actor", open: "open_actor", pick: "pick_actor", new: "new_actor", plural: "Actors" },
];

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

pub fn kind_of_type(ty: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.ty == ty)
}

pub fn kind_of_client(client: &str) -> &'static Kind {
    KINDS.iter().find(|k| k.client == client).expect("every location belongs to a known client controller")
}

/// The actions an object page offers, beyond opening related entities: (controller, action, label).
pub const PAGE_ACTIONS: [(&str, &str, &str); 1] = [("MovieClient", "show_director", "Director")];

const READ_MOVIE_DIRECTOR: OperationRef = OperationRef { controller: "MovieController", method: "read_movie_director" };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Select,
    Clear,
    Attach,
    Detach,
}

/// A relationship widget's offer and the one public operation that performs it (Dionysus 2.6).
/// The call's entity is the near one; `far` names the input the chosen far entity goes in. With
/// `near`, from the parent's end, the call is on the chosen far entity and this one goes in `near`.
pub struct RoleAction {
    pub client: &'static str,
    pub role: &'static str,
    pub offer: Offer,
    pub action: &'static str,
    pub operation: OperationRef,
    pub far: Option<&'static str>,
    pub near: Option<&'static str>,
}

const fn movie_op(method: &'static str) -> OperationRef {
    OperationRef { controller: "MovieController", method }
}

// shortcut: by hand from Filmology's operations; the generator pairs offers with operations from
// the descriptors (DUK §7). From a date's or director's end, selecting a movie updates that movie;
// from an actor's end, attaching or detaching a movie is `add_cast` or `remove_cast` on that movie.
pub const ROLE_ACTIONS: [RoleAction; 11] = [
    RoleAction { client: "MovieClient", role: "releaseDate", offer: Offer::Select, action: "select_releaseDate", operation: movie_op("update_movie"), far: Some("releaseDate"), near: None },
    RoleAction { client: "MovieClient", role: "director", offer: Offer::Select, action: "select_director", operation: movie_op("update_movie"), far: Some("director"), near: None },
    RoleAction { client: "MovieClient", role: "premiereDate", offer: Offer::Select, action: "select_premiereDate", operation: movie_op("set_premiere_date"), far: Some("date"), near: None },
    RoleAction { client: "MovieClient", role: "premiereDate", offer: Offer::Clear, action: "clear_premiereDate", operation: movie_op("clear_premiere_date"), far: None, near: None },
    RoleAction { client: "MovieClient", role: "cast", offer: Offer::Attach, action: "attach_cast", operation: movie_op("add_cast"), far: Some("actor"), near: None },
    RoleAction { client: "MovieClient", role: "cast", offer: Offer::Detach, action: "detach_cast", operation: movie_op("remove_cast"), far: Some("actor"), near: None },
    RoleAction { client: "DateClient", role: "released", offer: Offer::Select, action: "select_released", operation: movie_op("update_movie"), far: None, near: Some("releaseDate") },
    RoleAction { client: "DateClient", role: "premiered", offer: Offer::Select, action: "select_premiered", operation: movie_op("update_movie"), far: None, near: Some("premiereDate") },
    RoleAction { client: "DirectorClient", role: "movies", offer: Offer::Select, action: "select_movies", operation: movie_op("update_movie"), far: None, near: Some("director") },
    RoleAction { client: "ActorClient", role: "appearsIn", offer: Offer::Attach, action: "attach_appearsIn", operation: movie_op("add_cast"), far: None, near: Some("actor") },
    RoleAction { client: "ActorClient", role: "appearsIn", offer: Offer::Detach, action: "detach_appearsIn", operation: movie_op("remove_cast"), far: None, near: Some("actor") },
];

pub fn role_action(client: &str, role: &str, offer: Offer) -> Option<&'static RoleAction> {
    ROLE_ACTIONS.iter().find(|a| a.client == client && a.role == role && a.offer == offer)
}

pub fn keys() -> Keys {
    let mut keys = Keys::new();
    let client = |controller, view| Target::Client(ClientTarget { controller, view });
    for k in &KINDS {
        let server = |method, then| Target::Server { operation: OperationRef { controller: k.server, method }, then };
        let detail = Some(ClientTarget { controller: k.client, view: ViewKind::Detail });
        keys.insert((k.client, "load"), server(k.list, None));
        keys.insert((k.client, "read"), server(k.read, None));
        keys.insert((k.client, "list"), client(k.client, ViewKind::List));
        // Method `edit` names the form (reference section 3); with no entity it creates one.
        keys.insert((k.client, "edit"), client(k.client, ViewKind::Edit));
        keys.insert((k.client, "add"), client(k.client, ViewKind::Edit));
        keys.insert((k.client, "save"), server(k.update, detail));
        keys.insert((k.client, "create"), server(k.create, detail));
        keys.insert((k.client, "delete"), server(k.delete, Some(ClientTarget { controller: k.client, view: ViewKind::List })));
        // Any view may open an entity of this type, or list them to pick one.
        for from in &KINDS {
            keys.insert((from.client, k.open), client(k.client, ViewKind::Detail));
            keys.insert((from.client, k.pick), server(k.list, None));
            keys.insert((from.client, k.new), client(k.client, ViewKind::Edit));
        }
    }
    // The diagram, from any view's shell; from it, each entity type's List Report by the type's
    // `list_*` name (model-driven: one per entity type with views).
    keys.insert((DIAGRAM, "show"), client(DIAGRAM, ViewKind::Diagram));
    for k in &KINDS {
        keys.insert((DIAGRAM, k.list), client(k.client, ViewKind::List));
    }
    for a in &ROLE_ACTIONS {
        keys.insert((a.client, a.action), Target::Server { operation: a.operation, then: None });
    }
    // Reference section 5: through the server, then to the director's detail on its answer.
    keys.insert(
        ("MovieClient", "show_director"),
        Target::Server { operation: READ_MOVIE_DIRECTOR, then: Some(ClientTarget { controller: "DirectorClient", view: ViewKind::Detail }) },
    );
    keys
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

/// One input of a form.
#[derive(Clone, Debug)]
pub struct FormField {
    pub name: String,
    pub ty: FieldType,
    pub editable: bool,
    /// What the widget says about the value: its kind and declared restrictions.
    pub about: String,
    /// For an identifier: the type it picks.
    pub far: Option<&'static Kind>,
}

pub struct State {
    pub client: Client<AppClock>,
    pub server: Arc<InProcess>,
    /// Set in HTTP mode: calls go over HTTP on a worker thread.
    pub remote: Option<Remote>,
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
    /// Events from the in-process server's bus, taken at the next delivery. None over HTTP.
    events: Option<mpsc::Receiver<Event>>,
    /// Over HTTP: when the view is read again next (see [`POLL`]).
    pub next_poll: f64,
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
        let mut s = Self::with(server, None, keys);
        s.events = Some(rx);
        s
    }

    /// `server` served over HTTP on a local port, called as `caller` (Work step 2).
    pub fn over_http(server: InProcess, caller: &str) -> Self {
        let server = Arc::new(server);
        let remote = Remote::start(server.clone(), caller);
        Self::with(server, Some(remote), keys())
    }

    fn with(server: Arc<InProcess>, remote: Option<Remote>, keys: Keys) -> Self {
        let start = Location { controller: "MovieClient", view: ViewKind::List, entity: None };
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
        for k in &KINDS {
            all.extend(views(&MODEL, k.ty, k.client, true).expect("Filmology views generate"));
            controllers.push(EntityController { name: k.client, entity_type: k.ty, model: &MODEL });
        }
        let operations = server.operations();
        let mut s = State {
            client,
            server,
            remote,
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
            events: None,
            next_poll: POLL,
        };
        s.refresh();
        s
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
        kind_of_client(self.location().controller)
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
            if self.client.pending().values().all(|p| p.lost) {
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
            self.gesture(to.controller, Gesture::Choose { action: kind_of_client(form.controller).pick, entity: None });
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
        let about = |name: &str, ty: FieldType| {
            let mut words = vec![match ty {
                FieldType::Integer => "whole number".to_owned(),
                FieldType::Text => "text".to_owned(),
                FieldType::Id => "one existing entity".to_owned(),
            }];
            for r in MODEL.values(k.ty).filter(|d| d.name == name).flat_map(|d| d.restrictions) {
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
                .filter(|w| !matches!(w.source, Source::Role(_)) || self.aggregation_input(w, &update.input))
                .map(|w| {
                    if let Source::Role(side) = w.source {
                        return FormField { name: w.name.to_owned(), ty: FieldType::Id, editable: true, about: about(w.name, FieldType::Id), far: kind_of_type(side.far.entity_type) };
                    }
                    let ty = if w.component == Component::IntegerField { FieldType::Integer } else { FieldType::Text };
                    let about = if w.editable { about(w.name, ty) } else if w.component == Component::ValueReference { "value reference, read-only".into() } else { "read-only".into() };
                    FormField { name: w.name.to_owned(), ty, editable: w.editable, about, far: None }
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
                    FormField { name: f.name.clone(), ty: f.ty, editable: true, about, far: None }
                }))
                .collect();
        }
        let read_only = |name: &str| MODEL.values(k.ty).any(|d| d.name == name && d.read_only);
        self.operation(k.create)
            .input
            .iter()
            .filter(|f| !read_only(&f.name))
            .map(|f| FormField {
                name: f.name.clone(),
                ty: f.ty,
                editable: true,
                about: about(&f.name, f.ty),
                far: (f.ty == FieldType::Id).then(|| MODEL.side(k.ty, &f.name).ok().and_then(|s| kind_of_type(s.far.entity_type))).flatten(),
            })
            .collect()
    }

    /// An aggregation widget the update operation takes an identifier for: the form selects it.
    fn aggregation_input(&self, w: &Widget, input: &[digitalrust_core::operation::Field]) -> bool {
        w.component == Component::Aggregation && input.iter().any(|f| f.name == w.name && f.ty == FieldType::Id)
    }

    /// Whether the edit form of the entity on screen selects for the aggregation widget `role`.
    pub fn form_selects(&self, role: &str) -> bool {
        let input = &self.operation(self.kind().update).input;
        self.view_of(ViewKind::Edit).widget(role).is_some_and(|w| self.aggregation_input(w, input))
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
    /// entity already set in its draft. Its create is the usual one request.
    pub fn new_child(&mut self, role: &str, far: &'static Kind) {
        let at = self.location().clone();
        let (Some(near), Ok(side)) = (at.entity.clone(), MODEL.side(self.kind().ty, role)) else { return };
        self.gesture(at.controller, Gesture::Choose { action: far.new, entity: None });
        let form = self.location().clone();
        if form != at {
            *self.client.draft_mut(&form) = Fields::from([(side.near.role.to_owned(), Value::text(near.as_str()))]);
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
    }

    /// Sends the form: one request to one public operation (Dionysus 2.3).
    pub fn submit(&mut self) {
        let at = self.location().clone();
        let fields = self.form_fields();
        let mut draft: Fields = self.client.draft(&at).cloned().unwrap_or_default();
        // An emptied whole number is left out, not sent as text.
        draft.retain(|name, v| !(*v == Value::text("") && fields.iter().any(|f| &f.name == name && f.ty == FieldType::Integer)));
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
        let Some(a) = role_action(at.controller, role, offer) else { return };
        let (entity, draft) = match a.near {
            // From the parent's end: one request on the chosen far entity, naming this one.
            Some(input) => (far, at.entity.map(|id| (input.to_owned(), Value::text(id.as_str()))).into_iter().collect()),
            None => (at.entity, a.far.zip(far).map(|(input, id)| (input.to_owned(), Value::text(id.as_str()))).into_iter().collect()),
        };
        self.gesture(at.controller, Gesture::Submit { action: a.action, entity, draft });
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

    /// The refusal the form on screen shows: the controller's, else the server's; true when early.
    pub fn refusal(&self) -> Option<(&Invalid, bool)> {
        let at = self.location();
        if let Some((loc, invalid)) = &self.early
            && loc == at
        {
            return Some((invalid, true));
        }
        match self.client.status(at) {
            digitalrust_client_runtime::Status::Ended(digitalrust_client_runtime::Ending::Refused(Refused::InvalidInput(invalid))) => Some((invalid, false)),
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
        self.view()
            .widgets
            .iter()
            .filter(|w| !matches!(w.source, Source::Role(_)))
            .map(|w| (w.name.to_owned(), record.get(w.name).map(show).unwrap_or_default()))
            .collect()
    }

    pub fn open(&mut self, controller: &'static str, kind: &Kind, entity: Id) {
        self.gesture(controller, Gesture::Choose { action: kind.open, entity: Some(entity) });
    }
}
