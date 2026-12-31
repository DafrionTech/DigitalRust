//! Number ticker: a figure whose changed digits roll to their new value like an odometer, up as it
//! grows and down as it shrinks, while signs and separators stay put. The first time it is seen it
//! counts in from zero. The rolling is rune-kit's `RollingText`; this adds the count-in, the
//! figure's format and a dash for a number that is none.

use super::super::{Lens, figures, grouped, title_font};
use crate::render::Skin;
use rune::{Color, El, LiveRegion, Spring, TextStyle, Tx, row};
use rune_kit::RollingText;
use std::rc::Rc;

/// The number, and whether it has counted in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberTickerState {
    value: f64,
    delay: f64,
    seen: bool,
    due: Option<f64>,
    counted_in: bool,
}

impl NumberTickerState {
    pub fn new(value: f64) -> NumberTickerState {
        NumberTickerState { value, delay: 0.0, seen: false, due: None, counted_in: false }
    }

    /// Seconds to wait before it counts in, so that several start one after another.
    pub fn delay(mut self, seconds: f64) -> Self {
        self.delay = seconds.max(0.0);
        self
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    /// The figure rolls to `value`.
    pub fn set(&mut self, value: f64) {
        self.value = value;
    }

    /// Starts the count-in once the figure is seen and its delay is over.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.counted_in || !self.seen {
            return false;
        }
        let due = *self.due.get_or_insert(now + self.delay);
        if now < due {
            tx.wake_at(due);
            return false;
        }
        self.counted_in = true;
        tx.animated();
        true
    }
}

/// The figure for a [`NumberTickerState`].
pub struct NumberTicker<'a, S> {
    key: String,
    state: &'a NumberTickerState,
    at: Lens<S, NumberTickerState>,
    format: Box<dyn Fn(f64) -> String>,
    seconds: f32,
    font: Option<TextStyle>,
    ink: Option<Color>,
}

impl<'a, S: 'static> NumberTicker<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a NumberTickerState, at: impl Fn(&mut S) -> &mut NumberTickerState + 'static) -> Self {
        NumberTicker { key: key.into(), state, at: Rc::new(at), format: Box::new(whole), seconds: 0.9, font: None, ink: None }
    }

    /// How the number is written: `|v| format!("{v:.1}%")`. A whole number with commas unless said.
    pub fn format(mut self, f: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Box::new(f);
        self
    }

    /// How long a roll takes, 0.9 seconds unless said.
    pub fn seconds(mut self, seconds: f32) -> Self {
        self.seconds = seconds;
        self
    }

    pub fn font(mut self, font: TextStyle) -> Self {
        self.font = Some(font);
        self
    }

    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = Some(ink);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let v = self.state.value;
        let words = if v.is_finite() { (self.format)(v) } else { "–".to_owned() };
        // Until it counts in, the figure stands there with every digit at nought.
        let waits = !self.state.counted_in && k.motion.overlay > 0.0;
        let shown = if waits { words.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect() } else { words.clone() };
        let at = self.at.clone();
        let roll = RollingText::new(format!("{}-figure", self.key), shown).value(if waits { 0.0 } else { v }).trailing();
        let roll = roll.font(figures(self.font.unwrap_or_else(title_font))).color(self.ink.unwrap_or(k.c.text_strong)).spring(Spring::new(self.seconds, 0.0));
        row().key(self.key).role("status").live_region(LiveRegion::Polite).label(words).on_visible(move |s: &mut S, on, _| at(s).seen |= on).child(roll.build(k).a11y_hidden())
    }
}

/// `-1,284`.
fn whole(v: f64) -> String {
    let n = grouped(v.abs().round() as u64);
    if v <= -0.5 { format!("-{n}") } else { n }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    struct Host {
        n: NumberTickerState,
        still: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = if s.still { still() } else { skin() };
        // A key of its own per value set: rune-kit remembers a label by its key, across tests of one thread.
        col().child(NumberTicker::new(format!("n{}", s.still), &s.n, |s: &mut Host| &mut s.n).format(|v| format!("${}", whole(v))).build(&k))
    }

    fn open(n: NumberTickerState, still: bool) -> Window<Host> {
        window(Host { n, still }, view, |s, now, tx| s.n.poll(now, tx))
    }

    fn figure(w: &Window<Host>) -> String {
        w.rt.elements().into_iter().filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.contains("-figure."))).filter_map(|e| e.text.map(|t| t.to_string())).collect()
    }

    #[test]
    fn it_counts_in_from_nought_after_its_delay_and_is_read_as_it_is() {
        let mut w = open(NumberTickerState::new(48240.0).delay(0.3), false);
        w.wait(0.2);
        assert_eq!(figure(&w), "$00,000");
        assert_eq!(w.read(), ["Status $48,240"], "a screen reader never hears the noughts");
        w.wait(1.5);
        assert_eq!(figure(&w), "$48,240");
    }

    #[test]
    fn a_new_value_rolls_in_with_more_or_fewer_digits() {
        let mut w = open(NumberTickerState::new(9999.0), false);
        w.wait(1.5);
        for (v, want) in [(10_000.0, "$10,000"), (-3.0, "$-3"), (f64::NAN, "–"), (0.0, "$0")] {
            w.rt.update(|s, _| s.n.set(v));
            w.wait(1.5);
            assert_eq!(figure(&w), want);
        }
    }

    #[test]
    fn with_nothing_animated_it_is_there_at_once() {
        assert_eq!(figure(&open(NumberTickerState::new(512.0).delay(5.0), true)), "$512");
    }
}
