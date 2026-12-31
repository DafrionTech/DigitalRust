//! What a server tells its clients, over a real connection (ADR-035).

use axum::{Extension, Router};
use digitalrust_axum::Callers;
use digitalrust_client_core::transport::{Answer, Call, OperationRef, Outcome, Transport};
use digitalrust_client_http::{Http, NotTold, Update, Updates};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_core::concept::Value;
use digitalrust_core::manifest::{Level, Manifest, Needs};
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::iam::{AccessFilter, Caller};
use digitalrust_runtime::persistence::MemoryStore;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

const FILMS: &str = "filmology";

struct Server {
    films: Arc<Dispatcher<MemoryStore>>,
    manager: Arc<ComponentManager>,
    address: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    stopped: tokio::task::JoinHandle<()>,
}

fn manifest(films: &Dispatcher<MemoryStore>) -> Manifest {
    Manifest {
        id: FILMS.into(),
        name: "Filmology".into(),
        version: "1".into(),
        needs: Needs {
            specification: "3.0".into(),
            level: Level::C,
        },
        operations: films.operations().map(|o| o.name.clone()).collect(),
        binding: None,
    }
}

/// Filmology on a free local port, with `streams` places for clients.
async fn serve(streams: usize) -> Server {
    let films = Arc::new(filmology_app::undoable_dispatcher(MemoryStore::new(&MODEL)));
    let manager = Arc::new(ComponentManager::default());
    manager.on_warning(|_| {});
    manager.install(manifest(&films), films.clone()).unwrap();
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let callers = Callers::default()
        .with("editor-token", "Editor")
        .with("reader-token", "Reader");
    let router: Router = digitalrust_axum::components(manager.clone(), codecs, 8)
        .merge(digitalrust_axum::updates(manager.clone(), streams))
        .layer(Extension(callers));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (stop, signal) = tokio::sync::oneshot::channel::<()>();
    let ending = manager.clone();
    let stopped = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                signal.await.ok();
                ending.end_watches();
            })
            .await
            .unwrap();
    });
    Server {
        films,
        manager,
        address,
        stop: Some(stop),
        stopped,
    }
}

impl Server {
    fn http(&self) -> Http {
        Http::new(self.address.clone()).component(FILMS)
    }

    /// Editor may do everything; Reader may list and read movies.
    fn restrict(&self, reader: &[&str]) {
        let mut access = AccessFilter::new();
        for op in self.films.operations() {
            access = access.grant(Caller::named("Editor"), FILMS, op.name.clone());
        }
        for op in reader {
            access = access.grant(Caller::named("Reader"), FILMS, *op);
        }
        self.manager.set_access(access);
    }
}

async fn call(http: &Http, method: &'static str, input: &[(&str, &str)]) -> Outcome {
    let input = input
        .iter()
        .map(|(k, v)| (k.to_string(), Value::text(*v)))
        .collect();
    let operation = OperationRef {
        controller: "",
        method,
    };
    let call = Call {
        operation,
        entity: None,
        input,
    };
    http.call(call).await.expect("the server answers")
}

async fn create(http: &Http, method: &'static str) -> String {
    match call(http, method, &[]).await {
        Outcome::Found(Answer::Id(id)) => id.as_str().to_owned(),
        other => panic!("{method}: {other:?}"),
    }
}

async fn next(updates: &mut Updates) -> Option<Update> {
    let next = timeout(Duration::from_secs(5), updates.next());
    next.await.expect("an update, or the end, in time")
}

/// The type and identifier of the next change.
async fn change(updates: &mut Updates) -> (String, String, bool) {
    match next(updates).await {
        Some(Update::Changed {
            id,
            entity_type,
            deleted,
            source,
            ..
        }) => {
            assert_eq!(source, FILMS);
            (entity_type, id, deleted)
        }
        other => panic!("expected a change: {other:?}"),
    }
}

#[tokio::test]
async fn each_caller_is_told_what_it_may_do() {
    let server = serve(4).await;
    let all = server.http().permissions().await.unwrap().operations;
    assert_eq!(all.len(), server.films.operations().count());

    server.restrict(&["read_movie", "list_movie"]);
    let of = async |token: &str| server.http().token(token).permissions().await;
    assert_eq!(of("editor-token").await.unwrap().operations, all);
    let reader = of("reader-token").await.unwrap().operations;
    assert_eq!(Vec::from_iter(reader), ["list_movie", "read_movie"]);
    assert_eq!(of("nobody").await, Err(NotTold::NotAllowed));
    let anonymous = server.http().permissions().await.unwrap();
    assert!(anonymous.operations.is_empty());

    let elsewhere = Http::new(server.address.clone()).component("nothing");
    assert_eq!(elsewhere.permissions().await, Err(NotTold::Unsupported));
    let nowhere = Http::new("127.0.0.1:1").component(FILMS);
    assert_eq!(nowhere.permissions().await, Err(NotTold::Unreachable));
}

