//! Replacing a running component by another version on the twin's order, class L3 change packages,
//! or an operator's, [`crate::change::ChangeEngine::replace_by_operator`] (Aphrodites 7.1–7.5).
//!
//! The host finds the new component the package names and hands it over as a [`Candidate`]: its
//! manifest, the digests it computed over the found build and that manifest, and how to start it.
//! Here the texts are compared (7.4), the candidate is started, and only a started build is
//! activated, in one step of the [`ComponentManager`]. Until then the old build serves, so a check
//! that fails or a build that does not start leaves everything as it was (7.2).
//!
//! The new build is started over the store and the live settings of the old one, so the stored
//! data, the settings and rule contents, and their revision carry over (7.2, 7.3). This is the only
//! way the code of a running component changes (7.5).
// shortcut: the engine keeps checking packages against the `control` of the manifest it was made with; take the new manifest's once a new version may allow other changes.
// shortcut: a build is code linked into the host and started in its process, not the supervised process with an external store and a journalled activation of the implementation specification; run builds as their own processes when a host must take builds it was not compiled with.

use crate::change::{Pending, Step};
use crate::components::{Component, ComponentManager, Digests};
use crate::reporting::Meter;
use digitalrust_core::manifest::{Class, Control, Manifest, Package, Replacement};
use std::sync::Arc;

/// Starts a new build: a new instance over the component's store and live settings, or why it
/// did not start. Wrap it in [`crate::reporting::Metered`] with the component's meter to keep counting.
pub type Start = Arc<dyn Fn() -> Result<Arc<dyn Component>, String> + Send + Sync>;

/// The new component as the host found it.
pub struct Candidate {
    pub manifest: Manifest,
    /// The digest of the build as found, and of the manifest inside it.
    pub digests: Digests,
    /// It reads and writes the stored data as the version in effect does, so that version can take
    /// the data back. A build that changes the layout offers no way back here (7.2).
    pub keeps_layout: bool,
    pub start: Start,
}

/// Finds the new component an L3 package names, or says why it cannot.
pub type Resolve = Box<dyn Fn(&Replacement) -> Result<Candidate, String> + Send + Sync>;

/// What a change engine needs to take class L3 packages: the manager the component runs in, and
/// how the host finds a new component.
pub struct Replacer {
    manager: Arc<ComponentManager>,
    resolve: Resolve,
}

impl Replacer {
    pub fn new(
        manager: Arc<ComponentManager>,
        resolve: impl Fn(&Replacement) -> Result<Candidate, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            manager,
            resolve: Box::new(resolve),
        }
    }
}

/// Checks an authentic L3 `package` and replaces the component, or refuses it with nothing
/// changed, or reports the start that failed with the old build still active.
pub(crate) fn replace(
    replacer: Option<&Replacer>,
    meter: &Meter,
    control: &Control,
    package: &Package,
    pending: Option<&Pending>,
) -> Step {
    match attempt(replacer, meter, control, package, pending) {
        Ok(()) => Step::Applied,
        Err(step) => step,
    }
}

fn attempt(
    replacer: Option<&Replacer>,
    meter: &Meter,
    control: &Control,
    package: &Package,
    pending: Option<&Pending>,
) -> Result<(), Step> {
    let refuse = |reason: String| Err(Step::Refused(reason));
    if !control.classes.contains(&Class::L3) {
        return refuse("the manifest allows no class L3 change".into());
    }
    let identity = meter.identity();
    if package.component != identity.component {
        return refuse(format!(
            "the package is for component `{}`",
            package.component
        ));
    }
    if package.binding != identity.manifest_digest {
        return refuse("the package is for another manifest".into());
    }
    if package.expects != identity.version {
        return refuse(format!(
            "the package expects version `{}`, and `{}` is in effect",
            package.expects, identity.version
        ));
    }
    if let Some(pending) = pending {
        return refuse(format!("change `{}` waits for a restart", pending.change));
    }
    if meter.now() > package.valid_until {
        return refuse("the package is no longer valid".into());
    }
    let Some(replacement) = &package.replacement else {
        return refuse("the package names no new component".into());
    };
    swap(replacer, meter, replacement, &package.brings)
}

/// Finds, checks and starts the new component `replacement` names, at version `brings`, and
/// activates it; or leaves the old build active. The twin's way and the operator's (7.1) meet here.
pub(crate) fn swap(
    replacer: Option<&Replacer>,
    meter: &Meter,
    replacement: &Replacement,
    brings: &str,
) -> Result<(), Step> {
    let refuse = |reason: String| Err(Step::Refused(reason));
    let identity = meter.identity();
    let Some(replacer) = replacer else {
        return refuse("this component takes no replacement".into());
    };
    let candidate = (replacer.resolve)(replacement).map_err(Step::Refused)?;
    // 7.4: the one named, with the same identifier, the promised version and a valid binding.
    if candidate.digests.build != replacement.digest {
        return refuse("the new component does not match its digest".into());
    }
    if candidate.manifest.id != identity.component {
        return refuse(format!(
            "the new component is `{}`, not `{}`",
            candidate.manifest.id, identity.component
        ));
    }
    if candidate.manifest.version != brings {
        return refuse(format!(
            "the new component is version `{}`, and the order brings `{}`",
            candidate.manifest.version, brings
        ));
    }
    if candidate.digests.manifest != replacement.brings_binding {
        return refuse("the new component's manifest is not the one the order brings".into());
    }
    let Some(binding) = candidate.manifest.binding.clone() else {
        return refuse("the new component has no valid binding".into());
    };
    if !candidate.keeps_layout {
        return refuse(
            "the replacement offers no way back: the new version changes the stored data's layout"
                .into(),
        );
    }
    let fail = |reason: String| {
        Step::Failed(format!(
            "version {} did not start, and {} is active: {reason}",
            brings, identity.version
        ))
    };
    let started = (candidate.start)().map_err(fail)?;
    let new = replacer
        .manager
        .replace(candidate.manifest, candidate.digests, started)
        .map_err(|e| fail(format!("{e:?}")))?;
    meter.rebind(new, binding);
    Ok(())
}
