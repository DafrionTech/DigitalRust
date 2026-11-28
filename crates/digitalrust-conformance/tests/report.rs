//! Step 4, Report (Aphrodites 4.1–4.3, 4.6, 4.7): outcome counts and lifecycle reports, and their
//! evidence form (reference Customer Inquiry §4).

use digitalrust_codecs::evidence;
use digitalrust_conformance::customer_inquiry;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::event::Event;
use digitalrust_core::operation::{Ending, Input, Output};
use digitalrust_runtime::components::{self, ComponentManager, Digests, Warnings};
use digitalrust_runtime::configuration::SettingsRegistry;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::events::{Fault, MemoryNetwork, relay};
use digitalrust_runtime::persistence::{MemoryStore, Outbox, StorageFailure};
use digitalrust_runtime::reporting::{self, Clock, LIFECYCLE, Lifecycle, MEASURE, Meter, NoMeter};
use serde_json::Value as Json;
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

const HOUR: i64 = 3_600_000;
/// 2026-11-23T11:00:00Z.
const START: i64 = 1_795_431_600_000;
const MANIFEST_DIGEST: &str =
    "sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979";

fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("an in-process memory request never waits"),
    }
}

struct Lab {
    manager: ComponentManager,
    customers: Arc<Dispatcher<MemoryStore>>,
    time: Arc<AtomicI64>,
    warnings: Arc<Mutex<Vec<String>>>,
}

impl Lab {
    fn new(bound: bool) -> Self {
        let settings =
            SettingsRegistry::load(&components::SETTINGS, [("deployment", "lab-1")]).unwrap();
        let manager = ComponentManager::new(&settings);
        manager.on_warning(|_| {});
        let store = MemoryStore::new(&customer_inquiry::MODEL);
        now(customer_inquiry::seed(&store)).unwrap();
        let customers = Arc::new(customer_inquiry::dispatcher(store));
        let mut manifest = customer_inquiry::manifest();
        if !bound {
            manifest.binding = None;
        }
        let digests = Digests {
            build: customer_inquiry::binding().build_digest,
            manifest: MANIFEST_DIGEST.into(),
        };
        manager
            .install_with(manifest, digests, customers.clone())
            .unwrap();
        Self {
            manager,
            customers,
            time: Arc::new(AtomicI64::new(START)),
            warnings: Arc::default(),
        }
    }

    fn meter(&self) -> Result<Meter, NoMeter> {
        let settings = SettingsRegistry::load(
            &reporting::SETTINGS,
            [("source", "urn:example:source:customer-inquiry-lab")],
        )
        .unwrap();
        let time = self.time.clone();
        let clock: Clock = Arc::new(move || time.load(Ordering::SeqCst));
        let sink = self.warnings.clone();
        let warn: Warnings = Arc::new(move |w| sink.lock().unwrap().push(w.to_owned()));
        Meter::new(
            &self.manager,
            customer_inquiry::COMPONENT,
            &settings,
            HOUR,
            clock,
            warn,
        )
    }

    fn advance(&self, ms: i64) {
        self.time.fetch_add(ms, Ordering::SeqCst);
    }

    /// One inquiry, counted under its one outcome, as the dispatcher wiring will do.
    fn inquire(&self, meter: &Meter, number: &str) -> &'static str {
        let input = Input::from([("customerNumber".to_owned(), Value::text(number))]);
        let outcome = match now(self.customers.dispatch("inquire_customer", input)) {
            Ending::Result(Output::Entity(Some(_))) => "found",
            Ending::Result(Output::Entity(None)) => "not_found",
            Ending::Unavailable(o) if o == "contention" => "contention",
            Ending::Failure => "storage_error",
            other => panic!("not an outcome of the reference: {other:?}"),
        };
        meter.count(&format!("inquire.{outcome}.count"));
        outcome
    }

    /// Steps 1 to 4 of the T1 scenario.
    fn four_outcomes(&self, meter: &Meter) {
        assert_eq!(self.inquire(meter, "0000000042"), "found");
        assert_eq!(self.inquire(meter, "0000000999"), "not_found");
        self.customers.store().fail_with(Some(StorageFailure::Busy));
        assert_eq!(self.inquire(meter, "0000000042"), "contention");
        self.customers
            .store()
            .fail_with(Some(StorageFailure::Failed));
        assert_eq!(self.inquire(meter, "0000000042"), "storage_error");
        self.customers.store().fail_with(None);
    }
}

