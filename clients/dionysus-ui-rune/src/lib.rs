//! DUK Phases 1 "Show" to 4 "Stay current": the Filmology client on Rune, against a Filmology server in
//! this process. `cargo run` opens a window; `cargo run -- --scene NAME --snap out.png` renders
//! headless. `-- --http` calls the server over HTTP on a local port; `-- --as Reader` (or
//! `Editor`) restricts the server to reference section 6's people and calls as that one.
//! `-- --server http://host:port` calls an already running Filmology server instead.
//!
//! Another application runs the same client from its own [`AppDescription`] with [`run`]
//! (ADR-019); its server is always an external one.

#![forbid(unsafe_code)]

// The generator template (`examples/crud_client.rs`) names the crate; its test compiles it here too.
#[cfg(test)]
extern crate self as dionysus_ui_rune;

pub mod app;
pub mod architecture_view;
pub mod class_editor;
/// SemanticCompass: one focus and its neighbours in the host's directional groups (#60).
pub mod compass_view;
/// The interactive crate map (#177).
pub mod crate_map_view;
pub mod bench;
pub mod civil;
/// Agent and application components, rebuilt from affectUI (ADR-033).
pub mod components;
/// The commands of the client's palette, and the window's keys.
pub mod commands;
pub mod description;
pub mod diagram;
pub mod diagram_saving;
pub mod filmology;
/// Flowcharts and swimlanes linked to the model on a server, edited in place (ADR-023 step 8).
pub mod flow_editor;
pub mod galaxy_view;
pub mod graph_view;
mod http;
/// ImpactView: what reaches a focus and what it reaches, as the host assesses it (#62).
pub mod impact_view;
/// MatrixView: two sets of elements compared cell by cell (#78).
pub mod matrix_view;
/// MapCanvas: a map of host data on host ground (ADR-036).
pub mod map_view;
/// The application's map packs, in its data folder (ADR-037).
#[cfg(feature = "map")]
pub mod map_packs;
mod lookup;
pub mod picture;
#[cfg(test)]
#[path = "bin/dionysus-components-gallery/pressed.rs"]
mod pressed;
#[cfg(all(test, feature = "map"))]
#[path = "../tests/common/tiny_pack.rs"]
mod tiny_pack;
pub mod render;
pub mod settings;
/// Dionysus's standard configuration widget (owner decision 2027-01-01, ADR-037): a program implements
/// [`settings_page::Host`], shows [`settings_page::screen`] and offers [`commands::settings`].
pub mod settings_page;
/// The Situational Awareness template: a map, what calls for help and how old each report is (ADR-036).
pub mod situation_view;
/// StudyView: system dynamics scenarios over time linked to their model (#237).
pub mod study_view;
pub mod transport;
pub mod validation;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod described_tests;

pub use description::{AppDescription, Display, Editor, Hint, Kind, Pattern, Picker, Standard};
pub use dionysus_theme::ThemeId;
pub use lookup::{LookupDescription, run_lookup};

use app::{KINDS, State};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Outcome, Refused};
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_runtime::persistence::StorageFailure;
use render::Ui;
use rune::AppSpec;
use transport::{InProcess, READER};
use std::path::PathBuf;

/// The seeded client with every operation allowed, in process: the evidence default.
#[cfg(test)]
fn start() -> Ui {
    Ui::new(State::new(InProcess::seeded()))
}

fn init() -> Ui {
    let args = rune::extra_args();
    if let Some(url) = value(args, "--server") {
        let authority = authority(url).unwrap_or_else(|e| panic!("{e}"));
        let mut ui = Ui::new(State::external(filmology::description(), &authority));
        start_look(&mut ui, value(args, "--config-dir").map(PathBuf::from), None);
        return ui;
    }
    let server = InProcess::seeded_undoable();
    let caller = args.iter().position(|a| a == "--as").and_then(|i| args.get(i + 1));
    if let Some(name) = caller {
        server.restrict();
        server.call_as(name);
    }
    let caller = caller.map_or(transport::EDITOR, String::as_str);
    let mut ui = Ui::new(if args.iter().any(|a| a == "--http") { State::over_http(server, caller) } else { State::new(server) });
    start_look(&mut ui, value(args, "--config-dir").map(PathBuf::from), None);
    ui
}

