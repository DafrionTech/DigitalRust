//! Reads a manifest written as JSON (`aphrodites/manifest/v1`; Aphrodites 2.2).
//!
//! Both parts are checked as the schema states them. An invalid component part refuses the manifest;
//! a missing or invalid binding leaves it unbound and never refuses it (3.3).

use digitalrust_core::manifest::{
    Binding, Class, Control, ControlRule, Level, Manifest, Measure, Metamodel, Needs,
};
use serde_json::{Map, Value as Json};

/// The manifest's component part, or what makes it invalid.
pub fn read(body: &[u8]) -> Result<Manifest, String> {
    read_with_control(body).map(|(manifest, _)| manifest)
}

/// [`read`], and `binding.control` when the binding is valid and has one.
pub fn read_with_control(body: &[u8]) -> Result<(Manifest, Option<Control>), String> {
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
    // Why a binding is invalid is not kept: an unbound component says only that it is unbound.
    let (binding, control) = match document.get("binding") {
        Some(Json::Object(b)) => binding(b).map_or((None, None), |(b, c)| (Some(b), c)),
        _ => (None, None),
    };
    let manifest = Manifest {
        id: text(part, "id")?,
        name: text(part, "name")?,
        version: text(part, "version")?,
        needs: Needs {
            specification: text(needs, "specification")?,
            level: Level::parse(&level).ok_or(format!("`level` `{level}` is not a level"))?,
        },
        operations,
        binding,
    };
    Ok((manifest, control))
}

fn binding(part: &Map<String, Json>) -> Result<(Binding, Option<Control>), String> {
    only(
        part,
        "binding",
        &[
            "twin",
            "metamodel",
            "model_revision",
            "element",
            "input_digest",
            "build_digest",
            "measures",
            "control",
        ],
    )?;
    let metamodel = object(part, "metamodel")?;
    only(metamodel, "binding.metamodel", &["name", "version"])?;
    let measures = match part.get("measures") {
        None => Vec::new(),
        Some(Json::Array(measures)) => measures
            .iter()
            .map(|m| {
                let Json::Object(m) = m else {
                    return Err("each measure must be an object".to_owned());
                };
                only(
                    m,
                    "a measure",
                    &["key", "element", "property", "unit", "datatype"],
                )?;
                Ok(Measure {
                    key: key(m)?,
                    element: text(m, "element")?,
                    property: text(m, "property")?,
                    unit: text(m, "unit")?,
                    datatype: text(m, "datatype")?,
                })
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("`measures` must be an array".into()),
    };
    let control = match part.get("control") {
        None => None,
        Some(Json::Object(c)) => Some(control(c)?),
        Some(_) => return Err("`control` must be an object".into()),
    };
    let binding = Binding {
        twin: text(part, "twin")?,
        metamodel: Metamodel {
            name: text(metamodel, "name")?,
            version: text(metamodel, "version")?,
        },
        model_revision: text(part, "model_revision")?,
        element: text(part, "element")?,
        input_digest: digest(part, "input_digest")?,
        build_digest: digest(part, "build_digest")?,
        measures,
    };
    Ok((binding, control))
}

fn control(part: &Map<String, Json>) -> Result<Control, String> {
    only(
        part,
        "binding.control",
        &["classes", "settings", "rules", "proof"],
    )?;
    let classes: Vec<Class> = array(part, "classes")?
        .iter()
        .map(|c| {
            c.as_str()
                .and_then(Class::parse)
                .ok_or_else(|| "each class must be L1, L2 or L3".to_owned())
        })
        .collect::<Result<_, _>>()?;
    if classes.is_empty() || (1..classes.len()).any(|i| classes[..i].contains(&classes[i])) {
        return Err("`classes` must name each class at most once, and at least one".into());
    }
    let settings = match part.get("settings") {
        None => Vec::new(),
        Some(_) => array(part, "settings")?
            .iter()
            .map(|s| match s {
                Json::String(t) if !t.is_empty() => Ok(t.clone()),
                _ => Err("each setting must be non-empty text".to_owned()),
            })
            .collect::<Result<_, _>>()?,
    };
    let rules = match part.get("rules") {
        None => Vec::new(),
        Some(_) => array(part, "rules")?
            .iter()
            .map(|r| {
                let Json::Object(r) = r else {
                    return Err("each rule must be an object".to_owned());
                };
                only(r, "a rule", &["key", "element", "kind"])?;
                let kind = text(r, "kind")?;
                if !["production", "integrity", "derivation", "reaction"].contains(&kind.as_str()) {
                    return Err(format!("rule kind `{kind}` is not a kind"));
                }
                Ok(ControlRule {
                    key: key(r)?,
                    element: text(r, "element")?,
                    kind,
                })
            })
            .collect::<Result<_, _>>()?,
    };
    Ok(Control {
        classes,
        settings,
        rules,
        proof: text(part, "proof")?,
    })
}

fn array<'a>(parent: &'a Map<String, Json>, name: &str) -> Result<&'a Vec<Json>, String> {
    match parent.get(name) {
        Some(Json::Array(a)) => Ok(a),
        Some(_) => Err(format!("`{name}` must be an array")),
        None => Err(format!("`{name}` is required")),
    }
}

