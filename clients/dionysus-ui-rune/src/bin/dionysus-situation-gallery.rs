//! The Situational Awareness gallery (ADR-036): an invented exercise on an invented island. No
//! place, person or device in it is real.
//! `cargo run --bin dionysus-situation-gallery`; headless: `-- --scene NAME --snap out.png`, with
//! `--look yara|r3akt|…`. Keys on the map: arrows pan, + and − zoom, 0 shows everything.
//!
//! The clock runs from the exercise's own moment, so reports turn old while it is open. The bar
//! at the foot cuts the link, brings it back with a new picture and changes the theme.
//!
//! With `--features map` it takes map packs, which it reads where they are:
//! `cargo run --release --features map --bin dionysus-situation-gallery -- PACK.pmtiles …`. The
//! exercise then plays in the middle of the first one; the people in it stay invented. Without a
//! pack or a scene it shows that there is no map. Headless, a pack's tiles take real time to come:
//! `-- PACK.pmtiles --scene halifax --bare --still --realtime --at 3 --settle --snap out.png`.

#![forbid(unsafe_code)]

use dionysus_theme::{Look, ThemeId};
use dionysus_ui_rune::components::{Button, ButtonKind, small};
use dionysus_ui_rune::render::Skin;
use dionysus_ui_rune::situation_view::{Act, SituationState, SituationView};
use dionysus_visualization::map::{BaseMap, Place};
use dionysus_visualization::situation::example::{NOW, exercise, island};
use dionysus_visualization::situation::{Item, Layer, Link, Severity, Situation};
use rune::{AppSpec, Cx, El, Tx, col, el, row, text};
#[cfg(feature = "map")]
use {
    dionysus_map_pack::{Pack, Refusal},
    dionysus_theme::Appearance,
    dionysus_ui_rune::map_view::install,
    std::sync::{Arc, OnceLock},
};

struct Gallery {
    look: Look,
    s: Situation,
    state: SituationState,
    base: Option<BaseMap>,
    /// Where the exercise plays, in degrees north and east of its island.
    moved: (f64, f64),
    /// The ground is these packs; none while the host says nothing of packs.
    #[cfg(feature = "map")]
    packs: Option<&'static Packs>,
    /// Seconds since the exercise's moment.
    passed: f64,
    bar: bool,
    /// What an action did.
    said: String,
}

/// The packs that opened, and those that did not: their names and why.
#[cfg(feature = "map")]
#[derive(Default)]
struct Packs {
    open: Vec<Arc<Pack>>,
    refused: Vec<(String, Refusal)>,
}

/// What the command line names. It is opened once, for the window and for what draws it.
#[cfg(feature = "map")]
fn packs() -> &'static Packs {
    static PACKS: OnceLock<Packs> = OnceLock::new();
    PACKS.get_or_init(|| {
        let mut packs = Packs::default();
        let mut args = rune::extra_args().iter();
        while let Some(arg) = args.next() {
            if ["--look", "--config-dir"].contains(&arg.as_str()) {
                args.next();
            } else if !arg.starts_with("--") {
                let path = std::path::Path::new(arg);
                match Pack::open(path) {
                    Ok(pack) => packs.open.push(Arc::new(pack)),
                    Err(why) => packs.refused.push((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), why)),
                }
            }
        }
        packs
    })
}

