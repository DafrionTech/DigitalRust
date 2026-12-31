//! Button: rune-kit's button with an icon before or after its words, a loading state that keeps its
//! place (a light passes over the dimmed words, presses do nothing), and words that roll over while
//! the width glides when they change. A button that saves or sends [`works`](Button::works): it takes
//! no second press until the first is done, and turns a spinner once that takes a second.

use super::{Busy, Size, ease, glide, glyph, pop, shimmer, soft, spinner};
use crate::render::Skin;
use rune::{El, Icon, Transition, Tx, col, row, text};
use rune_kit::ButtonVariant;

/// How much a [`Button`] asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The accent's fill: the one thing to do here.
    #[default]
    Primary,
    /// The raised fill with an edge.
    Secondary,
    /// Text alone until the pointer is over it.
    Ghost,
    /// The danger colour on a trace of it, for deleting.
    Destructive,
}

/// A button named by its words.
pub struct Button {
    label: String,
    kind: ButtonKind,
    size: Size,
    before: Option<&'static Icon>,
    after: Option<&'static Icon>,
    loading: bool,
    disabled: bool,
    /// Its work, and its words while that is slow.
    work: Option<(Busy, String)>,
    press: Option<Box<dyn FnOnce(El) -> El>>,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Button {
        Button { label: label.into(), kind: ButtonKind::default(), size: Size::default(), before: None, after: None, loading: false, disabled: false, work: None, press: None }
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// An icon before the words; a spinner takes its place while the button loads.
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.before = Some(icon);
        self
    }

    /// An icon after the words.
    pub fn icon_after(mut self, icon: &'static Icon) -> Self {
        self.after = Some(icon);
        self
    }

    /// Its work is under way: it keeps the focus and its place, and presses do nothing.
    pub fn loading(mut self, on: bool) -> Self {
        self.loading = on;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.press = Some(Box::new(move |e| e.on_press_tx(f)));
        self
    }

