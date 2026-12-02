use thiserror::Error;

use crate::{ElementId, RelationshipId, ViewConnectorId, ViewNodeId};

/// Authoritative semantic endpoints of one first-class relationship resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipEndpoints {
    /// Semantic source element.
    pub source: ElementId,
    /// Semantic target element.
    pub target: ElementId,
}

/// Backend-neutral semantic lookup required to validate a graphical view.
///
/// Implementations may read RDF, a graph database, or an in-memory model. This contract checks
/// reference integrity only; it does not perform DAF conformance validation.
pub trait SemanticReferenceResolver {
    /// Whether the authoritative semantic model contains this element.
    fn element_exists(&self, element_id: &ElementId) -> bool;

    /// Returns authoritative endpoints when the relationship exists and is resolvable.
    fn relationship_endpoints(
        &self,
        relationship_id: &RelationshipId,
    ) -> Option<RelationshipEndpoints>;
}

/// Detailed evidence for a graphical connector that contradicts semantic endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "view connector {connector_id} endpoints ({actual_source}, {actual_target}) do not match relationship {relationship_id} endpoints ({expected_source}, {expected_target})"
)]
pub struct RelationshipEndpointMismatch {
    /// Invalid graphical connector.
    pub connector_id: ViewConnectorId,
    /// Referenced semantic relationship.
    pub relationship_id: RelationshipId,
    /// Element represented by the source node.
    pub actual_source: ElementId,
    /// Element represented by the target node.
    pub actual_target: ElementId,
    /// Authoritative semantic source.
    pub expected_source: ElementId,
    /// Authoritative semantic target.
    pub expected_target: ElementId,
}

/// A structural or semantic-reference defect in a graphical view.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ViewValidationError {
    /// Two node occurrences share an identity.
    #[error("duplicate view-node identifier: {id}")]
    DuplicateNodeId {
        /// Repeated occurrence identity.
        id: ViewNodeId,
    },
    /// Two connector occurrences share an identity.
    #[error("duplicate view-connector identifier: {id}")]
    DuplicateConnectorId {
        /// Repeated occurrence identity.
        id: ViewConnectorId,
    },
    /// A connector references a missing graphical source occurrence.
    #[error("connector {connector_id} references missing source node {node_id}")]
    SourceNodeNotFound {
        /// Connector containing the broken reference.
        connector_id: ViewConnectorId,
        /// Missing source occurrence.
        node_id: ViewNodeId,
    },
    /// A connector references a missing graphical target occurrence.
    #[error("connector {connector_id} references missing target node {node_id}")]
    TargetNodeNotFound {
        /// Connector containing the broken reference.
        connector_id: ViewConnectorId,
        /// Missing target occurrence.
        node_id: ViewNodeId,
    },
    /// A node references a semantic element absent from the authoritative model.
    #[error("view node {node_id} references missing semantic element {element_id}")]
    ElementNotFound {
        /// Graphical occurrence containing the broken reference.
        node_id: ViewNodeId,
        /// Missing semantic identity.
        element_id: ElementId,
    },
    /// A connector references a missing or endpoint-incomplete semantic relationship.
    #[error(
        "view connector {connector_id} references missing semantic relationship {relationship_id}"
    )]
    RelationshipNotFound {
        /// Graphical occurrence containing the broken reference.
        connector_id: ViewConnectorId,
        /// Missing relationship identity.
        relationship_id: RelationshipId,
    },
    /// Graphical endpoints do not represent the referenced relationship's semantic endpoints.
    #[error(transparent)]
    RelationshipEndpointMismatch(Box<RelationshipEndpointMismatch>),
}
