//! Text field: rune-kit's text input in a [`FormField`], with words or an icon before and after the
//! value, a clear, a reveal and a copy button, and a length limit with its count.

use super::form_field::FormField;
use super::icons::icon;
use super::{Ask, COPIED, Lens, Moment, Size, copy_button, glyph, pop, pressable, spinner, ui};
use crate::render::Skin;
use rune::{El, Icon, Key, KeyEvent, LiveRegion, TextEdit, Tx, el, row, text};
use rune_kit::TextInput;
use std::rc::Rc;

icon!(EYE, "1.3", r#"<path d="M1.6 8S3.9 3.6 8 3.6 14.4 8 14.4 8 12.1 12.4 8 12.4 1.6 8 1.6 8Z"/><circle cx="8" cy="8" r="2"/>"#);
icon!(EYE_OFF, "1.3", r#"<path d="M6.3 3.8A6 6 0 0 1 8 3.6c4.1 0 6.4 4.4 6.4 4.4a11 11 0 0 1-1.5 2M4.5 4.7A10.5 10.5 0 0 0 1.6 8s2.3 4.4 6.4 4.4a6 6 0 0 0 3.5-1.1"/><path d="M6.6 6.7a2 2 0 0 0 2.8 2.8M2.2 2.2l11.6 11.6"/>"#);

/// A filled disc with a cross cut out of it.
pub(crate) static CLEAR: Icon = Icon {
    name: "affect-CLEAR",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M12 2.25c-5.385 0-9.75 4.365-9.75 9.75s4.365 9.75 9.75 9.75 9.75-4.365 9.75-9.75S17.385 2.25 12 2.25Zm3.53 12.22a.75.75 0 1 1-1.06 1.06L12 13.06l-2.47 2.47a.75.75 0 0 1-1.06-1.06L10.94 12 8.47 9.53a.75.75 0 0 1 1.06-1.06L12 10.94l2.47-2.47a.75.75 0 1 1 1.06 1.06L13.06 12l2.47 2.47Z"/>"#,
};

/// The text of a [`TextField`], and what its buttons remember.
#[derive(Clone, Default)]
pub struct TextFieldState {
    edit: TextEdit,
    /// Characters in it before the last edit, so an edit over the limit is cut and not what stood there.
    count: usize,
    revealed: bool,
    copied: Moment,
}

impl TextFieldState {
    pub fn new(text: &str) -> TextFieldState {
        TextFieldState { edit: TextEdit::new(text), count: text.chars().count(), ..TextFieldState::default() }
    }

    pub fn text(&self) -> &str {
        &self.edit.text
    }

    /// Other text, set by the host; it may be longer than the field's limit.
    pub fn set_text(&mut self, text: &str) {
        self.edit.replace_text(text);
        self.count = text.chars().count();
    }

    /// Ends the copy button's tick.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.copied.poll(now, tx)
    }
}

/// Whether a key that types would only be taken back by [`limit`]. Refused before it is typed, it
/// leaves the undo steps alone.
pub(crate) fn is_full(edit: &TextEdit, ev: &KeyEvent, max: Option<usize>) -> bool {
    let types = matches!(ev.key, Key::Text(_) | Key::Enter) && !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
    let (start, end) = edit.range();
    types && start == end && !edit.is_composing() && max.is_some_and(|max| edit.text.chars().count() >= max)
}

/// Takes back what the last edit, a paste most likely, put in over `max` characters, where the caret
/// stands. The undo steps go with it: one of them would bring the long text back.
pub(crate) fn limit(edit: &mut TextEdit, count: &mut usize, max: Option<usize>) {
    let n = edit.text.chars().count();
    let over = max.map_or(0, |max| n.saturating_sub(max.max(*count)));
    // While an input method composes, its text is not final yet.
    if over > 0 && !edit.is_composing() {
        let end = edit.range().1;
        let start = edit.text[..end].char_indices().rev().nth(over - 1).map_or(0, |(i, _)| i);
        let cut = format!("{}{}", &edit.text[..start], &edit.text[end..]);
        edit.replace_text(cut);
        edit.set_caret(start);
    }
    *count = edit.text.chars().count();
}

/// What stands inside a field beside its value.
#[derive(Clone, Debug)]
pub enum Affix {
    /// Quiet words right against the value: "https://", "EUR".
    Words(String),
    Icon(&'static Icon),
    /// A turning arc in an icon's place: what was typed is at work.
    Busy,
}

impl From<&str> for Affix {
    fn from(words: &str) -> Affix {
        Affix::Words(words.into())
    }
}

impl From<&'static Icon> for Affix {
    fn from(icon: &'static Icon) -> Affix {
        Affix::Icon(icon)
    }
}

/// One line of text. `key` is unique in the window.
pub struct TextField<'a, S> {
    key: String,
    state: &'a TextFieldState,
    at: Lens<S, TextFieldState>,
    field: FormField,
    placeholder: String,
    before: Option<Affix>,
    after: Option<Affix>,
    size: Size,
    clearable: bool,
    copyable: bool,
    secret: bool,
    read_only: bool,
    max: Option<usize>,
    on_change: Option<Ask<S>>,
    on_submit: Option<Ask<S>>,
}

