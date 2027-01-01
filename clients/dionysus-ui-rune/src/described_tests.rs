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
use digitalrust_core::entity::{End, EntityType, Kind as RelKind, Literal, Model, Relationship, Restriction, ValueDescriptor as V};
use digitalrust_core::concept::Value;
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
    // Not former: the undo of each delete (ADR-035).
    for (client, controller, method) in [("MovieClient", "MovieController", "undelete_movie"), ("DateClient", "CatalogueController", "undelete_date"), ("DirectorClient", "CatalogueController", "undelete_director"), ("ActorClient", "CatalogueController", "undelete_actor")] {
        keys.insert((client, "undelete"), Target::Server { operation: OperationRef { controller, method }, then: None });
    }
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
    serve(&NOTES, &["Note", "Folder"])
}

fn serve(model: &'static Model, types: &'static [&'static str]) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let server = Arc::new(Dispatcher::new(MemoryStore::new(model)).controller(types.iter().fold(Controller::new("NotesController"), |c, ty| c.crud(model, ty))));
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
        s.app.delete();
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
    assert_eq!(entries, [("Movies", true), ("Dates", true), ("Directors", true), ("Actors", true), ("Model", true), ("Settings", true)].map(|(l, f)| (l.to_owned(), f)));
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

static ORDERS: Model = Model {
    types: &[EntityType {
        name: "Part",
        extends: None,
        is_abstract: false,
        values: &[V::text("name"), V::text("critical"), V::integer("stocked").default(Literal::Integer(1)), V::text("price"), V::text("arrives")],
        value_references: &[],
    }],
    relationships: &[],
};

fn parts() -> AppDescription {
    AppDescription::crud("Parts", "notes", &ORDERS, "NotesController", &["Part"])
        .hint("Part", "critical", Hint::editor(Editor::Switch))
        .hint("Part", "stocked", Hint::editor(Editor::Switch).labelled("Kept in stock"))
        .hint("Part", "price", Hint::editor(Editor::Decimal(2)))
        .hint("Part", "arrives", Hint::editor(Editor::DateTime))
}

/// Presses what has this label, whatever its role.
fn press_on(rt: &mut Runtime<Ui>, label: &str) {
    let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)).unwrap_or_else(|| panic!("no {label}: {:#?}", names(rt)));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn type_keys(rt: &mut Runtime<Ui>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
    }
    settle(rt);
}

