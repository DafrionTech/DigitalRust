//! Aphrodites 3.2: `cargo xtask bind` writes the built file's digest into the binding, and the host
//! installs only the build the binding names.

use digitalrust_codecs::digest::file_digest;
use digitalrust_conformance::customer_inquiry;
use digitalrust_host::assembly::install;
use digitalrust_runtime::components::{ComponentManager, NotInstalled};
use digitalrust_runtime::persistence::MemoryStore;
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json"
);

fn bind(manifest: &Path, built: &Path) -> bool {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("bind")
        .args([manifest, built])
        .status()
        .unwrap()
        .success()
}

fn install_as(manifest: &Path, build: &str) -> Result<String, NotInstalled> {
    let manager = ComponentManager::default();
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    let component = Arc::new(customer_inquiry::dispatcher(store));
    let json = std::fs::read(manifest).unwrap();
    install(&manager, &json, build, component).map(|i| i.build_digest)
}

#[test]
fn the_build_step_writes_the_digest_of_the_built_file() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("xtask-bind");
    std::fs::create_dir_all(&dir).unwrap();
    // A really built file: the xtask executable cargo just built, copied as the component's build.
    let built = dir.join("customer-inquiry");
    std::fs::copy(env!("CARGO_BIN_EXE_xtask"), &built).unwrap();
    // Step 3 states level C and leaves out `control` (Aphrodites §9).
    let mut example: Value = serde_json::from_slice(&std::fs::read(EXAMPLE).unwrap()).unwrap();
    example["component"]["needs"]["level"] = "C".into();
    example["binding"]
        .as_object_mut()
        .unwrap()
        .remove("control");
    let manifest = dir.join("manifest.json");
    std::fs::write(&manifest, serde_json::to_vec(&example).unwrap()).unwrap();

    assert!(bind(&manifest, &built));
    let digest = file_digest(&built).unwrap();
    let written: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(written["binding"]["build_digest"], digest.as_str());
    assert_ne!(example["binding"]["build_digest"], digest.as_str());
    // The host digests the file it runs; for the bound build it installs and states that digest.
    assert_eq!(install_as(&manifest, &digest).unwrap(), digest);

    // One byte changed after binding: the host's digest no longer matches, and it is refused.
    let mut tampered = std::fs::read(&built).unwrap();
    tampered.push(0);
    std::fs::write(&built, tampered).unwrap();
    let now = file_digest(&built).unwrap();
    assert_ne!(now, digest);
    assert!(matches!(
        install_as(&manifest, &now),
        Err(NotInstalled::Invalid(_))
    ));
}

#[test]
fn a_manifest_without_a_binding_is_not_bound() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("xtask-unbound");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("manifest.json");
    std::fs::write(&manifest, br#"{"component":{}}"#).unwrap();
    assert!(!bind(&manifest, Path::new(env!("CARGO_BIN_EXE_xtask"))));
    assert_eq!(std::fs::read(&manifest).unwrap(), br#"{"component":{}}"#);
}
