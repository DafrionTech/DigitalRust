//! Endless lanes: a row or a column of things that runs on for ever, for the logo marquee and the
//! testimonial wall. The things are repeated as often as the lane needs and wrap by exactly the
//! length of one set. Each lane has a speed of its own that eases to its target, so it slows down
//! under the pointer and picks up again; a drag moves it and a flick coasts out. It moves by a live
//! offset: a frame draws the lane in its new place and builds no view.

use super::super::Lens;
use super::super::motion::run::{Pace, Sight};
use rune::{Cursor, Drag, El, Live, Phase, Tx, col, row};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

struct Lane {
    /// Where the lane stands, as the drawing reads it.
    place: Live<[f32; 2]>,
    /// Length of one set with the gap after it, and of what shows of the lane.
    set: f32,
    view: f32,
    /// How far into the set the lane is, as a share until the set is measured.
    x: f32,
    v: f32,
    /// Points still to go to bring something into view.
    seek: f32,
    /// While it is dragged: how far the pointer had come at its last move, and how fast it goes.
    grab: Option<(f32, Pace)>,
    hover: bool,
    focus: bool,
    /// Something in the real set has the focus, so the set stays where it can be seen.
    pinned: bool,
}

/// The lanes of one strip or wall. Lanes run along x, or along y when `upright`.
pub(super) struct Lanes {
    lanes: Vec<Lane>,
    upright: bool,
    last: Option<f64>,
    sight: Sight,
    /// How many of them were last drawn; a column that is no longer keeps no clock.
    drawn: Cell<usize>,
}

impl Lanes {
    /// Lanes that start the given shares of a set in.
    pub fn new(upright: bool, starts: &[f32]) -> Lanes {
        let lane = |x: &f32| Lane { place: Live::new([0.0, 0.0]), set: 0.0, view: 0.0, x: *x, v: 0.0, seek: 0.0, grab: None, hover: false, focus: false, pinned: false };
        Lanes { lanes: starts.iter().map(lane).collect(), upright, last: None, sight: Sight::default(), drawn: Cell::new(0) }
    }

    /// How much of the lane shows, once laid out.
    pub fn view(&self) -> f32 {
        self.lanes[0].view
    }

    pub fn count(&self) -> usize {
        self.lanes.len()
    }

    /// The length of lane `i`'s set.
    #[cfg(test)]
    pub fn length(&self, i: usize) -> f32 {
        self.lanes[i].set
    }

    /// Whether anything moves, so that the next frame is asked for.
    #[cfg(test)]
    pub fn runs(&self) -> bool {
        self.last.is_some()
    }

    /// Points a second lane `i` moves at.
    #[cfg(test)]
    pub fn speed(&self, i: usize) -> f32 {
        self.lanes[i].v
    }

    pub fn dragging(&self) -> bool {
        self.lanes.iter().any(|l| l.grab.is_some())
    }

    /// Nothing moves any more, as a still look draws it.
    pub fn rest(&mut self) {
        self.lanes.iter_mut().for_each(|l| (l.set, l.x, l.v, l.seek) = (0.0, 0.0, 0.0, 0.0));
        self.last = None;
    }

    /// What stops lane `i`: a column stops alone, the rows of a strip together.
    fn hold(&mut self, i: usize, f: impl Fn(&mut Lane)) {
        let upright = self.upright;
        self.lanes.iter_mut().enumerate().filter(|(n, _)| *n == i || !upright).for_each(|(_, l)| f(l));
    }

    /// The strip as a whole has the keyboard's focus, or lost it.
    pub fn focus(&mut self, on: bool) {
        self.lanes.iter_mut().for_each(|l| l.focus = on);
    }

    /// Moves lane `i` by `points` in its own time, as an arrow key asks.
    pub fn seek(&mut self, i: usize, points: f32) {
        self.lanes[i].seek += points;
    }

