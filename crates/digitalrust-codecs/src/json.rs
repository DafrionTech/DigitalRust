//! JSON codec (supports Aphrodites 1.13, 1.22).
//!
//! Input is one object: text as strings, integers as numbers. Anything else is refused.
//! Answers, one shape per ending:
//! - `{"ending":"result","outcome":"ok","value":V}`: `V` is `null`, an identifier, an entity
//!   `{"id","type","values":{..},"related":{role:[ids]}}`, or an array of entities (possibly empty).
//! - `{"ending":"result","outcome":"not_found"}`
//! - `{"ending":"refused","reason":"invalid_input"|"not_allowed"|"unknown_operation","message":".."}`;
//!   an invalid input adds `"check"`, a stable code for the check that refused it (the
//!   [`Refusal`](digitalrust_core::validation::Refusal) case in snake case, or `required`,
//!   `unknown_input`, `not_an_object`, `media_type`), and `"field"`, the value or
//!   role it names, when it names one.
//! - `{"ending":"failure"}`: nothing else, so no stored data or technical detail leaves (1.14).
//! - `{"ending":"failure","outcome":"contention"|"<role>_unavailable"}`: a failure worth trying again.

use crate::registry::Codec;
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{Ending, Input, Invalid, Output, Refused, View};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeSet;
use std::sync::Mutex;

pub struct JsonCodec;

impl Codec for JsonCodec {
    fn media_type(&self) -> &'static str {
        "application/json"
    }

    fn decode(&self, body: &[u8]) -> Result<Input, Invalid> {
        let Ok(Json::Object(fields)) = serde_json::from_slice(body) else {
            let message = "the body must be one JSON object";
            return Err(Invalid::new("not_an_object", None, message));
        };
        fields
            .into_iter()
            .map(|(name, value)| {
                let value = match value {
                    Json::String(t) => Value::Text(t),
                    Json::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap_or_default()),
                    Json::Bool(b) => Value::Bool(b),
                    _ => {
                        let message = format!("`{name}` must be text or a whole number");
                        return Err(Invalid::new("wrong_type", Some(&name), message));
                    }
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
                    Output::Entity(Some(view)) => entity(view),
                    Output::Entity(None) => unreachable!("answered as not found above"),
                    Output::Entities(views) => views.iter().map(entity).collect(),
                };
                json!({"ending": "result", "outcome": "ok", "value": value})
            }
            Ending::Refused(refused) => {
                let (reason, message) = match refused {
                    Refused::InvalidInput(invalid) => ("invalid_input", invalid.message.clone()),
                    Refused::NotAllowed => ("not_allowed", "not allowed".into()),
                    Refused::UnknownOperation(op) => {
                        ("unknown_operation", format!("no operation `{op}`"))
                    }
                };
                let mut answer = json!({"ending": "refused", "reason": reason, "message": message});
                if let Refused::InvalidInput(invalid) = refused {
                    answer["check"] = json!(invalid.check);
                    if let Some(field) = &invalid.field {
                        answer["field"] = json!(field);
                    }
                }
                answer
            }
            Ending::Failure => json!({"ending": "failure"}),
            Ending::Unavailable(outcome) => json!({"ending": "failure", "outcome": outcome}),
        };
        answer.to_string().into_bytes()
    }
}

/// The input as the JSON body [`JsonCodec::decode`] reads, for a call to another process.
pub fn encode_input(input: &Input) -> Vec<u8> {
    let fields: Map<String, Json> = input.iter().map(|(k, v)| (k.clone(), value(v))).collect();
    Json::Object(fields).to_string().into_bytes()
}

