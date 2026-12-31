//! Time picker: a time of day, in a [`FormField`] that can be typed into ("9", "930", "9:30 pm",
//! "21.30") or opened for a list of times every few minutes. The list follows what is typed. Anything
//! that is no time puts the last good one back.

use super::form_field::FormField;
use super::icons::icon;
use super::otp_input::digit;
use super::{Lens, Size, chevron, figures, pressable, tick, ui};
use crate::render::Skin;
use rune::{Align, AutoComplete, El, Icon, Key, KeyEvent, Side, TextEdit, Tx, el, text};
use rune_kit::{PopupItem, PopupList, PopupRowMetrics, TextInput};
use std::rc::Rc;

icon!(CLOCK, "1.2", r#"<circle cx="8" cy="8" r="6.3"/><path d="M8 5v3l1.5 1.5"/>"#);

/// A time of day, to the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(u16);

/// The minutes of a day.
const DAY: u16 = 24 * 60;

impl Time {
    /// `hour` from 0 to 23 and `minute` from 0 to 59, else none.
    pub fn new(hour: u16, minute: u16) -> Option<Time> {
        (hour < 24 && minute < 60).then_some(Time(hour * 60 + minute))
    }

    pub fn hour(self) -> u16 {
        self.0 / 60
    }

    pub fn minute(self) -> u16 {
        self.0 % 60
    }

    /// "9:30 PM" on a clock of twelve hours, else "21:30".
    pub fn words(self, twelve: bool) -> String {
        if !twelve {
            return self.to_string();
        }
        format!("{}:{:02} {}", (self.hour() + 11) % 12 + 1, self.minute(), if self.hour() < 12 { "AM" } else { "PM" })
    }

    /// What people type: "9", "930", "9:30", "09.30", "9h30", "9:30 pm", "9p", "2130". Without "am" or
    /// "pm" the hour is one of 24.
    pub fn read(typed: &str) -> Option<Time> {
        let t: String = typed.trim().chars().filter_map(digit).flat_map(char::to_lowercase).collect();
        let (first, last) = (t.find(|c: char| c.is_ascii_digit())?, t.rfind(|c: char| c.is_ascii_digit())?);
        let (before, number, after) = (plain(&t[..first]), &t[first..=last], plain(&t[last + 1..]));
        let (hour, minute) = match number.split_once([':', '.', 'h']) {
            Some((h, m)) => (h.trim(), m.trim()),
            None if number.len() > 2 && number.is_ascii() => number.split_at(number.len() - 2),
            None => (number, "00"),
        };
        let part = |p: &str, longest| ((1..=longest).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u16>().ok()).flatten();
        let (hour, minute) = (part(hour, 2)?, part(minute, 2).filter(|_| minute.len() == 2)?);
        let hour = match (before.as_str(), after.as_str()) {
            ("", "") if (hour, minute) == (24, 0) => 0,
            ("", "") => hour,
            ("", "a" | "am") | ("a" | "am", "") if (1..=12).contains(&hour) => hour % 12,
            ("", "p" | "pm") | ("p" | "pm", "") if (1..=12).contains(&hour) => hour % 12 + 12,
            _ => return None,
        };
        Time::new(hour, minute)
    }
}

impl std::fmt::Display for Time {
    /// "21:30", as a time is stored.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour(), self.minute())
    }
}

