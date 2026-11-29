//! Reports to the twin host (Aphrodites 4.1–4.3, 4.6, 4.7): outcome counts per period as measure
//! reports, lifecycle reports, and change reports (5.5).
//!
//! A report is a core [`Event`] (4.1), so a caller stages it in the outbox like any other event and
//! [`crate::events::relay`] delivers it at least once, keeping it while the twin host is unreachable
//! (4.4). Nothing here waits for the twin host.
//!
//! The event data is flat plain values, with the field names of `evidence.schema.json`:
//!
//! - measure ([`MEASURE`]): `binding`, `instance`, `metric`, `value` (decimal text), `datatype`,
//!   `unit`, `observed_at`, `period.start`, `period.end`, `record_id`, `revision`, `origin`, and in
//!   a correction `supersedes_digest`;
//! - lifecycle ([`LIFECYCLE`]): `binding`, `build`, `instance`, `deployment`, `state`,
//!   `observed_at`, `origin`, optionally `reason` and `revision`, and in a correction `supersedes_digest`;
//! - change ([`CHANGE`]): `binding`, `instance`, `change`, `class`, `step`, `revision`,
//!   `observed_at`, `origin`, and for a refusal or a failure `reason`.
//!
//! Times (`observed_at`, `period.*`) are [`Value::Int`] milliseconds since the Unix epoch, UTC, like
//! [`Event::time`]; the evidence codec writes them as RFC 3339 and nests `period`.
//!
//! A report carries no business value and no model identifier (4.2, 4.3): only binding keys, the
//! manifest digest, the instance and the settings `source`, `origin` and `deployment`. Only measures
//! the manifest declares are counted, so a technical figure such as a response time never becomes
//! one (4.7).
// shortcut: traces and technical metrics to the deployer's collector (4.7) are not built; add them in digitalrust-host's telemetry component, never through this module.

use crate::components::{Component, ComponentManager, Identity, Warnings};
use crate::configuration::{LiveSettings, Setting, SettingType, SettingsRegistry};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::event::Event;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::Binding;
use digitalrust_core::operation::{Ending, Input, Operation};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MEASURE: &str = "org.freetakteam.aphrodites.measure.v1";
pub const LIFECYCLE: &str = "org.freetakteam.aphrodites.lifecycle.v1";
pub const CHANGE: &str = "org.freetakteam.aphrodites.change.v1";

/// The settings a meter reads (4.3). `deployment` is the component manager's.
pub static SETTINGS: [Setting; 2] = [
    Setting::new("source", SettingType::Text, ""),
    Setting::new("origin", SettingType::Text, "measured_lab"),
];

const ORIGINS: [&str; 3] = ["authored_demo", "measured_lab", "authorized_operational"];

/// Milliseconds since the Unix epoch, UTC. Injected so tests can end a period.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    })
}

/// Why no meter was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoMeter {
    /// The component is unbound or not installed, so it reports nothing (3.3).
    Unbound,
    /// This setting is missing or not one the schema allows.
    Setting(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Running,
    Degraded,
    Stopped,
}

impl Lifecycle {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Degraded => "degraded",
            Self::Stopped => "stopped",
        }
    }
}

/// The measure an execution of `operation` counts toward, from how it ended; `None` counts nothing.
/// Which outcome a measure counts is the application's business (Aphrodites §10).
pub type Outcome = fn(&str, &Ending) -> Option<&'static str>;

/// A component whose every execution is counted under its one outcome, once a meter is attached
/// (4.1). It is installed first, because a meter needs the installed instance's identity and binding.
pub struct Metered {
    inner: Arc<dyn Component>,
    outcome: Outcome,
    meter: OnceLock<Arc<Meter>>,
}

impl Metered {
    pub fn new(inner: Arc<dyn Component>, outcome: Outcome) -> Self {
        Self {
            inner,
            outcome,
            meter: OnceLock::new(),
        }
    }

    /// Starts counting. False when a meter is already attached.
    pub fn attach(&self, meter: Arc<Meter>) -> bool {
        self.meter.set(meter).is_ok()
    }

    /// The attached meter, to close its periods on a timer.
    pub fn meter(&self) -> Option<&Arc<Meter>> {
        self.meter.get()
    }
}

impl Component for Metered {
    fn operations(&self) -> Vec<Operation> {
        self.inner.operations()
    }

    fn serve<'a>(
        &'a self,
        operation: &'a str,
        input: Input,
    ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>> {
        Box::pin(async move {
            let ending = self.inner.serve(operation, input).await;
            if let (Some(meter), Some(key)) = (self.meter.get(), (self.outcome)(operation, &ending))
            {
                meter.count(key);
            }
            ending
        })
    }

