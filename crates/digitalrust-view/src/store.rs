//! Saved diagram view state behind a consumer-owned store, read and replaced by compare-and-swap
//! (ADR-023 step 6). The wire types and their field names are Dafrion's
//! (`dafrion-server/src/diagram/wire.rs`, contract 4.22.0), so a client can talk to either.
//!
//! A version is the lowercase hex SHA-256 of the stored bytes; the empty string means nothing is
//! stored yet, so the first save expects `""`.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{
    DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramViewState, DiagramViewStateFields, Point, ViewId,
    ViewNodeId,
};

/// The wire schema version these types speak.
pub const DIAGRAM_WIRE_SCHEMA_VERSION: &str = "1.0";

/// Where a consumer keeps saved view state: a file, a table, a twin's state root. It only
/// stores bytes; versions and validation are this module's.
pub trait DiagramStore: Send + Sync {
    /// The bytes saved for `view`, or `None` when nothing is.
    fn read(&self, view: &ViewId) -> Result<Option<Vec<u8>>, StoreFailure>;
    /// Saves `bytes` for `view` only if what is saved is still `expected` (`None`: nothing).
    /// `Ok(false)` when it changed meanwhile; nothing is written then.
    fn swap(
        &self,
        view: &ViewId,
        expected: Option<&[u8]>,
        bytes: Vec<u8>,
    ) -> Result<bool, StoreFailure>;
}

/// A store that could not read or write. Never reported as success.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("diagram store failed: {0}")]
pub struct StoreFailure(pub String);

/// An in-memory [`DiagramStore`], for tests and single-process hosts.
#[derive(Debug, Default)]
pub struct MemoryDiagramStore(Mutex<BTreeMap<ViewId, Vec<u8>>>);

impl DiagramStore for MemoryDiagramStore {
    fn read(&self, view: &ViewId) -> Result<Option<Vec<u8>>, StoreFailure> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(view)
            .cloned())
    }

    fn swap(
        &self,
        view: &ViewId,
        expected: Option<&[u8]>,
        bytes: Vec<u8>,
    ) -> Result<bool, StoreFailure> {
        let mut saved = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if saved.get(view).map(Vec::as_slice) != expected {
            return Ok(false);
        }
        saved.insert(view.clone(), bytes);
        Ok(true)
    }
}

/// One pinned occurrence origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramPinV1 {
    /// Node occurrence ID.
    pub occurrence_id: String,
    /// Logical x.
    pub x: f64,
    /// Logical y.
    pub y: f64,
}

/// View-owned adjustments of a saved diagram. They never change model facts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramViewStateV1 {
    /// Pinned occurrence origins.
    #[serde(default)]
    pub pins: Vec<DiagramPinV1>,
    /// Occurrences removed from this view only.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Collapsed occurrences.
    #[serde(default)]
    pub collapsed: Vec<String>,
}

/// Replaces a saved diagram's view-owned state if it still has `expected_version`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramStateUpdateRequest {
    /// Wire schema version; must equal `1.0`.
    pub schema_version: String,
    /// Saved view IRI.
    pub iri: String,
    /// Version read before editing; a different current version is a conflict.
    pub expected_version: String,
    /// Complete replacement state.
    pub state: DiagramViewStateV1,
}

/// Result of a view-state update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramStateUpdateResult {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// New saved version.
    pub version: String,
}

/// A saved diagram's view state and the version to send back with a change. DigitalRust's own:
/// Dafrion returns the version with the rendered scene instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramStateRead {
    /// Wire schema version.
    pub schema_version: String,
    /// Saved view IRI.
    pub view_iri: String,
    /// Current version; `""` when nothing is saved yet.
    pub version: String,
    /// The saved state; empty when nothing is saved yet.
    pub state: DiagramViewStateV1,
}

/// Why a read or an update did not happen.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum DiagramStateError {
    /// The request is malformed: a schema version, IRI, occurrence ID, coordinate or count.
    #[error("invalid diagram state request: {0}")]
    Invalid(String),
    /// The saved state changed since `expected_version` was read.
    #[error("diagram {view} changed since it was read; its version is now {current}")]
    Conflict {
        /// View IRI.
        view: String,
        /// The version now saved.
        current: String,
    },
    /// What is saved is not a view state.
    #[error("saved state of diagram {view} is corrupt: {message}")]
    Corrupt {
        /// View IRI.
        view: String,
        /// Diagnostic.
        message: String,
    },
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreFailure),
}

