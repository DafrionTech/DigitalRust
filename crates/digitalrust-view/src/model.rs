use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    Bounds, ConnectorPresentation, ElementId, Point, RelationshipId, SemanticReferenceResolver,
    ViewCanvas, ViewConnectorId, ViewId, ViewNodeId, ViewValidationError, ViewpointId,
};

/// Renderer-neutral routing state for a visible connector occurrence.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConnectorRouting {
    /// The future renderer or layout engine may choose a route.
    #[default]
    Auto,
    /// A direct source-to-target segment.
    Straight,
    /// Axis-aligned routing preserving imported intermediate points.
    Orthogonal {
        /// Ordered intermediate route points.
        waypoints: Vec<Point>,
    },
    /// Arbitrary line segments preserving imported intermediate points.
    Polyline {
        /// Ordered intermediate route points.
        waypoints: Vec<Point>,
    },
    /// A curved route preserving imported control points.
    Bezier {
        /// Ordered curve control points.
        control_points: Vec<Point>,
    },
}

/// Directional endpoint-marker state of one connector occurrence.
///
/// This is view-specific display state. It does not change the authoritative semantic source and
/// target stored in the referenced relationship.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectorDirection {
    /// Mark the semantic source-to-target direction.
    #[default]
    SourceToDestination,
    /// Mark the reverse display direction while retaining semantic endpoint order.
    DestinationToSource,
    /// Mark both endpoint directions.
    BiDirectional,
    /// Preserve an explicitly unspecified source notation state.
    Unspecified,
}

/// One occurrence of a semantic element inside a [`View`].
///
/// It intentionally contains no semantic name, documentation, stereotype, tagged values, or
/// relationships. Those remain authoritative in the semantic model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewNode {
    id: ViewNodeId,
    element_id: ElementId,
    bounds: Bounds,
    z_index: i32,
    presentation: crate::NodePresentation,
    #[serde(default)]
    metadata: OccurrenceMetadata,
}

impl ViewNode {
    /// Creates one graphical occurrence of a semantic element.
    #[must_use]
    pub fn new(
        id: ViewNodeId,
        element_id: ElementId,
        bounds: Bounds,
        z_index: i32,
        presentation: crate::NodePresentation,
    ) -> Self {
        Self {
            id,
            element_id,
            bounds,
            z_index,
            presentation,
            metadata: OccurrenceMetadata::default(),
        }
    }

    /// Occurrence identity, distinct from semantic identity.
    #[must_use]
    pub const fn id(&self) -> &ViewNodeId {
        &self.id
    }

    /// Referenced semantic element identity.
    #[must_use]
    pub const fn element_id(&self) -> &ElementId {
        &self.element_id
    }

    /// Logical occurrence bounds.
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// Diagram-local stacking order.
    #[must_use]
    pub const fn z_index(&self) -> i32 {
        self.z_index
    }

    /// View-specific state and style overrides.
    #[must_use]
    pub const fn presentation(&self) -> &crate::NodePresentation {
        &self.presentation
    }

    /// Generic source-occurrence metadata such as an external DI ID or label bounds.
    #[must_use]
    pub const fn metadata(&self) -> &OccurrenceMetadata {
        &self.metadata
    }

    /// Replaces generic occurrence metadata.
    #[must_use]
    pub fn with_metadata(mut self, metadata: OccurrenceMetadata) -> Self {
        self.metadata = metadata;
        self
    }
}

/// One visible occurrence of a first-class semantic relationship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewConnector {
    id: ViewConnectorId,
    relationship_id: RelationshipId,
    source_node: ViewNodeId,
    target_node: ViewNodeId,
    direction: ConnectorDirection,
    routing: ConnectorRouting,
    z_index: i32,
    presentation: ConnectorPresentation,
    #[serde(default)]
    metadata: OccurrenceMetadata,
}

impl ViewConnector {
    /// Creates one graphical occurrence with default display state.
    #[must_use]
    pub fn new(
        id: ViewConnectorId,
        relationship_id: RelationshipId,
        source_node: ViewNodeId,
        target_node: ViewNodeId,
    ) -> Self {
        Self {
            id,
            relationship_id,
            source_node,
            target_node,
            direction: ConnectorDirection::default(),
            routing: ConnectorRouting::default(),
            z_index: 0,
            presentation: ConnectorPresentation::default(),
            metadata: OccurrenceMetadata::default(),
        }
    }

