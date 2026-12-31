//! Tool call card: one call of a tool by an agent, in a line: the tool's icon and name, what it did
//! in words, and how it stands (a live timer, a tick with the time it took, or "Failed"). It opens on
//! the arguments and the result, each with a copy button; a long one is cut short with "Show all". A
//! failure opens the card and offers Retry. [`ToolCallGroup`] folds several cards into one line.

use super::colorizer::{self, Language};
use super::{Ask, COPIED, Lens, Moment, Style, Weight, card, chevron, copy_button, duration, figures, fold, glide, glyph, icons, line, mono, pressable, rise, says, shimmer, small, small_button, soft, spinner, tick, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, ScrollSpec, Tx, col, el, rich, row, text};
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ToolStatus {
    #[default]
    Running,
    Success,
    /// Why it failed, in words for the person.
    Error(String),
}

/// Arguments or a result: its text, and what of it shows.
#[derive(Clone, Debug, PartialEq)]
struct Payload {
    text: String,
    json: bool,
    whole: bool,
    /// The text's height as laid out, in points.
    height: f32,
    copied: Moment,
}

impl Payload {
    fn new(text: &str) -> Payload {
        let pretty = pretty_json(text);
        Payload { json: pretty.is_some(), text: pretty.unwrap_or_else(|| text.to_owned()), whole: false, height: 0.0, copied: Moment::default() }
    }
}

/// One call, as the host reports it, and whether its card is open. Times are the frame clock's
/// ([`Tx::clock`]).
#[derive(Clone, Debug, Default)]
pub struct ToolCall {
    /// As the agent calls it: `search_web`.
    pub name: String,
    /// What it does, for a person: "Searched the web for 'CRM pricing'". May be empty.
    pub summary: String,
    pub icon: Option<&'static Icon>,
    status: ToolStatus,
    args: Option<Payload>,
    result: Option<Payload>,
    since: Option<f64>,
    /// Seconds it has run, or took.
    seconds: Option<f64>,
    open: bool,
    /// The card opened itself on a failure, so the next run may close it.
    opened_itself: bool,
}

impl ToolCall {
    /// A call that runs now; the first poll starts its timer.
    pub fn running(name: &str, summary: &str) -> ToolCall {
        ToolCall { name: name.into(), summary: summary.into(), ..ToolCall::default() }
    }

    /// A call from a history that took `seconds`.
    pub fn finished(name: &str, summary: &str, seconds: f64, result: &str) -> ToolCall {
        ToolCall { status: ToolStatus::Success, seconds: Some(seconds), result: Some(Payload::new(result)), ..ToolCall::running(name, summary) }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What the tool was called with; JSON is set out over lines and coloured.
    pub fn args(mut self, args: &str) -> Self {
        self.args = Some(Payload::new(args));
        self
    }

    pub fn status(&self) -> &ToolStatus {
        &self.status
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        (self.open, self.opened_itself) = (open, false);
    }

    fn stop(&mut self, now: f64) {
        self.seconds = Some(self.since.map_or(0.0, |s| now - s));
        self.since = None;
    }

    pub fn succeed(&mut self, result: &str, now: f64) {
        self.stop(now);
        self.result = Some(Payload::new(result));
        self.status = ToolStatus::Success;
    }

    /// It failed: the card opens on `why`.
    pub fn fail(&mut self, why: &str, now: f64) {
        self.stop(now);
        self.status = ToolStatus::Error(why.into());
        self.opened_itself |= !self.open;
        self.open = true;
    }

    /// It runs again; a card that opened itself on the failure closes.
    pub fn restart(&mut self, now: f64) {
        (self.status, self.result, self.since, self.seconds) = (ToolStatus::Running, None, Some(now), Some(0.0));
        if std::mem::take(&mut self.opened_itself) {
            self.open = false;
        }
    }

    /// Moves the live timer a tenth on, and ends a copy button's tick.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        for p in [&mut self.args, &mut self.result].into_iter().flatten() {
            changed |= p.copied.poll(now, tx);
        }
        if self.status == ToolStatus::Running {
            let run = now - *self.since.get_or_insert(now);
            let tenth = |s: f64| (s * 10.0 + 1e-6).floor();
            changed |= self.seconds.is_none_or(|s| tenth(s) != tenth(run));
            self.seconds = Some(run);
            // Past a minute the timer shows whole seconds.
            tx.wake_after(std::time::Duration::from_millis(if run < 60.0 { 100 } else { 1000 }));
        }
        changed
    }

    fn part(&mut self, part: Part) -> Option<&mut Payload> {
        match part {
            Part::Args => self.args.as_mut(),
            Part::Result => self.result.as_mut(),
        }
    }

    fn time(&self) -> Option<String> {
        self.seconds.map(|s| duration(s, self.status == ToolStatus::Running))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Args,
    Result,
}

