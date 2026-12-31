//! Rating: stars from one to five (or any number), or thumbs up and down for an agent's answer. The
//! pointer previews, a press sets it, a press on the chosen one takes it back. Each is a radio group:
//! one Tab stop, the arrows move and choose, Delete clears. A choice fills with a short pop.
//! [`stars_shown`] and [`thumbs_shown`] only show a value, stars to the nearest half.

use super::icons::icon;
use super::{Lens, play, pressable, ring};
use crate::render::Skin;
use rune::{Beat, Color, El, Icon, Key, KeyEvent, Tx, el, row};
use std::rc::Rc;

icon!(STAR, "1", r#"<path fill="currentColor" d="M8 1.9 9.8 5.7 14 6.25 10.95 9.15 11.7 13.3 8 11.3 4.3 13.3 5.05 9.15 2 6.25 6.2 5.7Z"/>"#);
icon!(THUMB, "1.7", r#"<g transform="scale(0.6667)"><path d="M7.5 10.5v9M7.5 10.5l3.3-6a1.8 1.8 0 0 1 3.3 1.2l-.6 3.8H18a2 2 0 0 1 2 2.3l-1.2 6.4a2 2 0 0 1-2 1.8H5a1 1 0 0 1-1-1v-7.5a1 1 0 0 1 1-1z"/></g>"#);
icon!(THUMB_FULL, "1.7", r#"<g transform="scale(0.6667)"><path fill="currentColor" d="M7.5 10.5l3.3-6a1.8 1.8 0 0 1 3.3 1.2l-.6 3.8H18a2 2 0 0 1 2 2.3l-1.2 6.4a2 2 0 0 1-2 1.8H5a1 1 0 0 1-1-1v-7.5a1 1 0 0 1 1-1z"/></g>"#);

/// A star that was chosen: from small, past its size, to rest.
const STAR_POP: &[Beat] = &[Beat::new(0.0).scale(0.6), Beat::new(0.23).scale(1.22), Beat::new(0.42)];
/// A thumb that was chosen also tips: about 12 degrees, up for a thumb up.
pub(super) const UP_POP: &[Beat] = &[Beat::new(0.0).scale(0.8), Beat::new(0.2).scale(1.2).rotate(-0.21), Beat::new(0.46)];
pub(super) const DOWN_POP: &[Beat] = &[Beat::new(0.0).scale(0.8), Beat::new(0.2).scale(1.2).rotate(0.21), Beat::new(0.46)];

/// Which thumb was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vote {
    Up,
    Down,
}

/// Stars of 14, 18 or 24 points; thumbs on buttons of 24, 28 or 32.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RatingSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl RatingSize {
    fn star(self) -> f32 {
        [14.0, 18.0, 24.0][self as usize]
    }

    /// A thumb's button and its icon.
    fn thumb(self) -> (f32, f32) {
        [(24.0, 14.0), (28.0, 16.0), (32.0, 18.0)][self as usize]
    }

    fn gap(self) -> f32 {
        if self == RatingSize::Small { 1.0 } else { 2.0 }
    }
}

/// The stars chosen, and what the pointer previews.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StarRatingState {
    value: Option<u8>,
    hover: Option<u8>,
    chosen: u32,
}

impl StarRatingState {
    pub fn new(value: Option<u8>) -> StarRatingState {
        StarRatingState { value: value.filter(|v| *v > 0), ..StarRatingState::default() }
    }

    pub fn value(&self) -> Option<u8> {
        self.value
    }

    fn choose(&mut self, value: Option<u8>) {
        self.value = value;
        self.chosen += u32::from(value.is_some());
    }
}

/// The thumb chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThumbRatingState {
    value: Option<Vote>,
    chosen: u32,
}

impl ThumbRatingState {
    pub fn new(value: Option<Vote>) -> ThumbRatingState {
        ThumbRatingState { value, chosen: 0 }
    }

    pub fn value(&self) -> Option<Vote> {
        self.value
    }

    fn choose(&mut self, value: Option<Vote>) {
        self.value = value;
        self.chosen += u32::from(value.is_some());
    }
}

type Changed<S, V> = Rc<dyn Fn(&mut S, Option<V>, &mut Tx)>;

/// Stars to press, for a [`StarRatingState`].
pub struct StarRating<'a, S> {
    key: String,
    state: &'a StarRatingState,
    at: Lens<S, StarRatingState>,
    max: u8,
    size: RatingSize,
    label: String,
    disabled: bool,
    required: bool,
    on_change: Option<Changed<S, u8>>,
}

