//! Model orbit: a wide track seen at a slant with models on it as tiles, the near ones larger, the
//! far ones smaller and paler. A beam arcs from each to the hub in the middle, and sparks run along
//! them now and then. A sideways drag or the arrow keys turn the track, which glides to a stop; the
//! tile under the pointer shows its name.

use super::super::motion::run::{Pace, Sight};
use super::super::{Lens, figures, ring, small};
use super::Mark;
use super::mark::tile;
use super::streak::Streak;
use crate::render::Skin;
use rune::shape::{FillRule, Path};
use rune::{Cursor, Drag, El, Key, LineCap, Phase, Shape, TextStyle, Tx, canvas, el, row, text};
use std::rc::Rc;
use std::time::Duration;

/// The drawing's own size, the middle of the track in it, its radius, and how flat the slant is.
const SIZE: [f32; 2] = [960.0, 540.0];
const MIDDLE: [f32; 2] = [480.0, 242.0];
const RADIUS: f32 = 432.0;
const FLAT: f32 = 0.5;
/// The tiles and the hub lean back a little less, so that the marks stay readable.
const LEAN: f32 = 0.62;
const HUB: f32 = 32.0;
/// Most models on the track.
const MOST: usize = 12;
/// What is left of the track's speed after a second.
const GLIDE: f32 = 0.0028;

/// One beam's spark: when it starts, and how long it takes.
#[derive(Default)]
struct Spark {
    streak: Streak,
    start: f64,
    seconds: f64,
}

/// How far the track is turned, and where the sparks are.
#[derive(Default)]
pub struct ModelOrbitState {
    /// Degrees, and degrees a second.
    turn: f32,
    v: f32,
    grab: Option<Pace>,
    last: Option<f64>,
    over: Option<usize>,
    sparks: Vec<Spark>,
    dice: u32,
    sight: Sight,
    still: bool,
}

impl ModelOrbitState {
    /// The next throw, from 0 to 1.
    fn throw(&mut self) -> f64 {
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.dice >> 8) / f64::from(1u32 << 24)
    }

    /// Moves the track and the sparks on; `true` when the track turned.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut turned = false;
        if self.v != 0.0 && self.grab.is_none() {
            let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.048)) as f32;
            let left = if self.v.abs() < 1.25 { 0.0 } else { self.v * GLIDE.powf(dt) };
            self.turn = (self.turn + (self.v - left) / -GLIDE.ln()).rem_euclid(360.0);
            (self.v, self.last) = (left, Some(now));
            turned = true;
            tx.wake_after(Duration::ZERO);
        } else {
            self.last = None;
        }
        if self.still || !self.sight.on(now, tx) {
            self.sparks.iter().for_each(|s| s.streak.hide());
            return turned;
        }
        let mut next = f64::INFINITY;
        for i in 0..self.sparks.len() {
            let (start, seconds) = (self.sparks[i].start, self.sparks[i].seconds);
            let p = (now - start) / seconds.max(0.1);
            if seconds == 0.0 || p >= 1.0 {
                // A rest, then the same beam again.
                let (rest, seconds) = (0.3 + self.throw() * 2.6, 0.9 + self.throw() * 0.7);
                (self.sparks[i].start, self.sparks[i].seconds) = (now + rest, seconds);
                self.sparks[i].streak.hide();
                next = next.min(now + rest);
            } else if p < 0.0 {
                next = next.min(start);
            } else {
                let p = p as f32;
                let head = (p * 1.25).min(1.0);
                self.sparks[i].streak.put(head - 0.28, head, (p / 0.12).min((1.0 - p) / 0.18).clamp(0.0, 1.0));
                next = now;
            }
        }
        if next.is_finite() {
            tx.wake_at(next);
        }
        turned
    }

    /// `width` is the drawing's: a drag across all of it turns the track half round.
    fn drag(&mut self, d: &Drag, width: f32, now: f64) {
        match d.phase {
            Phase::Down => (self.grab, self.v) = (Some(Pace::new(0.0, now)), 0.0),
            Phase::Move => {
                let Some(pace) = &mut self.grab else { return };
                // To the right brings the left side forward.
                let to = -d.dx * 180.0 / width.max(240.0);
                self.turn = (self.turn + to - pace.at()).rem_euclid(360.0);
                self.v = pace.go(to, now, 0.0);
            }
            Phase::Up => {
                let rested = self.grab.take().is_none_or(|pace| pace.rested(now));
                if self.still || rested || d.cancelled() {
                    self.v = 0.0;
                }
            }
        }
    }

    /// Turns by `degrees` more, gliding where that is allowed.
    fn step(&mut self, degrees: f32) {
        if self.still {
            self.turn = (self.turn + degrees).rem_euclid(360.0);
        } else {
            self.v += degrees * -GLIDE.ln();
        }
    }
}

