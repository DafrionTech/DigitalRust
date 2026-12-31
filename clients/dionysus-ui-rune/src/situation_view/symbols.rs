//! The map's symbols, drawn for Dionysus: thin lines on a 16 unit square, one per [`Symbol`].

use crate::components::icons::icon;
use dionysus_visualization::situation::Symbol;
use rune::Icon;

icon!(MARKER, "1.5", r#"<path d="M8 14s4.5-4.3 4.5-7.6a4.5 4.5 0 0 0-9 0C3.5 9.7 8 14 8 14Z"/><circle cx="8" cy="6.4" r="1.5"/>"#);
icon!(FRIENDLY, "1.6", r#"<rect x="2.25" y="4.25" width="11.5" height="7.5" rx=".5"/>"#);
icon!(HOSTILE, "1.6", r#"<path d="m8 1.9 6.1 6.1L8 14.1 1.9 8Z"/>"#);
icon!(NEUTRAL, "1.6", r#"<rect x="3" y="3" width="10" height="10" rx=".5"/>"#);
icon!(UNKNOWN, "1.5", r#"<path d="M5.6 6.1A2.4 2.4 0 1 1 8.9 8.3c-.6.3-.9.7-.9 1.4v.4"/><path d="M8 12.6v.1"/>"#);
icon!(VEHICLE, "1.5", r#"<path d="M2.25 11V8.4l1.5-3.6a1 1 0 0 1 .9-.6h6.7a1 1 0 0 1 .9.6l1.5 3.6V11a.75.75 0 0 1-.75.75H3A.75.75 0 0 1 2.25 11Z"/><path d="M2.5 8.2h11M4.6 10v.1M11.4 10v.1"/>"#);
icon!(DRONE, "1.4", r#"<circle cx="4" cy="4" r="1.9"/><circle cx="12" cy="4" r="1.9"/><circle cx="4" cy="12" r="1.9"/><circle cx="12" cy="12" r="1.9"/><path d="m5.4 5.4 5.2 5.2M10.6 5.4l-5.2 5.2"/>"#);
icon!(ANIMAL, "1.5", r#"<path d="M8 8.2c1.9 0 3.4 1.7 3.4 3.3 0 1.2-1 1.7-1.9 1.4-1-.3-2-.3-3 0-.9.3-1.9-.2-1.9-1.4 0-1.6 1.5-3.3 3.4-3.3Z"/><path d="M3.3 7.3v.4M6.2 3.9v.6M9.8 3.9v.6M12.7 7.3v.4" stroke-width="2.2"/>"#);
icon!(SENSOR, "1.5", r#"<circle cx="8" cy="8" r="5.75"/><path d="M8 8 12 4"/><path d="M8 5.2A2.8 2.8 0 1 0 10.8 8"/>"#);
icon!(RADIO, "1.5", r#"<rect x="4.5" y="5.25" width="7" height="8.5" rx="1"/><path d="M6.25 5.25V1.9M6.6 8h2.8M6.6 10.6h.1M9.3 10.6h.1"/>"#);
icon!(ANTENNA, "1.5", r#"<path d="M8 7.2V14M5.5 14h5"/><circle cx="8" cy="5.6" r="1.3"/><path d="M4.6 9a4.8 4.8 0 0 1 0-6.8M11.4 9a4.8 4.8 0 0 0 0-6.8"/>"#);
icon!(CAMERA, "1.5", r#"<path d="M2 6a1 1 0 0 1 1-1h2l1-1.75h4L11 5h2a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1Z"/><circle cx="8" cy="8.7" r="2.2"/>"#);
icon!(FIRE, "1.5", r#"<path d="M8.4 1.8c.4 2.4 3.9 4 3.9 7.7A4.3 4.3 0 0 1 8 14a4.3 4.3 0 0 1-4.3-4.4c0-1.7.9-2.8 1.8-3.7.2 1 .7 1.6 1.4 1.9-.2-2.3.2-4.3 1.5-6Z"/>"#);
icon!(FLOOD, "1.5", r#"<path d="m2.8 6.6 5.2-4.3 5.2 4.3M4.3 5.5v3M11.7 5.5v3"/><path d="M1.8 11c1.03 0 1.03-.9 2.07-.9s1.03.9 2.07.9 1.03-.9 2.06-.9 1.04.9 2.07.9 1.03-.9 2.07-.9 1.03.9 2.06.9M1.8 13.7c1.03 0 1.03-.9 2.07-.9s1.03.9 2.07.9 1.03-.9 2.06-.9 1.04.9 2.07.9 1.03-.9 2.07-.9 1.03.9 2.06.9"/>"#);
icon!(PERSON, "1.5", r#"<circle cx="8" cy="5" r="2.6"/><path d="M3 13.6c.4-2.7 2.4-4.2 5-4.2s4.6 1.5 5 4.2"/>"#);
icon!(GROUP, "1.4", r#"<circle cx="6" cy="5.3" r="2.2"/><path d="M1.9 13c.3-2.4 1.9-3.7 4.1-3.7s3.8 1.3 4.1 3.7M10.2 3.3a2.2 2.2 0 0 1 0 4.1M11.7 9.6c1.3.5 2.2 1.7 2.4 3.4"/>"#);
icon!(BUILDING, "1.5", r#"<path d="M3.25 13.75V3a.75.75 0 0 1 .75-.75h5a.75.75 0 0 1 .75.75v10.75M9.75 6.5h2.25a.75.75 0 0 1 .75.75v6.5M1.75 13.75h12.5"/><path d="M5.5 5h2M5.5 7.6h2M5.5 10.2h2"/>"#);
icon!(MEDIC, "1.6", r#"<path d="M6.25 2.5h3.5v3.75h3.75v3.5H9.75v3.75h-3.5V9.75H2.5v-3.5h3.75Z"/>"#);
icon!(ALERT, "1.8", r#"<path d="M8 2.8v6.2M8 12.6v.1"/>"#);
icon!(TASK, "1.5", r#"<rect x="3" y="3" width="10" height="11" rx="1.2"/><path d="M6 3V1.9h4V3M5.6 8.7l1.7 1.7 3.2-3.4"/>"#);
icon!(PICTURE, "1.5", r#"<rect x="2" y="3" width="12" height="10" rx="1.2"/><path d="m2.5 11.5 3.2-3.3 2.5 2.3 2-1.8 3.3 2.8"/><path d="M10.6 5.9v.1" stroke-width="2"/>"#);

icon!(ZONE, "1.5", r#"<path d="M3 5.2 8.6 2.6l4.6 3.6-1.3 6.6-7 .6Z" stroke-dasharray="2.2 1.8"/>"#);

/// The drawing of `s`.
pub fn symbol(s: Symbol) -> &'static Icon {
    match s {
        Symbol::Marker => &MARKER,
        Symbol::Friendly => &FRIENDLY,
        Symbol::Hostile => &HOSTILE,
        Symbol::Neutral => &NEUTRAL,
        Symbol::Unknown => &UNKNOWN,
        Symbol::Vehicle => &VEHICLE,
        Symbol::Drone => &DRONE,
        Symbol::Animal => &ANIMAL,
        Symbol::Sensor => &SENSOR,
        Symbol::Radio => &RADIO,
        Symbol::Antenna => &ANTENNA,
        Symbol::Camera => &CAMERA,
        Symbol::Fire => &FIRE,
        Symbol::Flood => &FLOOD,
        Symbol::Person => &PERSON,
        Symbol::Group => &GROUP,
        Symbol::Infrastructure => &BUILDING,
        Symbol::Medic => &MEDIC,
        Symbol::Alert => &ALERT,
        Symbol::Task => &TASK,
        Symbol::Picture => &PICTURE,
    }
}
