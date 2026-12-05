//! `cargo xtask crate-map` on the fixture workspace in `tests/fixtures/workspace` (#176).

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/workspace");

fn placement() -> Value {
    let file = Path::new(FIXTURE).join("docs/crate-map.placement.json");
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

/// Runs the task with `placement` written to a scratch file; the map goes to `<name>.json`.
fn crate_map(name: &str, placement: &Value) -> (Output, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("xtask-crate-map");
    std::fs::create_dir_all(&dir).unwrap();
    let placement_file = dir.join(format!("{name}.placement.json"));
    std::fs::write(&placement_file, placement.to_string()).unwrap();
    let out = dir.join(format!("{name}.json"));
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["crate-map", "--workspace", FIXTURE, "--placement"])
        .arg(&placement_file)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    (output, out)
}

fn read(out: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap()
}

fn krate<'a>(map: &'a Value, name: &str) -> &'a Value {
    map["crates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap()
}

#[test]
fn the_map_keeps_normal_workspace_dependencies_and_binaries() {
    let (output, out) = crate_map("map", &placement());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let map = read(&out);
    assert_eq!(map["schema"], "digitalrust.crate-map/1");
    assert_eq!(map["workspace"], "Fixture");
    assert_eq!(map["commit"].as_str().unwrap().len(), 40);
    let names: Vec<&str> = map["crates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fx-core", "fx-server", "fx-store", "fx-tools"]);
    // fx-core's build-dependency and fx-store's dev-dependency are left out.
    assert_eq!(krate(&map, "fx-core")["dependencies"], json!([]));
    assert_eq!(krate(&map, "fx-store")["dependencies"], json!(["fx-core"]));
    assert_eq!(
        krate(&map, "fx-server")["dependencies"],
        json!(["fx-core", "fx-store"])
    );
    assert_eq!(krate(&map, "fx-server")["binaries"], json!(["fx-server"]));
    // A placement may name the twin's application component; without one there is no key.
    assert_eq!(
        krate(&map, "fx-core")["component"],
        "urn:dafrion:rust:component:fixture:fx-core"
    );
    assert!(krate(&map, "fx-store").get("component").is_none());
    assert_eq!(krate(&map, "fx-core")["binaries"], json!([]));
    let store = krate(&map, "fx-store");
    assert_eq!(
        (&store["layer"], &store["group"], &store["logical"]),
        (&json!("core"), &json!("model"), &json!("Run store"))
    );
    assert_eq!(
        map["layers"][1]["groups"][0],
        json!({"id": "model", "name": "Model", "crates": ["fx-core", "fx-store"]})
    );
}

#[test]
fn a_missing_stale_or_duplicate_placement_writes_nothing_and_names_each_crate() {
    let mut broken = placement();
    let model = &mut broken["layers"][1]["groups"][0]["crates"];
    model
        .as_array_mut()
        .unwrap()
        .push(json!({"crate": "fx-gone", "logical": "Gone", "purpose": "Removed."}));
    model
        .as_array_mut()
        .unwrap()
        .push(json!({"crate": "fx-core", "logical": "Again", "purpose": "Twice."}));
    broken["layers"][1]["groups"].as_array_mut().unwrap().pop(); // fx-tools

    let (output, out) = crate_map("broken", &broken);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in [
        "fx-gone: placed, but not a crate of the workspace",
        "fx-core: placed more than once",
        "fx-tools: a crate of the workspace with no placement",
    ] {
        assert!(stderr.contains(line), "{stderr}");
    }
    assert!(!out.exists());
}

#[test]
fn a_second_run_leaves_the_map_untouched() {
    let (first, out) = crate_map("stable", &placement());
    assert!(first.status.success());
    let (bytes, modified) = (
        std::fs::read(&out).unwrap(),
        std::fs::metadata(&out).unwrap().modified().unwrap(),
    );
    let (second, _) = crate_map("stable", &placement());
    assert!(second.status.success());
    assert!(String::from_utf8_lossy(&second.stdout).contains("unchanged"));
    assert_eq!(std::fs::read(&out).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&out).unwrap().modified().unwrap(),
        modified
    );
}

fn function<'a>(map: &'a Value, id: &str) -> &'a Value {
    let name = id.split("::").next().unwrap();
    let functions = krate(map, name)["functions"].as_array().unwrap();
    functions.iter().find(|f| f["id"] == id).unwrap()
}

#[test]
fn functions_carry_their_source_paths_and_what_they_use() {
    let (output, out) = crate_map("functions", &placement());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let map = read(&out);
    let ids = function(&map, "fx-core::ids");
    assert_eq!(ids["name"], "Run identifiers");
    assert_eq!(
        ids["paths"],
        json!([{"path": "fx_core::ids::RunId", "file": "crates/fx-core/src/ids.rs"}])
    );
    assert_eq!(
        function(&map, "fx-store::files")["paths"],
        json!([{"path": "fx_store::files", "file": "crates/fx-store/src/files/mod.rs"}])
    );
    assert_eq!(krate(&map, "fx-tools")["functions"], json!([]));
    // Agent runs cross three crates; each piece uses the one below it, and within its crate.
    assert_eq!(
        function(&map, "fx-core::runs")["uses"],
        json!(["fx-core::ids"])
    );
    assert_eq!(
        function(&map, "fx-store::run-records")["uses"],
        json!(["fx-core::runs", "fx-store::files"])
    );
    assert_eq!(
        function(&map, "fx-server::run-api")["uses"],
        json!([
            "fx-core::runs",
            "fx-server::health",
            "fx-store::run-records"
        ])
    );
    // `api::status` backs health and calls health: a function does not use itself.
    assert_eq!(function(&map, "fx-server::health")["uses"], json!([]));
}

#[test]
fn a_stale_path_or_unclaimed_module_writes_nothing_and_names_each() {
    let mut broken = placement();
    let store = &mut broken["layers"][1]["groups"][0]["crates"][1]["functions"];
    store.as_array_mut().unwrap().pop(); // files
    broken["layers"][1]["groups"][0]["crates"][0]["functions"][0]["paths"] = json!(["runs::Gone"]);
    broken["layers"][1]["groups"][0]["crates"][0]["functions"][1]["id"] = json!("runs");

    let (output, out) = crate_map("stale", &broken);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in [
        "fx-core: function `fx-core::runs` names `runs::Gone`, not a module or public item of its library",
        "fx-store: public module `files` is not claimed by any function",
        "fx-core: function id `runs` used more than once",
    ] {
        assert!(stderr.contains(line), "{stderr}");
    }
    assert!(!out.exists());
}
