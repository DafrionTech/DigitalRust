use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

/// Permissions, changes and Undo from the server, and the palette (ADR-034, ADR-035).
mod told;

fn runtime(scene: Scene) -> Runtime<Ui> {
    let mut ui = start();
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
    assert_eq!(dionysus_theme::Look::default().palette().accent, "#67E8F9", "Dafrion's accent (desktop --primary)");
    for look in Look::all() {
        let k = render::kit(&look);
        let accent = rune::color::hex(look.palette().accent).unwrap();
        assert_eq!(k.c.bg_contrast, accent, "{}: the Contrast (primary) button fill is the accent", look.name());
        assert_eq!(k.c.bg_accent, accent);
    }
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

// ---- Work (Dionysus step 2) ----

use app::{Offer, Pick};
use digitalrust_client_runtime::{Ending, Permission, Status};

fn on(state: Ui) -> Runtime<Ui> {
    let mut rt = Runtime::new(state, render::view, (1000.0, 900.0), Env { system_dark: true, scale: 1.0 });
    settle(&mut rt);
    rt
}

fn type_in(rt: &mut Runtime<Ui>, field: &str, text: &str) {
    rt.update(|s, _| s.type_text(field, text));
    settle(rt);
}

/// Runs `f` on the app as a gesture handler would, then lets the answers arrive.
fn act(rt: &mut Runtime<Ui>, f: impl FnOnce(&mut State)) {
    rt.update(|s, _| f(&mut s.app));
    settle(rt);
}

fn list(rt: &mut Runtime<Ui>, client: &'static str) {
    act(rt, |a| a.gesture(client, Gesture::Choose { action: "list", entity: None }));
}

/// Fills the create form of `client`'s list and sends it; returns the entity it opened.
fn add(rt: &mut Runtime<Ui>, client: &'static str, typed: &[(&str, &str)], picks: &[(&str, &Id)]) -> Id {
    list(rt, client);
    act(rt, |a| a.gesture(client, Gesture::Choose { action: "add", entity: None }));
    for (field, text) in typed {
        type_in(rt, field, text);
    }
    for (field, id) in picks {
        let far = app::kind_of_type(digitalrust_conformance::filmology::MODEL.side(rt.state.app.kind().ty, field).unwrap().far.entity_type).unwrap();
        act(rt, |a| a.pick(Pick::Field((*field).into()), far));
        act(rt, |a| a.picked((*id).clone()));
    }
    act(rt, State::submit);
    assert_eq!(here(rt), (client, ViewKind::Detail), "{:?}", rt.state.app.client.status(rt.state.app.location()));
    rt.state.app.location().entity.clone().unwrap()
}

fn open(rt: &mut Runtime<Ui>, ty: &str, id: &Id) {
    let k = app::kind_of_type(ty).unwrap();
    act(rt, |a| a.open(k.client, k, id.clone()));
}

/// The labels under `role` of the entity on screen, as the server's answer has them.
fn role_labels(rt: &Runtime<Ui>, role: &str) -> Vec<String> {
    let at = rt.state.app.location();
    let record = &rt.state.app.client.entity(at.entity.as_ref().unwrap()).unwrap().data;
    let mut l: Vec<String> = transport::related(record, role).unwrap().into_iter().map(|(_, l)| l).collect();
    l.sort();
    l
}

fn value(rt: &Runtime<Ui>, name: &str) -> String {
    rt.state.app.shown_values().get(name).cloned().unwrap_or_default()
}

fn pick_role(rt: &mut Runtime<Ui>, role: &'static str, offer: Offer, far: &Id) {
    let ty = digitalrust_conformance::filmology::MODEL.side(rt.state.app.kind().ty, role).unwrap().far.entity_type;
    act(rt, |a| a.pick(Pick::Role(role, offer), app::kind_of_type(ty).unwrap()));
    act(rt, |a| a.picked(far.clone()));
}

fn listed(rt: &Runtime<Ui>) -> Vec<String> {
    let ids = rt.state.app.client.list(rt.state.app.location()).unwrap().data.clone();
    let mut l: Vec<String> = ids.iter().filter_map(|id| transport::label(&rt.state.app.client.entity(id)?.data.values)).collect();
    l.sort();
    l
}

/// Every request of one change, sent: one request to one public operation (Dionysus 2.3).
fn sent_once(rt: &mut Runtime<Ui>, f: impl FnOnce(&mut State)) -> Vec<&'static str> {
    rt.state.app.set_delay(1e9);
    rt.update(|s, _| f(&mut s.app));
    let sent: Vec<_> = rt.state.app.inflight.iter().map(|(_, c, _)| c.operation.method).collect();
    rt.state.app.set_delay(0.0);
    settle(rt);
    sent
}