/// The drawing for a [`ModelOrbitState`], 16 by 9.
pub struct ModelOrbit<'a, S> {
    key: String,
    models: &'a [Mark],
    state: &'a ModelOrbitState,
    at: Lens<S, ModelOrbitState>,
    width: f32,
    numbers: bool,
    fixed: bool,
    label: String,
}

/// A model on the track.
struct Spot {
    i: usize,
    at: [f32; 2],
    /// 0 at the far side, 1 at the near one.
    near: f32,
}

impl Spot {
    fn scale(&self) -> f32 {
        0.62 + self.near * 0.48
    }

    /// The beam's start, its bend and its end on the hub's edge, in points.
    fn beam(&self, u: f32) -> [[f32; 2]; 3] {
        let bend = [(self.at[0] + MIDDLE[0]) / 2.0, self.at[1].min(MIDDLE[1]) - 30.0 - 50.0 * self.near];
        let to = [MIDDLE[0] - bend[0], MIDDLE[1] - bend[1]];
        let long = to[0].hypot(to[1]).max(1.0);
        let edge = 1.0 / (to[0] / long / HUB).hypot(to[1] / long / (HUB * LEAN));
        [self.at, bend, [MIDDLE[0] - to[0] / long * edge, MIDDLE[1] - to[1] / long * edge]].map(|p| p.map(|v| v * u))
    }
}