/// Reads an answer [`JsonCodec::encode`] wrote in another process. `None` when the body is not one.
pub fn decode_ending(body: &[u8]) -> Option<Ending> {
    let answer: Json = serde_json::from_slice(body).ok()?;
    let text = |name: &str| answer.get(name)?.as_str();
    Some(match (text("ending")?, text("outcome")) {
        ("result", Some("not_found")) => Ending::Result(Output::Entity(None)),
        ("result", Some("ok")) => Ending::Result(match &answer["value"] {
            Json::Null => Output::Nothing,
            Json::String(id) => Output::Id(Id::from_text(id)),
            Json::Array(views) => Output::Entities(views.iter().map(view).collect::<Option<_>>()?),
            one => Output::Entity(Some(view(one)?)),
        }),
        ("refused", _) => {
            let message = text("message").unwrap_or_default();
            Ending::Refused(match text("reason")? {
                "invalid_input" => Refused::InvalidInput(Invalid::new(
                    intern(text("check")?)?,
                    text("field"),
                    message,
                )),
                "not_allowed" => Refused::NotAllowed,
                "unknown_operation" => Refused::UnknownOperation(message.to_owned()),
                _ => return None,
            })
        }
        ("failure", None) => Ending::Failure,
        ("failure", Some(outcome)) => Ending::Unavailable(outcome.to_owned()),
        _ => return None,
    })
}

fn view(entity: &Json) -> Option<View> {
    let values = entity["values"]
        .as_object()?
        .iter()
        .map(|(k, v)| {
            let v = match v {
                Json::Bool(b) => Value::Bool(*b),
                Json::Number(n) => Value::Int(n.as_i64()?),
                Json::String(t) => Value::Text(t.clone()),
                _ => return None,
            };
            Some((k.clone(), v))
        })
        .collect::<Option<_>>()?;
    let related = entity["related"]
        .as_object()?
        .iter()
        .map(|(role, ids)| {
            let ids = ids.as_array()?.iter();
            let ids = ids.map(|i| Some(Id::from_text(i.as_str()?)));
            Some((role.clone(), ids.collect::<Option<_>>()?))
        })
        .collect::<Option<_>>()?;
    Some(View {
        id: Id::from_text(entity["id"].as_str()?),
        entity_type: intern(entity["type"].as_str()?)?,
        values,
        related,
    })
}

/// Entity types and checks are `'static` names; one from another process is leaked once.
/// Past a few hundred distinct names the answer is not read, so a peer cannot grow memory without end.
fn intern(name: &str) -> Option<&'static str> {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = names.get(name) {
        return Some(known);
    }
    if names.len() >= 512 {
        return None;
    }
    let leaked: &'static str = Box::leak(name.into());
    names.insert(leaked);
    Some(leaked)
}

