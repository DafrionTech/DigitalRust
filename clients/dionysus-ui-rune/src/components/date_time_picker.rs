//! Date and time picker: one moment, as a [`DatePicker`] and a [`TimePicker`] side by side under one
//! label. It is chosen once both are; until then the line under it says what is missing. Limits hold
//! to the minute: on the first or the last day the times outside them are left out. It keeps the
//! moment as a clock on the wall shows it, with no time zone; [`DateTimePicker::zone`] says which clock.

use super::form_field::FormField;
use super::{DatePicker, DatePickerState, Lens, Size, Time, TimePicker, TimePickerState, small};
use crate::civil::Date;
use crate::render::Skin;
use rune::{El, Tx, col, row, text};
use std::rc::Rc;

/// A day and a time on it, without a time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

impl DateTime {
    pub fn new(date: Date, time: Time) -> DateTime {
        DateTime { date, time }
    }

    /// "2027-01-14T09:30", as [`DateTime`]'s own words have it, or with a space for the T. Seconds
    /// are read and left out; a zone at the end is refused, as it would be lost.
    pub fn parse(words: &str) -> Option<DateTime> {
        let (date, time) = words.trim().split_once(['T', ' '])?;
        let mut parts = time.split(':');
        let number = |p: Option<&str>| p.filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))?.parse::<u16>().ok();
        let (hour, minute) = (number(parts.next())?, number(parts.next())?);
        if let Some(seconds) = parts.next() {
            number(Some(seconds)).filter(|s| *s < 60)?;
        }
        parts.next().is_none().then_some(())?;
        Some(DateTime { date: Date::parse(date)?, time: Time::new(hour, minute)? })
    }

    fn order(self) -> (Date, Time) {
        (self.date, self.time)
    }
}

impl std::fmt::Display for DateTime {
    /// "2027-01-14T09:30", ISO 8601 without a zone.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}T{}", self.date, self.time)
    }
}

/// The two halves of a [`DateTimePicker`].
#[derive(Clone, Default)]
pub struct DateTimePickerState {
    date: DatePickerState,
    time: TimePickerState,
}

impl DateTimePickerState {
    pub fn new(chosen: Option<DateTime>) -> DateTimePickerState {
        DateTimePickerState { date: DatePickerState::new(chosen.map(|c| c.date)), time: TimePickerState::new(chosen.map(|c| c.time)) }
    }

    /// Times read "9:30 PM", not "21:30".
    pub fn twelve_hours(mut self) -> Self {
        self.time = self.time.twelve_hours();
        self
    }

    /// The moment, once both halves are chosen.
    pub fn chosen(&self) -> Option<DateTime> {
        Some(DateTime { date: self.date.chosen()?, time: self.time.chosen()? })
    }

    /// Another moment, set by the host.
    pub fn choose(&mut self, to: Option<DateTime>) {
        self.date.choose(to.map(|c| c.date));
        self.time.choose(to.map(|c| c.time));
    }

    /// The moment as it is stored, or the half of it that is chosen: `2027-01-14T` or `T09:30`.
    pub(crate) fn words(&self) -> String {
        let (date, time) = (self.date.chosen().map(|d| d.to_string()), self.time.chosen().map(|t| t.to_string()));
        if date.is_none() && time.is_none() { String::new() } else { format!("{}T{}", date.unwrap_or_default(), time.unwrap_or_default()) }
    }

    /// From what [`words`](Self::words) gave, or a stored moment; empty from anything else.
    pub(crate) fn read(words: &str) -> DateTimePickerState {
        if let Some(whole) = DateTime::parse(words) {
            return DateTimePickerState::new(Some(whole));
        }
        let mut s = DateTimePickerState::default();
        match words.split_once('T') {
            Some((day, "")) => s.date.choose(Date::parse(day)),
            Some(("", time)) => s.time.choose(Time::read(time)),
            _ => {}
        }
        s
    }

    pub fn is_open(&self) -> bool {
        self.date.is_open() || self.time.is_open()
    }
}

type Change<S> = Rc<dyn Fn(&mut S, Option<DateTime>, &mut Tx)>;

