//! Model wheel: names on a drum that turns. Every so often it rolls one name on and locks onto it;
//! the one in the middle sits on a soft fill as wide as its name. It can be grabbed and spun, and the
//! pointer over it holds it. With no loops allowed it only turns by hand.

use super::super::motion::run::{Pace, Sight};
use super::super::{Lens, ease, wash};
use super::Mark;
use crate::render::Skin;
use rune::text::advance;
use rune::{Cursor, Drag, El, Live, Phase, TextStyle, Tx, el, row, text};
use std::rc::Rc;
use std::time::Duration;

/// A row's height, and the degrees between two of them on the drum.
const ROW: f32 = 44.0;
const STEP: f32 = 20.0;
/// How far the eye is from the drum.
const EYE: f32 = 560.0;

/// How a row is drawn where it stands on the drum.
struct Place {
    offset: Live<[f32; 2]>,
    scale: Live<f32>,
    shown: Live<f32>,
}

/// The names, and where the drum stands.
pub struct ModelWheelState {
    names: Vec<Mark>,
    places: Vec<Place>,
    hold: f64,
    /// Rows turned, how fast, and where a spring pulls it.
    at: f32,
    v: f32,
    to: f32,
    stiff: f32,
    damp: f32,
    /// Where it was when it was grabbed, and how fast it is dragged.
    grab: Option<(f32, Pace)>,
    last: Option<f64>,
    due: Option<f64>,
    middle: usize,
    hover: bool,
    sight: Sight,
    still: bool,
}

impl ModelWheelState {
    /// A drum of `names`; fewer than seven come round more than once.
    pub fn new(names: &[Mark]) -> ModelWheelState {
        let names: Vec<Mark> = if names.is_empty() { Vec::new() } else { names.iter().cloned().cycle().take(names.len() * 7usize.div_ceil(names.len()).max(1)).collect() };
        let place = |_: &Mark| Place { offset: Live::new([0.0, 0.0]), scale: Live::new(1.0), shown: Live::new(0.0) };
        let places = names.iter().map(place).collect();
        let s = ModelWheelState { names, places, hold: 1.5, at: 0.0, v: 0.0, to: 0.0, stiff: 0.0, damp: 0.0, grab: None, last: None, due: None, middle: 0, hover: false, sight: Sight::default(), still: false };
        s.put();
        s
    }

    /// Seconds a name stays in the middle, 1.5 unless said.
    pub fn hold(mut self, seconds: f64) -> Self {
        self.hold = seconds.max(0.1);
        self
    }

    /// The name in the middle.
    pub fn middle(&self) -> Option<&str> {
        self.names.get(self.middle).map(Mark::name)
    }

