//! Offline map packs (ADR-037): one PMTiles file for each region, read in place.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use bytes::Bytes;
use flate2::read::GzDecoder;
use pmtiles::{Compression, Directory, Header, PmtError, SyncBackend, TileCoord, TileId, TileType};
use serde_json::Value;

const HEADER_BYTES: usize = 127;
/// The most bytes one piece may take, packed or unpacked. Real ones are far smaller: a pack's own
/// numbers must not decide how much memory is used.
const MAX_METADATA: usize = 1 << 20;
const MAX_DIRECTORY: usize = 4 << 20;
const MAX_TILE: usize = 16 << 20;
/// Directories below the root. Writers make one level; the limit ends a pack that points in circles.
const MAX_LEAF_LEVELS: usize = 4;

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

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "the map file cannot be read: {why}"),
            Self::Damaged(why) => write!(f, "not a usable PMTiles 3 file: {why}"),
            Self::Schema(what) => write!(f, "not a Protomaps basemap 4 pack: {what}"),
        }
    }
}

impl std::error::Error for Refusal {}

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
    file: File,
    header: Header,
    root: Directory,
}

impl Pack {
    /// Opens and checks a pack. Reads the header, the metadata and the root directory only.
    pub fn open(path: &Path) -> Result<Self, Refusal> {
        let file = File::open(path).map_err(unreadable)?;
        let bytes = file.metadata().map_err(unreadable)?.len();
        let header = read_header(&file)?;

        // A cut file is found here, and not later as a hole in the map.
        for (what, start, length) in [
            ("root directory", header.root_offset(), header.root_length()),
            (
                "metadata",
                header.metadata_offset(),
                header.metadata_length(),
            ),
            (
                "leaf directories",
                header.leaf_offset(),
                header.leaf_length(),
            ),
            ("tiles", header.data_offset(), header.data_length()),
        ] {
            if start.checked_add(length).is_none_or(|end| end > bytes) {
                return Err(Refusal::Damaged(format!(
                    "the {what} reach past the end of the file"
                )));
            }
        }

        if header.tile_type != TileType::Mvt {
            return Err(Refusal::Schema(format!("{:?} tiles", header.tile_type)));
        }
        if !matches!(
            header.tile_compression,
            Compression::None | Compression::Gzip
        ) {
            return Err(Refusal::Schema(format!(
                "tiles with {:?} compression",
                header.tile_compression
            )));
        }

        let metadata = read_piece(
            &file,
            header.metadata_offset(),
            header.metadata_length(),
            header.internal_compression(),
            MAX_METADATA,
            "metadata",
        )?;
        let metadata: Value = serde_json::from_slice(&metadata)
            .map_err(|e| Refusal::Damaged(format!("metadata: {e}")))?;
        let text = |key: &str| metadata[key].as_str().unwrap_or_default().to_owned();
        let (name, schema) = (text("name"), text("version"));
        if schema.split('.').next() != Some("4") {
            return Err(Refusal::Schema(if schema.is_empty() {
                format!("\"{name}\", which gives no version")
            } else {
                format!("\"{name}\" version {schema}")
            }));
        }

        let bounds = [
            header.min_longitude,
            header.min_latitude,
            header.max_longitude,
            header.max_latitude,
        ];
        let [west, south, east, north] = bounds;
        if !(-180.0 <= west && west <= east && east <= 180.0)
            || !(-90.0 <= south && south <= north && north <= 90.0)
        {
            return Err(Refusal::Damaged(format!("impossible bounds {bounds:?}")));
        }
        let (min_zoom, max_zoom) = (header.min_zoom, header.max_zoom);
        if min_zoom > max_zoom || max_zoom > 15 {
            return Err(Refusal::Schema(format!(
                "zoom levels {min_zoom} to {max_zoom}"
            )));
        }

        let root = read_directory(&file, &header, header.root_offset(), header.root_length())?;
        let info = PackInfo {
            name,
            bounds,
            min_zoom,
            max_zoom,
            schema,
            data_time: text("planetiler:osm:osmosisreplicationtime"),
            attribution: text("attribution"),
            bytes,
        };
        Ok(Self {
            info,
            file,
            header,
            root,
        })
    }

    pub fn info(&self) -> &PackInfo {
        &self.info
    }