/// The look and the Settings page at start-up: flags over the application's saved settings. With
/// the `map` feature, the map packs of its data folder too.
fn start_look(ui: &mut Ui, config_dir: Option<PathBuf>, default_theme: Option<ThemeId>) {
    let desc = ui.desc();
    (ui.look, ui.settings) = settings::start(desc.standard, desc.component, config_dir.as_deref(), default_theme, rune::extra_args());
    #[cfg(feature = "map")]
    {
        ui.maps = map_packs::MapPacks::open(map_packs::folder(desc.component));
    }
}

fn init_gallery() -> Ui {
    let mut ui = init();
    // `--scene` is Rune's own flag, so it is not among `extra_args`.
    let args: Vec<String> = std::env::args().collect();
    let scene = args.iter().position(|a| a == "--scene").and_then(|i| args.get(i + 1));
    ui.gallery = Some(scene.and_then(|n| SCENES.iter().position(|(s, _)| s == n)).unwrap_or(0));
    ui
}

fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1))
}

/// `--duk-theme dafrion|r3akt|enterprise|aurora|yara`, `--appearance light|dark`, `--dense`,
/// `--reduced-motion`, `--energy-saving`, over no saved setting.
#[cfg(test)]
fn look(args: &[String]) -> dionysus_theme::Look {
    settings::look(args, settings::Saved::default(), ThemeId::Dafrion)
}

/// Delivers answers, and the rereads they lead to, until none is due.
fn settle(s: &mut Ui) {
    while s.app.deliver(s.app.now) {}
    s.sync();
}

/// The id of the listed movie called `name`, after the first list arrived.
fn movie(s: &mut Ui, name: &str) -> Id {
    settle(s);
    let list = s.app.client.list(s.app.location()).expect("the movie list arrived");
    list.data
        .iter()
        .find(|id| s.app.client.entity(id).and_then(|r| transport::label(&r.data.values)).as_deref() == Some(name))
        .cloned()
        .expect("seeded movie")
}

fn open_movie(s: &mut Ui, name: &str) {
    let id = movie(s, name);
    s.app.open("MovieClient", &KINDS[0], id);
    settle(s);
}

/// Opens the movie's Edit Form, types each value, and sends it.
fn edit_movie(s: &mut Ui, name: &str, typed: &[(&str, &str)]) {
    open_movie(s, name);
    let m = s.app.location().entity.clone();
    s.app.gesture("MovieClient", Gesture::Choose { action: "edit", entity: m });
    settle(s);
    for (field, text) in typed {
        s.type_text(field, text);
    }
    s.app.submit();
    settle(s);
}

/// Film One's Edit Form, with a runtime typed into its draft.
fn edit_film_one(s: &mut Ui) {
    open_movie(s, "Film One");
    let m1 = s.app.location().entity.clone();
    s.app.gesture("MovieClient", Gesture::Choose { action: "edit", entity: m1 });
    settle(s);
    s.type_text("runtime", "95");
}

/// As Reader on a server that grants Reader only the reads (reference section 6).
fn as_reader(s: &mut Ui) {
    let server = InProcess::seeded();
    server.restrict();
    server.call_as(READER);
    s.reset(State::new(server));
    settle(s);
}

/// Reference check 3.a: the client with the key from MovieClient's `show_director` removed.
// shortcut: no generator yet, so "remove the key and generate again" is removing it from `keys()`.
fn without_director_key() -> State {
    let mut keys = app::keys();
    keys.remove(&("MovieClient", "show_director"));
    State::in_process(std::sync::Arc::new(InProcess::seeded()), keys)
}

/// The model diagram, as the shell's Model button opens it (DUK §8).
fn open_diagram(s: &mut Ui) {
    settle(s);
    s.app.gesture(app::DIAGRAM, Gesture::Choose { action: "show", entity: None });
}

