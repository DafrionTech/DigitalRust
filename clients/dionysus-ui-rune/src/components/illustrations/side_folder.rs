//! Side folder: a folder on its side with three documents looking out from behind a frosted front
//! pocket. Under the pointer the pocket swings forward and each document slides out on its own.

use super::super::Lens;
use super::stage::{Over, below, dark, picture, polygon};
use crate::render::Skin;
use rune::{Anim, Color, Curve, Easing, El, LineCap, Shadow, Shape, canvas_with, el};
use std::rc::Rc;

/// The front pocket, 380 by 520: each corner as the point its curve bends to and where it ends. The
/// upper part is narrower, a tab stands out of its edge below.
const POCKET: [([f32; 2], [f32; 2]); 8] = [
    ([330.0, 0.0], [330.0, 40.0]),
    ([330.0, 338.0], [344.0, 348.0]),
    ([364.0, 362.0], [364.0, 362.0]),
    ([380.0, 372.0], [380.0, 396.0]),
    ([380.0, 520.0], [340.0, 520.0]),
    ([0.0, 520.0], [0.0, 480.0]),
    ([0.0, 0.0], [40.0, 0.0]),
    ([290.0, 0.0], [290.0, 0.0]),
];
/// Where each corner above begins.
const FROM: [[f32; 2]; 8] = [[290.0, 0.0], [330.0, 318.0], [344.0, 348.0], [364.0, 362.0], [380.0, 480.0], [40.0, 520.0], [0.0, 40.0], [40.0, 0.0]];

/// How much wider the pocket's element is once open. Its width carries how far it has swung.
const SWUNG: f32 = 20.0;

/// The pocket's outline swung `t` of the way on its left edge, as a camera 1144 units away sees it.
fn pocket(t: f32) -> Vec<[f32; 2]> {
    const CAMERA: [f32; 3] = [176.0, 260.0, 1144.0];
    let (sin, cos) = (t * 12f32.to_radians()).sin_cos();
    let see = |[x, y]: [f32; 2]| {
        let near = CAMERA[2] / (CAMERA[2] - 13.2 * t - x * sin);
        [CAMERA[0] + (x * cos - CAMERA[0]) * near, CAMERA[1] + (y - CAMERA[1]) * near]
    };
    let corner = |(from, (bend, to)): ([f32; 2], ([f32; 2], [f32; 2]))| {
        // A straight corner is its end alone.
        (if bend == to { 12 } else { 0 }..=12).map(|n| n as f32 / 12.0).map(move |t| [0, 1].map(|i| (1.0 - t) * (1.0 - t) * from[i] + 2.0 * (1.0 - t) * t * bend[i] + t * t * to[i]))
    };
    let mut line: Vec<_> = FROM.into_iter().zip(POCKET).flat_map(corner).map(see).collect();
    line.dedup();
    line
}

/// The drawing; a builder that ends in [`SideFolder::build`].
pub struct SideFolder<S> {
    key: String,
    over: Over,
    at: Lens<S, Over>,
    label: String,
    width: f32,
}

