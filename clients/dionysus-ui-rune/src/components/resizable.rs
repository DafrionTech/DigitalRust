//! Resizable: panes side by side or stacked, with a line between them to drag. Sizes are in percent,
//! so the layout fits any width; each pane can have a smallest and a largest size, and a
//! collapsible one snaps shut past half its smallest. A handle also takes the keys: arrows move it
//! (Shift, twice as far), Home and End go to the limits, Enter folds a pane away and back, and a
//! double press puts it back where it started. rune-kit's `SplitView` is a window's own frame, a
//! sidebar and an inspector in points; this divides any place into any number of panes.

use super::{Ask, Lens, glide, ring};
use crate::render::Skin;
use rune::{Cursor, Direction, El, Key, Orientation, Phase, Spring, Tx, col, el, row};
use std::rc::Rc;

/// One pane's limits, in percent of the whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    start: Option<f32>,
    min: f32,
    max: f32,
    /// Its size when folded, for a pane that folds.
    folded: Option<f32>,
}

impl Pane {
    /// Starts at `percent`.
    pub fn new(percent: f32) -> Pane {
        Pane { start: Some(percent.clamp(0.0, 100.0)), ..Pane::rest() }
    }

    /// Starts with an equal share of what the others leave.
    pub fn rest() -> Pane {
        Pane { start: None, min: 0.0, max: 100.0, folded: None }
    }

    /// The smallest and the largest it gets.
    pub fn between(mut self, min: f32, max: f32) -> Self {
        self.min = min.clamp(0.0, 100.0);
        self.max = max.clamp(self.min, 100.0);
        self
    }

    /// It snaps to `percent` when dragged past half its smallest: 0 hides it, a little more keeps a
    /// rail.
    pub fn folds_to(mut self, percent: f32) -> Self {
        self.folded = Some(percent.clamp(0.0, self.min));
        self
    }
}

/// Close enough to be the same size.
const NEAR: f32 = 0.01;
/// How far an arrow key moves a handle, in percent.
const STEP: f32 = 5.0;

/// The panes' sizes.
#[derive(Clone, Debug)]
pub struct Panes {
    panes: Vec<Pane>,
    sizes: Vec<f32>,
    /// What a folded pane comes back to.
    before: Vec<f32>,
    /// The handle being dragged, and the sizes when it was taken.
    drag: Option<(usize, Vec<f32>)>,
    /// The panes' own length, without the lines, as laid out.
    length: f32,
}

impl Panes {
    /// The sizes are made to add up to 100.
    pub fn new(panes: impl IntoIterator<Item = Pane>) -> Panes {
        let panes: Vec<Pane> = panes.into_iter().collect();
        let given: f32 = panes.iter().filter_map(|p| p.start).sum();
        let open = panes.iter().filter(|p| p.start.is_none()).count().max(1) as f32;
        let sizes: Vec<f32> = panes.iter().map(|p| p.start.unwrap_or((100.0 - given).max(0.0) / open)).collect();
        let total: f32 = sizes.iter().sum();
        let sizes: Vec<f32> = sizes.iter().map(|s| if total > 0.0 { s * 100.0 / total } else { 100.0 / panes.len() as f32 }).collect();
        Panes { before: sizes.clone(), panes, sizes, drag: None, length: 0.0 }
    }

    /// Every pane's size in percent, in order, to be stored and given back to [`Panes::set_sizes`].
    pub fn sizes(&self) -> &[f32] {
        &self.sizes
    }

    /// Brings a stored layout back; one for another number of panes is left alone.
    pub fn set_sizes(&mut self, sizes: &[f32]) {
        let total: f32 = sizes.iter().sum();
        if sizes.len() == self.sizes.len() && total > 0.0 && sizes.iter().all(|s| *s >= 0.0) {
            self.sizes = sizes.iter().map(|s| s * 100.0 / total).collect();
        }
    }

