//! Renderer-independent diagram requests, saved definitions, view-owned state, and source
//! references.
//!
//! A [`DiagramDefinition`] says *what* to draw: the saved type, membership selector, role
//! overrides and layout parameters. It never stores semantic facts. [`DiagramViewState`] holds
//! only view-owned adjustments. A [`SourceReference`] states which model fact a painted mark
//! represents, or that the mark is view-only. Every type validates in its constructor, and
//! deserialization runs the same constructor.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter};

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::diagram::{validate_snake_id, validate_token};
use crate::{
    DiagramMetadata, DiagramMetadataFields, DiagramTypeSelection, DiagramValueError, ElementId,
    GraphLayoutError, GraphLayoutOptions, LAYOUT_NODE_CEILING, Point, RelationshipId, ViewNodeId,
};

/// The only definition and view-state schema version this crate reads and writes.
pub const DIAGRAM_DEFINITION_SCHEMA_VERSION: u32 = 1;
/// Maximum explicitly selected resources plus relationships in one request or definition.
pub const MAX_DIAGRAM_SELECTION: usize = LAYOUT_NODE_CEILING;
/// Maximum relationship hops of a bounded expansion.
pub const MAX_EXPANSION_DEPTH: u8 = 8;
/// Maximum relationship types named by one expansion.
pub const MAX_EXPANSION_RELATIONSHIP_TYPES: usize = 64;
/// Maximum human-readable title length in bytes.
pub const MAX_DIAGRAM_TITLE_BYTES: usize = 200;
/// Maximum requester intent length in bytes.
pub const MAX_DIAGRAM_INTENT_BYTES: usize = 2000;
/// Maximum contributors to one derived source.
pub const MAX_DERIVED_CONTRIBUTORS: usize = 256;
/// Maximum entries in each view-state collection.
pub const MAX_VIEW_STATE_ENTRIES: usize = LAYOUT_NODE_CEILING;

macro_rules! snake_identifier {
    ($name:ident, $field:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Validates a lowercase `snake_case` identifier.
            pub fn new(value: impl Into<String>) -> Result<Self, DiagramValueError> {
                let value = value.into();
                validate_snake_id($field, &value)?;
                Ok(Self(value))
            }

            /// The validated identifier.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Display for $name {
            fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
            }
        }
    };
}

snake_identifier!(
    DiagramTypeId,
    "diagram_type",
    "Stable catalog type ID, such as `gantt`."
);
snake_identifier!(
    RoleName,
    "role",
    "Role a participant plays in a diagram, such as `lane`."
);

/// A rejected request, definition, view state, or source reference.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum DiagramDefinitionError {
    /// A scalar field failed its format check.
    #[error(transparent)]
    Value(#[from] DiagramValueError),
    /// The saved schema version is not supported by this build.
    #[error("unsupported diagram definition schema version {found}; supported: {supported}")]
    UnsupportedSchemaVersion {
        /// Version found in the input.
        found: u32,
        /// Version this build supports.
        supported: u32,
    },
    /// Nothing was selected.
    #[error("a diagram must select at least one resource or relationship")]
    EmptySelection,
    /// A collection exceeds its bound.
    #[error("diagram field `{field}` has {count} entries; the limit is {limit}")]
    TooMany {
        /// Invalid field name.
        field: &'static str,
        /// Supplied count.
        count: usize,
        /// Accepted maximum.
        limit: usize,
    },
    /// A collection repeats one value.
    #[error("diagram field `{field}` repeats `{value}`")]
    Duplicate {
        /// Invalid field name.
        field: &'static str,
        /// Repeated value.
        value: String,
    },
    /// A resource is both selected and excluded.
    #[error("resource `{element}` is both selected and excluded")]
    SelectedAndExcluded {
        /// Contradictory resource.
        element: String,
    },
    /// A value is not an absolute IRI.
    #[error("diagram field `{field}` value `{value}` is not an absolute IRI")]
    InvalidIri {
        /// Invalid field name.
        field: &'static str,
        /// Rejected value.
        value: String,
    },
    /// A number is outside its accepted range.
    #[error("diagram field `{field}` = {value} must be within {minimum}..={maximum}")]
    OutOfRange {
        /// Invalid field name.
        field: &'static str,
        /// Rejected value.
        value: usize,
        /// Smallest accepted value.
        minimum: usize,
        /// Largest accepted value.
        maximum: usize,
    },
    /// The saved layout parameters are invalid.
    #[error("invalid diagram layout options: {0}")]
    Layout(#[from] GraphLayoutError),
    /// A derived source lists another derived or a view-only contributor.
    #[error("derived source contributors must be model facts, not derived or view-only marks")]
    NestedDerivation,
    /// The envelope's provenance and definition disagree.
    #[error("saved diagram {field} differs between provenance and definition")]
    InconsistentEnvelope {
        /// Field that differs.
        field: &'static str,
    },
    /// A historical definition lacks a retained snapshot token.
    #[error("historical membership requires a retained snapshot token")]
    MissingSnapshot,
    /// A live or fixed definition names a snapshot it would never read.
    #[error("only historical membership may name a snapshot")]
    UnexpectedSnapshot,
    /// Saved diagram metadata in the pre-envelope format (provenance stored flat, no saved
    /// definition) could not be migrated from the view's persisted occurrences.
    #[error(
        "saved diagram metadata uses the pre-envelope format (provenance without a saved definition) and cannot be migrated: {reason}; the file is unchanged"
    )]
    LegacyNotMigratable {
        /// Why the persisted occurrences cannot stand in for the missing definition.
        reason: String,
    },
    /// Saved diagram metadata is neither the current envelope nor the pre-envelope record.
    #[error(
        "saved diagram metadata is neither the provenance/definition/state envelope nor the pre-envelope provenance record ({detail}); the file is unchanged"
    )]
    UnrecognizedSavedDiagram {
        /// Which fields were found or missing.
        detail: String,
    },
}

