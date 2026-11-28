//! Digests from Step 3 on: RFC 8785 (JCS) canonical JSON and SHA-256, per the Aphrodites 3.0
//! schemas README, "Digests".

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs::File, io, path::Path};

/// The RFC 8785 bytes of `value`.
pub fn canonical(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    write(value, &mut out);
    out
}

fn write(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null | Value::Bool(_) => out.extend(value.to_string().bytes()),
        Value::Number(n) => {
            out.extend(number(n.as_f64().expect("a JSON number is finite")).bytes())
        }
        // serde_json escapes exactly as RFC 8785 §3.2.2.2 asks: short forms, \u00xx lower case, nothing else.
        Value::String(s) => out.extend(Value::from(s.as_str()).to_string().bytes()),
        Value::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write(item, out);
            }
            out.push(b']');
        }
        Value::Object(members) => {
            let mut members: Vec<_> = members.iter().collect();
            members.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push(b'{');
            for (i, (name, item)) in members.into_iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write(&Value::from(name.as_str()), out);
                out.push(b':');
                write(item, out);
            }
            out.push(b'}');
        }
    }
}

/// ECMAScript Number::toString, which RFC 8785 §3.2.2.3 requires; every number is an IEEE double,
/// so integers beyond 2^53 lose precision exactly as the RFC says they do.
fn number(f: f64) -> String {
    if f == 0.0 {
        return "0".into();
    }
    // Rust's `{:e}` gives the shortest round-trip digits, as ECMAScript does.
    let sci = format!("{:e}", f.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits = mantissa.replace('.', "");
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap_or(0) + 1;
    let body = if k <= n && n <= 21 {
        digits + &"0".repeat((n - k) as usize)
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat(-n as usize))
    } else {
        let rest = if k > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        let sign = if n > 0 { "+" } else { "-" };
        format!("{}{rest}e{sign}{}", &digits[..1], (n - 1).abs())
    };
    if f < 0.0 { format!("-{body}") } else { body }
}