    pub fn is_folded(&self, pane: usize) -> bool {
        self.panes.get(pane).and_then(|p| p.folded).is_some_and(|f| self.sizes[pane] <= f + NEAR)
    }

    /// Moves the handle after pane `at` to `sizes`; whether anything changed.
    fn take(&mut self, sizes: Vec<f32>) -> bool {
        let changed = sizes.iter().zip(&self.sizes).any(|(a, b)| (a - b).abs() >= NEAR);
        if changed {
            self.sizes = sizes;
        }
        changed
    }

    fn step(&mut self, at: usize, delta: f32) -> bool {
        self.take(shift(&self.sizes, &self.panes, at, delta, true))
    }

    /// Folds the pane beside handle `at`, the one before it first, or brings it back.
    fn toggle(&mut self, at: usize) -> bool {
        let Some(side) = [at, at + 1].into_iter().find(|i| self.panes[*i].folded.is_some()) else { return false };
        let (p, size, sign) = (self.panes[side], self.sizes[side], if side == at { 1.0 } else { -1.0 });
        let folded = p.folded.unwrap_or(0.0);
        if self.is_folded(side) {
            return self.step(at, (self.before[side].clamp(p.min, p.max) - size) * sign);
        }
        self.before[side] = size;
        self.take(shift(&self.sizes, &self.panes, at, (folded - size) * sign, false))
    }

    /// Puts the pane before handle `at` back to the size it started with.
    fn reset(&mut self, at: usize) -> bool {
        self.panes[at].start.is_some_and(|start| self.step(at, start - self.sizes[at]))
    }
}

/// The sizes after the line behind pane `at` moves by `delta` percent. The pane it moves away from
/// grows, up to its largest; the panes on the other side give way in turn, each down to its
/// smallest, and the one beside the line folds when it is pushed past half of that. A folded pane
/// opens to its smallest once it is pulled past half of it, and by a key at once.
fn shift(sizes: &[f32], panes: &[Pane], at: usize, delta: f32, by_key: bool) -> Vec<f32> {
    let mut next = sizes.to_vec();
    if delta.abs() < NEAR || at + 1 >= sizes.len() {
        return next;
    }
    let (grows, gives): (usize, Vec<usize>) = if delta > 0.0 { (at, (at + 1..sizes.len()).collect()) } else { (at + 1, (0..=at).rev().collect()) };
    let g = panes[grows];
    let is_folded = |i: usize| panes[i].folded.is_some_and(|f| sizes[i] <= f + NEAR);
    let folded = g.folded.unwrap_or(0.0);
    let opening = is_folded(grows) && g.min > folded;
    let mut want = delta.abs();
    if opening {
        if !by_key && want < (g.min - folded) / 2.0 {
            return next;
        }
        want = want.max(g.min - folded);
    }
    want = want.min(g.max - sizes[grows]);
    let mut taken = 0.0;
    for i in gives.iter().copied() {
        let need = want - taken;
        if need <= NEAR {
            break;
        }
        if is_folded(i) {
            continue;
        }
        let (p, room) = (panes[i], (sizes[i] - panes[i].min).max(0.0));
        if let Some(f) = p.folded.filter(|f| i == gives[0] && need > room + (p.min - f) / 2.0 && sizes[grows] + sizes[i] - f <= g.max + NEAR) {
            taken += sizes[i] - f;
            next[i] = f;
            break;
        }
        next[i] = sizes[i] - room.min(need);
        taken += room.min(need);
    }
    // A folded pane opens to its smallest at least, or not at all.
    if opening && taken < g.min - folded - NEAR {
        return sizes.to_vec();
    }
    next[grows] = sizes[grows] + taken;
    next
}

/// The layout for [`Panes`]. It fills the place it is in.
pub struct Resizable<'a, S> {
    key: String,
    state: &'a Panes,
    at: Lens<S, Panes>,
    stacked: bool,
    grips: bool,
    on_layout: Option<Ask<S>>,
}

