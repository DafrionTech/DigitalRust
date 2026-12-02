use std::fmt::{Display, Formatter};

use oxiri::Iri;
use serde::{Deserialize, Serialize};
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