/// A switch, a decimal and a date with a time in a generated form, chosen by hint alone: the model keeps
/// Text and Integer, and the server gets and gives plain values.
#[test]
fn hints_choose_a_switch_a_decimal_and_a_date_with_a_time() {
    let desc: &'static AppDescription = Box::leak(Box::new(parts()));
    let authority = crate::authority(&format!("http://{}", serve(&ORDERS, &["Part"]))).unwrap();
    let mut rt = on(State::external(desc, &authority));
    wait(&mut rt, "the empty list", |rt| shows(rt, "No parts on the server"));
    act(&mut rt, |s| s.app.gesture("PartClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("name", "Seal"));
    // A new entity's switches stand at the model's default, else at no.
    let on = |rt: &Runtime<Ui>, name: &str| rt.state.fields[name].text.as_str().to_owned();
    assert_eq!((on(&rt, "critical"), on(&rt, "stocked")), ("false".into(), "1".into()));
    press_on(&mut rt, "stocked");
    assert_eq!(on(&rt, "stocked"), "0");

    // Typed with the keys, as a person does; letters are no number.
    press_on(&mut rt, "price");
    type_keys(&mut rt, "12.5x");
    press_on(&mut rt, "arrives, date");
    press_on(&mut rt, &crate::civil::today(std::time::SystemTime::now()).spoken());
    assert_eq!(on(&rt, "price"), "12.5");
    // Half a moment is no problem until Save, and then Save says what is missing.
    assert!(on(&rt, "arrives").ends_with('T') && rt.state.app.shown_problems().is_empty(), "{}", on(&rt, "arrives"));
    act(&mut rt, |s| s.app.submit());
    assert!(here(&rt).1 == ViewKind::Edit && shows(&rt, "Arrives: Choose a time too"), "{:#?}", names(&rt));
    act(&mut rt, |s| s.type_text("arrives", "2027-01-14T09:30"));
    submit_and_wait(&mut rt, "the create");
    wait(&mut rt, "the part", |rt| here(rt).1 == ViewKind::Detail && shows(rt, "2027-01-14 09:30"));
    let part = rt.state.app.location().entity.clone().unwrap();
    let stored = |rt: &Runtime<Ui>| rt.state.app.client.entity(&part).map(|r| r.data.values.clone()).unwrap();
    assert_eq!(stored(&rt), [("name", Value::text("Seal")), ("critical", Value::text("false")), ("stocked", Value::Int(0)), ("price", Value::text("12.5")), ("arrives", Value::text("2027-01-14T09:30"))].map(|(k, v)| (k.to_owned(), v)).into());
    assert_eq!(names(&rt).iter().filter(|n| *n == "Label No").count(), 2, "{:#?}", names(&rt));

    // Their words stand on the same line as a text beside them.
    let middle = |name: &str| rt.elements().iter().find(|e| e.label.as_deref() == Some(name)).map(|e| e.rect[1] + e.rect[3] / 2.0);
    assert_eq!(middle("stocked"), middle("price"));

    // Edited: going through the fields changes nothing; one switch is turned.
    act(&mut rt, |s| s.app.gesture("PartClient", Gesture::Choose { action: "edit", entity: Some(part.clone()) }));
    wait(&mut rt, "the form", |rt| here(rt).1 == ViewKind::Edit && shows(rt, "arrives, time"));
    press_on(&mut rt, "price");
    press_on(&mut rt, "name");
    let at = rt.state.app.location().clone();
    assert!(rt.state.app.client.draft(&at).is_none_or(|d| !d.contains_key("price")));
    press_on(&mut rt, "critical");
    // Return in the decimal field sends the form, with what was just typed.
    press_on(&mut rt, "price");
    type_keys(&mut rt, "7");
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    wait(&mut rt, "the turned switch", |rt| here(rt).1 == ViewKind::Detail && stored(rt)["critical"] == Value::text("true"));
    let price = stored(&rt)["price"].clone();
    assert!(price != Value::text("12.5") && matches!(&price, Value::Text(t) if t.contains('7')), "{price:?}");

    act(&mut rt, |s| s.app.gesture("PartClient", Gesture::Choose { action: "list", entity: None }));
    wait(&mut rt, "the list", |rt| here(rt).1 == ViewKind::List && shows(rt, "Seal"));
}

/// What a hint does not fit is shown as it is stored and said in the form, never changed unasked.
#[test]
fn a_value_its_hint_does_not_fit_is_kept_and_said() {
    let d = parts();
    for (name, value, want) in [("critical", "true", "Yes"), ("stocked", "0", "No"), ("critical", "maybe", "maybe"), ("critical", "", ""), ("price", "12.5", "12.5"), ("arrives", "2027-01-14T09:30:10", "2027-01-14 09:30"), ("arrives", "2027-01-14T09:30Z", "2027-01-14T09:30Z")] {
        assert_eq!(d.shown("Part", name, value), want);
    }
    assert!(d.check().is_ok());
    let wrong = parts().hint("Part", "stocked", Hint::editor(Editor::Decimal(1)));
    assert!(wrong.check().is_err_and(|e| e.contains("Part.stocked")));

    // Another client, without the hints, writes more digits than the field works with and a word that is neither.
    let authority = crate::authority(&format!("http://{}", serve(&ORDERS, &["Part"]))).unwrap();
    let plain: &'static AppDescription = Box::leak(Box::new(AppDescription::crud("Parts", "notes", &ORDERS, "NotesController", &["Part"])));
    let mut other = on(State::external(plain, &authority));
    wait(&mut other, "the empty list", |rt| shows(rt, "No parts on the server"));
    let mut parts = Vec::new();
    for values in [&[("name", "Odd"), ("critical", "maybe"), ("price", "0.12345678901234567890123")][..], &[("name", "Bare")]] {
        act(&mut other, |s| s.app.gesture("PartClient", Gesture::Choose { action: "add", entity: None }));
        for (name, value) in values {
            act(&mut other, |s| s.type_text(name, value));
        }
        submit_and_wait(&mut other, "the create");
        parts.push(other.state.app.location().entity.clone().unwrap());
    }

    let mut rt = on(State::external(Box::leak(Box::new(d)), &authority));
    wait(&mut rt, "the list", |rt| shows(rt, "Odd") && shows(rt, "Bare"));
    for (part, said) in parts.into_iter().zip(["maybe. ", "Not set. "]) {
        act(&mut rt, |s| s.app.gesture("PartClient", Gesture::Choose { action: "edit", entity: Some(part) }));
        wait(&mut rt, "the form", |rt| here(rt).1 == ViewKind::Edit && shows(rt, "arrives, time"));
        let e = rt.elements().into_iter().find(|e| e.role == "switch" && e.label.as_deref() == Some("critical")).unwrap();
        assert!(e.description.as_deref().is_some_and(|d| d.starts_with(said)), "{:?}", e.description);
        // Going through the fields changes nothing.
        for name in ["price", "name"] {
            press_on(&mut rt, name);
        }
        let at = rt.state.app.location().clone();
        assert!(rt.state.app.client.draft(&at).is_none_or(|d| d.is_empty()), "{:?}", rt.state.app.client.draft(&at));
    }
}

/// Rich text is shown formatted, edited formatted and stored as markup; another field's edit leaves
/// it as the server had it.
#[test]
fn rich_text_keeps_its_formatting() {
    let mut rt = note_form();
    act(&mut rt, |s| {
        s.type_text("title", "Seal");
        s.type_text("summary", "Worn on the <b>drive side</b>\r\nOrder two");
    });
    assert_eq!(rt.state.fields["summary"].text.as_str(), "Worn on the drive side\nOrder two");
    submit_and_wait(&mut rt, "the create");
    wait(&mut rt, "the note", |rt| shows(rt, "Seal"));
    let note = rt.state.app.location().entity.clone().unwrap();
    let stored = |rt: &Runtime<Ui>| rt.state.app.client.entity(&note).map(|r| crate::transport::show(&r.data.values["summary"])).unwrap_or_default();
    assert_eq!(stored(&rt), "Worn on the <b>drive side</b>\r\nOrder two");
    assert!(shows(&rt, "Worn on the drive side") && !shows(&rt, "<b>"), "{:#?}", names(&rt));

    // Edited: marked in the form, the bar's Bold is lit where the caret is in bold words.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "edit", entity: Some(note.clone()) }));
    wait(&mut rt, "the form", |rt| here(rt) == ("NoteClient", ViewKind::Edit) && shows(rt, "Bulleted list"));
    let before = rt.state.fields["summary"].clone();
    act(&mut rt, |_| {});
    assert!(rt.state.fields["summary"].marks() == before.marks() && !before.marks().is_empty());
    act(&mut rt, |s| {
        let e = s.fields.get_mut("summary").unwrap();
        e.set_selection(0, e.text.len());
    });
    click(&mut rt, "Italic");
    submit_and_wait(&mut rt, "the update");
    wait(&mut rt, "italic words", |rt| stored(rt).contains("<em>"));
    let kept = crate::components::rich_text::read(&stored(&rt));
    assert_eq!(kept.text.as_str(), "Worn on the drive side\nOrder two");
    assert!(stored(&rt).contains("<strong>"), "{}", stored(&rt));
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
    let run = crate::run(bad, crate::Options { server: Some("http://127.0.0.1:1".into()), ..crate::Options::default() });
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

// ---- Many to many: no field selects it; attached and detached by convention ----

static TAGS: Model = Model {
    types: &[
        EntityType { name: "Note", extends: None, is_abstract: false, values: &[V::text("title")], value_references: &[] },
        EntityType { name: "Tag", extends: None, is_abstract: false, values: &[V::text("name")], value_references: &[] },
    ],
    relationships: &[Relationship { name: "Tag_Note", kind: RelKind::Aggregation, parent: end("Tag", "tags", 0, None), child: end("Note", "notes", 0, None) }],
};

fn tags() -> &'static AppDescription {
    Box::leak(Box::new(AppDescription::crud("Tags", "tags", &TAGS, "TagsController", &["Note", "Tag"])))
}

/// The server Dafrion's DigitalRust cartridge generates for `TAGS`: CRUD, and `link_tag_notes`
/// and `unlink_tag_notes`, one generic graph call each.
fn serve_tags() -> String {
    use digitalrust_core::operation::{Field, FieldType, Operation, Output, OutputType, id};
    let link = |name: &str| Operation { name: name.into(), input: vec![Field::required("id", FieldType::Id), Field::required("notes", FieldType::Id)], output: OutputType::Nothing };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let controller = Controller::new("TagsController")
                .crud(&TAGS, "Note")
                .crud(&TAGS, "Tag")
                .operation(link("link_tag_notes"), |w, i| {
                    w.graph.attach(&id(i, "id").unwrap(), "notes", &id(i, "notes").unwrap())?;
                    Ok(Output::Nothing)
                })
                .operation(link("unlink_tag_notes"), |w, i| {
                    w.graph.detach(&id(i, "id").unwrap(), "notes", &id(i, "notes").unwrap())?;
                    Ok(Output::Nothing)
                });
            let server = Arc::new(Dispatcher::new(MemoryStore::new(&TAGS)).controller(controller));
            let manifest = Manifest { id: "tags".into(), name: "Tags".into(), version: "1".into(), needs: Needs { specification: "3.0".into(), level: Level::C }, operations: server.operations().map(|o| o.name.clone()).collect(), binding: None };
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

#[test]
fn a_crud_description_links_many_to_many_from_both_ends() {
    let d = tags();
    for name in ["link_tag_notes", "unlink_tag_notes"] {
        let op = d.operations.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("{name} is described"));
        assert_eq!(op.input.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["id", "notes"]);
    }
    for (client, role, offer, method, far, near) in [
        ("TagClient", "notes", Offer::Attach, "link_tag_notes", Some("notes"), None),
        ("TagClient", "notes", Offer::Detach, "unlink_tag_notes", Some("notes"), None),
        ("NoteClient", "tags", Offer::Attach, "link_tag_notes", None, Some("notes")),
        ("NoteClient", "tags", Offer::Detach, "unlink_tag_notes", None, Some("notes")),
    ] {
        let a = d.role_action(client, role, offer).unwrap_or_else(|| panic!("{client} {role} {offer:?}"));
        assert_eq!((a.operation.method, a.far, a.near), (method, far, near));
    }
    assert!(d.role_action("NoteClient", "tags", Offer::Select).is_none(), "no field selects it");
}

/// Over HTTP: a note attaches a tag from a picker of the tags not attached yet, the tag's page
/// shows the note, and the tag detaches it; the Edit Form offers the same panel.
#[test]
fn many_to_many_is_attached_and_detached_over_http() {
    let authority = crate::authority(&format!("http://{}", serve_tags())).unwrap();
    let mut rt = on(State::external(tags(), &authority));
    wait(&mut rt, "the empty note list", |rt| shows(rt, "No notes on the server"));
    let create = |rt: &mut Runtime<Ui>, client: &'static str, field: &str, value: &str| {
        act(rt, |s| s.app.gesture(client, Gesture::Choose { action: "add", entity: None }));
        act(rt, |s| s.type_text(field, value));
        submit_and_wait(rt, value);
        rt.state.app.location().entity.clone().unwrap()
    };
    let work = create(&mut rt, "TagClient", "name", "Work");
    create(&mut rt, "TagClient", "name", "Home");
    let plan = create(&mut rt, "NoteClient", "title", "Plan");
    assert_eq!(here(&rt), ("NoteClient", ViewKind::Detail));
    let tag = d_kind(&rt, "Tag");
    let exactly = |rt: &Runtime<Ui>, label: &str| names(rt).iter().filter(|n| **n == format!("Button {label}")).count();

    act(&mut rt, |s| s.app.pick(app::Pick::Role("tags", Offer::Attach), tag));
    wait(&mut rt, "the tag picker", |rt| shows(rt, "CHOOSE FOR TAGS") && exactly(rt, "Work") == 1 && exactly(rt, "Home") == 1);
    act(&mut rt, |s| s.app.picked(work.clone()));
    wait(&mut rt, "the attached tag", |rt| idle(rt) && shows(rt, "Detach Work"));
    // Picked again: only the tag not attached yet is a candidate.
    act(&mut rt, |s| s.app.pick(app::Pick::Role("tags", Offer::Attach), tag));
    wait(&mut rt, "the second picker", |rt| shows(rt, "CHOOSE FOR TAGS") && exactly(rt, "Home") == 1);
    assert_eq!(exactly(&rt, "Work"), 1, "Work is shown attached, not offered again: {:#?}", names(&rt));
    act(&mut rt, |s| s.app.picking = None);

    // The Edit Form has the same panel, and Attach acts at once.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "edit", entity: Some(plan.clone()) }));
    wait(&mut rt, "the edit form", |rt| shows(rt, "Edit Plan") && shows(rt, "Attach to tags") && shows(rt, "Detach Work"));

    // From the tag's end: the note is there, and detaching it is one request.
    act(&mut rt, |s| s.app.open("NoteClient", tag, work.clone()));
    wait(&mut rt, "the tag's page", |rt| shows(rt, "Detach Plan"));
    act(&mut rt, |s| s.app.relate("notes", Offer::Detach, Some(plan.clone())));
    wait(&mut rt, "the detached note", |rt| idle(rt) && !shows(rt, "Detach Plan"));
}

fn d_kind(rt: &Runtime<Ui>, ty: &str) -> &'static Kind {
    rt.state.app.desc.kind_of_type(ty).unwrap()
}

