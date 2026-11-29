//! Components beside each other (Aphrodites 2.1–2.5, 2.14): Step 2 reviewer checks 2, 3 and 8,
//! and the Customer Inquiry outcomes.

use digitalrust_conformance::{customer_inquiry, policy_inquiry};
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Level, Manifest};
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, Refused,
};
use digitalrust_runtime::components::{ComponentManager, NotInstalled};
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

/// Polls a future that is ready at once, as every request between in-process memory components is.
fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("an in-process memory request never waits"),
    }
}

fn input(name: &str, value: &str) -> Input {
    Input::from([(name.to_owned(), Value::text(value))])
}

fn customers() -> Arc<Dispatcher<MemoryStore>> {
    let store = MemoryStore::new(&customer_inquiry::MODEL);
    now(customer_inquiry::seed(&store)).unwrap();
    Arc::new(customer_inquiry::dispatcher(store))
}

fn policies(manager: &Arc<ComponentManager>) -> Arc<Dispatcher<MemoryStore>> {
    let store = MemoryStore::new(&policy_inquiry::MODEL);
    now(policy_inquiry::seed(&store)).unwrap();
    Arc::new(policy_inquiry::dispatcher(store).network(manager))
}

/// Both reference components on one framework.
fn both() -> (Arc<ComponentManager>, Arc<Dispatcher<MemoryStore>>) {
    let manager = Arc::new(ComponentManager::default());
    let customers = customers();
    manager
        .install(customer_inquiry::manifest(), customers.clone())
        .unwrap();
    manager
        .install(policy_inquiry::manifest(), policies(&manager))
        .unwrap();
    (manager, customers)
}

fn inquire_policy(manager: &ComponentManager, number: &str) -> Ending {
    now(manager.call(
        policy_inquiry::COMPONENT,
        "inquire_policy",
        input("policyNumber", number),
    ))
}

#[test]
fn customer_inquiry_has_its_four_outcomes() {
    let customers = customers();
    let ask = |number| now(customers.dispatch("inquire_customer", input("customerNumber", number)));
    let Ending::Result(Output::Entity(Some(found))) = ask("0000000042") else {
        panic!("found");
    };
    assert_eq!(found.values["lastName"], Value::text("Lovelace"));
    assert_eq!(ask("0000000999"), Ending::Result(Output::Entity(None)));
    customers.store().fail_with(Some(StorageFailure::Busy));
    assert_eq!(ask("0000000042"), Ending::Unavailable("contention".into()));
    customers.store().fail_with(Some(StorageFailure::Failed));
    assert_eq!(ask("0000000042"), Ending::Failure, "storage_error");
}

/// Reviewer check 2, and rule 2.2: an invalid component part, or one needing more than the
/// framework offers, is refused and registers nothing.
#[test]
fn an_invalid_component_part_is_refused_and_leaves_no_routes() {
    let manager = ComponentManager::default();
    let change = |f: fn(&mut Manifest)| {
        let mut m = customer_inquiry::manifest();
        f(&mut m);
        m
    };
    let refused = [
        change(|m| m.version.clear()),
        change(|m| m.id.clear()),
        change(|m| m.needs.level = Level::T1),
        change(|m| m.needs.specification = "3.1".into()),
        change(|m| m.operations.push("delete_customer".into())),
    ];
    for manifest in refused {
        assert!(manager.install(manifest, customers()).is_err());
        assert!(manager.list().is_empty());
        let ending = now(manager.call(
            "customer-inquiry",
            "inquire_customer",
            input("customerNumber", "0000000042"),
        ));
        assert!(matches!(
            ending,
            Ending::Refused(Refused::UnknownOperation(_))
        ));
    }
    manager
        .install(customer_inquiry::manifest(), customers())
        .unwrap();
    assert_eq!(
        manager.install(customer_inquiry::manifest(), customers()),
        Err(NotInstalled::Taken("customer-inquiry".into()))
    );
    assert_eq!(manager.list().len(), 1);
}

