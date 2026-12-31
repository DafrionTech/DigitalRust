//! Checkboxes, switches and groups of options.

use crate::{Gallery, state, states};
use dionysus_ui_rune::components::{Checkbox, Segment, SegmentLook, SegmentedControl, Size, Switch, ToggleGroup, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, col};

pub struct Demo {
    pumps: [bool; 3],
    cards: [bool; 2],
    agreed: bool,
    alerts: [bool; 4],
    view: usize,
    many: usize,
    columns: Vec<bool>,
    side: Vec<bool>,
    marks: Vec<bool>,
}

impl Default for Demo {
    fn default() -> Demo {
        Demo { pumps: [true, false, true], cards: [true, false], agreed: false, alerts: [true, false, true, false], view: 1, many: 5, columns: vec![true, false, true, true], side: vec![false, true], marks: vec![true, false, false] }
    }
}

fn list(gap: f32, all: impl IntoIterator<Item = El>) -> El {
    col().w_full().gap(gap).children(all)
}

pub fn checkbox(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.choices;
    let n = d.pumps.iter().filter(|on| **on).count();
    let all = Checkbox::new("all", "Every pump", n == 3).some(n == 1 || n == 2).on_toggle(|s: &mut Gallery, _| s.controls.choices.pumps = [s.controls.choices.pumps != [true; 3]; 3]);
    let pumps = ["Pump 1", "Pump 2", "Pump 3"].into_iter().enumerate().map(|(i, name)| Checkbox::new(format!("pump{i}"), name, d.pumps[i]).on_toggle(move |s: &mut Gallery, _| s.controls.choices.pumps[i] ^= true).build(k));
    let cards = [("Vibration", "Sampled every minute, kept for a year"), ("Temperature", "Sampled every ten minutes")];
    let cards = cards.into_iter().enumerate().map(|(i, (name, about))| Checkbox::new(format!("card{i}"), name, d.cards[i]).about(about).card().on_toggle(move |s: &mut Gallery, _| s.controls.choices.cards[i] ^= true).build(k));
    let error = if d.agreed { "" } else { "Accept the plan to go on" };
    states(
        k,
        [
            state(k, "Some of them, and each", list(8.0, [all.build(k), col().pl(26.0).gap(8.0).children(pumps)])),
            state(k, "With a second line", Checkbox::<Gallery>::new("weekly", "Weekly summary", true).about("Sent on Mondays at 08:00 to everyone who follows this site").on_toggle(|_, _| {}).build(k)),
            state(k, "Cards", list(8.0, cards)),
            state(k, "With an error", Checkbox::new("agreed", "I have read the maintenance plan", d.agreed).error(error).on_toggle(|s: &mut Gallery, _| s.controls.choices.agreed ^= true).build(k)),
            state(k, "Disabled", list(8.0, [Checkbox::<Gallery>::new("off0", "Included in your plan", true).disabled(true).build(k), Checkbox::<Gallery>::new("off1", "Oil analysis", false).about("Needs a sensor").card().disabled(true).build(k)])),
        ],
    )
}

pub fn switch(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.choices;
    let at = |i: usize, name: &str| Switch::new(format!("alert{i}"), name, d.alerts[i]).on_toggle(move |s: &mut Gallery, _| s.controls.choices.alerts[i] ^= true);
    states(
        k,
        [
            state(k, "Before its words", list(10.0, [at(0, "Leak alerts").build(k), at(1, "Quiet at night").about("Between 22:00 and 06:00").build(k)])),
            state(k, "At the end of a settings row", list(14.0, [at(2, "Weekly summary").about("Sent on Mondays at 08:00").at_end().build(k), at(3, "Share with the site lead").at_end().build(k)])),
            state(k, "Small", list(8.0, [at(0, "Leak alerts").size(Size::Small).build(k)])),
            state(k, "Disabled", list(8.0, [Switch::<Gallery>::new("d0", "Managed by your organization", true).disabled(true).build(k), Switch::<Gallery>::new("d1", "Night shift", false).disabled(true).build(k)])),
        ],
    )
}