impl Part {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Part::Args => ("Arguments", "arguments"),
            Part::Result => ("Result", "result"),
        }
    }
}

/// Text taller than this is cut short, with "Show all".
const CAP: f32 = 220.0;
/// Shown whole, text taller than this scrolls inside.
const TALLEST: f32 = 640.0;

/// The card for one [`ToolCall`].
pub struct ToolCallCard<'a, S> {
    key: String,
    call: &'a ToolCall,
    at: Lens<S, ToolCall>,
    style: Style,
    on_retry: Option<Ask<S>>,
}

impl<'a, S: 'static> ToolCallCard<'a, S> {
    pub fn new(key: impl Into<String>, call: &'a ToolCall, at: impl Fn(&mut S) -> &mut ToolCall + 'static) -> Self {
        ToolCallCard { key: key.into(), call, at: Rc::new(at), style: Style::default(), on_retry: None }
    }

    /// [`Style::Tray`] sets the icon on a tile and draws the marks in the text's ink.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Offers Retry beside a failure. The host runs the tool and calls [`ToolCall::restart`].
    pub fn on_retry(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let c = self.call;
        let (state, said) = match &c.status {
            ToolStatus::Running => ("running", format!("{} running", c.name)),
            ToolStatus::Success => ("finished", format!("{} finished", c.name)),
            ToolStatus::Error(why) => ("failed", format!("{} failed: {why}", c.name)),
        };
        let at = self.at.clone();
        let label = if c.summary.is_empty() { c.name.clone() } else { format!("{}, {}", c.name, c.summary) };
        let mut about = state.to_owned();
        if let (ToolStatus::Success, Some(t)) = (&c.status, c.time()) {
            about = format!("{about} in {t}");
        }
        let body_key = format!("{}-body", self.key);
        let head = super::ring(k.interactive_with(row().key("head").w_full().min_h(44.0).pl(12.0).pr(12.0).py(8.0).gap(10.0).center_y().role("button").label(label).description(about).focusable(true).press_on_return(), wash(k), k.c.text_strong.alpha(0.1)), k, -k.geometry.focus_width)
            .radius(k.geometry.card_radius)
            .expanded(c.open)
            .controls(body_key.clone())
            .on_press(move |s: &mut S| {
                let c = at(s);
                c.set_open(!c.open);
            })
            .child(tile(k, c.icon, self.style, 26.0))
            .child(
                row()
                    .key("what")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(8.0)
                    .center_y()
                    .a11y_hidden()
                    .child(text(c.name.clone()).key("name").font(mono(12.5, 500.0)).color(k.c.text_strong).truncate().max_w(220.0))
                    .child(text(c.summary.clone()).key("summary").font(ui(400.0)).color(k.c.text_weak).truncate().grow(1.0)),
            )
            .child(self.mark(k))
            .child(chevron(k, c.open));
        let body = fold(k, body_key, c.open, || self.body(k));
        card(k, self.key.clone()).w_full().motion(glide(k)).child(says(said)).child(head).child(body)
    }

    /// The status at the line's end.
    fn mark(&self, k: &Skin) -> El {
        let c = self.call;
        let clean = self.style == Style::Clean;
        let (key, mark, words, ink) = match &c.status {
            ToolStatus::Running => ("running", spinner(k, 14.0, if clean { k.accent } else { k.c.text_strong }), c.time().unwrap_or_default(), k.c.text_weak),
            ToolStatus::Success if clean => ("success", glyph(&icons::DONE, 14.0, k.accent), c.time().unwrap_or_default(), k.c.text_weak),
            ToolStatus::Success => ("success", tick(k, 14.0, 1.8, k.c.text_strong), c.time().unwrap_or_default(), k.c.text_weak),
            ToolStatus::Error(_) => ("error", glyph(if clean { &icons::FAILED } else { &icons::ERROR }, 14.0, k.c.danger.fg), "Failed".to_owned(), k.c.danger.fg),
        };
        row().key(key).gap(6.0).center_y().transition(rise(k, 3.0)).a11y_hidden().child(mark).child(text(words).key("time").font(figures(small(400.0))).color(ink))
    }

    fn body(&self, k: &Skin) -> El {
        let c = self.call;
        let mut e = col().key("sections").w_full().gap(12.0).padding(12.0);
        if let ToolStatus::Error(why) = &c.status {
            let ink = k.c.danger.fg;
            let retry = self.on_retry.clone().map(|f| small_button(k, "Retry", Some(&icons::RETRY), Weight::Secondary).description(c.name.clone()).on_press_tx(move |s: &mut S, tx| f(s, tx)));
            e = e.child(
                row()
                    .key("error")
                    .w_full()
                    .gap(8.0)
                    .px(11.0)
                    .py(9.0)
                    .center_y()
                    .radius(k.geometry.radius)
                    .fill(soft(k, ink))
                    .border(1.0, ink.alpha(0.25))
                    .child(glyph(if self.style == Style::Clean { &icons::FAILED } else { &icons::ERROR }, 14.0, ink))
                    .child(text(why.clone()).font(ui(400.0)).color(ink).wrap().grow(1.0).min_w(0.0))
                    .children(retry),
            );
        }
        e = e.children(c.args.as_ref().map(|p| self.section(p, Part::Args, k)));
        e = match (&c.result, &c.status) {
            (Some(p), _) => e.child(self.section(p, Part::Result, k)),
            (None, ToolStatus::Running) => e.child(col().key("pending").gap(6.0).child(heading("Result", k)).child(text("Waiting for result…").font(small(400.0)).color(k.c.text_weak))),
            (None, ToolStatus::Success) if c.args.is_none() => e.child(text("No arguments or result.").font(small(400.0)).color(k.c.text_weak)),
            _ => e,
        };
        col().w_full().child(line(k)).child(e)
    }

    fn section(&self, p: &Payload, part: Part, k: &Skin) -> El {
        let (title, what) = part.words();
        let (at, copied) = (self.at.clone(), p.text.clone());
        let copy = copy_button(k, what, p.copied.shows()).on_press_tx(move |s: &mut S, tx| {
            tx.copy(copied.clone());
            if let Some(p) = at(s).part(part) {
                p.copied.start(COPIED, tx);
            }
        });
        let long = p.height > CAP + 24.0;
        let at = self.at.clone();
        let words = code(k, &p.text, p.json).selectable(true).on_layout(move |s: &mut S, [_, _, _, h]| {
            if let Some(p) = at(s).part(part)
                && (p.height - h).abs() >= 1.0
            {
                p.height = h;
            }
        });
        let mut block = col().key("code").w_full().px(12.0).py(10.0).radius(k.geometry.radius).fill(colorizer::ground(k)).border(1.0, k.divider).clip_soft(0.0).motion(glide(k));
        if long && !p.whole {
            block = block.h(CAP).clip_fade(0.0, 0.0, 0.0, 56.0);
        } else if long && p.height > TALLEST {
            block = k.scroll_bar(block.h(TALLEST).scroll(ScrollSpec { stick_bottom: false }).focusable(true).label(title));
        }
        let more = long.then(|| {
            let at = self.at.clone();
            let words = if p.whole { "Show less" } else { "Show all" };
            row().child(pressable(row().key("more").px(4.0).py(2.0).radius(5.0), k, words).expanded(p.whole).description(what).ml(-4.0).on_press(move |s: &mut S| {
                if let Some(p) = at(s).part(part) {
                    p.whole ^= true;
                }
            }).child(text(words).font(small(500.0)).color(k.c.text_weak).a11y_hidden()))
        });
        col().key(title).w_full().gap(6.0).child(row().w_full().h(24.0).center_y().justify_between().child(heading(title, k)).child(copy)).child(block.child(words)).children(more)
    }
}

