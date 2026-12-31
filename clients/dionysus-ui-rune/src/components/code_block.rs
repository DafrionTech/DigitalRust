//! Code block: code under a bar with its file's name (or the language) and a copy button. It can
//! number its lines (the numbers stay while long lines scroll sideways), mark some, wrap instead
//! of scrolling, and scroll inside past a height. Colours come from [`colorizer`](super::colorizer).
//! Copy gives the code exactly as the host passed it.

use super::colorizer::{self, Language};
use super::{COPIED, Lens, Moment, Style, card, copy_button, framed, mono, ring, says, small};
use crate::render::Skin;
use rune::{El, Key, ScrollPos, ScrollSpec, Span, Tx, col, el, rich, row, text};
use rune_kit::ScrollBar;
use std::cell::Cell;
use std::rc::Rc;

/// What a block remembers: its copy button's tick, and how far its code is scrolled.
#[derive(Debug, Default)]
pub struct CodeBlockState {
    copied: Moment,
    /// The width the code shows in, as laid out.
    width: f32,
    at: Rc<Cell<ScrollPos>>,
}

impl CodeBlockState {
    /// Ends the copy button's tick.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.copied.poll(now, tx)
    }
}

/// The block for a [`CodeBlockState`].
pub struct CodeBlock<'a, S> {
    key: String,
    code: &'a str,
    state: &'a CodeBlockState,
    at: Lens<S, CodeBlockState>,
    language: String,
    file: String,
    numbered: bool,
    marked: Vec<usize>,
    wrapped: bool,
    max_height: Option<f32>,
    copies: bool,
    style: Style,
}

const LINE: f32 = 20.0;
const PAD_Y: f32 = 10.0;
const PAD_X: f32 = 14.0;
/// How far one press of Left or Right moves the code, in points.
const STEP: f32 = 40.0;