/// The Work scenario of reference section 6, steps 1 to 20, as Editor on an empty store.
#[test]
fn work_scenario_as_editor() {
    let mut rt = on(Ui::new(State::new(InProcess::empty())));
    // 1. Date 1927 appears in the date list.
    let d1 = add(&mut rt, "DateClient", &[("year", "1927")], &[]);
    act(&mut rt, State::back);
    assert_eq!(here(&rt), ("DateClient", ViewKind::List), "Back skips the sent form");
    assert_eq!(listed(&rt), ["1927"]);

    // 2. Year 927: refused before sending, the form keeps 927; past the early check the server refuses it too.
    act(&mut rt, |a| a.gesture("DateClient", Gesture::Choose { action: "add", entity: None }));
    type_in(&mut rt, "year", "927");
    assert_eq!(sent_once(&mut rt, State::submit), Vec::<&str>::new(), "nothing is sent");
    let (early, true) = rt.state.app.refusal().map(|(i, e)| (i.clone(), e)).unwrap() else { panic!("early") };
    assert_eq!((early.check.as_str(), early.field.as_deref()), ("restriction", Some("year")));
    assert_eq!(rt.state.fields["year"].text.as_str(), "927");
    assert!(shows(&rt, "Checked before sending"), "{:#?}", names(&rt));
    rt.state.app.early_checks = false;
    assert_eq!(sent_once(&mut rt, State::submit), ["create_date"]);
    let (server, false) = rt.state.app.refusal().map(|(i, e)| (i.clone(), e)).unwrap() else { panic!("server") };
    assert_eq!((server.check, server.field), (early.check, early.field), "the same kind of message, next to the year");
    assert_eq!(rt.state.fields["year"].text.as_str(), "927");
    assert!(shows(&rt, "Refused by the server"));
    rt.state.app.early_checks = true;
    act(&mut rt, State::back);

    // 3. Director One.
    let p1 = add(&mut rt, "DirectorClient", &[("name", "Director One")], &[]);
    // 4. Film One: empty colour, poster, D1, P1. The server's rule colours it.
    let typed = [("name", "Film One"), ("primaryPoster.fileName", "film-one.png")];
    let m1 = add(&mut rt, "MovieClient", &typed, &[("releaseDate", &d1), ("director", &p1)]);
    assert_eq!(value(&rt, "color"), "black and white", "{:?}", rt.state.app.client.entity(&m1));
    assert_eq!(role_labels(&rt, "primaryPoster"), ["film-one.png"]);

    // 5. Film X with only its name: defaults, offered to complete; its delete warns of the poster.
    let fx = add(&mut rt, "MovieClient", &[("name", "Film X")], &[]);
    for role in ["primaryPoster", "releaseDate", "director"] {
        assert_eq!(role_labels(&rt, role).len(), 1, "{role} by default");
    }
    assert!(shows(&rt, "Change releaseDate") && shows(&rt, "Change director"), "{:#?}", names(&rt));
    // The default poster is completed from the edit form: one update_movie, the same poster kept.
    let poster = transport::related(&rt.state.app.client.entity(&fx).unwrap().data, "primaryPoster").unwrap();
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(fx.clone()) }));
    type_in(&mut rt, "primaryPoster.fileName", "film-x.png");
    assert_eq!(sent_once(&mut rt, State::submit), ["update_movie"]);
    let after = transport::related(&rt.state.app.client.entity(&fx).unwrap().data, "primaryPoster").unwrap();
    assert_eq!(after, [(poster[0].0.clone(), "film-x.png".to_owned())]);
    act(&mut rt, State::delete);
    assert!(shows(&rt, "Its poster ") && shows(&rt, "is deleted with it"), "{:#?}", names(&rt));
    assert_eq!(sent_once(&mut rt, State::confirm_delete), ["delete_movie"]);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List));
    assert_eq!(listed(&rt), ["Film One"]);
    open(&mut rt, "Movie", &fx);
    assert_eq!(rt.state.app.client.status(rt.state.app.location()), Status::Ended(&Ending::NotFound));
    list(&mut rt, "DateClient");
    assert_eq!(listed(&rt).len(), 2, "the default date stays: {:?}", listed(&rt));
    list(&mut rt, "DirectorClient");
    assert_eq!(listed(&rt).len(), 2, "the default director stays");

    // 6. Actor One, attached to M1's cast.
    let a1 = add(&mut rt, "ActorClient", &[("name", "Actor One")], &[]);
    open(&mut rt, "Movie", &m1);
    pick_role(&mut rt, "cast", Offer::Attach, &a1);
    assert_eq!(role_labels(&rt, "cast"), ["Actor One"]);
    open(&mut rt, "Actor", &a1);
    assert_eq!(role_labels(&rt, "appearsIn"), ["Film One"]);
    // From the actor's end too (Dionysus 2.6): detach and attach Film One, each one request.
    assert_eq!(sent_once(&mut rt, |a| a.relate("appearsIn", Offer::Detach, Some(m1.clone()))), ["remove_cast"]);
    assert_eq!(role_labels(&rt, "appearsIn"), Vec::<String>::new());
    assert!(shows(&rt, "Attach to appearsIn"), "{:#?}", names(&rt));
    pick_role(&mut rt, "appearsIn", Offer::Attach, &m1);
    assert_eq!(role_labels(&rt, "appearsIn"), ["Film One"]);
    assert!(shows(&rt, "Detach Film One"), "{:#?}", names(&rt));

    // 7. Date 1984, and Film Two with colour "color".
    let d2 = add(&mut rt, "DateClient", &[("year", "1984")], &[]);
    let typed = [("name", "Film Two"), ("color", "color"), ("primaryPoster.fileName", "film-two.png")];
    let m2 = add(&mut rt, "MovieClient", &typed, &[("releaseDate", &d2), ("director", &p1)]);
    assert_eq!(value(&rt, "color"), "color");
    list(&mut rt, "DateClient");
    assert!(listed(&rt).contains(&"1984".to_owned()));

    // 8, 9. P1 has M1 and M2; its delete is refused with the server's reason, and nothing changes.
    open(&mut rt, "Director", &p1);
    assert_eq!(role_labels(&rt, "movies"), ["Film One", "Film Two"]);
    act(&mut rt, State::delete);
    assert!(!shows(&rt, "is deleted with it"), "a director owns nothing");
    act(&mut rt, State::confirm_delete);
    let Status::Ended(Ending::Refused(digitalrust_client_core::transport::Refused::InvalidInput(why))) = rt.state.app.client.status(rt.state.app.location()) else {
        panic!("{:?}", rt.state.app.client.status(rt.state.app.location()))
    };
    println!("step 9 refused: {} {:?} {}", why.check, why.field, why.message);
    assert!(shows(&rt, "Invalid input"));
    open(&mut rt, "Director", &p1);
    assert_eq!(role_labels(&rt, "movies"), ["Film One", "Film Two"]);

    // 10. M2's premiere date D1: two widgets on D1.
    open(&mut rt, "Movie", &m2);
    assert_eq!(sent_once(&mut rt, |a| a.pick(Pick::Role("premiereDate", Offer::Select), &KINDS[1])), ["list_date"]);
    assert_eq!(sent_once(&mut rt, |a| a.picked(d1.clone())), ["set_premiere_date"]);
    assert_eq!(role_labels(&rt, "premiereDate"), ["1927"], "reread after the change");
    open(&mut rt, "Date", &d1);
    assert_eq!((role_labels(&rt, "released"), role_labels(&rt, "premiered")), (vec!["Film One".to_owned()], vec!["Film Two".to_owned()]));

    // 11. M2's release date D1: its colour stays.
    open(&mut rt, "Movie", &m2);
    pick_role(&mut rt, "releaseDate", Offer::Select, &d1);
    assert_eq!(value(&rt, "color"), "color");
    open(&mut rt, "Date", &d1);
    assert_eq!(role_labels(&rt, "released"), ["Film One", "Film Two"]);

    // 12. No way to detach M1's poster.
    open(&mut rt, "Movie", &m1);
    assert!(!shows(&rt, "Detach film-one.png") && !shows(&rt, "Change primaryPoster"), "{:#?}", names(&rt));
    assert!(shows(&rt, "Detach Actor One"), "the cast offers detach");

    // 13. Delete M1: the poster goes with it; D1, P1, A1 stay; A1 has no movie.
    act(&mut rt, State::delete);
    assert!(shows(&rt, "Its poster film-one.png is deleted with it"), "{:#?}", names(&rt));
    act(&mut rt, State::confirm_delete);
    assert_eq!(listed(&rt), ["Film Two"]);
    open(&mut rt, "Actor", &a1);
    assert_eq!(role_labels(&rt, "appearsIn"), Vec::<String>::new());
    for (ty, id) in [("Date", &d1), ("Director", &p1)] {
        open(&mut rt, ty, id);
        assert_eq!(rt.state.app.client.status(rt.state.app.location()), Status::Ended(&Ending::Found), "{ty} stays");
    }

    // 14. M1 from its old address: not found, not a failure.
    open(&mut rt, "Movie", &m1);
    assert!(shows(&rt, "Not found") && !shows(&rt, "Failure"));

    // 15, 16. M2's directorName shows Director One, and no form edits it.
    open(&mut rt, "Movie", &m2);
    assert_eq!(value(&rt, "directorName"), "Director One");
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    // Read-only values and value references are not part of a form at all.
    let fields: Vec<String> = rt.state.app.form_fields().into_iter().map(|f| f.name).collect();
    assert!(!fields.iter().any(|f| ["directorName", "created", "creator"].contains(&f.as_str())), "{fields:?}");
    assert!(fields.contains(&"name".to_owned()) && fields.contains(&"runtime".to_owned()), "{fields:?}");
    assert!(!rt.state.app.shown_values().contains_key("directorName"), "nothing to send");
    act(&mut rt, State::back);

    // 17. Director: through the server to P1.
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: Some(m2.clone()) }));
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&p1));

    // 18. M2 runtime 30: the server's rule sets the description and alias; one request.
    open(&mut rt, "Movie", &m2);
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    type_in(&mut rt, "runtime", "30");
    assert_eq!(sent_once(&mut rt, State::submit), ["update_movie"]);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail));
    assert_eq!((value(&rt, "runtime"), value(&rt, "description"), value(&rt, "alias")), ("30".into(), "short film".into(), "Film Two (short)".into()));

    // 19. M3 with empty description and alias.
    let typed = [("name", "The Longest Film Name"), ("primaryPoster.fileName", "m3.png")];
    let m3 = add(&mut rt, "MovieClient", &typed, &[("releaseDate", &d2), ("director", &p1)]);
    assert_eq!((value(&rt, "description"), value(&rt, "alias")), (String::new(), String::new()));

    // 20. M3 runtime 30: refused for the alias; the form keeps 30; the server shows what it stored.
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m3.clone()) }));
    type_in(&mut rt, "runtime", "30");
    act(&mut rt, State::submit);
    let (refused, false) = rt.state.app.refusal().map(|(i, e)| (i.clone(), e)).unwrap() else { panic!("server refusal") };
    println!("step 20 refused: {} {:?} {}", refused.check, refused.field, refused.message);
    assert_eq!(refused.field.as_deref(), Some("alias"));
    assert_eq!((value(&rt, "runtime"), value(&rt, "description"), value(&rt, "alias")), ("30".into(), String::new(), String::new()));
    act(&mut rt, State::back);
    println!("step 20: the server shows runtime {:?}", value(&rt, "runtime"));
    assert_eq!((value(&rt, "description"), value(&rt, "alias")), (String::new(), String::new()));
}

/// Reviewer check 5: every field of a refused movie form still holds what was typed.
#[test]
fn a_refused_movie_form_keeps_every_typed_field() {
    let mut rt = runtime(|s| open_movie(s, "Film One"));
    let m1 = rt.state.app.location().entity.clone();
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: m1 }));
    rt.state.app.early_checks = false;
    let typed = [("name", "Renamed"), ("country", "Italy"), ("plot", "A plot"), ("alias", "an alias well over twenty characters")];
    for (field, text) in typed {
        type_in(&mut rt, field, text);
    }
    act(&mut rt, State::submit);
    assert!(matches!(rt.state.app.refusal(), Some((i, false)) if i.field.as_deref() == Some("alias")));
    for (field, text) in typed {
        assert_eq!(rt.state.fields[field].text.as_str(), text, "{field}");
    }
    assert!(shows(&rt, "Invalid input: restriction · alias"), "{:#?}", names(&rt));
}

