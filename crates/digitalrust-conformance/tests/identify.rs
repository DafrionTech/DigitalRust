//! Step 3, Identify (Aphrodites 3.1–3.6): reviewer check 2, and an unbound component in process.

use digitalrust_conformance::{customer_inquiry, policy_inquiry};
use digitalrust_core::concept::Value;
use digitalrust_core::operation::{Ending, Input, Output};
use digitalrust_runtime::components::{ComponentManager, Digests, SETTINGS};
use digitalrust_runtime::configuration::SettingsRegistry;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::MemoryStore;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("an in-process memory request never waits"),
    }
}

fn customers() -> Arc<Dispatcher<MemoryStore>> {
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    now(customer_inquiry::seed(&store)).unwrap();
    Arc::new(customer_inquiry::dispatcher(store))
}

fn digests() -> Digests {
    Digests {
        build: format!("sha256:{}", "b".repeat(64)),
        manifest: format!("sha256:{}", "a".repeat(64)),
    }
}

fn manager(deployment: &str) -> ComponentManager {
    let settings = SettingsRegistry::load(&SETTINGS, [("deployment", deployment)]).unwrap();
    ComponentManager::new(&settings)
}

/// Reviewer check 2: two instances of one build state the same component, build and manifest,
/// and different instances.
#[test]
fn two_instances_of_one_build_differ_only_in_instance() {
    let start = || {
        manager("eu-west")
            .install_with(customer_inquiry::manifest(), digests(), customers())
            .unwrap()
    };
    let (one, two) = (start(), start());
    assert_ne!(one.instance, two.instance);
    let same = |i: &digitalrust_runtime::components::Identity| {
        (
            i.component.clone(),
            i.version.clone(),
            i.build_digest.clone(),
            i.manifest_digest.clone(),
            i.deployment.clone(),
        )
    };
    assert_eq!(same(&one), same(&two));
    assert_eq!(
        same(&one),
        (
            "customer-inquiry".into(),
            "1.0.0".into(),
            digests().build,
            digests().manifest,
            "eu-west".into()
        )
    );
}

/// Rule 3.3: an unbound component installs and serves, warns, and claims no binding.
#[test]
fn an_unbound_component_serves_and_warns() {
    let manager = manager("eu-west");
    let warned = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = warned.clone();
    manager.on_warning(move |w| sink.lock().unwrap().push(w.to_owned()));

    manager
        .install_with(customer_inquiry::manifest(), digests(), customers())
        .unwrap();
    assert!(
        warned.lock().unwrap().is_empty(),
        "a bound component does not warn"
    );

    let mut unbound = customer_inquiry::manifest();
    unbound.id = "customer-inquiry-unbound".into();
    unbound.binding = None;
    manager
        .install_with(unbound, digests(), customers())
        .unwrap();
    let warnings = warned.lock().unwrap().clone();
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].contains("`customer-inquiry-unbound`"),
        "{warnings:?}"
    );
    assert!(warnings[0].contains("unbound"), "{warnings:?}");

    assert_eq!(manager.binding("customer-inquiry-unbound"), None);
    assert_eq!(
        manager.binding("customer-inquiry"),
        Some(customer_inquiry::binding())
    );
    let bound: Vec<_> = manager
        .list()
        .iter()
        .map(|l| (l.manifest.id.clone(), l.bound()))
        .collect();
    assert_eq!(
        bound,
        [
            ("customer-inquiry".to_owned(), true),
            ("customer-inquiry-unbound".to_owned(), false)
        ]
    );
    let asked = Input::from([("customerNumber".to_owned(), Value::text("0000000042"))]);
    let ending = now(manager.call("customer-inquiry-unbound", "inquire_customer", asked));
    assert!(matches!(ending, Ending::Result(Output::Entity(Some(_)))));
}

/// Policy Inquiry is left unbound: its reference names no model element.
#[test]
fn policy_inquiry_is_unbound() {
    assert_eq!(policy_inquiry::manifest().binding, None);
}
