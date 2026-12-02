use std::collections::{BTreeMap, BTreeSet};

use digitalrust_view::{
    Bounds, Color, ConnectorDirection, ConnectorPresentation, ConnectorRouting,
    ConnectorStyleOverrides, ElementId, NodePresentation, Point, RelationshipEndpoints,
    RelationshipId, SemanticReferenceResolver, StyleOverrides, View, ViewCanvas, ViewConnector,
    ViewConnectorId, ViewId, ViewMetadata, ViewNode, ViewNodeId, ViewSource, ViewValidationError,
    ViewpointId,
};

#[derive(Default)]
struct SemanticFixture {
    elements: BTreeSet<ElementId>,
    relationships: BTreeMap<RelationshipId, RelationshipEndpoints>,
}

impl SemanticFixture {
    fn with_element(mut self, element: &ElementId) -> Self {
        self.elements.insert(element.clone());
        self
    }

    fn with_relationship(
        mut self,
        relationship: &RelationshipId,
        source: &ElementId,
        target: &ElementId,
    ) -> Self {
        self.relationships.insert(
            relationship.clone(),
            RelationshipEndpoints {
                source: source.clone(),
                target: target.clone(),
            },
        );
        self
    }
}

impl SemanticReferenceResolver for SemanticFixture {
    fn element_exists(&self, element_id: &ElementId) -> bool {
        self.elements.contains(element_id)
    }

    fn relationship_endpoints(
        &self,
        relationship_id: &RelationshipId,
    ) -> Option<RelationshipEndpoints> {
        self.relationships.get(relationship_id).cloned()
    }
}

fn view_id(name: &str) -> ViewId {
    ViewId::new(format!("urn:test:view:{name}")).expect("test view IRI should be valid")
}

fn node_id(name: &str) -> ViewNodeId {
    ViewNodeId::new(format!("urn:test:view-node:{name}"))
        .expect("test view-node IRI should be valid")
}

fn connector_id(name: &str) -> ViewConnectorId {
    ViewConnectorId::new(format!("urn:test:view-connector:{name}"))
        .expect("test view-connector IRI should be valid")
}

fn element_id(name: &str) -> ElementId {
    ElementId::new(format!("urn:test:element:{name}"))
        .expect("test semantic-element IRI should be valid")
}

fn relationship_id(name: &str) -> RelationshipId {
    RelationshipId::new(format!("urn:test:relationship:{name}"))
        .expect("test semantic-relationship IRI should be valid")
}

fn bounds(x: f64, y: f64) -> Bounds {
    Bounds::new(x, y, 180.0, 90.0).expect("test bounds should be valid")
}

fn node(id: &str, element: &ElementId, x: f64, y: f64) -> ViewNode {
    ViewNode::new(
        node_id(id),
        element.clone(),
        bounds(x, y),
        0,
        NodePresentation::default(),
    )
}

fn connector(
    id: &str,
    relationship: &RelationshipId,
    source: &str,
    target: &str,
    routing: ConnectorRouting,
) -> ViewConnector {
    ViewConnector::new(
        connector_id(id),
        relationship.clone(),
        node_id(source),
        node_id(target),
    )
    .with_direction(ConnectorDirection::SourceToDestination)
    .with_routing(routing)
}

#[test]
fn one_semantic_element_can_have_multiple_node_occurrences() {
    let capability = element_id("customer-management-capability");
    let resolver = SemanticFixture::default().with_element(&capability);
    let mut view = View::new(view_id("duplicate-occurrences"), "Duplicate occurrences");

    view.add_node(node("capability-primary", &capability, 10.0, 20.0))
        .expect("first occurrence should be accepted");
    view.add_node(node("capability-reference", &capability, 400.0, 20.0))
        .expect("second occurrence should be accepted");

    assert_eq!(view.nodes_for_element(&capability).count(), 2);
    view.validate(&resolver)
        .expect("both occurrences reference the same existing element");
}