/// Checks 2.a and 2.b: Reader is offered no change anywhere; a delete sent by hand is refused.
#[test]
fn reader_is_offered_no_change_and_the_server_refuses_a_delete() {
    let mut rt = runtime(as_reader);
    let changes = ["Add ", "Edit", "Delete", "Change ", "Attach", "Detach", "Clear ", "Select ", "New "];
    let mut seen = 0;
    for k in &KINDS {
        list(&mut rt, k.client);
        let ids = rt.state.app.client.list(rt.state.app.location()).unwrap().data.clone();
        for id in ids {
            open(&mut rt, k.ty, &id);
            seen += 1;
            let offered: Vec<_> = names(&rt).into_iter().filter(|n| n.starts_with("Button") && changes.iter().any(|c| n.contains(c))).collect();
            assert!(offered.is_empty(), "{} offers {offered:?}", k.ty);
        }
        list(&mut rt, k.client);
        assert!(!shows(&rt, "Add "), "{} list offers no add", k.plural);
    }
    assert_eq!(seen, 6, "two movies, two dates, a director and an actor, opened");
    list(&mut rt, "MovieClient");
    let m2 = movie(&mut rt.state, "Film Two");
    open(&mut rt, "Movie", &m2);
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "delete", entity: Some(m2.clone()) }));
    assert!(shows(&rt, "Not allowed"), "{:#?}", names(&rt));
    assert_eq!(rt.state.app.client.permission("MovieClient", "delete"), Permission::Forbidden);
    open(&mut rt, "Movie", &m2);
    assert_eq!(value(&rt, "name"), "Film Two", "M2 unchanged");
}

/// A keyboard-only edit: open Film Two, Edit, type a runtime, Return saves (DUK-10).
#[test]
fn keyboard_only_edit() {
    let mut rt = runtime(|_| {});
    tab_to(&mut rt, "grid Movies");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert!(shows(&rt, "Film Two"));
    tab_to(&mut rt, "button Edit");
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    tab_to(&mut rt, "runtime");
    press(&mut rt, Key::Text("30".into()));
    println!("focused after typing: {}", focused(&rt));
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail), "Return saved: {:?} {:?} {:?}", rt.state.app.refusal(), rt.state.app.client.draft(rt.state.app.location()), rt.state.app.client.status(rt.state.app.location()));
    assert_eq!(value(&rt, "runtime"), "30");
    assert_eq!(value(&rt, "alias"), "Film Two (short)", "from the server's rule");
}

/// HTTP mode: calls leave the UI thread and come back through the waker; the caller is sent.
#[test]
fn over_http_off_the_ui_thread() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let woken = Arc::new(AtomicUsize::new(0));
    let w = woken.clone();
    let state = State::over_http(InProcess::seeded(), transport::EDITOR);
    state.set_wake(Arc::new(move || {
        w.fetch_add(1, Ordering::SeqCst);
    }));
    let mut rt = Runtime::new(Ui::new(state), render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    let wait = |rt: &mut Runtime<Ui>, done: &dyn Fn(&Runtime<Ui>) -> bool| {
        for _ in 0..200 {
            settle(rt);
            if done(rt) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no answer over HTTP: {:#?}", names(rt));
    };
    wait(&mut rt, &|rt| shows(rt, "Film One"));
    let m2 = movie(&mut rt.state, "Film Two");
    rt.update(|s, _| s.app.open("MovieClient", &KINDS[0], m2.clone()));
    assert!(matches!(rt.state.app.client.status(rt.state.app.location()), Status::Pending(_)), "the gesture returned before the answer");
    wait(&mut rt, &|rt| rt.state.app.client.entity(&m2).is_some() && shows(rt, "Director One"));
    assert!(woken.load(Ordering::SeqCst) > 0, "the worker woke the UI");

    // A change made elsewhere shows: the server tells of it, and the client reads M2 again. It does
    // not look by itself.
    wait(&mut rt, &|rt| rt.state.app.live && rt.state.app.client.pending().is_empty());
    assert_eq!(rt.state.app.next_due(), None, "nothing to wait for but the server");
    update_movie(&rt.state.app.server, &m2, 95);
    assert_eq!(value(&rt, "runtime"), "0");
    wait(&mut rt, &|rt| value(rt, "runtime") == "95");

    // A refused field over the wire: check and field from the server's body.
    act(&mut rt, |a| a.gesture("DateClient", Gesture::Choose { action: "add", entity: None }));
    rt.state.app.early_checks = false;
    type_in(&mut rt, "year", "927");
    act(&mut rt, State::submit);
    wait(&mut rt, &|rt| rt.state.app.refusal().is_some());
    let (i, false) = rt.state.app.refusal().unwrap() else { panic!() };
    assert_eq!((i.check.as_str(), i.field.as_deref()), ("restriction", Some("year")));

    // A change does not read a refused Edit Form again: the refusal stays with what was typed.
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    type_in(&mut rt, "alias", "an alias well over twenty characters");
    act(&mut rt, State::submit);
    wait(&mut rt, &|rt| rt.state.app.refusal().is_some());
    update_movie(&rt.state.app.server, &m2, 96);
    std::thread::sleep(std::time::Duration::from_millis(100));
    settle(&mut rt);
    wait(&mut rt, &|rt| rt.state.app.client.pending().is_empty());
    assert!(matches!(rt.state.app.refusal(), Some((i, false)) if i.field.as_deref() == Some("alias")), "{:#?}", names(&rt));

    // Reader over HTTP: the server answers 403, shown as not allowed.
    let server = InProcess::seeded();
    server.restrict();
    let mut rt = Runtime::new(Ui::new(State::over_http(server, READER)), render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    wait(&mut rt, &|rt| shows(rt, "Film Two"));
    let m2 = movie(&mut rt.state, "Film Two");
    assert_eq!(rt.state.app.client.permission("MovieClient", "delete"), Permission::Forbidden, "the server said so before it was tried");
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "delete", entity: Some(m2) }));
    wait(&mut rt, &|rt| shows(rt, "Not allowed"));
    assert_eq!(rt.state.app.client.permission("MovieClient", "delete"), Permission::Forbidden);
}

// Navigate (Dionysus step 3) and Stay current (step 4).

use digitalrust_client_core::transport::{Answer, Call, OperationRef, Transport};
use digitalrust_core::concept::Fields;
use digitalrust_runtime::watch::Signal;
use std::collections::BTreeMap;

fn update_movie(server: &InProcess, movie: &Id, runtime: i64) {
    let call = Call {
        operation: OperationRef { controller: "MovieController", method: "update_movie" },
        entity: Some(movie.clone()),
        input: [("runtime".to_owned(), Value::Int(runtime))].into(),
    };
    assert!(matches!(transport::block_on(server.call(call)), Ok(Outcome::Found(_))));
}

/// The server's own copy of a movie, read past every client.
fn server_movie(server: &InProcess, movie: &Id) -> BTreeMap<String, String> {
    let call = Call { operation: OperationRef { controller: "MovieController", method: "read_movie" }, entity: Some(movie.clone()), input: Fields::new() };
    let Ok(Outcome::Found(Answer::One(r))) = transport::block_on(server.call(call)) else { panic!("the movie reads") };
    r.values.iter().map(|(k, v)| (k.clone(), transport::show(v))).collect()
}

fn scene(name: &str) -> Scene {
    SCENES.iter().find(|(n, _)| *n == name).expect("a scene of that name").1
}

/// Scenario step 17 and DUK §6: action keys route between client controllers and their views
/// (`list`, `show`, `edit`), through the server where the key says so; Back always works.
#[test]
fn navigation_follows_action_keys_and_back_always_works() {
    let mut rt = runtime(|_| {});
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List));
    assert!(!rt.state.app.client.back(), "on the first view Back has nowhere to go, and nothing breaks");
    let m2 = movie(&mut rt.state, "Film Two");
    open(&mut rt, "Movie", &m2);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail), "open_movie: key to MovieClient, method show");
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit), "edit: the same controller's form");
    act(&mut rt, State::back);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail));

    // Through the server: read_movie_director, then the key to DirectorClient, method show, on P1.
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: Some(m2.clone()) }));
    assert_eq!(here(&rt), ("DirectorClient", ViewKind::Detail));
    assert!(shows(&rt, "Director One"), "{:#?}", names(&rt));
    act(&mut rt, State::back);
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&m2), "Back returns to M2");

    // Back while the director is still on its way: the late answer does not drag the person off.
    rt.state.app.set_delay(3.0);
    rt.update(|s, _| s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: Some(m2.clone()) }));
    rt.update(|s, _| s.app.back());
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List));
    rt.state.app.set_delay(0.0);
    for _ in 0..20 {
        settle(&mut rt);
    }
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List), "the answer came back to a view the person had left");
}