fn validate_iri(field: &'static str, value: &str) -> Result<(), DiagramDefinitionError> {
    if value.len() <= 2048 && oxiri::Iri::parse(value).is_ok() {
        Ok(())
    } else {
        Err(DiagramDefinitionError::InvalidIri {
            field,
            value: value.to_owned(),
        })
    }
}

fn validate_title(value: &str) -> Result<(), DiagramDefinitionError> {
    if value.trim().is_empty() {
        return Err(DiagramValueError::Blank { field: "title" }.into());
    }
    if value.len() > MAX_DIAGRAM_TITLE_BYTES {
        return Err(DiagramValueError::TooLong {
            field: "title",
            length: value.len(),
            limit: MAX_DIAGRAM_TITLE_BYTES,
        }
        .into());
    }
    if value.chars().any(char::is_control) {
        return Err(DiagramValueError::Malformed { field: "title" }.into());
    }
    Ok(())
}

fn bounded<T>(
    field: &'static str,
    items: &[T],
    limit: usize,
) -> Result<(), DiagramDefinitionError> {
    if items.len() > limit {
        return Err(DiagramDefinitionError::TooMany {
            field,
            count: items.len(),
            limit,
        });
    }
    Ok(())
}

fn unique<'a, T: AsRef<str> + 'a>(
    field: &'static str,
    items: impl IntoIterator<Item = &'a T>,
) -> Result<BTreeSet<&'a str>, DiagramDefinitionError> {
    let mut seen = BTreeSet::new();
    for item in items {
        if !seen.insert(item.as_ref()) {
            return Err(DiagramDefinitionError::Duplicate {
                field,
                value: item.as_ref().to_owned(),
            });
        }
    }
    Ok(seen)
}

/// Which relationship endpoints a bounded expansion follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpansionDirection {
    /// Follow relationships whose source is already a member.
    Outgoing,
    /// Follow relationships whose target is already a member.
    Incoming,
    /// Follow both.
    Both,
}

/// A bounded relationship expansion from the selected roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expansion {
    /// Relationship type IRIs to follow; empty follows every type.
    pub relationship_types: Vec<String>,
    /// Endpoint direction.
    pub direction: ExpansionDirection,
    /// Hops from a root, `1..=MAX_EXPANSION_DEPTH`.
    pub max_depth: u8,
    /// Maximum members after expansion, `1..=MAX_DIAGRAM_SELECTION`. Exceeding it is an explicit
    /// partial result, never a silent truncation.
    pub max_members: usize,
}

impl Expansion {
    fn validate(&self) -> Result<(), DiagramDefinitionError> {
        bounded(
            "expansion.relationship_types",
            &self.relationship_types,
            MAX_EXPANSION_RELATIONSHIP_TYPES,
        )?;
        unique("expansion.relationship_types", &self.relationship_types)?;
        for value in &self.relationship_types {
            validate_iri("expansion.relationship_types", value)?;
        }
        if !(1..=MAX_EXPANSION_DEPTH).contains(&self.max_depth) {
            return Err(DiagramDefinitionError::OutOfRange {
                field: "expansion.max_depth",
                value: usize::from(self.max_depth),
                minimum: 1,
                maximum: usize::from(MAX_EXPANSION_DEPTH),
            });
        }
        if !(1..=MAX_DIAGRAM_SELECTION).contains(&self.max_members) {
            return Err(DiagramDefinitionError::OutOfRange {
                field: "expansion.max_members",
                value: self.max_members,
                minimum: 1,
                maximum: MAX_DIAGRAM_SELECTION,
            });
        }
        Ok(())
    }
}

/// Unvalidated input accepted by [`DiagramRequest::new`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramRequestFields {
    /// Include independently owned, read-only External resources.
    #[serde(default)]
    pub include_external: bool,
    /// Final request identity, scoped by the originating session.
    pub request_id: String,
    /// Twin the request reads from.
    pub twin_id: String,
    /// Originating session, when the request came from an interactive client.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Explicitly selected resources, in the requester's order.
    #[serde(default)]
    pub resources: Vec<ElementId>,
    /// Explicitly selected first-class relationships.
    #[serde(default)]
    pub relationships: Vec<RelationshipId>,
    /// The type or alias the requester named. `None` means the type must be chosen.
    #[serde(default)]
    pub requested_type: Option<String>,
    /// Requested variant of the type.
    #[serde(default)]
    pub variant: Option<String>,
    /// Human-readable title for the saved view.
    pub title: String,
    /// What the requester wants the diagram to show, as given; used only to choose a missing
    /// type, never as model facts.
    #[serde(default)]
    pub intent: Option<String>,
    /// Optional bounded expansion from the selected resources.
    #[serde(default)]
    pub expansion: Option<Expansion>,
    /// Whether an external provider may be asked to choose a missing type.
    #[serde(default)]
    pub allow_external_inference: bool,
}

/// A validated request to create one diagram. Resolution happens later against one snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagramRequest {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    include_external: bool,
    request_id: String,
    twin_id: String,
    session_id: Option<String>,
    resources: Vec<ElementId>,
    relationships: Vec<RelationshipId>,
    requested_type: Option<String>,
    variant: Option<String>,
    title: String,
    intent: Option<String>,
    expansion: Option<Expansion>,
    allow_external_inference: bool,
}

