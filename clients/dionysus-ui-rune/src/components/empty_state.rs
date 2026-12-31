//! Empty state: what a list, a table or a panel shows while there is nothing in it: an icon on a
//! soft tile, a title, one line on what will show up here, and a button for the first step.

use super::{Style, glyph, icons, ui, wash};
use crate::render::Skin;
use rune::{Align, El, Icon, col, el, row, text};

/// The empty place; a builder that ends in [`EmptyState::build`].
pub struct EmptyState {
    title: String,
    text: String,
    icon: Option<&'static Icon>,
    action: Option<El>,
    bare: bool,
    tall: bool,
    style: Style,
}

impl EmptyState {
    /// `title` says what is empty: "No schedules yet".
    pub fn new(title: impl Into<String>) -> EmptyState {
        EmptyState { title: title.into(), text: String::new(), icon: Some(&icons::PAGE), action: None, bare: false, tall: false, style: Style::default() }
    }

    /// One line on what will show up here, or how to get there.
    pub fn text(mut self, words: impl Into<String>) -> Self {
        self.text = words.into();
        self
    }

    /// The glyph on the tile, a page unless said; `None` leaves the tile out.
    pub fn icon(mut self, icon: Option<&'static Icon>) -> Self {
        self.icon = icon;
        self
    }

    /// The first step: a button, or a few in a row.
    pub fn action(mut self, action: El) -> Self {
        self.action = Some(action);
        self
    }

    /// No frame, for a panel or a page where this is all there is.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// As tall as its parent, with the content in the middle.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// [`Style::Tray`] dashes the frame and sets the icon on a small card.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let classic = self.style == Style::Tray;
        let e = col().w_full().min_w(0.0).items_center();
        let e = if self.tall { e.h_full().justify_center() } else { e };
        let e = match (self.bare, classic) {
            (true, _) => e,
            (false, true) => e.px(24.0).pt(48.0).pb(52.0).radius(k.geometry.card_radius).border(1.0, k.c.border_strong.alpha(0.5)).border_dash(4.0, 4.0),
            (false, false) => e.px(24.0).pt(48.0).pb(52.0).radius(k.geometry.card_radius).fill(wash(k)).border(1.0, k.divider.alpha(0.5)),
        };
        let tile = self.icon.map(|i| {
            let e = el().key("icon").size(42.0, 42.0).mb(16.0).center().radius(11.0);
            let e = if classic { k.lit(e.fill(k.raised).border(1.0, k.divider), false) } else { e.fill(wash(k)) };
            e.child(glyph(i, 20.0, k.c.text_weak))
        });
        let title = text(self.title).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().align(Align::Center);
        let words = (!self.text.is_empty()).then(|| text(self.text).key("text").font(ui(400.0)).color(k.c.text_weak).wrap().align(Align::Center).max_w(430.0).mt(4.0));
        e.children(tile).child(title).children(words).children(self.action.map(|a| row().key("action").mt(18.0).child(a)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::{Cx, Key};

    fn view(s: &u32, _: &mut Cx<u32>) -> El {
        let k = &skin();
        let first = small_button(k, "Add one", None, Weight::Secondary).on_press(|s: &mut u32| *s += 1);
        let e = EmptyState::new("No schedules yet, and none that anyone has shared with you from another hall or site").text("They show up here.").tall().action(first);
        let e = if *s > 0 { e.icon(None) } else { e };
        e.build(k)
    }

    #[test]
    fn it_centres_its_words_in_the_place_it_fills_and_its_step_works() {
        let mut w = window(0, view, |_, _, _| false);
        let title = |w: &super::super::testing::Window<u32>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("title")).unwrap().rect;
        let [x, y, width, height] = title(&w);
        assert!((x + width / 2.0 - 260.0).abs() < 1.0 && height > 30.0, "wrapped, in the middle: {:?}", title(&w));
        w.tab_to("Add one");
        w.key(Key::Enter);
        assert_eq!(w.rt.state, 1);
        w.wait(0.5);
        assert!(title(&w)[1] < y, "without the tile the title moves up: {:?} from {y}", title(&w));
    }
}
