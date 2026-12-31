//! Team invite: two people who are joined already, and an empty place. A pointer drags a third into
//! it: the dashed line turns solid, their dot lights up, and the scene starts over.

use super::super::Avatar;
use super::stage::{curve, dashes, online, paper, person, picture};
use crate::render::Skin;
use rune::{Beat, Easing, El, LineCap, Sequence, Shape, canvas, el};

const SIZE: [f32; 2] = [600.0, 400.0];
/// One round of the scene, in seconds. The beats below are written in hundredths of it.
const ROUND: f64 = 4.4;
/// affectUI's easing for what is carried.
const CARRY: Easing = Easing::cubic(0.7, 0.0, 0.25, 1.0);

const fn at(hundredths: f64) -> Beat {
    Beat::new(hundredths / 100.0 * ROUND)
}

const DRAG: &[Beat] = &[at(0.0), at(16.0), at(42.0).translate(-166.0, -36.0).easing(CARRY), at(88.0).translate(-166.0, -36.0), at(94.0).translate(-166.0, -36.0).opacity(0.0), at(95.0).opacity(0.0), at(100.0)];
const LIFT: &[Beat] = &[at(0.0), at(12.0), at(16.0).scale(1.07).easing(CARRY), at(40.0).scale(1.07), at(46.0).easing(CARRY), at(100.0)];
const ONLINE: &[Beat] = &[at(0.0).scale(0.0), at(48.0).scale(0.0), at(52.0).scale(1.25), at(56.0), at(100.0)];
const POINTER: &[Beat] = &[
    at(0.0),
    at(11.0),
    at(14.0).scale(0.86).easing(super::super::EASE),
    at(42.0).scale(0.86),
    at(47.0).easing(super::super::EASE),
    at(62.0).translate(70.0, 44.0).opacity(0.0).easing(CARRY),
    at(88.0).translate(70.0, 44.0).opacity(0.0),
    at(95.0).translate(20.0, 14.0).opacity(0.0),
    at(100.0),
];
const PLACE: &[Beat] = &[at(0.0), at(30.0), at(42.0).scale(1.12).opacity(0.0).easing(CARRY), at(90.0).scale(1.12).opacity(0.0), at(100.0)];
const DASHED: &[Beat] = &[at(0.0), at(46.0), at(50.0).opacity(0.0), at(92.0).opacity(0.0), at(100.0)];
const JOINED: &[Beat] = &[at(0.0).opacity(0.0), at(44.0).opacity(0.0), at(45.0), at(78.0), at(84.0).opacity(0.0), at(100.0).opacity(0.0)];

/// A pointer with soft corners, its tip at the origin.
const ARROW: &str = "M24.8 19.1c2.9 2.7 5.2 4.8 6.6 6.5 0.7 0.9 1.3 1.8 1.7 2.6 0.3 0.9 0.4 2.0 0.0 3.0 -0.5 1.0 -1.3 1.6 -2.2 2.0 -0.9 0.3 -2.0 0.5 -3.1 0.5 -2.2 0.0 -5.4 -0.3 -9.3 -0.7 -1.2 -0.1 -2.2 -0.2 -2.8 -0.2 -0.6 0.0 -0.9 0.1 -1.2 0.2 -0.3 0.1 -0.5 0.3 -0.9 0.7 -0.4 0.5 -1.0 1.2 -1.7 2.2 -2.4 3.2 -4.2 5.7 -5.8 7.3 -0.8 0.8 -1.6 1.5 -2.5 1.9 -0.9 0.5 -1.9 0.6 -3.0 0.3 -1.0 -0.3 -1.8 -1.1 -2.2 -2.0 -0.4 -0.8 -0.7 -1.9 -0.8 -3.0 -0.3 -2.2 -0.3 -5.3 -0.3 -9.2L-2.8 16.9C-2.8 12.8 -2.8 9.6 -2.4 7.2 -2.1 4.8 -1.3 2.7 0.8 1.8 2.9 0.9 5.0 1.7 6.9 3.1c2.0 1.4 4.4 3.6 7.4 6.4l10.5 9.7Z";

/// The drawing; a builder that ends in [`TeamInvite::build`].
pub struct TeamInvite {
    key: String,
    people: [Avatar; 3],
    label: String,
    width: f32,
}

