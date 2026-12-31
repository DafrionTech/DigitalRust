//! Message actions: the small bar under an agent's message. Copy turns into a tick; Regenerate spins
//! once and, from two versions on, a "2 / 3" switcher unfolds beside it; the thumbs pop, and thumbs
//! down opens a short row that asks what went wrong; Read aloud becomes a tiny equalizer while it
//! plays. [`message_text`] crossfades the message itself when its version changes.

use super::icons::icon;
use super::rating::{DOWN_POP, NAMES, UP_POP};
use super::{Ask, COPIED, Lens, Moment, Style, Vote, card, copy_button, ease, figures, fold, glide, glyph, grouped, icons, play, pressable, rise, small, soft, tick, ui};
use crate::render::Skin;
use rune::{Beat, El, Icon, Key, KeyEvent, LiveRegion, LoopSpec, Sequence, TextEdit, Transition, Tx, col, el, row, text};
use rune_kit::{RollingText, TextInput};
use std::f32::consts::TAU;
use std::rc::Rc;

icon!(REDO, r#"<path d="M13 8a5 5 0 1 1-1.46-3.54M13 2.5v2.5h-2.5"/>"#);
icon!(UP, r#"<path fill="currentColor" stroke="none" d="M4.5 7v6.5H3a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1h1.5Zm1 6.5h5.95a1.5 1.5 0 0 0 1.47-1.2l.86-4.3A1.5 1.5 0 0 0 12.31 6.2H9.5l.42-2.08A1.4 1.4 0 0 0 7.3 3.1L5.5 6.8v6.7Z"/>"#);
icon!(SPEAKER, "1.2", r#"<path fill="currentColor" stroke="none" d="M7.4 3.2a.6.6 0 0 1 1 .46v8.68a.6.6 0 0 1-1 .46L4.6 10.5H3A1.5 1.5 0 0 1 1.5 9V7A1.5 1.5 0 0 1 3 5.5h1.6l2.8-2.3Z"/><path d="M10.6 6.2a2.6 2.6 0 0 1 0 3.6M12.4 4.4a5.2 5.2 0 0 1 0 7.2"/>"#);
icon!(CLOSE, "1.3", r#"<path d="m4.5 4.5 7 7m0-7-7 7"/>"#);

const SPIN: &[Beat] = &[Beat::new(0.0), Beat::new(0.64).rotate(TAU).easing(super::EASE)];

/// What the bar offers. Feedback is both thumbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageAction {
    Copy,
    Regenerate,
    Feedback,
    Speak,
}

/// What a person thinks of a message. A thumb down comes at once, and its reason after it if one is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feedback {
    Vote(Vote),
    TakenBack,
    Reason(String),
}

/// The reason that opens a text field; its words are then the reason.
const OTHER: &str = "Other";
/// How long "Thanks" shows before the feedback row folds away, in seconds.
const THANKS: f64 = 1.5;

/// The bar of one message: its versions, the vote, and what plays or shows for a moment.
#[derive(Clone, Debug)]
pub struct MessageActionsState {
    versions: usize,
    version: usize,
    regenerating: bool,
    spins: u32,
    vote: Option<Vote>,
    votes: u32,
    asking: bool,
    reason: Option<String>,
    other: TextEdit,
    thanks: Moment,
    copied: Moment,
    speaking: bool,
    /// The end of reading aloud, where the host gave a length.
    reads: Moment,
}

impl Default for MessageActionsState {
    fn default() -> Self {
        MessageActionsState::new(1)
    }
}

impl MessageActionsState {
    /// A message with `versions` versions, the newest shown.
    pub fn new(versions: usize) -> MessageActionsState {
        let versions = versions.max(1);
        MessageActionsState { versions, version: versions - 1, regenerating: false, spins: 0, vote: None, votes: 0, asking: false, reason: None, other: TextEdit::default(), thanks: Moment::default(), copied: Moment::default(), speaking: false, reads: Moment::default() }
    }

    /// The version shown, counted from 0.
    pub fn version(&self) -> usize {
        self.version
    }

    /// Shows version `i`, or the last.
    pub fn show_version(&mut self, i: usize) {
        self.version = i.min(self.versions - 1);
    }

    /// A new version was written: it shows, without a vote.
    pub fn add_version(&mut self) {
        self.versions += 1;
        self.version = self.versions - 1;
        (self.vote, self.asking, self.regenerating) = (None, false, false);
    }

    /// Whether a new version is being written; the arrow turns while it is.
    pub fn set_regenerating(&mut self, on: bool) {
        self.regenerating = on;
    }

    pub fn vote(&self) -> Option<Vote> {
        self.vote
    }

    /// Records a vote made elsewhere or before; a thumb down asks what went wrong.
    pub fn set_vote(&mut self, vote: Option<Vote>) {
        self.vote = vote;
        self.asking = vote == Some(Vote::Down);
        (self.reason, self.other) = (None, TextEdit::default());
        self.thanks.end();
    }

    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// The host's player started or ended.
    pub fn set_speaking(&mut self, on: bool) {
        self.speaking = on;
        self.reads.end();
    }

    /// Ends what shows for a moment, and a read aloud whose time is up.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let copied = self.copied.poll(now, tx);
        let thanked = self.thanks.poll(now, tx);
        let read = self.reads.poll(now, tx);
        if thanked {
            self.asking = false;
        }
        if read {
            self.speaking = false;
            tx.announce("Finished reading", LiveRegion::Polite);
        }
        copied | thanked | read
    }

    /// The reason to send, once: the one picked, or the words typed under "Other".
    fn send(&mut self, tx: &mut Tx) -> Option<String> {
        let reason = self.reason.clone().filter(|_| !self.thanks.shows())?;
        self.thanks.start(THANKS, tx);
        let typed = self.other.text.trim();
        Some(if reason == OTHER && !typed.is_empty() { typed.to_owned() } else { reason })
    }
}

/// About how long `text` takes to read aloud, in seconds, for [`MessageActions::speak_for`].
pub fn reading_time(text: &str) -> f64 {
    (text.split_whitespace().count() as f64 * 0.38).max(2.6)
}

type Told<S, T> = Rc<dyn Fn(&mut S, T, &mut Tx)>;

/// The bar for a [`MessageActionsState`].
pub struct MessageActions<'a, S> {
    key: String,
    text: String,
    state: &'a MessageActionsState,
    at: Lens<S, MessageActionsState>,
    style: Style,
    quiet: bool,
    actions: Vec<MessageAction>,
    reasons: Vec<String>,
    speak_for: Option<f64>,
    on_version: Option<Told<S, usize>>,
    on_regenerate: Option<Ask<S>>,
    on_feedback: Option<Told<S, Feedback>>,
    on_speak: Option<Told<S, bool>>,
}