/// Rule 2.1: an internal method, or an operation the manifest does not list, is not reachable.
#[test]
fn only_public_operations_are_reachable() {
    let manager = ComponentManager::default();
    let op = |name: &str| Operation {
        name: name.into(),
        input: vec![],
        output: OutputType::Nothing,
    };
    let component = Dispatcher::new(MemoryStore::new(&customer_inquiry::MODEL)).controller(
        Controller::new("C")
            .operation(op("listed"), |_, _| Ok(Output::Nothing))
            .operation(op("unlisted"), |_, _| Ok(Output::Nothing))
            .method("internal", |_, _| Ok(Output::Nothing)),
    );
    let mut manifest = customer_inquiry::manifest();
    manifest.operations = vec!["listed".into()];
    manager.install(manifest, Arc::new(component)).unwrap();
    let call = |name| now(manager.call("customer-inquiry", name, Input::new()));
    assert_eq!(call("listed"), Ending::Result(Output::Nothing));
    for hidden in ["unlisted", "internal"] {
        assert!(matches!(
            call(hidden),
            Ending::Refused(Refused::UnknownOperation(_))
        ));
    }
}

/// Reviewer check 3: a key leads from a controller of one component to a public operation of
/// another; another action takes another key, or none.
#[test]
fn an_action_key_leads_to_a_public_operation_of_another_component() {
    let (manager, _) = both();
    let key = |action, method| ActionKey {
        action,
        context: "Caller",
        target: "",
        method,
        component: customer_inquiry::COMPONENT,
        decorator: "",
    };
    let raise = |action: &'static str| {
        let op = Operation {
            name: action.into(),
            input: vec![Field::required("customerNumber", FieldType::Text)],
            output: OutputType::Entity("Customer"),
        };
        Controller::new("Caller").operation(op, move |w, i| w.raise(action, i))
    };
    let caller = Dispatcher::new(MemoryStore::new(&policy_inquiry::MODEL))
        .controller(raise("lookup"))
        .controller(Controller::new("Other").operation(
            Operation {
                name: "unkeyed".into(),
                input: vec![Field::required("customerNumber", FieldType::Text)],
                output: OutputType::Entity("Customer"),
            },
            |w, i| w.raise("unkeyed", i),
        ))
        .controller(Controller::new("Third").operation(
            Operation {
                name: "internal".into(),
                input: vec![Field::required("customerNumber", FieldType::Text)],
                output: OutputType::Nothing,
            },
            |w, i| w.raise("internal", i),
        ))
        .action_key(key("lookup", "inquire_customer"))
        .action_key(ActionKey {
            context: "Third",
            ..key("internal", "")
        })
        .network(&manager);
    let ask = |op| now(caller.dispatch(op, input("customerNumber", "0000000107")));
    let Ending::Result(Output::Entity(Some(customer))) = ask("lookup") else {
        panic!("the key leads to inquire_customer");
    };
    assert_eq!(customer.values["firstName"], Value::text("Alan"));
    // `unkeyed` happens in another context, where no key fits.
    assert_eq!(ask("unkeyed"), Ending::Failure);
    // A key to a name that is not a public operation there reaches nothing.
    assert_eq!(ask("internal"), Ending::Failure);
    // With the target removed, the key leads nowhere and the request fails.
    manager.remove(customer_inquiry::COMPONENT);
    assert_eq!(ask("lookup"), Ending::Failure);
}

/// Rule 2.5: a decorated key goes over the network named by its decorator. Here the network is the
/// in-process one of a second framework.
#[test]
fn a_decorated_key_goes_over_its_network() {
    let here = Arc::new(ComponentManager::default());
    let there = Arc::new(ComponentManager::default());
    there
        .install(customer_inquiry::manifest(), customers())
        .unwrap();
    let store = MemoryStore::new(&policy_inquiry::MODEL);
    now(policy_inquiry::seed(&store)).unwrap();
    let policies = Dispatcher::new(store)
        .controller(policy_inquiry::policy_controller())
        .action_key(ActionKey {
            decorator: "rest",
            ..policy_inquiry::INQUIRE_HOLDER
        })
        .network(&here);
    here.install(policy_inquiry::manifest(), Arc::new(policies))
        .unwrap();
    assert_eq!(
        inquire_policy(&here, "0000000301"),
        Ending::Unavailable("holder_unavailable".into()),
        "no network is connected as `rest`"
    );
    here.connect("rest", there.clone());
    assert!(matches!(
        inquire_policy(&here, "0000000301"),
        Ending::Result(Output::Entity(Some(_)))
    ));
}

