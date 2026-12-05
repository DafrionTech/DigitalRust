//! `cargo xtask crate-map`: the crate map of a Cargo workspace (#176). Reads `cargo metadata` and a
//! checked-in placement file (layer → group → crate, logical name, purpose) and writes one JSON
//! document, `digitalrust.crate-map/1`. A development tool: nothing at run time reads it.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Writes the map to `out`; `Ok(false)` when it already says the same, apart from `commit`.
/// On any error nothing is written, and the error names every crate at fault, one per line.
pub fn crate_map(workspace: &Path, placement: &Path, out: &Path) -> Result<bool, String> {
    let meta = metadata(workspace)?;
    let root = Path::new(text(&meta, "workspace_root")?);
    let packages = list(&meta, "packages")?;
    let names: BTreeSet<&str> = packages
        .iter()
        .map(|p| text(p, "name"))
        .collect::<Result<_, _>>()?;

    let placement: Value = read_json(placement)?;
    let mut placed = BTreeMap::new();
    let mut errors = BTreeSet::new();
    let mut layers = Vec::new();
    for layer in list(&placement, "layers")? {
        let mut groups = Vec::new();
        for group in list(layer, "groups")? {
            let mut crates = Vec::new();
            for place in list(group, "crates")? {
                let name = text(place, "crate")?;
                if !names.contains(name) {
                    errors.insert(format!("{name}: placed, but not a crate of the workspace"));
                }
                if placed.insert(name, (layer, group, place)).is_some() {
                    errors.insert(format!("{name}: placed more than once"));
                }
                crates.push(name);
            }
            groups.push(
                json!({"id": text(group, "id")?, "name": text(group, "name")?, "crates": crates}),
            );
        }
        layers.push(
            json!({"id": text(layer, "id")?, "name": text(layer, "name")?, "groups": groups}),
        );
    }
    for name in names.iter().filter(|n| !placed.contains_key(*n)) {
        errors.insert(format!(
            "{name}: a crate of the workspace with no placement"
        ));
    }
    if !errors.is_empty() {
        return Err(errors.into_iter().collect::<Vec<_>>().join("\n"));
    }

    let mut crates = Vec::new();
    for package in packages {
        let name = text(package, "name")?;
        let (layer, group, place) = placed[name];
        let dependencies: BTreeSet<&str> = list(package, "dependencies")?
            .iter()
            .filter(|d| d["kind"].is_null())
            .filter_map(|d| d["name"].as_str())
            .filter(|d| names.contains(d))
            .collect();
        let binaries: BTreeSet<&str> = list(package, "targets")?
            .iter()
            .filter(|t| {
                t["kind"]
                    .as_array()
                    .is_some_and(|k| k.contains(&"bin".into()))
            })
            .filter_map(|t| t["name"].as_str())
            .collect();
        crates.push(json!({
            "name": name,
            "logical": text(place, "logical")?,
            "purpose": text(place, "purpose")?,
            "layer": text(layer, "id")?,
            "group": text(group, "id")?,
            "dependencies": dependencies,
            "binaries": binaries,
            "functions": [],
        }));
    }
    crates.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));

    let map = json!({
        "schema": "digitalrust.crate-map/1",
        "workspace": text(&placement, "workspace")?,
        "commit": commit(root),
        "layers": layers,
        "crates": crates,
    });
    write_if_changed(out, map)
}

fn metadata(workspace: &Path) -> Result<Value, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .current_dir(workspace)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))
}

fn commit(root: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn write_if_changed(out: &Path, map: Value) -> Result<bool, String> {
    let without_commit = |mut v: Value| {
        v.as_object_mut().map(|o| o.remove("commit"));
        v
    };
    if let Ok(old) = read_json(out) {
        if without_commit(old) == without_commit(map.clone()) {
            return Ok(false);
        }
    }
    let mut bytes = serde_json::to_vec_pretty(&map).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(true)
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("`{key}` missing or not a string in {v}"))
}

fn list<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("`{key}` missing or not a list"))
}
