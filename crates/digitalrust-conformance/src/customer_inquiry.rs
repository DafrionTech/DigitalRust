//! Customer Inquiry, hand-written: `inquire_customer` on three seeded customers
//! (`aphrodites/Aphrodites_3_Reference_Customer_Inquiry.md` §2).
//!
//! Outcomes: `found` and `not_found` are results; `contention` is the failure
//! [`Ending::Unavailable`](digitalrust_core::operation::Ending::Unavailable) a busy store gives,
//! and `storage_error` the plain failure. The binding (§3) is the worked manifest's, at level C
//! and without `control` (Aphrodites §9).
//!
//! [`component`] is the installable form: its `contention` answer names how long to wait, from
//! the setting `retry_after_seconds` (§3, §5).

use digitalrust_core::concept::Value;
use digitalrust_core::entity::{EntityType, Model, Restriction, ValueDescriptor as V};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Binding, Level, Manifest, Measure, Metamodel, Needs};
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, View,
};
use digitalrust_runtime::components::Component;
use digitalrust_runtime::configuration::{Setting, SettingType, SettingsRegistry};
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::{Outbox, Store, WorkError};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

pub const COMPONENT: &str = "customer-inquiry";

pub static MODEL: Model = Model {
    types: &[EntityType {
        name: "Customer",
        extends: None,
        is_abstract: false,
        values: &[
            V::text("customerNumber")
                .read_only()
                .restricted(&[Restriction::MaxChars(10)]),
            V::text("firstName"),
            V::text("lastName"),
        ],
        value_references: &[],
    }],
    relationships: &[],
};

/// Number, first name, last name. The names are made up; the reference gives only the numbers.
pub const SEED: [(&str, &str, &str); 3] = [
    ("0000000042", "Ada", "Lovelace"),
    ("0000000107", "Alan", "Turing"),
    ("0000000203", "Grace", "Hopper"),
];

pub fn manifest() -> Manifest {
    Manifest {
        id: COMPONENT.into(),
        name: "Customer Inquiry".into(),
        version: "1.0.0".into(),
        needs: Needs {
            specification: "3.0".into(),
            level: Level::C,
        },
        operations: vec!["inquire_customer".into()],
        binding: Some(binding()),
    }
}

/// Version 1.0.1 (reference §6): the same code over the same data layout, so [`component`] builds
/// it too. Only its manifest differs: its version, and the build digest in its binding.
pub fn manifest_1_0_1() -> Manifest {
    let mut manifest = manifest();
    manifest.version = "1.0.1".into();
    if let Some(binding) = &mut manifest.binding {
        binding.build_digest = BUILD_1_0_1.into();
    }
    manifest
}

/// The made-up build digest in the binding of 1.0.1.
pub const BUILD_1_0_1: &str =
    "sha256:c3f1a9e0d47b2c6e8f5a1d3b9e7c4a2f6d8b0e1c3a5f7d9b2e4c6a8f0d1b3e5f";

/// A build of 1.0.1 that never starts (Step 7, reviewer check 1).
pub fn failing_start() -> Result<std::sync::Arc<dyn Component>, String> {
    Err("customer-inquiry 1.0.1 found no store to open".into())
}

/// The binding of `Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json`.
pub fn binding() -> Binding {
    let count = |key: &str, element: &str| Measure {
        key: key.into(),
        element: element.into(),
        property: "urn:example:property#CurrentLevel".into(),
        unit: "{inquiry}".into(),
        datatype: "http://www.w3.org/2001/XMLSchema#decimal".into(),
    };
    Binding {
        twin: "example-twin".into(),
        metamodel: Metamodel {
            name: "DAF".into(),
            version: "7.0.0-beta.6".into(),
        },
        model_revision: "example-revision-1".into(),
        element: "urn:example:model#component-customer-inquiry".into(),
        input_digest: "sha256:bbd19a39dfb68f9849c8a8e5f6d36fd7ea0f2a4cbbfe96759305c31ce1c7fd00"
            .into(),
        build_digest: "sha256:b8ef41ef7feeecaa96a42f634028eba54be943fc6b705c99d13a5899488c6f1d"
            .into(),
        measures: vec![
            count("inquire.found.count", "urn:example:model#indicator-found"),
            count(
                "inquire.not_found.count",
                "urn:example:model#indicator-not-found",
            ),
            count(
                "inquire.contention.count",
                "urn:example:model#indicator-contention",
            ),
            count(
                "inquire.storage_error.count",
                "urn:example:model#indicator-storage-error",
            ),
        ],
    }
}

