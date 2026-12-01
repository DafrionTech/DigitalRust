//! ADR-019: the client run from an application description. The hand-written Filmology
//! description reproduces the former tables; a small synthetic description with every hint runs
//! against a server of its own on an ephemeral port, through `--server`.

use crate::app::{self, State};
use crate::civil::Date;
use crate::description::{AppDescription, Display, Editor, Hint, Kind, Offer, Picker};
use crate::filmology::{self, KINDS};
use crate::render::{self, Ui};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::OperationRef;
use digitalrust_client_core::view::ViewKind;
use digitalrust_client_runtime::{ClientTarget, Keys, Reachability, Target};
use digitalrust_core::entity::{End, EntityType, Kind as RelKind, Model, Relationship, Restriction, ValueDescriptor as V};
use digitalrust_core::manifest::{Level, Manifest, Needs};
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::MemoryStore;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use std::sync::Arc;

// ---- The hand-written description against the tables it replaced ----

/// The former `keys()`, from the former literal tables, kept here as the reference.
fn former_keys() -> Keys {
    let kinds: [(&str, &str, &str); 4] = [("MovieClient", "MovieController", "movie"), ("DateClient", "CatalogueController", "date"), ("DirectorClient", "CatalogueController", "director"), ("ActorClient", "CatalogueController", "actor")];
    let name = |verb: &str, s: &str| -> &'static str { Box::leak(format!("{verb}_{s}").into_boxed_str()) };
    let movie = |method| OperationRef { controller: "MovieController", method };
    let roles: [(&str, &str, &str); 11] = [
        ("MovieClient", "select_releaseDate", "update_movie"),
        ("MovieClient", "select_director", "update_movie"),
        ("MovieClient", "select_premiereDate", "set_premiere_date"),
        ("MovieClient", "clear_premiereDate", "clear_premiere_date"),
        ("MovieClient", "attach_cast", "add_cast"),
        ("MovieClient", "detach_cast", "remove_cast"),
        ("DateClient", "select_released", "update_movie"),
        ("DateClient", "select_premiered", "update_movie"),
        ("DirectorClient", "select_movies", "update_movie"),
        ("ActorClient", "attach_appearsIn", "add_cast"),
        ("ActorClient", "detach_appearsIn", "remove_cast"),
    ];
    let mut keys = Keys::new();
    let client = |controller, view| Target::Client(ClientTarget { controller, view });
    for (c, server, s) in kinds {
        let op = |method, then| Target::Server { operation: OperationRef { controller: server, method }, then };
        let detail = Some(ClientTarget { controller: c, view: ViewKind::Detail });
        keys.insert((c, "load"), op(name("list", s), None));
        keys.insert((c, "read"), op(name("read", s), None));
        keys.insert((c, "list"), client(c, ViewKind::List));
        keys.insert((c, "edit"), client(c, ViewKind::Edit));
        keys.insert((c, "add"), client(c, ViewKind::Edit));
        keys.insert((c, "save"), op(name("update", s), detail));
        keys.insert((c, "create"), op(name("create", s), detail));
        keys.insert((c, "delete"), op(name("delete", s), Some(ClientTarget { controller: c, view: ViewKind::List })));
        for (from, _, _) in kinds {
            keys.insert((from, name("open", s)), client(c, ViewKind::Detail));
            keys.insert((from, name("pick", s)), op(name("list", s), None));
            keys.insert((from, name("new", s)), client(c, ViewKind::Edit));
        }
        keys.insert((app::DIAGRAM, name("list", s)), client(c, ViewKind::List));
    }
    keys.insert((app::DIAGRAM, "show"), client(app::DIAGRAM, ViewKind::Diagram));
    for (c, action, method) in roles {
        keys.insert((c, action), Target::Server { operation: movie(method), then: None });
    }
    keys.insert(("MovieClient", "show_director"), Target::Server { operation: movie("read_movie_director"), then: Some(ClientTarget { controller: "DirectorClient", view: ViewKind::Detail }) });
    keys
}

