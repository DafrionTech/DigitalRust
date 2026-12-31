//! The panel beside the map: what calls for help, then the lists or the one thing picked.

use super::{CLOSE, Run, SituationState, SituationView, clock, fresh_word, place_of, symbol, tone};
use crate::components::icons::{CHEVRON, SEARCH};
use crate::components::{Badge, BadgeTone, Button, ButtonKind, EmptyState, FormField, Lens, Segment, SegmentLook, SegmentedControl, Size, TextField, Weight, figures, glyph, line, pressable, small, small_button, ui};
use crate::render::Skin;
use dionysus_visualization::map::{Place, distance};
use dionysus_visualization::situation::{Freshness, Item, Layer, Link, Reach, Severity, Zone, age};
use rune::{Color, El, GrowthSpec, Icon, ScrollSpec, col, el, row, text};
use std::rc::Rc;

/// The lists, in the order of their tabs. What sensors see belongs to who carries them.
const LISTS: [Layer; 4] = [Layer::Team, Layer::Events, Layer::Markers, Layer::Zones];
/// How many calls stand open at once; the rest scroll.
const CALLS: usize = 3;
/// A row's height: two lines and a touch target.
const ROW: f32 = 52.0;

fn tone_of(severity: Severity) -> BadgeTone {
    match severity {
        Severity::Mayday => BadgeTone::Danger,
        Severity::Urgent => BadgeTone::Warning,
        Severity::Safety => BadgeTone::Success,
        Severity::Routine => BadgeTone::Info,
        Severity::None => BadgeTone::Neutral,
    }
}

/// What one row says.
#[derive(Clone)]
struct Row {
    id: String,
    icon: &'static Icon,
    ink: Color,
    name: String,
    about: String,
    /// At its end, over each other: a word and an age.
    word: String,
    word_ink: Color,
    age: String,
    /// Its age is a warning.
    old: bool,
    /// Where pressing it takes the map.
    place: Option<Place>,
    picked: bool,
}

impl<S: 'static> SituationView<'_, S> {
    /// The panel; the caller gives it a size.
    pub(super) fn panel(&self, k: &Skin) -> El {
        let body = match self.state.selected() {
            Some(id) => self.detail(k, id),
            None => self.lists(k),
        };
        col().key("panel").min_h(0.0).fill(k.surface).clip_soft(0.0).child(self.calls(k)).child(line(k)).child(body)
    }

    /// What calls for help. No layer switch, search or selection takes it away.
    fn calls(&self, k: &Skin) -> El {
        let calls = self.s.attention();
        let gravest = calls.first().map_or(Severity::None, |&i| self.s.items[i].severity);
        let mut head = row().key("calls-head").w_full().px(16.0).pt(12.0).pb(6.0).gap(8.0).center_y().child(text("Needs help").font(ui(600.0)).color(k.c.text_strong).role("heading"));
        if !calls.is_empty() {
            head = head.child(Badge::count(calls.len() as u64, 99).tone(tone_of(gravest)).build(k));
        }
        let e = col().key("calls").w_full().child(head);
        if calls.is_empty() {
            // Silence is only good news while the server can be heard.
            let words = match self.s.link {
                Link::Live => "No open calls for help.",
                Link::Lost { .. } => "None in the last picture. Newer calls cannot be seen from here.",
                Link::Waiting => "Not known yet.",
            };
            return e.child(text(words).font(ui(400.0)).color(k.c.text_weak).wrap().px(16.0).pb(12.0));
        }
        let n = calls.len();
        let rows = calls.iter().map(|&i| {
            let item = &self.s.items[i];
            draw_row(k, &self.at, "call", self.item_row(k, item), Some(tone(k, item.severity)))
        });
        let list = col().key("calls-list").role("list").label("Needs help").w_full().children(rows);
        if n <= CALLS {
            return e.child(list.pb(6.0));
        }
        // Half a row more shows that there is more.
        e.child(k.scroll_bar(col().key("calls-scroll").w_full().h(ROW * (CALLS as f32 + 0.5)).scroll(ScrollSpec { stick_bottom: false }).child(list)))
    }

