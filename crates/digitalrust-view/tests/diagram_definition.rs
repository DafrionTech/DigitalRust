use std::collections::{BTreeMap, BTreeSet};

use digitalrust_view::{
    AssertionObject, DiagramDefinition, DiagramDefinitionError, DiagramDefinitionFields,
    DiagramRequest, DiagramRequestFields, DiagramTypeId, DiagramTypeSelection, DiagramViewState,
    DiagramViewStateFields, ElementId, Expansion, ExpansionDirection, GraphLayoutOptions,
    MAX_DIAGRAM_SELECTION, Membership, MembershipMode, Point, RelationshipId, RoleName,
    RoleOverride, SourceReference, ViewNodeId, ViewOnlyMark,
};
use serde_json::{Value, json};

fn element(name: &str) -> ElementId {
    ElementId::new(format!("urn:test:element:{name}")).expect("test element IRI should be valid")
}

fn relationship(name: &str) -> RelationshipId {
    RelationshipId::new(format!("urn:test:relationship:{name}"))
        .expect("test relationship IRI should be valid")
}

fn request_fields() -> DiagramRequestFields {
    DiagramRequestFields {
        include_external: false,
        request_id: "session-1/request-9".into(),
        twin_id: "eurocom".into(),
        session_id: Some("session-1".into()),
        resources: vec![element("capability"), element("initiative")],
        relationships: vec![relationship("increases")],
        requested_type: Some("Gantt chart".into()),
        variant: None,
        title: "Roadmap by capability".into(),
        intent: Some("When does each capability improve?".into()),
        expansion: None,
        allow_external_inference: false,
    }
}

fn definition_fields() -> DiagramDefinitionFields {
    DiagramDefinitionFields {
        include_external: false,
        schema_version: 1,
        diagram_type: DiagramTypeId::new("gantt").expect("valid type"),
        variant: None,
        selection: DiagramTypeSelection::Explicit,
        membership: Membership {
            mode: MembershipMode::Live,
            snapshot: None,
            resources: vec![element("initiative"), element("objective")],
            relationships: Vec::new(),
            exclusions: vec![element("retired")],
            expansion: Some(Expansion {
                relationship_types: vec!["urn:test:type:increases".into()],
                direction: ExpansionDirection::Both,
                max_depth: 2,
                max_members: 100,
            }),
        },
        preset: Some("daf:gantt".into()),
        role_overrides: vec![RoleOverride {
            element: element("objective"),
            role: RoleName::new("milestone").expect("valid role"),
        }],
        group_by: Some(RoleName::new("lane").expect("valid role")),
        order_by: None,
        layout: GraphLayoutOptions::default(),
        bindings: Vec::new(),
        parameters: std::collections::BTreeMap::new(),
    }
}

#[test]
fn request_round_trips_and_keeps_the_named_type_verbatim() {
    let request = DiagramRequest::new(request_fields()).expect("valid request");
    let json = serde_json::to_value(&request).expect("request should serialize");
    let restored: DiagramRequest = serde_json::from_value(json).expect("request should load");
    assert_eq!(restored, request);
    assert_eq!(restored.requested_type(), Some("Gantt chart"));
    assert!(!restored.allow_external_inference());
}