// ---- The Settings standard function ----

/// An empty scratch configuration directory for one test.
fn scratch_config(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("duk-settings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The in-process Filmology client started as the binaries start one: the flags `args` over the
/// settings saved under `dir`.
fn started(dir: &std::path::Path, args: &[&str]) -> Runtime<Ui> {
    let mut ui = Ui::new(State::new(crate::transport::InProcess::seeded()));
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let desc = ui.desc();
    (ui.look, ui.settings) = crate::settings::start(desc.standard, desc.component, Some(dir), None, &args);
    let mut rt = Runtime::new(ui, render::view, (1000.0, 760.0), Env { system_dark: true, scale: 1.0 });
    settle(&mut rt);
    rt
}

/// The radio buttons of the Settings page's group `key`, as (name, checked).
fn radios(rt: &Runtime<Ui>, key: &str) -> Vec<(String, bool)> {
    let tree = rt.accessibility_tree();
    let checked = |label: &str| tree.nodes.iter().any(|(_, n)| n.label() == Some(label) && n.toggled() == Some(rune::accesskit::Toggled::True));
    let inside = format!("/{key}/");
    rt.elements().iter().filter(|e| e.role == "radio" && e.path.contains(&inside)).map(|e| e.label.clone().unwrap_or_default()).map(|l| (l.clone(), checked(&l))).collect()
}

/// Chooses the Settings page's option `label` with the pointer.
fn choose(rt: &mut Runtime<Ui>, label: &str) {
    let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label) && e.role == "radio").unwrap_or_else(|| panic!("no option {label}: {:#?}", names(rt)));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn settings_file(dir: &std::path::Path) -> std::path::PathBuf {
    crate::settings::file(Some(dir), "filmology").unwrap()
}

/// The Settings entry opens the page inside the shell: the breadcrumb says Settings, and the page
/// offers exactly the theme crate's themes, the current one checked; Back returns to the view.
#[test]
fn the_settings_page_offers_every_theme_of_the_theme_crate() {
    let dir = scratch_config("page");
    let mut rt = started(&dir, &[]);
    assert!(!shows(&rt, "Appearance"), "the page is not open at start");
    click(&mut rt, "Settings");
    assert!(rt.state.settings.open);
    let crumbs: Vec<String> = rt.elements().iter().filter(|e| e.path.contains("/crumbs/")).map(|e| format!("{} {}", e.role, e.label.clone().or(e.text.clone()).unwrap_or_default())).collect();
    assert_eq!(crumbs, ["button Back", "text ‹", "text Settings"], "the breadcrumb names the page");
    let themes: Vec<String> = dionysus_theme::THEMES.iter().map(|t| t.name().to_owned()).collect();
    let offered = radios(&rt, "themes");
    assert_eq!(offered.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(), themes, "{:#?}", names(&rt));
    assert_eq!(offered.iter().filter(|(_, c)| *c).map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Dafrion"], "{offered:?}");
    assert_eq!(radios(&rt, "appearances"), [("Dark".to_owned(), true), ("Light".to_owned(), false)]);
    assert_eq!(radios(&rt, "densities"), [("Comfortable".to_owned(), true), ("Dense".to_owned(), false)]);
    click(&mut rt, "Back");
    assert!(!rt.state.settings.open && shows(&rt, "Film One"), "Back returns to the movie list");
    assert!(!dir.exists(), "opening the page writes nothing");
}

/// Choosing Yara repaints the whole window at once and writes the file; the next start restores
/// it; a flag overrides it for one run without writing; a corrupt file falls back to the defaults
/// and the page says so in one line.
#[test]
fn a_chosen_theme_applies_at_once_and_survives_a_restart() {
    let dir = scratch_config("restart");
    let mut rt = started(&dir, &[]);
    click(&mut rt, "Settings");
    choose(&mut rt, "Yara");
    assert_eq!(rt.state.look.theme, dionysus_theme::ThemeId::Yara, "applied without a restart");
    // The window as drawn, once the colour transition has run: the shell's ground and the
    // sidebar's chrome are Yara's.
    for _ in 0..6 {
        settle(&mut rt);
    }
    let yara = dionysus_theme::ThemeId::Yara.palette(dionysus_theme::Appearance::Dark).unwrap();
    let fill = |key: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.fill.hex()[..7].to_uppercase()).unwrap();
    assert_eq!((fill("shell"), fill("nav")), (yara.ground.to_owned(), yara.chrome.to_owned()), "the whole window is painted from Yara's tokens");
    assert!(radios(&rt, "themes").contains(&("Yara".to_owned(), true)));
    assert!(radios(&rt, "appearances").is_empty(), "Yara is dark only: no light or dark choice");
    let file = settings_file(&dir);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.ends_with("theme = \"yara\"\n"), "{saved}");

    // Restart: restored from the file, with no flag.
    let rt = started(&dir, &[]);
    assert_eq!(rt.state.look.theme, dionysus_theme::ThemeId::Yara);
    assert_eq!(rt.state.settings.notice, None);

    // A flag wins for this run and is not written back.
    let mut rt = started(&dir, &["--duk-theme", "enterprise"]);
    assert_eq!(rt.state.look.theme, dionysus_theme::ThemeId::EnterpriseLight);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved, "the flag is not saved");
    // Changing another setting on the page writes that one; the saved theme stays Yara.
    click(&mut rt, "Settings");
    choose(&mut rt, "Dense");
    assert_eq!((rt.state.look.theme, rt.state.look.density), (dionysus_theme::ThemeId::EnterpriseLight, dionysus_theme::Density::Dense));
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("theme = \"yara\"\n") && after.contains("density = \"dense\"\n"), "{after}");

    // A corrupt file: the defaults, and a one-line notice on the page.
    std::fs::write(&file, "theme = <<<\n").unwrap();
    let mut rt = started(&dir, &[]);
    assert_eq!((rt.state.look.theme, rt.state.look.density), (dionysus_theme::ThemeId::Dafrion, dionysus_theme::Density::Regular));
    click(&mut rt, "Settings");
    assert!(shows(&rt, "The saved settings could not be read, so the defaults apply"), "{:#?}", names(&rt));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Keyboard only: Tab reaches the Settings entry, Return opens the page, Tab reaches a theme and
