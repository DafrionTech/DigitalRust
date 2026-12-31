//! Cover flow: covers in a row seen in depth. The one in front faces the viewer, the others turn away
//! and stack up on both sides over a faint reflection. Drag or flick the row, scrub it with a
//! trackpad, use the arrow keys, Home and End, or press a cover; it settles on the nearest one.

use super::super::icons::icon;
use super::super::{Lens, Moment, ease, figures, glyph, pressable, says, small, title_font, ui};
use super::stage::{dark, polygon};
use crate::render::Skin;
use rune::{Color, Drag, El, Icon, Key, KeyEvent, LineCap, Phase, Pixels, Shape, Transition, Tx, WheelEvent, canvas, col, el, row, text};
use std::cell::Cell;
use std::rc::Rc;

icon!(EARLIER, "1.7", r#"<path d="M10 3.5 5.5 8l4.5 4.5"/>"#);
icon!(LATER, "1.7", r#"<path d="M6 3.5 10.5 8 6 12.5"/>"#);

/// Covers drawn on each side.
const SEEN: f32 = 7.0;
/// Points of a drag for one cover, at full size.
const PULL: f32 = 110.0;
/// How far the covers at the sides are turned, in degrees.
const TURN: f32 = 50.0;
/// A cover's side at full size; it is drawn smaller where the row is narrow.
const FULL: f32 = 280.0;

/// One cover: what is drawn on it and its caption.
#[derive(Clone, Debug)]
pub struct Cover {
    title: String,
    subtitle: String,
    ground: Color,
    parts: Vec<(Vec<[f32; 2]>, Color)>,
    picture: Option<Pixels>,
}

impl Cover {
    /// A plain cover in one colour.
    pub fn new(title: impl Into<String>, ground: Color) -> Cover {
        Cover { title: title.into(), subtitle: String::new(), ground, parts: Vec::new(), picture: None }
    }

    pub fn subtitle(mut self, words: impl Into<String>) -> Self {
        self.subtitle = words.into();
        self
    }

    /// A shape on the cover through `points`, which run from 0 to 1 across it and down it.
    pub fn part(mut self, points: impl IntoIterator<Item = [f32; 2]>, ink: Color) -> Self {
        self.parts.push((points.into_iter().collect(), ink));
        self
    }

    /// A picture in place of drawn parts. At the sides it is drawn narrower but not slanted.
    pub fn picture(mut self, picture: Pixels) -> Self {
        self.picture = Some(picture);
        self
    }
}

/// Where the row is and where it goes, in covers.
#[derive(Clone, Debug, Default)]
pub struct CoverFlowState {
    count: usize,
    at: f32,
    to: f32,
    speed: f32,
    last: Option<f64>,
    /// Where a drag began, and the last few places it was with their times.
    drag: Option<(f32, Vec<(f32, f64)>)>,
    /// A trackpad's swipe ends when this does, and which way it went.
    scrub: Moment,
    lean: f32,
    /// The caption came from the left.
    back: bool,
    front: usize,
    /// Whether the look it was last drawn in animates.
    moves: Cell<bool>,
}

impl CoverFlowState {
    /// For `count` covers, the middle one in front.
    pub fn new(count: usize) -> CoverFlowState {
        let front = count.saturating_sub(1) / 2;
        CoverFlowState { count, at: front as f32, to: front as f32, front, ..CoverFlowState::default() }
    }

    /// The cover in front.
    pub fn front(&self) -> usize {
        self.front
    }

    /// Brings cover `i` to the front.
    pub fn show(&mut self, i: usize) {
        self.go(i as f32);
    }

    /// Covers were added or taken away.
    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        self.go(self.to);
    }

    fn end(&self) -> f32 {
        self.count.saturating_sub(1) as f32
    }

    fn go(&mut self, to: f32) {
        self.to = to.round().clamp(0.0, self.end());
        if !self.moves.get() {
            (self.at, self.speed) = (self.to, 0.0);
        }
        self.settle();
    }

    /// Which cover is in front now.
    fn settle(&mut self) {
        let front = self.at.clamp(0.0, self.end()).round() as usize;
        if front != self.front {
            (self.back, self.front) = (front < self.front, front);
        }
    }

    /// Moves the row on; the host asks while it is under way.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.scrub.poll(now, tx) {
            self.go(self.to + 0.3 * self.lean);
        }
        if self.drag.is_some() || (self.at == self.to && self.speed == 0.0) {
            self.last = None;
            return false;
        }
        // affectUI's spring, a hair under critical, in steps short enough to stay true.
        const PULLS: f32 = 190.0;
        let damp = 2.0 * PULLS.sqrt() * 0.92;
        let mut left = (now - self.last.unwrap_or(now)).clamp(0.0, 0.05) as f32;
        while left > 0.0 {
            let dt = left.min(1.0 / 120.0);
            self.speed += (PULLS * (self.to - self.at) - damp * self.speed) * dt;
            self.at += self.speed * dt;
            left -= dt;
        }
        self.last = Some(now);
        if (self.to - self.at).abs() < 0.0006 && self.speed.abs() < 0.002 {
            (self.at, self.speed, self.last) = (self.to, 0.0, None);
        } else {
            tx.wake_at(now);
        }
        self.settle();
        true
    }

    /// A drag of `dx` points where one cover is `unit` points.
    fn pull(&mut self, d: &Drag, unit: f32, now: f64) {
        let Some((from, seen)) = &mut self.drag else { return };
        let end = self.count.saturating_sub(1) as f32;
        // Past the ends the row gives way like rubber.
        let free = *from - d.dx / unit;
        self.at = if free < 0.0 { free * 0.3 } else if free > end { end + (free - end) * 0.3 } else { free };
        (self.to, self.speed) = (self.at, 0.0);
        // Moves that arrive in one frame share its clock, so they count as one.
        seen.pop_if(|s| s.1 == now);
        seen.push((d.dx, now));
        if seen.len() > 6 {
            seen.remove(0);
        }
        self.settle();
    }

    /// The drag ended: a flick carries on, by one cover at least; a rest before it is no flick.
    fn release(&mut self, unit: f32, now: f64, cancelled: bool) {
        let Some((from, seen)) = self.drag.take() else { return };
        let speed = match (seen.first(), seen.last()) {
            (Some(a), Some(b)) if b.1 > a.1 && now - b.1 <= 0.08 && !cancelled => -(b.0 - a.0) / (b.1 - a.1) as f32 / unit,
            _ => 0.0,
        };
        let mut to = (self.at + speed * 0.18).round();
        if speed.abs() > 0.8 && to == from.round() {
            to += speed.signum();
        }
        self.speed = speed;
        self.go(to);
    }
}