impl DiagramRequest {
    /// Whether this drawing reads Accepted plus read-only External facts.
    #[must_use]
    pub const fn include_external(&self) -> bool {
        self.include_external
    }

    /// Validates identities, bounds, uniqueness and the selection before acceptance.
    pub fn new(fields: DiagramRequestFields) -> Result<Self, DiagramDefinitionError> {
        validate_token("request_id", &fields.request_id)?;
        validate_token("twin_id", &fields.twin_id)?;
        if let Some(session) = &fields.session_id {
            validate_token("session_id", session)?;
        }
        if let Some(requested) = &fields.requested_type {
            validate_token("requested_type", requested)?;
        }
        if let Some(variant) = &fields.variant {
            validate_snake_id("variant", variant)?;
        }
        validate_title(&fields.title)?;
        if let Some(intent) = &fields.intent {
            if intent.trim().is_empty() {
                return Err(DiagramValueError::Blank { field: "intent" }.into());
            }
            if intent.len() > MAX_DIAGRAM_INTENT_BYTES {
                return Err(DiagramValueError::TooLong {
                    field: "intent",
                    length: intent.len(),
                    limit: MAX_DIAGRAM_INTENT_BYTES,
                }
                .into());
            }
            if intent.chars().any(|c| c.is_control() && c != '\n') {
                return Err(DiagramValueError::Malformed { field: "intent" }.into());
            }
        }
        validate_selection(&fields.resources, &fields.relationships)?;
        if let Some(expansion) = &fields.expansion {
            expansion.validate()?;
        }
        Ok(Self {
            include_external: fields.include_external,
            request_id: fields.request_id,
            twin_id: fields.twin_id,
            session_id: fields.session_id,
            resources: fields.resources,
            relationships: fields.relationships,
            requested_type: fields.requested_type,
            variant: fields.variant,
            title: fields.title,
            intent: fields.intent,
            expansion: fields.expansion,
            allow_external_inference: fields.allow_external_inference,
        })
    }

    /// Request identity.
    #[must_use]
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// Twin identity.
    #[must_use]
    pub fn twin_id(&self) -> &str {
        &self.twin_id
    }

    /// Originating session.
    #[must_use]
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// Selected resources in requester order.
    #[must_use]
    pub fn resources(&self) -> &[ElementId] {
        &self.resources
    }

    /// Selected relationships in requester order.
    #[must_use]
    pub fn relationships(&self) -> &[RelationshipId] {
        &self.relationships
    }

    /// The named type or alias, if any. A catalog resolves it; it is never silently replaced.
    #[must_use]
    pub fn requested_type(&self) -> Option<&str> {
        self.requested_type.as_deref()
    }

    /// Requested variant.
    #[must_use]
    pub fn variant(&self) -> Option<&str> {
        self.variant.as_deref()
    }

    /// Requested title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Requester intent, used only to choose a missing type.
    #[must_use]
    pub fn intent(&self) -> Option<&str> {
        self.intent.as_deref()
    }

    /// Requested expansion.
    #[must_use]
    pub const fn expansion(&self) -> Option<&Expansion> {
        self.expansion.as_ref()
    }

    /// Whether an external provider may choose a missing type.
    #[must_use]
    pub const fn allow_external_inference(&self) -> bool {
        self.allow_external_inference
    }
}

impl<'de> Deserialize<'de> for DiagramRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(DiagramRequestFields::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

fn validate_selection(
    resources: &[ElementId],
    relationships: &[RelationshipId],
) -> Result<(), DiagramDefinitionError> {
    if resources.is_empty() && relationships.is_empty() {
        return Err(DiagramDefinitionError::EmptySelection);
    }
    let count = resources.len() + relationships.len();
    if count > MAX_DIAGRAM_SELECTION {
        return Err(DiagramDefinitionError::TooMany {
            field: "selection",
            count,
            limit: MAX_DIAGRAM_SELECTION,
        });
    }
    unique("resources", resources)?;
    unique("relationships", relationships)?;
    Ok(())
}

/// How saved membership is refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipMode {
    /// Rerun the selector on every refresh.
    Live,
    /// Keep the resolved members; read their current values.
    Fixed,
    /// Read-only view over the retained, authorized snapshot named by `Membership::snapshot`.
    Historical,
}

/// Saved membership selector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Membership {
    /// Refresh policy.
    pub mode: MembershipMode,
    /// Retained snapshot token; required for, and only allowed with, historical mode. A revision
    /// string alone does not provide replay storage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    /// Selected resources, in stable selection order.
    pub resources: Vec<ElementId>,
    /// Selected first-class relationships.
    #[serde(default)]
    pub relationships: Vec<RelationshipId>,
    /// Resources deliberately excluded from expansion results.
    #[serde(default)]
    pub exclusions: Vec<ElementId>,
    /// Bounded expansion from the selected resources.
    #[serde(default)]
    pub expansion: Option<Expansion>,
}

impl Membership {
    fn validate(&self) -> Result<(), DiagramDefinitionError> {
        match (self.mode, &self.snapshot) {
            (MembershipMode::Historical, Some(snapshot)) => {
                validate_token("membership.snapshot", snapshot)?;
            }
            (MembershipMode::Historical, None) => {
                return Err(DiagramDefinitionError::MissingSnapshot);
            }
            (MembershipMode::Live | MembershipMode::Fixed, Some(_)) => {
                return Err(DiagramDefinitionError::UnexpectedSnapshot);
            }
            (MembershipMode::Live | MembershipMode::Fixed, None) => {}
        }
        validate_selection(&self.resources, &self.relationships)?;
        bounded(
            "membership.exclusions",
            &self.exclusions,
            MAX_DIAGRAM_SELECTION,
        )?;
        let selected = unique("membership.resources", &self.resources)?;
        for excluded in unique("membership.exclusions", &self.exclusions)? {
            if selected.contains(excluded) {
                return Err(DiagramDefinitionError::SelectedAndExcluded {
                    element: excluded.to_owned(),
                });
            }
        }
        if let Some(expansion) = &self.expansion {
            expansion.validate()?;
        }
        Ok(())
    }
}