impl<'a, S: 'static> CodeBlock<'a, S> {
    pub fn new(key: impl Into<String>, code: &'a str, state: &'a CodeBlockState, at: impl Fn(&mut S) -> &mut CodeBlockState + 'static) -> Self {
        CodeBlock { key: key.into(), code, state, at: Rc::new(at), language: String::new(), file: String::new(), numbered: false, marked: Vec::new(), wrapped: false, max_height: None, copies: true, style: Style::default() }
    }

    /// A fence's short name: `rust`, `ts`, `json`, `bash`, `python`; another stays plain text.
    pub fn language(mut self, name: &str) -> Self {
        self.language = name.into();
        self
    }

    /// Shown in the bar in place of the language.
    pub fn file(mut self, name: &str) -> Self {
        self.file = name.into();
        self
    }

    pub fn numbered(mut self) -> Self {
        self.numbered = true;
        self
    }

    /// Lines to mark, counted from 1.
    pub fn mark(mut self, lines: impl IntoIterator<Item = usize>) -> Self {
        self.marked = lines.into_iter().collect();
        self
    }

    /// Long lines wrap instead of scrolling sideways.
    pub fn wrapped(mut self) -> Self {
        self.wrapped = true;
        self
    }

    /// Past this many points the code scrolls inside.
    pub fn max_height(mut self, points: f32) -> Self {
        self.max_height = Some(points);
        self
    }

    /// Leaves out the copy button.
    pub fn without_copy(mut self) -> Self {
        self.copies = false;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let name = if self.file.is_empty() { language_name(&self.language) } else { self.file.clone() };
        let body = self.body(k, &name);
        if name.is_empty() && !self.copies {
            return card(k, self.key).w_full().clip_rounded(k.geometry.card_radius).child(body);
        }
        let copy = self.copies.then(|| {
            let (at, code) = (self.at.clone(), self.code.to_owned());
            copy_button(k, "code", self.state.copied.shows()).on_press_tx(move |s: &mut S, tx| {
                tx.copy(code.clone());
                at(s).copied.start(COPIED, tx);
            })
        });
        let clean = self.style == Style::Clean;
        let head = row()
            .key("bar")
            .w_full()
            .h(if clean { 36.0 } else { 32.0 })
            .pl(PAD_X)
            .pr(if clean { 6.0 } else { 4.0 })
            .gap(8.0)
            .center_y()
            .child(text(name).key("name").font(small(500.0)).color(k.c.text_weak).truncate().grow(1.0))
            .children(copy);
        // The button's new name alone is not announced.
        framed(k, self.key, self.style, head, body).child(says(if self.state.copied.shows() { "Copied" } else { "" }))
    }

    fn body(&self, k: &Skin, name: &str) -> El {
        let font = mono(12.0, 400.0).lh(LINE);
        // One line end is how files end; it is no empty last line. Tabs stay, so that a selection
        // copies them; Rune sets them to every fourth column.
        let shown = self.code.replace("\r\n", "\n");
        let shown = shown.strip_suffix('\n').unwrap_or(&shown);
        let lines: Vec<&str> = shown.split('\n').collect();
        let figure = rune::text::measure("0", &[], font, None).0;
        let gutter = if self.numbered { figure * lines.len().to_string().len() as f32 + 30.0 } else { PAD_X };
        let spans = colorizer::spans(k, Language::parse(&self.language), shown);
        let mut spans = spans.iter().peekable();
        let mut code = col().key("code").w_full().py(PAD_Y).selection_group(true);
        let mut from = 0;
        for (i, line) in lines.iter().enumerate() {
            let to = from + line.len();
            // A comment or a string over several lines keeps its colour on each.
            let mut own = Vec::new();
            while let Some(s) = spans.peek() {
                let (start, end) = ((s.start as usize).max(from), (s.end as usize).min(to));
                if start < end {
                    own.push(Span { start: (start - from) as u32, end: (end - from) as u32, ..**s });
                }
                if s.end as usize > to {
                    break;
                }
                spans.next();
            }
            from = to + 1;
            code = code.child(self.line(k, i + 1, rich((*line).to_owned(), own).font(font).color(k.c.text_strong), gutter));
        }
        // Plain letters all have one width; a tab or a wide letter has to be measured.
        let long = |l: &&str| if l.is_ascii() && !l.contains('\t') { l.len() as f32 * figure } else { rune::text::measure(l, &[], font, None).0 };
        let widest = lines.iter().map(long).fold(0.0, f32::max) + gutter + PAD_X;
        self.scrolling(k, name, code, &lines, widest, gutter)
    }

    fn line(&self, k: &Skin, n: usize, words: El, gutter: f32) -> El {
        let marked = self.marked.contains(&n);
        let words = if self.wrapped { words.wrap().wrap_anywhere().grow(1.0).min_w(0.0) } else { words.nowrap() };
        let mark = || el().key("mark").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(k.accent.alpha(0.12)).a11y_hidden();
        let bar = || el().key("edge").pin(Some(0.0), Some(0.0), None, Some(0.0)).w(2.0).fill(k.accent).a11y_hidden();
        let e = row().key(format!("line{n}")).w_full().min_h(LINE).pr(PAD_X).children(marked.then(mark));
        if !self.numbered {
            return e.pl(PAD_X).children(marked.then(bar)).child(words.selectable(true));
        }
        // The number has the card's own ground, so the code passes under it.
        let number = text(n.to_string()).font(mono(12.0, 400.0).lh(LINE)).color(if marked { k.c.text_strong } else { k.c.text_weak });
        let number = row().key("number").sticky_left(0.0).w(gutter).self_stretch().pr(14.0).justify_end().fill(k.surface).a11y_hidden().children(marked.then(mark)).children(marked.then(bar)).child(number);
        // Drawn after the code, and laid out before it.
        e.child(number.raise()).child(words.selectable(true))
    }

    /// `code` in the viewport it needs, reachable by Tab when it has more than it shows.
    fn scrolling(&self, k: &Skin, name: &str, code: El, lines: &[&str], widest: f32, gutter: f32) -> El {
        let width = self.state.width;
        let wide = !self.wrapped && widest > width + 1.0;
        let tall = self.max_height.is_some_and(|max| {
            let line = |l: &&str| if self.wrapped { rune::text::measure(l, &[], mono(12.0, 400.0).lh(LINE), Some((width - gutter - PAD_X).max(1.0))).1.max(LINE) } else { LINE };
            lines.iter().map(line).sum::<f32>() + 2.0 * PAD_Y > max + 1.0
        });
        let at = self.at.clone();
        // A point in from the card's edge, which the numbers' ground would cover.
        let place = col().key("place").w_full().px(1.0).pb(1.0).on_layout(move |s: &mut S, [_, _, w, _]| {
            let (st, w) = (at(s), w - 2.0);
            if (st.width - w).abs() >= 1.0 {
                st.width = w;
            }
        });
        let view = col().key("scroll").w_full();
        let view = match self.max_height {
            Some(h) => view.max_h(h),
            None => view,
        };
        let view = match (self.wrapped, self.max_height) {
            (true, None) => return place.child(view.child(code)),
            (true, Some(_)) => view.scroll(ScrollSpec { stick_bottom: false }),
            (false, None) => view.scroll_x(),
            (false, Some(_)) => view.scroll_xy(),
        };
        let shared = self.state.at.clone();
        let mut view = view.on_scroll_offset(move |p| shared.set(p));
        if width > 0.0 && (wide || tall) {
            let label = if name.is_empty() { "Code".to_owned() } else { format!("{name}, code") };
            let key = format!("{}-code", self.key);
            let (shared, target) = (self.state.at.clone(), key.clone());
            view = ring(view.key(key), k, -k.geometry.focus_width).role("region").label(label).focusable(true).on_key(move |_: &mut S, e, tx| {
                // Rune scrolls by Up, Down and the page keys; sideways is the block's own.
                let p = shared.get();
                let to = match e.key {
                    Key::Left => p.offset[0] - STEP,
                    Key::Right => p.offset[0] + STEP,
                    _ => return false,
                };
                tx.scroll_to_x(target.clone(), to.clamp(0.0, p.max[0]));
                p.max[0] > 0.0
            });
        }
        let view = view.child(code);
        place.child(match (self.wrapped, self.max_height) {
            (false, Some(_)) => view.scroll_bars_xy(k),
            _ => view.scroll_bar(k),
        })
    }
}

