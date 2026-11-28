//! Persistence component: storage operations in one unit of work per request (Aphrodites 1.8–1.11).

/// A missing row is a successful optional lookup. These cases identify failed requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageFailure {
    Busy,
    Failed,
}
