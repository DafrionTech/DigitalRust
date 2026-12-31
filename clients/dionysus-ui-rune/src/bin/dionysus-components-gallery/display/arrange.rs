//! Holding much in little room: folding sections, tabs, long lists, records, panels a person arranges.

use crate::{Gallery, asked, state, states};
use digitalrust_client_core::transport::Record;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use dionysus_ui_rune::components::{Accordion, AccordionState, Badge, BadgeTone, DockArea, DockFloat, DockLayout, DockPanel, DockState, EntityCard, EntityRow, EntityTree, More, Section, Segment, SegmentLook, Tab, Tabs, TabsState, VirtualList, VirtualListState, Weight, card, grouped, icons, small, small_button, ui};
use dionysus_ui_rune::filmology;
use dionysus_ui_rune::render::Skin;
use dionysus_ui_rune::transport::pack;
use rune::{El, Tx, col, row, text};
use rune_kit::glyphs;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// How many readings there are in all, how many come at once, and how long they take.
const ALL: usize = 10_000;
const PAGE: usize = 200;
const TAKES: f64 = 0.8;

pub struct Demo {
    open: AccordionState,
    one: AccordionState,
    pump: TabsState,
    small: TabsState,
    readings: VirtualListState,
    here: usize,
    /// More were asked for, and since when.
    asked: bool,
    since: Option<f64>,
    long: VirtualListState,
    opened: String,
    picked: usize,
    movie: Record,
    halls: EntityTree,
    dock: DockState,
    side: DockState,
}