/// `sha256:` and 64 lowercase hex digits.
pub(crate) fn digest(parent: &Map<String, Json>, name: &str) -> Result<String, String> {
    let t = text(parent, name)?;
    match t.strip_prefix("sha256:") {
        Some(hex)
            if hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            Ok(t)
        }
        _ => Err(format!("`{name}` must be a sha256 digest")),
    }
}

/// `^[a-z][a-z0-9_.-]*$`
fn key(parent: &Map<String, Json>) -> Result<String, String> {
    let k = text(parent, "key")?;
    let mut bytes = k.bytes();
    let first = bytes.next().is_some_and(|b| b.is_ascii_lowercase());
    if first && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-')) {
        Ok(k)
    } else {
        Err(format!("`{k}` is not a binding key"))
    }
}

pub(crate) fn only(object: &Map<String, Json>, what: &str, allowed: &[&str]) -> Result<(), String> {
    match object.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(extra) => Err(format!("{what} has no field `{extra}`")),
        None => Ok(()),
    }
}

pub(crate) fn object<'a>(
    parent: &'a Map<String, Json>,
    name: &str,
) -> Result<&'a Map<String, Json>, String> {
    match parent.get(name) {
        Some(Json::Object(o)) => Ok(o),
        Some(_) => Err(format!("`{name}` must be an object")),
        None => Err(format!("`{name}` is required")),
    }
}

pub(crate) fn text(parent: &Map<String, Json>, name: &str) -> Result<String, String> {
    match parent.get(name) {
        Some(Json::String(t)) if !t.is_empty() => Ok(t.clone()),
        Some(_) => Err(format!("`{name}` must be non-empty text")),
        None => Err(format!("`{name}` is required")),
    }
}

#[cfg(test)]
mod tests {
    use super::{read, read_with_control};
    use digitalrust_core::manifest::Class;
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
    fn reads_the_valid_examples_and_their_binding() {
        let only = read(example!("manifest-component-only.json")).unwrap();
        assert_eq!(only.id, "customer-inquiry");
        assert_eq!(only.needs.level, Level::C);
        assert_eq!(only.operations, ["inquire_customer"]);
        assert_eq!(only.binding, None);
        let bound = read(example!("manifest-customer-inquiry.json")).unwrap();
        assert_eq!(bound.needs.level, Level::T3);
        let binding = bound.binding.unwrap();
        assert_eq!(binding.model_revision, "example-revision-1");
        assert_eq!(binding.metamodel.version, "7.0.0-beta.6");
        assert_eq!(binding.measures[0].key, "inquire.found.count");
        assert_eq!(binding.measures.len(), 4);
        let film = read(example!("manifest-filmology.json")).unwrap();
        assert_eq!(film.version, "1.0.0");
        assert_eq!(film.binding.unwrap().measures, []);
    }

    #[test]
    fn reads_control() {
        let (_, control) = read_with_control(example!("manifest-customer-inquiry.json")).unwrap();
        let control = control.unwrap();
        assert_eq!(control.classes, [Class::L1, Class::L3]);
        assert_eq!(control.settings, ["retry_after_seconds"]);
        assert_eq!(control.proof, "example-hmac-sha256");
        let (_, film) = read_with_control(example!("manifest-filmology.json")).unwrap();
        let film = film.unwrap();
        assert_eq!(film.rules[0].key, "silent_era_color");
        assert_eq!(film.rules[0].kind, "production");
        assert!(film.settings.is_empty());
    }

    #[test]
    fn an_invalid_binding_leaves_the_component_unbound() {
        let valid: Value =
            serde_json::from_slice(example!("manifest-customer-inquiry.json")).unwrap();
        let with = |change: &dyn Fn(&mut Value)| {
            let mut m = valid.clone();
            change(&mut m);
            read(m.to_string().as_bytes()).unwrap().binding
        };
        assert!(with(&|_| ()).is_some());
        for unbound in [
            with(&|m| {
                drop(
                    m["binding"]
                        .as_object_mut()
                        .unwrap()
                        .remove("model_revision"),
                )
            }),
            with(&|m| m["binding"]["model_revision"] = json!("")),
            with(&|m| m["binding"]["twin"] = json!(1)),
            with(&|m| m["binding"]["build_digest"] = json!("sha256:ABC")),
            with(&|m| m["binding"]["measures"][0]["key"] = json!("Found")),
            with(&|m| m["binding"]["operations"] = json!([])),
            with(&|m| m["binding"] = json!("bound")),
            with(&|m| m["binding"]["control"]["classes"] = json!(["L1", "L1"])),
            with(&|m| m["binding"]["control"]["classes"] = json!(["L4"])),
            with(&|m| {
                drop(
                    m["binding"]["control"]
                        .as_object_mut()
                        .unwrap()
                        .remove("proof"),
                )
            }),
            with(&|m| m["binding"]["control"]["rules"] = json!([{"key": "x"}])),
        ] {
            assert_eq!(unbound, None);
        }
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
        // Whatever the binding holds, the component part stands.
        assert!(without(&|m| m["binding"] = json!({"twin": 1})).is_ok());
    }
}
