//! Ghosted chat: messages somebody sent and nobody answered, the last with a red light passing over
//! it, and "Read" under it. They arrive one after the other; the pointer brings the answer.

use super::super::rating::THUMB;
use super::super::{Lens, ease, glyph, shimmer};
use super::stage::{Over, glow, paper, picture, shade};
use crate::render::Skin;
use rune::{Anim, Beat, Curve, Easing, El, Sequence, TextStyle, Transition, col, el, row, text};
use std::rc::Rc;

/// The drawing; a builder that ends in [`GhostedChat::build`].
pub struct GhostedChat<S> {
    key: String,
    over: Over,
    at: Lens<S, Over>,
    messages: Vec<String>,
    label: String,
    width: f32,
}

impl<S: 'static> GhostedChat<S> {
    pub fn new(key: impl Into<String>, over: &Over, at: impl Fn(&mut S) -> &mut Over + 'static) -> Self {
        let messages = ["Hi team!", "Did anyone get a chance to look at the draft?", "Hello?"].map(String::from).to_vec();
        GhostedChat { key: key.into(), over: *over, at: Rc::new(at), messages, label: String::new(), width: 360.0 }
    }

    /// Other messages, oldest first. Three short ones fill the picture.
    pub fn messages(mut self, all: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.messages = all.into_iter().map(Into::into).collect();
        self
    }

    /// What a screen reader says of the picture; the number of messages unless said.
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
        const ARRIVE: &[Beat] = &[Beat::new(0.0).opacity(0.0).scale(0.92).translate(0.0, 10.0), Beat::new(0.62).easing(super::super::EASE)];
        const FADE: &[Beat] = &[Beat::new(0.0).opacity(0.0), Beat::new(0.5).easing(Easing::EASE_OUT)];
        let come = |e: El, beats: &'static [Beat], delay: f64| if k.motion.overlay > 0.0 { e.sequence(Sequence::new(beats).delay(delay)) } else { e };
        let (over, last) = (self.over != Over(None), self.messages.len().saturating_sub(1));
        let quiet = |words: &'static str, size: f32| text(words).key(words).font(TextStyle::new(size, 400.0).lh(16.0)).color(k.c.text_weak).opacity(if over { 0.0 } else { 1.0 }).opacity_motion(ease(k, 0.3));
        let bubbles = self.messages.iter().enumerate().map(|(i, words)| {
            let font = TextStyle::new(12.5, 500.0).lh(17.0);
            let bubble = row().max_w(214.0).px(12.0).py(7.0).fill(paper(k)).border(1.0, k.divider).corners([14.0, 14.0, 4.0, 14.0]).box_shadow(shade(k, 2.0));
            let bubble = if i == last { bubble.child(shimmer(k, words, font, k.c.text_strong, k.c.danger.fg)) } else { bubble.child(text(words.clone()).font(font).color(k.c.text_strong).wrap().shrink().min_w(0.0)) };
            let light = (i == last).then(|| el().key("light").pin(Some(0.0), None, Some(0.0), Some(-6.0)).h(22.0).child(glow(k, [36.0, 11.0, 34.0, 11.0], 10.0, 0.6).absolute(0.0, 0.0).w_full()));
            let e = el().key(format!("message{i}")).origin(1.0, 1.0).children(light).child(bubble.key("bubble"));
            come(e, ARRIVE, 0.5 + 0.9 * i as f64)
        });
        let read = come(row().key("read").pt(8.0).child(quiet("Read", 10.5)), FADE, 1.4 + 0.9 * last as f64);
        let sent = col().key("sent").w_full().pr(14.0).gap(5.0).items_end().offset(0.0, if over { -12.0 } else { 0.0 }).offset_motion(ease(k, 0.4)).children(bubbles).child(read);
        let answer = over.then(|| {
            let e = el().key("answer").pin(Some(64.0), None, None, Some(68.0)).px(12.0).py(7.0).corners([14.0, 14.0, 14.0, 4.0]).fill(k.accent).box_shadow(shade(k, 4.0));
            let spring: Anim = if k.motion.overlay > 0.0 { Curve::tween(0.45, Easing::cubic(0.34, 1.4, 0.64, 1.0)).into() } else { Anim::INSTANT };
            e.child(glyph(&THUMB, 17.0, k.c.text_contrast).icon_rotation(std::f32::consts::PI)).transition(Transition::offset(0.0, 14.0).combined(Transition::opacity())).transition_motion(spring, ease(k, 0.2))
        });
        let content = col().key("content").absolute(22.0, 22.0).size(316.0, 218.0).origin(0.5, 0.45).scale(0.86).gap(14.0).items_center();
        let content = content.child(come(row().key("status").child(quiet("No new messages", 11.0)), FADE, 0.1)).child(sent).children(answer);
        let label = if self.label.is_empty() { format!("A chat with {} unanswered messages marked as read", self.messages.len()) } else { self.label };
        Over::part(picture(&self.key, &label, [360.0, 240.0], self.width, [content]), 0, self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    fn shown(w: &Window<Over>, key: &str) -> f32 {
        w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map_or(0.0, |e| e.opacity)
    }

    #[test]
    fn the_messages_arrive_one_after_the_other() {
        let view: fn(&Over, &mut Cx<Over>) -> El = |o, _| el().child(GhostedChat::new("chat", o, |o: &mut Over| o).build(&skin()));
        let mut w = window(Over::default(), view, |_, _, _| false);
        let all = |w: &Window<Over>| ["message0", "message1", "message2", "read"].map(|m| shown(w, m) > 0.5);
        assert_eq!(all(&w), [false; 4]);
        w.wait(1.2);
        assert_eq!(all(&w), [true, false, false, false]);
        w.wait(3.0);
        assert_eq!(all(&w), [true; 4]);
    }

    #[test]
    fn the_pointer_brings_the_answer_and_takes_it_away() {
        let view: fn(&Over, &mut Cx<Over>) -> El = |o, _| el().child(GhostedChat::new("chat", o, |o: &mut Over| o).messages(["Anyone?"]).build(&still()));
        let mut w = window(Over::default(), view, |_, _, _| false);
        assert_eq!(w.read(), ["Image A chat with 1 unanswered messages marked as read"]);
        assert_eq!((shown(&w, "message0"), shown(&w, "answer")), (1.0, 0.0), "a still picture is complete at once");
        w.rt.pointer_move(100.0, 100.0);
        w.wait(0.6);
        assert_eq!((shown(&w, "answer"), shown(&w, "Read")), (1.0, 0.0));
        w.rt.pointer_move(500.0, 500.0);
        w.wait(0.6);
        assert_eq!((shown(&w, "answer"), shown(&w, "Read")), (0.0, 1.0));
    }
}