impl Default for Demo {
    fn default() -> Demo {
        let mut values = Fields::new();
        values.insert("name".into(), Value::text("The long tide"));
        values.insert("runtime".into(), Value::Int(97));
        pack(&mut values, "director", &[(Id::from_text("d-17"), "Lea Roy".into())]);
        let movie = Record { id: Id::from_text("m-4"), entity_type: "Movie".into(), values, related: BTreeMap::new() };
        let mut halls = EntityTree::default();
        let row = |id: &str, parent, label: &str| EntityRow::new(id, parent, label);
        let folder = |id: &str, parent, label: &str| row(id, parent, label).icon(&glyphs::FOLDER);
        halls.set([folder("s", None, "South basin"), folder("a", Some("s"), "Hall A"), folder("b", Some("s"), "Hall B"), row("p10", Some("b"), "Pump 10"), row("p9", Some("b"), "Pump 9"), row("p1", Some("a"), "Pump 1"), folder("n", None, "North basin"), row("g", Some("n"), "Inlet gate"), row("lost", Some("gone"), "Spare pump")]);
        halls.choose("p9");
        let mut dock = DockState::new(&DockLayout::beside([(26.0, DockLayout::tabs(["tree"])), (74.0, DockLayout::stacked([(64.0, DockLayout::tabs(["plan", "table", "trend"])), (36.0, DockLayout::tabs(["log", "alarms"]))]))]));
        if asked() == "float" {
            dock.close("log");
            let layout = dock.layout();
            dock.set_layout(layout.as_ref(), &[DockFloat { panels: vec!["log".into()], shown: 0, place: [280.0, 110.0, 260.0, 150.0] }]);
        }
        Demo { open: AccordionState::open(["how"]), one: AccordionState::open(["b"]), pump: TabsState::new("readings"), small: TabsState::new("all"), readings: VirtualListState::default(), here: PAGE, asked: false, since: None, long: VirtualListState::default(), opened: "Nothing yet".into(), picked: 1, movie, halls, dock, side: DockState::new(&DockLayout::beside([(50.0, DockLayout::tabs(["tree"])), (50.0, DockLayout::tabs(["log"]))])) }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.asked {
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if now < since + TAKES {
            tx.wake_at(since + TAKES);
            return false;
        }
        (self.asked, self.since) = (false, None);
        self.here = (self.here + PAGE).min(ALL);
        true
    }
}

fn at(s: &mut Gallery) -> &mut Demo {
    &mut s.display.arrange
}

fn words(k: &Skin, t: &str) -> El {
    text(t.to_owned()).font(ui(400.0)).color(k.c.text_base).wrap()
}

pub fn accordion(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let faq = [
        Section::new("how", "How often is a seal checked?", || words(k, "Every six months, and after each stop of more than a week. The reading goes into the pump's log.")).icon(&icons::WRENCH),
        Section::new("who", "Who may stop a pump?", || words(k, "Anyone on the shift. Tell the control room first, so the other pump takes over.")).icon(&icons::ERROR),
        Section::new("stock", "What is kept in stock?", || words(k, "Two seals and one coupling for each size.")).icon(&icons::PAGE).note("3 parts"),
        Section::new("old", "Rules for hall D", || words(k, "Hall D is closed.")).about("The hall is closed until spring").disabled(true),
    ];
    let halls = [("a", "Hall A", "2 pumps"), ("b", "Hall B", "3 pumps"), ("c", "Hall C", "Empty")].map(|(id, title, note)| Section::new(id, title, move || words(k, "One hall is open at a time; opening another folds this one.")).note(note));
    states(k, [state(k, "Any of them open", Accordion::new("faq", &d.open, |s: &mut Gallery| &mut at(s).open, faq).style(s.style).build(k)), state(k, "One at a time", Accordion::new("one", &d.one, |s: &mut Gallery| &mut at(s).one, halls).single().style(s.style).build(k))]).max_w(560.0)
}

pub fn tabs(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let page = |t: &'static str| move || col().w_full().py(12.0).px(4.0).child(words(k, t));
    let pump = [
        Tab::new("about", Segment::new("About").icon(&icons::PAGE), page("A feed pump from 1998, with a mechanical seal on the drive side.")),
        Tab::new("readings", Segment::new("Readings").icon(&icons::SEARCH).count(24), page("1,480 rpm at 82 % of the rated flow. The bearing is at 61 °C.")),
        Tab::new("work", Segment::new("Work orders").icon(&icons::WRENCH).badge("New"), page("The seal is changed on Thursday at 9:30.")),
    ];
    let small = [("all", "All", "Eight pumps."), ("run", "Running", "Five pumps."), ("stop", "Stopped", "Two pumps.")].map(|(id, label, t)| Tab::new(id, Segment::new(label), page(t)));
    states(k, [state(k, "Underlined, with a count and a badge", Tabs::new("pump", "Pump 4", &d.pump, |s: &mut Gallery| &mut at(s).pump, pump).look(SegmentLook::Underline).build(k)), state(k, "As a switch", Tabs::new("small", "Pumps", &d.small, |s: &mut Gallery| &mut at(s).small, small).look(SegmentLook::Track).build(k))]).max_w(560.0)
}

/// `e` in a card of its own height, clipped to the card's corners inside its edge.
fn framed(k: &Skin, key: &str, h: f32, e: El) -> El {
    card(k, key.to_owned()).w_full().h(h).padding(1.0).child(col().w_full().h_full().clip_rounded(k.geometry.card_radius - 1.0).child(e.h_full()))
}

/// Rows whose words come from their number, as a host's come from its records.
fn reading(i: usize) -> (String, String) {
    (format!("Reading {}", grouped(i as u64 + 1)), format!("{}.{} °C", 41 + i * 7 % 23, i * 3 % 10))
}

/// A reading's own id.
fn number(_: &Gallery, i: usize) -> Cow<'_, str> {
    i.to_string().into()
}

pub fn virtual_list(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let line = |k: &Skin| {
        let (strong, weak) = (k.c.text_strong, k.c.text_weak);
        move |_: &Gallery, i: usize, _: bool| {
            let (name, value) = reading(i);
            row().w_full().px(12.0).gap(12.0).center_y().child(text(name).font(ui(400.0)).color(strong).truncate().grow(1.0)).child(text(value).font(small(400.0)).color(weak))
        }
    };
    let more = if d.here == ALL { More::End } else if d.asked { More::Loading } else { More::Waiting };
    let paged = VirtualList::new("paged", "Readings", &d.readings, |s: &mut Gallery| &mut at(s).readings, d.here, 32.0, number, line(k)).version(1).of(ALL).more(more, |s| at(s).asked = true);
    let long = VirtualList::new("long", "Every reading", &d.long, |s: &mut Gallery| &mut at(s).long, 1_000_000, 32.0, number, line(k)).version(1).on_open(|s: &mut Gallery, id, _| at(s).opened = reading(id.parse().unwrap_or(0)).0);
    let none = VirtualList::new("none", "Alarms", &d.long, |s: &mut Gallery| &mut at(s).long, 0, 32.0, number, line(k)).empty(text("No alarms. All pumps run as they should.").font(ui(400.0)).color(k.c.text_weak).padding(12.0));
    states(
        k,
        [
            state(k, "More come as the end draws near", framed(k, "paged-card", 260.0, paged.build(k))),
            state(k, "A million rows; Enter or a double press opens one", col().w_full().gap(8.0).child(framed(k, "long-card", 260.0, long.build(k))).child(text(format!("Opened: {}", d.opened)).font(small(400.0)).color(k.c.text_weak))),
            state(k, "No rows", framed(k, "none-card", 110.0, none.build(k))),
        ],
    )
    .max_w(560.0)
}