/// Reference check 3.a: with the key from MovieClient to DirectorClient removed, *Director*
/// stays in the movie view: nothing is sent, nothing is shown as broken.
#[test]
fn removing_the_director_key_keeps_the_movie_view() {
    let mut rt = on(Ui::new(without_director_key()));
    let m2 = movie(&mut rt.state, "Film Two");
    open(&mut rt, "Movie", &m2);
    assert!(shows(&rt, "Director"), "the action is still offered: {:#?}", names(&rt));
    rt.state.app.set_delay(1e9);
    rt.update(|s, _| s.app.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: Some(m2.clone()) }));
    assert!(rt.state.app.inflight.is_empty(), "no request");
    rt.state.app.set_delay(0.0);
    settle(&mut rt);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail));
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&m2));
    assert!(shows(&rt, "Film Two") && !shows(&rt, "Failure") && !shows(&rt, "Not found") && !shows(&rt, "Unknown operation"), "{:#?}", names(&rt));
}

/// Dionysus reviewer check 3 of step 3: no client controller holds the server's rules.
#[test]
fn client_controllers_hold_no_business_rule() {
    let sources = [include_str!("app.rs"), include_str!("render.rs"), include_str!("../../../crates/digitalrust-client-core/src/controller.rs"), include_str!("../../../crates/digitalrust-client-runtime/src/lib.rs")];
    for src in sources {
        for rule in ["silent_era_color", "short_film_label", "1930", "black and white", "short film", "(short)"] {
            assert!(!src.contains(rule), "{rule} found in a client source");
        }
    }
}

/// Reference checks 4.a and 4.b: two clients on M2; one changes it; the other reads M2 again when
/// the server says that it changed, once, however often it says so.
#[test]
fn two_clients_stay_current_by_events_taken_once() {
    use std::sync::Arc;
    let server = Arc::new(InProcess::seeded());
    let signals = server.signals();
    let mut a = on(Ui::new(State::in_process(server.clone(), app::keys())));
    let mut b = on(Ui::new(State::in_process(server.clone(), app::keys())));
    let m2 = movie(&mut a.state, "Film Two");
    open(&mut a, "Movie", &m2);
    open(&mut b, "Movie", &m2);
    assert_eq!(value(&b, "runtime"), "0");

    // b holds its reads, to count them.
    b.state.app.set_delay(1e9);
    act(&mut a, |s| s.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    type_in(&mut a, "runtime", "95");
    act(&mut a, State::submit);
    let Ok(Signal::Changed(change)) = signals.try_recv() else { panic!("the server told of the change") };
    assert_eq!((&change.id, change.types[0]), (&m2, "Movie"), "it names the movie, and no value of it");
    settle(&mut b);
    let reads = |b: &Runtime<Ui>| b.state.app.inflight.iter().filter(|(_, c, _)| c.operation.method == "read_movie").count();
    assert_eq!(reads(&b), 1, "the event leads to one read of M2");
    b.state.app.set_delay(0.0);
    settle(&mut b);
    assert_eq!(value(&b, "runtime"), "95", "without a reload");

    // The same event three times: one read.
    b.state.app.set_delay(1e9);
    for _ in 0..3 {
        b.update(|s, _| s.app.changed("filmology", "event-1", &m2, "Movie"));
    }
    settle(&mut b);
    assert_eq!(reads(&b), 1, "a repeat by source and ID is taken once");
    b.state.app.set_delay(0.0);
    settle(&mut b);
    b.state.app.set_delay(1e9);
    b.update(|s, _| s.app.changed("filmology", "event-1", &m2, "Movie"));
    settle(&mut b);
    assert!(b.state.app.inflight.is_empty(), "delivered again later, still no read");
    b.state.app.set_delay(0.0);

    // Dionysus reviewer check 1: the new runtime, description and alias, as the server set them.
    act(&mut a, |s| s.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m2.clone()) }));
    type_in(&mut a, "runtime", "30");
    act(&mut a, State::submit);
    settle(&mut b);
    let held = server_movie(&server, &m2);
    for name in ["runtime", "description", "alias"] {
        assert_eq!(value(&b, name), held[name], "{name}");
    }
    assert_eq!(value(&b, "alias"), "Film Two (short)");
}

/// DUK-08: a late answer to an older read never replaces the newer one on screen.
#[test]
fn an_out_of_order_answer_never_overwrites_newer_data() {
    let mut rt = runtime(|s| open_movie(s, "Film Two"));
    let m2 = rt.state.app.location().entity.clone().unwrap();
    rt.state.app.set_delay(1e9);
    let read = |rt: &mut Runtime<Ui>| rt.update(|s, _| s.app.gesture("MovieClient", Gesture::Choose { action: "read", entity: Some(m2.clone()) }));
    read(&mut rt);
    read(&mut rt);
    let mut sent = std::mem::take(&mut rt.state.app.inflight);
    let (newer, newer_call, _) = sent.pop().unwrap();
    let (older, older_call, _) = sent.pop().unwrap();
    assert!(older < newer);
    // The older read is answered by the server before the change, the newer one after it.
    let old_answer = transport::block_on(rt.state.app.server.call(older_call));
    update_movie(&rt.state.app.server, &m2, 95);
    let new_answer = transport::block_on(rt.state.app.server.call(newer_call));
    rt.update(|s, _| {
        s.app.answered(newer, new_answer);
        s.app.answered(older, old_answer);
    });
    // Checked before the next delivery, which would take the change's event and read M2 again.
    assert_eq!(value(&rt, "runtime"), "95", "the late answer with runtime 0 was not applied");
    rt.state.app.set_delay(0.0);
    settle(&mut rt);
    assert_eq!(value(&rt, "runtime"), "95");
}

/// Reference check 4.c: the list stays, marked as earlier with its time; the client says the server
/// is out of reach and stays usable.
#[test]
fn out_of_reach_marks_the_list_as_earlier_and_stays_usable() {
    let mut rt = runtime(scene("out-of-reach"));
    assert!(shows(&rt, "Earlier data, received at") && shows(&rt, "Out of reach since"), "{:#?}", names(&rt));
    assert!(shows(&rt, "Film One") && shows(&rt, "Film Two"), "the list is still shown");
    assert!(rt.state.app.client.list(rt.state.app.location()).unwrap().earlier);
    assert!(rt.state.app.client.pending().is_empty(), "a lost read is given up, not retried");
    list(&mut rt, "DateClient");
    assert_eq!(here(&rt), ("DateClient", ViewKind::List), "still usable");
    assert!(shows(&rt, "Nothing was received for this view") && !shows(&rt, "No dates on the server"), "{:#?}", names(&rt));
    act(&mut rt, State::back);
    let m1 = movie(&mut rt.state, "Film One");
    open(&mut rt, "Movie", &m1);
    assert!(shows(&rt, "Film One") && shows(&rt, "Earlier data, received at"), "M1 as last received: {:#?}", names(&rt));

    rt.state.app.server.cut(false);
    act(&mut rt, State::back);
    assert!(!shows(&rt, "Earlier data") && !shows(&rt, "Out of reach"), "read again: current");
}

/// Reference check 4.d: a change whose answer is lost is shown as waiting, never as done, and is
/// not sent again when the server is back.
#[test]
fn a_change_with_a_lost_answer_stays_waiting() {
    let mut rt = runtime(scene("lost-change"));
    let m2 = rt.state.app.location().entity.clone().unwrap();
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit), "the form stays");
    assert!(shows(&rt, "Waiting for the server's answer") && shows(&rt, "not known to be done"), "{:#?}", names(&rt));
    let waiting: Vec<_> = rt.state.app.client.pending().values().map(|p| (p.call.operation.method, p.lost)).collect();
    assert_eq!(waiting, vec![("update_movie", true)]);
    rt.state.app.server.cut(false);
    for _ in 0..10 {
        settle(&mut rt);
    }
    assert!(rt.state.app.inflight.is_empty(), "never sent again");
    assert_eq!(rt.state.app.client.pending().len(), 1, "still waiting, not done");
    assert_eq!(server_movie(&rt.state.app.server, &m2)["runtime"], "0", "the cut network delivered nothing");
}

// ---- Visual certification (DUK Phase 5) ----

use dionysus_theme::{Appearance, Look, MotionPrefs, contrast};

/// `c` as painted on the opaque `under`, as `#rrggbb` (sRGB blending, the window's default).
fn painted(c: rune::Color, under: rune::Color) -> String {
    let (top, bottom) = (c.hex(), under.hex());
    let ch = |h: &str, i: usize| f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap());
    let a = ch(&top, 7) / 255.0;
    let mix: Vec<String> = [1, 3, 5].iter().map(|&i| format!("{:02x}", (ch(&top, i) * a + ch(&bottom, i) * (1.0 - a)).round() as u8)).collect();
    format!("#{}", mix.concat())
}