fn select_in_diagram(s: &mut Ui, item: Option<dionysus_visualization::Item>) {
    open_diagram(s);
    s.diagram.select(item, dionysus_visualization::select::Mods::default());
}

/// Named states for headless evidence (`--scene NAME`), each a reference check of Show or Work.
/// A named change to the starting state.
pub type Scene = fn(&mut Ui);

pub const SCENES: &[(&str, Scene)] = &[
    // The starting state: the movie list as the server has it.
    ("list", |_| {}),
    ("empty", |s| s.reset(State::new(InProcess::empty()))),
    ("failure", |s| s.app.server.fail_with(Some(StorageFailure::Failed))),
    ("not-allowed", |s| s.app.server.prepare(Outcome::Refused(Refused::NotAllowed))),
    ("unknown-operation", |s| s.app.server.prepare(Outcome::Refused(Refused::UnknownOperation))),
    ("not-found", |s| {
        s.app.deliver(0.0);
        s.app.open("MovieClient", &KINDS[0], Id::from_text("no-such-movie"));
    }),
    ("loading", |s| s.app.set_delay(1e9)),
    ("movie", |s| open_movie(s, "Film One")),
    ("slow", |s| {
        let id = movie(s, "Film Two");
        s.app.set_delay(2.0);
        s.app.open("MovieClient", &KINDS[0], id);
    }),
    ("director", |s| {
        open_movie(s, "Film One");
        let m1 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: m1 });
    }),
    // Work: scenario step 18, a successful save shown as the server has it afterwards.
    ("saved", |s| edit_movie(s, "Film Two", &[("runtime", "30")])),
    // Work: scenario step 20, the server refuses the alias its rule would set; the draft stays.
    ("refused-field", |s| {
        let (d, p) = (s.app.server.create("create_date", &[("year", Value::Int(1984))]), s.app.server.create("create_director", &[("name", Value::text("Director One"))]));
        let long = [("name", Value::text("The Longest Film Name")), ("primaryPoster.fileName", Value::text("m3.png")), ("releaseDate", Value::text(d.as_str())), ("director", Value::text(p.as_str()))];
        s.app.server.create("create_movie", &long);
        s.app.gesture("MovieClient", Gesture::Choose { action: "load", entity: None });
        edit_movie(s, "The Longest Film Name", &[("runtime", "30")]);
    }),
    // Work: scenario step 2, the year 927 refused by DateClient before sending.
    ("refused-early", |s| {
        s.app.gesture("DateClient", Gesture::Choose { action: "add", entity: None });
        s.type_text("year", "927");
        s.app.submit();
        settle(s);
    }),
    // Work: scenario step 13, the delete's confirmation names the poster that goes with it.
    ("delete-confirm", |s| {
        open_movie(s, "Film One");
        s.app.confirm = s.app.location().entity.clone();
    }),
    // Work: a delete the server can undo is done at once, with Undo at the foot of the window.
    ("undo", |s| {
        s.reset(State::new(InProcess::seeded_undoable()));
        open_movie(s, "Film One");
        s.app.delete();
        settle(s);
    }),
    // The command palette over a movie.
    ("palette", |s| {
        s.reset(State::new(InProcess::seeded_undoable()));
        open_movie(s, "Film One");
        s.palette.open();
    }),
    ("create-movie", |s| {
        s.app.gesture("MovieClient", Gesture::Choose { action: "add", entity: None });
        s.type_text("name", "Film X");
        settle(s);
    }),
    // Work: check 2.a, Reader is offered no change.
    ("reader", |s| {
        as_reader(s);
        open_movie(s, "Film One");
    }),
    // Navigate: scenario step 17, *Director* in M2 goes through the server, then by the key to
    // DirectorClient's `show` view on P1.
    ("navigate", |s| {
        open_movie(s, "Film Two");
        let m2 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: m2 });
        settle(s);
    }),
    // Navigate: check 3.a, the key removed; *Director* in M2 stays in the movie view.
    ("no-key", |s| {
        s.reset(without_director_key());
        open_movie(s, "Film Two");
        let m2 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: m2 });
        settle(s);
    }),
    // Stay current: check 4.c, the movie list loaded, then the network cut and the list asked for again.
    ("out-of-reach", |s| {
        settle(s);
        s.app.server.cut(true);
        s.app.gesture("MovieClient", Gesture::Choose { action: "list", entity: None });
        settle(s);
    }),
    // Stay current: check 4.d, M2's runtime sent and its answer lost.
    ("lost-change", |s| {
        open_movie(s, "Film Two");
        let m2 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "edit", entity: m2 });
        settle(s);
        s.type_text("runtime", "95");
        s.app.server.cut(true);
        s.app.submit();
        settle(s);
    }),
    // Work: check 2.b, Reader's delete of M2 sent by hand; the server says no.
    ("reader-delete", |s| {
        as_reader(s);
        open_movie(s, "Film Two");
        let m2 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "delete", entity: m2 });
        settle(s);
    }),
    // The owner's rule: Film One's Edit Form, each aggregation offering Select and New….
    ("aggregation", edit_film_one),
    // Its director's New…: Director's create form, whose success comes back to the movie's form.
    ("aggregation-new", |s| {
        edit_film_one(s);
        s.app.new_related("director", &KINDS[2]);
        settle(s);
    }),
    // Advanced visualization (Phase 6): the model diagram, fitted.
    ("diagram", open_diagram),
    // Zoomed in twice on Movie.
    ("diagram-zoomed", |s| {
        open_diagram(s);
        let d = &mut s.diagram;
        let at = d.view.to_screen(d.layout.nodes[d.node("Movie").expect("Movie")].center());
        d.view.zoom_at(1.25 * 1.25, at, &d.layout.bounds);
    }),
    ("diagram-node", |s| {
        let movie = s.diagram.node("Movie").map(dionysus_visualization::Item::Node);
        select_in_diagram(s, movie);
    }),
    ("diagram-edge", |s| {
        let r4 = s.diagram.edge("R4", "Movie").map(dionysus_visualization::Item::Edge);
        select_in_diagram(s, r4);
    }),
    // The list alternative, with the same selection.
    ("diagram-list", |s| {
        let movie = s.diagram.node("Movie").map(dionysus_visualization::Item::Node);
        select_in_diagram(s, movie);
        s.diagram.as_list = true;
    }),
    // The Settings standard function: its page, and Yara chosen on it (applied, not saved).
    ("settings", |s| {
        settle(s);
        s.settings.open = true;
    }),
    ("settings-yara", |s| {
        settle(s);
        s.settings.open = true;
        s.look = settings::apply(s.look, &s.settings.saved, settings::Choice::Theme(ThemeId::Yara));
    }),
    // ADR-037: a pack on its way into the data folder, and the questions before one is deleted or replaced.
    #[cfg(feature = "map")]
    ("maps-copying", |s| {
        settle(s);
        s.settings.open = true;
        s.maps.copying = Some("prince-edward-island.pmtiles".into());
    }),
    #[cfg(feature = "map")]
    ("maps-remove", |s| {
        settle(s);
        s.settings.open = true;
        s.maps.removing = s.maps.packs.files.first().cloned();
    }),
    #[cfg(feature = "map")]
    ("maps-replace", |s| {
        settle(s);
        s.settings.open = true;
        s.maps.replacing = s.maps.packs.files.first().cloned();
    }),
];