    fn item_row(&self, k: &Skin, i: &Item) -> Row {
        let fresh = self.fresh(i);
        let old = fresh != Freshness::Live;
        let ink = match () {
            () if i.severity != Severity::None => tone(k, i.severity),
            () if old => k.stale,
            () if i.layer == Layer::Team => k.accent,
            () => k.c.text_strong,
        };
        // How grave it is outranks how old: the age beside it warns too.
        let word = if i.severity.calls() || !old { i.severity.word() } else { fresh_word(i, fresh) };
        let about = if i.summary.is_empty() && i.place.is_none() { "No position".into() } else { i.summary.clone() };
        Row { id: i.id.clone(), icon: symbol(i.symbol), ink, name: i.name.clone(), about, word: word.into(), word_ink: if old && !i.severity.calls() { k.stale } else { ink }, age: age(i.reported, self.now), old, place: i.place, picked: self.picked(&i.id) }
    }

    fn picked(&self, id: &str) -> bool {
        self.state.selected() == Some(id)
    }

    /// Everything known, a tab for each kind, with one search over the one that shows.
    fn lists(&self, k: &Skin) -> El {
        let words = self.state.find.text();
        let zones: Vec<&Zone> = self.s.zones.iter().filter(|z| words.split_whitespace().all(|w| format!("{} {}", z.name, z.summary).to_lowercase().contains(&w.to_lowercase()))).collect();
        let count = |l: Layer| if l == Layer::Zones { self.s.zones.len() } else { self.s.items.iter().filter(|i| i.layer == l).count() };
        let at = self.at.clone();
        let tabs = SegmentedControl::new("lists", "Lists", LISTS.map(|l| Segment::new(l.name()).count(count(l) as u64)), LISTS.iter().position(|l| *l == self.state.tab).unwrap_or(0))
            .look(SegmentLook::Underline)
            .size(Size::Touch)
            .tabs(LISTS.map(|_| "list"))
            .on_pick(move |s: &mut S, i, _| at(s).tab = LISTS[i]);
        let at = self.at.clone();
        let name = self.state.tab.name().to_lowercase();
        let find = TextField::new("find", FormField::new(format!("Find in {name}")).bare(), &self.state.find, move |s: &mut S| &mut at(s).find).placeholder(format!("Find in {name}")).prefix(&SEARCH).clearable().size(Size::Large).build(k);
        let rows: Rc<[Row]> = if self.state.tab == Layer::Zones {
            zones.iter().map(|z| self.zone_row(k, z)).collect()
        } else {
            self.s.listed(self.state.tab, words, self.now).into_iter().map(|i| self.item_row(k, &self.s.items[i])).collect()
        };
        let none = rows.is_empty().then(|| {
            let (title, about) = match (self.s.link, words.is_empty()) {
                (Link::Waiting, _) => ("No picture yet".to_owned(), "It shows here as soon as the first one arrives."),
                (_, false) => (format!("Nothing in {name} has that in it"), "The other lists are not searched."),
                _ if self.state.tab == Layer::Team => ("Nobody has reported".to_owned(), ""),
                _ => (format!("No {name} reported"), ""),
            };
            EmptyState::new(title).text(about).icon(None).bare().build(k)
        });
        // Only the rows near the ones in view are drawn, so a team of thousands costs no more.
        let (n, ids, at, look) = (rows.len(), rows.clone(), self.at.clone(), k.clone());
        let rows = col().key("rows").role("list").label(self.state.tab.name()).w_full().growth(GrowthSpec::default()).virtual_rows(n, ROW, move |_: &S, i| ids[i].id.clone().into(), move |_: &S, i| draw_row(&look, &at, "list", rows[i].clone(), None));
        let list = col().key("list").role("tabpanel").label(self.state.tab.name()).w_full().children(none).child(rows);
        col()
            .key("lists-body")
            .w_full()
            .grow(1.0)
            .h(0.0)
            .min_h(0.0)
            .child(col().key("lists-head").w_full().px(16.0).pt(4.0).pb(8.0).gap(10.0).child(tabs.build(k)).child(find))
            .child(k.scroll_bar(col().key("lists-scroll").w_full().grow(1.0).h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list)))
    }

    fn zone_row(&self, k: &Skin, z: &Zone) -> Row {
        Row { id: z.id.clone(), icon: &super::symbols::ZONE, ink: tone(k, z.severity), name: z.name.clone(), about: z.summary.clone(), word: z.severity.word().into(), word_ink: tone(k, z.severity), age: String::new(), old: false, place: z.middle(), picked: self.picked(&z.id) }
    }

    /// The one thing picked: what it is, how old that is, where, and what can be done.
    fn detail(&self, k: &Skin, id: &str) -> El {
        let at = self.at.clone();
        let back = small_button(k, "Back to the lists", None, Weight::Quiet).min_h(super::MARK).on_press(move |s: &mut S| at(s).selected = None);
        let back = row().key("back").w_full().px(8.0).pt(8.0).center_y().child(row().pl(4.0).child(glyph(&CHEVRON, 14.0, k.c.text_weak).rotate(std::f32::consts::FRAC_PI_2))).child(back);
        let mut body = col().key("detail").role("group").label("What is picked").w_full().px(16.0).pt(6.0).pb(16.0).gap(12.0);
        if let Some(i) = self.s.items.iter().find(|i| i.id == id) {
            body = self.item(k, body, i);
        } else if let Some(z) = self.s.zones.iter().find(|z| z.id == id) {
            body = body.child(self.title(k, &super::symbols::ZONE, tone(k, z.severity), &z.name, &z.summary));
            body = body.children((z.severity != Severity::None).then(|| row().child(Badge::new(z.severity.word()).tone(tone_of(z.severity)).medium().build(k))));
        } else {
            body = body.child(text("This is no longer in the picture.").font(ui(500.0)).color(k.c.text_strong).wrap());
            return col().key("detail-body").w_full().grow(1.0).h(0.0).child(back).child(body);
        }
        body = body.child(self.actions_row(k, id));
        col().key("detail-body").w_full().grow(1.0).h(0.0).min_h(0.0).child(back).child(k.scroll_bar(col().key("detail-scroll").w_full().grow(1.0).h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body)))
    }

    fn title(&self, k: &Skin, icon: &'static Icon, ink: Color, name: &str, about: &str) -> El {
        let mark = row().size(40.0, 40.0).center().radius(10.0).fill(ink.alpha(0.13)).a11y_hidden().child(glyph(icon, 22.0, ink));
        let words = col().grow(1.0).w(0.0).child(text(name.to_owned()).font(k.ty(dionysus_theme::TYPE.h2)).color(k.c.text_strong).role("heading").wrap()).children((!about.is_empty()).then(|| text(about.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap()));
        row().key("title").w_full().gap(12.0).center_y().child(mark).child(words)
    }

    fn item(&self, k: &Skin, body: El, i: &Item) -> El {
        let r = self.item_row(k, i);
        let fresh = self.fresh(i);
        let mut badges = row().key("badges").w_full().gap(6.0).flex_wrap();
        if i.severity != Severity::None {
            badges = badges.child(Badge::new(i.severity.word()).tone(tone_of(i.severity)).medium().build(k));
        }
        if !fresh_word(i, fresh).is_empty() {
            let live = fresh == Freshness::Live;
            let b = Badge::new(fresh_word(i, fresh)).tone(if live { BadgeTone::Success } else { BadgeTone::Neutral }).medium();
            badges = badges.child(if live { b.dot() } else { b }.build(k));
        }
        let when = format!("{} ({})", clock(i.reported), age(i.reported, self.now));
        let mut facts: Vec<(String, String, bool)> = vec![("Reported".into(), when, fresh != Freshness::Live)];
        facts.push(match i.place {
            Some(p) => ("Position".into(), match i.accuracy { Some(m) => format!("{}, within {}", p.words(), distance(m)), None => p.words() }, false),
            None => ("Position".into(), "Not known".into(), true),
        });
        if let Some(c) = i.course {
            facts.push(("Course".into(), format!("{c:.0}° true"), false));
        }
        if let Some(s) = i.sector {
            let far = match s.reach {
                Reach::Measured(m) => format!("measured {}", distance(m)),
                Reach::Limit(m) => format!("range not measured, drawn to {}", distance(m)),
                Reach::Unknown => "range not known".into(),
            };
            facts.push(("Looks to".into(), format!("{:.0}° true, {:.0}° wide, {far}", s.azimuth, s.width), false));
        }
        facts.extend(i.facts.iter().map(|(n, v)| (n.clone(), v.clone(), false)));
        let facts = facts.into_iter().map(|(name, value, warn)| {
            let ink = if warn { k.stale } else { k.c.text_strong };
            row().key(format!("fact-{name}")).w_full().gap(12.0).child(text(name).font(small(500.0)).color(k.c.text_weak).w(84.0).pt(2.0)).child(text(value).font(figures(ui(if warn { 600.0 } else { 400.0 }))).color(ink).wrap().grow(1.0).w(0.0))
        });
        body.child(self.title(k, r.icon, r.ink, &i.name, &i.summary)).child(badges).child(col().key("facts").w_full().gap(8.0).children(facts))
    }

    /// Bringing it to the middle, then what the host allows. What it does not know to be allowed is
    /// not offered.
    fn actions_row(&self, k: &Skin, id: &str) -> El {
        let mut e = row().key("acts").w_full().gap(8.0).flex_wrap();
        for (n, a) in self.actions.iter().filter(|a| a.allowed == Some(true)).enumerate() {
            let (run, id): (Run<S>, String) = (a.run.clone(), id.to_owned());
            e = e.child(Button::new(a.label.clone()).kind(if n == 0 { ButtonKind::Primary } else { ButtonKind::Secondary }).size(Size::Touch).on_press(move |s: &mut S, tx| run(s, &id, tx)).build(k));
        }
        if let Some(place) = place_of(self.s, id) {
            let at = self.at.clone();
            e = e.child(Button::new("Show on the map").kind(ButtonKind::Secondary).size(Size::Touch).on_press(move |s: &mut S, _| at(s).map.look_at(place, CLOSE)).build(k));
        }
        e
    }
}

