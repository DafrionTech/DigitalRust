//! One-time code input: a box for each character over one real text field, so typing, Backspace, paste
//! and a screen reader all work as in any field. A ring glides to where the next character goes. While
//! the code is checked a light passes over the boxes; a wrong one clears itself, a right one folds the
//! boxes into a chip that says so. A new code can be asked for once a countdown is over.

use super::form_field::FormField;
use super::{Lens, ease, figures, glide, pressable, rise, says, small, soft, tick, ui, wash};
use crate::render::Skin;
use dionysus_theme::TYPE;
use rune::{Autofill, ClipboardContent, Color, El, Drag, InputMode, Key, KeyEvent, LiveRegion, LoopSpec, Mods, Phase, TextEdit, Tx, col, el, row, text, text_input};
use std::rc::Rc;

/// More boxes than this are too small to read.
const MOST: usize = 24;
/// How long a wrong code stands before it clears.
const STANDS: f64 = 0.7;

/// How a code stands with the host.
#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Open,
    Checking,
    Wrong(String),
    Right,
}

/// The code of an [`OtpInput`], and how it stands.
#[derive(Clone)]
pub struct OtpInputState {
    /// The field under the boxes; it always selects the character of the current box.
    edit: TextEdit,
    code: String,
    length: usize,
    letters: bool,
    /// The current box.
    at: usize,
    stage: Stage,
    clears: Option<f64>,
    /// The first character of the last paste, from which they appear one after another.
    pasted: usize,
    /// Seconds between two codes, and when the next may be asked for.
    wait: Option<u64>,
    due: Option<f64>,
    left: u64,
    width: f32,
}

impl Default for OtpInputState {
    /// Six digits, the usual length.
    fn default() -> Self {
        OtpInputState { edit: TextEdit::default(), code: String::new(), length: 6, letters: false, at: 0, stage: Stage::Open, clears: None, pasted: usize::MAX, wait: None, due: None, left: 0, width: 0.0 }
    }
}

impl OtpInputState {
    /// A code of `length` digits, 1 to 24.
    pub fn new(length: usize) -> OtpInputState {
        OtpInputState { length: length.clamp(1, MOST), ..OtpInputState::default() }
    }

    /// Letters count too, as capitals.
    pub fn letters(mut self) -> Self {
        self.letters = true;
        self
    }

    /// A new code can be asked for `seconds` after the last; the first poll starts the countdown.
    pub fn resend_after(mut self, seconds: u64) -> Self {
        (self.wait, self.left) = (Some(seconds), seconds);
        self
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// Another code, set by the host.
    pub fn set_code(&mut self, code: &str) {
        self.clears = None;
        self.put(self.clean(code), self.length);
    }

    /// The host checks the code now.
    pub fn check(&mut self) {
        (self.stage, self.clears) = (Stage::Checking, None);
    }

    /// It was wrong, as `why` says: it stands a moment and clears for another try.
    pub fn wrong(&mut self, why: &str, tx: &mut Tx) {
        self.stage = Stage::Wrong(why.into());
        let due = tx.clock() + STANDS;
        self.clears = Some(due);
        tx.wake_at(due);
    }

    /// It was right.
    pub fn right(&mut self) {
        (self.stage, self.clears) = (Stage::Right, None);
    }

    /// Empty and open again.
    pub fn reset(&mut self) {
        (self.stage, self.clears) = (Stage::Open, None);
        self.put(String::new(), 0);
    }

    /// Whether it takes characters now.
    fn takes(&self) -> bool {
        matches!(self.stage, Stage::Open | Stage::Wrong(_)) && self.clears.is_none()
    }

    /// Only what a code is made of: the space and the dash of "482-913" fall away.
    fn clean(&self, words: &str) -> String {
        words.chars().filter_map(digit).filter(|c| c.is_ascii_digit() || (self.letters && c.is_ascii_alphanumeric())).map(|c| c.to_ascii_uppercase()).collect()
    }

    /// Takes `code` with the box `at` current; whether it is whole now and was not the same before.
    fn put(&mut self, mut code: String, at: usize) -> bool {
        code.truncate(self.length);
        let same = self.code.bytes().zip(code.bytes()).take_while(|(a, b)| a == b).count();
        self.pasted = if code.len() > self.code.len() + 1 { same } else { usize::MAX };
        if !code.is_empty() && matches!(self.stage, Stage::Wrong(_)) {
            self.stage = Stage::Open;
        }
        let whole = code.len() == self.length && code != self.code;
        self.edit.replace_text(code.clone());
        self.code = code;
        self.go(at);
        whole
    }

    fn go(&mut self, at: usize) {
        self.at = at.min(self.code.len()).min(self.length - 1);
        self.edit.set_selection(self.at, (self.at + 1).min(self.code.len()));
    }

    /// The field changed under the boxes.
    fn typed(&mut self) -> bool {
        let caret = self.clean(&self.edit.text[..self.edit.range().1]).len();
        self.put(self.clean(&self.edit.text), caret)
    }

    /// A whole code replaces everything, a part of one is written from the current box on.
    fn paste(&mut self, words: &str) -> bool {
        let new = self.clean(words);
        if new.is_empty() || new.len() >= self.length {
            return !new.is_empty() && self.put(new, self.length);
        }
        let end = self.at + new.len();
        let code = format!("{}{new}{}", &self.code[..self.at], self.code.get(end..).unwrap_or_default());
        self.put(code, end)
    }

    /// Clears a wrong code once it has stood, and counts down to the next one.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(due) = self.clears {
            if now >= due {
                self.clears = None;
                self.put(String::new(), 0);
                changed = true;
            } else {
                tx.wake_at(due);
            }
        }
        if let (Some(wait), true) = (self.wait, self.left > 0) {
            let due = *self.due.get_or_insert(now + wait as f64);
            let left = (due - now).max(0.0).ceil() as u64;
            changed |= left != self.left;
            self.left = left;
            if left == 0 {
                self.due = None;
                tx.announce("You can ask for a new code now", LiveRegion::Polite);
            } else {
                tx.wake_at(due - (left - 1) as f64);
            }
        }
        changed
    }
}

