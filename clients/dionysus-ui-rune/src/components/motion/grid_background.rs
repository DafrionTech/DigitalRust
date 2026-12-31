//! Grid background: a fine line grid behind content. It drifts by one cell at a time and fades out
//! towards the edges; the first time it is seen, a circle growing from the middle uncovers it. With
//! no loops allowed it stands still.

use super::super::{EASE, Lens};
use crate::render::Skin;
use rune::{Beat, Color, Easing, El, LoopSpec, Sequence, Shape, col, el};
use std::rc::Rc;

/// Which way the grid drifts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drift {
    Up,
    Down,
    Left,
    Right,
    /// From the top right to the bottom left.
    #[default]
    Diagonal,
}

impl Drift {
    fn step(self) -> [f32; 2] {
        match self {
            Drift::Up => [0.0, -1.0],
            Drift::Down => [0.0, 1.0],
            Drift::Left => [-1.0, 0.0],
            Drift::Right => [1.0, 0.0],
            Drift::Diagonal => [-1.0, 1.0],
        }
    }
}

/// What the grid has to know of its place: how large it is, and whether it was seen yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridState {
    size: [f32; 2],
    seen: bool,
}

/// The grid with content on it, as wide as its place and as tall as the content.
pub struct GridBackground<'a, S> {
    key: String,
    state: &'a GridState,
    at: Lens<S, GridState>,
    cell: f32,
    ink: Option<Color>,
    seconds: f64,
    drift: Drift,
    reveal: bool,
    fade: f32,
    ground: Option<Color>,
    content: Option<El>,
}