/// Small letters without points and spaces: "p.m." is "pm".
fn plain(words: &str) -> String {
    words.chars().filter(|c| *c != '.' && !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// The time a [`TimePicker`] has chosen, what is typed, and its open list.
#[derive(Clone, Default)]
pub struct TimePickerState {
    chosen: Option<Time>,
    twelve: bool,
    edit: TextEdit,
    typing: bool,
    open: bool,
    active: Option<usize>,
    /// The keys or the pointer went to the active time, so Return takes it and not what is typed.
    moved: bool,
    width: f32,
}

impl TimePickerState {
    pub fn new(chosen: Option<Time>) -> TimePickerState {
        let mut s = TimePickerState::default();
        s.choose(chosen);
        s
    }

    /// Times read "9:30 PM", not "21:30".
    pub fn twelve_hours(mut self) -> Self {
        self.twelve = true;
        self.choose(self.chosen);
        self
    }

    pub fn chosen(&self) -> Option<Time> {
        self.chosen
    }

    /// Another time, set by the host.
    pub fn choose(&mut self, time: Option<Time>) {
        self.chosen = time;
        self.typing = false;
        self.edit.replace_text(time.map(|t| t.words(self.twelve)).unwrap_or_default());
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn show(&mut self, times: &Times) {
        let near = self.chosen.unwrap_or(times.now);
        self.active = times.nearest(near);
        (self.open, self.moved) = (self.active.is_some(), false);
    }

    /// Takes `time` if it is another; whether it was.
    fn take(&mut self, time: Option<Time>) -> bool {
        let changed = self.chosen != time;
        self.choose(time);
        changed
    }

    /// Takes what is typed: a time in reach, nothing for an empty field, else the last time again.
    fn settle(&mut self, times: &Times) -> bool {
        if !self.typing {
            return false;
        }
        let words = self.edit.text.trim();
        let read = Time::read(words).filter(|t| (times.min..=times.max).contains(t));
        let to = if words.is_empty() { None } else { read.or(self.chosen) };
        self.take(to)
    }

    /// The list goes along with what is typed.
    fn typed(&mut self, times: &Times) {
        (self.typing, self.moved) = (true, false);
        let words = plain(&self.edit.text.chars().filter_map(digit).collect::<String>());
        let hit = match Time::read(&self.edit.text) {
            Some(t) => times.nearest(t),
            None if words.is_empty() => None,
            None => times.all.iter().position(|t| plain(&t.words(self.twelve)).starts_with(&words)),
        };
        self.active = hit.or(self.active);
        self.open = !times.all.is_empty();
    }

    fn go(&mut self, by: isize, times: &Times) {
        if !self.open {
            return self.show(times);
        }
        self.moved = true;
        self.active = Some(self.active.unwrap_or(0).saturating_add_signed(by).min(times.all.len().saturating_sub(1)));
    }
}

/// The times in the list, and the limits for what is typed.
struct Times {
    all: Vec<Time>,
    min: Time,
    max: Time,
    now: Time,
    /// Rows to the hour.
    page: isize,
}

impl Times {
    /// The first at or after `t`, else the last.
    fn nearest(&self, t: Time) -> Option<usize> {
        self.all.iter().position(|x| *x >= t).or(self.all.len().checked_sub(1))
    }
}

type Change<S> = Rc<dyn Fn(&mut S, Option<Time>, &mut Tx)>;

/// A field for a time of day. `key` is unique in the window.
pub struct TimePicker<'a, S> {
    key: String,
    state: &'a TimePickerState,
    at: Lens<S, TimePickerState>,
    field: FormField,
    step: u16,
    min: Time,
    max: Time,
    now: Time,
    size: Size,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> TimePicker<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a TimePickerState, at: impl Fn(&mut S) -> &mut TimePickerState + 'static) -> Self {
        TimePicker { key: key.into(), state, at: Rc::new(at), field, step: 15, min: Time(0), max: Time(DAY - 1), now: Time(9 * 60), size: Size::default(), on_change: None }
    }

    /// Minutes between the times in the list, 15 unless set. Any minute can be typed.
    pub fn step(mut self, minutes: u16) -> Self {
        self.step = minutes.clamp(1, DAY);
        self
    }

    /// The earliest time, where the list starts.
    pub fn min(mut self, time: Time) -> Self {
        self.min = time;
        self
    }

    /// The latest time.
    pub fn max(mut self, time: Time) -> Self {
        self.max = time;
        self
    }

    /// The time it is, near which the list opens while none is chosen; 09:00 unless set.
    pub fn now(mut self, time: Time) -> Self {
        self.now = time;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Another time was chosen, or the field was emptied.
    pub fn on_change(mut self, f: impl Fn(&mut S, Option<Time>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The field; its open list goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let (h, disabled) = (self.size.button().0 + 4.0, self.field.is_disabled());
        let all = (self.min.0..=self.max.0).step_by(usize::from(self.step)).map(Time).collect();
        let times = Rc::new(Times { all, min: self.min, max: self.max, now: self.now, page: (60 / self.step).max(1) as isize });
        // Tells the host when `f` changed the time.
        let (at, told) = (self.at.clone(), self.on_change.clone());
        let change = Rc::new(move |s: &mut S, tx: &mut Tx, f: &dyn Fn(&mut TimePickerState) -> bool| {
            if f(at(s))
                && let Some(told) = &told
            {
                let time = at(s).chosen;
                told(s, time, tx);
            }
        });

        let (at, rows, to) = (self.at.clone(), times.clone(), self.key.clone());
        let side = (h - 8.0).min(24.0);
        let toggle = pressable(el().key("toggle").size(side, side).center().radius((k.geometry.radius * 0.6).round()), k, if t.open { "Hide times" } else { "Show times" }).tab_index(-1).preserve_focus_on_press(true).child(chevron(k, t.open && !disabled)).on_press_tx(move |s: &mut S, tx| {
            let t = at(s);
            if t.open { t.open = false } else { t.show(&rows) }
            tx.focus(to.clone(), false);
        });
        let (edit, typed, keyed, sized) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone());
        let (typed_rows, key_rows, left_rows) = (times.clone(), times.clone(), times.clone());
        let (key_change, left_change, left) = (change.clone(), change.clone(), self.at.clone());
        let mut input = TextInput::new(&t.edit)
            .label(self.field.name())
            .description(self.field.about())
            .placeholder(self.now.words(t.twelve))
            .leading_icon(&CLOCK)
            .text_style(figures(ui(400.0)))
            .height(h)
            .width(None)
            .trailing(toggle)
            .invalid(self.field.is_invalid())
            .disabled(disabled)
            .auto_complete(AutoComplete::List)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, _| typed(s).typed(&typed_rows))
            .on_focus_change(move |s: &mut S, focused, tx| {
                if !focused {
                    left_change(s, tx, &|t| {
                        t.open = false;
                        t.settle(&left_rows)
                    });
                } else if !tx.focus_visible() {
                    // A press into the field opens the list, Tab does not.
                    left(s).show(&left_rows);
                }
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let (t, rows) = (keyed(s), &key_rows);
                match ev.key {
                    Key::Down => t.go(1, rows),
                    Key::Up => t.go(-1, rows),
                    Key::PageDown if t.open => t.go(rows.page, rows),
                    Key::PageUp if t.open => t.go(-rows.page, rows),
                    Key::Enter if t.open || t.typing => key_change(s, tx, &|t| {
                        let picked = t.active.filter(|_| t.open && t.moved).and_then(|i| rows.all.get(i)).copied();
                        t.open = false;
                        if picked.is_some() { t.take(picked) } else { t.settle(rows) }
                    }),
                    Key::Escape if t.open => t.open = false,
                    Key::Escape if t.typing => t.choose(t.chosen),
                    _ => return false,
                }
                true
            });
        if let (true, Some(time)) = (t.open, t.active.and_then(|i| times.all.get(i))) {
            input = input.active_descendant(Some(format!("{}-list-option-{time}", self.key)));
        }
        let boxed = input.build(k).pr(5.0).on_layout(move |s: &mut S, [_, _, w, _]| {
            let t = sized(s);
            if (t.width - w).abs() >= 1.0 {
                t.width = w;
            }
        });

        if t.open && !disabled {
            let mut kit = k.kit.clone();
            kit.metrics.popup_row = Some(PopupRowMetrics { height: 30.0, radius: (k.geometry.radius - 3.0).max(3.0) });
            let items = times.all.iter().map(|time| {
                let chosen = t.chosen == Some(*time);
                let item = PopupItem::new(time.to_string(), time.words(t.twelve)).label_with(text(time.words(t.twelve)).font(figures(ui(if chosen { 500.0 } else { 400.0 }))).color(k.c.text_strong));
                if chosen { item.trailing(tick(k, 14.0, 1.8, k.accent)) } else { item }
            });
            let (hover, close) = (self.at.clone(), self.at.clone());
            PopupList::new(format!("{}-list", self.key), format!("{}-control", self.key))
                .anchored(format!("{}-control", self.key), Side::Bottom, Align::Start, 6.0)
                .label(self.field.name())
                .width(t.width.max(120.0))
                .max_height(264.0)
                .items(items.collect::<Vec<_>>())
                .active(t.active)
                .on_active(move |s: &mut S, i| {
                    let t = hover(s);
                    (t.active, t.moved) = (Some(i), true);
                })
                .on_close(move |s: &mut S| close(s).open = false)
                .on_choose(move |s: &mut S, id, tx| {
                    change(s, tx, &|t| {
                        t.open = false;
                        t.take(Time::read(id))
                    });
                })
                .build(&kit, layer);
        }
        let boxed = rune::col().key(format!("{}-control", self.key)).w_full().child(boxed);
        self.field.around(k, self.key, boxed)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    fn at(h: u16, m: u16) -> Time {
        Time::new(h, m).unwrap()
    }

    struct Host {
        start: TimePickerState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let e = TimePicker::new("start", FormField::new("Start"), &s.start, |s: &mut Host| &mut s.start).min(at(7, 0)).max(at(18, 0)).step(30).on_change(|s, t, _| s.told.push(t.map_or_else(String::new, |t| t.to_string()))).build(k, &mut layer);
        rune_kit::root(rune::col().child(e).child(super::super::small_button(k, "Next", None, super::super::Weight::Quiet)), layer)
    }

    fn open(start: TimePickerState) -> Window<Host> {
        window(Host { start, told: Vec::new() }, view, |_, _, _| false)
    }

    fn keys(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
        }
    }

    #[test]
    fn times_are_read_as_people_type_them() {
        let good = [("9", "09:00"), ("930", "09:30"), ("9:30", "09:30"), ("09.30", "09:30"), ("9h30", "09:30"), ("9:30 pm", "21:30"), ("9p", "21:00"), ("12 a.m.", "00:00"), ("12pm", "12:00"), ("pm 3:05", "15:05"), ("2130", "21:30"), ("24", "00:00"), ("٩:٣٠", "09:30")];
        for (typed, want) in good {
            assert_eq!(Time::read(typed).map(|t| t.to_string()).as_deref(), Some(want), "{typed}");
        }
        for bad in ["", "noon", "25", "9:7", "9:75", "13 pm", "0 am", "12345", "9:30 am pm", "am 9 pm", "24:30", "9–5", "1é2", "9 – 5 pm"] {
            assert_eq!(Time::read(bad), None, "{bad}");
        }
        assert_eq!([at(0, 5), at(12, 0), at(21, 30)].map(|t| t.words(true)), ["12:05 AM", "12:00 PM", "9:30 PM"]);
    }

    #[test]
    fn typing_moves_the_list_and_return_takes_what_is_typed() {
        let mut w = open(TimePickerState::new(None));
        w.tab_to("Start");
        keys(&mut w, "1410");
        w.wait(0.2);
        assert!(w.rt.state.start.is_open() && w.rt.state.start.active == Some(15), "14:30 is the next in the list: {:?}", w.rt.state.start.active);
        w.key(Key::Enter);
        assert_eq!((w.rt.state.start.chosen(), w.rt.state.start.edit.text.as_str(), w.rt.state.start.is_open()), (Some(at(14, 10)), "14:10", false));
        w.key(Key::Backspace);
        keys(&mut w, "x");
        w.tab_to("Next");
        assert_eq!(w.rt.state.start.edit.text, "14:10", "what is no time puts the last one back");
        assert_eq!(w.rt.state.told, ["14:10"]);
    }

    #[test]
    fn the_keys_walk_the_list_by_rows_and_hours() {
        let mut w = open(TimePickerState::new(Some(at(9, 0))).twelve_hours());
        w.tab_to("Start");
        assert!(!w.rt.state.start.is_open(), "Tab alone opens nothing");
        for key in [Key::Down, Key::Down, Key::PageDown] {
            w.key(key);
        }
        w.key(Key::Enter);
        assert_eq!((w.rt.state.start.chosen(), w.rt.state.start.edit.text.as_str()), (Some(at(10, 30)), "10:30 AM"));
        w.key(Key::Up);
        w.key(Key::Up);
        w.key(Key::Escape);
        assert_eq!((w.rt.state.start.chosen(), w.rt.state.start.is_open()), (Some(at(10, 30)), false));
    }

    #[test]
    fn the_pointer_opens_the_list_and_chooses() {
        let mut w = open(TimePickerState::new(None));
        w.press("Start");
        w.wait(0.3);
        assert!(w.rt.state.start.is_open());
        w.press("09:30");
        w.wait(0.3);
        assert_eq!((w.rt.state.start.chosen(), w.rt.state.start.is_open(), w.focused().as_str()), (Some(at(9, 30)), false, "Start"));
    }
}
