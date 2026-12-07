//! Filmology over HTTP: the endings of scenario steps 2 and 14 and reviewer checks 3 and 4,
//! read from the answers on the network (1.22), and the service description (1.21).

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

fn service(limit: usize) -> (Arc<Dispatcher<MemoryStore>>, Router) {
    let dispatcher = Arc::new(filmology_app::dispatcher(MemoryStore::new(&MODEL)));
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let router = digitalrust_axum::router(dispatcher.clone(), codecs, limit);
    (dispatcher, router)
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn call(router: &Router, operation: &str, input: Value) -> (StatusCode, Value) {
    let request = Request::post(format!("/operations/{operation}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(input.to_string()))
        .unwrap();
    send(router, request).await
}

#[tokio::test]
async fn step_2_is_refused_as_invalid_input() {
    let (_, router) = service(8);
    let (status, body) = call(&router, "create_date", json!({"year": 927})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["ending"], "refused");
    assert_eq!(body["reason"], "invalid_input");
}

#[tokio::test]
async fn step_14_not_found_is_a_result() {
    let (_, router) = service(8);
    let (status, body) = call(&router, "create_movie", json!({"name": "Film One"})).await;
    assert_eq!(status, StatusCode::OK);
    let m1 = body["value"].clone();
    let (status, _) = call(&router, "delete_movie", json!({"id": m1})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(&router, "read_movie", json!({"id": m1})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"ending": "result", "outcome": "not_found"}));
}

/// Reviewer check 3 over the network; the failure answer holds no stored data and no detail (1.14).
#[tokio::test]
async fn an_unavailable_store_is_a_failure_with_nothing_in_it() {
    let (dispatcher, router) = service(8);
    let (_, body) = call(&router, "create_date", json!({"year": 1927})).await;
    let d1 = body["value"].clone();
    let (status, body) = call(&router, "read_date", json!({"id": d1})).await;
    assert_eq!(
        (status, &body["value"]["values"]["year"]),
        (StatusCode::OK, &json!(1927))
    );

    dispatcher.store().fail_with(Some(StorageFailure::Failed));
    let (status, body) = call(&router, "read_date", json!({"id": d1})).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, json!({"ending": "failure"}));
}

/// Reviewer check 4 over the network.
#[tokio::test]
async fn input_of_the_wrong_type_is_refused_and_nothing_is_stored() {
    let (dispatcher, router) = service(8);
    let (status, body) = call(&router, "create_date", json!({"year": "1927"})).await;
    assert_eq!(
        (status, &body["reason"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("invalid_input"))
    );
    let stored = dispatcher.store().transaction(|g| Ok(g.entities().count()));
    assert_eq!(stored.await, Ok(0));
}

#[tokio::test]
async fn unknown_operations_and_media_types_are_refused_apart() {
    let (_, router) = service(8);
    let (status, body) = call(&router, "launch_movie", json!({})).await;
    assert_eq!(
        (status, &body["reason"]),
        (StatusCode::NOT_FOUND, &json!("unknown_operation"))
    );

    let request = Request::post("/operations/create_date")
        .header(header::CONTENT_TYPE, "application/xml")
        .body(Body::from("<year>1927</year>"))
        .unwrap();
    let (status, body) = send(&router, request).await;
    assert_eq!(
        (status, &body["reason"]),
        (StatusCode::UNSUPPORTED_MEDIA_TYPE, &json!("invalid_input"))
    );
}

#[tokio::test]
async fn step_17_over_http() {
    let (_, router) = service(8);
    let (_, body) = call(&router, "create_director", json!({"name": "Director One"})).await;
    let p1 = body["value"].clone();
    let (_, body) = call(
        &router,
        "create_movie",
        json!({"name": "Film Two", "director": p1}),
    )
    .await;
    let (status, body) = call(
        &router,
        "read_movie_director",
        json!({"movie": body["value"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["value"]["id"], p1);
    assert_eq!(body["value"]["values"]["name"], "Director One");
}

#[tokio::test]
async fn excess_requests_are_turned_away_as_unavailable() {
    let (_, router) = service(0);
    let (status, _) = call(&router, "create_date", json!({})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn the_description_lists_every_operation_with_its_types() {
    let (dispatcher, router) = service(8);
    let (status, description) = send(
        &router,
        Request::get("/openapi.json").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(description["openapi"], "3.1.0");
    let paths = description["paths"].as_object().unwrap();
    assert_eq!(paths.len(), dispatcher.operations().count());
    for op in dispatcher.operations() {
        assert!(
            paths.contains_key(&format!("/operations/{}", op.name)),
            "{}",
            op.name
        );
    }
    let schema = |op: &str| {
        description["paths"][format!("/operations/{op}")]["post"]["requestBody"]["content"]["application/json"]["schema"].clone()
    };
    assert_eq!(
        schema("create_date")["properties"]["year"]["type"],
        "integer"
    );
    assert_eq!(schema("read_movie")["required"], json!(["id"]));
    assert_eq!(
        schema("create_movie")["properties"]["primaryPoster.fileName"]["type"],
        "string"
    );
    assert!(
        schema("update_movie")["properties"]
            .get("directorName")
            .is_none()
    );
}

/// With a `Callers` layer, `/operations` and `/events` take only a caller its token names; without
/// one they take every request.
#[tokio::test]
async fn a_callers_layer_makes_operations_and_events_need_a_named_caller() {
    use digitalrust_core::event::Event;
    let event =
        digitalrust_codecs::events::to_cloudevent(&Event::new("a", "b", Default::default()));
    let (_, operations) = service(8);
    let app = |layered: bool| {
        let app = operations
            .clone()
            .merge(digitalrust_axum::events(Arc::new(|_: &Event| Ok(true))));
        match layered {
            true => app.layer(axum::Extension(
                digitalrust_axum::Callers::default().with("s3cret", "alice"),
            )),
            false => app,
        }
    };
    let post = |path: &str, body: &str, credential: Option<&str>| {
        let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
        if let Some(credential) = credential {
            request = request.header(header::AUTHORIZATION, credential);
        }
        request.body(Body::from(body.to_owned())).unwrap()
    };
    for (path, body) in [
        ("/operations/create_movie", "{}"),
        ("/events", event.as_str()),
    ] {
        for (layered, credential, expected) in [
            (true, None, StatusCode::FORBIDDEN),
            (true, Some("Bearer alice"), StatusCode::FORBIDDEN),
            (true, Some("Bearer s3cret"), StatusCode::OK),
            (false, None, StatusCode::OK),
        ] {
            let (status, _) = send(&app(layered), post(path, body, credential)).await;
            assert_eq!(status, expected, "{path} {layered} {credential:?}");
        }
    }
}
