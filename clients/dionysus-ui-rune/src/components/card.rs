//! Card: the panel a screen is built from: a heading with an icon, a title, a quiet line and an
//! action, the content, and a footer. The whole card can be one press target, with the controls in
//! it still their own, and it can show that it is picked. rune-kit's `Card` is a notice with an
//! accent rule and has none of these.

use super::{Style, card, ring, tray, ui, wash};
use crate::render::Skin;
use rune::{Color, Current, El, Tx, col, el, row, text};

/// A card; a builder that ends in [`Card::build`].
pub struct Card {
    key: String,
    title: String,
    description: String,
    icon: Option<El>,
    action: Option<El>,
    body: Option<El>,
    foot: Option<El>,
    selected: bool,
    style: Style,
    press: Option<Box<dyn FnOnce(El) -> El>>,
}

impl Card {
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Card {
        Card { key: key.into(), title: title.into(), description: String::new(), icon: None, action: None, body: None, foot: None, selected: false, style: Style::default(), press: None }
    }

    /// A quiet line or two under the title.
    pub fn description(mut self, words: impl Into<String>) -> Self {
        self.description = words.into();
        self
    }

    /// Something small before the title: an icon, a tile, an agent's mark.
    pub fn icon(mut self, icon: El) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Something at the end of the title's line: an icon button, a menu, a badge.
    pub fn action(mut self, action: El) -> Self {
        self.action = Some(action);
        self
    }

    pub fn body(mut self, body: El) -> Self {
        self.body = Some(body);
        self
    }

    /// The row at the bottom; [`Style::Tray`] sets it on the tray under the card.
    pub fn footer(mut self, foot: El) -> Self {
        self.foot = Some(foot);
        self
    }

    /// Shown as picked: a grey ground and a firmer edge.
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The whole card is one button, named by its title. Buttons inside keep their own press.
    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.press = Some(Box::new(move |e| e.on_press_tx(f)));
        self
    }

    pub fn build(mut self, k: &Skin) -> El {
        let tray_style = self.style == Style::Tray;
        let radius = k.geometry.card_radius + if tray_style { 4.0 } else { 0.0 };
        let pressed = self.press.is_some();
        // Under the content, so every other control in the card is reached first.
        let target = self.press.take().map(|press| {
            let e = el().key("target").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius).border(1.0, Color::TRANSPARENT).hover_border(k.c.border_strong);
            let e = e.role("button").label(self.title.clone()).description(self.description.clone()).focusable(true).press_on_return();
            let e = if self.selected { e.current(Current::True) } else { e };
            press(ring(k.held(e), k, k.geometry.focus_offset))
        });
        let foot = self.foot.take().map(|f| row().key("foot").w_full().min_h(28.0).child(f));
        let head = self.head(k, pressed);
        let main = |e: El| e.w_full().padding(16.0).gap(12.0).children(head).children(self.body.map(|b| col().key("body").w_full().min_w(0.0).child(b)));
        let edge = if self.selected { k.c.border_strong } else { k.divider };
        let e = if tray_style {
            let e = tray(k, self.key).w_full();
            let e = if self.selected { e.fill(k.c.text_strong.alpha(wash(k).a * 2.0)).border(1.0, edge) } else { e };
            // The card on the tray would hide a target under it, so the target is inside it too.
            e.children(target).child(main(card(k, "card"))).children(foot.map(|f| f.px(12.0).pt(4.0)))
        } else {
            let e = card(k, self.key).border(1.0, edge);
            let e = if self.selected { e.fill(k.raised) } else { e };
            main(e.children(target)).children(foot)
        };
        if pressed { e } else { e.role("group") }
    }

    fn head(&mut self, k: &Skin, pressed: bool) -> Option<El> {
        if self.title.is_empty() && self.description.is_empty() && self.icon.is_none() && self.action.is_none() {
            return None;
        }
        let title = (!self.title.is_empty()).then(|| text(self.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere().role("heading"));
        let description = (!self.description.is_empty()).then(|| text(self.description.clone()).key("description").font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere());
        let words = col().key("titles").grow(1.0).min_w(0.0).gap(2.0).children(title).children(description);
        // A card that is one button says both in its name already.
        let words = if pressed { words.a11y_hidden() } else { words };
        let icon = self.icon.take().map(|i| el().key("icon").min_w(20.0).min_h(20.0).center().child(i));
        // Centred on the title's line; a taller control reaches over it evenly.
        let action = self.action.take().map(|a| row().key("action").h(20.0).gap(4.0).center_y().child(a));
        Some(row().key("head").w_full().gap(12.0).items_start().children(icon).child(words).children(action))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        style: Style,
        picked: u32,
        renamed: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let rename = small_button(k, "Rename", None, Weight::Quiet).on_press(|s: &mut Host| s.renamed += 1);
        Card::new("c", "Pump 4").description("Cooling loop, hall B").action(rename).body(text("Runs at 82 %")).selected(s.picked > 0).style(s.style).on_press(|s: &mut Host, _| s.picked += 1).build(k)
    }

    fn open(style: Style) -> Window<Host> {
        window(Host { style, ..Host::default() }, view, |_, _, _| false)
    }

    #[test]
    fn the_card_presses_anywhere_but_on_its_own_controls() {
        for style in [Style::Clean, Style::Tray] {
            let mut w = open(style);
            w.press("Pump 4");
            assert_eq!((w.rt.state.picked, w.rt.state.renamed), (1, 0), "{style:?}");
            // On the body's words, away from the middle.
            let body = w.rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Runs at 82 %")).unwrap().rect;
            w.rt.pointer_move(body[0] + 4.0, body[1] + 4.0);
            w.rt.pointer_down(body[0] + 4.0, body[1] + 4.0);
            w.rt.pointer_up(body[0] + 4.0, body[1] + 4.0);
            w.rt.frame(0.0);
            assert_eq!(w.rt.state.picked, 2, "{style:?}");
            w.press("Rename");
            assert_eq!((w.rt.state.picked, w.rt.state.renamed), (2, 1), "{style:?}");
        }
    }

    #[test]
    fn the_keyboard_reaches_the_card_then_its_controls() {
        let mut w = open(Style::Clean);
        w.tab_to("Pump 4");
        w.key(Key::Enter);
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Rename");
        w.key(Key::Enter);
        assert_eq!((w.rt.state.picked, w.rt.state.renamed), (1, 1));
        assert_eq!(w.read().iter().filter(|t| t.contains("Pump 4")).count(), 1, "the title is read once: {:?}", w.read());
    }
}