/// A language as people write it; an unknown one as it was given.
fn language_name(short: &str) -> String {
    match short.to_ascii_lowercase().as_str() {
        "rust" | "rs" => "Rust",
        "ts" | "typescript" => "TypeScript",
        "tsx" => "TSX",
        "js" | "javascript" | "mjs" | "cjs" => "JavaScript",
        "jsx" => "JSX",
        "json" | "jsonc" => "JSON",
        "bash" => "Bash",
        "sh" | "shell" => "Shell",
        "zsh" => "Zsh",
        "console" => "Terminal",
        "python" | "py" => "Python",
        _ => short,
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        code: String,
        wrapped: bool,
        tall: Option<f32>,
        block: CodeBlockState,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let b = CodeBlock::new("b", &s.code, &s.block, |s: &mut Host| &mut s.block).language("rust").numbered().mark([2]);
        let b = if s.wrapped { b.wrapped() } else { b };
        match s.tall {
            Some(h) => b.max_height(h),
            None => b,
        }
        .build(&skin())
    }

    fn open(code: &str, wrapped: bool, tall: Option<f32>) -> Window<Host> {
        let mut w = window(Host { code: code.into(), wrapped, tall, ..Host::default() }, view, |s, now, tx| s.block.poll(now, tx));
        w.wait(0.1);
        w
    }

    #[test]
    fn lines_are_numbered_and_a_last_line_end_is_no_line() {
        let w = open("let a = 1;\r\n\n\tb();\n", false, None);
        let drawn = w.drawn();
        assert!(["1", "2", "3", "let a = 1;", "\tb();", "Rust"].iter().all(|t| drawn.iter().any(|d| d == t)), "{drawn:?}");
        assert!(!drawn.iter().any(|d| d == "4"), "{drawn:?}");
    }

    #[test]
    fn copy_gives_the_code_as_it_came_and_shows_a_tick_for_a_moment() {
        let code = "a\r\n\tb\n";
        let mut w = open(code, false, None);
        let board = rune::clipboard::memory();
        w.rt.use_clipboard(&board);
        w.tab_to("Copy code");
        w.key(Key::Enter);
        w.wait(0.1);
        assert!(w.shows("Copied"), "{:?}", w.read());
        assert_eq!(board.text().map(|t| t.to_string()).as_deref(), Some(code));
        w.wait(1.6);
        assert!(!w.shows("Copied"));
    }

    #[test]
    fn long_lines_scroll_by_key_and_the_numbers_stay() {
        let long = format!("fn main() {{}}\nlet x = \"{}\";", "abc ".repeat(60));
        let mut w = open(&long, false, None);
        let place = |w: &Window<Host>, words: &str| w.rt.elements().into_iter().find(|e| e.text.as_deref() == Some(words)).unwrap().rect[0];
        let (number, code) = (place(&w, "1"), place(&w, "fn main() {}"));
        w.tab_to("Rust, code");
        w.key(Key::Right);
        w.key(Key::Right);
        w.wait(0.6);
        assert!(place(&w, "fn main() {}") < code - 30.0, "{} from {code}", place(&w, "fn main() {}"));
        assert!((place(&w, "1") - number).abs() < 1.0);
    }

    #[test]
    fn only_a_block_with_more_than_it_shows_is_a_tab_stop() {
        let stops = |code: &str, wrapped, tall| open(code, wrapped, tall).rt.elements().iter().any(|e| e.focusable && e.label.as_deref() == Some("Rust, code"));
        let (long, many) = ("word ".repeat(80), "x\n".repeat(30));
        assert!(!stops("short", false, None));
        assert!(stops(&long, false, None));
        assert!(!stops(&long, true, None), "wrapped, it shows whole");
        // Which font draws a wide letter differs from one machine to the next, so its width is asked for.
        let room = open("short", false, None).rt.state.block.width - 10.0;
        for (letter, what) in [("\u{6c34}", "a wide letter"), ("\t", "a tab")] {
            let width = |n: usize| rune::text::measure(&letter.repeat(n), &[], mono(12.0, 400.0).lh(LINE), None).0;
            let n = (1..).find(|n| width(*n) > room).unwrap();
            assert!(stops(&letter.repeat(n), false, None), "{n} of {what} are wider than the block");
            assert!(!stops(&letter.repeat(n / 2), false, None), "half as many of {what} fit");
        }
        assert!(stops(&many, true, Some(200.0)));
        assert!(!stops("x\n", false, Some(200.0)));
        assert!(!stops("", false, None), "empty code is a block too");
    }

    #[test]
    fn a_selection_copies_its_tabs() {
        let mut w = open("all:\n\tcargo build\n", false, None);
        let r = w.rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains("cargo build"))).unwrap().rect;
        let y = r[1] + r[3] / 2.0;
        w.rt.pointer_move(r[0] + 1.0, y);
        w.rt.pointer_down(r[0] + 1.0, y);
        w.rt.pointer_move(r[0] + r[2] + 60.0, y);
        w.rt.pointer_up(r[0] + r[2] + 60.0, y);
        w.wait(0.1);
        assert_eq!(w.rt.selected_text().as_deref(), Some("\tcargo build"));
    }
}
