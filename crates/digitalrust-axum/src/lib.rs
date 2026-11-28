//! HTTP adapter: a router a host can merge with its own state (spec §4; Aphrodites 1.20–1.22).
//!
//! The service is only a channel: it decodes, hands the operation to the dispatcher, and encodes
//! the ending. It holds no logic, rules or data (1.20). Networks offered at Step 1: HTTP.
//!
//! - `POST /operations/{name}` with the input as the body. Each ending has its own status (1.22):
//!   200 result (including "not found", told apart by the body's `outcome`), 422 refused as invalid
//!   input, 415 refused because the body's media type has no codec, 403 refused as not allowed,
//!   404 refused as unknown operation, 500 failure. 503 means admission turned the request away
//!   before it became an operation. Body shapes: [`digitalrust_codecs::JsonCodec`].
//! - A refusal as invalid input (422, 415) also names its check, so a form shows it next to the
//!   widget (Dionysus 2.7): `check` is a stable code, `field` the value or role it concerns, when
//!   one. Both sit beside `message`, so a body without them stays valid:
//!   ``{"ending":"refused","reason":"invalid_input","check":"restriction","field":"year","message":"`year` breaks Digits(4)"}``.
//! - `GET /openapi.json`: the service description, generated from the operation descriptors (1.21).

use axum::body::Bytes;
use axum::error_handling::HandleErrorLayer;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{BoxError, Router};
use digitalrust_codecs::{Codec, CodecRegistry};
use digitalrust_core::operation::{Ending, FieldType, Operation, OutputType, Refused};
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::iam::Caller;
use digitalrust_runtime::persistence::Store;
use serde_json::{Map, Value as Json, json};
use std::sync::Arc;
use tower::ServiceBuilder;

struct Channel<S> {
    dispatcher: Arc<Dispatcher<S>>,
    codecs: Arc<CodecRegistry>,
}

impl<S> Clone for Channel<S> {
    fn clone(&self) -> Self {
        Self {
            dispatcher: self.dispatcher.clone(),
            codecs: self.codecs.clone(),
        }
    }
}

/// The operations of `dispatcher` over HTTP. At most `max_in_flight` operations run at once;
/// more are answered 503 at once instead of queueing.
pub fn router<S, H>(
    dispatcher: Arc<Dispatcher<S>>,
    codecs: Arc<CodecRegistry>,
    max_in_flight: usize,
) -> Router<H>
where
    S: Store + Send + Sync + 'static,
    H: Clone + Send + Sync + 'static,
{
    let description = Arc::new(description(dispatcher.operations()).to_string());
    Router::new()
        .route("/operations/{name}", post(call::<S>))
        .route(
            "/openapi.json",
            get(move || async move {
                (
                    [(header::CONTENT_TYPE, "application/json")],
                    (*description).clone(),
                )
            }),
        )
        .layer(
            ServiceBuilder::new()
                .layer(HandleErrorLayer::new(|_: BoxError| async {
                    StatusCode::SERVICE_UNAVAILABLE
                }))
                .load_shed()
                .concurrency_limit(max_in_flight),
        )
        .with_state(Channel { dispatcher, codecs })
}

async fn call<S: Store + Send + Sync + 'static>(
    State(channel): State<Channel<S>>,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let refuse = |r| Ending::Refused(r);
    if !channel.dispatcher.operations().any(|o| o.name == name) {
        return answer(
            channel.codecs.fallback(),
            &refuse(Refused::UnknownOperation(name)),
        );
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(codec) = channel.codecs.find(content_type) else {
        let ending = refuse(Refused::InvalidInput(format!(
            "no codec for media type `{content_type}`"
        )));
        let mut response = answer(channel.codecs.fallback(), &ending);
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return response;
    };
    let ending = match codec.decode(&body) {
        Ok(input) => channel.dispatcher.dispatch(&name, input).await,
        Err(message) => refuse(Refused::InvalidInput(message)),
    };
    answer(Some(codec), &ending)
}

/// The header that names the caller of an operation.
pub const CALLER_HEADER: &str = "x-digitalrust-caller";

/// The caller a request names, or [`Caller::Anonymous`] when it names none.
// shortcut: the header is trusted as sent, so serve only behind a proxy that authenticates and sets it; verify a token when OIDC lands (Phase 4).
pub fn caller(headers: &HeaderMap) -> Caller {
    match headers.get(CALLER_HEADER).and_then(|v| v.to_str().ok()) {
        Some(name) if !name.is_empty() => Caller::named(name),
        _ => Caller::Anonymous,
    }
}

