//! ADR-023 step 8: what a diagram links to. A consumer-owned [`ModelSource`] serves the model
//! elements and relationships a diagram's drawn items refer to, finds existing ones to add, and
//! answers model proposals; the host decides every model change. Next to the view state, a
//! diagram's membership (the elements it draws) is saved as its own versioned document and
//! grown with [`add_diagram_members`], in Dafrion's `addDiagramMembers` shape.
//! [`read_diagram_model`] returns the members' elements and the relationships among them: model
//! facts only, which the client lays out itself.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::id::{ElementId, RelationshipId, ViewId};
use crate::store::{DIAGRAM_WIRE_SCHEMA_VERSION, DiagramStore, StoreFailure, version_of};
use crate::{
    CustomBinding, DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramDefinition, DiagramDefinitionFields,
    DiagramTypeId, DiagramTypeSelection, GraphLayoutOptions, Membership, MembershipMode,
};

/// One model element, as a diagram reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelElementV1 {
    /// Element IRI.
    pub iri: String,
    /// Its type, as an IRI (for example `https://freetakteam.github.io/DAF/model#dController`).
    pub kind: String,
    /// Its label.
    pub label: String,
    /// Further properties by property IRI or short name, as text.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
}

/// One first-class relationship, or one asserted link between two elements, as a diagram reads
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRelationshipV1 {
    /// Relationship IRI.
    pub iri: String,
    /// Its type, as an IRI.
    pub kind: String,
    /// Semantic source element IRI.
    pub source: String,
    /// Semantic target element IRI.
    pub target: String,
    /// What it says, if anything.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Values it carries (a flow's quantity), by property name or IRI, as text.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
}

/// A change to the model a diagram asks the host for. Nothing changes until the host accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelProposalV1 {
    /// A new element of type `element_kind`.
    CreateElement {
        /// Type IRI.
        element_kind: String,
        /// Label.
        label: String,
    },
    /// A new relationship of type `relationship_kind` from `source` to `target`.
    CreateRelationship {
        /// Type IRI.
        relationship_kind: String,
        /// Source element IRI.
        source: String,
        /// Target element IRI.
        target: String,
        /// What it says, if anything.
        #[serde(default)]
        label: String,
    },
    /// Sets one property of an element; `label` is the element's label.
    SetProperty {
        /// Element IRI.
        element: String,
        /// Property name or IRI.
        property: String,
        /// New value.
        value: String,
    },
    /// Sets several properties of one element at once: all or none.
    SetProperties {
        /// Element IRI.
        element: String,
        /// Property name or IRI → new value.
        values: BTreeMap<String, String>,
    },
    /// Deletes a relationship.
    DeleteRelationship {
        /// Relationship IRI.
        relationship: String,
    },
    /// Deletes an element and every relationship touching it; on acceptance it leaves every
    /// saved diagram too ([`propose_model_change`]).
    DeleteElement {
        /// Element IRI.
        element: String,
    },
}

/// A proposal with the model revision it was made against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProposalRequest {
    /// Wire schema version; must equal `1.0`.
    pub schema_version: String,
    /// The model revision the proposer saw; a different current revision is refused.
    pub expected_revision: String,
    /// What to change.
    pub proposal: ModelProposalV1,
}

/// The host's answer to a proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum ModelProposalAnswer {
    /// Applied; the model is now at `revision`.
    Accepted {
        /// New model revision.
        revision: String,
        /// The IRI of what was created, for a creation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        created: Option<String>,
        /// The saved diagrams a deleted element was removed from.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        removed_from: Vec<String>,
    },
    /// Not applied, with the host's reason; the model stays at `revision`.
    Refused {
        /// Current model revision.
        revision: String,
        /// Why, in words.
        reason: String,
    },
}

/// Matches for an "add existing element" search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSearchResult {
    /// Wire schema version.
    pub schema_version: String,
    /// Current model revision.
    pub revision: String,
    /// Matching elements, best first.
    pub elements: Vec<ModelElementV1>,
}

/// Where a host keeps its model: a twin, a graph store, a fixture. The host implements it over
/// its real model and owns every change: [`ModelSource::propose`] is where it approves or
/// refuses.
pub trait ModelSource: Send + Sync {
    /// The current model revision.
    fn revision(&self) -> Result<String, StoreFailure>;
    /// The elements among `iris` that exist, in no particular order.
    fn elements(&self, iris: &[String]) -> Result<Vec<ModelElementV1>, StoreFailure>;
    /// Every relationship whose two ends are both among `iris`.
    fn relationships_among(
        &self,
        iris: &[String],
    ) -> Result<Vec<ModelRelationshipV1>, StoreFailure>;
    /// Up to `limit` elements whose label or IRI contains `text`, ignoring case.
    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, StoreFailure>;
    /// The host's answer to `request`.
    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, StoreFailure>;
}

/// A host's own approval rule for a [`MemoryModelSource`]: `Err` with a reason refuses.
pub type ModelRule = fn(&MemoryModel, &ModelProposalV1) -> Result<(), String>;

/// The model a [`MemoryModelSource`] holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryModel {
    /// Elements, in the order given.
    pub elements: Vec<ModelElementV1>,
    /// Relationships, in the order given.
    pub relationships: Vec<ModelRelationshipV1>,
}

impl MemoryModel {
    /// The element with this IRI.
    #[must_use]
    pub fn element(&self, iri: &str) -> Option<&ModelElementV1> {
        self.elements.iter().find(|e| e.iri == iri)
    }
}

/// An in-memory [`ModelSource`] for tests and single-process hosts. New elements and
/// relationships are named `{namespace}:{Type}:{n}`, the `urn:digitalrust` scheme.
#[derive(Debug)]
pub struct MemoryModelSource {
    model: Mutex<(MemoryModel, u64)>,
    namespace: String,
    rule: ModelRule,
}