impl<'a, S: 'static> StarRating<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a StarRatingState, at: impl Fn(&mut S) -> &mut StarRatingState + 'static) -> Self {
        StarRating { key: key.into(), state, at: Rc::new(at), max: 5, size: RatingSize::default(), label: "Rating".into(), disabled: false, required: false, on_change: None }
    }

    /// How many stars, 1 to 50.
    pub fn max(mut self, max: u8) -> Self {
        self.max = max.clamp(1, 50);
        self
    }

    pub fn size(mut self, size: RatingSize) -> Self {
        self.size = size;
        self
    }

    /// What is rated, for a screen reader.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A chosen value can be changed but not taken back.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Hands the host each new value; `None` when it is taken back.
    pub fn on_change(mut self, f: impl Fn(&mut S, Option<u8>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn setter(&self) -> Changed<S, u8> {
        let (at, told) = (self.at.clone(), self.on_change.clone());
        Rc::new(move |s, v, tx| {
            if at(s).value == v {
                return;
            }
            at(s).choose(v);
            if let Some(f) = &told {
                f(s, v, tx);
            }
        })
    }

    pub fn build(self, k: &Skin) -> El {
        let (max, required) = (self.max, self.required);
        let chosen = self.state.value.map(|v| v.min(max));
        let hover = self.state.hover.filter(|_| !self.disabled);
        let shown = hover.or(chosen).unwrap_or(0);
        let set = self.setter();
        let side = self.size.star();
        let pad = if self.size == RatingSize::Small { 2.0 } else { 3.0 };
        let stars = (1..=max).map(|i| {
            let star = star(k, side, if i <= shown { 1.0 } else { 0.0 }, hover == Some(i));
            // Every star up to the chosen one pops, one after the other.
            let n = if chosen.is_some_and(|c| i <= c) { self.state.chosen } else { 0 };
            let star = play(star, k, n, STAR_POP, f64::from(i - 1) * 0.04);
            let e = el()
                .key(format!("{}-star{i}", self.key))
                .padding(pad)
                .radius(6.0)
                .role("radio")
                .label(format!("{i} out of {max}"))
                .checked(chosen == Some(i))
                .position_in_set(i.into(), max.into())
                .focusable(!self.disabled)
                .focus_selected(i == chosen.unwrap_or(1))
                .disabled(self.disabled)
                .child(star);
            let at = self.at.clone();
            // Disabled too, so a pointer that leaves meanwhile is not remembered as still there.
            let e = e.on_hover_change(move |s: &mut S, inside, _| {
                let r = at(s);
                if inside {
                    r.hover = Some(i);
                } else if r.hover == Some(i) {
                    r.hover = None;
                }
            });
            if self.disabled {
                return e;
            }
            let set = set.clone();
            ring(k.held(e).press_on_return().press_scale(0.9), k, k.geometry.focus_offset).on_press_tx(move |s: &mut S, tx| set(s, if chosen == Some(i) && !required { None } else { Some(i) }, tx))
        });
        let e = row().key(self.key.clone()).role("radiogroup").label(self.label.clone()).gap(self.size.gap()).flex_wrap().focus_group().children(stars);
        if self.disabled {
            return e.aria_disabled(true).opacity(0.5);
        }
        let (at, key) = (self.at, self.key);
        e.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods.cmd || ev.mods.alt {
                return false;
            }
            let now = i16::from(chosen.unwrap_or(0));
            let to = match ev.key {
                Key::Delete | Key::Backspace if !required => {
                    set(s, None, tx);
                    return true;
                }
                Key::Home => 1,
                Key::End => max.into(),
                Key::Right | Key::Up => now + 1,
                Key::Left | Key::Down => now - 1,
                _ => return false,
            };
            // The arrows stop at both ends: past the last star is not the first.
            let to = to.clamp(1, max.into()) as u8;
            at(s).hover = None;
            set(s, Some(to), tx);
            tx.focus(format!("{key}-star{to}"), true);
            true
        })
    }
}

/// A value shown as stars, to the nearest half, read as one picture: "4.5 out of 5".
pub fn stars_shown(k: &Skin, value: Option<f32>, max: u8, size: RatingSize) -> El {
    let value = value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, max.into()));
    let shown = value.map_or(0.0, |v| (v * 2.0).round() / 2.0);
    let label = value.map_or("No rating".to_owned(), |v| format!("{} out of {max}", (v * 10.0).round() / 10.0));
    row().key("stars").gap(size.gap()).role("img").label(label).children((0..max).map(|i| star(k, size.star(), (shown - f32::from(i)).clamp(0.0, 1.0), false).key(format!("star{i}"))))
}

