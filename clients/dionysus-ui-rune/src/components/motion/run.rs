//! What things that run on by themselves share: whether anybody can see them, and how fast a drag
//! that lets go of them went.

use rune::{El, Tx};
use std::rc::Rc;

type Look = Rc<dyn Fn(&mut Tx)>;

/// Whether something is on the page and in view, so that its clock stops while it is not. Rune says
/// when an element leaves the view, but not when it is taken away. That is asked every two seconds, as
/// each answer costs a view.
#[derive(Default)]
pub(in super::super) struct Sight {
    seen: bool,
    look: Option<Look>,
    looked: f64,
}

impl std::fmt::Debug for Sight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sight").field("seen", &self.seen).finish_non_exhaustive()
    }
}

/// A copy of a state is not on the page yet.
impl Clone for Sight {
    fn clone(&self) -> Self {
        Sight::default()
    }
}

impl Sight {
    /// Whether it can be seen; for a `poll`.
    pub fn on(&mut self, now: f64, tx: &mut Tx) -> bool {
        if let (true, Some(look)) = (self.seen && now - self.looked >= 2.0, &self.look) {
            self.looked = now;
            look(tx);
        }
        self.seen
    }

    /// Watches `e`, whose key is `key`; `at` leads the host to its [`Sight`].
    pub fn watch<S: 'static>(e: El, key: &str, at: impl Fn(&mut S) -> &mut Sight + 'static) -> El {
        let (at, key) = (Rc::new(at), key.to_owned());
        e.on_visible(move |s: &mut S, on, tx: &mut Tx| {
            let (gone, key) = (at.clone(), key.clone());
            let look = move |tx: &mut Tx| {
                let gone = gone.clone();
                tx.read_layout(key.clone(), move |s: &mut S, place, _| {
                    if place.is_none_or(|[_, _, w, h]| w * h <= 0.0) {
                        gone(s).seen = false;
                    }
                });
            };
            let sight = at(s);
            sight.seen = on;
            sight.look = Some(Rc::new(look));
            tx.live_only();
            tx.request_poll();
        })
    }
}

/// How fast a drag goes. Moves that arrive in one frame share its clock, so they count as one.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Pace {
    at: f32,
    time: f64,
    /// Place, time and speed before the frame of the last move.
    before: (f32, f64, f32),
    speed: f32,
}

impl Pace {
    pub fn new(at: f32, now: f64) -> Pace {
        Pace { at, time: now, before: (at, now, 0.0), speed: 0.0 }
    }

    /// Where it was at the last move.
    pub fn at(&self) -> f32 {
        self.at
    }

    /// It is dragged to `at`; its speed a second, of which `keep` is what it was before.
    pub fn go(&mut self, at: f32, now: f64, keep: f32) -> f32 {
        if now > self.time {
            self.before = (self.at, self.time, self.speed);
        }
        (self.at, self.time) = (at, now);
        let (from, since, was) = self.before;
        if now > since {
            self.speed = was * keep + (at - from) / (now - since) as f32 * (1.0 - keep);
        }
        self.speed
    }

    /// The pointer lay still before it let go, which is no flick.
    pub fn rested(&self, now: f64) -> bool {
        now - self.time > 0.08
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_does_not_hang_on_how_many_moves_a_frame_brings() {
        let speed = |moves: usize| {
            let mut p = Pace::new(0.0, 0.0);
            let mut v = 0.0;
            for i in 1..=10 * moves {
                v = p.go(i as f32 * 10.0 / moves as f32, (i.div_ceil(moves)) as f64 / 60.0, 0.0);
            }
            assert!(!p.rested(10.0 / 60.0) && p.rested(1.0));
            v
        };
        assert!([1, 2, 8].map(speed).iter().all(|v| (v - 600.0).abs() < 0.1), "{:?}", [1, 2, 8].map(speed));
        assert_eq!(Pace::new(5.0, 1.0).go(9.0, 1.0, 0.5), 0.0, "a move in the frame of the press");
    }
}
