//! Busy: what a button that saves or sends knows of its own work. From the press on it takes no
//! second one, after a second it says that it is still busy, and it can be pressed again once the
//! work is done, well or not. See [`Button::works`](super::Button::works).

use rune::Tx;

/// Work that takes longer than this many seconds is shown; a shorter one would only flicker.
pub const SLOW: f64 = 1.0;

/// Whether a button's work is under way, and whether it takes long enough to say so.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Busy {
    since: Option<f64>,
    slow: bool,
}

impl Busy {
    /// The work begins. `false` when it is under way already: then do nothing.
    pub fn start(&mut self, tx: &mut Tx) -> bool {
        if self.since.is_some() {
            return false;
        }
        *self = Busy { since: Some(tx.clock()), slow: false };
        tx.wake_at(tx.clock() + SLOW);
        true
    }

    /// The work ended, well or not, and the button can be pressed again. After a failure, say why
    /// beside it or in a [`Toast`](super::Toast).
    pub fn done(&mut self) {
        *self = Busy::default();
    }

    pub fn is_busy(&self) -> bool {
        self.since.is_some()
    }

    /// Whether the work has taken [`SLOW`] seconds.
    pub fn is_slow(&self) -> bool {
        self.slow
    }

    /// `true` in the call where the work becomes slow.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(due) = self.since.map(|t| t + SLOW).filter(|_| !self.slow) else { return false };
        self.slow = now >= due;
        if !self.slow {
            tx.wake_at(due);
        }
        self.slow
    }
}
