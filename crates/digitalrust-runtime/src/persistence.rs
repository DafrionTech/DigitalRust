//! Persistence component: storage operations in one unit of work per request (Aphrodites 1.8–1.11).
//!
//! A request changes a [`Graph`] through its operations (create, read, find, update, delete,
//! attach, detach, list). A [`Store`] gives the request that graph and keeps all of its changes, or none (1.9).
//! Applications reach a store only through this contract, so stores can be exchanged (1.11).
//! An [`Outbox`] store also commits a request's staged events with its changes (2.7).

use crate::events::Event;
use digitalrust_core::entity::Model;
use digitalrust_core::graph::Graph;
use digitalrust_core::validation::Refusal;
use std::future::Future;
use std::sync::Mutex;

/// A missing row is a successful optional lookup. These cases identify failed requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageFailure {
    Busy,
    Failed,
}

/// Why a unit of work kept nothing: the model refused a change, or the store failed (1.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkError {
    Refused(Refusal),
    Storage(StorageFailure),
}

impl From<Refusal> for WorkError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<StorageFailure> for WorkError {
    fn from(failure: StorageFailure) -> Self {
        Self::Storage(failure)
    }
}

pub trait Store {
    /// Runs one request's work on the stored graph. Commits its changes when it returns `Ok`,
    /// and keeps none of them when it returns `Err` or the store fails.
    fn transaction<T, W>(&self, work: W) -> impl Future<Output = Result<T, WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph) -> Result<T, WorkError> + Send;
}

/// A store that also keeps an outbox: the events of committed requests, until a network
/// acknowledges them (2.7, 2.9). Separate from [`Store`] so stores without events keep working.
pub trait Outbox: Store {
    /// Like [`Store::transaction`], and `work` can stage events. They are stored as outbox rows in
    /// the same commit and returned for publication. On `Err` or a store fault they are discarded.
    fn transaction_with_events<T, W>(
        &self,
        work: W,
    ) -> impl Future<Output = Result<(T, Vec<Event>), WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError> + Send;

    /// Committed events not yet marked sent, oldest first.
    fn pending(&self) -> impl Future<Output = Result<Vec<Event>, StorageFailure>> + Send;

    /// Records that a network acknowledged `event`.
    fn mark_sent(&self, event: &Event) -> impl Future<Output = Result<(), StorageFailure>> + Send;
}

/// One store shared, such as by the old and the new build of a replaced component (7.2).
impl<S: Store + Sync + Send> Store for std::sync::Arc<S> {
    fn transaction<T, W>(&self, work: W) -> impl Future<Output = Result<T, WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph) -> Result<T, WorkError> + Send,
    {
        (**self).transaction(work)
    }
}

impl<S: Outbox + Sync + Send> Outbox for std::sync::Arc<S> {
    fn transaction_with_events<T, W>(
        &self,
        work: W,
    ) -> impl Future<Output = Result<(T, Vec<Event>), WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError> + Send,
    {
        (**self).transaction_with_events(work)
    }

    fn pending(&self) -> impl Future<Output = Result<Vec<Event>, StorageFailure>> + Send {
        (**self).pending()
    }

    fn mark_sent(&self, event: &Event) -> impl Future<Output = Result<(), StorageFailure>> + Send {
        (**self).mark_sent(event)
    }
}

/// A store in memory, for embedded hosts and tests. [`MemoryStore::fail_with`] injects a store fault.
#[derive(Debug)]
pub struct MemoryStore {
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    graph: Graph,
    failure: Option<StorageFailure>,
    /// Each committed event, and whether it was sent.
    outbox: Vec<(Event, bool)>,
}

impl MemoryStore {
    pub fn new(model: &'static Model) -> Self {
        Self {
            state: Mutex::new(State {
                graph: Graph::new(model),
                failure: None,
                outbox: Vec::new(),
            }),
        }
    }

    /// Every following request fails with this, until it is cleared with `None`.
    pub fn fail_with(&self, failure: Option<StorageFailure>) {
        self.lock().failure = failure;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // A panic in another request leaves the committed graph intact, so the poison can be ignored.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn run<T>(
        &self,
        work: impl FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError>,
    ) -> Result<(T, Vec<Event>), WorkError> {
        let mut state = self.lock();
        if let Some(failure) = state.failure {
            return Err(failure.into());
        }
        let mut graph = state.graph.clone();
        let mut events = Vec::new();
        let out = work(&mut graph, &mut events)?;
        state.graph = graph;
        state
            .outbox
            .extend(events.iter().map(|e| (e.clone(), false)));
        Ok((out, events))
    }

    fn healthy(&self) -> Result<std::sync::MutexGuard<'_, State>, StorageFailure> {
        let state = self.lock();
        state.failure.map_or(Ok(state), Err)
    }
}

impl Store for MemoryStore {
    fn transaction<T, W>(&self, work: W) -> impl Future<Output = Result<T, WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph) -> Result<T, WorkError> + Send,
    {
        std::future::ready(self.run(|graph, _| work(graph)).map(|(out, _)| out))
    }
}

impl Outbox for MemoryStore {
    fn transaction_with_events<T, W>(
        &self,
        work: W,
    ) -> impl Future<Output = Result<(T, Vec<Event>), WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError> + Send,
    {
        std::future::ready(self.run(work))
    }

    fn pending(&self) -> impl Future<Output = Result<Vec<Event>, StorageFailure>> + Send {
        let pending = self.healthy().map(|state| {
            let unsent = state.outbox.iter().filter(|(_, sent)| !sent);
            unsent.map(|(e, _)| e.clone()).collect()
        });
        std::future::ready(pending)
    }

    fn mark_sent(&self, event: &Event) -> impl Future<Output = Result<(), StorageFailure>> + Send {
        let marked = self.healthy().map(|mut state| {
            let rows = state.outbox.iter_mut();
            for (_, sent) in rows.filter(|(e, _)| e.id == event.id && e.source == event.source) {
                *sent = true;
            }
        });
        std::future::ready(marked)
    }
}
