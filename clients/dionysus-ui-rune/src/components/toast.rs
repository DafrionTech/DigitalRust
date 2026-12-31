//! Toast: one line at the foot of the window about what was just done, with a way to take it back.
//! Delete and archive do their work at once and offer Undo for five seconds, instead of asking first.
//!
//! rune-kit's `ToastStack` keeps the toasts and their time, which stands still while the pointer or
//! the keyboard's focus is on them. Its `Toast` has a fixed width, its actions on a row of their own
//! and no sign of the time that is left, so the line is drawn here.
//!
//! # What the host does
//!
//! A toast only tells and asks; the data is the host's.
//!
//! 1. **Delete:** hide the item and mark it deleted, with the time, and show [`Toast::undo`]. Remove
//!    nothing: not the item, not its files, not its links.
//! 2. **Undo:** take the mark away. As nothing was removed, all of it is back, attachments too.
//! 3. **The toast goes:** do nothing. It is a shortcut, not the last chance.
//! 4. **Later:** erase what has been marked for [`ERASE_AFTER_DAYS`] days, where the data is kept.
//!
//! What cannot be taken back still asks first: [`Dialog::confirm`](super::Dialog::confirm) with
//! [`danger`](super::Dialog::danger), and no toast.

use super::icons::icon;
use super::{Lens, glyph, icon_button, icons, kbd::Kbd, pressable, small, ui};
use crate::render::Skin;
use rune::{Chord, Curve, Easing, Edge, El, Icon, KeyEvent, LiveRegion, Transition, Tx, col, el, row, text};
use rune_kit::toast_stack::GAP;
use rune_kit::{ToastEffect, ToastEvent, ToastStack, ToastTimer};
use std::rc::Rc;

icon!(CLOSE, r#"<path d="m4 4 8 8M12 4l-8 8"/>"#);

/// How long a toast shows, and so how long Undo is offered, in seconds.
pub const SECONDS: f64 = 5.0;
/// How long the host keeps what is marked deleted before it erases it.
pub const ERASE_AFTER_DAYS: u32 = 30;
/// At most this many show; the oldest goes when another comes.
const MOST: usize = 5;
/// The bar of the time left moves on this often, in seconds.
const STEP: f64 = 0.25;

/// One toast.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    id: String,
    words: String,
    detail: String,
    action: Option<String>,
    undo: bool,
    failed: bool,
    seconds: Option<f64>,
}

impl Toast {
    /// Says one thing for [`SECONDS`]. `id` is what the host knows it by; one with the same id takes
    /// its place.
    pub fn new(id: impl Into<String>, words: impl Into<String>) -> Toast {
        Toast { id: id.into(), words: words.into(), detail: String::new(), action: None, undo: false, failed: false, seconds: Some(SECONDS) }
    }

    /// Says what was done ("Report deleted") with Undo beside it.
    pub fn undo(id: impl Into<String>, words: impl Into<String>) -> Toast {
        Toast { undo: true, ..Toast::new(id, words).action("Undo") }
    }

    /// Says what went wrong, in the colour of a failure, and stays until it is closed.
    pub fn failed(id: impl Into<String>, words: impl Into<String>) -> Toast {
        Toast { failed: true, seconds: None, ..Toast::new(id, words) }
    }

    /// A quiet second line.
    pub fn detail(mut self, words: impl Into<String>) -> Self {
        self.detail = words.into();
        self
    }

    /// A button beside the words ("Try again"); it closes the toast.
    pub fn action(mut self, words: impl Into<String>) -> Self {
        self.action = Some(words.into());
        self
    }

    /// Stays until it is closed.
    pub fn stays(mut self) -> Self {
        self.seconds = None;
        self
    }
}

/// The toasts that show. The host keeps it, polls it and shows toasts with it.
#[derive(Clone, Debug, Default)]
pub struct ToastsState {
    stack: ToastStack<Toast>,
    now: f64,
    /// The pointer is on them, and the focus is.
    held: [bool; 2],
}