/// A rule that accepts every well-formed proposal.
pub fn allow_all(_: &MemoryModel, _: &ModelProposalV1) -> Result<(), String> {
    Ok(())
}

impl MemoryModelSource {
    /// A source over `model` at revision 1. `namespace` is a `urn:digitalrust:<component>`.
    #[must_use]
    pub fn new(model: MemoryModel, namespace: impl Into<String>, rule: ModelRule) -> Self {
        Self {
            model: Mutex::new((model, 1)),
            namespace: namespace.into(),
            rule,
        }
    }

    /// A source over `model` as it was saved at `revision` (1 or more), so a host that keeps
    /// its model in a file starts where it stopped.
    #[must_use]
    pub fn at_revision(
        model: MemoryModel,
        namespace: impl Into<String>,
        rule: ModelRule,
        revision: u64,
    ) -> Self {
        Self {
            model: Mutex::new((model, revision.max(1))),
            namespace: namespace.into(),
            rule,
        }
    }

    /// A copy of the model as it is now.
    #[must_use]
    pub fn snapshot(&self) -> MemoryModel {
        self.model
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .clone()
    }

    /// Puts back `model` at `revision`: a host undoing a change it could not keep.
    pub fn restore(&self, model: MemoryModel, revision: u64) {
        *self.model.lock().unwrap_or_else(PoisonError::into_inner) = (model, revision);
    }

    /// The model as it is now with its revision, read together.
    #[must_use]
    pub fn snapshot_at(&self) -> (MemoryModel, u64) {
        let m = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        (m.0.clone(), m.1)
    }
}

fn short(kind: &str) -> &str {
    kind.rsplit(['#', '/', ':'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Element")
}

impl ModelSource for MemoryModelSource {
    fn revision(&self) -> Result<String, StoreFailure> {
        Ok(self
            .model
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .to_string())
    }

    fn elements(&self, iris: &[String]) -> Result<Vec<ModelElementV1>, StoreFailure> {
        let wanted: BTreeSet<&str> = iris.iter().map(String::as_str).collect();
        let m = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(m.0
            .elements
            .iter()
            .filter(|e| wanted.contains(e.iri.as_str()))
            .cloned()
            .collect())
    }

    fn relationships_among(
        &self,
        iris: &[String],
    ) -> Result<Vec<ModelRelationshipV1>, StoreFailure> {
        let wanted: BTreeSet<&str> = iris.iter().map(String::as_str).collect();
        let m = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(m.0
            .relationships
            .iter()
            .filter(|r| wanted.contains(r.source.as_str()) && wanted.contains(r.target.as_str()))
            .cloned()
            .collect())
    }

    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, StoreFailure> {
        let text = text.to_lowercase();
        let m = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(m.0
            .elements
            .iter()
            .filter(|e| {
                e.label.to_lowercase().contains(&text) || e.iri.to_lowercase().contains(&text)
            })
            .take(limit)
            .cloned()
            .collect())
    }

    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, StoreFailure> {
        let mut guard = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        let (model, revision) = &mut *guard;
        let refuse = |revision: u64, reason: String| {
            Ok(ModelProposalAnswer::Refused {
                revision: revision.to_string(),
                reason,
            })
        };
        if request.schema_version != DIAGRAM_WIRE_SCHEMA_VERSION {
            return refuse(
                *revision,
                format!("schema_version must be {DIAGRAM_WIRE_SCHEMA_VERSION}"),
            );
        }
        if request.expected_revision != revision.to_string() {
            return refuse(
                *revision,
                format!(
                    "the model changed since revision {}; it is now at {revision}",
                    request.expected_revision
                ),
            );
        }
        // The shape is checked here; what the model allows is the host's rule.
        let problem = match &request.proposal {
            ModelProposalV1::CreateElement {
                element_kind,
                label,
            } => (element_kind.trim().is_empty() || label.trim().is_empty())
                .then(|| "a new element needs a type and a label".to_owned()),
            ModelProposalV1::CreateRelationship {
                relationship_kind,
                source,
                target,
                ..
            } => {
                if relationship_kind.trim().is_empty() {
                    Some("a new relationship needs a type".into())
                } else {
                    [source, target]
                        .into_iter()
                        .find(|e| model.element(e).is_none())
                        .map(|e| format!("{e} is not in the model"))
                }
            }
            ModelProposalV1::SetProperty {
                element,
                property,
                value,
            } => property_problem(model, element, std::iter::once((property, value))),
            ModelProposalV1::SetProperties { element, values } => {
                if values.is_empty() {
                    Some("no properties to set".into())
                } else {
                    property_problem(model, element, values.iter())
                }
            }
            ModelProposalV1::DeleteRelationship { relationship } => {
                (!model.relationships.iter().any(|r| r.iri == *relationship))
                    .then(|| format!("{relationship} is not in the model"))
            }
            ModelProposalV1::DeleteElement { element } => model
                .element(element)
                .is_none()
                .then(|| format!("{element} is not in the model")),
        };
        if let Some(reason) = problem.or_else(|| (self.rule)(model, &request.proposal).err()) {
            return refuse(*revision, reason);
        }
        let next = |kind: &str, taken: &dyn Fn(&str) -> bool| {
            (1..)
                .map(|n| format!("{}:{}:{n}", self.namespace, short(kind)))
                .find(|id| !taken(id))
                .unwrap_or_default()
        };
        let created = match &request.proposal {
            ModelProposalV1::CreateElement {
                element_kind,
                label,
            } => {
                let iri = next(element_kind, &|id| model.element(id).is_some());
                model.elements.push(ModelElementV1 {
                    iri: iri.clone(),
                    kind: element_kind.clone(),
                    label: label.trim().to_owned(),
                    properties: BTreeMap::new(),
                });
                Some(iri)
            }
            ModelProposalV1::CreateRelationship {
                relationship_kind,
                source,
                target,
                label,
            } => {
                let iri = next(relationship_kind, &|id| {
                    model.relationships.iter().any(|r| r.iri == id)
                });
                model.relationships.push(ModelRelationshipV1 {
                    iri: iri.clone(),
                    kind: relationship_kind.clone(),
                    source: source.clone(),
                    target: target.clone(),
                    label: label.clone(),
                    properties: BTreeMap::new(),
                });
                Some(iri)
            }
            ModelProposalV1::SetProperty {
                element,
                property,
                value,
            } => {
                set_properties(model, element, std::iter::once((property, value)));
                None
            }
            ModelProposalV1::SetProperties { element, values } => {
                set_properties(model, element, values.iter());
                None
            }
            ModelProposalV1::DeleteRelationship { relationship } => {
                model.relationships.retain(|r| r.iri != *relationship);
                None
            }
            ModelProposalV1::DeleteElement { element } => {
                model.elements.retain(|e| e.iri != *element);
                model
                    .relationships
                    .retain(|r| r.source != *element && r.target != *element);
                None
            }
        };
        *revision += 1;
        Ok(ModelProposalAnswer::Accepted {
            revision: revision.to_string(),
            created,
            removed_from: Vec::new(),
        })
    }
}

fn property_problem<'a>(
    model: &MemoryModel,
    element: &str,
    mut values: impl Iterator<Item = (&'a String, &'a String)>,
) -> Option<String> {
    if model.element(element).is_none() {
        return Some(format!("{element} is not in the model"));
    }
    values
        .find(|(p, v)| p.trim().is_empty() || (p.as_str() == "label" && v.trim().is_empty()))
        .map(|_| "a property needs a name, and a label cannot be empty".to_owned())
}

fn set_properties<'a>(
    model: &mut MemoryModel,
    element: &str,
    values: impl Iterator<Item = (&'a String, &'a String)>,
) {
    if let Some(e) = model.elements.iter_mut().find(|e| e.iri == element) {
        for (property, value) in values {
            if property == "label" {
                e.label = value.trim().to_owned();
            } else {
                e.properties.insert(property.clone(), value.clone());
            }
        }
    }
}

