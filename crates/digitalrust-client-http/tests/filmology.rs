//! The Filmology client runtime against the real Filmology server on a local port (DUK §6;
//! Dionysus reference client §5–§6).

use axum::Router;
use digitalrust_client_core::SystemClock;
use digitalrust_client_core::controller::{Action, Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{
    Answer, Call, Invalid, OperationRef, Outcome, Refused, Transport, Unreachable,
};
use digitalrust_client_core::view::ViewKind;
use digitalrust_client_http::Http;
use digitalrust_client_runtime::{
    Client, ClientTarget, Dispatched, Ending, Keys, Location, Reachability, Status, Target,
};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure};
use std::sync::Arc;
use std::time::Duration;

const fn op(controller: &'static str, method: &'static str) -> OperationRef {
    OperationRef { controller, method }
}
const READ_MOVIE: OperationRef = op("MovieController", "read_movie");
const READ_MOVIE_DIRECTOR: OperationRef = op("MovieController", "read_movie_director");
const UPDATE_MOVIE: OperationRef = op("MovieController", "update_movie");
const LIST_MOVIE: OperationRef = op("MovieController", "list_movie");

const MOVIE_CLIENT: EntityController = EntityController {
    name: "MovieClient",
    entity_type: "Movie",
    model: &MODEL,
};

fn view(controller: &'static str, view: ViewKind) -> ClientTarget {
    ClientTarget { controller, view }
}

fn keys() -> Keys {
    let server = |operation, then| Target::Server { operation, then };
    Keys::from([
        (
            ("MovieClient", "show"),
            server(READ_MOVIE, Some(view("MovieClient", ViewKind::Detail))),
        ),
        (
            ("MovieClient", "show_director"),
            server(
                READ_MOVIE_DIRECTOR,
                Some(view("DirectorClient", ViewKind::Detail)),
            ),
        ),
        (
            ("MovieClient", "edit"),
            Target::Client(view("MovieClient", ViewKind::Edit)),
        ),
        (("MovieClient", "save"), server(UPDATE_MOVIE, None)),
        (("MovieClient", "load"), server(LIST_MOVIE, None)),
    ])
}

fn at(controller: &'static str, view: ViewKind, entity: Option<&Id>) -> Location {
    Location {
        controller,
        view,
        entity: entity.cloned(),
    }
}

/// The Filmology router from `digitalrust-axum`, served on a free local port.
async fn serve() -> (Arc<Dispatcher<MemoryStore>>, Http) {
    let dispatcher = Arc::new(filmology_app::dispatcher(MemoryStore::new(&MODEL)));
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let router: Router = digitalrust_axum::router(dispatcher.clone(), codecs, 8);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = Http::new(address).entity_field("read_movie_director", "movie");
    (dispatcher, http)
}

async fn call(http: &Http, method: &'static str, input: &[(&str, Value)]) -> Outcome {
    let input = input.iter().map(|(k, v)| (k.to_string(), v.clone()));
    let call = Call {
        operation: op("", method),
        entity: None,
        input: input.collect(),
    };
    http.call(call).await.expect("the server answers")
}

async fn create(http: &Http, method: &'static str, input: &[(&str, Value)]) -> Id {
    match call(http, method, input).await {
        Outcome::Found(Answer::Id(id)) => id,
        other => panic!("{method}: {other:?}"),
    }
}

async fn send(client: &mut Client<SystemClock>, http: &Http, dispatched: Dispatched) {
    let Dispatched::Call(id, call) = dispatched else {
        panic!("expected a call, got {dispatched:?}")
    };
    client.complete(id, http.call(call).await);
}

fn choose(action: &'static str, entity: &Id) -> Action {
    MOVIE_CLIENT
        .raise(Gesture::Choose {
            action,
            entity: Some(entity.clone()),
        })
        .unwrap()
}

