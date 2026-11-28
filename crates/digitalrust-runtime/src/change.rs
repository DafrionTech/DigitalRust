//! The change engine: applies a class L1 change package to a running component's live settings
//! (Aphrodites 5.1–5.7).
//!
//! A host reads the package bytes with `digitalrust_codecs::package::read` and hands the
//! [`Package`] to [`ChangeEngine::apply`]. The engine makes the five checks of 5.3, applies the
//! change whole or not at all and at most once (5.4), and answers an [`Outcome`] that carries its
//! change report (5.5). The host stages the report like any other; delivering it is not proof that
//! the change took effect, the report is.
//!
//! Nothing here reaches the twin host, so a component that cannot reach it keeps its last approved
//! settings (5.6). Nothing here writes to the model either: the engine changes only the component's
//! own live settings, and a difference is only ever reported (5.7).
//!
//! A class L3 package replaces the component instead: [`crate::replacement`], once the engine is
//! [`ChangeEngine::replacing`].

use crate::configuration::{LiveSettings, SettingsRegistry};
use crate::replacement::{self, Replacer};
use crate::reporting::Meter;
use crate::rule_change;
use digitalrust_core::concept::Value;
use digitalrust_core::event::Event;
use digitalrust_core::manifest::{Class, Control, Package};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Whether `proof` is the twin host's over the approval digest `approval` (5.3, check 1).
pub type Verifier = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Applied,
    /// Waits for the next start, because a setting it changes needs a restart.
    Pending,
    Refused(String),
    /// A change that was allowed and did not take effect. An L1 change cannot fail once its values
    /// are type-checked; a replacement fails when its new build does not start.
    Failed(String),
}

impl Step {
    fn parts(&self) -> (&'static str, Option<&str>) {
        match self {
            Self::Applied => ("applied", None),
            Self::Pending => ("pending", None),
            Self::Refused(reason) => ("refused", Some(reason)),
            Self::Failed(reason) => ("failed", Some(reason)),
        }
    }
}

/// What happened to one package, and its change report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub change: String,
    pub step: Step,
    /// The revision in effect after this step.
    pub revision: String,
    pub report: Event,
}

/// A change that takes effect at the next start. The host writes these values to its settings
/// source and starts the component at revision `brings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub change: String,
    pub brings: String,
    pub settings: Vec<(String, Value)>,
}

#[derive(Default)]
struct State {
    /// The first outcome of every authentic package, by change ID.
    // shortcut: held in memory, so a restart forgets it; a resent package is then stopped by `expects` alone. Persist it when packages are resent across restarts.
    done: BTreeMap<String, Outcome>,
    pending: Option<Pending>,
}

/// Applies the twin's changes to one bound, running component.
pub struct ChangeEngine {
    meter: Arc<Meter>,
    live: Arc<LiveSettings>,
    control: Control,
    verifier: Verifier,
    state: Mutex<State>,
    replacer: Option<Replacer>,
}

impl ChangeEngine {
    /// An engine for the component `meter` reports on, changing `live` as `control`, from its
    /// manifest, allows. From now on the meter's lifecycle reports name `live`'s revision.
    /// Panics when the meter already has an engine: a component has one revision (5.5).
    pub fn new(
        meter: Arc<Meter>,
        live: Arc<LiveSettings>,
        control: Control,
        verifier: impl Fn(&str, &str) -> bool + Send + Sync + 'static,
    ) -> Self {
        assert!(
            meter.live.set(live.clone()).is_ok(),
            "a component has one change engine"
        );
        Self {
            meter,
            live,
            control,
            verifier: Box::new(verifier),
            state: Mutex::default(),
            replacer: None,
        }
    }

    /// Takes class L3 packages too, replacing the component as `replacer` says (Step 7).
    pub fn replacing(mut self, replacer: Replacer) -> Self {
        self.replacer = Some(replacer);
        self
    }