impl<S: 'static> SideFolder<S> {
    pub fn new(key: impl Into<String>, over: &Over, at: impl Fn(&mut S) -> &mut Over + 'static) -> Self {
        SideFolder { key: key.into(), over: *over, at: Rc::new(at), label: "Folder on its side, with three documents peeking out behind a frosted front pocket".into(), width: 360.0 }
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
        /// Where a document lies and how it is turned, at rest and drawn out.
        const DOCUMENTS: [[[f32; 3]; 2]; 3] = [[[83.0, 43.0, 3.0], [100.0, 35.0, 6.0]], [[78.0, 68.0, 4.0], [93.0, 75.0, 7.0]], [[73.0, 56.0, -2.0], [95.0, 54.0, 0.0]]];
        let open = self.over != Over(None);
        let settle = |seconds: f32| -> Anim { if k.motion.control > 0.0 { Curve::tween(seconds, Easing::cubic(0.2, 0.85, 0.25, 1.0)).into() } else { Anim::INSTANT } };
        let ink = k.accent;
        let cast = |y: f32, blur: f32, a: f32| Shadow { y, blur, color: Color::BLACK.mix(ink, 0.3).alpha(a), ..Shadow::default() };
        let back = el().key("back").absolute(0.0, 18.0).size(440.0, 486.0).radius(36.0).fill(ink.mix(k.raised, 0.12));
        let back = back.box_shadow(cast(24.0, 56.0, 0.28)).box_shadow(cast(8.0, 24.0, 0.16)).box_shadow(Shadow { y: 3.0, blur: 8.0, color: Color::WHITE.alpha(0.5), inset: true, ..Shadow::default() });
        let documents = DOCUMENTS.iter().enumerate().map(|(i, pose)| {
            let [x, y, turn] = pose[usize::from(open)];
            document(k).key(format!("document{i}")).offset(x, y).offset_motion(settle(0.55)).rotate(turn.to_radians()).rotate_motion(settle(0.55))
        });
        let documents = el().key("documents").absolute(0.0, 0.0).size(440.0, 520.0).origin(0.0, 0.0).scale(1.15).children(documents);
        // Rune blurs what lies behind a rectangle, so the frost is two of them, the wide part and the
        // tab, under the pocket's own outline.
        let frost = |x: f32, y: f32, w: f32, h: f32, corners: [f32; 4]| el().key(format!("frost{y}")).absolute(x, y).size(w, h).corners(corners).backdrop_blur(18.0);
        let (light, deep) = (ink.mix(Color::WHITE, 0.35), Color::BLACK);
        let front = canvas_with(move |[w, _], _| {
            let line = pocket((w - 380.0) / SWUNG);
            let foot = (0..16).fold(Shape::new().fill_path(&polygon(line.iter().copied()), light.alpha(0.5)), |s, n| s.fill(below(&line, 390.0 + 8.0 * n as f32), deep.alpha(0.012)));
            foot.stroke_with(line, true, 3.0, LineCap::Butt, Color::WHITE.alpha(0.3))
        });
        let front = front.key("front").absolute(0.0, 0.0).size(if open { 380.0 + SWUNG } else { 380.0 }, 520.0).frame_motion(settle(0.6));
        let folder = el().key("folder").absolute(374.5, 136.5).size(440.0, 520.0).scale(if open { 1.03 } else { 1.0 }).scale_motion(settle(0.6));
        let folder = Over::part(folder, 0, self.at.clone()).children([back, documents, frost(0.0, 0.0, 330.0, 520.0, [40.0, 40.0, 0.0, 40.0]), frost(330.0, 366.0, 50.0, 154.0, [0.0, 16.0, 40.0, 0.0]), front]);
        picture(&self.key, &self.label, [1189.0, 793.0], self.width, [folder])
    }
}

fn document(k: &Skin) -> El {
    let (sheet, ink) = if dark(k) { (k.c.text_strong, k.ground) } else { (k.raised, k.c.text_strong) };
    let lines = [78.0, 180.0, 140.0, 175.0, 126.0, 168.0, 110.0].into_iter().enumerate().map(|(i, w)| el().key(format!("line{i}")).absolute(30.0, 87.0 + 28.0 * i as f32).size(w, 9.0).radius(4.5).fill(ink.alpha(0.14)));
    let e = el().absolute(0.0, 0.0).size(280.0, 350.0).radius(19.4).fill(sheet).border(1.2, ink.alpha(0.14)).gradient(sheet.alpha(0.0), k.accent.alpha(0.1));
    e.box_shadow(Shadow { y: 3.0, blur: 8.0, color: Color::BLACK.alpha(0.2), ..Shadow::default() }).children(lines)
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, still, window};
    use super::*;
    use rune::Cx;

    #[test]
    fn the_open_pocket_comes_nearer_at_its_free_edge() {
        let (shut, open) = (pocket(0.0), pocket(1.0));
        let extent = |line: &[[f32; 2]]| {
            let right = line.iter().map(|p| p[0]).fold(0.0, f32::max);
            let low = |x: std::ops::Range<f32>| line.iter().filter(|p| x.contains(&p[0])).map(|p| p[1]).fold(0.0, f32::max);
            (right, low(-10.0..60.0), low(330.0..500.0))
        };
        assert_eq!(extent(&shut), (380.0, 520.0, 520.0));
        let (right, hinge, free) = extent(&open);
        assert!(right > 384.0 && free > hinge + 10.0, "{:?}", extent(&open));
    }

    #[test]
    fn the_pointer_opens_the_folder() {
        let view: fn(&Over, &mut Cx<Over>) -> El = |o, _| el().child(SideFolder::new("folder", o, |o: &mut Over| o).build(&still()));
        let mut w = window(Over::default(), view, |_, _, _| false);
        let first = |w: &Window<Over>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("document0")).unwrap().rect;
        let rest = first(&w);
        w.rt.pointer_move(180.0, 120.0);
        w.wait(0.7);
        assert!(first(&w)[0] > rest[0], "a document slides out: {:?} from {rest:?}", first(&w));
        w.rt.pointer_move(20.0, 20.0);
        w.wait(0.7);
        assert_eq!((w.rt.state, first(&w)), (Over(None), rest), "beside the folder is not on it");
    }
}
