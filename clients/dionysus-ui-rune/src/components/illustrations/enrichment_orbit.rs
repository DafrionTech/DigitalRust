//! Enrichment orbit: a mark on a tile inside two rings. A comet runs round each ring, one against
//! the other, and three small data nodes travel round the outer one, upright all the way.

use super::super::glyph;
use super::super::icons::icon;
use super::mark::{Mark, tile};
use crate::render::Skin;
use rune::{Beat, Color, Easing, El, Icon, LineCap, Sequence, Shape, canvas, el};
use std::f32::consts::TAU;

icon!(DATA, r#"<ellipse cx="8" cy="4" rx="5" ry="2"/><path d="M3 4v8c0 1.1 2.2 2 5 2s5-.9 5-2V4M3 8c0 1.1 2.2 2 5 2s5-.9 5-2"/>"#);

/// Seconds of the nodes' orbit, and of a comet's.
const ORBIT: f64 = 22.0;
const COMET: f64 = 7.0;
/// Round and back. A loop's own rotation turns an icon and not what is in an element, so these are poses.
const ROUND: &[Beat] = &[Beat::new(0.0), Beat::new(ORBIT).rotate(TAU).easing(Easing::LINEAR)];
const COMET_ROUND: &[Beat] = &[Beat::new(0.0), Beat::new(COMET).rotate(TAU).easing(Easing::LINEAR)];
const UPRIGHT: &[Beat] = &[Beat::new(0.0), Beat::new(ORBIT).rotate(-TAU).easing(Easing::LINEAR)];
const COMET_BACK: &[Beat] = &[Beat::new(0.0), Beat::new(COMET).rotate(-TAU).easing(Easing::LINEAR)];

/// The drawing, 4 by 3; a builder that ends in [`EnrichmentOrbit::build`].
pub struct EnrichmentOrbit {
    center: Mark,
    width: f32,
    label: String,
}

impl EnrichmentOrbit {
    pub fn new(center: Mark) -> EnrichmentOrbit {
        let label = format!("{} with data travelling around it", center.name());
        EnrichmentOrbit { center, width: 320.0, label }
    }

    /// 320 points unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// What the drawing shows, for a screen reader.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let u = self.width / 320.0;
        let (w, h) = (320.0 * u, 240.0 * u);
        let (side, outer, inner) = (194.0 * u, 80.0 * u, 56.0 * u);
        let turns = k.motion.continuous;
        // Everything that turns lies in one square round the middle.
        let square = |key: &str| el().key(key).absolute((w - side) / 2.0, (h - side) / 2.0).size(side, side);
        let middle = side / 2.0;
        let ring = |s: Shape, r: f32, ink: Color| s.stroke_with(round(middle, r, 0.0, TAU, 96), true, 1.2, LineCap::Butt, ink);
        let rings = square("rings").child(canvas(ring(ring(Shape::new(), inner, k.divider.alpha(k.divider.a * 0.5)), outer, k.divider)).size(side, side));
        // The comet's own colours, fading out at both ends.
        let inks = [k.c.danger.fg, k.link, k.accent];
        let comet = |r: f32, half: f32| {
            let mut s = Shape::new();
            let points = round(middle, r, -TAU / 4.0 - half, half * 2.0, 40);
            for (i, p) in points.windows(2).enumerate() {
                let t = (i as f32 + 0.5) / 40.0;
                let ink = if t < 0.5 { inks[0].mix(inks[1], t * 2.0) } else { inks[1].mix(inks[2], t * 2.0 - 1.0) };
                s = s.line(p[0], p[1], 1.8, LineCap::Butt, ink.alpha((t.min(1.0 - t) / 0.22).min(1.0) * 0.9));
            }
            canvas(s).size(side, side)
        };
        let (out, back) = (square("comet").child(comet(outer, 0.61)), square("comet-back").child(comet(inner, 0.785)));
        let (out, back) = if turns { (turning(out, COMET_ROUND), turning(back, COMET_BACK)) } else { (out, back) };
        let nodes = (0..3).map(|i| {
            let (sin, cos) = (i as f32 / 3.0 * TAU - TAU / 4.0).sin_cos();
            let d = 34.0 * u;
            let node = tile(k, d, d, d / 2.0).key(format!("node{i}")).absolute(middle + cos * outer - d / 2.0, middle + sin * outer - d / 2.0).child(glyph(&DATA, 15.0 * u, k.c.text_weak));
            if turns { turning(node, UPRIGHT) } else { node }
        });
        let orbit = square("orbit").children(nodes);
        let orbit = if turns { turning(orbit, ROUND) } else { orbit };
        let t = 52.0 * u;
        let center = tile(k, t, t, 12.0 * u).key("center").absolute((w - t) / 2.0, (h - t) / 2.0).child(self.center.draw(26.0 * u, self.center.ink(k)));
        let art = el().key("art").size(w, h).a11y_hidden().child(rings).child(out).child(back).child(center).child(orbit);
        el().size(w, h).role("img").label(self.label).child(art)
    }
}

fn turning(e: El, beats: &'static [Beat]) -> El {
    e.sequence(Sequence::new(beats).repeating())
}

/// `n` steps along the circle of radius `r` round `[middle, middle]`, from `from` over `sweep` radians.
fn round(middle: f32, r: f32, from: f32, sweep: f32, n: usize) -> Vec<[f32; 2]> {
    (0..=n).map(|i| (from + sweep * i as f32 / n as f32).sin_cos()).map(|(sin, cos)| [middle + cos * r, middle + sin * r]).collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    /// The middles of the three nodes.
    fn nodes(w: &Window<bool>) -> Vec<[f32; 2]> {
        w.rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("node"))).map(|e| [e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0]).collect()
    }

    fn open(quiet: bool) -> Window<bool> {
        window(quiet, |quiet, _: &mut Cx<bool>| col().child(EnrichmentOrbit::new(Mark::new("Orrery")).build(&if *quiet { still() } else { skin() })), |_, _, _| false)
    }

    #[test]
    fn the_nodes_travel_on_their_ring_a_third_apart() {
        let mut w = open(false);
        let before = nodes(&w);
        w.wait(5.5);
        let after = nodes(&w);
        for p in before.iter().chain(&after) {
            assert!(((p[0] - 160.0).hypot(p[1] - 120.0) - 80.0).abs() < 1.0, "{p:?}");
        }
        assert!((after[0][0] - 240.0).abs() < 2.0 && (after[0][1] - 120.0).abs() < 2.0, "a quarter of the way round: {after:?}");
        assert_eq!(w.read(), ["Image Orrery with data travelling around it"]);
    }

    #[test]
    fn with_no_loops_it_stands_still_and_whole() {
        let mut w = open(true);
        let before = nodes(&w);
        w.wait(2.0);
        assert_eq!((before.len(), nodes(&w)), (3, before));
    }
}
