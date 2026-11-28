//! Step 5, Change a setting (Aphrodites 5.1–5.7, reviewer checks 1–5): the change engine on the
//! pinned change packages, and the T2 scenario of the reference Customer Inquiry (§5) at engine level.

use digitalrust_codecs::package::{self, EXAMPLE_KEY};
use digitalrust_codecs::{evidence, manifest};
use digitalrust_conformance::customer_inquiry;
use digitalrust_core::manifest::Control;
use digitalrust_runtime::change::{ChangeEngine, Outcome, Step};
use digitalrust_runtime::components::{self, ComponentManager, Digests};
use digitalrust_runtime::configuration::{LiveSettings, Setting, SettingType, SettingsRegistry};
use digitalrust_runtime::persistence::MemoryStore;
use digitalrust_runtime::reporting::{self, CHANGE, Clock, Lifecycle, Meter};
use serde_json::{Value as Json, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

/// 2026-11-23T12:00:00Z.
const NOON: i64 = 1_795_435_200_000;
const MANIFEST_DIGEST: &str =
    "sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979";

// `pool_size` is not in the reference; it shows a setting that needs a restart.
static SETTINGS: [Setting; 2] = [
    Setting::new("retry_after_seconds", SettingType::Integer, "5"),
    Setting::new("pool_size", SettingType::Integer, "4").restart(),
];

fn example(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/aphrodites/Aphrodites_3_Schemas/examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn control() -> Control {
    let (_, control) =
        manifest::read_with_control(&example("valid/manifest-customer-inquiry.json")).unwrap();
    control.unwrap()
}

struct Lab {
    engine: ChangeEngine,
    live: Arc<LiveSettings>,
    meter: Arc<Meter>,
    time: Arc<AtomicI64>,
}

impl Lab {
    fn new() -> Self {
        Self::with(control())
    }

    fn with(control: Control) -> Self {
        let deployment =
            SettingsRegistry::load(&components::SETTINGS, [("deployment", "lab-1")]).unwrap();
        let manager = ComponentManager::new(&deployment);
        manager.on_warning(|_| {});
        let customers = customer_inquiry::dispatcher(MemoryStore::new(&customer_inquiry::MODEL));
        let digests = Digests {
            build: customer_inquiry::binding().build_digest,
            manifest: MANIFEST_DIGEST.into(),
        };
        manager
            .install_with(customer_inquiry::manifest(), digests, Arc::new(customers))
            .unwrap();
        let time = Arc::new(AtomicI64::new(NOON));
        let clock: Clock = {
            let time = time.clone();
            Arc::new(move || time.load(Ordering::SeqCst))
        };
        let report = SettingsRegistry::load(
            &reporting::SETTINGS,
            [("source", "urn:example:source:customer-inquiry-lab")],
        )
        .unwrap();
        let meter = Arc::new(
            Meter::new(
                &manager,
                customer_inquiry::COMPONENT,
                &report,
                3_600_000,
                clock,
                Arc::new(|_| {}),
            )
            .unwrap(),
        );
        let live = Arc::new(LiveSettings::new(
            SettingsRegistry::load(&SETTINGS, [("retry_after_seconds", "5")]).unwrap(),
            "revision-1",
        ));
        let engine = ChangeEngine::new(
            meter.clone(),
            live.clone(),
            control,
            package::example_verifier(EXAMPLE_KEY),
        );
        Self {
            engine,
            live,
            meter,
            time,
        }
    }

    fn send(&self, bytes: &[u8]) -> Outcome {
        self.engine.apply(&package::read(bytes).unwrap())
    }

    fn retry_after(&self) -> i64 {
        self.live.current().integer("retry_after_seconds")
    }

    /// Whatever was refused, nothing changed.
    fn unchanged(&self, outcome: &Outcome, revision: &str, retry: i64) {
        assert_eq!(outcome.revision, revision);
        assert_eq!(self.live.revision(), revision);
        assert_eq!(self.retry_after(), retry);
    }

    fn lifecycle_revision(&self) -> Json {
        let wire = evidence::encode(
            &self.meter.lifecycle(Lifecycle::Running, None),
            "example-twin",
        );
        serde_json::from_slice::<Json>(&wire).unwrap()["data"]["revision"].clone()
    }
}

/// A package from the pinned L1 example with `change` applied to it, sealed by the example twin host.
fn signed(change: impl FnOnce(&mut Json)) -> Vec<u8> {
    let mut p: Json = serde_json::from_slice(&example("valid/package-l1-setting.json")).unwrap();
    change(&mut p);
    package::example_seal(
        &mut p,
        "example-approver",
        "2026-11-23T12:00:00Z",
        EXAMPLE_KEY,
    );
    p.to_string().into_bytes()
}

fn l1(change: &str, expects: &str, brings: &str, retry: i64) -> Vec<u8> {
    signed(|p| {
        p["change"] = json!(change);
        p["expects"] = json!(expects);
        p["brings"] = json!(brings);
        p["content"]["settings"] = json!({"retry_after_seconds": retry});
    })
}

fn refused(outcome: &Outcome) -> &str {
    match &outcome.step {
        Step::Refused(reason) => reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn t2_scenario() {
    let lab = Lab::new();
    // Step 1: report state.
    assert_eq!(lab.lifecycle_revision(), "revision-1");

    // Step 2: 5 to 30, revision 1 to 2.
    let applied = lab.send(&example("valid/package-l1-setting.json"));
    assert_eq!(applied.step, Step::Applied);
    assert_eq!(applied.revision, "revision-2");
    assert_eq!(lab.retry_after(), 30);
    assert_eq!(lab.lifecycle_revision(), "revision-2");
    let wire: Json =
        serde_json::from_slice(&evidence::encode(&applied.report, "example-twin")).unwrap();
    let pinned: Json = serde_json::from_slice(&example("valid/evidence-change.json")).unwrap();
    assert_eq!(wire["type"], CHANGE);
    for field in [
        "binding",
        "change",
        "class",
        "step",
        "revision",
        "observed_at",
        "origin",
    ] {
        assert_eq!(wire["data"][field], pinned["data"][field], "{field}");
    }
    assert_eq!(wire["data"].get("reason"), None);

    // Step 4: the same package again answers the first outcome, report included.
    let again = lab.send(&example("valid/package-l1-setting.json"));
    assert_eq!(again, applied);
    lab.unchanged(&again, "revision-2", 30);

    // Step 5: a package that expects revision 1.
    let stale = lab.send(&l1("change-0002", "revision-1", "revision-2", 60));
    assert_eq!(
        refused(&stale),
        "the package expects `revision-1`, and `revision-2` is in effect"
    );
    lab.unchanged(&stale, "revision-2", 30);

    // Step 6: back to 5, revision 2 to 3. An undo is a new change.
    let back = lab.send(&l1("change-0003", "revision-2", "revision-3", 5));
    assert_eq!(back.step, Step::Applied);
    assert_eq!(back.revision, "revision-3");
    assert_eq!(lab.retry_after(), 5);
    assert_eq!(lab.lifecycle_revision(), "revision-3");
}

// Reviewer check 2.
#[test]
fn a_package_altered_after_approval_is_refused() {
    let lab = Lab::new();
    let outcome = lab.send(&example("invalid/package-altered-after-approval.json"));
    assert_eq!(
        refused(&outcome),
        "the package is not the one approved: its digest differs"
    );
    lab.unchanged(&outcome, "revision-1", 5);
    let wire: Json =
        serde_json::from_slice(&evidence::encode(&outcome.report, "example-twin")).unwrap();
    assert_eq!(wire["data"]["step"], "refused");
    assert_eq!(
        wire["data"]["reason"],
        "the package is not the one approved: its digest differs"
    );
}

// Reviewer check 3.
#[test]
fn a_package_with_an_altered_approver_is_refused() {
    let lab = Lab::new();
    let outcome = lab.send(&example("invalid/package-altered-approver.json"));
    assert_eq!(refused(&outcome), "the proof does not fit the approval");
    lab.unchanged(&outcome, "revision-1", 5);
}

#[test]
fn a_package_without_approval_is_refused() {
    let lab = Lab::new();
    let outcome = lab.send(&example("invalid/package-missing-approval.json"));
    assert_eq!(refused(&outcome), "the package carries no approval");
    lab.unchanged(&outcome, "revision-1", 5);
}

// Reviewer check 4.
#[test]
fn a_setting_the_manifest_does_not_list_is_refused() {
    let lab = Lab::new();
    let outcome = lab.send(&signed(|p| {
        p["content"]["settings"] = json!({"pool_size": 8})
    }));
    assert_eq!(
        refused(&outcome),
        "the manifest does not let the twin change `pool_size`"
    );
    lab.unchanged(&outcome, "revision-1", 5);
}

// Reviewer check 5.
#[test]
fn the_same_package_twice_is_applied_once() {
    let lab = Lab::new();
    let first = lab.send(&example("valid/package-l1-setting.json"));
    // A later package moves the setting on; the repeat must not move it back.
    lab.send(&l1("change-0002", "revision-2", "revision-3", 7));
    let second = lab.send(&example("valid/package-l1-setting.json"));
    assert_eq!(second, first);
    assert_eq!(lab.live.revision(), "revision-3");
    assert_eq!(lab.retry_after(), 7);
}

#[test]
fn a_forged_package_cannot_take_the_change_id_of_a_real_one() {
    let lab = Lab::new();
    lab.send(&example("invalid/package-altered-after-approval.json"));
    let real = lab.send(&example("valid/package-l1-setting.json"));
    assert_eq!(real.step, Step::Applied);
}

#[test]
fn a_package_expecting_an_earlier_revision_is_refused() {
    let lab = Lab::new();
    lab.send(&example("valid/package-l1-setting.json"));
    let outcome = lab.send(&l1("change-0002", "revision-1", "revision-9", 60));
    assert_eq!(
        refused(&outcome),
        "the package expects `revision-1`, and `revision-2` is in effect"
    );
    lab.unchanged(&outcome, "revision-2", 30);
}

#[test]
fn an_expired_package_is_refused() {
    let lab = Lab::new();
    // 2027-01-31T00:00:01Z, one second after `valid_until`.
    lab.time.store(1_801_872_001_000, Ordering::SeqCst);
    let outcome = lab.send(&example("valid/package-l1-setting.json"));
    assert_eq!(refused(&outcome), "the package is no longer valid");
    lab.unchanged(&outcome, "revision-1", 5);
}

#[test]
fn a_wrong_typed_value_is_refused_with_nothing_changed() {
    let lab = Lab::new();
    let outcome = lab.send(&signed(|p| {
        p["content"]["settings"] = json!({"retry_after_seconds": "thirty"})
    }));
    assert_eq!(
        refused(&outcome),
        "setting `retry_after_seconds` must be Integer"
    );
    lab.unchanged(&outcome, "revision-1", 5);
}

#[test]
fn other_targets_and_classes_are_refused() {
    let lab = Lab::new();
    for (change, reason) in [
        (
            json!({"change": "c-1", "component": "policy-inquiry"}),
            "the package is for component `policy-inquiry`",
        ),
        (
            json!({"change": "c-2", "binding": format!("sha256:{}", "0".repeat(64))}),
            "the package is for another manifest",
        ),
        (
            json!({"change": "c-3", "class": "L2", "content": {"rule": "x", "content": "y"}}),
            "the manifest allows no class L2 change",
        ),
    ] {
        let outcome = lab.send(&signed(|p| {
            for (k, v) in change.as_object().unwrap() {
                p[k] = v.clone();
            }
        }));
        assert_eq!(refused(&outcome), reason);
        lab.unchanged(&outcome, "revision-1", 5);
    }
}

#[test]
fn a_setting_that_needs_a_restart_is_pending() {
    let mut control = control();
    control.settings.push("pool_size".into());
    let lab = Lab::with(control);
    let outcome = lab.send(&signed(|p| {
        p["content"]["settings"] = json!({"retry_after_seconds": 30, "pool_size": 8})
    }));
    assert_eq!(outcome.step, Step::Pending);
    // Whole or not at all: the live setting waits with the other.
    lab.unchanged(&outcome, "revision-1", 5);
    let pending = lab.engine.pending().unwrap();
    assert_eq!(pending.brings, "revision-2");
    assert_eq!(pending.settings.len(), 2);
    let next = lab.send(&l1("change-0002", "revision-1", "revision-2", 60));
    assert_eq!(refused(&next), "change `change-0001` waits for a restart");
}
