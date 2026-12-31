//! Popover: a small card at its trigger with a short form, a few settings or an explanation. The
//! focus goes into it and comes back; a press beside it, Escape or Tab past its end closes it, and
//! the page behind stays usable. rune-kit's `Popover` moves no focus and hears no keys, so this is
//! built on the parts under it: the raised surface, its scrolling and Rune's anchoring.

use super::{Lens, Style, ease, small, ui};
use crate::render::Skin;
use rune::{El, HasPopup, Key, PointerEvent, Transition, Tx, Vec2, col, row, text};
use rune_kit::{Placement, popover};
use std::rc::Rc;

/// Whether a popover is open.
#[derive(Clone, Copy, Debug, Default)]
pub struct PopoverState {
    open: bool,
    /// The press under way closed it: one on its own trigger must not open it again.
    pressed_away: bool,
    /// It just opened, and the focus is on its way to the first control.
    entering: bool,
    /// The last key in it was Tab: only then is the focus leaving it a reason to close, as a menu
    /// opened from inside takes the focus too.
    tabbed: bool,
}

impl PopoverState {
    /// Open from the start; the focus stays where it is.
    pub fn opened() -> PopoverState {
        PopoverState { open: true, ..PopoverState::default() }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Closes it, for a button in it: the focus goes back to the trigger.
    pub fn close(&mut self) {
        self.open = false;
    }
}

/// The popover for a [`PopoverState`]; a builder that ends in [`Popover::build`].
pub struct Popover<'a, S> {
    key: String,
    state: &'a PopoverState,
    at: Lens<S, PopoverState>,
    label: String,
    title: String,
    description: String,
    width: Option<f32>,
    placement: Placement,
    style: Style,
}

impl<'a, S: 'static> Popover<'a, S> {
    /// `label` names it for a screen reader; [`title`](Popover::title) shows a heading.
    pub fn new(key: impl Into<String>, state: &'a PopoverState, at: impl Fn(&mut S) -> &mut PopoverState + 'static, label: impl Into<String>) -> Self {
        let label = label.into();
        Popover { key: key.into(), state, at: Rc::new(at), label, title: String::new(), description: String::new(), width: None, placement: Placement::BottomStart, style: Style::default() }
    }

    /// A heading at the top.
    pub fn title(mut self, words: impl Into<String>) -> Self {
        self.title = words.into();
        self
    }

    /// A quiet line under the heading, read out with it.
    pub fn description(mut self, words: impl Into<String>) -> Self {
        self.description = words.into();
        self
    }

    /// Its width; as wide as its content, up to 360 points, unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// Where it opens; under the trigger, from its left edge, unless said. It turns round where
    /// there is no room.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// `trigger`, a button without a handler of its own, opens and closes it. `content` is built
    /// only while it is open.
    pub fn build(self, k: &Skin, trigger: El, content: impl FnOnce() -> El, layer: &mut Vec<El>) -> El {
        let (open, home, card) = (self.state.open, format!("{}-trigger", self.key), format!("{}-popover", self.key));
        let (toggle, press, keys, inside) = (self.at.clone(), self.at.clone(), self.at.clone(), card.clone());
        let trigger = trigger.expanded(open).has_popup(HasPopup::Dialog).on_press_tx(move |s: &mut S, tx| {
            let p = toggle(s);
            p.open = !p.open && !(p.pressed_away && !tx.by_keys());
            (p.pressed_away, p.entering) = (false, p.open);
            if p.open {
                tx.focus_when_shown(inside.clone(), tx.by_keys());
            }
        });
        let trigger = row().key(home.clone()).child(trigger).on_any_press(move |s: &mut S, _, p, _| {
            // This runs after the popover heard the same press. One it did not hear, as it was
            // closed, did not close it.
            press(s).pressed_away &= open && within(p);
        });
        let trigger = trigger.on_key_preview(move |s: &mut S, e, _| {
            if open && matches!(e.key, Key::Escape | Key::Tab) {
                keys(s).close();
            }
            open && e.key == Key::Escape
        });
        if open {
            layer.push(self.card(k, content(), home, card));
        }
        trigger
    }

    fn card(self, k: &Skin, content: El, home: String, key: String) -> El {
        let (pad, more, gap) = if self.style == Style::Tray { (16.0, 4.0, 14.0) } else { (14.0, 0.0, 12.0) };
        let title = (!self.title.is_empty()).then(|| text(self.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere().role("heading"));
        let words = (!self.description.is_empty()).then(|| text(self.description.clone()).key("description").font(small(400.0)).color(k.c.text_weak).wrap().wrap_anywhere());
        let has_head = title.is_some() || words.is_some();
        let head = has_head.then(|| col().key("head").w_full().gap(2.0).children(title).children(words));
        let first = format!("{key}-content");
        let content = col().key(first.clone()).w_full().child(content);
        let all = col().w_full().padding(pad).gap(gap).children(head).child(content);
        let (press, keys, enter, leave, back) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at, home.clone());
        let e = col().key(key).role("dialog").label(self.label).description(self.description).focusable(true).tab_index(-1).no_focus_ring();
        let e = match self.width {
            Some(w) => e.w(w),
            None => e.max_w(360.0),
        };
        let e = e
            .on_any_press(move |s: &mut S, _, p, _| {
                if !within(p) {
                    *press(s) = PopoverState { pressed_away: true, ..PopoverState::default() };
                }
            })
            .on_key_preview(move |s: &mut S, e, _| {
                keys(s).tabbed = e.key == Key::Tab;
                let escape = e.key == Key::Escape;
                if escape {
                    keys(s).close();
                }
                escape
            })
            .on_focus_change(move |s: &mut S, on, tx| {
                // On to the first control, if there is one.
                if on && std::mem::take(&mut enter(s).entering) {
                    tx.focus(first.clone(), tx.focus_visible());
                }
            })
            .on_focus_within_change(move |s: &mut S, on, tx: &mut Tx| {
                // Past its last control. A press is heard above.
                if !on && std::mem::take(&mut leave(s).tabbed) && leave(s).open {
                    leave(s).close();
                    tx.focus(back.clone(), true);
                }
            })
            .focus_return(home.clone());
        let e = popover::raised(k, e, k.geometry.card_radius + 2.0 + more).child(popover::fit_scroll(all));
        let e = popover::anchored(k, e, &home, self.placement, 6.0);
        if k.motion.overlay == 0.0 {
            return e.transition(Transition::none());
        }
        e.transition(Transition::asymmetric(Transition::scale_anchor(0.96, corner(self.placement)), Transition::opacity())).transition_motion(ease(k, 0.22), ease(k, 0.12))
    }
}

