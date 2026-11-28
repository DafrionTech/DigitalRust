//! Step 3, Identify (Aphrodites 3.1–3.6) over HTTP: reviewer checks 1 and 3, and opaque identifiers.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec, manifest};
use digitalrust_conformance::customer_inquiry;
use digitalrust_core::manifest::Manifest;
use digitalrust_runtime::components::{ComponentManager, Digests, SETTINGS};
use digitalrust_runtime::configuration::SettingsRegistry;
use digitalrust_runtime::persistence::MemoryStore;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const EXAMPLE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json"
));

type Warned = Arc<Mutex<Vec<String>>>;

/// The worked manifest as this step states it: level C, no `control` (Aphrodites §9).
fn written() -> Value {
    let mut m: Value = serde_json::from_slice(EXAMPLE).unwrap();
    m["component"]["needs"]["level"] = json!("C");
    m["binding"].as_object_mut().unwrap().remove("control");
    m
}

fn read(m: &Value) -> Manifest {
    manifest::read(m.to_string().as_bytes()).unwrap()
}

fn digests() -> Digests {
    Digests {
        build: format!("sha256:{}", "b".repeat(64)),
        manifest: format!("sha256:{}", "a".repeat(64)),
    }
}

async fn start(manifest: Manifest, warned: &Warned) -> (Router, Arc<ComponentManager>) {
    let settings = SettingsRegistry::load(&SETTINGS, [("deployment", "eu-west")]).unwrap();
    let manager = Arc::new(ComponentManager::new(&settings));
    let sink = warned.clone();
    manager.on_warning(move |w| sink.lock().unwrap().push(w.to_owned()));
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    customer_inquiry::seed(&store).await.unwrap();
    let component = Arc::new(customer_inquiry::dispatcher(store));
    manager
        .install_with(manifest, digests(), component)
        .unwrap();
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    (
        digitalrust_axum::components(manager.clone(), codecs, 8),
        manager,
    )
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn get(router: &Router, uri: &str) -> (StatusCode, Value) {
    send(router, Request::get(uri).body(Body::empty()).unwrap()).await
}

#[test]
fn the_reference_manifest_is_the_worked_one_at_level_c() {
    assert_eq!(read(&written()), customer_inquiry::manifest());
}

/// Reviewer check 1: ask a started component what it is.
#[tokio::test]
async fn a_started_component_states_what_it_is() {
    let warned = Warned::default();
    let (r, _) = start(read(&written()), &warned).await;
    let (status, identity) = get(&r, "/components/customer-inquiry/identity").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(identity["component"], "customer-inquiry");
    assert_eq!(identity["version"], "1.0.0");
    assert_eq!(identity["build_digest"], digests().build.as_str());
    assert_eq!(identity["manifest_digest"], digests().manifest.as_str());
    assert_eq!(identity["deployment"], "eu-west");
    assert!(!identity["instance"].as_str().unwrap().is_empty());
    // The manifest it names gives the model and the model revision.
    assert_eq!(identity["binding"], written()["binding"]);
    assert_eq!(identity["binding"]["model_revision"], "example-revision-1");
    assert_eq!(
        identity["binding"]["element"],
        "urn:example:model#component-customer-inquiry"
    );
    let (_, listed) = get(&r, "/components").await;
    assert_eq!(listed[0]["bound"], true);
    assert!(warned.lock().unwrap().is_empty());
    let (missing, _) = get(&r, "/components/nobody/identity").await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

/// Reviewer check 3: without its model revision the component runs, is listed unbound, warns,
/// and claims no binding.
#[tokio::test]
async fn without_a_model_revision_it_runs_unbound() {
    let mut m = written();
    m["binding"]
        .as_object_mut()
        .unwrap()
        .remove("model_revision");
    let warned = Warned::default();
    let (r, manager) = start(read(&m), &warned).await;

    let (_, listed) = get(&r, "/components").await;
    assert_eq!(listed[0]["state"], "serving");
    assert_eq!(listed[0]["bound"], false);
    let (_, identity) = get(&r, "/components/customer-inquiry/identity").await;
    assert_eq!(identity["binding"], Value::Null);
    assert_eq!(identity["component"], "customer-inquiry");
    assert_eq!(manager.binding("customer-inquiry"), None);
    assert_eq!(warned.lock().unwrap().len(), 1);

    let ask = Request::post("/components/customer-inquiry/operations/inquire_customer")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"customerNumber": "0000000042"}).to_string(),
        ))
        .unwrap();
    let (status, body) = send(&r, ask).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["value"]["values"]["lastName"], "Lovelace");
}

/// Rule 3.5: identifiers come back exactly as written.
#[tokio::test]
async fn identifiers_come_back_unchanged() {
    let mut m = written();
    m["component"]["id"] = json!("000123");
    m["component"]["version"] = json!("01.002.0003");
    m["binding"]["model_revision"] = json!(" 0007/Ä:#x?y=1 ");
    m["binding"]["element"] = json!("urn:x#a b%20");
    m["binding"]["twin"] = json!("0000");
    let warned = Warned::default();
    let (r, _) = start(read(&m), &warned).await;
    let (status, identity) = get(&r, "/components/000123/identity").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(identity["component"], "000123");
    assert_eq!(identity["version"], "01.002.0003");
    assert_eq!(identity["binding"], m["binding"]);
}
