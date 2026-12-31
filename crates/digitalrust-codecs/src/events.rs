//! Events as CloudEvents JSON, for networks with room for an envelope, and the AsyncAPI
//! description of declared event types (Aphrodites 2.9, 2.10).

use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::ValueType;
use digitalrust_core::event::{Event, EventType};
use digitalrust_core::id::Id;
use serde_json::{Map, Value as Json, json};

pub const CLOUDEVENTS_MEDIA_TYPE: &str = "application/cloudevents+json";

/// The event in CloudEvents 1.0 structured JSON, with `time` in RFC 3339.
pub fn to_cloudevent(event: &Event) -> String {
    let data: Map<String, Json> = event
        .data
        .iter()
        .map(|(k, v)| {
            let v = match v {
                Value::Bool(b) => json!(b),
                Value::Int(i) => json!(i),
                Value::Text(t) => json!(t),
            };
            (k.clone(), v)
        })
        .collect();
    json!({
        "specversion": "1.0",
        "id": event.id.as_str(),
        "source": event.source,
        "type": event.ty,
        "time": rfc3339(event.time),
        "datacontenttype": "application/json",
        "data": data,
    })
    .to_string()
}

/// Reads a CloudEvents JSON event from another machine. All five things of 2.9 are required.
pub fn from_cloudevent(body: &[u8]) -> Result<Event, String> {
    let Ok(Json::Object(ce)) = serde_json::from_slice(body) else {
        return Err("a CloudEvent must be one JSON object".into());
    };
    let text = |name: &str| match ce.get(name) {
        Some(Json::String(t)) if !t.is_empty() => Ok(t.clone()),
        _ => Err(format!("`{name}` must be non-empty text")),
    };
    if text("specversion")? != "1.0" {
        return Err("only CloudEvents 1.0 is read".into());
    }
    let mut data = Fields::new();
    match ce.get("data") {
        None => {}
        Some(Json::Object(fields)) => {
            for (name, value) in fields {
                let value = match value {
                    Json::String(t) => Value::Text(t.clone()),
                    Json::Bool(b) => Value::Bool(*b),
                    Json::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap_or_default()),
                    _ => {
                        return Err(format!(
                            "data `{name}` must be text, a whole number or a bool"
                        ));
                    }
                };
                data.insert(name.clone(), value);
            }
        }
        Some(_) => return Err("`data` must be an object of plain values".into()),
    }
    Ok(Event {
        id: Id::from_text(text("id")?),
        source: text("source")?,
        ty: text("type")?,
        time: parse_rfc3339(&text("time")?).ok_or("`time` must be RFC 3339")?,
        data,
    })
}

/// The AsyncAPI 3.0 description of the events a component sends (2.10): one channel, message and
/// send operation per declared event type. Each message is the whole structured CloudEvent, the
/// envelope as [`from_cloudevent`] requires it and the type's data, sent as `POST /events` with an
/// HTTP 2xx as the acknowledgement (`digitalrust_axum::events`).
pub fn asyncapi(title: &str, version: &str, types: &[EventType]) -> String {
    let mut channels = Map::new();
    let mut operations = Map::new();
    for ty in types {
        channels.insert(
            ty.name.into(),
            json!({
                "address": "/events",
                "messages": {ty.name: {"$ref": format!("#/components/messages/{}", ty.name)}},
            }),
        );
        operations.insert(
            format!("send_{}", ty.name),
            json!({
                "action": "send",
                "channel": {"$ref": format!("#/channels/{}", ty.name)},
                "description": "At least once and in any order; resent until the receiver answers 2xx.",
                "bindings": {"http": {"method": "POST"}},
            }),
        );
    }
    json!({
        "asyncapi": "3.0.0",
        "info": {"title": title, "version": version},
        "channels": channels,
        "operations": operations,
        "components": {"messages": messages(types)},
    })
    .to_string()
}

/// The AsyncAPI 3.0 description of the stream at `address` that tells a component's clients of
/// `types` (ADR-035): one channel with one message per type, each the whole structured CloudEvent.
pub fn asyncapi_stream(title: &str, version: &str, address: &str, types: &[EventType]) -> String {
    let refs: Map<String, Json> = types
        .iter()
        .map(|ty| {
            let to = format!("#/components/messages/{}", ty.name);
            (ty.name.to_owned(), json!({"$ref": to}))
        })
        .collect();
    json!({
        "asyncapi": "3.0.0",
        "info": {"title": title, "version": version},
        "channels": {"updates": {
            "address": address,
            "description": "Server-sent events: `event` is the type, `id` the identifier, `data` the CloudEvent.",
            "messages": refs,
        }},
        "operations": {"send_updates": {
            "action": "send",
            "channel": {"$ref": "#/channels/updates"},
            "description": "Only while connected, and only what the caller may read. Nothing is replayed: read again after each connection.",
            "bindings": {"http": {"method": "GET"}},
        }},
        "components": {"messages": messages(types)},
    })
    .to_string()
}

