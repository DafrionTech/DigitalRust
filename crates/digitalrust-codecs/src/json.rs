//! JSON codec (supports Aphrodites 1.13, 1.22).
//!
//! Input is one object: text as strings, integers as numbers. Anything else is refused.
//! Answers, one shape per ending:
//! - `{"ending":"result","outcome":"ok","value":V}`: `V` is `null`, an identifier, or an entity
//!   `{"id","type","values":{..},"related":{role:[ids]}}`.
//! - `{"ending":"result","outcome":"not_found"}`
//! - `{"ending":"refused","reason":"invalid_input"|"not_allowed"|"unknown_operation","message":".."}`
//! - `{"ending":"failure"}`: nothing else, so no stored data or technical detail leaves (1.14).
//! - `{"ending":"failure","outcome":"contention"|"<role>_unavailable"}`: a failure worth trying again.
//!
//! shortcut: no RFC 8785 canonical bytes yet; add them when digests need them (Step 2).

use crate::registry::Codec;
use digitalrust_core::concept::Value;
use digitalrust_core::operation::{Ending, Input, Output, Refused};
use serde_json::{Map, Value as Json, json};

pub struct JsonCodec;

impl Codec for JsonCodec {
    fn media_type(&self) -> &'static str {
        "application/json"
    }

    fn decode(&self, body: &[u8]) -> Result<Input, String> {
        let Ok(Json::Object(fields)) = serde_json::from_slice(body) else {
            return Err("the body must be one JSON object".into());
        };
        fields
            .into_iter()
            .map(|(name, value)| {
                let value = match value {
                    Json::String(t) => Value::Text(t),
                    Json::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap_or_default()),
                    Json::Bool(b) => Value::Bool(b),
                    _ => return Err(format!("`{name}` must be text or a whole number")),
                };
                Ok((name, value))
            })
            .collect()
    }

    fn encode(&self, ending: &Ending) -> Vec<u8> {
        let answer = match ending {
            Ending::Result(Output::Entity(None)) => {
                json!({"ending": "result", "outcome": "not_found"})
            }
            Ending::Result(output) => {
                let value = match output {
                    Output::Nothing => Json::Null,
                    Output::Id(id) => json!(id.as_str()),
                    Output::Entity(Some(view)) => json!({
                        "id": view.id.as_str(),
                        "type": view.entity_type,
                        "values": view.values.iter().map(|(k, v)| (k.clone(), value(v))).collect::<Map<_, _>>(),
                        "related": view.related.iter().map(|(role, ids)| {
                            (role.clone(), ids.iter().map(|i| json!(i.as_str())).collect())
                        }).collect::<Map<_, _>>(),
                    }),
                    Output::Entity(None) => unreachable!("answered as not found above"),
                };
                json!({"ending": "result", "outcome": "ok", "value": value})
            }
            Ending::Refused(refused) => {
                let (reason, message) = match refused {
                    Refused::InvalidInput(m) => ("invalid_input", m.clone()),
                    Refused::NotAllowed => ("not_allowed", "not allowed".into()),
                    Refused::UnknownOperation(op) => {
                        ("unknown_operation", format!("no operation `{op}`"))
                    }
                };
                json!({"ending": "refused", "reason": reason, "message": message})
            }
            Ending::Failure => json!({"ending": "failure"}),
            Ending::Unavailable(outcome) => json!({"ending": "failure", "outcome": outcome}),
        };
        answer.to_string().into_bytes()
    }
}

fn value(v: &Value) -> Json {
    match v {
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        Value::Text(t) => json!(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_text_and_integers_only() {
        let input = JsonCodec
            .decode(br#"{"name":"Film","runtime":30}"#)
            .unwrap();
        assert_eq!(input["name"], Value::text("Film"));
        assert_eq!(input["runtime"], Value::Int(30));
        for bad in [
            &b"[1]"[..],
            b"{\"year\":19.5}",
            b"{\"x\":null}",
            b"not json",
        ] {
            assert!(JsonCodec.decode(bad).is_err());
        }
    }

    #[test]
    fn a_failure_answer_says_only_that_it_failed() {
        assert_eq!(
            JsonCodec.encode(&Ending::Failure),
            br#"{"ending":"failure"}"#
        );
    }
}
