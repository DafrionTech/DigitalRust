//! Skeleton: a grey shape that stands in for text, an avatar or a button while its data loads, with
//! a soft light passing over it, all of them in step. [`loading`] wraps the shapes of one place: it
//! tells a screen reader what loads, and shows them a moment late, so a quick load never flashes.

use super::{EASE, ease};
use crate::render::Skin;
use rune::{El, LiveRegion, LoopSpec, Transition, el, row};

/// One shape; a builder that ends in [`Skeleton::build`].
#[derive(Clone, Copy, Debug)]
pub struct Skeleton {
    width: Option<f32>,
    height: f32,
    radius: Option<f32>,
    line: Option<f32>,
}

impl Skeleton {
    /// As wide as its place and 12 points tall.
    pub fn new() -> Skeleton {
        Skeleton { width: None, height: 12.0, radius: None, line: None }
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        (self.width, self.height) = (Some(width), height);
        self
    }

    /// Round, `points` wide, for an avatar.
    pub fn round(points: f32) -> Skeleton {
        Skeleton { radius: Some(points / 2.0), ..Skeleton::new().size(points, points) }
    }

    pub fn radius(mut self, points: f32) -> Self {
        self.radius = Some(points);
        self
    }

    /// Stands in the middle of a line `points` tall, so that the row keeps its height when the
    /// words come.
    pub fn line(mut self, points: f32) -> Self {
        self.line = Some(points);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let radius = self.radius.unwrap_or((k.geometry.radius * 0.6).round());
        let bar = el().h(self.height).radius(radius).clip_rounded(radius).fill(k.c.text_strong.alpha(0.09)).a11y_hidden();
        let bar = match self.width {
            Some(w) => bar.w(w),
            None => bar.w_full(),
        };
        let light = k.c.text_strong.alpha(0.08);
        // Quick across and a long settle, so there is a rest before the next pass.
        let sheen = k.motion.continuous.then(|| {
            let e = el().key("sheen").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
            e.linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, light.alpha(0.0)), (0.5, light), (1.0, light.alpha(0.0))]).looping(LoopSpec::slide(1.6, [-1.0, 0.0], [1.0, 0.0]).easing(EASE))
        });
        let bar = bar.children(sheen);
        match self.line {
            Some(line) => row().w_full().h(line).center_y().a11y_hidden().child(bar),
            None => bar,
        }
    }
}

impl Default for Skeleton {
    fn default() -> Self {
        Skeleton::new()
    }
}

/// The skeletons of one place. `what` is said for them: "Loading runs". Key the place differently
/// from what replaces it, so each load starts afresh.
pub fn loading(k: &Skin, what: impl Into<String>, skeletons: El) -> El {
    let e = el().key("loading").w_full().role("status").live_region(LiveRegion::Polite).busy(true).label(what).child(skeletons.a11y_hidden());
    if k.motion.overlay == 0.0 { e } else { e.transition(Transition::opacity()).transition_motion(ease(k, 0.3), ease(k, 0.1)).enter_delay(0.15) }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, col, text};

    #[test]
    fn it_says_what_loads_and_shows_a_beat_late() {
        let view: fn(&bool, &mut Cx<bool>) -> El = |on, _| {
            let k = &skin();
            col().child(if *on { loading(k, "Loading pumps", Skeleton::new().line(20.0).build(k)) } else { text("Pump 4") })
        };
        let mut w = window(false, view, |_, _, _| false);
        w.wait(0.1);
        w.rt.update(|on, _| *on = true);
        w.wait(0.1);
        let shown = |w: &super::super::testing::Window<bool>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("loading")).unwrap().opacity;
        assert_eq!(w.read(), ["Status Loading pumps"]);
        assert_eq!(shown(&w), 0.0, "a quick load would show nothing");
        w.wait(0.6);
        assert!(shown(&w) > 0.95);
    }

    #[test]
    fn a_line_keeps_the_height_of_its_words() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| {
            let k = &skin();
            col().child(Skeleton::new().size(80.0, 10.0).line(20.0).build(k).key("line")).child(Skeleton::round(32.0).build(k).key("round"))
        };
        let w = window((), view, |_, _, _| false);
        let at = |key: &str| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        assert_eq!(at("line").rect[3], 20.0);
        assert_eq!((at("round").rect[2], at("round").rect[3], at("round").radius), (32.0, 32.0, 16.0));
    }
}
