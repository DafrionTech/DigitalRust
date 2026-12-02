use digitalrust_view::{
    Bounds, DiagramDefinition, DiagramDefinitionFields, DiagramMetadata, DiagramMetadataFields,
    DiagramTypeId, DiagramTypeSelection, DiagramValueError, DiagramViewState, ElementId,
    GraphLayoutOptions, Membership, MembershipMode, NativeDiagram, NativeDiagramFields,
    NodePresentation, RelationshipId, View, ViewConnector, ViewConnectorId, ViewId, ViewMetadata,
    ViewNode, ViewNodeId, ViewSource,
};
use serde_json::{Value, json};

fn fields(type_selection: DiagramTypeSelection) -> DiagramMetadataFields {
    DiagramMetadataFields {
        schema_version: 1,
        request_id: "session-7/request-1".into(),
        request_digest: format!("sha256:{}", "0f".repeat(32)),
        twin_id: "eurocom".into(),
        diagram_type: DiagramTypeId::new("dependency_graph").expect("valid type ID"),
        renderer_version: "dafrion-graph/1.0.0".into(),
        source_revision: "rev-42".into(),
        type_selection,
    }
}

fn definition(selection: DiagramTypeSelection, diagram_type: &str) -> DiagramDefinition {
    DiagramDefinition::new(DiagramDefinitionFields {
        include_external: false,
        schema_version: 1,
        diagram_type: DiagramTypeId::new(diagram_type).expect("valid type ID"),
        variant: None,
        selection,
        membership: Membership {
            mode: MembershipMode::Live,
            snapshot: None,
            resources: vec![ElementId::new("urn:test:element:a").expect("valid IRI")],
            relationships: Vec::new(),
            exclusions: Vec::new(),
            expansion: None,
        },
        preset: None,
        role_overrides: Vec::new(),
        group_by: None,
        order_by: None,
        layout: GraphLayoutOptions::default(),
        bindings: Vec::new(),
        parameters: std::collections::BTreeMap::new(),
    })
    .expect("valid definition")
}

fn envelope(metadata: DiagramMetadata) -> NativeDiagram {
    let selection = metadata.type_selection().clone();
    let diagram_type = metadata.diagram_type().to_string();
    NativeDiagram::new(NativeDiagramFields {
        provenance: metadata,
        definition: definition(selection, &diagram_type),
        state: DiagramViewState::empty(),
    })
    .expect("consistent envelope")
}

fn view_with(metadata: DiagramMetadata) -> View {
    let mut view = View::new(
        ViewId::new("urn:test:view:diagram").expect("test view IRI should be valid"),
        "Diagram",
    );
    view.set_metadata(ViewMetadata {
        source: Some(ViewSource::Native),
        diagram: Some(envelope(metadata)),
    });
    view
}

fn round_trip(view: &View) -> View {
    let json = serde_json::to_string(view).expect("view should serialize");
    serde_json::from_str(&json).expect("view should deserialize")
}

#[test]
fn explicit_and_inferred_metadata_round_trip_through_a_view() {
    let explicit =
        DiagramMetadata::new(fields(DiagramTypeSelection::Explicit)).expect("valid explicit");
    let view = view_with(explicit);
    assert_eq!(round_trip(&view), view);

    let selection = DiagramTypeSelection::inferred("jev", "jev-judgment-2", 0.82)
        .expect("valid inferred selection");
    let view = view_with(DiagramMetadata::new(fields(selection)).expect("valid inferred"));
    let restored = round_trip(&view);
    assert_eq!(restored, view);
    let Some(DiagramTypeSelection::Inferred { confidence, .. }) = restored
        .metadata()
        .diagram
        .as_ref()
        .map(|d| d.provenance().type_selection())
    else {
        panic!("inferred selection should survive the round trip");
    };
    assert_eq!(confidence.get().to_bits(), 0.82_f64.to_bits());
}

