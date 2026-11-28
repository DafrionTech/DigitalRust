//! Reports as evidence events: CloudEvents JSON exactly per `Aphrodites_3_Schemas/evidence.schema.json`
//! (Aphrodites 4.1, 4.2).
//!
//! The report [`Event`] is flat (`digitalrust_runtime::reporting`): `period.start` and `period.end`
//! become the nested `period`, and the times `observed_at` and `period.*`, held as milliseconds,
//! become RFC 3339 text.

use crate::events::{parse_rfc3339, rfc3339};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::event::Event;
use digitalrust_core::id::Id;
use serde_json::{Map, Value as Json, json};

const TIMES: [&str; 3] = ["observed_at", "period.start", "period.end"];

/// Per report type: its required data fields, then its optional ones.
const KINDS: [(&str, &[&str], &[&str]); 3] = [
    (
        "org.freetakteam.aphrodites.measure.v1",
        &[
            "binding",
            "instance",
            "metric",
            "value",
            "datatype",
            "unit",
            "observed_at",
            "record_id",
            "revision",
            "origin",
        ],
        &["period.start", "period.end", "supersedes_digest"],
    ),
    (
        "org.freetakteam.aphrodites.lifecycle.v1",
        &[
            "binding",
            "build",
            "instance",
            "deployment",
            "state",
            "observed_at",
            "origin",
        ],
        &["reason", "revision", "supersedes_digest"],
    ),
    (
        "org.freetakteam.aphrodites.change.v1",
        &[
            "binding",
            "instance",
            "change",
            "class",
            "step",
            "revision",
            "observed_at",
            "origin",
        ],
        &["reason", "supersedes_digest"],
    ),
];

/// The report addressed to `twin`, as the evidence schema states it.
pub fn encode(event: &Event, twin: &str) -> Vec<u8> {
    write(event, twin, &[])
}

/// [`encode`] for the existing twin host, which refuses `binding` and `instance` (reference §3).
pub fn encode_compatible(event: &Event, twin: &str) -> Vec<u8> {
    write(event, twin, &["binding", "instance"])
}

fn write(event: &Event, twin: &str, leave_out: &[&str]) -> Vec<u8> {
    let mut data = Map::new();
    let mut period = Map::new();
    for (key, value) in &event.data {
        if leave_out.contains(&key.as_str()) {
            continue;
        }
        let value = match value {
            Value::Int(ms) if TIMES.contains(&key.as_str()) => json!(time(*ms)),
            Value::Int(i) => json!(i),
            Value::Bool(b) => json!(b),
            Value::Text(t) => json!(t),
        };
        match key.strip_prefix("period.") {
            Some(part) => period.insert(part.to_owned(), value),
            None => data.insert(key.clone(), value),
        };
    }
    if !period.is_empty() {
        data.insert("period".into(), Json::Object(period));
    }
    json!({
        "specversion": "1.0",
        "id": event.id.as_str(),
        "source": event.source,
        "type": event.ty,
        "time": time(event.time),
        "twin": twin,
        "datacontenttype": "application/json",
        "data": data,
    })
    .to_string()
    .into_bytes()
}

/// Whole seconds without a fraction, as the schema's examples write them.
fn time(ms: i64) -> String {
    let t = rfc3339(ms);
    match t.strip_suffix(".000Z") {
        Some(whole) => format!("{whole}Z"),
        None => t,
    }
}

/// Reads an evidence event: the report and the twin it is addressed to. Any field the schema does
/// not allow, or a missing required one, refuses it.
// shortcut: field patterns (digest, key, decimal, enums) are not checked; check them when a receiver takes reports from untrusted sources.
pub fn decode(body: &[u8]) -> Result<(Event, String), String> {
    let Ok(Json::Object(ce)) = serde_json::from_slice(body) else {
        return Err("an evidence event must be one JSON object".into());
    };
    for key in ce.keys() {
        let known = [
            "specversion",
            "id",
            "source",
            "type",
            "time",
            "twin",
            "datacontenttype",
            "data",
        ];
        if !known.contains(&key.as_str()) {
            return Err(format!("unknown field `{key}`"));
        }
    }
    let text = |name: &str| match ce.get(name) {
        Some(Json::String(t)) if !t.is_empty() => Ok(t.clone()),
        _ => Err(format!("`{name}` must be non-empty text")),
    };
    if text("specversion")? != "1.0" {
        return Err("`specversion` must be 1.0".into());
    }
    if ce.contains_key("datacontenttype") && text("datacontenttype")? != "application/json" {
        return Err("`datacontenttype` must be application/json".into());
    }
    let ty = text("type")?;
    let Some((_, required, optional)) = KINDS.iter().find(|(name, ..)| *name == ty) else {
        return Err(format!("`{ty}` is not a report type"));
    };
    let Some(Json::Object(fields)) = ce.get("data") else {
        return Err("`data` must be an object".into());
    };
    let mut data = Fields::new();
    for (key, value) in fields {
        match (key.as_str(), value) {
            ("period", Json::Object(period)) => {
                for (part, value) in period {
                    data.insert(
                        format!("period.{part}"),
                        plain(&format!("period.{part}"), value)?,
                    );
                }
            }
            _ => {
                data.insert(key.clone(), plain(key, value)?);
            }
        }
    }
    for key in data.keys() {
        if !required.contains(&key.as_str()) && !optional.contains(&key.as_str()) {
            return Err(format!("`{ty}` has no field `{key}`"));
        }
    }
    if let Some(missing) = required.iter().find(|k| !data.contains_key(**k)) {
        return Err(format!("`{ty}` needs `{missing}`"));
    }
    if data.contains_key("period.start") != data.contains_key("period.end") {
        return Err("`period` needs `start` and `end`".into());
    }
    let event = Event {
        id: Id::from_text(text("id")?),
        source: text("source")?,
        time: parse_rfc3339(&text("time")?).ok_or("`time` must be RFC 3339")?,
        ty,
        data,
    };
    Ok((event, text("twin")?))
}

/// Every report field is text; a time becomes milliseconds.
fn plain(key: &str, value: &Json) -> Result<Value, String> {
    let Json::String(t) = value else {
        return Err(format!("`{key}` must be text"));
    };
    if t.is_empty() {
        return Err(format!("`{key}` must be non-empty text"));
    }
    if TIMES.contains(&key) {
        return parse_rfc3339(t)
            .map(Value::Int)
            .ok_or_else(|| format!("`{key}` must be RFC 3339"));
    }
    Ok(Value::text(t))
}
