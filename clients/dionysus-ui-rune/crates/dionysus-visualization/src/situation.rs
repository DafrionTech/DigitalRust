//! Situational awareness: who needs help, where everyone is, and how old each report is (ADR-036).
//!
//! The host hands over a [`Situation`]: what it knows now, by stable id. This module puts it in
//! order for a view: what needs attention first ([`Situation::attention`]), how fresh a report is
//! at a moment ([`Item::freshness`]), what lies together on a [`Camera`]'s map ([`marks`]) and
//! which names fit ([`names`]). It decides nothing about the world: how grave something is, when a
//! report is too old and what a sensor covers are the host's, as numbers in the snapshot. Time
//! goes in as an argument, in seconds since 1970, so a report turns old while the host is silent.
//!
//! ```
//! use dionysus_visualization::map::{Camera, Place};
//! use dionysus_visualization::situation::{Freshness, Item, Layer, Severity, Situation, Symbol, marks};
//!
//! let place = Place::new(-31.99, -20.02).unwrap();
//! let boat = Item { stale_after: Some(1_600.0), ..Item::new("b1", Layer::Team, Symbol::Vehicle, "Boat 1", Some(place), 1_000.0) };
//! let call = Item { severity: Severity::Mayday, ..Item::new("e7", Layer::Events, Symbol::Alert, "Man overboard", Some(place), 1_200.0) };
//! let now = Situation { items: vec![boat, call], ..Situation::default() };
//!
//! assert_eq!(now.items[0].freshness(1_300.0), Freshness::Live);
//! assert_eq!(now.items[0].freshness(1_700.0), Freshness::Stale);
//! assert_eq!(now.attention(), [1], "the call for help comes first");
//! // Far out the two lie together, but a call for help is never folded away.
//! let drawn = marks(&now, &Camera::fit((400.0, 300.0), &[place]), 1_300.0, |_| true, None);
//! assert_eq!(drawn.len(), 2);
//! ```

use crate::map::{Camera, MAX_LEVEL, Place};
use crate::{Point, Rect, pt};

/// How grave something is, in MECP's four words, least first. The host says it; the view orders
/// and colours by it and never works it out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Nothing was said about it.
    #[default]
    None,
    /// For information.
    Routine,
    /// A danger to know of.
    Safety,
    /// Help is needed.
    Urgent,
    /// Life is in danger.
    Mayday,
}

impl Severity {
    /// All of them, gravest first.
    pub const ALL: [Severity; 5] = [Severity::Mayday, Severity::Urgent, Severity::Safety, Severity::Routine, Severity::None];

    /// Its word; empty for [`Severity::None`].
    pub fn word(self) -> &'static str {
        match self {
            Severity::None => "",
            Severity::Routine => "Routine",
            Severity::Safety => "Safety",
            Severity::Urgent => "Urgent",
            Severity::Mayday => "Mayday",
        }
    }

    /// Whether a person has to look at it now: urgent and mayday.
    pub fn calls(self) -> bool {
        self >= Severity::Urgent
    }
}

/// What a person switches on and off on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// People, vehicles and drones that report where they are.
    Team,
    /// What was reported to have happened.
    Events,
    /// What somebody put on the map.
    Markers,
    /// Areas.
    Zones,
    /// What cameras and other sensors cover.
    Sensors,
}

impl Layer {
    /// All of them, in the order a menu lists them.
    pub const ALL: [Layer; 5] = [Layer::Team, Layer::Events, Layer::Markers, Layer::Zones, Layer::Sensors];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Layer::Team => "Team",
            Layer::Events => "Events",
            Layer::Markers => "Markers",
            Layer::Zones => "Zones",
            Layer::Sensors => "Sensors",
        }
    }
}

/// What a mark shows. [`Symbol::parse`] reads the symbol ids RCH and REM share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Symbol {
    /// A place without a kind of its own.
    #[default]
    Marker,
    /// On our side.
    Friendly,
    /// Against us.
    Hostile,
    /// On no side.
    Neutral,
    /// Not known.
    Unknown,
    /// A car, a truck or a boat.
    Vehicle,
    /// An aircraft without a crew.
    Drone,
    /// An animal.
    Animal,
    /// An instrument that measures.
    Sensor,
    /// A radio.
    Radio,
    /// An antenna or a relay.
    Antenna,
    /// A camera.
    Camera,
    /// Fire.
    Fire,
    /// Flood.
    Flood,
    /// A person.
    Person,
    /// People together.
    Group,
    /// A building or a bridge.
    Infrastructure,
    /// Medical help.
    Medic,
    /// A warning or a call for help.
    Alert,
    /// Something to do.
    Task,
    /// A picture taken there.
    Picture,
}

