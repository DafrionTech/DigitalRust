//! Rich text: words with bold, italic, underlined, struck and coloured parts, code, links, lists,
//! quotes and code blocks. [`RichText`] shows it, [`RichTextEditor`] edits it as it looks, with a bar of
//! what the selection can be. The editing is Rune's own rich text model; this adds the bar, the entry
//! of a link, and how the text is stored.
//!
//! # How it is stored
//!
//! In a plain text value, as a small safe part of HTML: the notes Dafrion imports are written that way,
//! so both read each other's. [`read`] and [`write`] go between the value and the editor. A text
//! without formatting is stored as it stands, so every value that exists stays the same, and a value
//! that is not touched is not written again. Scripts, styles and unknown tags are dropped as they are
//! read, and a link leads to the web, a mail address or a phone number or nowhere.

use super::form_field::FormField;
use super::icons::icon;
use super::{Ask, Lens, Popover, PopoverState, TextField, TextFieldState, Weight, glide, glyph, pressable, ring, small_button, ui, wash};
use crate::render::Skin;
use rune::edit::{Mark, MarkRange};
use rune::{Block, Color, El, Icon, Key, KeyEvent, Link, Mods, Span, TextEdit, TextStyle, Tx, col, el, rich, row, text};
use rune_kit::TextAreaMetrics;
use std::rc::Rc;

