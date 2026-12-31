//! Finding and choosing among many: search, filters, several at once, a day with its time, rich text.

use super::pickers::date;
use crate::{Gallery, asked, state, states};
use dionysus_ui_rune::components::{DateTime, DateTimePicker, DateTimePickerState, FilterBar, FilterBarState, FormField, LinkEntry, MultiSelect, MultiSelectState, RichText, RichTextEditor, SearchField, SearchFieldState, SelectOption, Size, Time, icons, rich_text, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, TextEdit, Tx, col, row, text};

pub struct Demo {
    find: SearchFieldState,
    busy: SearchFieldState,
    none: SearchFieldState,
    bar: FilterBarState,
    narrow: FilterBarState,
    sites: MultiSelectState,
    tags: MultiSelectState,
    crew: MultiSelectState,
    start: DateTimePickerState,
    half: DateTimePickerState,
    call: DateTimePickerState,
    note: TextEdit,
    empty: TextEdit,
    link: LinkEntry,
}

/// Rich text as a server stores it.
const NOTE: &str = "<p>The seal is <strong>worn on the drive side</strong>, see <a href=\"https://example.org/seals\">how it is measured</a>.</p>\n<ol><li>Close the suction valve</li><li>Turn the shaft <em>by hand</em> and listen</li><li>Write down the reading, such as <code>1,480 rpm</code></li></ol>\n<blockquote>As found: a groove of 0.3 mm, most likely from grit in the feed.</blockquote>\n<p><s>Order one seal</s> <span style=\"color:#d93025\">Order two</span>, one to keep in stock.</p>";

pub const PUMPS: [(&str, &str, &str); 8] = [("Feed pump 1", "a", "run"), ("Feed pump 2", "a", "stop"), ("Seal flush pump", "a", "run"), ("Drain pump", "b", "run"), ("Cooling pump 3", "b", "fault"), ("Cooling pump 4", "b", "run"), ("Dosing pump", "c", "stop"), ("Seal oil pump", "c", "run")];

impl Default for Demo {
    fn default() -> Demo {
        let at = |day: &str, h, m| DateTime::new(date(day), Time::new(h, m).expect("a time"));
        let sites = MultiSelectState::new(["Weir", "Stores"]);
        let sites = if asked() == "sites" { sites.opened() } else { sites };
        let start = DateTimePickerState::new(Some(at("2027-01-14", 9, 30)));
        Demo { find: SearchFieldState::default(), busy: SearchFieldState::new("cooling"), none: SearchFieldState::new("turbine"), bar: FilterBarState::default().with("hall", ["b"]).with("state", ["run", "fault"]), narrow: FilterBarState::default(), sites, tags: MultiSelectState::new(["repair", "report"]), crew: MultiSelectState::default(), start, half: DateTimePickerState::default(), call: DateTimePickerState::new(Some(at("2027-01-08", 16, 45))).twelve_hours(), note: rich_text::read(NOTE), empty: rich_text::read(""), link: LinkEntry::default() }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.find.poll(now, tx) | self.busy.poll(now, tx) | self.none.poll(now, tx) | self.bar.poll(now, tx) | self.narrow.poll(now, tx)
    }
}

pub fn at(s: &mut Gallery) -> &mut Demo {
    &mut s.controls.finders
}

pub fn found<'p>(query: &'p str) -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> + 'p {
    PUMPS.iter().filter(move |p| p.0.to_lowercase().contains(&query.to_lowercase()))
}

pub fn search_field(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.finders;
    let list = |query: &str| {
        let rows: Vec<El> = found(query).map(|p| text(p.0).font(ui(400.0)).color(k.c.text_strong)).collect();
        let none = rows.is_empty().then(|| text("No pump has that in its name.").font(ui(400.0)).color(k.c.text_weak));
        col().key("found").gap(4.0).px(4.0).children(rows).children(none)
    };
    states(
        k,
        [
            state(k, "The list follows when the typing pauses", col().w_full().gap(10.0).child(SearchField::new("find", "Search pumps", &d.find, |s: &mut Gallery| &mut at(s).find).found(found(d.find.query()).count()).build(k)).child(list(d.find.query()))),
            state(k, "The answer is on its way", SearchField::new("busy", "Search pumps", &d.busy, |s: &mut Gallery| &mut at(s).busy).busy(true).build(k)),
            state(k, "Nothing found", col().w_full().gap(10.0).child(SearchField::new("none", "Search pumps", &d.none, |s: &mut Gallery| &mut at(s).none).found(found(d.none.query()).count()).build(k)).child(list(d.none.query()))),
            state(k, "Large, and disabled", col().w_full().gap(12.0).child(SearchField::new("large", "Search every site", &d.find, |s: &mut Gallery| &mut at(s).find).size(Size::Large).build(k)).child(SearchField::new("off", "Search pumps", &SearchFieldState::default(), |s: &mut Gallery| &mut at(s).find).disabled(true).build(k))),
        ],
    )
}

