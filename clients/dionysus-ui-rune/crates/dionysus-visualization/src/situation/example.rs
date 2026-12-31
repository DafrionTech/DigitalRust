use super::{Item, Layer, Link, Reach, Sector, Severity, Situation, Symbol, Zone};
use crate::map::{BaseMap, Ground, Place, Shape};

/// The moment [`exercise`] is a picture of: 2026-11-28, 12:00 UTC.
pub const NOW: f64 = 1_795_867_200.0;

/// The island's middle, in the open South Atlantic.
const HOME: (f64, f64) = (-32.0, -20.0);

/// `east` and `south` of the island's middle, in units of a hundredth of its half width.
fn at(east: f64, south: f64) -> Place {
    const UNIT: f64 = 0.0009;
    Place::new(HOME.0 - south * UNIT, HOME.1 + east * UNIT * 1.18).expect("near the island")
}

fn path(points: &[(f64, f64)]) -> Vec<Place> {
    points.iter().map(|&(x, y)| at(x, y)).collect()
}

/// The invented island: its coast, woods, a lake, a town, roads and a track.
pub fn island() -> BaseMap {
    let area = |ground, name: &str, points: &[(f64, f64)]| Shape { ground, name: name.into(), path: path(points), closed: true };
    let line = |ground, name: &str, points: &[(f64, f64)]| Shape { ground, name: name.into(), path: path(points), closed: false };
    let shapes = vec![
        area(
            Ground::Land,
            "Sample Island",
            &[
                (-92.0, -12.0), (-86.0, -30.0), (-70.0, -41.0), (-58.0, -58.0), (-38.0, -64.0), (-20.0, -58.0), (-8.0, -66.0), (14.0, -71.0), (33.0, -62.0), (41.0, -48.0), (60.0, -44.0), (71.0, -31.0),
                (69.0, -18.0), (83.0, -7.0), (91.0, 10.0), (84.0, 26.0), (66.0, 31.0), (59.0, 45.0), (42.0, 57.0), (24.0, 55.0), (15.0, 43.0), (6.0, 40.0), (-1.0, 47.0), (-9.0, 61.0), (-29.0, 66.0),
                (-46.0, 57.0), (-52.0, 42.0), (-68.0, 37.0), (-81.0, 22.0), (-83.0, 6.0),
            ],
        ),
        area(Ground::Land, "Little Sample", &[(104.0, 40.0), (112.0, 36.0), (119.0, 43.0), (115.0, 53.0), (106.0, 52.0)]),
        area(Ground::Green, "North Wood", &[(-50.0, -46.0), (-33.0, -53.0), (-14.0, -47.0), (0.0, -51.0), (12.0, -40.0), (4.0, -24.0), (-14.0, -18.0), (-34.0, -22.0), (-49.0, -31.0)]),
        area(Ground::Green, "West Wood", &[(-74.0, 2.0), (-62.0, -4.0), (-49.0, 6.0), (-47.0, 21.0), (-58.0, 28.0), (-71.0, 18.0)]),
        area(Ground::Water, "Long Lake", &[(29.0, -34.0), (37.0, -37.0), (43.0, -29.0), (48.0, -17.0), (45.0, -7.0), (38.0, -9.0), (36.0, -21.0)]),
        area(Ground::Built, "Harbour Town", &[(-10.0, 24.0), (3.0, 21.0), (17.0, 24.0), (21.0, 34.0), (14.0, 39.0), (5.0, 36.0), (-3.0, 40.0), (-11.0, 35.0)]),
        area(Ground::Built, "Upper Farm", &[(58.0, -8.0), (66.0, -9.0), (68.0, -2.0), (60.0, 0.0)]),
        line(Ground::Water, "", &[(43.0, -7.0), (40.0, 6.0), (44.0, 18.0), (39.0, 30.0), (42.0, 57.0)]),
        line(Ground::Road, "Coast Road", &[(-76.0, 14.0), (-60.0, 32.0), (-42.0, 34.0), (-26.0, 40.0), (-10.0, 31.0), (4.0, 28.0), (20.0, 30.0), (40.0, 24.0), (58.0, 18.0), (72.0, 8.0), (62.0, -5.0)]),
        line(Ground::Road, "Wood Road", &[(4.0, 28.0), (0.0, 10.0), (-10.0, -4.0), (-12.0, -20.0), (-24.0, -36.0), (-30.0, -58.0)]),
        line(Ground::Track, "", &[(-10.0, -4.0), (12.0, -12.0), (24.0, -28.0), (22.0, -48.0), (12.0, -64.0)]),
        line(Ground::Track, "", &[(-42.0, 34.0), (-40.0, 14.0), (-28.0, 2.0), (-10.0, -4.0)]),
    ];
    BaseMap { shapes, credit: "Invented map, not a real place".into() }
}

