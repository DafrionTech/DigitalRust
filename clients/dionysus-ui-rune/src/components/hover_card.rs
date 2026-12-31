//! Hover card: a preview of what a name or a link points to, once the pointer rests on it or the
//! keyboard's focus stays. It waits before it opens, so passing over a list opens nothing, and
//! before it closes, so the pointer can go into it. A press or Escape puts it away.
//!
//! The card is rune-kit's `HoverCard`, which leaves the opening and closing to its host; that is
//! what this adds. One [`HoverCardState`] serves all the names of a list, so one card shows at a
//! time.

use super::{Lens, Moment};
use crate::render::Skin;
use rune::{El, Key, PointerEvent, Tx, col, row};
use rune_kit::Placement;
use std::rc::Rc;

/// How long the pointer or the focus rests on a name before its card opens.
const OPENS: f64 = 0.6;
/// How long a card stays after the pointer left it and its name.
const CLOSES: f64 = 0.3;

/// Which card of a list shows, and which is about to.
#[derive(Clone, Debug, Default)]
pub struct HoverCardState {
    shown: String,
    next: String,
    opening: Moment,
    closing: Moment,
    /// Put away by a press or Escape: it stays away until the pointer or the focus leaves.
    blocked: bool,
    /// Tab went from the name into the card.
    inside: bool,
}

impl HoverCardState {
    /// The card of `name` shows from the start.
    pub fn opened(name: impl Into<String>) -> HoverCardState {
        HoverCardState { shown: name.into(), ..HoverCardState::default() }
    }

    /// The name whose card shows, or nothing.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// Puts the card away. Escape does it while a name or its card has the focus; for one the
    /// pointer opened, call this from the window's own Escape.
    pub fn close(&mut self) {
        // With no card there or on its way there is nothing to keep away.
        if !self.shown.is_empty() || self.opening.shows() {
            self.put_away();
        }
    }

    fn put_away(&mut self) {
        self.away();
        self.blocked = true;
    }

    fn away(&mut self) {
        self.shown.clear();
        self.opening.end();
        self.closing.end();
        self.inside = false;
    }

    fn arrive(&mut self, name: &str, tx: &mut Tx) {
        if self.shown == name {
            self.closing.end();
        } else if !self.blocked {
            self.next = name.to_owned();
            self.opening.start(OPENS, tx);
        }
    }

    /// The pointer left `name` or its card. It may be on another name already.
    fn leave(&mut self, name: &str, tx: &mut Tx) {
        self.blocked = false;
        if self.next == name {
            self.opening.end();
        }
        if self.shown == name {
            self.closing.start(CLOSES, tx);
        }
    }

    /// Opens and closes the card when its wait is over.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let closed = self.closing.poll(now, tx);
        if closed {
            self.shown.clear();
        }
        let opened = self.opening.poll(now, tx);
        if opened {
            self.closing.end();
            self.shown = std::mem::take(&mut self.next);
        }
        closed | opened
    }
}

/// One name and its card; a builder that ends in [`HoverCard::build`].
pub struct HoverCard<'a, S> {
    name: String,
    state: &'a HoverCardState,
    at: Lens<S, HoverCardState>,
    placement: Placement,
    width: Option<f32>,
    controls: bool,
}

