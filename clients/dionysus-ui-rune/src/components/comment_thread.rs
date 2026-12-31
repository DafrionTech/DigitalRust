//! Comment thread: one comment with its replies, among them an assistant that reports what it did in
//! a line that opens on the details. The card keeps its height when a reply is sent and the
//! conversation scrolls up in it; while the assistant works, "Thinking" shows with a light passing.

use super::icons::icon;
use super::message_actions::CLOSE;
use super::{Ask, Lens, Style, card, ease, fold, glide, glyph, grouped, icons, line, pressable, rise, shimmer, small, tray, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, LiveRegion, Pixels, ScrollSpec, Span, SpanBox, SurfaceFit, TextEdit, TextStyle, Tx, col, el, rich, row, text};
use rune_kit::TextInput;
use std::collections::BTreeSet;
use std::rc::Rc;

icon!(SEND, "1.6", r#"<path d="M8 12.5v-9M4.25 7.25 8 3.5l3.75 3.75"/>"#);

/// Who wrote a message.
#[derive(Clone)]
pub struct ThreadAuthor {
    pub name: String,
    /// It answers for a program: a round mark in the theme's colours in place of initials.
    pub assistant: bool,
    /// A picture in place of the initials or the mark.
    pub picture: Option<Pixels>,
}

impl ThreadAuthor {
    pub fn person(name: &str) -> ThreadAuthor {
        ThreadAuthor { name: name.into(), assistant: false, picture: None }
    }

    pub fn assistant(name: &str) -> ThreadAuthor {
        ThreadAuthor { assistant: true, ..ThreadAuthor::person(name) }
    }
}

/// One message.
#[derive(Clone)]
pub struct ThreadMessage {
    /// Its own in the thread.
    pub id: String,
    pub author: ThreadAuthor,
    /// When it was written, on the frame clock ([`Tx::clock`]); below 0 before the window opened.
    pub at: f64,
    pub text: String,
    /// What an assistant did, in a line; may be empty.
    pub status: String,
    /// What the line opens on.
    pub details: Vec<String>,
}

impl ThreadMessage {
    pub fn new(id: &str, author: ThreadAuthor, at: f64, text: &str) -> ThreadMessage {
        ThreadMessage { id: id.into(), author, at, text: text.into(), status: String::new(), details: Vec::new() }
    }

    /// What was done, and the details it opens on.
    pub fn status(mut self, status: &str, details: &[&str]) -> Self {
        self.status = status.into();
        self.details = details.iter().map(|d| (*d).to_owned()).collect();
        self
    }
}

/// The tallest the conversation gets before it scrolls, in points.
const TALLEST: f32 = 340.0;
/// How low a short conversation may be held when a reply comes in, so the reply is seen whole.
const LOWEST: f32 = 120.0;
/// Seconds between two looks at "2 min ago".
const TICK: f64 = 30.0;

/// The messages, the reply being written, and which details are open.
#[derive(Clone)]
pub struct CommentThreadState {
    messages: Vec<ThreadMessage>,
    me: ThreadAuthor,
    assistant: Option<ThreadAuthor>,
    open: BTreeSet<String>,
    draft: TextEdit,
    thinking: bool,
    sent: usize,
    now: f64,
    next: f64,
    /// The conversation's own height as laid out, and the height it is held at.
    tall: f32,
    held: Option<f32>,
}

impl CommentThreadState {
    /// `me` writes the replies.
    pub fn new(me: ThreadAuthor, messages: impl IntoIterator<Item = ThreadMessage>) -> CommentThreadState {
        CommentThreadState { messages: messages.into_iter().collect(), me, assistant: None, open: BTreeSet::new(), draft: TextEdit::default(), thinking: false, sent: 0, now: 0.0, next: 0.0, tall: 0.0, held: None }
    }

    /// Who can be asked in a reply, and shows while it thinks.
    pub fn assistant(mut self, assistant: ThreadAuthor) -> Self {
        self.assistant = Some(assistant);
        self
    }

    pub fn messages(&self) -> &[ThreadMessage] {
        &self.messages
    }

    /// The assistant works on an answer; no reply can be sent until it is there.
    pub fn think(&mut self) {
        self.thinking = true;
    }

    /// The assistant gave up, or has nothing to add.
    pub fn stop_thinking(&mut self) {
        self.thinking = false;
    }

    /// A message came in; the assistant's own ends its thinking.
    pub fn push(&mut self, m: ThreadMessage) {
        self.thinking &= !m.author.assistant;
        self.now = self.now.max(m.at);
        self.hold();
        self.messages.push(m);
    }

    /// Opens or closes the details of message `id`.
    pub fn toggle(&mut self, id: &str) {
        self.held = None;
        if !self.open.remove(id) {
            self.open.insert(id.to_owned());
        }
    }

    /// Moves "2 min ago" on.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if now < self.next {
            tx.wake_at(self.next);
            return false;
        }
        let was = std::mem::replace(&mut self.now, now);
        self.next = now + TICK;
        tx.wake_at(self.next);
        self.messages.iter().any(|m| ago(was - m.at) != ago(now - m.at))
    }

    /// Keeps the card at its height while the conversation grows, once it has one worth keeping.
    fn hold(&mut self) {
        if self.held.is_none() && self.tall >= LOWEST {
            self.held = Some(self.tall.min(TALLEST));
        }
    }

    fn can_send(&self) -> bool {
        !self.thinking && !self.draft.text.trim().is_empty()
    }

    fn send(&mut self, now: f64) -> Option<String> {
        if !self.can_send() {
            return None;
        }
        let words = self.draft.text.trim().to_owned();
        self.draft.clear();
        self.sent += 1;
        let m = ThreadMessage::new(&format!("reply-{}", self.sent), self.me.clone(), now, &words);
        self.push(m);
        Some(words)
    }
}

