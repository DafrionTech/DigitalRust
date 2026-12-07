//! The change engine: applies a class L1 change package to a running component's live settings
//! (Aphrodites 5.1–5.7).
//!
//! A host reads the package bytes with `digitalrust_codecs::package::read` and hands the
//! [`Package`] to [`ChangeEngine::apply`]. The engine makes the five checks of 5.3, applies the
//! change whole or not at all and at most once (5.4), and answers an [`Outcome`] that carries its
//! change report (5.5). The host stages the report like any other; delivering it is not proof that
//! the change took effect, the report is.
//!
//! What must outlive the process, the revision, the twin's settings and rules, a pending change
//! and every outcome, is kept in a [`ChangeStore`] the host gives, and put back in effect at the
//! next start, where a pending change takes effect (5.4).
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
use digitalrust_core::manifest::{Class, Control, Package, Replacement};
use digitalrust_core::rule::ProductionRule;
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

/// What a change engine keeps across restarts, so that a change takes effect at most once and a
/// pending one at the next start (5.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// The revision in effect; None until a change took effect, and then the host's configured one is.
    pub revision: Option<String>,
    /// Each setting the twin changed, with its value in effect.
    pub settings: Vec<(String, Value)>,
    /// Each rule the twin changed, by key, with its content in effect as its package wrote it.
    pub rules: Vec<(String, String)>,
    pub pending: Option<Pending>,
    /// The outcome of every authentic package, by change ID: its first one, or `applied` once the
    /// pending change took effect at a start.
    pub done: BTreeMap<String, Outcome>,
}

impl Kept {
    /// The state without the outcomes.
    // shortcut: `done` stays whole in memory, bounded by the approved changes, which are human-rate governed events; compact outcomes older than N revisions if packages ever become machine-rate.
    fn state(&self) -> Self {
        Self {
            revision: self.revision.clone(),
            settings: self.settings.clone(),
            rules: self.rules.clone(),
            pending: self.pending.clone(),
            done: BTreeMap::new(),
        }
    }
}

/// Where a change engine keeps its [`Kept`] state. A host gives one that outlives its process.
pub trait ChangeStore: Send + Sync {
    /// The state saved last, with every outcome appended, or the default when nothing was saved.
    fn load(&self) -> Result<Kept, String>;
    /// Adds `kept.done`'s outcomes to the saved ones, replacing one of the same change, and makes
    /// the rest of `kept` the saved state; or fails and keeps the old state and outcomes.
    fn append(&self, kept: &Kept) -> Result<(), String>;
}

/// A [`ChangeStore`] in memory: it outlives an engine, not the process.
#[derive(Default)]
pub struct MemoryChangeStore(Mutex<Kept>);

