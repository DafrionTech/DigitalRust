//! The Situational Awareness gallery (ADR-036): an invented exercise on an invented island. No
//! place, person or device in it is real.
//! `cargo run --bin dionysus-situation-gallery`; headless: `-- --scene NAME --snap out.png`, with
//! `--look yara|r3akt|…`. Keys on the map: arrows pan, + and − zoom, 0 shows everything.
//!
//! The clock runs from the exercise's own moment, so reports turn old while it is open. The bar
//! at the foot cuts the link, brings it back with a new picture and changes the theme. ⌘K, or Ctrl K,
//! leads to the Settings page every Dionysus client has; its choices are kept for the next start.
//!
//! With `--features map` it takes map packs, which it reads where they are:
//! `cargo run --release --features map --bin dionysus-situation-gallery -- PACK.pmtiles …`. The
//! exercise then plays in the middle of the first one; the people in it stay invented. Those in its
//! data folder, `dionysus/situation-gallery/maps`, which the Settings page adds and removes, are its
//! ground too; with none at all and no scene it shows that there is no map. Headless, a pack's tiles
//! take real time to come:
//! `-- PACK.pmtiles --scene halifax --bare --still --realtime --at 3 --settle --snap out.png`.

#![forbid(unsafe_code)]

use dionysus_theme::{Look, ThemeId};
use dionysus_ui_rune::Standard;
use dionysus_ui_rune::commands;
use dionysus_ui_rune::components::{Button, ButtonKind, Command, CommandPalette, CommandPaletteState, Pressed, small};
use dionysus_ui_rune::render::Skin;
use dionysus_ui_rune::settings::{self, Choice, Settings};
use dionysus_ui_rune::settings_page::{self, Host};
use dionysus_ui_rune::situation_view::{Act, SituationState, SituationView};
use dionysus_visualization::map::{BaseMap, Place};
use dionysus_visualization::situation::example::{NOW, exercise, island};
use dionysus_visualization::situation::{Item, Layer, Link, Severity, Situation};
use rune::{AppSpec, Cx, El, KeyEvent, Tx, col, el, row, text};
use std::path::Path;
#[cfg(feature = "map")]
use {
    dionysus_theme::Appearance,
    dionysus_ui_rune::map_packs::{self, MapPacks, Packs},
    dionysus_ui_rune::map_view::install,
    std::sync::Arc,
};

/// Its name in the configuration and the data folder.
const COMPONENT: &str = "situation-gallery";

struct Gallery {
    look: Look,
    s: Situation,
    state: SituationState,
    base: Option<BaseMap>,
    /// Where the exercise plays, in degrees north and east of its island.
    moved: (f64, f64),
    /// The ground is these packs, `named` and those of `maps`; none while the host says nothing of packs.
    #[cfg(feature = "map")]
    packs: Option<Packs>,
    /// What the command line names.
    #[cfg(feature = "map")]
    named: Packs,
    /// What the data folder has.
    #[cfg(feature = "map")]
    maps: MapPacks,
    settings: Settings,
    palette: CommandPaletteState,
    /// Seconds since the exercise's moment.
    passed: f64,
    bar: bool,
    /// What an action did.
    said: String,
}

/// The packs the command line names.
#[cfg(feature = "map")]
fn named() -> Packs {
    let mut named = Vec::new();
    let mut args = rune::extra_args().iter();
    while let Some(arg) = args.next() {
        if ["--look", "--config-dir"].contains(&arg.as_str()) {
            args.next();
        } else if !arg.starts_with("--") {
            named.push(arg.into());
        }
    }
    Packs::read(named)
}

impl Host for Gallery {
    fn look(&self) -> Look {
        self.look
    }
    fn settings(&self) -> &Settings {
        &self.settings
    }
    fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }
    fn choose(&mut self, choice: Choice) {
        self.look = settings::apply(self.look, &self.settings.saved, choice);
        self.settings.record(COMPONENT, choice);
    }
    #[cfg(feature = "map")]
    fn maps(&self) -> &MapPacks {
        &self.maps
    }
    #[cfg(feature = "map")]
    fn maps_mut(&mut self) -> &mut MapPacks {
        &mut self.maps
    }
}

