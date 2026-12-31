//! Layer stack: up to five layers seen from above at an angle, beside a list of what they are. The
//! chosen one lifts out of the stack in the accent with a glow under it. It goes through them on its
//! own, rests while the pointer or the keyboard is on it, and stops once somebody has chosen.

use super::super::motion::run::Sight;
use super::super::{Lens, ease, ring, wash};
use super::stage::{arc, dark, paper, polygon, scaled, shade};
use crate::render::Skin;
use rune::{Anim, Color, Curve, Easing, El, LineCap, Orientation, Shape, TextStyle, Tx, canvas, col, el, row, text};
use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

/// What is drawn onto a layer while it is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayerIcon {
    #[default]
    Bolt,
    Database,
    Plug,
    Spark,
    Pulse,
}

impl LayerIcon {
    /// affectUI's drawings, already laid onto the layer's slope.
    fn path(self) -> &'static str {
        match self {
            LayerIcon::Bolt => "M119.0 46.0L91.2 47.9L100.2 52.4L87.5 57.2L115.2 55.4L106.2 50.9Z",
            LayerIcon::Database => "M123.5 52.8C121.0 54.0 114.3 52.6 108.5 49.8C102.7 46.9 100.0 43.5 102.5 42.2C105.0 41.0 111.7 42.4 117.5 45.2C123.3 48.1 126.0 51.5 123.5 52.8M102.5 42.2L84.5 51.2C82.0 52.5 84.7 55.8 90.5 58.8C96.3 61.7 103.0 63.0 105.5 61.8L123.5 52.8M93.5 46.8C91.0 48.0 93.7 51.3 99.5 54.2C105.3 57.2 112.0 58.5 114.5 57.2",
            LayerIcon::Plug => "M113.0 43.0L105.5 46.8M122.0 47.5L114.5 51.2M101.8 44.9L118.2 53.1L113.8 55.4C109.2 57.7 101.8 57.7 97.2 55.4C92.7 53.1 92.7 49.4 97.2 47.1ZM97.2 55.4L90.5 58.8",
            LayerIcon::Spark => "M117.5 45.2C111.5 49.1 111.5 51.9 117.5 55.8C109.7 52.8 104.3 52.8 96.5 55.8C102.5 51.9 102.5 49.1 96.5 45.2C104.3 48.2 109.7 48.2 117.5 45.2ZM108.5 59.5C106.5 60.8 106.5 61.7 108.5 63.0C106.0 62.0 104.1 62.0 101.6 63.0C103.5 61.7 103.5 60.8 101.6 59.5C104.1 60.5 106.0 60.5 108.5 59.5Z",
            LayerIcon::Pulse => "M90.5 45.2L96.5 48.2L109.2 45.6L98.8 58.4L111.5 55.8L117.5 58.8",
        }
    }
}

/// One layer and its line in the list.
#[derive(Clone, Debug)]
pub struct Layer {
    title: String,
    hint: String,
    icon: LayerIcon,
}

impl Layer {
    pub fn new(title: impl Into<String>, icon: LayerIcon) -> Layer {
        Layer { title: title.into(), hint: String::new(), icon }
    }

    /// A quiet word at the line's end.
    pub fn hint(mut self, words: impl Into<String>) -> Self {
        self.hint = words.into();
        self
    }
}

/// The layers, top first, and which is chosen.
#[derive(Clone, Debug)]
pub struct LayerStackState {
    layers: Vec<Layer>,
    chosen: usize,
    every: f64,
    /// Somebody chose, so it no longer moves on its own.
    settled: bool,
    pointed: bool,
    focused: bool,
    due: Option<f64>,
    /// Whether the look it was last drawn in allows loops.
    loops: Cell<bool>,
    sight: Sight,
}

impl LayerStackState {
    /// The first five of `layers` are drawn.
    pub fn new(layers: impl IntoIterator<Item = Layer>) -> LayerStackState {
        LayerStackState { layers: layers.into_iter().take(5).collect(), chosen: 0, every: 2.6, settled: false, pointed: false, focused: false, due: None, loops: Cell::new(false), sight: Sight::default() }
    }

    /// Seconds it stays on each layer, 2.6 unless said.
    pub fn every(mut self, seconds: f64) -> Self {
        self.every = seconds.max(0.5);
        self
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// Chooses a layer, after which it stays there.
    pub fn choose(&mut self, i: usize) {
        (self.chosen, self.settled) = (i.min(self.layers.len().saturating_sub(1)), true);
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.sight.on(now, tx) || self.settled || self.pointed || self.focused || self.layers.len() < 2 || !self.loops.get() {
            self.due = None;
            return false;
        }
        let due = *self.due.get_or_insert(now + self.every);
        let next = now >= due;
        if next {
            self.chosen = (self.chosen + 1) % self.layers.len();
            self.due = Some(now + self.every);
            tx.animated();
        }
        tx.wake_at(self.due.unwrap_or(now));
        next
    }
}

type Pick<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// The drawing and its list; a builder that ends in [`LayerStack::build`].
pub struct LayerStack<'a, S> {
    key: String,
    state: &'a LayerStackState,
    at: Lens<S, LayerStackState>,
    name: String,
    width: f32,
    on_change: Option<Pick<S>>,
}

