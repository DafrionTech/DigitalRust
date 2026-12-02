//! Persisted authoring provenance. Semantic resources still belong to the model.
//!
//! Every value is validated by [`DiagramMetadata::new`]; deserialization runs the same checks, so
//! a loaded view can never carry metadata that direct construction would reject.

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::DiagramTypeId;

/// The only diagram-metadata schema version this crate reads and writes.
pub const DIAGRAM_METADATA_SCHEMA_VERSION: u32 = 1;

/// Upper bound, in bytes, of every opaque metadata token.
pub const MAX_DIAGRAM_TOKEN_BYTES: usize = 256;

const DIGEST_PREFIX: &str = "sha256:";
const DIGEST_HEX_LEN: usize = 64;

/// A rejected diagram value. Each variant names the offending field.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum DiagramValueError {
    /// The saved schema version is not supported by this build.
    #[error("unsupported diagram metadata schema version {found}; supported: {supported}")]
    UnsupportedSchemaVersion {
        /// Version found in the input.
        found: u32,
        /// Version this build supports.
        supported: u32,
    },
    /// A required token is empty or whitespace only.
    #[error("diagram field `{field}` must not be blank")]
    Blank {
        /// Invalid field name.
        field: &'static str,
    },
    /// A token exceeds [`MAX_DIAGRAM_TOKEN_BYTES`].
    #[error("diagram field `{field}` is {length} bytes; the limit is {limit}")]
    TooLong {
        /// Invalid field name.
        field: &'static str,
        /// Actual byte length.
        length: usize,
        /// Accepted maximum.
        limit: usize,
    },
    /// A token has surrounding whitespace or control characters.
    #[error("diagram field `{field}` contains control characters or surrounding whitespace")]
    Malformed {
        /// Invalid field name.
        field: &'static str,
    },
    /// A catalog identifier is not lowercase `snake_case` within its length limit.
    #[error(
        "diagram field `{field}` value `{value}` is not a lowercase snake_case identifier of at most {MAX_SNAKE_ID_BYTES} bytes"
    )]
    InvalidIdentifier {
        /// Invalid field name.
        field: &'static str,
        /// Rejected value.
        value: String,
    },
    /// The request digest does not use the declared `sha256:<64 lowercase hex>` format.
    #[error("request digest must be `sha256:` followed by 64 lowercase hexadecimal characters")]
    InvalidDigest,
    /// The renderer version is not `<name>/<major>.<minor>.<patch>`.
    #[error("renderer version `{value}` must be `<name>/<major>.<minor>.<patch>`")]
    InvalidRendererVersion {
        /// Rejected value.
        value: String,
    },
    /// An inferred-selection confidence is not a finite value in `[0, 1]`.
    #[error("type-selection confidence must be finite and within [0, 1], got {value}")]
    InvalidConfidence {
        /// Rejected value.
        value: f64,
    },
}

/// A finite type-selection confidence in `[0, 1]`.
///
/// This is the provider's reported score, not calibrated certainty.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct Confidence(f64);

impl Confidence {
    /// Validates a reported confidence.
    pub fn new(value: f64) -> Result<Self, DiagramValueError> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(DiagramValueError::InvalidConfidence { value })
        }
    }

    /// The validated score.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

// The constructor rejects NaN, so equality is reflexive.
impl Eq for Confidence {}

impl<'de> Deserialize<'de> for Confidence {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(f64::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// How the saved renderer was chosen. Refresh never repeats this decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum DiagramTypeSelection {
    /// The requester named the type; no inference took place.
    Explicit,
    /// A bounded provider decision chose the type.
    Inferred {
        /// Provider that made the decision.
        provider: String,
        /// Provider model identity.
        model: String,
        /// Reported score.
        confidence: Confidence,
    },
}

impl DiagramTypeSelection {
    /// Creates validated inferred-selection provenance.
    pub fn inferred(
        provider: impl Into<String>,
        model: impl Into<String>,
        confidence: f64,
    ) -> Result<Self, DiagramValueError> {
        let selection = Self::Inferred {
            provider: provider.into(),
            model: model.into(),
            confidence: Confidence::new(confidence)?,
        };
        selection.validate()?;
        Ok(selection)
    }

