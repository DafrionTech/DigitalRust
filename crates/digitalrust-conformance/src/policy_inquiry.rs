//! Policy Inquiry, hand-written: `inquire_policy` on three seeded policies, each naming its holder,
//! a customer that Customer Inquiry owns (`aphrodites/Aphrodites_3_Reference_Policy_Inquiry.md`).
//!
//! A policy stores its holder as a [`Reference`]: `customer-inquiry` and the customer number, and no
//! value of the customer (2.14). The answer reads the holder at that moment through the action key
//! [`INQUIRE_HOLDER`] to `inquire_customer` (2.4). Outcomes: `found`, `not_found`, and the failure
//! `holder_unavailable` when the owner cannot be reached.

use crate::customer_inquiry;
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::concept::Value;
use digitalrust_core::entity::{EntityType, Model, Restriction, ValueDescriptor as V};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Level, Manifest, Needs};
use digitalrust_core::operation::{Field, FieldType, Input, Operation, Output, OutputType, View};
use digitalrust_runtime::components::Reference;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::{Outbox, StorageFailure, Store, WorkError};
use std::collections::BTreeMap;

pub const COMPONENT: &str = "policy-inquiry";

pub static MODEL: Model = Model {
    types: &[EntityType {
        name: "Policy",
        extends: None,
        is_abstract: false,
        values: &[
            V::text("policyNumber")
                .read_only()
                .restricted(&[Restriction::MaxChars(10)]),
            V::text("issueDate"),
            V::text("expiryDate"),
            // The `holder` reference; see `Reference`.
            V::text("holder.component"),
            V::text("holder.id"),
        ],
        value_references: &[],
    }],
    relationships: &[],
};

/// Policy number, issue date, expiry date, holder's customer number. The dates are made up.
pub const SEED: [(&str, &str, &str, &str); 3] = [
    ("0000000301", "2026-01-01", "2026-12-31", "0000000042"),
    ("0000000302", "2026-03-01", "2027-02-28", "0000000042"),
    ("0000000303", "2026-06-01", "2027-05-31", "0000000107"),
];

/// From PolicyController, `inquire_customer` runs that public operation of Customer Inquiry.
pub const INQUIRE_HOLDER: ActionKey = ActionKey {
    action: "inquire_customer",
    context: "PolicyController",
    target: "",
    method: "",
    component: customer_inquiry::COMPONENT,
    decorator: "",
};

pub fn manifest() -> Manifest {
    Manifest {
        id: COMPONENT.into(),
        name: "Policy Inquiry".into(),
        version: "1.0.0".into(),
        needs: Needs {
            specification: "3.0".into(),
            level: Level::C,
        },
        operations: vec!["inquire_policy".into()],
        // The reference names no model element for it, and a binding is never guessed (3.3).
        binding: None,
    }
}

pub fn policy_controller() -> Controller {
    let inquire = Operation {
        name: "inquire_policy".into(),
        input: vec![Field::required("policyNumber", FieldType::Text)],
        output: OutputType::Entity("Policy"),
    };
    Controller::new("PolicyController").operation(inquire, |w, input| {
        let Some(Value::Text(number)) = input.get("policyNumber") else {
            unreachable!("checked input has its required policy number");
        };
        let policy = Id::from_text(number);
        let Some(mut answer) = View::of(w.graph, &policy) else {
            return Ok(Output::Entity(None));
        };
        // The model gives every policy a holder, so one without is stored wrongly.
        let holder = Reference::of(w.graph, &policy, "holder").ok_or(StorageFailure::Failed)?;
        let asked = Input::from([(
            "customerNumber".to_owned(),
            Value::text(holder.entity.as_str()),
        )]);
        let Output::Entity(Some(customer)) = w.follow(&holder, "inquire_customer", &asked)? else {
            // shortcut: a holder its owner no longer has is open decision 11; until it is settled the request fails.
            return Err(StorageFailure::Failed.into());
        };
        for (name, value) in customer.values {
            answer.values.insert(format!("holder.{name}"), value);
        }
        answer.related.insert("holder".into(), vec![holder.entity]);
        Ok(Output::Entity(Some(answer)))
    })
}

/// Policy Inquiry on `store`. Give it the network its holder's owner is reached by with
/// [`Dispatcher::network`].
pub fn dispatcher<S: Outbox>(store: S) -> Dispatcher<S> {
    Dispatcher::new(store)
        .controller(policy_controller())
        .action_key(INQUIRE_HOLDER)
}

/// Replaces whatever `store` holds with the three policies.
pub async fn seed<S: Store>(store: &S) -> Result<(), WorkError> {
    store
        .transaction(|graph| {
            let policies = SEED
                .iter()
                .map(|(number, issued, expires, holder)| {
                    let holder = Reference::new(
                        "holder",
                        customer_inquiry::COMPONENT,
                        Id::from_text(*holder),
                    );
                    let mut values = BTreeMap::from([
                        ("policyNumber".to_owned(), Value::text(*number)),
                        ("issueDate".to_owned(), Value::text(*issued)),
                        ("expiryDate".to_owned(), Value::text(*expires)),
                    ]);
                    values.extend(holder.values());
                    MODEL.restore("Policy", Id::from_text(*number), values)
                })
                .collect::<Result<Vec<_>, _>>()?;
            *graph = Graph::restore(&MODEL, policies, []);
            Ok(())
        })
        .await
}
