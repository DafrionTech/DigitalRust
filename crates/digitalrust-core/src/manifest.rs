//! The component part of a manifest (Aphrodites 2.2; `Aphrodites_3_Schemas/manifest.schema.json`).
//! The binding part is a Step 3 matter and is not kept here.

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
}