type Told<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// The row, its caption and its buttons; a builder that ends in [`CoverFlow::build`].
pub struct CoverFlow<'a, S> {
    key: String,
    covers: &'a [Cover],
    state: &'a CoverFlowState,
    at: Lens<S, CoverFlowState>,
    name: String,
    width: f32,
    on_select: Option<Told<S>>,
}

impl<'a, S: 'static> CoverFlow<'a, S> {
    /// `state` is for as many covers as there are here.
    pub fn new(key: impl Into<String>, covers: &'a [Cover], state: &'a CoverFlowState, at: impl Fn(&mut S) -> &mut CoverFlowState + 'static) -> Self {
        CoverFlow { key: key.into(), covers, state, at: Rc::new(at), name: "Cover flow".into(), width: 560.0, on_select: None }
    }

    /// What the row is called for a screen reader; "Cover flow" unless said.
    pub fn name(mut self, words: impl Into<String>) -> Self {
        self.name = words.into();
        self
    }

    /// 560 points unless said. The covers grow with it up to 280 points.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// The cover in front was pressed, or Enter or Space on the row.
    pub fn on_select(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let t = self.state;
        t.moves.set(k.motion.continuous);
        let (n, scale) = (self.covers.len(), (self.width / (FULL * 3.2)).clamp(0.5, 1.0));
        let (side, unit) = (FULL * scale, PULL * scale);
        let (cx, cy) = (self.width / 2.0, side * 0.58);

        // The furthest first, so each nearer cover lies over the one behind it.
        let mut order: Vec<usize> = (0..n).filter(|i| (*i as f32 - t.at).abs() <= SEEN).collect();
        order.sort_by(|a, b| (*b as f32 - t.at).abs().total_cmp(&(*a as f32 - t.at).abs()));
        let seen = |i: usize| Seen::new(i as f32 - t.at, scale, [cx, cy]);
        let covers = order.iter().map(|&i| self.covers[i].draw(k, &seen(i), false).key(format!("cover{i}")));
        // On the floor: a flipped copy that runs out.
        let floor = order.iter().map(|&i| self.covers[i].draw(k, &seen(i), true).key(format!("mirror{i}")));
        let bottom = cy + side / 2.0 * 0.78;
        let mirror = el().key("floor").absolute(0.0, bottom).size(self.width, side * 0.4).layer_opacity(if dark(k) { 0.3 } else { 0.22 }).clip_fade_linear(0.0, 0.0, 0.0, side * 0.36).child(el().absolute(0.0, -bottom).size(self.width, side * 1.4).children(floor));
        let shadows = order.iter().filter(|i| (**i as f32 - t.at).abs() < 3.0).map(|&i| {
            let s = seen(i);
            let ([l, y], [r, _]) = (s.at([-0.4, 0.5]), s.at([0.4, 0.5]));
            el().key(format!("shadow{i}")).absolute(l, y - 5.0).size((r - l).max(1.0), 9.0).radius(4.5).fill(Color::BLACK.alpha(if dark(k) { 0.45 } else { 0.18 } * (1.0 - 0.7 * s.turned))).blur(5.0)
        });
        let view = el().key("view").size(self.width, side * 1.4).clip_fade_linear(self.width * 0.09, 0.0, self.width * 0.09, 0.0).child(mirror).children(shadows).children(covers).a11y_hidden();

        let front = t.front.min(n.saturating_sub(1));
        let place = self.covers.get(front).map(|c| if c.title.is_empty() { format!("{} of {n}", front + 1) } else { format!("{} of {n}: {}", front + 1, c.title) }).unwrap_or_default();
        let row = self.handlers(el().key(self.key.clone()).role("region").role_description("carousel").label(self.name.clone()).a11y_value(place.clone()).focusable(true).radius(12.0), scale, unit, [cx, cy]);
        // The ring is drawn round the cover in front, as the row has no edge of its own.
        let ring = el().key("ring").absolute(cx - side / 2.0, cy - side / 2.0).size(side, side).radius(12.0 * scale).focus_ring_for(self.key.clone(), k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus);
        let row = row.no_focus_ring().child(view).child(ring);
        let foot = (n > 0).then(|| self.foot(k, front, side));
        col().key(format!("{}-flow", self.key)).w(self.width).items_center().child(says(place)).child(row).children(foot)
    }

    /// Drags, presses, swipes and keys on the row.
    fn handlers(&self, e: El, scale: f32, unit: f32, centre: [f32; 2]) -> El {
        let (dragged, swiped, keyed) = (self.at.clone(), self.at.clone(), self.at.clone());
        let (picked, entered) = (self.on_select.clone(), self.on_select.clone());
        e.on_drag(move |s: &mut S, d: &mut Drag, tx| {
            let now = tx.clock();
            let t = dragged(s);
            let far = d.dx.abs() >= 6.0;
            match d.phase {
                Phase::Move if t.drag.is_some() || far => {
                    t.drag.get_or_insert((t.at, Vec::new()));
                    t.pull(d, unit, now);
                }
                Phase::Up if t.drag.is_some() => t.release(unit, now, d.cancelled()),
                // A press: the front one is chosen, another comes to the front.
                Phase::Up if !d.cancelled() => {
                    let hit = (0..t.count).filter(|i| Seen::new(*i as f32 - t.at, scale, centre).holds([d.x, d.y])).min_by(|a, b| (*a as f32 - t.at).abs().total_cmp(&(*b as f32 - t.at).abs()));
                    match (hit, &picked) {
                        (Some(i), Some(f)) if i as f32 == t.to.round() => f(s, i, tx),
                        (Some(i), _) => t.show(i),
                        _ => {}
                    }
                }
                _ => return,
            }
            tx.request_poll();
        })
        .on_wheel(move |s: &mut S, e: WheelEvent, tx| {
            let dx = if e.mods.shift && e.dx == 0.0 { e.dy } else { e.dx };
            // Up and down stays the page's.
            if dx == 0.0 || (dx.abs() <= e.dy.abs() && !e.mods.shift) {
                return false;
            }
            let t = swiped(s);
            t.to = (t.to - dx / (unit * 1.4)).clamp(-0.35, t.end() + 0.35);
            t.lean = -dx.signum();
            t.scrub.start(0.11, tx);
            if !t.moves.get() {
                t.at = t.to;
                t.settle();
            }
            true
        })
        .on_key(move |s: &mut S, e: &KeyEvent, tx| {
            let t = keyed(s);
            // A drag may be past an end.
            let now = t.to.round().clamp(0.0, t.end());
            match &e.key {
                Key::Left => t.go(now - 1.0),
                Key::Right => t.go(now + 1.0),
                Key::Home => t.go(0.0),
                Key::End => t.go(t.end()),
                Key::Enter | Key::Text(_) if t.count > 0 && (e.key == Key::Enter || e.key == Key::Text(" ".into())) => {
                    let Some(f) = &entered else { return false };
                    f(s, now as usize, tx);
                }
                _ => return false,
            }
            tx.request_poll();
            true
        })
    }

    /// The caption between the two buttons, and a mark for each cover.
    fn foot(&self, k: &Skin, front: usize, side: f32) -> El {
        let (n, t, c) = (self.covers.len(), self.state, &self.covers[front]);
        let step = |i: &'static Icon, label: &str, by: f32, off: bool| {
            let at = self.at.clone();
            let e = pressable(el().size(32.0, 32.0).center().radius(16.0).fill(k.raised).border(1.0, k.divider).press_scale(0.92), k, label).child(glyph(i, 14.0, k.c.text_strong));
            if off {
                return e.disabled(true).focusable(false).layer_opacity(0.4);
            }
            e.on_press_tx(move |s: &mut S, tx| {
                let t = at(s);
                t.go(t.to.round() + by);
                tx.request_poll();
            })
        };
        let from = if t.back { -14.0 } else { 14.0 };
        let come = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::offset(from, 4.0).combined(Transition::opacity()), Transition::none()) } else { Transition::none() };
        let words = col().key(format!("caption{front}")).w_full().items_center().transition(come).transition_motion(ease(k, 0.42), ease(k, 0.1));
        let words = words
            .child(text(c.title.clone()).key("title").font(title_font()).color(k.c.text_strong).truncate())
            .children((!c.subtitle.is_empty()).then(|| text(c.subtitle.clone()).key("subtitle").font(ui(400.0)).color(k.c.text_weak).truncate()));
        let caption = col().key("caption").w((self.width - 104.0).min(240.0)).min_h(44.0).justify_center().child(words);
        let line = row().key("line").gap(20.0).center_y().child(step(&EARLIER, "Previous", -1.0, front == 0)).child(caption).child(step(&LATER, "Next", 1.0, front + 1 == n));
        let marks = match n {
            0 | 1 => None,
            2..=15 => Some(row().key("marks").gap(2.0).children(self.covers.iter().enumerate().map(|(i, c)| {
                let (at, on) = (self.at.clone(), i == front);
                let name = if c.title.is_empty() { format!("Show cover {}", i + 1) } else { format!("Show {}", c.title) };
                let mark = el().key("mark").size(if on { 14.0 } else { 5.0 }, 5.0).radius(2.5).fill(if on { k.c.text_strong } else { k.c.text_weak.alpha(0.5) }).frame_motion(ease(k, 0.32));
                let e = el().key(format!("mark{i}")).size(16.0, 16.0).radius(8.0).center().role("button").label(name).child(mark);
                let e = if on { k.held(e).current(rune::Current::True) } else { k.held(e) };
                e.on_press_tx(move |s: &mut S, tx| {
                    at(s).show(i);
                    tx.request_poll();
                })
            }))),
            // More would run past the edge.
            _ => Some(text(format!("{} / {n}", front + 1)).key("count").font(figures(small(400.0))).color(k.c.text_weak).a11y_hidden()),
        };
        // The caption lies where the reflections have run out.
        col().key("foot").gap(12.0).items_center().mt(side * -0.02).child(line).children(marks)
    }
}