/// The point it grows out of: the edge it is attached to.
fn corner(p: Placement) -> Vec2 {
    use Placement::*;
    let x = match p {
        TopStart | BottomStart | Right | RightStart | RightEnd => 0.0,
        TopEnd | BottomEnd | Left | LeftStart | LeftEnd => 1.0,
        Top | Bottom => 0.5,
    };
    let y = match p {
        Bottom | BottomStart | BottomEnd | LeftStart | RightStart => 0.0,
        Top | TopStart | TopEnd | LeftEnd | RightEnd => 1.0,
        Left | Right => 0.5,
    };
    Vec2::new(x, y)
}

/// Whether a press was on the element that heard it.
fn within(p: PointerEvent) -> bool {
    p.x >= 0.0 && p.y >= 0.0 && p.x <= p.w && p.y <= p.h
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        form: PopoverState,
        note: PopoverState,
        said: Vec<&'static str>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let button = |name: &'static str| small_button(k, name, None, Weight::Secondary);
        let form = Popover::new("form", &s.form, |s: &mut Host| &mut s.form, "Limits").title("Limits").description("For this pump alone");
        let fields = || row().gap(8.0).child(button("Lower").on_press(|s: &mut Host| s.said.push("lower"))).child(button("Done").on_press(|s: &mut Host| s.form.close()));
        let form = form.build(k, button("Set limits"), fields, &mut layer);
        let note = Popover::new("note", &s.note, |s: &mut Host| &mut s.note, "What this is");
        let note = note.build(k, button("Explain"), || text("Read every ten minutes."), &mut layer);
        let page = row().gap(200.0).child(form).child(note);
        rune_kit::root(col().child(page).child(col().pt(300.0).child(button("Other").on_press(|s: &mut Host| s.said.push("other")))), layer)
    }

    fn open(button: &str) -> Window<Host> {
        let mut w = window(Host::default(), view, |_, _, _| false);
        w.tab_to(button);
        w.key(Key::Enter);
        w.wait(0.4);
        w
    }

    #[test]
    fn the_focus_goes_in_and_comes_back_however_it_closes() {
        for close in [&[Key::Escape][..], &[Key::Tab, Key::Enter], &[Key::Tab, Key::Tab]] {
            let mut w = open("Set limits");
            assert_eq!(w.focused(), "Lower");
            assert!(w.shows("For this pump alone"));
            for key in close {
                w.key(key.clone());
            }
            w.wait(0.4);
            assert!(!w.rt.state.form.is_open(), "{close:?}");
            assert_eq!(w.focused(), "Set limits", "{close:?}");
        }
    }

    #[test]
    fn a_press_beside_it_closes_it_and_still_does_what_it_does() {
        let mut w = open("Set limits");
        w.press("Lower");
        assert!(w.rt.state.form.is_open());
        w.press("Other");
        w.wait(0.4);
        assert!(!w.rt.state.form.is_open());
        assert_eq!(w.rt.state.said, ["lower", "other"]);
        w.press("Set limits");
        w.wait(0.4);
        assert!(w.rt.state.form.is_open());
        w.press("Set limits");
        w.wait(0.4);
        assert!(!w.rt.state.form.is_open(), "its own trigger closes it for good");
        w.press("Set limits");
        assert!(w.rt.state.form.is_open());
        w.press("Explain");
        w.wait(0.4);
        assert_eq!((w.rt.state.form.is_open(), w.rt.state.note.is_open()), (false, true));
    }

    #[test]
    fn words_alone_take_the_focus_and_give_it_back() {
        let mut w = open("Explain");
        assert_eq!(w.focused(), "What this is");
        w.key(Key::Escape);
        w.wait(0.4);
        assert_eq!((w.focused().as_str(), w.rt.state.note.is_open()), ("Explain", false));
    }

    #[test]
    fn a_press_on_the_trigger_that_came_to_nothing_leaves_the_next_one_whole() {
        let at = |w: &Window<Host>| {
            let r = w.rt.elements().into_iter().rfind(|e| !e.exiting && e.label.as_deref() == Some("Set limits")).unwrap().rect;
            (r[0] + 8.0, r[1] + 8.0)
        };
        for by_key in [false, true] {
            for second_button in [false, true] {
                let mut w = open("Set limits");
                let (x, y) = at(&w);
                if second_button {
                    w.rt.secondary_down(x, y);
                    w.rt.secondary_up(x, y);
                } else {
                    w.rt.pointer_down(x, y);
                    w.rt.pointer_move(x, y + 400.0);
                    w.rt.pointer_up(x, y + 400.0);
                }
                w.wait(0.4);
                assert!(!w.rt.state.form.is_open());
                if by_key {
                    w.tab_to("Set limits");
                    w.key(Key::Enter);
                } else {
                    w.press("Set limits");
                }
                assert!(w.rt.state.form.is_open(), "by key {by_key}, second button {second_button}");
            }
        }
    }

    #[test]
    fn a_menu_inside_opens_from_the_keyboard_and_the_popover_stays() {
        #[derive(Default)]
        struct Nested {
            card: PopoverState,
            menu: super::super::MenuState,
            picked: bool,
        }
        fn view(s: &Nested, _: &mut Cx<Nested>) -> El {
            let k = &skin();
            let (mut layer, mut inner) = (Vec::new(), Vec::new());
            let menu = super::super::ActionMenu::new("menu", &s.menu, |s: &mut Nested| &mut s.menu).item(rune_kit::MenuItem::new("Daily"), |s, _| s.picked = true);
            let content = || menu.dropdown(small_button(k, "How often", None, Weight::Secondary), k, &mut inner);
            let card = Popover::new("card", &s.card, |s: &mut Nested| &mut s.card, "The plan").build(k, small_button(k, "Plan", None, Weight::Secondary), content, &mut layer);
            layer.extend(inner);
            rune_kit::root(col().child(row().child(card)), layer)
        }
        let mut w = window(Nested::default(), view, |_, _, _| false);
        w.tab_to("Plan");
        w.key(Key::Enter);
        w.wait(0.4);
        assert_eq!(w.focused(), "How often");
        w.key(Key::Enter);
        w.wait(0.4);
        assert!(w.rt.state.card.is_open() && w.rt.state.menu.is_open());
        assert_eq!(w.focused(), "Daily");
        w.key(Key::Enter);
        w.wait(0.4);
        assert!(std::mem::take(&mut w.rt.state.picked) && w.rt.state.card.is_open());
        w.press("How often");
        w.wait(0.4);
        w.press("Daily");
        w.wait(0.4);
        assert!(w.rt.state.picked && w.rt.state.card.is_open());
        assert_eq!(w.focused(), "How often");
        w.key(Key::Tab);
        w.wait(0.4);
        assert!(!w.rt.state.card.is_open(), "Tab past its end still closes it");
        assert_eq!(w.focused(), "Plan");
    }
}
