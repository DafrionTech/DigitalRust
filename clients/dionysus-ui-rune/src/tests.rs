use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn runtime(scene: Scene) -> Runtime<Ui> {
    let mut ui = init();
    scene(&mut ui);
    let mut rt = Runtime::new(ui, render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    settle(&mut rt);
    rt
}

/// Delivers due answers and lays out, as the app's poll and frames do.
fn settle(rt: &mut Runtime<Ui>) {
    for _ in 0..20 {
        let now = rt.state.app.now + 1.0 / 60.0;
        rt.update(|s, tx| {
            render::poll(s, now, tx);
        });
        rt.frame(1.0 / 60.0);
    }
}

fn press(rt: &mut Runtime<Ui>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

fn focused(rt: &Runtime<Ui>) -> String {
    rt.elements().iter().find(|e| e.focused).map(|e| format!("{} {}", e.role, e.label.clone().unwrap_or_default())).unwrap_or_default()
}

/// Presses Tab until `want` has focus; returns how many presses it took.
fn tab_to(rt: &mut Runtime<Ui>, want: &str) -> usize {
    let mut seen = Vec::new();
    for n in 1..=40 {
        press(rt, Key::Tab);
        let f = focused(rt);
        if f.ends_with(want) {
            println!("{n} x Tab to {f}");
            return n;
        }
        seen.push(f);
    }
    panic!("Tab never reached {want}: {seen:#?}");
}

/// Names in the AccessKit tree: what a screen reader is given.
fn names(rt: &Runtime<Ui>) -> Vec<String> {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
}

fn shows(rt: &Runtime<Ui>, text: &str) -> bool {
    names(rt).iter().any(|n| n.contains(text))
}

fn here(rt: &Runtime<Ui>) -> (&'static str, ViewKind) {
    let at = rt.state.app.location();
    (at.controller, at.view)
}

use digitalrust_client_core::view::ViewKind;

#[test]
fn keyboard_walks_list_movie_director_and_back() {
    let mut rt = runtime(|_| {});
    assert!(shows(&rt, "Film One") && shows(&rt, "Film Two"), "{:#?}", names(&rt));
    tab_to(&mut rt, "grid Movies");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail), "Return on a row opens the movie");
    assert!(shows(&rt, "Film One"));

    tab_to(&mut rt, "Director");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(here(&rt), ("DirectorClient", ViewKind::Detail), "Director goes through the server to the director");
    assert!(shows(&rt, "Director One") && shows(&rt, "Film Two"), "P1 with M1 and M2: {:#?}", names(&rt));

    tab_to(&mut rt, "Back");
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail), "Back returns to the movie");
}

#[test]
fn every_movie_widget_is_reached_by_tab_and_named() {
    let mut rt = runtime(|s| open_movie(s, "Film One"));
    let mut seen = Vec::new();
    for _ in 0..40 {
        press(&mut rt, Key::Tab);
        seen.push(focused(&rt));
    }
    for want in ["name", "alias", "created", "directorName", "Director", "1927", "Director One", "Actor One"] {
        assert!(seen.iter().any(|f| f.ends_with(want)), "Tab reaches {want}: {seen:#?}");
    }
    assert!(seen.iter().all(|f| !f.trim().is_empty() && f.contains(' ')), "every stop is named: {seen:#?}");
}

#[test]
fn read_only_values_cannot_be_edited() {
    let mut rt = runtime(|s| open_movie(s, "Film Two"));
    for field in ["created", "directorName", "name"] {
        tab_to(&mut rt, field);
        let before = rt.state.fields[field].text.as_str().to_owned();
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(rt.state.fields[field].text.as_str(), before, "{field} is not editable");
    }
    assert!(shows(&rt, "Director One"), "the value reference shows the director's name");
    // A screen reader is told too: every value entry is marked read-only.
    let tree = rt.accessibility_tree();
    let entries: Vec<_> = tree.nodes.iter().filter(|(_, n)| format!("{:?}", n.role()) == "TextInput").collect();
    assert!(entries.len() >= 13 && entries.iter().all(|(_, n)| n.is_read_only()), "{} entries", entries.len());
}

