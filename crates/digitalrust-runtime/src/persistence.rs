//! Persistence component: storage operations in one unit of work per request (Aphrodites 1.8–1.11).
//!
//! A request changes a [`Graph`] through its operations (create, read, find, update, delete,
//! attach, detach, list). A [`Store`] gives the request that graph and keeps all of its changes, or none (1.9).
//! Applications reach a store only through this contract, so stores can be exchanged (1.11).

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

/// A store in memory, for embedded hosts and tests. [`MemoryStore::fail_with`] injects a store fault.
#[derive(Debug)]
pub struct MemoryStore {
    state: Mutex<(Graph, Option<StorageFailure>)>,
}

impl MemoryStore {
    pub fn new(model: &'static Model) -> Self {
        Self {
            state: Mutex::new((Graph::new(model), None)),
        }
    }

    /// Every following request fails with this, until it is cleared with `None`.
    pub fn fail_with(&self, failure: Option<StorageFailure>) {
        self.lock().1 = failure;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Graph, Option<StorageFailure>)> {
        // A panic in another request leaves the committed graph intact, so the poison can be ignored.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Store for MemoryStore {
    fn transaction<T, W>(&self, work: W) -> impl Future<Output = Result<T, WorkError>> + Send
    where
        T: Send,
        W: FnOnce(&mut Graph) -> Result<T, WorkError> + Send,
    {
        let mut state = self.lock();
        let result = match state.1 {
            Some(failure) => Err(failure.into()),
            None => {
                let mut graph = state.0.clone();
                work(&mut graph).inspect(|_| state.0 = graph)
            }
        };
        std::future::ready(result)
    }
}
