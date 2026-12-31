//! The client transport over HTTP (DUK §2): calls `POST /operations/{name}` of a server built with
//! `digitalrust-axum` and maps each answer onto [`Outcome`]. Needs a Tokio runtime.
//!
//! The answer's body decides the ending, not its status. A body that is not one of the wire's
//! endings (a 503 from admission, a proxy's page) is [`Outcome::Failed`]. No answer, or none in
//! time, is [`Unreachable`]. Nothing is retried: the runtime keeps a lost mutation pending.
//!
//! [`Http::permissions`] and [`Http::updates`] ask what the caller may do and follow what changes.

mod updates;
pub use updates::{NotTold, Permissions, SILENCE, Update, Updates};

use digitalrust_client_core::transport::{
    Answer, Call, Invalid, Outcome, Record, Refused, Transport, Unreachable,
};
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_view::{
    DiagramCreateRequest, DiagramMembersAddRequest, DiagramMembersRead, DiagramModelRead,
    DiagramRead, DiagramStateRead, DiagramStateUpdateRequest, DiagramStateUpdateResult,
    ModelProposalAnswer, ModelProposalRequest, ModelSearchResult,
};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::{Request, Response, header};
use hyper_util::rt::TokioIo;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;
use tokio::net::TcpStream;

#[derive(Clone)]
pub struct Http {
    authority: String,
    base: String,
    token: Option<String>,
    entity_fields: BTreeMap<&'static str, &'static str>,
    timeout: Duration,
}

/// A lookup answer retains the server's named temporary failure and retry hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupOutcome {
    Answer(Outcome),
    Unavailable {
        outcome: String,
        retry_after: Option<u64>,
    },
}

impl Http {
    /// A server at `authority` (`host:port`), over plain HTTP, waiting up to 10 seconds per call.
    // shortcut: no TLS; add rustls (hyper-rustls) before a client reaches a server off a trusted network.
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
            base: String::new(),
            token: None,
            entity_fields: BTreeMap::new(),
            timeout: Duration::from_secs(10),
        }
    }

    /// The input that operation `method` takes the call's entity as; `id` when not given.
    // shortcut: set by hand; the generator emits it from the operation descriptors (DUK §7).
    pub fn entity_field(mut self, method: &'static str, field: &'static str) -> Self {
        self.entity_fields.insert(method, field);
        self
    }

    /// Calls one installed component, at `/components/{component}/operations/{name}`, where the
    /// server's access filter decides each call (Aphrodites 2.13).
    pub fn component(mut self, component: &str) -> Self {
        self.base = format!("/components/{component}");
        self
    }

    /// Calls as the caller `token` proves, sent as `Authorization: Bearer <token>`; the server
    /// maps it to the caller's name (Aphrodites 3.5).
    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// Whether the server says no permission of `component` is configured, so that every public
    /// operation of it is allowed (`GET /components`). `Ok(false)` also when it is not installed.
    pub fn unrestricted(
        &self,
        component: &str,
    ) -> impl Future<Output = Result<bool, Unreachable>> + Send {
        let request = Request::get("/components")
            .header(header::HOST, &self.authority)
            .body(Full::new(Bytes::new()));
        let (authority, timeout, component) =
            (self.authority.clone(), self.timeout, component.to_owned());
        async move {
            let request = request.map_err(|_| Unreachable)?;
            let body = tokio::time::timeout(timeout, exchange(&authority, request))
                .await
                .map_err(|_| Unreachable)?
                .ok_or(Unreachable)?;
            let listed: Json = serde_json::from_slice(&body).unwrap_or_default();
            Ok(listed.as_array().into_iter().flatten().any(|c| {
                c["id"].as_str() == Some(&component) && c["unrestricted"].as_bool() == Some(true)
            }))
        }
    }

    /// How long a call waits for its whole answer before it is [`Unreachable`].
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Calls a read-only lookup using the same component operation wire as [`Transport::call`].
    pub async fn lookup(&self, call: Call) -> Result<LookupOutcome, Unreachable> {
        let mut input: Map<String, Json> = call
            .input
            .iter()
            .map(|(name, v)| (name.clone(), value_json(v)))
            .collect();
        if let Some(entity) = &call.entity {
            let field = self
                .entity_fields
                .get(call.operation.method)
                .copied()
                .unwrap_or("id");
            input.insert(field.into(), json!(entity.as_str()));
        }
        let mut request = Request::post(format!(
            "{}/operations/{}",
            self.base, call.operation.method
        ))
        .header(header::HOST, &self.authority)
        .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = &self.token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request
            .body(Full::new(Bytes::from(Json::Object(input).to_string())))
            .map_err(|_| Unreachable)?;
        let (body, retry_after) =
            tokio::time::timeout(self.timeout, exchange_with_retry(&self.authority, request))
                .await
                .map_err(|_| Unreachable)?
                .ok_or(Unreachable)?;
        Ok(lookup_outcome(&body, retry_after))
    }
}