/// Reviewer check 8, and rule 2.14: the policy stores the owner and the holder's identifier, and
/// no value of the customer. The answer shows the owner's values at that moment.
#[test]
fn a_policy_stores_only_who_owns_its_holder_and_which_one_it_is() {
    let (manager, customers) = both();
    let store = MemoryStore::new(&policy_inquiry::MODEL);
    now(policy_inquiry::seed(&store)).unwrap();
    let stored = now(store.transaction(|g| {
        Ok(g.read(&Id::from_text("0000000301")).map(|p| {
            [
                "policyNumber",
                "issueDate",
                "expiryDate",
                "holder.component",
                "holder.id",
            ]
            .map(|n| p.get(n).cloned())
        }))
    }))
    .unwrap()
    .unwrap();
    assert_eq!(stored[3], Some(Value::text("customer-inquiry")));
    assert_eq!(stored[4], Some(Value::text("0000000042")));
    // The model has no other values, so nothing of the customer can be stored with the policy.
    assert_eq!(policy_inquiry::MODEL.values("Policy").count(), stored.len());

    now(customers.store().transaction(|g| {
        Ok(g.update(
            &Id::from_text("0000000042"),
            "lastName",
            Value::text("Byron"),
        )?)
    }))
    .unwrap();
    let Ending::Result(Output::Entity(Some(policy))) = inquire_policy(&manager, "0000000301")
    else {
        panic!("found");
    };
    assert_eq!(policy.values["holder.lastName"], Value::text("Byron"));
    assert_eq!(policy.related["holder"], [Id::from_text("0000000042")]);

    manager.remove(customer_inquiry::COMPONENT);
    assert_eq!(
        inquire_policy(&manager, "0000000301"),
        Ending::Unavailable("holder_unavailable".into())
    );
    assert_eq!(
        inquire_policy(&manager, "0000000999"),
        Ending::Result(Output::Entity(None))
    );
    // A busy owner cannot answer either: still a failure, never "not found".
    manager
        .install(customer_inquiry::manifest(), customers.clone())
        .unwrap();
    customers.store().fail_with(Some(StorageFailure::Busy));
    assert_eq!(
        inquire_policy(&manager, "0000000301"),
        Ending::Unavailable("holder_unavailable".into())
    );
}