// ---- Saved diagrams: definition and membership ----

/// The elements a saved diagram draws, in the order they were added.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramMembersV1 {
    /// Element IRIs.
    pub resources: Vec<String>,
}

/// A diagram's membership and the version to send back with a change: its definition's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramMembersRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// The definition's current version; `""` when the diagram is not defined.
    pub version: String,
    /// Element IRIs.
    pub resources: Vec<String>,
}

/// Adds model elements to a saved diagram's membership if it still has `expected_version`.
/// Dafrion's `DiagramMembersAddRequest`. No model fact changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramMembersAddRequest {
    /// Wire schema version; must equal `1.0`.
    pub schema_version: String,
    /// Saved view IRI.
    pub iri: String,
    /// Version read before the change; a different current version is a conflict.
    pub expected_version: String,
    /// Resource IRIs to draw; each must resolve in the current model.
    pub resources: Vec<String>,
}

/// Defines a new saved diagram: its type, its first members and the role bindings that say
/// which element types, properties and relationships fill its roles. Refused when the diagram
/// is already defined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramCreateRequest {
    /// Wire schema version; must equal `1.0`.
    pub schema_version: String,
    /// The new view's IRI.
    pub iri: String,
    /// Its catalogue type, such as `flowchart`.
    pub diagram_type: String,
    /// Resource IRIs to draw; each must resolve in the current model.
    pub resources: Vec<String>,
    /// Role bindings.
    #[serde(default)]
    pub bindings: Vec<CustomBinding>,
    /// Settings no role carries, such as the relationship type a drawn link proposes.
    #[serde(default)]
    pub parameters: BTreeMap<String, String>,
}

/// A saved diagram's definition, and its version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// Current version; `""` when the diagram is not defined.
    pub version: String,
    /// The definition, when there is one.
    pub definition: Option<DiagramDefinition>,
}

/// A diagram's members as the model has them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramModelRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// The definition's version.
    pub members_version: String,
    /// The model revision read.
    pub revision: String,
    /// The members that resolve, in membership order.
    pub elements: Vec<ModelElementV1>,
    /// Relationships among them.
    pub relationships: Vec<ModelRelationshipV1>,
    /// Members that no longer resolve: reported, never removed silently.
    pub unresolved: Vec<String>,
}

/// Why a definition or membership read or change did not happen.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum DiagramMembersError {
    /// The request is malformed, an IRI does not resolve in the model, or the diagram is not
    /// defined (or already is, for a creation).
    #[error("invalid diagram request: {0}")]
    Invalid(String),
    /// The definition changed since `expected_version` was read.
    #[error("diagram {view} changed since it was read; its version is now {current}")]
    Conflict {
        /// View IRI.
        view: String,
        /// The version now saved.
        current: String,
    },
    /// What is saved is not a definition.
    #[error("saved definition of diagram {view} is corrupt: {message}")]
    Corrupt {
        /// View IRI.
        view: String,
        /// Diagnostic.
        message: String,
    },
    /// The store or the model source failed.
    #[error(transparent)]
    Store(#[from] StoreFailure),
}

/// The saved diagrams' IRIs, so a deleted element can be removed from every one.
pub const DIAGRAM_INDEX: &str = "urn:digitalrust:diagrams:index";

fn invalid(e: impl std::fmt::Display) -> DiagramMembersError {
    DiagramMembersError::Invalid(e.to_string())
}

/// Whether `iri` is a store key this module keeps for itself (the index, a definition), so it
/// can never be a requested view: its state would overwrite that document.
pub(crate) fn is_reserved(iri: &str) -> bool {
    iri == DIAGRAM_INDEX || iri.ends_with(":definition")
}

/// Where a view's definition is saved: next to its view state, under `{view}:definition`.
fn definition_key(iri: &str) -> Result<(ViewId, ViewId), DiagramMembersError> {
    if is_reserved(iri) {
        return Err(invalid(format!(
            "{iri} is a reserved store key, not a view"
        )));
    }
    Ok((
        ViewId::new(iri).map_err(invalid)?,
        ViewId::new(format!("{iri}:definition")).map_err(invalid)?,
    ))
}

