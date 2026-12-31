//! Text reveal: when the text is first seen it arrives piece by piece, word by word or letter by
//! letter, each fading in while it rises a little, words out of a soft blur. A screen reader gets the whole
//! text at once.

use super::super::Lens;
use crate::render::Skin;
use rune::text::{Run, advance};
use rune::{Anim, AnimExt, Color, Curve, Easing, El, TextStyle, Transition, row, text};
use std::rc::Rc;

/// Whether the text has been seen, and how often it was asked to play again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextRevealState {
    shown: bool,
    runs: u32,
}

impl TextRevealState {
    /// The text goes and arrives once more.
    pub fn replay(&mut self) {
        *self = TextRevealState { shown: false, runs: self.runs + 1 };
    }
}

/// The text for a [`TextRevealState`]. It wraps like any text; runs of space count as one.
pub struct TextReveal<'a, S> {
    key: String,
    words: String,
    state: &'a TextRevealState,
    at: Lens<S, TextRevealState>,
    letters: bool,
    stagger: f32,
    delay: f32,
    seconds: f32,
    again: bool,
    heading: bool,
    font: Option<TextStyle>,
    ink: Option<Color>,
}

impl<'a, S: 'static> TextReveal<'a, S> {
    pub fn new(key: impl Into<String>, words: impl Into<String>, state: &'a TextRevealState, at: impl Fn(&mut S) -> &mut TextRevealState + 'static) -> Self {
        TextReveal { key: key.into(), words: words.into(), state, at: Rc::new(at), letters: false, stagger: 0.04, delay: 0.0, seconds: 0.7, again: false, heading: false, font: None, ink: None }
    }

    /// Letter by letter instead of word by word.
    pub fn letters(mut self) -> Self {
        self.letters = true;
        self
    }

    /// Seconds between two pieces, 0.04 unless said.
    pub fn stagger(mut self, seconds: f32) -> Self {
        self.stagger = seconds;
        self
    }

    /// Seconds before the first piece.
    pub fn delay(mut self, seconds: f32) -> Self {
        self.delay = seconds;
        self
    }

    /// Seconds each piece takes, 0.7 unless said.
    pub fn seconds(mut self, seconds: f32) -> Self {
        self.seconds = seconds;
        self
    }

    /// Plays each time the text comes into view, and not only the first.
    pub fn again(mut self) -> Self {
        self.again = true;
        self
    }

    /// A heading and not a paragraph.
    pub fn heading(mut self) -> Self {
        self.heading = true;
        self
    }

    pub fn font(mut self, font: TextStyle) -> Self {
        self.font = Some(font);
        self
    }

    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = Some(ink);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (font, ink) = (self.font.unwrap_or_else(|| super::super::ui(400.0)), self.ink.unwrap_or(k.c.text_strong));
        let whole = self.words.split_whitespace().collect::<Vec<_>>().join(" ");
        let e = row().key(self.key.clone()).w_full().role(if self.heading { "heading" } else { "text" }).label(whole.clone());
        if k.motion.overlay == 0.0 {
            return e.child(text(whole).font(font).color(ink).wrap().wrap_anywhere().shrink().min_w(0.0).a11y_hidden());
        }
        let (at, again) = (self.at.clone(), self.again);
        // A run of its own each time, so that it is told of being in view again.
        let line = row().key(format!("run{}", self.state.runs)).w_full().transition(Transition::none()).a11y_hidden().flex_wrap().gaps(0.0, advance(" ", font)).on_visible(move |s: &mut S, on, tx| {
            let st = at(s);
            let shown = on || (st.shown && !again);
            if shown != st.shown {
                st.shown = shown;
                tx.animated();
            }
        });
        let mut i = 0;
        let mut piece = |t: El| {
            let e = self.arrive(t.font(font).color(ink), i, font.size);
            i += 1;
            e
        };
        let line = line.children(whole.split(' ').filter(|w| !w.is_empty()).enumerate().map(|(n, word)| {
            if !self.letters {
                return piece(text(word.to_owned()).wrap().wrap_anywhere().shrink().min_w(0.0)).key(format!("w{n}"));
            }
            // The letters of a word stay together, each as wide as it is in the word.
            let run = Run::new(word);
            row().key(format!("w{n}")).flex_wrap().shrink().min_w(0.0).children(letters(word).into_iter().map(|(at, g)| piece(text(g.to_owned()).advance_in(&run, at)).key(format!("l{at}"))))
        }));
        e.child(line)
    }

    /// Piece `i`, waiting or arriving.
    fn arrive(&self, e: El, i: usize, size: f32) -> El {
        // A blur is a picture of its own to draw: fine for some words, too much for every letter.
        let blur = if self.letters { 0.0 } else { 6.0 };
        if !self.state.shown {
            return e.opacity(0.0).blur(blur).offset(0.0, size * 0.35).opacity_motion(Anim::INSTANT).blur_motion(Anim::INSTANT).offset_motion(Anim::INSTANT);
        }
        let anim = Curve::tween(self.seconds, Easing::cubic(0.2, 0.7, 0.2, 1.0)).delay(self.delay + i as f32 * self.stagger);
        e.opacity(1.0).blur(0.0).offset(0.0, 0.0).opacity_motion(anim).blur_motion(anim).offset_motion(anim)
    }
}