impl<'a, S: 'static> TextField<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a TextFieldState, at: impl Fn(&mut S) -> &mut TextFieldState + 'static) -> Self {
        TextField { key: key.into(), state, at: Rc::new(at), field, placeholder: String::new(), before: None, after: None, size: Size::default(), clearable: false, copyable: false, secret: false, read_only: false, max: None, on_change: None, on_submit: None }
    }

    /// Shown while it is empty.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn prefix(mut self, affix: impl Into<Affix>) -> Self {
        self.before = Some(affix.into());
        self
    }

    pub fn suffix(mut self, affix: impl Into<Affix>) -> Self {
        self.after = Some(affix.into());
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A cross that empties it, while it holds text; Escape does too.
    pub fn clearable(mut self) -> Self {
        self.clearable = true;
        self
    }

    /// A copy button, for a key, a link or an ID.
    pub fn copyable(mut self) -> Self {
        self.copyable = true;
        self
    }

    /// Its characters are masked until the eye is pressed.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// At most `n` characters: typing past it does nothing, and "12/40" stands under the field.
    pub fn max(mut self, n: usize) -> Self {
        self.max = Some(n);
        self
    }

    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Return was pressed in it.
    pub fn on_submit(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (t, h) = (self.state, self.size.button().0 + 4.0);
        let field = match self.max {
            Some(max) => self.field.count(t.edit.text.chars().count(), max),
            None => self.field,
        };
        let disabled = field.is_disabled();
        let clears = self.clearable && !disabled && !self.read_only;
        let (at, changed) = (self.at.clone(), self.on_change.clone());
        let clear: Ask<S> = Rc::new(move |s: &mut S, tx| {
            at(s).set_text("");
            if let Some(f) = &changed {
                f(s, tx);
            }
        });
        let font = ui(400.0);
        let affix = |e: &Affix| match e {
            Affix::Words(words) => text(words.clone()).font(font).color(k.c.text_weak),
            Affix::Icon(i) => glyph(i, 16.0, k.c.text_weak),
            Affix::Busy => spinner(k, 14.0, k.c.text_weak),
        };
        let side = (h - 8.0).min(24.0);
        let button = |e: El, label: &str| pressable(e.size(side, side).center().radius((k.geometry.radius * 0.6).round()), k, label).preserve_focus_on_press(true).help(label.to_owned());

        let mut end = row().key("end").gap(2.0).center_y().children(self.after.as_ref().map(|a| affix(a).key("suffix").a11y_hidden()));
        let mut buttons = false;
        if clears && !t.edit.text.is_empty() {
            buttons = true;
            let clear = clear.clone();
            // Escape does the same, so Tab goes past it.
            end = end.child(button(el().key("clear"), "Clear").description(field.name()).tab_index(-1).transition(pop(k)).on_press_tx(move |s: &mut S, tx| clear(s, tx)).child(glyph(&CLEAR, 16.0, k.c.text_weak)));
        }
        if self.secret && !disabled {
            buttons = true;
            let (at, on) = (self.at.clone(), t.revealed);
            let label = format!("{} {}", if on { "Hide" } else { "Show" }, field.name().to_lowercase());
            let eye = glyph(if on { &EYE_OFF } else { &EYE }, 16.0, k.c.text_weak).key(if on { "hide" } else { "show" }).transition(pop(k));
            end = end.child(button(el().key("reveal"), &label).checked(on).on_press(move |s: &mut S| at(s).revealed ^= true).child(eye));
        }
        if self.copyable {
            buttons = true;
            let (at, dead) = (self.at.clone(), disabled || t.edit.text.is_empty());
            let copy = copy_button(k, &field.name().to_lowercase(), t.copied.shows()).disabled(dead);
            end = end.child(if dead {
                copy.layer_opacity(0.4)
            } else {
                copy.on_press_tx(move |s: &mut S, tx| {
                    let t = at(s);
                    tx.copy(t.edit.text.clone());
                    t.copied.start(COPIED, tx);
                    tx.announce("Copied", LiveRegion::Polite);
                })
            });
        }

        let (edit, at, changed, max) = (self.at.clone(), self.at.clone(), self.on_change, self.max);
        let mut input = TextInput::new(&t.edit)
            .label(field.name())
            .description(field.about())
            .placeholder(self.placeholder)
            .text_style(font)
            .height(h)
            .width(None)
            .invalid(field.is_invalid())
            .disabled(disabled)
            .read_only(self.read_only)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, tx| {
                let t = at(s);
                limit(&mut t.edit, &mut t.count, max);
                if let Some(f) = &changed {
                    f(s, tx);
                }
            });
        if buttons || self.after.is_some() {
            input = input.trailing(end);
        }
        if self.secret {
            input = input.secure().revealed(t.revealed);
        }
        if let Some(f) = self.on_submit {
            input = input.on_submit(move |s: &mut S, tx| f(s, tx));
        }
        let at = self.at.clone();
        input = input.on_key(move |s: &mut S, ev: &KeyEvent, tx| {
            let edit = &at(s).edit;
            if clears && ev.key == Key::Escape && !edit.text.is_empty() {
                clear(s, tx);
                return true;
            }
            // Return submits, full or not.
            ev.key != Key::Enter && is_full(edit, ev, max)
        });
        let mut boxed = input.build(k);
        if buttons {
            boxed = boxed.pr(5.0);
        }
        if let Some(before) = &self.before {
            // rune-kit's box starts with the value 12 points in; what stands before it takes that place
            // and moves the value on by its own width.
            let pad = 12.0;
            let (w, gap) = match before {
                Affix::Words(words) => (rune::text::measure(words, &[], font, None).0.min(LONGEST), 0.0),
                Affix::Icon(_) | Affix::Busy => (16.0, 6.0),
            };
            boxed = boxed.pl(w + gap).child(row().key("prefix").pin(Some(pad), Some(0.0), None, Some(0.0)).w(w).center_y().a11y_hidden().child(affix(before).truncate_head()));
        }
        field.around(k, self.key, boxed)
    }
}