/// Return chooses it.
#[test]
fn settings_are_reached_and_chosen_by_keyboard() {
    let dir = scratch_config("keyboard");
    let mut rt = started(&dir, &[]);
    let tab_to = |rt: &mut Runtime<Ui>, want: &str| {
        for _ in 0..40 {
            press(rt, Key::Tab);
            if focused(rt) == want {
                return;
            }
        }
        panic!("Tab does not reach {want}: {:#?}", names(rt));
    };
    tab_to(&mut rt, "button Settings");
    press(&mut rt, Key::Enter);
    assert!(rt.state.settings.open);
    tab_to(&mut rt, "radio Aurora");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.look.theme, dionysus_theme::ThemeId::Aurora);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The Settings page over the packs of a scratch data folder, in which `write` put some.
#[cfg(feature = "map")]
fn with_maps(name: &str, write: impl Fn(&std::path::Path)) -> (Runtime<Ui>, std::path::PathBuf) {
    let dir = scratch_config(&format!("maps-{name}"));
    let mut rt = started(&dir, &[]);
    let maps = dir.join("maps");
    write(&maps);
    rt.state.maps = crate::map_packs::MapPacks::open(Some(maps));
    rt.state.settings.open = true;
    // Tall enough for the whole page.
    rt.set_viewport((1000.0, 1500.0), 1.0);
    for _ in 0..30 {
        settle(&mut rt);
    }
    (rt, dir)
}

#[cfg(feature = "map")]
const NOVA_SCOTIA: [f64; 4] = [-66.5, 43.3, -59.6, 47.1];