impl Symbol {
    /// All of them with their ids, in the order of RCH's symbol catalogue.
    pub const ALL: [(&'static str, Symbol); 21] = [
        ("marker", Symbol::Marker),
        ("friendly", Symbol::Friendly),
        ("hostile", Symbol::Hostile),
        ("neutral", Symbol::Neutral),
        ("unknown", Symbol::Unknown),
        ("vehicle", Symbol::Vehicle),
        ("drone", Symbol::Drone),
        ("animal", Symbol::Animal),
        ("sensor", Symbol::Sensor),
        ("radio", Symbol::Radio),
        ("antenna", Symbol::Antenna),
        ("camera", Symbol::Camera),
        ("fire", Symbol::Fire),
        ("flood", Symbol::Flood),
        ("person", Symbol::Person),
        ("group", Symbol::Group),
        ("infrastructure", Symbol::Infrastructure),
        ("medic", Symbol::Medic),
        ("alert", Symbol::Alert),
        ("task", Symbol::Task),
        ("picture", Symbol::Picture),
    ];

    /// The symbol with this id; none for an id the catalogue lacks.
    pub fn parse(id: &str) -> Option<Symbol> {
        Symbol::ALL.into_iter().find(|(i, _)| *i == id).map(|(_, s)| s)
    }

    /// Its id, which is also the word for it.
    pub fn id(self) -> &'static str {
        Symbol::ALL.into_iter().find(|(_, s)| *s == self).map_or("marker", |(i, _)| i)
    }
}

/// How far a sensor sees, and how that is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// It measured something this many metres away over the ground.
    Measured(f64),
    /// Nothing was measured; the map stops drawing after this many metres. Drawn dashed.
    Limit(f64),
    /// Not known: the direction alone is drawn.
    Unknown,
}

/// What a camera or another sensor covers from where its item is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    /// The middle of it, degrees clockwise from true north.
    pub azimuth: f64,
    /// How wide it is, in degrees.
    pub width: f64,
    /// How far.
    pub reach: Reach,
}

impl Sector {
    /// Its outline from `from`: there, and along the far edge. Empty when the reach is not known.
    pub fn outline(&self, from: Place) -> Vec<Place> {
        let (Reach::Measured(far) | Reach::Limit(far)) = self.reach else { return Vec::new() };
        let width = self.width.clamp(1.0, 360.0);
        let steps = (width / 6.0).ceil().max(1.0) as usize;
        let edge = (0..=steps).map(|i| from.along(self.azimuth - width / 2.0 + width * i as f64 / steps as f64, far));
        std::iter::once(from).filter(|_| width < 360.0).chain(edge).collect()
    }
}

/// One thing on the map or without a position: a team member, an event, a marker.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The host's stable id; a selection follows it from one snapshot to the next.
    pub id: String,
    /// What it is switched on and off with.
    pub layer: Layer,
    /// Its symbol.
    pub symbol: Symbol,
    /// Its name or callsign.
    pub name: String,
    /// One line about it: what happened, what it does. May be empty.
    pub summary: String,
    /// How grave it is.
    pub severity: Severity,
    /// Where it is, if that is known. Without it the item is listed and not drawn.
    pub place: Option<Place>,
    /// How far off [`Item::place`] may be, in metres, if the source said so.
    pub accuracy: Option<f64>,
    /// When its source reported it, seconds since 1970.
    pub reported: f64,
    /// From when the report no longer says how it is now; none for something that does not age.
    pub stale_after: Option<f64>,
    /// From when it leaves the map. It stays on the list. Something that [calls](Severity::calls)
    /// stays on the map too.
    pub off_map_after: Option<f64>,
    /// The way it moves, degrees clockwise from true north.
    pub course: Option<f64>,
    /// Where it was before, oldest first.
    pub trail: Vec<Place>,
    /// What it covers, when it carries a sensor.
    pub sector: Option<Sector>,
    /// More about it, as name and value, in the host's order.
    pub facts: Vec<(String, String)>,
}