#[tokio::test]
async fn browse_follow_the_director_and_keep_a_refused_draft() {
    let (_, http) = serve().await;
    let d1 = create(&http, "create_date", &[("year", Value::Int(1927))]).await;
    let p1 = create(
        &http,
        "create_director",
        &[("name", Value::text("Director One"))],
    )
    .await;
    let m1 = create(
        &http,
        "create_movie",
        &[
            ("name", Value::text("Film One")),
            ("releaseDate", Value::text(d1.as_str())),
            ("director", Value::text(p1.as_str())),
        ],
    )
    .await;

    let list = at("MovieClient", ViewKind::List, None);
    let mut c = Client::new(SystemClock, keys(), list);

    // Show the movie: the answer carries its related entities, for the object page.
    let dispatched = c.dispatch(choose("show", &m1));
    send(&mut c, &http, dispatched).await;
    let movie = at("MovieClient", ViewKind::Detail, Some(&m1));
    assert_eq!(c.current(), &movie);
    let shown = &c.entity(&m1).unwrap().data;
    assert_eq!(shown.values["name"], Value::text("Film One"));
    assert_eq!(shown.related["director"], vec![p1.clone()]);

    // ShowDirector: through `read_movie_director`, then the key opens the director.
    let dispatched = c.dispatch(choose("show_director", &m1));
    send(&mut c, &http, dispatched).await;
    assert_eq!(
        c.current(),
        &at("DirectorClient", ViewKind::Detail, Some(&p1))
    );
    let director = &c.entity(&p1).unwrap().data;
    assert_eq!(director.values["name"], Value::text("Director One"));
    assert_eq!(director.related["movies"], vec![m1.clone()]);
    assert!(c.back());

    // An edit the server refuses: the draft stays and the refused field is named.
    assert_eq!(c.dispatch(choose("edit", &m1)), Dispatched::Navigated);
    let edit = at("MovieClient", ViewKind::Edit, Some(&m1));
    let long = Value::text("an alias over twenty characters");
    c.draft_mut(&edit).insert("alias".into(), long.clone());
    // Built by hand, past the controller's early check, so the server's own check refuses it.
    let save = Action {
        controller: "MovieClient",
        name: "save",
        entity: Some(m1.clone()),
        input: c.draft(&edit).unwrap().clone(),
    };
    let dispatched = c.dispatch(save);
    send(&mut c, &http, dispatched).await;
    let Status::Ended(Ending::Refused(Refused::InvalidInput(refused))) = c.status(&edit) else {
        panic!("{:?}", c.status(&edit))
    };
    assert_eq!(
        (refused.check.as_str(), refused.field.as_deref()),
        ("restriction", Some("alias"))
    );
    assert_eq!(c.draft(&edit).unwrap()["alias"], long);

    let year = call(
        &http,
        "update_date",
        &[("id", Value::text(d1.as_str())), ("year", Value::Int(927))],
    )
    .await;
    let Outcome::Refused(Refused::InvalidInput(Invalid { check, field, .. })) = year else {
        panic!("{year:?}")
    };
    assert_eq!(
        (check.as_str(), field.as_deref()),
        ("restriction", Some("year"))
    );

    // The other endings, each kept apart.
    let gone = Id::from_text("no-such-movie");
    let unknown = call(&http, "read_movie", &[("id", Value::text(gone.as_str()))]).await;
    assert_eq!(unknown, Outcome::NotFound);
    let required = call(&http, "read_movie", &[]).await;
    assert!(
        matches!(required, Outcome::Refused(Refused::InvalidInput(Invalid { ref check, ref field, .. }))
            if check == "required" && field.as_deref() == Some("id")),
        "{required:?}"
    );
    let launch = call(&http, "launch_movie", &[]).await;
    assert_eq!(launch, Outcome::Refused(Refused::UnknownOperation));
}

#[tokio::test]
async fn the_list_loads_what_the_server_holds() {
    let (_, http) = serve().await;
    let p1 = create(
        &http,
        "create_director",
        &[("name", Value::text("Director One"))],
    )
    .await;
    let m1 = create(
        &http,
        "create_movie",
        &[
            ("name", Value::text("Film One")),
            ("director", Value::text(p1.as_str())),
        ],
    )
    .await;
    create(&http, "create_movie", &[("name", Value::text("Film Two"))]).await;

    let found = call(
        &http,
        "list_movie",
        &[("director.name", Value::text("Director One"))],
    )
    .await;
    let Outcome::Found(Answer::Many(records)) = found else {
        panic!("{found:?}")
    };
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, m1);
    assert_eq!(records[0].related["director"], vec![p1]);
    let none = call(
        &http,
        "list_movie",
        &[("name", Value::text("No Such Film"))],
    )
    .await;
    assert_eq!(none, Outcome::Found(Answer::Many(vec![])));

    let list = at("MovieClient", ViewKind::List, None);
    let mut c = Client::new(SystemClock, keys(), list.clone());
    let load = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "load",
            entity: None,
        })
        .unwrap();
    let dispatched = c.dispatch(load);
    send(&mut c, &http, dispatched).await;
    assert_eq!(c.list(&list).unwrap().data.len(), 2);
    assert_eq!(
        c.entity(&m1).unwrap().data.values["name"],
        Value::text("Film One")
    );
}