#[test]
fn views_saved_before_diagram_metadata_still_load_and_omit_the_field() {
    let legacy = json!({
        "id": "urn:test:view:legacy",
        "name": "Legacy",
        "description": null,
        "viewpoint": null,
        "nodes": [],
        "connectors": [],
        "canvas": { "width": null, "height": null, "scale": 1.0 },
        "metadata": { "source": { "kind": "imported", "system": "BPMN 2.0.2", "external_id": "d1" } }
    });
    let view: View = serde_json::from_value(legacy.clone()).expect("legacy view should load");
    assert!(view.metadata().diagram.is_none());
    let written = serde_json::to_value(&view).expect("view should serialize");
    assert_eq!(written["metadata"], legacy["metadata"]);
}

fn saved_view(mutate: impl FnOnce(&mut Value)) -> Result<View, serde_json::Error> {
    let view = view_with(DiagramMetadata::new(fields(DiagramTypeSelection::Explicit)).unwrap());
    let mut value = serde_json::to_value(&view).expect("view should serialize");
    mutate(&mut value["metadata"]["diagram"]["provenance"]);
    serde_json::from_value(value)
}

type Rejection = (&'static str, fn(&mut Value));

#[test]
fn loading_applies_the_same_validation_as_construction() {
    assert!(saved_view(|_| {}).is_ok());
    let rejected: [Rejection; 7] = [
        ("unsupported diagram metadata schema version 2", |d| {
            d["schema_version"] = json!(2)
        }),
        ("request digest must be", |d| {
            d["request_digest"] = json!("sha256:xyz")
        }),
        ("must not be blank", |d| d["twin_id"] = json!("")),
        ("not a lowercase snake_case", |d| {
            d["diagram_type"] = json!("Dependency Graph")
        }),
        ("renderer version", |d| {
            d["renderer_version"] = json!("latest")
        }),
        ("confidence must be finite", |d| {
            d["type_selection"] =
                json!({ "method": "inferred", "provider": "jev", "model": "m", "confidence": 1.5 });
        }),
        ("unknown field", |d| d["extra"] = json!(true)),
    ];
    for (expected, mutate) in rejected {
        let error = saved_view(mutate).expect_err(expected).to_string();
        assert!(
            error.contains(expected),
            "{error} should contain {expected}"
        );
    }
    let error = saved_view(|d| {
        d["type_selection"] = json!({ "method": "explicit", "confidence": 1.0 });
    })
    .expect_err("explicit selection carries no inference fields");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn direct_construction_rejects_out_of_range_confidence_and_bad_tokens() {
    for value in [f64::NAN, -1.0, 1.0 + f64::EPSILON] {
        assert!(matches!(
            DiagramTypeSelection::inferred("jev", "m", value),
            Err(DiagramValueError::InvalidConfidence { .. })
        ));
    }
    let mut bad = fields(DiagramTypeSelection::Explicit);
    bad.source_revision = "rev\t1".into();
    assert_eq!(
        DiagramMetadata::new(bad),
        Err(DiagramValueError::Malformed {
            field: "source_revision"
        })
    );
}

#[test]
fn envelope_rejects_provenance_that_contradicts_its_definition() {
    let metadata = DiagramMetadata::new(fields(DiagramTypeSelection::Explicit)).expect("valid");
    let mismatched_type = NativeDiagram::new(NativeDiagramFields {
        provenance: metadata.clone(),
        definition: definition(DiagramTypeSelection::Explicit, "architecture"),
        state: DiagramViewState::empty(),
    });
    assert!(mismatched_type.is_err());
    let inferred = DiagramTypeSelection::inferred("jev", "m", 0.5).expect("valid");
    let mismatched_selection = NativeDiagram::new(NativeDiagramFields {
        provenance: metadata,
        definition: definition(inferred, "dependency_graph"),
        state: DiagramViewState::empty(),
    });
    assert!(mismatched_selection.is_err());

    let view = view_with(DiagramMetadata::new(fields(DiagramTypeSelection::Explicit)).unwrap());
    let mut value = serde_json::to_value(&view).expect("view should serialize");
    value["metadata"]["diagram"]["definition"]["diagram_type"] = json!("architecture");
    let error = serde_json::from_value::<View>(value).expect_err("inconsistent envelope");
    assert!(
        error
            .to_string()
            .contains("differs between provenance and definition"),
        "{error}"
    );
}

// ------------------------------------------------------------------ pre-envelope saved format

/// The exact `metadata.diagram` shape written by the previous local format (`8f021dd`/`aed9fc5`):
/// the provenance fields stored flat, no definition and no view state.
fn legacy_provenance() -> Value {
    json!({
        "schema_version": 1,
        "request_id": "session-7/request-1",
        "request_digest": format!("sha256:{}", "0f".repeat(32)),
        "twin_id": "eurocom",
        "diagram_type": "dependency_graph",
        "renderer_version": "dafrion-graph/1.0.0",
        "source_revision": "rev-42",
        "type_selection": { "method": "inferred", "provider": "jev", "model": "jev-judgment-2", "confidence": 0.82 }
    })
}

/// A view with two occurrences and one connector, serialized in the previous format.
fn legacy_view_json() -> Value {
    let node = |id: &str, element: &str, x: f64, y: f64| {
        ViewNode::new(
            ViewNodeId::new(id).expect("node ID"),
            ElementId::new(element).expect("element IRI"),
            Bounds::new(x, y, 160.0, 64.0).expect("bounds"),
            0,
            NodePresentation::default(),
        )
    };
    let mut view = View::new(
        ViewId::new("urn:dafrion:diagram:legacy").expect("view IRI"),
        "Legacy diagram",
    );
    view.add_node(node(
        "urn:dafrion:diagram:legacy:node:a1",
        "urn:test:element:a",
        24.0,
        48.0,
    ))
    .expect("first node");
    view.add_node(node(
        "urn:dafrion:diagram:legacy:node:b2",
        "urn:test:element:b",
        320.0,
        48.0,
    ))
    .expect("second node");
    view.add_connector(ViewConnector::new(
        ViewConnectorId::new("urn:dafrion:diagram:legacy:connector:r1").expect("connector ID"),
        RelationshipId::new("urn:test:relationship:a-b").expect("relationship IRI"),
        ViewNodeId::new("urn:dafrion:diagram:legacy:node:a1").expect("node ID"),
        ViewNodeId::new("urn:dafrion:diagram:legacy:node:b2").expect("node ID"),
    ))
    .expect("connector");
    let mut value = serde_json::to_value(&view).expect("view serializes");
    value["metadata"] = json!({ "source": { "kind": "native" }, "diagram": legacy_provenance() });
    value
}

#[test]
fn previous_format_fixture_migrates_in_memory_keeping_identity_provenance_and_positions() {
    let fixture = legacy_view_json();
    let bytes = serde_json::to_vec_pretty(&fixture).expect("fixture bytes");
    let view: View = serde_json::from_slice(&bytes).expect("the previous format still loads");
    let saved = view.metadata().diagram.as_ref().expect("migrated envelope");
    assert!(
        saved.migrated_from_legacy(),
        "the origin is disclosed to callers"
    );
    assert_eq!(view.id().as_str(), "urn:dafrion:diagram:legacy");
    assert_eq!(view.name(), "Legacy diagram");
    assert_eq!(view.nodes().len(), 2, "occurrences are untouched");
    assert_eq!(view.connectors().len(), 1);

    // Provenance is exactly what was saved.
    let provenance = saved.provenance();
    assert_eq!(provenance.request_id(), "session-7/request-1");
    assert_eq!(provenance.twin_id(), "eurocom");
    assert_eq!(provenance.source_revision(), "rev-42");
    assert_eq!(provenance.renderer_version(), "dafrion-graph/1.0.0");
    assert_eq!(provenance.diagram_type().as_str(), "dependency_graph");
    let DiagramTypeSelection::Inferred {
        provider,
        confidence,
        ..
    } = provenance.type_selection()
    else {
        panic!("the inferred selection survives");
    };
    assert_eq!(provider, "jev");
    assert_eq!(confidence.get().to_bits(), 0.82_f64.to_bits());

    // The definition is recovered from the occurrences, never invented: fixed membership over
    // exactly the saved elements and relationships, defaults elsewhere, and no re-selection.
    let definition = saved.definition();
    assert_eq!(definition.diagram_type(), provenance.diagram_type());
    assert_eq!(definition.selection(), provenance.type_selection());
    assert_eq!(definition.membership().mode, MembershipMode::Fixed);
    assert_eq!(
        definition
            .membership()
            .resources
            .iter()
            .map(ElementId::as_str)
            .collect::<Vec<_>>(),
        ["urn:test:element:a", "urn:test:element:b"]
    );
    assert_eq!(
        definition
            .membership()
            .relationships
            .iter()
            .map(RelationshipId::as_str)
            .collect::<Vec<_>>(),
        ["urn:test:relationship:a-b"]
    );
    assert!(definition.membership().expansion.is_none());
    assert!(definition.preset().is_none() && definition.bindings().is_empty());

    // Saved positions become pins so the arrangement the user saw is kept.
    let pins = saved.state().pins();
    assert_eq!(pins.len(), 2);
    let a = pins
        .get(&ViewNodeId::new("urn:dafrion:diagram:legacy:node:a1").unwrap())
        .unwrap();
    assert_eq!((a.x(), a.y()), (24.0, 48.0));

    // Reading never rewrites; the next explicit save writes the envelope, which reads back as a
    // current-format view with the same identity and provenance.
    let rewritten = serde_json::to_value(&view).expect("view serializes");
    assert!(rewritten["metadata"]["diagram"]["provenance"].is_object());
    assert!(rewritten["metadata"]["diagram"]["definition"].is_object());
    assert!(
        rewritten["metadata"]["diagram"]
            .get("diagram_type")
            .is_none()
    );
    let reread: View = serde_json::from_value(rewritten).expect("envelope loads");
    let envelope = reread.metadata().diagram.as_ref().expect("envelope");
    assert!(!envelope.migrated_from_legacy());
    assert_eq!(envelope.provenance(), provenance);
    assert_eq!(envelope.definition(), definition);
    assert_eq!(reread.id(), view.id());
}

#[test]
fn previous_format_without_occurrences_is_rejected_with_a_specific_diagnostic() {
    let mut fixture = legacy_view_json();
    fixture["nodes"] = json!([]);
    fixture["connectors"] = json!([]);
    let error = serde_json::from_value::<View>(fixture).expect_err("nothing to migrate from");
    let message = error.to_string();
    assert!(message.contains("pre-envelope format"), "{message}");
    assert!(message.contains("cannot be migrated"), "{message}");
    assert!(message.contains("no saved occurrences"), "{message}");
    assert!(message.contains("the file is unchanged"), "{message}");
}

#[test]
fn previous_format_is_validated_like_direct_construction_and_mixed_shapes_are_rejected() {
    let mut unsupported = legacy_view_json();
    unsupported["metadata"]["diagram"]["schema_version"] = json!(2);
    let error = serde_json::from_value::<View>(unsupported).expect_err("unsupported version");
    assert!(
        error
            .to_string()
            .contains("unsupported diagram metadata schema version 2"),
        "{error}"
    );

    let mut partial = legacy_view_json();
    partial["metadata"]["diagram"]
        .as_object_mut()
        .unwrap()
        .remove("twin_id");
    let error = serde_json::from_value::<View>(partial).expect_err("incomplete provenance");
    assert!(
        error
            .to_string()
            .contains("pre-envelope provenance is missing twin_id"),
        "{error}"
    );

    let mut mixed = legacy_view_json();
    mixed["metadata"]["diagram"]["state"] = json!({ "schema_version": 1 });
    let error = serde_json::from_value::<View>(mixed).expect_err("mixed shapes");
    assert!(
        error.to_string().contains("mixed with pre-envelope fields"),
        "{error}"
    );

    let mut unknown = legacy_view_json();
    unknown["metadata"]["diagram"] = json!({});
    let error = serde_json::from_value::<View>(unknown).expect_err("unrecognized shape");
    assert!(
        error
            .to_string()
            .contains("neither the provenance/definition/state envelope"),
        "{error}"
    );

    let mut foreign = legacy_view_json();
    foreign["metadata"]["diagram"] = json!({ "layout": "auto" });
    let error = serde_json::from_value::<View>(foreign).expect_err("unknown field");
    assert!(
        error.to_string().contains("unknown field `layout`"),
        "{error}"
    );
}
