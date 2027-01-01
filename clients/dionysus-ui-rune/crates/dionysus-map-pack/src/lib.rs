//! Offline map packs (ADR-037): one PMTiles file for each region, read in place.

use std::path::Path;

/// Why a pack or a tile was refused. Never a panic (ADR-037, order of work 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The file cannot be read.
    Unreadable(String),
    /// Not PMTiles version 3, or damaged or cut.
    Damaged(String),
    /// Not vector tiles of Protomaps basemap schema 4; the text names what it is instead.
    Schema(String),
}

/// What a pack says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct PackInfo {
    pub name: String,
    /// West, south, east, north, in degrees.
    pub bounds: [f64; 4],
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// The basemap's version, "4.15.2" for example.
    pub schema: String,
    /// When its OpenStreetMap data was taken, as the pack writes it; empty when it does not say.
    pub data_time: String,
    pub attribution: String,
    pub bytes: u64,
}

/// An open pack. `Send + Sync`, so a loader may read tiles off the UI thread.
pub struct Pack {
    info: PackInfo,
}

impl Pack {
    /// Opens and checks a pack. Reads the header and metadata only.
    pub fn open(_path: &Path) -> Result<Self, Refusal> {
        todo!("ADR-037 step 2")
    }

    pub fn info(&self) -> &PackInfo {
        &self.info
    }

    /// The tile's vector-tile bytes, uncompressed. `Ok(None)` when the pack has no such tile.
    pub fn tile(&self, _z: u8, _x: u32, _y: u32) -> Result<Option<Vec<u8>>, Refusal> {
        todo!("ADR-037 step 2")
    }
}