    /// Checks `package` and applies it, or refuses it with nothing changed. The same authentic
    /// package again answers its first outcome, report included.
    pub fn apply(&self, package: &Package) -> Outcome {
        // A package that is not the twin host's is not remembered, so a forged one cannot take
        // the change ID of a real one.
        if let Err(reason) = self.authentic(package) {
            let revision = self.live.revision();
            return self.outcome(package, Step::Refused(reason), revision);
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(first) = state.done.get(&package.change) {
            return first.clone();
        }
        if package.class == Class::L3 {
            let step = replacement::replace(
                self.replacer.as_ref(),
                &self.meter,
                &self.control,
                package,
                state.pending.as_ref(),
            );
            let outcome = self.outcome(package, step, self.live.revision());
            state.done.insert(package.change.clone(), outcome.clone());
            return outcome;
        }
        let outcome = match self.allowed(package, &state) {
            Err(reason) => self.outcome(package, Step::Refused(reason), self.live.revision()),
            Ok((_, true)) => {
                state.pending = Some(Pending {
                    change: package.change.clone(),
                    brings: package.brings.clone(),
                    settings: package.settings.clone(),
                });
                self.outcome(package, Step::Pending, self.live.revision())
            }
            Ok((settings, false)) => {
                self.live.replace(package.brings.clone(), settings);
                self.outcome(package, Step::Applied, package.brings.clone())
            }
        };
        state.done.insert(package.change.clone(), outcome.clone());
        outcome
    }

    /// The change waiting for the next start, if any.
    pub fn pending(&self) -> Option<Pending> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.pending.clone()
    }

    /// Checks 1 and 2 of 5.3: the proof is the twin host's, and the package is the one approved.
    fn authentic(&self, package: &Package) -> Result<(), String> {
        let (Some(approval), Some(proof)) = (&package.approval, &package.proof) else {
            return Err(match package.approval {
                None => "the package carries no approval".into(),
                Some(_) => "the package carries no proof".into(),
            });
        };
        if proof.kind != self.control.proof {
            return Err(format!(
                "the proof is `{}`, and the manifest accepts only `{}`",
                proof.kind, self.control.proof
            ));
        }
        if !(self.verifier)(&approval.digest, &proof.value) {
            return Err("the proof does not fit the approval".into());
        }
        if approval.package_digest != package.digest {
            return Err("the package is not the one approved: its digest differs".into());
        }
        Ok(())
    }

    /// Checks 3 to 5 of 5.3, then the values' types: the new settings, and whether any of them
    /// waits for a restart.
    fn allowed(
        &self,
        package: &Package,
        state: &State,
    ) -> Result<(SettingsRegistry, bool), String> {
        let identity = self.meter.identity();
        if package.component != identity.component {
            return Err(format!(
                "the package is for component `{}`",
                package.component
            ));
        }
        if package.binding != identity.manifest_digest {
            return Err("the package is for another manifest".into());
        }
        let revision = self.live.revision();
        if package.expects != revision {
            return Err(format!(
                "the package expects `{}`, and `{revision}` is in effect",
                package.expects
            ));
        }
        if let Some(pending) = &state.pending {
            return Err(format!("change `{}` waits for a restart", pending.change));
        }
        if self.meter.now() > package.valid_until {
            return Err("the package is no longer valid".into());
        }
        if !self.control.classes.contains(&package.class) {
            return Err(format!(
                "the manifest allows no class {} change",
                package.class.as_str()
            ));
        }
        // An allowed L2 change takes effect inside `rule_change::apply`, rule and revision at once.
        if package.class == Class::L2 {
            return rule_change::apply(&self.live, &self.control, package).map(|s| (s, false));
        }
        if package.class != Class::L1 {
            return Err(format!(
                "this framework does not yet take class {} changes",
                package.class.as_str()
            ));
        }
        if let Some((name, _)) = package
            .settings
            .iter()
            .find(|(name, _)| !self.control.settings.contains(name))
        {
            return Err(format!(
                "the manifest does not let the twin change `{name}`"
            ));
        }
        let current = self.live.current();
        let changed = current
            .changed(&package.settings)
            .map_err(|e| e.to_string())?;
        let restart = package
            .settings
            .iter()
            .any(|(name, _)| current.setting(name).is_some_and(|s| s.restart));
        Ok((changed, restart))
    }

    fn outcome(&self, package: &Package, step: Step, revision: String) -> Outcome {
        let (name, reason) = step.parts();
        let report = self.meter.change(
            &package.change,
            package.class.as_str(),
            name,
            &revision,
            reason,
        );
        Outcome {
            change: package.change.clone(),
            step,
            revision,
            report,
        }
    }
}