/// ADR-037 decision 7: what is on the device, with its area, its date and its size; what cannot be
/// used, with its name and reason; never the pack's own credit, which is raw HTML.
#[cfg(feature = "map")]
#[test]
fn the_maps_section_lists_the_packs_and_says_what_cannot_be_used() {
    use crate::tiny_pack;
    let (rt, dir) = with_maps("empty", |_| {});
    assert!(shows(&rt, "Maps") && shows(&rt, "No map on this device.") && shows(&rt, "Button Add map…"), "{:#?}", names(&rt));
    assert!(!dir.join("maps").exists(), "looking writes nothing");

    let (rt, one) = with_maps("list", |maps| {
        tiny_pack::write(maps, "nova-scotia", NOVA_SCOTIA, "4.15.2");
        tiny_pack::write(maps, "old-harbour", NOVA_SCOTIA, "3.7.0");
    });
    for words in ["nova-scotia.pmtiles", "From 43.3000° N, 66.5000° W to 47.1000° N, 59.6000° W", "Map data of 2026-12-31 · 1 kB", "Button Remove nova-scotia.pmtiles…", "old-harbour.pmtiles", "Button Remove old-harbour.pmtiles…", "Cannot be used: not a Protomaps basemap 4 pack: \"old-harbour\" version 3.7.0"] {
        assert!(shows(&rt, words), "{words}: {:#?}", names(&rt));
    }
    assert!(!shows(&rt, "No map on this device"));
    for e in rt.elements().iter().filter(|e| e.role == "button" && e.label.as_ref().is_some_and(|l| l.contains("map…") || l.starts_with("Remove"))) {
        assert!(e.rect[3] >= dionysus_theme::TOUCH_TARGET, "{:?} is {:?}", e.label, e.rect);
    }

    // A folder that cannot be read is said, and is no file to remove.
    let (rt, unread) = with_maps("unread", |maps| {
        std::fs::create_dir_all(maps.parent().unwrap()).unwrap();
        std::fs::write(maps, "not a folder").unwrap();
    });
    assert!(shows(&rt, "Cannot be used") && !shows(&rt, "Button Remove"), "{:#?}", names(&rt));
    for dir in [dir, one, unread] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Add map… opens the chooser; the copy runs beside the window and is said to; then the pack is
/// listed. A cancellation does nothing, and a file whose name is there already asks first.
#[cfg(feature = "map")]
#[test]
fn a_map_is_added_through_the_file_chooser() {
    let (mut rt, dir) = with_maps("add", |_| {});
    let picked = crate::tiny_pack::write(&dir.join("stick"), "nova-scotia", NOVA_SCOTIA, "4.15.2");
    let choose = |rt: &mut Runtime<Ui>, path: Option<std::path::PathBuf>| {
        click(rt, "Add map…");
        assert_eq!(rt.file_dialog().map(|(_, o)| o.filters[0].1.clone()), Some(vec!["pmtiles".to_owned()]));
        rt.resolve_file_dialog(path).unwrap();
        rt.frame(1.0 / 60.0);
    };
    let finish = |rt: &mut Runtime<Ui>| {
        for _ in 0..500 {
            settle(rt);
            if rt.state.maps.copying.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the copy never ended");
    };
    rt.state.maps.copying = Some("another.pmtiles".into());
    settle(&mut rt);
    click(&mut rt, "Add map…");
    assert!(rt.file_dialog().is_none(), "one copy at a time");
    rt.state.maps.copying = None;
    settle(&mut rt);

    choose(&mut rt, None);
    assert!(rt.state.maps.copying.is_none() && shows(&rt, "No map on this device."));

    choose(&mut rt, Some(picked.clone()));
    assert!(shows(&rt, "Copying nova-scotia.pmtiles…"), "{:#?}", names(&rt));
    finish(&mut rt);
    assert!(shows(&rt, "Button Remove nova-scotia.pmtiles…") && !shows(&rt, "Copying"), "{:#?}", names(&rt));
    assert!(dir.join("maps/nova-scotia.pmtiles").exists());

    // By keyboard, which keeps its place meanwhile.
    for _ in 0..60 {
        if focused(&rt) == "button Add map…" {
            break;
        }
        press(&mut rt, Key::Tab);
    }
    press(&mut rt, Key::Enter);
    let old = rt.state.maps.packs.open[0].clone();
    crate::tiny_pack::write(&dir.join("stick"), "nova-scotia", [0.0, 0.0, 1.0, 1.0], "4.15.2");
    let settled = |rt: &mut Runtime<Ui>| (0..30).for_each(|_| settle(rt));
    rt.resolve_file_dialog(Some(picked.clone())).unwrap();
    settled(&mut rt);
    for words in ["Replace nova-scotia.pmtiles?", "A map file of this name is already on this device. It is deleted once the new one is checked and copied.", "Button Keep", "Button Replace map"] {
        assert!(shows(&rt, words), "{words}: {:#?}", names(&rt));
    }
    // Escape keeps, as Keep does.
    press(&mut rt, Key::Escape);
    settled(&mut rt);
    assert!(rt.state.maps.replacing.is_none() && rt.state.maps.copying.is_none() && std::sync::Arc::ptr_eq(&old, &rt.state.maps.packs.open[0]));
    assert_eq!(focused(&rt), "button Add map…");

    for answer in ["button Keep", "button Replace map"] {
        press(&mut rt, Key::Enter);
        rt.resolve_file_dialog(Some(picked.clone())).unwrap();
        settled(&mut rt);
        for _ in 0..10 {
            if focused(&rt) == answer {
                break;
            }
            press(&mut rt, Key::Tab);
        }
        assert_eq!(focused(&rt), answer);
        press(&mut rt, Key::Enter);
        finish(&mut rt);
        settled(&mut rt);
        assert_eq!(focused(&rt), "button Add map…", "after {answer}");
        assert_eq!(std::sync::Arc::ptr_eq(&old, &rt.state.maps.packs.open[0]), answer == "button Keep");
    }
    assert!(shows(&rt, "From 0.0000° N, 0.0000° E to 1.0000° N, 1.0000° E") && !shows(&rt, "Replace nova-scotia"), "{:#?}", names(&rt));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Removing deletes the file, after the question every delete that cannot be undone asks; by keyboard.
#[cfg(feature = "map")]
#[test]
fn a_map_is_removed_once_confirmed() {
    let (mut rt, dir) = with_maps("remove", |maps| {
        crate::tiny_pack::write(maps, "a", [0.0, 0.0, 1.0, 1.0], "4.15.2");
        crate::tiny_pack::write(maps, "nova-scotia", NOVA_SCOTIA, "4.15.2");
        crate::tiny_pack::write(maps, "old-harbour", NOVA_SCOTIA, "3.7.0");
    });
    let file = dir.join("maps/nova-scotia.pmtiles");
    click(&mut rt, "Remove nova-scotia.pmtiles…");
    assert!(shows(&rt, "Remove nova-scotia.pmtiles?") && shows(&rt, "This deletes the map's file from this device."), "{:#?}", names(&rt));
    click(&mut rt, "Keep");
    assert!(file.exists() && rt.state.maps.removing.is_none());

    let tab_to = |rt: &mut Runtime<Ui>, want: &str| {
        for _ in 0..60 {
            press(rt, Key::Tab);
            if focused(rt) == want {
                return;
            }
        }
        panic!("Tab does not reach {want}: {:#?}", names(rt));
    };
    for _ in 0..30 {
        settle(&mut rt);
    }
    tab_to(&mut rt, "button Remove nova-scotia.pmtiles…");
    press(&mut rt, Key::Enter);
    tab_to(&mut rt, "button Remove map");
    press(&mut rt, Key::Enter);
    for _ in 0..30 {
        settle(&mut rt);
    }
    assert!(!file.exists() && dir.join("maps/a.pmtiles").exists());
    assert_eq!((rt.state.maps.packs.files.len(), rt.state.maps.packs.open[0].info().bounds), (1, [0.0, 0.0, 1.0, 1.0]));
    assert!(!shows(&rt, "nova-scotia") && shows(&rt, "a.pmtiles"), "{:#?}", names(&rt));
    assert_eq!(focused(&rt), "button Add map…", "the keyboard is not sent back to the top");

    // The same for a file that cannot be used.
    click(&mut rt, "Remove old-harbour.pmtiles…");
    assert!(shows(&rt, "Remove old-harbour.pmtiles?") && shows(&rt, "This deletes the map's file from this device."), "{:#?}", names(&rt));
    click(&mut rt, "Keep");
    assert!(dir.join("maps/old-harbour.pmtiles").exists() && shows(&rt, "Cannot be used"));
    for _ in 0..30 {
        settle(&mut rt);
    }
    click(&mut rt, "Remove old-harbour.pmtiles…");
    click(&mut rt, "Remove map");
    assert!(!dir.join("maps/old-harbour.pmtiles").exists() && !shows(&rt, "Cannot be used"), "{:#?}", names(&rt));
    std::fs::remove_dir_all(dir).unwrap();
}

static NOTHING: Model = Model { types: &[], relationships: &[] };

/// A model with no entity type still gets the whole shell with its standard functions; an
/// application that turns Settings off by hand has no entry.
#[test]
fn the_shell_keeps_its_standard_functions_whatever_the_model() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let empty: &'static AppDescription = Box::leak(Box::new(AppDescription::crud("Nothing", "nothing", &NOTHING, "C", &[])));
    assert_eq!(empty.standard, crate::Standard::ALL);
    let mut rt = on(State::external(empty, &format!("127.0.0.1:{port}")));
    settle(&mut rt);
    assert_eq!(here(&rt).1, ViewKind::Diagram, "nothing to list: the model diagram");
    click(&mut rt, "Settings");
    assert_eq!(radios(&rt, "themes").len(), dionysus_theme::THEMES.len());

    let off = AppDescription { standard: crate::Standard { settings: false }, ..AppDescription::crud("Notes", "notes", &NOTES, "NotesController", &["Note"]) };
    let rt = on(State::external(Box::leak(Box::new(off)), &format!("127.0.0.1:{port}")));
    assert!(!rt.elements().iter().any(|e| e.label.as_deref() == Some("Settings")), "turned off by hand: no entry");
}

// ---- Files and display types: the file chooser, text, link and image values ----

/// Notes whose attachment is a file chosen on this computer and shown as an image, and whose site
/// is a link; the title stays text.
fn pictured() -> &'static AppDescription {
    let d = AppDescription::crud("Notes", "notes", &NOTES, "NotesController", &["Note", "Folder"])
        .hint("Note", "site", Hint::editor(Editor::Link).display(Display::Link))
        .hint("Note", "attachment", Hint::editor(Editor::File).display(Display::Image));
    let d = AppDescription { columns: vec![("Note", vec!["title", "site", "attachment"])], ..d };
    Box::leak(Box::new(d))
}

/// A directory of its own under the system's temporary directory, for this test's files.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dionysus-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A tiny opaque PNG, `w` × `h`.
fn png(path: &std::path::Path, w: u32, h: u32) {
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = (0..w * h).flat_map(|i| [200, (i * 40 % 256) as u8, 80, 255]).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

/// The image nodes of the accessibility tree: (name, description, busy).
fn images(rt: &Runtime<Ui>) -> Vec<(String, String, bool)> {
    let tree = rt.accessibility_tree();
    let found = tree.nodes.iter().filter(|(_, n)| format!("{:?}", n.role()) == "Image");
    found.map(|(_, n)| (n.label().unwrap_or_default().to_owned(), n.description().unwrap_or_default().to_owned(), n.is_busy())).collect()
}

fn pictured_form() -> Runtime<Ui> {
    let authority = crate::authority(&format!("http://{}", serve_notes())).unwrap();
    // Tall enough that the file field's buttons are on screen without scrolling.
    let mut rt = Runtime::new(Ui::new(State::external(pictured(), &authority)), render::view, (1000.0, 1300.0), Env { system_dark: true, scale: 1.0 });
    wait(&mut rt, "the empty note list", |rt| shows(rt, "No notes on the server"));
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "add", entity: None }));
    rt
}

const CHOSEN: &str = "/chosen/poster.png";