/// The lowercase hex SHA-256 of `bytes`: a saved state's version.
#[must_use]
pub fn version_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn view_id(iri: &str) -> Result<ViewId, DiagramStateError> {
    if crate::source::is_reserved(iri) {
        return Err(DiagramStateError::Invalid(format!(
            "{iri} is a reserved store key, not a view"
        )));
    }
    ViewId::new(iri).map_err(|error| DiagramStateError::Invalid(error.to_string()))
}

impl From<&DiagramViewState> for DiagramViewStateV1 {
    fn from(state: &DiagramViewState) -> Self {
        Self {
            pins: state
                .pins()
                .iter()
                .map(|(id, at)| DiagramPinV1 {
                    occurrence_id: id.to_string(),
                    x: at.x(),
                    y: at.y(),
                })
                .collect(),
            hidden: state.hidden().iter().map(ToString::to_string).collect(),
            collapsed: state.collapsed().iter().map(ToString::to_string).collect(),
        }
    }
}

impl TryFrom<&DiagramViewStateV1> for DiagramViewState {
    type Error = DiagramStateError;

    fn try_from(wire: &DiagramViewStateV1) -> Result<Self, Self::Error> {
        let invalid = |error: &dyn std::fmt::Display| DiagramStateError::Invalid(error.to_string());
        let node = |id: &String| ViewNodeId::new(id.as_str()).map_err(|e| invalid(&e));
        let mut pins = BTreeMap::new();
        for pin in &wire.pins {
            let at = Point::new(pin.x, pin.y).map_err(|e| invalid(&e))?;
            if pins.insert(node(&pin.occurrence_id)?, at).is_some() {
                return Err(DiagramStateError::Invalid(format!(
                    "occurrence {} is pinned twice",
                    pin.occurrence_id
                )));
            }
        }
        DiagramViewState::new(DiagramViewStateFields {
            schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION,
            pins,
            collapsed: wire.collapsed.iter().map(node).collect::<Result<_, _>>()?,
            hidden: wire.hidden.iter().map(node).collect::<Result<_, _>>()?,
        })
        .map_err(|e| invalid(&e))
    }
}

fn decode(view: &ViewId, bytes: &[u8]) -> Result<DiagramViewState, DiagramStateError> {
    serde_json::from_slice(bytes).map_err(|error| DiagramStateError::Corrupt {
        view: view.to_string(),
        message: error.to_string(),
    })
}

/// The view state saved for diagram `iri` and its version. A diagram never saved has an empty
/// state and version `""`.
pub fn read_diagram_state(
    store: &dyn DiagramStore,
    iri: &str,
) -> Result<DiagramStateRead, DiagramStateError> {
    let view = view_id(iri)?;
    let (version, state) = match store.read(&view)? {
        Some(bytes) => (version_of(&bytes), (&decode(&view, &bytes)?).into()),
        None => (String::new(), DiagramViewStateV1::default()),
    };
    Ok(DiagramStateRead {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version,
        state,
    })
}