impl Gallery {
    fn new() -> Gallery {
        let mut g = Gallery { look: Look::new(ThemeId::Yara, ThemeId::Yara.appearances()[0]), s: Situation::default(), state: SituationState::default(), base: Some(island()), moved: (0.0, 0.0), #[cfg(feature = "map")] packs: None, passed: 0.0, bar: true, said: String::new() };
        g.arrives(exercise());
        g
    }

    /// `place` of the island, where the exercise plays now.
    fn at(&self, place: Place) -> Place {
        Place::new(place.lat() + self.moved.0, place.lon() + self.moved.1).expect("on the earth")
    }

    fn exercise(&self) -> Situation {
        let mut s = exercise();
        for i in &mut s.items {
            i.place = i.place.map(|p| self.at(p));
            i.trail.iter_mut().for_each(|p| *p = self.at(*p));
        }
        s.zones.iter_mut().flat_map(|z| &mut z.ring).for_each(|p| *p = self.at(*p));
        s
    }

    /// The exercise, on the packs' ground and around `middle`.
    #[cfg(feature = "map")]
    fn play_at(&mut self, lat: f64, lon: f64) {
        (self.base, self.packs, self.moved) = (None, Some(packs()), (lat + 32.0, lon + 20.0));
        self.state = SituationState::default();
        self.arrives(self.exercise());
    }

    /// Dafrion, the exercise over Halifax.
    #[cfg(feature = "map")]
    fn halifax(&mut self, appearance: Appearance) {
        self.look = Look::new(ThemeId::Dafrion, appearance);
        self.play_at(44.65, -63.57);
    }

    /// From so far out that the map's woods and built areas are ESA WorldCover's.
    #[cfg(feature = "map")]
    fn far_out(&mut self, appearance: Appearance) {
        self.halifax(appearance);
        self.state.map.show([-66.0, -61.0].map(|lon| Place::new(44.65, lon).expect("Nova Scotia")).into());
    }

    fn now(&self) -> f64 {
        NOW + self.passed
    }

    /// A new picture from the host.
    fn arrives(&mut self, next: Situation) {
        self.state.update(&next, self.now());
        self.s = next;
    }

    fn theme(&mut self, t: ThemeId) {
        self.look = Look::new(t, t.appearances()[0]);
    }

    fn pick(&mut self, id: &str) {
        self.state.select(&self.s, Some(id));
    }

    /// The link goes, or comes back with everybody's newest report.
    fn cut(&mut self) {
        let now = self.now();
        if self.s.link == Link::Live {
            self.s.link = Link::Lost { since: now };
            return;
        }
        let mut next = self.s.clone();
        next.link = Link::Live;
        for i in next.items.iter_mut().filter(|i| i.stale_after.is_some_and(|at| at > now - 900.0)) {
            (i.reported, i.stale_after, i.off_map_after) = (now, Some(now + 600.0), Some(now + 10_800.0));
        }
        self.arrives(next);
    }
}

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    ("exercise", |_| {}),
    ("exercise-r3akt", |g| g.theme(ThemeId::R3akt)),
    ("exercise-dafrion", |g| g.theme(ThemeId::Dafrion)),
    // A call for help picked: its trail, how exact it is and what can be done.
    ("mayday", |g| {
        g.pick("t-heron");
        g.state.map.look_at(g.at(Place::new(-31.966, -20.034).expect("near the island")), 13.6);
    }),
    ("mayday-r3akt", |g| {
        g.theme(ThemeId::R3akt);
        g.pick("t-heron");
    }),
    ("silent", |g| g.pick("t-wren")),
    ("drone", |g| g.pick("t-drone")),
    // The server out of reach for six minutes: nothing is shown as live.
    ("out-of-reach", |g| {
        g.cut();
        g.passed = 380.0;
    }),
    ("out-of-reach-r3akt", |g| {
        g.theme(ThemeId::R3akt);
        g.cut();
        g.passed = 380.0;
    }),
    ("waiting", |g| {
        g.s = Situation { name: "Storm exercise".into(), ..Situation::default() };
        g.state = SituationState::default();
    }),
    // Nothing reported, and no map either: the grid alone.
    ("empty", |g| {
        g.s = Situation { name: "Quiet night".into(), link: Link::Live, ..Situation::default() };
        g.state = SituationState::default();
        g.base = None;
    }),
    // The same exercise with the host giving no ground at all.
    ("grid", |g| g.base = None),
    // Only calls and markers on the map; the zones listed.
    ("layers", |g| {
        [Layer::Team, Layer::Events, Layer::Zones, Layer::Sensors].into_iter().for_each(|l| g.state.show_layer(l, false));
        g.state.show_list(Layer::Zones);
    }),
    ("search", |g| g.state.find("search 1")),
    // Far more than fits: 400 people over 90 km, grouped until the map comes closer.
    ("crowd", |g| {
        let mut next = g.exercise();
        for n in 0..400u32 {
            let place = g.at(Place::new(-32.0, -20.0).expect("the island")).along(f64::from(n) * 137.508, 45_000.0 * (f64::from(n) / 400.0).sqrt());
            let ago = f64::from(n % 17) * 60.0;
            next.items.push(Item { stale_after: Some(NOW - ago + 600.0), ..Item::new(format!("c-{n}"), Layer::Team, dionysus_visualization::situation::Symbol::Person, format!("Walker {n}"), Some(place), NOW - ago) });
        }
        next.items[1].severity = Severity::Mayday;
        g.state = SituationState::default();
        g.arrives(next);
    }),
    // ADR-037's states. These need no pack:
    #[cfg(feature = "map")]
    ("no-map", |g| {
        static NONE: Packs = Packs { open: Vec::new(), refused: Vec::new() };
        (g.base, g.packs) = (None, Some(&NONE));
    }),
    // and these show the packs on the command line, from where they have no map to close in.
    #[cfg(feature = "map")]
    ("outside", |g| g.play_at(-32.0, -20.0)),
    #[cfg(feature = "map")]
    ("halifax", |g| g.halifax(Appearance::Dark)),
    #[cfg(feature = "map")]
    ("halifax-light", |g| g.halifax(Appearance::Light)),
    #[cfg(feature = "map")]
    ("far-out", |g| g.far_out(Appearance::Dark)),
    #[cfg(feature = "map")]
    ("far-out-light", |g| g.far_out(Appearance::Light)),
];

