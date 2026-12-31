use super::*;
use digitalrust_core::operation::Ending as Ended;
use digitalrust_runtime::iam::{AccessFilter, Caller};
use std::sync::Arc;

fn chord(rt: &mut Runtime<Ui>, key: char) {
    rt.key(KeyEvent { key: Key::Command(key), mods: Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..Mods::default() } });
    settle(rt);
}

/// A window as the application opens it, its keys included.
fn window(state: State) -> Runtime<Ui> {
    let mut rt = Runtime::new(Ui::new(state), render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    rt.on_key = Some(crate::commands::key);
    settle(&mut rt);
    rt
}

fn on_film_one(state: State) -> (Runtime<Ui>, Id) {
    let mut rt = window(state);
    let m1 = movie(&mut rt.state, "Film One");
    open(&mut rt, "Movie", &m1);
    (rt, m1)
}

fn undoable() -> State {
    State::new(InProcess::seeded_undoable())
}

/// Film One and what belongs to it, as its page shows them.
fn film_one(rt: &Runtime<Ui>) -> (String, Vec<String>, Vec<String>) {
    (value(rt, "color"), role_labels(rt, "primaryPoster"), role_labels(rt, "cast"))
}

#[test]
fn a_delete_that_can_be_undone_asks_nothing_and_comes_back_whole() {
    let (mut rt, m1) = on_film_one(undoable());
    let before = film_one(&rt);
    assert_eq!(sent_once(&mut rt, State::delete), ["delete_movie"], "one request, no question");
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List));
    assert_eq!(listed(&rt), ["Film Two"]);
    assert!(shows(&rt, "Film One deleted") && !shows(&rt, "Delete Film One?"), "{:#?}", names(&rt));
    let tree = rt.accessibility_tree();
    let said = tree.nodes.iter().find(|(_, n)| n.label() == Some("Film One deleted")).and_then(|(_, n)| n.description().map(str::to_owned));
    assert_eq!(said.as_deref(), Some("Its poster film-one.png went with it."), "what else went is said (Dionysus 2.8)");

    chord(&mut rt, 'z');
    assert!(!shows(&rt, "Film One deleted"));
    assert_eq!(listed(&rt).len(), 2, "{:?}", listed(&rt));
    open(&mut rt, "Movie", &m1);
    assert_eq!(film_one(&rt), before, "its values, its poster and its cast");
    chord(&mut rt, 'z');
    assert_eq!(film_one(&rt), before, "nothing more to undo");
}

#[test]
fn undo_says_when_it_did_not_work_and_can_be_tried_again() {
    // Brought back by someone else meanwhile.
    let (mut rt, m1) = on_film_one(undoable());
    act(&mut rt, State::delete);
    let id = [("id".to_owned(), Value::text(m1.as_str()))];
    let manager = rt.state.app.server.manager.clone();
    assert!(matches!(transport::block_on(manager.call("filmology", "undelete_movie", id.into())), Ended::Result(_)));
    chord(&mut rt, 'z');
    assert!(shows(&rt, "Film One was not brought back") && !shows(&rt, "Try again") && !shows(&rt, "Invalid input"), "{:#?}", names(&rt));
    assert_eq!(listed(&rt).len(), 2, "the list is read again");

    // The movie needs its director, which was deleted after it.
    let (mut rt, m1) = on_film_one(undoable());
    let m2 = movie_id(&mut rt, "Film Two");
    for m in [&m1, &m2] {
        open(&mut rt, "Movie", m);
        act(&mut rt, State::delete);
    }
    list(&mut rt, "DirectorClient");
    let p1 = rt.state.app.client.list(rt.state.app.location()).unwrap().data[0].clone();
    open(&mut rt, "Director", &p1);
    act(&mut rt, State::delete);
    let undo = |rt: &mut Runtime<Ui>, id: &Id| act(rt, |a| a.undo(id.as_str()));
    undo(&mut rt, &m1);
    assert!(shows(&rt, "Film One was not brought back") && shows(&rt, "Try again"), "{:#?}", names(&rt));
    undo(&mut rt, &p1);
    undo(&mut rt, &m1);
    list(&mut rt, "MovieClient");
    assert_eq!(listed(&rt), ["Film One"]);
}