impl<'a, S: 'static> MessageActions<'a, S> {
    /// `key` is this bar's own in the whole window; `text` is the message, which Copy takes.
    pub fn new(key: impl Into<String>, text: impl Into<String>, state: &'a MessageActionsState, at: impl Fn(&mut S) -> &mut MessageActionsState + 'static) -> Self {
        MessageActions {
            key: key.into(),
            text: text.into(),
            state,
            at: Rc::new(at),
            style: Style::default(),
            quiet: false,
            actions: vec![MessageAction::Copy, MessageAction::Regenerate, MessageAction::Feedback, MessageAction::Speak],
            reasons: ["Not accurate", "Too long", "Didn't follow instructions", OTHER].map(str::to_owned).to_vec(),
            speak_for: None,
            on_version: None,
            on_regenerate: None,
            on_feedback: None,
            on_speak: None,
        }
    }

    /// [`Style::Tray`] sets the feedback row on a card of its own.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Fades the bar until the pointer or the keyboard is on the message. Put
    /// [`El::hover_group`] on the element that holds the message and its bar.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Which actions show, in this order; one named twice shows once.
    pub fn actions(mut self, actions: &[MessageAction]) -> Self {
        self.actions.clear();
        for a in actions {
            if !self.actions.contains(a) {
                self.actions.push(*a);
            }
        }
        self
    }

    /// The quick reasons for a thumb down. "Other" opens a text field.
    pub fn reasons(mut self, reasons: &[&str]) -> Self {
        self.reasons = reasons.iter().map(|r| (*r).to_owned()).collect();
        self
    }

    /// Ends Read aloud by itself after `seconds`, for a host whose player does not say when it ended.
    /// A poll ends it, which cannot call [`MessageActions::on_speak`]: a host whose player may still
    /// run then looks at [`MessageActionsState::speaking`] after the poll and stops it.
    pub fn speak_for(mut self, seconds: f64) -> Self {
        self.speak_for = Some(seconds);
        self
    }

    /// Hands the host the version a person switched to, counted from 0.
    pub fn on_version(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_version = Some(Rc::new(f));
        self
    }

    /// The host writes another version and calls [`MessageActionsState::add_version`].
    pub fn on_regenerate(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_regenerate = Some(Rc::new(f));
        self
    }

    pub fn on_feedback(mut self, f: impl Fn(&mut S, Feedback, &mut Tx) + 'static) -> Self {
        self.on_feedback = Some(Rc::new(f));
        self
    }

    /// `true` when a person starts Read aloud, `false` when they stop it.
    pub fn on_speak(mut self, f: impl Fn(&mut S, bool, &mut Tx) + 'static) -> Self {
        self.on_speak = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let st = self.state;
        let mut bar = row().key("bar").w_full().min_h(28.0).gap(2.0).flex_wrap().center_y().role("group").label("Message actions");
        for a in &self.actions {
            bar = match a {
                MessageAction::Copy => bar.child(self.copy(k)),
                MessageAction::Regenerate => bar.child(self.regenerate(k)),
                MessageAction::Feedback => bar.child(self.thumb(Vote::Up, k)).child(self.thumb(Vote::Down, k)),
                MessageAction::Speak => bar.child(self.speak(k)),
            };
        }
        if self.quiet {
            // What is under way keeps the bar lit wherever the pointer is.
            let busy = st.copied.shows() || st.asking || st.speaking || st.regenerating;
            bar = bar.group_opacity(if busy { 1.0 } else { 0.6 }, 1.0).group_motion(ease(k, 0.24), ease(k, 0.24));
        }
        let ask = self.actions.contains(&MessageAction::Feedback).then(|| fold(k, format!("{}-feedback", self.key), st.asking, || self.ask(k)));
        col().key(self.key.clone()).w_full().motion(glide(k)).child(bar).children(ask)
    }

    fn copy(&self, k: &Skin) -> El {
        let (at, words) = (self.at.clone(), self.text.clone());
        let copied = self.state.copied.shows();
        copy_button(k, "message", copied).size(28.0, 28.0).radius(6.0).help_above().help_open(copied).on_press_tx(move |s: &mut S, tx| {
            tx.copy(words.clone());
            tx.announce("Copied", LiveRegion::Polite);
            at(s).copied.start(COPIED, tx);
        })
    }

    fn regenerate(&self, k: &Skin) -> El {
        let st = self.state;
        let busy = st.regenerating;
        let mark = glyph(&REDO, 16.0, if busy { k.c.text_strong } else { k.c.text_weak });
        let mark = if busy && k.motion.continuous { mark.key("busy").looping(LoopSpec::rotation(0.9)) } else { play(mark, k, st.spins, SPIN, 0.0) };
        let (at, ask) = (self.at.clone(), self.on_regenerate.clone());
        let b = button(k, "regenerate", "Regenerate response", if busy { "Writing…" } else { "Regenerate" }, false).busy(busy).aria_disabled(busy).child(mark).on_press_tx(move |s: &mut S, tx| {
            if at(s).regenerating {
                return;
            }
            at(s).spins += 1;
            tx.announce("Regenerating", LiveRegion::Polite);
            if let Some(f) = &ask {
                f(s, tx);
            }
        });
        let mut versions = row().key("versions").center_y().clip_soft(0.0).motion(glide(k)).role("group").label("Versions");
        if st.versions > 1 {
            let (now, all) = (st.version + 1, st.versions);
            let number = |part: &str, n: usize, ink| RollingText::new(format!("{}-{part}", self.key), grouped(n as u64)).value(n as f64).font(figures(small(500.0))).color(ink).build(k);
            let count = row().key("count").px(2.0).gap(3.0).center_y().role("text").label(format!("Version {now} of {all}"));
            let count = count.child(row().gap(3.0).a11y_hidden().child(number("version", now, k.c.text_strong)).child(text("/").font(small(400.0)).color(k.c.text_weak)).child(number("versions", all, k.c.text_weak)));
            versions = versions.child(self.step(false, st.version > 0, k)).child(count).child(self.step(true, now < all, k));
        } else {
            versions = versions.w(0.0);
        }
        row().key("regen").center_y().motion(glide(k)).child(b).child(versions)
    }

    /// The arrow to the previous or next version. At an end it keeps the focus and does nothing.
    fn step(&self, next: bool, can: bool, k: &Skin) -> El {
        let label = if next { "Next version" } else { "Previous version" };
        let e = el().key(label).size(20.0, 28.0).center().radius(6.0);
        let e = if can { pressable(e, k, label) } else { super::ring(e.role("button").label(label).focusable(true).aria_disabled(true).opacity(0.45), k, -k.geometry.focus_width) };
        let e = super::ring(e, k, -k.geometry.focus_width).child(glyph(&icons::CHEVRON, 14.0, k.c.text_weak).rotate(if next { -TAU / 4.0 } else { TAU / 4.0 }));
        if !can {
            return e;
        }
        let (at, told) = (self.at.clone(), self.on_version.clone());
        e.on_press_tx(move |s: &mut S, tx| {
            let st = at(s);
            st.version = if next { (st.version + 1).min(st.versions - 1) } else { st.version.saturating_sub(1) };
            let now = st.version;
            tx.announce(format!("Version {} of {}", now + 1, st.versions), LiveRegion::Polite);
            if let Some(f) = &told {
                f(s, now, tx);
            }
        })
    }

    fn thumb(&self, v: Vote, k: &Skin) -> El {
        let on = self.state.vote == Some(v);
        let name = NAMES[v as usize];
        let mark = glyph(&UP, 16.0, if on { k.c.text_strong } else { k.c.text_weak });
        let mark = if v == Vote::Down { mark.rotate(TAU / 2.0) } else { mark };
        let mark = play(row().size(16.0, 16.0), k, if on { self.state.votes } else { 0 }, if v == Vote::Up { UP_POP } else { DOWN_POP }, 0.0).child(mark);
        let (at, told) = (self.at.clone(), self.on_feedback.clone());
        let tip = if on && v == Vote::Up { "Thanks!" } else { name };
        let e = button(k, format!("{}-{v:?}", self.key), name, tip, on).checked(on).child(mark).on_press_tx(move |s: &mut S, tx| {
            let st = at(s);
            st.set_vote((!on).then_some(v));
            // Only a press pops, not a vote that was there.
            st.votes += u32::from(!on);
            if !on {
                tx.announce(if v == Vote::Up { "Marked as good response" } else { "Marked as bad response. Tell us what went wrong below" }, LiveRegion::Polite);
            }
            if let Some(f) = &told {
                f(s, if on { Feedback::TakenBack } else { Feedback::Vote(v) }, tx);
            }
        });
        if v == Vote::Down { e.expanded(self.state.asking).controls(format!("{}-feedback", self.key)) } else { e }
    }

    fn speak(&self, k: &Skin) -> El {
        let on = self.state.speaking;
        let (at, told, seconds) = (self.at.clone(), self.on_speak.clone(), self.speak_for);
        let mark = if on { equalizer(k) } else { glyph(&SPEAKER, 16.0, k.c.text_weak).key("speaker") };
        button(k, "speak", if on { "Stop reading" } else { "Read aloud" }, if on { "Stop" } else { "Read aloud" }, on).checked(on).child(mark.transition(super::pop(k))).on_press_tx(move |s: &mut S, tx| {
            let st = at(s);
            st.set_speaking(!on);
            if let (false, Some(t)) = (on, seconds) {
                st.reads.start(t, tx);
            }
            tx.announce(if on { "Stopped reading" } else { "Reading aloud" }, LiveRegion::Polite);
            if let Some(f) = &told {
                f(s, !on, tx);
            }
        })
    }

    fn ask(&self, k: &Skin) -> El {
        let st = self.state;
        let sent = st.thanks.shows();
        let close: Ask<S> = {
            let (at, down) = (self.at.clone(), format!("{}-Down", self.key));
            Rc::new(move |s, tx| {
                at(s).asking = false;
                tx.focus(down.clone(), true);
            })
        };
        let send: Ask<S> = {
            let (at, told, down) = (self.at.clone(), self.on_feedback.clone(), format!("{}-Down", self.key));
            Rc::new(move |s, tx| {
                let Some(reason) = at(s).send(tx) else { return };
                // The row folds away; the keyboard carries on where it opened.
                tx.focus(down.clone(), tx.focus_visible());
                tx.announce("Thanks for the feedback", LiveRegion::Polite);
                if let Some(f) = &told {
                    f(s, Feedback::Reason(reason), tx);
                }
            })
        };
        let (shut, escape) = (close.clone(), close);
        let head = row()
            .key("ask")
            .w_full()
            .min_h(24.0)
            .gap(8.0)
            .center_y()
            .justify_between()
            .child(text("What went wrong?").font(ui(500.0)).color(k.c.text_strong).role("heading"))
            .child(pressable(el().key("close").size(24.0, 24.0).mr(-4.0).center().radius(6.0), k, "Close feedback").child(glyph(&CLOSE, 16.0, k.c.text_weak)).on_press_tx(move |s: &mut S, tx| shut(s, tx)));
        let mut chips = row().key("reasons").w_full().flex_wrap().center_y().gap(8.0);
        for (i, r) in self.reasons.iter().enumerate() {
            let on = st.reason.as_deref() == Some(r);
            let e = toggle(k, r, on).key(format!("reason{i}"));
            if sent {
                chips = chips.child(e.disabled(true).opacity(if on { 1.0 } else { 0.45 }));
                continue;
            }
            let (at, r) = (self.at.clone(), r.clone());
            chips = chips.child(e.on_press(move |s: &mut S| at(s).reason = (!on).then(|| r.clone())));
        }
        let ink = if sent { k.c.success.fg } else { k.c.text_contrast };
        let words = if sent { row().key("sent").gap(4.0).center_y().child(tick(k, 14.0, 1.7, ink)).child(text("Thanks!").font(ui(500.0)).color(ink)) } else { row().key("send").child(text("Send").font(ui(500.0)).color(ink)) };
        let words = words.a11y_hidden().transition(rise(k, 3.0));
        let b = row().key("send-button").h(28.0).min_w(60.0).px(10.0).center().radius(6.0).fill(if sent { soft(k, ink) } else { k.accent }).role("button").label(if sent { "Thanks!" } else { "Send" }).child(words);
        let b = if sent {
            b
        } else if st.reason.is_none() {
            b.disabled(true).opacity(0.4)
        } else {
            let send = send.clone();
            super::ring(k.interactive_with(b.focusable(true).press_on_return(), k.c.text_contrast.alpha(0.12), k.c.text_contrast.alpha(0.2)), k, k.geometry.focus_offset).on_press_tx(move |s: &mut S, tx| send(s, tx))
        };
        // It takes the rest of its line, or a line of its own where the reasons leave no room.
        chips = chips.child(row().key("end").grow(1.0).min_w(60.0).justify_end().child(b));
        let at = self.at.clone();
        let other = self.reasons.iter().any(|r| r == OTHER).then(|| {
            fold(k, "other", st.reason.as_deref() == Some(OTHER) && !sent, || {
                let input = TextInput::new(&st.other).label("What went wrong, in your words").placeholder("Tell us more (optional)").text_style(ui(400.0)).height(32.0).width(None).on_edit(move |s: &mut S| &mut at(s).other).on_submit(move |s: &mut S, tx| send(s, tx));
                col().w_full().pt(10.0).pb(2.0).child(input.build(k))
            })
        });
        let e = col().key("panel").w_full().role("group").label("What went wrong?").on_key_preview(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let out = ev.key == Key::Escape;
            if out {
                escape(s, tx);
            }
            out
        });
        let e = e.child(head).child(col().h(8.0)).child(chips).children(other);
        match self.style {
            Style::Clean => e.px(8.0).pt(10.0).pb(8.0),
            Style::Tray => col().w_full().pt(6.0).pb(2.0).child(card(k, "card").w_full().max_w(440.0).px(14.0).pt(12.0).pb(14.0).child(e)),
        }
    }
}