/// How much a report still says about now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Freshness {
    /// It holds.
    Live,
    /// It held when the server was last heard. It may since have changed.
    Earlier,
    /// It is too old to rely on.
    Stale,
    /// It is so old that the map no longer draws it.
    Gone,
}

impl Item {
    /// An item with the least that is known of it.
    pub fn new(id: impl Into<String>, layer: Layer, symbol: Symbol, name: impl Into<String>, place: Option<Place>, reported: f64) -> Item {
        Item {
            id: id.into(),
            layer,
            symbol,
            name: name.into(),
            summary: String::new(),
            severity: Severity::None,
            place,
            accuracy: None,
            reported,
            stale_after: None,
            off_map_after: None,
            course: None,
            trail: Vec::new(),
            sector: None,
            facts: Vec::new(),
        }
    }

    /// How fresh its report is at `now`; never [`Freshness::Earlier`], which is the link's to say
    /// ([`Situation::freshness`]).
    pub fn freshness(&self, now: f64) -> Freshness {
        let past = |at: Option<f64>| at.is_some_and(|at| now >= at);
        match () {
            () if past(self.off_map_after) => Freshness::Gone,
            () if past(self.stale_after) => Freshness::Stale,
            () => Freshness::Live,
        }
    }

    /// Whether the map draws it at `now`.
    pub fn on_map(&self, now: f64) -> bool {
        self.place.is_some() && (self.severity.calls() || self.freshness(now) != Freshness::Gone)
    }
}

/// An area on the map: a search area, a danger zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// The host's stable id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// One line about it. May be empty.
    pub summary: String,
    /// How grave it is to be in it.
    pub severity: Severity,
    /// Its corners; the last joins the first.
    pub ring: Vec<Place>,
}

impl Zone {
    /// The middle of its corners, where its name goes; none without corners.
    pub fn middle(&self) -> Option<Place> {
        let first = *self.ring.first()?;
        let n = self.ring.len() as f64;
        // Eastward from the first corner, so a zone across the date line has its middle inside.
        let east = |p: &Place| (p.lon() - first.lon() + 180.0).rem_euclid(360.0) - 180.0;
        let (lat, lon) = self.ring.iter().fold((0.0, 0.0), |(a, b), p| (a + p.lat() / n, b + east(p) / n));
        Place::new(lat, (first.lon() + lon + 180.0).rem_euclid(360.0) - 180.0)
    }
}

/// What the host knows of its own connection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Link {
    /// No picture has arrived yet.
    #[default]
    Waiting,
    /// The picture is kept up to date.
    Live,
    /// The server is out of reach; the picture is from `since`, seconds since 1970.
    Lost {
        /// When the last picture arrived.
        since: f64,
    },
}

/// The picture the host has: one snapshot. The host replaces it whole when something changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Situation {
    /// What this is a picture of: the exercise, the operation, the town.
    pub name: String,
    /// Everything with an id of its own.
    pub items: Vec<Item>,
    /// The areas.
    pub zones: Vec<Zone>,
    /// Whether it is kept up to date.
    pub link: Link,
}

/// How many of the team are in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeamCount {
    /// With a report that holds and a position.
    pub live: usize,
    /// With a report that is too old.
    pub silent: usize,
    /// With a report that holds but no position.
    pub unplaced: usize,
}

impl Situation {
    /// How fresh `item` is at `now`, given the link too. Nothing is live while the server is out of
    /// reach, and nobody is called silent for not being heard since: what held then is
    /// [`Freshness::Earlier`].
    pub fn freshness(&self, item: &Item, now: f64) -> Freshness {
        match (self.link, item.freshness(now)) {
            (_, Freshness::Gone) => Freshness::Gone,
            (Link::Lost { since }, _) => item.freshness(since.min(now)).max(Freshness::Earlier),
            (_, own) => own,
        }
    }