/// One star, `fill` of it lit from the left.
fn star(k: &Skin, side: f32, fill: f32, over: bool) -> El {
    let glyph = |ink: Color| super::glyph(&STAR, side, ink).absolute(0.0, 0.0);
    let e = el().size(side, side).a11y_hidden().scale(if over { 1.12 } else { 1.0 }).child(glyph(k.c.text_strong.alpha(if over { 0.3 } else { 0.2 })));
    if fill > 0.0 { e.child(el().key("lit").absolute(0.0, 0.0).size(side * fill, side).clip_soft(0.0).child(glyph(k.c.warning.fg))) } else { e }
}

/// Thumbs up and down to press, for a [`ThumbRatingState`].
pub struct ThumbRating<'a, S> {
    key: String,
    state: &'a ThumbRatingState,
    at: Lens<S, ThumbRatingState>,
    size: RatingSize,
    names: [String; 2],
    disabled: bool,
    on_change: Option<Changed<S, Vote>>,
}

impl<'a, S: 'static> ThumbRating<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a ThumbRatingState, at: impl Fn(&mut S) -> &mut ThumbRatingState + 'static) -> Self {
        ThumbRating { key: key.into(), state, at: Rc::new(at), size: RatingSize::default(), names: NAMES.map(str::to_owned), disabled: false, on_change: None }
    }

    pub fn size(mut self, size: RatingSize) -> Self {
        self.size = size;
        self
    }

    /// The two buttons' names, in place of "Good response" and "Bad response".
    pub fn names(mut self, up: &str, down: &str) -> Self {
        self.names = [up.into(), down.into()];
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Hands the host each new vote; `None` when it is taken back.
    pub fn on_change(mut self, f: impl Fn(&mut S, Option<Vote>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let chosen = self.state.value;
        let (at, told) = (self.at, self.on_change);
        let set: Changed<S, Vote> = Rc::new(move |s, v, tx| {
            if at(s).value == v {
                return;
            }
            at(s).choose(v);
            if let Some(f) = &told {
                f(s, v, tx);
            }
        });
        let (side, size) = self.size.thumb();
        let thumbs = [Vote::Up, Vote::Down].map(|v| {
            let on = chosen == Some(v);
            let name = self.names[v as usize].clone();
            let mark = thumb(v, size, on, if on { k.c.text_strong } else { k.c.text_weak });
            let mark = play(mark, k, if on { self.state.chosen } else { 0 }, if v == Vote::Up { UP_POP } else { DOWN_POP }, 0.0);
            let e = el().key(format!("{}-{v:?}", self.key)).size(side, side).center().radius(6.0);
            let e = if on { e.fill(k.c.text_strong.alpha(0.09)) } else { e };
            let e = if self.disabled { e.disabled(true) } else { pressable(e, k, name.clone()).help(name.clone()) };
            let e = e.role("radio").label(name).checked(on).position_in_set(v as usize + 1, 2).focus_selected(v == chosen.unwrap_or(Vote::Up)).child(mark);
            if self.disabled {
                return e;
            }
            let set = set.clone();
            e.on_press_tx(move |s: &mut S, tx| set(s, if on { None } else { Some(v) }, tx))
        });
        let e = row().key(self.key.clone()).role("radiogroup").label("Rate this response").gap(self.size.gap()).focus_group().children(thumbs);
        if self.disabled {
            return e.aria_disabled(true).opacity(0.5);
        }
        let key = self.key;
        e.on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            if ev.mods.cmd || ev.mods.alt {
                return false;
            }
            let at_up = tx.focused().is_none_or(|f| f.ends_with("-Up"));
            let to = match ev.key {
                Key::Delete | Key::Backspace => {
                    set(s, None, tx);
                    return true;
                }
                Key::Home => Vote::Up,
                Key::End => Vote::Down,
                Key::Left | Key::Right | Key::Up | Key::Down => if at_up { Vote::Down } else { Vote::Up },
                _ => return false,
            };
            set(s, Some(to), tx);
            tx.focus(format!("{key}-{to:?}"), true);
            true
        })
    }
}

pub(super) const NAMES: [&str; 2] = ["Good response", "Bad response"];

