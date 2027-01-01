//! A pack for tests: real enough to open, with no tile in it, so that what shows over a map can be
//! checked without one.

use std::path::{Path, PathBuf};

/// Writes a pack of levels 0 to 15 from `bounds` (west, south, east, north) into `dir`.
pub fn write(dir: &Path, name: &str, bounds: [f64; 4], schema: &str) -> PathBuf {
    let metadata = format!(
        r#"{{"name":"{name}","version":"{schema}","planetiler:osm:osmosisreplicationtime":"2026-12-31T04:00:00Z"}}"#
    );
    let root = [0u8]; // a directory of no entries
    let mut out = b"PMTiles\x03".to_vec();
    let mut start = 127u64;
    for length in [root.len(), metadata.len(), 0, 0] {
        out.extend(start.to_le_bytes());
        out.extend((length as u64).to_le_bytes());
        start += length as u64;
    }
    out.extend([0; 24]); // counts, not read
    out.extend([1, 1, 1, 1, 0, 15]); // clustered, nothing packed, vector tiles, levels 0 to 15
    for degrees in bounds {
        out.extend(((degrees * 1e7) as i32).to_le_bytes());
    }
    out.extend([0; 9]); // centre, not read
    out.extend(root);
    out.extend(metadata.as_bytes());
    std::fs::create_dir_all(dir).expect("a folder for the pack");
    let path = dir.join(format!("{name}.pmtiles"));
    std::fs::write(&path, out).expect("write the pack");
    path
}