    /// Sets view-specific endpoint-marker direction.
    #[must_use]
    pub fn with_direction(mut self, direction: ConnectorDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Sets renderer-neutral routing state.
    #[must_use]
    pub fn with_routing(mut self, routing: ConnectorRouting) -> Self {
        self.routing = routing;
        self
    }

    /// Sets diagram-local stacking order.
    #[must_use]
    pub const fn with_z_index(mut self, z_index: i32) -> Self {
        self.z_index = z_index;
        self
    }

    /// Sets view-specific label state and style overrides.
    #[must_use]
    pub fn with_presentation(mut self, presentation: ConnectorPresentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// Connector occurrence identity.
    #[must_use]
    pub const fn id(&self) -> &ViewConnectorId {
        &self.id
    }

    /// Referenced semantic relationship identity.
    #[must_use]
    pub const fn relationship_id(&self) -> &RelationshipId {
        &self.relationship_id
    }

    /// Graphical source occurrence.
    #[must_use]
    pub const fn source_node(&self) -> &ViewNodeId {
        &self.source_node
    }

    /// Graphical target occurrence.
    #[must_use]
    pub const fn target_node(&self) -> &ViewNodeId {
        &self.target_node
    }

    /// View-specific endpoint-marker direction.
    #[must_use]
    pub const fn direction(&self) -> ConnectorDirection {
        self.direction
    }

    /// Preserved renderer-neutral route.
    #[must_use]
    pub const fn routing(&self) -> &ConnectorRouting {
        &self.routing
    }

    /// Diagram-local stacking order.
    #[must_use]
    pub const fn z_index(&self) -> i32 {
        self.z_index
    }

    /// View-specific label state and style overrides.
    #[must_use]
    pub const fn presentation(&self) -> &ConnectorPresentation {
        &self.presentation
    }

    /// Generic source-occurrence metadata such as an external DI ID or label bounds.
    #[must_use]
    pub const fn metadata(&self) -> &OccurrenceMetadata {
        &self.metadata
    }

    /// Replaces generic occurrence metadata.
    #[must_use]
    pub fn with_metadata(mut self, metadata: OccurrenceMetadata) -> Self {
        self.metadata = metadata;
        self
    }
}

/// Importer-neutral metadata about one graphical occurrence.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OccurrenceMetadata {
    /// Identity assigned by the source notation or modeling system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// Optional source-provided label bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_bounds: Option<Bounds>,
    /// Additional bounded, scalar occurrence metadata.
    #[serde(default)]
    pub attributes: std::collections::BTreeMap<String, String>,
}

/// Provenance of a persisted view without importer-specific fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ViewSource {
    /// Created natively in Dafrion.
    Native,
    /// Imported from another modeling system.
    Imported {
        /// Stable, human-readable source-system name.
        system: String,
        /// Optional identity assigned by that source system.
        external_id: Option<String>,
    },
}

/// Extensible view-level provenance metadata.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewMetadata {
    /// Optional native/import provenance.
    pub source: Option<ViewSource>,
    /// Present only for natively authored diagrams. Old views remain valid without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<crate::NativeDiagram>,
}

/// A persisted graphical arrangement of semantic model resources.
///
/// `View` is the aggregate root and owns its node and connector occurrences. It never owns or
/// duplicates the semantic elements and relationships referenced by those occurrences. Future
/// annotations can be added alongside `nodes` and `connectors` without using fake element IDs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    id: ViewId,
    name: String,
    description: Option<String>,
    viewpoint: Option<ViewpointId>,
    nodes: Vec<ViewNode>,
    connectors: Vec<ViewConnector>,
    canvas: ViewCanvas,
    metadata: ViewMetadata,
}

#[derive(Deserialize)]
struct SerializedView {
    id: ViewId,
    name: String,
    description: Option<String>,
    viewpoint: Option<ViewpointId>,
    nodes: Vec<ViewNode>,
    connectors: Vec<ViewConnector>,
    canvas: ViewCanvas,
    metadata: SerializedViewMetadata,
}

/// `ViewMetadata` as saved, before the saved diagram shape is resolved against the occurrences.
#[derive(Deserialize)]
struct SerializedViewMetadata {
    source: Option<ViewSource>,
    #[serde(default)]
    diagram: Option<crate::definition::SavedDiagramShape>,
}