pub fn entity_card(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let pumps = [("Feed pump 1", "Hall A", "1,480 rpm", BadgeTone::Success, "Running"), ("Feed pump 2", "Hall A", "0 rpm", BadgeTone::Neutral, "Stopped")];
    let cards = pumps.into_iter().enumerate().map(|(i, (name, hall, speed, tone, now))| {
        EntityCard::new(format!("pump{i}"), "Pump", name).fact("Hall", hall).fact("Speed", speed).fact("Next check", if i == 0 { "14 January" } else { "" }).action(Badge::new(now).tone(tone).build(k)).selected(d.picked == i).style(s.style).on_open(move |s: &mut Gallery, _| at(s).picked = i).build(k).grow(1.0)
    });
    let movie = EntityCard::<Gallery>::of("movie", filmology::description(), &d.movie).style(s.style).build(k);
    states(k, [state(k, "Pressed to choose; one is chosen", row().w_full().gap(12.0).children(cards)), state(k, "From the model's description, to be read", movie)]).max_w(560.0)
}

pub fn entity_tree(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let tree = EntityTree::view(s, k, "Sites", |s: &Gallery| s.display.arrange.halls.rows(), |s| at(s).halls.rows_mut(), |_, _, _| {});
    let find = |name: &str, query: &'static str| small_button(k, name, None, Weight::Secondary).on_press(move |s: &mut Gallery| at(s).halls.find(query));
    let chosen = d.halls.chosen().and_then(|id| d.halls.rows().get(id)).map_or("Nothing", |n| n.label.as_str());
    states(k, [state(k, "Records by the one they belong to", tree.h(270.0).max_w(360.0)), state(k, "Finding", row().gap(8.0).child(find("Find \u{201c}pump\u{201d}", "pump")).child(find("Show all", ""))), state(k, "Chosen", text(chosen.to_owned()).font(ui(400.0)).color(k.c.text_strong))])
}

fn panels<'a>(k: &'a Skin) -> Vec<DockPanel<'a>> {
    let page = |t: &'static str| move || col().w_full().h_full().padding(12.0).child(words(k, t));
    vec![
        DockPanel::new("tree", "Sites", page("Drag a tab onto a group, beside one, or to the edge.")).icon(&glyphs::FOLDER).stays(),
        DockPanel::new("plan", "Plan", page("The menu at a group's end moves, floats and closes the tab without the pointer.")).icon(&icons::PAGE),
        DockPanel::new("table", "Pumps", page("Eight pumps, five of them running.")).icon(&icons::WRENCH),
        DockPanel::new("trend", "Trend", page("The flow over the last day.")).icon(&icons::SEARCH),
        DockPanel::new("log", "Log", page("09:30 The seal was changed.")),
        DockPanel::new("alarms", "Alarms", page("No alarms.")),
    ]
}

pub fn dock_area(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.display.arrange;
    let area = DockArea::new("dock", &d.dock, |s: &mut Gallery| &mut at(s).dock, panels(k)).build(k, layer);
    let narrow = DockArea::new("side", &d.side, |s: &mut Gallery| &mut at(s).side, panels(k)).build(k, layer);
    let back = row().gap(8.0).children([("alarms", "Alarms"), ("trend", "Trend"), ("plan", "Plan")].map(|(id, name)| {
        let on = d.dock.is_open(id);
        small_button(k, &format!("{} {name}", if on { "Close" } else { "Open" }), None, Weight::Secondary).on_press(move |s: &mut Gallery| if on { at(s).dock.close(id) } else { at(s).dock.open(id) })
    }));
    states(k, [state(k, "A workplace of six panels", col().w_full().gap(10.0).child(framed(k, "dock-card", 380.0, area)).child(back)), state(k, "Two panels in 360 points", framed(k, "side-card", 160.0, narrow).max_w(360.0))]).max_w(760.0)
}
