//! Step 7, Replace a component (Aphrodites 7.1–7.5): the customer-inquiry T3 scenario over HTTP
//! (reference §6) and reviewer checks 1–5, with artifacts from `digitalrust_host::installation`.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::digest::{manifest_digest, sha256_digest};
use digitalrust_codecs::package::{self, EXAMPLE_KEY, example_seal, example_verifier};
use digitalrust_codecs::{CodecRegistry, JsonCodec, manifest};
use digitalrust_conformance::customer_inquiry;
use digitalrust_core::concept::Value as V;
use digitalrust_core::event::Event;
use digitalrust_host::installation::{Installation, artifact};
use digitalrust_runtime::change::{ChangeEngine, Outcome, Step};
use digitalrust_runtime::components::{self, Component, ComponentManager, Digests, Identity};
use digitalrust_runtime::configuration::{LiveSettings, SettingsRegistry};
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure};
use digitalrust_runtime::reporting::{self, Lifecycle, Meter};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const EXAMPLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/"
);
const PUBLISHED: &str = "sha256:5ce2d8d72ce65c20ab735805c80047f2fc566171790149ff06c75ae31e78d979";
const GOOD: &str = "customer-inquiry-1.0.1";

fn example(name: &str) -> Vec<u8> {
    std::fs::read(format!("{EXAMPLES}{name}")).unwrap()
}

/// The published manifest at `version` with `build` in its binding, at level C, which this
/// framework offers.
fn manifest_json(version: &str, build: &str) -> Value {
    let mut m: Value = serde_json::from_slice(&example("manifest-customer-inquiry.json")).unwrap();
    m["component"]["version"] = json!(version);
    m["component"]["needs"]["level"] = json!("C");
    m["binding"]["build_digest"] = json!(build);
    m
}

fn v100() -> Value {
    manifest_json("1.0.0", &customer_inquiry::binding().build_digest)
}

fn v101() -> Value {
    manifest_json("1.0.1", customer_inquiry::BUILD_1_0_1)
}