impl ToastsState {
    pub fn show(&mut self, toast: Toast, tx: &mut Tx) {
        let (key, secs) = (toast.id.clone(), toast.seconds);
        self.step(ToastEvent::Shown { key, options: toast, secs, now: tx.clock() }, tx);
        while self.stack.entries().len() > MOST {
            let oldest = self.stack.entries()[0].id;
            self.step(ToastEvent::Dismissed { id: Some(oldest), now: tx.clock() }, tx);
        }
    }

    /// Takes the toast `id` away; whether it was there.
    pub fn dismiss(&mut self, id: &str, tx: &mut Tx) -> bool {
        let Some(entry) = self.stack.entries().iter().find(|e| e.options.id == id).map(|e| e.id) else { return false };
        self.step(ToastEvent::Dismissed { id: Some(entry), now: tx.clock() }, tx);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.stack.entries().is_empty()
    }

    /// Ctrl Z, or ⌘ Z on a Mac: the id of the newest thing that can still be undone, whose toast
    /// goes, for the host to take back as [`Toasts::on_action`] does. Call it from the window's
    /// `on_key`; a text field keeps the keys for its own undo, so move the focus from a deleted
    /// row to its neighbour.
    pub fn undo_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> Option<String> {
        if tx.key_repeat() || !Chord::parse(UNDO).is_ok_and(|c| c.matches_tx(ev, tx)) {
            return None;
        }
        let id = self.stack.entries().iter().rfind(|e| e.options.undo)?.options.id.clone();
        self.dismiss(&id, tx).then_some(id)
    }

    /// Closes the toasts whose time is up.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.is_empty() {
            return false;
        }
        let (count, left) = (self.stack.entries().len(), self.now);
        self.step(ToastEvent::Tick { now }, tx);
        let runs = self.stack.next_due().is_some();
        if runs && now - left >= STEP - 1e-3 {
            self.now = now;
            tx.wake_at(now + STEP);
        } else if runs {
            tx.wake_at(left + STEP);
        }
        self.now == now || count != self.stack.entries().len()
    }

    fn step(&mut self, event: ToastEvent<Toast>, tx: &mut Tx) {
        self.now = if matches!(event, ToastEvent::Tick { .. }) { self.now } else { tx.clock() };
        let mut effects = self.stack.step(event);
        if self.is_empty() {
            self.held = [false; 2];
        }
        // The stack lets go when one is left, though the pointer may still be on that one.
        if self.held.contains(&true) && !self.stack.stack().expanded() {
            effects = self.stack.step(ToastEvent::PointerOver { now: tx.clock() });
        }
        for e in effects {
            if let ToastEffect::WakeAt(due) = e {
                tx.wake_at(due);
            }
        }
    }

    fn hold(&mut self, by: usize, on: bool, tx: &mut Tx) {
        self.held[by] = on;
        let now = tx.clock();
        self.step(if self.held.contains(&true) { ToastEvent::PointerOver { now } } else { ToastEvent::PointerLeft { now } }, tx);
    }
}

/// The keys that undo.
const UNDO: &str = "mod+z";

type Act<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The place at the window's foot where the toasts of a [`ToastsState`] show, the newest last.
pub struct Toasts<'a, S> {
    key: String,
    state: &'a ToastsState,
    at: Lens<S, ToastsState>,
    on_action: Option<Act<S>>,
    keys: bool,
}