/// §5 contrast on the tokens rune-kit actually paints with, after the mapping: every text colour
/// on every surface it sits on, ink on the primary action, status and stale text, control edges
/// and the focus ring. `--nocapture` prints the lowest ratio per look.
#[test]
fn every_look_meets_its_contrast_floors_as_painted() {
    let mut failed = Vec::new();
    for look in Look::all() {
        let (skin, floors) = (render::Skin::new(look), look.theme.floors());
        let c = &skin.c;
        let surfaces = [("surface", c.bg_base), ("layer 1", c.layer_01), ("layer 2", c.layer_02)];
        let mut checks = Vec::new();
        for (sn, s) in surfaces {
            for (tn, t) in [("text_strong", c.text_strong), ("text_base", c.text_base), ("text_weak", c.text_weak), ("text_muted", c.text_muted), ("text_faint", c.text_faint)] {
                checks.push((format!("{tn} on {sn}"), painted(t, s), painted(s, s), floors.text));
            }
            for (tn, t) in [("success", c.success.fg), ("warning", c.warning.fg), ("failure", c.danger.fg), ("pending", c.info.fg), ("stale", skin.stale)] {
                checks.push((format!("{tn} on {sn}"), painted(t, s), painted(s, s), floors.text));
            }
            checks.push((format!("control edge on {sn}"), painted(c.border_base, s), painted(s, s), floors.border));
            checks.push((format!("focus ring on {sn}"), painted(c.border_focus, s), painted(s, s), 3.0));
        }
        checks.push(("ink on primary action".into(), painted(c.text_contrast, c.bg_contrast), painted(c.bg_contrast, c.bg_contrast), floors.text));
        // Lowest text (and ink) ratio, and lowest edge or ring ratio, for EVIDENCE.md.
        let mut lowest = [(String::new(), f64::MAX), (String::new(), f64::MAX)];
        for (what, fg, bg, min) in checks {
            let r = contrast(&fg, &bg);
            let slot = &mut lowest[usize::from(what.contains("edge") || what.contains("ring"))];
            if r < slot.1 {
                *slot = (what.clone(), r);
            }
            if r < min {
                failed.push(format!("{}: {what} {fg} on {bg} is {r:.2} < {min}", look.name()));
            }
        }
        println!("{}: text {:.2} ({}); edges {:.2} ({})", look.name(), lowest[0].1, lowest[0].0, lowest[1].1, lowest[1].0);
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// What a person and a screen reader get from the screen: each element's place, role and name.
fn structure(rt: &Runtime<Ui>) -> Vec<String> {
    rt.elements().iter().map(|e| format!("{} {} {:?} {}", e.path, e.role, e.label, e.focusable)).collect()
}

/// DUK-09: switching the theme at run time, even with a request in flight, changes no
/// controller, descriptor, navigation or request, and the views build the same elements.
#[test]
fn switching_theme_changes_no_controller_or_semantics() {
    let mut rt = runtime(|s| {
        let id = movie(s, "Film Two");
        s.app.set_delay(1.0);
        s.app.open("MovieClient", &KINDS[0], id);
    });
    let before = (format!("{:?}", rt.state.app.view()), rt.state.app.location().clone(), rt.state.app.client.pending().len(), structure(&rt));
    assert_eq!(before.2, 1, "the movie's read is in flight");
    for look in Look::all().chain([Look { density: dionysus_theme::Density::Dense, ..Look::default() }]) {
        rt.update(|s, _| s.look = look);
        rt.frame(0.0);
        let now = (format!("{:?}", rt.state.app.view()), rt.state.app.location().clone(), rt.state.app.client.pending().len(), structure(&rt));
        assert_eq!(now, before, "{} changed something besides paint", look.name());
    }
    for _ in 0..5 {
        settle(&mut rt);
    }
    assert!(shows(&rt, "Film Two") && shows(&rt, "color"), "the answer still arrives: {:#?}", names(&rt));
    // The same code path for every theme: nothing outside the token mapping names a theme.
    let renderer = include_str!("render.rs");
    assert!(!renderer.contains("ThemeId") && !renderer.contains("theme =="), "render.rs branches on a theme");
    let app = include_str!("app.rs");
    assert!(!app.contains("dionysus_theme") && !app.contains("Look"), "the controllers' side never sees the look");
}

fn with_motion(prefs: MotionPrefs, scene: Scene) -> Runtime<Ui> {
    let mut ui = start();
    ui.look.motion = prefs;
    scene(&mut ui);
    let mut rt = Runtime::new(ui, render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    settle(&mut rt);
    rt
}

const PREFS: [MotionPrefs; 3] = [
    MotionPrefs { reduced: false, energy_saving: false },
    MotionPrefs { reduced: true, energy_saving: false },
    MotionPrefs { reduced: false, energy_saving: true },
];

/// §5: reduced motion and energy saving remove the spinner's continuous animation; the pending
/// state is still said in words and marked busy.
#[test]
fn reduced_motion_and_energy_saving_remove_continuous_animation() {
    for prefs in PREFS {
        let rt = with_motion(prefs, |s| s.app.set_delay(1e9));
        let spinners = rt.elements().iter().filter(|e| e.role == "progressbar").count();
        assert_eq!(spinners, usize::from(prefs == PREFS[0]), "{prefs:?}");
        assert!(shows(&rt, "Loading movies"), "{prefs:?}: pending is still said");
    }
}

/// §5: no animation delays information: an answer is on screen in the frame it is delivered,
/// under every motion preference. Nor does any look imply a success the server has not
/// confirmed: a change whose answer was lost says so.
#[test]
fn animation_never_delays_an_answer_or_implies_success() {
    for prefs in PREFS {
        let mut rt = with_motion(prefs, |s| {
            let id = movie(s, "Film Two");
            s.app.set_delay(1.0);
            s.app.open("MovieClient", &KINDS[0], id);
        });
        let mut frames = 0;
        while matches!(rt.state.app.client.status(rt.state.app.location()), Status::Pending(_)) {
            let now = rt.state.app.now + 1.0 / 60.0;
            rt.update(|s, tx| {
                render::poll(s, now, tx);
            });
            rt.frame(1.0 / 60.0);
            frames += 1;
            assert!(frames < 200, "the answer arrives");
        }
        assert!(shows(&rt, "black and white") || shows(&rt, "color"), "{prefs:?}: shown in the frame it arrived: {:#?}", names(&rt));

        let rt = with_motion(prefs, scene("lost-change"));
        assert!(shows(&rt, "not known to be done"), "{prefs:?}: {:#?}", names(&rt));
        assert!(!shows(&rt, "Saved") && !shows(&rt, "Success"), "{prefs:?}: no success is shown");
    }
}

/// `dionysus-gallery`: every reference state builds in every look, through the bar's own calls.
#[test]
fn the_gallery_shows_every_state_in_every_look() {
    let mut ui = start();
    ui.gallery = Some(0);
    let mut rt = Runtime::new(ui, render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    for (i, (name, _)) in SCENES.iter().enumerate() {
        for _ in 0..Look::all().count() {
            rt.update(|s, _| s.look = s.look.next());
            settle(&mut rt);
            // A modal dialog (delete-confirm) hides the bar from the tree, as it should.
            let bar = shows(&rt, &format!("Gallery {}/{}: {name}", i + 1, SCENES.len()));
            assert!(rt.state.gallery == Some(i) && (bar || shows(&rt, "Dialog")), "{:#?}", names(&rt));
        }
        rt.update(|s, _| s.show_scene(i + 1));
    }
}

// ---- Advanced visualization (DUK Phase 6): the model diagram ----

use digitalrust_client_runtime::Target;
use dionysus_visualization::{EdgeKind, Item, pt};

fn selected(rt: &Runtime<Ui>) -> Option<Item> {
    rt.state.diagram.selection.primary()
}

fn node_item(rt: &Runtime<Ui>, name: &str) -> Option<Item> {
    rt.state.diagram.node(name).map(Item::Node)
}

/// The diagram is the server's own model descriptors: every entity type a named, focusable
/// node; every inheritance and relationship a named, focusable edge saying kind, roles and how many.
#[test]
fn the_diagram_shows_filmologys_model_as_named_focusable_elements() {
    let rt = runtime(scene("diagram"));
    assert_eq!(here(&rt), (app::DIAGRAM, ViewKind::Diagram));
    let focusable: Vec<String> = rt.elements().iter().filter(|e| e.focusable).filter_map(|e| e.label.clone()).collect();
    let model = &digitalrust_conformance::filmology::MODEL;
    for ty in model.types {
        assert!(focusable.iter().any(|l| l.starts_with(&format!("{}, ", ty.name))), "node {} in {focusable:#?}", ty.name);
    }
    for r in model.relationships {
        let words = format!("{} {}", r.name, format!("{:?}", r.kind).to_lowercase());
        assert!(focusable.iter().any(|l| l.starts_with(&words)), "edge {words} in {focusable:#?}");
    }
    assert!(focusable.iter().any(|l| l == "R4 aggregation: Director director 1, Movie movies 0..*"), "{focusable:#?}");
    assert_eq!(focusable.iter().filter(|l| l.contains(" extends ")).count(), 6);
    assert!(shows(&rt, "Filmology model diagram: 9 entity types, 11 edges"), "{:#?}", names(&rt));
    let kinds: Vec<EdgeKind> = rt.state.diagram.graph.edges.iter().map(|e| e.kind).collect();
    for k in [EdgeKind::Inheritance, EdgeKind::Composition, EdgeKind::Aggregation, EdgeKind::Association] {
        assert!(kinds.contains(&k));
    }
}

/// The list alternative names every class with its members, and every edge, with the same
/// selection and inspector.
#[test]
fn the_list_alternative_names_every_node_and_edge() {
    let rt = runtime(scene("diagram-list"));
    let n = names(&rt);
    let movie = n.iter().find(|l| l.contains("Movie: concrete, extends EntityBaseExtended; + alias: String")).expect("Movie's row");
    assert!(movie.contains("+ read_movie_director(movie: Id): Director") && movie.ends_with("(selected)"), "{movie}");
    assert!(n.iter().any(|l| l.contains("R1 composition: Movie movie 1, Poster primaryPoster 1")), "{n:#?}");
    assert_eq!(n.iter().filter(|l| l.contains(" extends ") && !l.contains(": ")).count(), 6, "{n:#?}");
    assert!(shows(&rt, "Entity type Movie"), "{n:#?}");
}

/// Keyboard only: Model in the shell, Tab to Movie, select, zoom, pan, fit, select R4, back to
/// Movie by the inspector, then the model-driven command opens the movie list; Back returns.
#[test]
fn keyboard_drives_the_diagram_and_its_command() {
    let mut rt = runtime(scene("list"));
    tab_to(&mut rt, "Model");
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), (app::DIAGRAM, ViewKind::Diagram));
    tab_to(&mut rt, "Movie, concrete");
    press(&mut rt, Key::Enter);
    assert_eq!(selected(&rt), node_item(&rt, "Movie"));
    assert!(focused(&rt).ends_with("Movie, concrete, selected"), "{}", focused(&rt));
    assert!(shows(&rt, "Entity type Movie") && shows(&rt, "Open the movies list"), "{:#?}", names(&rt));
    let zoom = rt.state.diagram.view.zoom;
    press(&mut rt, Key::Text("+".into()));
    assert!(rt.state.diagram.view.zoom > zoom);
    let pan = rt.state.diagram.view.pan;
    press(&mut rt, Key::Left);
    assert!(rt.state.diagram.view.pan.x > pan.x);
    press(&mut rt, Key::Text("0".into()));
    assert_eq!(rt.state.diagram.view.zoom, zoom);
    tab_to(&mut rt, "R4 aggregation: Director director 1, Movie movies 0..*");
    press(&mut rt, Key::Text(" ".into()));
    assert_eq!(selected(&rt), rt.state.diagram.edge("R4", "Movie").map(Item::Edge));
    assert!(shows(&rt, "Child end") && shows(&rt, "Movie as movies, 0..*"), "{:#?}", names(&rt));
    press(&mut rt, Key::Escape);
    assert_eq!(selected(&rt), None);
    press(&mut rt, Key::Enter);
    assert_eq!(selected(&rt), rt.state.diagram.edge("R4", "Movie").map(Item::Edge));
    tab_to(&mut rt, "Select Movie");
    press(&mut rt, Key::Enter);
    assert_eq!(selected(&rt), node_item(&rt, "Movie"));
    tab_to(&mut rt, "Open the movies list");
    press(&mut rt, Key::Enter);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::List));
    assert!(shows(&rt, "Film One"), "{:#?}", names(&rt));
    rt.update(|s, _| s.app.back());
    settle(&mut rt);
    assert_eq!(here(&rt), (app::DIAGRAM, ViewKind::Diagram));
}