    /// Rolls the drum on when it is time; `true` when another name has come to the middle.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.names.is_empty() || self.grab.is_some() {
            return false;
        }
        if self.at == self.to && self.v == 0.0 {
            self.last = None;
            if self.still || self.hover || !self.sight.on(now, tx) {
                self.due = None;
                return false;
            }
            let due = *self.due.get_or_insert(now + self.hold);
            if now < due {
                tx.wake_at(due);
                return false;
            }
            // It turns down: the name above rolls into the middle.
            self.due = None;
            self.pull(self.at.round() - 1.0, 70.0, 0.66);
        }
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.032)) as f32;
        self.last = Some(now);
        self.v += (self.stiff * (self.to - self.at) - self.damp * self.v) * dt;
        self.at += self.v * dt;
        if (self.to - self.at).abs() < 0.0005 && self.v.abs() < 0.01 {
            self.land();
        }
        tx.wake_after(Duration::ZERO);
        self.turned()
    }

    fn pull(&mut self, to: f32, stiff: f32, ratio: f32) {
        (self.to, self.stiff, self.damp) = (to, stiff, 2.0 * stiff.sqrt() * ratio);
    }

    /// It stands on the row it was drawn to.
    fn land(&mut self) {
        self.at = self.to.rem_euclid(self.names.len() as f32);
        (self.to, self.v) = (self.at, 0.0);
    }

    fn drag(&mut self, d: &Drag, now: f64) -> bool {
        if self.names.is_empty() {
            return false;
        }
        match d.phase {
            Phase::Down => (self.grab, self.v, self.due, self.last) = (Some((self.at, Pace::new(self.at, now))), 0.0, None, None),
            Phase::Move => {
                let Some((from, pace)) = &mut self.grab else { return false };
                let raw = *from - d.dy / ROW;
                // Each row pulls it in a little, so it ticks from name to name.
                let next = raw - (std::f32::consts::TAU * raw).sin() * 0.07;
                self.v = pace.go(next, now, 0.6);
                self.at = next;
            }
            Phase::Up => {
                let rested = self.grab.take().is_none_or(|(_, pace)| pace.rested(now));
                if rested || d.cancelled() {
                    self.v = 0.0;
                }
                if self.still {
                    self.to = self.at.round();
                    self.land();
                } else {
                    self.pull((self.at + self.v * 0.22).round(), 140.0, 0.68);
                }
            }
        }
        self.turned()
    }

    /// Puts every row in its place; whether another one is in the middle now.
    fn turned(&mut self) -> bool {
        self.put();
        let middle = (self.at.round() as i64).rem_euclid(self.names.len() as i64) as usize;
        std::mem::replace(&mut self.middle, middle) != middle
    }

    fn put(&self) {
        let n = self.names.len() as f32;
        let drum = ROW / 2.0 / (STEP / 2.0).to_radians().tan();
        for (i, p) in self.places.iter().enumerate() {
            let rel = (i as f32 - self.at + n / 2.0).rem_euclid(n) - n / 2.0;
            let (sin, cos) = (rel * STEP).to_radians().sin_cos();
            if rel.abs() > 4.0 || cos <= 0.0 {
                p.shown.set(0.0);
                continue;
            }
            // Text cannot be drawn flattened, so a row that bends away grows smaller instead.
            let near = EYE / (EYE + drum * (1.0 - cos));
            p.offset.set([0.0, drum * sin * near]);
            p.scale.set(near * (0.45 + 0.55 * cos));
            // Gone just before the next one behind it would show through.
            p.shown.set(((cos - 0.18) / 0.82).max(0.0).powf(1.5));
        }
    }
}

/// The wheel for a [`ModelWheelState`], as wide as its place and seven rows tall.
pub struct ModelWheel<'a, S> {
    key: String,
    state: &'a ModelWheelState,
    at: Lens<S, ModelWheelState>,
    label: String,
}