#[test]
fn the_filmology_description_reproduces_the_former_tables() {
    let d = filmology::description();
    assert_eq!(d.keys(), former_keys(), "every key binding as before");
    assert_eq!(app::keys(), d.keys());
    // Former KINDS: each row is the CRUD convention with Filmology's server controllers.
    assert_eq!(KINDS.len(), 4);
    assert_eq!(KINDS[0], Kind::crud("Movie", "MovieController"));
    for (k, ty) in KINDS[1..].iter().zip(["Date", "Director", "Actor"]) {
        assert_eq!(*k, Kind::crud(ty, "CatalogueController"));
    }
    assert_eq!((KINDS[2].plural, KINDS[2].list, KINDS[2].new), ("Directors", "list_director", "new_director"));
    // Former PAGE_ACTIONS and ROLE_ACTIONS.
    let page = &d.page_actions[0];
    assert_eq!((d.page_actions.len(), page.client, page.action, page.label), (1, "MovieClient", "show_director", "Director"));
    let premiere = d.role_action("MovieClient", "premiereDate", Offer::Select).unwrap();
    assert_eq!((premiere.operation.method, premiere.far), ("set_premiere_date", Some("date")));
    let movies = d.role_action("DirectorClient", "movies", Offer::Select).unwrap();
    assert_eq!((movies.operation.method, movies.far, movies.near), ("update_movie", None, Some("director")));
    assert_eq!(d.role_actions.len(), 11);
    // Former LABELS, per type.
    for (ty, attr) in [("Movie", "name"), ("Date", "year"), ("Director", "name"), ("Actor", "name"), ("Poster", "fileName")] {
        assert_eq!(d.label_attribute(ty), Some(attr), "{ty}");
    }
    // Former `entity_field` calls: derived from the descriptors' first identifier input.
    let fields = crate::http::entity_fields(d);
    for op in ["read_movie_director", "add_cast", "remove_cast", "set_premiere_date", "clear_premiere_date"] {
        assert!(fields.contains(&(op, "movie")), "{op}: {fields:?}");
    }
    for k in &KINDS {
        for op in [k.read, k.update, k.delete] {
            assert!(!fields.iter().any(|(o, _)| *o == op), "{op} takes its entity as `id`");
        }
    }
    assert!(d.hints.is_empty(), "Filmology has no hints: its widgets follow the model types");
}

