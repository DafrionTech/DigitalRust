//! What the two clouds share: a cloud with two eyes that floats, looks around and blinks, follows
//! the pointer with its eyes, and gives a bounce and a wink when pressed.

use super::super::Lens;
use super::super::motion::run::Sight;
use super::stage::{picture, polygon};
use crate::render::Skin;
use rune::{Anim, Area, Beat, Color, Curve, Easing, El, FillRule, PointerEvent, Sequence, Shadow, Shape, Spring, Tx, canvas, el};
use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// The colour of the sky a cloud hangs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sky {
    /// The look's accent.
    #[default]
    Accent,
    /// The look's warm tones, red to amber.
    Warm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Glance,
    Blink,
    Open,
    Relax,
    Wink,
    Unwink,
}

/// Where a cloud looks and what it does next.
#[derive(Clone, Debug)]
pub struct CloudState {
    /// From -1 to 1 each way.
    look: [f32; 2],
    shut: bool,
    winks: bool,
    squeezed: bool,
    /// The pointer is over it, and its eyes are on the pointer.
    followed: bool,
    next: Vec<(f64, Step)>,
    alive: bool,
    /// Chooses glances and pauses; the same row of them each time.
    dice: u32,
    /// Whether the look it was last drawn in allows loops.
    loops: Cell<bool>,
    sight: Sight,
}

impl Default for CloudState {
    fn default() -> CloudState {
        CloudState { look: [0.0; 2], shut: false, winks: false, squeezed: false, followed: false, next: Vec::new(), alive: false, dice: 7, loops: Cell::new(false), sight: Sight::default() }
    }
}

impl CloudState {
    /// A number from 0 to 1.
    fn roll(&mut self) -> f32 {
        self.dice = self.dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.dice >> 16) as f32 / 65_536.0
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.sight.on(now, tx) || !self.loops.get() {
            self.alive = false;
            self.next.retain(|(_, s)| !matches!(s, Step::Glance | Step::Blink));
        } else if !self.alive {
            self.alive = true;
            self.next.extend([(now + 1.2, Step::Glance), (now + 1.8, Step::Blink)]);
        }
        let due: Vec<Step> = self.next.iter().filter(|(at, _)| *at <= now).map(|(_, s)| *s).collect();
        self.next.retain(|(at, _)| *at > now);
        for step in &due {
            self.take(*step, now);
        }
        if let Some(at) = self.next.iter().map(|(at, _)| *at).reduce(f64::min) {
            tx.wake_at(at);
        }
        if !due.is_empty() {
            tx.animated();
        }
        !due.is_empty()
    }

    fn take(&mut self, step: Step, now: f64) {
        /// Straight, left, right, up to the side and down to the side.
        const GLANCES: [[f32; 2]; 6] = [[0.0, 0.0], [-1.0, 0.05], [1.0, -0.05], [0.0, 0.0], [0.65, -0.55], [-0.7, 0.35]];
        match step {
            Step::Glance => {
                let glance = GLANCES[(self.roll() * 6.0) as usize % 6];
                if !self.followed {
                    self.look = glance;
                }
                let pause = f64::from(1.4 + self.roll() * 2.2);
                self.next.push((now + pause, Step::Glance));
            }
            Step::Blink => {
                self.shut = true;
                self.next.push((now + 0.08, Step::Open));
                // One in four is a double blink.
                let pause = if self.roll() < 0.25 { 0.26 } else { 2.4 + self.roll() * 3.0 };
                self.next.push((now + f64::from(pause), Step::Blink));
            }
            Step::Open => self.shut = false,
            Step::Relax => self.squeezed = false,
            Step::Wink => {
                self.winks = true;
                self.next.push((now + 0.17, Step::Unwink));
            }
            Step::Unwink => self.winks = false,
        }
    }

    fn press(&mut self, now: f64, tx: &mut Tx) {
        self.squeezed = true;
        self.next.retain(|(_, s)| !matches!(s, Step::Relax | Step::Wink));
        self.next.extend([(now + 0.06, Step::Relax), (now + 0.12, Step::Wink)]);
        tx.request_poll();
    }
}

/// The round parts the cloud is made of: centre and radius.
const PUFFS: [[f32; 3]; 5] = [[115.0, 93.0, 43.0], [163.0, 111.0, 39.0], [156.0, 155.0, 31.0], [107.0, 155.0, 35.0], [72.0, 126.0, 34.0]];
const CENTRE: [f32; 2] = [118.0, 124.0];