/// The file field: Browse… opens the chooser (a fake here: no dialog in a test), the chosen file
/// fills the field, a cancellation leaves it as it was, a chooser that cannot open says why, the
/// field stays typeable and Clear empties it.
#[test]
fn a_file_field_is_filled_by_the_file_chooser() {
    let mut rt = pictured_form();
    assert!(shows(&rt, "Button Browse files for attachment") && shows(&rt, "path of a file on this computer"), "{:#?}", names(&rt));
    assert!(!shows(&rt, "Clear attachment"), "nothing to clear yet");

    rt.state.chooser = |s, field, _| s.chosen(field, Ok(Some(std::path::PathBuf::from(CHOSEN))));
    click(&mut rt, "Browse files for attachment");
    assert_eq!(rt.state.fields["attachment"].text.as_str(), CHOSEN);
    assert_eq!(rt.state.app.client.draft(rt.state.app.location()).and_then(|d| d.get("attachment")).map(crate::transport::show).as_deref(), Some(CHOSEN));

    rt.state.chooser = |s, field, _| s.chosen(field, Ok(None));
    click(&mut rt, "Browse files for attachment");
    assert_eq!(rt.state.fields["attachment"].text.as_str(), CHOSEN, "cancelled: unchanged");

    rt.state.chooser = |s, field, _| s.chosen(field, Err(rune::FileDialogError("no portal".into())));
    click(&mut rt, "Browse files for attachment");
    assert!(shows(&rt, "The file chooser could not open: no portal") && rt.state.fields["attachment"].text.as_str() == CHOSEN, "{:#?}", names(&rt));

    // By keyboard: Tab from the field reaches Browse…, and Return opens the chooser.
    rt.state.chooser = |s, field, _| s.chosen(field, Ok(Some(std::path::PathBuf::from("/by/keyboard.png"))));
    rt.update(|_, tx| tx.focus("field-attachment".to_owned(), true));
    settle(&mut rt);
    assert_eq!(focused(&rt), "textbox attachment");
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "button Browse files for attachment");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.fields["attachment"].text.as_str(), "/by/keyboard.png");

    act(&mut rt, |s| s.type_text("attachment", "/typed/by/hand.png"));
    assert_eq!(rt.state.fields["attachment"].text.as_str(), "/typed/by/hand.png");
    click(&mut rt, "Clear attachment");
    assert_eq!(rt.state.fields["attachment"].text.as_str(), "");
}

/// Wherever a value is shown, its display type decides: text as text, a link as a link, an image
/// as the image (a skeleton while it loads, a broken-image box saying why when it cannot be
/// shown), in the List Report, on the Object Page and under the field of the Edit Form.
#[test]
fn values_are_shown_by_their_display_type() {
    let dir = scratch("display");
    let poster = dir.join("poster.png");
    png(&poster, 6, 4);
    let (poster, missing) = (poster.to_string_lossy().into_owned(), dir.join("missing.png").to_string_lossy().into_owned());
    let mut rt = pictured_form();
    for (title, attachment) in [("Shown", poster.as_str()), ("Gone", missing.as_str())] {
        act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "add", entity: None }));
        act(&mut rt, |s| {
            s.type_text("title", title);
            s.type_text("site", "https://example.org/plan");
            s.type_text("attachment", attachment);
        });
        submit_and_wait(&mut rt, "the note's create");
        assert_eq!(here(&rt), ("NoteClient", ViewKind::Detail), "{:?}", rt.state.app.refusal());
    }

    // Detail (the last one, whose file is missing): text, a link, a broken image saying why.
    wait(&mut rt, "the broken image", |rt| images(rt).iter().any(|(n, ..)| n == "attachment: missing.png, not shown"));
    let broken = images(&rt).into_iter().find(|(n, ..)| n == "attachment: missing.png, not shown").unwrap();
    assert_eq!(broken.1, format!("no such file: {missing}"));
    assert!(read_only(&rt, "title") && shows(&rt, "Gone"), "title is text: {:#?}", names(&rt));
    assert!(names(&rt).iter().any(|n| n.starts_with("Link ") && n.contains("https://example.org/plan")), "{:#?}", names(&rt));

    // List: the title as text, the site as a link in its cell, thumbnails inside the row height.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "list", entity: None }));
    wait(&mut rt, "the thumbnails", |rt| images(rt).iter().any(|(n, d, busy)| n == "attachment: poster.png" && *d == poster && !busy));
    let shown = images(&rt);
    assert!(shown.iter().any(|(n, d, _)| n == "attachment: missing.png, not shown" && d.starts_with("no such file")), "{shown:?}");
    assert_eq!(names(&rt).iter().filter(|n| n.starts_with("Link ") && n.contains("https://example.org/plan")).count(), 2, "{:#?}", names(&rt));
    assert!(shows(&rt, "Shown") && shows(&rt, "Gone"));
    let thumbnail = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("attachment: poster.png")).unwrap();
    assert!(thumbnail.rect[3] <= 40.0 - 8.0, "the row keeps its height: {:?}", thumbnail.rect);

    // Loading: a skeleton, busy, until the image is read and decoded.
    act(&mut rt, |s| {
        s.pictures.entries.lock().unwrap().insert(poster.clone(), crate::picture::Picture::Loading);
    });
    assert!(images(&rt).iter().any(|(n, d, busy)| n == "attachment: poster.png, loading" && *d == poster && *busy), "{:?}", images(&rt));
    act(&mut rt, |s| {
        s.pictures.entries.lock().unwrap().remove(&poster);
    });

    // Detail of the shown one: the image, its location as the description.
    let id = rt.state.app.client.list(rt.state.app.location()).unwrap().data.iter().find(|id| rt.state.app.client.entity(id).is_some_and(|r| crate::transport::show(&r.data.values["title"]) == "Shown")).cloned().unwrap();
    act(&mut rt, |s| s.app.open("NoteClient", s.app.desc.kind_of_type("Note").unwrap(), id.clone()));
    wait(&mut rt, "the image on the page", |rt| images(rt).iter().any(|(n, d, busy)| n == "attachment: poster.png" && *d == poster && !busy));

    // Edit: the file field, with the image and the link previewed under their fields.
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "edit", entity: Some(id.clone()) }));
    wait(&mut rt, "the preview", |rt| images(rt).iter().any(|(n, d, _)| n == "Preview of attachment: poster.png" && *d == poster));
    assert!(shows(&rt, "Button Browse files for attachment") && shows(&rt, "Button Clear attachment"), "{:#?}", names(&rt));
    assert!(names(&rt).iter().any(|n| n.starts_with("Link ") && n.contains("https://example.org/plan")), "the link under its field: {:#?}", names(&rt));
    std::fs::remove_dir_all(dir).unwrap();
}

