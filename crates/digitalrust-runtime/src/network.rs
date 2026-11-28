//! Network component: carries a call from one component to a public operation of another
//! (Aphrodites 2.4, 2.5). Events across machines (2.9, 2.10) are not routed here yet.
//!
//! [`crate::components::ComponentManager`] is the in-process implementation. It hands a call with a
//! `decorator` to the network connected under that name.
// shortcut: no HTTP implementation; digitalrust-axum has no HTTP client among its dependencies. Add one
// (hyper-util or reqwest) when a component first runs on another machine.

use digitalrust_core::operation::{Ending, Input};
use std::future::Future;
use std::pin::Pin;

/// A call to `operation` of `component`, as an action key gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub decorator: String,
    pub component: String,
    pub operation: String,
    pub input: Input,
}

/// The target component is not installed, or no network reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreachable;

pub type Answer<'a> = Pin<Box<dyn Future<Output = Result<Ending, Unreachable>> + Send + 'a>>;

pub trait Network: Send + Sync {
    /// Runs the call where the target component runs, and gives back its ending.
    fn call(&self, call: Call) -> Answer<'_>;
}
