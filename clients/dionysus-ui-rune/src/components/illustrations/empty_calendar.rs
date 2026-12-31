//! Empty calendar: three calendar cards, one on the other, each marked as empty, with a meeting
//! button nobody can press. The front card lifts under the pointer, one behind slides further out.

use super::super::icons::icon;
use super::super::skeleton::Skeleton;
use super::super::{Lens, ease, glyph, soft, wash};
use super::stage::{Over, glow, lit_edge, picture, sheet};
use crate::render::Skin;
use rune::{Beat, El, Icon, Sequence, TextStyle, el, row, text};
use std::rc::Rc;

icon!(CLOSED, "1.7", r#"<circle cx="8" cy="8" r="6.5"/><path d="M3.5 12.5l9-9"/>"#);

/// The drawing; a builder that ends in [`EmptyCalendar::build`].
pub struct EmptyCalendar<S> {
    key: String,
    over: Over,
    at: Lens<S, Over>,
    label: String,
    width: f32,
}

impl<S: 'static> EmptyCalendar<S> {
    pub fn new(key: impl Into<String>, over: &Over, at: impl Fn(&mut S) -> &mut Over + 'static) -> Self {
        EmptyCalendar { key: key.into(), over: *over, at: Rc::new(at), label: "Stacked calendar cards marked empty, with a disabled join meeting button".into(), width: 360.0 }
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
        // Left, right and front: where each lies, and how it is turned, at rest and under the pointer.
        const POSES: [[(f32, f32, f32); 2]; 3] = [[(-22.0, 0.0, -3.0), (-48.0, 4.0, -7.0)], [(22.0, 0.0, 3.0), (48.0, 4.0, 7.0)], [(0.0, 0.0, 0.0), (0.0, -8.0, 2.0)]];
        const BREATHE: &[Beat] = &[Beat::new(0.0).opacity(0.85), Beat::new(2.5).scale(1.06), Beat::new(5.0).opacity(0.85)];
        let cards = POSES.iter().enumerate().map(|(i, pose)| {
            let (x, y, turn) = pose[usize::from(self.over == Over(Some(i)))];
            let e = el().key(format!("card{i}")).absolute(40.0, 20.0).size(240.0, 140.0).offset(x, y).offset_motion(ease(k, 0.35)).rotate(turn.to_radians()).rotate_motion(ease(k, 0.35));
            let e = Over::part(e, i, self.at.clone());
            if i < 2 {
                return e.child(card(k));
            }
            let light = glow(k, [120.0, 132.0, 125.0, 35.0], 14.0, 0.28).key("glow");
            let light = if k.motion.continuous { light.sequence(Sequence::new(BREATHE).repeating()) } else { light };
            e.child(light).child(card(k)).child(lit_edge(k, 240.0, 140.0, 10.0))
        });
        let art = el().key("cards").absolute(50.0, 47.0).size(320.0, 240.0).origin(0.0, 0.0).scale(0.814).children(cards);
        picture(&self.key, &self.label, [360.0, 240.0], self.width, [art])
    }
}

fn card(k: &Skin) -> El {
    let bar = |y: f32, w: f32| Skeleton::new().size(w, 7.0).radius(2.0).build(k).key(format!("bar{y}")).absolute(16.0, y);
    let quiet = k.c.text_weak;
    let button = row().key("button").absolute(16.0, 84.0).size(208.0, 40.0).center().gap(7.0).radius(8.0).fill(wash(k)).border(1.0, k.divider);
    sheet(k, [0.0, 0.0, 240.0, 140.0], 10.0)
        .key("sheet")
        .child(text("Calendar").absolute(16.0, 16.0).font(TextStyle::new(13.0, 500.0).lh(18.0)).color(quiet))
        .child(row().key("badge").absolute(176.0, 14.0).size(48.0, 18.0).center().radius(5.0).fill(soft(k, k.c.warning.fg)).child(text("Empty").font(TextStyle::new(10.0, 600.0).lh(14.0)).color(k.c.warning.fg)))
        .child(bar(44.0, 208.0))
        .child(bar(54.0, 208.0))
        .child(bar(64.0, 168.0))
        .child(button.child(glyph(&CLOSED, 13.0, quiet.alpha(0.7))).child(text("Join meeting").font(TextStyle::new(11.0, 500.0).lh(16.0)).color(quiet.alpha(0.7))))
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, still, window};
    use super::*;
    use rune::Cx;

    fn open() -> Window<Over> {
        let view: fn(&Over, &mut Cx<Over>) -> El = |o, _| el().child(EmptyCalendar::new("cal", o, |o: &mut Over| o).width(180.0).build(&still()));
        window(Over::default(), view, |_, _, _| false)
    }

    #[test]
    fn it_is_one_picture_at_the_width_asked_for() {
        let w = open();
        assert_eq!(w.read(), ["Image Stacked calendar cards marked empty, with a disabled join meeting button"]);
        let r = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("cal")).unwrap().rect;
        assert_eq!((r[2], r[3]), (180.0, 120.0));
    }

    #[test]
    fn the_card_under_the_pointer_moves_and_goes_back() {
        let mut w = open();
        let top = |w: &Window<Over>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("card2")).unwrap().rect[1];
        let rest = top(&w);
        w.rt.pointer_move(90.0, 60.0);
        w.wait(0.5);
        assert_eq!(w.rt.state, Over(Some(2)));
        assert!(top(&w) < rest - 2.0, "the front card lifts: {} from {rest}", top(&w));
        // The left card shows past the front one's edge.
        w.rt.pointer_move(37.0, 60.0);
        w.wait(0.5);
        assert_eq!(w.rt.state, Over(Some(0)));
        w.rt.pointer_move(400.0, 400.0);
        w.wait(0.5);
        assert_eq!((w.rt.state, top(&w)), (Over(None), rest));
    }
}
