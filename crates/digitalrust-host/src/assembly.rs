//! Core assembly and Main: builds the server from settings, the dispatcher and the chosen networks (Aphrodites 1.20, 1.21).
//!
//! The host fills the two digests a running instance states (3.4): the manifest's, over its
//! RFC 8785 form, and the build's, over the running executable.

use digitalrust_codecs::digest::{file_digest, manifest_digest};
use digitalrust_codecs::manifest;
use digitalrust_runtime::components::{
    Component, ComponentManager, Digests, Identity, NotInstalled,
};
use std::sync::Arc;

/// The digest of the executable this process runs. Compute it once at start.
pub fn build_digest() -> std::io::Result<String> {
    file_digest(std::env::current_exe()?)
}

/// Installs `component` from its manifest as written, stating the manifest's digest and `build`.
/// A manifest that is not JSON, or whose component part is invalid, is refused (2.2); one with a
/// missing or invalid binding installs unbound (3.3). A binding whose `build_digest` (written by
/// `cargo xtask bind`, 3.2) is not `build` is refused: the running build is not the bound one.
pub fn install(
    manager: &ComponentManager,
    manifest_json: &[u8],
    build: &str,
    component: Arc<dyn Component>,
) -> Result<Identity, NotInstalled> {
    let written: serde_json::Value = serde_json::from_slice(manifest_json)
        .map_err(|_| NotInstalled::Invalid("the manifest is not JSON".into()))?;
    let read = manifest::read(manifest_json).map_err(NotInstalled::Invalid)?;
    if let Some(bound) = read.binding.as_ref().filter(|b| b.build_digest != build) {
        return Err(NotInstalled::Invalid(format!(
            "the binding names build `{}`, this build is `{build}`",
            bound.build_digest
        )));
    }
    let digests = Digests {
        build: build.to_owned(),
        manifest: manifest_digest(&written),
    };
    manager.install_with(read, digests, component)
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_core::operation::{Ending, Input, Operation};
    use std::future::Future;
    use std::pin::Pin;

    const EXAMPLES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/"
    );

    /// Serves `inquire_customer` and nothing else; the test needs only its name.
    struct Inquiry;

    impl Component for Inquiry {
        fn operations(&self) -> Vec<Operation> {
            vec![Operation {
                name: "inquire_customer".into(),
                input: vec![],
                output: digitalrust_core::operation::OutputType::Nothing,
            }]
        }

        fn serve<'a>(
            &'a self,
            _: &'a str,
            _: Input,
        ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>> {
            Box::pin(async { Ending::Failure })
        }
    }

    #[test]
    fn states_the_manifest_digest_and_the_build_digest() {
        let manager = ComponentManager::default();
        let example = std::fs::read(format!("{EXAMPLES}manifest-customer-inquiry.json")).unwrap();
        // Step 3 states level C and leaves out `control` (Aphrodites §9).
        let mut written: serde_json::Value = serde_json::from_slice(&example).unwrap();
        written["component"]["needs"]["level"] = "C".into();
        written["binding"]
            .as_object_mut()
            .unwrap()
            .remove("control");
        let build = build_digest().unwrap();
        written["binding"]["build_digest"] = build.clone().into();
        let manifest = serde_json::to_vec_pretty(&written).unwrap();

        let identity = install(&manager, &manifest, &build, Arc::new(Inquiry)).unwrap();
        assert_eq!(identity.manifest_digest, manifest_digest(&written));
        assert_ne!(
            identity.manifest_digest,
            manifest_digest(&serde_json::from_slice(&example).unwrap()),
            "the digest follows the manifest's content"
        );
        assert_eq!(identity.build_digest, build);
        assert!(build.starts_with("sha256:") && build.len() == 71);
        assert!(manager.list()[0].bound());
    }

    #[test]
    fn a_manifest_that_is_not_json_is_refused() {
        let manager = ComponentManager::default();
        let refused = install(&manager, b"not json", "sha256:x", Arc::new(Inquiry));
        assert!(matches!(refused, Err(NotInstalled::Invalid(_))));
        assert!(manager.list().is_empty());
    }
}
