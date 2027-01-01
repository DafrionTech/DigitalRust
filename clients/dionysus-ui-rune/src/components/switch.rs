//! Switch: rune-kit's switch with a label and a quiet second line, before the words or at the row's
//! end as in a settings list. The whole row is the target.

use super::checkbox::{choice, words};
use super::{Ask, Size};
use crate::render::Skin;
use dionysus_theme::Appearance;
use rune::{El, Tx, el, row};
use rune_kit::{BySize, SwitchMetrics};
use std::rc::Rc;

/// On or off, taking effect at once.
pub struct Switch<S> {
    key: String,
    label: String,
    about: String,
    said: Option<String>,
    on: bool,
    at_end: bool,
    size: Size,
    disabled: bool,
    on_toggle: Option<Ask<S>>,
}

impl<S: 'static> Switch<S> {
    /// `key` is unique in the window; `label` names it.
    pub fn new(key: impl Into<String>, label: impl Into<String>, on: bool) -> Self {
        Switch { key: key.into(), label: label.into(), about: String::new(), said: None, on, at_end: false, size: Size::default(), disabled: false, on_toggle: None }
    }

    /// Shown beside the switch in place of its label, where the host draws that itself.
    pub(crate) fn said(mut self, words: impl Into<String>) -> Self {
        self.said = Some(words.into());
        self
    }

    /// A quiet second line under the label.
    pub fn about(mut self, words: impl Into<String>) -> Self {
        self.about = words.into();
        self
    }

    /// The words first and the switch at the row's end, as in a settings list.
    pub fn at_end(mut self) -> Self {
        self.at_end = true;
        self
    }

    /// 16 points tall when small, else 20.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// It was pressed; the host sets the new state.
    pub fn on_toggle(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (w, h) = if self.size == Size::Small { (26.0, 16.0) } else { (32.0, 20.0) };
        let m = SwitchMetrics { track_width: w, track_height: h, knob_width: h - 4.0, knob_height: h - 4.0, inset: 2.0 };
        let mut kit = k.kit.clone();
        kit.metrics.switch = Some(BySize { mini: m, small: m, regular: m, large: m, extra_large: m });
        // The knob is the lighter of the two grounds, and on the accent the ink the theme puts on it.
        kit.c.knob = if k.look.appearance == Appearance::Dark { k.c.text_strong } else { k.raised };
        kit.c.knob_on = k.c.text_contrast;
        kit.c.layer_04 = k.c.text_weak.alpha(0.5);
        let track = rune_kit::Switch::new(self.on).flat().build(&kit).focusable(false).a11y_hidden();
        let track = el().key("switch").size(w, h).radius(h / 2.0).focus_ring_for(self.key.clone(), k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus).child(track);
        let track = row().key("track").h(20.0).center_y().child(track);
        let words = if let Some(said) = &self.said { words(k, said, "", 400.0) } else { words(k, &self.label, &self.about, 400.0) };
        let e = row().key(self.key).role("switch").checked(self.on).label(self.label).description(self.about);
        let e = choice(k, e, self.disabled, self.on_toggle).w_full().items_start();
        if self.at_end { e.gap(16.0).child(words).child(track) } else { e.gap(10.0).child(track).child(words) }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, Key};

    fn view(s: &(bool, bool), _: &mut Cx<(bool, bool)>) -> El {
        Switch::new("alerts", "Leak alerts", s.0).about("By e-mail, within a minute").at_end().disabled(s.1).on_toggle(|s: &mut (bool, bool), _| s.0 ^= true).build(&skin())
    }

    #[test]
    fn a_press_on_its_words_and_the_keyboard_flip_it() {
        let mut w = window((false, false), view, |_, _, _| false);
        w.press("Leak alerts");
        assert!(w.rt.state.0);
        w.tab_to("Leak alerts");
        w.key(Key::Enter);
        w.key(Key::Text(" ".into()));
        assert!(w.rt.state.0);
        let node = w.rt.accessibility_tree().nodes.iter().find(|(_, n)| n.label() == Some("Leak alerts")).map(|(_, n)| (format!("{:?}", n.role()), n.description().map(str::to_owned))).unwrap();
        assert_eq!(node, ("Switch".to_owned(), Some("By e-mail, within a minute".to_owned())));
    }

    #[test]
    fn a_disabled_one_stays() {
        let mut w = window((true, true), view, |_, _, _| false);
        w.press("Leak alerts");
        assert!(w.rt.state.0);
    }
}
