//! Step 5 over HTTP: the `contention` answer's `Retry-After` follows the live setting
//! (reference §5, T2 steps 3 and 7), and the change route hands packages to the host's handler.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_axum::ChangeHandler;
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::customer_inquiry;
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

fn router(manager: &Arc<ComponentManager>, changes: Option<ChangeHandler>) -> Router {
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    digitalrust_axum::components_with(manager.clone(), codecs, 8, changes)
}

fn inquire() -> Request<Body> {
    Request::post("/components/customer-inquiry/operations/inquire_customer")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"customerNumber": "0000000042"}).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn the_contention_answer_says_the_current_retry_after() {
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    customer_inquiry::seed(&store).await.unwrap();
    let seconds = Arc::new(AtomicI64::new(5));
    let live = seconds.clone();
    let component = Arc::new(
        customer_inquiry::component(store).with_retry_after(move || live.load(Ordering::SeqCst)),
    );
    let manager = Arc::new(ComponentManager::default());
    manager
        .install(customer_inquiry::manifest(), component.clone())
        .unwrap();
    let r = router(&manager, None);

    let found = r.clone().oneshot(inquire()).await.unwrap();
    assert_eq!(found.status(), StatusCode::OK);
    assert!(found.headers().get(header::RETRY_AFTER).is_none());

    // Section 4 step 3: another writer holds the lock.
    component
        .dispatcher
        .store()
        .fail_with(Some(StorageFailure::Busy));
    for wait in [5, 30, 5] {
        seconds.store(wait, Ordering::SeqCst);
        let busy = r.clone().oneshot(inquire()).await.unwrap();
        assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(busy.headers()[header::RETRY_AFTER], wait.to_string());
        let body = to_bytes(busy.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["outcome"], "contention");
    }
}

#[tokio::test]
async fn the_declared_default_is_five_seconds() {
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    let component = Arc::new(customer_inquiry::component(store));
    component
        .dispatcher
        .store()
        .fail_with(Some(StorageFailure::Busy));
    let manager = Arc::new(ComponentManager::default());
    manager
        .install(customer_inquiry::manifest(), component)
        .unwrap();
    let busy = router(&manager, None).oneshot(inquire()).await.unwrap();
    assert_eq!(busy.headers()[header::RETRY_AFTER], "5");
}