#[test]
fn connector_validation_accepts_authoritative_semantic_endpoints() {
    let capability = element_id("capability");
    let process = element_id("process");
    let operated_by = relationship_id("operated-by");
    let resolver = SemanticFixture::default()
        .with_element(&capability)
        .with_element(&process)
        .with_relationship(&operated_by, &capability, &process);
    let mut view = View::new(view_id("valid-connector"), "Valid connector");
    view.add_node(node("capability", &capability, 10.0, 10.0))
        .expect("source occurrence should be accepted");
    view.add_node(node("process", &process, 10.0, 200.0))
        .expect("target occurrence should be accepted");
    view.add_connector(connector(
        "operated-by",
        &operated_by,
        "capability",
        "process",
        ConnectorRouting::Straight,
    ))
    .expect("connector with existing graphical endpoints should be accepted");

    view.validate(&resolver)
        .expect("graphical and semantic endpoints should agree");
}

#[test]
fn connector_validation_rejects_redefined_semantic_endpoints() {
    let capability = element_id("capability");
    let process = element_id("process");
    let operated_by = relationship_id("operated-by");
    let resolver = SemanticFixture::default()
        .with_element(&capability)
        .with_element(&process)
        .with_relationship(&operated_by, &capability, &process);
    let mut view = View::new(view_id("invalid-connector"), "Invalid connector");
    view.add_node(node("capability", &capability, 10.0, 10.0))
        .expect("capability occurrence should be accepted");
    view.add_node(node("process", &process, 10.0, 200.0))
        .expect("process occurrence should be accepted");
    view.add_connector(connector(
        "reversed",
        &operated_by,
        "process",
        "capability",
        ConnectorRouting::Auto,
    ))
    .expect("structurally connected graphical nodes should be accepted before semantic validation");

    assert!(matches!(
        view.validate(&resolver),
        Err(ViewValidationError::RelationshipEndpointMismatch(_))
    ));
}

#[test]
fn every_connector_direction_variant_survives_serialization() {
    for direction in [
        ConnectorDirection::SourceToDestination,
        ConnectorDirection::DestinationToSource,
        ConnectorDirection::BiDirectional,
        ConnectorDirection::Unspecified,
    ] {
        let json = serde_json::to_string(&direction).expect("direction should serialize");
        let round_trip: ConnectorDirection =
            serde_json::from_str(&json).expect("direction should deserialize");
        assert_eq!(round_trip, direction);
    }
}

#[test]
fn removing_a_node_cascades_attached_connectors() {
    let source = element_id("source");
    let target = element_id("target");
    let relationship = relationship_id("link");
    let mut view = View::new(view_id("node-removal"), "Node removal");
    view.add_node(node("source", &source, 0.0, 0.0))
        .expect("source occurrence should be accepted");
    view.add_node(node("target", &target, 300.0, 0.0))
        .expect("target occurrence should be accepted");
    view.add_connector(connector(
        "link",
        &relationship,
        "source",
        "target",
        ConnectorRouting::Straight,
    ))
    .expect("connector should be accepted");

    let removed = view.remove_node(&node_id("source"));

    assert!(removed.is_some());
    assert!(view.connectors().is_empty());
    assert!(view.node(&node_id("target")).is_some());
    view.validate_structure()
        .expect("cascading removal should leave no dangling references");
}

#[test]
fn invalid_identifiers_geometry_scale_and_line_width_are_rejected() {
    assert!(ViewId::new("relative-view-id").is_err());
    assert!(serde_json::from_str::<ViewId>("\"relative-view-id\"").is_err());

    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Bounds::new(0.0, 0.0, invalid, 10.0).is_err());
        assert!(Bounds::new(0.0, 0.0, 10.0, invalid).is_err());
        assert!(ViewCanvas::new(None, None, invalid).is_err());
        assert!(StyleOverrides::default().with_line_width(invalid).is_err());
        assert!(
            ConnectorStyleOverrides::default()
                .with_line_width(invalid)
                .is_err()
        );
    }
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Point::new(invalid, 0.0).is_err());
        assert!(Point::new(0.0, invalid).is_err());
        assert!(Bounds::new(invalid, 0.0, 10.0, 10.0).is_err());
        assert!(Bounds::new(0.0, invalid, 10.0, 10.0).is_err());
    }
    assert!(ViewCanvas::new(Some(0.0), None, 1.0).is_err());
    assert!(ViewCanvas::new(None, Some(-1.0), 1.0).is_err());
    assert!(
        serde_json::from_str::<Bounds>(r#"{"x":0.0,"y":0.0,"width":0.0,"height":10.0}"#).is_err()
    );
}