#[tokio::test]
async fn a_client_learns_the_changes_it_may_read_and_no_others() {
    let server = serve(4).await;
    server.restrict(&["read_movie", "list_movie"]);
    let editor = server.http().token("editor-token");
    let reader = server.http().token("reader-token");
    let mut read = reader.updates().await.unwrap();
    let mut edited = editor.updates().await.unwrap();

    let actor = create(&editor, "create_actor").await;
    assert_eq!(change(&mut edited).await, ("Actor".into(), actor, false));
    let movie = create(&editor, "create_movie").await;
    // Not the actor, and none of the date, director and poster made with the movie.
    assert_eq!(
        change(&mut read).await,
        ("Movie".into(), movie.clone(), false)
    );
    call(&editor, "delete_movie", &[("id", &movie)]).await;
    assert_eq!(
        change(&mut read).await,
        ("Movie".into(), movie.clone(), true)
    );
    call(&editor, "undelete_movie", &[("id", &movie)]).await;
    assert_eq!(
        change(&mut read).await,
        ("Movie".into(), movie.clone(), false)
    );

    // A changed permission is told, and holds from then on.
    server.restrict(&["read_actor"]);
    assert_eq!(next(&mut read).await, Some(Update::Permissions));
    call(&editor, "delete_movie", &[("id", &movie)]).await;
    let actor = create(&editor, "create_actor").await;
    assert_eq!(change(&mut read).await, ("Actor".into(), actor, false));

    let refused = |r: Result<Updates, NotTold>| r.err();
    assert_eq!(
        refused(server.http().updates().await),
        Some(NotTold::NotAllowed)
    );
    let stranger = server.http().token("nobody");
    assert_eq!(refused(stranger.updates().await), Some(NotTold::NotAllowed));
}

#[tokio::test]
async fn streams_are_counted_and_end_with_the_component() {
    let server = serve(1).await;
    let mut first = server.http().updates().await.unwrap();
    let full = server.http().updates().await.err();
    assert_eq!(full, Some(NotTold::Unreachable), "try again later");

    server.manager.remove(FILMS);
    assert_eq!(next(&mut first).await, None);
    drop(first);
    assert_eq!(
        server.http().updates().await.err(),
        Some(NotTold::Unsupported)
    );
    let films = server.films.clone();
    server.manager.install(manifest(&films), films).unwrap();
    // Its place is free again once the connection has gone.
    let again = async {
        loop {
            match server.http().updates().await {
                Ok(updates) => return updates,
                Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        }
    };
    timeout(Duration::from_secs(5), again).await.unwrap();
}

#[tokio::test]
async fn an_open_stream_does_not_hold_up_a_shutdown() {
    let mut server = serve(1).await;
    let mut updates = server.http().updates().await.unwrap();
    server.stop.take().unwrap().send(()).unwrap();
    assert_eq!(next(&mut updates).await, None);
    let stopped = timeout(Duration::from_secs(5), server.stopped).await;
    stopped.expect("the server stops").unwrap();
}

#[tokio::test]
async fn the_stream_is_described() {
    let server = serve(1).await;
    let path = |component: &str| format!("/components/{component}/asyncapi.json");
    let (status, body) = get(&server.address, &path(FILMS)).await;
    assert_eq!(status, 200);
    let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
    let channel = &doc["channels"]["updates"];
    assert_eq!(channel["address"], "/components/filmology/events");
    for name in ["entity_changed", "permissions_changed"] {
        let message = channel["messages"][name]["$ref"].as_str().unwrap();
        let message = doc.pointer(message.trim_start_matches('#')).unwrap();
        assert_eq!(message["payload"]["properties"]["type"]["const"], name);
    }
    assert_eq!(get(&server.address, &path("nothing")).await.0, 404);
}

/// One plain request on a connection of its own.
async fn get(address: &str, path: &str) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, body.to_owned())
}

/// A client that takes nothing is disconnected; the server keeps no growing queue for it.
#[tokio::test]
async fn a_client_too_far_behind_is_disconnected() {
    let server = serve(1).await;
    let mut updates = server.http().updates().await.unwrap();
    // One request, and more changes than wait for a client.
    use digitalrust_runtime::watch::{Change, Observers, What};
    struct Busy(std::sync::Mutex<Option<Observers>>);
    impl digitalrust_runtime::components::Component for Busy {
        fn operations(&self) -> Vec<digitalrust_core::operation::Operation> {
            vec![digitalrust_core::operation::Operation {
                name: "read_movie".into(),
                input: vec![],
                output: digitalrust_core::operation::OutputType::Entity("Movie"),
            }]
        }
        fn serve<'a>(
            &'a self,
            _: &'a str,
            _: digitalrust_core::operation::Input,
        ) -> std::pin::Pin<Box<dyn Future<Output = digitalrust_core::operation::Ending> + Send + 'a>>
        {
            Box::pin(async { digitalrust_core::operation::Ending::Failure })
        }
        fn observe(&self, observers: Observers) {
            *self.0.lock().unwrap() = Some(observers);
        }
    }
    let busy = Arc::new(Busy(Default::default()));
    server.manager.remove(FILMS);
    assert_eq!(next(&mut updates).await, None);
    let manifest = Manifest {
        operations: vec!["read_movie".into()],
        ..manifest(&server.films)
    };
    server.manager.install(manifest, busy.clone()).unwrap();
    drop(updates);
    let mut updates = loop {
        match server.http().updates().await {
            Ok(updates) => break updates,
            Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
        }
    };
    let many = (0..1000).map(|_| Change {
        id: digitalrust_core::id::Id::generate(),
        types: vec!["Movie"],
        what: What::Updated,
    });
    busy.0
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .tell(many.collect());
    let mut got = 0;
    while next(&mut updates).await.is_some() {
        got += 1;
    }
    assert_eq!(got, 256, "what waited, then the end");
}