    fn validate(&self) -> Result<(), DiagramValueError> {
        match self {
            Self::Explicit => Ok(()),
            Self::Inferred {
                provider, model, ..
            } => {
                validate_token("type_selection.provider", provider)?;
                validate_token("type_selection.model", model)
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
enum SerializedTypeSelection {
    // A struct variant, because serde ignores unknown fields on internally tagged unit variants.
    Explicit {},
    Inferred {
        provider: String,
        model: String,
        confidence: Confidence,
    },
}

impl<'de> Deserialize<'de> for DiagramTypeSelection {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let selection = match SerializedTypeSelection::deserialize(deserializer)? {
            SerializedTypeSelection::Explicit {} => Self::Explicit,
            SerializedTypeSelection::Inferred {
                provider,
                model,
                confidence,
            } => Self::Inferred {
                provider,
                model,
                confidence,
            },
        };
        selection.validate().map_err(serde::de::Error::custom)?;
        Ok(selection)
    }
}

/// Unvalidated field values accepted by [`DiagramMetadata::new`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagramMetadataFields {
    /// Saved schema version; must equal [`DIAGRAM_METADATA_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Opaque request identity scoped by its originating session.
    pub request_id: String,
    /// `sha256:` digest of the normalized request.
    pub request_digest: String,
    /// Opaque twin identity following the twin contract.
    pub twin_id: String,
    /// Catalog type identifier, for example `dependency_graph`.
    pub diagram_type: DiagramTypeId,
    /// `<renderer>/<major>.<minor>.<patch>` that produced the saved geometry.
    pub renderer_version: String,
    /// Opaque model revision token read when the diagram was produced.
    pub source_revision: String,
    /// How the type was chosen.
    pub type_selection: DiagramTypeSelection,
}

/// Versioned provenance attached to a native graphical View, not another model store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagramMetadata {
    schema_version: u32,
    request_id: String,
    request_digest: String,
    twin_id: String,
    diagram_type: DiagramTypeId,
    renderer_version: String,
    source_revision: String,
    type_selection: DiagramTypeSelection,
}

impl DiagramMetadata {
    /// Validates every field before the value can be attached to a view.
    pub fn new(fields: DiagramMetadataFields) -> Result<Self, DiagramValueError> {
        if fields.schema_version != DIAGRAM_METADATA_SCHEMA_VERSION {
            return Err(DiagramValueError::UnsupportedSchemaVersion {
                found: fields.schema_version,
                supported: DIAGRAM_METADATA_SCHEMA_VERSION,
            });
        }
        validate_token("request_id", &fields.request_id)?;
        validate_token("twin_id", &fields.twin_id)?;
        validate_token("source_revision", &fields.source_revision)?;
        validate_digest(&fields.request_digest)?;
        validate_renderer_version(&fields.renderer_version)?;
        fields.type_selection.validate()?;
        Ok(Self {
            schema_version: fields.schema_version,
            request_id: fields.request_id,
            request_digest: fields.request_digest,
            twin_id: fields.twin_id,
            diagram_type: fields.diagram_type,
            renderer_version: fields.renderer_version,
            source_revision: fields.source_revision,
            type_selection: fields.type_selection,
        })
    }

    /// Saved schema version.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Originating request identity.
    #[must_use]
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// Normalized-request digest, `sha256:<hex>`.
    #[must_use]
    pub fn request_digest(&self) -> &str {
        &self.request_digest
    }

    /// Owning twin identity.
    #[must_use]
    pub fn twin_id(&self) -> &str {
        &self.twin_id
    }

    /// Saved catalog type identifier.
    #[must_use]
    pub const fn diagram_type(&self) -> &DiagramTypeId {
        &self.diagram_type
    }

    /// Renderer identity and version.
    #[must_use]
    pub fn renderer_version(&self) -> &str {
        &self.renderer_version
    }

    /// Model revision token read for this diagram.
    #[must_use]
    pub fn source_revision(&self) -> &str {
        &self.source_revision
    }

