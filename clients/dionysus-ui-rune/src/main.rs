//! DUK Phase 1 "Show": the Filmology client on Rune, against an in-process Filmology server.
//! `cargo run` opens a window; `cargo run -- --scene NAME --snap out.png` renders headless.

#![forbid(unsafe_code)]

mod app;
mod render;
mod transport;
#[cfg(test)]
mod tests;

use app::{KINDS, State};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Outcome, Refused};
use digitalrust_core::id::Id;
use digitalrust_runtime::persistence::StorageFailure;
use render::Ui;
use rune::AppSpec;
use transport::InProcess;

fn init() -> Ui {
    Ui::new(State::new(InProcess::seeded()))
}

/// The id of the listed movie called `name`, after the first list arrived.
fn movie(s: &mut Ui, name: &str) -> Id {
    s.app.deliver(0.0);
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
}

/// Named states for headless evidence (`--scene NAME`), each a reference check of Show.
/// A named change to the starting state.
type Scene = fn(&mut Ui);

const SCENES: &[(&str, Scene)] = &[
    ("empty", |s| *s = Ui::new(State::new(InProcess::empty()))),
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
        s.app.deliver(0.0);
        let m1 = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: m1 });
    }),
];

fn spec() -> AppSpec<Ui> {
    AppSpec { scenes: SCENES, poll: Some(render::poll), ..AppSpec::new("Filmology", (1000.0, 760.0), init, render::view) }
}

fn main() {
    rune::run(spec());
}
