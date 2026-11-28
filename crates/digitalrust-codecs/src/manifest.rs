//! Reads a manifest written as JSON (`aphrodites/manifest/v1`; Aphrodites 2.2).
//!
//! The component part is checked as the schema states it. The binding part is a Step 3 matter: it is
//! accepted and not read, so a missing or invalid binding never refuses a component (3.3).

use digitalrust_core::manifest::{Level, Manifest, Needs};
use serde_json::{Map, Value as Json};

/// The manifest's component part, or what makes it invalid.
pub fn read(body: &[u8]) -> Result<Manifest, String> {
    let Ok(Json::Object(document)) = serde_json::from_slice(body) else {
        return Err("a manifest is one JSON object".into());
    };
    only(
        &document,
        "the manifest",
        &["schema", "component", "binding"],
    )?;
    if document.get("schema").and_then(Json::as_str) != Some("aphrodites/manifest/v1") {
        return Err("`schema` must be `aphrodites/manifest/v1`".into());
    }
    let part = object(&document, "component")?;
    only(
        part,
        "component",
        &["id", "name", "version", "needs", "operations"],
    )?;
    let needs = object(part, "needs")?;
    only(needs, "component.needs", &["specification", "level"])?;
    let level = text(needs, "level")?;
    let Json::Array(operations) = part.get("operations").ok_or("`operations` is required")? else {
        return Err("`operations` must be an array".into());
    };
    let operations = operations
        .iter()
        .map(|op| {
            let Json::Object(op) = op else {
                return Err("each operation must be an object".to_owned());
            };
            only(op, "an operation", &["name"])?;
            text(op, "name")
        })
        .collect::<Result<_, _>>()?;
    Ok(Manifest {
        id: text(part, "id")?,
        name: text(part, "name")?,
        version: text(part, "version")?,
        needs: Needs {
            specification: text(needs, "specification")?,
            level: Level::parse(&level).ok_or(format!("`level` `{level}` is not a level"))?,
        },
        operations,
    })
}

fn only(object: &Map<String, Json>, what: &str, allowed: &[&str]) -> Result<(), String> {
    match object.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(extra) => Err(format!("{what} has no field `{extra}`")),
        None => Ok(()),
    }
}

fn object<'a>(parent: &'a Map<String, Json>, name: &str) -> Result<&'a Map<String, Json>, String> {
    match parent.get(name) {
        Some(Json::Object(o)) => Ok(o),
        Some(_) => Err(format!("`{name}` must be an object")),
        None => Err(format!("`{name}` is required")),
    }
}

fn text(parent: &Map<String, Json>, name: &str) -> Result<String, String> {
    match parent.get(name) {
        Some(Json::String(t)) if !t.is_empty() => Ok(t.clone()),
        Some(_) => Err(format!("`{name}` must be non-empty text")),
        None => Err(format!("`{name}` is required")),
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use digitalrust_core::manifest::Level;
    use serde_json::{Value, json};

    macro_rules! example {
        ($file:literal) => {
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/",
                $file
            ))
        };
    }

    #[test]
    fn reads_the_valid_examples_and_ignores_their_binding() {
        let only = read(example!("manifest-component-only.json")).unwrap();
        assert_eq!(only.id, "customer-inquiry");
        assert_eq!(only.needs.level, Level::C);
        assert_eq!(only.operations, ["inquire_customer"]);
        let bound = read(example!("manifest-customer-inquiry.json")).unwrap();
        assert_eq!(bound.needs.level, Level::T3);
        assert_eq!(
            read(example!("manifest-filmology.json")).unwrap().version,
            "1.0.0"
        );
    }

    #[test]
    fn refuses_an_invalid_component_part() {
        let valid: Value =
            serde_json::from_slice(example!("manifest-component-only.json")).unwrap();
        let without = |change: &dyn Fn(&mut Value)| {
            let mut m = valid.clone();
            change(&mut m);
            read(m.to_string().as_bytes())
        };
        for bad in [
            without(&|m| drop(m["component"].as_object_mut().unwrap().remove("version"))),
            without(&|m| m["component"]["version"] = json!("")),
            without(&|m| m["component"]["needs"]["level"] = json!("T9")),
            without(&|m| m["component"]["owner"] = json!("x")),
            without(&|m| m["component"]["operations"] = json!([{"name": 1}])),
            without(&|m| m["schema"] = json!("aphrodites/manifest/v0")),
        ] {
            assert!(bad.is_err(), "{bad:?}");
        }
        // A binding is not read, so whatever it holds the component part stands.
        assert!(without(&|m| m["binding"] = json!({"twin": 1})).is_ok());
    }
}
