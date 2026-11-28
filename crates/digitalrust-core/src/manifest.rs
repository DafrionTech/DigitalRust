//! A component's manifest (`Aphrodites_3_Schemas/manifest.schema.json`): the component part
//! (Aphrodites 2.2) and the binding part (3.1, 3.2, 3.6).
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
// shortcut: `control` (what the twin may change, and the rule keys under it) is not read; read it at Step 5.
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
