//! Thinking loader: a small "the model is working" pill. Eight rays turn beside a label that walks
//! through phases (Thinking, Searching the web, …) with a light passing over it; the old label rolls
//! up and out, the new one rolls in, and the pill glides to its width. Finished, the rays give way
//! to a tick and the label says how long it took.

use super::{ease, glide, shimmer, small, tick, ui};
use crate::render::Skin;
use rune::{Cycle, El, LiveRegion, Transition, Tx, col, el, row, text};

/// The label's phases and clock.
#[derive(Clone, Debug, PartialEq)]
pub struct ThinkingState {
    phases: Vec<String>,
    /// Seconds per phase; `None` when the host says which phase shows.
    interval: Option<f64>,
    looped: bool,
    step: usize,
    /// When work began, once the first poll has said what time it is.
    since: Option<f64>,
    next: f64,
    /// Whole seconds it took, once finished.
    took: Option<u64>,
}

impl ThinkingState {
    /// Walks through `phases`, 2.2 seconds each, and stays on the last. The first poll starts it.
    pub fn new(phases: impl IntoIterator<Item = impl Into<String>>) -> ThinkingState {
        let mut phases: Vec<String> = phases.into_iter().map(Into::into).collect();
        if phases.is_empty() {
            phases.push("Thinking".into());
        }
        ThinkingState { phases, interval: Some(2.2), looped: false, step: 0, since: None, next: 0.0, took: None }
    }

    /// Seconds each phase shows, at least 0.2.
    pub fn every(mut self, seconds: f64) -> Self {
        self.interval = Some(seconds.max(0.2));
        self
    }

    /// Starts over after the last phase.
    pub fn looped(mut self) -> Self {
        self.looped = true;
        self
    }

    /// Shows phase `i` until told otherwise, as the host's own events say.
    pub fn show(&mut self, i: usize) {
        self.interval = None;
        self.step = i.min(self.phases.len() - 1);
    }

    /// Work ended at `now` (the frame clock, [`Tx::clock`]).
    pub fn finish(&mut self, now: f64) {
        let since = self.since.unwrap_or(now);
        self.took.get_or_insert((now - since).round().max(1.0) as u64);
    }

    /// Work begins again at `now`.
    pub fn restart(&mut self, now: f64) {
        (self.step, self.since, self.took) = (0, Some(now), None);
        self.next = now + self.interval.unwrap_or(0.0);
    }

    /// A finished line in a history: "Thought for 12s".
    pub fn finished(seconds: u64) -> ThinkingState {
        ThinkingState { took: Some(seconds.max(1)), ..ThinkingState::new(["Thinking"]) }
    }

    pub fn is_finished(&self) -> bool {
        self.took.is_some()
    }

    pub fn label(&self) -> String {
        match self.took {
            Some(s) => format!("Thought for {}", took(s)),
            None => self.phases[self.step].clone(),
        }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.took.is_some() {
            return false;
        }
        if self.since.is_none() {
            // Not `restart`: the host may have chosen a phase already.
            self.since = Some(now);
            self.next = now + self.interval.unwrap_or(0.0);
        }
        let Some(interval) = self.interval else { return false };
        let last = self.step + 1 >= self.phases.len();
        if self.phases.len() < 2 || (last && !self.looped) {
            return false;
        }
        let due = now >= self.next;
        if due {
            self.step = if last { 0 } else { self.step + 1 };
            // A poll that comes late moves one phase, not all it missed.
            self.next = (self.next + interval).max(now);
            tx.animated();
        }
        tx.wake_at(self.next);
        due
    }
}

/// `45s`, `1m 15s`, `2h 05m`, `3d 4h`.
fn took(s: u64) -> String {
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        3600..86400 => format!("{}h {:02}m", s / 3600, s / 60 % 60),
        _ => format!("{}d {}h", s / 86400, s / 3600 % 24),
    }
}

/// The pill for a [`ThinkingState`].
pub struct ThinkingLoader<'a> {
    key: String,
    state: &'a ThinkingState,
    small: bool,
    plain: bool,
}

impl<'a> ThinkingLoader<'a> {
    pub fn new(key: impl Into<String>, state: &'a ThinkingState) -> Self {
        ThinkingLoader { key: key.into(), state, small: false, plain: false }
    }