/// How a cover `d` places from the front is seen.
struct Seen {
    x: f32,
    depth: f32,
    turn: f32,
    size: f32,
    turned: f32,
    scale: f32,
    centre: [f32; 2],
    d: f32,
}

impl Seen {
    fn new(d: f32, scale: f32, centre: [f32; 2]) -> Seen {
        let (full, turned) = (FULL * scale, d.abs().min(1.0));
        let past = (d.abs() - 1.0).max(0.0);
        Seen {
            x: d.signum() * (turned * full * 0.78 + past * full * 0.27),
            depth: turned * full * 0.7,
            turn: -d.signum() * turned * TURN.to_radians(),
            size: full * (1.0 - turned * 0.08 - past.min(4.0) * 0.015),
            turned,
            scale,
            centre,
            d,
        }
    }

    /// Where a point of the cover is on the stage; the cover runs from -0.5 to 0.5 each way.
    fn at(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        let camera = 1000.0 * self.scale;
        let (sin, cos) = self.turn.sin_cos();
        let near = camera / (camera + self.depth + u * self.size * sin);
        [self.centre[0] + (self.x + u * self.size * cos) * near, self.centre[1] + v * self.size * near]
    }

    fn holds(&self, [x, y]: [f32; 2]) -> bool {
        let ([l, top], [r, high]) = (self.at([-0.5, -0.5]), self.at([0.5, -0.5]));
        if !(l..=r).contains(&x) {
            return false;
        }
        let edge = top + (high - top) * (x - l) / (r - l).max(0.01);
        (edge..=2.0 * self.centre[1] - edge).contains(&y)
    }
}