/// Maximum declared type parameters.
pub const MAX_DIAGRAM_PARAMETERS: usize = 32;
/// Maximum length of one parameter value in bytes.
pub const MAX_DIAGRAM_PARAMETER_BYTES: usize = 256;

/// Maximum definition-level role bindings.
pub const MAX_DIAGRAM_BINDINGS: usize = 128;

/// Endpoint followed by a relationship binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingDirection {
    /// The participant is the relationship source.
    Outgoing,
    /// The participant is the relationship target.
    Incoming,
}

/// How a role is filled for matching participants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BindingSpec {
    /// The participant itself plays the role.
    Resource {},
    /// A property of the participant supplies the role value.
    Property {
        /// Property IRI.
        predicate: String,
    },
    /// Resources related through a first-class relationship type fill the role.
    Relationship {
        /// Relationship type IRI.
        relationship_type: String,
        /// Endpoint direction.
        direction: BindingDirection,
    },
}

/// A definition-level role binding. It takes precedence over pack presets and is validated
/// against the installed metamodel before the definition is saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomBinding {
    /// Role filled.
    pub role: RoleName,
    /// Exact class IRIs the binding applies to.
    pub class_iris: Vec<String>,
    /// How the role is filled.
    pub binding: BindingSpec,
}

impl CustomBinding {
    fn validate(&self) -> Result<(), DiagramDefinitionError> {
        if self.class_iris.is_empty() {
            return Err(DiagramDefinitionError::OutOfRange {
                field: "bindings.class_iris",
                value: 0,
                minimum: 1,
                maximum: 32,
            });
        }
        bounded("bindings.class_iris", &self.class_iris, 32)?;
        unique("bindings.class_iris", &self.class_iris)?;
        for class in &self.class_iris {
            validate_iri("bindings.class_iris", class)?;
        }
        match &self.binding {
            BindingSpec::Resource {} => Ok(()),
            BindingSpec::Property { predicate } => validate_iri("bindings.predicate", predicate),
            BindingSpec::Relationship {
                relationship_type, ..
            } => validate_iri("bindings.relationship_type", relationship_type),
        }
    }
}

/// Assigns a role to every occurrence of one resource, overriding presets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleOverride {
    /// Resource receiving the role.
    pub element: ElementId,
    /// Assigned role.
    pub role: RoleName,
}

/// Unvalidated input accepted by [`DiagramDefinition::new`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramDefinitionFields {
    /// Include independently owned, read-only External resources.
    #[serde(default)]
    pub include_external: bool,
    /// Must equal [`DIAGRAM_DEFINITION_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Saved catalog type. Refresh and reopen never repeat type selection.
    pub diagram_type: DiagramTypeId,
    /// Saved variant of the type.
    #[serde(default)]
    pub variant: Option<String>,
    /// Decision provenance for the type.
    pub selection: DiagramTypeSelection,
    /// Saved membership selector.
    pub membership: Membership,
    /// Pack-qualified role preset, such as `daf:gantt`.
    #[serde(default)]
    pub preset: Option<String>,
    /// Explicit per-resource role assignments.
    #[serde(default)]
    pub role_overrides: Vec<RoleOverride>,
    /// Role whose participants group the others, for example lanes.
    #[serde(default)]
    pub group_by: Option<RoleName>,
    /// Role whose values order participants.
    #[serde(default)]
    pub order_by: Option<RoleName>,
    /// Placement parameters used for graph strategies.
    #[serde(default)]
    pub layout: GraphLayoutOptions,
    /// Definition-level role bindings, applied above the pack preset.
    #[serde(default)]
    pub bindings: Vec<CustomBinding>,
    /// Declared type options, such as `x_threshold`. Strategies reject keys they do not know.
    #[serde(default)]
    pub parameters: BTreeMap<String, String>,
}

/// A validated saved diagram definition. It stores selectors and bindings, never facts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiagramDefinition {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    include_external: bool,
    schema_version: u32,
    diagram_type: DiagramTypeId,
    variant: Option<String>,
    selection: DiagramTypeSelection,
    membership: Membership,
    preset: Option<String>,
    role_overrides: Vec<RoleOverride>,
    group_by: Option<RoleName>,
    order_by: Option<RoleName>,
    layout: GraphLayoutOptions,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bindings: Vec<CustomBinding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    parameters: BTreeMap<String, String>,
}

impl DiagramDefinition {
    /// Whether this drawing reads Accepted plus read-only External facts.
    #[must_use]
    pub const fn include_external(&self) -> bool {
        self.include_external
    }

    /// This definition with `membership` instead, validated as [`DiagramDefinition::new`]
    /// validates (DigitalRust: a diagram's members grow and shrink in place, ADR-023 step 9).
    pub fn with_membership(&self, membership: Membership) -> Result<Self, DiagramDefinitionError> {
        Self::new(DiagramDefinitionFields {
            include_external: self.include_external,
            schema_version: self.schema_version,
            diagram_type: self.diagram_type.clone(),
            variant: self.variant.clone(),
            selection: self.selection.clone(),
            membership,
            preset: self.preset.clone(),
            role_overrides: self.role_overrides.clone(),
            group_by: self.group_by.clone(),
            order_by: self.order_by.clone(),
            layout: self.layout,
            bindings: self.bindings.clone(),
            parameters: self.parameters.clone(),
        })
    }

