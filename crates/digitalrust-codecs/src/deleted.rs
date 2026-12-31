//! A deleted entity set aside, as the JSON a store keeps of it (ADR-035).

use digitalrust_core::concept::Value;
use digitalrust_core::entity::{Entity, Model};
use digitalrust_core::graph::{Deleted, Link};
use digitalrust_core::id::Id;
use serde_json::{Map, Value as Json, json};

/// What `deleted` holds beside its identifier and time: its entities, with every value, and links.
pub fn to_json(model: &Model, deleted: &Deleted) -> String {
    let entity = |e: &Entity| {
        let values: Map<String, Json> = model
            .values(e.entity_type())
            .filter_map(|d| {
                let value = match e.get(d.name)? {
                    Value::Bool(b) => json!(b),
                    Value::Int(i) => json!(i),
                    Value::Text(t) => json!(t),
                };
                Some((d.name.to_owned(), value))
            })
            .collect();
        json!({"id": e.id().as_str(), "type": e.entity_type(), "values": values})
    };
    let link = |l: &Link| {
        json!({
            "relationship": l.relationship,
            "parent": l.parent.as_str(),
            "child": l.child.as_str(),
        })
    };
    json!({
        "entities": deleted.entities.iter().map(entity).collect::<Vec<_>>(),
        "links": deleted.links.iter().map(link).collect::<Vec<_>>(),
    })
    .to_string()
}

/// Reads [`to_json`] back. What no longer fits `model` gives a [`Deleted`] without entities: it
/// cannot be brought back, and is still erased in time.
pub fn from_json(model: &'static Model, id: Id, at: i64, body: &str) -> Deleted {
    let empty = Deleted {
        id: id.clone(),
        at,
        entities: Vec::new(),
        links: Default::default(),
    };
    let read = || {
        let body: Json = serde_json::from_str(body).ok()?;
        let text = |v: &Json| v.as_str().map(str::to_owned);
        let entity = |e: &Json| {
            let values = e["values"].as_object()?.iter().map(|(name, v)| {
                let value = match v {
                    Json::String(t) => Value::Text(t.clone()),
                    Json::Bool(b) => Value::Bool(*b),
                    v => Value::Int(v.as_i64()?),
                };
                Some((name.clone(), value))
            });
            let id = Id::from_text(text(&e["id"])?);
            model
                .restore(e["type"].as_str()?, id, values.collect::<Option<_>>()?)
                .ok()
        };
        let link = |l: &Json| {
            let name = l["relationship"].as_str()?;
            Some(Link {
                relationship: model.relationships.iter().find(|r| r.name == name)?.name,
                parent: Id::from_text(text(&l["parent"])?),
                child: Id::from_text(text(&l["child"])?),
            })
        };
        Some(Deleted {
            id,
            at,
            entities: body["entities"]
                .as_array()?
                .iter()
                .map(entity)
                .collect::<Option<_>>()?,
            links: body["links"]
                .as_array()?
                .iter()
                .map(link)
                .collect::<Option<_>>()?,
        })
    };
    read().unwrap_or(empty)
}
