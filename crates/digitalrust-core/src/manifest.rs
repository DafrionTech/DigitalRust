//! A component's manifest (`Aphrodites_3_Schemas/manifest.schema.json`): the component part
//! (Aphrodites 2.2) and the binding part (3.1, 3.2, 3.6); what the twin may change
//! (`binding.control`) and the change package it sends (`change-package.schema.json`; 5.2).
//!
//! Every text here is opaque (3.5): kept exactly as written, never shortened, built or interpreted.

/// The levels of Aphrodites, lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    C,
    T1,
    T2,
    T3,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "C" => Self::C,
            "T1" => Self::T1,
            "T2" => Self::T2,
            "T3" => Self::T3,
            _ => return None,
        })
    }
}

/// What a component cannot run without.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needs {
    pub specification: String,
    pub level: Level,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Stays the same across versions.
    pub id: String,
    pub name: String,
    pub version: String,
    pub needs: Needs,
    /// The public operations, by name.
    pub operations: Vec<String>,
    /// None when the binding is missing or invalid: the component runs unbound (3.3).
    pub binding: Option<Binding>,
}

/// Which model element of which model revision the component is the deployed form of (3.1). It
/// refers to the model and does not copy it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub twin: String,
    pub metamodel: Metamodel,
    /// One text, as issued by the twin host.
    pub model_revision: String,
    pub element: String,
    /// `sha256:` digest of the approved input the generator worked from (G6).
    pub input_digest: String,
    /// `sha256:` digest of the built component without its manifest, written by the build (3.2).
    pub build_digest: String,
    pub measures: Vec<Measure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metamodel {
    pub name: String,
    pub version: String,
}

/// A measure and its binding key (3.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    pub key: String,
    pub element: String,
    pub property: String,
    pub unit: String,
    pub datatype: String,
}

/// A change class (5.2): L1 a setting, L2 a rule (Step 6), L3 the component itself (Step 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    L1,
    L2,
    L3,
}

impl Class {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "L1" => Self::L1,
            "L2" => Self::L2,
            "L3" => Self::L3,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
        }
    }
}

/// What the twin may change (`binding.control`).
// shortcut: read beside `Binding`, not inside it, so hand-written bindings stay as they are; move it into `Binding` when no struct literal of it is left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub classes: Vec<Class>,
    /// Names of the settings the twin may change.
    pub settings: Vec<String>,
    pub rules: Vec<ControlRule>,
    /// The kind of proof the component accepts on a change package.
    pub proof: String,
}

/// A rule the twin may change, by its binding key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlRule {
    pub key: String,
    pub element: String,
    /// `production`, `integrity`, `derivation` or `reaction`.
    pub kind: String,
}

/// A change package as read (5.2). The reader computes the digests from the original JSON, so no
/// check needs the JSON again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// Unique for the twin host.
    pub change: String,
    pub class: Class,
    pub component: String,
    /// Digest of the manifest the package is for.
    pub binding: String,
    pub expects: String,
    pub brings: String,
    /// For L1, each setting and its new value. Empty for L2 and L3.
    pub settings: Vec<(String, crate::concept::Value)>,
    /// For L2, the rule and its new content. None for L1 and L3.
    pub rule: Option<crate::rule::RuleChange>,
    /// Milliseconds since the Unix epoch, UTC.
    pub valid_until: i64,
    /// The digest of this package without `approval` and `proof`, as computed.
    pub digest: String,
    pub approval: Option<Approval>,
    pub proof: Option<Proof>,
    /// For L3, the new component. None for L1 and L2.
    pub replacement: Option<Replacement>,
}

/// The new component an L3 package names (7.3). In an L3 package `expects` and `brings` are the
/// component versions in effect and brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    /// Where the new component is found; how is the framework's choice.
    pub reference: String,
    /// The digest of the new component as found at `reference`.
    pub digest: String,
    /// The digest of the manifest inside the new component.
    pub brings_binding: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    /// The package digest that was approved, as written.
    pub package_digest: String,
    pub approved_by: String,
    pub approved_at: String,
    /// The digest of the `approval` member, as computed: what the proof is over.
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proof {
    pub kind: String,
    pub value: String,
}
