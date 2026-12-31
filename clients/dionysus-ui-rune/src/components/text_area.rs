//! Text area: rune-kit's multi-line input in a [`FormField`]. It grows with its text between two
//! heights and then scrolls; a button gives it more room; it has a length limit with its count, and
//! Ctrl or Cmd with Return sends.

use super::form_field::FormField;
use super::icons::icon;
use super::text_field::{is_full, limit};
use super::{Ask, Lens, glide, glyph, pop, pressable, ui};
use crate::render::Skin;
use rune::{El, Icon, Key, KeyEvent, Mods, TextEdit, Tx, el};
use rune_kit::TextAreaMetrics;
use std::rc::Rc;

icon!(MORE_ROOM, r#"<path d="M10.75 2.25h3v3M13.75 2.25l-4 4M5.25 13.75h-3v-3M2.25 13.75l4-4"/>"#);
icon!(LESS_ROOM, r#"<path d="M9.75 3.25v3h3M9.75 6.25l4-4M6.25 12.75v-3h-3M6.25 9.75l-4 4"/>"#);

/// The text of a [`TextArea`], and whether it has been given more room.
#[derive(Clone, Default)]
pub struct TextAreaState {
    edit: TextEdit,
    count: usize,
    roomy: bool,
}

impl TextAreaState {
    pub fn new(text: &str) -> TextAreaState {
        TextAreaState { edit: TextEdit::new(text), count: text.chars().count(), roomy: false }
    }

    pub fn text(&self) -> &str {
        &self.edit.text
    }

    /// Other text, set by the host; it may be longer than the field's limit.
    pub fn set_text(&mut self, text: &str) {
        self.edit.replace_text(text);
        self.count = text.chars().count();
    }
}

/// Text of several lines. `key` is unique in the window.
pub struct TextArea<'a, S> {
    key: String,
    state: &'a TextAreaState,
    at: Lens<S, TextAreaState>,
    field: FormField,
    placeholder: String,
    rows: (usize, usize),
    more_rows: Option<usize>,
    read_only: bool,
    max: Option<usize>,
    on_change: Option<Ask<S>>,
    on_send: Option<Ask<S>>,
}

impl<'a, S: 'static> TextArea<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a TextAreaState, at: impl Fn(&mut S) -> &mut TextAreaState + 'static) -> Self {
        TextArea { key: key.into(), state, at: Rc::new(at), field, placeholder: String::new(), rows: (3, 10), more_rows: None, read_only: false, max: None, on_change: None, on_send: None }
    }

    /// Shown while it is empty.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// `min` lines when empty, growing to `max`; 3 and 10 unless set.
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        self.rows = (min.max(1), max.max(min).max(1));
        self
    }

    /// A button in the corner that gives it `rows` lines, and takes them back.
    pub fn expandable(mut self, rows: usize) -> Self {
        self.more_rows = Some(rows);
        self
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// At most `n` characters: typing past it does nothing, and "120/2,000" stands under the field.
    pub fn max(mut self, n: usize) -> Self {
        self.max = Some(n);
        self
    }

    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Ctrl+Return, or Cmd+Return, was pressed in it.
    pub fn on_send(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_send = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let t = self.state;
        let field = match self.max {
            Some(max) => self.field.count(t.edit.text.chars().count(), max),
            None => self.field,
        };
        let roomy = self.more_rows.filter(|_| t.roomy);
        let (min, most) = roomy.map_or(self.rows, |more| (more.max(self.rows.0), more.max(self.rows.1)));
        let (edit, at, changed, max) = (self.at.clone(), self.at.clone(), self.on_change, self.max);
        let edited: Ask<S> = Rc::new(move |s: &mut S, tx| {
            let t = at(s);
            limit(&mut t.edit, &mut t.count, max);
            if let Some(f) = &changed {
                f(s, tx);
            }
        });
        let (typed, at, send, read_only) = (edited.clone(), self.at.clone(), self.on_send, self.read_only);
        let input = rune_kit::TextArea::new(&t.edit)
            .label(field.name())
            .description(field.about())
            .placeholder(self.placeholder)
            .auto_grow(min, most)
            .width(None)
            .wrap_anywhere()
            .scroll_bar(true)
            .invalid(field.is_invalid())
            .disabled(field.is_disabled())
            .read_only(self.read_only)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, tx| typed(s, tx))
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| match (&ev.key, &send) {
                (Key::Enter, Some(f)) if ev.mods.primary() => {
                    f(s, tx);
                    true
                }
                _ if is_full(&at(s).edit, ev, max) => true,
                // Rune's plain Return submits; in a text area it starts a new line.
                (Key::Enter, _) if !read_only && ev.mods == Mods::default() => {
                    at(s).edit.insert("\n");
                    edited(s, tx);
                    true
                }
                _ => false,
            });
        let mut kit = k.kit.clone();
        kit.metrics.text_area = Some(TextAreaMetrics { style: ui(400.0), padding: 10.0 });
        let mut boxed = input.build(&kit).py(7.0).motion(glide(k));
        if self.more_rows.is_some() && !field.is_disabled() {
            let (at, on) = (self.at.clone(), t.roomy);
            let label = if on { "Less room" } else { "More room" };
            let e = pressable(el().key("room").pin(None, Some(5.0), Some(5.0), None).size(24.0, 24.0).center().radius((k.geometry.radius * 0.6).round()), k, label);
            let arrows = glyph(if on { &LESS_ROOM } else { &MORE_ROOM }, 14.0, k.c.text_weak).key(if on { "less" } else { "more" }).transition(pop(k));
            boxed = boxed.pr(36.0).child(e.checked(on).description(field.name()).help(label).on_press(move |s: &mut S| at(s).roomy ^= true).child(arrows));
        }
        field.around(k, self.key, boxed)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        note: TextAreaState,
        sent: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        TextArea::new("note", FormField::new("Note"), &s.note, |s: &mut Host| &mut s.note).rows(2, 4).expandable(12).max(2000).on_send(|s, _| s.sent.push(s.note.text().to_owned())).build(&skin())
    }

    fn open(text: &str) -> Window<Host> {
        window(Host { note: TextAreaState::new(text), ..Host::default() }, view, |_, _, _| false)
    }

    /// The height of the box around the editor.
    fn height(w: &Window<Host>) -> f32 {
        w.rt.elements().iter().find(|e| e.role == "textbox").map_or(0.0, |e| e.rect[3])
    }

    #[test]
    fn it_grows_with_its_text_to_a_limit() {
        let mut w = open("");
        let empty = height(&w);
        w.rt.update(|s, _| s.note.set_text("one\ntwo\nthree"));
        w.wait(0.6);
        let three = height(&w);
        w.rt.update(|s, _| s.note.set_text(&"line\n".repeat(40)));
        w.wait(0.6);
        assert!(empty < three && three < height(&w) && height(&w) < 120.0, "{empty} {three} {}", height(&w));
        assert!(w.shows("200/2,000"));
    }

    #[test]
    fn more_room_and_back() {
        let mut w = open("");
        let small = height(&w);
        w.press("More room");
        w.wait(0.8);
        assert!(height(&w) > small + 150.0);
        w.tab_to("Less room");
        w.key(Key::Enter);
        w.wait(0.8);
        assert_eq!(height(&w), small);
    }

    #[test]
    fn return_is_a_new_line_and_with_ctrl_it_sends() {
        let mut w = open("Seal replaced");
        w.tab_to("Note");
        w.key(Key::Enter);
        assert_eq!((w.rt.state.note.text(), w.rt.state.sent.len()), ("Seal replaced\n", 0));
        w.rt.key(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ..Mods::default() } });
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.sent, ["Seal replaced\n"]);
    }
}