    /// Validates every field before the definition can be saved or rendered.
    pub fn new(fields: DiagramDefinitionFields) -> Result<Self, DiagramDefinitionError> {
        if fields.schema_version != DIAGRAM_DEFINITION_SCHEMA_VERSION {
            return Err(DiagramDefinitionError::UnsupportedSchemaVersion {
                found: fields.schema_version,
                supported: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            });
        }
        if let Some(variant) = &fields.variant {
            validate_snake_id("variant", variant)?;
        }
        if let Some(preset) = &fields.preset {
            validate_token("preset", preset)?;
        }
        fields.membership.validate()?;
        bounded(
            "role_overrides",
            &fields.role_overrides,
            MAX_DIAGRAM_SELECTION,
        )?;
        unique(
            "role_overrides",
            fields.role_overrides.iter().map(|o| &o.element),
        )?;
        fields.layout.validate()?;
        bounded("bindings", &fields.bindings, MAX_DIAGRAM_BINDINGS)?;
        for binding in &fields.bindings {
            binding.validate()?;
        }
        if fields.parameters.len() > MAX_DIAGRAM_PARAMETERS {
            return Err(DiagramDefinitionError::TooMany {
                field: "parameters",
                count: fields.parameters.len(),
                limit: MAX_DIAGRAM_PARAMETERS,
            });
        }
        for (key, value) in &fields.parameters {
            validate_snake_id("parameters", key)?;
            if value.trim().is_empty()
                || value.len() > MAX_DIAGRAM_PARAMETER_BYTES
                || value.chars().any(char::is_control)
            {
                return Err(DiagramValueError::Malformed {
                    field: "parameters",
                }
                .into());
            }
        }
        Ok(Self {
            include_external: fields.include_external,
            schema_version: fields.schema_version,
            diagram_type: fields.diagram_type,
            variant: fields.variant,
            selection: fields.selection,
            membership: fields.membership,
            preset: fields.preset,
            role_overrides: fields.role_overrides,
            group_by: fields.group_by,
            order_by: fields.order_by,
            layout: fields.layout,
            bindings: fields.bindings,
            parameters: fields.parameters,
        })
    }

    /// Declared type options.
    #[must_use]
    pub const fn parameters(&self) -> &BTreeMap<String, String> {
        &self.parameters
    }

    /// Definition-level role bindings.
    #[must_use]
    pub fn bindings(&self) -> &[CustomBinding] {
        &self.bindings
    }

    /// Saved schema version.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Saved type.
    #[must_use]
    pub const fn diagram_type(&self) -> &DiagramTypeId {
        &self.diagram_type
    }

    /// Saved variant.
    #[must_use]
    pub fn variant(&self) -> Option<&str> {
        self.variant.as_deref()
    }

    /// Type decision provenance.
    #[must_use]
    pub const fn selection(&self) -> &DiagramTypeSelection {
        &self.selection
    }

    /// Membership selector.
    #[must_use]
    pub const fn membership(&self) -> &Membership {
        &self.membership
    }

    /// Role preset.
    #[must_use]
    pub fn preset(&self) -> Option<&str> {
        self.preset.as_deref()
    }

    /// Explicit role assignments.
    #[must_use]
    pub fn role_overrides(&self) -> &[RoleOverride] {
        &self.role_overrides
    }

    /// Grouping role.
    #[must_use]
    pub const fn group_by(&self) -> Option<&RoleName> {
        self.group_by.as_ref()
    }

    /// Ordering role.
    #[must_use]
    pub const fn order_by(&self) -> Option<&RoleName> {
        self.order_by.as_ref()
    }

    /// Placement parameters.
    #[must_use]
    pub const fn layout(&self) -> &GraphLayoutOptions {
        &self.layout
    }
}

impl<'de> Deserialize<'de> for DiagramDefinition {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(DiagramDefinitionFields::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

/// Unvalidated input accepted by [`DiagramViewState::new`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramViewStateFields {
    /// Must equal [`DIAGRAM_DEFINITION_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// User-pinned occurrence origins; layout keeps them fixed.
    #[serde(default)]
    pub pins: BTreeMap<ViewNodeId, Point>,
    /// Collapsed group occurrences.
    #[serde(default)]
    pub collapsed: BTreeSet<ViewNodeId>,
    /// Occurrences removed from this view only. Semantic resources are unaffected.
    #[serde(default)]
    pub hidden: BTreeSet<ViewNodeId>,
}

/// Shared, view-owned adjustments. Personal viewport and selection are kept elsewhere.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct DiagramViewState {
    schema_version: u32,
    pins: BTreeMap<ViewNodeId, Point>,
    collapsed: BTreeSet<ViewNodeId>,
    hidden: BTreeSet<ViewNodeId>,
}

impl DiagramViewState {
    /// Validates the schema version and collection bounds.
    pub fn new(fields: DiagramViewStateFields) -> Result<Self, DiagramDefinitionError> {
        if fields.schema_version != DIAGRAM_DEFINITION_SCHEMA_VERSION {
            return Err(DiagramDefinitionError::UnsupportedSchemaVersion {
                found: fields.schema_version,
                supported: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            });
        }
        for (field, count) in [
            ("pins", fields.pins.len()),
            ("collapsed", fields.collapsed.len()),
            ("hidden", fields.hidden.len()),
        ] {
            if count > MAX_VIEW_STATE_ENTRIES {
                return Err(DiagramDefinitionError::TooMany {
                    field,
                    count,
                    limit: MAX_VIEW_STATE_ENTRIES,
                });
            }
        }
        Ok(Self {
            schema_version: fields.schema_version,
            pins: fields.pins,
            collapsed: fields.collapsed,
            hidden: fields.hidden,
        })
    }