/// `just now`, `12 min ago`, `3h ago`, `5d ago`, `2mo ago`, `1y ago`.
fn ago(seconds: f64) -> String {
    let s = seconds.max(0.0).round();
    if s < 45.0 {
        return "just now".into();
    }
    let (m, h, d) = ((s / 60.0).round(), (s / 3600.0).round(), (s / 86400.0).round());
    match () {
        _ if m < 60.0 => format!("{} min ago", m.max(1.0)),
        _ if h < 24.0 => format!("{h}h ago"),
        _ if d < 30.0 => format!("{d}d ago"),
        _ if d < 365.0 => format!("{}mo ago", (d / 30.0).round()),
        _ => format!("{}y ago", (d / 365.0).round()),
    }
}

/// The first letter or digit of a name's first two words: "🦊 Fox" is "F".
pub(super) fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric())).take(2).flat_map(char::to_uppercase).collect()
}

type Replied<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The card for a [`CommentThreadState`], up to 420 points wide.
pub struct CommentThread<'a, S> {
    key: String,
    title: String,
    state: &'a CommentThreadState,
    at: Lens<S, CommentThreadState>,
    style: Style,
    on_reply: Option<Replied<S>>,
    on_close: Option<Ask<S>>,
}

impl<'a, S: 'static> CommentThread<'a, S> {
    pub fn new(key: impl Into<String>, title: impl Into<String>, state: &'a CommentThreadState, at: impl Fn(&mut S) -> &mut CommentThreadState + 'static) -> Self {
        CommentThread { key: key.into(), title: title.into(), state, at: Rc::new(at), style: Style::default(), on_reply: None, on_close: None }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host each reply, already in the thread. For an answer, the host calls
    /// [`CommentThreadState::think`], then [`CommentThreadState::push`].
    pub fn on_reply(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_reply = Some(Rc::new(f));
        self
    }

    /// Offers a close button in the heading.
    pub fn on_close(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let n = self.state.messages.len();
        let close = self.on_close.clone().map(|f| pressable(el().key("close").size(28.0, 28.0).center().radius(6.0), k, "Close comment").child(glyph(&CLOSE, 16.0, k.c.text_weak)).on_press_tx(move |s: &mut S, tx| f(s, tx)));
        let head = row()
            .key("head")
            .w_full()
            .min_h(if self.style == Style::Clean { 48.0 } else { 40.0 })
            .pl(16.0)
            .pr(10.0)
            .py(6.0)
            .gap(8.0)
            .center_y()
            .child(text(self.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().max_lines(2).shrink().min_w(0.0).role("heading"))
            .child(text(format!("{} {}", grouped(n as u64), if n == 1 { "message" } else { "messages" })).key("count").font(small(400.0)).color(k.c.text_weak))
            .child(el().grow(1.0))
            .children(close);
        let e = match self.style {
            Style::Clean => card(k, self.key.clone()).clip_rounded(k.geometry.card_radius).child(head).child(line(k)).child(self.conversation(k)).child(self.composer(k)),
            Style::Tray => tray(k, self.key.clone()).child(head).child(card(k, "card").w_full().clip_rounded(k.geometry.card_radius).motion(glide(k)).child(self.conversation(k))).child(self.composer(k).pt(4.0)),
        };
        e.w_full().max_w(420.0).role("group").label(self.title.clone()).motion(glide(k))
    }

    fn conversation(&self, k: &Skin) -> El {
        let st = self.state;
        let mut list = col().key("messages").w_full().gap(16.0).px(16.0).pt(16.0).pb(12.0).children(st.messages.iter().map(|m| self.message(m, k)));
        if let Some(a) = st.assistant.as_ref().filter(|_| st.thinking) {
            let words = shimmer(k, "Thinking…", ui(400.0), k.c.text_weak, k.c.text_strong);
            list = list.child(piece(k, 0, col().key("thinking").w_full().role("group").label(format!("{} is thinking", a.name)).child(head(k, a, None)).child(row().pl(28.0).pt(4.0).a11y_hidden().child(words))));
        }
        let at = self.at.clone();
        let list = list.on_layout(move |s: &mut S, [_, _, _, h]| at(s).tall = h);
        let room = st.held.unwrap_or(TALLEST);
        let mut view = col().key(self.view_key()).w_full().max_h(room).scroll(ScrollSpec { stick_bottom: true }).scroll_edge_fade(12.0).motion(glide(k)).role("log").label(self.title.clone()).live_region(LiveRegion::Polite);
        if st.tall > room {
            view = super::ring(view.focusable(true), k, -k.geometry.focus_width);
        }
        k.scroll_bar(view.child(list))
    }

    fn view_key(&self) -> String {
        format!("{}-conversation", self.key)
    }

    fn message(&self, m: &ThreadMessage, k: &Skin) -> El {
        let when = ago(self.state.now - m.at);
        let mut e = col().key(m.id.clone()).w_full().role("group").label(format!("{}, {when}", m.author.name)).child(piece(k, 0, head(k, &m.author, Some(when))));
        if !m.text.is_empty() {
            e = e.child(piece(k, 1, row().w_full().pl(28.0).pt(4.0).child(words(k, m.text.trim()))));
        }
        if !m.status.is_empty() {
            e = e.child(piece(k, 2, self.status(m, k)));
        }
        e
    }

    /// The line that says what an assistant did, over its details.
    fn status(&self, m: &ThreadMessage, k: &Skin) -> El {
        let open = self.state.open.contains(&m.id);
        let said = text(m.status.clone()).font(ui(500.0)).color(k.c.text_strong).truncate().help_when_truncated(m.status.clone());
        let e = row().key("status").min_h(28.0).max_w(360.0).shrink().min_w(0.0).pl(6.0).pr(4.0).gap(6.0).center_y().radius(6.0);
        let (done, e) = (glyph(&icons::DONE, 16.0, k.c.success.fg), if m.details.is_empty() { e } else { pressable(e, k, m.status.clone()) });
        if m.details.is_empty() {
            return row().w_full().pl(22.0).pt(4.0).child(e.child(done).child(said));
        }
        let body = format!("{}-{}-details", self.key, m.id);
        let (at, id) = (self.at.clone(), m.id.clone());
        let e = super::ring(e, k, -k.geometry.focus_width).expanded(open).controls(body.clone()).on_press(move |s: &mut S| at(s).toggle(&id));
        let details = fold(k, body, open, || {
            col().w_full().pl(28.0).role("list").children(m.details.iter().enumerate().map(|(i, d)| {
                // A thin corner joins each line to the tick above: down its middle, then right.
                let (gap, up) = if i == 0 { (2.0, 6.0) } else { (4.0, 7.0) };
                let corner = el().absolute(-14.5, gap - up).size(9.0, up + 10.5).border_sides([0.0, 0.0, 1.0, 1.0], k.divider).corners([0.0, 0.0, 0.0, 5.0]).a11y_hidden();
                col().key(format!("detail{i}")).w_full().pt(gap).role("listitem").transition(rise(k, -4.0)).enter_delay(0.06 + 0.06 * i as f32).child(corner).child(text(d.clone()).font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere())
            }))
        });
        col().w_full().pl(22.0).pt(4.0).child(row().w_full().child(e.child(done).child(said.a11y_hidden()).child(super::chevron(k, open)))).child(details)
    }

    fn composer(&self, k: &Skin) -> El {
        let st = self.state;
        let send = {
            let (at, told, view) = (self.at.clone(), self.on_reply.clone(), self.view_key());
            move |s: &mut S, tx: &mut Tx| {
                let Some(words) = at(s).send(tx.clock()) else { return };
                tx.scroll_to_bottom(view.clone());
                if let Some(f) = &told {
                    f(s, &words, tx);
                }
            }
        };
        let at = self.at.clone();
        let hint = st.assistant.as_ref().map_or("Add comment…".to_owned(), |a| format!("Reply, or ask @{}…", a.name));
        let input = TextInput::new(&st.draft).label("Reply").placeholder(hint).plain().text_style(ui(400.0)).height(28.0).width(None).on_edit(move |s: &mut S| &mut at(s).draft).on_submit(send.clone());
        let can = st.can_send();
        let b = el().key("send").size(28.0, 28.0).center().radius(6.0).role("button").label("Send reply").press_scale(0.94).fill(if can { k.accent } else { wash(k) });
        let b = b.child(glyph(&SEND, 16.0, if can { k.c.text_contrast } else { k.c.text_weak }));
        let b = if can {
            super::ring(k.interactive_with(b.focusable(true).press_on_return(), k.c.text_contrast.alpha(0.12), k.c.text_contrast.alpha(0.2)), k, k.geometry.focus_offset).on_press_tx(send)
        } else {
            b.disabled(true)
        };
        // The input is 12 points in by itself.
        row().key("composer").w_full().pl(4.0).pr(10.0).pt(4.0).pb(if self.style == Style::Clean { 10.0 } else { 4.0 }).gap(8.0).center_y().child(row().grow(1.0).min_w(0.0).child(input.build(k))).child(b)
    }
}

/// Part `i` of a message, which comes in after the ones above it.
fn piece(k: &Skin, i: u8, e: El) -> El {
    e.transition(rise(k, 4.0)).transition_motion(ease(k, 0.42), ease(k, 0.2)).enter_delay(0.08 * f32::from(i))
}

fn head(k: &Skin, a: &ThreadAuthor, when: Option<String>) -> El {
    let e = row().key("author").w_full().gap(8.0).center_y().a11y_hidden().child(avatar(k, a)).child(text(a.name.clone()).font(ui(500.0)).color(k.c.text_strong).truncate().help_when_truncated(a.name.clone()));
    e.children(when.map(|w| row().grow(1.0).justify_end().child(text(w).font(super::figures(small(400.0))).color(k.c.text_weak))))
}

fn avatar(k: &Skin, a: &ThreadAuthor) -> El {
    let e = el().key("avatar").size(20.0, 20.0).center().radius(10.0);
    match &a.picture {
        Some(p) => e.pixels_fit(p, SurfaceFit::Fill),
        None if a.assistant => e.linear_gradient(std::f32::consts::PI * 0.75, [(0.0, k.accent), (1.0, k.accent.alpha(0.35))]),
        None => e.fill(k.c.text_strong.alpha(0.1)).child(text(initials(&a.name)).font(TextStyle::new(9.0, 600.0)).color(k.c.text_weak)),
    }
}

/// A message's words; a leading "/edit" is set as a small tag.
fn words(k: &Skin, t: &str) -> El {
    const TAG: &str = "/edit";
    let tagged = t.get(..TAG.len()).is_some_and(|w| w.eq_ignore_ascii_case(TAG)) && !t[TAG.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
    let e = if tagged {
        let t = format!("{TAG} {}", t[TAG.len()..].trim_start());
        rich(t, vec![Span::new(0, TAG.len()).weight(500.0).color(k.c.text_weak)]).span_box(0..TAG.len(), SpanBox::new().bg(k.c.text_strong.alpha(0.09)).pad_x(4.0, 4.0))
    } else {
        text(t.to_owned())
    };
    e.key("text").font(ui(400.0)).color(k.c.text_strong).wrap().wrap_anywhere().selectable(true).w_full()
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        thread: CommentThreadState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        CommentThread::new("thread", "Pump 4", &s.thread, |s: &mut Host| &mut s.thread)
            .on_reply(|s, words, _| {
                s.told.push(words.to_owned());
                s.thread.think();
            })
            .build(&skin())
    }

    fn open(messages: Vec<ThreadMessage>) -> Window<Host> {
        let thread = CommentThreadState::new(ThreadAuthor::person("Sam Reed"), messages).assistant(ThreadAuthor::assistant("Aide"));
        window(Host { thread, told: Vec::new() }, view, |s, now, tx| s.thread.poll(now, tx))
    }

    fn done() -> ThreadMessage {
        ThreadMessage::new("m1", ThreadAuthor::assistant("Aide"), -7200.0, "On it.").status("Changed 2 dates", &["Inspection: 4 May", "Report: 6 May"])
    }

    #[test]
    fn a_reply_is_shown_told_and_answered() {
        let mut w = open(vec![done()]);
        w.tab_to("Reply");
        w.key(Key::Enter);
        w.key(Key::Text("  Move it to June ".into()));
        w.key(Key::Enter);
        assert_eq!(w.rt.state.told, ["Move it to June"], "blank is not sent, and space round the words is not");
        assert!(w.shows("Aide is thinking") && w.shows("2 messages") && w.shows("Sam Reed, just now"), "{:?}", w.read());
        w.key(Key::Text("More".into()));
        w.key(Key::Enter);
        assert_eq!(w.rt.state.told.len(), 1, "nothing is sent while the assistant thinks");
        let now = w.now;
        w.rt.update(|s, _| s.thread.push(ThreadMessage::new("m2", ThreadAuthor::assistant("Aide"), now, "Moved.")));
        w.wait(1.0);
        assert!(!w.shows("is thinking") && w.shows("Moved."));
        w.press("Send reply");
        assert_eq!(w.rt.state.told, ["Move it to June", "More"]);
    }

    #[test]
    fn details_open_from_the_keyboard() {
        let mut w = open(vec![done()]);
        assert!(!w.shows("Inspection"));
        w.tab_to("Changed 2 dates");
        w.key(Key::Enter);
        w.wait(0.6);
        assert!(w.shows("Inspection: 4 May") && w.shows("Report: 6 May"));
        w.key(Key::Enter);
        w.wait(0.6);
        assert!(!w.shows("Inspection"));
    }

    #[test]
    fn a_long_thread_keeps_to_its_height_and_shows_its_end() {
        let long = "A line of words that is long enough to wrap. ".repeat(6);
        let mut w = open((0..12).map(|i| ThreadMessage::new(&format!("m{i}"), ThreadAuthor::person("Ada"), 0.0, &long)).collect());
        w.wait(0.5);
        w.rt.update(|s, tx| {
            s.thread.draft = TextEdit::new("Last");
            s.thread.send(tx.clock());
        });
        w.wait(1.0);
        let at = |w: &Window<Host>, words: &str| w.rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t == words)).map(|e| e.rect).unwrap();
        let (last, title) = (at(&w, "Last"), at(&w, "Pump 4"));
        assert!(last[1] > title[1] && last[1] - title[1] < TALLEST + 40.0, "{last:?} {title:?}");
    }

    #[test]
    fn times_and_initials_are_short() {
        let want = [(-5.0, "just now"), (44.0, "just now"), (50.0, "1 min ago"), (59.4 * 60.0, "59 min ago"), (7200.0, "2h ago"), (3.0 * 86400.0, "3d ago"), (60.0 * 86400.0, "2mo ago"), (800.0 * 86400.0, "2y ago")];
        for (s, w) in want {
            assert_eq!(ago(s), w, "{s}");
        }
        assert_eq!(["Sam Reed", "🦊 fox", "", "Anna Maria Lind"].map(initials), ["SR", "F", "", "AM"]);
    }

    #[test]
    fn a_history_pushed_before_it_is_drawn_gets_its_own_height() {
        let mut thread = CommentThreadState::new(ThreadAuthor::person("Sam Reed"), []);
        for i in 0..12 {
            thread.push(ThreadMessage::new(&format!("m{i}"), ThreadAuthor::person("Ada"), 0.0, "A line."));
        }
        assert_eq!(thread.held, None);
        let mut w = window(Host { thread, told: Vec::new() }, view, |s, now, tx| s.thread.poll(now, tx));
        w.wait(0.5);
        w.rt.update(|s, _| s.thread.push(ThreadMessage::new("last", ThreadAuthor::person("Ada"), 0.0, "Last.")));
        assert_eq!(w.rt.state.thread.held, Some(TALLEST), "then it is held at the height it had");
    }
}