fn answer(codec: Option<&dyn Codec>, ending: &Ending) -> Response {
    let status = match ending {
        Ending::Result(_) => StatusCode::OK,
        Ending::Refused(Refused::InvalidInput(_)) => StatusCode::UNPROCESSABLE_ENTITY,
        Ending::Refused(Refused::NotAllowed) => StatusCode::FORBIDDEN,
        Ending::Refused(Refused::UnknownOperation(_)) => StatusCode::NOT_FOUND,
        Ending::Failure => StatusCode::INTERNAL_SERVER_ERROR,
    };
    match codec {
        Some(codec) => (
            status,
            [(header::CONTENT_TYPE, codec.media_type())],
            codec.encode(ending),
        )
            .into_response(),
        None => status.into_response(),
    }
}

/// An OpenAPI 3.1 description of `operations`, with their input and output types.
pub fn description<'a>(operations: impl Iterator<Item = &'a Operation>) -> Json {
    let body = |schema: Json| json!({"content": {"application/json": {"schema": schema}}});
    let with = |description: &str, schema: Json| {
        let mut response = body(schema);
        response["description"] = json!(description);
        response
    };
    let refused = || json!({"$ref": "#/components/schemas/Refused"});
    let paths: Map<String, Json> = operations
        .map(|op| {
            let properties: Map<String, Json> = op
                .input
                .iter()
                .map(|f| {
                    let schema = match f.ty {
                        FieldType::Text => json!({"type": "string"}),
                        FieldType::Integer => json!({"type": "integer"}),
                        FieldType::Id => json!({"type": "string", "format": "digitalrust-id"}),
                    };
                    (f.name.clone(), schema)
                })
                .collect();
            let required: Vec<&str> = op
                .input
                .iter()
                .filter(|f| f.required)
                .map(|f| f.name.as_str())
                .collect();
            let request = body(json!({
                "type": "object",
                "additionalProperties": false,
                "properties": properties,
                "required": required,
            }));
            let post = json!({
                "operationId": op.name,
                "requestBody": request,
                "responses": {
                    "200": with("A result", output(op.output)),
                    "403": with("Refused: not allowed", refused()),
                    "404": with("Refused: unknown operation", refused()),
                    "415": with("Refused: no codec for the media type", refused()),
                    "422": with("Refused: invalid input", refused()),
                    "500": with("Failure", json!({"$ref": "#/components/schemas/Failure"})),
                    "503": {"description": "Unavailable: turned away before it ran"},
                },
            });
            (format!("/operations/{}", op.name), json!({ "post": post }))
        })
        .collect();
    json!({
        "openapi": "3.1.0",
        "info": {"title": "DigitalRust operations", "version": env!("CARGO_PKG_VERSION")},
        "paths": paths,
        "components": {"schemas": {
            "Refused": {
                "type": "object",
                "required": ["ending", "reason", "message"],
                "properties": {
                    "ending": {"const": "refused"},
                    "reason": {"enum": ["invalid_input", "not_allowed", "unknown_operation"]},
                    "message": {"type": "string"},
                    "check": {"type": "string"},
                    "field": {"type": "string"},
                },
            },
            "Failure": {
                "type": "object",
                "required": ["ending"],
                "additionalProperties": false,
                "properties": {"ending": {"const": "failure"}},
            },
            "Entity": {
                "type": "object",
                "required": ["id", "type", "values", "related"],
                "properties": {
                    "id": {"type": "string", "format": "digitalrust-id"},
                    "type": {"type": "string"},
                    "values": {"type": "object"},
                    "related": {"type": "object", "additionalProperties": {"type": "array", "items": {"type": "string"}}},
                },
            },
        }},
    })
}

fn output(ty: OutputType) -> Json {
    let ok = |value: Json| {
        json!({
            "type": "object",
            "required": ["ending", "outcome", "value"],
            "properties": {"ending": {"const": "result"}, "outcome": {"const": "ok"}, "value": value},
        })
    };
    match ty {
        OutputType::Nothing => ok(json!({"type": "null"})),
        OutputType::Id => ok(json!({"type": "string", "format": "digitalrust-id"})),
        // shortcut: entity values are typed only by the entity schema's name; emit per-type schemas from the model with the generator.
        OutputType::Entity(name) => json!({"oneOf": [
            ok(json!({"$ref": "#/components/schemas/Entity", "properties": {"type": {"const": name}}})),
            {
                "type": "object",
                "required": ["ending", "outcome"],
                "properties": {"ending": {"const": "result"}, "outcome": {"const": "not_found"}},
            },
        ]}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caller_comes_from_its_header() {
        let mut headers = HeaderMap::new();
        assert_eq!(caller(&headers), Caller::Anonymous);
        headers.insert(CALLER_HEADER, "alice".parse().unwrap());
        assert_eq!(caller(&headers), Caller::named("alice"));
    }
}