    /// What a person has to look at now, as places in [`Situation::items`]: the gravest first, and
    /// of those the newest. Age removes nothing from it; the host does, once it is dealt with.
    pub fn attention(&self) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].severity.calls()).collect();
        found.sort_by(|&a, &b| {
            let (a, b) = (&self.items[a], &self.items[b]);
            b.severity.cmp(&a.severity).then(b.reported.total_cmp(&a.reported)).then(a.id.cmp(&b.id))
        });
        found
    }

    /// The items of `layer` whose name, summary or facts hold every word of `find`: the silent and
    /// the grave first, then by name.
    pub fn listed(&self, layer: Layer, find: &str, now: f64) -> Vec<usize> {
        let words: Vec<String> = find.split_whitespace().map(str::to_lowercase).collect();
        let holds = |i: &Item| {
            let all = i.facts.iter().fold(format!("{} {} {}", i.name, i.summary, i.symbol.id()), |t, (n, v)| format!("{t} {n} {v}")).to_lowercase();
            words.iter().all(|w| all.contains(w))
        };
        let mut found: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].layer == layer && holds(&self.items[i])).collect();
        found.sort_by_cached_key(|&i| {
            let item = &self.items[i];
            (std::cmp::Reverse(item.severity), std::cmp::Reverse(self.freshness(item, now)), item.name.to_lowercase(), item.id.clone())
        });
        found
    }

    /// How the team is doing at `now`, or how it was when the server was last heard.
    pub fn team(&self, now: f64) -> TeamCount {
        let at = if let Link::Lost { since } = self.link { since.min(now) } else { now };
        self.items.iter().filter(|i| i.layer == Layer::Team).fold(TeamCount::default(), |mut n, i| {
            match (i.freshness(at), i.place) {
                (Freshness::Live, Some(_)) => n.live += 1,
                (Freshness::Live, None) => n.unplaced += 1,
                _ => n.silent += 1,
            }
            n
        })
    }

    /// Every place the map shows at `now`, to fit a [`Camera`] to.
    pub fn places(&self, now: f64) -> Vec<Place> {
        self.items.iter().filter(|i| i.on_map(now)).filter_map(|i| i.place).chain(self.zones.iter().flat_map(|z| z.ring.iter().copied())).collect()
    }

    /// The next moment after `now` at which something here reads differently without a new
    /// snapshot: a report turns old, or an age in minutes goes up. A view wakes then.
    pub fn next_change(&self, now: f64) -> f64 {
        let minute = (now / 60.0).floor() * 60.0 + 60.0;
        self.items.iter().flat_map(|i| [i.stale_after, i.off_map_after]).flatten().filter(|at| *at > now).fold(minute, f64::min)
    }
}

/// How long ago `at` was, in words: `now`, `4 min ago`, `3 h ago`, `2 days ago`. A time more than a
/// minute ahead is a clock that is wrong somewhere, and says so.
pub fn age(at: f64, now: f64) -> String {
    let s = now - at;
    match s {
        s if s < -60.0 => "clock ahead".into(),
        s if s < 60.0 => "now".into(),
        s if s < 3_600.0 => format!("{:.0} min ago", (s / 60.0).floor()),
        s if s < 172_800.0 => format!("{:.0} h ago", (s / 3_600.0).floor()),
        s => format!("{:.0} days ago", (s / 86_400.0).floor()),
    }
}

/// One mark on the map: an item, or several that lie together.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Places in [`Situation::items`]; more than one is a group.
    pub items: Vec<usize>,
    /// Where it is on screen.
    pub at: Point,
    /// The gravest of them.
    pub severity: Severity,
    /// How many of them are not live.
    pub old: usize,
}

/// From this level on nothing is grouped.
pub const APART_LEVEL: f64 = 12.0;
/// How near two items lie on screen to be one group, in points.
pub const GROUP: f32 = 44.0;

