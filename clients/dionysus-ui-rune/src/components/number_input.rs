//! Number input: rune-kit's number field in a [`FormField`]. Minus and plus step it, and keep going
//! while held; the arrow keys step too, Page Up and Page Down by more, Home and End go to its limits.
//! The unit stands right after the value, and at rest the digits are grouped by three.

use super::form_field::FormField;
use super::icons::icon;
use super::{Lens, Size, glyph, pressable, ui};
use crate::render::Skin;
use rune::{Drag, El, Icon, Key, KeyEvent, Mods, Phase, Tx, el, row, text};
use rune_kit::{NumberField, NumberFieldState};
use std::rc::Rc;

icon!(MINUS, r#"<path d="M3 8h10"/>"#);
icon!(PLUS, r#"<path d="M8 3v10M3 8h10"/>"#);

/// The number of a [`NumberInput`]; none while it is empty.
#[derive(Clone, Debug, Default)]
pub struct NumberInputState {
    field: NumberFieldState,
    focused: bool,
    held: Option<Held>,
    /// A pointer went down on a button and has stepped it, so the press that follows does not.
    down: bool,
    /// The held button changed the value since the host was last told.
    untold: bool,
}

/// A button held down: which way it steps, when next, and how long after the last time.
#[derive(Clone, Copy, Debug)]
struct Held {
    by: f64,
    due: f64,
    pause: f64,
    limits: Limits,
}

/// How a number may change.
#[derive(Clone, Copy, Debug)]
struct Limits {
    min: f64,
    max: f64,
    step: f64,
}

impl Limits {
    fn clamp(self, v: f64) -> f64 {
        // 0.1 + 0.2 is not 0.3; ten decimals are, and more than any field shows.
        ((v * 1e10).round() / 1e10).max(self.min).min(self.max)
    }

    /// `by` away from `from`, on the grid of steps that starts at the lower limit, or at 0. An empty
    /// field starts at the limit itself.
    fn next(self, from: Option<f64>, by: f64) -> f64 {
        let origin = if self.min.is_finite() { self.min } else { 0.0 };
        let Some(from) = from else { return self.clamp(origin) };
        let at = (from - origin) / self.step;
        // How far off a whole step a float may be, which grows with the number.
        let slack = (at.abs() * 4.0 * f64::EPSILON).max(1e-9);
        let at = if by.abs() > self.step {
            ((from + by - origin) / self.step).round()
        } else if by > 0.0 {
            // Off the grid, the first step lands on it.
            (at + slack).floor() + 1.0
        } else {
            (at - slack).ceil() - 1.0
        };
        self.clamp(origin + at * self.step)
    }
}

impl NumberInputState {
    pub fn new(value: Option<f64>) -> NumberInputState {
        let mut s = NumberInputState::default();
        s.set(value);
        s
    }

    pub fn value(&self) -> Option<f64> {
        self.field.value()
    }

    /// Another value, set by the host.
    pub fn set(&mut self, value: Option<f64>) {
        let words = value.map(|v| if self.focused { format!("{v}") } else { spoken(v) }).unwrap_or_default();
        self.field.set_value_formatted(value, words);
    }

    /// Steps by `by`; whether the value changed.
    fn step(&mut self, by: f64, limits: Limits) -> bool {
        let typed = self.field.text().replace(',', "").parse().ok().filter(|v: &f64| v.is_finite()).or(self.value());
        self.put(limits.next(typed, by))
    }

    fn put(&mut self, to: f64) -> bool {
        let before = self.value();
        self.set(Some(to));
        before != self.value()
    }

    /// Steps on while a button is held: after a pause, then faster and faster.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(mut h) = self.held else { return false };
        let due = now >= h.due;
        if due {
            h.pause = if h.pause >= 0.4 { 0.12 } else { (h.pause * 0.9).max(0.04) };
            h.due = now + h.pause;
            // At its limit it has nowhere to go.
            let stepped = self.step(h.by, h.limits);
            self.untold |= stepped;
            self.held = stepped.then_some(h);
        }
        if self.held.is_some() {
            tx.wake_at(h.due);
        }
        due
    }
}

/// `-12,840.5`: the digits before the point grouped by three.
fn spoken(v: f64) -> String {
    let plain = format!("{}", v.abs());
    let (whole, rest) = plain.split_at(plain.find('.').unwrap_or(plain.len()));
    let whole = whole.parse().map_or_else(|_| whole.to_owned(), super::grouped);
    format!("{}{whole}{rest}", if v < 0.0 { "-" } else { "" })
}

type Change<S> = Rc<dyn Fn(&mut S, Option<f64>, &mut Tx)>;
type Enter<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// A field for one number. `key` is unique in the window.
pub struct NumberInput<'a, S> {
    key: String,
    state: &'a NumberInputState,
    at: Lens<S, NumberInputState>,
    field: FormField,
    limits: Limits,
    big: Option<f64>,
    decimals: u8,
    unit: String,
    prefix: String,
    placeholder: String,
    about: Option<String>,
    on_enter: Option<Enter<S>>,
    size: Size,
    read_only: bool,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> NumberInput<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a NumberInputState, at: impl Fn(&mut S) -> &mut NumberInputState + 'static) -> Self {
        let limits = Limits { min: f64::NEG_INFINITY, max: f64::INFINITY, step: 1.0 };
        NumberInput { key: key.into(), state, at: Rc::new(at), field, limits, big: None, decimals: 0, unit: String::new(), prefix: String::new(), placeholder: String::new(), about: None, on_enter: None, size: Size::default(), read_only: false, on_change: None }
    }

    /// The lowest value; less is raised to it.
    pub fn min(mut self, min: f64) -> Self {
        self.limits.min = min;
        self
    }

    /// The highest value; more is lowered to it.
    pub fn max(mut self, max: f64) -> Self {
        self.limits.max = max;
        self
    }

    /// How much a button and an arrow key change it; 1 unless set.
    pub fn step(mut self, step: f64) -> Self {
        self.limits.step = if step > 0.0 && step.is_finite() { step } else { 1.0 };
        self
    }

    /// How much Page Up and Page Down change it; ten steps unless set.
    pub fn big_step(mut self, step: f64) -> Self {
        self.big = Some(step.abs());
        self
    }

    /// How many decimals may be typed; none unless set.
    pub fn decimals(mut self, n: u8) -> Self {
        self.decimals = n;
        self
    }

    /// After the value: "tokens", "%".
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    /// Before the value: "$".
    pub fn prefix(mut self, words: impl Into<String>) -> Self {
        self.prefix = words.into();
        self
    }

    /// Shown while it is empty.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Return was pressed in the field; what was typed is already told.
    pub(crate) fn on_enter(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_enter = Some(Rc::new(f));
        self
    }

    /// Told to a screen reader in place of the field's hint and error, where the host draws those itself.
    pub(crate) fn about(mut self, words: impl Into<String>) -> Self {
        self.about = Some(words.into());
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// The value changed, by a step or by typing; of a held button, once it is let go.
    pub fn on_change(mut self, f: impl Fn(&mut S, Option<f64>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (t, h, limits, font) = (self.state, self.size.button().0 + 4.0, self.limits, ui(400.0));
        let (disabled, big) = (self.field.is_disabled(), self.big.unwrap_or(limits.step * 10.0));
        // Changes the state by `f`, and tells the host when that changed the value.
        let told = self.on_change.clone();
        let at = self.at.clone();
        let change = Rc::new(move |s: &mut S, tx: &mut Tx, f: &dyn Fn(&mut NumberInputState) -> bool| {
            if f(at(s))
                && let Some(told) = &told
            {
                let value = at(s).value();
                told(s, value, tx);
            }
        });
        let about = [self.unit.clone(), self.about.clone().unwrap_or_else(|| self.field.about())].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
        let (edit, left, done, told, keyed, read_only) = (self.at.clone(), self.at.clone(), self.at.clone(), self.on_change.clone(), change.clone(), self.read_only);
        let enter = self.on_enter.clone();
        let mut input = NumberField::new(&t.field)
            .label(self.field.name())
            .description(about)
            .placeholder(self.placeholder.clone())
            .step(limits.step)
            .decimals(self.decimals)
            .allow_empty(true)
            .text_style(font)
            .height(h)
            .width(None)
            .invalid(self.field.is_invalid())
            .disabled(disabled)
            .read_only(read_only)
            .on_edit(move |s: &mut S| &mut edit(s).field)
            // Digits are typed without commas and shown with them once the field is left. Of the two
            // calls as it is left, the later one finds the value taken over.
            .on_focus_change(move |s: &mut S, focused, _| {
                let t = left(s);
                t.focused = focused;
                let plain = t.value().map(|v| format!("{v}")).unwrap_or_default();
                if focused || t.field.text() == plain {
                    t.set(t.value());
                }
            })
            .on_commit_tx(move |s: &mut S, _, _| {
                let t = done(s);
                if !t.focused {
                    t.set(t.value());
                }
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                if read_only || ev.mods != Mods::default() {
                    return false;
                }
                if let (Key::Enter, Some(f)) = (&ev.key, &enter) {
                    f(s, tx);
                    return true;
                }
                let by = match ev.key {
                    Key::Up => limits.step,
                    Key::Down => -limits.step,
                    Key::PageUp => big,
                    Key::PageDown => -big,
                    Key::Home if limits.min.is_finite() => f64::NEG_INFINITY,
                    Key::End if limits.max.is_finite() => f64::INFINITY,
                    _ => return false,
                };
                keyed(s, tx, &|t| if by.is_finite() { t.step(by, limits) } else { t.put(if by < 0.0 { limits.min } else { limits.max }) });
                true
            });
        if limits.min.is_finite() {
            input = input.min(limits.min);
        }
        if limits.max.is_finite() {
            input = input.max(limits.max);
        }
        if let Some(told) = told {
            input = input.on_change_tx(move |s: &mut S, v, tx| told(s, v, tx));
        }
        if !self.prefix.is_empty() {
            input = input.prefix(self.prefix.clone());
        }
        let mut boxed = input.build(k);
        if !self.unit.is_empty() && !(t.field.text().is_empty() && self.placeholder.is_empty()) {
            // Right after the digits, wherever they end.
            let wide = |words: &str| rune::text::measure(words, &[], font, None).0;
            let shown = if t.field.text().is_empty() { &self.placeholder } else { t.field.text() };
            let before = if self.prefix.is_empty() { 0.0 } else { wide(&self.prefix) + 6.0 };
            boxed = boxed.child(row().key("unit").pin(Some(12.0 + before + wide(shown) + 5.0), Some(0.0), None, Some(0.0)).center_y().a11y_hidden().child(text(self.unit.clone()).font(font).color(k.c.text_weak)));
        }
        if !read_only {
            let side = (h - 8.0).min(24.0);
            let button = |up: bool| {
                let by = if up { limits.step } else { -limits.step };
                let stuck = disabled || t.value().is_some_and(|v| if up { v >= limits.max } else { v <= limits.min });
                let e = pressable(el().key(if up { "more" } else { "less" }).size(side, side).center().radius((k.geometry.radius * 0.6).round()), k, if up { "Increase" } else { "Decrease" }).description(self.field.name());
                // The arrow keys step, so the buttons are for the pointer and Tab goes past them.
                let e = e.focusable(false).preserve_focus_on_press(true).child(glyph(if up { &PLUS } else { &MINUS }, 14.0, k.c.text_weak));
                // Held to the limit, it still hears that it is let go.
                if stuck && !t.down {
                    return e.disabled(true).layer_opacity(0.4);
                }
                let (pressed, held, at, press_at) = (change.clone(), change.clone(), self.at.clone(), self.at.clone());
                e.on_press_tx(move |s: &mut S, tx| {
                    if !std::mem::take(&mut press_at(s).down) {
                        pressed(s, tx, &|t| t.step(by, limits));
                    }
                })
                .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                    let inside = (0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y);
                    match d.phase {
                        Phase::Down => {
                            let due = tx.clock() + 0.4;
                            held(s, tx, &|t| t.step(by, limits));
                            let t = at(s);
                            (t.down, t.held) = (true, Some(Held { by, due, pause: 0.4, limits }));
                            tx.wake_at(due);
                        }
                        Phase::Move if inside => {}
                        _ => held(s, tx, &|t| {
                            t.held = None;
                            // Released elsewhere, no press follows.
                            t.down &= inside;
                            std::mem::take(&mut t.untold)
                        }),
                    }
                })
            };
            boxed = boxed.pr(5.0).child(row().key("steps").gap(2.0).self_center().child(button(false)).child(button(true)));
        }
        self.field.around(k, self.key, boxed)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        n: NumberInputState,
        told: Vec<Option<f64>>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let n = NumberInput::new("n", FormField::new("Token limit"), &s.n, |s: &mut Host| &mut s.n).min(500.0).max(12_000.0).step(500.0).unit("tokens").on_change(|s, v, _| s.told.push(v));
        rune::col().child(n.build(k)).child(super::super::small_button(k, "Next", None, super::super::Weight::Quiet))
    }

    fn open(value: Option<f64>) -> Window<Host> {
        window(Host { n: NumberInputState::new(value), told: Vec::new() }, view, |s, now, tx| s.n.poll(now, tx))
    }

    #[test]
    fn steps_stay_on_the_grid_and_in_the_limits() {
        let l = Limits { min: 1.0, max: 10.0, step: 2.0 };
        // The grid starts at the lower limit: 1, 3, 5, 7, 9.
        assert_eq!([l.next(None, 2.0), l.next(Some(1.0), 2.0), l.next(Some(4.0), 2.0), l.next(Some(4.0), -2.0), l.next(Some(9.5), 2.0), l.next(Some(1.0), 20.0)], [1.0, 3.0, 5.0, 3.0, 10.0, 10.0]);
        let free = Limits { min: f64::NEG_INFINITY, max: f64::INFINITY, step: 0.1 };
        let cents = Limits { step: 0.01, ..free };
        assert_eq!((cents.next(Some(223_736.36), 0.01), cents.next(Some(223_736.36), -0.01)), (223_736.37, 223_736.35), "far from 0 a step still counts");
        assert_eq!((free.next(Some(0.2), 0.1), free.next(Some(0.0), -0.1), free.next(None, 0.1)), (0.3, -0.1, 0.0));
        assert_eq!([spoken(-12840.5), spoken(999.0), spoken(4000.0)], ["-12,840.5", "999", "4,000"]);
    }

    #[test]
    fn digits_are_grouped_at_rest_and_typed_plain() {
        let mut w = open(Some(4000.0));
        assert_eq!(w.rt.state.n.field.text(), "4,000");
        w.tab_to("Token limit");
        assert_eq!(w.rt.state.n.field.text(), "4000");
        w.key(Key::Text("0".into()));
        w.tab_to("Next");
        assert_eq!((w.rt.state.n.value(), w.rt.state.n.field.text()), (Some(12_000.0), "12,000"), "over the limit is lowered to it");
        assert_eq!(w.rt.state.told, [Some(12_000.0)]);
    }

    #[test]
    fn the_keys_step_and_go_to_the_limits() {
        let mut w = open(Some(4000.0));
        w.tab_to("Token limit");
        for (key, want) in [(Key::Up, 4500.0), (Key::Down, 4000.0), (Key::PageUp, 9000.0), (Key::End, 12_000.0), (Key::Up, 12_000.0), (Key::Home, 500.0), (Key::Down, 500.0)] {
            w.key(key.clone());
            assert_eq!(w.rt.state.n.value(), Some(want), "{key:?}");
        }
        assert_eq!(w.rt.state.told.len(), 5, "a key at the limit changes nothing");
    }

    #[test]
    fn a_held_button_steps_on_until_let_go_and_a_click_steps_once() {
        let mut w = open(Some(1000.0));
        w.press("Increase");
        w.wait(1.0);
        assert_eq!(w.rt.state.n.value(), Some(1500.0));
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Increase")).unwrap().rect;
        w.rt.pointer_move(r[0] + 5.0, r[1] + 5.0);
        w.rt.pointer_down(r[0] + 5.0, r[1] + 5.0);
        w.rt.frame(0.0);
        w.wait(0.3);
        assert_eq!(w.rt.state.n.value(), Some(2000.0), "it waits first");
        w.wait(0.5);
        let held = w.rt.state.n.value().unwrap();
        assert!((3500.0..=6000.0).contains(&held), "{held}");
        w.rt.pointer_up(r[0] + 5.0, r[1] + 5.0);
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.told.last(), Some(&Some(held)), "let go, the host knows where it stopped");
        w.wait(0.5);
        assert_eq!(w.rt.state.n.value(), Some(held));
        w.wait(0.1);
        w.press("Decrease");
        assert_eq!(w.rt.state.n.value(), Some(held - 500.0));
    }

    #[test]
    fn a_button_held_to_the_limit_tells_the_limit() {
        let mut w = open(Some(11_000.0));
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Increase")).unwrap().rect;
        w.rt.pointer_move(r[0] + 5.0, r[1] + 5.0);
        w.rt.pointer_down(r[0] + 5.0, r[1] + 5.0);
        w.rt.frame(0.0);
        w.wait(1.5);
        w.rt.pointer_up(r[0] + 5.0, r[1] + 5.0);
        w.rt.frame(0.0);
        assert_eq!((w.rt.state.n.value(), w.rt.state.told.last()), (Some(12_000.0), Some(&Some(12_000.0))));
        w.press("Decrease");
        assert_eq!((w.rt.state.n.value(), w.rt.state.told.len()), (Some(11_500.0), 3), "{:?}", w.rt.state.told);
    }
}