#[test]
fn each_ending_looks_distinct() {
    let cases: [(Scene, &str); 6] = [
        (|s| *s = Ui::new(State::new(InProcess::empty())), "No movies on the server"),
        (|s| s.app.server.fail_with(Some(StorageFailure::Failed)), "Failure"),
        (|s| s.app.server.prepare(Outcome::Refused(Refused::NotAllowed)), "Not allowed"),
        (|s| s.app.server.prepare(Outcome::Refused(Refused::UnknownOperation)), "Unknown operation"),
        (|s| { s.app.deliver(0.0); s.app.open("MovieClient", &KINDS[0], Id::from_text("nope")) }, "Not found"),
        (|s| s.app.set_delay(1e9), "Loading movies"),
    ];
    let words = ["No movies on the server", "Failure", "Not allowed", "Unknown operation", "Not found", "Loading movies"];
    for (scene, want) in cases {
        let rt = runtime(scene);
        assert!(shows(&rt, want), "{want}: {:#?}", names(&rt));
        for other in words.iter().filter(|w| **w != want) {
            assert!(!shows(&rt, other), "{want} also shows {other}");
        }
        assert!(want == "No movies on the server" || !shows(&rt, "Film One"), "{want} shows no movie");
    }
}

#[test]
fn a_slow_answer_leaves_the_client_usable() {
    let mut rt = runtime(|s| {
        let id = movie(s, "Film Two");
        s.app.set_delay(5.0);
        s.app.open("MovieClient", &KINDS[0], id);
    });
    assert!(shows(&rt, "Waiting for the server"), "in flight: {:#?}", names(&rt));
    // The person can still navigate while the answer is awaited.
    tab_to(&mut rt, "Dates");
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("DateClient", ViewKind::List));
    rt.update(|s, _| s.app.back());
    for _ in 0..20 {
        settle(&mut rt);
    }
    assert!(shows(&rt, "Film Two") && shows(&rt, "color"), "{:#?}", names(&rt));
}

/// Reference check 1.a: M1 with its colour and poster; D1, P1 and A1 with their movies.
#[test]
fn following_m1s_relationships_shows_what_the_server_holds() {
    let mut rt = runtime(|s| open_movie(s, "Film One"));
    assert!(shows(&rt, "black and white") && shows(&rt, "film-one.png"), "{:#?}", names(&rt));
    for (button, ty, role, movies) in [
        ("1927", "DateClient", "released", &["Film One"][..]),
        ("1927", "DateClient", "premiered", &["Film Two"][..]),
        ("Director One", "DirectorClient", "movies", &["Film One", "Film Two"][..]),
        ("Actor One", "ActorClient", "appearsIn", &["Film One"][..]),
    ] {
        tab_to(&mut rt, &format!("button {button}"));
        press(&mut rt, Key::Enter);
        assert_eq!(here(&rt), (ty, ViewKind::Detail));
        let panel = rt.state.app.client.entity(rt.state.app.location().entity.as_ref().unwrap()).unwrap();
        let mut shown: Vec<String> = transport::related(&panel.data, role).unwrap().into_iter().map(|(_, l)| l).collect();
        shown.sort();
        assert_eq!(shown, movies, "{role}");
        assert!(shows(&rt, role), "{role} is its own panel");
        rt.update(|s, _| s.app.back());
        settle(&mut rt);
    }
}

#[test]
fn primary_actions_carry_the_accent() {
    let k = render::dafrion();
    let accent = rune::color::hex("#A78BFA").unwrap();
    assert_eq!(k.c.bg_contrast, accent, "the Contrast (primary) button fill is the accent");
    assert_eq!(k.c.bg_accent, accent);
}

/// DUK-04: views reach the runtime only through gestures on their governing controller.
#[test]
fn views_emit_gestures_only() {
    let renderer = include_str!("render.rs");
    for forbidden in [".dispatch(", ".complete(", "Transport", "app.server"] {
        assert!(!renderer.contains(forbidden), "render.rs uses {forbidden}");
    }
    let app = include_str!("app.rs");
    assert!(!app.contains("rune"), "the app and its controllers do not name Rune");
    let core = include_str!("../../../crates/digitalrust-client-core/Cargo.toml");
    assert!(!core.contains("rune"), "controller contracts have no renderer dependency");
}
