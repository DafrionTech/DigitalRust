//! Command palette: every page and action in one place, two keys away. ⌘K, or Ctrl K, opens it over
//! any page; some letters and Return do the rest. Each command shows its own keys, which work
//! without the palette too. A command that cannot be undone asks first.
//!
//! The list is rune-kit's `PopupList`, and the words are matched by rune-kit's search, so case and
//! accents do not matter.
//!
//! # What the host does
//!
//! - It gives the commands this person may use. The palette knows no permissions: what is not
//!   [`allowed`](Command::allowed) is neither listed nor reached by its keys, and an unknown
//!   permission counts as no. The server still checks each action.
//! - It calls [`CommandPaletteState::key`] from its window's `on_key` with the same commands, and does
//!   what [`Pressed::Run`] and [`CommandPalette::on_run`] name.

use super::icons::SEARCH;
use super::{Dialog, DialogState, Lens, glyph, kbd::Kbd, line, says, small, ui};
use crate::render::Skin;
use dionysus_theme::TYPE;
use rune::{AutoComplete, Chord, El, Icon, Key, KeyEvent, Mods, TextEdit, TextStyle, Transition, Tx, col, el, row, text};
use rune_kit::search::Fold;
use rune_kit::{PopupItem, PopupList, PopupRowMetrics, TextInput};
use std::rc::Rc;

/// The keys that open the palette and close it, as [`Kbd`] writes them.
pub const KEYS: &str = "mod k";

/// The question before a command that cannot be undone.
#[derive(Clone, Debug, PartialEq)]
struct Question {
    title: String,
    about: String,
    yes: String,
}

/// A page to go to or an action to do.
#[derive(Clone, Debug)]
pub struct Command {
    id: String,
    label: String,
    group: String,
    also: String,
    icon: Option<&'static Icon>,
    keys: String,
    chord: Option<Chord>,
    question: Option<Question>,
    allowed: bool,
}

impl Command {
    /// `id` is what the host knows it by, `label` what a person reads: "New invoice".
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Command {
        Command { id: id.into(), label: label.into(), group: String::new(), also: String::new(), icon: None, keys: String::new(), chord: None, question: None, allowed: true }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// A quiet word after the label for what it is or where it belongs: "Page", "Pumps".
    pub fn group(mut self, words: impl Into<String>) -> Self {
        self.group = words.into();
        self
    }

    /// Other words that find it, not shown: "bill receipt".
    pub fn also(mut self, words: impl Into<String>) -> Self {
        self.also = words.into();
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Its own keys, with spaces between them: "mod shift n", "n". They show beside it and work
    /// without the palette. Keys that cannot be read as a chord are left out, never shown in vain.
    pub fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = keys.into();
        self.chord = Chord::parse(&self.keys.split_whitespace().collect::<Vec<_>>().join("+")).ok();
        self
    }

    /// It cannot be undone, so it asks first, also when its own keys were pressed: a question, what
    /// is lost, and the words of the button that does it.
    pub fn asks(mut self, title: impl Into<String>, about: impl Into<String>, yes: impl Into<String>) -> Self {
        self.question = Some(Question { title: title.into(), about: about.into(), yes: yes.into() });
        self
    }

    /// Whether this person may use it. `None`, not known, counts as no.
    pub fn allowed(mut self, may: impl Into<Option<bool>>) -> Self {
        self.allowed = may.into() == Some(true);
        self
    }

    /// How well it answers `query`, 0 the best; `None` when it does not.
    fn rank(&self, query: &str) -> Option<u8> {
        let find = |text: &str, words: &str| Fold::default().find(text, words);
        // Whether `word` begins a word of the label.
        let begins = |word: &str| find(&self.label, word).iter().any(|r| self.label[..r.start].chars().next_back().is_none_or(|c| !c.is_alphanumeric()));
        if find(&self.label, query).first().is_some_and(|r| r.start == 0) {
            return Some(0);
        }
        if begins(query) {
            return Some(1);
        }
        let mut worst = 2;
        for word in query.split_whitespace() {
            worst = worst.max(match () {
                _ if begins(word) => 2,
                _ if !find(&self.label, word).is_empty() => 3,
                _ if !find(&self.group, word).is_empty() || !find(&self.also, word).is_empty() => 4,
                _ => return None,
            });
        }
        Some(worst)
    }
}

/// The commands that answer `query`, the best first; all of them, in the host's order, for none.
/// The first [`SHOWN`] can be reached; more letters bring the others up.
fn answers(commands: &[Command], query: &str) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..commands.len()).collect();
    }
    let mut hits: Vec<(u8, usize)> = commands.iter().enumerate().filter_map(|(i, c)| Some((c.rank(query)?, i))).collect();
    hits.sort_unstable();
    hits.into_iter().map(|(_, i)| i).collect()
}

