//! `cargo xtask bind <manifest.json> <built-file>`: the build step of Aphrodites 3.2. Run it after
//! `cargo build`; it digests the built file (SHA-256, as the host digests its running executable)
//! and writes the digest into the manifest's `binding.build_digest`. The manifest must stay
//! outside the built file, or writing it would change the digest.

use digitalrust_codecs::digest::file_digest;
use serde_json::Value;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [task, manifest, built] = args.as_slice() else {
        eprintln!("usage: cargo xtask bind <manifest.json> <built-file>");
        return ExitCode::from(2);
    };
    if task != "bind" {
        eprintln!("unknown task `{task}`; the only task is `bind`");
        return ExitCode::from(2);
    }
    match bind(manifest, built) {
        Ok(digest) => {
            println!("{manifest}: binding.build_digest = {digest}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{manifest}: {message}");
            ExitCode::FAILURE
        }
    }
}

fn bind(manifest: &str, built: &str) -> Result<String, String> {
    let text = std::fs::read(manifest).map_err(|e| e.to_string())?;
    let mut written: Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let Some(binding) = written.get_mut("binding").and_then(Value::as_object_mut) else {
        return Err("no binding to write the build digest into; it runs unbound (3.3)".into());
    };
    let digest = file_digest(built).map_err(|e| format!("{built}: {e}"))?;
    binding.insert("build_digest".into(), digest.clone().into());
    let mut out = serde_json::to_vec_pretty(&written).map_err(|e| e.to_string())?;
    out.push(b'\n');
    std::fs::write(manifest, out).map_err(|e| e.to_string())?;
    Ok(digest)
}
