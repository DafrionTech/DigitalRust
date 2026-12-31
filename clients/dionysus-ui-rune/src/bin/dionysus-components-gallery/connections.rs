//! Connections: names and marks that belong together.

use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::illustrations::{EnrichmentOrbit, IntegrationBeam, IntegrationBeamState, IntegrationGrid, LogoCluster, Mark, ModelOrbit, ModelOrbitState, ModelWheel, ModelWheelState};
use dionysus_ui_rune::components::{Weight, small_button};
use dionysus_ui_rune::render::Skin;
use rune::{El, Icon, Tx, col, row};

pub const ITEMS: &[Item] = &[
    Item { slug: "integration-beam", name: "Integration beam", draw: beams },
    Item { slug: "integration-grid", name: "Integration grid", draw: grid },
    Item { slug: "logo-cluster", name: "Logo cluster", draw: cluster },
    Item { slug: "model-orbit", name: "Model orbit", draw: orbit },
    Item { slug: "model-wheel", name: "Model wheel", draw: wheel },
    Item { slug: "enrichment-orbit", name: "Enrichment orbit", draw: enrichment },
];

/// A generic glyph: plain shapes on a 16 unit square.
macro_rules! shape {
    ($name:ident, $body:literal) => {
        static $name: Icon = Icon { name: concat!("sample-", stringify!($name)), view: 16.0, body: $body };
    };
}
shape!(PEAK, r#"<path fill="currentColor" d="M1.5 13 6 4.5l2.6 4.6L10 7l4.5 6z"/>"#);
shape!(HALVES, r#"<path fill="currentColor" d="M7.2 2a6 6 0 0 0 0 12zM8.8 2a6 6 0 0 1 0 12z"/>"#);
shape!(ORBIT, r#"<circle cx="8" cy="8" r="2.6" fill="currentColor"/><circle cx="8" cy="8" r="5.8" fill="none" stroke="currentColor" stroke-width="1.5"/>"#);
shape!(STEPS, r#"<path fill="currentColor" d="M2 10h4v4H2zM6 6h4v8H6zM10 2h4v12h-4z"/>"#);
shape!(LEAF, r#"<path fill="currentColor" d="M2.5 13.5C2.5 6 7 2.5 13.5 2.5c0 7-4 11-11 11z"/>"#);
shape!(TILES, r#"<path fill="currentColor" d="M2 2h5.2v5.2H2zM8.8 8.8H14V14H8.8z"/><circle cx="11.4" cy="4.6" r="2.6" fill="currentColor"/><circle cx="4.6" cy="11.4" r="2.6" fill="currentColor"/>"#);
shape!(WAVE, r#"<path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" d="M2 6c2-3 4-3 6 0s4 3 6 0M2 11c2-3 4-3 6 0s4 3 6 0"/>"#);
shape!(HEX, r#"<path fill="currentColor" fill-rule="evenodd" d="m8 1.5 5.6 3.25v6.5L8 14.5l-5.6-3.25v-6.5zM8 5.6A2.4 2.4 0 1 0 8 10.4 2.4 2.4 0 0 0 8 5.6z"/>"#);
shape!(BOLT, r#"<path fill="currentColor" d="M9.5 1.5 3 9h4l-.8 5.5L13 7H8.8z"/>"#);
shape!(ARCH, r#"<path fill="currentColor" d="M2 14V8a6 6 0 0 1 12 0v6h-3.4V8a2.6 2.6 0 0 0-5.2 0v6z"/>"#);

/// Invented names; the last two have no glyph.
pub const MARKS: [Mark; 12] = [
    Mark::new("Northwind").icon(&PEAK),
    Mark::new("Halden").icon(&HALVES),
    Mark::new("Orrery").icon(&ORBIT),
    Mark::new("Pellworth").icon(&STEPS),
    Mark::new("Fernlea").icon(&LEAF),
    Mark::new("Quadrille").icon(&TILES),
    Mark::new("Tidewater").icon(&WAVE),
    Mark::new("Hexham").icon(&HEX),
    Mark::new("Voltaro").icon(&BOLT),
    Mark::new("Archway").icon(&ARCH),
    Mark::new("Marlowe"),
    Mark::new("Sundby"),
];

/// The product in the middle of the drawings.
const ACORN: Mark = Mark::new("Acorn").icon(&PETALS);
shape!(PETALS, r#"<path fill="currentColor" d="M8 8C5.6 6.4 5.2 3 8 1c2.8 2 2.4 5.4 0 7zM8 8c1.6-2.4 5-2.8 7 0-2 2.8-5.4 2.4-7 0zM8 8c2.4 1.6 2.8 5 0 7-2.8-2-2.4-5.4 0-7zM8 8c-1.6 2.4-5 2.8-7 0 2-2.8 5.4-2.4 7 0z"/>"#);

/// The marks in the look's own colours.
pub fn tinted(k: &Skin) -> Vec<Mark> {
    let tints = [k.accent, k.c.success.fg, k.c.warning.fg, k.c.danger.fg, k.link, k.c.info.fg];
    MARKS.iter().enumerate().map(|(i, m)| m.clone().tint(tints[i % tints.len()])).collect()
}

/// What this group's items remember.
pub struct Demo {
    wide: IntegrationBeamState,
    narrow: IntegrationBeamState,
    orbit: ModelOrbitState,
    wheel: ModelWheelState,
    clusters: u32,
}

impl Default for Demo {
    fn default() -> Demo {
        let mut narrow = IntegrationBeamState::new(3, 3);
        narrow.set_on(4, false);
        Demo { wide: IntegrationBeamState::new(3, 3), narrow, orbit: ModelOrbitState::default(), wheel: ModelWheelState::new(&MARKS[..9]), clusters: 0 }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        // `|`, so every one of them is told the time.
        self.wide.poll(now, tx) | self.narrow.poll(now, tx) | self.orbit.poll(now, tx) | self.wheel.poll(now, tx)
    }
}

fn beams(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let (d, m) = (&s.connections, tinted(k));
    let wide = IntegrationBeam::new("wide", ACORN, &m[..3], &m[3..6], &d.wide, |s: &mut Gallery| &mut s.connections.wide).build(k);
    let narrow = IntegrationBeam::new("narrow", ACORN, &m[..3], &m[5..8], &d.narrow, |s: &mut Gallery| &mut s.connections.narrow).build(k);
    states(k, [state(k, "Senders on the left, receivers on the right; press one to pause it", wide), state(k, "In a narrow place, with one paused", col().w(340.0).child(narrow))])
}

fn grid(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let m = tinted(k);
    states(k, [state(k, "Nine columns", IntegrationGrid::new(&m, ACORN).build(k)), state(k, "Five columns, smaller", IntegrationGrid::new(&m, ACORN).columns(5).width(340.0).build(k))])
}

fn cluster(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    // A new key builds it afresh, so it plays again.
    let key = format!("cluster{}", s.connections.clusters);
    let again = small_button(k, "Play again", None, Weight::Secondary).on_press(|s: &mut Gallery| s.connections.clusters += 1);
    states(k, [state(k, "Out of the middle, then turning slowly", row().child(LogoCluster::new(&tinted(k), ACORN).width(360.0).build(k).key(key).transition(rune::Transition::none()))), row().child(again)])
}

fn orbit(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "Drag it sideways, or focus it and use the arrow keys", ModelOrbit::new("orbit", &tinted(k)[..8], &s.connections.orbit, |s: &mut Gallery| &mut s.connections.orbit).build(k))])
}

fn wheel(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "Rolls on by itself, or spin it", ModelWheel::new("wheel", &s.connections.wheel, |s: &mut Gallery| &mut s.connections.wheel).build(k))])
}

fn enrichment(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "Two comets and three data nodes", row().child(EnrichmentOrbit::new(ACORN).width(400.0).build(k)))])
}