/// What became of a key given to [`CommandPaletteState::key`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// It was not the palette's.
    No,
    /// The palette took it: it opened, closed or asks.
    Taken,
    /// It is the key of the command with this id: do it.
    Run(String),
}

/// Whether a palette is open and what is typed in it.
#[derive(Clone, Default)]
pub struct CommandPaletteState {
    open: bool,
    edit: TextEdit,
    /// The place in the answers the keys and the pointer are on.
    active: usize,
    /// The command that asks whether to do it.
    asked: Option<String>,
    question: DialogState,
}

impl CommandPaletteState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        *self = CommandPaletteState { open: true, ..CommandPaletteState::default() };
    }

    /// Open with `query` typed.
    pub fn open_with(&mut self, query: &str) {
        self.open();
        self.edit = TextEdit::new(query);
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// A key that nothing in the window took: [`KEYS`], and each command's own. While a dialog of the
    /// host is open, do not call it: a command would work behind it.
    pub fn key(&mut self, ev: &KeyEvent, commands: &[Command], tx: &mut Tx) -> Pressed {
        if opens(ev, tx) {
            // Held down, it neither flickers nor falls through to the host.
            if !tx.key_repeat() && !self.question.is_open() {
                if self.open { self.close() } else { self.open() }
            }
            return Pressed::Taken;
        }
        if self.open || self.question.is_open() || tx.key_repeat() {
            return Pressed::No;
        }
        match commands.iter().find(|c| c.allowed && c.chord.is_some_and(|chord| chord.matches_tx(ev, tx))) {
            Some(c) if self.asks(c) => Pressed::Taken,
            Some(c) => Pressed::Run(c.id.clone()),
            None => Pressed::No,
        }
    }

    /// Moves its question on.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.question.poll(now, tx)
    }

    /// Opens the question of `c`, if it has one.
    fn asks(&mut self, c: &Command) -> bool {
        if c.question.is_some() {
            self.asked = Some(c.id.clone());
            self.question.open();
        }
        c.question.is_some()
    }
}

/// Whether `ev` is [`KEYS`].
fn opens(ev: &KeyEvent, tx: &Tx) -> bool {
    Chord::parse("mod+k").is_ok_and(|c| c.matches_tx(ev, tx))
}

type Run<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The palette for a [`CommandPaletteState`]. `key` is unique in the window.
pub struct CommandPalette<'a, S> {
    key: String,
    state: &'a CommandPaletteState,
    at: Lens<S, CommandPaletteState>,
    commands: Vec<Command>,
    placeholder: String,
    on_run: Option<Run<S>>,
}

