//! Reaction bar: like, comment, repost and share as a row of quiet chips. A press marks one as yours:
//! its icon pops and fills, and the count rolls to its new number while the chip glides to its width.

use super::icons::icon;
use super::{Lens, Style, figures, glide, glyph, grouped, play, pressable, soft, ui, wash};
use crate::render::Skin;
use rune::{Beat, El, Icon, TextStyle, Tx, row};
use rune_kit::RollingText;
use std::rc::Rc;

icon!(LIKE, "1.65", r#"<g transform="scale(0.6667)"><path d="M19.46 4c-2.68-1.65-5.02-.99-6.43.07-.57.43-.86.65-1.03.65s-.46-.22-1.03-.65C9.56 3.01 7.22 2.35 4.54 4 1.02 6.15.22 13.27 8.34 19.28 9.89 20.43 10.66 21 12 21s2.11-.57 3.66-1.72C23.78 13.27 22.98 6.15 19.46 4Z"/></g>"#);
icon!(LIKED, "1.65", r#"<g transform="scale(0.6667)"><path fill="currentColor" d="M19.46 4c-2.68-1.65-5.02-.99-6.43.07-.57.43-.86.65-1.03.65s-.46-.22-1.03-.65C9.56 3.01 7.22 2.35 4.54 4 1.02 6.15.22 13.27 8.34 19.28 9.89 20.43 10.66 21 12 21s2.11-.57 3.66-1.72C23.78 13.27 22.98 6.15 19.46 4Z"/></g>"#);
icon!(COMMENT, "1.65", r#"<g transform="scale(0.6667)"><path d="M12 21.5c5.52 0 10-4.25 10-9.5S17.52 2.5 12 2.5 2 6.75 2 12c0 1.36.3 2.65.84 3.82.15.31.2.66.1 1l-.6 2.23a1.08 1.08 0 0 0 1.6 1.59l2.22-.6c.34-.09.69-.04 1 .1 1.17.55 2.46.86 4.84.86Z"/></g>"#);
icon!(COMMENTED, "1.65", r#"<g transform="scale(0.6667)"><path fill="currentColor" d="M12 21.5c5.52 0 10-4.25 10-9.5S17.52 2.5 12 2.5 2 6.75 2 12c0 1.36.3 2.65.84 3.82.15.31.2.66.1 1l-.6 2.23a1.08 1.08 0 0 0 1.6 1.59l2.22-.6c.34-.09.69-.04 1 .1 1.17.55 2.46.86 4.84.86Z"/></g>"#);
icon!(REPOST, "1.65", r#"<g transform="scale(0.6667)"><path d="M16.5 3.5 19 6l-2.5 2.5"/><path d="M19 6H8a4 4 0 0 0-4 4v1"/><path d="M7.5 20.5 5 18l2.5-2.5"/><path d="M5 18h11a4 4 0 0 0 4-4v-1"/></g>"#);
icon!(SHARE, "1.65", r#"<g transform="scale(0.6667)"><path d="M21 3 10.5 13.5"/><path d="M21 3 14.6 20.6a.5.5 0 0 1-.93.05L10.5 13.5 3.35 10.33a.5.5 0 0 1 .05-.93Z"/></g>"#);

/// A press: the icon shrinks, springs past its size and settles.
const POP: &[Beat] = &[Beat::new(0.0), Beat::new(0.11).scale(0.75), Beat::new(0.22).scale(1.12), Beat::new(0.32)];

/// What a person can do with a post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Like,
    Comment,
    Repost,
    Share,
}

impl Reaction {
    fn words(self) -> [&'static str; 3] {
        match self {
            Reaction::Like => ["Like", "like", "likes"],
            Reaction::Comment => ["Comment", "comment", "comments"],
            Reaction::Repost => ["Repost", "repost", "reposts"],
            Reaction::Share => ["Share", "share", "shares"],
        }
    }

    fn icon(self, mine: bool) -> &'static Icon {
        match (self, mine) {
            (Reaction::Like, false) => &LIKE,
            (Reaction::Like, true) => &LIKED,
            (Reaction::Comment, false) => &COMMENT,
            (Reaction::Comment, true) => &COMMENTED,
            (Reaction::Repost, _) => &REPOST,
            (Reaction::Share, _) => &SHARE,
        }
    }
}

/// How many reacted, and whether the person did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactionCount {
    pub count: u64,
    pub mine: bool,
}

/// The reactions a bar offers, in order, with their counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReactionBarState {
    items: Vec<(Reaction, ReactionCount, u32)>,
}

impl ReactionBarState {
    /// Each reaction once, with its count and whether it is already the person's own.
    pub fn new(items: impl IntoIterator<Item = (Reaction, u64, bool)>) -> ReactionBarState {
        let mut state = ReactionBarState::default();
        for (r, count, mine) in items {
            if state.get(r).is_none() {
                state.items.push((r, ReactionCount { count, mine }, 0));
            }
        }
        state
    }

    pub fn get(&self, r: Reaction) -> Option<ReactionCount> {
        self.items.iter().find(|(i, ..)| *i == r).map(|(_, c, _)| *c)
    }

    /// The server's own count, when it arrives; it rolls there.
    pub fn set(&mut self, r: Reaction, now: ReactionCount) {
        if let Some((_, c, _)) = self.items.iter_mut().find(|(i, ..)| *i == r) {
            *c = now;
        }
    }

    fn toggle(&mut self, r: Reaction) -> Option<ReactionCount> {
        let (_, c, presses) = self.items.iter_mut().find(|(i, ..)| *i == r)?;
        *c = ReactionCount { count: if c.mine { c.count.saturating_sub(1) } else { c.count.saturating_add(1) }, mine: !c.mine };
        *presses += 1;
        Some(*c)
    }
}

type Reacted<S> = Rc<dyn Fn(&mut S, Reaction, ReactionCount, &mut Tx)>;

/// The bar for a [`ReactionBarState`]. It wraps where it does not fit.
pub struct ReactionBar<'a, S> {
    key: String,
    state: &'a ReactionBarState,
    at: Lens<S, ReactionBarState>,
    style: Style,
    on_react: Option<Reacted<S>>,
}

impl<'a, S: 'static> ReactionBar<'a, S> {
    /// `key` is this bar's own in the whole window: the counts remember what they rolled from by it.
    pub fn new(key: impl Into<String>, state: &'a ReactionBarState, at: impl Fn(&mut S) -> &mut ReactionBarState + 'static) -> Self {
        ReactionBar { key: key.into(), state, at: Rc::new(at), style: Style::default(), on_react: None }
    }

    /// [`Style::Tray`] sets larger icons in one pill, each in a colour of its own once pressed.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host each press, with the count it made.
    pub fn on_react(mut self, f: impl Fn(&mut S, Reaction, ReactionCount, &mut Tx) + 'static) -> Self {
        self.on_react = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let chips = self.state.items.iter().map(|(r, c, presses)| self.chip(*r, *c, *presses, k));
        let e = row().key(self.key.clone()).role("group").label("Reactions").flex_wrap().center_y().motion(glide(k));
        let e = match self.style {
            Style::Clean => e.gap(4.0),
            Style::Tray => k.lit(e.justify_center().gap(2.0).px(10.0).py(4.0).radius(25.0).fill(k.surface).border(1.0, k.divider), false),
        };
        e.children(chips)
    }

    fn chip(&self, r: Reaction, c: ReactionCount, presses: u32, k: &Skin) -> El {
        let [verb, one, many] = r.words();
        let clean = self.style == Style::Clean;
        let tone = match r {
            _ if clean => k.accent,
            Reaction::Like => k.c.danger.fg,
            Reaction::Comment => k.c.info.fg,
            Reaction::Repost => k.c.success.fg,
            Reaction::Share => k.c.text_strong,
        };
        let label = match c.count {
            0 => verb.to_owned(),
            1 => format!("{verb}, 1 {one}"),
            n => format!("{verb}, {} {many}", grouped(n)),
        };
        let (size, font): (f32, TextStyle) = if clean { (16.0, ui(500.0)) } else { (22.0, TextStyle::new(14.0, 500.0).lh(20.0)) };
        let ink = if c.mine { tone } else { k.c.text_weak };
        let mark = play(row().size(size, size), k, presses, POP, 0.0).child(glyph(r.icon(c.mine), size, ink));
        let count = RollingText::new(format!("{}-{one}", self.key), if c.count > 0 { short(c.count) } else { String::new() }).value(c.count as f64).font(figures(font)).color(ink);
        // Without a count the gap goes too, so the chip is as wide as its icon asks.
        let count = row().key("count").pl(if c.count > 0 { 6.0 } else { 0.0 }).pr(if c.count > 0 { 2.0 } else { 0.0 }).motion(glide(k)).a11y_hidden().child(count.build(k));
        let e = row().key(one).center().motion(glide(k));
        let e = if clean {
            let e = e.h(28.0).px(8.0).radius(6.0);
            if c.mine { e.fill(soft(k, tone)).border(1.0, tone.alpha(0.4)) } else { e.border(1.0, k.divider) }
        } else {
            e.h(42.0).min_w(42.0).px(10.0).radius(21.0)
        };
        let (at, told) = (self.at.clone(), self.on_react.clone());
        let e = pressable(e, k, label).checked(c.mine).hover(wash(k)).on_press_tx(move |s: &mut S, tx| {
            if let Some(now) = at(s).toggle(r)
                && let Some(f) = &told
            {
                f(s, r, now, tx);
            }
        });
        // The chip says "1.2K"; its tooltip says how many exactly.
        let e = if c.count >= 1000 { e.help(format!("{} {many}", grouped(c.count))) } else { e };
        e.child(mark).child(count)
    }
}