/// One icon button of the bar, 28 points square; pressed, it sits on a wash.
fn button(k: &Skin, key: impl Into<String>, label: &str, tip: &str, on: bool) -> El {
    let e = pressable(el().key(key).size(28.0, 28.0).center().radius(6.0).press_scale(0.94), k, label).help(tip).help_above();
    if on { e.fill(k.c.text_strong.alpha(0.09)).border(1.0, k.divider.alpha(0.6)) } else { e }
}

/// A chip that is on or off: a hairline and quiet words, or a wash and the text's ink.
pub(super) fn toggle(k: &Skin, words: &str, on: bool) -> El {
    let e = row().h(28.0).max_w(320.0).px(10.0).center().radius(6.0).border(1.0, k.divider);
    let e = if on { e.fill(k.c.text_strong.alpha(0.1)) } else { e };
    let e = pressable(e, k, words).checked(on);
    e.child(text(words.to_owned()).font(ui(500.0)).color(if on { k.c.text_strong } else { k.c.text_weak }).truncate().help_when_truncated(words).a11y_hidden())
}

/// Four bars that rise and fall while a message is read aloud.
fn equalizer(k: &Skin) -> El {
    const fn beats(half: f64, from: f32) -> [Beat; 3] {
        [Beat::new(0.0).translate(0.0, from), Beat::new(half).translate(0.0, 8.0 - from), Beat::new(half * 2.0).translate(0.0, from)]
    }
    static BARS: [[Beat; 3]; 4] = [beats(0.45, 8.0), beats(0.38, 1.0), beats(0.5, 6.0), beats(0.41, 0.0)];
    let bars = BARS.iter().enumerate().map(|(i, b)| {
        let bar = el().key("bar").size(2.0, 11.0).radius(1.0).fill(k.accent);
        // Each bar slides up behind its own window; still, they stand at two heights.
        let bar = if k.motion.continuous { bar.sequence(Sequence::new(b).repeating()) } else { bar.offset(0.0, if i % 2 == 0 { 2.0 } else { 5.0 }) };
        el().key(format!("bar{i}")).size(2.0, 11.0).clip_soft(0.0).child(bar)
    });
    row().key("equalizer").size(16.0, 16.0).gap(2.0).center().a11y_hidden().children(bars)
}

