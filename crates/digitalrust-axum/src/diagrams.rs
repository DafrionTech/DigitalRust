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
//!
//! Every request is made as the caller its credential proves, exactly as for component
//! operations ([`Callers`], added as a layer; no credential is anonymous). A bare name, another
//! scheme or an unknown token is refused, and so is a caller the host's [`DiagramAccess`] does
//! not allow for that view: 403 `{"error"}`, and nothing is read or written.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Extension, RawQuery};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use digitalrust_runtime::iam::Caller;
use digitalrust_view::{
    DIAGRAM_WIRE_SCHEMA_VERSION, DiagramCreateRequest, DiagramMembersAddRequest,
    DiagramMembersError, DiagramStateError, DiagramStateUpdateRequest, DiagramStore,
    ModelProposalRequest, ModelSearchResult, ModelSource, ViewId, add_diagram_members,
    create_diagram, propose_model_change, read_diagram, read_diagram_members, read_diagram_model,
    read_diagram_state, update_diagram_state,
};

use serde_json::json;
use std::sync::Arc;

use crate::{Callers, blocking};

/// Whether `caller` may read (`write` false) or change (`write` true) the view state of `view`.
/// The host decides; the routes never allow a request this refuses.
pub type DiagramAccess = Arc<dyn Fn(&Caller, &ViewId, bool) -> bool + Send + Sync>;

/// A [`DiagramAccess`] that lets every named caller read and change every diagram, and refuses
/// anonymous ones.
pub fn named_callers() -> DiagramAccess {
    Arc::new(|caller, _, _| matches!(caller, Caller::Named(_)))
}

/// The diagram state routes over `store`, each request allowed by `access`.
pub fn diagrams<H>(store: Arc<dyn DiagramStore>, access: DiagramAccess) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let (reader, read_access) = (Arc::clone(&store), Arc::clone(&access));
    let read = move |RawQuery(query): RawQuery,
                     callers: Option<Extension<Callers>>,
                     headers: HeaderMap| async move {
        let Some(iri) = query.as_deref().and_then(|q| parameter(q, "iri")) else {
            return failure(
                StatusCode::BAD_REQUEST,
                "the query must give the view's iri",
            );
        };
        if let Some(refused) = refuse(&read_access, callers, &headers, &iri, false) {
            return refused;
        }
        blocking(move || answer(read_diagram_state(reader.as_ref(), &iri).map(|r| json!(r)))).await
    };
    let write = move |callers: Option<Extension<Callers>>, headers: HeaderMap, body: Bytes| async move {
        let request: DiagramStateUpdateRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return failure(StatusCode::BAD_REQUEST, &error.to_string()),
        };
        if let Some(refused) = refuse(&access, callers, &headers, &request.iri, true) {
            return refused;
        }
        blocking(move || answer(update_diagram_state(store.as_ref(), &request).map(|r| json!(r))))
            .await
    };
    Router::new().route("/diagrams/state", get(read).put(write))
}

/// Whether `caller` may read the model (`write` false) or propose a change to it (`write`
/// true). The host decides; the model source still answers every proposal.
pub type ModelAccess = Arc<dyn Fn(&Caller, bool) -> bool + Send + Sync>;

/// A [`ModelAccess`] that lets every named caller read the model and propose changes, and
/// refuses anonymous ones.
pub fn named_model_callers() -> ModelAccess {
    Arc::new(|caller, _| matches!(caller, Caller::Named(_)))
}

