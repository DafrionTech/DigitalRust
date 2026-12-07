//! `TwinHost` against a mock of the existing twin host (Aphrodites §10, rules 4.4 and 4.5).

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::Model;
use digitalrust_host::twin::{Encoder, Status, TwinHost};
use digitalrust_runtime::events::{Event, Network, relay};
use digitalrust_runtime::persistence::{MemoryStore, Outbox};
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

static MODEL: Model = Model {
    types: &[],
    relationships: &[],
};

const EXAMPLE: &str = include_str!(
    "../../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/evidence-measure.json"
);
const SOURCE: &str = "urn:example:source:customer-inquiry-lab";
const OUTCOMES: [&str; 4] = ["found", "not_found", "contention", "storage_error"];

const ENVELOPE: &[&str] = &[
    "specversion",
    "id",
    "source",
    "type",
    "time",
    "twin",
    "datacontenttype",
    "data",
];
const MEASURE: &[&str] = &[
    "binding",
    "instance",
    "metric",
    "value",
    "datatype",
    "unit",
    "observed_at",
    "period",
    "record_id",
    "revision",
    "origin",
    "supersedes_digest",
];

/// The existing twin host as §10 describes it: admits, dedupes by (source, ID), records a decimal
/// measure and refuses any field it does not know. Strict, it also refuses `binding` and `instance`.
#[derive(Default)]
struct Twin {
    strict: bool,
    unreachable: bool,
    /// By admission number: status, and the measure's data when recorded.
    admissions: Vec<(&'static str, Option<Json>)>,
    seen: HashMap<(String, String), usize>,
}

type Mock = Arc<Mutex<Twin>>;

impl Twin {
    fn verdict(&self, report: &Json) -> &'static str {
        let known = |object: &Json, keys: &[&str]| {
            object
                .as_object()
                .is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())))
        };
        let data = &report["data"];
        let strict_ok =
            !self.strict || (data.get("binding").is_none() && data.get("instance").is_none());
        let ok = report["specversion"] == "1.0"
            && report["type"] == "org.freetakteam.aphrodites.measure.v1"
            && known(report, ENVELOPE)
            && known(data, MEASURE)
            && data["value"]
                .as_str()
                .is_some_and(|v| v.parse::<f64>().is_ok())
            && strict_ok;
        if ok { "processed" } else { "rejected" }
    }

    /// The recorded values of `metric`.
    fn recorded(&self, metric: &str) -> Vec<String> {
        self.admissions
            .iter()
            .filter_map(|(_, data)| data.as_ref())
            .filter(|d| d["metric"] == metric)
            .map(|d| d["value"].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}

async fn admit(State(twin): State<Mock>, body: String) -> Response {
    let mut twin = twin.lock().unwrap();
    if twin.unreachable {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let Ok(report) = serde_json::from_str::<Json>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let (Some(source), Some(id)) = (report["source"].as_str(), report["id"].as_str()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let key = (source.to_owned(), id.to_owned());
    let n = match twin.seen.get(&key) {
        Some(&n) => n,
        None => {
            let status = twin.verdict(&report);
            let data = (status == "processed").then(|| report["data"].clone());
            twin.admissions.push((status, data));
            let n = twin.admissions.len() - 1;
            twin.seen.insert(key, n);
            n
        }
    };
    (
        StatusCode::ACCEPTED,
        axum::Json(json!({"admission_id": format!("adm-{n}")})),
    )
        .into_response()
}

async fn read_back(State(twin): State<Mock>, Path(admission): Path<String>) -> Response {
    let twin = twin.lock().unwrap();
    if twin.unreachable {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let found = admission
        .strip_prefix("adm-")
        .and_then(|n| n.parse::<usize>().ok())
        .and_then(|n| twin.admissions.get(n).map(|a| (n, a.0)));
    match found {
        Some((n, "processed")) => {
            axum::Json(json!({"status": "processed", "digest": format!("receipt-{n}")}))
                .into_response()
        }
        Some((_, status)) => axum::Json(json!({"status": status})).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Starts a mock twin host and returns its state and `host:port`.
async fn mock(strict: bool) -> (Mock, String) {
    let twin: Mock = Arc::new(Mutex::new(Twin {
        strict,
        ..Twin::default()
    }));
    let app = Router::new()
        .route("/events", post(admit))
        .route("/admissions/{admission}", get(read_back))
        .with_state(twin.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let authority = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, app).await });
    (twin, authority)
}

/// Stand-in for the evidence encoder: the example measure with the event's ID, source and data.
fn encoder() -> Encoder {
    Arc::new(|event: &Event| {
        let mut report: Json = serde_json::from_str(EXAMPLE).unwrap();
        report["id"] = json!(event.id.as_str());
        report["source"] = json!(event.source);
        for (key, value) in &event.data {
            report["data"][key] = match value {
                Value::Text(t) => json!(t),
                Value::Int(n) => json!(n.to_string()),
                Value::Bool(b) => json!(b),
            };
        }
        serde_json::to_vec(&report).unwrap()
    })
}

fn report(outcome: &str, extra: &[(&str, &str)]) -> Event {
    let mut data = Fields::from([
        (
            "metric".to_owned(),
            Value::text(format!("inquire.{outcome}.count")),
        ),
        (
            "record_id".to_owned(),
            Value::text(format!("{outcome}/2026-11-23T12")),
        ),
    ]);
    data.extend(
        extra
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Value::text(*v))),
    );
    Event::new(SOURCE, "org.freetakteam.aphrodites.measure.v1", data)
}

async fn stage(store: &MemoryStore, event: &Event) {
    let event = event.clone();
    store
        .transaction_with_events(|_, events| {
            events.push(event);
            Ok(())
        })
        .await
        .unwrap();
}

fn warnings() -> (
    Arc<Mutex<Vec<String>>>,
    impl Fn(&str) + Send + Sync + 'static,
) {
    let got = Arc::new(Mutex::new(Vec::new()));
    let sink = got.clone();
    (got, move |w: &str| sink.lock().unwrap().push(w.to_owned()))
}

#[tokio::test]
async fn relayed_reports_are_recorded_and_their_receipts_say_so() {
    let (twin, authority) = mock(false).await;
    let host = TwinHost::new(authority, encoder(), |w| panic!("unexpected warning: {w}"));
    let store = MemoryStore::new(&MODEL);
    let reports: Vec<Event> = OUTCOMES.iter().map(|o| report(o, &[])).collect();
    for r in &reports {
        stage(&store, r).await;
    }

    assert_eq!(relay(&store, &host).await.unwrap(), 4);
    assert!(store.pending().await.unwrap().is_empty());
    for (outcome, r) in OUTCOMES.iter().zip(&reports) {
        assert!(host.admission(&r.id).is_some());
        let receipt = host.receipt(&r.id).await.unwrap();
        assert_eq!(receipt.status, Status::Processed);
        assert!(receipt.recorded());
        assert!(receipt.digest.is_some(), "a correction needs it");
        assert_eq!(
            twin.lock()
                .unwrap()
                .recorded(&format!("inquire.{outcome}.count")),
            ["1"]
        );
    }
}

/// Reviewer check 3.
#[tokio::test]
async fn reports_wait_while_the_host_is_unreachable_and_arrive_once_after() {
    let (twin, authority) = mock(false).await;
    let (warned, warn) = warnings();
    let host = TwinHost::new(authority, encoder(), warn);
    let store = MemoryStore::new(&MODEL);
    let reports = [report("found", &[]), report("not_found", &[])];

    twin.lock().unwrap().unreachable = true;
    for r in &reports {
        stage(&store, r).await;
    }
    assert_eq!(relay(&store, &host).await.unwrap(), 0);
    assert_eq!(store.pending().await.unwrap().len(), 2);
    assert_eq!(
        warned.lock().unwrap().len(),
        1,
        "the relay stops at the first"
    );
    assert!(warned.lock().unwrap()[0].contains("waits"));
    assert_eq!(host.receipt(&reports[0].id).await, None);

    // No host listening at all is the same.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = closed.local_addr().unwrap().to_string();
    drop(closed);
    let (_, warn) = warnings();
    let nowhere = TwinHost::new(gone, encoder(), warn);
    assert_eq!(relay(&store, &nowhere).await.unwrap(), 0);
    assert_eq!(store.pending().await.unwrap().len(), 2);

    twin.lock().unwrap().unreachable = false;
    // A repeat, as when the host admitted a report but its answer was lost.
    assert!(host.send(&reports[0]).await);
    assert_eq!(relay(&store, &host).await.unwrap(), 2);
    assert!(host.send(&reports[1]).await);
    assert_eq!(relay(&store, &host).await.unwrap(), 0);

    {
        let twin = twin.lock().unwrap();
        assert_eq!(twin.admissions.len(), 2);
        assert_eq!(twin.recorded("inquire.found.count"), ["1"]);
        assert_eq!(twin.recorded("inquire.not_found.count"), ["1"]);
    }
    for r in &reports {
        assert_eq!(host.receipt(&r.id).await.unwrap().status, Status::Processed);
    }
}

#[tokio::test]
async fn a_rejected_report_is_admitted_but_not_recorded() {
    let (twin, authority) = mock(false).await;
    let host = TwinHost::new(authority, encoder(), |w| panic!("unexpected warning: {w}"));
    let unknown_field = report("found", &[("colour", "red")]);
    assert!(host.send(&unknown_field).await, "taken in");
    let receipt = host.receipt(&unknown_field.id).await.unwrap();
    assert_eq!(receipt.status, Status::Rejected);
    assert!(!receipt.recorded());
    assert!(
        twin.lock()
            .unwrap()
            .recorded("inquire.found.count")
            .is_empty()
    );

    // Like the existing host, a strict one refuses `binding` and `instance`, which the example carries.
    let (strict, authority) = mock(true).await;
    let host = TwinHost::new(authority, encoder(), |w| panic!("unexpected warning: {w}"));
    let with_binding = report("found", &[]);
    assert!(host.send(&with_binding).await);
    assert_eq!(
        host.receipt(&with_binding.id).await.unwrap().status,
        Status::Rejected
    );
    assert!(
        strict
            .lock()
            .unwrap()
            .recorded("inquire.found.count")
            .is_empty()
    );

    // Refused at the door (4xx): a resend cannot help, so it leaves the outbox and reads back rejected.
    let (_, authority) = mock(false).await;
    let (warned, warn) = warnings();
    let garbage: Encoder = Arc::new(|_| b"not json".to_vec());
    let host = TwinHost::new(authority, garbage, warn);
    let malformed = report("found", &[]);
    assert!(host.send(&malformed).await);
    assert_eq!(host.admission(&malformed.id), None);
    assert_eq!(
        host.receipt(&malformed.id).await.unwrap().status,
        Status::Rejected
    );
    assert!(warned.lock().unwrap()[0].contains("refused"));
}

/// A 2xx without an admission identifier is final too: waiting on it would block every later report.
#[tokio::test]
async fn a_report_taken_without_an_admission_identifier_does_not_block_the_outbox() {
    let app = Router::new().route("/events", post(|| async { StatusCode::OK }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let authority = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let (warned, warn) = warnings();
    let host = TwinHost::new(authority, encoder(), warn);
    let store = MemoryStore::new(&MODEL);
    let reports = [report("found", &[]), report("not_found", &[])];
    for r in &reports {
        stage(&store, r).await;
    }
    assert_eq!(relay(&store, &host).await.unwrap(), 2);
    assert!(store.pending().await.unwrap().is_empty());
    assert_eq!(host.admission(&reports[0].id), None);
    let warned = warned.lock().unwrap();
    assert_eq!(warned.len(), 2);
    assert!(warned[0].contains("no admission identifier"));
}

/// The customer-inquiry T1 scenario end to end (reference §4; reviewer checks 1 and 3): four
/// inquiries through the component manager, counted under their outcomes, reported when the period
/// ends, relayed through the outbox to the twin host and confirmed by reading the receipts back.
#[tokio::test]
async fn customer_inquiry_t1_counts_reach_the_twin_host() {
    use digitalrust_codecs::evidence;
    use digitalrust_conformance::customer_inquiry;
    use digitalrust_core::operation::{Ending, Input};
    use digitalrust_runtime::components::{self, Component, ComponentManager, Digests};
    use digitalrust_runtime::configuration::SettingsRegistry;
    use digitalrust_runtime::dispatcher::Dispatcher;
    use digitalrust_runtime::persistence::StorageFailure;
    use digitalrust_runtime::reporting::{self, Meter, Metered};
    use std::sync::atomic::{AtomicI64, Ordering};

    const HOUR: i64 = 3_600_000;
    let settings =
        SettingsRegistry::load(&components::SETTINGS, [("deployment", "lab-1")]).unwrap();
    let manager = ComponentManager::new(&settings);
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    customer_inquiry::seed(&store).await.unwrap();
    let customers: Arc<Dispatcher<MemoryStore>> = Arc::new(customer_inquiry::dispatcher(store));
    let metered = Arc::new(Metered::new(customers.clone(), customer_inquiry::outcome));
    let digests = Digests {
        build: format!("sha256:{}", "b".repeat(64)),
        manifest: format!("sha256:{}", "a".repeat(64)),
    };
    manager
        .install_with(
            customer_inquiry::manifest(),
            digests,
            metered.clone() as Arc<dyn Component>,
        )
        .unwrap();

    let time = Arc::new(AtomicI64::new(489_971 * HOUR));
    let clock = time.clone();
    let source = SettingsRegistry::load(&reporting::SETTINGS, [("source", SOURCE)]).unwrap();
    let meter = Meter::new(
        &manager,
        "customer-inquiry",
        &source,
        HOUR,
        Arc::new(move || clock.load(Ordering::SeqCst)),
        Arc::new(|_| {}),
    )
    .unwrap_or_else(|_| panic!("the customer-inquiry component is bound"));
    assert!(metered.attach(Arc::new(meter)));
    let meter = metered.meter().unwrap().clone();

    let inquire = |number: &str| {
        let input = Input::from([("customerNumber".to_owned(), Value::text(number))]);
        let manager = &manager;
        async move {
            manager
                .call("customer-inquiry", "inquire_customer", input)
                .await
        }
    };
    let (twin, authority) = mock(false).await;
    let (warned, warn) = warnings();
    let host = TwinHost::new(
        authority,
        Arc::new(|e: &Event| evidence::encode(e, "example-twin")),
        warn,
    );

    // Steps 1–4: the four outcomes, one each.
    assert!(matches!(inquire("0000000042").await, Ending::Result(_)));
    assert!(matches!(inquire("0000000999").await, Ending::Result(_)));
    customers.store().fail_with(Some(StorageFailure::Busy));
    assert!(matches!(
        inquire("0000000042").await,
        Ending::Unavailable(_)
    ));
    customers.store().fail_with(Some(StorageFailure::Failed));
    assert!(matches!(inquire("0000000042").await, Ending::Failure));
    customers.store().fail_with(None);

    // Step 5: end the period, relay, and read each report's receipt back.
    time.fetch_add(HOUR, Ordering::SeqCst);
    let reports = meter.close();
    assert_eq!(reports.len(), 4);
    for report in &reports {
        stage(customers.store(), report).await;
    }
    assert_eq!(relay(customers.store(), &host).await, Ok(4));
    for report in &reports {
        let receipt = host.receipt(&report.id).await.unwrap();
        assert_eq!(receipt.status, Status::Processed, "{}", report.id);
    }
    for outcome in OUTCOMES {
        let metric = format!("inquire.{outcome}.count");
        assert_eq!(twin.lock().unwrap().recorded(&metric), ["1"], "{metric}");
    }

    // Check 3: with the twin host unreachable the inquiry is answered at once; the count waits.
    twin.lock().unwrap().unreachable = true;
    assert!(matches!(inquire("0000000042").await, Ending::Result(_)));
    time.fetch_add(HOUR, Ordering::SeqCst);
    let later = meter.close();
    assert_eq!(later.len(), 1);
    stage(customers.store(), &later[0]).await;
    assert_eq!(relay(customers.store(), &host).await, Ok(0));
    assert_eq!(customers.store().pending().await.unwrap().len(), 1);
    assert!(
        !warned.lock().unwrap().is_empty(),
        "the waiting report is warned about"
    );
    twin.lock().unwrap().unreachable = false;
    assert_eq!(relay(customers.store(), &host).await, Ok(1));
    assert_eq!(relay(customers.store(), &host).await, Ok(0), "sent once");
    assert_eq!(
        twin.lock().unwrap().recorded("inquire.found.count"),
        ["1", "1"]
    );
}
