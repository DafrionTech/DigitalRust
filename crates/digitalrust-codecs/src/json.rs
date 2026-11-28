//! JSON codec (supports Aphrodites 1.13, 1.22).
//!
//! Input is one object: text as strings, integers as numbers. Anything else is refused.
//! Answers, one shape per ending:
//! - `{"ending":"result","outcome":"ok","value":V}`: `V` is `null`, an identifier, or an entity
//!   `{"id","type","values":{..},"related":{role:[ids]}}`.
//! - `{"ending":"result","outcome":"not_found"}`
//! - `{"ending":"refused","reason":"invalid_input"|"not_allowed"|"unknown_operation","message":".."}`;
//!   an invalid input adds `"check"`, a stable code for the check that refused it (the
//!   [`Refusal`](digitalrust_core::validation::Refusal) case in snake case, or `required`,
//!   `unknown_input`, `not_an_object`, `media_type`, else `other`), and `"field"`, the value or
//!   role it names, when it names one.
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
                let mut answer = json!({"ending": "refused", "reason": reason, "message": message});
                if let Refused::InvalidInput(m) = refused {
                    let (check, field) = check(m);
                    answer["check"] = json!(check);
                    if let Some(field) = field {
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

/// Message shapes: the text before the first name, how the text after it starts, the check, and
/// which backticked part is the field.
// shortcut: recovers the check from the message because `Refused::InvalidInput` keeps only text;
// carry the `Refusal` in it once the dispatcher can (Step 2), and drop this table.
const CHECKS: &[(&str, &str, &str, Option<usize>)] = &[
    ("", " has no value ", "unknown_value", Some(3)),
    ("", " must be ", "wrong_type", Some(1)),
    ("", " breaks ", "restriction", Some(1)),
    ("", " is read-only", "read_only", Some(1)),
    ("", " is a value reference", "value_reference", Some(1)),
    ("", " has no role ", "unknown_role", Some(3)),
    ("role ", " cannot be followed", "not_navigable", Some(1)),
    ("role ", " needs ", "wrong_related_type", Some(1)),
    ("", " needs ", "multiplicity", Some(3)),
    ("", " is an owned child", "composition", Some(1)),
    (
        "entities cannot be created through ",
        "",
        "not_creatable",
        Some(1),
    ),
    ("unknown entity type ", "", "unknown_type", None),
    ("", " is abstract", "abstract_type", None),
    ("no entity ", "", "no_such_entity", None),
    ("the defaults of ", " do not end", "default_cycle", None),
    ("rule ", " does not declare ", "out_of_scope", None),
    ("rule ", " keeps triggering", "rule_cycle", None),
    ("", " has no input ", "unknown_input", Some(3)),
    ("", " is required", "required", Some(1)),
    ("no codec for media type ", "", "media_type", None),
    (
        "the body must be one JSON object",
        "",
        "not_an_object",
        None,
    ),
];

fn check(message: &str) -> (&'static str, Option<&str>) {
    let parts: Vec<&str> = message.split('`').collect();
    let after = parts.get(2).copied().unwrap_or("");
    CHECKS
        .iter()
        .find(|(before, starts, ..)| parts[0] == *before && after.starts_with(starts))
        .map_or(("other", None), |&(_, _, check, field)| {
            (check, field.and_then(|i| parts.get(i).copied()))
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

    /// Guards the message table: every `Refusal` message gives its check and field.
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
            let ending = Ending::Refused(Refused::InvalidInput(refusal.to_string()));
            let body: Json = serde_json::from_slice(&JsonCodec.encode(&ending)).unwrap();
            assert_eq!(body["message"], refusal.to_string());
            assert_eq!(body["check"], check, "{refusal:?}");
            assert_eq!(body["field"].as_str(), field, "{refusal:?}");
        }
        let decode = JsonCodec.decode(br#"{"year":1.5}"#).unwrap_err();
        assert_eq!(super::check(&decode), ("wrong_type", Some("year")));
        let unknown_input = "`create_date` has no input `month`";
        assert_eq!(
            super::check(unknown_input),
            ("unknown_input", Some("month"))
        );
        assert_eq!(
            super::check("`year` is required"),
            ("required", Some("year"))
        );
        assert_eq!(super::check("odd"), ("other", None));
        let not_allowed = JsonCodec.encode(&Ending::Refused(Refused::NotAllowed));
        assert_eq!(
            not_allowed,
            br#"{"ending":"refused","message":"not allowed","reason":"not_allowed"}"#
        );
    }

    #[test]
    fn a_failure_answer_says_only_that_it_failed() {
        assert_eq!(
            JsonCodec.encode(&Ending::Failure),
            br#"{"ending":"failure"}"#
        );
    }
}