#[test]
fn iso_dates_are_checked() {
    for good in ["2026-12-01", "2024-02-29", "1927-03-31", "2000-02-29"] {
        assert!(Date::parse(good).is_some(), "{good}");
    }
    for bad in ["", "2026-13-01", "2026-02-29", "1900-02-29", "2026-1-01", "2026/12/01", "20261201", "2026-12-001", "2026-04-31", "2026-00-10", "2026-01-00"] {
        assert!(Date::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn the_server_flag_takes_http_host_and_port_only() {
    assert_eq!(crate::authority("http://127.0.0.1:8080"), Ok("127.0.0.1:8080".into()));
    assert_eq!(crate::authority("http://films.local:80/"), Ok("films.local:80".into()));
    for bad in ["127.0.0.1:8080", "https://h:1", "http://h", "http://:1", "http://h:x", "http://h:1/api"] {
        assert_eq!(crate::authority(bad), Err(crate::RunError::BadServer(bad.into())), "{bad}");
    }
    let none = crate::run(AppDescription::crud("X", "x", &NOTES, "NotesController", &["Note"]), crate::Options::default());
    assert_eq!(none, Err(crate::RunError::NoServer), "no in-process fallback");
}

// ---- A synthetic description: two types, one relationship, every hint ----

const fn end(entity_type: &'static str, role: &'static str, min: u32, max: Option<u32>) -> End {
    End { entity_type, role, min, max, navigable: true }
}

static NOTES: Model = Model {
    types: &[
        EntityType {
            name: "Note",
            extends: None,
            is_abstract: false,
            values: &[
                V::text("title"),
                V::text("body").restricted(&[Restriction::MaxChars(40)]),
                V::text("summary"),
                V::text("due"),
                V::text("site"),
                V::text("attachment"),
                V::text("secret"),
                V::text("kind").restricted(&[Restriction::MaxChars(5)]),
                V::text("internal"),
                V::text("created").read_only(),
                V::text("status").read_only(),
            ],
            value_references: &[],
        },
        EntityType { name: "Folder", extends: None, is_abstract: false, values: &[V::text("name")], value_references: &[] },
    ],
    relationships: &[Relationship { name: "R1", kind: RelKind::Aggregation, parent: end("Folder", "folder", 0, Some(1)), child: end("Note", "notes", 0, None) }],
};

fn notes() -> &'static AppDescription {
    let d = AppDescription::crud("Notes", "notes", &NOTES, "NotesController", &["Note", "Folder"])
        .hint("Note", "body", Hint::editor(Editor::Multiline))
        .hint("Note", "summary", Hint::editor(Editor::RichText))
        .hint("Note", "due", Hint::editor(Editor::Date))
        .hint("Note", "site", Hint::editor(Editor::Link).display(Display::Link))
        .hint("Note", "attachment", Hint::editor(Editor::File).matching(r"[\w-]+\.pdf", "A PDF file name, as plan.pdf"))
        .hint("Note", "secret", Hint::editor(Editor::Secret))
        .hint("Note", "kind", Hint::editor(Editor::Choice(vec!["memo", "todo", "longer"])))
        .hint("Note", "internal", Hint::hidden())
        .hint("Note", "created", Hint::editor(Editor::Date))
        .hint("Note", "status", Hint::editor(Editor::Choice(vec!["open", "done"])))
        .hint("Note", "folder", Hint { picker: Some(Picker::Lazy), ..Hint::editor(Editor::Reference) });
    Box::leak(Box::new(d))
}

#[test]
fn a_crud_description_follows_the_convention() {
    let d = notes();
    assert_eq!(d.kinds.iter().map(|k| (k.client, k.list, k.plural)).collect::<Vec<_>>(), [("NoteClient", "list_note", "Notes"), ("FolderClient", "list_folder", "Folders")]);
    for k in &d.kinds {
        for op in [k.read, k.list, k.create, k.update, k.delete] {
            assert!(d.operations.iter().any(|o| o.name == op), "{op} is one of the server's operations");
        }
    }
    let from_note = d.role_action("NoteClient", "folder", Offer::Select).unwrap();
    assert_eq!((from_note.operation.method, from_note.far, from_note.near), ("update_note", Some("folder"), None));
    let from_folder = d.role_action("FolderClient", "notes", Offer::Select).unwrap();
    assert_eq!((from_folder.operation.method, from_folder.far, from_folder.near), ("update_note", None, Some("folder")));
    assert_eq!((d.label_attribute("Note"), d.label_attribute("Folder")), (Some("title"), Some("name")));
}

/// The synthetic application's server, on an ephemeral port in this process: `host:port`.
fn serve_notes() -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let server = Arc::new(Dispatcher::new(MemoryStore::new(&NOTES)).controller(Controller::new("NotesController").crud(&NOTES, "Note").crud(&NOTES, "Folder")));
            let manifest = Manifest { id: "notes".into(), name: "Notes".into(), version: "1".into(), needs: Needs { specification: "3.0".into(), level: Level::C }, operations: server.operations().map(|o| o.name.clone()).collect(), binding: None };
            let manager = Arc::new(ComponentManager::default());
            manager.install(manifest, server).unwrap();
            let codecs = Arc::new(digitalrust_codecs::CodecRegistry::default().with(digitalrust_codecs::JsonCodec));
            let router: axum::Router = digitalrust_axum::components(manager, codecs, 64);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap().to_string()).unwrap();
            axum::serve(listener, router).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

fn on(state: State) -> Runtime<Ui> {
    Runtime::new(Ui::new(state), render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 })
}

fn settle(rt: &mut Runtime<Ui>) {
    for _ in 0..5 {
        let now = rt.state.app.now + 1.0 / 60.0;
        rt.update(|s, tx| {
            render::poll(s, now, tx);
        });
        rt.frame(1.0 / 60.0);
    }
}