fn heading(words: &'static str, k: &Skin) -> El {
    text(words).key("heading").font(small(500.0)).color(k.c.text_weak).role("heading")
}

/// Text in the code face, wrapped; JSON coloured by the theme.
fn code(k: &Skin, words: &str, json: bool) -> El {
    let font = mono(12.0, 400.0);
    let e = if json {
        rich(words.to_owned(), colorizer::spans(k, Some(Language::Json), words))
    } else {
        text(words.to_owned())
    };
    e.font(font).color(k.c.text_weak).wrap().wrap_anywhere().w_full()
}

/// The tool's icon, on a tile in the classic style.
fn tile(k: &Skin, icon: Option<&'static Icon>, style: Style, size: f32) -> El {
    let icon = glyph(icon.unwrap_or(&icons::WRENCH), if style == Style::Clean { 16.0 } else { 14.0 }, if style == Style::Clean { k.c.text_weak } else { k.c.text_strong });
    match style {
        Style::Clean => el().key("icon").size(16.0, 16.0).center().child(icon),
        Style::Tray => el().key("icon").size(size, size).center().radius(7.0).fill(wash(k)).border(1.0, k.divider).child(icon),
    }
}

/// Several calls folded into one line: "Used 3 tools · 1 failed · 2.4s".
#[derive(Clone, Debug, Default)]
pub struct ToolGroup {
    calls: Vec<ToolCall>,
    pub open: bool,
    /// Seconds spent with a tool running, over all stretches.
    busy: f64,
    last: Option<f64>,
    /// Takes what an earlier frame's card still says after the host dropped its call.
    dropped: ToolCall,
}

