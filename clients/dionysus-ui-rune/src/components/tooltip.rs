//! Tooltip: a small label for one control, in the page's inverse colours, with an optional
//! shortcut after the words. Rune has the whole of it: [`El::help`](rune::El::help) names a
//! control, `help_keys` adds the shortcut, `help_side` picks the side. What it lacks is how it
//! should look and wait, which a window says once:
//!
//! ```ignore
//! fn view(s: &App, cx: &mut Cx<App>) -> El {
//!     cx.help_look(tooltip_look(k, Style::Clean));
//! ```

use super::{Style, small};
use crate::render::Skin;
use rune::{HelpLook, Shadow, Side};

/// affectUI's tooltip for [`Cx::help_look`](rune::Cx::help_look): above its control after half a second,
/// at once for the keyboard's focus and beside one that just closed.
pub fn tooltip_look(k: &Skin, style: Style) -> HelpLook {
    let (ground, ink) = (k.c.text_strong, k.ground);
    let (x, y, radius, lead) = match style {
        Style::Clean => (8.0, 4.0, k.geometry.radius, 6.0),
        Style::Tray => (9.0, 5.0, k.geometry.radius + 2.0, 8.0),
    };
    let e = HelpLook::system(true).side(Side::Top).gap(6.0).margin(8.0).max_width(Some(240.0)).delay(0.5).skip_delay(0.3).on_focus(true);
    let e = e.fill(ground).ink(ink).ring(0.0, ground).radius(radius).padding(x, y).font(small(500.0));
    let e = e.shadows([Shadow { y: 2.0, blur: 8.0, color: k.c.scrim.alpha(k.c.scrim.a * 0.4), ..Shadow::default() }]);
    // The clean shortcut is only quieter; the other one has a cap for each key.
    let e = match style {
        Style::Clean => e.keycaps(ground.alpha(0.0), ink.alpha(0.7), small(500.0), false).keycap_shape(16.0, 0.0, 0.0, 2.0, lead),
        Style::Tray => e.keycaps(ink.alpha(0.16), ink, rune::TextStyle::new(11.0, 500.0).lh(16.0), false).keycap_shape(16.0, 4.0, (k.geometry.radius * 0.5).round(), 2.0, lead),
    };
    if k.motion.overlay > 0.0 { e.fade(0.14, 0.1, 0.97) } else { e }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::{Cx, El, Key, row};

    fn view(_: &(), cx: &mut Cx<()>) -> El {
        let k = &skin();
        cx.help_look(tooltip_look(k, Style::Clean));
        let button = |name: &str, keys: &'static [&'static str]| small_button(k, name, None, Weight::Quiet).help(format!("{name} it")).help_keys(keys.iter().copied());
        row().pt(60.0).child(button("Copy", &["Ctrl", "C"])).child(button("Move", &[]))
    }

    /// The pointer waits for the first one only; the keyboard's focus never waits.
    #[test]
    fn it_waits_once_for_the_pointer_and_not_for_the_keyboard() {
        let mut w = window((), view, |_, _, _| false);
        let at = |w: &super::super::testing::Window<()>, name: &str| w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some(name)).unwrap().rect;
        let (copy, other) = (at(&w, "Copy"), at(&w, "Move"));
        w.rt.pointer_move(copy[0] + 10.0, copy[1] + 10.0);
        w.wait(0.3);
        assert_eq!(w.rt.help_tooltip(), None);
        w.wait(0.4);
        let (words, place) = w.rt.help_tooltip().expect("it shows");
        assert!(words.contains("Copy it") && place[1] < copy[1], "{words} at {place:?}");
        w.rt.pointer_move(other[0] + 10.0, other[1] + 10.0);
        w.wait(0.05);
        assert_eq!(w.rt.help_tooltip().map(|t| t.0), Some("Move it"));
        w.rt.pointer_move(400.0, 600.0);
        w.wait(1.0);
        assert_eq!(w.rt.help_tooltip(), None);
        w.tab_to("Copy");
        w.wait(0.05);
        assert!(w.rt.help_tooltip().is_some());
        w.key(Key::Escape);
        w.wait(0.05);
        assert_eq!(w.rt.help_tooltip(), None);
    }
}