impl<'a, S: 'static> ModelOrbit<'a, S> {
    /// Up to twelve models, in their order round the track, the first one nearest.
    pub fn new(key: impl Into<String>, models: &'a [Mark], state: &'a ModelOrbitState, at: impl Fn(&mut S) -> &mut ModelOrbitState + 'static) -> Self {
        ModelOrbit { key: key.into(), models, state, at: Rc::new(at), width: 560.0, numbers: true, fixed: false, label: "Models around a ring, each linked to its middle".into() }
    }

    /// 560 points unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// No number beside each model.
    pub fn no_numbers(mut self) -> Self {
        self.numbers = false;
        self
    }

    /// Nobody can turn it.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    /// What the drawing shows, for a screen reader; how to turn it is added.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (st, u) = (self.state, self.width / SIZE[0]);
        let (size, still) = ([self.width, SIZE[1] * u], !k.motion.continuous);
        let n = self.models.len().min(MOST);
        let mut spots: Vec<Spot> = (0..n)
            .map(|i| {
                let (sin, cos) = (90.0 + i as f32 * 360.0 / n as f32 + st.turn).to_radians().sin_cos();
                Spot { i, at: [MIDDLE[0] + RADIUS * cos, MIDDLE[1] + RADIUS * sin * FLAT], near: (sin + 1.0) / 2.0 }
            })
            .collect();
        // The far ones first, so the near ones lie over them.
        spots.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]));
        let whole = |e: El| e.absolute(0.0, 0.0).size(size[0], size[1]);
        let sparks = spots.iter().filter_map(|s| {
            let [a, b, c] = s.beam(u);
            let spark = st.sparks.get(s.i)?.streak.draw(format!("spark{}", s.i), &Path::new().move_to(a).quad_to(b, c), size, 2.0, k.accent);
            Some(whole(el()).key(format!("sparks{}", s.i)).opacity(0.35 + s.near * 0.65).child(spark))
        });
        let tiles = spots.iter().map(|s| self.tile(s, u, k));
        let tip = spots.iter().find(|s| st.over == Some(s.i) && st.grab.is_none()).map(|s| {
            let above = (s.at[1] - 30.0 * LEAN * s.scale()) * u - 32.0;
            let name = text(self.models[s.i].name()).font(small(500.0)).color(k.surface).truncate().max_w(204.0);
            // As wide as the longest name may be, so that the tip stands in its middle.
            let e = row().key("tip").absolute(s.at[0] * u - 110.0, above).w(220.0).justify_center().unselectable();
            e.child(row().h(24.0).px(8.0).center_y().radius(6.0).fill(k.c.text_strong).child(name))
        });
        // Another key when the look or the number of models changes, so that the state hears of it.
        let mount = self.at.clone();
        let art = whole(el()).key(if still { "still".to_owned() } else { format!("moving{n}") }).a11y_hidden().on_mount(move |s: &mut S, _| {
            let st = mount(s);
            st.still = still;
            st.sparks.resize_with(if still { 0 } else { n }, Spark::default);
        });
        let glow = [RADIUS * 0.55 * u, RADIUS * 0.55 * FLAT * u];
        let glow = whole(el()).key("glow").radial_gradient([MIDDLE[0] / SIZE[0], MIDDLE[1] / SIZE[1]], glow, [(0.0, k.accent.alpha(0.16)), (1.0, k.accent.alpha(0.0))]);
        let art = art.child(glow).child(whole(canvas(self.ground(&spots, u, k))).key("ground")).children(sparks).child(whole(canvas(hub(u, k))).key("hub")).children(tiles).children(tip);
        let seen = self.at.clone();
        let label = if self.fixed { self.label } else { format!("{}. Drag or use the arrow keys to turn it", self.label) };
        let e = el().key(self.key.clone()).size(size[0], size[1]).role("img").label(label).child(art);
        let e = Sight::watch(e, &self.key, move |s: &mut S| &mut seen(s).sight);
        if self.fixed {
            return e;
        }
        let (drag, step, width, half) = (self.at.clone(), self.at.clone(), self.width, 180.0 / n.max(1) as f32);
        ring(e.focusable(true), k, 2.0)
            .radius(k.geometry.card_radius)
            .cursor(if st.grab.is_some() { Cursor::Grabbing } else { Cursor::Grab })
            .on_drag(move |s: &mut S, d, tx| {
                let now = tx.clock();
                drag(s).drag(d, width, now);
            })
            .on_key(move |s: &mut S, ev, _| {
                match ev.key {
                    Key::Left => step(s).step(half),
                    Key::Right => step(s).step(-half),
                    _ => return false,
                }
                true
            })
    }

    /// The track and the beams, which land on the hub's edge.
    fn ground(&self, spots: &[Spot], u: f32, k: &Skin) -> Shape {
        let oval = |r: f32| oval(r, FLAT, u);
        let mut s = Shape::new();
        for r in [RADIUS * 0.2, RADIUS * 0.36] {
            s = s.stroke_with(oval(r), true, 1.0, LineCap::Butt, k.accent.alpha(0.2));
        }
        s = s.fill_path_with(&Path::new().polygon(oval(RADIUS + 22.0)).polygon(oval(RADIUS - 22.0)), FillRule::EvenOdd, k.c.text_strong.alpha(0.05));
        for spot in spots {
            let [a, b, c] = spot.beam(u);
            let point = |t: f32| [0, 1].map(|i| (1.0 - t) * (1.0 - t) * a[i] + 2.0 * t * (1.0 - t) * b[i] + t * t * c[i]);
            for i in 0..24 {
                let (from, to) = (i as f32 / 24.0, (i + 1) as f32 / 24.0);
                let ink = (0.12 + 0.6 * (from + to) / 2.0) * (0.3 + spot.near * 0.7);
                s = s.line(point(from), point(to), 5.0 * u, LineCap::Butt, k.accent.alpha(ink * 0.14)).line(point(from), point(to), 1.4, LineCap::Butt, k.accent.alpha(ink));
            }
        }
        s
    }

    fn tile(&self, s: &Spot, u: f32, k: &Skin) -> El {
        let (scale, m) = (s.scale() * u, &self.models[s.i]);
        let (w, h) = (60.0 * scale, 60.0 * LEAN * scale);
        let (over, i) = (self.at.clone(), s.i);
        // The ground under it is opaque: only the mark and the edge pale, not the beam's end behind.
        let face = tile(k, w, h, 14.0 * scale).child(m.draw(26.0 * scale, m.ink(k)).opacity(0.4 + s.near * 0.6)).key("face");
        let number = self.numbers.then(|| {
            let font = figures(TextStyle::new((12.0 * scale).max(9.0), 500.0).lh(12.0));
            text(format!("{:02}", s.i + 1)).key("number").absolute(w + 4.0 * scale, -4.0).font(font).color(k.c.text_weak.alpha(0.5 + s.near * 0.5))
        });
        let e = el().key(format!("model{i}")).absolute(s.at[0] * u - w / 2.0, s.at[1] * u - h / 2.0).size(w, h).child(face).children(number);
        e.on_hover_change(move |s: &mut S, on, _| {
            let over = &mut over(s).over;
            if on {
                *over = Some(i);
            } else if *over == Some(i) {
                *over = None;
            }
        })
    }
}

/// The hub with its pixel mark. It lies over the beams, as the near one's comes up behind it.
fn hub(u: f32, k: &Skin) -> Shape {
    let oval = |r: f32| oval(r, LEAN, u);
    let mut s = Shape::new().stroke_with(oval(44.0), true, 1.0, LineCap::Butt, k.divider).fill(oval(HUB), k.raised).stroke_with(oval(HUB), true, 1.0, LineCap::Butt, k.divider);
    for (i, on) in [true, false, true, true, true, true, true, false, true].into_iter().enumerate() {
        if on {
            let (x, y) = ((i % 3) as f32 * 7.0 - 9.5, (i / 3) as f32 * 7.0 - 9.5);
            s = s.rounded_rect([(MIDDLE[0] + x) * u, (MIDDLE[1] + y * LEAN) * u, 5.0 * u, 5.0 * LEAN * u], u, k.accent);
        }
    }
    s
}

