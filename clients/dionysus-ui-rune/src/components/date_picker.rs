//! Date picker: one day, in a [`FormField`] that opens a month under it. Today has a dot, the chosen day
//! the accent; days out of reach stay to be read. Arrow keys move by days and weeks, Home and End
//! within the week, Page Up and Page Down by months and with Shift by years.

use super::form_field::FormField;
use super::icons::icon;
use super::select::opener;
use super::{Lens, Size, ease, figures, glyph, pressable, small, ui};
use crate::civil::{Date, MONTHS, WEEKDAYS};
use crate::render::Skin;
use rune::{El, HasPopup, Icon, Key, KeyEvent, LiveRegion, Transition, Tx, col, el, row, text};
use rune_kit::{Placement, popover};
use std::rc::Rc;

icon!(CALENDAR, "1.2", r#"<path d="M10.7 1.5v2.6M5.3 1.5v2.6"/><rect x="2.2" y="2.8" width="11.6" height="11.6" rx="2.6"/><path d="M2.2 6.8h11.6"/><path stroke-width="1.5" d="M8 9.4h.01M8 12h.01M5.1 9.4h.01M5.1 12h.01M10.9 9.4h.01"/>"#);
icon!(BACK, r#"<path d="M9.75 4.5 6.25 8l3.5 3.5"/>"#);
icon!(ON, r#"<path d="M6.25 4.5 9.75 8l-3.5 3.5"/>"#);

/// Where a key in a month takes the day `from`; none for a key that is not the month's.
pub(crate) fn moved(from: Date, ev: &KeyEvent, sunday_first: bool) -> Option<Date> {
    let into = column(from, sunday_first) as i64;
    Some(match ev.key {
        Key::Left => from.add_days(-1),
        Key::Right => from.add_days(1),
        Key::Up => from.add_days(-7),
        Key::Down => from.add_days(7),
        Key::PageUp => from.add_months(if ev.mods.shift { -12 } else { -1 }),
        Key::PageDown => from.add_months(if ev.mods.shift { 12 } else { 1 }),
        Key::Home => from.add_days(-into),
        Key::End => from.add_days(6 - into),
        _ => return None,
    })
}

/// The day's place in its week.
fn column(day: Date, sunday_first: bool) -> usize {
    (day.weekday() + usize::from(sunday_first)) % 7
}

/// "Thu 31 Dec 2026".
fn short(day: Date) -> String {
    format!("{} {} {} {}", &WEEKDAYS[day.weekday()][..3], day.day, &MONTHS[day.month as usize - 1][..3], day.year)
}

/// The day a [`DatePicker`] has chosen, and its open month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DatePickerState {
    chosen: Option<Date>,
    /// The day the keys are on, in the month that shows; none while it is closed.
    cursor: Option<Date>,
    /// The month came from a later one, so it slides in from the left.
    back: bool,
}

impl DatePickerState {
    pub fn new(chosen: Option<Date>) -> DatePickerState {
        DatePickerState { chosen, ..DatePickerState::default() }
    }

    pub fn chosen(&self) -> Option<Date> {
        self.chosen
    }

    /// Another day, set by the host.
    pub fn choose(&mut self, day: Option<Date>) {
        self.chosen = day;
    }

    pub fn is_open(&self) -> bool {
        self.cursor.is_some()
    }

    fn go(&mut self, to: Date) {
        self.back = self.cursor.is_some_and(|at| to < at);
        self.cursor = Some(to);
    }
}

type Change<S> = Rc<dyn Fn(&mut S, Date, &mut Tx)>;
type Free = Rc<dyn Fn(Date) -> bool>;

/// A field for one day. `key` is unique in the window.
pub struct DatePicker<'a, S> {
    key: String,
    state: &'a DatePickerState,
    at: Lens<S, DatePickerState>,
    field: FormField,
    today: Date,
    min: Option<Date>,
    max: Option<Date>,
    free: Option<Free>,
    sunday_first: bool,
    placeholder: String,
    size: Size,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> DatePicker<'a, S> {
    /// `today` is the host's, as [`crate::civil::today`] gives it.
    pub fn new(key: impl Into<String>, field: FormField, today: Date, state: &'a DatePickerState, at: impl Fn(&mut S) -> &mut DatePickerState + 'static) -> Self {
        DatePicker { key: key.into(), state, at: Rc::new(at), field, today, min: None, max: None, free: None, sunday_first: false, placeholder: "Pick a date".into(), size: Size::default(), on_change: None }
    }

    /// The first day that can be chosen.
    pub fn min(mut self, day: Date) -> Self {
        self.min = Some(day);
        self
    }

    /// The last day that can be chosen.
    pub fn max(mut self, day: Date) -> Self {
        self.max = Some(day);
        self
    }

    /// Rules out the days for which `free` says no, such as weekends.
    pub fn only(mut self, free: impl Fn(Date) -> bool + 'static) -> Self {
        self.free = Some(Rc::new(free));
        self
    }

    /// Weeks start on Sunday; on Monday unless set.
    pub fn sunday_first(mut self) -> Self {
        self.sunday_first = true;
        self
    }

    /// Shown while no day is chosen; "Pick a date" unless set.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Another day was chosen.
    pub fn on_change(mut self, f: impl Fn(&mut S, Date, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn clamp(&self) -> impl Fn(Date) -> Date + Clone + 'static {
        let (min, max) = (self.min, self.max);
        move |day| {
            let day = min.map_or(day, |min| day.max(min));
            max.map_or(day, |max| day.min(max))
        }
    }

    fn day_key(&self, day: Date) -> String {
        format!("{}-{day}", self.key)
    }

    /// The field; its open month goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let start = self.clamp()(t.chosen.unwrap_or(self.today));
        let (at, first) = (self.at.clone(), self.day_key(start));
        let open = move |s: &mut S, tx: &mut Tx| {
            let t = at(s);
            if t.cursor.take().is_none() {
                t.cursor = Some(start);
                tx.focus_when_shown(first.clone(), true);
            }
        };
        let shown = t.chosen.map(short);
        let keyed = open.clone();
        let trigger = opener(k, &self.key, &self.field, self.size, t.is_open(), shown.as_deref(), &self.placeholder, Some(&CALENDAR), open).has_popup(HasPopup::Dialog);
        let trigger = if self.field.is_disabled() {
            trigger
        } else {
            trigger.on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let opens = matches!(ev.key, Key::Down | Key::Up | Key::Enter);
                if opens {
                    keyed(s, tx);
                }
                opens
            })
        };
        if let (Some(cursor), false) = (t.cursor, self.field.is_disabled()) {
            let trigger = format!("{}-trigger", self.key);
            let at = self.at.clone();
            let content = self.month(k, cursor).focus_return(trigger.clone()).modal_tx(true, move |s: &mut S, _| at(s).cursor = None);
            layer.push(popover::anchored(k, popover::raised(k, content, k.geometry.card_radius), &trigger, Placement::BottomStart, 6.0));
        }
        self.field.around(k, format!("{}-field", self.key), trigger)
    }

    fn month(&self, k: &Skin, cursor: Date) -> El {
        let first = Date { day: 1, ..cursor };
        let title = format!("{} {}", MONTHS[cursor.month as usize - 1], cursor.year);
        let clamp = self.clamp();
        let arrow = |label: &str, icon: &'static Icon, months: i32| {
            // A month with no day in reach is not gone to.
            let edge = if months < 0 { first.add_days(-1) } else { first.add_months(1) };
            let dead = clamp(edge) != edge;
            let e = pressable(el().key(label.to_owned()).size(28.0, 28.0).center().radius((k.geometry.radius * 0.6).round()), k, label).child(glyph(icon, 16.0, k.c.text_weak));
            if dead {
                return e.disabled(true).focusable(false).layer_opacity(0.35);
            }
            let (at, clamp) = (self.at.clone(), clamp.clone());
            e.on_press(move |s: &mut S| {
                let t = at(s);
                if let Some(cursor) = t.cursor {
                    t.go(clamp(cursor.add_months(months)));
                }
            })
        };
        let words = text(title.clone()).font(ui(500.0)).color(k.c.text_strong).live_region(LiveRegion::Polite);
        let head = row().key("head").w_full().center_y().justify_between().child(arrow("Previous month", &BACK, -1)).child(words).child(arrow("Next month", &ON, 1));
        let days = (0..7).map(|i| WEEKDAYS[(i + if self.sunday_first { 6 } else { 0 }) % 7]);
        let names = row().key("weekdays").a11y_hidden().children(days.map(|d| row().w(CELL).h(24.0).center().child(text(&d[..2]).font(small(500.0)).color(k.c.text_weak))));

        // Six weeks always, so the card keeps its height from month to month.
        let lead = column(first, self.sunday_first) as i64;
        let weeks = (0..6).map(|week| row().key(format!("week{week}")).children((0..7).map(|i| self.day(k, first.add_days(week * 7 + i - lead), cursor))));
        let (from, slow) = (if self.state.back { -12.0 } else { 12.0 }, k.motion.overlay > 0.0);
        let slide = if slow { Transition::asymmetric(Transition::offset(from, 0.0).combined(Transition::opacity()), Transition::none()) } else { Transition::none() };
        let grid = col().key(format!("month-{first}")).transition(slide).transition_motion(ease(k, 0.26), ease(k, 0.0)).children(weeks);
        let (at, key, clamp, sunday_first) = (self.at.clone(), self.key.clone(), self.clamp(), self.sunday_first);
        let grid = col().key("days").role("grid").label(title).h(CELL * 6.0).child(grid).on_key(move |s: &mut S, ev: &KeyEvent, tx| {
            let t = at(s);
            let Some(to) = t.cursor.and_then(|from| moved(from, ev, sunday_first)).map(&clamp) else { return false };
            t.go(to);
            tx.focus_when_shown(format!("{key}-{to}"), true);
            true
        });
        col().key(format!("{}-content", self.key)).role("dialog").label(format!("Choose a date for {}", self.field.name())).padding(10.0).gap(4.0).child(head).child(names).child(grid)
    }

    fn day(&self, k: &Skin, day: Date, cursor: Date) -> El {
        let (chosen, today) = (self.state.chosen == Some(day), day == self.today);
        let free = self.clamp()(day) == day && self.free.as_ref().is_none_or(|free| free(day));
        let outside = day.month != cursor.month;
        let ink = match () {
            () if chosen => k.c.text_contrast,
            () if today => k.link,
            () if outside => k.c.text_weak,
            () => k.c.text_strong,
        };
        let notes = [(today, "today"), (chosen, "selected")].into_iter().filter(|n| n.0).map(|n| n.1).collect::<Vec<_>>().join(", ");
        let e = pressable(el().key(self.day_key(day)).size(CELL - 4.0, CELL - 4.0).center().radius((k.geometry.radius * 0.7).round()), k, day.spoken());
        // One Tab stop in the month: the day the keys are on.
        let e = super::ring(e, k, -k.geometry.focus_width).description(notes).tab_index(if day == cursor { 0 } else { -1 }).focus_selected(day == cursor);
        let e = if chosen { e.fill(k.accent) } else { e };
        let e = e.child(text(day.day.to_string()).font(figures(ui(if chosen || today { 600.0 } else { 400.0 }))).color(ink).a11y_hidden());
        let e = if today { e.child(row().key("dot").pin(Some(0.0), None, Some(0.0), Some(3.0)).justify_center().a11y_hidden().child(el().size(4.0, 4.0).radius(2.0).fill(ink))) } else { e };
        let (at, told) = (self.at.clone(), self.on_change.clone());
        let e = if free {
            e.press_scale(0.94).on_press_tx(move |s: &mut S, tx| {
                let t = at(s);
                (t.chosen, t.cursor) = (Some(day), None);
                if let (false, Some(f)) = (chosen, &told) {
                    f(s, day, tx);
                }
            })
        } else {
            // The keys can still read it.
            e.aria_disabled(true).layer_opacity(0.4)
        };
        row().key(format!("cell-{day}")).size(CELL, CELL).center().child(e)
    }
}