/// The message itself: when `version` changes, the old content fades out under the new as the block
/// glides to its height.
pub fn message_text(k: &Skin, key: impl Into<String>, version: usize, content: El) -> El {
    let fade = if k.motion.overlay > 0.0 { Transition::blur(1.5) } else { Transition::none() };
    let e = col().key(format!("version{version}")).w_full().transition(fade).transition_motion(ease(k, 0.42), ease(k, 0.26));
    col().key(key).w_full().clip_soft(0.0).motion(glide(k)).child(e.child(content))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        bar: MessageActionsState,
        told: Vec<Feedback>,
        versions: Vec<usize>,
        spoke: Vec<bool>,
        asked: usize,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let bar = MessageActions::new("bar", "Two words", &s.bar, |s: &mut Host| &mut s.bar)
            .speak_for(reading_time("Two words"))
            .on_regenerate(|s, _| {
                s.asked += 1;
                s.bar.set_regenerating(true);
            })
            .on_version(|s, v, _| s.versions.push(v))
            .on_feedback(|s, f, _| s.told.push(f))
            .on_speak(|s, on, _| s.spoke.push(on));
        col().w_full().child(message_text(k, "text", s.bar.version(), text(format!("Answer {}", s.bar.version() + 1)))).child(bar.build(k))
    }

    fn open(versions: usize) -> Window<Host> {
        window(Host { bar: MessageActionsState::new(versions), ..Host::default() }, view, |s, now, tx| s.bar.poll(now, tx))
    }

    #[test]
    fn a_new_version_shows_and_can_be_left_again() {
        let mut w = open(1);
        assert!(!w.shows("Next version"), "one version needs no switcher");
        w.press("Good response");
        w.press("Regenerate response");
        w.press("Regenerate response");
        assert_eq!(w.rt.state.asked, 1, "nothing more is asked for while one is written");
        w.rt.update(|s, _| s.bar.add_version());
        w.wait(1.0);
        assert!(w.shows("Version 2 of 2") && w.drawn().contains(&"Answer 2".to_owned()), "{:?}", w.drawn());
        assert_eq!(w.rt.state.bar.vote(), None, "a new version has no vote yet");
        w.tab_to("Previous version");
        w.key(Key::Enter);
        w.key(Key::Enter);
        assert_eq!((w.rt.state.versions.as_slice(), w.focused().as_str()), ([0].as_slice(), "Previous version"), "at the end it does nothing and keeps the focus");
        w.wait(1.0);
        assert!(w.drawn().contains(&"Answer 1".to_owned()) && !w.drawn().contains(&"Answer 2".to_owned()));
    }

    #[test]
    fn a_thumb_down_asks_why_once() {
        let mut w = open(1);
        w.press("Bad response");
        w.wait(0.6);
        w.press("Too long");
        w.press("Send");
        assert!(w.shows("Thanks!"));
        w.press("Thanks!");
        w.wait(2.2);
        assert!(!w.shows("What went wrong?"), "it folds away after thanks");
        assert_eq!(w.rt.state.told, [Feedback::Vote(Vote::Down), Feedback::Reason("Too long".into())]);
        w.press("Bad response");
        assert_eq!(w.rt.state.told.last(), Some(&Feedback::TakenBack));
    }

    #[test]
    fn the_keyboard_writes_another_reason_and_escape_leaves() {
        let mut w = open(1);
        w.tab_to("Bad response");
        w.key(Key::Enter);
        w.wait(0.6);
        w.tab_to(OTHER);
        w.key(Key::Enter);
        w.wait(0.6);
        w.tab_to("What went wrong, in your words");
        w.key(Key::Text("Wrong pump".into()));
        w.key(Key::Enter);
        assert_eq!(w.rt.state.told.last(), Some(&Feedback::Reason("Wrong pump".into())));
        w.wait(2.2);
        assert_eq!((w.focused().as_str(), w.shows("What went wrong?")), ("Bad response", false), "the focus is not lost with the row");
        w.key(Key::Enter);
        w.key(Key::Enter);
        w.wait(0.6);
        w.tab_to("Close feedback");
        w.key(Key::Escape);
        w.wait(0.6);
        assert_eq!((w.focused().as_str(), w.shows("What went wrong?")), ("Bad response", false));
    }

    #[test]
    fn reading_aloud_ends_by_itself_and_copy_shows_for_a_moment() {
        let mut w = open(1);
        w.press("Read aloud");
        w.wait(1.0);
        assert!(w.shows("Stop reading"));
        w.wait(2.0);
        assert!(!w.rt.state.bar.speaking() && w.shows("Read aloud"));
        w.press("Read aloud");
        w.press("Stop reading");
        assert_eq!(w.rt.state.spoke, [true, true, false]);
        w.press("Copy message");
        assert!(w.shows("Button Copied"));
        w.wait(1.6);
        assert!(w.shows("Button Copy message"));
    }
}