/// A fresh artifact directory for one test.
fn artifacts(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("step7-{test}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes an artifact and answers its reference and digest.
fn put(dir: &std::path::Path, file: &str, manifest: &Value, build: &str) -> (String, String) {
    let bytes = artifact(manifest, build);
    std::fs::write(dir.join(file), &bytes).unwrap();
    (format!("artifact:{file}"), sha256_digest(&bytes))
}

/// An L3 package from the pinned example, sealed by the example twin host.
fn l3(
    change: &str,
    binding: &str,
    expects: &str,
    brings: &str,
    new: (&str, &str),
    brings_binding: &str,
) -> Vec<u8> {
    let mut p: Value = serde_json::from_slice(&example("package-l3-replacement.json")).unwrap();
    p["change"] = json!(change);
    p["binding"] = json!(binding);
    p["expects"] = json!(expects);
    p["brings"] = json!(brings);
    p["content"]["package"] = json!({"reference": new.0, "digest": new.1});
    p["content"]["brings_binding"] = json!(brings_binding);
    example_seal(
        &mut p,
        "example-approver",
        "2026-11-23T12:00:00Z",
        EXAMPLE_KEY,
    );
    serde_json::to_vec(&p).unwrap()
}

/// An L1 package setting `retry_after_seconds`, sealed by the example twin host.
fn l1(change: &str, binding: &str, expects: &str, brings: &str, seconds: i64) -> Vec<u8> {
    let mut p: Value = serde_json::from_slice(&example("package-l1-setting.json")).unwrap();
    p["change"] = json!(change);
    p["binding"] = json!(binding);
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
}

/// Customer Inquiry 1.0.0 running in one deployment, its engine able to replace it from `dir`.
struct Lab {
    manager: Arc<ComponentManager>,
    engine: Arc<ChangeEngine>,
    live: Arc<LiveSettings>,
    meter: Arc<Meter>,
    store: Arc<MemoryStore>,
    /// The digest of the manifest in effect at start.
    binding: String,
}

impl Lab {
    async fn new(deployment: &str, dir: &std::path::Path) -> Self {
        Self::with(deployment, dir, manifest_digest(&v100())).await
    }

    async fn with(deployment: &str, dir: &std::path::Path, binding: String) -> Self {
        let store = Arc::new(MemoryStore::new(&customer_inquiry::MODEL));
        customer_inquiry::seed(&store).await.unwrap();
        let declared = SettingsRegistry::load(
            &customer_inquiry::SETTINGS,
            std::iter::empty::<(&str, &str)>(),
        )
        .unwrap();
        // Revision 3, as in the reference's numbering after T2.
        let live = Arc::new(LiveSettings::new(declared, "revision-3"));
        let start = {
            let (store, live) = (store.clone(), live.clone());
            move || -> Arc<dyn Component> {
                let live = live.clone();
                Arc::new(
                    customer_inquiry::component(store.clone())
                        .with_retry_after(move || live.current().integer("retry_after_seconds")),
                )
            }
        };
        let settings =
            SettingsRegistry::load(&components::SETTINGS, [("deployment", deployment)]).unwrap();
        let manager = Arc::new(ComponentManager::new(&settings));
        manager.on_warning(|_| {});
        let digests = Digests {
            build: customer_inquiry::binding().build_digest,
            manifest: binding.clone(),
        };
        manager
            .install_with(customer_inquiry::manifest(), digests, start())
            .unwrap();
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
                // 2026-11-23T12:00:00Z, before every package's `valid_until`.
                Arc::new(|| 1_795_435_200_000),
                Arc::new(|_| {}),
            )
            .unwrap_or_else(|_| panic!("customer-inquiry is bound")),
        );
        let (_, control) =
            manifest::read_with_control(&serde_json::to_vec(&v100()).unwrap()).unwrap();
        let installation = Installation::new(dir)
            .build(GOOD, true, move || Ok(start()))
            .build(
                "customer-inquiry-1.0.1-broken",
                true,
                customer_inquiry::failing_start,
            )
            .build("customer-inquiry-new-layout", false, || {
                unreachable!("a replacement with no way back is never started")
            });
        let engine = ChangeEngine::new(
            meter.clone(),
            live.clone(),
            control.unwrap(),
            example_verifier(EXAMPLE_KEY),
            Arc::new(digitalrust_runtime::change::MemoryChangeStore::default()),
        )
        .unwrap()
        .replacing(installation.replacer(manager.clone()));
        Self {
            manager,
            engine: Arc::new(engine),
            live,
            meter,
            store,
            binding,
        }
    }

    fn send(&self, bytes: &[u8]) -> Outcome {
        self.engine.apply(&package::read(bytes).unwrap())
    }

    fn identity(&self) -> Identity {
        self.manager.identity(customer_inquiry::COMPONENT).unwrap()
    }

    /// The lifecycle report's `build`, `binding` and `revision`.
    fn lifecycle(&self) -> [V; 3] {
        let data = self.meter.lifecycle(Lifecycle::Running, None).data;
        ["build", "binding", "revision"].map(|k| data[k].clone())
    }

    fn retry_after(&self) -> i64 {
        self.live.current().integer("retry_after_seconds")
    }

    /// Replaces 1.0.0 by the good 1.0.1, and answers the new build digest.
    fn replace(&self, dir: &std::path::Path, change: &str) -> String {
        let new = put(dir, "good.json", &v101(), GOOD);
        let outcome = self.send(&l3(
            change,
            &self.binding,
            "1.0.0",
            "1.0.1",
            (&new.0, &new.1),
            &manifest_digest(&v101()),
        ));
        assert_eq!(outcome.step, Step::Applied);
        new.1
    }
}

fn refused(outcome: &Outcome) -> &str {
    match &outcome.step {
        Step::Refused(reason) => reason,
        other => panic!("refused, not {other:?}"),
    }
}

fn inquire() -> Request<Body> {
    Request::post("/components/customer-inquiry/operations/inquire_customer")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"customerNumber": "0000000042"}).to_string(),
        ))
        .unwrap()
}

/// Customer `0000000042` is found, with its stored data.
async fn found(r: &Router) {
    let response = r.clone().oneshot(inquire()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        (&body["outcome"], &body["value"]["id"]),
        (&json!("ok"), &json!("0000000042")),
        "{body}"
    );
    assert_eq!(body["value"]["values"]["lastName"], "Lovelace", "{body}");
}