#[tokio::test]
async fn an_unavailable_store_is_a_failure_not_an_empty_list() {
    let (dispatcher, http) = serve().await;
    let m1 = create(&http, "create_movie", &[("name", Value::text("Film One"))]).await;
    dispatcher.store().fail_with(Some(StorageFailure::Failed));
    assert_eq!(call(&http, "list_movie", &[]).await, Outcome::Failed);

    let list = at("MovieClient", ViewKind::List, None);
    let mut c = Client::new(SystemClock, keys(), list.clone());
    let load = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "load",
            entity: None,
        })
        .unwrap();
    let dispatched = c.dispatch(load);
    send(&mut c, &http, dispatched).await;
    assert_eq!(c.status(&list), Status::Ended(&Ending::Failed));
    assert!(c.list(&list).is_none());
    assert!(c.entity(&m1).is_none());
    assert_eq!(c.reachability(), Reachability::Reachable);
}

#[tokio::test]
async fn no_server_and_no_answer_in_time_are_unreachable() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = closed.local_addr().unwrap().to_string();
    drop(closed);
    let edit = at("MovieClient", ViewKind::Edit, None);
    let mut c = Client::new(SystemClock, keys(), edit.clone());
    let save = MOVIE_CLIENT
        .raise(Gesture::Submit {
            action: "save",
            entity: Some(Id::from_text("M1")),
            draft: Fields::from([("runtime".into(), Value::Int(95))]),
        })
        .unwrap();
    let dispatched = c.dispatch(save);
    send(&mut c, &Http::new(address), dispatched).await;
    assert!(matches!(c.reachability(), Reachability::Unreachable { .. }));
    assert!(
        matches!(c.status(&edit), Status::Pending(_)),
        "kept, never retried"
    );

    // Accepts the connection, never answers.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let http =
        Http::new(silent.local_addr().unwrap().to_string()).timeout(Duration::from_millis(200));
    let call = Call {
        operation: READ_MOVIE,
        entity: Some(Id::from_text("M1")),
        input: Fields::new(),
    };
    assert_eq!(http.call(call).await, Err(Unreachable));
}

/// Through the component router the caller header reaches the access filter (Aphrodites 2.13).
#[tokio::test]
async fn the_caller_is_proven_and_a_forbidden_call_is_not_allowed() {
    use digitalrust_core::manifest::{Level, Manifest, Needs};
    use digitalrust_runtime::components::ComponentManager;
    use digitalrust_runtime::iam::{AccessFilter, Caller};

    let dispatcher = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let manifest = Manifest {
        id: "filmology".into(),
        name: "Filmology".into(),
        version: "1".into(),
        needs: Needs {
            specification: "3.0".into(),
            level: Level::C,
        },
        operations: dispatcher.operations().map(|o| o.name.clone()).collect(),
        binding: None,
    };
    let manager = Arc::new(ComponentManager::default());
    manager.install(manifest, Arc::new(dispatcher)).unwrap();
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let callers = digitalrust_axum::Callers::default()
        .with("token-Reader", "Reader")
        .with("token-Editor", "Editor");
    let router: Router =
        digitalrust_axum::components(manager.clone(), codecs, 8).layer(axum::Extension(callers));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let as_caller = |who| {
        Http::new(address.clone())
            .component("filmology")
            .token(format!("token-{who}"))
    };

    assert_eq!(
        as_caller("Reader").unrestricted("filmology").await,
        Ok(true)
    );
    manager.set_access(AccessFilter::new().grant(
        Caller::named("Editor"),
        "filmology",
        "create_date",
    ));
    assert_eq!(
        as_caller("Reader").unrestricted("filmology").await,
        Ok(false)
    );
    let year = [("year", Value::Int(1927))];
    assert_eq!(
        call(&as_caller("Reader"), "create_date", &year).await,
        Outcome::Refused(Refused::NotAllowed)
    );
    assert!(matches!(
        call(&as_caller("Editor"), "create_date", &year).await,
        Outcome::Found(Answer::Id(_))
    ));
    // The name is not the credential: a token that is not configured is not allowed.
    let unproven = Http::new(address.clone())
        .component("filmology")
        .token("Editor");
    assert_eq!(
        call(&unproven, "create_date", &year).await,
        Outcome::Refused(Refused::NotAllowed)
    );
}