impl Transport for Http {
    fn call(&self, call: Call) -> impl Future<Output = Result<Outcome, Unreachable>> + Send {
        let method = call.operation.method;
        let mut input: Map<String, Json> = call
            .input
            .iter()
            .map(|(name, v)| (name.clone(), value_json(v)))
            .collect();
        if let Some(entity) = &call.entity {
            let field = self.entity_fields.get(method).copied().unwrap_or("id");
            input.insert(field.into(), json!(entity.as_str()));
        }
        let mut request = Request::post(format!("{}/operations/{method}", self.base))
            .header(header::HOST, &self.authority)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = &self.token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request.body(Full::new(Bytes::from(Json::Object(input).to_string())));
        let (authority, timeout) = (self.authority.clone(), self.timeout);
        async move {
            // A request that cannot be built never reached the server.
            let request = request.map_err(|_| Unreachable)?;
            let body = tokio::time::timeout(timeout, exchange(&authority, request))
                .await
                .map_err(|_| Unreachable)?
                .ok_or(Unreachable)?;
            Ok(outcome(&body))
        }
    }
}

// shortcut: one connection per call; pool them (hyper-util's client, retries off) when call rates matter.
/// Why a diagram state call did not give an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiagramCallError {
    /// No answer, or none in time.
    Unreachable,
    /// The saved state changed since it was read; read it again (409).
    Conflict { current_version: String },
    /// The caller may not read or change this diagram, or its credential is not accepted (403).
    NotAllowed,
    /// The server refused the request or failed, with its message.
    Refused(String),
}

impl Http {
    /// `GET /diagrams/state?iri=`: diagram `iri`'s saved view state and its version (ADR-023).
    pub async fn read_diagram_state(
        &self,
        iri: &str,
    ) -> Result<DiagramStateRead, DiagramCallError> {
        let path = format!("/diagrams/state?iri={}", encode_query(iri));
        self.diagram_call(Request::get(path), Bytes::new()).await
    }

    /// `PUT /diagrams/state`: replaces the view state if it is still `request.expected_version`.
    pub async fn update_diagram_state(
        &self,
        request: &DiagramStateUpdateRequest,
    ) -> Result<DiagramStateUpdateResult, DiagramCallError> {
        let body =
            serde_json::to_vec(request).map_err(|e| DiagramCallError::Refused(e.to_string()))?;
        self.diagram_call(
            Request::put("/diagrams/state").header(header::CONTENT_TYPE, "application/json"),
            Bytes::from(body),
        )
        .await
    }

    /// `GET /diagrams/definition?iri=`: diagram `iri`'s saved type, membership and bindings.
    pub async fn read_diagram(&self, iri: &str) -> Result<DiagramRead, DiagramCallError> {
        self.diagram_call(
            Request::get(format!("/diagrams/definition?iri={}", encode_query(iri))),
            Bytes::new(),
        )
        .await
    }

    /// `POST /diagrams`: defines a new diagram; a conflict when it already is.
    pub async fn create_diagram(
        &self,
        request: &DiagramCreateRequest,
    ) -> Result<DiagramRead, DiagramCallError> {
        self.json_call(Request::post("/diagrams"), request).await
    }

    /// `GET /diagrams/members?iri=`: the elements diagram `iri` draws (ADR-023 step 8).
    pub async fn read_diagram_members(
        &self,
        iri: &str,
    ) -> Result<DiagramMembersRead, DiagramCallError> {
        self.diagram_call(
            Request::get(format!("/diagrams/members?iri={}", encode_query(iri))),
            Bytes::new(),
        )
        .await
    }

    /// `POST /diagrams/members`: adds elements if the membership is still
    /// `request.expected_version`.
    pub async fn add_diagram_members(
        &self,
        request: &DiagramMembersAddRequest,
    ) -> Result<DiagramMembersRead, DiagramCallError> {
        self.json_call(Request::post("/diagrams/members"), request)
            .await
    }

    /// `GET /diagrams/model?iri=`: diagram `iri`'s members as the model has them now, with the
    /// relationships among them.
    pub async fn read_diagram_model(
        &self,
        iri: &str,
    ) -> Result<DiagramModelRead, DiagramCallError> {
        self.diagram_call(
            Request::get(format!("/diagrams/model?iri={}", encode_query(iri))),
            Bytes::new(),
        )
        .await
    }