    fn retry_after(&self, ending: &Ending) -> Option<u64> {
        self.inner.retry_after(ending)
    }
}

/// Counts executions per measure binding key and per period, and makes the reports of one bound
/// component instance.
pub struct Meter {
    /// Changed only by a replacement (7.4), as one, so a report never mixes two builds.
    bound: RwLock<Arc<(Identity, Binding)>>,
    source: String,
    origin: String,
    period: i64,
    clock: Clock,
    warn: Warnings,
    /// (period start, binding key) to count.
    counts: Mutex<BTreeMap<(i64, String), i64>>,
    lifecycle: AtomicU64,
    changes: AtomicU64,
    /// Set by the change engine, so the lifecycle report names the revision in effect (5.5).
    pub(crate) live: OnceLock<Arc<LiveSettings>>,
}

impl Meter {
    /// A meter for the installed `component`, with periods of `period_ms` aligned to the Unix epoch.
    /// Panics when `period_ms` is not positive: that is a defect of the caller.
    pub fn new(
        manager: &ComponentManager,
        component: &str,
        settings: &SettingsRegistry,
        period_ms: i64,
        clock: Clock,
        warn: Warnings,
    ) -> Result<Self, NoMeter> {
        assert!(period_ms > 0, "a reporting period must be positive");
        let (Some(binding), Some(identity)) =
            (manager.binding(component), manager.identity(component))
        else {
            return Err(NoMeter::Unbound);
        };
        let source = settings.text("source");
        if source.is_empty() {
            return Err(NoMeter::Setting("source"));
        }
        let origin = settings.text("origin");
        if !ORIGINS.contains(&origin) {
            return Err(NoMeter::Setting("origin"));
        }
        Ok(Self {
            bound: RwLock::new(Arc::new((identity, binding))),
            source: source.to_owned(),
            origin: origin.to_owned(),
            period: period_ms,
            clock,
            warn,
            counts: Mutex::default(),
            lifecycle: AtomicU64::new(0),
            changes: AtomicU64::new(0),
            live: OnceLock::new(),
        })
    }

    /// Counts one execution under the measure with binding `key`. Call it once per execution, for
    /// its one outcome. A key the manifest does not declare is a defect: it is warned about and
    /// nothing is sent for it.
    pub fn count(&self, key: &str) {
        let bound = self.bound();
        if !bound.1.measures.iter().any(|m| m.key == key) {
            (self.warn)(&format!(
                "defect: component `{}` counted `{key}`, which its manifest declares no measure for; nothing is sent for it",
                bound.0.component
            ));
            return;
        }
        let start = (self.clock)().div_euclid(self.period) * self.period;
        *lock(&self.counts)
            .entry((start, key.to_owned()))
            .or_default() += 1;
    }

    /// Closes every period that has ended by now: one measure report per key counted in it. A key
    /// with no execution in a period sends nothing for it.
    pub fn close(&self) -> Vec<Event> {
        let now = (self.clock)();
        let current = now.div_euclid(self.period) * self.period;
        let ended = {
            let mut counts = lock(&self.counts);
            let open = counts.split_off(&(current, String::new()));
            std::mem::replace(&mut *counts, open)
        };
        ended
            .into_iter()
            .map(|((start, key), n)| self.measure(now, start, &key, n))
            .collect()
    }

    fn measure(&self, now: i64, start: i64, key: &str, n: i64) -> Event {
        let bound = self.bound();
        let declared = bound.1.measures.iter().find(|m| m.key == key);
        let (unit, datatype) = declared.map_or(("", ""), |m| (&m.unit, &m.datatype));
        let end = start + self.period;
        // The instance keeps record IDs of two instances, or of one after a restart, apart.
        let record = format!("{key}/{}/{start}", bound.0.instance);
        let mut data = self.common(end);
        data.extend([
            ("metric".to_owned(), Value::text(key)),
            ("value".to_owned(), Value::text(n.to_string())),
            ("unit".to_owned(), Value::text(unit)),
            ("datatype".to_owned(), Value::text(datatype)),
            ("period.start".to_owned(), Value::Int(start)),
            ("period.end".to_owned(), Value::Int(end)),
            ("record_id".to_owned(), Value::text(&record)),
            ("revision".to_owned(), Value::text("1")),
        ]);
        self.event(format!("{record}/1"), MEASURE, now, data)
    }