/// Diagrams linked to the host's model (ADR-023 step 8):
///
/// - `GET /diagrams/members?iri=`: 200 `{"schema_version","view_iri","version","resources"}`.
/// - `POST /diagrams/members` with Dafrion's `{"schema_version":"1.0","iri","expected_version",
///   "resources"}`: 200 with the new membership; 409 `{"error","current_version"}` when it
///   changed meanwhile; 400 when an IRI is not an element of the model. Nothing is written then.
/// - `GET /diagrams/model?iri=`: 200 `{"schema_version","view_iri","members_version","revision",
///   "elements","relationships","unresolved"}`: the members as the model has them now.
/// - `GET /model/search?text=&limit=`: 200 `{"schema_version","revision","elements"}`.
/// - `POST /model/proposals` with `{"schema_version":"1.0","expected_revision","proposal"}`: 200
///   with the host's answer, `{"answer":"accepted","revision","created"?,"removed_from"?}` or
///   `{"answer":"refused","revision","reason"}`. After the model accepts a deletion of an element,
///   it is removed from every saved diagram it can be, best effort, and `removed_from` lists
///   them; a diagram that cannot be cleaned is skipped, and one whose only member it was keeps
///   its definition and reports that member as unresolved.
/// - `GET /diagrams/definition?iri=`: 200 `{"schema_version","view_iri","version","definition"}`,
///   the saved type, membership and role bindings (ADR-023 step 9).
/// - `POST /diagrams` with `{"schema_version":"1.0","iri","diagram_type","resources","bindings"}`:
///   defines a new diagram; 409 when it is already defined.
///
/// Views are checked by `access` as for `/diagrams/state`; search and proposals by `model`.
pub fn diagram_model<H>(
    store: Arc<dyn DiagramStore>,
    source: Arc<dyn ModelSource>,
    access: DiagramAccess,
    model: ModelAccess,
) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let iri_of = |query: Option<String>| query.as_deref().and_then(|q| parameter(q, "iri"));
    let (st, acc) = (Arc::clone(&store), Arc::clone(&access));
    let members = move |RawQuery(query): RawQuery,
                        callers: Option<Extension<Callers>>,
                        headers: HeaderMap| async move {
        let Some(iri) = iri_of(query) else {
            return failure(
                StatusCode::BAD_REQUEST,
                "the query must give the view's iri",
            );
        };
        if let Some(refused) = refuse(&acc, callers, &headers, &iri, false) {
            return refused;
        }
        blocking(move || members_answer(read_diagram_members(st.as_ref(), &iri).map(|r| json!(r))))
            .await
    };
    let (st, src, acc) = (Arc::clone(&store), Arc::clone(&source), Arc::clone(&access));
    let add = move |callers: Option<Extension<Callers>>, headers: HeaderMap, body: Bytes| async move {
        let request: DiagramMembersAddRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return failure(StatusCode::BAD_REQUEST, &error.to_string()),
        };
        if let Some(refused) = refuse(&acc, callers, &headers, &request.iri, true) {
            return refused;
        }
        blocking(move || {
            members_answer(
                add_diagram_members(st.as_ref(), src.as_ref(), &request).map(|r| json!(r)),
            )
        })
        .await
    };
    let (st, src, acc) = (Arc::clone(&store), Arc::clone(&source), Arc::clone(&access));
    let read_model = move |RawQuery(query): RawQuery,
                           callers: Option<Extension<Callers>>,
                           headers: HeaderMap| async move {
        let Some(iri) = iri_of(query) else {
            return failure(
                StatusCode::BAD_REQUEST,
                "the query must give the view's iri",
            );
        };
        if let Some(refused) = refuse(&acc, callers, &headers, &iri, false) {
            return refused;
        }
        blocking(move || {
            members_answer(read_diagram_model(st.as_ref(), src.as_ref(), &iri).map(|r| json!(r)))
        })
        .await
    };
    let (src, m) = (Arc::clone(&source), Arc::clone(&model));
    let search = move |RawQuery(query): RawQuery,
                       callers: Option<Extension<Callers>>,
                       headers: HeaderMap| async move {
        if let Some(refused) = refuse_model(&m, callers, &headers, false) {
            return refused;
        }
        let q = query.unwrap_or_default();
        let text = parameter(&q, "text").unwrap_or_default();
        let limit = parameter(&q, "limit")
            .and_then(|l| l.parse().ok())
            .unwrap_or(20usize)
            .min(200);
        blocking(move || {
            let found = src.revision().and_then(|revision| {
                Ok(ModelSearchResult {
                    schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
                    revision,
                    elements: src.search(&text, limit)?,
                })
            });
            match found {
                Ok(r) => ok(json!(r)),
                Err(error) => failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
            }
        })
        .await
    };
    let (pst, psrc) = (Arc::clone(&store), Arc::clone(&source));
    let propose = move |callers: Option<Extension<Callers>>, headers: HeaderMap, body: Bytes| async move {
        let request: ModelProposalRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return failure(StatusCode::BAD_REQUEST, &error.to_string()),
        };
        if let Some(refused) = refuse_model(&model, callers, &headers, true) {
            return refused;
        }
        blocking(move || {
            members_answer(
                propose_model_change(pst.as_ref(), psrc.as_ref(), &request).map(|a| json!(a)),
            )
        })
        .await
    };
    let (st, acc) = (Arc::clone(&store), Arc::clone(&access));
    let definition = move |RawQuery(query): RawQuery,
                           callers: Option<Extension<Callers>>,
                           headers: HeaderMap| async move {
        let Some(iri) = iri_of(query) else {
            return failure(
                StatusCode::BAD_REQUEST,
                "the query must give the view's iri",
            );
        };
        if let Some(refused) = refuse(&acc, callers, &headers, &iri, false) {
            return refused;
        }
        blocking(move || members_answer(read_diagram(st.as_ref(), &iri).map(|r| json!(r)))).await
    };
    let (st, src, acc) = (Arc::clone(&store), Arc::clone(&source), Arc::clone(&access));
    let create = move |callers: Option<Extension<Callers>>, headers: HeaderMap, body: Bytes| async move {
        let request: DiagramCreateRequest = match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(error) => return failure(StatusCode::BAD_REQUEST, &error.to_string()),
        };
        if let Some(refused) = refuse(&acc, callers, &headers, &request.iri, true) {
            return refused;
        }
        blocking(move || {
            members_answer(create_diagram(st.as_ref(), src.as_ref(), &request).map(|r| json!(r)))
        })
        .await
    };
    Router::new()
        .route("/diagrams/members", get(members).post(add))
        .route("/diagrams/model", get(read_model))
        .route("/model/search", get(search))
        .route("/model/proposals", post(propose))
        .route("/diagrams/definition", get(definition))
        .route("/diagrams", post(create))
}