/// `sha256:` and 64 lower-case hex digits.
pub fn sha256_digest(bytes: &[u8]) -> String {
    format!("sha256:{}", hex(&Sha256::digest(bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The digest over the whole manifest.
pub fn manifest_digest(manifest: &Value) -> String {
    sha256_digest(&canonical(manifest))
}

/// The digest over the change package without `approval` and `proof` (rule 5.2).
pub fn package_digest(package: &Value) -> String {
    let mut package = package.clone();
    if let Some(members) = package.as_object_mut() {
        members.remove("approval");
        members.remove("proof");
    }
    sha256_digest(&canonical(&package))
}

/// The digest over the package's `approval` member, or `None` when it has none.
pub fn approval_digest(package: &Value) -> Option<String> {
    package
        .get("approval")
        .map(|a| sha256_digest(&canonical(a)))
}

/// The made-up `example-hmac-sha256` proof: HMAC-SHA256 hex over the approval digest text.
// shortcut: reproduces only the examples' proof, not a real signature; replace when open decision 1 picks the twin host's signature.
pub fn example_proof(approval_digest: &str, key: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(approval_digest.as_bytes());
    hex(&mac.finalize().into_bytes())
}

/// The digest of a file, read in pieces, for a built executable.
pub fn file_digest(path: impl AsRef<Path>) -> io::Result<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hasher)?;
    Ok(format!("sha256:{}", hex(&hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: &[u8] = b"aphrodites-example-key";

    fn example(name: &str) -> Value {
        let path = format!(
            "{}/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// Whether the package's digest and example proof both fit.
    fn fits(package: &Value) -> bool {
        let Some(approval) = approval_digest(package) else {
            return false;
        };
        package["approval"]["package_digest"] == package_digest(package)
            && package["proof"]["value"] == example_proof(&approval, KEY)
    }

    #[test]
    fn known_answers() {
        assert_eq!(
            manifest_digest(&example("valid/manifest-customer-inquiry.json")),
            "sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979"
        );
        let package = example("valid/package-l1-setting.json");
        assert_eq!(
            package_digest(&package),
            "sha256:9679ccf7db35d35b4a4dd47351731d203da8d6e495cf7b9e2aac9310dcdcc884"
        );
        let approval = approval_digest(&package).unwrap();
        assert_eq!(
            approval,
            "sha256:08c7460e53f5f5918d2ba188b78917260cfc4a94418c0a50784ebb84f61132ca"
        );
        assert_eq!(
            example_proof(&approval, KEY),
            "dc46dcd2d079ec88b0a83e5797b7621cc8a758e40c803566d652852e33579f09"
        );
    }

    #[test]
    fn valid_packages_fit_and_invalid_ones_do_not() {
        for name in [
            "package-l1-setting",
            "package-l2-rule",
            "package-l3-replacement",
        ] {
            assert!(fits(&example(&format!("valid/{name}.json"))), "{name}");
        }
        let altered = example("invalid/package-altered-after-approval.json");
        assert_ne!(
            altered["approval"]["package_digest"],
            package_digest(&altered)
        );
        let approver = example("invalid/package-altered-approver.json");
        assert_eq!(
            approver["approval"]["package_digest"],
            package_digest(&approver)
        );
        assert!(!fits(&approver));
        assert_eq!(
            approval_digest(&example("invalid/package-missing-approval.json")),
            None
        );
    }

    #[test]
    fn rfc8785_sorting() {
        // RFC 8785 §3.2.3: the emoji's surrogates sort before U+FB33 in UTF-16, not in UTF-8.
        let v: Value = serde_json::from_str(
            r#"{"\u20ac":"Euro Sign","\r":"Carriage Return","\ufb33":"Hebrew Letter Dalet With Dagesh","1":"One","\ud83d\ude00":"Emoji: Grinning Face","\u0080":"Control","\u00f6":"Latin Small Letter O With Diaeresis"}"#,
        )
        .unwrap();
        let keys: Vec<String> = String::from_utf8(canonical(&v))
            .unwrap()
            .split(",")
            .map(|m| m.split(':').next().unwrap().trim_start_matches('{').into())
            .collect();
        assert_eq!(
            keys,
            [
                "\"\\r\"",
                "\"1\"",
                "\"\u{80}\"",
                "\"\u{f6}\"",
                "\"\u{20ac}\"",
                "\"\u{1f600}\"",
                "\"\u{fb33}\""
            ]
        );
    }

    #[test]
    fn rfc8785_example() {
        // RFC 8785 §3.2.2.
        let v: Value = serde_json::from_str(
            r#"{"numbers":[333333333.33333329,1E30,4.50,2e-3,0.000000000000000000000000001],"string":"\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/","literals":[null,true,false]}"#,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(canonical(&v)).unwrap(),
            r#"{"literals":[null,true,false],"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"string":"€$\u000f\nA'B\"\\\\\"/"}"#
        );
    }

    #[test]
    fn rfc8785_numbers() {
        // RFC 8785 Appendix B, by IEEE 754 bits.
        for (bits, text) in [
            (0x0000000000000000_u64, "0"),
            (0x8000000000000000, "0"),
            (0x0000000000000001, "5e-324"),
            (0x8000000000000001, "-5e-324"),
            (0x7fefffffffffffff, "1.7976931348623157e+308"),
            (0x4340000000000000, "9007199254740992"),
            (0xc340000000000000, "-9007199254740992"),
            (0x4430000000000000, "295147905179352830000"),
            (0x44b52d02c7e14af5, "9.999999999999997e+22"),
            (0x44b52d02c7e14af6, "1e+23"),
            (0x3eb0c6f7a0b5ed8d, "0.000001"),
            (0x3eb0c6f7a0b5ed8c, "9.999999999999997e-7"),
            (0x41b3de4355555555, "333333333.3333333"),
        ] {
            assert_eq!(number(f64::from_bits(bits)), text, "{bits:#x}");
        }
        assert_eq!(
            canonical(&json!([0, -1, 42, u64::MAX])),
            b"[0,-1,42,18446744073709552000]"
        );
    }

    #[test]
    fn file_digest_streams() {
        let path = std::env::temp_dir().join(format!("digitalrust-digest-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        let digest = file_digest(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(digest, sha256_digest(b"abc"));
        assert_eq!(
            digest,
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