impl<'a, S: 'static> Toasts<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a ToastsState, at: impl Fn(&mut S) -> &mut ToastsState + 'static) -> Self {
        Toasts { key: key.into(), state, at: Rc::new(at), on_action: None, keys: false }
    }

    /// The button of the toast with this id was pressed: take back what it said, or do what its
    /// button says. The toast has gone by then.
    pub fn on_action(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    /// Shows the undo keys beside Undo, for a host that calls [`ToastsState::undo_key`].
    pub fn with_keys(mut self) -> Self {
        self.keys = true;
        self
    }

    /// Puts the place into `layer`, which the host mounts over the window. Build it last, so that
    /// nothing covers it.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) {
        let entries = self.state.stack.entries();
        let newest = entries.iter().rfind(|e| e.options.undo).map(|e| e.id);
        let toasts = entries.iter().enumerate().map(|(i, e)| {
            let left = match e.timer {
                ToastTimer::Forever => None,
                ToastTimer::Running { due } => Some(due - self.state.now),
                ToastTimer::Paused { left } => Some(left),
            };
            // The keyboard goes on at a neighbour when this one goes.
            let next = entries.get(i + 1).or(i.checked_sub(1).map(|i| &entries[i])).map(|e| self.button(&e.options.id));
            self.toast(k, &e.options, left, self.keys && newest == Some(e.id), next)
        });
        let (over, within) = (self.at.clone(), self.at.clone());
        let list = col()
            .key("list")
            .w_full()
            .max_w(400.0)
            .gap(GAP)
            .children(toasts)
            .on_hover_change(move |s: &mut S, on, tx| over(s).hold(0, on, tx))
            .on_focus_within_change(move |s: &mut S, on, tx| within(s).hold(1, on, tx));
        layer.push(row().key(self.key).role("region").label("Notifications").pin(Some(0.0), None, Some(0.0), Some(0.0)).justify_end().px(16.0).pb(24.0).child(list));
    }

    /// The key of the button of toast `id`.
    fn button(&self, id: &str) -> String {
        format!("{}-{id}-button", self.key)
    }

    fn toast(&self, k: &Skin, t: &Toast, left: Option<f64>, keys: bool, next: Option<String>) -> El {
        let gone = |f: Option<Act<S>>| {
            let (at, id, next) = (self.at.clone(), t.id.clone(), next.clone());
            move |s: &mut S, tx: &mut Tx| {
                // A second press on a toast that is leaving does nothing.
                if !at(s).dismiss(&id, tx) {
                    return;
                }
                if let Some(next) = next.clone().filter(|_| tx.by_keys()) {
                    tx.focus(next, true);
                }
                if let Some(f) = &f {
                    f(s, &id, tx);
                }
            }
        };
        let detail = (!t.detail.is_empty()).then(|| text(t.detail.clone()).key("detail").font(small(400.0)).color(k.c.text_weak).wrap().wrap_anywhere());
        let words = col()
            .key("words")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .py(4.0)
            .gap(2.0)
            .a11y_hidden()
            .child(text(t.words.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere())
            .children(detail);
        let mark = t.failed.then(|| el().key("mark").h(28.0).center().child(glyph(&icons::FAILED, 16.0, k.c.danger.fg)));
        let radius = (k.geometry.radius - 2.0).max(4.0);
        let action = t.action.as_ref().map(|a| {
            let hint = keys.then(|| Kbd::new(UNDO.replace('+', " ")).build(k).a11y_hidden());
            let b = pressable(row().key(self.button(&t.id)).h(28.0).px(10.0).gap(6.0).center().radius(radius).press_scale(0.97), k, a.clone()).description(t.words.clone());
            let b = if keys { b.shortcut_hint(if cfg!(target_os = "macos") { "⌘Z" } else { "Ctrl+Z" }) } else { b };
            b.child(text(a.clone()).font(ui(600.0)).color(k.link).a11y_hidden()).children(hint).on_press_tx(gone(self.on_action.clone()))
        });
        let close = t.seconds.is_none().then(|| {
            let b = icon_button(k, &CLOSE, &format!("Close: {}", t.words), 28.0);
            // Without an action the close button is the one the keyboard goes to.
            if t.action.is_none() { b.key(self.button(&t.id)) } else { b.key("close") }.on_press_tx(gone(None))
        });
        let bar = left.zip(t.seconds).map(|(left, all)| {
            let share = (left / all).clamp(0.0, 1.0) as f32;
            let glide = if k.motion.continuous { Curve::tween(STEP as f32, Easing::LINEAR).into() } else { rune::Anim::INSTANT };
            row().key("time").pin(Some(0.0), None, Some(0.0), Some(0.0)).h(2.0).fill(k.divider).a11y_hidden().child(el().key("left").h_full().w_frac(share).fill(k.accent).frame_motion(glide))
        });
        let line = row().key("line").w_full().pl(14.0).pr(8.0).py(8.0).gap(8.0).items_start().children(mark).child(words).children(action).children(close);
        let card = col().key(t.id.clone()).w_full().radius(k.geometry.card_radius).clip_rounded(k.geometry.card_radius).fill(k.raised).border(1.0, if t.failed { k.c.danger.fg } else { k.divider });
        let card =
            k.elevate(card, &k.elevation.floating).role("status").live_region(if t.failed { LiveRegion::Assertive } else { LiveRegion::Polite }).label(t.words.clone()).description(t.detail.clone());
        let travel = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::move_edge(Edge::Bottom).combined(Transition::opacity()), Transition::opacity()) } else { Transition::none() };
        card.transition(travel).transition_motion(super::ease(k, 0.3), super::ease(k, 0.16)).motion(super::glide(k)).child(line).children(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key, Mods};

    /// A report with a file in it, as a host keeps it.
    #[derive(Clone, Debug, PartialEq)]
    struct Report {
        name: &'static str,
        files: Vec<&'static str>,
        deleted: Option<f64>,
    }

    struct Host {
        reports: Vec<Report>,
        toasts: ToastsState,
        edit: rune::TextEdit,
    }

    impl Host {
        fn delete(&mut self, name: &str, tx: &mut Tx) {
            self.reports.iter_mut().find(|r| r.name == name).unwrap().deleted = Some(tx.clock());
            self.toasts.show(Toast::undo(name, format!("{name} deleted")), tx);
        }

        fn restore(&mut self, name: &str) {
            self.reports.iter_mut().find(|r| r.name == name).unwrap().deleted = None;
        }
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let rows = s.reports.iter().filter(|r| r.deleted.is_none()).map(|r| {
            let name = r.name;
            row()
                .key(name)
                .child(text(format!("{name}, {} files", r.files.len())))
                .child(pressable(el().size(28.0, 28.0), k, format!("Delete {name}")).on_press_tx(move |s: &mut Host, tx| s.delete(name, tx)))
        });
        let field = rune_kit::TextInput::new(&s.edit).label("Search").on_edit(|s: &mut Host| &mut s.edit).build(k);
        Toasts::new("toasts", &s.toasts, |s: &mut Host| &mut s.toasts).on_action(|s, id, _| s.restore(id)).with_keys().build(k, &mut layer);
        rune_kit::root(col().w_full().child(field).children(rows), layer)
    }

    fn open() -> Window<Host> {
        let report = |name, files: &[&'static str]| Report { name, files: files.to_vec(), deleted: None };
        let host = Host {
            reports: vec![report("Seal check", &["photo.png", "log.csv"]), report("Flow test", &[]), report("Oil change", &[])],
            toasts: ToastsState::default(),
            edit: rune::TextEdit::default(),
        };
        let mut w = window(host, view, |s, now, tx| s.toasts.poll(now, tx));
        w.rt.on_key = Some(|s, ev, tx| s.toasts.undo_key(ev, tx).map(|id| s.restore(&id)).is_some());
        w
    }

    fn undo_keys(w: &mut Window<Host>) {
        w.rt.key(KeyEvent { key: Key::Command('z'), mods: Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..Mods::default() } });
        w.wait(0.5);
    }

    /// The card's own test: "Delete something with a file in it, then undo. All back?"
    #[test]
    fn a_delete_is_done_at_once_and_undo_brings_all_of_it_back() {
        let mut w = open();
        let before = w.rt.state.reports.clone();
        w.press("Delete Seal check");
        w.wait(0.5);
        assert!(!w.shows("Seal check, 2 files") && w.shows("Status Seal check deleted"), "{:?}", w.read());
        w.press("Undo");
        w.wait(0.5);
        assert!(w.shows("Seal check, 2 files") && !w.shows("deleted"), "{:?}", w.read());
        assert_eq!(w.rt.state.reports, before);
    }

    #[test]
    fn undo_is_offered_for_five_seconds_and_nothing_happens_after() {
        let mut w = open();
        w.press("Delete Seal check");
        w.rt.pointer_move(5.0, 300.0);
        w.wait(4.9);
        assert!(w.shows("Undo"));
        w.wait(0.7);
        assert!(!w.shows("Undo") && w.rt.state.toasts.is_empty(), "{:?}", w.read());
        assert_eq!(w.rt.state.reports[0].files.len(), 2, "hidden, not erased");
    }

    #[test]
    fn the_time_stands_still_under_the_pointer_and_the_focus() {
        let mut w = open();
        w.press("Delete Seal check");
        w.wait(1.0);
        let r = w.rt.elements().into_iter().rfind(|e| e.label.as_deref() == Some("Undo")).unwrap().rect;
        w.rt.pointer_move(r[0] + 4.0, r[1] + 4.0);
        w.wait(8.0);
        assert!(w.shows("Undo"), "under the pointer");
        w.rt.pointer_move(5.0, 300.0);
        w.wait(1.0);
        w.tab_to("Undo");
        w.wait(8.0);
        assert!(w.shows("Undo"), "with the focus on it");
        w.tab_to("Search");
        w.wait(3.5);
        assert!(!w.shows("Undo"), "the rest of its time ran");
    }

    #[test]
    fn each_delete_has_its_own_undo_and_the_keys_take_the_newest() {
        let mut w = open();
        for name in ["Seal check", "Flow test", "Oil change"] {
            w.press(&format!("Delete {name}"));
        }
        // The button went with its row, and the focus to the field.
        w.rt.update(|_, tx| tx.blur());
        w.wait(0.5);
        undo_keys(&mut w);
        assert!(w.shows("Oil change, 0 files") && !w.shows("Flow test, 0 files"), "{:?}", w.read());
        w.tab_to("Undo");
        w.key(Key::Enter);
        w.wait(0.5);
        assert!(w.shows("Seal check, 2 files") && !w.shows("Flow test, 0 files"), "{:?}", w.read());
        assert_eq!(w.focused(), "Undo", "the focus goes on to the next toast");
        w.key(Key::Enter);
        w.wait(0.5);
        undo_keys(&mut w);
        assert!(w.rt.state.reports.iter().all(|r| r.deleted.is_none()));
    }

    #[test]
    fn the_keys_in_a_text_field_undo_its_typing() {
        let mut w = open();
        w.press("Delete Seal check");
        w.tab_to("Search");
        w.key(Key::Text("a".into()));
        undo_keys(&mut w);
        assert_eq!((w.rt.state.edit.text.as_str(), w.rt.state.reports[0].deleted.is_some()), ("", true));
    }

    #[test]
    fn a_failure_stays_until_it_is_closed_and_the_oldest_makes_room() {
        let mut w = open();
        w.rt.update(|s, tx| s.toasts.show(Toast::failed("save", "The plan was not saved").detail("The server did not answer."), tx));
        w.wait(20.0);
        assert!(w.shows("The plan was not saved"));
        w.press("Close: The plan was not saved");
        w.wait(0.5);
        assert!(w.rt.state.toasts.is_empty());
        w.rt.update(|s, tx| (0..9).for_each(|i| s.toasts.show(Toast::new(format!("t{i}"), format!("Told {i}")), tx)));
        w.wait(0.5);
        assert!(!w.shows("Told 3") && w.shows("Told 4") && w.shows("Told 8"), "{:?}", w.read());
        w.rt.update(|s, tx| s.toasts.show(Toast::new("t8", "Told again"), tx));
        w.wait(0.5);
        assert!(!w.shows("Told 8") && w.shows("Told again") && w.shows("Told 4"), "one with the same id takes its place");
    }

    /// The link colour of Undo keeps the theme's contrast floor on the toast's ground.
    #[test]
    fn undo_is_readable_in_every_theme() {
        for look in dionysus_theme::Look::all() {
            let p = look.palette();
            let ratio = dionysus_theme::contrast(p.link, p.raised);
            assert!(ratio >= look.theme.floors().text, "{}: {ratio:.2}", look.name());
        }
    }
}