    /// 26 points tall instead of 32.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// The rays and the label alone, with no pill around them.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (h, mark, font) = if self.small { (26.0, 14.0, small(500.0)) } else { (32.0, 16.0, ui(500.0)) };
        let (label, finished) = (self.state.label(), self.state.is_finished());
        let icon = if finished { tick(k, mark, 1.7, k.c.text_strong) } else { rays(k, mark) };
        let words = if finished { text(label.clone()).font(font).color(k.c.text_strong).truncate() } else { shimmer(k, &label, font, k.c.text_weak, k.c.text_strong) };
        // The label going out and the one coming in cross in one box, which takes the new width.
        let roll = if k.motion.overlay > 0.0 {
            Transition::asymmetric(Transition::offset(0.0, 10.0).combined(Transition::opacity()), Transition::offset(0.0, -10.0).combined(Transition::opacity()))
        } else {
            Transition::none()
        };
        let words = col().key("label").shrink().min_w(0.0).clip_soft(0.0).motion(glide(k)).child(row().key(label.clone()).transition(roll).transition_motion(ease(k, 0.42), ease(k, 0.28)).child(words));
        let e = row().key(self.key).h(h).max_w(420.0).gap(if self.small { 5.0 } else { 6.0 }).center_y().motion(glide(k)).role("status").live_region(LiveRegion::Polite).busy(!finished).label(label);
        let e = if self.plain { e } else { k.lit(e.pl(8.0).pr(10.0).radius(k.geometry.radius).fill(k.surface).border(1.0, k.divider), false) };
        e.child(el().key(if finished { "done" } else { "working" }).size(mark, mark).a11y_hidden().child(icon)).child(words.a11y_hidden())
    }
}

/// Eight rays, each bright in turn, once round in 0.8 s.
fn rays(k: &Skin, size: f32) -> El {
    const STOPS: &[(f32, f32)] = &[(0.0, 1.0), (1.0, 0.18)];
    let u = size / 16.0;
    let mut e = el().key("rays").size(size, size);
    for i in 0..8u8 {
        let turn = f32::from(i) / 8.0;
        let ray = el()
            .key(format!("ray{i}"))
            .absolute((8.0 - 0.7) * u, 1.75 * u)
            .size(1.4 * u, 3.0 * u)
            .radius(u)
            .fill(k.accent)
            // Turned about the middle of the mark, which is 6.25 units under the ray's top.
            .origin(0.5, 6.25 / 3.0)
            .rotate(turn * std::f32::consts::TAU);
        let cycle = Cycle { period: 0.8, phase: 1.0 - turn, stops: STOPS, still: 0.3 + 0.7 * turn, fps: 30.0 };
        e = e.child(if k.motion.continuous { ray.cycle(cycle) } else { ray.opacity(cycle.still) });
    }
    e
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, still, window};
    use super::*;
    use rune::Cx;

    fn view(s: &ThinkingState, _: &mut Cx<ThinkingState>) -> El {
        ThinkingLoader::new("t", s).build(&skin())
    }

    #[test]
    fn the_label_walks_through_its_phases_and_says_how_long_it_took() {
        let mut w = window(ThinkingState::new(["Thinking", "Searching the web", "Writing"]), view, ThinkingState::poll);
        assert!(w.shows("Status Thinking"), "{:?}", w.read());
        w.wait(2.4);
        assert!(w.shows("Status Searching the web"));
        w.wait(4.4);
        assert!(w.shows("Status Writing"), "it stays on the last");
        let now = w.now;
        w.rt.update(|s, _| s.finish(now));
        w.wait(0.1);
        assert!(w.shows("Status Thought for 7s"), "{:?}", w.read());
    }

    #[test]
    fn a_looped_label_starts_over_and_a_shown_phase_holds() {
        let mut w = window(ThinkingState::new(["A", "B"]).every(1.0).looped(), view, ThinkingState::poll);
        w.wait(2.2);
        assert_eq!(w.rt.state.label(), "A");
        w.rt.update(|s, _| s.show(9));
        w.wait(3.0);
        assert_eq!(w.rt.state.label(), "B", "past the end is the last phase");
        let mut chosen = ThinkingState::new(["A", "B"]);
        chosen.show(1);
        let mut w = window(chosen, view, ThinkingState::poll);
        w.wait(1.2);
        assert_eq!(w.rt.state.label(), "B", "a phase chosen before the first poll holds");
        let now = w.now;
        w.rt.update(|s, _| s.finish(now));
        assert_eq!(w.rt.state.label(), "Thought for 1s");
    }

    #[test]
    fn nothing_moves_when_the_look_saves_energy() {
        let still_view: fn(&ThinkingState, &mut Cx<ThinkingState>) -> El = |s, _| ThinkingLoader::new("t", s).build(&still());
        let mut w = window(ThinkingState::new(["Thinking"]), still_view, ThinkingState::poll);
        w.wait(0.1);
        assert!(!w.rt.frame(1.0 / 60.0), "no frame is drawn only to animate");
        assert_eq!(took(75), "1m 15s");
        assert_eq!(took(2 * 3600 + 300), "2h 05m");
    }
}
