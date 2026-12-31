//! Button: rune-kit's button with an icon before or after its words, a loading state that keeps its
//! place (a light passes over the dimmed words, presses do nothing), and words that roll over while
//! the width glides when they change.

use super::{Size, ease, glide, glyph, pop, shimmer, soft, spinner};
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
    press: Option<Box<dyn FnOnce(El) -> El>>,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Button {
        Button { label: label.into(), kind: ButtonKind::default(), size: Size::default(), before: None, after: None, loading: false, disabled: false, press: None }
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

    pub fn build(self, k: &Skin) -> El {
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
        let before = self.before.map(|i| if self.loading { slot("spinner", spinner(k, icon, ink)) } else { slot(i.name, glyph(i, icon, mark)) });
        let after = self.after.map(|i| slot(&format!("after-{}", i.name), glyph(i, icon, mark)));
        // An icon sits 2 points nearer the edge than words do, so both sides look alike.
        let (pl, pr) = (px - if before.is_some() { 2.0 } else { 0.0 }, px - if after.is_some() { 2.0 } else { 0.0 });
        let content = row().key("content").min_w(0.0).shrink().gap(if self.size == Size::Small { 4.0 } else { 6.0 }).center().children(before).child(words).children(after);
        let e = rune_kit::Button::new(self.label).variant(variant).disabled(self.disabled).label_with(move |_, _| content).build(k);
        let e = e.min_w(0.0).shrink().h(h).pl(pl).pr(pr).radius(self.size.radius(k)).motion(glide(k)).press_on_return().busy(self.loading).aria_disabled(self.loading || self.disabled);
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
    use rune::{Cx, Key};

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
}