/// What of `shape` lies on the rounded square of a cover, its corners `r`. Both run from -0.5 to 0.5.
fn on_cover(shape: &[[f32; 2]], r: f32) -> Vec<[f32; 2]> {
    let edge: Vec<_> = rounded(r).collect();
    let mut out = shape.to_vec();
    for (i, &a) in edge.iter().enumerate() {
        let b = edge[(i + 1) % edge.len()];
        // Inside is to the right of an edge that runs clockwise on the screen.
        let inside = |p: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let old = std::mem::take(&mut out);
        for (j, &q) in old.iter().enumerate() {
            let p = old[(j + old.len() - 1) % old.len()];
            let (dp, dq) = (inside(p), inside(q));
            if (dp >= 0.0) != (dq >= 0.0) {
                let t = dp / (dp - dq);
                out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
            if dq >= 0.0 {
                out.push(q);
            }
        }
    }
    out
}

/// The outline of a cover with corners `r`, clockwise.
fn rounded(r: f32) -> impl Iterator<Item = [f32; 2]> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let c = 0.5 - r;
    [(-c, -c, PI), (c, -c, PI * 1.5), (c, c, 0.0), (-c, c, FRAC_PI_2)].into_iter().flat_map(move |(x, y, from)| (0..=5).map(move |n| from + FRAC_PI_2 * n as f32 / 5.0).map(move |a| [x + r * a.cos(), y + r * a.sin()]))
}