/// The ASCII digit a digit of another script stands for; any other character as it is.
pub(crate) fn digit(c: char) -> Option<char> {
    let n = u32::from(c);
    // Arabic, Persian and full-width digits.
    [0x660, 0x6F0, 0xFF10].into_iter().find(|zero| (*zero..zero + 10).contains(&n)).map_or(Some(c), |zero| char::from_digit(n - zero, 10))
}

/// "0:24", "1:05:00".
fn clock(s: u64) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

type Told<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The boxes for a code. `key` is unique in the window.
pub struct OtpInput<'a, S> {
    key: String,
    state: &'a OtpInputState,
    at: Lens<S, OtpInputState>,
    field: FormField,
    gap_after: Option<usize>,
    done: String,
    on_whole: Option<Told<S>>,
    on_resend: Option<super::Ask<S>>,
}

impl<'a, S: 'static> OtpInput<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a OtpInputState, at: impl Fn(&mut S) -> &mut OtpInputState + 'static) -> Self {
        OtpInput { key: key.into(), state, at: Rc::new(at), field, gap_after: None, done: "Verified".into(), on_whole: None, on_resend: None }
    }

    /// A dash after `n` boxes: 3 for "482-913".
    pub fn dash_after(mut self, n: usize) -> Self {
        self.gap_after = Some(n);
        self
    }

    /// What the chip says after a right code; "Verified" unless set.
    pub fn done(mut self, words: impl Into<String>) -> Self {
        self.done = words.into();
        self
    }

    /// The last box was filled. The host calls [`OtpInputState::check`] and then says how it was.
    pub fn on_whole(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_whole = Some(Rc::new(f));
        self
    }

    /// Offers "Resend code" under the boxes, after [`OtpInputState::resend_after`].
    pub fn on_resend(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_resend = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let t = self.state;
        let (n, disabled) = (t.length, self.field.is_disabled());
        let dash = self.gap_after.filter(|d| (1..n).contains(d));
        let extra = if dash.is_some() { DASH + GAP } else { 0.0 };
        // As wide as they are drawn best, narrower where the place is.
        let room = if t.width > 0.0 { t.width } else { f32::MAX };
        let w = ((room - extra - GAP * (n - 1) as f32) / n as f32).clamp(14.0, BOX).floor();
        let h = (w * 1.1).round();
        let x = |i: usize| i as f32 * (w + GAP) + if dash.is_some_and(|d| i >= d) { extra } else { 0.0 };
        let (total, radius) = (x(n - 1) + w, k.geometry.field_radius.min(w * 0.25));
        let right = t.stage == Stage::Right;
        let takes = t.takes() && !disabled;

        let mut slots = el().key("slots").size(total, h).child(self.input(takes));
        for i in 0..n {
            slots = slots.child(self.slot(k, i, [if right { (total - w) / 2.0 } else { x(i) }, w, h, radius]));
        }
        if let Some(d) = dash {
            slots = slots.child(el().key("dash").absolute(x(d) - GAP - DASH, h / 2.0).size(DASH, 1.0).fill(k.c.text_weak).opacity(if right { 0.0 } else { 1.0 }).a11y_hidden());
        }
        // Where the next character goes: while it has the focus, and in the middle of a code.
        let ring = takes && (t.edit.focused || (!t.code.is_empty() && t.code.len() < n));
        let blinks = ring && t.edit.focused && t.at == t.code.len();
        let caret = blinks.then(|| {
            let e = el().key("caret").size(1.5, (h * 0.42).round()).radius(1.0).fill(k.accent);
            if k.motion.continuous { e.looping(LoopSpec::opacity(1.1, 0.0, 0.1, 1.0)) } else { e }
        });
        let width = k.geometry.focus_width;
        slots = slots.child(el().key("ring").absolute(x(t.at), 0.0).size(w, h).radius(radius).border(width, k.c.border_focus).center().opacity(if ring { 1.0 } else { 0.0 }).motion(glide(k)).a11y_hidden().children(caret));
        // One frame as wide as all the boxes closes to its words.
        let words = rune::text::measure(&self.done, &[], ui(500.0), None).0 + 16.0 + 6.0 + 26.0;
        let chip = if right { words } else { total };
        let done = right.then(|| row().key("words").gap(6.0).center_y().child(tick(k, 16.0, 1.8, k.c.success.fg)).child(text(self.done.clone()).font(ui(500.0)).color(k.c.text_strong)).transition(rise(k, 0.0)));
        slots = slots.child(row().key("chip").absolute((total - chip) / 2.0, 0.0).size(chip, h).center().radius(radius).fill(soft(k, k.c.success.fg)).border(1.0, k.c.success.fg.alpha(0.4)).opacity(if right { 1.0 } else { 0.0 }).motion(glide(k)).a11y_hidden().children(done));

        let said = match &t.stage {
            Stage::Checking => "Checking the code".to_owned(),
            Stage::Right => self.done.clone(),
            _ => String::new(),
        };
        if takes {
            let (at, to) = (self.at.clone(), self.input_key());
            let ends: Vec<f32> = (0..n).map(|i| x(i) + w + GAP / 2.0).collect();
            // A press takes the box under it, never one past the first empty one.
            slots = slots.preserve_focus_on_press(true).on_drag(move |s: &mut S, d: &mut Drag, tx| {
                if d.phase == Phase::Down {
                    at(s).go(ends.iter().position(|end| d.x < *end).unwrap_or(ends.len()));
                    tx.focus(to.clone(), false);
                }
            });
        }
        let (at, resend) = (self.at.clone(), self.resend(k));
        let boxes = row().key("boxes").w_full().busy(t.stage == Stage::Checking).child(says(said)).child(slots).on_layout(move |s: &mut S, [_, _, w, _]| {
            let t = at(s);
            if (t.width - w).abs() >= 1.0 {
                t.width = w;
            }
        });
        let field = match &t.stage {
            Stage::Wrong(why) => self.field.error(why.clone()),
            _ => self.field,
        };
        col().key(self.key.clone()).w_full().gap(10.0).child(field.around(k, format!("{}-field", self.key), boxes)).children(resend)
    }

    fn input_key(&self) -> String {
        format!("{}-input", self.key)
    }

    /// The real field, under the boxes and unseen.
    fn input(&self, takes: bool) -> El {
        let t = self.state;
        let kind = match (t.letters, t.length) {
            (false, 1) => "digit",
            (false, _) => "digits",
            (true, 1) => "character",
            (true, _) => "characters",
        };
        let (edit, moved, typed, pasted, told) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone(), self.on_whole.clone());
        let tell = Rc::new(move |s: &mut S, whole: bool, code: String, tx: &mut Tx| {
            if let (true, Some(f)) = (whole, &told) {
                f(s, &code, tx);
            }
        });
        let tell_pasted = tell.clone();
        text_input(&t.edit, ui(400.0))
            .single_line()
            .key(self.input_key())
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .color(Color::TRANSPARENT)
            .caret(Color::TRANSPARENT, Color::TRANSPARENT)
            .no_focus_ring()
            .label(format!("{}, {} {kind}", self.field.name(), t.length))
            .description(self.field.about())
            .invalid(matches!(t.stage, Stage::Wrong(_)))
            .disabled(self.field.is_disabled())
            .read_only(!takes)
            .input_mode(if t.letters { InputMode::Text } else { InputMode::Numeric })
            .autofill(Autofill::OneTimeCode)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_input_change(move |s: &mut S, tx| {
                let t = typed(s);
                let (whole, code) = (t.typed(), t.code.clone());
                tell(s, whole, code, tx);
            })
            .on_input_paste(move |s: &mut S, words: &ClipboardContent, tx| {
                let t = pasted(s);
                if t.takes() {
                    let (whole, code) = (t.paste(words.text()), t.code.clone());
                    tell_pasted(s, whole, code, tx);
                }
                true
            })
            .on_input_key(move |s: &mut S, ev: &KeyEvent, _| {
                let t = moved(s);
                // The current box's character is selected, so a key that is none of the code's would
                // take it away.
                if let Key::Text(c) = &ev.key
                    && !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt)
                    && t.clean(c).is_empty()
                {
                    return true;
                }
                let to = match ev.key {
                    _ if ev.mods != Mods::default() => return false,
                    Key::Left => t.at.saturating_sub(1),
                    Key::Right => t.at + 1,
                    Key::Home | Key::Up => 0,
                    Key::End | Key::Down => t.length,
                    _ => return false,
                };
                t.go(to);
                true
            })
    }

    fn slot(&self, k: &Skin, i: usize, [x, w, h, radius]: [f32; 4]) -> El {
        let t = self.state;
        let (wrong, checking) = (matches!(t.stage, Stage::Wrong(_)), t.stage == Stage::Checking);
        let ink = match () {
            () if wrong => k.c.danger.fg,
            () if checking => k.c.text_weak,
            () => k.c.text_strong,
        };
        let font = if w < 30.0 { ui(600.0) } else { k.ty(TYPE.h2).lh(24.0) };
        let shown = t.code.get(i..i + 1).map(|c| {
            // Pasted characters come one after another.
            let late = if k.motion.overlay > 0.0 { i.saturating_sub(t.pasted) as f32 * 0.045 } else { 0.0 };
            text(c.to_owned()).key(format!("{i}{c}")).font(figures(font)).color(ink).transition(rise(k, 5.0)).transition_motion(ease(k, 0.28), ease(k, 0.2)).enter_delay(late)
        });
        let e = el().key(format!("box{i}")).absolute(x, 0.0).size(w, h).radius(radius).center().motion(glide(k)).a11y_hidden();
        let e = match () {
            () if wrong => e.fill(soft(k, k.c.danger.fg)).border(1.0, k.c.danger.fg.alpha(0.5)),
            () if checking => e.fill(wash(k)).border(1.0, k.divider),
            () => e.fill(k.c.bg_base).border(1.0, k.c.border_base),
        };
        let e = if t.stage == Stage::Right { e.opacity(0.0) } else { e };
        // A light over each box in turn.
        let light = (checking && k.motion.continuous).then(|| {
            let (shine, slide) = (k.c.text_strong.alpha(0.12), LoopSpec::slide(1.3, [-1.2, 0.0], [1.2, 0.0]));
            el().key("light").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.2, shine.alpha(0.0)), (0.5, shine), (0.8, shine.alpha(0.0))]).looping(LoopSpec { delay: i as f64 * 0.07, ..slide })
        });
        e.clip_rounded(radius).children(shown).children(light)
    }

    /// "Didn't get a code?", with the time to wait or the button.
    fn resend(&self, k: &Skin) -> Option<El> {
        let (t, f) = (self.state, self.on_resend.clone()?);
        if t.stage == Stage::Right {
            return None;
        }
        let words = |w: &str| text(w.to_owned()).font(small(400.0)).color(k.c.text_weak);
        let then = if t.left > 0 {
            row().key("wait").transition(rise(k, 3.0)).child(words(&format!("Resend in {}", clock(t.left))).font(figures(small(400.0))))
        } else {
            let (at, dead) = (self.at.clone(), self.field.is_disabled() || t.stage == Stage::Checking);
            let e = pressable(row().key("resend").px(4.0).ml(-4.0).py(2.0).my(-2.0).radius(4.0).transition(rise(k, 3.0)), k, "Resend code").child(text("Resend code").font(small(500.0)).color(k.link).a11y_hidden());
            if dead {
                e.disabled(true).focusable(false).layer_opacity(0.5)
            } else {
                e.on_press_tx(move |s: &mut S, tx| {
                    let t = at(s);
                    t.left = t.wait.unwrap_or(0);
                    tx.announce("A new code is on its way", LiveRegion::Polite);
                    f(s, tx);
                })
            }
        };
        Some(row().key("again").gap(6.0).child(words("Didn't get a code?")).child(then))
    }
}