    /// `GET /model/search?text=&limit=`: model elements to add to a diagram.
    pub async fn search_model(
        &self,
        text: &str,
        limit: usize,
    ) -> Result<ModelSearchResult, DiagramCallError> {
        self.diagram_call(
            Request::get(format!(
                "/model/search?text={}&limit={limit}",
                encode_query(text)
            )),
            Bytes::new(),
        )
        .await
    }

    /// `POST /model/proposals`: the host's answer to a model change.
    pub async fn propose_model_change(
        &self,
        request: &ModelProposalRequest,
    ) -> Result<ModelProposalAnswer, DiagramCallError> {
        self.json_call(Request::post("/model/proposals"), request)
            .await
    }

    async fn json_call<T: serde::de::DeserializeOwned>(
        &self,
        request: hyper::http::request::Builder,
        body: &impl serde::Serialize,
    ) -> Result<T, DiagramCallError> {
        let body =
            serde_json::to_vec(body).map_err(|e| DiagramCallError::Refused(e.to_string()))?;
        self.diagram_call(
            request.header(header::CONTENT_TYPE, "application/json"),
            Bytes::from(body),
        )
        .await
    }

    async fn diagram_call<T: serde::de::DeserializeOwned>(
        &self,
        request: hyper::http::request::Builder,
        body: Bytes,
    ) -> Result<T, DiagramCallError> {
        let mut request = request.header(header::HOST, &self.authority);
        if let Some(token) = &self.token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = request
            .body(Full::new(body))
            .map_err(|e| DiagramCallError::Refused(e.to_string()))?;
        let (status, body) =
            tokio::time::timeout(self.timeout, exchange_status(&self.authority, request))
                .await
                .map_err(|_| DiagramCallError::Unreachable)?
                .ok_or(DiagramCallError::Unreachable)?;
        let json: Json = serde_json::from_slice(&body).unwrap_or_default();
        match status {
            200 => serde_json::from_slice(&body)
                .map_err(|e| DiagramCallError::Refused(format!("unexpected answer: {e}"))),
            403 => Err(DiagramCallError::NotAllowed),
            409 => Err(DiagramCallError::Conflict {
                current_version: json["current_version"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            }),
            _ => Err(DiagramCallError::Refused(
                json["error"]
                    .as_str()
                    .map_or_else(|| format!("status {status}"), str::to_owned),
            )),
        }
    }
}

/// `s` percent-encoded for a query value: everything but RFC 3986's unreserved characters.
fn encode_query(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn exchange_status(authority: &str, request: Request<Full<Bytes>>) -> Option<(u16, Bytes)> {
    let response = response(authority, request).await?;
    let status = response.status().as_u16();
    Some((
        status,
        response.into_body().collect().await.ok()?.to_bytes(),
    ))
}

/// The head of the answer; its body is still to be read.
async fn response(authority: &str, request: Request<Full<Bytes>>) -> Option<Response<Incoming>> {
    let stream = TcpStream::connect(authority).await.ok()?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.ok()?;
    tokio::spawn(connection);
    sender.send_request(request).await.ok()
}

async fn exchange(authority: &str, request: Request<Full<Bytes>>) -> Option<Bytes> {
    exchange_with_retry(authority, request)
        .await
        .map(|(body, _)| body)
}

async fn exchange_with_retry(
    authority: &str,
    request: Request<Full<Bytes>>,
) -> Option<(Bytes, Option<u64>)> {
    let response = response(authority, request).await?;
    let retry = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse().ok());
    Some((response.into_body().collect().await.ok()?.to_bytes(), retry))
}

fn lookup_outcome(body: &[u8], retry_after: Option<u64>) -> LookupOutcome {
    if let Ok(answer) = serde_json::from_slice::<Json>(body)
        && answer["ending"].as_str() == Some("failure")
        && let Some(name) = answer["outcome"].as_str().filter(|s| !s.is_empty())
    {
        return LookupOutcome::Unavailable {
            outcome: name.to_owned(),
            retry_after,
        };
    }
    LookupOutcome::Answer(outcome(body))
}

fn outcome(body: &[u8]) -> Outcome {
    let Ok(answer) = serde_json::from_slice::<Json>(body) else {
        return Outcome::Failed;
    };
    let text = |key: &str| answer[key].as_str().map(str::to_owned);
    match (
        answer["ending"].as_str(),
        answer["outcome"].as_str(),
        answer["reason"].as_str(),
    ) {
        (Some("result"), Some("ok"), _) => {
            found(&answer["value"]).map_or(Outcome::Failed, Outcome::Found)
        }
        (Some("result"), Some("not_found"), _) => Outcome::NotFound,
        (Some("refused"), _, Some("invalid_input")) => {
            Outcome::Refused(Refused::InvalidInput(Invalid {
                // A server from before `check` still names the refusal in its message.
                check: text("check").unwrap_or_else(|| "other".into()),
                field: text("field"),
                message: text("message").unwrap_or_default(),
            }))
        }
        (Some("refused"), _, Some("not_allowed")) => Outcome::Refused(Refused::NotAllowed),
        (Some("refused"), _, Some("unknown_operation")) => {
            Outcome::Refused(Refused::UnknownOperation)
        }
        _ => Outcome::Failed,
    }
}

fn found(value: &Json) -> Option<Answer> {
    match value {
        Json::Null => Some(Answer::Done),
        Json::String(id) => Some(Answer::Id(Id::from_text(id.as_str()))),
        Json::Object(_) => record(value).map(Answer::One),
        Json::Array(entities) => entities
            .iter()
            .map(record)
            .collect::<Option<_>>()
            .map(Answer::Many),
        _ => None,
    }
}

fn record(entity: &Json) -> Option<Record> {
    let ids = |ids: &Json| -> Option<Vec<Id>> {
        ids.as_array()?
            .iter()
            .map(|id| id.as_str().map(Id::from_text))
            .collect()
    };
    Some(Record {
        id: Id::from_text(entity["id"].as_str()?),
        entity_type: entity["type"].as_str()?.to_owned(),
        values: entity["values"]
            .as_object()?
            .iter()
            .map(|(name, v)| Some((name.clone(), json_value(v)?)))
            .collect::<Option<_>>()?,
        related: entity["related"]
            .as_object()?
            .iter()
            .map(|(role, related)| Some((role.clone(), ids(related)?)))
            .collect::<Option<_>>()?,
    })
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        Value::Text(t) => json!(t),
    }
}