/// Mouse: a press on a node selects it, on an edge's line selects the edge, on empty space
/// clears; a drag pans; the wheel zooms about the pointer, within the limits.
#[test]
fn the_mouse_selects_pans_and_zooms() {
    let mut rt = runtime(scene("diagram"));
    let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("diagram")).expect("the drawing");
    let [ox, oy] = [e.rect[0], e.rect[1]];
    let click = |rt: &mut Runtime<Ui>, p: dionysus_visualization::Point| {
        rt.pointer_down(ox + p.x, oy + p.y);
        rt.pointer_up(ox + p.x, oy + p.y);
        settle(rt);
    };
    let d = &rt.state.diagram;
    let movie = d.node("Movie").unwrap();
    let at = d.view.to_screen(d.layout.nodes[movie].center());
    click(&mut rt, at);
    assert_eq!(selected(&rt), Some(Item::Node(movie)));
    // A point on R1's line, away from boxes and labels.
    let d = &rt.state.diagram;
    let r1 = d.edge("R1", "Poster").unwrap();
    let [a, b] = d.layout.edges[r1];
    let on_line = (1..20).map(|i| pt(a.x + (b.x - a.x) * i as f32 / 20.0, a.y + (b.y - a.y) * i as f32 / 20.0));
    let clear = on_line.filter(|p| !d.labels.iter().any(|l| l.rect.contains(*p))).find(|p| dionysus_visualization::hit(&d.layout, *p, 0.1) == Some(Item::Edge(r1)));
    let on = d.view.to_screen(clear.expect("a stretch of R1 clear of boxes and labels"));
    click(&mut rt, on);
    assert_eq!(selected(&rt), Some(Item::Edge(r1)), "{on:?}");
    click(&mut rt, pt(8.0, 8.0));
    assert_eq!(selected(&rt), None);
    let pan = rt.state.diagram.view.pan;
    rt.pointer_down(ox + 10.0, oy + 200.0);
    rt.pointer_move(ox + 40.0, oy + 220.0);
    rt.pointer_move(ox + 70.0, oy + 240.0);
    rt.pointer_up(ox + 70.0, oy + 240.0);
    settle(&mut rt);
    let moved = rt.state.diagram.view.pan;
    assert!((moved.x - pan.x - 60.0).abs() < 1.0 && (moved.y - pan.y - 40.0).abs() < 1.0, "{pan:?} -> {moved:?}");
    let zoom = rt.state.diagram.view.zoom;
    rt.wheel_event(rune::WheelEvent::new(0.0, 120.0).at(ox + 300.0, oy + 240.0));
    settle(&mut rt);
    assert!(rt.state.diagram.view.zoom > zoom);
    for _ in 0..30 {
        rt.wheel_event(rune::WheelEvent::new(0.0, 400.0).at(ox + 300.0, oy + 240.0));
    }
    settle(&mut rt);
    assert_eq!(rt.state.diagram.view.zoom, dionysus_visualization::MAX_ZOOM);
}

/// DUK-04 for the diagram: one controller governs it, its commands are gestures on it routed by
/// action key, every key leads to a client view (never a server operation: read-only), and the
/// drawing reaches the runtime only through that controller.
#[test]
fn the_diagram_has_one_controller_and_changes_nothing() {
    let keys = app::keys();
    let from_diagram: Vec<_> = keys.iter().filter(|((c, _), _)| *c == app::DIAGRAM).collect();
    assert_eq!(from_diagram.len(), 1 + app::KINDS.len());
    assert!(from_diagram.iter().all(|(_, t)| matches!(t, Target::Client(_))), "{from_diagram:#?}");
    let drawing = include_str!("diagram.rs");
    for forbidden in [".dispatch(", ".complete(", "Transport", "app.server", "app.client"] {
        assert!(!drawing.contains(forbidden), "diagram.rs uses {forbidden}");
    }
    let calls: Vec<_> = drawing.match_indices("s.app.").map(|(i, _)| &drawing[i..i + 22]).collect();
    assert!(!calls.is_empty() && calls.iter().all(|g| g.starts_with("s.app.gesture(DIAGRAM")), "{calls:#?}");
    let vis = include_str!("../crates/dionysus-visualization/Cargo.toml");
    assert!(!vis.contains("rune"), "the visualization crate has no renderer dependency");
    let mut rt = runtime(scene("diagram-node"));
    assert!(rt.state.app.inflight.is_empty() && rt.state.app.client.pending().is_empty(), "selecting in the diagram sends nothing");
    rt.update(|s, _| s.diagram.select(None, dionysus_visualization::select::Mods::default()));
    settle(&mut rt);
    assert!(rt.state.app.client.pending().is_empty());
}