/// One thing in a list. Pressing it picks it and brings it on the map.
fn draw_row<S: 'static>(k: &Skin, at: &Lens<S, SituationState>, list: &str, r: Row, edge: Option<Color>) -> El {
    let label = [r.name.as_str(), &r.word, &r.about, &r.age].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
    let key = format!("item-{list}-{}", r.id);
    let e = row().key(format!("{list}-{}", r.id)).w_full().min_h(ROW).px(16.0).py(6.0).gap(12.0).center_y();
    let e = if r.picked { e.fill(k.selection) } else { e };
    let e = pressable(e, k, label).focus_ring(k.geometry.focus_width, -k.geometry.focus_width, k.c.border_focus);
    let mark = row().size(30.0, 30.0).center().radius(8.0).fill(r.ink.alpha(0.13)).a11y_hidden().child(glyph(r.icon, 17.0, r.ink));
    let words = col().grow(1.0).w(0.0).a11y_hidden().child(text(r.name).font(ui(600.0)).color(k.c.text_strong).truncate()).children((!r.about.is_empty()).then(|| text(r.about).font(small(400.0)).color(k.c.text_weak).truncate()));
    let end = |t: String, ink: Color, weight: f32| (!t.is_empty()).then(|| text(t).font(figures(small(weight))).color(ink));
    let ends = col().items_end().a11y_hidden().children(end(r.word, r.word_ink, 600.0)).children(end(r.age, if r.old { k.stale } else { k.c.text_weak }, 400.0));
    let bar = edge.map(|c| el().pin(Some(0.0), Some(4.0), None, Some(4.0)).w(4.0).radius(2.0).fill(c).a11y_hidden());
    let (at, id, place) = (at.clone(), r.id, r.place);
    let e = e.children(bar).child(mark).child(words).child(ends).on_press(move |s: &mut S| {
        let st = at(s);
        st.selected = Some(id.clone());
        if let Some(place) = place {
            st.map.look_at(place, CLOSE);
        }
    });
    row().key(key).role("listitem").w_full().child(e)
}