#[test]
fn the_json_manifests_are_the_conformance_manifests() {
    let read = |m: Value| manifest::read(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert_eq!(read(v100()), customer_inquiry::manifest());
    assert_eq!(read(v101()), customer_inquiry::manifest_1_0_1());
    assert_ne!(manifest_digest(&v100()), manifest_digest(&v101()));
}

/// The customer-inquiry T3 scenario over HTTP (reference §6; reviewer checks 1, 2 and 5).
#[tokio::test]
async fn customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http() {
    let dir = artifacts("t3");
    let lab = Lab::new("lab-1", &dir).await;
    let reports = Arc::new(Mutex::new(Vec::<Event>::new()));
    let sink = reports.clone();
    let handler = digitalrust_axum::change_handler(
        customer_inquiry::COMPONENT,
        lab.engine.clone(),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    );
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let r: Router =
        digitalrust_axum::components_with(lab.manager.clone(), codecs, 8, Some(handler));
    let send = |bytes: Vec<u8>| {
        let r = r.clone();
        async move {
            let request = Request::post("/components/customer-inquiry/changes")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(bytes))
                .unwrap();
            let response = r.oneshot(request).await.unwrap();
            let status = response.status();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap())
        }
    };
    let old_build = customer_inquiry::binding().build_digest;

    // 1. L1: `retry_after_seconds` 5 → 30, revision 3 → 4.
    let (status, body) = send(l1(
        "change-0001",
        &lab.binding,
        "revision-3",
        "revision-4",
        30,
    ))
    .await;
    assert_eq!(
        (status, body["revision"].as_str()),
        (StatusCode::OK, Some("revision-4"))
    );

    // 2. L3: 1.0.0 → 1.0.1. Lifecycle names the new build and manifest; the revision stays 4.
    let new = put(&dir, "customer-inquiry-1.0.1.json", &v101(), GOOD);
    let (status, body) = send(l3(
        "change-0003",
        &lab.binding,
        "1.0.0",
        "1.0.1",
        (&new.0, &new.1),
        &manifest_digest(&v101()),
    ))
    .await;
    assert_eq!(
        (status, body["step"].as_str(), body["revision"].as_str()),
        (StatusCode::OK, Some("applied"), Some("revision-4")),
        "{body}"
    );
    assert_eq!(
        lab.lifecycle(),
        [
            V::text(&new.1),
            V::text(manifest_digest(&v101())),
            V::text("revision-4")
        ]
    );
    assert_eq!(lab.identity().version, "1.0.1");

    // 3. The stored customer is still there: `found`, not `not_found`, which answers 200 too.
    found(&r).await;

    // 4. Contention: still 30.
    lab.store.fail_with(Some(StorageFailure::Busy));
    let busy = r.clone().oneshot(inquire()).await.unwrap();
    assert_eq!(busy.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(busy.headers()[header::RETRY_AFTER], "30");
    lab.store.fail_with(None);

    // 5. A new version that fails to start: 1.0.1 stays active with its data, and it is `failed`.
    let broken = manifest_json("1.0.2", customer_inquiry::BUILD_1_0_1);
    let bad = put(
        &dir,
        "customer-inquiry-1.0.2.json",
        &broken,
        "customer-inquiry-1.0.1-broken",
    );
    let (status, body) = send(l3(
        "change-0004",
        &manifest_digest(&v101()),
        "1.0.1",
        "1.0.2",
        (&bad.0, &bad.1),
        &manifest_digest(&broken),
    ))
    .await;
    assert_eq!(
        (status, body["step"].as_str(), body["revision"].as_str()),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Some("failed"),
            Some("revision-4")
        ),
        "{body}"
    );
    assert!(
        body["reason"].as_str().unwrap().contains("did not start"),
        "{body}"
    );
    assert_eq!(lab.lifecycle()[0], V::text(&new.1));
    assert_ne!(lab.lifecycle()[0], V::text(&old_build));
    assert_eq!(lab.identity().version, "1.0.1");
    found(&r).await;
    assert_eq!(lab.retry_after(), 30);

    let reports = reports.lock().unwrap();
    let steps: Vec<_> = reports.iter().map(|e| e.data["step"].clone()).collect();
    assert_eq!(
        steps,
        [V::text("applied"), V::text("applied"), V::text("failed")]
    );
    assert_eq!(reports[1].data["class"], V::text("L3"));
}

// Reviewer check 3.
#[tokio::test]
async fn a_new_component_that_does_not_match_its_digest_is_refused() {
    let dir = artifacts("digest");
    let lab = Lab::new("lab-1", &dir).await;
    let (reference, _) = put(&dir, "good.json", &v101(), GOOD);
    let other = sha256_digest(b"another build");
    let outcome = lab.send(&l3(
        "change-0003",
        &lab.binding,
        "1.0.0",
        "1.0.1",
        (&reference, &other),
        &manifest_digest(&v101()),
    ));
    assert_eq!(
        refused(&outcome),
        "the new component does not match its digest"
    );
    assert_eq!(lab.identity().version, "1.0.0");
    assert_eq!(lab.lifecycle()[1], V::text(&lab.binding));
}

// Reviewer check 4.
#[tokio::test]
async fn replacing_one_of_two_instances_leaves_the_other_its_build() {
    let dir = artifacts("instances");
    let (one, two) = (Lab::new("lab-1", &dir).await, Lab::new("lab-2", &dir).await);
    let before = one.identity().instance;
    let new = one.replace(&dir, "change-0003");
    assert_eq!(one.lifecycle()[0], V::text(&new));
    assert_eq!(
        two.lifecycle()[0],
        V::text(customer_inquiry::binding().build_digest)
    );
    assert_ne!(
        one.identity().instance,
        before,
        "a new build is a new instance"
    );
    assert_ne!(one.identity().instance, two.identity().instance);
    assert_eq!(two.identity().version, "1.0.0");
}