impl<'a, S: 'static> GridBackground<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a GridState, at: impl Fn(&mut S) -> &mut GridState + 'static) -> Self {
        GridBackground { key: key.into(), state, at: Rc::new(at), cell: 48.0, ink: None, seconds: 3.0, drift: Drift::default(), reveal: true, fade: 0.7, ground: None, content: None }
    }

    /// A cell's side, 48 points unless said and at least 4.
    pub fn cell(mut self, points: f32) -> Self {
        self.cell = points.max(4.0);
        self
    }

    /// The lines' colour; a faint shade of the text's unless said.
    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = Some(ink);
        self
    }

    /// Seconds the grid takes for one cell, 3 unless said; at 0 it stands still.
    pub fn seconds(mut self, seconds: f64) -> Self {
        self.seconds = seconds;
        self
    }

    pub fn drift(mut self, drift: Drift) -> Self {
        self.drift = drift;
        self
    }

    /// The grid is simply there, without the growing circle.
    pub fn at_once(mut self) -> Self {
        self.reveal = false;
        self
    }

    /// Where the lines have faded away, as a share of the way to the corners: 0.7 unless said.
    pub fn fade(mut self, share: f32) -> Self {
        self.fade = share.max(0.21);
        self
    }

    /// The colour it stands on, which it is filled with; a panel's unless said.
    pub fn on(mut self, ground: Color) -> Self {
        self.ground = Some(ground);
        self
    }

    pub fn content(mut self, content: El) -> Self {
        self.content = Some(content);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let ground = self.ground.unwrap_or(k.surface);
        let (sized, seen) = (self.at.clone(), self.at.clone());
        let e = col().key(self.key.clone()).w_full().fill(ground).clip_soft(0.0);
        // It is told of every move too, as the page scrolls; only a new size matters.
        let e = e.on_layout_tx(move |s: &mut S, [_, _, w, h], tx| if std::mem::replace(&mut sized(s).size, [w, h]) == [w, h] { tx.live_only() }).on_visible(move |s: &mut S, on, _| seen(s).seen |= on);
        let art = (self.state.size[0] > 0.0).then(|| self.art(k, ground));
        e.children(art).child(col().key("content").w_full().children(self.content))
    }

    fn art(&self, k: &Skin, ground: Color) -> El {
        let [w, h] = self.state.size;
        let (c, ink, clear) = (self.cell, self.ink.unwrap_or(k.c.text_strong.alpha(0.1)), ground.alpha(0.0));
        // One cell larger on every side, so that a shift by one cell repeats without a seam.
        let (wide, tall) = (w + 2.0 * c, h + 2.0 * c);
        let mut lines = Shape::new();
        for i in 0..=(wide / c) as usize {
            lines = lines.rect([i as f32 * c, 0.0, 1.0, tall], ink);
        }
        for i in 0..=(tall / c) as usize {
            lines = lines.rect([0.0, i as f32 * c, wide, 1.0], ink);
        }
        let grid = el().key("lines").absolute(-c, -c).size(wide, tall).shape(lines);
        let grid = if k.motion.continuous && self.seconds > 0.0 {
            let [x, y] = self.drift.step();
            grid.looping(LoopSpec::slide(self.seconds, [0.0, 0.0], [x * c / wide, y * c / tall]).easing(Easing::LINEAR))
        } else {
            grid
        };
        // The ground, clear in the middle, lies over the lines: the fade stands still while they drift.
        let corner = std::f32::consts::FRAC_1_SQRT_2;
        let edge = el().key("edge").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radial_gradient([0.5, 0.5], [w * corner, h * corner], [(0.2, clear), (self.fade, ground)]);
        let cover = (self.reveal && k.motion.overlay > 0.0).then(|| {
            if !self.state.seen {
                return el().key("cover").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(ground);
            }
            // A sheet with a round hole, which grows with it until it is past the corners.
            const OPEN: &[Beat] = &[Beat::new(0.0).scale(0.125), Beat::new(1.6).scale(1.0).easing(EASE)];
            let (side, hole) = (8.0 * w.max(h), (w / 2.0).hypot(h / 2.0));
            let e = el().key("opening").absolute((w - side) / 2.0, (h - side) / 2.0).size(side, side);
            e.radial_gradient([0.5, 0.5], hole * 1.12, [(1.0 / 1.12, clear), (1.0, ground)]).sequence(Sequence::new(OPEN))
        });
        el().key("art").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).a11y_hidden().child(grid).child(edge).children(cover)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, text};

    #[derive(Default)]
    struct Host {
        grid: GridState,
        still: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = if s.still { still() } else { skin() };
        col().w_full().child(GridBackground::new("grid", &s.grid, |s: &mut Host| &mut s.grid).content(col().h(300.0).child(text("Words on it"))).build(&k))
    }

    fn part(w: &Window<Host>, key: &str) -> Option<[f32; 4]> {
        w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect)
    }

    #[test]
    fn it_drifts_within_one_cell_and_always_covers_its_place() {
        let mut w = window(Host::default(), view, |_, _, _| false);
        w.wait(0.1);
        let mut seen = Vec::new();
        for _ in 0..14 {
            w.wait(0.25);
            let [x, y, wide, tall] = part(&w, "lines").expect("the lines");
            assert!(x <= 0.0 && y <= 0.0 && x + wide >= 520.0 && y + tall >= 300.0, "{:?}", [x, y, wide, tall]);
            seen.push(x);
        }
        assert!(seen.windows(2).any(|p| p[0] - p[1] > 2.0), "it moves to the left: {seen:?}");
        assert!(seen.windows(2).any(|p| p[1] > p[0]), "and starts over: {seen:?}");
        assert_eq!(w.read(), ["Label Words on it"], "the art is not read out");
    }

    #[test]
    fn it_is_uncovered_once_seen_and_stands_still_when_nothing_may_move() {
        let mut w = window(Host::default(), view, |_, _, _| false);
        w.wait(0.1);
        let small = part(&w, "opening").expect("it opens as soon as it is seen")[2];
        w.wait(1.7);
        assert!(part(&w, "opening").unwrap()[2] > small * 2.0);
        let mut w = window(Host { still: true, ..Host::default() }, view, |_, _, _| false);
        w.wait(0.1);
        let before = part(&w, "lines").unwrap();
        w.wait(0.7);
        assert_eq!(part(&w, "lines").unwrap(), before);
        assert!(part(&w, "opening").is_none() && part(&w, "cover").is_none());
    }
}