/// `999`, `1.2K`, `12K`, `1M`: whole thousands from ten thousand on, a tenth elsewhere.
fn short(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let mut unit = 0;
    let mut v = n as f64;
    while v >= 1000.0 && unit < 4 {
        v /= 1000.0;
        unit += 1;
        // Rounded here, so 999,950 is "1M" and not "1000K".
        v = if (unit == 1 && v >= 10.0) || v >= 999.95 { v.round() } else { v };
    }
    let tenths = (v * 10.0).round() / 10.0;
    format!("{tenths}{}", ["", "K", "M", "B", "T"][unit])
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        bar: ReactionBarState,
        told: Vec<(Reaction, u64, bool)>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        ReactionBar::new("bar", &s.bar, |s: &mut Host| &mut s.bar).on_react(|s, r, c, _| s.told.push((r, c.count, c.mine))).build(&skin())
    }

    fn open() -> Window<Host> {
        let bar = ReactionBarState::new([(Reaction::Like, 1283, false), (Reaction::Comment, 1, true), (Reaction::Share, 0, false), (Reaction::Like, 5, false)]);
        window(Host { bar, told: Vec::new() }, view, |_, _, _| false)
    }

    #[test]
    fn counts_are_short_and_never_read_1000k() {
        let want = [(0, "0"), (999, "999"), (1000, "1K"), (1234, "1.2K"), (9_960, "10K"), (12_345, "12K"), (999_499, "999K"), (999_950, "1M"), (1_250_000, "1.3M"), (12_345_678, "12.3M"), (999_960_000, "1B")];
        for (n, s) in want {
            assert_eq!(short(n), s, "{n}");
        }
    }

    #[test]
    fn a_press_counts_up_and_a_second_takes_it_back() {
        let mut w = open();
        w.press("Like, 1,283 likes");
        assert!(w.shows("Like, 1,284 likes"), "{:?}", w.read());
        w.press("Like, 1,284 likes");
        w.press("Comment, 1 comment");
        assert_eq!(w.rt.state.told, [(Reaction::Like, 1284, true), (Reaction::Like, 1283, false), (Reaction::Comment, 0, false)]);
        w.wait(1.0);
        assert!(w.read().contains(&"Button Comment".to_owned()), "at none the name has no count: {:?}", w.read());
    }

    #[test]
    fn the_keyboard_reaches_every_reaction_once() {
        let mut w = open();
        for name in ["Like, 1,283 likes", "Comment, 1 comment", "Share"] {
            w.tab_to(name);
            w.key(Key::Enter);
        }
        assert_eq!(w.rt.state.told.len(), 3);
        assert_eq!(w.rt.state.bar.get(Reaction::Share), Some(ReactionCount { count: 1, mine: true }));
    }
}