/// A layer's side before it is laid on its slope, and how thick it is.
const SIDE: f32 = 104.0;
const THICK: f32 = 9.0;
const ROW: f32 = 52.0;

impl<'a, S: 'static> LayerStack<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a LayerStackState, at: impl Fn(&mut S) -> &mut LayerStackState + 'static) -> Self {
        LayerStack { key: key.into(), state, at: Rc::new(at), name: "Layers".into(), width: 520.0, on_change: None }
    }

    /// What the list is called for a screen reader; "Layers" unless said.
    pub fn name(mut self, words: impl Into<String>) -> Self {
        self.name = words.into();
        self
    }

    /// 520 points unless said, and two thirds as high.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// Somebody chose another layer.
    pub fn on_change(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (t, last) = (self.state, self.state.layers.len().saturating_sub(1));
        t.loops.set(k.motion.continuous);
        let turn = |seconds: f32| -> Anim { if k.motion.overlay > 0.0 { Curve::tween(seconds, Easing::cubic(0.65, 0.0, 0.25, 1.0)).into() } else { Anim::INSTANT } };
        // Gaps open below and above the chosen layer. Nothing is below the last one, so it stays.
        let y = |i: usize| 109.0 + 26.0 * i as f32 - if i < t.chosen { 58.0 } else if i == t.chosen && i < last { 34.0 } else { 0.0 };
        let layers = t.layers.iter().enumerate().rev().map(|(i, l)| layer(k, l.icon, i == t.chosen, i < t.chosen).key(format!("layer{i}")).offset(0.0, y(i)).offset_motion(turn(0.56)));
        let stack = el().key("stack").absolute(64.0, 0.0).size(208.0, 400.0).a11y_hidden().children(layers);

        let n = t.layers.len();
        let pill = (n > 0).then(|| el().key("pill").absolute(8.0, 8.0).size(232.0, ROW).radius(12.0).fill(paper(k)).border(1.0, k.divider).box_shadow(shade(k, 1.0)).offset(0.0, ROW * t.chosen as f32).offset_motion(turn(0.46)).a11y_hidden());
        let rows = t.layers.iter().enumerate().map(|(i, l)| {
            let (on, at, told) = (i == t.chosen, self.at.clone(), self.on_change.clone());
            let e = row().key(format!("{}-{i}", self.key)).role("tab").label(l.title.clone()).description(l.hint.clone()).position_in_set(i + 1, n).focusable(true).focus_selected(on).press_on_return();
            let e = ring(k.held(e).w_full().h(ROW).px(14.0).gap(10.0).center_y().justify_between().radius(12.0), k, -k.geometry.focus_width);
            let e = e.on_press_tx(move |s: &mut S, tx| {
                let t = at(s);
                let other = t.chosen != i;
                t.choose(i);
                if let (true, Some(f)) = (other, &told) {
                    f(s, i, tx);
                }
            });
            // The title comes first: the hint gives way.
            let title = text(l.title.clone()).key("title").font(TextStyle::new(14.0, 500.0).lh(20.0)).color(if on { k.link } else { k.c.text_strong }).truncate().shrink().min_w(0.0);
            let hint = (!l.hint.is_empty()).then(|| text(l.hint.clone()).key("hint").font(TextStyle::new(12.0, 400.0).lh(16.0)).color(k.c.text_weak).truncate().max_w(72.0));
            e.child(title.a11y_hidden()).children(hint.map(El::a11y_hidden))
        });
        let height = ROW * n as f32 + 16.0;
        let list = col().key("list").absolute(326.0, 200.0 - height / 2.0).size(248.0, height).padding(8.0).radius(18.0).fill(wash(k)).role("tablist").orientation(Orientation::Vertical).label(self.name).focus_group();

        let (pointed, focused, seen) = (self.at.clone(), self.at.clone(), self.at.clone());
        let e = scaled([600.0, 400.0], self.width, [stack, list.children(pill).children(rows)])
            .key(self.key.clone())
            .on_hover_change(move |s: &mut S, over, tx| {
                pointed(s).pointed = over;
                tx.request_poll();
            })
            .on_focus_within_change(move |s: &mut S, on, tx| {
                focused(s).focused = on;
                tx.request_poll();
            });
        Sight::watch(e, &self.key, move |s: &mut S| &mut seen(s).sight)
    }
}

