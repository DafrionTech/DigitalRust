//! Dionysus client runtime (DUK §2, §6): action-key dispatch, navigation with Back, client state and
//! the request lifecycle. Sans-IO: [`Client::dispatch`] hands back the call to send and returns at once,
//! the application awaits its [`digitalrust_client_core::transport::Transport`] and passes the
//! answer to [`Client::complete`]. So the UI never waits on the server (Dionysus 1.5).

use digitalrust_client_core::Clock;
use digitalrust_client_core::controller::Action;
use digitalrust_client_core::transport::{
    Answer, Call, OperationRef, Outcome, Record, Refused, Unreachable,
};
use digitalrust_client_core::view::ViewKind;
use digitalrust_core::concept::Fields;
use digitalrust_core::id::Id;
use std::collections::{BTreeMap, VecDeque};
use std::time::SystemTime;

/// Where the person is: one view of one client controller, optionally on one entity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    pub controller: &'static str,
    pub view: ViewKind,
    pub entity: Option<Id>,
}

/// A view a client controller governs. The key's method names the view, as in the Filmology
/// reference (`list`, `show`, `edit`); provisional, Dionysus open decision 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientTarget {
    pub controller: &'static str,
    pub view: ViewKind,
}

/// Where an action key leads (Dionysus 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Client(ClientTarget),
    /// A public operation; `then` is the key applied to a result, if the model has one.
    Server {
        operation: OperationRef,
        then: Option<ClientTarget>,
    },
}

/// Action keys by (client controller, action). An action with no key stays where it is.
pub type Keys = BTreeMap<(&'static str, &'static str), Target>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestId(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dispatched {
    Stay,
    Navigated,
    /// Send this call and pass its answer to [`Client::complete`].
    Call(RequestId, Call),
}

/// A request sent and not yet answered. Kept when the answer is lost: never retried, never done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub origin: Location,
    pub call: Call,
    pub then: Option<ClientTarget>,
    /// No answer arrived (the server was out of reach): still waiting, not known to be done.
    pub lost: bool,
}

/// How the last answered request of a location ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Found,
    NotFound,
    Refused(Refused),
    Failed,
}