fn text<'a>(event: &'a Event, key: &str) -> &'a str {
    match &event.data[key] {
        Value::Text(t) => t,
        other => panic!("`{key}` is {other:?}"),
    }
}

/// Reviewer check 1, and T1 steps 1 to 5 and 7.
#[test]
fn four_outcomes_in_one_period_give_four_counts_of_one() {
    let lab = Lab::new(true);
    let meter = lab.meter().unwrap();
    lab.four_outcomes(&meter);
    assert!(meter.close().is_empty(), "no report for a single execution");

    lab.advance(HOUR);
    let reports = meter.close();
    let mut counted: Vec<(&str, &str)> = reports
        .iter()
        .map(|r| (text(r, "metric"), text(r, "value")))
        .collect();
    counted.sort();
    assert_eq!(
        counted,
        [
            ("inquire.contention.count", "1"),
            ("inquire.found.count", "1"),
            ("inquire.not_found.count", "1"),
            ("inquire.storage_error.count", "1"),
        ]
    );
    for report in &reports {
        assert_eq!(report.ty, MEASURE);
        assert_eq!(text(report, "binding"), MANIFEST_DIGEST);
        assert_eq!(text(report, "unit"), "{inquiry}");
        assert_eq!(report.data["period.start"], Value::Int(START));
        assert_eq!(report.data["period.end"], Value::Int(START + HOUR));
    }
    assert!(meter.close().is_empty(), "a period closes once");

    // Step 7: the twin host is unreachable while the later period closes; the report is kept.
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    lab.inquire(&meter, "0000000042");
    lab.advance(HOUR);
    let later = meter.close();
    assert_eq!(later.len(), 1, "one count for the later period");
    now(store.transaction_with_events(|_, events| {
        events.extend(later);
        Ok(())
    }))
    .unwrap();
    let network = MemoryNetwork::with_faults([Fault::Drop]);
    assert_eq!(now(relay(&store, &network)).unwrap(), 0);
    assert_eq!(now(relay(&store, &network)).unwrap(), 1);
    let arrived = network.take();
    assert_eq!(arrived.len(), 1);
    assert_eq!(text(&arrived[0], "metric"), "inquire.found.count");
    assert!(lab.warnings.lock().unwrap().is_empty());
}

/// Reviewer check 2: no customer data and no model identifier, in the event or on the wire.
#[test]
fn a_report_carries_no_customer_data_and_no_model_identifier() {
    let lab = Lab::new(true);
    let meter = lab.meter().unwrap();
    lab.four_outcomes(&meter);
    lab.advance(HOUR);
    let mut reports = meter.close();
    reports.push(meter.lifecycle(Lifecycle::Running, None));
    let binding = customer_inquiry::binding();
    let mut forbidden: Vec<String> = vec![
        binding.element,
        binding.model_revision,
        binding.input_digest,
        "urn:example:model".into(),
        "urn:example:property".into(),
    ];
    for (number, first, last) in customer_inquiry::SEED {
        forbidden.extend([number, first, last].map(String::from));
    }
    forbidden.push("0000000999".into());
    for report in &reports {
        let wire = String::from_utf8(evidence::encode(report, &binding.twin)).unwrap();
        for word in &forbidden {
            assert!(!wire.contains(word.as_str()), "{word} in {wire}");
        }
    }
}

/// Reviewer check 4, and 4.7: a key the manifest does not declare, such as a technical figure,
/// sends nothing and warns of a defect.
#[test]
fn a_key_not_in_the_manifest_sends_nothing() {
    let lab = Lab::new(true);
    let meter = lab.meter().unwrap();
    meter.count("inquire.unknown.count");
    meter.count("inquire.response_time_ms");
    lab.advance(HOUR);
    assert!(meter.close().is_empty());
    let warnings = lab.warnings.lock().unwrap();
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].starts_with("defect:") && warnings[0].contains("inquire.unknown.count"));
}

#[test]
fn an_unbound_component_reports_nothing() {
    let lab = Lab::new(false);
    assert_eq!(lab.meter().err(), Some(NoMeter::Unbound));
}