/// One layer: its rim, its face, and over them both in the accent while it is chosen.
fn layer(k: &Skin, icon: LayerIcon, on: bool, above: bool) -> El {
    // A square with round corners, laid on the slope.
    let square = |down: f32| {
        let r = 9.0;
        let corners = [(r, r, PI), (SIDE - r, r, PI * 1.5), (SIDE - r, SIDE - r, 0.0), (r, SIDE - r, FRAC_PI_2)];
        corners.into_iter().flat_map(move |(x, y, from)| arc([x, y], r, from, from + FRAC_PI_2)).map(move |[x, y]| [x - y + SIDE, (x + y) / 2.0 + down]).collect::<Vec<_>>()
    };
    let (rim, face) = (square(THICK), square(0.0));
    let sheet = |shape: Shape, key: &str, shown: f32, seconds: f32| canvas(shape).key(key.to_owned()).absolute(0.0, 0.0).size(208.0, SIDE + THICK).opacity(shown).opacity_motion(ease(k, seconds));
    let draw = |fill: [Color; 2], edge: Color, width: f32| Shape::new().fill_path(&polygon(rim.iter().copied()), fill[0]).stroke_with(rim.clone(), true, 1.0, LineCap::Butt, if width > 1.0 { fill[0] } else { edge }).fill_path(&polygon(face.iter().copied()), fill[1]).stroke_with(face.clone(), true, width, LineCap::Butt, edge);
    let edge = k.divider.mix(k.c.text_strong, 0.04);
    let glass = if dark(k) { k.c.text_strong.alpha(0.05) } else { paper(k).alpha(0.7) };
    let quiet = draw([k.raised.mix(k.c.text_strong, if dark(k) { 0.007 } else { 0.05 }), glass], edge, 1.0);
    let lit = draw([k.accent.mix(Color::BLACK, 0.25), paper(k).mix(k.accent, if dark(k) { 0.12 } else { 0.14 })], k.accent, 1.6);
    let mark = Shape::new().stroke_svg(icon.path(), 1.9, LineCap::Round, k.accent);
    let glow = el().key("glow").absolute(34.0, 55.0).size(140.0, 48.0).radius(24.0).fill(k.accent.alpha(0.34)).blur(14.0).opacity(if on { 1.0 } else { 0.0 }).opacity_motion(ease(k, 0.42));
    let shown = if on { 1.0 } else { 0.0 };
    el().absolute(0.0, 0.0).size(208.0, SIDE + THICK).child(glow).child(sheet(quiet, "quiet", if above { 0.55 } else { 1.0 }, 0.36)).child(sheet(lit, "lit", shown, 0.36)).child(sheet(mark, "mark", shown, 0.3))
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        stack: LayerStackState,
        told: Vec<usize>,
        gone: bool,
    }

    fn build(s: &Host, k: &Skin) -> El {
        if s.gone {
            return el();
        }
        el().child(LayerStack::new("stack", &s.stack, |s: &mut Host| &mut s.stack).on_change(|s, i, _| s.told.push(i)).build(k))
    }

    fn open(names: &[&str], view: fn(&Host, &mut Cx<Host>) -> El) -> Window<Host> {
        let layers = names.iter().map(|n| Layer::new(*n, LayerIcon::Bolt).hint("Hint"));
        window(Host { stack: LayerStackState::new(layers).every(1.0), told: Vec::new(), gone: false }, view, |s, now, tx| s.stack.poll(now, tx))
    }

    #[test]
    fn it_goes_through_the_layers_until_somebody_chooses() {
        let mut w = open(&["Sources", "Model", "Views"], |s, _| build(s, &skin()));
        w.wait(1.1);
        assert_eq!(w.rt.state.stack.chosen(), 1);
        w.wait(2.0);
        assert_eq!(w.rt.state.stack.chosen(), 0, "it starts over after the last");
        w.press("Views");
        w.rt.pointer_move(515.0, 690.0);
        w.wait(3.0);
        assert_eq!((w.rt.state.stack.chosen(), w.rt.state.told.clone()), (2, vec![2]));
    }

    #[test]
    fn it_rests_under_the_pointer() {
        let mut w = open(&["Sources", "Model"], |s, _| build(s, &skin()));
        w.rt.pointer_move(100.0, 100.0);
        w.wait(3.0);
        assert_eq!(w.rt.state.stack.chosen(), 0);
        w.rt.pointer_move(515.0, 690.0);
        w.wait(1.1);
        assert_eq!(w.rt.state.stack.chosen(), 1);
    }

    #[test]
    fn the_arrow_keys_choose_and_wrap() {
        let mut w = open(&["Sources", "Model", "Views"], |s, _| build(s, &still()));
        w.tab_to("Sources");
        w.key(Key::Down);
        assert_eq!((w.focused().as_str(), w.rt.state.stack.chosen()), ("Model", 1));
        w.key(Key::Up);
        w.key(Key::Up);
        assert_eq!((w.focused().as_str(), w.rt.state.stack.chosen(), w.rt.state.told.clone()), ("Views", 2, vec![1, 0, 2]));
    }

    #[test]
    fn a_still_look_never_moves_and_no_layers_draw_nothing() {
        let mut w = open(&["Sources", "Model"], |s, _| build(s, &still()));
        w.wait(2.5);
        assert_eq!(w.rt.state.stack.chosen(), 0);
        assert!(open(&[], |s, _| build(s, &skin())).drawn().is_empty());
    }

    #[test]
    fn it_waits_off_the_page() {
        let mut w = open(&["Sources", "Model"], |s, _| build(s, &skin()));
        w.wait(0.5);
        w.rt.update(|s, _| s.gone = true);
        w.wait(5.0);
        assert_eq!(w.rt.state.stack.due, None);
    }
}
