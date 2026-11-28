//! The Filmology client: its controllers, action keys and the request queue between the
//! runtime and the transport. Renderer-free: nothing here names Rune.

use crate::transport::{FINDS, InProcess, show};
use digitalrust_client_core::SystemClock;
use digitalrust_client_core::controller::{Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{Call, OperationRef, Transport};
use digitalrust_client_core::view::{Source, ViewDescriptor, ViewKind, views};
use digitalrust_client_runtime::{Client, ClientTarget, Dispatched, Keys, Location, RequestId, Target};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::id::Id;
use std::collections::BTreeMap;

/// One entity type with views: its client controller, server controller, read and find, and the
/// action that opens one of its entities from any view.
pub struct Kind {
    pub ty: &'static str,
    pub client: &'static str,
    pub server: &'static str,
    pub read: &'static str,
    pub find: &'static str,
    pub open: &'static str,
    pub plural: &'static str,
}

/// Poster has no public operation, so no views (reference section 4).
pub const KINDS: [Kind; 4] = [
    Kind { ty: "Movie", client: "MovieClient", server: "MovieController", read: "read_movie", find: FINDS[0].0, open: "open_movie", plural: "Movies" },
    Kind { ty: "Date", client: "DateClient", server: "CatalogueController", read: "read_date", find: FINDS[1].0, open: "open_date", plural: "Dates" },
    Kind { ty: "Director", client: "DirectorClient", server: "CatalogueController", read: "read_director", find: FINDS[2].0, open: "open_director", plural: "Directors" },
    Kind { ty: "Actor", client: "ActorClient", server: "CatalogueController", read: "read_actor", find: FINDS[3].0, open: "open_actor", plural: "Actors" },
];

pub fn kind_of_type(ty: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.ty == ty)
}

pub fn kind_of_client(client: &str) -> &'static Kind {
    KINDS.iter().find(|k| k.client == client).expect("every location belongs to a known client controller")
}

/// The actions an object page offers, beyond opening related entities: (controller, action, label).
pub const PAGE_ACTIONS: [(&str, &str, &str); 1] = [("MovieClient", "show_director", "Director")];

const READ_MOVIE_DIRECTOR: OperationRef = OperationRef { controller: "MovieController", method: "read_movie_director" };

fn keys() -> Keys {
    let mut keys = Keys::new();
    for k in &KINDS {
        let server = |method| Target::Server { operation: OperationRef { controller: k.server, method }, then: None };
        keys.insert((k.client, "load"), server(k.find));
        keys.insert((k.client, "read"), server(k.read));
        keys.insert((k.client, "list"), Target::Client(ClientTarget { controller: k.client, view: ViewKind::List }));
        // Any view may open an entity of this type: the far end of one of its roles.
        for from in &KINDS {
            keys.insert((from.client, k.open), Target::Client(ClientTarget { controller: k.client, view: ViewKind::Detail }));
        }
    }
    // Reference section 5: through the server, then to the director's detail on its answer.
    keys.insert(
        ("MovieClient", "show_director"),
        Target::Server { operation: READ_MOVIE_DIRECTOR, then: Some(ClientTarget { controller: "DirectorClient", view: ViewKind::Detail }) },
    );
    keys
}

pub struct State {
    pub client: Client<SystemClock>,
    pub server: InProcess,
    pub controllers: Vec<EntityController>,
    pub views: Vec<ViewDescriptor>,
    /// Sent calls and when the (simulated) answer is due, in app seconds.
    pub inflight: Vec<(RequestId, Call, f64)>,
    /// How long the server takes to answer, in seconds (reference check 1.b).
    pub delay: f64,
    pub now: f64,
}

impl State {
    pub fn new(server: InProcess) -> Self {
        let start = Location { controller: "MovieClient", view: ViewKind::List, entity: None };
        let mut client = Client::new(SystemClock, keys(), start);
        // shortcut: Aphrodites step 1 allows every operation and has no permission answer yet
        // (reference S3); every operation the server lists counts as allowed. Use S3 at Work.
        for k in &KINDS {
            for method in [k.read, k.find] {
                client.set_permission(OperationRef { controller: k.server, method }, true);
            }
        }
        client.set_permission(READ_MOVIE_DIRECTOR, true);
        let mut all = Vec::new();
        let mut controllers = Vec::new();
        for k in &KINDS {
            all.extend(views(&MODEL, k.ty, k.client, true).expect("Filmology views generate"));
            controllers.push(EntityController { name: k.client, entity_type: k.ty, model: &MODEL });
        }
        let mut s = State { client, server, controllers, views: all, inflight: Vec::new(), delay: 0.0, now: 0.0 };
        s.refresh();
        s
    }

    pub fn location(&self) -> &Location {
        self.client.current()
    }

    /// The descriptor of the view the person is on.
    pub fn view(&self) -> &ViewDescriptor {
        let at = self.location();
        let entity_type = kind_of_client(at.controller).ty;
        self.views.iter().find(|v| v.entity_type == entity_type && v.kind == at.view).expect("a view for every location")
    }

    /// A gesture in a view goes to that view's one governing controller (Dionysus 3.1, DUK-04).
    pub fn gesture(&mut self, controller: &'static str, gesture: Gesture) {
        let c = self.controllers.iter().find(|c| c.name() == controller).expect("a view's controller exists");
        // shortcut: only Submit is refused early, and Show submits nothing; Work shows the refusal.
        let Ok(action) = c.raise(gesture) else { return };
        match self.client.dispatch(action) {
            Dispatched::Stay => {}
            Dispatched::Navigated => self.refresh(),
            Dispatched::Call(id, call) => self.inflight.push((id, call, self.now + self.delay)),
        }
    }

    pub fn back(&mut self) {
        self.client.back();
    }

    /// Asks the server for what the new view shows: the list, or the entity.
    fn refresh(&mut self) {
        let at = self.location().clone();
        let action = if at.view == ViewKind::List { "load" } else { "read" };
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
        let delivered = !due.is_empty();
        for (id, call, _) in due {
            let answer = crate::transport::block_on(self.server.call(call));
            self.client.complete(id, answer);
        }
        delivered
    }

    /// When the next answer is due, if one is awaited.
    pub fn next_due(&self) -> Option<f64> {
        self.inflight.iter().map(|(_, _, at)| *at).reduce(f64::min)
    }

    /// The shown text of each value widget of the entity on screen, by widget name.
    pub fn shown_values(&self) -> BTreeMap<&'static str, String> {
        let Some(record) = self.location().entity.as_ref().and_then(|id| self.client.entity(id)) else {
            return BTreeMap::new();
        };
        self.view()
            .widgets
            .iter()
            .filter(|w| !matches!(w.source, Source::Role(_)))
            .map(|w| (w.name, record.data.values.get(w.name).map(show).unwrap_or_default()))
            .collect()
    }

    pub fn open(&mut self, controller: &'static str, kind: &Kind, entity: Id) {
        self.gesture(controller, Gesture::Choose { action: kind.open, entity: Some(entity) });
    }
}
