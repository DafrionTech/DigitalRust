//! Fields that open a list or a panel.

use crate::{Gallery, state, states};
use dionysus_ui_rune::civil::Date;
use dionysus_ui_rune::components::{ColorPicker, ColorPickerState, DatePicker, DatePickerState, FormField, Select, SelectOption, SelectState, Size, Time, TimePicker, TimePickerState, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, col};

pub struct Demo {
    site: SelectState,
    task: SelectState,
    shift: SelectState,
    more: [SelectState; 3],
    due: DatePickerState,
    visit: DatePickerState,
    since: DatePickerState,
    start: TimePickerState,
    end: TimePickerState,
    call: TimePickerState,
    line: ColorPickerState,
    fill: ColorPickerState,
}

/// The gallery's days are fixed, so its pictures are too.
pub(super) fn date(day: &str) -> Date {
    Date::parse(day).expect("a real day")
}

impl Default for Demo {
    fn default() -> Demo {
        Demo { site: SelectState::new(None), task: SelectState::new(Some("repair")), shift: SelectState::new(None), more: std::array::from_fn(|_| SelectState::new(Some("report"))), due: DatePickerState::new(Some(date("2027-01-14"))), visit: DatePickerState::default(), since: DatePickerState::default(), start: TimePickerState::new(Time::new(9, 30)), end: TimePickerState::new(Time::new(16, 45)).twelve_hours(), call: TimePickerState::default(), line: ColorPickerState::new("#30a46c"), fill: ColorPickerState::new("#0090ff99") }
    }
}

pub fn select(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.pickers;
    let tasks = || [("inspect", "Inspection", "Look, listen and take a reading", &icons::SEARCH), ("repair", "Repair", "Replace what is worn", &icons::WRENCH), ("report", "Report", "Write down what was found", &icons::PAGE), ("undo", "Undo", "Only within a day", &icons::RETRY)].map(|(id, l, about, icon)| SelectOption::new(id, l).about(about).icon(icon).disabled(id == "undo"));
    let sites = || ["North basin", "South basin", "Main hall", "New extension", "Stores", "Workshop", "Gatehouse", "Weir", "Pumping station 2", "Pumping station 3", "Filter house", "Laboratory"].map(|l| SelectOption::new(l, l));
    let missing = if d.shift.chosen().is_none() { "Choose a shift to go on" } else { "" };
    let shifts = ["Early", "Late", "Night"].map(|l| SelectOption::new(l, l));
    states(
        k,
        [
            state(k, "Icons and second lines", Select::new("task", FormField::new("Kind of work").hint("Decides which checklist is used"), tasks(), &d.task, |s: &mut Gallery| &mut s.controls.pickers.task).build(k, layer)),
            state(k, "A long list", Select::new("site", FormField::new("Site").optional(), sites(), &d.site, |s: &mut Gallery| &mut s.controls.pickers.site).build(k, layer)),
            state(k, "With an error", Select::new("shift", FormField::new("Shift").error(missing), shifts, &d.shift, |s: &mut Gallery| &mut s.controls.pickers.shift).build(k, layer)),
            state(k, "Small, large and disabled", col().w_full().gap(12.0).children([(Size::Small, false), (Size::Large, false), (Size::Medium, true)].into_iter().enumerate().map(|(i, (size, off))| Select::new(format!("more{i}"), FormField::new("Kind of work").bare().disabled(off), tasks(), &d.more[i], move |s: &mut Gallery| &mut s.controls.pickers.more[i]).size(size).build(k, layer)))),
        ],
    )
}

pub fn date_picker(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.pickers;
    let today = date("2027-01-07");
    let missing = if d.since.chosen().is_none() { "Choose the day it was last serviced" } else { "" };
    states(
        k,
        [
            state(k, "With a day chosen", DatePicker::new("due", FormField::new("Due").hint("Any day from today"), today, &d.due, |s: &mut Gallery| &mut s.controls.pickers.due).min(today).build(k, layer)),
            state(k, "Weekdays alone, weeks from Sunday", DatePicker::new("visit", FormField::new("Site visit").optional(), today, &d.visit, |s: &mut Gallery| &mut s.controls.pickers.visit).only(|day| day.weekday() < 5).sunday_first().build(k, layer)),
            state(k, "With an error", DatePicker::new("since", FormField::new("Last service").error(missing), today, &d.since, |s: &mut Gallery| &mut s.controls.pickers.since).max(today).build(k, layer)),
            state(k, "Disabled", DatePicker::new("off", FormField::new("Commissioned").bare().disabled(true), today, &d.due, |s: &mut Gallery| &mut s.controls.pickers.due).build(k, layer)),
        ],
    )
}

pub fn time_picker(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.pickers;
    let (from, to) = (Time::new(7, 0).expect("a time"), Time::new(18, 0).expect("a time"));
    let missing = if d.call.chosen().is_none() { "Choose a time to go on" } else { "" };
    let half = |e: El| col().w(260.0).child(e);
    states(
        k,
        [
            state(k, "Every 15 minutes, between 07:00 and 18:00", half(TimePicker::new("start", FormField::new("Start").hint("Type any minute, or choose"), &d.start, |s: &mut Gallery| &mut s.controls.pickers.start).min(from).max(to).build(k, layer))),
            state(k, "Twelve hours, every half hour", half(TimePicker::new("end", FormField::new("End").optional(), &d.end, |s: &mut Gallery| &mut s.controls.pickers.end).step(30).build(k, layer))),
            state(k, "With an error", half(TimePicker::new("call", FormField::new("Call back at").error(missing), &d.call, |s: &mut Gallery| &mut s.controls.pickers.call).build(k, layer))),
            state(k, "Disabled", half(TimePicker::new("off", FormField::new("Start").bare().disabled(true), &d.start, |s: &mut Gallery| &mut s.controls.pickers.start).build(k, layer))),
        ],
    )
}

pub fn color_picker(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.pickers;
    let named = || [("#e5484d", "Red"), ("#f76b15", "Orange"), ("#ffc53d", "Amber"), ("#30a46c", "Green"), ("#0090ff", "Blue"), ("#8e4ec6", "Purple"), ("#8b8d98", "Gray")];
    let line = |key: &str| ColorPicker::new(key, "Line color", &d.line, |s: &mut Gallery| &mut s.controls.pickers.line).named(named());
    let fill = || ColorPicker::new("fill", "Fill", &d.fill, |s: &mut Gallery| &mut s.controls.pickers.fill).opacity().named(named());
    states(
        k,
        [
            state(k, "The button, and with opacity", rune::row().gap(10.0).center_y().child(line("line").build(k, layer)).child(fill().build(k, layer))),
            state(k, "Small, the swatch alone, and disabled", rune::row().gap(10.0).center_y().children([line("small").size(Size::Small), line("bare").bare(), line("off").disabled(true)].map(|p| p.build(k, &mut Vec::new())))),
            state(k, "The panel on a page", rune::row().gap(32.0).child(line("page").panel(k)).child(ColorPicker::new("page-fill", "Fill", &d.fill, |s: &mut Gallery| &mut s.controls.pickers.fill).opacity().named(named()).panel(k))),
        ],
    )
}
