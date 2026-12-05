//! `cargo xtask bind <manifest.json> <built-file>`: the build step of Aphrodites 3.2. Run it after
//! `cargo build`; it digests the built file (SHA-256, as the host digests its running executable)
//! and writes the digest into the manifest's `binding.build_digest`. The manifest must stay
//! outside the built file, or writing it would change the digest.

//!
//! `cargo xtask crate-map [--workspace <dir>] [--placement <file>] [--out <file>]`: the crate map of
//! any Cargo workspace (see [`crate_map`]). Defaults: this repository, and `docs/crate-map.placement.json`
//! and `docs/crate-map.json` in the workspace.

mod crate_map;

use digitalrust_codecs::digest::file_digest;
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask bind <manifest.json> <built-file>
       cargo xtask crate-map [--workspace <dir>] [--placement <file>] [--out <file>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [task, manifest, built] if task == "bind" => match bind(manifest, built) {
            Ok(digest) => {
                println!("{manifest}: binding.build_digest = {digest}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{manifest}: {message}");
                ExitCode::FAILURE
            }
        },
        [task, options @ ..] if task == "crate-map" => crate_map(options),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn crate_map(options: &[String]) -> ExitCode {
    let mut workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .unwrap();
    let (mut placement, mut out) = (None, None);
    for pair in options.chunks(2) {
        match pair {
            [flag, value] if flag == "--workspace" => workspace = value.into(),
            [flag, value] if flag == "--placement" => placement = Some(PathBuf::from(value)),
            [flag, value] if flag == "--out" => out = Some(PathBuf::from(value)),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let placement = placement.unwrap_or_else(|| workspace.join("docs/crate-map.placement.json"));
    let out = out.unwrap_or_else(|| workspace.join("docs/crate-map.json"));
    match crate_map::crate_map(&workspace, &placement, &out) {
        Ok(written) => {
            let what = if written { "written" } else { "unchanged" };
            println!("{}: {what}", out.display());
            ExitCode::SUCCESS
        }
        Err(errors) => {
            eprintln!("{}: not written\n{errors}", out.display());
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