impl View {
    /// Creates an empty view with a dynamic, unit-scale canvas.
    #[must_use]
    pub fn new(id: ViewId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            description: None,
            viewpoint: None,
            nodes: Vec::new(),
            connectors: Vec::new(),
            canvas: ViewCanvas::default(),
            metadata: ViewMetadata::default(),
        }
    }

    /// Stable view identity.
    #[must_use]
    pub const fn id(&self) -> &ViewId {
        &self.id
    }

    /// Human-readable view name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Optional view description.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Optional semantic viewpoint identity.
    #[must_use]
    pub const fn viewpoint(&self) -> Option<&ViewpointId> {
        self.viewpoint.as_ref()
    }

    /// Owned node occurrences in deterministic stored order.
    #[must_use]
    pub fn nodes(&self) -> &[ViewNode] {
        &self.nodes
    }

    /// Owned connector occurrences in deterministic stored order.
    #[must_use]
    pub fn connectors(&self) -> &[ViewConnector] {
        &self.connectors
    }

    /// Logical canvas metadata.
    #[must_use]
    pub const fn canvas(&self) -> ViewCanvas {
        self.canvas
    }

    /// View provenance metadata.
    #[must_use]
    pub const fn metadata(&self) -> &ViewMetadata {
        &self.metadata
    }

    /// Replaces the human-readable name.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Replaces the optional description.
    pub fn set_description(&mut self, description: Option<String>) {
        self.description = description;
    }

    /// Replaces the optional semantic viewpoint reference.
    pub fn set_viewpoint(&mut self, viewpoint: Option<ViewpointId>) {
        self.viewpoint = viewpoint;
    }

    /// Replaces logical canvas metadata.
    pub const fn set_canvas(&mut self, canvas: ViewCanvas) {
        self.canvas = canvas;
    }

    /// Replaces view provenance metadata.
    pub fn set_metadata(&mut self, metadata: ViewMetadata) {
        self.metadata = metadata;
    }

    /// Adds a node occurrence, rejecting duplicate occurrence IDs.
    pub fn add_node(&mut self, node: ViewNode) -> Result<(), ViewValidationError> {
        if self.node(node.id()).is_some() {
            return Err(ViewValidationError::DuplicateNodeId {
                id: node.id().clone(),
            });
        }
        self.nodes.push(node);
        Ok(())
    }

    /// Removes a node occurrence and automatically removes every connector attached to it.
    ///
    /// This cascading behavior ensures aggregate operations cannot leave dangling graphical
    /// references. Semantic elements and relationships are never modified.
    pub fn remove_node(&mut self, id: &ViewNodeId) -> Option<ViewNode> {
        let index = self.nodes.iter().position(|node| node.id() == id)?;
        let node = self.nodes.remove(index);
        self.connectors
            .retain(|connector| connector.source_node() != id && connector.target_node() != id);
        Some(node)
    }

    /// Adds a connector occurrence, rejecting duplicate IDs and dangling endpoint references.
    pub fn add_connector(&mut self, connector: ViewConnector) -> Result<(), ViewValidationError> {
        if self.connector(connector.id()).is_some() {
            return Err(ViewValidationError::DuplicateConnectorId {
                id: connector.id().clone(),
            });
        }
        self.require_connector_nodes(&connector)?;
        self.connectors.push(connector);
        Ok(())
    }

    /// Removes a connector occurrence without changing its semantic relationship.
    pub fn remove_connector(&mut self, id: &ViewConnectorId) -> Option<ViewConnector> {
        let index = self
            .connectors
            .iter()
            .position(|connector| connector.id() == id)?;
        Some(self.connectors.remove(index))
    }

    /// Finds a node occurrence by its occurrence identity.
    #[must_use]
    pub fn node(&self, id: &ViewNodeId) -> Option<&ViewNode> {
        self.nodes.iter().find(|node| node.id() == id)
    }

    /// Finds a connector occurrence by its occurrence identity.
    #[must_use]
    pub fn connector(&self, id: &ViewConnectorId) -> Option<&ViewConnector> {
        self.connectors
            .iter()
            .find(|connector| connector.id() == id)
    }

    /// Returns every occurrence of one semantic element, including repeated occurrences.
    pub fn nodes_for_element<'a>(
        &'a self,
        element_id: &'a ElementId,
    ) -> impl Iterator<Item = &'a ViewNode> + 'a {
        self.nodes
            .iter()
            .filter(move |node| node.element_id() == element_id)
    }

    /// Returns every connector attached to a node occurrence.
    pub fn connectors_for_node<'a>(
        &'a self,
        node_id: &'a ViewNodeId,
    ) -> impl Iterator<Item = &'a ViewConnector> + 'a {
        self.connectors.iter().filter(move |connector| {
            connector.source_node() == node_id || connector.target_node() == node_id
        })
    }

    /// Validates occurrence uniqueness and graphical references without consulting semantics.
    pub fn validate_structure(&self) -> Result<(), ViewValidationError> {
        let mut node_ids = BTreeSet::new();
        for node in &self.nodes {
            if !node_ids.insert(node.id()) {
                return Err(ViewValidationError::DuplicateNodeId {
                    id: node.id().clone(),
                });
            }
        }
        let mut connector_ids = BTreeSet::new();
        for connector in &self.connectors {
            if !connector_ids.insert(connector.id()) {
                return Err(ViewValidationError::DuplicateConnectorId {
                    id: connector.id().clone(),
                });
            }
            self.require_connector_nodes(connector)?;
        }
        Ok(())
    }

    /// Validates structure plus authoritative semantic elements and relationship endpoints.
    pub fn validate(
        &self,
        resolver: &impl SemanticReferenceResolver,
    ) -> Result<(), ViewValidationError> {
        self.validate_structure()?;
        for node in &self.nodes {
            if !resolver.element_exists(node.element_id()) {
                return Err(ViewValidationError::ElementNotFound {
                    node_id: node.id().clone(),
                    element_id: node.element_id().clone(),
                });
            }
        }
        for connector in &self.connectors {
            let Some(endpoints) = resolver.relationship_endpoints(connector.relationship_id())
            else {
                return Err(ViewValidationError::RelationshipNotFound {
                    connector_id: connector.id().clone(),
                    relationship_id: connector.relationship_id().clone(),
                });
            };
            let source = self
                .node(connector.source_node())
                .expect("structure validation guarantees source node");
            let target = self
                .node(connector.target_node())
                .expect("structure validation guarantees target node");
            if source.element_id() != &endpoints.source || target.element_id() != &endpoints.target
            {
                return Err(ViewValidationError::RelationshipEndpointMismatch(Box::new(
                    crate::RelationshipEndpointMismatch {
                        connector_id: connector.id().clone(),
                        relationship_id: connector.relationship_id().clone(),
                        actual_source: source.element_id().clone(),
                        actual_target: target.element_id().clone(),
                        expected_source: endpoints.source,
                        expected_target: endpoints.target,
                    },
                )));
            }
        }
        Ok(())
    }

    fn require_connector_nodes(
        &self,
        connector: &ViewConnector,
    ) -> Result<(), ViewValidationError> {
        if self.node(connector.source_node()).is_none() {
            return Err(ViewValidationError::SourceNodeNotFound {
                connector_id: connector.id().clone(),
                node_id: connector.source_node().clone(),
            });
        }
        if self.node(connector.target_node()).is_none() {
            return Err(ViewValidationError::TargetNodeNotFound {
                connector_id: connector.id().clone(),
                node_id: connector.target_node().clone(),
            });
        }
        Ok(())
    }

    fn from_serialized(
        serialized: SerializedView,
        metadata: ViewMetadata,
    ) -> Result<Self, ViewValidationError> {
        let view = Self {
            id: serialized.id,
            name: serialized.name,
            description: serialized.description,
            viewpoint: serialized.viewpoint,
            nodes: serialized.nodes,
            connectors: serialized.connectors,
            canvas: serialized.canvas,
            metadata,
        };
        view.validate_structure()?;
        Ok(view)
    }
}

impl<'de> Deserialize<'de> for View {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let mut serialized = SerializedView::deserialize(deserializer)?;
        // The saved diagram shape is resolved against the occurrences so a pre-envelope record
        // can be migrated from them; see `NativeDiagram` for the saved-format policy.
        let source = serialized.metadata.source.take();
        let diagram = serialized
            .metadata
            .diagram
            .take()
            .map(|shape| shape.into_native(&serialized.nodes, &serialized.connectors))
            .transpose()
            .map_err(serde::de::Error::custom)?;
        Self::from_serialized(serialized, ViewMetadata { source, diagram })
            .map_err(serde::de::Error::custom)
    }
}