/// A prefix wider than this loses its start, as the part next to the value is the one that matters.
const LONGEST: f32 = 180.0;

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        name: TextFieldState,
        secret: bool,
        changes: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let f = TextField::new("name", FormField::new("Pump name"), &s.name, |s: &mut Host| &mut s.name).clearable().copyable().max(8).prefix("site/").on_change(|s, _| s.changes += 1);
        if s.secret { f.secret() } else { f }.build(&skin())
    }

    fn open(text: &str) -> Window<Host> {
        window(Host { name: TextFieldState::new(text), ..Host::default() }, view, |s, now, tx| s.name.poll(now, tx))
    }

    fn type_text(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
        }
    }

    #[test]
    fn typing_stops_at_the_limit_where_the_caret_stands() {
        let mut w = open("north 1");
        w.tab_to("Pump name");
        type_text(&mut w, "23");
        assert_eq!(w.rt.state.name.text(), "north 12");
        assert!(w.shows("8/8"), "{:?}", w.drawn());
        w.key(Key::Home);
        type_text(&mut w, "x");
        assert_eq!(w.rt.state.name.text(), "north 12", "the end is not cut for what is typed at the start");
        w.key(Key::End);
        w.key(Key::Backspace);
        assert_eq!(w.rt.state.name.text(), "north 1");
    }

    #[test]
    fn text_the_host_set_over_the_limit_stays_and_can_only_shrink() {
        let mut w = open("a very long name");
        assert!(w.shows("16/8"));
        w.tab_to("Pump name");
        type_text(&mut w, "s");
        assert_eq!(w.rt.state.name.text(), "a very long name");
        w.key(Key::Backspace);
        assert_eq!(w.rt.state.name.text(), "a very long nam");
    }

    #[test]
    fn escape_and_the_cross_empty_it_and_the_caret_stays() {
        let mut w = open("north");
        w.tab_to("Pump name");
        w.key(Key::Escape);
        assert_eq!((w.rt.state.name.text(), w.rt.state.changes, w.focused().as_str()), ("", 1, "Pump name"));
        type_text(&mut w, "south");
        w.press("Clear");
        assert_eq!((w.rt.state.name.text(), w.focused().as_str()), ("", "Pump name"));
        w.wait(0.5);
        assert!(!w.shows("Clear"), "nothing to clear: {:?}", w.read());
    }

    #[test]
    fn a_secret_is_masked_until_revealed_and_copies() {
        let mut w = open("s3cret");
        w.rt.update(|s, _| s.secret = true);
        w.wait(0.1);
        assert!(!w.read().iter().any(|t| t.contains("s3cret")), "{:?}", w.read());
        w.press("Show pump name");
        assert!(w.rt.state.name.revealed && w.shows("Hide pump name"));
        w.press("Copy pump name");
        assert!(w.read().contains(&"Button Copied".to_owned()));
        w.wait(1.6);
        assert!(w.read().contains(&"Button Copy pump name".to_owned()));
    }

    #[test]
    fn undo_goes_back_past_the_limit() {
        let undo = |w: &mut Window<Host>| {
            w.rt.key(KeyEvent { key: Key::Command('z'), mods: rune::Mods { cmd: true, ..rune::Mods::default() } });
            w.rt.frame(0.0);
        };
        let mut w = open("");
        w.tab_to("Pump name");
        type_text(&mut w, "abcdefghi");
        assert_eq!(w.rt.state.name.text(), "abcdefgh");
        undo(&mut w);
        assert_eq!(w.rt.state.name.text(), "", "what was typed goes as in any field");
        w.rt.paste("a far too long name");
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.name.text(), "a far to");
        undo(&mut w);
        undo(&mut w);
        assert_eq!(w.rt.state.name.text(), "a far to", "a cut paste is not brought back over the limit");
    }
}