use digitalrust_client_core::transport::Invalid;
use digitalrust_client_runtime::Location;

// ---- The owner's rule: an aggregation offers every candidate and a new element, from either end ----

fn draft(rt: &Runtime<Ui>) -> Fields {
    rt.state.app.client.draft(rt.state.app.location()).cloned().unwrap_or_default()
}

/// Film One's Edit Form with a runtime typed, on a server with a second director.
fn editing_film_one() -> (Runtime<Ui>, Id) {
    let mut rt = runtime(|s| {
        s.app.server.create("create_director", &[("name", Value::text("Director Two"))]);
        open_movie(s, "Film One");
    });
    let m1 = rt.state.app.location().entity.clone().unwrap();
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m1.clone()) }));
    type_in(&mut rt, "runtime", "95");
    (rt, m1)
}

#[test]
fn a_new_director_from_the_movie_form_is_selected_and_saved_with_the_movie() {
    let (mut rt, m1) = editing_film_one();
    assert!(shows(&rt, "Select director") && shows(&rt, "New director…"), "{:#?}", names(&rt));
    assert!(shows(&rt, "Select releaseDate") && shows(&rt, "New date…") && shows(&rt, "Select premiereDate"), "{:#?}", names(&rt));
    // Select lists every director from list_director, by label.
    assert_eq!(sent_once(&mut rt, |a| a.pick(Pick::Field("director".into()), &KINDS[2])), ["list_director"]);
    assert_eq!(listed(&rt), ["Director One", "Director Two"]);
    assert!(shows(&rt, "Director Two"), "{:#?}", names(&rt));
    rt.state.app.picking = None;
    // New…: the director's create form, saved as one create_director.
    act(&mut rt, |a| a.new_related("director", &KINDS[2]));
    assert_eq!(here(&rt), ("DirectorClient", ViewKind::Edit));
    type_in(&mut rt, "name", "Director Three");
    assert_eq!(sent_once(&mut rt, State::submit), ["create_director"]);
    // Back on the movie's form: the new director selected, the typed runtime intact.
    assert_eq!(rt.state.app.location().entity.as_ref(), Some(&m1));
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    assert_eq!(rt.state.fields["runtime"].text.as_str(), "95");
    assert!(draft(&rt).contains_key("director"), "{:?}", draft(&rt));
    assert!(shows(&rt, "Director Three"), "the new director's label: {:#?}", names(&rt));
    // The movie's save is its own one request, and stores the new director.
    assert_eq!(sent_once(&mut rt, State::submit), ["update_movie"]);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail));
    assert_eq!(role_labels(&rt, "director"), ["Director Three"]);
    assert_eq!(value(&rt, "runtime"), "95");
}

#[test]
fn cancelling_a_new_director_keeps_the_movie_draft() {
    let (mut rt, _) = editing_film_one();
    let before = draft(&rt);
    act(&mut rt, |a| a.new_related("director", &KINDS[2]));
    type_in(&mut rt, "name", "Never Sent");
    assert!(!sent_once(&mut rt, State::back).into_iter().any(app::is_change), "cancel changes nothing");
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    assert_eq!(draft(&rt), before);
    assert_eq!(rt.state.fields["runtime"].text.as_str(), "95");
    assert!(rt.state.app.returning.is_none());
}

#[test]
fn a_refused_new_director_keeps_both_drafts() {
    let (mut rt, m1) = editing_film_one();
    let movie_draft = draft(&rt);
    act(&mut rt, |a| a.new_related("director", &KINDS[2]));
    type_in(&mut rt, "name", "Director Three");
    let invalid = Invalid { check: "restriction".into(), field: Some("name".into()), message: "no".into() };
    rt.state.app.server.prepare(Outcome::Refused(Refused::InvalidInput(invalid)));
    act(&mut rt, State::submit);
    assert_eq!(here(&rt), ("DirectorClient", ViewKind::Edit), "the refused form stays");
    assert_eq!(draft(&rt).get("name"), Some(&Value::text("Director Three")));
    let movie_form = Location { controller: "MovieClient", view: ViewKind::Edit, entity: Some(m1) };
    assert_eq!(rt.state.app.client.draft(&movie_form), Some(&movie_draft));
    // Sent again and accepted, it still comes back to the movie's form.
    act(&mut rt, State::submit);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    assert_eq!(draft(&rt).get("runtime"), movie_draft.get("runtime"));
    assert!(draft(&rt).contains_key("director"));
}

#[test]
fn a_new_movie_from_a_directors_page_has_that_director() {
    let mut rt = runtime(|s| open_movie(s, "Film One"));
    act(&mut rt, |a| a.gesture("MovieClient", Gesture::Choose { action: "show_director", entity: a.location().entity.clone() }));
    let p1 = rt.state.app.location().entity.clone().unwrap();
    assert!(shows(&rt, "Select movie") && shows(&rt, "New movie…"), "{:#?}", names(&rt));
    act(&mut rt, |a| a.new_child("movies", &KINDS[0]));
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Edit));
    assert_eq!(draft(&rt).get("director"), Some(&Value::text(p1.as_str())));
    assert!(shows(&rt, "Director One"), "{:#?}", names(&rt));
    type_in(&mut rt, "name", "Film Three");
    assert_eq!(sent_once(&mut rt, State::submit), ["create_movie"]);
    assert_eq!(here(&rt), ("MovieClient", ViewKind::Detail));
    assert_eq!(role_labels(&rt, "director"), ["Director One"]);
}

#[test]
fn selecting_a_movie_from_a_directors_page_is_one_update() {
    let mut rt = runtime(|s| {
        s.app.server.create("create_director", &[("name", Value::text("Director Two"))]);
    });
    let m1 = movie(&mut rt.state, "Film One");
    list(&mut rt, "DirectorClient");
    let p2 = rt.state.app.client.list(rt.state.app.location()).unwrap().data.iter().find(|id| rt.state.app.client.entity(id).and_then(|r| transport::label(&r.data.values)).as_deref() == Some("Director Two")).cloned().unwrap();
    open(&mut rt, "Director", &p2);
    assert_eq!(sent_once(&mut rt, |a| a.pick(Pick::Role("movies", Offer::Select), &KINDS[0])), ["list_movie"]);
    assert_eq!(listed(&rt), ["Film One", "Film Two"], "every movie");
    assert_eq!(sent_once(&mut rt, |a| a.picked(m1.clone())), ["update_movie"]);
    assert_eq!(role_labels(&rt, "movies"), ["Film One"]);
}

#[test]
fn a_failed_candidate_list_is_shown_as_a_failure() {
    let (mut rt, _) = editing_film_one();
    rt.state.app.server.fail_with(Some(StorageFailure::Failed));
    act(&mut rt, |a| a.pick(Pick::Field("director".into()), &KINDS[2]));
    assert!(shows(&rt, "could not be read"), "{:#?}", names(&rt));
    assert!(!shows(&rt, "None to choose from") && !shows(&rt, "Director Two"), "{:#?}", names(&rt));
}

/// DUK-11, §5: R3AKT's text fields have a 2 pt edge; the 1 pt themes keep the kit's hairline.
#[test]
fn r3akt_fields_have_a_2pt_edge() {
    let edge = |theme, appearance| {
        let k = render::kit(&Look::new(theme, appearance));
        k.elevation.input().iter().filter(|s| s.blur == 0.0).map(|s| s.spread).fold(0.0, f32::max)
    };
    assert_eq!(edge(ThemeId::R3akt, Appearance::Light), 2.0);
    assert_eq!(edge(ThemeId::Dafrion, Appearance::Dark), 0.5);
}