/// The outline of the puffs melted into one, as points around [`CENTRE`].
static OUTLINE: LazyLock<Vec<[f32; 2]>> = LazyLock::new(|| {
    // How far a point is outside, the joints between puffs filled in as a blur would.
    let outside = |p: [f32; 2]| {
        let core = ((p[0] - 120.0).abs() - 40.0).max((p[1] - 132.5).abs() - 32.5);
        PUFFS.iter().map(|[x, y, r]| (p[0] - x).hypot(p[1] - y) - r).fold(core, |a, b| {
            let t = (9.0 - (a - b).abs()).max(0.0) / 9.0;
            a.min(b) - t * t * 9.0 / 4.0
        })
    };
    (0..120)
        .map(|i| {
            let (sin, cos) = (i as f32 / 120.0 * TAU).sin_cos();
            let at = |r: f32| [CENTRE[0] + r * cos, CENTRE[1] + r * sin];
            let edge = (0..400).map(|n| 100.0 - n as f32 * 0.25).find(|r| outside(at(*r)) < 0.0);
            at(edge.unwrap_or(0.0))
        })
        .collect()
});

/// The cloud's outline cut into triangles, once, since that is what costs.
static CLOUD: LazyLock<Area> = LazyLock::new(|| Area::new(&polygon(OUTLINE.iter().copied()), FillRule::NonZero));

/// How one cloud is painted.
pub(super) struct Paint {
    pub(super) halo: Color,
    pub(super) edge: Color,
    /// The cloud's colour at its edge.
    pub(super) rim: Color,
    /// The colour inside it: a smaller cloud, drawn towards this point, how small, and how blurred.
    pub(super) inside: ([f32; 2], f32, f32),
    /// The colour in there, and in its middle.
    pub(super) body: [Color; 2],
    pub(super) shine: f32,
    pub(super) eyes: [Color; 2],
    pub(super) eye_shade: Color,
}

/// `c` with `by` times the light, which keeps its hue where a mix with white would grey it.
fn brighter(c: Color, by: f32) -> Color {
    let up = |v: f32| (v * by + 0.02 * (by - 1.0)).min(1.0);
    Color { r: up(c.r), g: up(c.g), b: up(c.b), a: c.a }
}

/// The sky's colours, top and bottom.
pub(super) fn sky(k: &Skin, sky: Sky) -> [Color; 2] {
    let [top, bottom] = match sky {
        Sky::Accent => [k.accent, k.accent],
        Sky::Warm => [k.c.danger.fg, k.c.warning.fg],
    };
    // A dark look's tones are light ones, and a light look's dark ones.
    if top.luminance() > 0.25 { [top.mix(Color::BLACK, 0.62), bottom.mix(Color::BLACK, 0.12)] } else { [brighter(top, 1.2), brighter(bottom, 2.6)] }
}

/// A cloud in its sky; what each of the two items builds with its own [`Paint`].
pub(super) struct Cloud<'a, S> {
    pub(super) key: String,
    pub(super) state: &'a CloudState,
    pub(super) at: Lens<S, CloudState>,
    pub(super) sky: Sky,
    pub(super) background: bool,
    pub(super) follow: bool,
    pub(super) label: String,
    pub(super) width: f32,
}