/// A relationship row of an entity known by an image value shows that image beside its label.
#[test]
fn an_entity_known_by_an_image_shows_it_in_relationship_rows() {
    let dir = scratch("rows");
    let poster = dir.join("poster.png");
    png(&poster, 4, 6);
    let poster = poster.to_string_lossy().into_owned();
    let mut d = AppDescription::crud("Notes", "notes", &NOTES, "NotesController", &["Note", "Folder"]).hint("Note", "attachment", Hint::editor(Editor::File).display(Display::Image));
    d.labels.retain(|(ty, _)| *ty != "Note");
    d.labels.push(("Note", "attachment"));
    let d: &'static AppDescription = Box::leak(Box::new(d));
    let authority = crate::authority(&format!("http://{}", serve_notes())).unwrap();
    let mut rt = on(State::external(d, &authority));
    wait(&mut rt, "the empty note list", |rt| shows(rt, "No notes on the server"));
    act(&mut rt, |s| s.app.gesture("FolderClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("name", "Inbox"));
    submit_and_wait(&mut rt, "the folder's create");
    let inbox = rt.state.app.location().entity.clone().unwrap();
    act(&mut rt, |s| s.app.gesture("NoteClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("attachment", &poster));
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("folder".into())));
    act(&mut rt, |s| s.app.picked(inbox.clone()));
    submit_and_wait(&mut rt, "the note's create");
    let folder = rt.state.app.desc.kind_of_type("Folder").unwrap().client;
    act(&mut rt, |s| s.app.open(folder, s.app.desc.kind_of_type("Folder").unwrap(), inbox.clone()));
    wait(&mut rt, "the thumbnail in the notes row", |rt| images(rt).iter().any(|(n, d, busy)| n == "notes: poster.png" && *d == poster && !busy));
    std::fs::remove_dir_all(dir).unwrap();
}

// ---- Composition, aggregation and association, from both ends ----

/// An album owns its covers (composition); it sits on one shelf (an association, required) and
/// may have an artist (an aggregation).
static ALBUMS: Model = Model {
    types: &[
        EntityType { name: "Album", extends: None, is_abstract: false, values: &[V::text("title")], value_references: &[] },
        EntityType { name: "Cover", extends: None, is_abstract: false, values: &[V::text("file")], value_references: &[] },
        EntityType { name: "Shelf", extends: None, is_abstract: false, values: &[V::text("name")], value_references: &[] },
        EntityType { name: "Artist", extends: None, is_abstract: false, values: &[V::text("name")], value_references: &[] },
    ],
    relationships: &[
        Relationship { name: "Album_Cover", kind: RelKind::Composition, parent: end("Album", "album", 1, Some(1)), child: end("Cover", "covers", 0, None) },
        Relationship { name: "Shelf_Album", kind: RelKind::Association, parent: end("Shelf", "shelf", 1, Some(1)), child: end("Album", "albums", 0, None) },
        Relationship { name: "Artist_Album", kind: RelKind::Aggregation, parent: end("Artist", "artist", 0, Some(1)), child: end("Album", "records", 0, None) },
    ],
};

fn albums() -> &'static AppDescription {
    Box::leak(Box::new(AppDescription::crud("Albums", "albums", &ALBUMS, "AlbumsController", &["Album", "Cover", "Shelf", "Artist"])))
}

/// The server Dafrion's DigitalRust cartridge generates for `ALBUMS`: the generic CRUD only.
fn serve_albums() -> String {
    serve_albums_as(false)
}

/// [`serve_albums`]; `newer` with what ADR-035 adds: deletes that can be undone, and the stream.
fn serve_albums_as(newer: bool) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async move {
            let controller = ["Album", "Cover", "Shelf", "Artist"].iter().fold(Controller::new("AlbumsController"), |c, ty| {
                let c = c.crud(&ALBUMS, ty);
                if newer { c.undoable_delete(ty) } else { c }
            });
            let server = Arc::new(Dispatcher::new(MemoryStore::new(&ALBUMS)).controller(controller));
            let manifest = Manifest { id: "albums".into(), name: "Albums".into(), version: "1".into(), needs: Needs { specification: "3.0".into(), level: Level::C }, operations: server.operations().map(|o| o.name.clone()).collect(), binding: None };
            let manager = Arc::new(ComponentManager::default());
            manager.install(manifest, server).unwrap();
            let codecs = Arc::new(digitalrust_codecs::CodecRegistry::default().with(digitalrust_codecs::JsonCodec));
            let mut router: axum::Router = digitalrust_axum::components(manager.clone(), codecs, 64);
            if newer {
                router = router.merge(digitalrust_axum::updates(manager, 8));
            }
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap().to_string()).unwrap();
            axum::serve(listener, router).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

#[test]
fn a_crud_description_removes_composed_children_by_their_delete() {
    let d = albums();
    let remove = d.role_action("AlbumClient", "covers", Offer::Remove).expect("Remove from the parent's end");
    assert_eq!((remove.action, remove.operation.method, remove.far, remove.near), ("remove_covers", "delete_cover", None, None));
    assert!(d.role_action("CoverClient", "album", Offer::Remove).is_none(), "not from the child's end");
    for (client, role) in [("ShelfClient", "albums"), ("ArtistClient", "records"), ("AlbumClient", "shelf"), ("AlbumClient", "artist")] {
        assert!(d.role_action(client, role, Offer::Remove).is_none(), "{client} {role}: an association or aggregation only detaches");
    }
    let input = |op: &str| d.operations.iter().find(|o| o.name == op).unwrap().input.iter().map(|f| f.name.as_str()).collect::<Vec<_>>();
    // The generic CRUD: a cover is created with its album; its update cannot move it; an album's
    // update takes its shelf (association) and artist (aggregation).
    assert!(input("create_cover").contains(&"album") && !input("update_cover").contains(&"album"));
    assert!(input("update_album").contains(&"shelf") && input("update_album").contains(&"artist"));
}

/// Over HTTP against the generic CRUD: a required to-one association is chosen on the album's
/// forms and checked before sending; covers are added from the album with the album fixed, shown
/// with a link back, removed by deleting them, and deleted with their album, while the shelf
/// (association) and the artist (aggregation) stay.
#[test]
fn a_composition_is_owned_from_the_parent_and_deleted_with_it() {
    let authority = crate::authority(&format!("http://{}", serve_albums())).unwrap();
    let mut rt = Runtime::new(Ui::new(State::external(albums(), &authority)), render::view, (1000.0, 1300.0), Env { system_dark: true, scale: 1.0 });
    wait(&mut rt, "the empty album list", |rt| shows(rt, "No albums on the server"));
    let create = |rt: &mut Runtime<Ui>, client: &'static str, field: &str, value: &str| {
        act(rt, |s| s.app.gesture(client, Gesture::Choose { action: "add", entity: None }));
        act(rt, |s| s.type_text(field, value));
        submit_and_wait(rt, value);
        assert_eq!(rt.state.app.location().view, ViewKind::Detail, "{value}: {:?}", rt.state.app.refusal());
        rt.state.app.location().entity.clone().unwrap()
    };
    let top = create(&mut rt, "ShelfClient", "name", "Top");
    let artist = create(&mut rt, "ArtistClient", "name", "Ann");

    // A: the required association, left empty, is the client's problem; nothing is sent.
    act(&mut rt, |s| s.app.gesture("AlbumClient", Gesture::Choose { action: "add", entity: None }));
    assert!(shows(&rt, "Select shelf") && shows(&rt, "Select artist"), "{:#?}", names(&rt));
    act(&mut rt, |s| s.type_text("title", "Blue"));
    act(&mut rt, |s| s.app.submit());
    assert!(idle(&rt) && here(&rt) == ("AlbumClient", ViewKind::Edit));
    assert!(shows(&rt, "Shelf: Choose a shelf") && shows(&rt, "Create is unavailable"), "{:#?}", names(&rt));
    assert!(!rt.state.app.problems().iter().any(|p| p.field == "artist"), "an optional end may stay empty");
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("shelf".into())));
    act(&mut rt, |s| s.app.picked(top.clone()));
    assert!(rt.state.app.problems().is_empty());
    submit_and_wait(&mut rt, "the album's create");
    let blue = rt.state.app.location().entity.clone().unwrap();
    // The album's Edit Form selects its shelf, an association, as it selects its artist.
    act(&mut rt, |s| s.app.gesture("AlbumClient", Gesture::Choose { action: "edit", entity: Some(blue.clone()) }));
    wait(&mut rt, "the album's edit form", |rt| shows(rt, "Select shelf (Top)") && shows(rt, "Select artist"));
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("artist".into())));
    act(&mut rt, |s| s.app.picked(artist.clone()));
    submit_and_wait(&mut rt, "the album's update");

    // C: covers added from the album's page, the album set and not changeable.
    let cover = d_kind(&rt, "Cover");
    for file in ["front.png", "back.png"] {
        wait(&mut rt, "the album's page", |rt| here(rt) == ("AlbumClient", ViewKind::Detail) && shows(rt, "Button New cover…"));
        act(&mut rt, |s| s.app.new_child("covers", cover));
        assert_eq!(here(&rt), ("CoverClient", ViewKind::Edit));
        assert!(shows(&rt, "album: Blue") && shows(&rt, "Set by the album this cover is created for.") && !shows(&rt, "Select album"), "{:#?}", names(&rt));
        act(&mut rt, |s| s.type_text("file", file));
        submit_and_wait(&mut rt, "the cover's create");
        // The cover's page links to its album.
        wait(&mut rt, "the cover's page", |rt| here(rt) == ("CoverClient", ViewKind::Detail) && shows(rt, "Button Blue"));
        act(&mut rt, |s| s.app.open("CoverClient", s.app.desc.kind_of_type("Album").unwrap(), blue.clone()));
    }
    wait(&mut rt, "both covers under the album", |rt| shows(rt, "Remove front.png") && shows(rt, "Remove back.png"));
    assert!(!shows(&rt, "Detach front.png"), "a composed child is removed, not detached");

    // Remove deletes the cover, after the confirmation that says so.
    let back = rt.state.app.client.entity(&blue).and_then(|r| crate::transport::related(&r.data, "covers")).unwrap().into_iter().find(|(_, l)| l == "back.png").unwrap().0;
    act(&mut rt, |s| s.app.remove("covers", back.clone()));
    assert!(shows(&rt, "Remove and delete back.png?") && shows(&rt, "removing it deletes it"), "{:#?}", names(&rt));
    act(&mut rt, |s| s.app.confirm_remove());
    wait(&mut rt, "the removed cover", |rt| idle(rt) && !shows(rt, "Remove back.png") && shows(rt, "Remove front.png"));
    act(&mut rt, |s| s.app.open("AlbumClient", cover, back.clone()));
    wait(&mut rt, "the deleted cover", |rt| idle(rt) && shows(rt, "The server has no such cover."));

    // The Edit Form shows the covers panel too.
    act(&mut rt, |s| s.app.gesture("AlbumClient", Gesture::Choose { action: "edit", entity: Some(blue.clone()) }));
    wait(&mut rt, "the edit form's covers", |rt| shows(rt, "Edit Blue") && shows(rt, "Remove front.png") && shows(rt, "Button New cover…"));

    // Deleting the album: the dialog counts its covers; the server deletes them with it, while
    // the shelf (association) and the artist (aggregation) stay.
    act(&mut rt, |s| s.app.new_child("covers", cover));
    act(&mut rt, |s| s.type_text("file", "inlay.png"));
    submit_and_wait(&mut rt, "the third cover");
    act(&mut rt, |s| s.app.open("CoverClient", s.app.desc.kind_of_type("Album").unwrap(), blue.clone()));
    wait(&mut rt, "two covers again", |rt| shows(rt, "Remove inlay.png") && shows(rt, "Remove front.png"));
    act(&mut rt, |s| s.app.delete());
    assert!(names(&rt).iter().any(|n| n.contains("Its 2 covers (") && n.contains("are deleted with it: the album owns them by composition")), "{:#?}", names(&rt));
    act(&mut rt, |s| s.app.confirm_delete());
    wait(&mut rt, "the album list", |rt| idle(rt) && here(rt) == ("AlbumClient", ViewKind::List) && shows(rt, "No albums on the server"));
    act(&mut rt, |s| s.app.gesture("CoverClient", Gesture::Choose { action: "list", entity: None }));
    wait(&mut rt, "no cover left", |rt| idle(rt) && shows(rt, "No covers on the server"));
    for (client, name) in [("ShelfClient", "Top"), ("ArtistClient", "Ann")] {
        act(&mut rt, |s| s.app.gesture(client, Gesture::Choose { action: "list", entity: None }));
        wait(&mut rt, name, |rt| idle(rt) && shows(rt, name));
    }
}