impl ToolGroup {
    pub fn new(calls: Vec<ToolCall>) -> ToolGroup {
        let busy = calls.iter().filter_map(|c| c.seconds).sum();
        ToolGroup { calls, busy, ..ToolGroup::default() }
    }

    pub fn calls(&self) -> &[ToolCall] {
        &self.calls
    }

    /// Call `i`, to say how it goes on.
    pub fn call_mut(&mut self, i: usize) -> Option<&mut ToolCall> {
        self.calls.get_mut(i)
    }

    pub fn push(&mut self, call: ToolCall) {
        self.busy += call.seconds.unwrap_or(0.0);
        self.calls.push(call);
    }

    /// Drops the calls and their time, for the next run.
    pub fn clear(&mut self) {
        *self = ToolGroup { open: self.open, ..ToolGroup::default() };
    }

    fn running(&self) -> bool {
        self.calls.iter().any(|c| c.status == ToolStatus::Running)
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let running = self.running();
        // Also when the last call has just ended: it ran since the poll before.
        if let Some(last) = self.last {
            self.busy += now - last;
        }
        self.last = running.then_some(now);
        // `|` and not `||`: every call has its own timer to move.
        self.calls.iter_mut().fold(false, |changed, c| changed | c.poll(now, tx))
    }
}

/// Retry of the call at a place in the group.
type RetryAt<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// The line for a [`ToolGroup`], and its cards when open.
pub struct ToolCallGroup<'a, S> {
    key: String,
    group: &'a ToolGroup,
    at: Lens<S, ToolGroup>,
    style: Style,
    on_retry: Option<RetryAt<S>>,
}