impl<'a, S: 'static> Cloud<'a, S> {
    pub(super) fn new(key: String, state: &'a CloudState, at: Lens<S, CloudState>, sky: Sky, label: &str) -> Self {
        Cloud { key, state, at, sky, background: true, follow: true, label: label.into(), width: 320.0 }
    }

    pub(super) fn build(self, k: &Skin, paint: Paint) -> El {
        /// Up and down and a breath, once in 5.7 seconds, and the shadow under it.
        const FLOAT: &[Beat] = &[Beat::new(0.0).translate(0.0, 5.0).scale(0.994), Beat::new(2.85).translate(0.0, -5.0).scale(1.006), Beat::new(5.7).translate(0.0, 5.0).scale(0.994)];
        const SHADOW: &[Beat] = &[Beat::new(0.0), Beat::new(2.85).scale(0.88).opacity(0.7), Beat::new(5.7)];
        self.state.loops.set(k.motion.continuous);
        let (t, moves) = (self.state, k.motion.overlay > 0.0);
        let anim = |a: Anim| if moves { a } else { Anim::INSTANT };
        let run = |e: El, beats: &'static [Beat]| if k.motion.continuous { e.sequence(Sequence::new(beats).repeating()) } else { e };
        let ([lx, ly], turn) = (t.look, anim(Spring::new(0.75, 0.22).into()));
        let (sx, sy) = if t.squeezed { (1.09, 0.89) } else { (1.0, 1.0) };
        let bounce = anim(if t.squeezed { Curve::tween(0.06, Easing::EASE_OUT).into() } else { Spring::new(0.42, 0.7).into() });
        // The cloud stands on its lower edge while it is pressed flat. `by` draws it smaller, towards `to`.
        let shape = |key: &str, ink: Color, to: [f32; 2], by: f32| {
            let (x, y) = (to[0] * (1.0 - by), to[1] * (1.0 - by));
            let e = canvas(Shape::new().fill_area(&CLOUD, ink).view_box(240.0, 240.0)).key(key.to_owned());
            e.absolute(120.0 + (x - 120.0) * sx, 180.0 + (y - 180.0) * sy).size(240.0 * by * sx, 240.0 * by * sy).frame_motion(bounce)
        };
        let whole = |key: &str, ink: Color| shape(key, ink, CENTRE, 1.0);
        let (to, by, blur) = paint.inside;
        let inside = shape("inside", paint.body[0], to, by).blur(blur);
        let heart = el().key("heart").absolute(76.0, 84.0).size(88.0, 72.0).radius(36.0).fill(paint.body[1]).blur(16.0);
        let shine = el().key("shine").absolute(74.0, 64.0).size(68.0, 28.0).radius(14.0).fill(Color::WHITE.alpha(paint.shine)).blur(8.0).offset(-lx * 7.0, -ly * 3.0).offset_motion(turn);
        let eye = |i: usize, x: f32, shut: bool| {
            let h = if shut { 3.5 } else { 31.0 };
            let e = el().key(format!("eye{i}")).absolute(x, 121.5 - h / 2.0).size(18.0, h).radius(9.0).gradient(paint.eyes[0], paint.eyes[1]).frame_motion(anim(Curve::tween(0.08, Easing::EASE_IN_OUT).into()));
            e.box_shadow(Shadow { y: 2.5, blur: 6.0, color: paint.eye_shade, inset: true, ..Shadow::default() }).box_shadow(Shadow { spread: 1.0, blur: 3.0, color: paint.eye_shade.alpha(0.12), ..Shadow::default() })
        };
        let eyes = el().key("eyes").absolute(0.0, 0.0).size(240.0, 240.0).offset(lx * 12.0, ly * 7.0 + 59.0 * (1.0 - sy)).offset_motion(if t.squeezed { bounce } else { turn });
        let eyes = eyes.child(eye(0, 96.5, t.shut)).child(eye(1, 127.5, t.shut || t.winks));

        let turned = el().key("turned").absolute(0.0, 0.0).size(240.0, 240.0).offset(lx * 4.0, ly * 2.0).offset_motion(turn).rotate((lx * 2.5).to_radians()).rotate_motion(turn);
        let turned = turned.child(whole("halo", paint.halo).blur(9.0)).child(whole("edge", paint.edge).blur(1.6)).child(whole("body", paint.rim)).child(inside).child(heart).child(shine).child(eyes);
        let floats = run(el().key("floats").absolute(0.0, 0.0).size(240.0, 240.0).origin(0.5, 0.75), FLOAT).child(turned);
        let [top, bottom] = sky(k, self.sky);
        let ground = if self.background { top.mix(Color::BLACK, 0.5) } else { top };
        let shadow = run(el().key("shadow").absolute(66.0, 203.0).size(108.0, 14.0).radius(7.0).fill(ground.alpha(0.46)).blur(6.0), SHADOW);
        let back = self.background.then(|| {
            let light = bottom.mix(Color::WHITE, 0.35);
            let patch = el().absolute(0.0, 0.0).size(240.0, 240.0).radius(k.geometry.card_radius).radial_gradient([0.62, 0.42], [144.0, 132.0], [(0.0, light.alpha(0.5)), (0.7, light.alpha(0.0))]);
            el().key("sky").absolute(0.0, 0.0).size(240.0, 240.0).radius(k.geometry.card_radius).linear_gradient(PI, [(0.0, top), (1.0, bottom)]).child(patch)
        });

        let (pressed, moved, left, seen, follow) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at, self.follow);
        let art = el().key("art").absolute(0.0, 0.0).size(240.0, 240.0).children(back).child(shadow).child(floats);
        let art = art
            .on_press_tx(move |s: &mut S, tx| {
                let now = tx.clock();
                pressed(s).press(now, tx);
            })
            .on_pointer_move_local(move |s: &mut S, at: PointerEvent, _| {
                if follow {
                    let t = moved(s);
                    let to = |v: f32| ((v / 240.0 - 0.5) * 2.4).clamp(-1.0, 1.0);
                    (t.followed, t.look) = (true, [to(at.x), to(at.y)]);
                }
            })
            .on_hover_change(move |s: &mut S, over, _| {
                if !over {
                    let t = left(s);
                    (t.followed, t.look) = (false, [0.0; 2]);
                }
            });
        Sight::watch(picture(&self.key, &self.label, [240.0, 240.0], self.width, [art]), &self.key, move |s: &mut S| &mut seen(s).sight)
    }
}

