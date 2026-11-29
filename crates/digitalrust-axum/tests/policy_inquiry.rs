//! Policy Inquiry beside Customer Inquiry over HTTP: the scenario steps 1–7 (reference §4), and
//! Step 2 reviewer checks 1 and 2 through the component routes.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{customer_inquiry, policy_inquiry};
use digitalrust_core::concept::Value as Stored;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{Ending, Input, Operation, View};
use digitalrust_runtime::components::{Component, ComponentManager};
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::{MemoryStore, Store};
use serde_json::{Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Notify;
use tower::ServiceExt;

type Memory = Arc<Dispatcher<MemoryStore>>;

async fn customers() -> Memory {
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    customer_inquiry::seed(&store).await.unwrap();
    Arc::new(customer_inquiry::dispatcher(store))
}

async fn policies(manager: &Arc<ComponentManager>) -> Memory {
    let store = MemoryStore::new(&policy_inquiry::MODEL);
    policy_inquiry::seed(&store).await.unwrap();
    Arc::new(policy_inquiry::dispatcher(store).network(manager))
}

fn router(manager: &Arc<ComponentManager>) -> Router {
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    digitalrust_axum::components(manager.clone(), codecs, 8)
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

fn post(component: &str, operation: &str, input: Value) -> Request<Body> {
    Request::post(format!("/components/{component}/operations/{operation}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(input.to_string()))
        .unwrap()
}

async fn policy(router: &Router, number: &str) -> (StatusCode, Value) {
    let input = json!({"policyNumber": number});
    send(router, post("policy-inquiry", "inquire_policy", input)).await
}

async fn customer(router: &Router, number: &str) -> (StatusCode, Value) {
    let input = json!({"customerNumber": number});
    send(router, post("customer-inquiry", "inquire_customer", input)).await
}

async fn listed(router: &Router) -> Vec<String> {
    let (status, body) = send(
        router,
        Request::get("/components").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    body.as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn policy_inquiry_steps_1_to_7_over_http() {
    let manager = Arc::new(ComponentManager::default());
    let customers = customers().await;
    let policies = policies(&manager).await;
    manager
        .install(customer_inquiry::manifest(), customers.clone())
        .unwrap();
    manager
        .install(policy_inquiry::manifest(), policies.clone())
        .unwrap();
    let r = router(&manager);
    assert_eq!(listed(&r).await, ["customer-inquiry", "policy-inquiry"]);

    // 1
    let (status, body) = policy(&r, "0000000301").await;
    assert_eq!(status, StatusCode::OK, "step 1: {body}");
    assert_eq!(body["outcome"], "ok");
    let holder = &body["value"];
    assert_eq!(holder["related"]["holder"], json!(["0000000042"]), "step 1");
    assert_eq!(holder["values"]["holder.firstName"], "Ada", "step 1");
    assert_eq!(holder["values"]["holder.lastName"], "Lovelace", "step 1");

    // 2: the owner and the identifier, and no value of the customer.
    let stored = policies
        .store()
        .transaction(|g| Ok(View::of(g, &Id::from_text("0000000301"))))
        .await
        .unwrap()
        .unwrap();
    let names: Vec<&str> = stored.values.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "expiryDate",
            "holder.component",
            "holder.id",
            "issueDate",
            "policyNumber"
        ],
        "step 2"
    );
    assert_eq!(
        stored.values["holder.component"],
        Stored::text("customer-inquiry")
    );
    assert_eq!(stored.values["holder.id"], Stored::text("0000000042"));

    // 3: the name is changed at the owner's store, as a test device.
    customers
        .store()
        .transaction(|g| {
            Ok(g.update(
                &Id::from_text("0000000042"),
                "lastName",
                Stored::text("Byron"),
            )?)
        })
        .await
        .unwrap();
    let (status, body) = policy(&r, "0000000301").await;
    assert_eq!(status, StatusCode::OK, "step 3");
    assert_eq!(
        body["value"]["values"]["holder.lastName"], "Byron",
        "step 3"
    );

    // 4
    assert!(manager.remove(customer_inquiry::COMPONENT));
    let (status, body) = policy(&r, "0000000301").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "step 4: {body}");
    assert_eq!(
        body,
        json!({"ending": "failure", "outcome": "holder_unavailable"}),
        "step 4"
    );

    // 5
    let (status, body) = policy(&r, "0000000999").await;
    assert_eq!(status, StatusCode::OK, "step 5");
    assert_eq!(
        body,
        json!({"ending": "result", "outcome": "not_found"}),
        "step 5"
    );

    // 6: the restored owner shows its current data.
    manager
        .install(customer_inquiry::manifest(), customers.clone())
        .unwrap();
    let (status, body) = policy(&r, "0000000301").await;
    assert_eq!(status, StatusCode::OK, "step 6");
    assert_eq!(
        body["value"]["values"]["holder.lastName"], "Byron",
        "step 6"
    );

    // 7
    assert!(manager.remove(policy_inquiry::COMPONENT));
    let (status, body) = customer(&r, "0000000042").await;
    assert_eq!(status, StatusCode::OK, "step 7");
    assert_eq!(body["value"]["values"]["firstName"], "Ada", "step 7");
    assert_eq!(
        policy(&r, "0000000301").await.0,
        StatusCode::NOT_FOUND,
        "step 7"
    );
    assert_eq!(listed(&r).await, ["customer-inquiry"]);
}

/// Customer Inquiry, holding any request for `held` until released.
struct Gated {
    inner: Memory,
    held: &'static str,
    entered: Notify,
    release: Notify,
}

impl Component for Gated {
    fn operations(&self) -> Vec<Operation> {
        Component::operations(&*self.inner)
    }

    fn serve<'a>(
        &'a self,
        operation: &'a str,
        input: Input,
    ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>> {
        Box::pin(async move {
            if input.get("customerNumber") == Some(&Stored::text(self.held)) {
                self.entered.notify_one();
                self.release.notified().await;
            }
            self.inner.serve(operation, input).await
        })
    }
}

/// Reviewer check 1: a second component is installed and removed while the first keeps answering,
/// and requests in flight in either one finish.
#[tokio::test]
async fn components_come_and_go_while_the_others_serve() {
    let manager = Arc::new(ComponentManager::default());
    let gated = Arc::new(Gated {
        inner: customers().await,
        held: "0000000107",
        entered: Notify::new(),
        release: Notify::new(),
    });
    manager
        .install(customer_inquiry::manifest(), gated.clone())
        .unwrap();
    let r = router(&manager);

    // A request to the first component is in flight the whole time.
    let in_flight = tokio::spawn({
        let r = r.clone();
        async move { customer(&r, "0000000107").await }
    });
    gated.entered.notified().await;

    for _ in 0..3 {
        manager
            .install(policy_inquiry::manifest(), policies(&manager).await)
            .unwrap();
        // `not_found` answers 200 too, so each answer must show the one found.
        let (status, body) = policy(&r, "0000000301").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["value"]["related"]["holder"],
            json!(["0000000042"]),
            "{body}"
        );
        let (status, body) = customer(&r, "0000000042").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["value"]["id"], "0000000042", "{body}");
        assert!(manager.remove(policy_inquiry::COMPONENT));
        assert_eq!(policy(&r, "0000000301").await.0, StatusCode::NOT_FOUND);
        let (status, body) = customer(&r, "0000000203").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["value"]["id"], "0000000203", "{body}");
    }

    gated.release.notify_one();
    let (status, body) = in_flight.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["value"]["values"]["firstName"], "Alan");

    // A request in flight in the component being removed finishes too: policy 0000000303 waits
    // on its holder 0000000107 while Policy Inquiry is removed.
    manager
        .install(policy_inquiry::manifest(), policies(&manager).await)
        .unwrap();
    let in_flight = tokio::spawn({
        let r = r.clone();
        async move { policy(&r, "0000000303").await }
    });
    gated.entered.notified().await;
    assert!(manager.remove(policy_inquiry::COMPONENT));
    gated.release.notify_one();
    let (status, body) = in_flight.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["value"]["values"]["holder.firstName"], "Alan");
}