#[test]
fn duplicate_and_dangling_occurrence_references_are_rejected() {
    let source = element_id("source");
    let target = element_id("target");
    let relationship = relationship_id("link");
    let mut view = View::new(view_id("aggregate-invariants"), "Aggregate invariants");
    view.add_node(node("source", &source, 0.0, 0.0))
        .expect("source occurrence should be accepted");
    assert!(matches!(
        view.add_node(node("source", &target, 100.0, 0.0)),
        Err(ViewValidationError::DuplicateNodeId { .. })
    ));
    assert!(matches!(
        view.add_connector(connector(
            "link",
            &relationship,
            "source",
            "missing",
            ConnectorRouting::Straight,
        )),
        Err(ViewValidationError::TargetNodeNotFound { .. })
    ));

    view.add_node(node("target", &target, 300.0, 0.0))
        .expect("target occurrence should be accepted");
    view.add_connector(connector(
        "link",
        &relationship,
        "source",
        "target",
        ConnectorRouting::Straight,
    ))
    .expect("first connector occurrence should be accepted");
    assert!(matches!(
        view.add_connector(connector(
            "link",
            &relationship,
            "source",
            "target",
            ConnectorRouting::Auto,
        )),
        Err(ViewValidationError::DuplicateConnectorId { .. })
    ));
    assert!(view.remove_connector(&connector_id("link")).is_some());
    assert!(view.connectors().is_empty());
}

#[test]
fn deserialization_rejects_duplicate_ids_and_dangling_connectors() {
    let source = element_id("source");
    let target = element_id("target");
    let relationship = relationship_id("link");
    let mut view = View::new(view_id("malformed-persistence"), "Malformed persistence");
    view.add_node(node("source", &source, 0.0, 0.0))
        .expect("source occurrence should be accepted");
    view.add_node(node("target", &target, 300.0, 0.0))
        .expect("target occurrence should be accepted");
    view.add_connector(connector(
        "link",
        &relationship,
        "source",
        "target",
        ConnectorRouting::Straight,
    ))
    .expect("connector should be accepted");

    let mut duplicate = serde_json::to_value(&view).expect("valid view should serialize");
    let nodes = duplicate
        .get_mut("nodes")
        .and_then(serde_json::Value::as_array_mut)
        .expect("serialized nodes should be an array");
    nodes.push(nodes[0].clone());
    assert!(serde_json::from_value::<View>(duplicate).is_err());

    let mut dangling = serde_json::to_value(&view).expect("valid view should serialize");
    dangling["connectors"][0]["target_node"] = serde_json::json!("urn:test:view-node:missing");
    assert!(serde_json::from_value::<View>(dangling).is_err());
}

#[test]
fn missing_semantic_elements_and_relationships_are_reported_separately() {
    let source = element_id("source");
    let target = element_id("target");
    let relationship = relationship_id("link");
    let mut view = View::new(view_id("semantic-references"), "Semantic references");
    view.add_node(node("source", &source, 0.0, 0.0))
        .expect("source occurrence should be accepted");
    view.add_node(node("target", &target, 300.0, 0.0))
        .expect("target occurrence should be accepted");
    view.add_connector(connector(
        "link",
        &relationship,
        "source",
        "target",
        ConnectorRouting::Straight,
    ))
    .expect("connector should be accepted");

    assert!(matches!(
        view.validate(&SemanticFixture::default()),
        Err(ViewValidationError::ElementNotFound { .. })
    ));
    let elements_only = SemanticFixture::default()
        .with_element(&source)
        .with_element(&target);
    assert!(matches!(
        view.validate(&elements_only),
        Err(ViewValidationError::RelationshipNotFound { .. })
    ));
}