/// A vote that is only shown, read as one picture: "Rated: Good response".
pub fn thumbs_shown(k: &Skin, value: Option<Vote>, size: RatingSize) -> El {
    let label = value.map_or("Not rated".to_owned(), |v| format!("Rated: {}", NAMES[v as usize]));
    let thumbs = [Vote::Up, Vote::Down].map(|v| {
        let on = value == Some(v);
        thumb(v, size.thumb().1, on, if on { k.c.text_strong } else { k.c.text_weak.alpha(0.5) }).key(format!("{v:?}"))
    });
    row().key("thumbs").gap(size.gap()).role("img").label(label).children(thumbs)
}

/// A thumb, down being the same drawing turned round; full when chosen.
pub(super) fn thumb(v: Vote, size: f32, full: bool, ink: Color) -> El {
    let i: &'static Icon = if full { &THUMB_FULL } else { &THUMB };
    let mark = super::glyph(i, size, ink);
    el().size(size, size).a11y_hidden().child(if v == Vote::Down { mark.rotate(std::f32::consts::PI) } else { mark })
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, col};

    #[derive(Default)]
    struct Host {
        stars: StarRatingState,
        thumbs: ThumbRatingState,
        told: Vec<Option<u8>>,
        votes: Vec<Option<Vote>>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        col()
            .child(StarRating::new("stars", &s.stars, |s: &mut Host| &mut s.stars).on_change(|s, v, _| s.told.push(v)).build(k))
            .child(ThumbRating::new("thumbs", &s.thumbs, |s: &mut Host| &mut s.thumbs).on_change(|s, v, _| s.votes.push(v)).build(k))
            .child(stars_shown(k, Some(4.46), 5, RatingSize::Medium))
            .child(stars_shown(k, None, 5, RatingSize::Medium))
    }

    fn open() -> Window<Host> {
        window(Host::default(), view, |_, _, _| false)
    }

    #[test]
    fn a_press_sets_the_stars_and_a_second_takes_them_back() {
        let mut w = open();
        w.press("4 out of 5");
        w.press("2 out of 5");
        w.press("2 out of 5");
        assert_eq!(w.rt.state.told, [Some(4), Some(2), None]);
        assert_eq!(w.rt.state.stars.hover, Some(2), "the pointer still previews");
        w.rt.pointer_move(400.0, 600.0);
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.stars.hover, None);
    }

    #[test]
    fn the_arrows_choose_and_stop_at_both_ends() {
        let mut w = open();
        w.tab_to("1 out of 5");
        for key in [Key::Right, Key::Right, Key::End, Key::Right, Key::Left, Key::Home, Key::Down, Key::Delete, Key::Enter] {
            w.key(key);
        }
        assert_eq!(w.rt.state.told, [Some(1), Some(2), Some(5), Some(4), Some(1), None, Some(1)]);
        w.key(Key::Right);
        assert_eq!(w.focused(), "2 out of 5", "focus goes with the choice");
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Good response", "one Tab stop for all the stars");
    }

    #[test]
    fn thumbs_switch_with_the_arrows_and_clear() {
        let mut w = open();
        w.tab_to("Good response");
        for key in [Key::Enter, Key::Right, Key::Up, Key::End, Key::Backspace] {
            w.key(key);
        }
        w.press("Bad response");
        assert_eq!(w.rt.state.votes, [Some(Vote::Up), Some(Vote::Down), Some(Vote::Up), Some(Vote::Down), None, Some(Vote::Down)]);
    }

    #[test]
    fn a_shown_value_is_one_picture() {
        let w = open();
        assert!(w.shows("4.5 out of 5") && w.shows("No rating"), "{:?}", w.read());
    }

    #[test]
    fn disabled_stars_show_the_value_and_forget_the_pointer() {
        type Stars = (StarRatingState, bool);
        fn view(s: &Stars, _: &mut Cx<Stars>) -> El {
            col().child(StarRating::new("stars", &s.0, |s: &mut Stars| &mut s.0).disabled(s.1).build(&skin()))
        }
        let mut w = window((StarRatingState::default(), false), view, |_, _, _| false);
        w.press("5 out of 5");
        assert_eq!(w.rt.state.0.hover, Some(5));
        w.rt.update(|s, _| s.1 = true);
        w.rt.frame(0.0);
        w.rt.pointer_move(400.0, 600.0);
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.0.hover, None, "the pointer left while it was disabled");
    }
}