    /// The state of this instance now. `reason` must carry no business value (4.3).
    pub fn lifecycle(&self, state: Lifecycle, reason: Option<&str>) -> Event {
        let now = (self.clock)();
        let mut data = self.common(now);
        let bound = self.bound();
        data.extend([
            ("build".to_owned(), Value::text(&bound.0.build_digest)),
            ("deployment".to_owned(), Value::text(&bound.0.deployment)),
            ("state".to_owned(), Value::text(state.as_str())),
        ]);
        if let Some(reason) = reason {
            data.insert("reason".to_owned(), Value::text(reason));
        }
        if let Some(live) = self.live.get() {
            data.insert("revision".to_owned(), Value::text(live.revision()));
        }
        let id = self.lifecycle_id();
        self.event(id, LIFECYCLE, now, data)
    }

    /// What happened to change `change` of `class`: `step` is `applied`, `pending`, `refused` or
    /// `failed`, with `revision` in effect after it.
    pub(crate) fn change(
        &self,
        change: &str,
        class: &str,
        step: &str,
        revision: &str,
        reason: Option<&str>,
    ) -> Event {
        let now = self.now();
        let mut data = self.common(now);
        data.extend([
            ("change".to_owned(), Value::text(change)),
            ("class".to_owned(), Value::text(class)),
            ("step".to_owned(), Value::text(step)),
            ("revision".to_owned(), Value::text(revision)),
        ]);
        if let Some(reason) = reason {
            data.insert("reason".to_owned(), Value::text(reason));
        }
        let n = self.changes.fetch_add(1, Ordering::Relaxed) + 1;
        self.event(
            format!("change/{}/{n}", self.identity().instance),
            CHANGE,
            now,
            data,
        )
    }

    pub(crate) fn now(&self) -> i64 {
        (self.clock)()
    }

    pub(crate) fn identity(&self) -> Identity {
        self.bound().0.clone()
    }

    /// From now on, reports are of the instance `identity` with `binding`: a replacement's (7.4).
    pub(crate) fn rebind(&self, identity: Identity, binding: Binding) {
        *self.bound.write().unwrap_or_else(|e| e.into_inner()) = Arc::new((identity, binding));
    }

    fn bound(&self) -> Arc<(Identity, Binding)> {
        // A rebind is one assignment, so a poisoned lock still holds a whole pair.
        self.bound.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// A new report that corrects `original`, named by what the twin host's `receipt` gave for it
    /// (4.6). `changes` may set only `value` of a measure, or `state` and `reason` of a lifecycle
    /// report; everything else is the original's. The original is never changed.
    pub fn correct(
        &self,
        original: &Event,
        receipt: &str,
        changes: Fields,
    ) -> Result<Event, String> {
        let allowed: &[&str] = match original.ty.as_str() {
            MEASURE => &["value"],
            LIFECYCLE => &["state", "reason"],
            other => return Err(format!("`{other}` is not a report this meter corrects")),
        };
        if let Some(key) = changes.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!("a correction cannot change `{key}`"));
        }
        let now = (self.clock)();
        let mut data = original.data.clone();
        data.extend(changes);
        data.insert("supersedes_digest".to_owned(), Value::text(receipt));
        data.insert("observed_at".to_owned(), Value::Int(now));
        let id = if original.ty == MEASURE {
            let text = |k: &str| match data.get(k) {
                Some(Value::Text(t)) => Ok(t.clone()),
                _ => Err(format!("the original measure has no `{k}`")),
            };
            let record = text("record_id")?;
            let revision = text("revision")?
                .parse::<u64>()
                .map_err(|_| "the original revision is not a whole number")?
                + 1;
            data.insert("revision".to_owned(), Value::text(revision.to_string()));
            format!("{record}/{revision}")
        } else {
            self.lifecycle_id()
        };
        Ok(self.event(id, &original.ty, now, data))
    }

    fn common(&self, observed_at: i64) -> Fields {
        let bound = self.bound();
        Fields::from([
            ("binding".to_owned(), Value::text(&bound.0.manifest_digest)),
            (
                "instance".to_owned(),
                Value::text(bound.0.instance.as_str()),
            ),
            ("observed_at".to_owned(), Value::Int(observed_at)),
            ("origin".to_owned(), Value::text(&self.origin)),
        ])
    }

    fn lifecycle_id(&self) -> String {
        let n = self.lifecycle.fetch_add(1, Ordering::Relaxed) + 1;
        format!("lifecycle/{}/{n}", self.identity().instance)
    }

    /// The ID is derived, not generated, so a report made again is recognised as a repeat (2.10).
    fn event(&self, id: String, ty: &str, time: i64, data: Fields) -> Event {
        Event {
            id: Id::from_text(id),
            source: self.source.clone(),
            ty: ty.to_owned(),
            time,
            data,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // Counts change by single inserts and a split, so a poisoned lock still holds whole counts.
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