impl<'a, S: 'static> HoverCard<'a, S> {
    /// `name` is unique in the window: the card is anchored to it, and gives it the focus back.
    pub fn new(name: impl Into<String>, state: &'a HoverCardState, at: impl Fn(&mut S) -> &mut HoverCardState + 'static) -> Self {
        HoverCard { name: name.into(), state, at: Rc::new(at), placement: Placement::BottomStart, width: None, controls: false }
    }

    /// Where it opens; under the name, from its left edge, unless said. It turns round where there
    /// is no room.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Its width; as wide as what it shows, up to 320 points, unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// The card holds links or buttons: Tab goes from the name into it.
    pub fn controls(mut self) -> Self {
        self.controls = true;
        self
    }

    /// `trigger` with the card over it while it shows. The trigger is something with a name of its
    /// own that takes the focus, such as a link; what it does when pressed stays its own.
    pub fn build(self, k: &Skin, trigger: El, card: impl FnOnce() -> El, layer: &mut Vec<El>) -> El {
        let (at, name) = (self.at, self.name);
        let open = self.state.shown == name;
        let inner = format!("{name}-inside");
        let mut kit = rune_kit::HoverCard::new(name.clone()).trigger(trigger).open(open).placement(self.placement).gutter(8.0).min_width(0.0);
        if let Some(w) = self.width {
            kit = kit.width(w);
        }
        if open {
            let (hover, focus, press, keys, about) = (at.clone(), at.clone(), at.clone(), at.clone(), name.clone());
            // The kit keys the row around the trigger so.
            let (back, home) = (format!("{name}-trigger"), format!("{name}-trigger"));
            let content_key = format!("{name}-content");
            let first = content_key.clone();
            let content = col()
                .key(inner.clone())
                // The kit's card has 4 points of its own.
                .padding(10.0)
                // Tab lands on the card, and goes on to its first control if it has one by now.
                .focusable(true)
                .tab_index(-1)
                .no_focus_ring()
                .on_focus_change(move |_: &mut S, on, tx| {
                    if on && tx.focus_visible() {
                        tx.focus(first.clone(), true);
                    }
                })
                .on_any_press(move |s: &mut S, _, p, _| {
                    if !within(p, 4.0) {
                        press(s).away();
                    }
                })
                .on_key_preview(move |s: &mut S, e, tx| {
                    if e.key != Key::Escape {
                        return false;
                    }
                    keys(s).close();
                    tx.focus(back.clone(), true);
                    true
                })
                .on_focus_within_change(move |s: &mut S, on, tx| {
                    // Past the card's last control the focus is back on the name.
                    if !on && std::mem::take(&mut focus(s).inside) && tx.focus_visible() {
                        focus(s).close();
                        tx.focus(home.clone(), true);
                    }
                })
                .child(col().key(content_key).child(card()));
            kit = kit.child(content).on_hover_tx(move |s: &mut S, over, tx| if over { hover(s).closing.end() } else { hover(s).leave(&about, tx) });
        }
        let (hover, focus, press, keys) = (at.clone(), at.clone(), at.clone(), at);
        let (hovered, focused, controls) = (name.clone(), name.clone(), self.controls);
        row()
            .key(name)
            .min_w(0.0)
            .on_hover_change(move |s: &mut S, over, tx| {
                let c = hover(s);
                if over {
                    c.blocked = false;
                    c.arrive(&hovered, tx);
                } else {
                    c.leave(&hovered, tx);
                }
            })
            .on_focus_within_change(move |s: &mut S, on, tx| {
                let c = focus(s);
                if !on {
                    c.blocked = false;
                    if !c.inside && (c.shown == focused || c.next == focused) {
                        c.away();
                    }
                } else if tx.focus_visible() {
                    c.arrive(&focused, tx);
                }
            })
            .on_any_press(move |s: &mut S, _, p, _| {
                if within(p, 0.0) {
                    press(s).put_away();
                }
            })
            .on_key_preview(move |s: &mut S, e, tx| match e.key {
                Key::Escape if open => {
                    keys(s).close();
                    true
                }
                Key::Tab if open && controls && !e.mods.shift => {
                    keys(s).inside = true;
                    tx.focus(inner.clone(), true);
                    true
                }
                _ => false,
            })
            .child(kit.build(k, layer))
    }
}