/// The invented exercise: a storm night with three calls for help, a team that mostly reports, two
/// members who fell silent and one without a position.
pub fn exercise() -> Situation {
    let ago = |minutes: f64| NOW - minutes * 60.0;
    let fact = |n: &str, v: &str| (n.to_owned(), v.to_owned());
    // A team member's report holds for ten minutes and leaves the map after three hours.
    let team = |id: &str, symbol, name: &str, summary: &str, place: Option<Place>, minutes: f64| Item {
        summary: summary.into(),
        stale_after: Some(ago(minutes) + 600.0),
        off_map_after: Some(ago(minutes) + 10_800.0),
        ..Item::new(id, Layer::Team, symbol, name, place, ago(minutes))
    };
    let event = |id: &str, symbol, severity, name: &str, summary: &str, place, minutes: f64| Item { summary: summary.into(), severity, ..Item::new(id, Layer::Events, symbol, name, Some(place), ago(minutes)) };
    let marker = |id: &str, symbol, name: &str, summary: &str, place| Item { summary: summary.into(), ..Item::new(id, Layer::Markers, symbol, name, Some(place), ago(95.0)) };
    let items = vec![
        Item {
            severity: Severity::Mayday,
            trail: path(&[(-24.0, -52.0), (-27.0, -47.0), (-31.0, -45.0), (-33.0, -41.0), (-37.0, -38.0)]),
            accuracy: Some(40.0),
            facts: vec![fact("Team", "Search 2"), fact("Battery", "18 %"), fact("Message", "Fallen, leg injured, cannot walk")],
            ..team("t-heron", Symbol::Person, "Heron", "SOS: fallen, cannot walk", Some(at(-37.0, -38.0)), 2.0)
        },
        Item { facts: vec![fact("Reported by", "Otter"), fact("People", "4")], ..event("e-1", Symbol::Flood, Severity::Urgent, "Water in the cellar", "Four people need pumping help", at(11.0, 33.0), 7.0) },
        Item { facts: vec![fact("Reported by", "Falcon")], ..event("e-2", Symbol::Medic, Severity::Urgent, "Medicine needed", "Insulin for one person, today", at(63.0, -4.0), 21.0) },
        event("e-3", Symbol::Alert, Severity::Safety, "Tree across the road", "Wood Road is blocked for cars", at(-11.5, -14.0), 48.0),
        event("e-4", Symbol::Group, Severity::Routine, "School is open", "Room for 60 people", at(-4.0, 30.0), 80.0),
        Item { facts: vec![fact("Team", "Search 2"), fact("Battery", "64 %")], ..team("t-otter", Symbol::Person, "Otter", "Search 2", Some(at(-22.0, -30.0)), 1.0) },
        Item { facts: vec![fact("Team", "Search 1"), fact("Battery", "71 %")], ..team("t-badger", Symbol::Person, "Badger", "Search 1", Some(at(-3.0, -40.0)), 3.0) },
        Item { facts: vec![fact("Team", "Search 1"), fact("Battery", "9 % at the last report")], ..team("t-wren", Symbol::Person, "Wren", "Search 1", Some(at(14.0, -53.0)), 34.0) },
        Item { course: Some(318.0), facts: vec![fact("Team", "Medical"), fact("Speed", "32 km/h")], ..team("t-ambulance", Symbol::Medic, "Ambulance 1", "On the way to Heron", Some(at(-2.0, 7.0)), 0.5) },
        Item { course: Some(75.0), facts: vec![fact("Team", "Supply"), fact("Speed", "41 km/h")], ..team("t-truck", Symbol::Vehicle, "Truck 4", "Blankets for the school", Some(at(-44.0, 33.5)), 4.0) },
        team("t-van", Symbol::Vehicle, "Van 2", "Watching the south shore", Some(at(-21.0, 54.0)), 52.0),
        Item { facts: vec![fact("Team", "Supply")], ..team("t-falcon", Symbol::Person, "Falcon", "No position: location is off", None, 2.0) },
        Item {
            course: Some(290.0),
            sector: Some(Sector { azimuth: 305.0, width: 38.0, reach: Reach::Limit(1_600.0) }),
            facts: vec![fact("Team", "Search 2"), fact("Height", "90 m")],
            ..team("t-drone", Symbol::Drone, "Drone 1", "Searching North Wood", Some(at(-17.0, -26.0)), 0.2)
        },
        marker("m-post", Symbol::Infrastructure, "Command post", "Harbour office", at(3.0, 34.0)),
        marker("m-relay", Symbol::Antenna, "Relay hill", "Mesh relay, battery until morning", at(21.0, -20.0)),
        marker("m-landing", Symbol::Marker, "Landing place", "Field for the helicopter", at(-26.0, 22.0)),
    ];
    let zone = |id: &str, name: &str, summary: &str, severity, points: &[(f64, f64)]| Zone { id: id.into(), name: name.into(), summary: summary.into(), severity, ring: path(points) };
    let zones = vec![
        zone("z-search", "Search area B", "Search 2, until 14:00", Severity::None, &[(-54.0, -56.0), (-14.0, -62.0), (-9.0, -22.0), (-50.0, -18.0)]),
        zone("z-flood", "Flooded streets", "Do not enter by car", Severity::Urgent, &[(5.0, 27.0), (22.0, 22.0), (27.0, 37.0), (15.0, 44.0), (6.0, 38.0)]),
    ];
    Situation { name: "Storm exercise".into(), items, zones, link: Link::Live }
}
