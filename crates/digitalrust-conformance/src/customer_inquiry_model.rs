//! Customer Inquiry's architecture model, for diagrams linked to a model on the server
//! (ADR-023 step 8): the GenApp platform-specific elements of Dafrion's EuroCom twin
//! (`models/instances/eurocom/eurocom.ttl`, Dafrion 584487a) that the Customer Inquiry PSM view
//! draws, with their labels, types and relationships as the twin states them. The rules'
//! statements are shortened to their first sentence. Two links are assertions, not first-class
//! relationships: a program's `uml:ownedOperation` rules, given here with IRIs derived from the
//! statement. The twin has no relationship from the CICS service to LGICUS01; a diagram can
//! propose one.

use std::collections::BTreeMap;

use digitalrust_view::{
    MemoryModel, MemoryModelSource, ModelElementV1, ModelProposalV1, ModelRelationshipV1,
};

/// New elements and relationships are named in this namespace.
pub const NAMESPACE: &str = "urn:digitalrust:customer-inquiry";

const DAF: &str = "https://freetakteam.github.io/DAF/model#";
const REL: &str = "https://freetakteam.github.io/DAF/relationship#";
/// The asserted link from a program to a rule it contains.
pub const OWNED_OPERATION: &str = "https://freetakteam.github.io/DAF/uml#ownedOperation";

pub const SERVICE: &str = "urn:dafrion:demo:genapp:physical-service:customer-inquiry";
pub const APPLICATION: &str = "urn:dafrion:demo:genapp:application:customer-inquiry";
pub const LGICUS01: &str = "urn:dafrion:demo:genapp:program:LGICUS01";
pub const LGICDB01: &str = "urn:dafrion:demo:genapp:program:LGICDB01";
pub const RULE_104: &str = "urn:dafrion:demo:genapp:rule:LGICUS01:104";
pub const RULE_140: &str = "urn:dafrion:demo:genapp:rule:LGICDB01:140";
pub const RULE_192: &str = "urn:dafrion:demo:genapp:rule:LGICDB01:sqlcode:192";
pub const RECORD: &str = "urn:dafrion:demo:genapp:model:customer-record";
pub const TABLE: &str = "urn:dafrion:demo:genapp:table:CUSTOMER";

/// A type IRI in the DAF model vocabulary.
pub fn daf(kind: &str) -> String {
    format!("{DAF}{kind}")
}

/// A relationship type IRI in the DAF relationship vocabulary.
pub fn rel(kind: &str) -> String {
    format!("{REL}{kind}")
}

