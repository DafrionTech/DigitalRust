//! HTTP adapter: a router a host can merge with its own state (spec §4; Aphrodites 1.20–1.22).
//!
//! The service is only a channel: it decodes, hands the operation to the dispatcher, and encodes
//! the ending. It holds no logic, rules or data (1.20). Networks offered at Step 1: HTTP.
//!
//! - `POST /operations/{name}` with the input as the body. Each ending has its own status (1.22):
//!   200 result (including "not found", told apart by the body's `outcome`), 422 refused as invalid
//!   input, 415 refused because the body's media type has no codec, 403 refused as not allowed,
//!   404 refused as unknown operation, 500 failure. 503 with a body is a failure worth trying again,
//!   named by its `outcome`: `contention` (the store is busy) or `<role>_unavailable` (the owner of a
//!   referenced entity cannot be reached, 2.14). 503 without a body means admission turned the
//!   request away before it became an operation. Body shapes: [`digitalrust_codecs::JsonCodec`].
//! - A refusal as invalid input (422, 415) also names its check, so a form shows it next to the
//!   widget (Dionysus 2.7): `check` is a stable code, `field` the value or role it concerns, when
//!   one. Both sit beside `message`, so a body without them stays valid:
//!   ``{"ending":"refused","reason":"invalid_input","check":"restriction","field":"year","message":"`year` breaks Digits(4)"}``.
//! - `GET /openapi.json`: the service description, generated from the operation descriptors (1.21).
//!
//! [`diagrams`] saves diagram view state at `GET`/`PUT /diagrams/state` (ADR-023); [`diagram_model`]
//! serves diagrams linked to the host's model: membership, the members' model, search and
//! host-approved proposals (ADR-023 step 8).
//!
//! [`events`] takes events from another machine at `POST /events`, and [`event_description`]
//! serves their AsyncAPI description at `GET /asyncapi.json` (2.9, 2.10).
//!
//! [`components`] serves every component a [`ComponentManager`] has installed (2.3):
//! - `POST /components/{component}/operations/{name}`: as above. A component that is not installed,
//!   or an operation its manifest does not list, is refused as unknown operation (404).
//! - `GET /components`: `[{"id","name","version","state":"serving","operations":[names],"unrestricted","bound"}]`.
//!   `bound` false means it runs unbound and reports nothing to the twin (3.3).
//! - `GET /components/{component}/identity`: what the running instance states (3.4),
//!   `{"component","version","build_digest","manifest_digest","deployment","instance","binding"}`,
//!   where `binding` is the manifest's binding as the schema writes it, without `control`, or null
//!   when unbound. 404 with no body when it is not installed.
//! - An answer carries `Retry-After` when its component names a wait for that ending
//!   ([`Component::retry_after`](digitalrust_runtime::components::Component::retry_after)), read at
//!   answer time: Customer Inquiry's `contention` answer says `retry_after_seconds` (reference §5).
//! - `POST /components/{component}/changes` with a change package as the body (§11): the bytes and
//!   the component go to the host's [`ChangeHandler`], whose status and JSON body are the answer.
//!   404 with no body when the component is not installed, 501 with no body when the host gave no
//!   handler ([`components`]; [`components_with`] gives one).
//! - A component operation is called as the caller its credential proves (3.5):
//!   `Authorization: Bearer <token>`, checked against the [`Callers`] the host adds as a layer,
//!   `.layer(Extension(callers))`. No credential calls as anonymous. An unknown token, another
//!   scheme, or a bare name in `x-digitalrust-caller` is refused as not allowed (403).
//! - `GET /components/{component}/permissions`: what the caller may do now (ADR-035),
//!   `{"component","unrestricted","operations":[names]}`. Every operation not named is refused.
//! - When the host adds that [`Callers`] layer, `POST /operations/{name}` and `POST /events` take
//!   only a named caller its bearer token proves; anything else, no credential included, is
//!   refused with 403. Without the layer they take every request, as before.
//!
//! [`updates`] tells connected clients what changes, at `GET /components/{component}/events`
//! (ADR-035).