    /// In place of [`on_press`](Button::on_press), for what saves or sends: `f` starts the work and
    /// the host calls [`Busy::done`] when it ended, well or not. Until then more presses do
    /// nothing, even two in one frame. After a second the button turns a spinner and reads `words`
    /// ("Saving"). The host polls the [`Busy`].
    pub fn works<S: 'static>(mut self, words: impl Into<String>, busy: Busy, at: impl Fn(&mut S) -> &mut Busy + 'static, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.work = Some((busy, words.into()));
        self.on_press(move |s: &mut S, tx| {
            if at(s).start(tx) {
                f(s, tx);
            }
        })
    }

    pub fn build(mut self, k: &Skin) -> El {
        let busy = self.work.as_ref().is_some_and(|(b, _)| b.is_busy());
        let slow = self.work.take().filter(|(b, _)| b.is_slow()).map(|(_, words)| self.label = words).is_some();
        let (h, px, icon) = self.size.button();
        let (variant, ink, mark) = match self.kind {
            ButtonKind::Primary => (ButtonVariant::Contrast, k.c.text_contrast, k.c.text_contrast),
            ButtonKind::Secondary => (ButtonVariant::Neutral, k.c.text_strong, k.c.text_weak),
            ButtonKind::Ghost => (ButtonVariant::GhostMuted, k.c.text_weak, k.c.text_weak),
            ButtonKind::Destructive => (ButtonVariant::Ghost, k.c.danger.fg, k.c.danger.fg),
        };
        let font = self.size.font(500.0);
        let words = if self.loading { shimmer(k, &self.label, font, ink.alpha(0.55), ink) } else { text(self.label.clone()).font(font).color(ink).truncate().help_when_truncated(self.label.clone()) };
        // The words going out and the ones coming in cross in one box, which takes the new width.
        let roll = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::offset(0.0, 5.0).combined(Transition::opacity()), Transition::opacity()) } else { Transition::none() };
        let words = col().key("words").shrink().min_w(0.0).clip_soft(0.0).motion(glide(k)).child(row().key(self.label.clone()).min_w(0.0).max_w(f32::MAX).transition(roll).transition_motion(ease(k, 0.42), ease(k, 0.12)).child(words));
        let slot = |key: &str, e: El| row().key(key.to_owned()).size(icon, icon).center().transition(pop(k)).child(e);
        let before = match self.before {
            _ if slow => Some(slot("spinner", spinner(k, icon, ink))),
            Some(_) if self.loading => Some(slot("spinner", spinner(k, icon, ink))),
            i => i.map(|i| slot(i.name, glyph(i, icon, mark))),
        };
        let after = self.after.map(|i| slot(&format!("after-{}", i.name), glyph(i, icon, mark)));
        // An icon sits 2 points nearer the edge than words do, so both sides look alike.
        let (pl, pr) = (px - if before.is_some() { 2.0 } else { 0.0 }, px - if after.is_some() { 2.0 } else { 0.0 });
        let content = row().key("content").min_w(0.0).shrink().gap(if self.size == Size::Small { 4.0 } else { 6.0 }).center().children(before).child(words).children(after);
        let e = rune_kit::Button::new(self.label).variant(variant).disabled(self.disabled).label_with(move |_, _| content).build(k);
        let e = e.min_w(0.0).shrink().h(h).pl(pl).pr(pr).radius(self.size.radius(k)).motion(glide(k)).press_on_return().busy(self.loading || busy).aria_disabled(self.loading || self.disabled || busy);
        let danger = k.c.danger.fg;
        let e = if self.kind == ButtonKind::Destructive { k.interactive_with(e.fill(soft(k, danger)), danger.alpha(0.1), danger.alpha(0.18)) } else { e };
        match self.press {
            Some(press) if !(self.loading || self.disabled) => press(e.press_scale(0.97)),
            _ => e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key, col};

    #[derive(Default)]
    struct Host {
        saved: u32,
        loading: bool,
        disabled: bool,
        label: String,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let label = if s.label.is_empty() { "Save" } else { &s.label };
        row().max_w(120.0).child(Button::new(label).loading(s.loading).disabled(s.disabled).on_press(|s: &mut Host, _| s.saved += 1).build(&skin()))
    }

    fn open(host: Host) -> Window<Host> {
        window(host, view, |_, _, _| false)
    }

    #[test]
    fn pointer_space_and_return_press_it() {
        let mut w = open(Host::default());
        w.press("Save");
        w.tab_to("Save");
        w.key(Key::Enter);
        w.key(Key::Text(" ".into()));
        assert_eq!(w.rt.state.saved, 3);
    }

    #[test]
    fn a_loading_button_keeps_the_focus_and_ignores_presses() {
        let mut w = open(Host::default());
        w.tab_to("Save");
        w.rt.update(|s, _| s.loading = true);
        w.wait(0.5);
        w.press("Save");
        w.key(Key::Enter);
        assert_eq!((w.rt.state.saved, w.focused().as_str()), (0, "Save"));
        w.rt.update(|s, _| s.loading = false);
        w.wait(0.1);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.saved, 1);
    }

    #[test]
    fn a_disabled_button_does_nothing_and_a_long_one_stays_in_its_place() {
        let mut w = open(Host { disabled: true, ..Host::default() });
        w.press("Save");
        assert_eq!(w.rt.state.saved, 0);
        let long = "Save the maintenance plan of every pump";
        w.rt.update(|s, _| s.label = long.into());
        w.wait(1.0);
        let e = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some(long)).expect("named in full");
        assert!(e.rect[2] <= 120.5, "{:?}", e.rect);
    }

    #[derive(Default)]
    struct Saver {
        busy: Busy,
        sent: u32,
    }

    fn saver(s: &Saver, _: &mut Cx<Saver>) -> El {
        col().child(Button::new("Save").works("Saving", s.busy, |s: &mut Saver| &mut s.busy, |s, _| s.sent += 1).build(&skin()))
    }

    fn save() -> Window<Saver> {
        window(Saver::default(), saver, |s, now, tx| s.busy.poll(now, tx))
    }

    #[test]
    fn a_working_button_takes_one_press_and_says_it_is_busy_after_a_second() {
        let mut w = save();
        w.press("Save");
        w.wait(0.9);
        w.press("Save");
        assert_eq!((w.rt.state.sent, w.shows("Saving")), (1, false), "work under a second shows nothing");
        w.wait(0.3);
        assert!(w.shows("Saving") && w.rt.elements().iter().any(|e| e.key.as_deref() == Some("spinner")), "{:?}", w.drawn());
        w.press("Saving");
        assert_eq!(w.rt.state.sent, 1);
    }

    #[test]
    fn two_presses_in_one_frame_are_one() {
        let mut w = save();
        w.tab_to("Save");
        for _ in 0..2 {
            w.rt.key(rune::KeyEvent { key: Key::Enter, mods: rune::Mods::default() });
        }
        w.wait(0.1);
        assert_eq!(w.rt.state.sent, 1);
    }

    #[test]
    fn it_works_again_after_a_failure_and_keeps_the_focus() {
        let mut w = save();
        w.tab_to("Save");
        w.key(Key::Enter);
        w.wait(1.5);
        assert_eq!(w.focused(), "Saving");
        w.rt.update(|s, _| s.busy.done());
        w.wait(0.5);
        assert_eq!(w.focused(), "Save");
        w.key(Key::Enter);
        w.wait(0.5);
        assert_eq!((w.rt.state.sent, w.shows("Saving")), (2, false), "the second counts from its own press");
    }
}