fn movie_id(rt: &mut Runtime<Ui>, name: &str) -> Id {
    list(rt, "MovieClient");
    movie(&mut rt.state, name)
}

/// A refused delete keeps the page and says why; nothing is offered to undo.
#[test]
fn a_refused_delete_offers_no_undo() {
    let mut rt = window(undoable());
    list(&mut rt, "DirectorClient");
    let p1 = rt.state.app.client.list(rt.state.app.location()).unwrap().data[0].clone();
    open(&mut rt, "Director", &p1);
    act(&mut rt, State::delete);
    assert!(shows(&rt, "Invalid input") && !shows(&rt, "deleted") && !shows(&rt, "Undo"), "{:#?}", names(&rt));
}

/// The server says at the start what a person may do, and says again when that changes.
#[test]
fn permissions_are_known_before_a_call_and_follow_the_server() {
    let server = Arc::new(InProcess::seeded_undoable());
    server.restrict();
    server.call_as(transport::EDITOR);
    let (mut rt, m1) = on_film_one(State::in_process(server.clone(), app::keys()));
    let offered = |rt: &Runtime<Ui>| ["save", "create", "delete", "undelete"].map(|a| rt.state.app.client.permission("MovieClient", a).offered());
    assert_eq!(offered(&rt), [true; 4], "offered before any was tried");
    assert!(shows(&rt, "Button Edit") && shows(&rt, "Button Delete"));

    let mut reads = AccessFilter::new();
    for op in ["read_movie", "list_movie"] {
        reads = reads.grant(Caller::named(transport::EDITOR), "filmology", op);
    }
    server.manager.set_access(reads);
    settle(&mut rt);
    assert_eq!(offered(&rt), [false; 4]);
    assert!(shows(&rt, "Film One") && !shows(&rt, "Button Edit") && !shows(&rt, "Button Delete"), "{:#?}", names(&rt));

    // Nothing at all: what is on screen is asked for again, and refused.
    server.manager.set_access(AccessFilter::new().grant(Caller::named(READER), "filmology", "read_movie"));
    settle(&mut rt);
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&m1));
    assert!(shows(&rt, "Not allowed"), "{:#?}", names(&rt));
}

/// Many changes at once lead to one read, which follows one that was on its way.
#[test]
fn a_burst_of_changes_is_read_once_after_the_read_on_its_way() {
    let (mut rt, m1) = on_film_one(State::new(InProcess::seeded()));
    rt.state.app.set_delay(1e9);
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "read", entity: Some(m1.clone()) }));
    let on_its_way = rt.state.app.inflight[0].0;
    let old = transport::block_on(rt.state.app.server.call(rt.state.app.inflight[0].1.clone()));
    for runtime in [91, 92, 93] {
        update_movie(&rt.state.app.server, &m1, runtime);
    }
    settle(&mut rt);
    assert_eq!(rt.state.app.inflight.len(), 1, "no second read beside it");
    rt.state.app.inflight.clear();
    act(&mut rt, |a| a.answered(on_its_way, old));
    assert_eq!(value(&rt, "runtime"), "0", "it was answered before the changes");
    assert_eq!(rt.state.app.inflight.len(), 1, "so one more follows");
    rt.state.app.set_delay(0.0);
    settle(&mut rt);
    assert_eq!(value(&rt, "runtime"), "93");
}

/// A view follows the entities it shows, by their labels too, and no other.
#[test]
fn a_view_is_read_again_for_what_it_shows_only() {
    let (mut rt, m1) = on_film_one(State::new(InProcess::seeded()));
    let director = transport::related(&rt.state.app.client.entity(&m1).unwrap().data, "director").unwrap()[0].0.clone();
    let mut asks = |id: &Id, ty: &str, event: &str| {
        rt.state.app.set_delay(1e9);
        rt.update(|s, _| s.app.changed("filmology", event, id, ty));
        settle(&mut rt);
        let asked = !rt.state.app.inflight.is_empty();
        rt.state.app.set_delay(0.0);
        settle(&mut rt);
        asked
    };
    assert!(asks(&m1, "Movie", "1"));
    assert!(asks(&director, "Director", "2"), "its name is on the movie's page");
    assert!(!asks(&Id::from_text("another"), "Movie", "3"));
    // What was typed into a form stays when the entity under it changes.
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m1.clone()) }));
    type_in(&mut rt, "alias", "mine");
    update_movie(&rt.state.app.server, &m1, 77);
    settle(&mut rt);
    let shown = rt.state.app.shown_values();
    assert_eq!((shown["alias"].as_str(), shown["runtime"].as_str()), ("mine", "77"));
}

