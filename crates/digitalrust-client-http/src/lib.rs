//! The client transport over HTTP (DUK §2): calls `POST /operations/{name}` of a server built with
//! `digitalrust-axum` and maps each answer onto [`Outcome`]. Needs a Tokio runtime.
//!
//! The answer's body decides the ending, not its status. A body that is not one of the wire's
//! endings (a 503 from admission, a proxy's page) is [`Outcome::Failed`]. No answer, or none in
//! time, is [`Unreachable`]. Nothing is retried: the runtime keeps a lost mutation pending.

use digitalrust_client_core::transport::{
    Answer, Call, Invalid, Outcome, Record, Refused, Transport, Unreachable,
};
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper::{Request, header};
use hyper_util::rt::TokioIo;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;
use tokio::net::TcpStream;

pub struct Http {
    authority: String,
    entity_fields: BTreeMap<&'static str, &'static str>,
    timeout: Duration,
}

impl Http {
    /// A server at `authority` (`host:port`), over plain HTTP, waiting up to 10 seconds per call.
    // shortcut: no TLS; add rustls (hyper-rustls) before a client reaches a server off a trusted network.
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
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

    /// How long a call waits for its whole answer before it is [`Unreachable`].
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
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
        let request = Request::post(format!("/operations/{method}"))
            .header(header::HOST, &self.authority)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(Json::Object(input).to_string())));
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
async fn exchange(authority: &str, request: Request<Full<Bytes>>) -> Option<Bytes> {
    let stream = TcpStream::connect(authority).await.ok()?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.ok()?;
    tokio::spawn(connection);
    let response = sender.send_request(request).await.ok()?;
    Some(response.into_body().collect().await.ok()?.to_bytes())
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
}