/// A day's place: 4 points wider than the day, so the days do not touch.
const CELL: f32 = 34.0;

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Mods};

    fn d(t: &str) -> Date {
        Date::parse(t).unwrap()
    }

    struct Host {
        due: DatePickerState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let e = DatePicker::new("due", FormField::new("Due"), d("2026-12-31"), &s.due, |s: &mut Host| &mut s.due).min(d("2026-12-10")).max(d("2027-03-05")).only(|day| day.weekday() < 5).on_change(|s, day, _| s.told.push(day.to_string())).build(&skin(), &mut layer);
        rune_kit::root(e, layer)
    }

    fn open(chosen: Option<&str>) -> Window<Host> {
        window(Host { due: DatePickerState::new(chosen.map(d)), told: Vec::new() }, view, |_, _, _| false)
    }

    #[test]
    fn the_pointer_goes_to_a_month_and_picks_a_day_that_is_free() {
        let mut w = open(None);
        assert!(w.shows("Pick a date"));
        w.press("Due");
        w.wait(0.3);
        assert!(w.shows("December 2026"));
        w.press("Next month");
        w.wait(0.4);
        assert!(w.shows("January 2027"));
        w.press("Saturday 16 January 2027");
        assert!(w.rt.state.due.is_open(), "weekends are ruled out");
        w.press("Friday 15 January 2027");
        w.wait(0.3);
        assert_eq!((w.rt.state.due.chosen(), w.rt.state.due.is_open(), w.rt.state.told.clone()), (Some(d("2027-01-15")), false, vec!["2027-01-15".to_owned()]));
        assert!(w.drawn().contains(&"Fri 15 Jan 2027".to_owned()), "{:?}", w.drawn());
    }

    #[test]
    fn the_keys_move_the_focus_within_the_limits() {
        let mut w = open(Some("2027-01-15"));
        w.tab_to("Due");
        w.key(Key::Down);
        w.wait(0.3);
        assert_eq!(w.focused(), "Friday 15 January 2027");
        let steps = [(Key::Left, false, "Thursday 14 January 2027"), (Key::End, false, "Sunday 17 January 2027"), (Key::Home, false, "Monday 11 January 2027"), (Key::PageDown, false, "Thursday 11 February 2027"), (Key::Up, false, "Thursday 4 February 2027"), (Key::PageDown, true, "Friday 5 March 2027"), (Key::PageUp, true, "Thursday 10 December 2026")];
        for (key, shift, want) in steps {
            w.rt.key(KeyEvent { key: key.clone(), mods: Mods { shift, ..Mods::default() } });
            w.wait(0.4);
            assert_eq!(w.focused(), want, "{key:?}");
        }
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!((w.rt.state.due.chosen(), w.focused().as_str()), (Some(d("2026-12-10")), "Due"), "the focus goes back to the field");
    }

    #[test]
    fn escape_closes_it_and_keeps_the_day() {
        let mut w = open(Some("2027-01-15"));
        w.press("Due");
        w.wait(0.3);
        w.key(Key::Right);
        w.key(Key::Escape);
        w.wait(0.3);
        assert_eq!((w.rt.state.due.chosen(), w.rt.state.due.is_open(), w.rt.state.told.len()), (Some(d("2027-01-15")), false, 0));
    }
}