fn json_value(v: &Json) -> Option<Value> {
    match v {
        Json::Bool(b) => Some(Value::Bool(*b)),
        Json::Number(n) => n.as_i64().map(Value::Int),
        Json::String(t) => Some(Value::Text(t.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_wire_ending_has_its_outcome() {
        let cases: [(&[u8], Outcome); 8] = [
            (
                br#"{"ending":"result","outcome":"ok","value":[]}"#,
                Outcome::Found(Answer::Many(vec![])),
            ),
            (
                br#"{"ending":"result","outcome":"ok","value":null}"#,
                Outcome::Found(Answer::Done),
            ),
            (
                br#"{"ending":"result","outcome":"ok","value":"M1"}"#,
                Outcome::Found(Answer::Id(Id::from_text("M1"))),
            ),
            (
                br#"{"ending":"result","outcome":"not_found"}"#,
                Outcome::NotFound,
            ),
            (
                br#"{"ending":"refused","reason":"invalid_input","message":"old server"}"#,
                Outcome::Refused(Refused::InvalidInput(Invalid {
                    check: "other".into(),
                    field: None,
                    message: "old server".into(),
                })),
            ),
            (
                br#"{"ending":"refused","reason":"not_allowed","message":"not allowed"}"#,
                Outcome::Refused(Refused::NotAllowed),
            ),
            (br#"{"ending":"failure"}"#, Outcome::Failed),
            (b"", Outcome::Failed),
        ];
        for (body, expected) in cases {
            assert_eq!(outcome(body), expected, "{}", String::from_utf8_lossy(body));
        }
        let malformed = br#"{"ending":"result","outcome":"ok","value":{"id":"M1"}}"#;
        assert_eq!(outcome(malformed), Outcome::Failed);
    }

    #[test]
    fn lookup_preserves_named_unavailability_but_not_plain_failure() {
        assert_eq!(
            lookup_outcome(br#"{"ending":"failure","outcome":"contention"}"#, Some(5)),
            LookupOutcome::Unavailable {
                outcome: "contention".into(),
                retry_after: Some(5)
            }
        );
        assert_eq!(
            lookup_outcome(br#"{"ending":"failure"}"#, Some(5)),
            LookupOutcome::Answer(Outcome::Failed)
        );
        assert_eq!(
            lookup_outcome(b"not json", None),
            LookupOutcome::Answer(Outcome::Failed)
        );
    }
}