    /// How the type was chosen.
    #[must_use]
    pub const fn type_selection(&self) -> &DiagramTypeSelection {
        &self.type_selection
    }
}

impl<'de> Deserialize<'de> for DiagramMetadata {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(DiagramMetadataFields::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

pub(crate) fn validate_token(field: &'static str, value: &str) -> Result<(), DiagramValueError> {
    if value.trim().is_empty() {
        return Err(DiagramValueError::Blank { field });
    }
    if value.len() > MAX_DIAGRAM_TOKEN_BYTES {
        return Err(DiagramValueError::TooLong {
            field,
            length: value.len(),
            limit: MAX_DIAGRAM_TOKEN_BYTES,
        });
    }
    if value.trim() != value || value.chars().any(char::is_control) {
        return Err(DiagramValueError::Malformed { field });
    }
    Ok(())
}

fn validate_digest(value: &str) -> Result<(), DiagramValueError> {
    validate_token("request_digest", value)?;
    let hex = value
        .strip_prefix(DIGEST_PREFIX)
        .ok_or(DiagramValueError::InvalidDigest)?;
    if hex.len() == DIGEST_HEX_LEN && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(())
    } else {
        Err(DiagramValueError::InvalidDigest)
    }
}

/// Upper bound, in bytes, of a catalog type ID or role name.
pub const MAX_SNAKE_ID_BYTES: usize = 64;

pub(crate) fn validate_snake_id(field: &'static str, value: &str) -> Result<(), DiagramValueError> {
    validate_token(field, value)?;
    let well_formed = value.len() <= MAX_SNAKE_ID_BYTES
        && value.starts_with(|c: char| c.is_ascii_lowercase())
        && !value.ends_with('_')
        && !value.contains("__")
        && value
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'));
    if well_formed {
        Ok(())
    } else {
        Err(DiagramValueError::InvalidIdentifier {
            field,
            value: value.to_owned(),
        })
    }
}

fn validate_renderer_version(value: &str) -> Result<(), DiagramValueError> {
    validate_token("renderer_version", value)?;
    let invalid = || DiagramValueError::InvalidRendererVersion {
        value: value.to_owned(),
    };
    let (name, version) = value.split_once('/').ok_or_else(invalid)?;
    let name_ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'));
    let parts: Vec<&str> = version.split('.').collect();
    let version_ok = parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        });
    if name_ok && version_ok {
        Ok(())
    } else {
        Err(invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> DiagramMetadataFields {
        DiagramMetadataFields {
            schema_version: 1,
            request_id: "session-7/request-1".into(),
            request_digest: format!("sha256:{}", "a1".repeat(32)),
            twin_id: "eurocom".into(),
            diagram_type: DiagramTypeId::new("dependency_graph").unwrap(),
            renderer_version: "dafrion-graph/1.0.0".into(),
            source_revision: "rev-42".into(),
            type_selection: DiagramTypeSelection::Explicit,
        }
    }

    type Case = (fn(&mut DiagramMetadataFields), DiagramValueError);

    #[test]
    fn rejects_each_invalid_field_with_its_name() {
        let cases: Vec<Case> = vec![
            (
                |f| f.schema_version = 2,
                DiagramValueError::UnsupportedSchemaVersion {
                    found: 2,
                    supported: 1,
                },
            ),
            (
                |f| f.request_id = "  ".into(),
                DiagramValueError::Blank {
                    field: "request_id",
                },
            ),
            (
                |f| f.twin_id = " eurocom".into(),
                DiagramValueError::Malformed { field: "twin_id" },
            ),
            (
                |f| f.source_revision = "rev\n1".into(),
                DiagramValueError::Malformed {
                    field: "source_revision",
                },
            ),
            (
                |f| f.request_digest = "sha256:ABC".into(),
                DiagramValueError::InvalidDigest,
            ),
            (
                |f| f.request_digest = format!("md5:{}", "a".repeat(64)),
                DiagramValueError::InvalidDigest,
            ),
            (
                |f| f.renderer_version = "graph/1.0".into(),
                DiagramValueError::InvalidRendererVersion {
                    value: "graph/1.0".into(),
                },
            ),
            (
                |f| f.renderer_version = "graph/01.0.0".into(),
                DiagramValueError::InvalidRendererVersion {
                    value: "graph/01.0.0".into(),
                },
            ),
        ];
        for (mutate, expected) in cases {
            let mut value = fields();
            mutate(&mut value);
            assert_eq!(DiagramMetadata::new(value), Err(expected));
        }
        let mut long = fields();
        long.request_id = "r".repeat(MAX_DIAGRAM_TOKEN_BYTES + 1);
        assert!(matches!(
            DiagramMetadata::new(long),
            Err(DiagramValueError::TooLong {
                field: "request_id",
                ..
            })
        ));
        let mut boundary = fields();
        boundary.request_id = "r".repeat(MAX_DIAGRAM_TOKEN_BYTES);
        assert!(DiagramMetadata::new(boundary).is_ok());
    }

    #[test]
    fn identifiers_must_be_bounded_snake_case() {
        for value in [
            "Gantt",
            "_gantt",
            "gantt_",
            "gantt__chart",
            "9gantt",
            "gantt-chart",
            "",
        ] {
            assert!(DiagramTypeId::new(value).is_err(), "{value}");
        }
        assert!(DiagramTypeId::new("x".repeat(MAX_SNAKE_ID_BYTES + 1)).is_err());
        assert!(DiagramTypeId::new("x".repeat(MAX_SNAKE_ID_BYTES)).is_ok());
        assert!(DiagramTypeId::new("pyramid_funnel").is_ok());
    }

    #[test]
    fn confidence_must_be_finite_within_unit_interval() {
        for value in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
            assert!(DiagramTypeSelection::inferred("jev", "m", value).is_err());
        }
        for value in [0.0, 0.5, 1.0] {
            assert!(DiagramTypeSelection::inferred("jev", "m", value).is_ok());
        }
        assert_eq!(
            DiagramTypeSelection::inferred("", "m", 0.5),
            Err(DiagramValueError::Blank {
                field: "type_selection.provider"
            })
        );
    }
}