/// ADR-023 step 6: the model diagram's view state is read once, every view edit is saved with
/// the version it was read at, and a diagram opened again shows it.
#[test]
fn the_model_diagram_saves_its_view_state_in_process() {
    use digitalrust_view::MemoryDiagramStore;
    let store: std::sync::Arc<dyn digitalrust_view::DiagramStore> = std::sync::Arc::new(MemoryDiagramStore::default());
    let open = || {
        let mut ui = Ui::new(State::new(InProcess::seeded()));
        ui.app.diagram_store = Some(store.clone());
        ui
    };
    let mut ui = open();
    crate::diagram_saving::keep_saved(&mut ui);
    crate::diagram_saving::keep_saved(&mut ui);
    assert_eq!(ui.diagram_saving.version.as_deref(), Some(""), "read: nothing saved yet");
    let class = ui.diagram.graph.nodes[0].id.clone();
    ui.diagram.moves.0.insert(class.clone(), dionysus_visualization::pt(12.0, 34.0));
    ui.diagram.hidden.insert(ui.diagram.graph.nodes[1].id.clone());
    crate::diagram_saving::keep_saved(&mut ui);
    crate::diagram_saving::keep_saved(&mut ui);
    let version = ui.diagram_saving.version.clone().unwrap();
    assert_eq!(version.len(), 64, "saved");

    // Opened again: the pin and the removed class are back.
    let mut again = open();
    crate::diagram_saving::keep_saved(&mut again);
    crate::diagram_saving::keep_saved(&mut again);
    assert_eq!(again.diagram.moves.0.get(&class), Some(&dionysus_visualization::pt(12.0, 34.0)));
    assert_eq!(again.diagram.hidden, ui.diagram.hidden);

    // Saves are spaced: a second change right away waits, and asks to be woken for it.
    ui.diagram.moves.0.insert(class.clone(), dionysus_visualization::pt(50.0, 50.0));
    let (_, wake) = crate::diagram_saving::keep_saved(&mut ui);
    assert!(wake.is_some() && ui.diagram_saving.version.as_deref() == Some(version.as_str()));
    ui.app.now += 1.0;
    crate::diagram_saving::keep_saved(&mut ui);
    crate::diagram_saving::keep_saved(&mut ui);
    assert_ne!(ui.diagram_saving.version.as_deref(), Some(version.as_str()));

    // `again` saves over a version it no longer has: it shows the saved one instead.
    again.diagram.moves.0.insert(class.clone(), dionysus_visualization::pt(1.0, 1.0));
    again.app.now += 1.0;
    crate::diagram_saving::keep_saved(&mut again);
    crate::diagram_saving::keep_saved(&mut again);
    crate::diagram_saving::keep_saved(&mut again);
    assert_eq!(again.diagram.moves.0.get(&class), Some(&dionysus_visualization::pt(50.0, 50.0)));
    assert!(again.diagram.notice.as_deref().is_some_and(|n| n.contains("changed elsewhere")));
}

/// The same over HTTP: the app's own server serves `/diagrams/state` and the worker saves there.
#[test]
fn the_model_diagram_saves_over_http() {
    let mut ui = Ui::new(State::over_http(InProcess::seeded(), transport::EDITOR));
    let wait = |ui: &mut Ui, done: &dyn Fn(&Ui) -> bool| {
        for _ in 0..300 {
            crate::diagram_saving::keep_saved(ui);
            if done(ui) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no diagram answer over HTTP: {:?} {:?}", ui.diagram.notice, ui.diagram_saving);
    };
    wait(&mut ui, &|ui| ui.diagram_saving.version.is_some());
    let class = ui.diagram.graph.nodes[0].id.clone();
    ui.diagram.collapsed.insert(class.clone());
    wait(&mut ui, &|ui| ui.diagram_saving.version.as_ref().is_some_and(|v| !v.is_empty()) && !ui.diagram_saving.pending);
    assert!(ui.diagram_saving.saved.as_ref().is_some_and(|s| s.collapsed().len() == 1), "{:?}", ui.diagram.notice);
}

/// A server out of reach does not stop saving: the change is sent again once it answers.
#[test]
fn the_model_diagram_saves_again_after_the_server_was_out_of_reach() {
    use crate::http::DiagramAnswer;
    use digitalrust_client_http::DiagramCallError;
    let mut ui = Ui::new(State::new(InProcess::seeded()));
    crate::diagram_saving::keep_saved(&mut ui);
    crate::diagram_saving::keep_saved(&mut ui);
    let class = ui.diagram.graph.nodes[0].id.clone();
    ui.diagram.moves.0.insert(class.clone(), dionysus_visualization::pt(7.0, 8.0));
    crate::diagram_saving::keep_saved(&mut ui);
    // The store saved it, but the answer was lost on the way.
    ui.app.diagram_inbox = vec![DiagramAnswer::Updated(Err(DiagramCallError::Unreachable))];
    let (_, wake) = crate::diagram_saving::keep_saved(&mut ui);
    assert!(!ui.diagram_saving.off && wake.is_some(), "saving goes on, and wakes to try again");
    assert!(ui.diagram.notice.as_deref().is_some_and(|n| n.contains("out of reach")));
    let stale = ui.diagram_saving.version.clone();
    ui.app.now += 3.0;
    for _ in 0..4 {
        crate::diagram_saving::keep_saved(&mut ui);
    }
    // Sent again with the old version: the store says it changed, and the saved state is shown.
    assert_ne!(ui.diagram_saving.version, stale);
    assert_eq!(ui.diagram.moves.0.get(&class), Some(&dionysus_visualization::pt(7.0, 8.0)));
    assert!(ui.diagram_saving.saved.as_ref().is_some_and(|s| s.pins().len() == 1) && !ui.diagram_saving.pending);
}

/// A server down from the start: the first read is tried again, not given up.
#[test]
fn the_model_diagram_reads_again_when_the_server_was_down_at_start() {
    let mut ui = Ui::new(State::external(crate::filmology::description(), "127.0.0.1:1"));
    for _ in 0..300 {
        crate::diagram_saving::keep_saved(&mut ui);
        if ui.diagram_saving.retry_at.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let saving = &ui.diagram_saving;
    assert!(saving.retry_at.is_some() && !saving.off && !saving.requested && !saving.pending, "{saving:?}");
}

/// Every control of the client answers a press while it is still held, with nothing moving.
#[test]
fn every_control_changes_colour_while_it_is_pressed() {
    let mut silent = Vec::new();
    for (name, scene) in SCENES {
        let mut rt = runtime(*scene);
        rt.state.look.motion.reduced = true;
        settle(&mut rt);
        silent.extend(crate::pressed::silent(&mut rt).into_iter().map(|c| format!("{name}: {c}")));
    }
    silent.sort();
    assert!(silent.is_empty(), "{silent:#?}");
}

/// Save answers at once, sends once however often it is pressed, says so after a second, and can be
/// pressed again after a refusal.
#[test]
fn a_form_is_sent_once_and_its_button_says_it_is_busy() {
    let mut rt = runtime(|s| {
        open_movie(s, "Film Two");
        let id = s.app.location().entity.clone();
        s.app.gesture("MovieClient", Gesture::Choose { action: "edit", entity: id });
        super::settle(s);
        s.type_text("runtime", "30");
        s.app.set_delay(3.0);
    });
    let button = |rt: &Runtime<Ui>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("submit")).and_then(|e| e.label);
    tab_to(&mut rt, "Save");
    press(&mut rt, Key::Enter);
    assert!(rt.state.app.sending() && button(&rt).as_deref() == Some("Save"));
    for _ in 0..3 {
        press(&mut rt, Key::Enter);
    }
    assert_eq!(rt.state.app.inflight.len(), 1, "one request");
    settle(&mut rt);
    assert_eq!((button(&rt).as_deref(), focused(&rt).as_str()), (Some("Saving"), "button Saving"));
    rt.state.app.set_delay(0.0);
    for _ in 0..8 {
        settle(&mut rt);
    }
    assert!(!rt.state.app.sending() && here(&rt).1 == ViewKind::Detail && shows(&rt, "30"), "{:#?}", names(&rt));
}

/// The List Report with ten thousand entities: the table builds the rows in sight and the keys reach the last.
/// How long that takes is in EVIDENCE.md.
#[test]
fn a_list_report_of_ten_thousand_builds_the_rows_in_sight() {
    let mut rt = runtime(|_| {});
    let record = |i: usize| digitalrust_client_core::transport::Record { id: Id::from_text(format!("actor-{i}")), entity_type: "Actor".into(), values: [("name".to_owned(), Value::text(format!("Actor {i:05}")))].into(), related: BTreeMap::new() };
    rt.state.app.server.prepare(Outcome::Found(Answer::Many((0..10_000).map(record).collect())));
    list(&mut rt, "ActorClient");
    let built = |rt: &Runtime<Ui>| names(rt).iter().filter(|n| n.contains("Actor 0")).count();
    assert!(shows(&rt, "10000 actors") && shows(&rt, "Actor 00000") && built(&rt) < 200, "{} built", built(&rt));
    tab_to(&mut rt, "grid Actors");
    press(&mut rt, Key::End);
    settle(&mut rt);
    assert!(shows(&rt, "Actor 09999") && !shows(&rt, "Actor 00000") && built(&rt) < 200, "{} built: {:#?}", built(&rt), names(&rt).last());
}