/// The letters of `word` as people see them, and where each starts: an accent, a skin tone or the
/// other half of a flag stays on its letter. A script whose letters join or stack stays whole.
fn letters(word: &str) -> Vec<(usize, &str)> {
    let mark = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{200d}');
    let flag = |c: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
    if word.chars().any(|c| matches!(c, '\u{590}'..='\u{109f}' | '\u{1100}'..='\u{11ff}' | '\u{1700}'..='\u{1aaf}')) {
        return vec![(0, word)];
    }
    let (mut starts, mut before, mut flags) = (Vec::new(), None, 0);
    for (i, c) in word.char_indices() {
        flags = if flag(c) { flags + 1 } else { 0 };
        let joins = mark(c) || before == Some('\u{200d}') || (flags > 0 && flags % 2 == 0);
        if starts.is_empty() || !joins {
            starts.push(i);
        }
        before = Some(c);
    }
    let ends = starts.iter().skip(1).copied().chain([word.len()]).collect::<Vec<_>>();
    starts.into_iter().zip(ends).map(|(a, b)| (a, &word[a..b])).collect()
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, col};

    #[derive(Default)]
    struct Host {
        text: TextRevealState,
        letters: bool,
        still: bool,
        words: &'static str,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let e = TextReveal::new("t", s.words, &s.text, |s: &mut Host| &mut s.text);
        let e = if s.letters { e.letters() } else { e };
        col().child(col().w(200.0).child(e.build(&if s.still { still() } else { skin() })))
    }

    /// The pieces and how far each has come.
    fn pieces(w: &Window<Host>) -> Vec<(String, f32)> {
        // The whole text is an element too, for a screen reader.
        w.rt.elements().into_iter().filter(|e| e.path.contains("/run") || w.rt.state.still).filter_map(|e| e.text.map(|t| (t.to_string(), e.opacity))).collect()
    }

    #[test]
    fn words_arrive_one_after_another_and_are_read_whole() {
        let mut w = window(Host { words: "Every pump  in\none view", ..Host::default() }, view, |_, _, _| false);
        assert!(pieces(&w).iter().all(|(_, o)| *o == 0.0), "{:?}", pieces(&w));
        w.wait(0.25);
        let mid = pieces(&w);
        assert!(mid.windows(2).all(|p| p[0].1 >= p[1].1) && mid[0].1 > mid[4].1, "{mid:?}");
        assert_eq!(w.read(), ["Label Every pump in one view"]);
        w.wait(1.0);
        assert_eq!(pieces(&w).iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["Every", "pump", "in", "one", "view"]);
        assert!(pieces(&w).iter().all(|(_, o)| *o > 0.99), "{:?}", pieces(&w));
    }

    #[test]
    fn letters_keep_accents_whole_and_a_long_word_stays_inside() {
        let mut w = window(Host { words: "caf\u{65}\u{301} Donaudampfschifffahrtselektrizitätenhauptbetriebswerk", letters: true, ..Host::default() }, view, |_, _, _| false);
        w.wait(4.0);
        assert_eq!(pieces(&w)[3].0, "e\u{301}");
        for (word, want) in [("👩🏽‍💻ok", vec!["👩🏽‍💻", "o", "k"]), ("🇳🇴🇨🇦", vec!["🇳🇴", "🇨🇦"]), ("سلام", vec!["سلام"]), ("", vec![])] {
            assert_eq!(super::letters(word).into_iter().map(|(_, l)| l).collect::<Vec<_>>(), want);
        }
        let out: Vec<_> = w.rt.elements().into_iter().filter(|e| e.path.contains("/run") && e.rect[0] + e.rect[2] > 201.0).map(|e| (e.path, e.rect)).collect();
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn it_can_play_again_and_is_plain_text_when_nothing_moves() {
        let mut w = window(Host { words: "Once more", ..Host::default() }, view, |_, _, _| false);
        w.wait(1.5);
        w.rt.update(|s, _| s.text.replay());
        w.rt.frame(0.0);
        assert!(pieces(&w).iter().all(|(_, o)| *o == 0.0), "{:?}", pieces(&w));
        w.wait(1.5);
        assert!(pieces(&w).iter().all(|(_, o)| *o > 0.99));
        let w = window(Host { words: "Once more", still: true, ..Host::default() }, view, |_, _, _| false);
        assert!(pieces(&w).iter().all(|p| *p == ("Once more".to_owned(), 1.0)), "{:?}", pieces(&w));
    }
}