/// The six things both clouds can be told.
macro_rules! cloud {
    ($name:ident, $sky:expr, $label:literal, $paint:ident) => {
        impl<'a, S: 'static> $name<'a, S> {
            pub fn new(key: impl Into<String>, state: &'a CloudState, at: impl Fn(&mut S) -> &mut CloudState + 'static) -> Self {
                $name { cloud: Cloud::new(key.into(), state, std::rc::Rc::new(at), $sky, $label) }
            }

            /// The colour of its sky.
            pub fn sky(mut self, sky: Sky) -> Self {
                self.cloud.sky = sky;
                self
            }

            /// The cloud alone, on whatever is behind it.
            pub fn bare(mut self) -> Self {
                self.cloud.background = false;
                self
            }

            /// Whether its eyes follow the pointer; they do unless said.
            pub fn follow_pointer(mut self, on: bool) -> Self {
                self.cloud.follow = on;
                self
            }

            /// What a screen reader says of the picture.
            pub fn label(mut self, words: impl Into<String>) -> Self {
                self.cloud.label = words.into();
                self
            }

            /// 320 points unless said, and as high.
            pub fn width(mut self, points: f32) -> Self {
                self.cloud.width = points;
                self
            }

            pub fn build(self, k: &Skin) -> El {
                let paint = $paint(k, &self.cloud);
                self.cloud.build(k, paint)
            }
        }
    };
}
pub(super) use cloud;

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::super::{FrostCloud, GlowCloud};
    use super::*;
    use rune::Cx;

    fn open(view: fn(&CloudState, &mut Cx<CloudState>) -> El) -> Window<CloudState> {
        window(CloudState::default(), view, |s, now, tx| s.poll(now, tx))
    }

    #[test]
    fn the_outline_is_one_cloud_around_its_eyes() {
        let r: Vec<f32> = OUTLINE.iter().map(|p| (p[0] - CENTRE[0]).hypot(p[1] - CENTRE[1])).collect();
        assert!(r.iter().all(|r| (45.0..90.0).contains(r)), "{r:?}");
        let jump = (0..r.len()).map(|i| (r[i] - r[(i + 1) % r.len()]).abs()).fold(0.0, f32::max);
        assert!(jump < 6.0, "no step in the outline: {jump}");
    }

    #[test]
    fn it_looks_around_and_blinks_on_its_own() {
        let mut w = open(|s, _| el().child(FrostCloud::new("cloud", s, |s: &mut CloudState| s).build(&skin())));
        let (mut looks, mut blinks, mut was) = (Vec::new(), 0, false);
        for _ in 0..900 {
            w.wait(1.0 / 60.0);
            let t = &w.rt.state;
            if looks.last() != Some(&t.look) {
                looks.push(t.look);
            }
            blinks += usize::from(t.shut && !was);
            was = t.shut;
        }
        assert!(looks.len() > 2 && blinks > 2, "{looks:?}, {blinks} blinks in 15 s");
    }

    #[test]
    fn its_eyes_follow_the_pointer_and_a_press_makes_it_wink() {
        let mut w = open(|s, _| el().child(GlowCloud::new("cloud", s, |s: &mut CloudState| s).build(&still())));
        w.wait(8.0);
        assert_eq!((w.rt.state.look, w.rt.state.next.len()), ([0.0; 2], 0), "a still look has nothing to do");
        w.rt.pointer_move(300.0, 160.0);
        w.wait(0.05);
        assert_eq!(w.rt.state.look, [1.0, 0.0]);
        w.rt.pointer_down(300.0, 160.0);
        w.rt.pointer_up(300.0, 160.0);
        w.wait(0.15);
        assert!(w.rt.state.winks && !w.rt.state.squeezed);
        w.wait(0.3);
        assert!(!w.rt.state.winks);
        w.rt.pointer_move(500.0, 600.0);
        w.wait(0.05);
        assert_eq!(w.rt.state.look, [0.0; 2]);
    }

    #[test]
    fn it_does_nothing_off_the_page() {
        let mut w = window((CloudState::default(), false), |s, _| if s.1 { el() } else { el().child(FrostCloud::new("cloud", &s.0, |s: &mut (CloudState, bool)| &mut s.0).build(&skin())) }, |s, now, tx| s.0.poll(now, tx));
        w.wait(2.0);
        w.rt.update(|s, _| s.1 = true);
        w.wait(2.2);
        assert!(w.rt.state.0.next.is_empty(), "{:?}", w.rt.state.0.next);
    }
}