impl ChangeStore for MemoryChangeStore {
    fn load(&self) -> Result<Kept, String> {
        Ok(self.0.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    fn append(&self, kept: &Kept) -> Result<(), String> {
        let mut saved = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut done = std::mem::take(&mut saved.done);
        done.extend(kept.done.clone());
        *saved = Kept {
            done,
            ..kept.clone()
        };
        Ok(())
    }
}

/// Sets `name` to `value` in `list`, in place or at its end.
fn keep<V: Clone>(list: &mut Vec<(String, V)>, name: &str, value: &V) {
    match list.iter_mut().find(|(n, _)| n == name) {
        Some((_, v)) => *v = value.clone(),
        None => list.push((name.to_owned(), value.clone())),
    }
}

/// An allowed change: its settings, whether one waits for a restart, and an L2's new rules.
type Allowed = (SettingsRegistry, bool, Option<Arc<[ProductionRule]>>);

/// Applies the twin's changes to one bound, running component.
pub struct ChangeEngine {
    meter: Arc<Meter>,
    live: Arc<LiveSettings>,
    control: Control,
    verifier: Verifier,
    store: Arc<dyn ChangeStore>,
    kept: Mutex<Kept>,
    started: Option<Outcome>,
    replacer: Option<Replacer>,
}

impl ChangeEngine {
    /// An engine for the component `meter` reports on, changing `live` as `control`, from its
    /// manifest, allows. From now on the meter's lifecycle reports name `live`'s revision.
    ///
    /// What `store` kept is put in effect first: the revision, the twin's settings and rules, and
    /// the outcomes. Then a change that waited for this start is applied and kept, and
    /// [`Self::started`] answers its report (5.4). Refused, with the kept state left as it was,
    /// when it cannot be read, put in effect or saved again; the host then does not start.
    /// Panics when the meter already has an engine: a component has one revision (5.5).
    pub fn new(
        meter: Arc<Meter>,
        live: Arc<LiveSettings>,
        control: Control,
        verifier: impl Fn(&str, &str) -> bool + Send + Sync + 'static,
        store: Arc<dyn ChangeStore>,
    ) -> Result<Self, String> {
        assert!(
            meter.live.get().is_none(),
            "a component has one change engine"
        );
        let kept = store.load()?;
        let mut engine = Self {
            meter,
            live,
            control,
            verifier: Box::new(verifier),
            store,
            kept: Mutex::default(),
            started: None,
            replacer: None,
        };
        engine.started = engine.restore(kept)?;
        assert!(
            engine.meter.live.set(engine.live.clone()).is_ok(),
            "a component has one change engine"
        );
        Ok(engine)
    }

    /// Puts `kept` in effect, then applies its pending change and answers that outcome.
    fn restore(&self, mut kept: Kept) -> Result<Option<Outcome>, String> {
        let unusable = |e: String| format!("the kept changes cannot be put in effect: {e}");
        if let Some(revision) = &kept.revision {
            let settings = self.live.current().changed(&kept.settings);
            let settings = settings.map_err(|e| unusable(e.to_string()))?;
            let mut rules = self.live.rules().to_vec();
            for (key, content) in &kept.rules {
                rule_change::restore(&self.live, &mut rules, key, content).map_err(unusable)?;
            }
            self.live.replace(revision.clone(), settings);
            self.live
                .current
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .rules = rules.into();
        }
        if let Some(pending) = kept.pending.take() {
            let settings = self.live.current().changed(&pending.settings);
            let settings = settings.map_err(|e| unusable(e.to_string()))?;
            for (name, value) in &pending.settings {
                keep(&mut kept.settings, name, value);
            }
            kept.revision = Some(pending.brings.clone());
            let outcome = self.outcome(
                &pending.change,
                Class::L1,
                Step::Applied,
                pending.brings.clone(),
            );
            let state = Kept {
                done: [(pending.change.clone(), outcome.clone())].into(),
                ..kept.state()
            };
            self.store.append(&state)?;
            kept.done.insert(pending.change, outcome.clone());
            self.live.replace(pending.brings, settings);
            *self.kept.lock().unwrap_or_else(|e| e.into_inner()) = kept;
            return Ok(Some(outcome));
        }
        *self.kept.lock().unwrap_or_else(|e| e.into_inner()) = kept;
        Ok(None)
    }

    /// The change that waited for this start and took effect at it, with its `applied` report for
    /// the host to stage.
    pub fn started(&self) -> Option<Outcome> {
        self.started.clone()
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
            return self.outcome_of(package, Step::Refused(reason), revision);
        }
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(first) = kept.done.get(&package.change) {
            return first.clone();
        }
        let before = self.live.revision();
        let mut next = kept.state();
        // The settings, and rules for an L2, to put in effect once `next` is kept (5.4).
        let mut effect = None;
        let outcome = if package.class == Class::L3 {
            let step = replacement::replace(
                self.replacer.as_ref(),
                &self.meter,
                &self.control,
                package,
                kept.pending.as_ref(),
            );
            self.outcome_of(package, step, before.clone())
        } else {
            match self.allowed(package, &kept) {
                Err(reason) => self.outcome_of(package, Step::Refused(reason), before.clone()),
                Ok((_, true, _)) => {
                    next.pending = Some(Pending {
                        change: package.change.clone(),
                        brings: package.brings.clone(),
                        settings: package.settings.clone(),
                    });
                    self.outcome_of(package, Step::Pending, before.clone())
                }
                Ok((settings, false, rules)) => {
                    next.revision = Some(package.brings.clone());
                    for (name, value) in &package.settings {
                        keep(&mut next.settings, name, value);
                    }
                    if let Some(rule) = &package.rule {
                        keep(&mut next.rules, &rule.key, &rule.content);
                    }
                    effect = Some((settings, rules));
                    self.outcome_of(package, Step::Applied, package.brings.clone())
                }
            }
        };
        next.done.insert(package.change.clone(), outcome.clone());
        if let Err(e) = self.store.append(&next) {
            if package.class != Class::L3 && matches!(outcome.step, Step::Applied | Step::Pending) {
                // Nothing was put in effect yet, so the old state stays whole.
                let reason = format!("the change could not be kept: {e}");
                return self.outcome_of(package, Step::Failed(reason), before);
            }
            // shortcut: a refusal or a replacement the store could not keep is remembered in memory only, so after a restart a resent one is checked again and `expects` stops it; report the store's failure once the engine has a warning sink.
        }
        if let Some((settings, rules)) = effect {
            let mut live = self.live.current.write().unwrap_or_else(|e| e.into_inner());
            (live.revision, live.settings) = (package.brings.clone(), Arc::new(settings));
            if let Some(rules) = rules {
                live.rules = rules;
            }
        }
        next.done = std::mem::take(&mut kept.done);
        next.done.insert(package.change.clone(), outcome.clone());
        *kept = next;
        outcome
    }

    /// An operator replaces the component at the framework (7.1) by the new component
    /// `replacement` names, at version `brings`. It takes the twin's way without the package: the
    /// same checks and way-back check, the start over the same store and live settings, and the
    /// old build active when anything fails (7.2, 7.4). The revision stays as it is, and no change
    /// report is made, since no change package was sent.
    pub fn replace_by_operator(&self, replacement: &Replacement, brings: &str) -> Step {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pending) = &kept.pending {
            return Step::Refused(format!("change `{}` waits for a restart", pending.change));
        }
        match replacement::swap(self.replacer.as_ref(), &self.meter, replacement, brings) {
            Ok(()) => Step::Applied,
            Err(step) => step,
        }
    }