/// Replaces diagram `iri`'s view state with `request.state` if its version is still
/// `request.expected_version`. Validated whole before anything is written; a concurrent change
/// is a [`DiagramStateError::Conflict`], never a lost update.
pub fn update_diagram_state(
    store: &dyn DiagramStore,
    request: &DiagramStateUpdateRequest,
) -> Result<DiagramStateUpdateResult, DiagramStateError> {
    if request.schema_version != DIAGRAM_WIRE_SCHEMA_VERSION {
        return Err(DiagramStateError::Invalid(format!(
            "schema_version must be {DIAGRAM_WIRE_SCHEMA_VERSION}, got {}",
            request.schema_version
        )));
    }
    let view = view_id(&request.iri)?;
    let state = DiagramViewState::try_from(&request.state)?;
    let current = store.read(&view)?;
    let current_version = current.as_deref().map(version_of).unwrap_or_default();
    let conflict = |current: String| DiagramStateError::Conflict {
        view: view.to_string(),
        current,
    };
    if current_version != request.expected_version {
        return Err(conflict(current_version));
    }
    let mut bytes = serde_json::to_vec_pretty(&state).map_err(|error| {
        DiagramStateError::Invalid(format!("state does not serialize: {error}"))
    })?;
    bytes.push(b'\n');
    let version = version_of(&bytes);
    if !store.swap(&view, current.as_deref(), bytes)? {
        let now = store.read(&view)?;
        return Err(conflict(now.as_deref().map(version_of).unwrap_or_default()));
    }
    Ok(DiagramStateUpdateResult {
        schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(),
        view_iri: view.to_string(),
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: &str = "urn:digitalrust:orders:diagram:classes";

    fn request(expected: &str, x: f64) -> DiagramStateUpdateRequest {
        DiagramStateUpdateRequest {
            schema_version: "1.0".into(),
            iri: VIEW.into(),
            expected_version: expected.into(),
            state: DiagramViewStateV1 {
                pins: vec![DiagramPinV1 {
                    occurrence_id: format!("{VIEW}:node:abc"),
                    x,
                    y: 2.5,
                }],
                hidden: vec![format!("{VIEW}:node:def")],
                collapsed: Vec::new(),
            },
        }
    }

    #[test]
    fn saves_by_compare_and_swap_and_reads_back() {
        let store = MemoryDiagramStore::default();
        let empty = read_diagram_state(&store, VIEW).unwrap();
        assert_eq!((empty.version.as_str(), empty.state.pins.len()), ("", 0));

        let first = update_diagram_state(&store, &request("", 1.0)).unwrap();
        assert_eq!(first.version.len(), 64);
        let read = read_diagram_state(&store, VIEW).unwrap();
        assert_eq!(
            (read.version.as_str(), &read.state),
            (first.version.as_str(), &request("", 1.0).state)
        );

        // A writer that read before the first save loses, and nothing changes.
        assert_eq!(
            update_diagram_state(&store, &request("", 9.0)),
            Err(DiagramStateError::Conflict {
                view: VIEW.into(),
                current: first.version.clone()
            })
        );
        let second = update_diagram_state(&store, &request(&first.version, 3.0)).unwrap();
        assert_ne!(second.version, first.version);
        assert_eq!(
            read_diagram_state(&store, VIEW).unwrap().state.pins[0].x,
            3.0
        );
    }

    #[test]
    fn invalid_requests_write_nothing() {
        let store = MemoryDiagramStore::default();
        let mut wrong = request("", 1.0);
        wrong.schema_version = "2.0".into();
        let mut not_an_iri = request("", 1.0);
        not_an_iri.state.hidden = vec!["not an iri".into()];
        let mut twice = request("", 1.0);
        twice.state.pins.push(twice.state.pins[0].clone());
        for bad in [wrong, not_an_iri, twice, request("", f64::NAN)] {
            assert!(matches!(
                update_diagram_state(&store, &bad),
                Err(DiagramStateError::Invalid(_))
            ));
        }
        assert!(matches!(
            read_diagram_state(&store, "no iri"),
            Err(DiagramStateError::Invalid(_))
        ));
        assert_eq!(read_diagram_state(&store, VIEW).unwrap().version, "");
    }

    #[test]
    fn dafrion_wire_json_is_read_as_is() {
        // Field names exactly as Dafrion's `DiagramStateUpdateRequest`; unknown fields refused.
        let json = format!(
            r#"{{"schema_version":"1.0","iri":"{VIEW}","expected_version":"","state":{{"pins":[{{"occurrence_id":"{VIEW}:node:abc","x":1.0,"y":2.5}}],"hidden":["{VIEW}:node:def"]}}}}"#
        );
        let parsed: DiagramStateUpdateRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, request("", 1.0));
        assert!(
            serde_json::from_str::<DiagramStateUpdateRequest>(
                &json.replace("\"iri\"", "\"extra\":1,\"iri\"")
            )
            .is_err()
        );
    }
}
