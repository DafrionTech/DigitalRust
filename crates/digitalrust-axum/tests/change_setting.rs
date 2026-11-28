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