impl<'a, S: 'static> ModelWheel<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a ModelWheelState, at: impl Fn(&mut S) -> &mut ModelWheelState + 'static) -> Self {
        ModelWheel { key: key.into(), state, at: Rc::new(at), label: "Models on a turning wheel, one after another in the middle".into() }
    }

    /// What the drawing shows, for a screen reader.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (st, still) = (self.state, !k.motion.continuous);
        let font = |on: bool| TextStyle::new(16.0, if on { 550.0 } else { 450.0 }).lh(22.0);
        let whole = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
        let line = |e: El| e.pin(Some(0.0), Some(ROW * 3.0), Some(0.0), None).h(ROW).center();
        let rows = st.names.iter().zip(&st.places).enumerate().map(|(i, (m, p))| {
            let on = i == st.middle;
            let name = text(m.name()).font(font(on)).color(if on { k.c.text_strong } else { k.c.text_weak });
            line(row()).key(format!("row{i}")).gap(10.0).live_offset(&p.offset).live_scale(&p.scale).live_opacity(&p.shown).child(m.draw(18.0, m.ink(k))).child(name)
        });
        let fill = st.middle().map(|name| {
            let w = advance(name, font(true)) + 28.0 + 28.0;
            line(row()).key("middle").child(el().key("fill").size(w, ROW - 6.0).radius(k.geometry.radius).fill(wash(k)).frame_motion(ease(k, 0.42)))
        });
        let drum = whole(el()).key("drum").clip_fade(0.0, ROW * 1.54, 0.0, ROW * 1.54).children(rows);
        let (mount, seen, hover, drag) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone());
        let art = whole(el()).a11y_hidden().children(fill).child(drum);
        // Another key when the look starts or stops allowing loops, so that the state hears of it.
        let art = art.key(if still { "still" } else { "moving" }).on_mount(move |s: &mut S, _| mount(s).still = still);
        let e = el()
            .key(self.key.clone())
            .w_full()
            .h(ROW * 7.0)
            .role("img")
            .label(self.label)
            .cursor(if st.grab.is_some() { Cursor::Grabbing } else { Cursor::Grab })
            .on_hover_change(move |s: &mut S, on, _| hover(s).hover = on)
            .on_drag(move |s: &mut S, d, tx| {
                let now = tx.clock();
                if !drag(s).drag(d, now) && d.phase == Phase::Move {
                    tx.live_only();
                }
            })
            .child(art);
        Sight::watch(e, &self.key, move |s: &mut S| &mut seen(s).sight)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    const NAMES: [Mark; 8] = [Mark::new("Aster"), Mark::new("Birch"), Mark::new("Cedar"), Mark::new("Dahlia"), Mark::new("Elder"), Mark::new("Fern"), Mark::new("Gorse"), Mark::new("Hazel")];

    struct Host {
        wheel: ModelWheelState,
        still: bool,
        gone: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        if s.gone {
            return col();
        }
        col().w_full().child(ModelWheel::new("w", &s.wheel, |s: &mut Host| &mut s.wheel).build(&if s.still { still() } else { skin() }))
    }

    fn open(names: &[Mark], still: bool) -> Window<Host> {
        window(Host { wheel: ModelWheelState::new(names), still, gone: false }, view, |s, now, tx| s.wheel.poll(now, tx))
    }

    fn middle(w: &Window<Host>) -> &str {
        w.rt.state.wheel.middle().unwrap()
    }

    fn drag(w: &mut Window<Host>, by: f32, steps: usize) {
        w.rt.pointer_move(200.0, 150.0);
        w.rt.pointer_down(200.0, 150.0);
        for i in 1..=steps {
            w.rt.pointer_move(200.0, 150.0 + by * i as f32 / steps as f32);
            w.wait(0.017);
        }
    }

    #[test]
    fn it_rolls_one_name_on_and_the_pointer_holds_it() {
        let mut w = open(&NAMES, false);
        assert_eq!(middle(&w), "Aster");
        w.wait(3.0);
        assert_eq!(middle(&w), "Hazel", "the one above comes down");
        w.rt.pointer_move(200.0, 150.0);
        w.wait(4.0);
        assert_eq!(middle(&w), "Hazel");
        w.rt.pointer_move(200.0, 600.0);
        w.wait(3.0);
        assert_eq!(middle(&w), "Gorse");
    }

    #[test]
    fn it_follows_the_hand_and_locks_onto_a_name() {
        let mut w = open(&NAMES, false);
        w.wait(0.2);
        drag(&mut w, -88.0, 30);
        w.wait(0.2);
        w.rt.pointer_up(200.0, 62.0);
        w.wait(1.0);
        assert_eq!(middle(&w), "Cedar", "two rows up");
        assert_eq!(w.rt.state.wheel.at.fract(), 0.0);
        drag(&mut w, -60.0, 3);
        w.rt.pointer_up(200.0, 90.0);
        w.wait(1.5);
        assert!(w.rt.state.wheel.at > 4.0, "a flick carries on: {}", w.rt.state.wheel.at);
    }

    #[test]
    fn with_no_loops_it_turns_by_hand_alone_and_lands_at_once() {
        let mut w = open(&NAMES, true);
        w.wait(4.0);
        assert_eq!(middle(&w), "Aster");
        drag(&mut w, 40.0, 4);
        w.rt.pointer_up(200.0, 190.0);
        w.wait(0.02);
        assert_eq!((middle(&w), w.rt.state.wheel.at), ("Hazel", 7.0));
    }

    #[test]
    fn a_few_names_fill_the_drum_and_none_leave_it_empty() {
        assert_eq!(ModelWheelState::new(&NAMES[..3]).names.len(), 9);
        let mut w = open(&[], false);
        w.wait(3.0);
        assert!(w.drawn().is_empty());
        drag(&mut w, 40.0, 4);
    }

    #[test]
    fn it_waits_while_it_is_off_the_page() {
        let mut w = open(&NAMES, false);
        w.wait(0.5);
        w.rt.update(|s, _| s.gone = true);
        w.wait(5.0);
        assert_eq!(w.rt.state.wheel.due, None);
        let was = middle(&w).to_owned();
        w.rt.update(|s, _| s.gone = false);
        w.wait(3.0);
        assert_ne!(middle(&w), was);
    }
}