    /// Moves every lane on to `now`, each towards its `speed`, or to a stop under the pointer when
    /// it `pauses` there and always while something in it has the keyboard's focus.
    pub fn poll(&mut self, now: f64, tx: &mut Tx, pauses: bool, speed: impl Fn(usize) -> f32) {
        if !self.sight.on(now, tx) {
            self.last = None;
            return;
        }
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.05)) as f32;
        let (upright, mut runs) = (self.upright, false);
        for (i, l) in self.lanes.iter_mut().enumerate().take(self.drawn.get()).filter(|(_, l)| l.set > 0.0 && l.grab.is_none()) {
            let stops = l.focus || (pauses && l.hover);
            let target = if stops { 0.0 } else { speed(i) };
            // A flick coasts out; stopping is a little quicker than starting again.
            let slow = if (l.v - target).abs() > (speed(i).abs() * 2.0).max(120.0) { 0.55 } else if stops { 0.32 } else { 0.7 };
            l.v += (target - l.v) * (1.0 - (-dt / slow).exp());
            if target == 0.0 && l.v.abs() < 0.5 {
                l.v = 0.0;
            }
            let step = l.seek * (1.0 - (-dt / 0.12).exp());
            l.seek = if (l.seek - step).abs() < 0.5 { 0.0 } else { l.seek - step };
            l.x += l.v * dt + step;
            l.put(upright);
            runs |= l.v != 0.0 || l.seek != 0.0 || target != 0.0;
        }
        self.last = runs.then_some(now);
        if runs {
            tx.wake_after(Duration::ZERO);
        }
    }

    fn drag(&mut self, i: usize, d: &Drag, now: f64) {
        let upright = self.upright;
        let l = &mut self.lanes[i];
        let along = if upright { d.dy } else { d.dx };
        match d.phase {
            Phase::Down => {
                l.grab = Some((0.0, Pace::new(0.0, now)));
                (l.v, l.seek) = (0.0, 0.0);
            }
            Phase::Move => {
                let Some((from, pace)) = &mut l.grab else { return };
                l.x += *from - along;
                *from = along;
                l.v = pace.go(-along, now, 0.6);
                l.put(upright);
            }
            Phase::Up => {
                // A rest before letting go means no flick.
                let rested = l.grab.take().is_none_or(|(_, pace)| pace.rested(now)) || d.cancelled();
                l.v = if rested { 0.0 } else { l.v.clamp(-2400.0, 2400.0) };
            }
        }
    }

    /// Brings what starts `at` points into the set of lane `i`, `length` long, into view.
    fn show(&mut self, i: usize, at: f32, length: f32) {
        let l = &mut self.lanes[i];
        if l.set <= 0.0 {
            return;
        }
        let pad = (l.view * 0.15).min(64.0);
        // Every copy looks the same, so the nearest place that is a whole set away will do.
        let from_middle = |x: f32| (at + length / 2.0 - x - l.view / 2.0).abs();
        l.x = [l.x - l.set, l.x, l.x + l.set].into_iter().min_by(|a, b| from_middle(*a).total_cmp(&from_middle(*b))).unwrap_or(l.x);
        let (start, end) = (at - l.x, at - l.x + length);
        l.seek = if length > l.view - pad * 2.0 || start < pad {
            start - pad
        } else if end > l.view - pad {
            end - (l.view - pad)
        } else {
            0.0
        };
    }

    /// Lane `i` as an element. `set` draws one set of its things, each with the gap after it; it is
    /// told whether it is the one that is read out and focused, the others being copies.
    pub fn build<S: 'static>(&self, i: usize, key: &str, at: &Lens<S, Lanes>, set: impl Fn(usize, bool) -> El) -> El {
        let (l, upright) = (&self.lanes[i], self.upright);
        let long = move |[_, _, w, h]: [f32; 4]| if upright { h } else { w };
        // One copy before the real set and enough behind it, so no wrap and no nudge shows a gap.
        let copies = if l.set > 0.0 { ((l.view / l.set).ceil() as usize + 1).clamp(2, 64) } else { 2 };
        let (to_view, to_set, to_hover, to_focus) = (at.clone(), at.clone(), at.clone(), at.clone());
        let mut track = if upright { col().w_full() } else { row() };
        track = track.key("track").live_offset(&l.place);
        for c in 0..=copies {
            let one = set(c, c == 1).key(format!("{}{c}", set_key(key, i)));
            track = track.child(if c == 1 {
                let to_set = to_set.clone();
                one.on_layout_tx(move |s: &mut S, r, tx| {
                    if !to_set(s).measure(i, long(r)) {
                        tx.live_only();
                    }
                })
            } else {
                one.a11y_hidden()
            });
        }
        let view = if upright { col().h_full() } else { row().w_full() };
        dragged(view.key(format!("lane{i}")).min_w(0.0).min_h(0.0), at, i)
            .cursor(if l.grab.is_some() { Cursor::Grabbing } else { Cursor::Grab })
            .on_layout_tx(move |s: &mut S, r, tx| {
                if std::mem::replace(&mut to_view(s).lanes[i].view, long(r)) == long(r) {
                    tx.live_only();
                }
            })
            .on_hover_change(move |s: &mut S, on, tx| {
                to_hover(s).hold(i, |l| l.hover = on);
                tx.live_only();
                tx.request_poll();
            })
            // A click that focuses something does not hold the lane, the keyboard does.
            .on_focus_within_change(move |s: &mut S, on, tx| {
                let keyboard = tx.focus_visible();
                to_focus(s).hold(i, |l| (l.focus, l.pinned) = (on && keyboard, l.pinned && on));
                tx.live_only();
                tx.request_poll();
            })
            .child(track)
    }

    /// The length of lane `i`'s set; whether it is news.
    fn measure(&mut self, i: usize, length: f32) -> bool {
        let upright = self.upright;
        let l = &mut self.lanes[i];
        if l.set == length || length <= 0.0 {
            return false;
        }
        // The same place in the set, whose length changed with its width.
        l.x = if l.set > 0.0 { l.x / l.set * length } else { l.x * length };
        l.set = length;
        l.put(upright);
        true
    }
}