/// A box at its best size, the space between two, and the dash's length.
const BOX: f32 = 40.0;
const GAP: f32 = 8.0;
const DASH: f32 = 8.0;

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        otp: OtpInputState,
        whole: Vec<String>,
        resent: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        OtpInput::new("otp", FormField::new("Code"), &s.otp, |s: &mut Host| &mut s.otp)
            .dash_after(3)
            .on_whole(|s, code, _| {
                s.whole.push(code.into());
                s.otp.check();
            })
            .on_resend(|s, _| s.resent += 1)
            .build(&skin())
    }

    fn open(otp: OtpInputState) -> Window<Host> {
        let mut w = window(Host { otp, ..Host::default() }, view, |s, now, tx| s.otp.poll(now, tx));
        w.tab_to("Code, 6 digits");
        w
    }

    fn keys(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
        }
    }

    #[test]
    fn typing_fills_the_boxes_and_the_last_one_hands_the_code_over() {
        let mut w = open(OtpInputState::new(6));
        keys(&mut w, "48x-2");
        assert_eq!((w.rt.state.otp.code(), w.rt.state.otp.at), ("482", 3), "only digits count");
        w.key(Key::Left);
        w.key(Key::Left);
        keys(&mut w, "7");
        assert_eq!((w.rt.state.otp.code(), w.rt.state.otp.at), ("472", 2), "a digit takes the place of the one under the ring");
        w.key(Key::Backspace);
        w.key(Key::End);
        assert_eq!((w.rt.state.otp.code(), w.rt.state.otp.at), ("47", 2));
        w.key(Key::Backspace);
        keys(&mut w, "82913");
        assert_eq!(w.rt.state.whole, ["482913"]);
        keys(&mut w, "0");
        assert_eq!(w.rt.state.otp.code(), "482913", "nothing is typed while it is checked");
    }

    #[test]
    fn a_pasted_code_is_cleaned_and_a_part_is_written_from_the_box_on() {
        let mut w = open(OtpInputState::new(6));
        keys(&mut w, "11");
        w.rt.paste("22 3");
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.otp.code(), "11223");
        w.rt.paste("４８２-٩١٣");
        w.rt.frame(0.0);
        assert_eq!((w.rt.state.otp.code(), w.rt.state.whole.clone()), ("482913", vec!["482913".to_owned()]));
        assert_eq!(OtpInputState::new(4).letters().clean("ab-12"), "AB12");
    }

    #[test]
    fn a_wrong_code_clears_itself_and_a_right_one_says_so() {
        let mut w = open(OtpInputState::new(6));
        keys(&mut w, "123456");
        w.rt.update(|s, tx| s.otp.wrong("That code didn't work", tx));
        w.wait(0.3);
        assert!(w.shows("That code didn't work") && w.rt.state.otp.code() == "123456");
        w.wait(0.8);
        assert!(w.shows("That code didn't work") && w.rt.state.otp.code().is_empty());
        keys(&mut w, "1");
        w.wait(0.5);
        assert!(!w.shows("That code didn't work"), "it goes as the next try begins");
        w.rt.update(|s, _| s.otp.right());
        w.wait(0.5);
        assert!(w.shows("Verified") && !w.shows("Resend"), "{:?}", w.drawn());
    }

    #[test]
    fn a_new_code_can_be_asked_for_after_the_countdown() {
        let mut w = open(OtpInputState::new(6).resend_after(5));
        w.wait(2.5);
        assert!(w.shows("Resend in 0:03"), "{:?}", w.drawn());
        w.wait(3.0);
        w.press("Resend code");
        w.wait(0.1);
        assert_eq!(w.rt.state.resent, 1);
        assert!(w.shows("Resend in 0:05"), "{:?}", w.drawn());
        assert_eq!([clock(24), clock(3900)], ["0:24", "1:05:00"]);
    }

    #[test]
    fn what_the_host_says_after_a_wrong_code_holds() {
        let mut w = open(OtpInputState::new(6));
        let wrong = |w: &mut Window<Host>| {
            keys(w, "123456");
            w.rt.update(|s, tx| s.otp.wrong("No", tx));
            w.wait(0.2);
        };
        wrong(&mut w);
        w.rt.update(|s, _| s.otp.reset());
        keys(&mut w, "7");
        assert_eq!(w.rt.state.otp.code(), "7", "it is open again at once");
        w.rt.update(|s, _| s.otp.reset());
        wrong(&mut w);
        w.rt.update(|s, _| s.otp.set_code("482913"));
        w.wait(1.0);
        assert_eq!(w.rt.state.otp.code(), "482913");
    }

    #[test]
    fn a_key_that_is_no_digit_leaves_the_one_under_the_ring() {
        let mut otp = OtpInputState::default();
        otp.set_code("123456");
        let mut w = open(otp);
        keys(&mut w, " a");
        w.rt.key(KeyEvent { key: Key::Text("A".into()), mods: Mods { shift: true, ..Mods::default() } });
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.otp.code(), "123456");
    }
}
