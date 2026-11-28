//! Reads a change package written as JSON (`Aphrodites_3_Schemas/change-package.schema.json`; 5.2),
//! and the made-up `example-hmac-sha256` proof.
//!
//! The digests are taken here, over the original JSON, so the engine in `digitalrust_runtime::change`
//! compares texts only. A missing `approval` or `proof` is read as absent, not refused, so the
//! engine refuses it with a report like any other failed check.

use crate::digest::{approval_digest, example_proof, package_digest};
use crate::events::parse_rfc3339;
use crate::manifest::{digest, object, only, text};
use digitalrust_core::concept::Value;
use digitalrust_core::manifest::{Approval, Class, Package, Proof, Replacement};
use serde_json::{Map, Value as Json};

pub const EXAMPLE_PROOF: &str = "example-hmac-sha256";
/// The public test key of the schema examples.
pub const EXAMPLE_KEY: &[u8] = b"aphrodites-example-key";

/// The package, or why it cannot be read at all.
// shortcut: L2 content is not read, since the engine refuses that class until Step 6; read it there.
pub fn read(body: &[u8]) -> Result<Package, String> {
    let json: Json =
        serde_json::from_slice(body).map_err(|_| "a change package is one JSON object")?;
    let Json::Object(document) = &json else {
        return Err("a change package is one JSON object".into());
    };
    only(
        document,
        "the change package",
        &[
            "schema",
            "change",
            "class",
            "component",
            "binding",
            "expects",
            "brings",
            "content",
            "valid_until",
            "approval",
            "proof",
        ],
    )?;
    if document.get("schema").and_then(Json::as_str) != Some("aphrodites/change-package/v1") {
        return Err("`schema` must be `aphrodites/change-package/v1`".into());
    }
    let class = text(document, "class")?;
    let class = Class::parse(&class).ok_or(format!("`class` `{class}` is not a class"))?;
    let content = object(document, "content")?;
    let settings = match class {
        Class::L1 => settings(content)?,
        Class::L2 | Class::L3 => Vec::new(),
    };
    let approval = match document.get("approval") {
        None => None,
        Some(Json::Object(a)) => {
            only(
                a,
                "approval",
                &["package_digest", "approved_by", "approved_at"],
            )?;
            let approved_at = text(a, "approved_at")?;
            parse_rfc3339(&approved_at).ok_or("`approved_at` must be RFC 3339")?;
            Some(Approval {
                package_digest: digest(a, "package_digest")?,
                approved_by: text(a, "approved_by")?,
                approved_at,
                digest: approval_digest(&json).expect("the approval is present"),
            })
        }
        Some(_) => return Err("`approval` must be an object".into()),
    };
    let proof = match document.get("proof") {
        None => None,
        Some(Json::Object(p)) => {
            only(p, "proof", &["kind", "value"])?;
            Some(Proof {
                kind: text(p, "kind")?,
                value: text(p, "value")?,
            })
        }
        Some(_) => return Err("`proof` must be an object".into()),
    };
    let valid_until = text(document, "valid_until")?;
    Ok(Package {
        change: text(document, "change")?,
        class,
        component: text(document, "component")?,
        binding: digest(document, "binding")?,
        expects: text(document, "expects")?,
        brings: text(document, "brings")?,
        settings,
        valid_until: parse_rfc3339(&valid_until).ok_or("`valid_until` must be RFC 3339")?,
        digest: package_digest(&json),
        approval,
        proof,
        replacement: match class {
            Class::L3 => Some(replacement(content)?),
            Class::L1 | Class::L2 => None,
        },
    })
}

/// A value that is neither text, a whole number nor true or false is no setting's type, so the
/// package cannot be read.
fn settings(content: &Map<String, Json>) -> Result<Vec<(String, Value)>, String> {
    only(content, "content", &["settings"])?;
    let settings = object(content, "settings")?;
    if settings.is_empty() {
        return Err("`settings` must name at least one setting".into());
    }
    settings
        .iter()
        .map(|(name, value)| {
            let value = match value {
                Json::String(t) => Value::text(t),
                Json::Bool(b) => Value::Bool(*b),
                Json::Number(n) => Value::Int(
                    n.as_i64()
                        .ok_or(format!("setting `{name}` is not a whole number"))?,
                ),
                _ => return Err(format!("setting `{name}` has no setting type")),
            };
            Ok((name.clone(), value))
        })
        .collect()
}