impl Lane {
    fn put(&mut self, upright: bool) {
        // Then it may stand up to a set away from where it would wrap.
        self.x = if self.pinned { self.x.clamp(-self.set, self.set * 2.0) } else { self.x.rem_euclid(self.set.max(1.0)) };
        let p = -(self.set + self.x);
        self.place.set(if upright { [0.0, p] } else { [p, 0.0] });
    }
}

/// A drag that starts on `e` moves lane `i`. Rune gives a drag to the one thing under the pointer
/// that takes a press, so whatever does so in a lane needs this too.
pub(super) fn dragged<S: 'static>(e: El, at: &Lens<S, Lanes>, i: usize) -> El {
    let at = at.clone();
    e.on_drag(move |s: &mut S, d, tx| {
        let now = tx.clock();
        at(s).drag(i, d, now);
        if d.phase == Phase::Move {
            tx.live_only();
        }
    })
}

/// `e`, keyed `key`, holds the first `drawn` of the lanes, which stand still while it cannot be seen.
pub(super) fn watched<S: 'static>(e: El, key: &str, lanes: &Lanes, drawn: usize, at: &Lens<S, Lanes>) -> El {
    lanes.drawn.set(drawn);
    let at = at.clone();
    Sight::watch(e, key, move |s: &mut S| &mut at(s).sight)
}

/// The key of a copy of lane `i`'s set, without its number.
fn set_key(key: &str, i: usize) -> String {
    format!("{key}-{i}-set")
}

/// Something in lane `i` that the keyboard can focus, keyed `item`: the lane stops then and brings
/// it into view. `key` is the one the lane was built with.
pub(super) fn found<S: 'static>(e: El, at: &Lens<S, Lanes>, i: usize, key: &str, item: String) -> El {
    let (at, set) = (at.clone(), format!("{}1", set_key(key, i)));
    dragged(e.key(item.clone()), &at, i).on_focus_change(move |s: &mut S, on, tx| {
        if !on || !tx.focus_visible() {
            return;
        }
        at(s).hold(i, |l| l.focus = true);
        at(s).lanes[i].pinned = true;
        let (at, item) = (at.clone(), item.clone());
        tx.read_layout(set.clone(), move |_: &mut S, set, tx| {
            tx.read_layout(item.clone(), move |s: &mut S, item, tx| {
                if let (Some(set), Some(item)) = (set, item) {
                    let lanes = at(s);
                    let n = usize::from(lanes.upright);
                    lanes.show(i, item[n] - set[n], item[n + 2]);
                    tx.request_poll();
                }
            });
        });
    })
}

/// From the host to the lanes inside a block's state.
pub(super) fn lanes_of<S: 'static, T: 'static>(at: &Lens<S, T>, f: impl Fn(&mut T) -> &mut Lanes + 'static) -> Lens<S, Lanes> {
    let at = at.clone();
    Rc::new(move |s| f(at(s)))
}
