//! Logo cluster: a mark in the middle with round bubbles gathered about it. The middle appears
//! first, then the bubbles spring out of it one after another; once they have landed the ring turns
//! slowly and the marks stay upright.

use super::mark::{Mark, tile};
use crate::render::Skin;
use rune::{Beat, Easing, El, Sequence, el};
use std::f32::consts::TAU;

/// Where a bubble lands, from the middle, and how large it is, in a square of 320 units.
const SLOTS: [[f32; 3]; 7] = [[-29.0, -97.0, 56.0], [82.0, -67.0, 48.0], [96.0, -14.0, 72.0], [53.0, 86.0, 60.0], [-63.0, 70.0, 42.0], [-88.0, 64.0, 20.0], [-93.0, -1.0, 72.0]];
/// Past its place and back.
const SPRING: Easing = Easing::cubic(0.34, 1.56, 0.64, 1.0);
const MIDDLE: &[Beat] = &[Beat::new(0.0).opacity(0.0).scale(0.6), Beat::new(0.42).easing(SPRING)];
const OUT: &[Beat] = &[Beat::new(0.0).scale(0.05), Beat::new(0.52).easing(SPRING)];
const SHOW: &[Beat] = &[Beat::new(0.0).opacity(0.0), Beat::new(0.13)];
/// Seconds of one turn, and before the first begins.
const TURN: f64 = 48.0;
const LANDED: f64 = 0.8;
const ROUND: &[Beat] = &[Beat::new(0.0), Beat::new(TURN).rotate(TAU).easing(Easing::LINEAR)];
const UPRIGHT: &[Beat] = &[Beat::new(0.0), Beat::new(TURN).rotate(-TAU).easing(Easing::LINEAR)];

/// The cluster, a square; a builder that ends in [`LogoCluster::build`]. The bubbles come out when
/// it is first built.
pub struct LogoCluster<'a> {
    marks: &'a [Mark],
    center: Mark,
    width: f32,
    label: String,
}

impl<'a> LogoCluster<'a> {
    /// Up to seven marks.
    pub fn new(marks: &'a [Mark], center: Mark) -> Self {
        LogoCluster { marks, center, width: 320.0, label: String::new() }
    }

    /// 320 points unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// What the drawing shows, for a screen reader; the names in it unless said.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (w, u) = (self.width, self.width / 320.0);
        let (enters, turns) = (k.motion.overlay > 0.0, k.motion.continuous);
        let whole = |key: String| el().key(key).absolute(0.0, 0.0).size(w, w);
        let bubbles = self.marks.iter().zip(SLOTS).enumerate().map(|(i, (m, [x, y, d]))| {
            let face = tile(k, d * u, d * u, d * u / 2.0).key(format!("bubble{i}")).absolute((160.0 + x - d / 2.0) * u, (160.0 + y - d / 2.0) * u).child(m.draw(d * 0.5 * u, m.ink(k)));
            let face = if turns { face.sequence(Sequence::new(UPRIGHT).repeating().delay(LANDED)) } else { face };
            // The arm is as large as the drawing, so growing from its middle carries the bubble out.
            let (arm, late) = (whole(format!("arm{i}")).child(face), 0.18 + i as f64 * 0.045);
            if enters { whole(format!("show{i}")).sequence(Sequence::new(SHOW).delay(late)).child(arm.sequence(Sequence::new(OUT).delay(late))) } else { arm }
        });
        let ring = whole("ring".into()).children(bubbles);
        let ring = if turns { ring.sequence(Sequence::new(ROUND).repeating().delay(LANDED)) } else { ring };
        let d = 132.0 * u;
        let middle = tile(k, d, d, d / 2.0).key("middle").absolute((w - d) / 2.0, (w - d) / 2.0).child(self.center.draw(d * 0.36, self.center.ink(k)));
        let middle = if enters { middle.sequence(Sequence::new(MIDDLE)) } else { middle };
        let names: Vec<&str> = self.marks.iter().take(SLOTS.len()).map(Mark::name).collect();
        let label = if !self.label.is_empty() { self.label } else if names.is_empty() { self.center.name().to_owned() } else { format!("{} with {} around it", self.center.name(), names.join(", ")) };
        el().size(w, w).role("img").label(label).child(whole("art".into()).a11y_hidden().child(ring).child(middle))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    const MARKS: [Mark; 9] = [Mark::new("Aa"), Mark::new("Bb"), Mark::new("Cc"), Mark::new("Dd"), Mark::new("Ee"), Mark::new("Ff"), Mark::new("Gg"), Mark::new("Hh"), Mark::new("Ii")];

    fn open(quiet: bool) -> Window<bool> {
        window(quiet, |quiet, _: &mut Cx<bool>| col().child(LogoCluster::new(&MARKS, Mark::new("Acorn")).build(&if *quiet { still() } else { skin() })), |_, _, _| false)
    }

    /// How far each bubble's middle is from the drawing's.
    fn away(w: &Window<bool>) -> Vec<f32> {
        w.rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("bubble"))).map(|e| (e.rect[0] + e.rect[2] / 2.0 - 160.0).hypot(e.rect[1] + e.rect[3] / 2.0 - 160.0)).collect()
    }

    #[test]
    fn the_bubbles_come_out_of_the_middle_and_keep_their_distance() {
        let mut w = open(false);
        w.wait(0.05);
        assert!(away(&w).iter().all(|d| *d < 10.0), "{:?}", away(&w));
        let first = |w: &Window<bool>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("bubble0")).unwrap().rect[0];
        w.wait(1.0);
        let mut before = first(&w);
        for _ in 0..3 {
            w.wait(4.0);
            assert!(first(&w) > before + 5.0, "the top one goes to the right");
            before = first(&w);
            for (d, [x, y, _]) in away(&w).iter().zip(SLOTS) {
                assert!((d - x.hypot(y)).abs() < 1.0, "{d} {x} {y}");
            }
        }
    }

    #[test]
    fn only_seven_fit_and_they_are_there_at_once_when_nothing_moves() {
        let w = open(true);
        assert_eq!(away(&w).len(), 7);
        assert!((away(&w)[0] - 29.0_f32.hypot(97.0)).abs() < 1.0);
        assert_eq!(w.read(), ["Image Acorn with Aa, Bb, Cc, Dd, Ee, Ff, Gg around it"]);
    }
}