/// Whether a press was on the element that heard it, or `around` points beside it.
fn within(p: PointerEvent, around: f32) -> bool {
    p.x >= -around && p.y >= -around && p.x <= p.w + around && p.y <= p.h + around
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::{Cx, text};

    #[derive(Default)]
    struct Host {
        cards: HoverCardState,
        said: Vec<&'static str>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let page = col().gap(140.0).padding(20.0).children(["Pump 4", "Pump 5"].into_iter().map(|name| {
            let card = HoverCard::new(name, &s.cards, |s: &mut Host| &mut s.cards).controls();
            let link = small_button(k, name, None, Weight::Quiet).on_press(move |s: &mut Host| s.said.push(name));
            let more = move || col().child(text(format!("{name} runs"))).child(small_button(k, &format!("Open {name}"), None, Weight::Secondary).on_press(|s: &mut Host| s.said.push("open")));
            row().child(card.build(k, link, more, &mut layer))
        }));
        let page = page.child(small_button(k, "Other", None, Weight::Quiet));
        rune_kit::root(row().child(page), layer)
    }

    fn open() -> Window<Host> {
        window(Host::default(), view, |s, now, tx| s.cards.poll(now, tx))
    }

    fn over(w: &mut Window<Host>, name: &str) {
        let r = w.rt.elements().into_iter().rfind(|e| !e.exiting && e.label.as_deref() == Some(name)).unwrap().rect;
        w.rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        w.rt.frame(0.0);
    }

    #[test]
    fn it_opens_after_a_rest_and_the_pointer_can_go_into_it() {
        let mut w = open();
        over(&mut w, "Pump 4");
        w.wait(0.4);
        over(&mut w, "Other");
        w.wait(0.8);
        assert!(!w.shows("Pump 4 runs"), "passing over opens nothing");
        over(&mut w, "Pump 4");
        w.wait(0.7);
        assert!(w.shows("Pump 4 runs"));
        w.rt.pointer_move(500.0, 600.0);
        w.wait(0.2);
        over(&mut w, "Open Pump 4");
        w.wait(1.0);
        assert!(w.shows("Pump 4 runs"));
        w.press("Open Pump 4");
        assert_eq!((w.rt.state.said.as_slice(), w.rt.state.cards.shown()), (["open"].as_slice(), "Pump 4"));
        w.rt.pointer_move(500.0, 600.0);
        w.wait(0.5);
        assert!(!w.shows("Pump 4 runs"));
    }

    #[test]
    fn one_card_shows_at_a_time_and_a_press_puts_it_away() {
        let mut w = open();
        over(&mut w, "Pump 4");
        w.wait(0.7);
        over(&mut w, "Pump 5");
        w.wait(0.7);
        assert_eq!(w.rt.state.cards.shown(), "Pump 5");
        w.press("Pump 5");
        w.wait(1.0);
        assert_eq!((w.rt.state.said.as_slice(), w.rt.state.cards.shown()), (["Pump 5"].as_slice(), ""), "it stays away while the pointer rests there");
        over(&mut w, "Pump 4");
        w.wait(0.7);
        assert_eq!(w.rt.state.cards.shown(), "Pump 4");
    }

    #[test]
    fn the_keyboard_opens_it_goes_in_and_comes_back() {
        let mut w = open();
        w.tab_to("Pump 4");
        w.wait(0.4);
        assert!(!w.shows("Pump 4 runs"));
        w.wait(0.4);
        assert!(w.shows("Pump 4 runs"));
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Open Pump 4");
        w.key(Key::Tab);
        w.wait(1.0);
        assert_eq!((w.focused().as_str(), w.rt.state.cards.shown()), ("Pump 4", ""));
        w.key(Key::Tab);
        w.wait(0.7);
        assert_eq!((w.focused().as_str(), w.rt.state.cards.shown()), ("Pump 5", "Pump 5"));
        w.key(Key::Escape);
        w.wait(1.0);
        assert_eq!((w.focused().as_str(), w.rt.state.cards.shown()), ("Pump 5", ""));
    }

    #[test]
    fn tab_leaves_a_card_that_holds_nothing_to_press_yet() {
        let view: fn(&Host, &mut Cx<Host>) -> El = |s, _| {
            let (k, mut layer) = (&skin(), Vec::new());
            let name = small_button(k, "Pump 4", None, Weight::Quiet).on_press(|_: &mut Host| {});
            let card = HoverCard::new("Pump 4", &s.cards, |s: &mut Host| &mut s.cards).controls().build(k, name, || text("Loading"), &mut layer);
            rune_kit::root(row().child(card).child(small_button(k, "Other", None, Weight::Quiet).on_press(|_: &mut Host| {})), layer)
        };
        let mut w = window(Host::default(), view, |s, now, tx| s.cards.poll(now, tx));
        w.tab_to("Pump 4");
        w.wait(0.8);
        assert!(w.shows("Loading"));
        w.key(Key::Tab);
        w.key(Key::Tab);
        w.key(Key::Tab);
        w.wait(1.0);
        assert_eq!((w.focused().as_str(), w.rt.state.cards.shown()), ("Other", ""));
    }

    #[test]
    fn closing_nothing_blocks_nothing() {
        let mut w = open();
        w.rt.update(|s, _| s.cards.close());
        w.tab_to("Pump 4");
        w.wait(0.8);
        assert_eq!(w.rt.state.cards.shown(), "Pump 4");
    }
}