impl Cover {
    /// The cover as it is seen, or its reflection. The element is the whole stage.
    fn draw(&self, k: &Skin, s: &Seen, mirrored: bool) -> El {
        // Turned away it goes dim.
        let dim = k.ground.alpha(if dark(k) { 0.5 } else { 0.24 } * s.turned);
        let stage = |e: El| e.absolute(0.0, 0.0).w_full().h_full();
        if let Some(p) = &self.picture {
            let ([l, a], [r, b], base) = (s.at([-0.5, -0.5]), s.at([0.5, -0.5]), s.at([0.0, 0.5])[1]);
            let (top, radius) = ((a + b) / 2.0, 12.0 * s.scale);
            let e = el().absolute(l, if mirrored { base } else { top }).size((r - l).max(1.0), base - top).radius(radius).pixels(p);
            // Rune turns a picture but does not flip it; faint and cut short, that passes for a reflection.
            let e = if mirrored { e.rotate(std::f32::consts::PI) } else { e };
            return stage(el()).child(e.child(stage(el()).radius(radius).fill(dim)));
        }
        // The reflection is the cover once more under its lower edge, upside down.
        let put = |points: &[[f32; 2]]| polygon(points.iter().map(|&[u, v]| s.at([u, if mirrored { 1.0 - v } else { v }])));
        let r = 12.0 / FULL;
        let outline: Vec<_> = rounded(r).collect();
        // The drawing is a little larger than the cover and drifts as the cover goes by.
        let drift = s.d.clamp(-1.5, 1.5) * 0.05;
        let parts = self.parts.iter().map(|(points, ink)| (on_cover(&points.iter().map(|[x, y]| [(x - 0.5 - drift) * 1.16, (y - 0.5) * 1.16]).collect::<Vec<_>>(), r), *ink));
        let mut shape = parts.filter(|(p, _)| p.len() > 2).fold(Shape::new().fill_path(&put(&outline), self.ground), |s, (p, ink)| s.fill_path(&put(&p), ink)).fill_path(&put(&outline), dim);
        // A sheen on the side that faces the light, in steps too faint to tell apart.
        for n in 0..12 {
            let (a, b) = if s.d < 0.0 { (-0.5, -0.05 - 0.0375 * n as f32) } else { (0.05 + 0.0375 * n as f32, 0.5) };
            shape = shape.fill_path(&put(&on_cover(&[[a, -0.5], [b, -0.5], [b, 0.5], [a, 0.5]], r)), Color::WHITE.alpha(0.015 * s.turned));
        }
        stage(canvas(shape.stroke_path(&put(&outline), 1.0, LineCap::Butt, k.c.text_strong.alpha(0.12))))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    struct Host {
        flow: CoverFlowState,
        covers: Vec<Cover>,
        picked: Vec<usize>,
    }

    fn draw(s: &Host, k: &Skin) -> El {
        el().child(CoverFlow::new("flow", &s.covers, &s.flow, |s: &mut Host| &mut s.flow).width(500.0).on_select(|s, i, _| s.picked.push(i)).build(k))
    }

    fn open(n: usize, view: fn(&Host, &mut Cx<Host>) -> El) -> Window<Host> {
        let covers = (0..n).map(|i| Cover::new(format!("Cover {i}"), Color::BLACK).part([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], Color::WHITE)).collect();
        window(Host { flow: CoverFlowState::new(n), covers, picked: Vec::new() }, view, |s, now, tx| s.flow.poll(now, tx))
    }

    /// Presses at `x` and, `seconds` later, lets go at `to`.
    fn drag(w: &mut Window<Host>, x: f32, to: f32, seconds: f64) {
        w.rt.pointer_move(x, 90.0);
        w.rt.pointer_down(x, 90.0);
        for i in 1..=6 {
            w.rt.pointer_move(x + (to - x) * i as f32 / 6.0, 90.0);
            w.wait(seconds / 6.0);
        }
        w.rt.pointer_up(to, 90.0);
        w.wait(0.05);
    }

    #[test]
    fn the_keys_move_the_row_and_choose() {
        let mut w = open(7, |s, _| draw(s, &skin()));
        w.tab_to("Cover flow");
        assert_eq!(w.rt.state.flow.front(), 3);
        w.key(Key::Right);
        w.key(Key::Right);
        w.wait(1.5);
        assert_eq!((w.rt.state.flow.front(), w.rt.state.flow.at), (5, 5.0));
        assert!(w.shows("6 of 7: Cover 5"), "{:?}", w.read());
        w.key(Key::Enter);
        for (key, want) in [(Key::Home, 0), (Key::Left, 0), (Key::End, 6), (Key::Right, 6)] {
            w.key(key);
            w.wait(1.5);
            assert_eq!(w.rt.state.flow.front(), want);
        }
        assert_eq!(w.rt.state.picked, [5]);
    }

    #[test]
    fn a_press_brings_a_cover_to_the_front_and_the_front_one_is_chosen() {
        let mut w = open(7, |s, _| draw(s, &skin()));
        // The cover right of the middle one.
        drag(&mut w, 385.0, 385.0, 0.05);
        w.wait(1.5);
        assert_eq!((w.rt.state.flow.front(), w.rt.state.picked.len()), (4, 0));
        drag(&mut w, 250.0, 250.0, 0.05);
        assert_eq!(w.rt.state.picked, [4]);
        w.press("Previous");
        w.wait(1.5);
        w.press("Show Cover 0");
        w.wait(2.0);
        assert_eq!(w.rt.state.flow.front(), 0);
        w.press("Previous");
        w.wait(0.5);
        assert_eq!((w.rt.state.flow.front(), w.rt.state.flow.at), (0, 0.0), "nothing is before the first");
    }

    #[test]
    fn a_drag_settles_on_the_nearest_and_a_flick_goes_on() {
        let mut w = open(9, |s, _| draw(s, &skin()));
        // 61 points a cover at this width: a slow drag of one and a third.
        drag(&mut w, 300.0, 218.0, 1.5);
        w.wait(1.5);
        assert_eq!(w.rt.state.flow.front(), 5);
        drag(&mut w, 250.0, 238.0, 0.05);
        w.wait(1.5);
        assert!(w.rt.state.flow.front() > 5, "a quick short one moves at least one cover");
        drag(&mut w, 60.0, 480.0, 0.2);
        w.wait(2.0);
        assert_eq!((w.rt.state.flow.front(), w.rt.state.flow.at), (0, 0.0), "it comes back from past the end");
    }

    #[test]
    fn a_look_that_does_not_move_jumps_and_an_empty_row_is_empty() {
        let mut w = open(3, |s, _| draw(s, &still()));
        w.tab_to("Cover flow");
        w.key(Key::Right);
        assert_eq!((w.rt.state.flow.at, w.rt.state.flow.speed), (2.0, 0.0));
        let mut w = open(0, |s, _| draw(s, &skin()));
        w.tab_to("Cover flow");
        w.key(Key::End);
        w.key(Key::Enter);
        w.wait(0.2);
        assert!(w.drawn().is_empty() && w.rt.state.picked.is_empty());
        // One cover has nothing to go to.
        let w = open(1, |s, _| draw(s, &skin()));
        assert!(!w.shows("Show Cover 0") && w.shows("1 of 1: Cover 0"), "{:?}", w.read());
    }

    #[test]
    fn shapes_are_cut_to_the_cover() {
        let whole = on_cover(&[[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]], 0.1);
        assert!(whole.iter().flatten().all(|v| v.abs() <= 0.5001) && whole.iter().all(|p| p[0].abs() + p[1].abs() < 0.96), "{whole:?}");
        assert!(on_cover(&[[0.6, 0.0], [0.9, 0.0], [0.9, 0.3]], 0.1).is_empty());
    }

    #[test]
    fn reduced_motion_jumps() {
        let mut w = open(7, |s, _| {
            let mut look = dionysus_theme::Look::default();
            look.motion.reduced = true;
            draw(s, &Skin::new(look))
        });
        w.tab_to("Cover flow");
        w.key(Key::Right);
        assert_eq!(w.rt.state.flow.at, 4.0);
    }

    #[test]
    fn a_flick_counts_many_moves_a_frame_and_not_a_rest() {
        let mut w = open(9, |s, _| draw(s, &skin()));
        w.rt.pointer_move(300.0, 90.0);
        w.rt.pointer_down(300.0, 90.0);
        for i in 1..=36 {
            w.rt.pointer_move(300.0 - 0.5 * i as f32, 90.0);
            if i % 12 == 0 {
                w.wait(1.0 / 60.0);
            }
        }
        w.rt.pointer_up(282.0, 90.0);
        w.wait(1.5);
        assert!(w.rt.state.flow.front() > 4, "a flick at 720 moves a second");
        let mut w = open(9, |s, _| draw(s, &skin()));
        w.rt.pointer_move(300.0, 90.0);
        w.rt.pointer_down(300.0, 90.0);
        for i in 1..=6 {
            w.rt.pointer_move(300.0 - 20.0 * i as f32, 90.0);
            w.wait(1.0 / 60.0);
        }
        w.wait(1.0);
        w.rt.pointer_up(180.0, 90.0);
        w.wait(1.5);
        assert_eq!(w.rt.state.flow.front(), 6, "two covers of 61 points, then a rest");
    }

    #[test]
    fn enter_past_the_end_chooses_the_last() {
        let mut w = open(3, |s, _| draw(s, &skin()));
        w.tab_to("Cover flow");
        w.rt.pointer_move(480.0, 90.0);
        w.rt.pointer_down(480.0, 90.0);
        w.rt.pointer_move(20.0, 90.0);
        w.wait(0.05);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.picked, [2]);
    }
}
