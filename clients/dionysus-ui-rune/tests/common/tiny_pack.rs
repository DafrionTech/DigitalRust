//! A pack for tests: real enough to open, with no tile in it unless given, so that what shows over a
//! map can be checked without one.

use std::path::{Path, PathBuf};

/// A tile that is all land.
#[allow(dead_code)]
pub const LAND: &[u8] = b"\x1a\x20\x0a\x05earth\x12\x12\x18\x03\x22\x0e\x09\x00\x00\x1a\x80\x40\x00\x00\x80\x40\xff\x3f\x00\x0f\x28\x80\x20\x78\x02";

/// Writes a pack of levels 0 to 15 from `bounds` (west, south, east, north) into `dir`.
pub fn write(dir: &Path, name: &str, bounds: [f64; 4], schema: &str) -> PathBuf {
    write_tiles(dir, name, bounds, schema, &[])
}

/// The same with `tiles` from tile number 1 on, which are level 1's: north-west, south-west,
/// south-east, north-east. Each is shorter than 128 bytes.
pub fn write_tiles(
    dir: &Path,
    name: &str,
    bounds: [f64; 4],
    schema: &str,
    tiles: &[&[u8]],
) -> PathBuf {
    let metadata = format!(
        r#"{{"name":"{name}","version":"{schema}","planetiler:osm:osmosisreplicationtime":"2026-12-31T04:00:00Z"}}"#
    );
    // How many, each one's number after the last, run, length and place: 1 for the first, 0 for next.
    let mut root = vec![tiles.len() as u8];
    root.extend(tiles.iter().map(|_| 1));
    root.extend(tiles.iter().map(|_| 1));
    root.extend(tiles.iter().map(|t| t.len() as u8));
    root.extend((0..tiles.len()).map(|i| u8::from(i == 0)));
    let data = tiles.concat();
    let mut out = b"PMTiles\x03".to_vec();
    let mut start = 127u64;
    for length in [root.len(), metadata.len(), 0, data.len()] {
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
    out.extend(data);
    std::fs::create_dir_all(dir).expect("a folder for the pack");
    let path = dir.join(format!("{name}.pmtiles"));
    std::fs::write(&path, out).expect("write the pack");
    path
}