    /// The change waiting for the next start, if any.
    pub fn pending(&self) -> Option<Pending> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.pending.clone()
    }

    /// Checks 1 and 2 of 5.3: the proof is the twin host's, and the package is the one approved.
    /// [`Self::apply`] refuses a package that fails them; a host stages no report for that refusal,
    /// so a forged package cannot add one.
    pub fn authentic(&self, package: &Package) -> Result<(), String> {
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

    /// Checks 3 to 5 of 5.3, then the values' types: the new settings, whether any of them waits
    /// for a restart, and for an L2 the new rules. Nothing is put in effect here.
    fn allowed(&self, package: &Package, state: &Kept) -> Result<Allowed, String> {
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
        if package.class == Class::L2 {
            let rules = rule_change::candidate(&self.live, &self.control, package)?;
            let settings = self
                .live
                .current()
                .changed(&[])
                .map_err(|e| e.to_string())?;
            return Ok((settings, false, Some(rules)));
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
        Ok((changed, restart, None))
    }

    fn outcome_of(&self, package: &Package, step: Step, revision: String) -> Outcome {
        self.outcome(&package.change, package.class, step, revision)
    }

    fn outcome(&self, change: &str, class: Class, step: Step, revision: String) -> Outcome {
        let (name, reason) = step.parts();
        let report = self
            .meter
            .change(change, class.as_str(), name, &revision, reason);
        Outcome {
            change: change.to_owned(),
            step,
            revision,
            report,
        }
    }
}