/// Settles until `done`, answers arriving over HTTP on the worker thread.
fn wait(rt: &mut Runtime<Ui>, what: &str, done: impl Fn(&Runtime<Ui>) -> bool) {
    for _ in 0..300 {
        settle(rt);
        if done(rt) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{what}: {:#?}", names(rt));
}

fn names(rt: &Runtime<Ui>) -> Vec<String> {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
}

fn shows(rt: &Runtime<Ui>, text: &str) -> bool {
    names(rt).iter().any(|n| n.contains(text))
}

/// The accessibility node named `label`, as `Debug` (role, flags, value).
fn node(rt: &Runtime<Ui>, label: &str) -> String {
    let tree = rt.accessibility_tree();
    let found = tree.nodes.iter().find(|(_, n)| n.label() == Some(label)).map(|(_, n)| format!("{n:?}"));
    found.unwrap_or_else(|| panic!("no node {label}: {:#?}", names(rt)))
}

/// Whether the node named `label` is a read-only value, as a screen reader is told.
fn read_only(rt: &Runtime<Ui>, label: &str) -> bool {
    rt.accessibility_tree().nodes.iter().any(|(_, n)| n.label() == Some(label) && n.is_read_only())
}

fn act(rt: &mut Runtime<Ui>, f: impl FnOnce(&mut Ui)) {
    rt.update(|s, _| f(s));
    settle(rt);
}

fn idle(rt: &Runtime<Ui>) -> bool {
    rt.state.app.client.pending().is_empty()
}

fn here(rt: &Runtime<Ui>) -> (&'static str, ViewKind) {
    let at = rt.state.app.location();
    (at.controller, at.view)
}

fn submit_and_wait(rt: &mut Runtime<Ui>, what: &str) {
    act(rt, |s| s.app.submit());
    wait(rt, what, idle);
}

/// `--server` against the synthetic server: list, create, read, update and delete, with every new
/// widget on the list, detail and edit scenes, and their error and disabled states.
#[test]
fn a_described_client_does_crud_on_an_external_server() {
    let authority = crate::authority(&format!("http://{}", serve_notes())).unwrap();
    let mut rt = on(State::external(notes(), &authority));
    // List (the first kind's List Report): nothing yet, and said so.
    wait(&mut rt, "the empty note list", |rt| shows(rt, "No notes on the server"));
    assert!(shows(&rt, &format!("Notes over HTTP at {authority}")), "the status bar names the external server");

    // Create a folder to relate to.
    act(&mut rt, |s| s.app.gesture("FolderClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("name", "Inbox"));
    submit_and_wait(&mut rt, "the folder's create");
    assert_eq!(here(&rt), ("FolderClient", ViewKind::Detail));
    let inbox = rt.state.app.location().entity.clone().unwrap();

    // Create form: every hinted widget; hidden and read-only values are not inputs.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "add", entity: None }));
    let fields: Vec<String> = rt.state.app.form_fields().into_iter().map(|f| f.name).collect();
    assert_eq!(fields, ["title", "body", "summary", "due", "site", "attachment", "secret", "kind", "folder"]);
    assert!(shows(&rt, "date, YYYY-MM-DD") && shows(&rt, "multi-line text") && shows(&rt, "one of memo, todo, longer"), "{:#?}", names(&rt));
    for (field, text) in [("title", "Plan"), ("body", "Line one\nLine two"), ("summary", "Short"), ("site", "https://example.org/plan"), ("attachment", "plan.pdf"), ("secret", "s3cret"), ("due", "2026-02-30")] {
        act(&mut rt, |s| s.type_text(field, text));
    }
    // Choice: the select opens and lists its options; the chosen one goes into the draft.
    act(&mut rt, |s| s.open_select = Some("kind".into()));
    assert!(shows(&rt, "longer"), "the open list shows its options: {:#?}", names(&rt));
    act(&mut rt, |s| {
        s.open_select = None;
        s.type_text("kind", "todo");
    });
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("folder".into())));
    act(&mut rt, |s| s.app.picked(inbox.clone()));

    // Date error: refused before sending, shown next to the date field and in the summary.
    act(&mut rt, |s| s.app.submit());
    assert_eq!(here(&rt), ("NoteClient", ViewKind::Edit), "nothing sent");
    assert!(idle(&rt));
    assert!(shows(&rt, "Due: A date as YYYY-MM-DD") && shows(&rt, "1 problem before this can be sent"), "{:#?}", names(&rt));
    assert!(node(&rt, "due").contains("invalid"), "the date field is marked invalid: {}", node(&rt, "due"));

    // Multi-line error: the controller's restriction, next to the text area.
    act(&mut rt, |s| s.type_text("due", "2026-03-01"));
    act(&mut rt, |s| s.type_text("body", "This body is far longer than forty characters"));
    act(&mut rt, |s| s.app.submit());
    assert!(node(&rt, "body").contains("invalid"), "{}", node(&rt, "body"));
    assert!(node(&rt, "body").contains("role: MultilineTextInput"), "a text area: {}", node(&rt, "body"));

    // Select error: a choice its restriction refuses.
    act(&mut rt, |s| {
        s.type_text("body", "Line one\nLine two");
        s.type_text("kind", "longer");
    });
    act(&mut rt, |s| s.app.submit());
    // rune-kit's Select paints `invalid` but does not report it to AccessKit; the refusal is
    // said in the caption next to it, as for every field.
    assert_eq!(rt.state.app.refusal().and_then(|(i, _)| i.field.clone()).as_deref(), Some("kind"));
    assert!(shows(&rt, "Kind: At most 5 characters (6)") && node(&rt, "kind").contains("role: ComboBox"), "{:#?}", names(&rt));

    // Create: one request; the new note's Object Page as the server has it.
    act(&mut rt, |s| s.type_text("kind", "todo"));
    submit_and_wait(&mut rt, "the note's create");
    assert_eq!(here(&rt), ("NoteClient", ViewKind::Detail), "{:?}", rt.state.app.refusal());
    let note = rt.state.app.location().entity.clone().unwrap();
    // Read: values, the link, the related folder's label read from the server; hidden not shown.
    wait(&mut rt, "the note's detail", |rt| shows(rt, "Plan") && shows(rt, "Inbox"));
    let record = rt.state.app.client.entity(&note).unwrap().data.values.clone();
    assert_eq!(crate::transport::show(&record["due"]), "2026-03-01");
    assert_eq!(crate::transport::show(&record["kind"]), "todo");
    assert!(names(&rt).iter().any(|n| n.starts_with("Link ") && n.contains("https://example.org/plan")), "the site is a link: {:#?}", names(&rt));
    assert!(!shows(&rt, "internal"), "hidden values are not shown");

    // Read-only values (by the model's flag, whatever their hint) are on the Object Page only.
    assert!(read_only(&rt, "created") && read_only(&rt, "status"), "{}", node(&rt, "status"));

    // Edit scene: no read-only value is a field; update is one request.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "edit", entity: Some(note.clone()) }));
    wait(&mut rt, "the edit form", |rt| shows(rt, "Edit Plan"));
    let fields: Vec<String> = rt.state.app.form_fields().into_iter().map(|f| f.name).collect();
    assert_eq!(fields, ["title", "body", "summary", "due", "site", "attachment", "secret", "kind", "folder"]);
    assert!(!shows(&rt, "status") && !shows(&rt, "created") && !shows(&rt, "Read-only"), "{:#?}", names(&rt));
    assert!(!shows(&rt, "internal"));
    act(&mut rt, |s| s.type_text("summary", "Now longer\nand on two lines"));
    submit_and_wait(&mut rt, "the note's update");
    assert_eq!(here(&rt), ("NoteClient", ViewKind::Detail));
    wait(&mut rt, "the updated note", |rt| rt.state.app.client.entity(&note).is_some_and(|r| crate::transport::show(&r.data.values["summary"]) == "Now longer\nand on two lines"));

    // List scene: the note by its label, its folder's label in its column.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "list", entity: None }));
    wait(&mut rt, "the note list", |rt| shows(rt, "Plan") && shows(rt, "Inbox"));

    // Delete: confirmed, one request, then the list without it.
    act(&mut rt, |s| s.app.open("NoteClient", s.app.desc.kind_of_type("Note").unwrap(), note.clone()));
    wait(&mut rt, "the note again", |rt| shows(rt, "Plan"));
    act(&mut rt, |s| {
        s.app.ask_delete();
        s.app.confirm_delete();
    });
    wait(&mut rt, "the delete", |rt| idle(rt) && shows(rt, "No notes on the server"));
    assert_eq!(here(&rt), ("NoteClient", ViewKind::List));
}

/// `--server` at a port nothing listens on: out of reach, never an in-process fallback.
#[test]
fn a_refused_connection_shows_out_of_reach() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut rt = on(State::external(notes(), &format!("127.0.0.1:{port}")));
    wait(&mut rt, "out of reach", |rt| matches!(rt.state.app.client.reachability(), Reachability::Unreachable { .. }) && shows(rt, "Out of reach"));
    assert!(!shows(&rt, "No notes on the server"), "a refused connection is not an empty list");
    assert!(!shows(&rt, "in-process"), "{:#?}", names(&rt));
    assert!(!rt.state.app.client.permission("NoteClient", "create").offered(), "unknown permission fails closed");
}

/// The Yara theme is selectable by the existing flag, and the painted palette is its tokens.
#[test]
fn yara_is_selectable_and_painted_from_its_tokens() {
    let args: Vec<String> = ["--duk-theme", "yara"].map(String::from).to_vec();
    let look = crate::look(&args);
    assert_eq!(look.theme, dionysus_theme::ThemeId::Yara);
    let skin = render::Skin::new(look);
    let hex = |c: rune::Color| c.hex()[..7].to_uppercase();
    assert_eq!(hex(skin.c.bg_base), "#06142F");
    assert_eq!(hex(skin.c.bg_contrast), "#64BEFF", "the primary action");
    assert_eq!(hex(skin.c.text_contrast), "#032748");
    assert_eq!(hex(skin.c.border_base), "#4F78B5");
    assert_eq!(hex(skin.c.danger.fg), "#FF6475");
    assert_eq!(skin.kit.radius.md, 10.0);
}

/// The generator template (`examples/crud_client.rs`), compiled here too, so its description is
/// checked at run time and not only built.
#[allow(dead_code)]
#[path = "../examples/crud_client.rs"]
mod template;

#[test]
fn the_crud_template_describes_its_two_types() {
    let d = template::description();
    assert_eq!(d.kinds.iter().map(|k| k.client).collect::<Vec<_>>(), ["BookClient", "AuthorClient"]);
    assert_eq!(d.role_actions.iter().map(|a| (a.client, a.action, a.operation.method)).collect::<Vec<_>>(), [("BookClient", "select_author", "update_book"), ("AuthorClient", "select_books", "update_book")]);
    assert_eq!((d.label_attribute("Book"), d.label_attribute("Author")), (Some("title"), Some("name")));
    assert_eq!(d.operations.len(), 10);
}

// ---- The Dafrion shell and floorplans ----

#[test]
fn identifiers_read_as_words() {
    use crate::description::words;
    for (name, want) in [("directorName", "Director name"), ("last_editor", "Last editor"), ("URL", "URL"), ("NMActorMovie", "NM actor movie"), ("name", "Name"), ("primaryPoster", "Primary poster")] {
        assert_eq!(words(name), want);
    }
    let d = AppDescription::crud("Notes", "notes", &NOTES, "NotesController", &["Note", "Folder"]).hint("Note", "due", Hint::editor(Editor::Date).labelled("Due on"));
    assert_eq!((d.caption("Note", "due"), d.caption("Note", "summary")), ("Due on".to_owned(), "Summary".to_owned()));
}

/// The sidebar has one entry per type of the description, in its order, then the model; the
/// current type's entry is marked as the current page and shows its count once its list arrived.
/// The breadcrumb follows the navigation, and the List Report takes the description's columns.
#[test]
fn the_shell_lists_every_type_and_follows_the_navigation() {
    let mut rt = Runtime::new(Ui::new(State::new(crate::transport::InProcess::seeded())), render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    let settle_all = |rt: &mut Runtime<Ui>| {
        for _ in 0..10 {
            settle(rt);
        }
    };
    settle_all(&mut rt);
    let entries: Vec<(String, bool)> = rt.elements().iter().filter(|e| e.path.contains("/nav/") && e.role == "button").map(|e| (e.label.clone().unwrap_or_default(), e.focusable)).collect();
    assert_eq!(entries, [("Movies", true), ("Dates", true), ("Directors", true), ("Actors", true), ("Model", true)].map(|(l, f)| (l.to_owned(), f)));
    assert!(format!("{:?}", rt.accessibility_tree().nodes.iter().find(|(_, n)| n.label() == Some("Movies") && format!("{:?}", n.role()) == "Button").unwrap().1).contains("2 on the server"), "the count is said too");
    assert!(!shows(&rt, "Breadcrumb") || !rt.state.app.client.can_go_back(), "the first view has no path to show");
    let m1 = crate::movie(&mut rt.state, "Film One");
    act(&mut rt, |s| s.app.open("MovieClient", &KINDS[0], m1.clone()));
    settle_all(&mut rt);
    act(&mut rt, |s| s.app.gesture("MovieClient", Gesture::Choose { action: "edit", entity: Some(m1.clone()) }));
    settle_all(&mut rt);
    let crumbs: Vec<String> = rt.state.app.client.navigation().iter().map(|at| render::crumb(&rt.state, at)).collect();
    assert_eq!(crumbs, ["Movies", "Film One", "Edit"]);
    assert_eq!(rt.elements().iter().filter(|e| e.path.contains("/crumbs/")).count(), 7, "Back, three steps and two separators, under the bar");

    // Chosen columns, with their labels.
    let d = AppDescription { columns: vec![("Movie", vec!["name", "director", "runtime"])], ..AppDescription::crud("Films", "films", &digitalrust_conformance::filmology::MODEL, "C", &["Movie", "Date", "Director", "Actor"]) }.hint("Movie", "runtime", Hint::default().labelled("Minutes"));
    let d: &'static AppDescription = Box::leak(Box::new(d));
    let v = digitalrust_client_core::view::views(d.model, "Movie", "MovieClient", true).unwrap().into_iter().find(|v| v.kind == ViewKind::List).unwrap();
    assert_eq!(render::list_columns(d, &v), [("name", "Name"), ("@director", "Director"), ("runtime", "Minutes")].map(|(a, b)| (a.to_owned(), b.to_owned())));
}

// ---- Forms: client-side validation and the date picker ----

fn press(rt: &mut Runtime<Ui>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

fn focused(rt: &Runtime<Ui>) -> String {
    rt.elements().iter().find(|e| e.focused).map(|e| format!("{} {}", e.role, e.label.clone().unwrap_or_default())).unwrap_or_default()
}

/// Presses the button named `label` with the pointer, at its middle.
fn click(rt: &mut Runtime<Ui>, label: &str) {
    let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label) && e.role == "button").unwrap_or_else(|| panic!("no button {label}: {:#?}", names(rt)));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn rect_of(rt: &Runtime<Ui>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect).unwrap_or_else(|| panic!("no element {key}"))
}

/// The note create form on an in-process Notes server (no network needed for the form itself).
fn note_form() -> Runtime<Ui> {
    let authority = crate::authority(&format!("http://{}", serve_notes())).unwrap();
    let mut rt = on(State::external(notes(), &authority));
    wait(&mut rt, "the empty note list", |rt| shows(rt, "No notes on the server"));
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "add", entity: None }));
    rt
}