/// A field for one moment. `key` is unique in the window.
pub struct DateTimePicker<'a, S> {
    key: String,
    state: &'a DateTimePickerState,
    at: Lens<S, DateTimePickerState>,
    field: FormField,
    now: DateTime,
    min: Option<DateTime>,
    max: Option<DateTime>,
    step: u16,
    zone: String,
    about: Option<String>,
    sunday_first: bool,
    size: Size,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> DateTimePicker<'a, S> {
    /// `now` is the host's; the month and the times open near it while none is chosen.
    pub fn new(key: impl Into<String>, field: FormField, now: DateTime, state: &'a DateTimePickerState, at: impl Fn(&mut S) -> &mut DateTimePickerState + 'static) -> Self {
        DateTimePicker { key: key.into(), state, at: Rc::new(at), field, now, min: None, max: None, step: 15, zone: String::new(), about: None, sunday_first: false, size: Size::default(), on_change: None }
    }

    /// The first moment that can be chosen.
    pub fn min(mut self, at: DateTime) -> Self {
        self.min = Some(at);
        self
    }

    /// The last moment that can be chosen.
    pub fn max(mut self, at: DateTime) -> Self {
        self.max = Some(at);
        self
    }

    /// Minutes between the times in the list, 15 unless set. Any minute can be typed.
    pub fn step(mut self, minutes: u16) -> Self {
        self.step = minutes;
        self
    }

    /// Whose clock it is, shown after the time and read out with it: "Halifax time".
    pub fn zone(mut self, words: impl Into<String>) -> Self {
        self.zone = words.into();
        self
    }

    /// Told to a screen reader in place of the field's hint and error, where the host draws those itself.
    pub(crate) fn about(mut self, words: impl Into<String>) -> Self {
        self.about = Some(words.into());
        self
    }

    /// Weeks start on Sunday; on Monday unless set.
    pub fn sunday_first(mut self) -> Self {
        self.sunday_first = true;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Another moment was chosen; none while a half of it is missing.
    pub fn on_change(mut self, f: impl Fn(&mut S, Option<DateTime>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The field; what is open goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let (day, time) = (self.state.date.chosen(), self.state.time.chosen());
        let missing = match (day, time) {
            (Some(_), None) => "Choose a time too",
            (None, Some(_)) => "Choose a date too",
            _ => "",
        };
        // Half a moment is not wrong yet, only unfinished.
        let field = if missing.is_empty() || self.field.is_invalid() { self.field.clone() } else { self.field.clone().hint(missing) };
        let (name, off, wrong) = (field.name().to_owned(), field.is_disabled(), field.is_invalid());
        let part = |what: &str| {
            let zone = if self.zone.is_empty() || what == "date" { String::new() } else { format!(", {}", self.zone) };
            FormField::new(format!("{name}, {what}{zone}")).bare().disabled(off).marked(wrong)
        };
        let (min, max) = (self.min, self.max);
        // What was chosen is the same moment for both halves; the host hears of it once per choice.
        let (at, told) = (self.at.clone(), self.on_change.clone());
        let tell = Rc::new(move |s: &mut S, tx: &mut Tx| {
            if let Some(f) = &told {
                let chosen = at(s).chosen();
                f(s, chosen, tx);
            }
        });
        let (at, told) = (self.at.clone(), tell.clone());
        let mut date = DatePicker::new(format!("{}-date", self.key), part("date"), self.now.date, &self.state.date, move |s: &mut S| &mut at(s).date).size(self.size);
        if self.sunday_first {
            date = date.sunday_first();
        }
        if let Some(m) = min {
            date = date.min(m.date);
        }
        if let Some(m) = max {
            date = date.max(m.date);
        }
        let at = self.at.clone();
        let date = date.on_change(move |s, day, tx| {
            // A time that the new day's limits leave out moves to the nearest that they let in.
            let time = &mut at(s).time;
            if let Some(t) = time.chosen() {
                let to = DateTime::new(day, t);
                let to = min.filter(|m| to.order() < m.order()).or(max.filter(|m| to.order() > m.order())).unwrap_or(to);
                time.choose(Some(to.time));
            }
            told(s, tx);
        });
        let at = self.at.clone();
        let clock = TimePicker::new(format!("{}-time", self.key), part("time"), &self.state.time, move |s: &mut S| &mut at(s).time).size(self.size).step(self.step).now(self.now.time).on_change(move |s, _, tx| tell(s, tx));
        let clock = if let Some(m) = min.filter(|m| Some(m.date) == day) { clock.min(m.time) } else { clock };
        let clock = if let Some(m) = max.filter(|m| Some(m.date) == day) { clock.max(m.time) } else { clock };
        let zone = (!self.zone.is_empty()).then(|| text(self.zone.clone()).key("zone").font(small(400.0)).color(k.c.text_weak).a11y_hidden());
        let both = row()
            .key(format!("{}-both", self.key))
            .role("group")
            .label(name.clone())
            .description(self.about.clone().unwrap_or_else(|| field.about()))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(col().key("date").grow(3.0).w(0.0).min_w(0.0).child(date.build(k, layer)))
            .child(col().key("time").grow(2.0).w(0.0).min_w(0.0).child(clock.build(k, layer)))
            .children(zone);
        field.around(k, self.key, both)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    fn at(words: &str) -> DateTime {
        DateTime::parse(words).unwrap()
    }

    struct Host {
        start: DateTimePickerState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let e = DateTimePicker::new("start", FormField::new("Start").hint("Within the week"), at("2027-01-07T08:00"), &s.start, |s: &mut Host| &mut s.start).min(at("2027-01-07T10:00")).max(at("2027-01-14T16:00")).zone("Halifax time").on_change(|s, to, _| s.told.push(to.map(|t| t.to_string()).unwrap_or_default())).build(&skin(), &mut layer);
        rune_kit::root(e, layer)
    }

    fn open(chosen: Option<&str>) -> Window<Host> {
        window(Host { start: DateTimePickerState::new(chosen.map(at)), told: Vec::new() }, view, |_, _, _| false)
    }

    #[test]
    fn a_moment_is_read_and_written_as_iso_8601_without_a_zone() {
        for (words, want) in [("2027-01-14T09:30", Some("2027-01-14T09:30")), (" 2027-01-14 09:30:15 ", Some("2027-01-14T09:30")), ("2027-02-30T09:30", None), ("2027-01-14T24:00", None), ("2027-01-14", None), ("2027-01-14T09:30Z", None), ("2027-01-14T09:30:00:00", None), ("2027-01-14T9:30", None), ("2027-01-14T09:30-03:00", None)] {
            assert_eq!(DateTime::parse(words).map(|t| t.to_string()).as_deref(), want, "{words}");
        }
    }

    #[test]
    fn it_is_chosen_once_both_halves_are() {
        let mut w = open(None);
        assert!(w.shows("Within the week") && w.shows("Halifax time"));
        w.press("Start, date");
        w.wait(0.3);
        w.press("Tuesday 12 January 2027");
        w.wait(0.3);
        assert_eq!(w.rt.state.start.chosen(), None);
        assert!(w.shows("Choose a time too"));
        w.press("Start, time, Halifax time");
        for c in ["9", "3", "0"] {
            w.key(Key::Text(c.into()));
        }
        w.key(Key::Enter);
        w.wait(0.2);
        assert_eq!((w.rt.state.start.chosen(), w.rt.state.told.last().map(String::as_str)), (Some(at("2027-01-12T09:30")), Some("2027-01-12T09:30")));
        assert!(w.shows("Within the week"));
    }

    #[test]
    fn on_the_first_day_a_time_before_the_limit_moves_to_it() {
        let mut w = open(Some("2027-01-12T09:30"));
        w.press("Start, date");
        w.wait(0.3);
        w.press("Thursday 7 January 2027");
        w.wait(0.3);
        assert_eq!(w.rt.state.told, ["2027-01-07T10:00"]);
        w.press("Start, time, Halifax time");
        for _ in 0..5 {
            w.key(Key::Backspace);
        }
        w.key(Key::Text("8".into()));
        w.key(Key::Enter);
        w.wait(0.2);
        assert_eq!(w.rt.state.start.chosen(), Some(at("2027-01-07T10:00")), "an earlier one is not taken");
    }
}