impl Gallery {
    /// With the choices saved under `config_dir`, else under the person's configuration directory.
    fn new(config_dir: Option<&Path>) -> Gallery {
        let (look, settings) = settings::start(Standard::ALL, COMPONENT, config_dir, Some(ThemeId::Yara), &[]);
        let mut g = Gallery { look, settings, palette: CommandPaletteState::default(), s: Situation::default(), state: SituationState::default(), base: Some(island()), moved: (0.0, 0.0), #[cfg(feature = "map")] packs: None, #[cfg(feature = "map")] named: Packs::default(), #[cfg(feature = "map")] maps: MapPacks::default(), passed: 0.0, bar: true, said: String::new() };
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

    /// The named packs, and the data folder's as they are now.
    #[cfg(feature = "map")]
    fn all_packs(&self) -> Packs {
        let both = [&self.named, &self.maps.packs];
        Packs { open: both.iter().flat_map(|p| p.open.clone()).collect(), files: both.iter().flat_map(|p| p.files.clone()).collect(), refused: both.iter().flat_map(|p| p.refused.clone()).collect() }
    }

    /// Has the map take what the Settings page did to the data folder; true when that is something.
    #[cfg(feature = "map")]
    fn follow_packs(&mut self) -> bool {
        let all = self.all_packs();
        let Some(packs) = &mut self.packs else { return false };
        let same = packs.refused == all.refused && packs.open.iter().map(Arc::as_ptr).eq(all.open.iter().map(Arc::as_ptr));
        *packs = all;
        !same
    }

    /// The exercise, on the packs' ground and around `middle`.
    #[cfg(feature = "map")]
    fn play_at(&mut self, lat: f64, lon: f64) {
        (self.base, self.packs, self.moved) = (None, Some(self.all_packs()), (lat + 32.0, lon + 20.0));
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
        self.look = Look { density: self.look.density, ..Look::new(t, t.appearances()[0]) };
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
        (g.named, g.maps.packs) = (Packs::default(), Packs::default());
        (g.base, g.packs) = (None, Some(Packs::default()));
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
    let mut g = Gallery::new(args.iter().position(|a| a == "--config-dir").and_then(|i| args.get(i + 1)).map(Path::new));
    if let Some(t) = args.iter().position(|a| a == "--look").and_then(|i| args.get(i + 1)) {
        g.theme(ThemeId::parse(t).unwrap_or_else(|| panic!("no theme {t}")));
    }
    g.look.motion.energy_saving = args.iter().any(|a| a == "--still");
    g.bar = !args.iter().any(|a| a == "--bare");
    #[cfg(feature = "map")]
    {
        (g.named, g.maps) = (named(), MapPacks::open(map_packs::folder(COMPONENT)));
    }
    #[cfg(feature = "map")]
    let all = g.all_packs();
    #[cfg(feature = "map")]
    if let Some(first) = all.open.first() {
        let [west, south, east, north] = first.info().bounds;
        g.play_at((south + north) / 2.0, (west + east) / 2.0);
    } else if !all.refused.is_empty() || !std::env::args().any(|a| a == "--scene") {
        // `--scene` is Rune's own flag, so it is not among `extra_args`.
        (g.base, g.packs) = (None, Some(all));
    }
    g
}

/// The palette's: Settings, and Back from it. What else there is to do stands on the screen.
fn found(g: &Gallery) -> Vec<Command> {
    vec![commands::settings(), commands::back(g.settings.open)]
}

fn run(g: &mut Gallery, id: &str) {
    g.settings.open = id == "settings";
}

/// The window's keys that nothing in it took. None works behind a question that waits for an answer.
fn key(g: &mut Gallery, ev: &KeyEvent, tx: &mut Tx) -> bool {
    #[cfg(feature = "map")]
    if g.maps.removing.is_some() || g.maps.replacing.is_some() {
        return false;
    }
    let commands = found(g);
    match g.palette.key(ev, &commands, tx) {
        Pressed::No => false,
        Pressed::Taken => true,
        Pressed::Run(id) => {
            run(g, &id);
            true
        }
    }
}

fn view(g: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = g.look;
    look.motion.reduced |= cx.system_reduced_motion();
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let k = &Skin::new(look);
    let mut layer = Vec::new();
    let screen = if g.settings.open { settings_page::screen(g, k, &mut layer) } else { situation(g, k) };
    CommandPalette::new("commands", &g.palette, |g: &mut Gallery| &mut g.palette, || found(g)).on_run(|g, id, _| run(g, id)).build(k, &mut layer);
    let body = col().w_full().h_full().fill(k.ground).child(col().key("screen").w_full().grow(1.0).h(0.0).child(screen));
    rune_kit::root(if g.bar { body.child(bar(g, k)) } else { body }, layer)
}

fn situation(g: &Gallery, k: &Skin) -> El {
    let mut v = SituationView::new("situation", &g.s, &g.state, g.now(), |g: &mut Gallery| &mut g.state);
    if let Some(b) = &g.base {
        v = v.base(b);
    }
    #[cfg(feature = "map")]
    if let Some(p) = &g.packs {
        v = v.packs(p);
    }
    // The gallery's host allows a message, forbids closing and has not heard about the third.
    let team = g.state.selected().is_some_and(|id| id.starts_with("t-"));
    let acts = [
        Act::new("Send a message", Some(team), |g: &mut Gallery, id, _: &mut Tx| g.said = format!("The host would write to {id}.")),
        Act::new("Close the call", Some(false), |_: &mut Gallery, _, _| {}),
        Act::new("Assign", None, |_: &mut Gallery, _, _| {}),
    ];
    v.actions(acts.into()).build(k)
}

fn bar(g: &Gallery, k: &Skin) -> El {
    let b = |label: &str, f: fn(&mut Gallery)| Button::new(label).kind(ButtonKind::Secondary).on_press(move |g: &mut Gallery, _: &mut Tx| f(g)).build(k);
    row()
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
        .child(text(g.said.clone()).font(small(400.0)).color(k.c.text_weak).truncate())
}

/// Lets the exercise's clock run with the window's, and wakes when a report turns old.
fn poll(g: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    let changed = g.palette.poll(now, tx);
    #[cfg(feature = "map")]
    let changed = g.maps.poll() | g.follow_packs() | changed;
    // Headless pictures are taken at the exercise's own moment.
    if !g.bar || g.look.motion.energy_saving {
        return changed;
    }
    let before = g.now();
    let started = *START.get_or_init(|| now);
    let ran = (now - started).floor();
    let seen = RAN.swap(ran as u64, std::sync::atomic::Ordering::Relaxed) as f64;
    g.passed += ran - seen;
    tx.wake_at(now + (g.s.next_change(g.now()) - g.now()).clamp(1.0, 60.0));
    changed || (g.now() / 60.0).floor() != (before / 60.0).floor() || g.s.items.iter().any(|i| i.freshness(before) != i.freshness(g.now()))
}

static START: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
static RAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), on_key: Some(key), #[cfg(feature = "map")] setup: Some(|g: &mut Gallery, waker| g.maps.set_wake(waker)), ..AppSpec::new("Situational awareness", (1240.0, 800.0), init, view) };
    let app = rune::App::new(spec);
    #[cfg(feature = "map")]
    let app = install(app, |g: &Gallery| g.packs.as_ref().map_or(&[], |p| &p.open), |g: &Gallery| (&g.state.map, g.look)).expect("threads to read tiles on");
    app.run();
}

#[cfg(all(test, feature = "map"))]
#[path = "../../tests/common/tiny_pack.rs"]
mod tiny_pack;

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Mods, Runtime};
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dionysus-situation-gallery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn window(mut g: Gallery) -> Runtime<Gallery> {
        g.look.motion.energy_saving = true;
        let mut rt = Runtime::new(g, view, (1240.0, 1600.0), Env { system_dark: true, scale: 1.0 });
        rt.on_key = Some(key);
        frames(&mut rt);
        rt
    }

    fn frames(rt: &mut Runtime<Gallery>) {
        for _ in 0..30 {
            rt.update(|g, tx| {
                poll(g, 0.0, tx);
            });
            rt.frame(1.0 / 60.0);
        }
    }

    /// Ctrl K, or ⌘K.
    fn palette(rt: &mut Runtime<Gallery>) {
        rt.key(KeyEvent { key: Key::Command('k'), mods: Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..Mods::default() } });
        frames(rt);
    }

    /// Opens the palette, types `words` and presses Return.
    fn find(rt: &mut Runtime<Gallery>, words: &str) {
        palette(rt);
        assert!(rt.state.palette.is_open());
        for key in words.chars().map(|c| Key::Text(c.to_string())).chain([Key::Enter]) {
            rt.key(KeyEvent { key, mods: Mods::default() });
        }
        frames(rt);
    }

    fn click(rt: &mut Runtime<Gallery>, label: &str) {
        let r = rt.elements().into_iter().rfind(|e| !e.exiting && e.label.as_deref() == Some(label)).unwrap_or_else(|| panic!("no {label}")).rect;
        rt.pointer_down(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_up(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        frames(rt);
    }

    fn shows(rt: &Runtime<Gallery>, words: &str) -> bool {
        rt.elements().iter().any(|e| !e.exiting && e.text.as_ref().is_some_and(|t| t.contains(words)))
    }

    #[test]
    fn the_settings_page_opens_over_the_map_and_gives_it_back() {
        let dir = scratch("settings");
        let mut rt = window(Gallery::new(Some(&dir)));
        rt.state.state.map.zoom(1.5);
        frames(&mut rt);
        let camera = *rt.state.state.map.camera().expect("laid out");
        find(&mut rt, "settings");
        assert!(rt.state.settings.open && shows(&rt, "Appearance") && !shows(&rt, "Needs help"));
        click(&mut rt, "Enterprise Light");
        click(&mut rt, "Dense");
        click(&mut rt, "Back");
        assert!(!rt.state.settings.open && shows(&rt, "Needs help"));
        assert_eq!(rt.state.state.map.camera(), Some(&camera));
        let chosen = |g: &Gallery| (g.look.theme, g.look.density);
        assert_eq!(chosen(&rt.state), (ThemeId::EnterpriseLight, dionysus_theme::Density::Dense));
        assert_eq!(chosen(&Gallery::new(Some(&dir))), chosen(&rt.state), "kept for the next start");
        find(&mut rt, "settings");
        find(&mut rt, "back");
        assert!(!rt.state.settings.open);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// ADR-037: the same page adds, replaces and removes the map's packs while it runs.
    #[cfg(feature = "map")]
    #[test]
    fn what_the_settings_page_does_to_the_packs_shows_on_the_map() {
        let dir = scratch("maps");
        let mut g = Gallery::new(Some(&dir));
        g.maps = MapPacks::open(Some(dir.join("maps")));
        (g.base, g.packs) = (None, Some(g.all_packs()));
        let mut rt = window(g);
        rt.state.state.map.zoom(1.5);
        frames(&mut rt);
        let camera = *rt.state.state.map.camera().expect("laid out");
        assert!(shows(&rt, "No map on this device"));

        let add = |rt: &mut Runtime<Gallery>, bounds| {
            let picked = tiny_pack::write(&dir.join("stick"), "island", bounds, "4.15.2");
            click(rt, "Add map…");
            rt.resolve_file_dialog(Some(picked)).unwrap();
            frames(rt);
        };
        let copied = |rt: &mut Runtime<Gallery>| {
            for _ in 0..500 {
                frames(rt);
                if rt.state.maps.copying.is_none() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("the copy never ended");
        };
        find(&mut rt, "settings");
        add(&mut rt, [-21.0, -33.0, -19.0, -31.0]);
        copied(&mut rt);
        click(&mut rt, "Back");
        assert!(!shows(&rt, "No map") && shows(&rt, "© OpenStreetMap contributors"));
        assert_eq!(rt.state.state.map.camera(), Some(&camera));

        find(&mut rt, "settings");
        add(&mut rt, [-66.5, 43.3, -59.6, 47.1]);
        assert!(shows(&rt, "Replace island.pmtiles?"));
        palette(&mut rt);
        assert!(!rt.state.palette.is_open(), "the question waits for its answer");
        click(&mut rt, "Replace map");
        copied(&mut rt);
        click(&mut rt, "Back");
        assert!(shows(&rt, "No map here"));

        find(&mut rt, "settings");
        click(&mut rt, "Remove island.pmtiles…");
        click(&mut rt, "Remove map");
        click(&mut rt, "Back");
        assert!(shows(&rt, "No map on this device") && !dir.join("maps/island.pmtiles").exists());
        assert_eq!(rt.state.state.map.camera(), Some(&camera));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