/// Deleting an entity whose composition has no child keeps the plain confirmation.
#[test]
fn a_delete_without_composed_children_says_nothing_about_them() {
    let authority = crate::authority(&format!("http://{}", serve_albums())).unwrap();
    let mut rt = on(State::external(albums(), &authority));
    wait(&mut rt, "the empty album list", |rt| shows(rt, "No albums on the server"));
    act(&mut rt, |s| s.app.gesture("ShelfClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("name", "Low"));
    submit_and_wait(&mut rt, "the shelf");
    let low = rt.state.app.location().entity.clone().unwrap();
    act(&mut rt, |s| s.app.gesture("AlbumClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("title", "Red"));
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("shelf".into())));
    act(&mut rt, |s| s.app.picked(low.clone()));
    submit_and_wait(&mut rt, "the album");
    wait(&mut rt, "the album's page", |rt| shows(rt, "Button New cover…"));
    act(&mut rt, |s| s.app.delete());
    assert!(shows(&rt, "Delete Red?") && !shows(&rt, "deleted with it"), "{:#?}", names(&rt));
}

/// Over HTTP against the generic CRUD with deletes that can be undone (ADR-035): Remove and Delete
/// are done at once and named with what went with them, and Undo brings all of it back. A second
/// window shows each change without looking for it.
#[test]
fn removed_and_deleted_entities_come_back_over_http() {
    let authority = crate::authority(&format!("http://{}", serve_albums_as(true))).unwrap();
    let mut rt = Runtime::new(Ui::new(State::external(albums(), &authority)), render::view, (1000.0, 1300.0), Env { system_dark: true, scale: 1.0 });
    let mut other = on(State::external(albums(), &authority));
    wait(&mut rt, "the empty album list", |rt| shows(rt, "No albums on the server"));
    wait(&mut other, "the other window's stream", |rt| rt.state.app.live && idle(rt));
    act(&mut rt, |s| s.app.gesture("ShelfClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("name", "Top"));
    submit_and_wait(&mut rt, "the shelf");
    let shelf = rt.state.app.location().entity.clone().unwrap();
    act(&mut rt, |s| s.app.gesture("AlbumClient", Gesture::Choose { action: "add", entity: None }));
    act(&mut rt, |s| s.type_text("title", "Blue"));
    act(&mut rt, |s| s.app.picking = Some(app::Pick::Field("shelf".into())));
    act(&mut rt, |s| s.app.picked(shelf));
    submit_and_wait(&mut rt, "the album");
    let blue = rt.state.app.location().entity.clone().unwrap();
    wait(&mut other, "the new album in the other window", |rt| shows(rt, "Blue"));
    let cover = d_kind(&rt, "Cover");
    for file in ["front.png", "back.png"] {
        wait(&mut rt, "the album's page", |rt| here(rt) == ("AlbumClient", ViewKind::Detail) && shows(rt, "Button New cover…"));
        act(&mut rt, |s| s.app.new_child("covers", cover));
        act(&mut rt, |s| s.type_text("file", file));
        submit_and_wait(&mut rt, "the cover");
        act(&mut rt, |s| s.app.open("CoverClient", s.app.desc.kind_of_type("Album").unwrap(), blue.clone()));
    }
    wait(&mut rt, "both covers", |rt| idle(rt) && shows(rt, "Remove front.png") && shows(rt, "Remove back.png"));

    click(&mut rt, "Remove back.png");
    wait(&mut rt, "the removed cover", |rt| shows(rt, "back.png deleted") && !shows(rt, "Remove back.png"));
    assert!(!shows(&rt, "Remove and delete"), "no question");
    click(&mut rt, "Undo");
    wait(&mut rt, "the cover back", |rt| idle(rt) && shows(rt, "Remove back.png"));

    click(&mut rt, "Delete");
    wait(&mut rt, "the album deleted", |rt| here(rt) == ("AlbumClient", ViewKind::List) && shows(rt, "No albums on the server"));
    assert!(shows(&rt, "Blue deleted"), "{:#?}", names(&rt));
    let with = node(&rt, "Blue deleted");
    assert!(with.contains("Its 2 covers (") && with.contains("went with it."), "{with}");
    wait(&mut other, "the album gone from the other window", |rt| shows(rt, "No albums on the server"));
    click(&mut rt, "Undo");
    wait(&mut rt, "the album back", |rt| idle(rt) && shows(rt, "Blue") && !shows(rt, "Blue deleted"));
    wait(&mut other, "the album back in the other window", |rt| shows(rt, "Blue"));
    act(&mut rt, |s| s.app.open("AlbumClient", s.app.desc.kind_of_type("Album").unwrap(), blue.clone()));
    wait(&mut rt, "its covers with it", |rt| idle(rt) && shows(rt, "Remove front.png") && shows(rt, "Remove back.png"));
}
