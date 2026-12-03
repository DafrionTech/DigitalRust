//! Saved diagram view state over HTTP (ADR-023 step 6), with Dafrion's paths and bodies:
//!
//! - `GET /diagrams/state?iri=<view IRI>`: 200 `{"schema_version","view_iri","version","state"}`.
//!   A diagram never saved answers an empty state and version `""`.
//! - `PUT /diagrams/state` with `{"schema_version":"1.0","iri","expected_version","state"}`: 200
//!   `{"schema_version","view_iri","version"}` once saved; 409 `{"error","current_version"}` when
//!   the saved state is no longer `expected_version`, and nothing is written.
//!
//! 400 `{"error"}` for a malformed request, 500 `{"error"}` when the store fails or holds
//! something that is not a view state. The store is the host's ([`DiagramStore`]).

use axum::Router;
use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use digitalrust_view::{
    DiagramStateError, DiagramStateUpdateRequest, DiagramStore, read_diagram_state,
    update_diagram_state,
};
use serde_json::json;
use std::sync::Arc;

/// The diagram state routes over `store`.
// shortcut: the store is called on the request's task and no caller is checked; move calls to a
// blocking pool when a store does slow I/O, and add the `Callers` layer when view state must be
// restricted.
pub fn diagrams<H>(store: Arc<dyn DiagramStore>) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let reader = Arc::clone(&store);
    let read = move |RawQuery(query): RawQuery| async move {
        let Some(iri) = query.as_deref().and_then(|q| parameter(q, "iri")) else {
            return failure(
                StatusCode::BAD_REQUEST,
                "the query must give the view's iri",
            );
        };
        answer(read_diagram_state(reader.as_ref(), &iri).map(|r| json!(r)))
    };
    let write = move |body: Bytes| async move {
        let request: DiagramStateUpdateRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return failure(StatusCode::BAD_REQUEST, &error.to_string()),
        };
        answer(update_diagram_state(store.as_ref(), &request).map(|r| json!(r)))
    };
    Router::new().route("/diagrams/state", get(read).put(write))
}

fn answer(result: Result<serde_json::Value, DiagramStateError>) -> Response {
    match result {
        Ok(body) => (
            [(header::CONTENT_TYPE, "application/json")],
            body.to_string(),
        )
            .into_response(),
        Err(DiagramStateError::Conflict { current, .. }) => (
            StatusCode::CONFLICT,
            [(header::CONTENT_TYPE, "application/json")],
            json!({"error": "the diagram changed since it was read", "current_version": current})
                .to_string(),
        )
            .into_response(),
        Err(error @ DiagramStateError::Invalid(_)) => {
            failure(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(error) => failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

fn failure(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        json!({"error": message}).to_string(),
    )
        .into_response()
}

/// The percent-decoded value of `name` in a query string; `+` is a space.
fn parameter(query: &str, name: &str) -> Option<String> {
    let raw = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::parameter;

    #[test]
    fn query_parameters_are_percent_decoded() {
        assert_eq!(
            parameter("iri=urn%3Aa%3Ab&x=1", "iri").as_deref(),
            Some("urn:a:b")
        );
        assert_eq!(parameter("x=1&iri=urn:a", "iri").as_deref(), Some("urn:a"));
        assert_eq!(parameter("iris=1", "iri"), None);
        assert_eq!(parameter("iri=%zz", "iri"), None);
    }
}
