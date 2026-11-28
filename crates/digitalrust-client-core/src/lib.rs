//! Dionysus client contracts (DUK §2): view descriptors derived from the server's model, typed
//! gestures and actions, the controller contract and the transport contract.
//! No renderer, async runtime, database or platform binding.

pub mod controller;
pub mod transport;
pub mod view;

use std::time::SystemTime;

/// Time source for stale marking, injectable so tests fix the time.
// Local because `digitalrust_core::clock` is still a stub; move there once it lands.
pub trait Clock {
    fn now(&self) -> SystemTime;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