#[test]
fn complete_view_round_trip_preserves_ids_routing_provenance_and_overrides() {
    let capability = element_id("customer-management-capability");
    let process = element_id("manage-customer-process");
    let application = element_id("customer-management-application");
    let operated_by = relationship_id("capability-operated-by-process");
    let supports = relationship_id("application-supports-process");
    let resolver = SemanticFixture::default()
        .with_element(&capability)
        .with_element(&process)
        .with_element(&application)
        .with_relationship(&operated_by, &capability, &process)
        .with_relationship(&supports, &application, &process);
    let mut view = View::new(
        view_id("customer-management"),
        "Customer Management Capability",
    );
    view.set_description(Some("A renderer-independent capability view".to_owned()));
    view.set_viewpoint(Some(
        ViewpointId::new("https://freetakteam.github.io/DAF/taxonomy#CapabilityMap")
            .expect("DAF viewpoint IRI should be valid"),
    ));
    view.set_canvas(
        ViewCanvas::new(Some(1200.0), Some(800.0), 1.25).expect("canvas metadata should be valid"),
    );
    view.set_metadata(ViewMetadata {
        source: Some(ViewSource::Imported {
            system: "Enterprise Architect".to_owned(),
            external_id: Some("diagram-42".to_owned()),
        }),
        ..ViewMetadata::default()
    });
    let node_style = StyleOverrides::default()
        .with_fill_color(Color::rgb(232, 244, 255))
        .with_line_color(Color::rgb(42, 87, 120))
        .with_line_width(1.5)
        .expect("node line width should be valid");
    view.add_node(ViewNode::new(
        node_id("capability"),
        capability.clone(),
        bounds(100.0, 80.0),
        2,
        NodePresentation::default()
            .with_rectangle_notation(true)
            .with_is_composite(true)
            .with_style_overrides(node_style),
    ))
    .expect("capability occurrence should be accepted");
    view.add_node(node("process", &process, 100.0, 320.0))
        .expect("process occurrence should be accepted");
    view.add_node(node("application", &application, 520.0, 320.0))
        .expect("application occurrence should be accepted");
    view.add_connector(connector(
        "operated-by",
        &operated_by,
        "capability",
        "process",
        ConnectorRouting::Orthogonal {
            waypoints: vec![
                Point::new(190.0, 220.0).expect("waypoint should be valid"),
                Point::new(190.0, 280.0).expect("waypoint should be valid"),
            ],
        },
    ))
    .expect("operated-by occurrence should be accepted");
    let connector_style = ConnectorStyleOverrides::default()
        .with_line_color(Color::rgb(50, 50, 50))
        .with_text_color(Color::rgb(20, 20, 20))
        .with_line_width(2.0)
        .expect("connector line width should be valid");
    view.add_connector(
        ViewConnector::new(
            connector_id("supports"),
            supports,
            node_id("application"),
            node_id("process"),
        )
        .with_direction(ConnectorDirection::DestinationToSource)
        .with_routing(ConnectorRouting::Polyline {
            waypoints: vec![Point::new(430.0, 365.0).expect("waypoint should be valid")],
        })
        .with_z_index(1)
        .with_presentation(
            ConnectorPresentation::default()
                .with_source_label_visible(false)
                .with_style_overrides(connector_style),
        ),
    )
    .expect("supports occurrence should be accepted");
    view.validate(&resolver)
        .expect("complete view should match semantic model");

    let json = serde_json::to_string_pretty(&view).expect("view should serialize to JSON");
    let round_trip: View = serde_json::from_str(&json).expect("serialized view should deserialize");

    assert_eq!(round_trip, view);
    assert_eq!(
        serde_json::to_string_pretty(&round_trip).expect("round-tripped view should serialize"),
        json
    );
    assert_eq!(round_trip.id(), &view_id("customer-management"));
    assert_eq!(
        round_trip.connectors_for_node(&node_id("process")).count(),
        2
    );
    assert!(matches!(
        round_trip.connector(&connector_id("operated-by")).map(ViewConnector::routing),
        Some(ConnectorRouting::Orthogonal { waypoints }) if waypoints.len() == 2
    ));
    assert_eq!(
        round_trip
            .connector(&connector_id("supports"))
            .map(ViewConnector::direction),
        Some(ConnectorDirection::DestinationToSource)
    );
    let capability_presentation = round_trip
        .node(&node_id("capability"))
        .expect("capability occurrence should survive round trip")
        .presentation();
    assert!(capability_presentation.rectangle_notation());
    assert!(capability_presentation.is_composite());
    round_trip
        .validate(&resolver)
        .expect("round-tripped view should remain valid");
}