fn refuse_model(
    access: &ModelAccess,
    callers: Option<Extension<Callers>>,
    headers: &HeaderMap,
    write: bool,
) -> Option<Response> {
    let allowed = callers
        .unwrap_or_default()
        .caller(headers)
        .is_some_and(|caller| access(&caller, write));
    (!allowed).then(|| failure(StatusCode::FORBIDDEN, "not allowed"))
}

fn ok(body: serde_json::Value) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

fn members_answer(result: Result<serde_json::Value, DiagramMembersError>) -> Response {
    match result {
        Ok(body) => ok(body),
        Err(DiagramMembersError::Conflict { current, .. }) => (
            StatusCode::CONFLICT,
            [(header::CONTENT_TYPE, "application/json")],
            json!({"error": "the diagram changed since it was read", "current_version": current})
                .to_string(),
        )
            .into_response(),
        Err(error @ DiagramMembersError::Invalid(_)) => {
            failure(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(error) => failure(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

/// 403 unless the caller the headers prove may read or change `iri`; 400 for an `iri` that is not
/// one. `None` lets the request through.
fn refuse(
    access: &DiagramAccess,
    callers: Option<Extension<Callers>>,
    headers: &HeaderMap,
    iri: &str,
    write: bool,
) -> Option<Response> {
    let view = match ViewId::new(iri) {
        Ok(view) => view,
        Err(error) => return Some(failure(StatusCode::BAD_REQUEST, &error.to_string())),
    };
    let allowed = callers
        .unwrap_or_default()
        .caller(headers)
        .is_some_and(|caller| access(&caller, &view, write));
    (!allowed).then(|| failure(StatusCode::FORBIDDEN, "not allowed"))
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