/// The stream ends: the client looks for changes itself until there is another.
#[test]
fn without_the_stream_the_client_looks_by_itself() {
    let mut rt = window(State::over_http(InProcess::seeded(), transport::EDITOR));
    let wait = |rt: &mut Runtime<Ui>, what: &str, done: &dyn Fn(&Runtime<Ui>) -> bool| {
        for _ in 0..500 {
            settle(rt);
            if done(rt) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{what}: {:#?}", names(rt));
    };
    wait(&mut rt, "the stream", &|rt| rt.state.app.live && shows(rt, "Film Two") && rt.state.app.client.pending().is_empty());
    rt.state.app.server.manager.end_watches();
    wait(&mut rt, "its end", &|rt| !rt.state.app.live);
    let m2 = movie(&mut rt.state, "Film Two");
    open(&mut rt, "Movie", &m2);
    wait(&mut rt, "the movie", &|rt| value(rt, "runtime") == "0");
    update_movie(&rt.state.app.server, &m2, 95);
    // `settle` moves the app's clock on by a third of a second, so this is a few polls away.
    wait(&mut rt, "the poll", &|rt| value(rt, "runtime") == "95");
}

#[test]
fn the_palette_goes_everywhere_the_shell_goes_and_does_what_the_page_offers() {
    let (mut rt, m1) = on_film_one(undoable());
    let run = |rt: &mut Runtime<Ui>, typed: &str| {
        chord(rt, 'k');
        assert!(rt.state.palette.is_open());
        for c in typed.chars() {
            rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
        }
        press(rt, Key::Enter);
        assert!(!rt.state.palette.is_open(), "{typed}");
    };
    run(&mut rt, "directors");
    assert_eq!(here(&rt), ("DirectorClient", ViewKind::List));
    run(&mut rt, "back");
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&m1));
    run(&mut rt, "new actor");
    assert_eq!(here(&rt), ("ActorClient", ViewKind::Edit));
    run(&mut rt, "model");
    assert_eq!(here(&rt).1, ViewKind::Diagram);
    run(&mut rt, "settings");
    assert!(rt.state.settings.open);
    run(&mut rt, "movies");
    assert!(!rt.state.settings.open, "a page is not left under Settings");
    open(&mut rt, "Movie", &m1);
    run(&mut rt, "edit film one");
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    act(&mut rt, State::back);
    run(&mut rt, "delete");
    assert_eq!(listed(&rt), ["Film Two"]);
    assert!(shows(&rt, "Film One deleted"));

    // By the pointer, from the top bar.
    rt.update(|s, _| s.palette.open());
    settle(&mut rt);
    assert!(shows(&rt, "Dialog Commands"), "{:#?}", names(&rt));
}

/// Where a delete is final the palette asks as the page does, and no key works behind the question.
#[test]
fn the_palette_asks_before_a_final_delete_and_waits_behind_a_question() {
    let (mut rt, _) = on_film_one(State::new(InProcess::seeded()));
    assert!(crate::commands::commands(&rt.state).iter().any(|c| c.label() == "Delete Film One…"));
    rt.update(|s, _| crate::commands::run(s, "delete"));
    settle(&mut rt);
    assert!(shows(&rt, "Delete Film One?"), "{:#?}", names(&rt));
    chord(&mut rt, 'k');
    assert!(!rt.state.palette.is_open());
}

/// The palette holds nothing the server does not let this person do.
#[test]
fn the_palette_offers_a_reader_no_change() {
    let server = InProcess::seeded_undoable();
    server.restrict();
    server.call_as(READER);
    let (mut rt, _) = on_film_one(State::new(server));
    rt.update(|s, _| s.palette.open());
    settle(&mut rt);
    assert!(shows(&rt, "Movies") && shows(&rt, "Settings"), "{:#?}", names(&rt));
    for word in ["New ", "Edit", "Delete"] {
        assert!(!shows(&rt, word), "{word}: {:#?}", names(&rt));
    }
}