/// How [`run`] starts the client of a description.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The server, `http://host:port`; required: a described application has no in-process server.
    pub server: Option<String>,
    /// Where the Settings standard function keeps its file instead of the user's configuration
    /// directory (`--config-dir PATH`): `PATH/dionysus/<component>/settings.toml`.
    pub config_dir: Option<PathBuf>,
    /// The theme when neither a flag nor a saved setting chooses one; `None` is Dafrion.
    pub default_theme: Option<ThemeId>,
}

impl Options {
    /// From the command line: `--server http://host:port` and `--config-dir PATH`. Rune's own
    /// flags (`--snap`, `--tree`, ...) and the look's (`--duk-theme`, `--appearance`, `--dense`,
    /// ...) work as for Filmology; the look's flags win over the saved settings for that run.
    pub fn from_args() -> Options {
        let args = rune::extra_args();
        Options { server: value(args, "--server").cloned(), config_dir: value(args, "--config-dir").map(PathBuf::from), default_theme: None }
    }
}

/// Why [`run`] did not start the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// No `--server` was given.
    NoServer,
    /// The server is not `http://host:port`.
    BadServer(String),
    /// One process runs one client: `run` was already called.
    AlreadyRunning,
    /// The description is wrong (an invalid pattern, say): what [`AppDescription::check`] says.
    Description(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::NoServer => write!(f, "no server: pass --server http://host:port"),
            RunError::BadServer(url) => write!(f, "--server {url}: expected http://host:port"),
            RunError::AlreadyRunning => write!(f, "the client is already running in this process"),
            RunError::Description(e) => write!(f, "the application description is wrong:\n{e}"),
        }
    }
}