/// The client checks every editable value before sending: a field shows its problem once edited
/// or after a Save attempt, the summary lists them and moves focus, Save waits while one shows,
/// and with them fixed the form is sent.
#[test]
fn forms_are_checked_before_sending() {
    let mut rt = note_form();
    // A broken value nobody has edited yet shows nothing.
    act(&mut rt, |s| {
        let at = s.app.location().clone();
        s.app.client.draft_mut(&at).insert("attachment".into(), digitalrust_core::concept::Value::text("plan.doc"));
    });
    assert_eq!(rt.state.app.problems().len(), 1, "{:?}", rt.state.app.problems());
    assert!(rt.state.app.shown_problems().is_empty() && !node(&rt, "attachment").contains("invalid"));
    assert!(!node(&rt, "Create").contains("disabled"), "nothing shown, nothing blocks Save");

    // Edited: the field shows its pattern's own message, and Save waits, saying why.
    act(&mut rt, |s| s.type_text("body", "This body is far longer than forty characters"));
    assert!(node(&rt, "body").contains("invalid") && shows(&rt, "At most 40 characters (45)"), "{:#?}", names(&rt));
    assert!(!node(&rt, "attachment").contains("invalid"), "not edited yet");
    let create = node(&rt, "Create");
    assert!(create.contains("disabled") && create.contains("Create is unavailable until 1 problem is fixed: Body."), "{create}");

    // A Save attempt (Return in a field) shows every problem and the summary; nothing is sent.
    act(&mut rt, |s| s.app.submit());
    assert!(idle(&rt) && here(&rt) == ("NoteClient", ViewKind::Edit));
    assert!(shows(&rt, "2 problems before this can be sent") && shows(&rt, "Attachment: A PDF file name, as plan.pdf") && shows(&rt, "Body: At most 40 characters (45)"), "{:#?}", names(&rt));
    assert!(node(&rt, "attachment").contains("invalid"));
    // A summary entry moves focus to its field.
    click(&mut rt, "Attachment: A PDF file name, as plan.pdf");
    assert_eq!(focused(&rt), "textbox attachment");

    // Fixed: the summary empties, Save is offered, and the form is sent once.
    act(&mut rt, |s| {
        s.type_text("attachment", "plan.pdf");
        s.type_text("body", "Short");
        s.type_text("title", "Checked");
    });
    assert!(rt.state.app.problems().is_empty() && !shows(&rt, "problems before") && !node(&rt, "Create").contains("disabled"));
    submit_and_wait(&mut rt, "the checked create");
    assert_eq!(here(&rt), ("NoteClient", ViewKind::Detail), "{:?}", rt.state.app.refusal());
    wait(&mut rt, "the note", |rt| shows(rt, "Checked") && shows(rt, "plan.pdf"));
}