fn change(component: &str, body: &'static [u8]) -> Request<Body> {
    Request::post(format!("/components/{component}/changes"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn the_change_route_hands_the_package_to_the_handler() {
    let manager = Arc::new(ComponentManager::default());
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    manager
        .install(
            customer_inquiry::manifest(),
            Arc::new(customer_inquiry::component(store)),
        )
        .unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let handler: ChangeHandler = {
        let seen = seen.clone();
        Arc::new(move |component: &str, bytes: &[u8]| {
            seen.lock()
                .unwrap()
                .push((component.to_owned(), bytes.to_vec()));
            (StatusCode::ACCEPTED, json!({"outcome": "applied"}))
        })
    };
    let r = router(&manager, Some(handler));

    let answer = r
        .clone()
        .oneshot(change("customer-inquiry", br#"{"package":1}"#))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::ACCEPTED);
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"outcome": "applied"})
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [("customer-inquiry".to_owned(), br#"{"package":1}"#.to_vec())]
    );

    let unknown = r.oneshot(change("nobody", b"{}")).await.unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    assert_eq!(seen.lock().unwrap().len(), 1, "the handler is not asked");

    let unconfigured = router(&manager, None)
        .oneshot(change("customer-inquiry", b"{}"))
        .await
        .unwrap();
    assert_eq!(unconfigured.status(), StatusCode::NOT_IMPLEMENTED);
}

/// Customer Inquiry installed and bound, with a change engine over `kept`, configured at
/// revision 1 with the declared settings, as a host starts it.
struct Lab {
    manager: Arc<ComponentManager>,
    component: Arc<customer_inquiry::CustomerInquiry<MemoryStore>>,
    live: Arc<digitalrust_runtime::configuration::LiveSettings>,
    meter: Arc<digitalrust_runtime::reporting::Meter>,
    engine: Arc<digitalrust_runtime::change::ChangeEngine>,
}

const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/"
);

fn example(name: &str) -> Vec<u8> {
    std::fs::read(format!("{EXAMPLES}{name}")).unwrap()
}

async fn lab(kept: Arc<dyn digitalrust_runtime::change::ChangeStore>) -> Lab {
    use digitalrust_codecs::manifest;
    use digitalrust_codecs::package::{EXAMPLE_KEY, example_verifier};
    use digitalrust_runtime::change::ChangeEngine;
    use digitalrust_runtime::components::{self, Digests};
    use digitalrust_runtime::configuration::{LiveSettings, SettingsRegistry};
    use digitalrust_runtime::reporting::{self, Meter};

    let store = MemoryStore::new(&customer_inquiry::MODEL);
    customer_inquiry::seed(&store).await.unwrap();
    let declared = SettingsRegistry::load(
        &customer_inquiry::SETTINGS,
        std::iter::empty::<(&str, &str)>(),
    )
    .unwrap();
    let live = Arc::new(LiveSettings::new(declared, "revision-1"));
    let reading = live.clone();
    let component = Arc::new(
        customer_inquiry::component(store)
            .with_retry_after(move || reading.current().integer("retry_after_seconds")),
    );
    let deployment =
        SettingsRegistry::load(&components::SETTINGS, [("deployment", "lab-1")]).unwrap();
    let manager = Arc::new(ComponentManager::new(&deployment));
    manager.on_warning(|_| {});
    // The digest of the published manifest, which the pinned package names as its binding.
    let digests = Digests {
        build: customer_inquiry::binding().build_digest,
        manifest: "sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979".into(),
    };
    manager
        .install_with(customer_inquiry::manifest(), digests, component.clone())
        .unwrap();

    // 2026-11-23T12:00:00Z, before every package's `valid_until`.
    let source = SettingsRegistry::load(
        &reporting::SETTINGS,
        [("source", "urn:example:source:customer-inquiry-lab")],
    )
    .unwrap();
    let meter = Arc::new(
        Meter::new(
            &manager,
            customer_inquiry::COMPONENT,
            &source,
            3_600_000,
            Arc::new(|| 1_795_435_200_000),
            Arc::new(|_| {}),
        )
        .unwrap_or_else(|_| panic!("customer-inquiry is bound")),
    );
    let (_, control) =
        manifest::read_with_control(&example("manifest-customer-inquiry.json")).unwrap();
    let engine = Arc::new(
        ChangeEngine::new(
            meter.clone(),
            live.clone(),
            control.unwrap(),
            example_verifier(EXAMPLE_KEY),
            kept,
        )
        .unwrap(),
    );
    Lab {
        manager,
        component,
        live,
        meter,
        engine,
    }
}

/// The customer-inquiry T2 scenario over HTTP (reference §5; Step 5 reviewer checks 1 and 5): the
/// pinned package sets `retry_after_seconds` to 30, the contention answer says so, a repeat is
/// answered with the first outcome, a stale package is refused, and a second change sets it back.
#[tokio::test]
async fn customer_inquiry_t2_changes_the_retry_after_over_http() {
    use digitalrust_codecs::evidence;
    use digitalrust_codecs::package::{EXAMPLE_KEY, example_seal};
    use digitalrust_core::event::Event;
    use digitalrust_runtime::reporting::Lifecycle;

    let Lab {
        manager,
        component,
        live,
        meter,
        engine,
    } = lab(Arc::new(
        digitalrust_runtime::change::MemoryChangeStore::default(),
    ))
    .await;
    let reports = Arc::new(Mutex::new(Vec::<Event>::new()));
    let sink = reports.clone();
    let handler = digitalrust_axum::change_handler(
        customer_inquiry::COMPONENT,
        engine,
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    );
    let r = router(&manager, Some(handler));

    let send = |bytes: Vec<u8>| {
        let r = r.clone();
        async move {
            let request = Request::post("/components/customer-inquiry/changes")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(bytes))
                .unwrap();
            let response = r.oneshot(request).await.unwrap();
            let status = response.status();
            let body: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                    .unwrap();
            (status, body)
        }
    };
    let retry_after = || {
        let r = r.clone();
        let store = component.dispatcher.store();
        store.fail_with(Some(StorageFailure::Busy));
        async move {
            let busy = r.oneshot(inquire()).await.unwrap();
            assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
            busy.headers()[header::RETRY_AFTER]
                .to_str()
                .unwrap()
                .to_owned()
        }
    };
    // A later package the twin approves: the pinned one with other values, sealed with the example key.
    let package = |change: &str, expects: &str, brings: &str, seconds: i64| {
        let mut p: Value = serde_json::from_slice(&example("package-l1-setting.json")).unwrap();
        p["change"] = json!(change);
        p["expects"] = json!(expects);
        p["brings"] = json!(brings);
        p["content"]["settings"]["retry_after_seconds"] = json!(seconds);
        example_seal(
            &mut p,
            "example-approver",
            "2026-11-23T12:00:00Z",
            EXAMPLE_KEY,
        );
        serde_json::to_vec(&p).unwrap()
    };

    // 1. Revision 1.
    assert_eq!(
        meter.lifecycle(Lifecycle::Running, None).data["revision"],
        digitalrust_core::concept::Value::text("revision-1")
    );
    // 2. The pinned L1 package: 5 → 30, revision 1 → 2.
    let (status, body) = send(example("package-l1-setting.json")).await;
    assert_eq!(
        (status, body["step"].as_str(), body["revision"].as_str()),
        (StatusCode::OK, Some("applied"), Some("revision-2"))
    );
    // 3. The contention answer says 30.
    assert_eq!(retry_after().await, "30");
    // 4. The same package again: the first outcome; revision 2 stays.
    let (status, again) = send(example("package-l1-setting.json")).await;
    assert_eq!(
        (status, again["step"].as_str()),
        (StatusCode::OK, Some("applied"))
    );
    assert_eq!(live.revision(), "revision-2");
    // 5. A package that expects revision 1: refused, revision 2 stays.
    let (status, stale) = send(package("change-0003", "revision-1", "revision-9", 60)).await;
    assert_eq!(
        (status, stale["step"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("refused"))
    );
    assert!(
        stale["reason"].as_str().unwrap().contains("revision-2"),
        "{stale}"
    );
    assert_eq!(live.revision(), "revision-2");
    assert_eq!(retry_after().await, "30");
    // 6. Back to 5: revision 2 → 3.
    let (status, back) = send(package("change-0002", "revision-2", "revision-3", 5)).await;
    assert_eq!(
        (status, back["revision"].as_str()),
        (StatusCode::OK, Some("revision-3"))
    );
    assert_eq!(
        meter.lifecycle(Lifecycle::Running, None).data["revision"],
        digitalrust_core::concept::Value::text("revision-3")
    );
    // 7. The contention answer says 5 again.
    assert_eq!(retry_after().await, "5");
    // A forged package is refused like any other, and leaves no report to stage.
    let (status, forged) = send(example("../invalid/package-altered-after-approval.json")).await;
    assert_eq!(
        (status, forged["step"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("refused"))
    );

    // Each authentic package gave a change report, written per the evidence schema (5.5).
    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 4);
    for report in reports.iter() {
        let wire: Value =
            serde_json::from_slice(&evidence::encode(report, "example-twin")).unwrap();
        assert_eq!(wire["type"], "org.freetakteam.aphrodites.change.v1");
    }
}

/// Rule 5.4 across a restart over the host's file store: an applied change is in effect at the
/// next start, and the same package again answers its first outcome.
#[tokio::test]
async fn an_applied_change_is_in_effect_after_a_restart_over_the_change_file() {
    use digitalrust_codecs::package;
    use digitalrust_host::files::ChangeFile;

    let dir = std::env::temp_dir().join(format!("digitalrust-t2-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kept.json");
    let pinned = package::read(&example("package-l1-setting.json")).unwrap();

    let first = lab(Arc::new(ChangeFile::new(&path))).await;
    let applied = first.engine.apply(&pinned);
    assert_eq!(applied.step, digitalrust_runtime::change::Step::Applied);
    drop(first);

    let again = lab(Arc::new(ChangeFile::new(&path))).await;
    assert_eq!(again.live.revision(), "revision-2");
    assert_eq!(again.live.current().integer("retry_after_seconds"), 30);
    assert_eq!(
        again.engine.apply(&pinned),
        applied,
        "the first outcome, report included"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Rule 5.4 over a change file written whole, as before it became JSON lines: it is still read,
/// and after one more change and a restart both changes answer their first outcome.
#[tokio::test]
async fn a_change_file_in_the_old_format_still_loads() {
    use digitalrust_codecs::package::{self, EXAMPLE_KEY, example_seal};
    use digitalrust_host::files::ChangeFile;
    use digitalrust_runtime::change::Step;

    // A file `ChangeFile` wrote before 2026-12-07, after the pinned package was applied.
    const OLD: &str = r#"{"done":[{"change":"change-0001","reason":null,"report":{"data":{"binding":"sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979","change":"change-0001","class":"L1","instance":"01a25293-1a48-7000-9479-92997637a113","observed_at":1795435200000,"origin":"measured_lab","revision":"revision-2","step":"applied"},"datacontenttype":"application/json","id":"change/01a25293-1a48-7000-9479-92997637a113/1","source":"urn:example:source:customer-inquiry-lab","specversion":"1.0","time":"2026-11-23T12:00:00.000Z","type":"org.freetakteam.aphrodites.change.v1"},"revision":"revision-2","step":"applied"}],"pending":null,"revision":"revision-2","rules":[],"settings":[["retry_after_seconds",30]]}"#;
    let dir = std::env::temp_dir().join(format!("digitalrust-old-format-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kept.json");
    std::fs::write(&path, OLD).unwrap();
    let pinned = package::read(&example("package-l1-setting.json")).unwrap();
    let mut next: Value = serde_json::from_slice(&example("package-l1-setting.json")).unwrap();
    next["change"] = json!("change-0002");
    next["expects"] = json!("revision-2");
    next["brings"] = json!("revision-3");
    next["content"]["settings"]["retry_after_seconds"] = json!(7);
    example_seal(
        &mut next,
        "example-approver",
        "2026-11-23T12:00:00Z",
        EXAMPLE_KEY,
    );
    let next = package::read(&serde_json::to_vec(&next).unwrap()).unwrap();

    let first = lab(Arc::new(ChangeFile::new(&path))).await;
    assert_eq!(first.live.revision(), "revision-2");
    let migrated = std::fs::read_to_string(&path).unwrap();
    assert!(migrated.starts_with(r#"{"kept":"#) && migrated.ends_with('\n'));
    let old = first.engine.apply(&pinned);
    assert_eq!(old.step, Step::Applied, "the old file's outcome");
    let applied = first.engine.apply(&next);
    assert_eq!(applied.step, Step::Applied);
    drop(first);

    let again = lab(Arc::new(ChangeFile::new(&path))).await;
    assert_eq!(again.live.revision(), "revision-3");
    assert_eq!(again.live.current().integer("retry_after_seconds"), 7);
    assert_eq!(again.engine.apply(&pinned), old);
    assert_eq!(again.engine.apply(&next), applied);
    std::fs::remove_dir_all(&dir).unwrap();
}