impl<'a, S: 'static> Resizable<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a Panes, at: impl Fn(&mut S) -> &mut Panes + 'static) -> Self {
        Resizable { key: key.into(), state, at: Rc::new(at), stacked: false, grips: false, on_layout: None }
    }

    /// One pane under the other.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// A small grip on each line, so that it reads as something to drag.
    pub fn grips(mut self) -> Self {
        self.grips = true;
        self
    }

    /// Called when a person has changed the sizes: at the end of a drag, and after a key.
    pub fn on_layout(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_layout = Some(Rc::new(f));
        self
    }

    /// The panes' content, in order, as many as the state has.
    pub fn build(self, k: &Skin, content: impl IntoIterator<Item = El>) -> El {
        let (n, stacked) = (self.state.panes.len(), self.stacked);
        let at = self.at.clone();
        let mut e = if stacked { col() } else { row().items_stretch() }.key(self.key.clone()).w_full().h_full().min_w(0.0).min_h(0.0).on_layout(move |s: &mut S, [_, _, w, h]| {
            let p = at(s);
            let length = if stacked { h } else { w } - p.panes.len().saturating_sub(1) as f32;
            if (p.length - length).abs() >= 0.5 {
                p.length = length;
            }
        });
        // A drag follows the pointer; a key and a double press glide.
        let motion = if self.state.drag.is_some() { Spring::NONE } else { glide(k) };
        for (i, child) in content.into_iter().take(n).enumerate() {
            let size = self.state.sizes[i];
            let pane = col().key(format!("pane{i}")).grow(size.max(0.0001)).min_w(0.0).min_h(0.0).clip_soft(0.0).motion(motion);
            let pane = if stacked { pane.w_full().h(0.0) } else { pane.w(0.0) };
            // Folded all the way, it is out of the way of Tab and of a screen reader.
            let pane = if size <= NEAR { pane.inert().a11y_hidden() } else { pane };
            e = e.child(pane.child(child));
            if i + 1 < n {
                e = e.child(self.handle(k, i));
            }
        }
        e
    }

    fn handle(&self, k: &Skin, i: usize) -> El {
        let (p, size, stacked) = (self.state.panes[i], self.state.sizes[i], self.stacked);
        let held = self.state.drag.as_ref().is_some_and(|(at, _)| *at == i);
        let (at, told) = (self.at.clone(), self.on_layout.clone());
        // Every way but a drag: change, then tell the host.
        let act = move |s: &mut S, tx: &mut Tx, f: &dyn Fn(&mut Panes) -> bool| {
            if f(at(s))
                && let Some(told) = &told
            {
                told(s, tx);
            }
        };
        let act = Rc::new(act);
        let (keys, steps, limits) = (act.clone(), act.clone(), act.clone());
        let (at, told) = (self.at.clone(), self.on_layout.clone());
        let strip = if stacked { el().pin(Some(0.0), Some(-5.5), Some(0.0), None).h(12.0) } else { el().pin(Some(-5.5), Some(0.0), None, Some(0.0)).w(12.0) };
        let strip = ring(strip, k, -k.geometry.focus_width)
            .key("strip")
            .radius(3.0)
            .center()
            .cursor(if stacked { Cursor::ResizeRow } else { Cursor::ResizeColumn })
            .role("separator")
            .label("Resize")
            .orientation(if stacked { Orientation::Horizontal } else { Orientation::Vertical })
            .controls(format!("pane{i}"))
            .range_value(f64::from(size.round()), f64::from(p.folded.unwrap_or(p.min)), f64::from(p.max))
            .focusable(true)
            .on_step(move |s: &mut S, by, tx| steps(s, tx, &|p| p.step(i, by as f32 * STEP)))
            .on_step_limit(move |s: &mut S, end, tx| limits(s, tx, &|p| p.step(i, if end { p.panes[i].max } else { p.panes[i].min } - p.sizes[i])))
            .on_key(move |s: &mut S, e, tx| {
                let far = if e.mods.shift { STEP * 2.0 } else { STEP };
                // Right to left the first pane is on the right, and left makes it larger.
                let far = if !stacked && tx.key_direction() == Direction::Rtl { -far } else { far };
                let by = match (&e.key, stacked) {
                    (Key::Left, false) | (Key::Up, true) => -far,
                    (Key::Right, false) | (Key::Down, true) => far,
                    (Key::Enter, _) => {
                        keys(s, tx, &|p| p.toggle(i));
                        return true;
                    }
                    _ => return false,
                };
                keys(s, tx, &|p| p.step(i, by));
                true
            })
            .on_drag(move |s: &mut S, d, tx| {
                let p = at(s);
                match d.phase {
                    Phase::Down if d.clicks == 2 => act(s, tx, &|p| p.reset(i)),
                    Phase::Down => p.drag = Some((i, p.sizes.clone())),
                    Phase::Move => {
                        if let Some((_, start)) = &p.drag {
                            let by = if stacked { d.dy } else if d.direction() == Direction::Rtl { -d.dx } else { d.dx } / p.length.max(1.0) * 100.0;
                            let next = shift(start, &p.panes, i, by, false);
                            p.take(next);
                        }
                    }
                    Phase::Up if d.cancelled() => {
                        if let Some((_, start)) = p.drag.take() {
                            p.sizes = start;
                        }
                    }
                    Phase::Up => {
                        if let Some((_, start)) = p.drag.take()
                            && start != p.sizes
                            && let Some(told) = &told
                        {
                            told(s, tx);
                        }
                    }
                }
            });
        let grip = self.grips.then(|| {
            let e = el().key("grip").radius(2.0).fill(if held { k.accent } else { k.c.border_strong }).a11y_hidden();
            if stacked { e.size(24.0, 4.0) } else { e.size(4.0, 24.0) }
        });
        let line = el().key(format!("line{i}")).fill(if held { k.accent } else { k.divider }).raise();
        let line = if stacked { line.h(1.0).w_full() } else { line.w(1.0).self_stretch() };
        line.child(k.interactive_with(strip, super::wash(k), super::wash(k)).children(grip))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, text};

    struct Host {
        panes: Panes,
        told: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let content = (0..s.panes.sizes.len()).map(|i| text(format!("Pane {i}")));
        Resizable::new("r", &s.panes, |s: &mut Host| &mut s.panes).on_layout(|s, _| s.told += 1).build(&skin(), content)
    }

    fn open(panes: Vec<Pane>) -> Window<Host> {
        let mut w = window(Host { panes: Panes::new(panes), told: 0 }, view, |_, _, _| false);
        w.wait(0.1);
        w
    }

    fn sizes(w: &Window<Host>) -> Vec<i32> {
        w.rt.state.panes.sizes.iter().map(|s| s.round() as i32).collect()
    }

    #[test]
    fn sizes_add_up_whatever_they_are_given() {
        assert_eq!(Panes::new([Pane::new(20.0), Pane::rest(), Pane::rest()]).sizes, [20.0, 40.0, 40.0]);
        assert_eq!(Panes::new([Pane::new(80.0), Pane::new(80.0)]).sizes, [50.0, 50.0]);
        assert_eq!(Panes::new([Pane::new(0.0), Pane::new(0.0)]).sizes, [50.0, 50.0]);
        assert!(Panes::new([]).sizes.is_empty());
        let mut p = Panes::new([Pane::rest(), Pane::rest()]);
        p.set_sizes(&[1.0, 2.0, 3.0]);
        assert_eq!(p.sizes, [50.0, 50.0], "a layout for other panes is not taken");
    }

    #[test]
    fn a_push_passes_from_pane_to_pane_and_folds_the_nearest() {
        let panes = [Pane::rest().between(20.0, 60.0), Pane::rest().between(20.0, 100.0).folds_to(4.0), Pane::rest().between(10.0, 100.0)];
        let sizes = [40.0, 30.0, 30.0];
        assert_eq!(shift(&sizes, &panes, 0, 5.0, false), [45.0, 25.0, 30.0]);
        assert_eq!(shift(&sizes, &panes, 0, 15.0, false), [55.0, 20.0, 25.0], "the second is at its smallest, so the third gives");
        assert_eq!(shift(&sizes, &panes, 0, 50.0, false), [60.0, 20.0, 20.0], "no further than the first's largest");
        let wide = [Pane::rest(), panes[1], panes[2]];
        assert_eq!(shift(&sizes, &wide, 0, 19.0, false), [66.0, 4.0, 30.0], "past half its smallest it folds");
        assert_eq!(shift(&[66.0, 4.0, 30.0], &wide, 0, -5.0, false), [66.0, 4.0, 30.0], "it opens past half");
        assert_eq!(shift(&[66.0, 4.0, 30.0], &wide, 0, -9.0, false), [50.0, 20.0, 30.0]);
    }

    #[test]
    fn a_drag_follows_the_pointer_and_a_double_press_undoes_it() {
        let mut w = open(vec![Pane::new(40.0).between(20.0, 80.0), Pane::rest()]);
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Resize")).unwrap().rect;
        let (x, y) = (r[0] + 6.0, 300.0);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.pointer_move(x + 51.9, y);
        w.wait(0.05);
        assert_eq!((sizes(&w), w.rt.state.told), (vec![50, 50], 0));
        w.rt.pointer_up(x + 51.9, y);
        w.wait(1.0);
        assert_eq!(w.rt.state.told, 1);
        w.press("Resize");
        w.press("Resize");
        assert_eq!(sizes(&w), [40, 60]);
    }

    #[test]
    fn the_keys_move_fold_and_bring_back() {
        let mut w = open(vec![Pane::new(30.0).between(20.0, 50.0).folds_to(0.0), Pane::rest()]);
        w.tab_to("Resize");
        w.key(Key::Right);
        assert_eq!(sizes(&w), [35, 65]);
        w.key(Key::End);
        assert_eq!(sizes(&w), [50, 50]);
        w.key(Key::Left);
        w.key(Key::Enter);
        assert_eq!(sizes(&w), [0, 100]);
        w.wait(0.5);
        assert!(!w.read().iter().any(|t| t.contains("Pane 0")), "{:?}", w.read());
        w.key(Key::Enter);
        assert_eq!(sizes(&w), [45, 55]);
        w.key(Key::Home);
        assert_eq!(sizes(&w), [20, 80]);
        assert_eq!(w.rt.state.told, 6);
    }

    #[test]
    fn a_drag_given_up_puts_the_sizes_back() {
        let mut w = open(vec![Pane::new(40.0), Pane::rest()]);
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Resize")).unwrap().rect;
        let (x, y) = (r[0] + 6.0, 300.0);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.pointer_move(x + 100.0, y);
        w.wait(0.05);
        assert_eq!(sizes(&w), [59, 41]);
        w.key(Key::Escape);
        w.rt.pointer_up(x + 100.0, y);
        assert_eq!((sizes(&w), w.rt.state.told), (vec![40, 60], 0));
    }

    #[test]
    fn right_to_left_the_line_still_follows() {
        let view: fn(&Host, &mut Cx<Host>) -> El = |s, cx| super::tests::view(s, cx).dir(Direction::Rtl);
        let mut w = window(Host { panes: Panes::new([Pane::new(40.0), Pane::rest()]), told: 0 }, view, |_, _, _| false);
        w.wait(0.1);
        w.tab_to("Resize");
        w.key(Key::Left);
        assert_eq!(sizes(&w), [45, 55], "the first pane is on the right, so left makes it larger");
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Resize")).unwrap().rect;
        let (x, y) = (r[0] + 6.0, 300.0);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.pointer_move(x - 51.9, y);
        w.wait(0.05);
        assert_eq!(sizes(&w), [55, 45]);
    }
}