fn element(iri: &str, kind: &str, label: &str, props: &[(&str, &str)]) -> ModelElementV1 {
    ModelElementV1 {
        iri: iri.into(),
        kind: daf(kind),
        label: label.into(),
        properties: props
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn link(iri: &str, kind: &str, source: &str, target: &str, label: &str) -> ModelRelationshipV1 {
    ModelRelationshipV1 {
        iri: iri.into(),
        kind: kind.into(),
        source: source.into(),
        target: target.into(),
        label: label.into(),
        properties: BTreeMap::new(),
    }
}

/// The model as the twin has it.
pub fn model() -> MemoryModel {
    let statement = "If EIBCALEN is less than WS-REQUIRED-CA-LEN, set CA-RETURN-CODE to 98 and return to the caller.";
    MemoryModel {
        elements: vec![
            element(
                APPLICATION,
                "dApplicationComponent",
                "GenApp Customer Inquiry",
                &[("language", "COBOL")],
            ),
            element(
                SERVICE,
                "dPhysicalService",
                "Customer Inquiry CICS Service",
                &[("language", "COBOL")],
            ),
            element(
                LGICUS01,
                "dController",
                "LGICUS01",
                &[("language", "COBOL")],
            ),
            element(
                RULE_104,
                "dRule",
                "LGICUS01 MAINLINE return guard L104",
                &[("statement", statement), ("rule_kind", "Integrity")],
            ),
            element(
                LGICDB01,
                "dController",
                "LGICDB01",
                &[("language", "COBOL")],
            ),
            element(
                RULE_140,
                "dRule",
                "LGICDB01 MAINLINE return guard L140",
                &[("statement", statement), ("rule_kind", "Integrity")],
            ),
            element(
                RULE_192,
                "dRule",
                "LGICDB01 GET-CUSTOMER-INFO SQLCODE outcomes L192",
                &[
                    (
                        "statement",
                        "EVALUATE SQLCODE outcome table: 0 sets return code 00, 100 sets 01.",
                    ),
                    ("rule_kind", "Integrity"),
                ],
            ),
            element(RECORD, "dModelClass", "Customer Record", &[]),
            element(TABLE, "dTable", "CUSTOMER", &[]),
        ],
        relationships: vec![
            link(
                "urn:dafrion:demo:genapp:relationship:inquiry-exposes-cics-service",
                &rel("dApplicationExposesService"),
                APPLICATION,
                SERVICE,
                "exposes",
            ),
            link(
                "urn:dafrion:demo:genapp:relationship:call:LGICUS01:LGICDB01",
                &rel("dActionKey"),
                LGICUS01,
                LGICDB01,
                "calls",
            ),
            link(
                "urn:dafrion:demo:genapp:relationship:controller-model:LGICDB01",
                &rel("dControllerControlsModel"),
                LGICDB01,
                RECORD,
                "reads",
            ),
            link(
                "urn:dafrion:demo:genapp:relationship:record-table:CUSTOMER",
                &rel("dTableProvidesPersistenceForModelClass"),
                RECORD,
                TABLE,
                "stored in",
            ),
            link(
                &format!("{LGICUS01}#ownedOperation:{RULE_104}"),
                OWNED_OPERATION,
                LGICUS01,
                RULE_104,
                "checks",
            ),
            link(
                &format!("{LGICDB01}#ownedOperation:{RULE_140}"),
                OWNED_OPERATION,
                LGICDB01,
                RULE_140,
                "checks",
            ),
            link(
                &format!("{LGICDB01}#ownedOperation:{RULE_192}"),
                OWNED_OPERATION,
                LGICDB01,
                RULE_192,
                "checks",
            ),
        ],
    }
}

/// The host's rule for this model: relationships only of a type the DAF relationship
/// vocabulary names, no element related to itself, and only the DAF element types this
/// application uses.
pub fn rule(_: &MemoryModel, p: &ModelProposalV1) -> Result<(), String> {
    match p {
        ModelProposalV1::CreateRelationship { source, target, .. } if source == target => {
            Err("an element is not related to itself here".into())
        }
        ModelProposalV1::CreateRelationship {
            relationship_kind, ..
        } if !relationship_kind.starts_with(REL) => Err(format!(
            "{relationship_kind} is not a DAF relationship type"
        )),
        ModelProposalV1::CreateElement { element_kind, .. }
            if ![
                "dController",
                "dRule",
                "dPhysicalService",
                "dModelClass",
                "dTable",
            ]
            .iter()
            .any(|k| *element_kind == daf(k)) =>
        {
            Err(format!(
                "{element_kind} is not a type this application uses"
            ))
        }
        _ => Ok(()),
    }
}

/// The model source a Customer Inquiry server serves.
pub fn source() -> MemoryModelSource {
    MemoryModelSource::new(model(), NAMESPACE, rule)
}

/// The saved diagram the proof uses.
pub const FLOW_VIEW: &str = "urn:digitalrust:customer-inquiry:diagram:inquiry-flow";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_relationship_joins_two_elements_of_the_model() {
        let m = model();
        for r in &m.relationships {
            assert!(
                m.element(&r.source).is_some() && m.element(&r.target).is_some(),
                "{}",
                r.iri
            );
        }
        assert!(digitalrust_view::ElementId::new(SERVICE).is_ok());
        assert!(
            rule(
                &m,
                &ModelProposalV1::CreateRelationship {
                    relationship_kind: rel("dActionKey"),
                    source: SERVICE.into(),
                    target: LGICUS01.into(),
                    label: String::new()
                }
            )
            .is_ok()
        );
        assert!(
            rule(
                &m,
                &ModelProposalV1::CreateElement {
                    element_kind: daf("dPerson"),
                    label: "x".into()
                }
            )
            .is_err()
        );
    }
}