/// An oval round the middle, `flat` times as tall as it is wide.
fn oval(r: f32, flat: f32, u: f32) -> Vec<[f32; 2]> {
    (0..96).map(|i| (i as f32 / 96.0 * std::f32::consts::TAU).sin_cos()).map(|(sin, cos)| [(MIDDLE[0] + cos * r) * u, (MIDDLE[1] + sin * r * flat) * u]).collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    const MODELS: [Mark; 5] = [Mark::new("Aster"), Mark::new("Birch"), Mark::new("Cedar"), Mark::new("Dahlia"), Mark::new("Elder")];

    #[derive(Default)]
    struct Host {
        orbit: ModelOrbitState,
        still: bool,
        fewer: usize,
        gone: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        if s.gone {
            return col();
        }
        col().child(ModelOrbit::new("o", &MODELS[s.fewer..], &s.orbit, |s: &mut Host| &mut s.orbit).width(480.0).build(&if s.still { still() } else { skin() }))
    }

    fn open(still: bool) -> Window<Host> {
        window(Host { still, ..Host::default() }, view, |s, now, tx| s.orbit.poll(now, tx))
    }

    fn model(w: &Window<Host>, i: usize) -> [f32; 4] {
        let key = format!("model{i}");
        w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&key)).unwrap().rect
    }

    #[test]
    fn the_near_one_is_the_largest_and_tells_its_name_under_the_pointer() {
        let mut w = open(false);
        w.wait(0.1);
        let near = model(&w, 0);
        assert!((1..5).all(|i| model(&w, i)[2] < near[2] && model(&w, i)[1] < near[1]));
        assert!(!w.drawn().contains(&"Aster".to_owned()));
        w.rt.pointer_move(near[0] + 5.0, near[1] + 5.0);
        w.wait(0.1);
        assert!(w.drawn().contains(&"Aster".to_owned()), "{:?}", w.drawn());
    }

    #[test]
    fn a_drag_turns_it_and_the_arrows_turn_it_by_half_a_place() {
        let mut w = open(false);
        w.rt.pointer_move(300.0, 200.0);
        w.rt.pointer_down(300.0, 200.0);
        for i in 1..=10 {
            w.rt.pointer_move(300.0 - 8.0 * i as f32, 200.0);
            w.wait(0.02);
        }
        w.wait(0.2);
        w.rt.pointer_up(220.0, 200.0);
        w.wait(0.5);
        assert!((w.rt.state.orbit.turn - 30.0).abs() < 0.5, "80 of 480 points are a sixth of half a turn: {}", w.rt.state.orbit.turn);
        w.tab_to("Models around a ring, each linked to its middle. Drag or use the arrow keys to turn it");
        w.key(Key::Right);
        w.wait(1.5);
        assert!((w.rt.state.orbit.turn - 354.0).abs() < 1.0, "{}", w.rt.state.orbit.turn);
    }

    #[test]
    fn sparks_run_only_while_loops_are_allowed() {
        let mut w = open(false);
        let mut ran = 0;
        for _ in 0..40 {
            w.wait(0.1);
            ran += w.rt.state.orbit.sparks.iter().filter(|s| s.streak.shows()).count();
        }
        assert!(ran > 20, "{ran}");
        let mut w = open(true);
        w.wait(1.0);
        assert!(w.rt.state.orbit.sparks.is_empty());
        w.tab_to("Models around a ring, each linked to its middle. Drag or use the arrow keys to turn it");
        w.key(Key::Left);
        assert_eq!(w.rt.state.orbit.turn, 36.0, "at once");
    }

    #[test]
    fn models_that_come_later_have_sparks_and_none_run_off_the_page() {
        let mut w = window(Host { fewer: 3, ..Host::default() }, view, |s, now, tx| s.orbit.poll(now, tx));
        w.wait(0.1);
        w.rt.update(|s, _| s.fewer = 0);
        w.wait(0.1);
        assert_eq!(w.rt.state.orbit.sparks.len(), 5);
        w.wait(3.0);
        w.rt.update(|s, _| s.gone = true);
        w.wait(2.2);
        let starts: Vec<f64> = w.rt.state.orbit.sparks.iter().map(|s| s.start).collect();
        w.wait(5.0);
        assert_eq!(w.rt.state.orbit.sparks.iter().map(|s| s.start).collect::<Vec<_>>(), starts, "no new round");
    }

    #[test]
    fn quick_arrow_presses_add_up() {
        let mut w = open(false);
        w.tab_to("Models around a ring, each linked to its middle. Drag or use the arrow keys to turn it");
        w.key(Key::Right);
        w.wait(0.1);
        w.key(Key::Right);
        w.wait(2.0);
        assert!((w.rt.state.orbit.turn - 288.0).abs() < 1.0, "{}", w.rt.state.orbit.turn);
    }
}