/// A verifier of the made-up `example-hmac-sha256` proof under `key`: (approval digest, proof value).
// shortcut: an HMAC with a shared key, not the twin host's signature, which open decision 1 leaves open; replace when the kind of signature and how a component trusts the key are decided.
pub fn example_verifier(key: &'static [u8]) -> impl Fn(&str, &str) -> bool + Send + Sync + 'static {
    move |approval, proof| example_proof(approval, key) == proof
}

/// Seals `package` as the example twin host would: sets `approval.package_digest` and the example
/// proof under `key`. For tests and demonstrations only.
pub fn example_seal(package: &mut Json, approved_by: &str, approved_at: &str, key: &[u8]) {
    package["approval"] = serde_json::json!({
        "package_digest": package_digest(package),
        "approved_by": approved_by,
        "approved_at": approved_at,
    });
    let approval = approval_digest(package).expect("the approval was just set");
    package["proof"] = serde_json::json!({
        "kind": EXAMPLE_PROOF,
        "value": example_proof(&approval, key),
    });
}

/// The content of an L3 package: the new component's reference and digest, and its manifest's
/// digest (7.3).
fn replacement(content: &Map<String, Json>) -> Result<Replacement, String> {
    only(content, "content", &["package", "brings_binding"])?;
    let package = object(content, "package")?;
    only(package, "content.package", &["reference", "digest"])?;
    Ok(Replacement {
        reference: text(package, "reference")?,
        digest: digest(package, "digest")?,
        brings_binding: digest(content, "brings_binding")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> Vec<u8> {
        let path = format!(
            "{}/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read(path).unwrap()
    }

    #[test]
    fn reads_the_l1_example_with_its_known_digests() {
        let package = read(&example("valid/package-l1-setting.json")).unwrap();
        assert_eq!(package.change, "change-0001");
        assert_eq!(package.class, Class::L1);
        assert_eq!(package.expects, "revision-1");
        assert_eq!(
            package.settings,
            [("retry_after_seconds".to_owned(), Value::Int(30))]
        );
        assert_eq!(
            package.digest,
            "sha256:9679ccf7db35d35b4a4dd47351731d203da8d6e495cf7b9e2aac9310dcdcc884"
        );
        let approval = package.approval.unwrap();
        assert_eq!(approval.package_digest, package.digest);
        assert_eq!(
            approval.digest,
            "sha256:08c7460e53f5f5918d2ba188b78917260cfc4a94418c0a50784ebb84f61132ca"
        );
        assert!(example_verifier(EXAMPLE_KEY)(
            &approval.digest,
            &package.proof.unwrap().value
        ));
    }

    #[test]
    fn reads_every_example_and_refuses_what_is_not_a_package() {
        for name in [
            "valid/package-l2-rule.json",
            "valid/package-l3-replacement.json",
            "invalid/package-altered-after-approval.json",
            "invalid/package-altered-approver.json",
        ] {
            read(&example(name)).unwrap();
        }
        assert_eq!(
            read(&example("invalid/package-missing-approval.json"))
                .unwrap()
                .approval,
            None
        );
        let valid: Json =
            serde_json::from_slice(&example("valid/package-l1-setting.json")).unwrap();
        for bad in [
            serde_json::json!({"retry_after_seconds": 1.5}),
            serde_json::json!({"retry_after_seconds": null}),
            serde_json::json!({}),
        ] {
            let mut p = valid.clone();
            p["content"]["settings"] = bad;
            assert!(read(p.to_string().as_bytes()).is_err());
        }
        let mut p = valid.clone();
        p["extra"] = Json::Bool(true);
        assert!(read(p.to_string().as_bytes()).is_err());
        assert!(read(b"[]").is_err());
    }

    #[test]
    fn the_example_seal_reproduces_the_example() {
        let original: Json =
            serde_json::from_slice(&example("valid/package-l1-setting.json")).unwrap();
        let mut sealed = original.clone();
        sealed.as_object_mut().unwrap().remove("approval");
        sealed.as_object_mut().unwrap().remove("proof");
        example_seal(
            &mut sealed,
            "example-approver",
            "2026-11-23T12:00:00Z",
            EXAMPLE_KEY,
        );
        assert_eq!(sealed, original);
    }
}
