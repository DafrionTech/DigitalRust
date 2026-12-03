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
            } => {
                if model.element(element).is_none() {
                    Some(format!("{element} is not in the model"))
                } else if property.trim().is_empty()
                    || (property == "label" && value.trim().is_empty())
                {
                    Some("a property needs a name, and a label cannot be empty".into())
                } else {
                    None
                }
            }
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
                });
                Some(iri)
            }
            ModelProposalV1::SetProperty {
                element,
                property,
                value,
            } => {
                if let Some(e) = model.elements.iter_mut().find(|e| e.iri == *element) {
                    if property == "label" {
                        e.label = value.trim().to_owned();
                    } else {
                        e.properties.insert(property.clone(), value.clone());
                    }
                }
                None
            }
        };
        *revision += 1;
        Ok(ModelProposalAnswer::Accepted {
            revision: revision.to_string(),
            created,
        })
    }
}

// ---- Membership ----

/// The elements a saved diagram draws, in the order they were added.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramMembersV1 {
    /// Element IRIs.
    pub resources: Vec<String>,
}

/// A diagram's membership and the version to send back with a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramMembersRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// Current version; `""` when nothing is saved yet.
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

/// A diagram's members as the model has them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramModelRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// The membership's version.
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

/// Why a membership read or change did not happen.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum DiagramMembersError {
    /// The request is malformed, or an IRI does not resolve in the model.
    #[error("invalid diagram members request: {0}")]
    Invalid(String),
    /// The membership changed since `expected_version` was read.
    #[error("diagram {view} changed since it was read; its membership version is now {current}")]
    Conflict {
        /// View IRI.
        view: String,
        /// The version now saved.
        current: String,
    },
    /// What is saved is not a membership.
    #[error("saved membership of diagram {view} is corrupt: {message}")]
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

/// Where a view's membership is saved: next to its view state, under `{view}:members`.
fn members_key(iri: &str) -> Result<(ViewId, ViewId), DiagramMembersError> {
    let invalid = |e: crate::IdentifierError| DiagramMembersError::Invalid(e.to_string());
    Ok((
        ViewId::new(iri).map_err(invalid)?,
        ViewId::new(format!("{iri}:members")).map_err(invalid)?,
    ))
}

fn read_members(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<(ViewId, Option<Vec<u8>>, DiagramMembersV1), DiagramMembersError> {
    let (view, key) = members_key(iri)?;
    let bytes = store.read(&key)?;
    let members = match &bytes {
        Some(b) => serde_json::from_slice(b).map_err(|e| DiagramMembersError::Corrupt {
            view: view.to_string(),
            message: e.to_string(),
        })?,
        None => DiagramMembersV1::default(),
    };
    Ok((view, bytes, members))
}

/// The elements saved diagram `iri` draws, and the membership's version.
pub fn read_diagram_members(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<DiagramMembersRead, DiagramMembersError> {
    let (view, bytes, members) = read_members(store, iri)?;
    Ok(DiagramMembersRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version: bytes.as_deref().map(version_of).unwrap_or_default(),
        resources: members.resources,
    })
}

/// Adds `request.resources` to diagram `request.iri`'s membership if its version is still
/// `request.expected_version`. Every IRI must be an element of `source`; ones already drawn are
/// kept once. Validated whole before anything is written.
pub fn add_diagram_members(
    store: &dyn DiagramStore,
    source: &dyn ModelSource,
    request: &DiagramMembersAddRequest,
) -> Result<DiagramMembersRead, DiagramMembersError> {
    if request.schema_version != DIAGRAM_WIRE_SCHEMA_VERSION {
        return Err(DiagramMembersError::Invalid(format!(
            "schema_version must be {DIAGRAM_WIRE_SCHEMA_VERSION}, got {}",
            request.schema_version
        )));
    }
    if request.resources.is_empty() {
        return Err(DiagramMembersError::Invalid("no resources to add".into()));
    }
    for iri in &request.resources {
        ElementId::new(iri.as_str()).map_err(|e| DiagramMembersError::Invalid(e.to_string()))?;
    }
    let found: BTreeSet<String> = source
        .elements(&request.resources)?
        .into_iter()
        .map(|e| e.iri)
        .collect();
    if let Some(missing) = request.resources.iter().find(|r| !found.contains(*r)) {
        return Err(DiagramMembersError::Invalid(format!(
            "{missing} is not in the model"
        )));
    }
    let (view, current, mut members) = read_members(store, &request.iri)?;
    let current_version = current.as_deref().map(version_of).unwrap_or_default();
    if current_version != request.expected_version {
        return Err(DiagramMembersError::Conflict {
            view: view.to_string(),
            current: current_version,
        });
    }
    for r in &request.resources {
        if !members.resources.contains(r) {
            members.resources.push(r.clone());
        }
    }
    let mut bytes = serde_json::to_vec_pretty(&members)
        .map_err(|e| DiagramMembersError::Invalid(e.to_string()))?;
    bytes.push(b'\n');
    let version = version_of(&bytes);
    let (_, key) = members_key(&request.iri)?;
    if !store.swap(&key, current.as_deref(), bytes)? {
        let now = store.read(&key)?;
        return Err(DiagramMembersError::Conflict {
            view: view.to_string(),
            current: now.as_deref().map(version_of).unwrap_or_default(),
        });
    }
    Ok(DiagramMembersRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version,
        resources: members.resources,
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

/// `request`'s answer from `source`, the host. The source checks the revision.
pub fn propose_model_change(
    source: &dyn ModelSource,
    request: &ModelProposalRequest,
) -> Result<ModelProposalAnswer, StoreFailure> {
    source.propose(request)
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

    #[test]
    fn members_resolve_are_versioned_and_never_lost() {
        let (store, src) = (MemoryDiagramStore::default(), source());
        assert_eq!(read_diagram_members(&store, VIEW).unwrap().version, "");
        let first = add(&store, &src, "", &["urn:x:program:A", "urn:x:program:B"]).unwrap();
        assert_eq!(first.resources.len(), 2);
        // A stale writer is refused; nothing is written.
        assert!(matches!(
            add(&store, &src, "", &["urn:x:program:C"]),
            Err(DiagramMembersError::Conflict { .. })
        ));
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