#[test]
fn request_rejects_empty_duplicate_oversized_and_malformed_input() {
    let mut empty = request_fields();
    empty.resources.clear();
    empty.relationships.clear();
    assert_eq!(
        DiagramRequest::new(empty),
        Err(DiagramDefinitionError::EmptySelection)
    );

    let mut duplicate = request_fields();
    duplicate.resources.push(element("capability"));
    assert!(matches!(
        DiagramRequest::new(duplicate),
        Err(DiagramDefinitionError::Duplicate {
            field: "resources",
            ..
        })
    ));

    let mut oversized = request_fields();
    oversized.resources = (0..MAX_DIAGRAM_SELECTION)
        .map(|i| element(&i.to_string()))
        .collect();
    assert!(matches!(
        DiagramRequest::new(oversized),
        Err(DiagramDefinitionError::TooMany {
            field: "selection",
            ..
        })
    ));

    let mut title = request_fields();
    title.title = "line\nbreak".into();
    assert!(DiagramRequest::new(title).is_err());

    let mut expansion = request_fields();
    expansion.expansion = Some(Expansion {
        relationship_types: vec!["not an iri".into()],
        direction: ExpansionDirection::Outgoing,
        max_depth: 1,
        max_members: 10,
    });
    assert!(matches!(
        DiagramRequest::new(expansion),
        Err(DiagramDefinitionError::InvalidIri { .. })
    ));

    let mut depth = request_fields();
    depth.expansion = Some(Expansion {
        relationship_types: Vec::new(),
        direction: ExpansionDirection::Outgoing,
        max_depth: 9,
        max_members: 10,
    });
    assert!(matches!(
        DiagramRequest::new(depth),
        Err(DiagramDefinitionError::OutOfRange {
            field: "expansion.max_depth",
            ..
        })
    ));

    let error = serde_json::from_value::<DiagramRequest>(json!({
        "request_id": "r", "twin_id": "t", "title": "T",
        "resources": ["urn:test:element:a"], "surprise": true
    }))
    .expect_err("unknown fields are rejected");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn definition_round_trips_with_selectors_overrides_and_layout() {
    let definition = DiagramDefinition::new(definition_fields()).expect("valid definition");
    let json = serde_json::to_value(&definition).expect("definition should serialize");
    assert_eq!(json["membership"]["mode"], "live");
    assert!(json["membership"].get("snapshot").is_none());
    let restored: DiagramDefinition = serde_json::from_value(json).expect("definition loads");
    assert_eq!(restored, definition);
    assert_eq!(restored.diagram_type().as_str(), "gantt");
    assert_eq!(restored.role_overrides()[0].role.as_str(), "milestone");
}

fn saved_definition(mutate: impl FnOnce(&mut Value)) -> Result<DiagramDefinition, String> {
    let definition = DiagramDefinition::new(definition_fields()).expect("valid definition");
    let mut value = serde_json::to_value(&definition).expect("definition should serialize");
    mutate(&mut value);
    serde_json::from_value(value).map_err(|error| error.to_string())
}

type Rejection = (&'static str, fn(&mut Value));

#[test]
fn loading_a_definition_applies_constructor_validation() {
    let rejected: [Rejection; 10] = [
        ("unsupported diagram definition schema version", |d| {
            d["schema_version"] = json!(7)
        }),
        ("snake_case", |d| d["diagram_type"] = json!("Gantt")),
        ("both selected and excluded", |d| {
            d["membership"]["exclusions"] = json!(["urn:test:element:initiative"]);
        }),
        ("retained snapshot", |d| {
            d["membership"]["mode"] = json!("historical");
        }),
        ("repeats", |d| {
            d["role_overrides"] = json!([
                { "element": "urn:test:element:a", "role": "item" },
                { "element": "urn:test:element:a", "role": "lane" }
            ]);
        }),
        ("only historical membership may name a snapshot", |d| {
            d["membership"]["snapshot"] = json!("snap-1");
        }),
        ("must not be blank", |d| {
            d["membership"]["mode"] = json!("historical");
            d["membership"]["snapshot"] = json!(" ");
        }),
        ("invalid diagram layout options", |d| {
            d["layout"]["node_gap"] = json!(-4.0)
        }),
        ("at least one resource", |d| {
            d["membership"]["resources"] = json!([])
        }),
        ("unknown field", |d| d["membership"]["x"] = json!(1)),
    ];
    for (expected, mutate) in rejected {
        let error = saved_definition(mutate).expect_err(expected);
        assert!(
            error.contains(expected),
            "{error} should contain {expected}"
        );
    }
    let historical = saved_definition(|d| {
        d["membership"]["mode"] = json!("historical");
        d["membership"]["snapshot"] = json!("snap-1");
    })
    .expect("historical membership with a snapshot is accepted");
    assert_eq!(historical.membership().mode, MembershipMode::Historical);
    assert_eq!(historical.membership().snapshot.as_deref(), Some("snap-1"));
}

#[test]
fn view_state_round_trips_pins_and_rejects_unknown_versions() {
    let node = ViewNodeId::new("urn:test:view-node:initiative").expect("valid node");
    let state = DiagramViewState::new(DiagramViewStateFields {
        schema_version: 1,
        pins: BTreeMap::from([(node.clone(), Point::new(12.5, -3.0).expect("finite point"))]),
        collapsed: BTreeSet::new(),
        hidden: BTreeSet::from([node]),
    })
    .expect("valid view state");
    let json = serde_json::to_string(&state).expect("state should serialize");
    let restored: DiagramViewState = serde_json::from_str(&json).expect("state should load");
    assert_eq!(restored, state);
    assert!(
        serde_json::from_value::<DiagramViewState>(json!({ "schema_version": 2 })).is_err(),
        "unsupported version"
    );
}

#[test]
fn source_references_distinguish_facts_derivations_and_view_only_marks() {
    let facts = vec![
        SourceReference::Resource {
            element: element("a"),
        },
        SourceReference::Relationship {
            relationship: relationship("r"),
            source: element("a"),
            target: element("b"),
        },
        SourceReference::Property {
            owner: element("a"),
            property: "urn:test:property:start".into(),
        },
        SourceReference::Assertion {
            subject: element("a"),
            predicate: "urn:test:property:start".into(),
            object: AssertionObject::Literal {
                lexical: "2026-10-13".into(),
                datatype: "http://www.w3.org/2001/XMLSchema#date".into(),
                language: None,
            },
            graph: Some("urn:test:graph:knowledge".into()),
        },
    ];
    let derived = SourceReference::Derived {
        derivation: "date_difference".into(),
        contributors: facts.clone(),
    };
    let axis = SourceReference::ViewOnly {
        mark: ViewOnlyMark::Axis,
    };
    for fact in &facts {
        assert!(fact.is_model_fact());
    }
    assert!(!derived.is_model_fact());
    assert!(!axis.is_model_fact());
    for reference in facts.iter().chain([&derived, &axis]) {
        let json = serde_json::to_value(reference).expect("reference should serialize");
        let restored: SourceReference = serde_json::from_value(json).expect("reference loads");
        assert_eq!(&restored, reference);
    }

    let nested = SourceReference::Derived {
        derivation: "sum".into(),
        contributors: vec![derived.clone()],
    };
    assert_eq!(
        nested.validate(),
        Err(DiagramDefinitionError::NestedDerivation)
    );
    let view_only_contributor = SourceReference::Derived {
        derivation: "sum".into(),
        contributors: vec![axis],
    };
    assert_eq!(
        view_only_contributor.validate(),
        Err(DiagramDefinitionError::NestedDerivation)
    );
    let empty = SourceReference::Derived {
        derivation: "sum".into(),
        contributors: Vec::new(),
    };
    assert!(matches!(
        empty.validate(),
        Err(DiagramDefinitionError::OutOfRange { .. })
    ));
    let bad_property = json!({
        "kind": "property", "owner": "urn:test:element:a", "property": "start date"
    });
    assert!(serde_json::from_value::<SourceReference>(bad_property).is_err());
}

#[test]
fn external_scope_defaults_to_accepted_and_round_trips_only_when_enabled() {
    let definition = DiagramDefinition::new(definition_fields()).expect("fixture definition");
    let mut serialized = serde_json::to_value(&definition).expect("serialize definition");
    assert!(serialized.get("include_external").is_none());
    assert!(
        !serde_json::from_value::<DiagramDefinition>(serialized.clone())
            .expect("legacy definition")
            .include_external()
    );
    serialized["include_external"] = serde_json::json!(true);
    let federated: DiagramDefinition =
        serde_json::from_value(serialized).expect("federated definition");
    assert!(federated.include_external());
    assert_eq!(
        serde_json::to_value(federated).expect("serialize")["include_external"],
        true
    );
    let mut fields = request_fields();
    fields.include_external = true;
    assert!(
        DiagramRequest::new(fields)
            .expect("federated request")
            .include_external()
    );
}