impl<'a, S: 'static> ToolCallGroup<'a, S> {
    pub fn new(key: impl Into<String>, group: &'a ToolGroup, at: impl Fn(&mut S) -> &mut ToolGroup + 'static) -> Self {
        ToolCallGroup { key: key.into(), group, at: Rc::new(at), style: Style::default(), on_retry: None }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Offers Retry on a failed call, by its place in [`ToolGroup::calls`].
    pub fn on_retry(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (g, n) = (self.group, self.group.calls.len());
        let running = g.running();
        let failed = g.calls.iter().filter(|c| matches!(c.status, ToolStatus::Error(_))).count();
        let title = if running { "Using tools…".to_owned() } else { format!("Used {n} {}", if n == 1 { "tool" } else { "tools" }) };
        let label = if failed > 0 && !running { format!("{title}, {failed} failed") } else { title.clone() };
        let first = n.saturating_sub(3);
        let icons = g.calls.iter().enumerate().skip(first).map(|(i, c)| {
            let e = el().key(format!("tool{i}")).size(24.0, 24.0).center().radius(7.0).fill(k.surface).border(1.0, k.divider).transition(super::pop(k)).child(glyph(c.icon.unwrap_or(&icons::WRENCH), 13.0, k.c.text_strong));
            if i > first { e.ml(-5.0) } else { e }
        });
        let words = if running { shimmer(k, &title, ui(500.0), k.c.text_weak, k.c.text_strong) } else { text(title.clone()).font(ui(500.0)).color(k.c.text_strong) };
        let list_key = format!("{}-list", self.key);
        let at = self.at.clone();
        let head = pressable(row().key("head").min_h(36.0).pl(5.0).pr(10.0).py(4.0).gap(9.0).center_y().radius(k.geometry.radius), k, label.clone())
            .expanded(g.open)
            .controls(list_key.clone())
            .on_press(move |s: &mut S| {
                let g = at(s);
                g.open = !g.open;
            })
            .child(row().key("icons").a11y_hidden().children(icons))
            .child(
                row()
                    .key(if running { "busy" } else { "done" })
                    .gap(5.0)
                    .center_y()
                    .transition(rise(k, 3.0))
                    .a11y_hidden()
                    .child(words)
                    .children((!running && failed > 0).then(|| text(format!("· {failed} failed")).key("failed").font(ui(400.0)).color(k.c.danger.fg)))
                    .child(text(format!("· {}", duration(g.busy, running))).key("time").font(figures(ui(400.0))).color(k.c.text_weak)),
            )
            .child(chevron(k, g.open));
        let list = fold(k, list_key, g.open, || {
            col().key("cards").w_full().gap(8.0).pt(8.0).children(g.calls.iter().enumerate().map(|(i, c)| {
                let at = self.at.clone();
                let mut card = ToolCallCard::new(format!("{}-{i}", self.key), c, move |s: &mut S| {
                    let g = at(s);
                    g.calls.get_mut(i).unwrap_or(&mut g.dropped)
                })
                .style(self.style);
                if let Some(f) = self.on_retry.clone() {
                    let at = self.at.clone();
                    card = card.on_retry(move |s, tx| {
                        if i < at(s).calls.len() {
                            f(s, i, tx);
                        }
                    });
                }
                card.build(k)
            }))
        });
        col().key(self.key.clone()).w_full().motion(glide(k)).child(says(label)).child(row().child(head)).child(list)
    }
}

/// What may come next in JSON.
#[derive(Clone, Copy, PartialEq)]
enum Want {
    Value,
    /// A value, or the end of an array just begun.
    First,
    Name,
    /// A name, or the end of an object just begun.
    FirstName,
    Colon,
    /// A comma or the end of what is open.
    More,
}

/// JSON objects and arrays set out over lines, two spaces a level; `None` for any other text, as a
/// tool's words in brackets must stay as they came. Only the space between tokens changes, so every
/// number and escape stays as the tool wrote it.
fn pretty_json(text: &str) -> Option<String> {
    // Each level widens every line in it, so text nested deeper than people read stays as it is.
    const DEEPEST: usize = 128;
    let t = text.trim();
    if !t.starts_with(['{', '[']) {
        return None;
    }
    let mut out = String::with_capacity(t.len() * 2);
    let mut open: Vec<char> = Vec::new();
    let new_line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    };
    let (mut rest, mut want) = (t, Want::Value);
    while let Some(c) = rest.chars().next() {
        let value = matches!(want, Want::Value | Want::First);
        let mut token = c.len_utf8();
        match c {
            ' ' | '\t' | '\n' | '\r' => {}
            // A second value after the first is not JSON.
            _ if want == Want::More && open.is_empty() => return None,
            '}' | ']' if want == Want::More || (c == ']' && want == Want::First) || (c == '}' && want == Want::FirstName) => {
                (open.pop()? == c).then_some(())?;
                if want == Want::More {
                    new_line(&mut out, open.len());
                }
                out.push(c);
                want = Want::More;
            }
            ',' if want == Want::More => {
                out.push(c);
                new_line(&mut out, open.len());
                want = if open.last() == Some(&'}') { Want::Name } else { Want::Value };
            }
            ':' if want == Want::Colon => {
                out.push_str(": ");
                want = Want::Value;
            }
            _ if !value && (c != '"' || matches!(want, Want::Colon | Want::More)) => return None,
            _ => {
                if matches!(want, Want::First | Want::FirstName) {
                    new_line(&mut out, open.len());
                }
                if c == '{' || c == '[' {
                    (open.len() < DEEPEST).then_some(())?;
                    out.push(c);
                    open.push(if c == '{' { '}' } else { ']' });
                    want = if c == '{' { Want::FirstName } else { Want::First };
                } else {
                    token = if c == '"' { json_string(rest)? } else { json_word(rest)? };
                    out.push_str(&rest[..token]);
                    want = if value { Want::More } else { Want::Colon };
                }
            }
        }
        rest = &rest[token..];
    }
    (want == Want::More && open.is_empty()).then_some(out)
}