/// A customer's identifier is its customer number (reference §2).
/// The measure each inquiry counts toward: one of the reference's four outcomes (§2).
pub fn outcome(operation: &str, ending: &Ending) -> Option<&'static str> {
    if operation != "inquire_customer" {
        return None;
    }
    match ending {
        Ending::Result(Output::Entity(Some(_))) => Some("inquire.found.count"),
        Ending::Result(Output::Entity(None)) => Some("inquire.not_found.count"),
        Ending::Unavailable(o) if o == "contention" => Some("inquire.contention.count"),
        Ending::Failure => Some("inquire.storage_error.count"),
        _ => None,
    }
}

pub fn dispatcher<S: Outbox>(store: S) -> Dispatcher<S> {
    let inquire = Operation {
        name: "inquire_customer".into(),
        input: vec![Field::required("customerNumber", FieldType::Text)],
        output: OutputType::Entity("Customer"),
    };
    Dispatcher::new(store).controller(Controller::new("CustomerController").operation(
        inquire,
        |w, input| {
            let Some(Value::Text(number)) = input.get("customerNumber") else {
                unreachable!("checked input has its required customer number");
            };
            Ok(Output::Entity(View::of(w.graph, &Id::from_text(number))))
        },
    ))
}

/// The settings the twin may change (§3; the manifest's `control.settings`).
pub static SETTINGS: [Setting; 1] = [Setting::new(
    "retry_after_seconds",
    SettingType::Integer,
    "5",
)];

/// Customer Inquiry as installed: its dispatcher, and where its wait comes from.
pub struct CustomerInquiry<S> {
    pub dispatcher: Dispatcher<S>,
    retry_after: Box<dyn Fn() -> i64 + Send + Sync>,
}

/// Customer Inquiry over `store`, waiting the declared default of `retry_after_seconds`.
pub fn component<S: Outbox>(store: S) -> CustomerInquiry<S> {
    let declared = SettingsRegistry::load(&SETTINGS, None::<(&str, &str)>)
        .expect("the declared default is an integer")
        .integer("retry_after_seconds");
    CustomerInquiry {
        dispatcher: dispatcher(store),
        retry_after: Box::new(move || declared),
    }
}

impl<S> CustomerInquiry<S> {
    /// Reads the wait from `seconds` at each `contention` answer, such as a live setting.
    pub fn with_retry_after(mut self, seconds: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.retry_after = Box::new(seconds);
        self
    }
}

impl<S: Outbox + Send + Sync + 'static> Component for CustomerInquiry<S> {
    fn operations(&self) -> Vec<Operation> {
        Component::operations(&self.dispatcher)
    }

    fn serve<'a>(
        &'a self,
        operation: &'a str,
        input: Input,
    ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>> {
        self.dispatcher.serve(operation, input)
    }

    fn retry_after(&self, ending: &Ending) -> Option<u64> {
        match ending {
            // A negative wait is no wait to state.
            Ending::Unavailable(o) if o == "contention" => u64::try_from((self.retry_after)()).ok(),
            _ => None,
        }
    }
}

/// Replaces whatever `store` holds with the three customers.
pub async fn seed<S: Store>(store: &S) -> Result<(), WorkError> {
    store
        .transaction(|graph| {
            let customers = SEED
                .iter()
                .map(|(number, first, last)| {
                    let values = BTreeMap::from([
                        ("customerNumber".to_owned(), Value::text(*number)),
                        ("firstName".to_owned(), Value::text(*first)),
                        ("lastName".to_owned(), Value::text(*last)),
                    ]);
                    MODEL.restore("Customer", Id::from_text(*number), values)
                })
                .collect::<Result<Vec<_>, _>>()?;
            *graph = Graph::restore(&MODEL, customers, []);
            Ok(())
        })
        .await
}