impl<'a, S: 'static> CommandPalette<'a, S> {
    /// `commands` is asked for only while the palette or its question shows.
    pub fn new(key: impl Into<String>, state: &'a CommandPaletteState, at: impl Fn(&mut S) -> &mut CommandPaletteState + 'static, commands: impl FnOnce() -> Vec<Command>) -> Self {
        let commands = if state.open || state.question.is_open() { commands() } else { Vec::new() };
        let commands = commands.into_iter().filter(|c| c.allowed).collect();
        CommandPalette { key: key.into(), state, at: Rc::new(at), commands, placeholder: "Find a page or an action".into(), on_run: None }
    }

    /// Shown while nothing is typed.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// A command was chosen, and confirmed if it asks: do it. The palette has closed by then.
    pub fn on_run(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_run = Some(Rc::new(f));
        self
    }

    /// Puts what is open into `layer`, which the host mounts over the window.
    pub fn build(mut self, k: &Skin, layer: &mut Vec<El>) {
        self.question(k, layer);
        if !self.state.open {
            return;
        }
        let fade = |e: El| {
            if k.motion.overlay > 0.0 { e.transition(Transition::opacity()).transition_motion(super::ease(k, 0.12), super::ease(k, 0.1)) } else { e.transition(Transition::none()) }
        };
        layer.push(fade(el().key(format!("{}-scrim", self.key)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(k.c.scrim).a11y_hidden()));
        let (escape, outside) = (self.at.clone(), self.at.clone());
        let whole = col().key(format!("{}-palette", self.key)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).role("dialog").label("Commands").items_center().px(16.0).pt(72.0).pb(16.0);
        let whole = whole.modal(false, move |s: &mut S| escape(s).close()).on_background_press(move |s: &mut S| outside(s).close());
        let panel = self.panel(k);
        layer.push(fade(whole).child(panel));
    }

    fn question(&self, k: &Skin, layer: &mut Vec<El>) {
        let c = self.state.asked.as_ref().and_then(|id| self.commands.iter().find(|c| c.id == *id));
        let Some((c, q)) = c.and_then(|c| Some((c, c.question.as_ref()?))) else { return };
        let (at, run, id) = (self.at.clone(), self.on_run.clone(), c.id.clone());
        Dialog::new(format!("{}-question", self.key), &self.state.question, move |s: &mut S| &mut at(s).question, q.title.clone())
            .description(q.about.clone())
            .confirm(q.yes.clone(), move |s, tx| {
                if let Some(f) = &run {
                    f(s, &id, tx);
                }
            })
            .danger()
            .build(k, layer);
    }

    fn panel(&mut self, k: &Skin) -> El {
        let commands = Rc::new(std::mem::take(&mut self.commands));
        let mut shown = answers(&commands, &self.state.edit.text);
        let found = shown.len();
        shown.truncate(SHOWN);
        let active = (!shown.is_empty()).then(|| self.state.active.min(shown.len() - 1));
        // Closes and does the command, or asks. Both ways in go by what is typed now, which can be
        // newer than what is drawn.
        let choose = {
            let (at, run) = (self.at.clone(), self.on_run.clone());
            Rc::new(move |s: &mut S, c: &Command, tx: &mut Tx| {
                at(s).close();
                if at(s).asks(c) {
                    return;
                }
                if let Some(f) = &run {
                    f(s, &c.id, tx);
                }
            })
        };
        let (edit, typed, keyed) = (self.at.clone(), self.at.clone(), self.at.clone());
        let (rows, enter) = (commands.clone(), choose.clone());
        let list_key = format!("{}-list", self.key);
        let input = TextInput::new(&self.state.edit)
            .plain()
            .label("Commands")
            .placeholder(self.placeholder.clone())
            .leading_icon(&SEARCH)
            .text_style(TextStyle::new(TYPE.body.size, 400.0).lh(22.0))
            .height(48.0)
            .width(None)
            .trailing(row().pr(8.0).child(Kbd::new("esc").medium().build(k)))
            .auto_complete(AutoComplete::List)
            .active_descendant(active.map(|i| format!("{list_key}-option-{}", commands[shown[i]].id)))
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, _| typed(s).active = 0)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                if ev.mods != Mods::default() {
                    return false;
                }
                let t = keyed(s);
                let now = answers(&rows, &t.edit.text);
                let last = now.len().min(SHOWN).saturating_sub(1);
                let at = t.active.min(last);
                match ev.key {
                    // Round the ends, as in a menu.
                    Key::Down => t.active = if at == last { 0 } else { at + 1 },
                    Key::Up => t.active = at.checked_sub(1).unwrap_or(last),
                    Key::PageDown => t.active = (at + PAGE).min(last),
                    Key::PageUp => t.active = at.saturating_sub(PAGE),
                    Key::Enter if tx.key_repeat() => {}
                    Key::Enter => {
                        if let Some(&i) = now.get(at) {
                            enter(s, &rows[i], tx);
                        }
                    }
                    _ => return false,
                }
                true
            })
            .build(&k.kit)
            .autofocus();

        let mut kit = k.kit.clone();
        kit.metrics.popup_row = Some(PopupRowMetrics { height: ROW, radius: (k.geometry.radius - 2.0).max(4.0) });
        kit.c.hover = k.selection;
        // One without an icon keeps its place, so that the names stand in one line.
        let icons = commands.iter().any(|c| c.icon.is_some());
        let items = shown.iter().enumerate().map(|(n, &i)| {
            let c = &commands[i];
            let ink = if active == Some(n) { k.accent } else { k.c.text_strong };
            let group = (!c.group.is_empty()).then(|| text(c.group.clone()).key("group").font(small(400.0)).color(k.c.text_weak).truncate().shrink());
            let words = row()
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(text(c.label.clone()).key("label").font(ui(500.0)).color(ink).truncate().help_when_truncated(c.label.clone()).shrink().min_w(0.0))
                .children(group);
            let item = PopupItem::new(c.id.clone(), c.label.clone()).label_with(words);
            let item = match c.icon {
                Some(i) => item.leading(glyph(i, 16.0, if active == Some(n) { k.accent } else { k.c.text_weak })),
                None if icons => item.leading(el().size(16.0, 16.0)),
                None => item,
            };
            if c.chord.is_some() { item.trailing(Kbd::new(c.keys.clone()).medium().build(k)) } else { item }
        });
        let (over, rows) = (self.at.clone(), commands.clone());
        let list = PopupList::new(list_key, "")
            .label("Commands")
            .max_height(ROW * 9.0)
            .empty_message(format!("Nothing here is called “{}”.", self.state.edit.text.trim()))
            .items(items.collect::<Vec<_>>())
            .active(active)
            .on_active(move |s: &mut S, i| over(s).active = i)
            .on_choose(move |s: &mut S, id, tx| {
                if let Some(c) = rows.iter().find(|c| c.id == id) {
                    choose(s, c, tx);
                }
            })
            .build_list(&kit);
        let count = match found {
            0 => "No results".to_owned(),
            1 => "1 result".to_owned(),
            n => format!("{n} results"),
        };
        let more = (found > SHOWN)
            .then(|| text(format!("{} more. Type on to find them.", super::grouped((found - SHOWN) as u64))).key("more").font(small(400.0)).color(k.c.text_weak).px(8.0).pt(8.0).pb(4.0));
        let radius = k.geometry.dialog_radius;
        let e = col().key("panel").w_full().max_w(560.0).shrink().min_h(0.0).radius(radius).clip_rounded(radius).fill(k.surface).border(1.0, k.divider);
        k.elevate(e, &k.elevation.overlay).child(input).child(line(k)).child(col().key("answers").w_full().shrink().min_h(0.0).padding(6.0).child(list).children(more)).child(says(count))
    }
}