    /// Pinned occurrence origins.
    #[must_use]
    pub const fn pins(&self) -> &BTreeMap<ViewNodeId, Point> {
        &self.pins
    }

    /// Collapsed groups.
    #[must_use]
    pub const fn collapsed(&self) -> &BTreeSet<ViewNodeId> {
        &self.collapsed
    }

    /// Hidden occurrences.
    #[must_use]
    pub const fn hidden(&self) -> &BTreeSet<ViewNodeId> {
        &self.hidden
    }
}

impl<'de> Deserialize<'de> for DiagramViewState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(DiagramViewStateFields::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

/// Object of an exact asserted statement.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AssertionObject {
    /// An IRI object.
    Iri {
        /// Object IRI.
        iri: String,
    },
    /// A typed or language-tagged literal, preserved exactly.
    Literal {
        /// Lexical form.
        lexical: String,
        /// Datatype IRI.
        datatype: String,
        /// Language tag, for `rdf:langString`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
}

/// Kind of a mark that represents no model fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewOnlyMark {
    /// Axis, tick or scale.
    Axis,
    /// Legend entry.
    Legend,
    /// Free-standing label.
    Label,
    /// User annotation.
    Annotation,
    /// Gridline or band.
    Grid,
    /// View grouping that is not semantic containment.
    Group,
}

/// What a painted mark represents. Only model-backed variants are inspectable or editable.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceReference {
    /// A semantic resource.
    Resource {
        /// Resource IRI.
        element: ElementId,
    },
    /// A first-class relationship with its authoritative direction.
    Relationship {
        /// Relationship IRI.
        relationship: RelationshipId,
        /// Semantic source.
        source: ElementId,
        /// Semantic target.
        target: ElementId,
    },
    /// One property of a resource; selecting it focuses the owner's field.
    Property {
        /// Resource owning the property.
        owner: ElementId,
        /// Property IRI.
        property: String,
    },
    /// One exact asserted statement, optionally graph-qualified.
    Assertion {
        /// Statement subject.
        subject: ElementId,
        /// Statement predicate.
        predicate: String,
        /// Statement object.
        object: AssertionObject,
        /// Named graph holding the assertion.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        graph: Option<String>,
    },
    /// A computed value; it drills down to its contributors and is never directly writable.
    Derived {
        /// Declared computation, such as `sum` or `date_difference`.
        derivation: String,
        /// Model facts the value was computed from.
        contributors: Vec<SourceReference>,
    },
    /// A mark with no semantic source, such as an axis or legend.
    ViewOnly {
        /// Mark kind.
        mark: ViewOnlyMark,
    },
}

impl SourceReference {
    /// Whether the mark stands for a model fact that can be inspected and, with authorization,
    /// edited through the governed path. Derived values and view-only marks cannot.
    #[must_use]
    pub const fn is_model_fact(&self) -> bool {
        !matches!(self, Self::Derived { .. } | Self::ViewOnly { .. })
    }