impl std::error::Error for RunError {}

/// `http://host:port` → `host:port`. Plain HTTP only: the client transport has no TLS yet.
pub fn authority(url: &str) -> Result<String, RunError> {
    let bad = || RunError::BadServer(url.to_owned());
    let hostport = url.strip_prefix("http://").ok_or_else(bad)?.trim_end_matches('/');
    let (host, port) = hostport.rsplit_once(':').ok_or_else(bad)?;
    if host.is_empty() || hostport.contains('/') || port.parse::<u16>().is_err() {
        return Err(bad());
    }
    Ok(hostport.to_owned())
}

/// What [`run`] started with: the description, the server and the options; Rune's `init` takes
/// no argument.
static RUN: std::sync::OnceLock<(&'static AppDescription, String, Options)> = std::sync::OnceLock::new();

/// Runs the client of `description` against the server in `options` until its window closes.
pub fn run(description: AppDescription, options: Options) -> Result<(), RunError> {
    let authority = authority(options.server.as_deref().ok_or(RunError::NoServer)?)?;
    description.check().map_err(RunError::Description)?;
    let title = description.title;
    // The client's names are `&'static str` throughout; the description lives as long as the process.
    let desc: &'static AppDescription = Box::leak(Box::new(description));
    RUN.set((desc, authority, options)).map_err(|_| RunError::AlreadyRunning)?;
    rune::run(AppSpec {
        poll: Some(render::poll),
        on_key: Some(commands::key),
        setup: Some(|s: &mut Ui, waker| {
            s.app.set_wake(waker.clone());
            #[cfg(feature = "map")]
            s.maps.set_wake(waker.clone());
            s.pictures = picture::Pictures::new(waker);
        }),
        ..AppSpec::new(title, (1000.0, 760.0), init_described, render::view)
    });
    Ok(())
}

fn init_described() -> Ui {
    let (desc, authority, options) = RUN.get().expect("run sets the description before the window opens");
    let mut ui = Ui::new(State::external(desc, authority));
    start_look(&mut ui, options.config_dir.clone(), options.default_theme);
    ui
}

/// The app; `gallery` adds the showcase bar (states, themes, density, motion) to the shell.
pub fn spec(gallery: bool) -> AppSpec<Ui> {
    let init = if gallery { init_gallery as fn() -> Ui } else { init };
    AppSpec {
        scenes: SCENES,
        poll: Some(render::poll),
        on_key: Some(commands::key),
        // HTTP answers arrive on the worker thread, which wakes the window to deliver them.
        setup: Some(|s: &mut Ui, waker| {
            s.app.set_wake(waker.clone());
            #[cfg(feature = "map")]
            s.maps.set_wake(waker.clone());
            s.pictures = picture::Pictures::new(waker);
        }),
        ..AppSpec::new("Filmology", (1000.0, 760.0), init, render::view)
    }
}
