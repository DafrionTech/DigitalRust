use std::fmt::{Display, Formatter};

use oxiri::Iri;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// An invalid globally stable identifier.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid {kind} IRI `{value}`: {message}")]
pub struct IdentifierError {
    kind: &'static str,
    value: String,
    message: String,
}

macro_rules! iri_identifier {
    ($name:ident, $kind:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Iri<String>);

        impl $name {
            /// Creates an identifier from an absolute IRI.
            pub fn new(value: impl Into<String>) -> Result<Self, IdentifierError> {
                let value = value.into();
                Iri::parse(value.clone())
                    .map(Self)
                    .map_err(|error| IdentifierError {
                        kind: $kind,
                        value,
                        message: error.to_string(),
                    })
            }

            /// Returns the stable IRI text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                self.0.as_str()
            }

            /// Consumes the identifier and returns its IRI text.
            #[must_use]
            pub fn into_string(self) -> String {
                self.0.into_inner()
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl Display for $name {
            fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl TryFrom<String> for $name {
            type Error = IdentifierError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = IdentifierError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }
    };
}

iri_identifier!(
    ViewId,
    "view identifier",
    "Stable identity of a persisted graphical view."
);
iri_identifier!(
    ViewNodeId,
    "view-node identifier",
    "Stable identity of one semantic-element occurrence inside a view."
);
iri_identifier!(
    ViewConnectorId,
    "view-connector identifier",
    "Stable identity of one semantic-relationship occurrence inside a view."
);
iri_identifier!(
    ElementId,
    "semantic-element identifier",
    "Globally stable IRI of a semantic model element."
);
iri_identifier!(
    RelationshipId,
    "semantic-relationship identifier",
    "Globally stable IRI of a first-class semantic relationship."
);
iri_identifier!(
    ViewpointId,
    "viewpoint identifier",
    "Globally stable IRI of an optional semantic viewpoint."
);

/// `urn:digitalrust:<component>:<type>:<id>` (ADR-023), each part percent-encoded outside
/// RFC 3986's unreserved characters, so a `:` or space in an id stays inside its part.
fn digitalrust_urn(
    kind: &'static str,
    component: &str,
    entity_type: &str,
    id: &str,
) -> Result<String, IdentifierError> {
    let mut urn = String::from("urn:digitalrust");
    for part in [component, entity_type, id] {
        if part.is_empty() {
            return Err(IdentifierError {
                kind,
                value: format!("urn:digitalrust:{component}:{entity_type}:{id}"),
                message: "component, type and id must not be empty".into(),
            });
        }
        urn.push(':');
        for byte in part.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                urn.push(char::from(byte));
            } else {
                urn.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Ok(urn)
}

/// The first 24 hex digits of the SHA-256 of `value`, as Dafrion's occurrence ids use.
fn short_digest(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest
        .iter()
        .take(12)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl ElementId {
    /// The IRI of an element of a DigitalRust application that has none of its own:
    /// `urn:digitalrust:<component>:<type>:<id>`.
    pub fn digitalrust(
        component: &str,
        entity_type: &str,
        id: &str,
    ) -> Result<Self, IdentifierError> {
        Self::new(digitalrust_urn(
            "semantic-element identifier",
            component,
            entity_type,
            id,
        )?)
    }
}

impl RelationshipId {
    /// The IRI of a relationship of a DigitalRust application that has none of its own:
    /// `urn:digitalrust:<component>:<relationship type>:<id>`.
    pub fn digitalrust(
        component: &str,
        relationship_type: &str,
        id: &str,
    ) -> Result<Self, IdentifierError> {
        Self::new(digitalrust_urn(
            "semantic-relationship identifier",
            component,
            relationship_type,
            id,
        )?)
    }
}

impl ViewNodeId {
    /// The occurrence of `element` in a native graph diagram, as Dafrion derives it:
    /// `{view}:node:{sha256(element)[..24]}`. Stable across labels and input order.
    pub fn of_element(view: &ViewId, element: &ElementId) -> Result<Self, IdentifierError> {
        Self::new(format!("{view}:node:{}", short_digest(element.as_str())))
    }
}

impl ViewConnectorId {
    /// The occurrence of `relationship` in a native graph diagram, as Dafrion derives it:
    /// `{view}:connector:{sha256(relationship)[..24]}`.
    pub fn of_relationship(
        view: &ViewId,
        relationship: &RelationshipId,
    ) -> Result<Self, IdentifierError> {
        Self::new(format!(
            "{view}:connector:{}",
            short_digest(relationship.as_str())
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digitalrust_urns_escape_each_part_and_refuse_empty_ones() {
        let movie = ElementId::digitalrust("filmology", "Movie", "M1").unwrap();
        assert_eq!(movie.as_str(), "urn:digitalrust:filmology:Movie:M1");
        assert_eq!(
            ElementId::digitalrust("film ology", "Movie", "a:b/c")
                .unwrap()
                .as_str(),
            "urn:digitalrust:film%20ology:Movie:a%3Ab%2Fc"
        );
        assert_eq!(
            ElementId::digitalrust("filmology", "Movie", "Früh")
                .unwrap()
                .as_str(),
            "urn:digitalrust:filmology:Movie:Fr%C3%BCh"
        );
        assert!(ElementId::digitalrust("filmology", "", "M1").is_err());
        assert!(RelationshipId::digitalrust("filmology", "R4", "").is_err());
    }

    #[test]
    fn occurrence_ids_match_dafrion() {
        // Dafrion's `node_id` and `connector_id` (dafrion-server diagram/graph.rs) for the same
        // view and IRIs; the digests are SHA-256's first 24 hex digits.
        let view = ViewId::new("urn:dafrion:diagram:test").unwrap();
        let element = ElementId::new("urn:element:1").unwrap();
        let node = ViewNodeId::of_element(&view, &element).unwrap();
        let expected = format!(
            "urn:dafrion:diagram:test:node:{}",
            short_digest("urn:element:1")
        );
        assert_eq!(node.as_str(), expected);
        // SHA-256("abc") starts ba7816bf8f01cfea414140de.
        assert_eq!(short_digest("abc"), "ba7816bf8f01cfea414140de");
        let relationship = RelationshipId::new("urn:relationship:1").unwrap();
        assert!(
            ViewConnectorId::of_relationship(&view, &relationship)
                .unwrap()
                .as_str()
                .starts_with("urn:dafrion:diagram:test:connector:")
        );
    }
}