/// A row's height, and how many Page Up and Page Down go over.
const ROW: f32 = 36.0;
const PAGE: usize = 8;
/// How many answers are listed, so that a letter is answered at once however many commands there are.
const SHOWN: usize = 50;

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        palette: CommandPaletteState,
        many: usize,
        name: TextEdit,
        ran: Vec<String>,
    }

    fn commands(many: usize) -> Vec<Command> {
        let mut all = vec![
            Command::new("teammate", "Invite a teammate").group("Action").keys("i"),
            Command::new("1042", "Invoice 1042").group("Page"),
            Command::new("new", "New invoice").group("Action").keys("mod shift n").also("bill"),
            Command::new("cafe", "Café orders").group("Page"),
            Command::new("wipe", "Delete invoice 1042").keys("mod backspace").asks("Delete invoice 1042?", "It cannot be brought back.", "Delete the invoice"),
            Command::new("payroll", "Payroll").keys("p").allowed(false),
            Command::new("audit", "Audit log").keys("a").allowed(None),
        ];
        all.extend((0..many).map(|i| Command::new(format!("p{i}"), format!("Pump {i} in hall {}", i % 7)).group("Page")));
        all
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let many = s.many;
        CommandPalette::new("commands", &s.palette, |s: &mut Host| &mut s.palette, || commands(many)).on_run(|s, id, _| s.ran.push(id.into())).build(k, &mut layer);
        let name = TextInput::new(&s.name).label("Name").on_edit(|s: &mut Host| &mut s.name).build(k);
        rune_kit::root(col().child(super::super::small_button(k, "Start", None, super::super::Weight::Secondary).on_press(|_: &mut Host| {})).child(name), layer)
    }

    fn open(host: Host) -> Window<Host> {
        let mut w = window(host, view, |s, now, tx| s.palette.poll(now, tx));
        w.rt.on_key = Some(|s, ev, tx| match s.palette.key(ev, &commands(s.many), tx) {
            Pressed::No => false,
            Pressed::Taken => true,
            Pressed::Run(id) => {
                s.ran.push(id);
                true
            }
        });
        w
    }

    fn chord(w: &mut Window<Host>, key: Key, shift: bool) {
        w.rt.key(KeyEvent { key, mods: Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), shift, ..Mods::default() } });
        w.wait(0.3);
    }

    fn typed(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
        }
    }

    fn options(w: &Window<Host>) -> Vec<String> {
        w.rt.elements().into_iter().filter(|e| e.role == "option" && !e.exiting).filter_map(|e| e.label).collect()
    }

    /// "Three letters, Enter, done", and the card's own test: a whole task without the mouse.
    #[test]
    fn two_keys_three_letters_and_return_do_it_from_anywhere() {
        let mut w = open(Host::default());
        w.tab_to("Name");
        typed(&mut w, "Ada");
        chord(&mut w, Key::Command('k'), false);
        assert_eq!(w.focused(), "Commands", "{:?}", w.read());
        typed(&mut w, "inv");
        w.wait(0.2);
        assert_eq!(options(&w), ["Invite a teammate", "Invoice 1042", "New invoice", "Delete invoice 1042"]);
        w.key(Key::Down);
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!((w.rt.state.ran.as_slice(), w.rt.state.palette.is_open()), (["1042".to_owned()].as_slice(), false));
        assert_eq!((w.focused().as_str(), w.rt.state.name.text.as_str()), ("Name", "Ada"), "the focus is back where it was");
    }

    #[test]
    fn the_keys_close_it_too_and_so_do_escape_and_a_press_outside() {
        let mut w = open(Host::default());
        chord(&mut w, Key::Command('k'), false);
        assert!(w.rt.state.palette.is_open(), "with nothing focused");
        typed(&mut w, "zzz");
        w.wait(0.2);
        assert!(w.shows("Nothing here is called “zzz”.") && w.shows("No results"), "{:?} {:?}", w.read(), w.drawn());
        w.key(Key::Enter);
        assert!(w.rt.state.palette.is_open() && w.rt.state.ran.is_empty());
        chord(&mut w, Key::Command('k'), false);
        assert!(!w.rt.state.palette.is_open());
        chord(&mut w, Key::Command('k'), false);
        assert_eq!(w.rt.state.palette.edit.text, "", "it opens empty");
        w.key(Key::Escape);
        assert!(!w.rt.state.palette.is_open());
        chord(&mut w, Key::Command('k'), false);
        w.rt.pointer_move(10.0, 690.0);
        w.rt.pointer_down(10.0, 690.0);
        w.rt.pointer_up(10.0, 690.0);
        w.rt.frame(0.0);
        assert!(!w.rt.state.palette.is_open());
    }

    #[test]
    fn return_goes_by_what_is_typed_and_not_by_what_is_drawn() {
        let mut w = open(Host::default());
        chord(&mut w, Key::Command('k'), false);
        // No frame between the keys.
        for key in [Key::Text("c".into()), Key::Text("a".into()), Key::Text("f".into()), Key::Text("e".into()), Key::Enter] {
            w.rt.key(KeyEvent { key, mods: Mods::default() });
        }
        w.wait(0.2);
        assert_eq!(w.rt.state.ran, ["cafe"], "found without its accent");
    }

    #[test]
    fn a_resting_pointer_does_not_take_the_place_of_the_best_answer() {
        let mut w = open(Host::default());
        w.rt.pointer_move(260.0, 200.0);
        chord(&mut w, Key::Command('k'), false);
        typed(&mut w, "inv");
        w.wait(0.3);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.ran, ["teammate"]);
    }

    #[test]
    fn the_pointer_chooses() {
        let mut w = open(Host::default());
        chord(&mut w, Key::Command('k'), false);
        w.press("Café orders");
        w.wait(0.3);
        assert_eq!((w.rt.state.ran.as_slice(), w.rt.state.palette.is_open()), (["cafe".to_owned()].as_slice(), false));
    }

    #[test]
    fn what_is_not_allowed_or_not_known_is_nowhere() {
        let mut w = open(Host::default());
        w.key(Key::Text("p".into()));
        w.key(Key::Text("a".into()));
        assert!(w.rt.state.ran.is_empty(), "nor by its keys");
        chord(&mut w, Key::Command('k'), false);
        assert!(!w.shows("Payroll") && !w.shows("Audit log"), "{:?}", options(&w));
        typed(&mut w, "pay");
        w.wait(0.2);
        assert!(options(&w).is_empty());
    }

    #[test]
    fn a_command_shows_its_keys_and_they_work_without_the_palette() {
        let mut w = open(Host::default());
        w.key(Key::Text("i".into()));
        chord(&mut w, Key::Command('n'), true);
        assert_eq!(w.rt.state.ran, ["teammate", "new"]);
        w.tab_to("Name");
        w.key(Key::Text("i".into()));
        assert_eq!((w.rt.state.ran.len(), w.rt.state.name.text.as_str()), (2, "i"), "a text field keeps its letters");
        chord(&mut w, Key::Command('k'), false);
        assert!(w.drawn().iter().any(|t| t == "I") && w.drawn().iter().any(|t| t == "N"), "{:?}", w.drawn());
        assert!(Command::new("x", "X").keys("mod nonsense").chord.is_none());
    }

    #[test]
    fn what_cannot_be_undone_asks_first_either_way() {
        let mut w = open(Host::default());
        w.tab_to("Start");
        chord(&mut w, Key::Command('k'), false);
        typed(&mut w, "delete");
        w.key(Key::Enter);
        w.wait(0.5);
        assert!(w.rt.state.ran.is_empty() && w.shows("Delete invoice 1042?"), "{:?}", w.read());
        assert_eq!(w.focused(), "Cancel", "the safe answer has the focus");
        w.key(Key::Enter);
        w.wait(0.5);
        assert_eq!((w.rt.state.ran.len(), w.focused().as_str()), (0, "Start"));
        chord(&mut w, Key::Backspace, false);
        assert!(w.rt.state.ran.is_empty() && w.shows("Delete invoice 1042?"), "{:?}", w.read());
        w.press("Delete the invoice");
        w.wait(0.5);
        assert_eq!(w.rt.state.ran, ["wipe"]);
    }

    /// Results come in 0.1 seconds: a letter in five thousand commands is found, laid out and drawn.
    /// A build without optimisation on a busy machine gets three times as long.
    #[test]
    fn five_thousand_commands_answer_in_a_tenth_of_a_second() {
        let mut w = open(Host { many: 5000, ..Host::default() });
        chord(&mut w, Key::Command('k'), false);
        let mut slowest = std::time::Duration::ZERO;
        for c in "pump 49".chars() {
            let from = std::time::Instant::now();
            w.key(Key::Text(c.to_string()));
            slowest = slowest.max(from.elapsed());
        }
        println!("slowest letter: {slowest:?}");
        assert_eq!(options(&w)[0], "Pump 49 in hall 0");
        assert!(w.shows("results") && !w.shows("5,005"));
        assert!(slowest.as_millis() < if cfg!(debug_assertions) { 300 } else { 100 }, "{slowest:?}");
    }
}