// Reviewer check 5.
#[tokio::test]
async fn a_changed_setting_survives_a_replacement_with_its_revision() {
    let dir = artifacts("setting");
    let lab = Lab::new("lab-1", &dir).await;
    let set = lab.send(&l1(
        "change-0001",
        &lab.binding,
        "revision-3",
        "revision-4",
        30,
    ));
    assert_eq!(set.step, Step::Applied);
    lab.replace(&dir, "change-0003");
    assert_eq!(
        (lab.retry_after(), lab.live.revision()),
        (30, "revision-4".into())
    );
    assert_eq!(lab.lifecycle()[2], V::text("revision-4"));
    // The next change is for the new manifest, from the same revision.
    let next = lab.send(&l1(
        "change-0005",
        &manifest_digest(&v101()),
        "revision-4",
        "revision-5",
        5,
    ));
    assert_eq!(next.step, Step::Applied);
}

// 7.4 and 7.2: whatever does not fit is refused before anything changes.
#[tokio::test]
async fn a_replacement_that_does_not_fit_is_refused() {
    let dir = artifacts("misfit");
    let lab = Lab::new("lab-1", &dir).await;
    let brings = manifest_digest(&v101());
    let mut other = v101();
    other["component"]["id"] = json!("policy-inquiry");
    let cases = [
        (
            "other-id.json",
            other.clone(),
            GOOD,
            "1.0.1",
            manifest_digest(&other),
            "is `policy-inquiry`",
        ),
        (
            "other-version.json",
            v101(),
            GOOD,
            "1.0.2",
            brings.clone(),
            "is version `1.0.1`",
        ),
        (
            "other-manifest.json",
            v101(),
            GOOD,
            "1.0.1",
            manifest_digest(&v100()),
            "manifest is not the one",
        ),
        (
            "no-build.json",
            v101(),
            "nobody",
            "1.0.1",
            brings.clone(),
            "no build `nobody`",
        ),
        (
            "new-layout.json",
            v101(),
            "customer-inquiry-new-layout",
            "1.0.1",
            brings.clone(),
            "no way back",
        ),
    ];
    for (n, (file, manifest, build, version, brings_binding, why)) in cases.into_iter().enumerate()
    {
        let new = put(&dir, file, &manifest, build);
        let outcome = lab.send(&l3(
            &format!("change-1{n}"),
            &lab.binding,
            "1.0.0",
            version,
            (&new.0, &new.1),
            &brings_binding,
        ));
        assert!(refused(&outcome).contains(why), "{file}: {outcome:?}");
    }
    let new = put(&dir, "good.json", &v101(), GOOD);
    let stale = lab.send(&l3(
        "change-20",
        &lab.binding,
        "0.9.0",
        "1.0.1",
        (&new.0, &new.1),
        &brings,
    ));
    assert!(
        refused(&stale).contains("expects version `0.9.0`"),
        "{stale:?}"
    );
    assert_eq!(lab.identity().version, "1.0.0");
    assert_eq!(
        lab.lifecycle()[0],
        V::text(customer_inquiry::binding().build_digest)
    );
}

/// The pinned L3 example: authentic, and its made-up artifact cannot be found.
#[tokio::test]
async fn the_pinned_l3_example_is_authentic_and_its_artifact_unresolvable() {
    let bytes = example("package-l3-replacement.json");
    let package = package::read(&bytes).unwrap();
    let approval = package.approval.clone().unwrap();
    assert_eq!(approval.package_digest, package.digest);
    assert!(example_verifier(EXAMPLE_KEY)(
        &approval.digest,
        &package.proof.clone().unwrap().value
    ));
    let replacement = package.replacement.clone().unwrap();
    assert_eq!(
        replacement.reference,
        "example://packages/customer-inquiry-1.0.1"
    );
    assert_eq!(
        replacement.brings_binding,
        "sha256:e4a5f37945a2e95d252dd6770fb13ab5b64d795b05c62cf03cdfbece18caf705"
    );

    let dir = artifacts("pinned");
    let lab = Lab::with("lab-1", &dir, PUBLISHED.into()).await;
    let outcome = lab.engine.apply(&package);
    assert_eq!(
        refused(&outcome),
        "the artifact store cannot resolve reference `example://packages/customer-inquiry-1.0.1`"
    );
    assert_eq!(outcome.report.data["step"], V::text("refused"));
    assert_eq!(lab.identity().version, "1.0.0");
}
