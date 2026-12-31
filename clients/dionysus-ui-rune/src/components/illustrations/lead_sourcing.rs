//! Lead sourcing: one product in the middle joined to another on either side, with empty tiles
//! fading out around them. A coloured light runs along the line that joins them.

use super::Mark;
use super::stage::{band_at, glow, lit_edge, picture, sheet};
use crate::render::Skin;
use rune::{Beat, Color, Easing, El, Sequence, Shadow, el};
use std::f32::consts::FRAC_PI_2;

/// The drawing; a builder that ends in [`LeadSourcing::build`].
pub struct LeadSourcing {
    key: String,
    middle: Mark,
    sides: [Mark; 2],
    label: String,
    width: f32,
}

impl LeadSourcing {
    /// `sides` are the marks to the left and to the right.
    pub fn new(key: impl Into<String>, middle: Mark, sides: [Mark; 2]) -> LeadSourcing {
        let label = format!("{} connected to {} and {}, surrounded by empty tiles", middle.name(), sides[0].name(), sides[1].name());
        LeadSourcing { key: key.into(), middle, sides, label, width: 360.0 }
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
        /// Across in 1.1 seconds, then a rest.
        const RUN: &[Beat] = &[Beat::new(0.0), Beat::new(1.08).translate(320.0, 0.0).easing(Easing::LINEAR), Beat::new(3.6).translate(320.0, 0.0)];
        let ink = k.c.text_strong;
        let place = |x: f32, y: f32, size: f32, radius: f32| tile(k, sheet(k, [x, y, size, size], radius));
        // The light is a short strip of the band's colours behind a window the size of the line.
        let clear = |t: f32| band_at(k, t).alpha(0.0);
        let light = el().key("light").absolute(-52.0, 0.0).size(52.0, 1.5).linear_gradient(FRAC_PI_2, [(0.0, clear(0.0)), (0.25, band_at(k, 0.0)), (0.45, band_at(k, 0.33)), (0.62, band_at(k, 0.66)), (0.78, band_at(k, 1.0)), (1.0, clear(1.0))]);
        let light = k.motion.continuous.then(|| light.sequence(Sequence::new(RUN).repeating()));
        let line = el().key("line").absolute(45.0, 119.25).size(270.0, 1.5).clip_fade_linear(59.0, 0.0, 59.0, 0.0).fill(k.divider).children(light);
        // Each corner's tile fades towards the picture's own corner.
        let corners = [(87.0, 27.0), (223.0, 27.0), (87.0, 163.0), (223.0, 163.0)].into_iter().map(|(x, y)| {
            let (left, top) = (x < 180.0, y < 120.0);
            let fade = |on: bool| if on { 42.0 } else { 0.0 };
            let e = el().key(format!("corner{x}-{y}")).absolute(x - 16.0, y - 16.0).size(82.0, 82.0).clip_fade_linear(fade(left), fade(top), fade(!left), fade(!top));
            e.child(place(16.0, 16.0, 50.0, 10.0))
        });
        let [left, right] = self.sides;
        let parts = [glow(k, [180.0, 152.0, 24.0, 8.0], 10.0, 0.7).key("glow"), line, place(65.0, 95.0, 50.0, 10.0).key("left").center().child(left.draw(24.0, ink)), place(245.0, 95.0, 50.0, 10.0).key("right").center().child(right.draw(24.0, ink))];
        let middle = place(148.0, 88.0, 64.0, 14.0).key("middle").center().child(self.middle.draw(30.0, k.accent)).child(lit_edge(k, 64.0, 64.0, 14.0));
        picture(&self.key, &self.label, [360.0, 240.0], self.width, parts.into_iter().chain(corners).chain([middle]))
    }
}

/// A tile's lower rim, a shade darker, which gives it thickness.
fn tile(k: &Skin, e: El) -> El {
    e.box_shadow(Shadow { y: -4.0, color: Color::BLACK.alpha(if super::stage::dark(k) { 0.3 } else { 0.07 }), inset: true, ..Shadow::default() })
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{skin, still, window};
    use super::*;
    use rune::Cx;

    fn build(k: &Skin) -> El {
        el().child(LeadSourcing::new("leads", Mark::new("Northwind"), [Mark::new("Halden"), Mark::new("Orrery")]).build(k))
    }

    #[test]
    fn it_names_its_marks_and_draws_a_letter_for_one_without_a_glyph() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| build(&still());
        let w = window((), view, |_, _, _| false);
        assert_eq!(w.read(), ["Image Northwind connected to Halden and Orrery, surrounded by empty tiles"]);
        assert_eq!(w.drawn(), ["H", "O", "N"]);
    }

    #[test]
    fn the_light_runs_across_and_rests_and_a_still_look_has_none() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| build(&skin());
        let mut w = window((), view, |_, _, _| false);
        let at = |w: &super::super::super::testing::Window<()>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("light")).unwrap().rect[0];
        let start = at(&w);
        w.wait(0.54);
        assert!((at(&w) - start - 160.0).abs() < 8.0, "half way in half the time: {} from {start}", at(&w));
        w.wait(1.0);
        assert!((at(&w) - start - 320.0).abs() < 1.0);
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| build(&still());
        assert!(!window((), view, |_, _, _| false).rt.elements().iter().any(|e| e.key.as_deref() == Some("light")));
    }
}
