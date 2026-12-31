//! Persistent, renderer-independent graphical views over semantic models (ADR-023; moved from
//! Dafrion's `dafrion-view` with its serialized shape unchanged).
//!
//! A semantic resource owns architectural meaning, and the DAF notation catalogue owns canonical
//! stereotype appearance. A [`View`] owns neither. It stores occurrences of semantic resources,
//! logical geometry, connector routing, and view-specific presentation overrides. The same
//! semantic element can therefore occur zero, one, or many times without being copied.
//!
//! This crate deliberately has no renderer, UI toolkit, importer, RDF backend, or DAF notation
//! dependency. Persistence adapters may serialize the `serde` representation, and application
//! services may validate semantic references through [`SemanticReferenceResolver`].

mod definition;
mod diagram;
mod files;
mod geometry;
mod id;
mod layout;
mod model;
mod presentation;
mod source;
mod store;
mod validation;

pub use geometry::{Bounds, GeometryError, Point, ViewCanvas};
pub use id::{
    ElementId, IdentifierError, RelationshipId, ViewConnectorId, ViewId, ViewNodeId, ViewpointId,
};
pub use model::{
    ConnectorDirection, ConnectorRouting, OccurrenceMetadata, View, ViewConnector, ViewMetadata,
    ViewNode, ViewSource,
};
pub use presentation::{
    Color, ConnectorPresentation, ConnectorStyleOverrides, NodePresentation, StyleOverrides,
};
pub use validation::{
    RelationshipEndpointMismatch, RelationshipEndpoints, SemanticReferenceResolver,
    ViewValidationError,
};

pub use definition::{
    AssertionObject, BindingDirection, BindingSpec, CustomBinding,
    DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramDefinition, DiagramDefinitionError,
    DiagramDefinitionFields, DiagramRequest, DiagramRequestFields, DiagramTypeId, DiagramViewState,
    DiagramViewStateFields, Expansion, ExpansionDirection, MAX_DERIVED_CONTRIBUTORS,
    MAX_DIAGRAM_BINDINGS, MAX_DIAGRAM_INTENT_BYTES, MAX_DIAGRAM_SELECTION, MAX_DIAGRAM_TITLE_BYTES,
    MAX_EXPANSION_DEPTH, MAX_EXPANSION_RELATIONSHIP_TYPES, MAX_VIEW_STATE_ENTRIES, Membership,
    MembershipMode, NativeDiagram, NativeDiagramFields, RoleName, RoleOverride, SourceReference,
    ViewOnlyMark,
};
pub use diagram::{
    Confidence, DIAGRAM_METADATA_SCHEMA_VERSION, DiagramMetadata, DiagramMetadataFields,
    DiagramTypeSelection, DiagramValueError, MAX_DIAGRAM_TOKEN_BYTES, MAX_SNAKE_ID_BYTES,
};
pub use files::{
    FileDiagramStore, FileModelSource, MAX_STORED_FILE_BYTES, read_bounded, write_file_durably,
};
pub use layout::{
    GraphLayoutDirection, GraphLayoutEdge, GraphLayoutError, GraphLayoutNode, GraphLayoutOptions,
    LAYOUT_EDGE_CEILING, LAYOUT_NODE_CEILING, MAX_LAYOUT_ID_BYTES, MAX_LAYOUT_NODE_EXTENT,
    MAX_LAYOUT_SPACING, MIN_LAYOUT_NODE_EXTENT, graph_ranks, layout_box, layout_graph,
    layout_graph_with,
};
pub use source::{
    DIAGRAM_INDEX, DiagramCreateRequest, DiagramMembersAddRequest, DiagramMembersError,
    DiagramMembersRead, DiagramMembersV1, DiagramModelRead, DiagramRead, MemoryModel,
    MemoryModelSource, ModelElementV1, ModelProposalAnswer, ModelProposalRequest, ModelProposalV1,
    ModelRelationshipV1, ModelRule, ModelSearchResult, ModelSource, add_diagram_members, allow_all,
    create_diagram, forget_element, propose_model_change, read_diagram, read_diagram_members,
    read_diagram_model, relationship_id,
};
pub use store::{
    DIAGRAM_WIRE_SCHEMA_VERSION, DiagramPinV1, DiagramStateError, DiagramStateRead,
    DiagramStateUpdateRequest, DiagramStateUpdateResult, DiagramStore, DiagramViewStateV1,
    MemoryDiagramStore, StoreFailure, read_diagram_state, update_diagram_state, version_of,
};