fn init() -> Gallery {
    let args = rune::extra_args();
    let mut g = Gallery::new();
    if let Some(t) = args.iter().position(|a| a == "--look").and_then(|i| args.get(i + 1)) {
        g.theme(ThemeId::parse(t).unwrap_or_else(|| panic!("no theme {t}")));
    }
    g.look.motion.energy_saving = args.iter().any(|a| a == "--still");
    g.bar = !args.iter().any(|a| a == "--bare");
    #[cfg(feature = "map")]
    if let Some(first) = packs().open.first() {
        let [west, south, east, north] = first.info().bounds;
        g.play_at((south + north) / 2.0, (west + east) / 2.0);
    } else if !packs().refused.is_empty() || !std::env::args().any(|a| a == "--scene") {
        // `--scene` is Rune's own flag, so it is not among `extra_args`.
        (g.base, g.packs) = (None, Some(packs()));
    }
    g
}

fn view(g: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = g.look;
    look.motion.reduced |= cx.system_reduced_motion();
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let k = &Skin::new(look);
    let mut v = SituationView::new("situation", &g.s, &g.state, g.now(), |g: &mut Gallery| &mut g.state);
    if let Some(b) = &g.base {
        v = v.base(b);
    }
    #[cfg(feature = "map")]
    if let Some(p) = g.packs {
        v = v.packs(&p.open, &p.refused);
    }
    // The gallery's host allows a message, forbids closing and has not heard about the third.
    let team = g.state.selected().is_some_and(|id| id.starts_with("t-"));
    let acts = [
        Act::new("Send a message", Some(team), |g: &mut Gallery, id, _: &mut Tx| g.said = format!("The host would write to {id}.")),
        Act::new("Close the call", Some(false), |_: &mut Gallery, _, _| {}),
        Act::new("Assign", None, |_: &mut Gallery, _, _| {}),
    ];
    let screen = v.actions(acts.into()).build(k);
    let body = col().w_full().h_full().fill(k.ground).child(col().key("screen").w_full().grow(1.0).h(0.0).child(screen));
    if !g.bar {
        return body;
    }
    let b = |label: &str, f: fn(&mut Gallery)| Button::new(label).kind(ButtonKind::Secondary).on_press(move |g: &mut Gallery, _: &mut Tx| f(g)).build(k);
    let bar = row()
        .key("bar")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .fill(k.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.divider)
        .child(text("Gallery").font(small(600.0)).color(k.c.text_weak))
        .child(b(if g.s.link == Link::Live { "Cut the link" } else { "Bring the link back" }, Gallery::cut))
        .child(b("10 minutes later", |g| g.passed += 600.0))
        .child(b("Next theme", |g| {
            let at = dionysus_theme::THEMES.iter().position(|t| *t == g.look.theme).unwrap_or(0);
            g.theme(dionysus_theme::THEMES[(at + 1) % dionysus_theme::THEMES.len()]);
        }))
        .child(el().grow(1.0))
        .child(text(g.said.clone()).font(small(400.0)).color(k.c.text_weak).truncate());
    body.child(bar)
}

/// Lets the exercise's clock run with the window's, and wakes when a report turns old.
fn poll(g: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    // Headless pictures are taken at the exercise's own moment.
    if !g.bar || g.look.motion.energy_saving {
        return false;
    }
    let before = g.now();
    let started = *START.get_or_init(|| now);
    let ran = (now - started).floor();
    let seen = RAN.swap(ran as u64, std::sync::atomic::Ordering::Relaxed) as f64;
    g.passed += ran - seen;
    tx.wake_at(now + (g.s.next_change(g.now()) - g.now()).clamp(1.0, 60.0));
    (g.now() / 60.0).floor() != (before / 60.0).floor() || g.s.items.iter().any(|i| i.freshness(before) != i.freshness(g.now()))
}

static START: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
static RAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("Situational awareness", (1240.0, 800.0), init, view) };
    let app = rune::App::new(spec);
    #[cfg(feature = "map")]
    let app = install(app, packs().open.clone(), |g: &Gallery| (&g.state.map, g.look)).expect("threads to read tiles on");
    app.run();
}