/// What the map draws at `now`, back to front: groups first, then single items by how grave they
/// are, then `selected`. `shown` says which layers are on.
///
/// Below [`APART_LEVEL`], items of one layer closer than [`GROUP`] become one mark. What
/// [calls](Severity::calls) and what is selected is never grouped, and no layer switch hides what
/// calls. Items just outside the window are left out.
pub fn marks(s: &Situation, camera: &Camera, now: f64, shown: impl Fn(Layer) -> bool, selected: Option<&str>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    // Groups grow by the square of the screen they start in, so only the squares around are asked.
    let mut squares: std::collections::HashMap<(i32, i32, Layer), Vec<usize>> = std::collections::HashMap::new();
    let square = |p: Point| ((p.x / GROUP).floor() as i32, (p.y / GROUP).floor() as i32);
    for (i, item) in s.items.iter().enumerate() {
        let (Some(place), true) = (item.place, item.on_map(now)) else { continue };
        let calls = item.severity.calls();
        let at = camera.to_screen(place);
        if !(calls || shown(item.layer)) || !camera.shows(at, GROUP) {
            continue;
        }
        let old = usize::from(s.freshness(item, now) != Freshness::Live);
        let alone = calls || camera.level() >= APART_LEVEL.min(MAX_LEVEL) || selected == Some(item.id.as_str());
        let (x, y) = square(at);
        let joins = if alone {
            None
        } else {
            let around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y, item.layer)));
            around.filter_map(|q| squares.get(&q)).flatten().copied().filter(|&m| (marks[m].at.x - at.x).hypot(marks[m].at.y - at.y) <= GROUP).min()
        };
        match joins {
            Some(m) => {
                let m = &mut marks[m];
                m.items.push(i);
                m.severity = m.severity.max(item.severity);
                m.old += old;
            }
            None => {
                if !alone {
                    squares.entry((x, y, item.layer)).or_default().push(marks.len());
                }
                marks.push(Mark { items: vec![i], at, severity: item.severity, old });
            }
        }
    }
    // A group stands in the middle of its items.
    for m in marks.iter_mut().filter(|m| m.items.len() > 1) {
        let n = m.items.len() as f32;
        let sum = m.items.iter().filter_map(|&i| s.items[i].place).map(|p| camera.to_screen(p)).fold(pt(0.0, 0.0), |a, p| pt(a.x + p.x, a.y + p.y));
        m.at = pt(sum.x / n, sum.y / n);
    }
    let picked = |m: &Mark| m.items.len() == 1 && selected == Some(s.items[m.items[0]].id.as_str());
    marks.sort_by_key(|m| (picked(m), m.items.len() == 1, m.severity));
    marks
}

/// Whether two boxes share any of the screen.
pub fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Where each mark's name goes: beside it, or above or under it, on no other mark or name and on
/// nothing of `kept`. A mark whose name fits nowhere gets none, the selected and the gravest being
/// asked first. `sizes` says of each mark how wide it is itself and how wide its name is, 0 for no
/// name; `height` is a name's.
pub fn names(marks: &[Mark], camera: &Camera, kept: &[Rect], height: f32, sizes: &[(f32, f32)]) -> Vec<Option<Rect>> {
    const GAP: f32 = 3.0;
    let mut taken: Vec<Rect> = marks.iter().zip(sizes).map(|(m, (size, _))| Rect { x: m.at.x - size / 2.0, y: m.at.y - size / 2.0, w: *size, h: *size }).collect();
    taken.extend_from_slice(kept);
    let mut placed = vec![None; marks.len()];
    // `marks` draws the most important last.
    for (i, (m, &(size, w))) in marks.iter().zip(sizes).enumerate().rev() {
        let half = size / 2.0;
        if w <= 0.0 {
            continue;
        }
        let (x, y) = (m.at.x, m.at.y);
        let spots = [(x + half + GAP, y - height / 2.0), (x - half - GAP - w, y - height / 2.0), (x - w / 2.0, y + half + 1.0), (x - w / 2.0, y - half - 1.0 - height)];
        let free = |r: &Rect| {
            let inside = r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= camera.size().0 && r.y + r.h <= camera.size().1;
            inside && !taken.iter().enumerate().any(|(j, t)| j != i && overlap(r, t))
        };
        placed[i] = spots.into_iter().map(|(x, y)| Rect { x, y, w, h: height }).find(free);
        taken.extend(placed[i]);
    }
    placed
}

