//! DUK Phases 1 "Show" to 4 "Stay current": the Filmology client on Rune, against a Filmology server in
//! this process. `cargo run` opens a window; `cargo run -- --scene NAME --snap out.png` renders
//! headless. `-- --http` calls the server over HTTP on a local port; `-- --as Reader` (or
//! `Editor`) restricts the server to reference section 6's people and calls as that one.

#![forbid(unsafe_code)]

pub mod app;
pub mod architecture_view;
pub mod class_editor;
pub mod bench;
pub mod diagram;
pub mod galaxy_view;
pub mod graph_view;
mod http;
pub mod render;
pub mod transport;
#[cfg(test)]
mod tests;

use app::{KINDS, State};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Outcome, Refused};
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_runtime::persistence::StorageFailure;
use render::Ui;
use rune::AppSpec;
use transport::{InProcess, READER};
use dionysus_theme::{Appearance, Density, Look, MotionPrefs, ThemeId};

/// The seeded client with every operation allowed, in process: the evidence default.
#[cfg(test)]
fn start() -> Ui {
    Ui::new(State::new(InProcess::seeded()))
}

fn init() -> Ui {
    let args = rune::extra_args();
    let server = InProcess::seeded();
    let caller = args.iter().position(|a| a == "--as").and_then(|i| args.get(i + 1));
    if let Some(name) = caller {
        server.restrict();
        server.call_as(name);
    }
    let caller = caller.map_or(transport::EDITOR, String::as_str);
    let mut ui = Ui::new(if args.iter().any(|a| a == "--http") { State::over_http(server, caller) } else { State::new(server) });
    ui.look = look(args);
    ui
}

fn init_gallery() -> Ui {
    let mut ui = init();
    // `--scene` is Rune's own flag, so it is not among `extra_args`.
    let args: Vec<String> = std::env::args().collect();
    let scene = args.iter().position(|a| a == "--scene").and_then(|i| args.get(i + 1));
    ui.gallery = Some(scene.and_then(|n| SCENES.iter().position(|(s, _)| s == n)).unwrap_or(0));
    ui
}

/// `--duk-theme dafrion|r3akt|enterprise|aurora`, `--appearance light|dark`, `--dense`,
/// `--reduced-motion`, `--energy-saving`.
fn look(args: &[String]) -> Look {
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let theme = value("--duk-theme").map_or(ThemeId::Dafrion, |t| ThemeId::parse(t).unwrap_or_else(|| panic!("unknown theme {t}")));
    let appearance = if value("--appearance").is_some_and(|a| a == "light") { Appearance::Light } else { Appearance::Dark };
    let has = |flag: &str| args.iter().any(|a| a == flag);
    Look {
        density: if has("--dense") { Density::Dense } else { Density::Regular },
        motion: MotionPrefs { reduced: has("--reduced-motion"), energy_saving: has("--energy-saving") },
        ..Look::new(theme, appearance)
    }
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
        s.app.ask_delete();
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
];

/// The app; `gallery` adds the showcase bar (states, themes, density, motion) to the shell.
pub fn spec(gallery: bool) -> AppSpec<Ui> {
    let init = if gallery { init_gallery as fn() -> Ui } else { init };
    AppSpec {
        scenes: SCENES,
        poll: Some(render::poll),
        // HTTP answers arrive on the worker thread, which wakes the window to deliver them.
        setup: Some(|s: &mut Ui, waker| s.app.set_wake(waker)),
        ..AppSpec::new("Filmology", (1000.0, 760.0), init, render::view)
    }
}
