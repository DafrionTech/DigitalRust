//! The lookup adapter reads the real HTTP response body and retry header.
use axum::{
    Router,
    body::Bytes,
    http::{StatusCode, header},
    routing::post,
};
use digitalrust_client_core::transport::{Answer, Call, OperationRef, Outcome};
use digitalrust_client_http::{Http, LookupOutcome};
use digitalrust_core::concept::Value;
use serde_json::{Value as JsonValue, json};

async fn inquiry(body: Bytes) -> (StatusCode, [(header::HeaderName, &'static str); 1], String) {
    let input: JsonValue = serde_json::from_slice(&body).unwrap();
    let (status, body) = match input["key"].as_str() {
        Some("found") => (
            StatusCode::OK,
            json!({"ending":"result","outcome":"ok","value":{"id":"1","type":"Item","values":{"name":"A"},"related":{}}}),
        ),
        Some("missing") => (
            StatusCode::NOT_FOUND,
            json!({"ending":"result","outcome":"not_found"}),
        ),
        Some("busy") => (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"ending":"failure","outcome":"contention"}),
        ),
        Some("forbidden") => (
            StatusCode::FORBIDDEN,
            json!({"ending":"refused","reason":"not_allowed"}),
        ),
        Some("invalid") => (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"ending":"refused","reason":"invalid_input","check":"required","field":"key","message":"Enter a key"}),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"ending":"failure"}),
        ),
    };
    (status, [(header::RETRY_AFTER, "7")], body.to_string())
}

#[tokio::test]
async fn lookup_uses_component_operation_and_preserves_endings() {
    let app = Router::new().route("/components/sample/operations/inquire", post(inquiry));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let http = Http::new(address.to_string()).component("sample");
    let call = |key: &'static str| Call {
        operation: OperationRef {
            controller: "",
            method: "inquire",
        },
        entity: None,
        input: [("key".into(), Value::text(key))].into_iter().collect(),
    };
    assert!(
        matches!(http.lookup(call("found")).await.unwrap(), LookupOutcome::Answer(Outcome::Found(Answer::One(record))) if record.values.get("name") == Some(&Value::text("A")))
    );
    assert_eq!(
        http.lookup(call("missing")).await.unwrap(),
        LookupOutcome::Answer(Outcome::NotFound)
    );
    assert_eq!(
        http.lookup(call("busy")).await.unwrap(),
        LookupOutcome::Unavailable {
            outcome: "contention".into(),
            retry_after: Some(7)
        }
    );
    assert!(matches!(
        http.lookup(call("forbidden")).await.unwrap(),
        LookupOutcome::Answer(Outcome::Refused(
            digitalrust_client_core::transport::Refused::NotAllowed
        ))
    ));
    assert!(
        matches!(http.lookup(call("invalid")).await.unwrap(), LookupOutcome::Answer(Outcome::Refused(digitalrust_client_core::transport::Refused::InvalidInput(invalid))) if invalid.field.as_deref() == Some("key") && invalid.message == "Enter a key")
    );
    assert_eq!(
        http.lookup(call("failed")).await.unwrap(),
        LookupOutcome::Answer(Outcome::Failed)
    );
    server.abort();
}