/// An invalid regular expression in a description is a description error at start-up.
#[test]
fn an_invalid_pattern_is_a_description_error() {
    let bad = AppDescription::crud("X", "x", &NOTES, "NotesController", &["Note"]).hint("Note", "title", Hint::default().matching("([a-z]", "letters"));
    let err = bad.check().unwrap_err();
    assert!(err.contains("Note.title") && err.contains("([a-z]"), "{err}");
    let run = crate::run(bad, crate::Options { server: Some("http://127.0.0.1:1".into()) });
    assert!(matches!(run, Err(crate::RunError::Description(_))), "{run:?}");
    assert_eq!(notes().check(), Ok(()));
}

/// The date field's calendar: opened from its button, announced as a dialog over the form without
/// moving the fields around it, driven by the keyboard, and closed back onto the field.
#[test]
fn the_date_field_has_a_calendar() {
    let mut rt = note_form();
    act(&mut rt, |s| s.type_text("due", "1927-03-12"));
    let before = rect_of(&rt, "field-site");
    click(&mut rt, "Choose a date for due");
    assert!(shows(&rt, "Choose a date for due") && shows(&rt, "March 1927"), "{:#?}", names(&rt));
    assert_eq!(focused(&rt), "button Saturday 12 March 1927", "on the field's date");
    assert!(node(&rt, "Saturday 12 March 1927").contains("selected"));
    assert_eq!(rect_of(&rt, "field-site"), before, "the fields around it stay where they were");

    // Arrows by a day and a week, Page Down by a month; Return chooses.
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "button Sunday 20 March 1927");
    press(&mut rt, Key::PageDown);
    assert!(shows(&rt, "April 1927"));
    assert_eq!(focused(&rt), "button Wednesday 20 April 1927");
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Up);
    assert_eq!(focused(&rt), "button Tuesday 12 April 1927");
    press(&mut rt, Key::PageUp);
    press(&mut rt, Key::Right);
    assert_eq!(focused(&rt), "button Sunday 13 March 1927");
    press(&mut rt, Key::Enter);
    assert!(rt.state.calendar.is_none());
    assert_eq!(rt.state.fields["due"].text.as_str(), "1927-03-13");
    assert_eq!(rt.state.app.shown_values()["due"], "1927-03-13", "in the draft");

    // Escape closes without choosing; focus is back on the field.
    click(&mut rt, "Choose a date for due");
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Escape);
    assert!(rt.state.calendar.is_none() && !shows(&rt, "March 1927"));
    assert_eq!(rt.state.fields["due"].text.as_str(), "1927-03-13");
    assert_eq!(focused(&rt), "textbox due");

    // Typing a date still works, and an impossible one is the field's problem.
    act(&mut rt, |s| s.type_text("due", "2026-02-30"));
    assert!(shows(&rt, "A date as YYYY-MM-DD") && node(&rt, "due").contains("invalid"));
}

/// The create action says the type's name in words.
#[test]
fn the_create_action_names_the_type_in_words() {
    use crate::description::noun;
    assert_eq!((noun("PosterPrimary"), noun("Movie"), noun("NMActorMovie")), ("poster primary".to_owned(), "movie".to_owned(), "NM actor movie".to_owned()));
    let mut rt = on(State::new(crate::transport::InProcess::seeded()));
    settle(&mut rt);
    assert!(shows(&rt, "New movie"));
}