mod clients;
pub use clients::{HEARTBEAT, updates};
mod diagrams;
pub use diagrams::{
    DiagramAccess, ModelAccess, diagram_model, diagrams, named_callers, named_model_callers,
};

use axum::body::Bytes;
use axum::error_handling::HandleErrorLayer;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{BoxError, Router};
use digitalrust_codecs::digest::sha256_digest;
use digitalrust_codecs::{Codec, CodecRegistry};
use digitalrust_core::event::Event;
use digitalrust_core::manifest::Binding;
use digitalrust_core::operation::Input;
use digitalrust_core::operation::{Ending, FieldType, Invalid, Operation, OutputType, Refused};
use digitalrust_runtime::change::{ChangeEngine, Step};
use digitalrust_runtime::components::{ComponentManager, State as ComponentState};
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::iam::Caller;
use digitalrust_runtime::persistence::Outbox;
use serde_json::{Map, Value as Json, json};
use std::future::Future;
use std::sync::Arc;
use tower::ServiceBuilder;

#[cfg(feature = "telemetry")]
mod telemetry;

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
    S: Outbox + Send + Sync + 'static,
    H: Clone + Send + Sync + 'static,
{
    let description = Arc::new(description(dispatcher.operations()).to_string());
    let event_types = dispatcher.event_types();
    let router = Router::new()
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
        .with_state(Channel { dispatcher, codecs });
    let router = match event_types {
        Some(types) => router.merge(event_description(digitalrust_codecs::events::asyncapi(
            "DigitalRust",
            env!("CARGO_PKG_VERSION"),
            types,
        ))),
        None => router,
    };
    #[cfg(feature = "telemetry")]
    let router = router.layer(axum::middleware::from_fn(telemetry::trace_request));
    router
}

async fn call<S: Outbox + Send + Sync + 'static>(
    State(channel): State<Channel<S>>,
    Path(name): Path<String>,
    callers: Option<Extension<Callers>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !named(callers, &headers) {
        return answer(
            channel.codecs.fallback(),
            &Ending::Refused(Refused::NotAllowed),
        );
    }
    let known = channel.dispatcher.operations().any(|o| o.name == name);
    let (dispatcher, operation) = (channel.dispatcher.clone(), name.clone());
    serve(
        &channel.codecs,
        known,
        &name,
        &headers,
        &body,
        |input| async move { dispatcher.dispatch(&operation, input).await },
        |_| None,
    )
    .await
}

/// Reads and applies one change package for a component, and says what happened (§11). The
/// change engine behind it, not this channel, checks the package.
pub type ChangeHandler = Arc<dyn Fn(&str, &[u8]) -> (StatusCode, Json) + Send + Sync>;

/// The change route's handler for one component's change engine (Aphrodites 5.2–5.5). Each
/// outcome's change report goes to `report`, so the host stages it in the outbox like any other
/// report. Applied answers 200, pending 202, refused 422, failed 500; bytes that are not a change
/// package answer 400 with no report, and a package that is not the twin host's
/// ([`ChangeEngine::authentic`]) answers 422 refused with no report.
pub fn change_handler(
    component: &str,
    engine: Arc<ChangeEngine>,
    report: Arc<dyn Fn(Event) + Send + Sync>,
) -> ChangeHandler {
    let component = component.to_owned();
    Arc::new(move |target: &str, body: &[u8]| {
        if target != component {
            return (StatusCode::NOT_FOUND, Json::Null);
        }
        let package = match digitalrust_codecs::package::read(body) {
            Ok(package) => package,
            Err(reason) => return (StatusCode::BAD_REQUEST, json!({"reason": reason})),
        };
        let forged = engine.authentic(&package).is_err();
        let outcome = engine.apply(&package);
        let (status, step, reason) = match &outcome.step {
            Step::Applied => (StatusCode::OK, "applied", None),
            Step::Pending => (StatusCode::ACCEPTED, "pending", None),
            Step::Refused(r) => (StatusCode::UNPROCESSABLE_ENTITY, "refused", Some(r)),
            Step::Failed(r) => (StatusCode::INTERNAL_SERVER_ERROR, "failed", Some(r)),
        };
        let mut body =
            json!({"change": outcome.change, "step": step, "revision": outcome.revision});
        if let Some(reason) = reason {
            body["reason"] = json!(reason);
        }
        if !forged {
            report(outcome.report);
        }
        (status, body)
    })
}