    /// Validates IRIs, derivation names and contributor nesting.
    pub fn validate(&self) -> Result<(), DiagramDefinitionError> {
        match self {
            Self::Resource { .. } | Self::Relationship { .. } | Self::ViewOnly { .. } => Ok(()),
            Self::Property { property, .. } => validate_iri("property", property),
            Self::Assertion {
                predicate,
                object,
                graph,
                ..
            } => {
                validate_iri("predicate", predicate)?;
                match object {
                    AssertionObject::Iri { iri } => validate_iri("object", iri)?,
                    AssertionObject::Literal {
                        datatype, language, ..
                    } => {
                        validate_iri("datatype", datatype)?;
                        if let Some(language) = language {
                            validate_token("language", language)?;
                        }
                    }
                }
                graph
                    .as_deref()
                    .map_or(Ok(()), |graph| validate_iri("graph", graph))
            }
            Self::Derived {
                derivation,
                contributors,
            } => {
                validate_snake_id("derivation", derivation)?;
                if contributors.is_empty() {
                    return Err(DiagramDefinitionError::OutOfRange {
                        field: "contributors",
                        value: 0,
                        minimum: 1,
                        maximum: MAX_DERIVED_CONTRIBUTORS,
                    });
                }
                bounded("contributors", contributors, MAX_DERIVED_CONTRIBUTORS)?;
                for contributor in contributors {
                    if !contributor.is_model_fact() {
                        return Err(DiagramDefinitionError::NestedDerivation);
                    }
                    contributor.validate()?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum SerializedSourceReference {
    Resource {
        element: ElementId,
    },
    Relationship {
        relationship: RelationshipId,
        source: ElementId,
        target: ElementId,
    },
    Property {
        owner: ElementId,
        property: String,
    },
    Assertion {
        subject: ElementId,
        predicate: String,
        object: AssertionObject,
        #[serde(default)]
        graph: Option<String>,
    },
    Derived {
        derivation: String,
        contributors: Vec<SourceReference>,
    },
    ViewOnly {
        mark: ViewOnlyMark,
    },
}

impl<'de> Deserialize<'de> for SourceReference {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = match SerializedSourceReference::deserialize(deserializer)? {
            SerializedSourceReference::Resource { element } => Self::Resource { element },
            SerializedSourceReference::Relationship {
                relationship,
                source,
                target,
            } => Self::Relationship {
                relationship,
                source,
                target,
            },
            SerializedSourceReference::Property { owner, property } => {
                Self::Property { owner, property }
            }
            SerializedSourceReference::Assertion {
                subject,
                predicate,
                object,
                graph,
            } => Self::Assertion {
                subject,
                predicate,
                object,
                graph,
            },
            SerializedSourceReference::Derived {
                derivation,
                contributors,
            } => Self::Derived {
                derivation,
                contributors,
            },
            SerializedSourceReference::ViewOnly { mark } => Self::ViewOnly { mark },
        };
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Unvalidated input accepted by [`NativeDiagram::new`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeDiagramFields {
    /// Request and type-selection provenance.
    pub provenance: DiagramMetadata,
    /// What to draw.
    pub definition: DiagramDefinition,
    /// View-owned adjustments.
    #[serde(default = "empty_view_state")]
    pub state: DiagramViewState,
}

fn empty_view_state() -> DiagramViewState {
    DiagramViewState {
        schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
        pins: BTreeMap::new(),
        collapsed: BTreeSet::new(),
        hidden: BTreeSet::new(),
    }
}

impl DiagramViewState {
    /// A state with no adjustments.
    #[must_use]
    pub fn empty() -> Self {
        empty_view_state()
    }
}

/// The saved-diagram aggregate carried by a native [`crate::View`]: provenance, definition and
/// view state travel together in one file, so no sidecar can drift from the view.
///
/// # Saved-format policy
///
/// Only this envelope is written. One earlier development format is still read: the
/// pre-envelope record stored the provenance fields flat under `metadata.diagram` and saved no
/// definition. Reading such a view migrates it in memory with [`NativeDiagram::migrate_legacy`]:
/// the saved occurrences become a fixed membership and their positions become pins, provenance
/// and identity are kept exactly, and [`NativeDiagram::migrated_from_legacy`] reports the
/// origin so callers can disclose it. The source bytes are never rewritten by reading; the next
/// explicit save writes the envelope. A record that cannot be migrated is rejected with
/// [`DiagramDefinitionError::LegacyNotMigratable`] and the file is left as it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NativeDiagram {
    provenance: DiagramMetadata,
    definition: DiagramDefinition,
    state: DiagramViewState,
    /// Set when this value was read from the pre-envelope format. Never serialized: once the
    /// envelope is written the view is in the current format.
    #[serde(skip)]
    legacy_origin: bool,
}

impl NativeDiagram {
    /// Checks that provenance and definition name the same type and selection method.
    pub fn new(fields: NativeDiagramFields) -> Result<Self, DiagramDefinitionError> {
        if fields.provenance.diagram_type() != fields.definition.diagram_type() {
            return Err(DiagramDefinitionError::InconsistentEnvelope {
                field: "diagram_type",
            });
        }
        if fields.provenance.type_selection() != fields.definition.selection() {
            return Err(DiagramDefinitionError::InconsistentEnvelope {
                field: "type_selection",
            });
        }
        Ok(Self {
            provenance: fields.provenance,
            definition: fields.definition,
            state: fields.state,
            legacy_origin: false,
        })
    }

    /// Reconstructs the envelope for a view saved in the pre-envelope format, which recorded
    /// provenance but no definition.
    ///
    /// Nothing is invented: the definition's membership is the saved occurrences themselves
    /// (fixed, so refresh reads their current values and never re-expands), the saved type and
    /// selection method come from `provenance`, every other setting is the documented default,
    /// and each occurrence's saved origin becomes a pin. A view without occurrences has nothing to
    /// stand in for the definition and is rejected.
    pub fn migrate_legacy(
        provenance: DiagramMetadata,
        nodes: &[crate::ViewNode],
        connectors: &[crate::ViewConnector],
    ) -> Result<Self, DiagramDefinitionError> {
        let not_migratable =
            |reason: String| DiagramDefinitionError::LegacyNotMigratable { reason };
        if nodes.is_empty() {
            return Err(not_migratable(
                "the view has no saved occurrences to recover the membership from".to_owned(),
            ));
        }
        let mut resources: Vec<ElementId> = Vec::new();
        for node in nodes {
            if !resources.contains(node.element_id()) {
                resources.push(node.element_id().clone());
            }
        }
        let mut relationships: Vec<RelationshipId> = Vec::new();
        for connector in connectors {
            if !relationships.contains(connector.relationship_id()) {
                relationships.push(connector.relationship_id().clone());
            }
        }
        let definition = DiagramDefinition::new(DiagramDefinitionFields {
            include_external: false,
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            diagram_type: provenance.diagram_type().clone(),
            variant: None,
            selection: provenance.type_selection().clone(),
            membership: Membership {
                mode: MembershipMode::Fixed,
                snapshot: None,
                resources,
                relationships,
                exclusions: Vec::new(),
                expansion: None,
            },
            preset: None,
            role_overrides: Vec::new(),
            group_by: None,
            order_by: None,
            layout: GraphLayoutOptions::default(),
            bindings: Vec::new(),
            parameters: BTreeMap::new(),
        })
        .map_err(|error| not_migratable(error.to_string()))?;
        let mut pins = BTreeMap::new();
        for node in nodes {
            let origin = Point::new(node.bounds().x(), node.bounds().y())
                .map_err(|error| not_migratable(error.to_string()))?;
            pins.insert(node.id().clone(), origin);
        }
        let state = DiagramViewState::new(DiagramViewStateFields {
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            pins,
            collapsed: BTreeSet::new(),
            hidden: BTreeSet::new(),
        })
        .map_err(|error| not_migratable(error.to_string()))?;
        let mut migrated = Self::new(NativeDiagramFields {
            provenance,
            definition,
            state,
        })?;
        migrated.legacy_origin = true;
        Ok(migrated)
    }

    /// Whether this value was read from the pre-envelope saved format and migrated in memory.
    #[must_use]
    pub const fn migrated_from_legacy(&self) -> bool {
        self.legacy_origin
    }

    /// Request and type-selection provenance.
    #[must_use]
    pub const fn provenance(&self) -> &DiagramMetadata {
        &self.provenance
    }

    /// What to draw.
    #[must_use]
    pub const fn definition(&self) -> &DiagramDefinition {
        &self.definition
    }

    /// View-owned adjustments.
    #[must_use]
    pub const fn state(&self) -> &DiagramViewState {
        &self.state
    }

    /// Replaces the view-owned adjustments; provenance and definition are unchanged.
    #[must_use]
    pub fn with_state(mut self, state: DiagramViewState) -> Self {
        self.state = state;
        self
    }
}

impl<'de> Deserialize<'de> for NativeDiagram {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(NativeDiagramFields::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// The union of the two saved shapes of `metadata.diagram`, read before deciding which one a
/// file uses. The envelope fields and the flat pre-envelope provenance fields never overlap, so
/// the shape is unambiguous; anything else is rejected with the fields that were found.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedDiagramShape {
    provenance: Option<DiagramMetadata>,
    definition: Option<DiagramDefinition>,
    state: Option<DiagramViewState>,
    schema_version: Option<u32>,
    request_id: Option<String>,
    request_digest: Option<String>,
    twin_id: Option<String>,
    diagram_type: Option<DiagramTypeId>,
    renderer_version: Option<String>,
    source_revision: Option<String>,
    type_selection: Option<DiagramTypeSelection>,
}

/// Names of the fields whose presence flag equals `present`.
fn field_names(fields: &[(&'static str, bool)], present: bool) -> Vec<&'static str> {
    fields
        .iter()
        .filter(|(_, p)| *p == present)
        .map(|(n, _)| *n)
        .collect()
}

impl SavedDiagramShape {
    /// Resolves the saved shape into the envelope, migrating the pre-envelope record from the
    /// view's persisted occurrences.
    pub(crate) fn into_native(
        self,
        nodes: &[crate::ViewNode],
        connectors: &[crate::ViewConnector],
    ) -> Result<NativeDiagram, DiagramDefinitionError> {
        let envelope_fields = [
            ("provenance", self.provenance.is_some()),
            ("definition", self.definition.is_some()),
            ("state", self.state.is_some()),
        ];
        let legacy_fields = [
            ("schema_version", self.schema_version.is_some()),
            ("request_id", self.request_id.is_some()),
            ("request_digest", self.request_digest.is_some()),
            ("twin_id", self.twin_id.is_some()),
            ("diagram_type", self.diagram_type.is_some()),
            ("renderer_version", self.renderer_version.is_some()),
            ("source_revision", self.source_revision.is_some()),
            ("type_selection", self.type_selection.is_some()),
        ];
        let envelope = field_names(&envelope_fields, true);
        let legacy = field_names(&legacy_fields, true);
        match (envelope.is_empty(), legacy.is_empty()) {
            (false, true) => {
                let (Some(provenance), Some(definition)) = (self.provenance, self.definition)
                else {
                    return Err(DiagramDefinitionError::UnrecognizedSavedDiagram {
                        detail: format!(
                            "envelope is missing {}",
                            field_names(&envelope_fields[..2], false).join(", ")
                        ),
                    });
                };
                NativeDiagram::new(NativeDiagramFields {
                    provenance,
                    definition,
                    state: self.state.unwrap_or_else(empty_view_state),
                })
            }
            (true, false) => {
                let absent = field_names(&legacy_fields, false);
                if !absent.is_empty() {
                    return Err(DiagramDefinitionError::UnrecognizedSavedDiagram {
                        detail: format!("pre-envelope provenance is missing {}", absent.join(", ")),
                    });
                }
                let fields = DiagramMetadataFields {
                    schema_version: self.schema_version.unwrap_or_default(),
                    request_id: self.request_id.unwrap_or_default(),
                    request_digest: self.request_digest.unwrap_or_default(),
                    twin_id: self.twin_id.unwrap_or_default(),
                    diagram_type: self.diagram_type.ok_or(
                        DiagramDefinitionError::UnrecognizedSavedDiagram {
                            detail: "pre-envelope provenance is missing diagram_type".to_owned(),
                        },
                    )?,
                    renderer_version: self.renderer_version.unwrap_or_default(),
                    source_revision: self.source_revision.unwrap_or_default(),
                    type_selection: self.type_selection.ok_or(
                        DiagramDefinitionError::UnrecognizedSavedDiagram {
                            detail: "pre-envelope provenance is missing type_selection".to_owned(),
                        },
                    )?,
                };
                let provenance = DiagramMetadata::new(fields)?;
                NativeDiagram::migrate_legacy(provenance, nodes, connectors)
            }
            (false, false) => Err(DiagramDefinitionError::UnrecognizedSavedDiagram {
                detail: format!(
                    "envelope fields {} are mixed with pre-envelope fields {}",
                    envelope.join(", "),
                    legacy.join(", ")
                ),
            }),
            (true, true) => Err(DiagramDefinitionError::UnrecognizedSavedDiagram {
                detail: "no recognized field".to_owned(),
            }),
        }
    }
}