icon!(CODE, r#"<path d="M5.5 4.75 2.25 8l3.25 3.25M10.5 4.75 13.75 8l-3.25 3.25"/>"#);
icon!(LINK, r#"<path d="M6.75 9.25a2.6 2.6 0 0 0 3.7 0l2-2a2.6 2.6 0 0 0-3.7-3.7l-.9.9M9.25 6.75a2.6 2.6 0 0 0-3.7 0l-2 2a2.6 2.6 0 0 0 3.7 3.7l.9-.9"/>"#);
icon!(BULLETS, r#"<path d="M6.25 4.25h7M6.25 8h7M6.25 11.75h7"/><path stroke-width="2" d="M2.9 4.25h.01M2.9 8h.01M2.9 11.75h.01"/>"#);
icon!(NUMBERS, r#"<path d="M7 4.25h6.25M7 8h6.25M7 11.75h6.25"/><path stroke-width="1.1" d="M2.6 3.1l.9-.5v3M2.3 10.1c.2-.5 1.6-.6 1.6.3 0 .7-1.6 1.1-1.6 2h1.7"/>"#);
icon!(QUOTE, r#"<path d="M2.75 3.5v9M6 5h7.25M6 8h7.25M6 11h4.5"/>"#);

/// The tags that say a value is markup and not words with a `<` in them.
const TAGS: [&str; 20] = ["p", "div", "br", "b", "strong", "i", "em", "u", "ins", "s", "del", "strike", "a", "code", "font", "ul", "ol", "li", "blockquote", "pre"];

/// Where the known tags of `value` stand, each with its name in small letters.
fn tags(value: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    value.match_indices('<').filter_map(|(at, _)| {
        let rest = value[at + 1..].trim_start_matches('/');
        let name: String = rest.chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        let ends = rest[name.len()..].starts_with(['>', ' ', '/']) && rest.contains('>');
        (ends && TAGS.contains(&name.as_str())).then_some((at, name))
    })
}

/// The words of a stored text without their formatting, on one line: for a table's cell, a title or a search.
pub fn plain(value: &str) -> String {
    read(value).text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The editor's text for a stored `value`: markup with its formatting, any other text as it stands.
pub fn read(value: &str) -> TextEdit {
    let mut names = tags(value).map(|(_, name)| name).peekable();
    if names.peek().is_none() {
        return TextEdit::new(value).rich();
    }
    // Imported notes break their lines with newlines alone. Beside a list's tags one is only layout.
    let html = if names.any(|n| matches!(n.as_str(), "p" | "div" | "br" | "blockquote" | "pre")) { value.to_owned() } else { lines_as_breaks(value) };
    TextEdit::from_html_with_color(&html).rich().allow_color(true)
}

fn lines_as_breaks(value: &str) -> String {
    let value = value.replace("\r\n", "\n");
    let is_list = |tag: &str| ["<ul", "<ol", "<li", "</ul", "</ol", "</li"].iter().any(|t| tag.to_ascii_lowercase().starts_with(t));
    let mut out = String::with_capacity(value.len());
    for (i, line) in value.split('\n').enumerate() {
        let before = out.rfind('<').is_some_and(|at| out.ends_with('>') && is_list(&out[at..]));
        if i > 0 && !before && !is_list(line.trim_start()) {
            out.push_str("<br>");
        }
        out.push_str(line);
    }
    out
}

/// The value to store for what is in the editor; [`read`] gives the same text back.
pub fn write(edit: &TextEdit) -> String {
    let plain = edit.marks().is_empty() && edit.blocks().iter().all(|b| *b == Block::Paragraph);
    if plain && tags(&edit.text).next().is_none() {
        return edit.text.to_string();
    }
    // A line of its own for each block: a reader that knows no `<p>` still keeps them apart. The
    // words themselves cannot hold these tags, as their `<` is written `&lt;`.
    let mut html = edit.to_html();
    for end in ["</p>", "</blockquote>", "</pre>"] {
        html = html.replace(end, &format!("{end}\n"));
    }
    html.truncate(html.trim_end().len());
    html
}

/// A web, mail or phone address as a link's, `https://` before one that has no scheme; none for
/// anything else.
fn address(typed: &str) -> Option<String> {
    let t = typed.trim();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let scheme = t.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    match scheme.as_deref() {
        Some("http" | "https") => t.contains("://").then(|| t.to_owned()),
        Some("mailto" | "tel") => Some(t.to_owned()),
        // "example.org:8080/a" is a host with a port.
        Some(s) if !s.contains('.') => None,
        _ if t.contains('@') && !t.contains('/') => Some(format!("mailto:{t}")),
        _ => t.trim_start_matches('/').contains('.').then(|| format!("https://{t}")),
    }
}

/// Stored rich text, to be read. Its links are Tab stops and open in the system's browser.
pub struct RichText {
    edit: TextEdit,
    font: TextStyle,
    lines: Option<usize>,
}

impl RichText {
    pub fn new(value: &str) -> RichText {
        RichText { edit: read(value), font: ui(400.0), lines: None }
    }

    /// In this type; the size of a control's text unless set.
    pub fn font(mut self, font: TextStyle) -> Self {
        self.font = font;
        self
    }

    /// The first `n` paragraphs, for a card or a row.
    pub fn first(mut self, n: usize) -> Self {
        self.lines = Some(n);
        self
    }

    pub fn build<S: 'static>(self, k: &Skin) -> El {
        let all = self.edit.paragraphs();
        let mut rows: Vec<El> = Vec::new();
        // The number each level of a list has reached.
        let mut reached: Vec<u32> = Vec::new();
        for p in all.iter().take(self.lines.unwrap_or(usize::MAX)) {
            let level = p.block.list_level().map_or(0, usize::from);
            match p.block {
                Block::Bullet(_) | Block::Numbered(_) if !p.soft_break => {
                    reached.resize(level + 1, 0);
                    reached[level] = if matches!(p.block, Block::Numbered(_)) { reached[level] + 1 } else { 0 };
                }
                Block::Bullet(_) | Block::Numbered(_) => {}
                _ => reached.clear(),
            }
            let words = self.words::<S>(k, p.range.clone(), p.block == Block::Code);
            let e = match p.block {
                Block::Bullet(_) | Block::Numbered(_) => {
                    let mark = match (p.soft_break, p.block) {
                        (true, _) => String::new(),
                        (_, Block::Numbered(_)) => format!("{}.", reached[level]),
                        _ => ["•", "◦", "▪"][level % 3].to_owned(),
                    };
                    let mark = text(mark).key("mark").font(super::figures(self.font)).color(k.c.text_weak);
                    row().role("listitem").w_full().items_start().gap(8.0).pl(16.0 * level as f32).child(row().min_w(16.0).justify_end().child(mark)).child(words)
                }
                Block::Quote => row().w_full().items_stretch().gap(12.0).child(el().key("bar").w(2.0).self_stretch().radius(1.0).fill(k.c.border_strong).a11y_hidden()).child(words),
                Block::Code => row().w_full().px(12.0).py(2.0).fill(wash(k)).child(words),
                Block::Paragraph => row().w_full().child(words),
            };
            // Lines of one block stand close, blocks apart.
            let close = p.soft_break || (p.index > 0 && all[p.index - 1].block == p.block && p.block != Block::Paragraph && p.block != Block::Quote);
            rows.push(e.key(format!("p{}", p.index)).mt(if p.index == 0 { 0.0 } else if close && p.block.is_list() { 4.0 } else if close { 0.0 } else { 10.0 }));
        }
        col().key("rich-text").w_full().min_w(0.0).children(rows)
    }

    /// One paragraph's words, with what marks them.
    fn words<S: 'static>(&self, k: &Skin, range: std::ops::Range<usize>, code: bool) -> El {
        let words = self.edit.text[range.clone()].to_owned();
        let within = |m: &MarkRange| (m.start.max(range.start) - range.start, m.end.min(range.end).saturating_sub(range.start));
        // Spans must not lie over each other, so the text is cut wherever a mark begins or ends.
        let marks: Vec<(usize, usize, &Mark)> = self.edit.marks().iter().map(|m| (within(m).0, within(m).1, &m.mark)).filter(|(from, to, _)| from < to).collect();
        let mut cuts: Vec<usize> = marks.iter().flat_map(|m| [m.0, m.1]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let (mut spans, mut struck, mut links) = (Vec::new(), Vec::new(), Vec::new());
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let mut span = Span::new(from, to);
            let (mut any, mut ink) = (false, None);
            for (_, _, mark) in marks.iter().filter(|m| m.0 <= from && to <= m.1) {
                any = true;
                span = match mark {
                    Mark::Bold => span.weight(650.0),
                    Mark::Italic => span.italic(),
                    Mark::Underline => span.underline(k.c.text_weak),
                    Mark::Code => span.mono().bg(wash(k), 3.0),
                    Mark::Color(hex) => {
                        ink = Some(readable(k, hex));
                        span
                    }
                    Mark::Link(_) => span.color(k.link).underline(k.link.alpha(0.5)),
                    _ => span,
                };
            }
            // A link keeps its own colour.
            if let (Some(ink), false) = (ink, marks.iter().any(|m| m.0 <= from && to <= m.1 && matches!(m.2, Mark::Link(_)))) {
                span = span.color(ink);
            }
            if any {
                spans.push(span);
            }
        }
        for (from, to, mark) in &marks {
            match mark {
                Mark::Strike => struck.push((*from, *to, None)),
                Mark::Link(url) => links.extend(address(url).map(|url| Link::new(*from..*to, url))),
                _ => {}
            }
        }
        let font = if code { super::mono(self.font.size - 1.0, 400.0) } else { self.font };
        let mut e = rich(words, spans).key("words").font(font).color(k.c.text_strong).wrap().wrap_anywhere().grow(1.0).shrink().min_w(0.0).selectable(true).strikes(struck);
        let linked = !links.is_empty();
        for link in links {
            e = e.link(link);
        }
        if linked {
            e = e.on_link(|_: &mut S, url, tx| {
                tx.open_url(url).ok();
            });
        }
        e
    }
}

/// A stored colour as ink on the look's own ground. One that is hard to read there, as a dark red of a
/// light page on a dark one, goes towards the colour of the text until it can be read.
fn readable(k: &Skin, hex: &str) -> Color {
    let text = k.c.text_strong;
    let light = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    let (ground, enough) = (light(k.c.bg_base), k.look.theme.floors().text as f32);
    let ratio = |c: Color| (light(c).max(ground) + 0.05) / (light(c).min(ground) + 0.05);
    let Some(ink) = rune::color::hex(hex) else { return text };
    (0..10).map(|i| ink.mix(text, i as f32 / 10.0)).find(|c| ratio(*c) >= enough).unwrap_or(text)
}

/// The entry of a link's address, for the editors of one window.
#[derive(Clone, Default)]
pub struct LinkEntry {
    /// The key of the editor it is for.
    editor: String,
    card: PopoverState,
    address: TextFieldState,
    refused: bool,
}

/// The key round an editor's text, to move focus there and not to its bar.
pub fn words_key(editor: &str) -> String {
    format!("{editor}-words")
}

/// One thing the bar can do.
enum Act {
    Mark(Mark),
    Block(Block),
}

/// The editor over a [`TextEdit`] made by [`read`]. `key` is unique in the window.
pub struct RichTextEditor<'a, S> {
    key: String,
    field: FormField,
    edit: &'a TextEdit,
    at: Lens<S, TextEdit>,
    link: &'a LinkEntry,
    link_at: Lens<S, LinkEntry>,
    placeholder: String,
    about: Option<String>,
    rows: (usize, usize),
    on_change: Option<Ask<S>>,
}

impl<'a, S: 'static> RichTextEditor<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, edit: &'a TextEdit, at: impl Fn(&mut S) -> &mut TextEdit + 'static, link: &'a LinkEntry, link_at: impl Fn(&mut S) -> &mut LinkEntry + 'static) -> Self {
        RichTextEditor { key: key.into(), field, edit, at: Rc::new(at), link, link_at: Rc::new(link_at), placeholder: String::new(), about: None, rows: (4, 12), on_change: None }
    }

    /// Shown while it is empty.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Told to a screen reader in place of the field's hint and error, where the host draws those itself.
    pub(crate) fn about(mut self, words: impl Into<String>) -> Self {
        self.about = Some(words.into());
        self
    }

    /// `min` lines when empty, growing to `max`; 4 and 12 unless set.
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        self.rows = (min.max(1), max.max(min));
        self
    }

    /// The words or their formatting changed; [`write`] gives what to store.
    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The field; the entry of a link goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let changed: Ask<S> = {
            let told = self.on_change.clone();
            Rc::new(move |s: &mut S, tx| {
                if let Some(f) = &told {
                    f(s, tx);
                }
            })
        };
        let (edit, typed, told, entered) = (self.at.clone(), changed.clone(), changed.clone(), self.at.clone());
        let input = rune_kit::TextArea::new(self.edit)
            .label(self.field.name())
            .description(self.about.clone().unwrap_or_else(|| self.field.about()))
            .placeholder(self.placeholder.clone())
            .plain()
            .auto_grow(self.rows.0, self.rows.1)
            .width(None)
            .wrap_anywhere()
            .scroll_bar(true)
            .invalid(self.field.is_invalid())
            .disabled(self.field.is_disabled())
            .on_edit(move |s: &mut S| edit(s))
            .on_change(move |s: &mut S, tx| typed(s, tx))
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                // Rune's plain Return submits in a paragraph; here it starts a new line. In a list, a
                // quote and code Rune goes on with them, and an empty line ends them.
                let e = entered(s);
                if ev.key != Key::Enter || ev.mods != Mods::default() || e.active_block() != Block::Paragraph {
                    return false;
                }
                e.insert("\n");
                told(s, tx);
                true
            });
        let mut kit = k.kit.clone();
        kit.metrics.text_area = Some(TextAreaMetrics { style: ui(400.0), padding: 10.0 });
        let bar = self.bar(k, &changed, layer);
        // What it holds is clipped inside, so the box keeps its edge.
        let held = col().w_full().clip_rounded(k.geometry.field_radius).child(bar).child(super::line(k)).child(col().key(words_key(&self.key)).w_full().child(input.build(&kit).py(7.0).motion(glide(k))));
        let boxed = col().key("box").w_full().radius(k.geometry.field_radius).fill(k.c.bg_base).child(held);
        let (width, offset) = (k.geometry.focus_width, k.geometry.focus_offset);
        let boxed = if self.field.is_invalid() && !self.field.is_disabled() { boxed.outline(width, offset, k.c.danger.fg) } else { k.elevate(boxed, k.elevation.input()).focus_visible_within_ring(width, offset, k.c.border_focus) };
        self.field.around(k, self.key, boxed)
    }

    /// What the selection can be, each lit while it is. One Tab stop; the arrow keys go along it.
    fn bar(&self, k: &Skin, changed: &Ask<S>, layer: &mut Vec<El>) -> El {
        let letter = |c: &str, style: fn(Span, &Skin) -> Span| rich(c.to_owned(), vec![style(Span::new(0, c.len()), k)]).font(ui(500.0)).color(k.c.text_strong);
        let sign = |i: &'static Icon| glyph(i, 16.0, k.c.text_strong);
        let marks = vec![
            ("Bold", letter("B", |s, _| s.weight(750.0)), Act::Mark(Mark::Bold)),
            ("Italic", letter("I", |s, _| s.italic()), Act::Mark(Mark::Italic)),
            ("Underline", letter("U", |s, k| s.underline(k.c.text_strong)), Act::Mark(Mark::Underline)),
            ("Strike through", letter("S", |s, _| s).strike(0, 1, None), Act::Mark(Mark::Strike)),
            ("Code", sign(&CODE), Act::Mark(Mark::Code)),
        ];
        let blocks = vec![
            ("Bulleted list", sign(&BULLETS), Act::Block(Block::Bullet(0))),
            ("Numbered list", sign(&NUMBERS), Act::Block(Block::Numbered(0))),
            ("Quote", sign(&QUOTE), Act::Block(Block::Quote)),
        ];
        let act = |(name, face, act): (&str, El, Act)| {
            let on = match &act {
                Act::Mark(m) => self.edit.has_mark(m),
                Act::Block(b) => std::mem::discriminant(&self.edit.active_block()) == std::mem::discriminant(b),
            };
            let (at, changed) = (self.at.clone(), changed.clone());
            let e = self.button(k, name, on, face);
            if self.field.is_disabled() {
                return e.disabled(true);
            }
            e.on_press_tx(move |s: &mut S, tx| {
                let e = at(s);
                match &act {
                    Act::Mark(m) => e.toggle_mark(m.clone()),
                    Act::Block(b) => e.toggle_block(*b),
                }
                changed(s, tx);
            })
        };
        let gap = el().key("gap").w(1.0).h(16.0).mx(4.0).fill(k.divider).a11y_hidden();
        let bar = row().key("bar").role("toolbar").label(format!("Formatting of {}", self.field.name())).focus_group().w_full().flex_wrap().gap(2.0).px(6.0).py(5.0).center_y();
        let bar = bar.children(marks.into_iter().map(act)).child(self.link(k, changed.clone(), layer)).child(gap).children(blocks.into_iter().map(act));
        if self.field.is_disabled() { bar.layer_opacity(0.5) } else { bar }
    }

    /// The caret and the selection stay in the text while the bar is pressed.
    fn button(&self, k: &Skin, name: &str, on: bool, face: El) -> El {
        let e = pressable(el().key(name.to_owned()).size(28.0, 28.0).center().radius((k.geometry.radius * 0.6).round()), k, name).checked(on).preserve_focus_on_press(true).help(name.to_owned());
        ring(if on { e.fill(k.selection) } else { e }, k, -k.geometry.focus_width).child(face.a11y_hidden())
    }

    fn link(&self, k: &Skin, changed: Ask<S>, layer: &mut Vec<El>) -> El {
        let mine = self.link.editor == self.key;
        let closed = PopoverState::default();
        let on = self.edit.has_mark(&Mark::Link(String::new()));
        let button = self.button(k, "Link", on, glyph(&LINK, 16.0, k.c.text_strong));
        if self.field.is_disabled() {
            return button.disabled(true);
        }
        let at = self.link_at.clone();
        // It holds the address the selection has now, whichever way it is opened.
        let (link, edit, key) = (self.link_at.clone(), self.at.clone(), self.key.clone());
        let entry = move |s: &mut S| {
            let had = edit(s).active_link().unwrap_or_default().to_owned();
            let l = link(s);
            if l.editor != key || !l.card.is_open() {
                (l.editor, l.address, l.refused) = (key.clone(), TextFieldState::new(&had), false);
            }
        };
        let (link, edit, told) = (self.link_at.clone(), self.at.clone(), changed.clone());
        let put: Ask<S> = Rc::new(move |s: &mut S, tx| {
            let l = link(s);
            let Some(url) = address(l.address.text()) else {
                l.refused = true;
                return;
            };
            l.card.close();
            let e = edit(s);
            let (from, to) = e.range();
            // With nothing selected the address itself becomes the words.
            if from == to && e.active_link().is_none() {
                e.insert(&url);
                e.set_selection(from, from + url.len());
                e.set_link(Some(&url));
                e.set_caret(from + url.len());
            } else {
                e.set_link(Some(&url));
            }
            told(s, tx);
        });
        let (link, edit) = (self.link_at.clone(), self.at.clone());
        let off = move |s: &mut S, tx: &mut Tx| {
            link(s).card.close();
            edit(s).set_link(None);
            changed(s, tx);
        };
        let content = || {
            let at = self.link_at.clone();
            let send = put.clone();
            let field = FormField::new("Address").error(if self.link.refused { "An address on the web, a mail address or tel: and a number" } else { "" });
            let input = TextField::new(format!("{}-address", self.key), field, &self.link.address, move |s: &mut S| &mut at(s).address).placeholder("https://").on_submit(move |s, tx| send(s, tx));
            let send = put.clone();
            let remove = on.then(|| small_button(k, "Remove the link", None, Weight::Quiet).on_press_tx(off));
            col().w_full().gap(12.0).child(input.build(k)).child(row().w_full().gap(8.0).child(small_button(k, "Set the link", None, Weight::Primary).on_press_tx(move |s: &mut S, tx| send(s, tx))).children(remove))
        };
        let state = if mine { &self.link.card } else { &closed };
        Popover::new(format!("{}-link", self.key), state, move |s: &mut S| {
            entry(s);
            &mut at(s).card
        }, "Link")
        .width(300.0)
        .build(k, button, content, layer)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[test]
    fn a_stored_colour_is_kept_as_far_as_it_can_be_read() {
        let k = skin();
        let ink = |hex: &str| readable(&k, hex);
        assert_eq!(ink("#ffd27f"), rune::color::hex("#ffd27f").unwrap());
        let red = ink("#8b0000");
        assert!(red != rune::color::hex("#8b0000").unwrap() && red != k.c.text_strong && red.r > red.g && red.r > red.b, "{red:?}");
        assert_eq!(ink("tomato"), k.c.text_strong);
    }

    #[test]
    fn text_without_formatting_is_stored_as_it_stands() {
        for value in ["", "Short", "Line one\nLine two\n", "3 < 4 and a > b", "if a <b then", "R&D &amp; co", "<unit> is a placeholder"] {
            assert_eq!(write(&read(value)), value, "{value:?}");
        }
        let typed = TextEdit::new("write <b> for bold").rich();
        assert_eq!(read(&write(&typed)).text, "write <b> for bold", "words that look like a tag stay words");
        let tricky = TextEdit::new("a </p> b <p> c").rich();
        assert_eq!(read(&write(&tricky)).text, "a </p> b <p> c");
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let html = "<p>Seal <strong>worn</strong>, see <a href=\"https://example.org/a?b=1&amp;c\">the note</a></p>\n<ul><li>one</li><li><em>two</em></li></ul>\n<blockquote>As found</blockquote>\n<p>Done</p>";
        let once = read(html);
        assert_eq!(once.text, "Seal worn, see the note\none\ntwo\nAs found\nDone");
        let again = read(&write(&once));
        assert_eq!((&again.text, again.marks(), again.blocks()), (&once.text, once.marks(), once.blocks()));
        assert_eq!(write(&again), write(&once));
        assert!(write(&once).contains("</p>\n<ul>"), "{}", write(&once));
    }

    #[test]
    fn imported_notes_keep_their_lines_lists_and_colours() {
        let e = read("Steps:\r\n<ol>\r\n<li>One</li>\r\n<li><b>Two</b></li>\r\n</ol>\r\nAfter\r\nthat <font color=\"#ff0000\">red</font>");
        assert_eq!(e.text, "Steps:\nOne\nTwo\nAfter\nthat red");
        assert_eq!(e.blocks()[1], Block::Numbered(0));
        assert!(e.marks().iter().any(|m| m.mark == Mark::Bold && &e.text[m.range()] == "Two"));
        assert!(e.marks().iter().any(|m| m.mark == Mark::Color("#ff0000".into())));
    }

    #[test]
    fn nothing_that_runs_or_hides_gets_in() {
        let e = read("<p>Hi <a href=\"javascript:alert(1)\">there</a><script>x()</script><img src=x onerror=y></p>");
        assert_eq!((e.text.as_str(), e.marks().len()), ("Hi there", 0));
        for (typed, want) in [("example.org/a", Some("https://example.org/a")), ("lea@example.org", Some("mailto:lea@example.org")), ("javascript:alert(1)", None), ("file:///etc/passwd", None), ("data:text/html,x", None), ("two words.org", None), ("nothing", None), ("tel:+19025550100", Some("tel:+19025550100")), ("host.local:8080/a", Some("https://host.local:8080/a"))] {
            assert_eq!(address(typed).as_deref(), want, "{typed}");
        }
    }

    struct Host {
        note: TextEdit,
        link: LinkEntry,
        told: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let e = RichTextEditor::new("note", FormField::new("Note"), &s.note, |s: &mut Host| &mut s.note, &s.link, |s: &mut Host| &mut s.link).on_change(|s, _| s.told += 1).build(k, &mut layer);
        let shown = RichText::new(&write(&s.note)).build::<Host>(k);
        rune_kit::root(col().w_full().child(e).child(shown), layer)
    }

    fn open(value: &str) -> Window<Host> {
        let mut w = window(Host { note: read(value), link: LinkEntry::default(), told: 0 }, view, |_, _, _| false);
        w.wait(0.1);
        w
    }

    fn keys(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(if c == '\n' { Key::Enter } else { Key::Text(c.to_string()) });
        }
    }

    #[test]
    fn the_bar_marks_what_is_selected_and_says_what_it_is() {
        let mut w = open("Seal worn");
        w.rt.update(|s, _| s.note.set_selection(5, 9));
        w.press("Bold");
        w.wait(0.1);
        assert_eq!((write(&w.rt.state.note).as_str(), w.rt.state.told), ("<p>Seal <strong>worn</strong></p>", 1));
        assert!(w.rt.state.note.has_mark(&Mark::Bold));
        w.press("Bold");
        w.press("Quote");
        w.wait(0.1);
        assert_eq!(write(&w.rt.state.note), "<blockquote>Seal worn</blockquote>");
    }

    #[test]
    fn return_goes_on_with_a_list_and_ends_it_when_the_item_is_empty() {
        let mut w = open("");
        w.tab_to("Note");
        w.press("Bulleted list");
        keys(&mut w, "one\ntwo\n\nafter");
        assert_eq!(write(&w.rt.state.note), "<ul><li>one</li><li>two</li></ul><p>after</p>");
        assert!(w.rt.state.told >= 14, "each change is told: {}", w.rt.state.told);
        w.wait(0.2);
        assert!(w.drawn().iter().filter(|t| *t == "•").count() == 2, "{:?}", w.drawn());
    }

    #[test]
    fn a_link_is_set_corrected_and_taken_off() {
        let mut w = open("See the note");
        w.rt.update(|s, _| s.note.set_selection(8, 12));
        w.press("Link");
        w.wait(0.4);
        keys(&mut w, "nowhere");
        w.press("Set the link");
        w.wait(0.2);
        assert!(w.shows("An address on the web"), "{:?}", w.read());
        w.rt.update(|s, _| s.link.address.set_text("example.org/n"));
        w.press("Set the link");
        w.wait(0.4);
        assert_eq!(write(&w.rt.state.note), "<p>See the <a href=\"https://example.org/n\">note</a></p>");
        assert!(w.read().contains(&"Link note".to_owned()), "{:?}", w.read());
        w.press("Link");
        w.wait(0.4);
        assert_eq!(w.rt.state.link.address.text(), "https://example.org/n");
        w.press("Remove the link");
        w.wait(0.4);
        assert_eq!(write(&w.rt.state.note), "See the note");
    }
}
