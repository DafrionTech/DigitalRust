//! Icon button: rune-kit's square icon-only button, named by its label, which is its tooltip too. It
//! can stay pressed, as a toggle does.

use super::{Size, wash};
use crate::render::Skin;
use rune::{El, Icon, Tx};
use rune_kit::IconButtonVariant;

/// How an [`IconButton`] looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconButtonKind {
    /// The icon alone; a wash under the pointer.
    #[default]
    Ghost,
    /// The raised fill with an edge.
    Secondary,
    /// The accent's fill.
    Primary,
}

/// A square button that is only an icon.
pub struct IconButton {
    icon: &'static Icon,
    label: String,
    kind: IconButtonKind,
    size: Size,
    pressed: Option<bool>,
    disabled: bool,
}

impl IconButton {
    /// `label` says what it does.
    pub fn new(icon: &'static Icon, label: impl Into<String>) -> IconButton {
        IconButton { icon, label: label.into(), kind: IconButtonKind::default(), size: Size::default(), pressed: None, disabled: false }
    }

    pub fn kind(mut self, kind: IconButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Makes it a toggle, which looks pressed while `on`.
    pub fn pressed(mut self, on: bool) -> Self {
        self.pressed = Some(on);
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// The button, doing `f` when pressed.
    pub fn build<S: 'static>(self, k: &Skin, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
        let on = self.pressed == Some(true);
        // GhostMuted is the quiet ink, Ghost the strong one.
        let variant = match self.kind {
            IconButtonKind::Ghost if on => IconButtonVariant::Ghost,
            IconButtonKind::Ghost => IconButtonVariant::GhostMuted,
            IconButtonKind::Secondary => IconButtonVariant::Neutral,
            IconButtonKind::Primary => IconButtonVariant::Contrast,
        };
        let h = self.size.button().0;
        let e = rune_kit::IconButton::new(self.icon).variant(variant).label(self.label.clone()).help(self.label).disabled(self.disabled).on_press_tx(f).build(k);
        let e = e.size(h, h).radius(self.size.radius(k)).press_on_return().press_scale(0.94);
        let e = match self.pressed {
            Some(on) => e.checked(on),
            None => e,
        };
        match self.kind {
            // rune-kit's own is in the text's ink; the primary action is in the accent, as Button's is.
            IconButtonKind::Primary => e.fill(k.accent),
            // A pressed toggle is filled a step stronger than the wash under the pointer.
            _ if on => e.fill(k.c.text_strong.alpha(wash(k).a * 2.0)),
            _ => e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::icons;
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, Key, row};

    fn view(s: &(bool, bool), _: &mut Cx<(bool, bool)>) -> El {
        row().child(IconButton::new(&icons::SEARCH, "Search in results").pressed(s.0).disabled(s.1).build(&skin(), |s: &mut (bool, bool), _| s.0 ^= true))
    }

    #[test]
    fn a_toggle_flips_by_pointer_and_keyboard_and_says_so() {
        let mut w = window((false, false), view, |_, _, _| false);
        w.press("Search in results");
        assert!(w.rt.state.0);
        let toggled = |w: &super::super::testing::Window<(bool, bool)>| w.rt.accessibility_tree().nodes.iter().find_map(|(_, n)| n.toggled()).map(|t| format!("{t:?}"));
        assert_eq!(toggled(&w).as_deref(), Some("True"));
        w.tab_to("Search in results");
        w.key(Key::Enter);
        assert!(!w.rt.state.0);
        assert_eq!(toggled(&w).as_deref(), Some("False"));
    }

    #[test]
    fn a_disabled_one_does_nothing() {
        let mut w = window((false, true), view, |_, _, _| false);
        w.press("Search in results");
        assert!(!w.rt.state.0);
    }
}