pub fn segmented_control(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.choices;
    let plain = || [Segment::new("Day"), Segment::new("Week"), Segment::new("Month"), Segment::new("Year").disabled(true)];
    let orders = || [Segment::new("All").count(1284), Segment::new("Open").count(12), Segment::new("Planned").badge("New"), Segment::new("Closed")];
    let icons = || [Segment::new("Report").icon(&icons::PAGE), Segment::new("Tools").icon(&icons::WRENCH), Segment::new("Search").only_icon(&icons::SEARCH)];
    let pick = |s: &mut Gallery, i: usize, _: &mut rune::Tx| s.controls.choices.view = i;
    let of = |key: &str, all: Vec<Segment>, look| SegmentedControl::new(key, "Orders shown", all, d.view).look(look).on_pick(pick);
    let line = |e: El| rune::row().w_full().child(e);
    let looks = [("chips", SegmentLook::Chips), ("track", SegmentLook::Track), ("under", SegmentLook::Underline)];
    let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September"];
    let many = SegmentedControl::new("many", "Month", months.map(Segment::new), d.many).on_pick(|s: &mut Gallery, i, _| s.controls.choices.many = i);
    states(
        k,
        [
            state(k, "Chips, on a track, and underlined", list(16.0, looks.map(|(key, look)| line(of(key, plain().to_vec(), look).build(k))))),
            state(k, "With numbers and a tag", list(16.0, looks.map(|(key, look)| line(of(&format!("{key}-n"), orders().to_vec(), look).build(k))))),
            state(k, "With icons, small and large", list(16.0, [line(of("icons-s", icons().to_vec(), SegmentLook::Chips).size(Size::Small).build(k)), line(of("icons-l", icons().to_vec(), SegmentLook::Track).size(Size::Large).build(k))])),
            state(k, "As wide as its place", list(16.0, looks.map(|(key, look)| of(&format!("{key}-w"), plain().to_vec(), look).fill().build(k)))),
            state(k, "Too many to fit: it scrolls", list(0.0, [many.build(k)])),
        ],
    )
}

pub fn toggle_group(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.choices;
    let columns = || ["Site", "Hours", "Cost", "Last service"].map(Segment::new);
    let marks = || [Segment::new("Reports").only_icon(&icons::PAGE), Segment::new("Repairs").only_icon(&icons::WRENCH), Segment::new("Findings").only_icon(&icons::SEARCH)];
    let line = |e: El| rune::row().w_full().child(e);
    let many = ["Vibration", "Temperature", "Pressure", "Flow", "Power", "Noise", "Oil level", "Leakage", "Speed", "Torque"].map(|l| Segment::new(l).disabled(l == "Noise"));
    states(
        k,
        [
            state(k, "Any number on", list(12.0, [line(ToggleGroup::new("columns", "Columns shown", columns(), &d.columns).on_change(|s: &mut Gallery, on, _| s.controls.choices.columns = on).build(k)), line(ToggleGroup::new("columns-t", "Columns shown", columns(), &d.columns).track().on_change(|s: &mut Gallery, on, _| s.controls.choices.columns = on).build(k))])),
            state(k, "At most one", list(12.0, [line(ToggleGroup::new("side", "Side", [Segment::new("Drive side"), Segment::new("Free side")], &d.side).single().on_change(|s: &mut Gallery, on, _| s.controls.choices.side = on).build(k))])),
            state(k, "Icons alone, small to large", list(12.0, [Size::Small, Size::Medium, Size::Large].map(|size| line(ToggleGroup::new(format!("marks-{size:?}"), "Marks", marks(), &d.marks).size(size).on_change(|s: &mut Gallery, on, _| s.controls.choices.marks = on).build(k))))),
            state(k, "Many wrap", ToggleGroup::<Gallery>::new("many", "Measured", many, &[true, false, true]).build(k)),
        ],
    )
}