/// An invented exercise on an invented island, for galleries and tests. No place, person or device
/// in it is real; the sea there is empty.
pub mod example;

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_000_000.0;

    fn place(lat: f64, lon: f64) -> Place {
        Place::new(lat, lon).expect("on the earth")
    }

    fn at(id: &str, lat: f64, lon: f64) -> Item {
        Item::new(id, Layer::Team, Symbol::Person, id, Some(place(lat, lon)), NOW - 30.0)
    }

    fn all(_: Layer) -> bool {
        true
    }

    #[test]
    fn a_report_turns_old_by_itself_and_then_leaves_the_map_but_not_the_list() {
        let i = Item { stale_after: Some(NOW + 60.0), off_map_after: Some(NOW + 600.0), ..at("a", 0.0, 0.0) };
        assert_eq!([0.0, 60.0, 600.0].map(|t| i.freshness(NOW + t)), [Freshness::Live, Freshness::Stale, Freshness::Gone]);
        assert!(i.on_map(NOW + 60.0) && !i.on_map(NOW + 600.0));
        let s = Situation { items: vec![i.clone()], link: Link::Live, ..Situation::default() };
        assert_eq!(s.listed(Layer::Team, "", NOW + 600.0), [0]);
        assert_eq!(s.next_change(NOW + 59.5), NOW + 60.0);
        // A call for help stays, however old.
        assert!(Item { severity: Severity::Mayday, ..i }.on_map(NOW + 1e6));
    }

    #[test]
    fn nothing_is_live_while_the_server_is_out_of_reach() {
        let ends = |id: &str, at_: f64| Item { stale_after: Some(NOW + at_), ..at(id, 0.0, 0.0) };
        let s = Situation { items: vec![ends("a", 60.0), ends("b", -60.0)], link: Link::Lost { since: NOW }, ..Situation::default() };
        let later = NOW + 5_000.0;
        assert_eq!([0, 1].map(|i| s.freshness(&s.items[i], later)), [Freshness::Earlier, Freshness::Stale], "the first would have reported since; the second had stopped");
        assert_eq!(s.team(later), TeamCount { live: 1, silent: 1, unplaced: 0 }, "as it was then");
    }

    #[test]
    fn an_item_without_a_position_is_listed_and_never_drawn() {
        let s = Situation { items: vec![Item { place: None, severity: Severity::Mayday, ..at("a", 0.0, 0.0) }], link: Link::Live, ..Situation::default() };
        assert!(marks(&s, &Camera::fit((400.0, 300.0), &[]), NOW, all, None).is_empty());
        assert_eq!((s.attention(), s.places(NOW).len(), s.team(NOW).unplaced), (vec![0], 0, 1));
    }

    #[test]
    fn what_calls_for_help_comes_gravest_and_newest_first() {
        let call = |id: &str, severity, ago: f64| Item { severity, reported: NOW - ago, ..at(id, 0.0, 0.0) };
        let items = vec![call("old", Severity::Mayday, 900.0), call("note", Severity::Safety, 1.0), call("urgent", Severity::Urgent, 1.0), call("new", Severity::Mayday, 5.0)];
        let s = Situation { items, ..Situation::default() };
        assert_eq!(s.attention(), [3, 0, 2]);
    }

    #[test]
    fn neighbours_are_one_mark_far_out_and_apart_close_in() {
        let mut items: Vec<Item> = (0..6).map(|i| at(&format!("p{i}"), -32.0, -20.0 + f64::from(i) * 0.001)).collect();
        items[2].stale_after = Some(NOW - 1.0);
        items[4].severity = Severity::Mayday;
        items.push(Item { layer: Layer::Markers, ..at("post", -32.0, -20.0) });
        let s = Situation { items, link: Link::Live, ..Situation::default() };
        let far = Camera::new((800.0, 600.0), place(-32.0, -20.0), 8.0);
        let m = marks(&s, &far, NOW, all, Some("p1"));
        let ids: Vec<Vec<usize>> = m.iter().map(|m| m.items.clone()).collect();
        assert_eq!(ids, [vec![0, 2, 3, 5], vec![6], vec![4], vec![1]], "a group, the marker, the call, the selected one on top");
        assert_eq!(m[0].old, 1);
        let near = Camera::new((800.0, 600.0), place(-32.0, -20.0), 14.0);
        assert_eq!(marks(&s, &near, NOW, all, None).len(), 7);
        // Switched off, the team goes; the call stays.
        let off = marks(&s, &near, NOW, |l| l == Layer::Markers, None);
        assert_eq!(off.iter().map(|m| m.items[0]).collect::<Vec<_>>(), [6, 4]);
    }

    #[test]
    fn two_thousand_items_are_grouped_without_losing_one() {
        let items = (0..2_000).map(|i| at(&format!("p{i}"), -32.0 + f64::from(i % 50) * 0.01, -20.0 + f64::from(i / 50) * 0.01)).collect();
        let s = Situation { items, link: Link::Live, ..Situation::default() };
        let c = Camera::fit((800.0, 600.0), &s.places(NOW));
        let m = marks(&s, &c, NOW, all, None);
        assert_eq!(m.iter().map(|m| m.items.len()).sum::<usize>(), 2_000);
        assert!(m.len() < 300, "{}", m.len());
    }

    #[test]
    fn names_lie_on_no_mark_and_on_no_other_name() {
        let camera = Camera::new((400.0, 300.0), place(0.0, 0.0), 10.0);
        let mark = |x: f32, y: f32, severity| Mark { items: vec![0], at: pt(x, y), severity, old: 0 };
        let marks = [mark(100.0, 100.0, Severity::None), mark(130.0, 100.0, Severity::None), mark(390.0, 150.0, Severity::None), mark(115.0, 112.0, Severity::Mayday)];
        let kept = Rect { x: 135.0, y: 104.0, w: 80.0, h: 16.0 };
        let n = names(&marks, &camera, &[kept], 16.0, &[(24.0, 70.0); 4]);
        assert!(n.iter().flatten().all(|r| !overlap(r, &kept)));
        assert!(n[3].is_some(), "the gravest is named first");
        assert!(n[2].is_some_and(|r| r.x < 390.0), "at the edge the name goes to the other side");
        let boxes: Vec<Rect> = n.iter().flatten().copied().collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(boxes[i + 1..].iter().all(|b| !overlap(a, b)));
        }
    }

    #[test]
    fn a_sector_points_where_the_sensor_looks() {
        let from = place(-32.0, -20.0);
        let east = Sector { azimuth: 90.0, width: 20.0, reach: Reach::Measured(500.0) }.outline(from);
        assert_eq!(east[0], from);
        assert!(east[1..].iter().all(|p| (from.metres_to(*p) - 500.0).abs() < 0.1 && (79.9..=100.1).contains(&from.bearing_to(*p))));
        assert!(Sector { azimuth: 0.0, width: 20.0, reach: Reach::Unknown }.outline(from).is_empty());
        let round = Sector { azimuth: 0.0, width: 360.0, reach: Reach::Limit(500.0) }.outline(from);
        assert!(round.iter().all(|p| from.metres_to(*p) > 499.0), "all round has no corner in the middle");
    }

    #[test]
    fn a_list_finds_by_every_word_and_puts_the_silent_first() {
        let mut items = vec![at("Birch", 0.0, 0.0), at("Alder", 0.0, 0.0), at("Cedar", 0.0, 0.0)];
        items[2].stale_after = Some(NOW - 5.0);
        items[1].facts.push(("Team".into(), "Harbour".into()));
        let s = Situation { items, link: Link::Live, ..Situation::default() };
        assert_eq!(s.listed(Layer::Team, "", NOW), [2, 1, 0]);
        assert_eq!(s.listed(Layer::Team, "HARBOUR al", NOW), [1]);
        assert!(s.listed(Layer::Events, "", NOW).is_empty());
    }

    #[test]
    fn a_zone_over_the_date_line_has_its_middle_inside() {
        let ring = vec![place(-17.0, 179.0), place(-17.0, -179.0), place(-18.0, -179.0), place(-18.0, 179.0)];
        let z = Zone { id: "z".into(), name: "Z".into(), summary: String::new(), severity: Severity::None, ring };
        let m = z.middle().expect("a middle");
        assert!((m.lat() + 17.5).abs() < 1e-9 && m.lon().abs() > 179.9);
    }

    #[test]
    fn ages_read_as_a_person_says_them() {
        assert_eq!([0.0, 59.0, 60.0, 3_599.0, 7_300.0, 200_000.0, -30.0, -90.0].map(|s| age(NOW - s, NOW)), ["now", "now", "1 min ago", "59 min ago", "2 h ago", "2 days ago", "now", "clock ahead"]);
    }

    #[test]
    fn every_symbol_has_an_id_of_its_own() {
        for (id, s) in Symbol::ALL {
            assert_eq!((Symbol::parse(id), s.id()), (Some(s), id));
        }
        assert_eq!(Symbol::parse("spaceship"), None);
    }

    #[test]
    fn the_example_shows_every_state() {
        let (s, now) = (example::exercise(), example::NOW);
        assert_eq!(s.attention().len(), 3);
        let t = s.team(now);
        assert!(t.live > 3 && t.silent > 0 && t.unplaced > 0, "{t:?}");
        let mut ids: Vec<&str> = s.items.iter().map(|i| i.id.as_str()).chain(s.zones.iter().map(|z| z.id.as_str())).collect();
        ids.sort_unstable();
        assert!(ids.windows(2).all(|w| w[0] != w[1]));
        let land = &example::island().shapes[0];
        assert!(land.closed && land.path.len() > 20);
    }
}
