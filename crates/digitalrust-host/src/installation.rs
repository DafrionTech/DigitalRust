//! Installation component, Step 7: finds, verifies and starts a replacement build (Aphrodites 7.1–7.5).
//!
//! An artifact is one file in the host's artifact directory. An L3 package names it by the
//! reference `artifact:<file name>` and by the SHA-256 of the file, which is the new build's digest.
//! The file is JSON: `{"manifest": <the new version's manifest>, "build": "<build name>"}`, where
//! the build name is code the host registered with [`Installation::build`]. So the twin approves
//! the exact manifest and the exact code to run, and the host runs only code it was built with.
// shortcut: an artifact names code linked into the host instead of carrying an executable that a supervisor starts as its own process with an external store; carry real builds when a host must run code it was not compiled with.

use digitalrust_codecs::digest::{manifest_digest, sha256_digest};
use digitalrust_codecs::manifest;
use digitalrust_core::manifest::Replacement;
use digitalrust_runtime::components::{Component, ComponentManager, Digests};
use digitalrust_runtime::replacement::{Candidate, Replacer, Start};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

pub const SCHEME: &str = "artifact:";

struct Build {
    keeps_layout: bool,
    start: Start,
}

/// The artifact directory and the builds this host can start.
pub struct Installation {
    root: PathBuf,
    builds: BTreeMap<String, Build>,
}

impl Installation {
    /// Artifacts are the files directly in `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            builds: BTreeMap::new(),
        }
    }

    /// Lets artifacts name the build `name`, which `start` starts. `keeps_layout`: it reads and
    /// writes the stored data as the version it replaces does, so that version can take the data
    /// back; without it a replacement offers no way back and is refused (7.2).
    pub fn build(
        mut self,
        name: &str,
        keeps_layout: bool,
        start: impl Fn() -> Result<Arc<dyn Component>, String> + Send + Sync + 'static,
    ) -> Self {
        let start: Start = Arc::new(start);
        self.builds.insert(
            name.to_owned(),
            Build {
                keeps_layout,
                start,
            },
        );
        self
    }

    /// What a change engine needs to replace components in `manager` from these artifacts.
    pub fn replacer(self, manager: Arc<ComponentManager>) -> Replacer {
        Replacer::new(manager, move |r| self.resolve(r))
    }

    /// The new component `replacement` names, once its file matches the digest; nothing of an
    /// artifact that does not is read further.
    pub fn resolve(&self, replacement: &Replacement) -> Result<Candidate, String> {
        let cannot = || {
            format!(
                "the artifact store cannot resolve reference `{}`",
                replacement.reference
            )
        };
        let name = replacement
            .reference
            .strip_prefix(SCHEME)
            .ok_or_else(cannot)?;
        // A plain file name, so a reference cannot reach outside the artifact directory.
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(cannot());
        }
        let bytes = std::fs::read(self.root.join(name)).map_err(|_| cannot())?;
        // Digested as read, so the bytes checked are the bytes used.
        let build = sha256_digest(&bytes);
        if build != replacement.digest {
            return Err("the new component does not match its digest".into());
        }
        let Ok(Json::Object(artifact)) = serde_json::from_slice::<Json>(&bytes) else {
            return Err("the artifact is not one JSON object".into());
        };
        let (Some(written), Some(Json::String(code)), 2) = (
            artifact.get("manifest"),
            artifact.get("build"),
            artifact.len(),
        ) else {
            return Err("the artifact must hold exactly `manifest` and `build`".into());
        };
        let manifest = manifest::read(&serde_json::to_vec(written).expect("JSON writes"))
            .map_err(|e| format!("the artifact's manifest is invalid: {e}"))?;
        let found = self
            .builds
            .get(code)
            .ok_or_else(|| format!("this host has no build `{code}`"))?;
        Ok(Candidate {
            manifest,
            digests: Digests {
                build,
                manifest: manifest_digest(written),
            },
            keeps_layout: found.keeps_layout,
            start: found.start.clone(),
        })
    }
}

/// The bytes of an artifact holding `manifest` and naming the build `build`.
pub fn artifact(manifest: &Json, build: &str) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({"manifest": manifest, "build": build}))
        .expect("JSON writes")
}
