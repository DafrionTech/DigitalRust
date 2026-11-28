//! The whole Filmology scenario, steps 1–20, through the HTTP service with its rules (reference §6).

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

struct Service(Router);

impl Service {
    fn new() -> Self {
        let dispatcher = Arc::new(filmology_app::dispatcher(MemoryStore::new(&MODEL)));
        let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
        Self(digitalrust_axum::router(dispatcher, codecs, 8))
    }

    async fn call(&self, operation: &str, input: Value) -> (StatusCode, Value) {
        let request = Request::post(format!("/operations/{operation}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(input.to_string()))
            .unwrap();
        let response = self.0.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A call that must end in a result; returns its value.
    async fn ok(&self, step: u32, operation: &str, input: Value) -> Value {
        let (status, body) = self.call(operation, input).await;
        assert_eq!(status, StatusCode::OK, "step {step}: {body}");
        assert_eq!(body["outcome"], "ok", "step {step}: {body}");
        body["value"].clone()
    }

    async fn refused(&self, step: u32, operation: &str, input: Value) {
        let (status, body) = self.call(operation, input).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "step {step}: {body}"
        );
        assert_eq!(body["reason"], "invalid_input", "step {step}");
    }
}

fn ids(view: &Value, role: &str) -> Vec<Value> {
    let mut ids = view["related"][role]
        .as_array()
        .cloned()
        .unwrap_or_default();
    ids.sort_by_key(|v| v.to_string());
    ids
}

fn sorted(mut ids: Vec<Value>) -> Vec<Value> {
    ids.sort_by_key(|v| v.to_string());
    ids
}

#[tokio::test]
async fn filmology_steps_1_to_20_over_http() {
    let s = Service::new();

    // 1–2
    let d1 = s.ok(1, "create_date", json!({"year": 1927})).await;
    s.refused(2, "create_date", json!({"year": 927})).await;

    // 3
    let p1 = s
        .ok(3, "create_director", json!({"name": "Director One"}))
        .await;

    // 4: the silent-era rule colours the movie; its poster is owned by it.
    let m1 = s
        .ok(4, "create_movie", json!({"name": "Film One", "color": "", "primaryPoster.fileName": "film-one.png", "releaseDate": d1, "director": p1}))
        .await;
    let movie = s.ok(4, "read_movie", json!({"id": m1})).await;
    assert_eq!(movie["values"]["color"], "black and white", "step 4");
    let po1 = ids(&movie, "primaryPoster").remove(0);

    // 5: defaults, and a delete that keeps the aggregated ones.
    let x = s.ok(5, "create_movie", json!({"name": "Film X"})).await;
    let film_x = s.ok(5, "read_movie", json!({"id": x})).await;
    let (x_date, x_director) = (
        ids(&film_x, "releaseDate").remove(0),
        ids(&film_x, "director").remove(0),
    );
    s.ok(5, "delete_movie", json!({"id": x})).await;
    let (_, gone) = s.call("read_movie", json!({"id": x})).await;
    assert_eq!(gone["outcome"], "not_found", "step 5");
    s.ok(5, "read_date", json!({"id": x_date})).await;
    s.ok(5, "read_director", json!({"id": x_director})).await;

    // 6
    let a1 = s.ok(6, "create_actor", json!({"name": "Actor One"})).await;
    s.ok(6, "add_cast", json!({"movie": m1, "actor": a1})).await;
    let actor = s.ok(6, "read_actor", json!({"id": a1})).await;
    assert_eq!(ids(&actor, "appearsIn"), vec![m1.clone()], "step 6");

    // 7: a given colour stays.
    let d2 = s.ok(7, "create_date", json!({"year": 1984})).await;
    let m2 = s
        .ok(
            7,
            "create_movie",
            json!({"name": "Film Two", "color": "color", "releaseDate": d2, "director": p1}),
        )
        .await;
    let movie = s.ok(7, "read_movie", json!({"id": m2})).await;
    assert_eq!(movie["values"]["color"], "color", "step 7");

    // 8
    let director = s.ok(8, "read_director", json!({"id": p1})).await;
    assert_eq!(
        ids(&director, "movies"),
        sorted(vec![m1.clone(), m2.clone()]),
        "step 8"
    );

    // 9
    s.refused(9, "delete_director", json!({"id": p1})).await;
    s.ok(9, "read_director", json!({"id": p1})).await;

    // 10
    s.ok(10, "set_premiere_date", json!({"movie": m2, "date": d1}))
        .await;
    let date = s.ok(10, "read_date", json!({"id": d1})).await;
    assert_eq!(ids(&date, "released"), vec![m1.clone()], "step 10");
    assert_eq!(ids(&date, "premiered"), vec![m2.clone()], "step 10");

    // 11: the new release date is before 1930, but the colour is not empty.
    s.ok(11, "update_movie", json!({"id": m2, "releaseDate": d1}))
        .await;
    let date = s.ok(11, "read_date", json!({"id": d1})).await;
    assert_eq!(
        ids(&date, "released"),
        sorted(vec![m1.clone(), m2.clone()]),
        "step 11"
    );
    let movie = s.ok(11, "read_movie", json!({"id": m2})).await;
    assert_eq!(movie["values"]["color"], "color", "step 11");

    // 12: no operation detaches an owned poster; trying through update is refused.
    s.refused(12, "update_movie", json!({"id": m1, "primaryPoster": po1}))
        .await;

    // 13
    s.ok(13, "delete_movie", json!({"id": m1})).await;
    let actor = s.ok(13, "read_actor", json!({"id": a1})).await;
    assert!(ids(&actor, "appearsIn").is_empty(), "step 13");
    s.ok(13, "read_date", json!({"id": d1})).await;

    // 14
    let (status, body) = s.call("read_movie", json!({"id": m1})).await;
    assert_eq!(
        (status, body["outcome"].clone()),
        (StatusCode::OK, json!("not_found")),
        "step 14"
    );

    // 15–16
    let movie = s.ok(15, "read_movie", json!({"id": m2})).await;
    assert_eq!(movie["values"]["directorName"], "Director One", "step 15");
    s.refused(
        16,
        "update_movie",
        json!({"id": m2, "directorName": "Someone Else"}),
    )
    .await;
    assert_eq!(
        s.ok(16, "read_movie", json!({"id": m2})).await,
        movie,
        "step 16"
    );

    // 17: MovieController raises read_director; the action key runs CatalogueController's method.
    let shown = s.ok(17, "read_movie_director", json!({"movie": m2})).await;
    assert_eq!(
        shown,
        s.ok(17, "read_director", json!({"id": p1})).await,
        "step 17"
    );

    // 18: both changes of the short-film rule are kept.
    s.ok(18, "update_movie", json!({"id": m2, "runtime": 30}))
        .await;
    let movie = s.ok(18, "read_movie", json!({"id": m2})).await;
    assert_eq!(movie["values"]["description"], "short film", "step 18");
    assert_eq!(movie["values"]["alias"], "Film Two (short)", "step 18");

    // 19
    let m3 = s
        .ok(19, "create_movie", json!({"name": "The Longest Film Name", "description": "", "alias": "", "releaseDate": d2, "director": p1}))
        .await;

    // 20: the alias would have 29 characters, so neither rule change is kept,
    // and DigitalRust also rolls back the runtime change that triggered the rule.
    let before = s.ok(20, "read_movie", json!({"id": m3})).await;
    s.refused(20, "update_movie", json!({"id": m3, "runtime": 30}))
        .await;
    let after = s.ok(20, "read_movie", json!({"id": m3})).await;
    assert_eq!(after, before, "step 20");
    assert_eq!(after["values"]["alias"], "", "step 20");
}

/// `list_movie` finds by a value, a related identifier and a related value (1.8); a failing store
/// is a failure, never an empty list (1.10).
#[tokio::test]
async fn list_and_find_movies_over_http() {
    let dispatcher = Arc::new(filmology_app::dispatcher(MemoryStore::new(&MODEL)));
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let s = Service(digitalrust_axum::router(dispatcher.clone(), codecs, 8));
    let p1 = s
        .ok(0, "create_director", json!({"name": "Director One"}))
        .await;
    let p2 = s
        .ok(0, "create_director", json!({"name": "Director Two"}))
        .await;
    let m1 = s
        .ok(
            0,
            "create_movie",
            json!({"name": "Film One", "director": p1}),
        )
        .await;
    let m2 = s
        .ok(
            0,
            "create_movie",
            json!({"name": "Film Two", "director": p2}),
        )
        .await;

    let mut all = s
        .ok(0, "list_movie", json!({}))
        .await
        .as_array()
        .unwrap()
        .clone();
    all.sort_by_key(|v| v["id"].to_string());
    let mut read = vec![
        s.ok(0, "read_movie", json!({"id": m1})).await,
        s.ok(0, "read_movie", json!({"id": m2})).await,
    ];
    read.sort_by_key(|v| v["id"].to_string());
    assert_eq!(all, read, "the same shape as a single read");

    for (input, expected) in [
        (json!({"name": "Film One"}), vec![m1.clone()]),
        (json!({"director": p2}), vec![m2.clone()]),
        (json!({"director.name": "Director One"}), vec![m1.clone()]),
        (json!({"name": "Film One", "director": p2}), vec![]),
    ] {
        let listed = s.ok(0, "list_movie", input.clone()).await;
        let ids: Vec<Value> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].clone())
            .collect();
        assert_eq!(ids, expected, "{input}");
    }
    let (status, empty) = s.call("list_movie", json!({"name": "No Such Film"})).await;
    assert_eq!(
        (status, empty),
        (
            StatusCode::OK,
            json!({"ending": "result", "outcome": "ok", "value": []})
        )
    );
    s.refused(0, "list_movie", json!({"director": 1})).await;

    let description = digitalrust_axum::description(dispatcher.operations());
    let ok = &description["paths"]["/operations/list_movie"]["post"]["responses"]["200"];
    let value = &ok["content"]["application/json"]["schema"]["properties"]["value"];
    assert_eq!(value["type"], "array");

    dispatcher.store().fail_with(Some(StorageFailure::Failed));
    let (status, failed) = s.call("list_movie", json!({})).await;
    assert_eq!(
        (status, failed),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ending": "failure"})
        )
    );
}
