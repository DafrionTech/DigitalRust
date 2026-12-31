//! Tab overload: three browser windows, one over the other, full of placeholder content, running off
//! to the right and below. One is lit; the pointer on another takes the light there.

use super::super::skeleton::Skeleton;
use super::super::{Lens, ease};
use super::stage::{Over, arc, band_at, glow, paper, picture, tinted};
use crate::render::Skin;
use rune::{El, canvas, el};
use std::rc::Rc;

/// Where each window's corner is.
const WINDOWS: [[f32; 2]; 3] = [[30.0, 68.0], [125.0, 56.0], [220.0, 44.0]];
const SIZE: [f32; 2] = [360.0, 240.0];

/// The drawing; a builder that ends in [`TabOverload::build`].
pub struct TabOverload<S> {
    key: String,
    over: Over,
    at: Lens<S, Over>,
    label: String,
    width: f32,
}

impl<S: 'static> TabOverload<S> {
    pub fn new(key: impl Into<String>, over: &Over, at: impl Fn(&mut S) -> &mut Over + 'static) -> Self {
        TabOverload { key: key.into(), over: *over, at: Rc::new(at), label: "Three overlapping browser windows full of placeholder content".into(), width: SIZE[0] }
    }

    /// What a screen reader says of the picture.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    /// 360 points unless said, and two thirds as high.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let lit = self.over.0.unwrap_or(2);
        let shown = |e: El, on: bool, rest: f32| e.opacity(if on { 1.0 } else { rest }).opacity_motion(ease(k, 0.3));
        let windows = WINDOWS.iter().enumerate().flat_map(|(i, &[x, y])| {
            let light = el().key(format!("light{i}")).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]);
            let light = light.child(glow(k, [x + 70.0, y + 8.0, 90.0, 14.0], 12.0, 0.4).key("top")).child(glow(k, [x + 8.0, y + 96.0, 14.0, 90.0], 12.0, 0.3).key("side"));
            // The frame reaches past the picture's edges, as a window that is too large would.
            let page = el().key("page").absolute(4.0, 24.0).size(372.0, 272.0).radius(5.0).fill(paper(k)).border(0.7, k.divider);
            let frame = el().key(format!("window{i}")).absolute(x, y).size(380.0, 300.0).radius(6.0).fill(k.chrome).border(0.7, k.divider).children((0..3).map(|n| dot(n, k.divider))).child(page);
            let content = el().key(format!("content{i}")).absolute(x, y).size(1.0, 1.0).children(blocks(k));
            [shown(light, i == lit, 0.0), Over::part(frame, i, self.at.clone()), shown(content, i == lit, 0.35)]
        });
        let outlines = WINDOWS.iter().enumerate().map(|(i, &[x, y])| {
            let far = if i == 2 { SIZE[0] } else { x + 95.0 };
            let mut line: Vec<_> = (0..=20).map(|n| [x, SIZE[1] - (SIZE[1] - y - 6.0) * n as f32 / 20.0]).collect();
            line.extend(arc([x + 6.0, y + 6.0], 6.0, std::f32::consts::PI, std::f32::consts::PI * 1.5));
            line.extend((1..=20).map(|n| [x + 6.0 + (far - x - 6.0) * n as f32 / 20.0, y]));
            let outline = tinted(&line, 1.0, |[px, py]| band_at(k, 0.5 + (px - x) / 200.0 - (py - y) / 390.0));
            let e = el().key(format!("lit{i}")).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]).child(canvas(outline).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]));
            shown(e.children((0..3).map(|n| dot(n, band_at(k, n as f32 / 2.0)).offset(x, y))), i == lit, 0.0).hover_passes_below()
        });
        let art = el().key("windows").absolute(0.0, 0.0).size(SIZE[0], SIZE[1]).clip_fade_linear(0.0, 0.0, SIZE[0] * 0.3, SIZE[1] * 0.3).children(windows).children(outlines);
        picture(&self.key, &self.label, SIZE, self.width, [art])
    }
}

/// Window button `n`.
fn dot(n: usize, ink: rune::Color) -> El {
    el().key(format!("dot{n}")).absolute(11.0 + 10.0 * n as f32, 11.0).size(6.0, 6.0).radius(3.0).fill(ink)
}

/// A picture and lines of text, still to come.
fn blocks(k: &Skin) -> impl Iterator<Item = El> {
    const BLOCKS: [[f32; 4]; 7] = [[12.0, 36.0, 30.0, 30.0], [52.0, 38.0, 100.0, 6.0], [52.0, 46.0, 100.0, 6.0], [52.0, 54.0, 35.0, 6.0], [12.0, 72.0, 140.0, 6.0], [12.0, 80.0, 140.0, 6.0], [12.0, 88.0, 55.0, 6.0]];
    BLOCKS.into_iter().enumerate().map(|(n, [x, y, w, h])| Skeleton::new().size(w, h).radius(if h > 20.0 { 4.0 } else { 2.0 }).build(k).key(format!("block{n}")).absolute(x, y))
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, still, window};
    use super::*;
    use rune::Cx;

    fn lit(w: &Window<Over>) -> Vec<bool> {
        (0..3).map(|i| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("lit{i}"))).unwrap().opacity > 0.9).collect()
    }

    #[test]
    fn the_light_goes_to_the_window_under_the_pointer_and_back_to_the_front_one() {
        let view: fn(&Over, &mut Cx<Over>) -> El = |o, _| el().child(TabOverload::new("tabs", o, |o: &mut Over| o).build(&still()));
        let mut w = window(Over::default(), view, |_, _, _| false);
        assert_eq!(lit(&w), [false, false, true]);
        for (x, want) in [(60.0, [true, false, false]), (160.0, [false, true, false]), (260.0, [false, false, true])] {
            w.rt.pointer_move(x, 120.0);
            w.wait(0.4);
            assert_eq!(lit(&w), want, "pointer at {x}");
        }
        w.rt.pointer_move(60.0, 120.0);
        w.wait(0.4);
        w.rt.pointer_move(5.0, 5.0);
        w.wait(0.4);
        assert_eq!(lit(&w), [false, false, true]);
    }
}