/// One message per type: the envelope as [`from_cloudevent`] requires it, and the type's data.
fn messages(types: &[EventType]) -> Map<String, Json> {
    let message = |ty: &EventType| {
        let properties: Map<String, Json> = ty
            .data
            .iter()
            .map(|(name, vt)| {
                let t = match vt {
                    ValueType::Text => "string",
                    ValueType::Integer => "integer",
                };
                (name.to_string(), json!({"type": t}))
            })
            .collect();
        let required: Vec<&str> = ty.data.iter().map(|(name, _)| *name).collect();
        json!({
            "name": ty.name,
            "contentType": CLOUDEVENTS_MEDIA_TYPE,
            "payload": {
                "type": "object",
                "required": ["specversion", "id", "source", "type", "time", "data"],
                "properties": {
                    "specversion": {"const": "1.0"},
                    "id": {"type": "string", "description": "With source, recognises a repeat."},
                    "source": {"type": "string", "format": "uri-reference"},
                    "type": {"const": ty.name},
                    "time": {"type": "string", "format": "date-time"},
                    "data": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
                },
            },
        })
    };
    types
        .iter()
        .map(|ty| (ty.name.to_owned(), message(ty)))
        .collect()
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for milliseconds since the Unix epoch.
pub(crate) fn rfc3339(ms: i64) -> String {
    let (days, ms) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(days);
    let s = ms / 1000;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        s / 3600,
        s / 60 % 60,
        s % 60,
        ms % 1000
    )
}

/// RFC 3339 with an optional fraction (kept to milliseconds) and `Z` or a `±HH:MM` offset.
pub(crate) fn parse_rfc3339(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    let num = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't') {
        return None;
    }
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if b[13] != b':' || b[16] != b':' || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    if h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut rest = t.get(19..)?;
    let mut ms = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let padded = format!("{:0<3}", &fraction[..digits.min(3)]);
        ms = padded.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && rest.as_bytes()[3] == b':' => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let part = |r: std::ops::Range<usize>| rest.get(r)?.parse::<i64>().ok();
            sign * (part(1..3)? * 60 + part(4..6)?)
        }
        _ => return None,
    };
    let seconds = days(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s - offset * 60;
    Some(seconds * 1000 + ms)
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian (H. Hinnant's algorithm).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The inverse of [`civil`].
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_round_trips_through_cloudevents_json() {
        let data = Fields::from([
            ("stars".to_owned(), Value::Int(4)),
            ("title".to_owned(), Value::text("Film \"One\"")),
            ("seen".to_owned(), Value::Bool(true)),
        ]);
        let event = Event::new("machine-a/filmology", "movie.rated", data);
        assert_eq!(from_cloudevent(to_cloudevent(&event).as_bytes()), Ok(event));
    }

    #[test]
    fn times_are_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(rfc3339(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(
            parse_rfc3339("2000-02-29T00:00:00.123Z"),
            Some(951_782_400_123)
        );
        assert_eq!(
            parse_rfc3339("2000-02-29T02:00:00.1234+02:00"),
            Some(951_782_400_123)
        );
        assert_eq!(parse_rfc3339("2000-02-29T00:00:00Z"), Some(951_782_400_000));
        for bad in [
            "2000-02-29",
            "2000-02-29T00:00:00",
            "2000-13-01T00:00:00Z",
            "x",
            "2000-02-29T00:00:0éZ",
            "2000-02-29T00:00:00+0é:0",
        ] {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_incomplete_cloudevent_is_refused() {
        let ok = r#"{"specversion":"1.0","id":"1","source":"a","type":"t","time":"1970-01-01T00:00:00Z"}"#;
        assert!(from_cloudevent(ok.as_bytes()).is_ok());
        for missing in ["id", "source", "type", "time"] {
            let mut ce: Map<String, Json> = serde_json::from_str(ok).unwrap();
            ce.remove(missing);
            assert!(from_cloudevent(Json::Object(ce).to_string().as_bytes()).is_err());
        }
        let nested = ok.replace('}', r#","data":{"x":[1]}}"#);
        assert!(from_cloudevent(nested.as_bytes()).is_err());
    }

    #[test]
    fn asyncapi_describes_each_declared_type() {
        let types = [EventType {
            name: "movie.rated",
            data: &[("stars", ValueType::Integer)],
        }];
        let doc: Json = serde_json::from_str(&asyncapi("Filmology", "0.1.0", &types)).unwrap();
        assert_eq!(doc["asyncapi"], "3.0.0");
        assert_eq!(doc["channels"]["movie.rated"]["address"], "/events");
        let send = &doc["operations"]["send_movie.rated"];
        assert_eq!(send["bindings"]["http"]["method"], "POST");
        let payload = &doc["components"]["messages"]["movie.rated"]["payload"];
        assert_eq!(payload["properties"]["type"]["const"], "movie.rated");
        assert_eq!(payload["required"].as_array().unwrap().len(), 6);
        assert_eq!(
            payload["properties"]["data"]["properties"]["stars"]["type"],
            "integer"
        );
    }
}