struct Components {
    manager: Arc<ComponentManager>,
    codecs: Arc<CodecRegistry>,
    changes: Option<ChangeHandler>,
}

impl Clone for Components {
    fn clone(&self) -> Self {
        Self {
            manager: self.manager.clone(),
            codecs: self.codecs.clone(),
            changes: self.changes.clone(),
        }
    }
}

/// Every component `manager` has installed, over HTTP, looked up at each request so that
/// installing and removing needs no new router. Admission as in [`router`].
pub fn components<H>(
    manager: Arc<ComponentManager>,
    codecs: Arc<CodecRegistry>,
    max_in_flight: usize,
) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    components_with(manager, codecs, max_in_flight, None)
}

/// [`components`], with `changes` answering `POST /components/{component}/changes`.
pub fn components_with<H>(
    manager: Arc<ComponentManager>,
    codecs: Arc<CodecRegistry>,
    max_in_flight: usize,
    changes: Option<ChangeHandler>,
) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    // shortcut: no per-component service description yet; serve one at /components/{component}/openapi.json when a client needs it.
    let router = Router::new()
        .route("/components", get(list))
        .route("/components/{component}/identity", get(identity))
        .route("/components/{component}/changes", post(change))
        .merge(
            Router::new()
                .route(
                    "/components/{component}/permissions",
                    get(clients::permissions),
                )
                .with_state(manager.clone()),
        )
        .route(
            "/components/{component}/operations/{name}",
            post(call_component),
        )
        .layer(
            ServiceBuilder::new()
                .layer(HandleErrorLayer::new(|_: BoxError| async {
                    StatusCode::SERVICE_UNAVAILABLE
                }))
                .load_shed()
                .concurrency_limit(max_in_flight),
        )
        .with_state(Components {
            manager,
            codecs,
            changes,
        });
    #[cfg(feature = "telemetry")]
    let router = router.layer(axum::middleware::from_fn(telemetry::trace_request));
    router
}

async fn list(State(c): State<Components>) -> Response {
    let listed: Vec<Json> = c
        .manager
        .list()
        .into_iter()
        .map(|l| {
            json!({
                "id": l.manifest.id,
                "name": l.manifest.name,
                "version": l.manifest.version,
                "state": match l.state { ComponentState::Serving => "serving" },
                "operations": l.manifest.operations,
                "unrestricted": l.unrestricted,
                "bound": l.bound(),
            })
        })
        .collect();
    (
        [(header::CONTENT_TYPE, "application/json")],
        Json::Array(listed).to_string(),
    )
        .into_response()
}

