//! `HttpNetwork` and `CloudEventsHttp` against a mock receiver: endings, refusals and the bearer token.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use digitalrust_core::operation::{Ending, Refused};
use digitalrust_host::remote::{CloudEventsHttp, HttpNetwork};
use digitalrust_runtime::events::{Event, Network as _};
use digitalrust_runtime::network::{Call, Network as _, Unreachable};
use std::sync::{Arc, Mutex};

/// The status `/events` answers with, and the `Authorization` header of the last request.
#[derive(Default)]
struct Receiver {
    events_status: u16,
    authorization: Option<String>,
}

type Mock = Arc<Mutex<Receiver>>;

fn note(mock: &Mock, headers: &HeaderMap) {
    mock.lock().unwrap().authorization = headers
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_owned());
}

/// Like digitalrust-axum: an installed component refuses an unknown operation as 404 with an
/// ending; a component that is not installed is 404 with no body.
async fn operation(
    State(mock): State<Mock>,
    Path((component, _)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    note(&mock, &headers);
    if component != "installed" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let refusal =
        r#"{"ending":"refused","reason":"unknown_operation","message":"no operation `x`"}"#;
    (StatusCode::NOT_FOUND, refusal).into_response()
}

async fn events(State(mock): State<Mock>, headers: HeaderMap) -> StatusCode {
    note(&mock, &headers);
    StatusCode::from_u16(mock.lock().unwrap().events_status).unwrap()
}

async fn mock() -> (Mock, String) {
    let mock = Mock::default();
    let app = Router::new()
        .route(
            "/components/{component}/operations/{operation}",
            post(operation),
        )
        .route("/events", post(events))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let authority = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, app).await });
    (mock, authority)
}

fn call(component: &str) -> Call {
    Call {
        decorator: "http".into(),
        component: component.into(),
        operation: "x".into(),
        input: Default::default(),
    }
}

#[tokio::test]
async fn a_404_with_a_refusal_is_that_refusal_and_without_a_body_is_unreachable() {
    let (_, authority) = mock().await;
    let network = HttpNetwork::new(authority);
    assert_eq!(
        network.call(call("installed")).await,
        Ok(Ending::Refused(Refused::UnknownOperation(
            "no operation `x`".into()
        )))
    );
    assert_eq!(network.call(call("absent")).await, Err(Unreachable));
}

#[tokio::test]
async fn an_event_refused_for_good_is_acknowledged_with_a_warning_and_others_are_resent() {
    let (mock, authority) = mock().await;
    let warned = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = warned.clone();
    let http =
        CloudEventsHttp::new(authority).on_warning(move |w| sink.lock().unwrap().push(w.into()));
    let event = Event::new("urn:a", "date.created", Default::default());
    for (status, acknowledged) in [
        (202, true),
        (400, true),
        (413, true),
        (408, false),
        (429, false),
        (503, false),
        (401, false),
        (403, false),
    ] {
        mock.lock().unwrap().events_status = status;
        assert_eq!(http.send(&event).await, acknowledged, "{status}");
    }
    let warned = warned.lock().unwrap();
    assert_eq!(warned.len(), 4, "{warned:?}");
    assert!(warned[0].contains("400"));
    assert!(warned[3].contains("403") && warned[3].contains("waits"));
}

#[tokio::test]
async fn a_token_is_sent_as_a_bearer_and_none_without_one() {
    let (mock, authority) = mock().await;
    let authorization = || mock.lock().unwrap().authorization.clone();
    mock.lock().unwrap().events_status = 202;
    let event = Event::new("urn:a", "date.created", Default::default());

    assert!(CloudEventsHttp::new(&authority).send(&event).await);
    assert_eq!(authorization(), None);
    assert!(
        CloudEventsHttp::new(&authority)
            .with_token("s3cret")
            .send(&event)
            .await
    );
    assert_eq!(authorization().as_deref(), Some("Bearer s3cret"));

    let _ = HttpNetwork::new(&authority).call(call("absent")).await;
    assert_eq!(authorization(), None);
    let _ = HttpNetwork::new(&authority)
        .with_token("s3cret")
        .call(call("absent"))
        .await;
    assert_eq!(authorization().as_deref(), Some("Bearer s3cret"));
}