/// Rule 4.6: a correction is a new report naming the original by its receipt, which stays as it was.
#[test]
fn a_correction_names_the_original_receipt() {
    let lab = Lab::new(true);
    let meter = lab.meter().unwrap();
    meter.count("inquire.found.count");
    lab.advance(HOUR);
    let original = meter.close().remove(0);
    let before = original.clone();
    lab.advance(60_000);
    let fix = Fields::from([("value".to_owned(), Value::text("2"))]);
    let corrected = meter.correct(&original, "admission-17", fix).unwrap();
    assert_eq!(original, before);
    assert_eq!(text(&corrected, "supersedes_digest"), "admission-17");
    assert_eq!(text(&corrected, "value"), "2");
    assert_eq!(text(&corrected, "revision"), "2");
    assert_eq!(text(&corrected, "record_id"), text(&original, "record_id"));
    assert_ne!(corrected.id, original.id);
    assert!(corrected.time > original.time);
    let wire = evidence::encode(&corrected, "example-twin");
    assert_eq!(evidence::decode(&wire).unwrap().0, corrected);

    let metric = Fields::from([("metric".to_owned(), Value::text("x"))]);
    assert!(meter.correct(&original, "admission-17", metric).is_err());

    let stopped = meter.lifecycle(Lifecycle::Stopped, None);
    let running = Fields::from([("state".to_owned(), Value::text("running"))]);
    let corrected = meter.correct(&stopped, "admission-18", running).unwrap();
    assert_eq!(text(&corrected, "supersedes_digest"), "admission-18");
    assert_ne!(corrected.id, stopped.id);
}

#[test]
fn lifecycle_reports_give_the_state_of_the_instance() {
    let lab = Lab::new(true);
    let meter = lab.meter().unwrap();
    let identity = lab.manager.identity(customer_inquiry::COMPONENT).unwrap();
    let states = [
        (Lifecycle::Running, "running"),
        (Lifecycle::Degraded, "degraded"),
        (Lifecycle::Stopped, "stopped"),
    ];
    let mut ids = Vec::new();
    for (state, name) in states {
        let report = meter.lifecycle(state, (name == "degraded").then_some("store unreachable"));
        assert_eq!(report.ty, LIFECYCLE);
        assert_eq!(text(&report, "state"), name);
        assert_eq!(text(&report, "binding"), MANIFEST_DIGEST);
        assert_eq!(text(&report, "build"), identity.build_digest);
        assert_eq!(text(&report, "instance"), identity.instance.as_str());
        assert_eq!(text(&report, "deployment"), "lab-1");
        assert_eq!(text(&report, "origin"), "measured_lab");
        let wire = evidence::encode(&report, "example-twin");
        assert_eq!(
            evidence::decode(&wire).unwrap(),
            (report.clone(), "example-twin".into())
        );
        ids.push(report.id);
    }
    ids.dedup();
    assert_eq!(ids.len(), 3);
}

fn example(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/aphrodites/Aphrodites_3_Schemas/examples/valid/evidence-{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

#[test]
fn the_evidence_examples_round_trip() {
    for name in ["measure", "lifecycle", "change"] {
        let body = example(name);
        let (event, twin) = evidence::decode(&body).unwrap();
        let again: Json = serde_json::from_slice(&evidence::encode(&event, &twin)).unwrap();
        let file: Json = serde_json::from_slice(&body).unwrap();
        assert_eq!(again, file, "{name}");
    }
}

#[test]
fn the_existing_twin_host_gets_no_binding_and_no_instance() {
    let (event, twin) = evidence::decode(&example("measure")).unwrap();
    let wire: Json = serde_json::from_slice(&evidence::encode_compatible(&event, &twin)).unwrap();
    let data = wire["data"].as_object().unwrap();
    assert!(!data.contains_key("binding") && !data.contains_key("instance"));
    assert_eq!(data["metric"], "inquire.found.count");
    assert_eq!(data["period"]["start"], "2026-11-23T11:00:00Z");
}

#[test]
fn an_evidence_event_outside_the_schema_is_refused() {
    let file: Json = serde_json::from_slice(&example("measure")).unwrap();
    let change = |f: fn(&mut Json)| {
        let mut j = file.clone();
        f(&mut j);
        evidence::decode(j.to_string().as_bytes())
    };
    assert!(change(|j| j["data"]["element"] = "urn:example:model#x".into()).is_err());
    assert!(change(|j| j["extra"] = 1.into()).is_err());
    assert!(
        change(|j| {
            j["data"].as_object_mut().unwrap().remove("metric");
        })
        .is_err()
    );
    assert!(change(|j| j["type"] = "org.freetakteam.aphrodites.other.v1".into()).is_err());
    assert!(change(|j| j["data"]["value"] = 1.into()).is_err());
}