/// What a location shows about its requests (DUK RequestBoundary).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status<'a> {
    Idle,
    /// The request in flight from this location, so a view can say whether it saves or loads.
    Pending(&'a Pending),
    Ended(&'a Ending),
}

/// An authoritative answer as received. `earlier` once the server went out of reach after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot<T> {
    pub data: T,
    pub received: SystemTime,
    pub earlier: bool,
    /// The request whose answer this is. An answer to an older request never replaces it (DUK-08).
    pub request: RequestId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reachability {
    Reachable,
    Unreachable { since: SystemTime },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    Forbidden,
    /// Not yet answered by the server: treated as forbidden.
    Unknown,
}

impl Permission {
    /// Only an allowed operation is offered; forbidden and unknown are hidden or disabled (Dionysus 2.2).
    pub fn offered(self) -> bool {
        self == Self::Allowed
    }
}

/// How many events the client knows again. A repeat follows its original closely, so an older one
/// that comes again costs one more read and nothing else.
const EVENTS_KEPT: usize = 1024;

pub struct Client<C> {
    clock: C,
    keys: Keys,
    next_request: u64,
    navigation: Vec<Location>,
    entities: BTreeMap<Id, Snapshot<Record>>,
    lists: BTreeMap<Location, Snapshot<Vec<Id>>>,
    drafts: BTreeMap<Location, Fields>,
    pending: BTreeMap<RequestId, Pending>,
    /// With the request it ended, so a late answer to an older request does not replace it.
    endings: BTreeMap<Location, (RequestId, Ending)>,
    // shortcut: one answer per operation for this caller, not per entity (Dionysus open decision 3).
    permissions: BTreeMap<OperationRef, bool>,
    reachability: Reachability,
    /// The last [`EVENTS_KEPT`] events, oldest first.
    seen_events: VecDeque<(String, String)>,
}

impl<C: Clock> Client<C> {
    pub fn new(clock: C, keys: Keys, start: Location) -> Self {
        Self {
            clock,
            keys,
            next_request: 0,
            navigation: vec![start],
            entities: BTreeMap::new(),
            lists: BTreeMap::new(),
            drafts: BTreeMap::new(),
            pending: BTreeMap::new(),
            endings: BTreeMap::new(),
            permissions: BTreeMap::new(),
            reachability: Reachability::Reachable,
            seen_events: VecDeque::new(),
        }
    }

    pub fn current(&self) -> &Location {
        self.navigation.last().expect("navigation is never empty")
    }

    /// The views navigated through to the current one, first to last (a breadcrumb's path).
    pub fn navigation(&self) -> &[Location] {
        &self.navigation
    }

    /// Back to the previous view; false on the first one (Dionysus 3.5).
    pub fn back(&mut self) -> bool {
        self.can_go_back() && self.navigation.pop().is_some()
    }

    /// Whether [`Client::back`] has a previous view to go to.
    pub fn can_go_back(&self) -> bool {
        self.navigation.len() > 1
    }

    /// Routes an action by its key (Dionysus 3.3).
    pub fn dispatch(&mut self, action: Action) -> Dispatched {
        match self.keys.get(&(action.controller, action.name)).copied() {
            None => Dispatched::Stay,
            Some(Target::Client(target)) => {
                self.go(target, action.entity);
                Dispatched::Navigated
            }
            Some(Target::Server { operation, then }) => {
                let id = RequestId(self.next_request);
                self.next_request += 1;
                let call = Call {
                    operation,
                    entity: action.entity,
                    input: action.input,
                };
                let origin = self.current().clone();
                self.pending.insert(
                    id,
                    Pending {
                        origin,
                        call: call.clone(),
                        then,
                        lost: false,
                    },
                );
                Dispatched::Call(id, call)
            }
        }
    }

    /// Applies the answer to a dispatched call. A lost answer keeps the request pending and marks
    /// every snapshot as earlier (Dionysus 4.3, 4.4).
    pub fn complete(&mut self, id: RequestId, answer: Result<Outcome, Unreachable>) {
        let outcome = match answer {
            Err(Unreachable) => {
                if let Some(p) = self.pending.get_mut(&id) {
                    p.lost = true;
                }
                self.reachability = Reachability::Unreachable {
                    since: self.clock.now(),
                };
                self.entities.values_mut().for_each(|s| s.earlier = true);
                self.lists.values_mut().for_each(|s| s.earlier = true);
                return;
            }
            Ok(outcome) => outcome,
        };
        let Some(request) = self.pending.remove(&id) else {
            return;
        };
        self.reachability = Reachability::Reachable;
        let ending = match outcome {
            Outcome::Found(answer) => {
                // A sent form succeeded: the server's state replaces the draft (Dionysus 2.5).
                // A read or another change from the same view (attach, detach) leaves what was typed.
                if !request.call.input.is_empty() && request.then.is_some() {
                    self.drafts.remove(&request.origin);
                }
                let opened = self.apply(id, &request.origin, answer);
                if let (Some(target), true) = (request.then, *self.current() == request.origin) {
                    // A form that went through is done: where it leads replaces it, so Back skips it.
                    if request.origin.view == ViewKind::Edit && self.can_go_back() {
                        self.navigation.pop();
                    }
                    // An answer naming no entity (an update's) leads to the entity the call was on.
                    self.go(target, opened.or(request.call.entity));
                    self.end(self.current().clone(), id, Ending::Found);
                }
                Ending::Found
            }
            Outcome::NotFound => Ending::NotFound,
            // The draft stays as the person filled it (Dionysus 2.7).
            Outcome::Refused(refused) => Ending::Refused(refused),
            Outcome::Failed => Ending::Failed,
        };
        self.end(request.origin, id, ending);
    }

    /// Gives up waiting for a request whose answer was lost, such as a read nobody waits for any
    /// more. Never for a change: that stays waiting, not known to be done (Dionysus 4.4).
    pub fn abandon(&mut self, id: RequestId) -> Option<Pending> {
        self.pending.remove(&id)
    }

    fn end(&mut self, at: Location, request: RequestId, ending: Ending) {
        if self.endings.get(&at).is_none_or(|(r, _)| *r <= request) {
            self.endings.insert(at, (request, ending));
        }
    }

    /// Stores an answer to `request`; returns the entity it names, if one. Requests are numbered as
    /// sent, so an answer arriving after one to a later request is older data and replaces nothing.
    // shortcut: "newer" is the order this client sent its requests in, not a version from the
    // server; use the server's version once answers carry one.
    fn apply(&mut self, request: RequestId, origin: &Location, answer: Answer) -> Option<Id> {
        let received = self.clock.now();
        fn fresh<T>(data: T, received: SystemTime, request: RequestId) -> Snapshot<T> {
            Snapshot {
                data,
                received,
                earlier: false,
                request,
            }
        }
        let mut store = |record: Record| {
            let id = record.id.clone();
            if self.entities.get(&id).is_none_or(|s| s.request <= request) {
                self.entities
                    .insert(id.clone(), fresh(record, received, request));
            }
            id
        };
        match answer {
            Answer::One(record) => Some(store(record)),
            Answer::Many(records) => {
                let ids: Vec<Id> = records.into_iter().map(&mut store).collect();
                if self.lists.get(origin).is_none_or(|s| s.request <= request) {
                    self.lists
                        .insert(origin.clone(), fresh(ids, received, request));
                }
                None
            }
            Answer::Id(id) => Some(id),
            Answer::Done => None,
        }
    }

    /// Opens `target`; going where the person already is adds no step to Back.
    fn go(&mut self, target: ClientTarget, entity: Option<Id>) {
        let next = Location {
            controller: target.controller,
            view: target.view,
            entity,
        };
        if *self.current() != next {
            self.navigation.push(next);
        }
    }

    pub fn status(&self, at: &Location) -> Status<'_> {
        match self.pending.values().find(|p| p.origin == *at) {
            Some(pending) => Status::Pending(pending),
            None => self
                .endings
                .get(at)
                .map_or(Status::Idle, |(_, e)| Status::Ended(e)),
        }
    }

    pub fn entity(&self, id: &Id) -> Option<&Snapshot<Record>> {
        self.entities.get(id)
    }

    /// The list last received at `at`. None when no list arrived: a failure is never an empty list.
    pub fn list(&self, at: &Location) -> Option<&Snapshot<Vec<Id>>> {
        self.lists.get(at)
    }

    pub fn draft(&self, at: &Location) -> Option<&Fields> {
        self.drafts.get(at)
    }

    pub fn draft_mut(&mut self, at: &Location) -> &mut Fields {
        self.drafts.entry(at.clone()).or_default()
    }

    pub fn pending(&self) -> &BTreeMap<RequestId, Pending> {
        &self.pending
    }

    pub fn reachability(&self) -> Reachability {
        self.reachability
    }

    /// Records the server's answer on one operation for this person.
    pub fn set_permission(&mut self, operation: OperationRef, allowed: bool) {
        self.permissions.insert(operation, allowed);
    }

    /// Takes the server's whole answer on what this person may do: `allowed` says it of each
    /// operation by its method, and what it does not name is forbidden (ADR-035).
    pub fn set_permissions(&mut self, allowed: impl Fn(&str) -> bool) {
        let operations = self.keys.values().filter_map(|target| match target {
            Target::Server { operation, .. } => Some(*operation),
            Target::Client(_) => None,
        });
        self.permissions = operations.map(|o| (o, allowed(o.method))).collect();
    }

    /// Whether the action may be offered. Only server calls need a permission.
    pub fn permission(&self, controller: &'static str, action: &'static str) -> Permission {
        match self.keys.get(&(controller, action)) {
            Some(Target::Server { operation, .. }) => match self.permissions.get(operation) {
                Some(true) => Permission::Allowed,
                Some(false) => Permission::Forbidden,
                None => Permission::Unknown,
            },
            _ => Permission::Allowed,
        }
    }

    /// True the first time an event arrives; a repeat by source and identifier is false (Dionysus 4.1).
    /// On true the application rereads the entity from its owner (4.2).
    pub fn event(&mut self, source: &str, event_id: &str) -> bool {
        if self
            .seen_events
            .iter()
            .any(|(s, e)| s == source && e == event_id)
        {
            return false;
        }
        if self.seen_events.len() == EVENTS_KEPT {
            self.seen_events.pop_front();
        }
        self.seen_events
            .push_back((source.to_owned(), event_id.to_owned()));
        true
    }
}