async fn identity(State(c): State<Components>, Path(component): Path<String>) -> Response {
    let Some(i) = c.manager.identity(&component) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = json!({
        "component": i.component,
        "version": i.version,
        "build_digest": i.build_digest,
        "manifest_digest": i.manifest_digest,
        "deployment": i.deployment,
        "instance": i.instance.as_str(),
        "binding": c.manager.binding(&component).map(|b| binding(&b)),
    });
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

async fn change(
    State(c): State<Components>,
    Path(component): Path<String>,
    body: Bytes,
) -> Response {
    let Some(handler) = c.changes else {
        return StatusCode::NOT_IMPLEMENTED.into_response();
    };
    if c.manager.identity(&component).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    blocking(move || {
        let (status, answer) = handler(&component, &body);
        (
            status,
            [(header::CONTENT_TYPE, "application/json")],
            answer.to_string(),
        )
            .into_response()
    })
    .await
}

fn binding(b: &Binding) -> Json {
    let measures: Vec<Json> = b
        .measures
        .iter()
        .map(|m| {
            json!({"key": m.key, "element": m.element, "property": m.property, "unit": m.unit, "datatype": m.datatype})
        })
        .collect();
    json!({
        "twin": b.twin,
        "metamodel": {"name": b.metamodel.name, "version": b.metamodel.version},
        "model_revision": b.model_revision,
        "element": b.element,
        "input_digest": b.input_digest,
        "build_digest": b.build_digest,
        "measures": measures,
    })
}

async fn call_component(
    State(c): State<Components>,
    Path((component, name)): Path<(String, String)>,
    callers: Option<Extension<Callers>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(who) = callers.unwrap_or_default().caller(&headers) else {
        return answer(c.codecs.fallback(), &Ending::Refused(Refused::NotAllowed));
    };
    let known = c.manager.offers(&component, &name);
    let label = format!("{component}/{name}");
    let manager = c.manager.clone();
    let answering = component.clone();
    serve(
        &c.codecs,
        known,
        &label,
        &headers,
        &body,
        |input| async move { manager.call_as(&who, &component, &name, input).await },
        |ending| c.manager.retry_after(&answering, ending),
    )
    .await
}

/// Refuses an unknown operation, then picks the codec, decodes, runs and answers, with the
/// `Retry-After` that `retry_after` names for the ending.
async fn serve<F: Future<Output = Ending>>(
    codecs: &CodecRegistry,
    known: bool,
    name: &str,
    headers: &HeaderMap,
    body: &[u8],
    run: impl FnOnce(Input) -> F,
    retry_after: impl FnOnce(&Ending) -> Option<u64>,
) -> Response {
    let refuse = |r| Ending::Refused(r);
    if !known {
        return answer(
            codecs.fallback(),
            &refuse(Refused::UnknownOperation(name.to_owned())),
        );
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(codec) = codecs.find(content_type) else {
        let message = format!("no codec for media type `{content_type}`");
        let ending = refuse(Refused::InvalidInput(Invalid::new(
            "media_type",
            None,
            message,
        )));
        let mut response = answer(codecs.fallback(), &ending);
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return response;
    };
    let ending = match codec.decode(body) {
        Ok(input) => run(input).await,
        Err(invalid) => refuse(Refused::InvalidInput(invalid)),
    };
    let mut response = answer(Some(codec), &ending);
    if let Some(seconds) = retry_after(&ending) {
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, seconds.into());
    }
    response
}

/// What a receiver does with an event from another machine: `Ok(false)` for a repeat, `Err` when
/// it could not apply or record it (for example `SeenFile::receive` in digitalrust-host).
pub type Receiver = Arc<dyn Fn(&Event) -> Result<bool, String> + Send + Sync>;

/// `POST /events` with one structured CloudEvents JSON event (2.9). Answers 200
/// `{"repeat": bool}` once `receive` applied or recognised it, which is the acknowledgement
/// (2.10); 400 for a body that is not a CloudEvent; 500 when `receive` failed, so the sender resends.
pub fn events<H>(receive: Receiver) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let route = move |callers: Option<Extension<Callers>>, headers: HeaderMap, body: Bytes| async move {
        if !named(callers, &headers) {
            return StatusCode::FORBIDDEN.into_response();
        }
        let event = match digitalrust_codecs::events::from_cloudevent(&body) {
            Ok(event) => event,
            Err(reason) => return (StatusCode::BAD_REQUEST, reason).into_response(),
        };
        blocking(move || match receive(&event) {
            Ok(first) => (
                [(header::CONTENT_TYPE, "application/json")],
                json!({"repeat": !first}).to_string(),
            )
                .into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        })
        .await
    };
    let router = Router::new().route("/events", post(route));
    #[cfg(feature = "telemetry")]
    let router = router.layer(axum::middleware::from_fn(telemetry::trace_request));
    router
}

/// `GET /asyncapi.json`: the machine-readable description of the events `POST /events` takes and
/// the component sends (2.10), as `digitalrust_codecs::events::asyncapi` writes it.
pub fn event_description<H>(document: String) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let document = Arc::new(document);
    Router::new().route(
        "/asyncapi.json",
        get(move || async move {
            (
                [(header::CONTENT_TYPE, "application/json")],
                (*document).clone(),
            )
        }),
    )
}

/// The header that once named the caller as sent. A request carrying it is refused (3.5).
pub const CALLER_HEADER: &str = "x-digitalrust-caller";

/// The bearer tokens the server accepts, each standing for one caller (3.5): holding a caller's
/// name grants nothing. Only the tokens' digests are kept.
// shortcut: static tokens the host configures; verify OIDC tokens instead when Phase 4 lands.
#[derive(Clone, Default)]
pub struct Callers(Arc<Vec<(String, Caller)>>);