/// Rules 7.1 and 7.2 at the framework: an operator replaces Customer Inquiry 1.0.0 by 1.0.1 through
/// its change engine, the twin's way without a package, while Policy Inquiry keeps serving. A build
/// with no way back is refused first, with nothing changed. The new build runs over the same store
/// and live settings, so the data, the setting and the revision carry over.
#[test]
fn an_operator_replaces_a_component_while_the_others_serve() {
    use digitalrust_core::manifest::Replacement;
    use digitalrust_runtime::change::{ChangeEngine, MemoryChangeStore, Step};
    use digitalrust_runtime::components::{Component, Digests};
    use digitalrust_runtime::configuration::{LiveSettings, SettingsRegistry};
    use digitalrust_runtime::replacement::{Candidate, Replacer};
    use digitalrust_runtime::reporting::{self, Lifecycle, Meter};

    let store = Arc::new(MemoryStore::new(&customer_inquiry::MODEL));
    now(customer_inquiry::seed(&store)).unwrap();
    let live = Arc::new(LiveSettings::new(
        SettingsRegistry::load(&customer_inquiry::SETTINGS, [("retry_after_seconds", "30")])
            .unwrap(),
        "revision-4",
    ));
    let manager = Arc::new(ComponentManager::default());
    manager.on_warning(|_| {});
    let old = Arc::new(customer_inquiry::dispatcher(store.clone()));
    manager
        .install(customer_inquiry::manifest(), old.clone())
        .unwrap();
    manager
        .install(policy_inquiry::manifest(), policies(&manager))
        .unwrap();
    let source =
        SettingsRegistry::load(&reporting::SETTINGS, [("source", "urn:example:lab")]).unwrap();
    let meter = Arc::new(
        Meter::new(
            &manager,
            customer_inquiry::COMPONENT,
            &source,
            3_600_000,
            Arc::new(|| 0),
            Arc::new(|_| {}),
        )
        .unwrap_or_else(|_| panic!("customer-inquiry is bound")),
    );
    let resolve = {
        let (store, live) = (store.clone(), live.clone());
        move |r: &Replacement| {
            let (store, live) = (store.clone(), live.clone());
            Ok(Candidate {
                manifest: customer_inquiry::manifest_1_0_1(),
                digests: Digests {
                    build: r.digest.clone(),
                    manifest: "sha256:2".into(),
                },
                keeps_layout: r.reference != "new-layout",
                start: Arc::new(move || -> Result<Arc<dyn Component>, String> {
                    let live = live.clone();
                    Ok(Arc::new(
                        customer_inquiry::component(store.clone()).with_retry_after(move || {
                            live.current().integer("retry_after_seconds")
                        }),
                    ))
                }),
            })
        }
    };
    let (_, control) = digitalrust_codecs::manifest::read_with_control(
        &std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/aphrodites/Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let engine = ChangeEngine::new(
        meter.clone(),
        live.clone(),
        control.unwrap(),
        |_, _| false,
        Arc::new(MemoryChangeStore::default()),
    )
    .unwrap()
    .replacing(Replacer::new(manager.clone(), resolve));
    let build = |reference: &str, digest: &str| Replacement {
        reference: reference.into(),
        digest: digest.into(),
        brings_binding: "sha256:2".into(),
    };
    let customer = |manager: &ComponentManager| {
        now(manager.call(
            customer_inquiry::COMPONENT,
            "inquire_customer",
            input("customerNumber", "0000000042"),
        ))
    };
    let found = customer(&manager);
    assert!(matches!(found, Ending::Result(Output::Entity(Some(_)))));

    // No way back: refused before anything changes.
    let step = engine.replace_by_operator(&build("new-layout", "sha256:3"), "1.0.1");
    assert!(
        matches!(&step, Step::Refused(r) if r.contains("no way back")),
        "{step:?}"
    );
    assert_eq!(
        manager
            .identity(customer_inquiry::COMPONENT)
            .unwrap()
            .version,
        "1.0.0"
    );

    // A build of another version than the one ordered: refused too.
    let step = engine.replace_by_operator(&build("good", "sha256:1"), "1.0.2");
    assert!(matches!(step, Step::Refused(_)), "{step:?}");

    assert_eq!(
        engine.replace_by_operator(&build("good", "sha256:1"), "1.0.1"),
        Step::Applied
    );
    let identity = manager.identity(customer_inquiry::COMPONENT).unwrap();
    assert_eq!(
        (identity.version.as_str(), identity.build_digest.as_str()),
        ("1.0.1", "sha256:1")
    );
    // Data, setting and revision carried over; the reports name the new build.
    assert_eq!(customer(&manager), found);
    let contention = Ending::Unavailable("contention".into());
    assert_eq!(
        manager.retry_after(customer_inquiry::COMPONENT, &contention),
        Some(30)
    );
    assert_eq!(live.revision(), "revision-4");
    let lifecycle = meter.lifecycle(Lifecycle::Running, None).data;
    assert_eq!(lifecycle["build"], Value::text("sha256:1"));
    assert_eq!(lifecycle["revision"], Value::text("revision-4"));
    assert!(matches!(
        inquire_policy(&manager, "0000000301"),
        Ending::Result(Output::Entity(Some(_)))
    ));
    // The old build still answers whoever holds it, as a request in flight does.
    assert!(matches!(
        now(old.dispatch("inquire_customer", input("customerNumber", "0000000042"))),
        Ending::Result(Output::Entity(Some(_)))
    ));
}
