//! `cargo xtask crate-map`: the crate map of a Cargo workspace (#176) and the functions each crate
//! provides (#178). Reads `cargo metadata`, a checked-in placement file (layer → group → crate,
//! logical name, purpose, functions) and each library's source, and writes one JSON document,
//! `digitalrust.crate-map/1`. A development tool: nothing at run time reads it.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

mod source;
use source::{Library, Segs};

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

    // Each library's source read as data, and the paths backing each placed function (#178).
    let libs: BTreeMap<String, &str> = packages
        .iter()
        .filter_map(|p| Some((library(p)?.0, p["name"].as_str()?)))
        .collect();
    let lib_names = libs.keys().cloned().collect();
    let mut sources = BTreeMap::new();
    for package in packages {
        if let Some((lib, src)) = library(package) {
            let source = Library::load(&lib, Path::new(src), root, &lib_names)?;
            sources.insert(text(package, "name")?, source);
        }
    }
    let mut functions = BTreeMap::new();
    let mut backing: BTreeMap<&str, Vec<(Segs, String)>> = BTreeMap::new();
    for (&name, (_, _, place)) in &placed {
        let source = sources.get(name);
        let mut placed_functions = Vec::new();
        let mut ids = BTreeSet::new();
        for function in place["functions"].as_array().into_iter().flatten() {
            let id = text(function, "id")?;
            if !ids.insert(id) {
                errors.insert(format!("{name}: function id `{id}` used more than once"));
            }
            let id = format!("{name}::{id}");
            let mut paths = Vec::new();
            for path in list(function, "paths")? {
                let path = path.as_str().unwrap_or_default();
                let segs: Segs = path.split("::").map(String::from).collect();
                let found = source
                    .filter(|_| !path.is_empty())
                    .and_then(|s| Some((s, s.file_of(&segs)?)));
                let Some((source, file)) = found else {
                    errors.insert(format!(
                        "{name}: function `{id}` names `{path}`, not a module or public item of its library"
                    ));
                    continue;
                };
                paths.push(json!({"path": format!("{}::{path}", source.name), "file": file}));
                backing
                    .entry(&source.name)
                    .or_default()
                    .push((segs, id.clone()));
            }
            let (fname, purpose) = (text(function, "name")?, text(function, "purpose")?);
            placed_functions.push((id, fname, purpose, paths));
        }
        functions.insert(name, placed_functions);
    }
    for (name, source) in &sources {
        let claims = backing
            .get(source.name.as_str())
            .map_or(&[][..], Vec::as_slice);
        for (segs, module) in &source.modules {
            let claimed = claims
                .iter()
                .any(|(p, _)| p.starts_with(segs) || segs.starts_with(p));
            if module.public && !segs.is_empty() && !claimed {
                errors.insert(format!(
                    "{name}: public module `{}` is not claimed by any function",
                    segs.join("::")
                ));
            }
        }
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
        // A function uses another when code backing it refers to code backing the other, within
        // the crate or along one of its dependencies.
        let mut uses: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        if let Some(source) = sources.get(name) {
            for (module, contents) in &source.modules {
                for (owner, (lib, target)) in &contents.refs {
                    let location: Segs = module.iter().chain(owner).cloned().collect();
                    let Some(user) = most_specific(&backing, &source.name, &location) else {
                        continue;
                    };
                    let used_crate = libs[lib];
                    if used_crate != name && !dependencies.contains(used_crate) {
                        continue;
                    }
                    let used = most_specific(&backing, lib, target).or_else(|| {
                        let (via, target) = sources[used_crate].reexport(target)?;
                        most_specific(&backing, lib, &target).filter(|_| via == *lib)
                    });
                    if let Some(used) = used.filter(|u| *u != user) {
                        uses.entry(user).or_default().insert(used);
                    }
                }
            }
        }
        let functions: Vec<Value> = functions[name]
            .iter()
            .map(|(id, fname, purpose, paths)| {
                json!({
                    "id": id,
                    "name": fname,
                    "purpose": purpose,
                    "paths": paths,
                    "uses": uses.get(id.as_str()).cloned().unwrap_or_default(),
                })
            })
            .collect();
        let mut entry = json!({
            "name": name,
            "logical": text(place, "logical")?,
            "purpose": text(place, "purpose")?,
            "layer": text(layer, "id")?,
            "group": text(group, "id")?,
            "dependencies": dependencies,
            "binaries": binaries,
            "functions": functions,
        });
        // The twin's application component the crate is, when the placement names it (#178).
        if let Some(iri) = place.get("component") {
            let iri = iri.as_str().filter(|i| !i.is_empty());
            entry["component"] = iri
                .ok_or(format!("{name}: `component` is not an IRI"))?
                .into();
        }
        crates.push(entry);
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

/// The library target's name and root file, if the package has one.
fn library(package: &Value) -> Option<(String, &str)> {
    let lib = package["targets"].as_array()?.iter().find(|t| {
        t["kind"].as_array().is_some_and(|k| {
            k.iter()
                .filter_map(Value::as_str)
                .any(|k| k.ends_with("lib") || k == "proc-macro")
        })
    })?;
    Some((lib["name"].as_str()?.to_owned(), lib["src_path"].as_str()?))
}

/// The function backed by the longest of `lib`'s paths that `segs` starts with: an item before
/// its module, a module before its ancestors.
fn most_specific<'a>(
    backing: &'a BTreeMap<&str, Vec<(Segs, String)>>,
    lib: &str,
    segs: &[String],
) -> Option<&'a str> {
    backing
        .get(lib)?
        .iter()
        .filter(|(p, _)| segs.starts_with(p))
        .max_by_key(|(p, _)| p.len())
        .map(|(_, id)| id.as_str())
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