    /// The tile's vector-tile bytes, uncompressed. `Ok(None)` when the pack has no such tile.
    pub fn tile(&self, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>, Refusal> {
        let Ok(coord) = TileCoord::new(z, x, y) else {
            return Ok(None);
        };
        let id = TileId::from(coord);
        let header = &self.header;
        let mut found = self.root.find_tile_id(id).copied();
        // shortcut: a leaf directory is read again for each tile, keep the last few if this shows up in a profile.
        for _ in 0..MAX_LEAF_LEVELS {
            let Some(leaf) = found.filter(|entry| entry.is_leaf()) else {
                break;
            };
            let (start, length) = (leaf.offset(), u64::from(leaf.length()));
            let start = within(header.leaf_offset(), header.leaf_length(), start, length)?;
            found = read_directory(&self.file, header, start, length)?
                .find_tile_id(id)
                .copied();
        }
        let Some(entry) = found else {
            return Ok(None);
        };
        if entry.is_leaf() {
            return Err(Refusal::Damaged("directories nested too deep".into()));
        }
        let (start, length) = (entry.offset(), u64::from(entry.length()));
        let start = within(header.data_offset(), header.data_length(), start, length)?;
        read_piece(
            &self.file,
            start,
            length,
            header.tile_compression,
            MAX_TILE,
            "tile",
        )
        .map(Some)
    }
}

fn unreadable(error: std::io::Error) -> Refusal {
    Refusal::Unreadable(error.to_string())
}

fn refusal(error: PmtError) -> Refusal {
    match error {
        PmtError::Reading(error) => unreadable(error),
        other => Refusal::Damaged(other.to_string()),
    }
}

fn read_header(file: &File) -> Result<Header, Refusal> {
    let bytes = SyncBackend::read(file, 0, HEADER_BYTES)
        .map_err(refusal)?
        .bytes;
    // `PM` and the version as a number until version 2, `PMTiles` and the version from 3 on.
    let old = bytes.get(2).copied().filter(|_| bytes.starts_with(b"PM"));
    let header = Header::try_from_bytes(bytes).map_err(|error| match (error, old) {
        (PmtError::UnsupportedPmTilesVersion, Some(version)) => {
            Refusal::Damaged(format!("PMTiles version {version}"))
        }
        (error, _) => refusal(error),
    })?;
    match header.spec_version() {
        3 => Ok(header),
        other => Err(Refusal::Damaged(format!("PMTiles version {other}"))),
    }
}

/// Where a piece starts in the file, once it is known to lie inside its section.
/// `open` checked that the section lies inside the file, so the sum cannot overflow.
fn within(section: u64, section_length: u64, start: u64, length: u64) -> Result<u64, Refusal> {
    if start
        .checked_add(length)
        .is_none_or(|end| end > section_length)
    {
        return Err(Refusal::Damaged(
            "a directory points outside the pack".into(),
        ));
    }
    Ok(section + start)
}

fn read_directory(
    file: &File,
    header: &Header,
    start: u64,
    length: u64,
) -> Result<Directory, Refusal> {
    let bytes = read_piece(
        file,
        start,
        length,
        header.internal_compression(),
        MAX_DIRECTORY,
        "directory",
    )?;
    Directory::try_from(Bytes::from(bytes)).map_err(refusal)
}

/// Reads and unpacks one piece, never holding more than `most` bytes of it packed or unpacked.
fn read_piece(
    file: &File,
    start: u64,
    length: u64,
    compression: Compression,
    most: usize,
    what: &str,
) -> Result<Vec<u8>, Refusal> {
    let too_large = || Refusal::Damaged(format!("a {what} larger than {most} bytes"));
    let length = usize::try_from(length)
        .ok()
        .filter(|length| *length <= most)
        .ok_or_else(too_large)?;
    let packed = SyncBackend::read(file, start, length)
        .map_err(refusal)?
        .bytes;
    if packed.len() != length {
        return Err(Refusal::Damaged(format!("the file ends inside a {what}")));
    }
    match compression {
        Compression::None => Ok(packed.into()),
        Compression::Gzip => {
            let mut unpacked = Vec::new();
            GzDecoder::new(&packed[..])
                .take(most as u64 + 1)
                .read_to_end(&mut unpacked)
                .map_err(|e| Refusal::Damaged(format!("{what}: {e}")))?;
            if unpacked.len() > most {
                return Err(too_large());
            }
            Ok(unpacked)
        }
        other => Err(Refusal::Damaged(format!(
            "{what} with {other:?} compression"
        ))),
    }
}

#[cfg(test)]
mod tests;