pub fn filter_bar(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.finders;
    let left = |b: &FilterBarState| found(b.query()).filter(|p| b.passes("hall", p.1) && b.passes("state", p.2)).map(|p| p.0).collect::<Vec<_>>();
    let mut bar = |key: &str, b: &FilterBarState, at: fn(&mut Gallery) -> &mut FilterBarState| {
        let halls = [SelectOption::new("a", "Hall A"), SelectOption::new("b", "Hall B"), SelectOption::new("c", "Hall C")];
        let states = [SelectOption::new("run", "Running"), SelectOption::new("stop", "Stopped"), SelectOption::new("fault", "Has a fault")];
        FilterBar::new(key, "Search pumps", b, at).filter("hall", "Hall", halls).filter("state", "State", states).count(left(b).len(), PUMPS.len(), "pumps").build(k, layer)
    };
    let (first, narrow) = (bar("bar", &d.bar, |s| &mut at(s).bar), bar("narrow", &d.narrow, |s| &mut at(s).narrow));
    let rows = |b: &FilterBarState| col().gap(4.0).px(4.0).children(left(b).into_iter().map(|p| text(p).font(ui(400.0)).color(k.c.text_strong)));
    states(k, [state(k, "Two filters set, over the list they narrow", col().w_full().gap(12.0).child(first).child(rows(&d.bar))), state(k, "Nothing set, in a narrow place", col().w(300.0).gap(12.0).child(narrow))]).max_w(640.0)
}

pub fn multi_select(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.finders;
    let sites = ["North basin", "South basin", "Main hall", "New extension", "Stores", "Workshop", "Gatehouse", "Weir", "Pumping station 2", "Filter house", "Laboratory"].map(|l| SelectOption::new(l, l));
    let work = [("inspect", "Inspection", "Look, listen and take a reading", &icons::SEARCH), ("repair", "Repair", "Replace what is worn", &icons::WRENCH), ("report", "Report", "Write down what was found", &icons::PAGE)].map(|(id, l, about, icon)| SelectOption::new(id, l).about(about).icon(icon));
    let people = ["Lea Roy", "Jo Marsh", "Mo Tran"].map(|l| SelectOption::new(l, l));
    let missing = if d.crew.chosen().is_empty() { "Choose who goes" } else { "" };
    states(
        k,
        [
            state(k, "A long list, with a field to find in it", MultiSelect::new("sites", FormField::new("Sites").hint("The checklist goes to each of them"), sites, &d.sites, |s: &mut Gallery| &mut at(s).sites).build(k, layer)),
            state(k, "At most two, with icons and second lines", MultiSelect::new("tags", FormField::new("Kinds of work"), work, &d.tags, |s: &mut Gallery| &mut at(s).tags).max(2).build(k, layer)),
            state(k, "With an error", MultiSelect::new("crew", FormField::new("Crew").required().error(missing), people.clone(), &d.crew, |s: &mut Gallery| &mut at(s).crew).build(k, layer)),
            state(k, "As a button, and disabled", row().gap(10.0).center_y().child(MultiSelect::new("crew2", FormField::new("Crew"), people.clone(), &d.crew, |s: &mut Gallery| &mut at(s).crew).compact(k, &mut Vec::new())).child(MultiSelect::new("off", FormField::new("Crew").disabled(true), people, &d.crew, |s: &mut Gallery| &mut at(s).crew).compact(k, &mut Vec::new()))),
        ],
    )
}

pub fn date_time_picker(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.finders;
    let at_time = |day: &str, h, m| DateTime::new(date(day), Time::new(h, m).expect("a time"));
    let now = at_time("2027-01-07", 8, 0);
    let late = if d.call.chosen().is_some_and(|c| c.time.hour() >= 16) { "The office closes at 4 PM" } else { "" };
    states(
        k,
        [
            state(k, "From now on, with whose clock it is", DateTimePicker::new("start", FormField::new("Start").hint("The pump stops for about two hours"), now, &d.start, |s: &mut Gallery| &mut at(s).start).min(now).zone("Halifax time").build(k, layer)),
            state(k, "Nothing chosen yet", DateTimePicker::new("half", FormField::new("Handover").optional(), now, &d.half, |s: &mut Gallery| &mut at(s).half).build(k, layer)),
            state(k, "Twelve hours, with an error", DateTimePicker::new("call", FormField::new("Call back").error(late), now, &d.call, |s: &mut Gallery| &mut at(s).call).sunday_first().build(k, layer)),
            state(k, "Disabled", DateTimePicker::new("off", FormField::new("Commissioned").disabled(true), now, &d.start, |s: &mut Gallery| &mut at(s).start).build(k, layer)),
        ],
    )
}

pub fn rich(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.controls.finders;
    states(
        k,
        [
            state(k, "Edited as it looks", RichTextEditor::new("note", FormField::new("What was found").hint("The keys for bold, italic and underlined work too"), &d.note, |s: &mut Gallery| &mut at(s).note, &d.link, |s: &mut Gallery| &mut at(s).link).build(k, layer)),
            state(k, "The same text, to be read", RichText::new(&rich_text::write(&d.note)).build::<Gallery>(k)),
            state(k, "Empty", RichTextEditor::new("empty", FormField::new("Remarks").optional(), &d.empty, |s: &mut Gallery| &mut at(s).empty, &d.link, |s: &mut Gallery| &mut at(s).link).placeholder("What should the next shift know?").rows(2, 8).build(k, layer)),
        ],
    )
}