impl TeamInvite {
    /// The two who are joined already, then the one invited.
    pub fn new(key: impl Into<String>, people: [Avatar; 3]) -> TeamInvite {
        let [a, b, c] = [0, 1, 2].map(|i| if people[i].name().is_empty() { format!("Teammate {}", i + 1) } else { people[i].name().to_owned() });
        TeamInvite { key: key.into(), people, label: format!("{a} and {b} are connected; {c} is dragged into the empty place and joins the team"), width: 360.0 }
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
        let moving = k.motion.continuous;
        let run = |e: El, beats: &'static [Beat], delay: f64| if moving { e.sequence(Sequence::new(beats).delay(delay).repeating()) } else { e };
        let sheet = |key: String, shape: Shape| canvas(shape).key(key).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]);
        let stroke = |line: Vec<[f32; 2]>| Shape::new().stroke(line, 2.4, k.divider);
        let dashed = |line: &[[f32; 2]]| dashes(line, 6.0, 7.23).into_iter().fold(Shape::new(), |s, d| s.stroke(d, 2.4, k.divider));

        let first = sheet("first".into(), stroke(curve([162.0, 159.0], [214.0, 159.0], [222.0, 105.0], [258.0, 105.0])));
        let open = curve([162.0, 159.0], [214.0, 165.0], [214.0, 245.0], [248.0, 245.0]);
        let waiting = run(sheet("waiting".into(), dashed(&open)), DASHED, 0.0);
        // Rune cannot run a stroke's length on a loop, so the solid line comes a piece at a time.
        let joined = open.chunks(4).enumerate().filter(|_| moving).map(|(i, piece)| {
            let end = open.get(4 * i + 4).copied();
            run(sheet(format!("joined{i}"), stroke(piece.iter().copied().chain(end).collect())), JOINED, 0.1 * ROUND * i as f64 / 12.0)
        });

        let ring: Vec<_> = super::stage::arc([42.0, 42.0], 40.0, 0.0, std::f32::consts::TAU).collect();
        let quiet = k.c.text_weak.alpha(0.7);
        let place = dashed(&ring).line([42.0, 31.0], [42.0, 53.0], 1.8, LineCap::Round, quiet).line([31.0, 42.0], [53.0, 42.0], 1.8, LineCap::Round, quiet);
        let place = run(canvas(place).key("place").absolute(248.0, 203.0).size(84.0, 84.0), PLACE, 0.0);

        let [a, b, c] = &self.people;
        let guest = run(person(k, c, [42.0, 42.0], moving.then(|| run(online(k), ONLINE, 0.0))).key("guest"), LIFT, 0.0);
        let arrow = Shape::new().stroke_svg(ARROW, 3.6, LineCap::Round, paper(k)).fill_svg(ARROW, k.c.text_strong);
        let arrow = canvas(arrow).size(40.0, 48.0);
        let pointer = run(el().key("pointer").absolute(58.0, 56.0).size(40.0, 48.0).origin(0.0, 0.0), POINTER, 0.0).child(arrow);
        let carried = run(el().key("carried").absolute(414.0, 239.0).size(84.0, 84.0), DRAG, 0.0).child(guest).child(pointer);

        let parts = [first, waiting].into_iter().chain(joined).chain([place, person(k, a, [120.0, 159.0], Some(online(k))).key("one"), person(k, b, [300.0, 105.0], Some(online(k))).key("two"), carried]);
        picture(&self.key, &self.label, SIZE, self.width, parts)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    fn build(k: &Skin) -> El {
        el().child(TeamInvite::new("invite", ["Mara Lindqvist", "", "Ana Ruiz"].map(Avatar::new)).width(600.0).build(k))
    }

    fn find(w: &Window<()>, key: &str) -> rune::ElementInfo {
        w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}"))
    }

    #[test]
    fn the_guest_is_carried_to_the_place_joins_and_the_scene_starts_over() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| build(&skin());
        let mut w = window((), view, |_, _, _| false);
        assert_eq!(w.read(), ["Image Mara Lindqvist and Teammate 2 are connected; Ana Ruiz is dragged into the empty place and joins the team"]);
        let from = find(&w, "carried").rect;
        w.wait(0.6 * ROUND);
        let (there, place) = (find(&w, "carried").rect, find(&w, "place"));
        assert!((there[0] - 248.0).abs() < 1.0 && (there[1] - 203.0).abs() < 1.0, "{there:?}");
        assert!(place.opacity < 0.01 && find(&w, "joined0").opacity > 0.99 && find(&w, "waiting").opacity < 0.01);
        w.wait(0.42 * ROUND);
        assert_eq!(find(&w, "carried").rect, from);
        assert!(find(&w, "place").opacity > 0.99);
    }

    #[test]
    fn a_still_look_shows_the_guest_waiting() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| build(&still());
        let mut w = window((), view, |_, _, _| false);
        let before = w.rt.elements().len();
        w.wait(1.0);
        assert_eq!((find(&w, "carried").rect[0], w.rt.elements().len()), (414.0, before));
        assert_eq!(w.rt.elements().iter().filter(|e| e.key.as_deref() == Some("online")).count(), 2, "the guest is not in yet");
    }
}