/// Reviewer check 2: a manifest with no version is refused, and none of its routes appear.
#[tokio::test]
async fn a_manifest_without_a_version_is_refused_and_has_no_routes() {
    let manager = Arc::new(ComponentManager::default());
    let r = router(&manager);
    let mut written = json!({
        "schema": "aphrodites/manifest/v1",
        "component": {
            "id": "policy-inquiry",
            "name": "Policy Inquiry",
            "version": "1.0.0",
            "needs": {"specification": "3.0", "level": "C"},
            "operations": [{"name": "inquire_policy"}],
        },
    });
    let manifest = digitalrust_codecs::manifest::read(written.to_string().as_bytes()).unwrap();
    assert_eq!(manifest, policy_inquiry::manifest());

    written["component"]
        .as_object_mut()
        .unwrap()
        .remove("version");
    assert!(digitalrust_codecs::manifest::read(written.to_string().as_bytes()).is_err());
    let mut versionless = policy_inquiry::manifest();
    versionless.version.clear();
    assert!(
        manager
            .install(versionless, policies(&manager).await)
            .is_err()
    );

    assert!(listed(&r).await.is_empty());
    let (status, body) = policy(&r, "0000000301").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["reason"], "unknown_operation");
}

/// Reviewer check 6 over HTTP: open and listed as unrestricted until a permission is granted;
/// then only its holder is allowed, and another caller is refused as not allowed (403). A caller
/// is known by its bearer token (3.5): alice's name alone, or a token not configured, is refused.
#[tokio::test]
async fn access_is_open_until_a_permission_is_granted() {
    use digitalrust_runtime::iam::{AccessFilter, Caller};

    let manager = Arc::new(ComponentManager::default());
    manager
        .install(customer_inquiry::manifest(), customers().await)
        .unwrap();
    let callers = digitalrust_axum::Callers::default()
        .with("token-alice", "alice")
        .with("token-bob", "bob");
    let router = router(&manager).layer(axum::Extension(callers));
    let with = |name: &str, value: &str| {
        let mut request = post(
            "customer-inquiry",
            "inquire_customer",
            json!({"customerNumber": "0000000042"}),
        );
        let value = header::HeaderValue::from_str(value).unwrap();
        let name = header::HeaderName::from_bytes(name.as_bytes()).unwrap();
        request.headers_mut().insert(name, value);
        request
    };
    let as_caller = |who: &str| with("authorization", &format!("Bearer token-{who}"));
    let unrestricted = |body: &Value| body[0]["unrestricted"].clone();
    let list = || Request::get("/components").body(Body::empty()).unwrap();

    assert_eq!(send(&router, as_caller("bob")).await.0, StatusCode::OK);
    assert_eq!(unrestricted(&send(&router, list()).await.1), json!(true));

    manager.set_access(AccessFilter::new().grant(
        Caller::named("alice"),
        "customer-inquiry",
        "inquire_customer",
    ));
    assert_eq!(unrestricted(&send(&router, list()).await.1), json!(false));
    assert_eq!(send(&router, as_caller("alice")).await.0, StatusCode::OK);
    let (status, body) = send(&router, as_caller("bob")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["reason"], "not_allowed");
    for unproven in [
        with(digitalrust_axum::CALLER_HEADER, "alice"),
        with("authorization", "Bearer alice"),
        as_caller("mallory"),
    ] {
        let (status, body) = send(&router, unproven).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["reason"], "not_allowed");
    }
}