/// The bytes of the JSON string that `t` begins with, its quotes among them.
fn json_string(t: &str) -> Option<usize> {
    let mut chars = t.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some(at + 1),
            '\\' => match chars.next()?.1 {
                'u' => (0..4).all(|_| chars.next().is_some_and(|(_, c)| c.is_ascii_hexdigit())).then_some(())?,
                '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' => {}
                _ => return None,
            },
            '\0'..='\u{1f}' => return None,
            _ => {}
        }
    }
    None
}

/// The bytes of the number, `true`, `false` or `null` that `t` begins with.
fn json_word(t: &str) -> Option<usize> {
    let word = &t[..t.find([',', ']', '}', ':', ' ', '\t', '\n', '\r']).unwrap_or(t.len())];
    if matches!(word, "true" | "false" | "null") {
        return Some(word.len());
    }
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (number, exponent) = word.split_once(['e', 'E']).map_or((word, None), |(n, e)| (n, Some(e)));
    let (whole, part) = number.split_once('.').map_or((number, None), |(w, p)| (w, Some(p)));
    let whole = whole.strip_prefix('-').unwrap_or(whole);
    let ok = digits(whole) && (whole == "0" || !whole.starts_with('0')) && part.is_none_or(digits) && exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    ok.then_some(word.len())
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        group: ToolGroup,
        retried: Vec<usize>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        ToolCallGroup::new("tools", &s.group, |s: &mut Host| &mut s.group).on_retry(|s, i, _| s.retried.push(i)).build(&skin())
    }

    fn open(calls: Vec<ToolCall>) -> Window<Host> {
        let mut group = ToolGroup::new(calls);
        group.open = true;
        window(Host { group, ..Host::default() }, view, |s, now, tx| s.group.poll(now, tx))
    }

    #[test]
    fn json_is_set_out_and_other_text_is_left_alone() {
        assert_eq!(pretty_json(r#"{"q":"a, b: {c}","n":[1.50,2],"e":{},"s":"\"x\\"}"#).unwrap(), "{\n  \"q\": \"a, b: {c}\",\n  \"n\": [\n    1.50,\n    2\n  ],\n  \"e\": {},\n  \"s\": \"\\\"x\\\\\"\n}");
        assert_eq!(pretty_json(r#" [ -0.5e+3 , true,null,"\u00e9", [ ] ] "#).unwrap(), "[\n  -0.5e+3,\n  true,\n  null,\n  \"\\u00e9\",\n  []\n]");
        let not = ["plain words", "{ \"a\": 1", "[1] trailing", "{\"a\": 1]", "\"text\"", "[hello world]", "[1 2]", "[1,]", "[,1]", "{\"a\"}", "{a: 1}", "{\"a\":1,}", "[01]", "[1.]", "[nul]", "[\"\\x\"]", "[\"\n\"]", "[\"a\":1]"];
        for not in not {
            assert_eq!(pretty_json(not), None, "{not}");
        }
        assert!(pretty_json(&("[".repeat(100) + &"]".repeat(100))).is_some());
        assert_eq!(pretty_json(&"[".repeat(50_000)), None, "and at once");
        let words = "[hello   world]";
        assert_eq!(Payload::new(words).text, words, "what is copied is what the tool wrote");
    }

    #[test]
    fn a_running_call_times_itself_and_ends_with_what_it_took() {
        let mut w = open(vec![ToolCall::running("search_web", "Searching")]);
        w.wait(1.25);
        assert!(w.shows("1.2s") && w.shows("Using tools…"), "{:?}", w.drawn());
        let now = w.now;
        w.rt.update(|s, _| s.group.call_mut(0).unwrap().succeed("found", now));
        w.wait(0.5);
        assert!(w.shows("Used 1 tool") && w.shows("search_web finished"), "{:?}", w.read());
        let shown = w.drawn();
        w.wait(1.0);
        assert_eq!(w.drawn(), shown, "a finished call stands still");
    }

    #[test]
    fn a_failure_opens_the_card_and_a_new_run_closes_it() {
        let mut w = open(vec![ToolCall::running("fetch_page", "Reading").args(r#"{"url":"example.com"}"#)]);
        w.wait(0.2);
        let now = w.now;
        w.rt.update(|s, _| s.group.call_mut(0).unwrap().fail("Timed out after 8s", now));
        w.wait(0.6);
        assert!(w.shows("Timed out after 8s") && w.shows("Arguments") && w.shows("1 failed"), "{:?}", w.read());
        w.press("Retry");
        assert_eq!(w.rt.state.retried, [0]);
        w.rt.update(|s, tx| s.group.call_mut(0).unwrap().restart(tx.clock()));
        w.wait(0.6);
        assert!(!w.shows("Arguments"), "it opened itself, so it closes itself");
    }

    #[test]
    fn a_card_a_person_opened_stays_open() {
        let mut c = ToolCall::running("t", "");
        c.set_open(true);
        c.fail("no", 1.0);
        c.restart(2.0);
        assert!(c.is_open());
    }

    #[test]
    fn a_long_result_is_cut_short_until_asked() {
        let long: String = (0..60).map(|i| format!("line {i}\n")).collect();
        let mut w = open(vec![ToolCall::finished("read_file", "", 0.2, &long)]);
        w.tab_to("read_file");
        w.key(Key::Enter);
        w.wait(0.6);
        w.press("Show all");
        w.wait(0.6);
        assert!(w.shows("Show less"), "{:?}", w.read());
        w.press("Copy result");
        assert!(w.shows("Copied"));
        w.wait(1.6);
        assert!(!w.shows("Copied"), "the tick goes after a moment");
    }

    #[test]
    fn a_groups_time_is_that_of_its_calls() {
        let mut g = ToolGroup::default();
        g.push(ToolCall::finished("search", "", 2.4, "found"));
        assert_eq!((g.busy, g.calls().len()), (2.4, 1));
        g.clear();
        assert_eq!((g.busy, g.calls().len()), (0.0, 0));
        let mut w = open(vec![ToolCall::running("search", "")]);
        w.wait(0.05);
        // No poll for a while, as with a look that animates nothing; then the call ends.
        w.now += 0.4;
        let now = w.now;
        w.rt.update(|s, _| s.group.call_mut(0).unwrap().succeed("found", now));
        w.wait(0.01);
        let (all, one) = (w.rt.state.group.busy, w.rt.state.group.calls()[0].seconds.unwrap());
        assert!((all - one).abs() < 0.1, "{all} for a call of {one}");
    }

    #[test]
    fn a_press_on_a_call_the_host_drops_meanwhile_does_nothing() {
        let mut w = open(vec![ToolCall::finished("search", "", 2.4, "found"), ToolCall::finished("read", "", 1.0, "text")]);
        let r = w.rt.elements().into_iter().rfind(|e| e.label.as_deref().is_some_and(|l| l.starts_with("read"))).expect("the second card").rect;
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.pointer_up(x, y);
        w.rt.update(|s, _| s.group = ToolGroup::default());
        w.rt.frame(0.0);
        assert!(w.rt.state.group.calls().is_empty());
    }
}