fn entity(view: &View) -> Json {
    json!({
        "id": view.id.as_str(),
        "type": view.entity_type,
        "values": view.values.iter().map(|(k, v)| (k.clone(), value(v))).collect::<Map<_, _>>(),
        "related": view.related.iter().map(|(role, ids)| {
            (role.clone(), ids.iter().map(|i| json!(i.as_str())).collect())
        }).collect::<Map<_, _>>(),
    })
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

    /// Every `Refusal` answers with its own check and field.
    #[test]
    fn an_invalid_input_names_its_check_and_field() {
        use digitalrust_core::entity::{Restriction, ValueType};
        use digitalrust_core::id::Id;
        use digitalrust_core::validation::Refusal as R;
        let s = |t: &str| t.to_owned();
        let e = || Id::from_text("E");
        let cases = [
            (R::UnknownType(s("T")), "unknown_type", None),
            (R::AbstractType(s("T")), "abstract_type", None),
            (
                R::UnknownValue {
                    entity_type: s("T"),
                    value: s("v"),
                },
                "unknown_value",
                Some("v"),
            ),
            (
                R::WrongType {
                    value: s("v"),
                    expected: ValueType::Integer,
                },
                "wrong_type",
                Some("v"),
            ),
            (
                R::Restriction {
                    value: s("v"),
                    restriction: Restriction::MaxChars(20),
                },
                "restriction",
                Some("v"),
            ),
            (R::ReadOnly { value: s("v") }, "read_only", Some("v")),
            (
                R::ValueReference { value: s("v") },
                "value_reference",
                Some("v"),
            ),
            (
                R::UnknownRole {
                    entity_type: s("T"),
                    role: s("r"),
                },
                "unknown_role",
                Some("r"),
            ),
            (R::NotNavigable { role: s("r") }, "not_navigable", Some("r")),
            (
                R::WrongRelatedType {
                    role: s("r"),
                    expected: s("A"),
                    found: s("B"),
                },
                "wrong_related_type",
                Some("r"),
            ),
            (
                R::Multiplicity {
                    entity: e(),
                    role: s("r"),
                    min: 1,
                    max: Some(1),
                },
                "multiplicity",
                Some("r"),
            ),
            (
                R::Multiplicity {
                    entity: e(),
                    role: s("r"),
                    min: 1,
                    max: None,
                },
                "multiplicity",
                Some("r"),
            ),
            (R::Composition { role: s("r") }, "composition", Some("r")),
            (R::NotCreatable { role: s("r") }, "not_creatable", Some("r")),
            (R::NoSuchEntity(e()), "no_such_entity", None),
            (R::DefaultCycle(s("T")), "default_cycle", None),
            (
                R::OutOfScope {
                    rule: s("x"),
                    entity: s("T"),
                },
                "out_of_scope",
                None,
            ),
            (R::RuleCycle(s("x")), "rule_cycle", None),
        ];
        for (refusal, check, field) in cases {
            let ending = Ending::Refused(Refused::InvalidInput(refusal.clone().into()));
            let body: Json = serde_json::from_slice(&JsonCodec.encode(&ending)).unwrap();
            assert_eq!(body["message"], refusal.to_string());
            assert_eq!(body["check"], check, "{refusal:?}");
            assert_eq!(body["field"].as_str(), field, "{refusal:?}");
        }
        let decode = JsonCodec.decode(br#"{"year":1.5}"#).unwrap_err();
        assert_eq!(
            (decode.check, decode.field.as_deref()),
            ("wrong_type", Some("year"))
        );
        let decode = JsonCodec.decode(b"[]").unwrap_err();
        assert_eq!((decode.check, decode.field), ("not_an_object", None));
        let not_allowed = JsonCodec.encode(&Ending::Refused(Refused::NotAllowed));
        assert_eq!(
            not_allowed,
            br#"{"ending":"refused","message":"not allowed","reason":"not_allowed"}"#
        );
    }

    #[test]
    fn every_answer_reads_back_as_its_ending() {
        let view = View {
            id: Id::from_text("0042"),
            entity_type: "Customer",
            values: [
                ("lastName".to_owned(), Value::text("Lovelace")),
                ("age".to_owned(), Value::Int(36)),
            ]
            .into(),
            related: [("policies".to_owned(), vec![Id::from_text("0301")])].into(),
        };
        let endings = [
            Ending::Result(Output::Nothing),
            Ending::Result(Output::Id(Id::from_text("7"))),
            Ending::Result(Output::Entity(Some(view.clone()))),
            Ending::Result(Output::Entity(None)),
            Ending::Result(Output::Entities(vec![view])),
            Ending::Result(Output::Entities(vec![])),
            Ending::Refused(Refused::InvalidInput(Invalid::new(
                "restriction",
                Some("year"),
                "too long",
            ))),
            Ending::Refused(Refused::NotAllowed),
            Ending::Failure,
            Ending::Unavailable("contention".into()),
        ];
        for ending in endings {
            assert_eq!(decode_ending(&JsonCodec.encode(&ending)), Some(ending));
        }
        assert_eq!(decode_ending(b"{}"), None);
        let input = JsonCodec.decode(br#"{"n":"0042","k":3,"b":true}"#).unwrap();
        assert_eq!(JsonCodec.decode(&encode_input(&input)).unwrap(), input);
    }

    #[test]
    fn a_failure_answer_says_only_that_it_failed() {
        assert_eq!(
            JsonCodec.encode(&Ending::Failure),
            br#"{"ending":"failure"}"#
        );
    }
}
