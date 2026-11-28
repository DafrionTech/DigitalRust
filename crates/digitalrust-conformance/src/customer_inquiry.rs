//! Customer Inquiry, hand-written: `inquire_customer` on three seeded customers
//! (`aphrodites/Aphrodites_3_Reference_Customer_Inquiry.md` §2).
//!
//! Outcomes: `found` and `not_found` are results; `contention` is the failure
//! [`Ending::Unavailable`](digitalrust_core::operation::Ending::Unavailable) a busy store gives,
//! and `storage_error` the plain failure. The binding (§3) is the worked manifest's, at level C
//! and without `control` (Aphrodites §9).

use digitalrust_core::concept::Value;
use digitalrust_core::entity::{EntityType, Model, Restriction, ValueDescriptor as V};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Binding, Level, Manifest, Measure, Metamodel, Needs};
use digitalrust_core::operation::{Ending, Field, FieldType, Operation, Output, OutputType, View};
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::{Outbox, Store, WorkError};
use std::collections::BTreeMap;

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