impl Callers {
    /// `token` proves the caller `name`.
    pub fn with(mut self, token: &str, name: &str) -> Self {
        Arc::make_mut(&mut self.0).push((sha256_digest(token.as_bytes()), Caller::named(name)));
        self
    }

    /// The caller `headers` prove: [`Caller::Anonymous`] with no credential, `None` (refused) for
    /// a bare name, another scheme or a token that is not configured.
    pub fn caller(&self, headers: &HeaderMap) -> Option<Caller> {
        if headers.contains_key(CALLER_HEADER) {
            return None;
        }
        let Some(credential) = headers.get(header::AUTHORIZATION) else {
            return Some(Caller::Anonymous);
        };
        let token = credential.to_str().ok()?.strip_prefix("Bearer ")?;
        let digest = sha256_digest(token.as_bytes());
        // Every entry is compared, each in constant time over equal-length digests.
        self.0.iter().fold(None, |found, (known, caller)| {
            let same = known
                .bytes()
                .zip(digest.bytes())
                .fold(0, |d, (a, b)| d | (a ^ b))
                == 0;
            if same { Some(caller.clone()) } else { found }
        })
    }
}

/// Whether the request may go on: always without a [`Callers`] layer; with one, only as a named
/// caller its bearer token proves.
fn named(callers: Option<Extension<Callers>>, headers: &HeaderMap) -> bool {
    callers.is_none_or(|Extension(c)| matches!(c.caller(headers), Some(Caller::Named(_))))
}

/// Runs `f` on the blocking pool, as the stores behind it write files; a panic in it answers 500.
async fn blocking(f: impl FnOnce() -> Response + Send + 'static) -> Response {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn answer(codec: Option<&dyn Codec>, ending: &Ending) -> Response {
    let status = match ending {
        Ending::Result(_) => StatusCode::OK,
        Ending::Refused(Refused::InvalidInput(_)) => StatusCode::UNPROCESSABLE_ENTITY,
        Ending::Refused(Refused::NotAllowed) => StatusCode::FORBIDDEN,
        Ending::Refused(Refused::UnknownOperation(_)) => StatusCode::NOT_FOUND,
        Ending::Failure => StatusCode::INTERNAL_SERVER_ERROR,
        Ending::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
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
                    "503": {"description": "Unavailable: a failure naming its `outcome`, or, without a body, turned away before it ran"},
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
    let entity = |name| json!({"$ref": "#/components/schemas/Entity", "properties": {"type": {"const": name}}});
    match ty {
        OutputType::Nothing => ok(json!({"type": "null"})),
        OutputType::Id => ok(json!({"type": "string", "format": "digitalrust-id"})),
        // shortcut: entity values are typed only by the entity schema's name; emit per-type schemas from the model with the generator.
        OutputType::Entities(name) => ok(json!({"type": "array", "items": entity(name)})),
        OutputType::Entity(name) => json!({"oneOf": [
            ok(entity(name)),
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
    fn the_caller_comes_from_its_credential() {
        let callers = Callers::default()
            .with("s3cret-a", "alice")
            .with("s3cret-b", "bob");
        let with = |name: header::HeaderName, value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(name, value.parse().unwrap());
            callers.caller(&headers)
        };
        assert_eq!(callers.caller(&HeaderMap::new()), Some(Caller::Anonymous));
        let auth = header::AUTHORIZATION;
        assert_eq!(
            with(auth.clone(), "Bearer s3cret-a"),
            Some(Caller::named("alice"))
        );
        assert_eq!(
            with(auth.clone(), "Bearer s3cret-b"),
            Some(Caller::named("bob"))
        );
        assert_eq!(with(auth.clone(), "Bearer s3cret-c"), None);
        assert_eq!(with(auth.clone(), "Bearer alice"), None);
        assert_eq!(with(auth, "Basic s3cret-a"), None);
        let bare = header::HeaderName::from_static(CALLER_HEADER);
        assert_eq!(with(bare, "alice"), None, "a bare name is refused");
    }
}
