//! Checkbox: rune-kit's checkbox with a label and a quiet second line beside it, a mark that draws
//! itself, "some of them", an error, and a card whose whole row is the target.

use super::{Ask, card, ease, glide, rise, small, tick, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, LiveRegion, Shape, Transition, Tx, canvas, col, el, row, text};
use rune_kit::CheckboxColors;
use std::rc::Rc;

/// rune-kit fades its mark in; this one is empty, and the drawn mark lies over it.
static NO_MARK: Icon = Icon { name: "affect-NO-MARK", view: 16.0, body: "" };

/// One choice, on or off, in words.
pub struct Checkbox<S> {
    key: String,
    label: String,
    about: String,
    error: String,
    checked: Option<bool>,
    card: bool,
    disabled: bool,
    on_toggle: Option<Ask<S>>,
}

impl<S: 'static> Checkbox<S> {
    /// `key` is unique in the window; `label` names it.
    pub fn new(key: impl Into<String>, label: impl Into<String>, checked: bool) -> Self {
        Checkbox { key: key.into(), label: label.into(), about: String::new(), error: String::new(), checked: Some(checked), card: false, disabled: false, on_toggle: None }
    }

    /// A quiet second line under the label.
    pub fn about(mut self, words: impl Into<String>) -> Self {
        self.about = words.into();
        self
    }

    /// Some of what it stands for is on, and some is not: a dash, whatever `checked` said.
    pub fn some(mut self, some: bool) -> Self {
        if some {
            self.checked = None;
        }
        self
    }

    /// What is wrong with the answer, shown under it; empty when nothing is.
    pub fn error(mut self, words: impl Into<String>) -> Self {
        self.error = words.into();
        self
    }

    /// A framed row, pressable as a whole and washed while checked.
    pub fn card(mut self) -> Self {
        self.card = true;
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
        let (invalid, on) = (!self.error.is_empty(), self.checked != Some(false));
        let mut kit = k.kit.clone();
        kit.metrics.checkbox = Some(CheckboxColors { fill: k.accent, border: k.accent, mark: k.c.text_contrast });
        kit.radius.sm = 4.5;
        if invalid {
            kit.c.border_weak = k.c.danger.fg;
        }
        // The row is the control: its label and second line are part of the target.
        let square = rune_kit::Checkbox::new(self.checked == Some(true)).indeterminate(self.checked.is_none()).icon(&NO_MARK).build(&kit).focusable(false).a11y_hidden();
        let mark = match self.checked {
            Some(true) => Some(tick(k, 16.0, 1.8, k.c.text_contrast)),
            Some(false) => None,
            None => Some(dash(k)),
        };
        let square = el().key("box").size(16.0, 16.0).radius(4.5).focus_ring_for(self.key.clone(), k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus).child(square).children(mark.map(|m| m.absolute(0.0, 0.0)));
        let about = [&self.about, &self.error].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(". ");
        let e = row().key(self.key).role("checkbox").label(self.label.clone()).description(about).invalid(invalid);
        let e = match self.checked {
            Some(on) => e.checked(on),
            None => e.checked_mixed(),
        };
        let e = choice(k, e, self.disabled, self.on_toggle).w_full().gap(10.0).items_start().child(row().h(20.0).center_y().child(square)).child(words(k, &self.label, &self.about, if self.card { 500.0 } else { 400.0 }));
        let e = if self.card {
            let frame = card(k, "frame").w_full().radius(k.geometry.radius);
            let e = e.px(12.0).py(10.0).radius(k.geometry.radius);
            let e = if on { e.fill(wash(k)) } else { e };
            frame.child(if self.disabled { e } else { k.interactive_with(e, wash(k), k.c.text_strong.alpha(0.1)) })
        } else {
            e
        };
        let indent = if self.card { 2.0 } else { 26.0 };
        let error = invalid.then(|| text(self.error).key("error").font(small(400.0)).color(k.c.danger.fg).wrap().pl(indent).live_region(LiveRegion::Polite).transition(rise(k, -3.0)));
        col().w_full().gap(4.0).motion(glide(k)).child(e).children(error)
    }
}

/// The press, the keys and the dimming that a checkbox's and a switch's row share.
pub(crate) fn choice<S: 'static>(k: &Skin, e: El, disabled: bool, on_toggle: Option<Ask<S>>) -> El {
    let e = e.focusable(!disabled).no_focus_ring().disabled(disabled);
    match on_toggle {
        _ if disabled => e.layer_opacity(0.5),
        Some(f) => k.held(e).press_on_return().on_press_tx(move |s: &mut S, tx| f(s, tx)),
        None => e,
    }
    .radius(k.geometry.radius)
}

/// A label over its quiet second line; either may be empty.
pub(crate) fn words(k: &Skin, label: &str, about: &str, weight: f32) -> El {
    let label = (!label.is_empty()).then(|| text(label.to_owned()).key("label").font(ui(weight)).color(k.c.text_strong).wrap());
    let about = (!about.is_empty()).then(|| text(about.to_owned()).key("about").font(small(400.0)).color(k.c.text_weak).wrap());
    col().key("words").grow(1.0).shrink().min_w(0.0).a11y_hidden().children(label).children(about)
}

/// "Some of them": a dash that grows from its start.
fn dash(k: &Skin) -> El {
    let e = canvas(Shape::new().stroke(vec![[4.5, 8.0], [11.5, 8.0]], 1.8, k.c.text_contrast)).key("dash").size(16.0, 16.0).a11y_hidden();
    if k.motion.overlay > 0.0 { e.transition(Transition::draw()).transition_motion(ease(k, 0.2), ease(k, 0.12)) } else { e }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        all: [bool; 2],
        off: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let n = s.all.iter().filter(|on| **on).count();
        let whole = Checkbox::new("all", "Every pump", n == 2).some(n == 1).on_toggle(|s: &mut Host, _| s.all = [s.all != [true, true]; 2]);
        let one = Checkbox::new("one", "Pump 1", s.all[0]).about("North basin").card().disabled(s.off).on_toggle(|s: &mut Host, _| s.all[0] ^= true);
        let terms = Checkbox::<Host>::new("terms", "I have read the plan", false).error(if n == 0 { "Read the plan first" } else { "" });
        col().child(whole.build(k)).child(one.build(k)).child(terms.build(k))
    }

    fn toggled(w: &Window<Host>, name: &str) -> String {
        w.rt.accessibility_tree().nodes.iter().find(|(_, n)| n.label() == Some(name)).and_then(|(_, n)| n.toggled()).map(|t| format!("{t:?}")).unwrap_or_default()
    }

    #[test]
    fn the_whole_row_and_the_keyboard_toggle_it() {
        let mut w = window(Host::default(), view, |_, _, _| false);
        // The middle of the row is beside the box, on its card.
        w.press("Pump 1");
        assert!(w.rt.state.all[0]);
        assert_eq!((toggled(&w, "Pump 1").as_str(), toggled(&w, "Every pump").as_str()), ("True", "Mixed"));
        w.tab_to("Every pump");
        w.key(Key::Text(" ".into()));
        assert_eq!(w.rt.state.all, [true, true]);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.all, [false, false]);
    }

    #[test]
    fn a_disabled_one_stays_and_an_error_is_said_and_goes() {
        let mut w = window(Host { off: true, ..Host::default() }, view, |_, _, _| false);
        w.press("Pump 1");
        assert_eq!(w.rt.state.all, [false, false]);
        assert!(w.shows("Read the plan first"));
        w.press("Every pump");
        w.wait(0.6);
        assert!(!w.shows("Read the plan first"), "{:?}", w.drawn());
    }
}