/// A view, its definition's key, the bytes saved there, and the definition they hold.
type SavedDefinition = (ViewId, ViewId, Option<Vec<u8>>, Option<DiagramDefinition>);

fn read_definition(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<SavedDefinition, DiagramMembersError> {
    let (view, key) = definition_key(iri)?;
    let bytes = store.read(&key)?;
    let definition = match &bytes {
        Some(b) => Some(
            serde_json::from_slice(b).map_err(|e| DiagramMembersError::Corrupt {
                view: view.to_string(),
                message: e.to_string(),
            })?,
        ),
        None => None,
    };
    Ok((view, key, bytes, definition))
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, DiagramMembersError> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(invalid)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn check_schema(version: &str) -> Result<(), DiagramMembersError> {
    if version != DIAGRAM_WIRE_SCHEMA_VERSION {
        return Err(invalid(format!(
            "schema_version must be {DIAGRAM_WIRE_SCHEMA_VERSION}, got {version}"
        )));
    }
    Ok(())
}

fn resolve(
    source: &dyn ModelSource,
    resources: &[String],
) -> Result<Vec<ElementId>, DiagramMembersError> {
    let ids = resources
        .iter()
        .map(|r| ElementId::new(r.as_str()).map_err(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let found: BTreeSet<String> = source
        .elements(resources)?
        .into_iter()
        .map(|e| e.iri)
        .collect();
    if let Some(missing) = resources.iter().find(|r| !found.contains(*r)) {
        return Err(invalid(format!("{missing} is not in the model")));
    }
    Ok(ids)
}

/// Saved diagram `iri`'s definition and its version.
pub fn read_diagram(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<DiagramRead, DiagramMembersError> {
    let (view, _, bytes, definition) = read_definition(store, iri)?;
    Ok(DiagramRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version: bytes.as_deref().map(version_of).unwrap_or_default(),
        definition,
    })
}

/// Defines diagram `request.iri`: an explicit type, a fixed membership of `request.resources`
/// (each an element of `source`) and `request.bindings`. Refused when it is already defined.
/// It joins the index of saved diagrams.
pub fn create_diagram(
    store: &dyn DiagramStore,
    source: &dyn ModelSource,
    request: &DiagramCreateRequest,
) -> Result<DiagramRead, DiagramMembersError> {
    check_schema(&request.schema_version)?;
    let resources = resolve(source, &request.resources)?;
    let definition = DiagramDefinition::new(DiagramDefinitionFields {
        include_external: false,
        schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
        diagram_type: DiagramTypeId::new(request.diagram_type.as_str()).map_err(invalid)?,
        variant: None,
        selection: DiagramTypeSelection::Explicit,
        membership: Membership {
            mode: MembershipMode::Fixed,
            snapshot: None,
            resources,
            relationships: Vec::new(),
            exclusions: Vec::new(),
            expansion: None,
        },
        preset: None,
        role_overrides: Vec::new(),
        group_by: None,
        order_by: None,
        layout: GraphLayoutOptions::default(),
        bindings: request.bindings.clone(),
        parameters: request.parameters.clone(),
    })
    .map_err(invalid)?;
    let (view, key) = definition_key(&request.iri)?;
    let bytes = encode(&definition)?;
    let version = version_of(&bytes);
    // Indexed before it is defined, so a defined diagram is always indexed; an index entry with
    // no definition is read as not defined. The index is only ever added to; a concurrent
    // writer is retried.
    let index = ViewId::new(DIAGRAM_INDEX).map_err(invalid)?;
    let mut indexed = false;
    for _ in 0..16 {
        let current = store.read(&index)?;
        let mut members: DiagramMembersV1 = match &current {
            Some(b) => serde_json::from_slice(b).map_err(|e| DiagramMembersError::Corrupt {
                view: DIAGRAM_INDEX.into(),
                message: e.to_string(),
            })?,
            None => DiagramMembersV1::default(),
        };
        if members.resources.contains(&request.iri) || {
            members.resources.push(request.iri.clone());
            store.swap(&index, current.as_deref(), encode(&members)?)?
        } {
            indexed = true;
            break;
        }
    }
    if !indexed {
        return Err(DiagramMembersError::Store(StoreFailure(
            "the diagram index kept changing; try again".into(),
        )));
    }
    if !store.swap(&key, None, bytes)? {
        return Err(DiagramMembersError::Conflict {
            view: view.to_string(),
            current: store
                .read(&key)?
                .as_deref()
                .map(version_of)
                .unwrap_or_default(),
        });
    }
    Ok(DiagramRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version,
        definition: Some(definition),
    })
}

/// The elements saved diagram `iri` draws, and its definition's version.
pub fn read_diagram_members(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<DiagramMembersRead, DiagramMembersError> {
    let d = read_diagram(store, iri)?;
    let resources = d
        .definition
        .map(|d| {
            d.membership()
                .resources
                .iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(DiagramMembersRead {
        schema_version: d.schema_version,
        view_iri: d.view_iri,
        version: d.version,
        resources,
    })
}

/// Adds `request.resources` to diagram `request.iri`'s membership if its definition is still
/// `request.expected_version`. Every IRI must be an element of `source`; ones already drawn are
/// kept once. Validated whole before anything is written.
pub fn add_diagram_members(
    store: &dyn DiagramStore,
    source: &dyn ModelSource,
    request: &DiagramMembersAddRequest,
) -> Result<DiagramMembersRead, DiagramMembersError> {
    check_schema(&request.schema_version)?;
    if request.resources.is_empty() {
        return Err(invalid("no resources to add"));
    }
    let added = resolve(source, &request.resources)?;
    let (view, key, current, definition) = read_definition(store, &request.iri)?;
    let Some(definition) = definition else {
        return Err(invalid(format!(
            "diagram {view} is not defined; create it first"
        )));
    };
    let current_version = current.as_deref().map(version_of).unwrap_or_default();
    if current_version != request.expected_version {
        return Err(DiagramMembersError::Conflict {
            view: view.to_string(),
            current: current_version,
        });
    }
    let mut membership = definition.membership().clone();
    for r in added {
        if !membership.resources.contains(&r) {
            membership.resources.push(r);
        }
    }
    let next = definition.with_membership(membership).map_err(invalid)?;
    let bytes = encode(&next)?;
    let version = version_of(&bytes);
    if !store.swap(&key, current.as_deref(), bytes)? {
        return Err(DiagramMembersError::Conflict {
            view: view.to_string(),
            current: store
                .read(&key)?
                .as_deref()
                .map(version_of)
                .unwrap_or_default(),
        });
    }
    Ok(DiagramMembersRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version,
        resources: next
            .membership()
            .resources
            .iter()
            .map(ToString::to_string)
            .collect(),
    })
}

/// Diagram `iri`'s members as `source` has them now, with the relationships among them.
pub fn read_diagram_model(
    store: &dyn DiagramStore,
    source: &dyn ModelSource,
    iri: &str,
) -> Result<DiagramModelRead, DiagramMembersError> {
    let members = read_diagram_members(store, iri)?;
    let revision = source.revision()?;
    let found = source.elements(&members.resources)?;
    let elements: Vec<ModelElementV1> = members
        .resources
        .iter()
        .filter_map(|r| found.iter().find(|e| e.iri == *r).cloned())
        .collect();
    let unresolved = members
        .resources
        .iter()
        .filter(|r| !elements.iter().any(|e| e.iri == **r))
        .cloned()
        .collect();
    let resolved: Vec<String> = elements.iter().map(|e| e.iri.clone()).collect();
    let relationships = source.relationships_among(&resolved)?;
    Ok(DiagramModelRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: members.view_iri,
        members_version: members.version,
        revision,
        elements,
        relationships,
        unresolved,
    })
}

/// Removes element `iri` from every saved diagram: its membership, and its occurrence's pin,
/// hidden and collapsed state. Returns the diagrams that drew it. Each document is
/// compare-and-swapped; a concurrent writer is retried. A diagram that cannot be cleaned (an
/// unreadable file, or `iri` is its only member, whose definition is left to report it as
/// unresolved) is skipped; the others are still cleaned.
pub fn forget_element(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<Vec<String>, DiagramMembersError> {
    let element = ElementId::new(iri).map_err(invalid)?;
    let index = ViewId::new(DIAGRAM_INDEX).map_err(invalid)?;
    let views: DiagramMembersV1 = match store.read(&index)? {
        Some(b) => serde_json::from_slice(&b).map_err(|e| DiagramMembersError::Corrupt {
            view: DIAGRAM_INDEX.into(),
            message: e.to_string(),
        })?,
        None => DiagramMembersV1::default(),
    };
    let mut affected = Vec::new();
    for view_iri in &views.resources {
        let member = forget_member(store, view_iri, &element).unwrap_or(false);
        // Its occurrence in the view state, whether or not it was still a member.
        let occurrence = forget_occurrence(store, view_iri, &element).unwrap_or(false);
        if member || occurrence {
            affected.push(view_iri.clone());
        }
    }
    Ok(affected)
}

/// Removes `element` from diagram `view_iri`'s membership; whether it was a member.
fn forget_member(
    store: &dyn DiagramStore,
    view_iri: &str,
    element: &ElementId,
) -> Result<bool, DiagramMembersError> {
    for _ in 0..16 {
        let (_, key, current, definition) = read_definition(store, view_iri)?;
        let Some(definition) = definition else {
            return Ok(false);
        };
        if !definition.membership().resources.contains(element) {
            return Ok(false);
        }
        let mut membership = definition.membership().clone();
        membership.resources.retain(|r| r != element);
        let next = definition.with_membership(membership).map_err(invalid)?;
        if store.swap(&key, current.as_deref(), encode(&next)?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes `element`'s occurrence from diagram `view_iri`'s view state; whether it had one.
fn forget_occurrence(
    store: &dyn DiagramStore,
    view_iri: &str,
    element: &ElementId,
) -> Result<bool, DiagramMembersError> {
    let view = ViewId::new(view_iri).map_err(invalid)?;
    let occurrence = crate::ViewNodeId::of_element(&view, element).map_err(invalid)?;
    for _ in 0..16 {
        let current = store.read(&view)?;
        let Some(bytes) = &current else {
            return Ok(false);
        };
        let state: crate::DiagramViewState =
            serde_json::from_slice(bytes).map_err(|e| DiagramMembersError::Corrupt {
                view: view_iri.to_owned(),
                message: e.to_string(),
            })?;
        if !state.pins().contains_key(&occurrence)
            && !state.hidden().contains(&occurrence)
            && !state.collapsed().contains(&occurrence)
        {
            return Ok(false);
        }
        let mut pins = state.pins().clone();
        pins.remove(&occurrence);
        let keep = |set: &BTreeSet<crate::ViewNodeId>| {
            set.iter().filter(|o| **o != occurrence).cloned().collect()
        };
        let next = crate::DiagramViewState::new(crate::DiagramViewStateFields {
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            pins,
            collapsed: keep(state.collapsed()),
            hidden: keep(state.hidden()),
        })
        .map_err(invalid)?;
        if store.swap(&view, current.as_deref(), encode(&next)?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `request`'s answer from `source`, the host. When the host accepts deleting an element, the
/// element is removed from every saved diagram in `store` it can be, and the answer lists them.
/// The host has already applied an accepted change, so a failed clean-up never replaces its
/// answer.
pub fn propose_model_change(
    store: &dyn DiagramStore,
    source: &dyn ModelSource,
    request: &ModelProposalRequest,
) -> Result<ModelProposalAnswer, DiagramMembersError> {
    let mut answer = source.propose(request)?;
    if let (
        ModelProposalV1::DeleteElement { element },
        ModelProposalAnswer::Accepted { removed_from, .. },
    ) = (&request.proposal, &mut answer)
    {
        *removed_from = forget_element(store, element).unwrap_or_default();
    }
    Ok(answer)
}

/// A relationship's IRI as the view's id type, for drawn connectors.
pub fn relationship_id(iri: &str) -> Result<RelationshipId, crate::IdentifierError> {
    RelationshipId::new(iri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryDiagramStore;

    const VIEW: &str = "urn:digitalrust:customer-inquiry:diagram:flow";
    const CONTROLLER: &str = "https://freetakteam.github.io/DAF/model#dController";
    const CALL: &str = "https://freetakteam.github.io/DAF/relationship#dActionKey";

    fn el(iri: &str, label: &str) -> ModelElementV1 {
        ModelElementV1 {
            iri: iri.into(),
            kind: CONTROLLER.into(),
            label: label.into(),
            properties: BTreeMap::new(),
        }
    }

    fn source() -> MemoryModelSource {
        let model = MemoryModel {
            elements: vec![
                el("urn:x:program:A", "A"),
                el("urn:x:program:B", "B"),
                el("urn:x:program:C", "C"),
            ],
            relationships: vec![ModelRelationshipV1 {
                iri: "urn:x:rel:call:A:B".into(),
                kind: CALL.into(),
                source: "urn:x:program:A".into(),
                target: "urn:x:program:B".into(),
                label: String::new(),
                properties: BTreeMap::new(),
            }],
        };
        // The host's rule: a program may not call itself.
        fn rule(_: &MemoryModel, p: &ModelProposalV1) -> Result<(), String> {
            match p {
                ModelProposalV1::CreateRelationship { source, target, .. } if source == target => {
                    Err("a program does not call itself".into())
                }
                _ => Ok(()),
            }
        }
        MemoryModelSource::new(model, "urn:digitalrust:customer-inquiry", rule)
    }

    fn add(
        store: &MemoryDiagramStore,
        src: &MemoryModelSource,
        expected: &str,
        r: &[&str],
    ) -> Result<DiagramMembersRead, DiagramMembersError> {
        add_diagram_members(
            store,
            src,
            &DiagramMembersAddRequest {
                schema_version: "1.0".into(),
                iri: VIEW.into(),
                expected_version: expected.into(),
                resources: r.iter().map(|s| (*s).to_owned()).collect(),
            },
        )
    }

    fn create(
        store: &dyn DiagramStore,
        src: &MemoryModelSource,
        iri: &str,
        r: &[&str],
    ) -> Result<DiagramRead, DiagramMembersError> {
        let binding = CustomBinding {
            role: crate::RoleName::new("step").unwrap(),
            class_iris: vec![CONTROLLER.into()],
            binding: crate::BindingSpec::Resource {},
        };
        create_diagram(
            store,
            src,
            &DiagramCreateRequest {
                schema_version: "1.0".into(),
                iri: iri.into(),
                diagram_type: "flowchart".into(),
                resources: r.iter().map(|s| (*s).to_owned()).collect(),
                bindings: vec![binding],
                parameters: BTreeMap::new(),
            },
        )
    }

    #[test]
    fn members_resolve_are_versioned_and_never_lost() {
        let (store, src) = (MemoryDiagramStore::default(), source());
        assert_eq!(read_diagram_members(&store, VIEW).unwrap().version, "");
        assert!(
            matches!(
                add(&store, &src, "", &["urn:x:program:A"]),
                Err(DiagramMembersError::Invalid(_))
            ),
            "not defined yet"
        );
        let created = create(&store, &src, VIEW, &["urn:x:program:A"]).unwrap();
        assert!(
            matches!(
                create(&store, &src, VIEW, &["urn:x:program:A"]),
                Err(DiagramMembersError::Conflict { .. })
            ),
            "defined once"
        );
        let d = read_diagram(&store, VIEW).unwrap().definition.unwrap();
        assert_eq!(
            (d.diagram_type().as_str(), d.bindings().len()),
            ("flowchart", 1),
            "the type and bindings are saved"
        );
        let first = add(&store, &src, &created.version, &["urn:x:program:B"]).unwrap();
        assert_eq!(first.resources.len(), 2);
        // An element not in the model is refused whole.
        assert!(matches!(
            add(
                &store,
                &src,
                &first.version,
                &["urn:x:program:C", "urn:x:program:Z"]
            ),
            Err(DiagramMembersError::Invalid(_))
        ));
        assert!(
            matches!(
                add(&store, &src, &created.version, &["urn:x:program:C"]),
                Err(DiagramMembersError::Conflict { .. })
            ),
            "a stale membership"
        );
        let second = add(
            &store,
            &src,
            &first.version,
            &["urn:x:program:A", "urn:x:program:C"],
        )
        .unwrap();
        assert_eq!(
            second.resources,
            vec!["urn:x:program:A", "urn:x:program:B", "urn:x:program:C"],
            "kept once, in order"
        );
        let m = read_diagram_model(&store, &src, VIEW).unwrap();
        assert_eq!(
            (m.elements.len(), m.relationships.len(), m.unresolved.len()),
            (3, 1, 0)
        );
        assert_eq!(m.members_version, second.version);
    }

    #[test]
    fn deleting_an_element_removes_it_from_every_saved_diagram() {
        let (store, src) = (MemoryDiagramStore::default(), source());
        let other = "urn:digitalrust:customer-inquiry:diagram:other";
        create(&store, &src, VIEW, &["urn:x:program:A", "urn:x:program:B"]).unwrap();
        create(&store, &src, other, &["urn:x:program:C"]).unwrap();
        // B is pinned and hidden in the first diagram's view state.
        let view = ViewId::new(VIEW).unwrap();
        let b = crate::ViewNodeId::of_element(&view, &ElementId::new("urn:x:program:B").unwrap())
            .unwrap();
        let state = crate::DiagramViewState::new(crate::DiagramViewStateFields {
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            pins: [(b.clone(), crate::Point::new(1.0, 2.0).unwrap())].into(),
            collapsed: BTreeSet::new(),
            hidden: [b.clone()].into(),
        })
        .unwrap();
        crate::update_diagram_state(
            &store,
            &crate::DiagramStateUpdateRequest {
                schema_version: "1.0".into(),
                iri: VIEW.into(),
                expected_version: String::new(),
                state: (&state).into(),
            },
        )
        .unwrap();
        let ask = |p: ModelProposalV1| {
            propose_model_change(
                &store,
                &src,
                &ModelProposalRequest {
                    schema_version: "1.0".into(),
                    expected_revision: src.revision().unwrap(),
                    proposal: p,
                },
            )
            .unwrap()
        };
        let ModelProposalAnswer::Accepted { removed_from, .. } =
            ask(ModelProposalV1::DeleteElement {
                element: "urn:x:program:B".into(),
            })
        else {
            panic!("accepted")
        };
        assert_eq!(
            removed_from,
            vec![VIEW.to_owned()],
            "only the diagram that drew it"
        );
        assert_eq!(
            read_diagram_members(&store, VIEW).unwrap().resources,
            vec!["urn:x:program:A"]
        );
        let after = crate::read_diagram_state(&store, VIEW).unwrap().state;
        assert!(after.pins.is_empty() && after.hidden.is_empty());
        let m = read_diagram_model(&store, &src, VIEW).unwrap();
        assert!(
            m.relationships.is_empty() && m.unresolved.is_empty(),
            "its relationships went with it"
        );
        // A relationship goes alone; several properties change together or not at all.
        assert!(
            matches!(
                ask(ModelProposalV1::DeleteRelationship {
                    relationship: "urn:x:rel:call:A:B".into()
                }),
                ModelProposalAnswer::Refused { .. }
            ),
            "already gone with B"
        );
        let both: BTreeMap<String, String> = [
            ("start".to_owned(), "3".to_owned()),
            ("end".to_owned(), "5".to_owned()),
        ]
        .into();
        assert!(matches!(
            ask(ModelProposalV1::SetProperties {
                element: "urn:x:program:A".into(),
                values: both
            }),
            ModelProposalAnswer::Accepted { .. }
        ));
        let a = src
            .snapshot()
            .element("urn:x:program:A")
            .unwrap()
            .properties
            .clone();
        assert_eq!((a["start"].as_str(), a["end"].as_str()), ("3", "5"));
        let bad: BTreeMap<String, String> = [
            ("start".to_owned(), "9".to_owned()),
            ("label".to_owned(), " ".to_owned()),
        ]
        .into();
        assert!(matches!(
            ask(ModelProposalV1::SetProperties {
                element: "urn:x:program:A".into(),
                values: bad
            }),
            ModelProposalAnswer::Refused { .. }
        ));
        assert_eq!(
            src.snapshot()
                .element("urn:x:program:A")
                .unwrap()
                .properties["start"],
            "3",
            "none applied"
        );
    }

    fn index(store: &dyn DiagramStore) -> Vec<String> {
        store
            .read(&ViewId::new(DIAGRAM_INDEX).unwrap())
            .unwrap()
            .map(|b| {
                serde_json::from_slice::<DiagramMembersV1>(&b)
                    .unwrap()
                    .resources
            })
            .unwrap_or_default()
    }

    fn delete(store: &dyn DiagramStore, src: &MemoryModelSource, iri: &str) -> ModelProposalAnswer {
        propose_model_change(
            store,
            src,
            &ModelProposalRequest {
                schema_version: "1.0".into(),
                expected_revision: src.revision().unwrap(),
                proposal: ModelProposalV1::DeleteElement {
                    element: iri.into(),
                },
            },
        )
        .unwrap()
    }

    #[test]
    fn the_index_and_definitions_are_never_views() {
        let (store, src) = (MemoryDiagramStore::default(), source());
        let defined = create(&store, &src, VIEW, &["urn:x:program:A"]).unwrap();
        let definition = format!("{VIEW}:definition");
        for iri in [definition.as_str(), DIAGRAM_INDEX] {
            let put = crate::update_diagram_state(
                &store,
                &crate::DiagramStateUpdateRequest {
                    schema_version: "1.0".into(),
                    iri: iri.into(),
                    expected_version: String::new(),
                    state: crate::DiagramViewStateV1::default(),
                },
            );
            assert!(
                matches!(put, Err(crate::DiagramStateError::Invalid(_))),
                "{iri}"
            );
            assert!(matches!(
                crate::read_diagram_state(&store, iri),
                Err(crate::DiagramStateError::Invalid(_))
            ));
            assert!(matches!(
                create(&store, &src, iri, &["urn:x:program:A"]),
                Err(DiagramMembersError::Invalid(_))
            ));
            assert!(matches!(
                read_diagram(&store, iri),
                Err(DiagramMembersError::Invalid(_))
            ));
            let members = DiagramMembersAddRequest {
                schema_version: "1.0".into(),
                iri: iri.into(),
                expected_version: String::new(),
                resources: vec!["urn:x:program:B".into()],
            };
            assert!(matches!(
                add_diagram_members(&store, &src, &members),
                Err(DiagramMembersError::Invalid(_))
            ));
        }
        assert_eq!(read_diagram(&store, VIEW).unwrap().version, defined.version);
        assert_eq!(index(&store), vec![VIEW.to_owned()], "nothing written");
    }

    #[test]
    fn an_accepted_deletion_cleans_every_diagram_it_can() {
        let (store, src) = (MemoryDiagramStore::default(), source());
        let [only, corrupt, both] = ["only", "corrupt", "both"]
            .map(|n| format!("urn:digitalrust:customer-inquiry:diagram:{n}"));
        create(&store, &src, &only, &["urn:x:program:A"]).unwrap();
        create(&store, &src, &corrupt, &["urn:x:program:A"]).unwrap();
        create(&store, &src, &both, &["urn:x:program:A", "urn:x:program:B"]).unwrap();
        let key = ViewId::new(format!("{corrupt}:definition")).unwrap();
        let saved = store.read(&key).unwrap();
        assert!(
            store
                .swap(&key, saved.as_deref(), b"junk".to_vec())
                .unwrap()
        );
        // A is pinned in the diagram it is the only member of.
        let view = ViewId::new(only.as_str()).unwrap();
        let a = crate::ViewNodeId::of_element(&view, &ElementId::new("urn:x:program:A").unwrap())
            .unwrap();
        let pinned = crate::DiagramViewState::new(crate::DiagramViewStateFields {
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            pins: [(a, crate::Point::new(1.0, 2.0).unwrap())].into(),
            collapsed: BTreeSet::new(),
            hidden: BTreeSet::new(),
        })
        .unwrap();
        crate::update_diagram_state(
            &store,
            &crate::DiagramStateUpdateRequest {
                schema_version: "1.0".into(),
                iri: only.clone(),
                expected_version: String::new(),
                state: (&pinned).into(),
            },
        )
        .unwrap();
        let ModelProposalAnswer::Accepted { removed_from, .. } =
            delete(&store, &src, "urn:x:program:A")
        else {
            panic!("accepted")
        };
        assert_eq!(removed_from, vec![only.clone(), both.clone()]);
        assert!(
            crate::read_diagram_state(&store, &only)
                .unwrap()
                .state
                .pins
                .is_empty()
        );
        let m = read_diagram_model(&store, &src, &only).unwrap();
        assert_eq!(
            m.unresolved,
            vec!["urn:x:program:A"],
            "reported, not removed"
        );
        assert_eq!(
            read_diagram_members(&store, &both).unwrap().resources,
            vec!["urn:x:program:B"]
        );
    }

    /// A store whose definitions cannot be written: a crash between indexing and defining.
    struct NoDefinitions(MemoryDiagramStore);

    impl DiagramStore for NoDefinitions {
        fn read(&self, view: &ViewId) -> Result<Option<Vec<u8>>, StoreFailure> {
            self.0.read(view)
        }
        fn swap(
            &self,
            view: &ViewId,
            expected: Option<&[u8]>,
            bytes: Vec<u8>,
        ) -> Result<bool, StoreFailure> {
            if view.as_str().ends_with(":definition") {
                return Err(StoreFailure("down".into()));
            }
            self.0.swap(view, expected, bytes)
        }
    }

    #[test]
    fn a_diagram_is_indexed_before_it_is_defined() {
        let src = source();
        let broken = NoDefinitions(MemoryDiagramStore::default());
        assert!(create(&broken, &src, VIEW, &["urn:x:program:A"]).is_err());
        assert_eq!(index(&broken), vec![VIEW.to_owned()]);
        assert_eq!(
            read_diagram(&broken, VIEW).unwrap().version,
            "",
            "not defined"
        );
        assert!(matches!(
            delete(&broken, &src, "urn:x:program:A"),
            ModelProposalAnswer::Accepted { .. }
        ));
        // A retry defines it; defining it again is a conflict, indexed once.
        let store = broken.0;
        create(&store, &src, VIEW, &["urn:x:program:B"]).unwrap();
        assert!(matches!(
            create(&store, &src, VIEW, &["urn:x:program:B"]),
            Err(DiagramMembersError::Conflict { .. })
        ));
        assert_eq!(index(&store), vec![VIEW.to_owned()]);
    }

    #[test]
    fn the_host_answers_every_model_change() {
        let src = source();
        let ask = |rev: &str, p: ModelProposalV1| {
            src.propose(&ModelProposalRequest {
                schema_version: "1.0".into(),
                expected_revision: rev.into(),
                proposal: p,
            })
            .unwrap()
        };
        let link = |s: &str, t: &str| ModelProposalV1::CreateRelationship {
            relationship_kind: CALL.into(),
            source: s.into(),
            target: t.into(),
            label: String::new(),
        };
        assert!(
            matches!(ask("1", link("urn:x:program:A", "urn:x:program:A")), ModelProposalAnswer::Refused { reason, .. } if reason.contains("itself"))
        );
        assert!(matches!(
            ask("1", link("urn:x:program:A", "urn:x:nothing")),
            ModelProposalAnswer::Refused { .. }
        ));
        let ModelProposalAnswer::Accepted {
            revision,
            created: Some(iri),
            ..
        } = ask("1", link("urn:x:program:B", "urn:x:program:C"))
        else {
            panic!("accepted")
        };
        assert_eq!(
            (revision.as_str(), iri.as_str()),
            ("2", "urn:digitalrust:customer-inquiry:dActionKey:1")
        );
        // Made against an old revision: refused, nothing applied.
        assert!(matches!(
            ask(
                "1",
                ModelProposalV1::SetProperty {
                    element: "urn:x:program:A".into(),
                    property: "label".into(),
                    value: "Alpha".into()
                }
            ),
            ModelProposalAnswer::Refused { .. }
        ));
        assert!(matches!(
            ask(
                "2",
                ModelProposalV1::SetProperty {
                    element: "urn:x:program:A".into(),
                    property: "label".into(),
                    value: "Alpha".into()
                }
            ),
            ModelProposalAnswer::Accepted { .. }
        ));
        let ModelProposalAnswer::Accepted {
            created: Some(new), ..
        } = ask(
            "3",
            ModelProposalV1::CreateElement {
                element_kind: CONTROLLER.into(),
                label: "D".into(),
            },
        )
        else {
            panic!("accepted")
        };
        let m = src.snapshot();
        assert_eq!(m.element("urn:x:program:A").unwrap().label, "Alpha");
        assert_eq!(m.element(&new).unwrap().label, "D");
        assert_eq!(src.search("alp", 5).unwrap().len(), 1);
    }
}
