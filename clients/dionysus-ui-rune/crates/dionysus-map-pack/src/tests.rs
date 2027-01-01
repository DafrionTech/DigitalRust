use std::fs;
use std::io::Write;

use flate2::Compression as Level;
use flate2::write::GzEncoder;
use tempfile::NamedTempFile;

use super::*;

const METADATA: &str = r#"{"name":"Test","version":"4.15.2","attribution":"OSM",
    "planetiler:osm:osmosisreplicationtime":"2027-01-01T04:00:00Z"}"#;
// Where the header keeps what the tests change.
const ROOT_LENGTH: usize = 16;
const METADATA_LENGTH: usize = 32;
const LEAF_LENGTH: usize = 48;
const DATA_LENGTH: usize = 64;
const TILE_COMPRESSION: usize = 98;
const TILE_TYPE: usize = 99;
const MAX_ZOOM: usize = 101;
const WEST: usize = 102;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Level::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// Entries are first tile, run (0 for a leaf directory), length and offset.
fn directory(entries: &[[u64; 4]]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut varint = |mut value: u64| {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    };
    varint(entries.len() as u64);
    let mut last = 0;
    for entry in entries {
        varint(entry[0] - last);
        last = entry[0];
    }
    entries.iter().for_each(|entry| varint(entry[1]));
    entries.iter().for_each(|entry| varint(entry[2]));
    entries.iter().for_each(|entry| varint(entry[3] + 1));
    gzip(&out)
}

/// A PMTiles 3 file of levels 0 to 1 from its four parts, all packed already.
fn assemble(root: &[u8], metadata: &[u8], leaves: &[u8], tiles: &[u8]) -> Vec<u8> {
    let mut out = b"PMTiles\x03".to_vec();
    let mut start = HEADER_BYTES as u64;
    for part in [root, metadata, leaves, tiles] {
        out.extend(start.to_le_bytes());
        out.extend((part.len() as u64).to_le_bytes());
        start += part.len() as u64;
    }
    out.extend([0; 24]); // counts, not read
    out.extend([1, 2, 2, 1, 0, 1]); // clustered, gzip, gzip, vector tiles, levels 0 to 1
    for degrees in [-66.5, 43.3, -59.6, 47.1] {
        out.extend(((degrees * 1e7) as i32).to_le_bytes());
    }
    out.extend([0; 9]); // centre, not read
    assert_eq!(out.len(), HEADER_BYTES);
    [&out, root, metadata, leaves, tiles].concat()
}

/// 0/0/0 is in the root directory; 1/0/0 and 1/0/1 share a tile in a leaf; 1/1/1 and 1/1/0 are absent.
fn valid() -> Vec<u8> {
    let (world, shared) = (gzip(b"world"), gzip(b"shared"));
    let leaf = directory(&[[1, 2, shared.len() as u64, world.len() as u64]]);
    let root = directory(&[[0, 1, world.len() as u64, 0], [1, 0, leaf.len() as u64, 0]]);
    assemble(
        &root,
        &gzip(METADATA.as_bytes()),
        &leaf,
        &[world, shared].concat(),
    )
}

/// A pack with one tile, 0/0/0, stored as given.
fn one_tile(tile: &[u8]) -> Vec<u8> {
    let root = directory(&[[0, 1, tile.len() as u64, 0]]);
    assemble(&root, &gzip(METADATA.as_bytes()), &[], tile)
}

fn with_metadata(metadata: &[u8]) -> Vec<u8> {
    let root = directory(&[[0, 1, 1, 0]]);
    assemble(&root, metadata, &[], b"x")
}

fn patched(at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut pack = valid();
    pack[at..at + bytes.len()].copy_from_slice(bytes);
    pack
}

fn saved(pack: &[u8]) -> NamedTempFile {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(pack).unwrap();
    file
}

fn open(pack: &[u8]) -> Result<Pack, Refusal> {
    Pack::open(saved(pack).path())
}

#[track_caller]
fn damaged<T>(result: Result<T, Refusal>, text: &str) {
    match result {
        Err(Refusal::Damaged(why)) => assert!(why.contains(text), "{why}"),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("accepted"),
    }
}

#[track_caller]
fn schema(pack: &[u8], text: &str) {
    match open(pack) {
        Err(Refusal::Schema(what)) => assert!(what.contains(text), "{what}"),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("accepted"),
    }
}

#[test]
fn a_valid_pack_says_what_it_is_and_gives_its_tiles() {
    fn shared_between_threads<T: Send + Sync>(_: &T) {}
    let bytes = valid();
    let pack = open(&bytes).unwrap();
    shared_between_threads(&pack);
    assert_eq!(
        *pack.info(),
        PackInfo {
            name: "Test".into(),
            bounds: [-66.5, 43.3, -59.6, 47.1],
            min_zoom: 0,
            max_zoom: 1,
            schema: "4.15.2".into(),
            data_time: "2027-01-01T04:00:00Z".into(),
            attribution: "OSM".into(),
            bytes: bytes.len() as u64,
        }
    );
    assert_eq!(pack.tile(0, 0, 0).unwrap().unwrap(), b"world");
    assert_eq!(pack.tile(1, 0, 0).unwrap().unwrap(), b"shared");
    assert_eq!(pack.tile(1, 0, 1).unwrap().unwrap(), b"shared");
    assert_eq!(pack.tile(1, 1, 1), Ok(None));
    assert_eq!(pack.tile(2, 0, 0), Ok(None));
    // Not a tile at all.
    assert_eq!(pack.tile(1, 2, 0), Ok(None));
    assert_eq!(pack.tile(255, 0, 0), Ok(None));
}

#[test]
fn tiles_stored_unpacked_are_read_too() {
    let mut bytes = one_tile(b"plain");
    bytes[TILE_COMPRESSION] = 1;
    let pack = open(&bytes).unwrap();
    assert_eq!(pack.tile(0, 0, 0).unwrap().unwrap(), b"plain");
}

#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    for path in [folder.path().to_owned(), folder.path().join("absent")] {
        assert!(matches!(Pack::open(&path), Err(Refusal::Unreadable(_))));
    }
}

#[test]
fn a_pack_cut_anywhere_is_refused() {
    let bytes = valid();
    for length in 0..bytes.len() {
        damaged(open(&bytes[..length]), "");
    }
}

#[test]
fn a_pack_cut_while_open_refuses_its_tiles() {
    let file = saved(&valid());
    let pack = Pack::open(file.path()).unwrap();
    file.as_file().set_len(HEADER_BYTES as u64).unwrap();
    damaged(pack.tile(0, 0, 0), "ends inside a tile");
    damaged(pack.tile(1, 0, 0), "ends inside a directory");
}

/// Every byte of a pack set to a few values: refused or read, never a panic.
#[test]
fn no_changed_byte_makes_it_panic() {
    let bytes = valid();
    let file = NamedTempFile::new().unwrap();
    for at in 0..bytes.len() {
        for value in [0, 1, 0x7f, 0x80, 0xff, bytes[at] ^ 1] {
            let mut changed = bytes.clone();
            changed[at] = value;
            fs::write(file.path(), &changed).unwrap();
            if let Ok(pack) = Pack::open(file.path()) {
                for (z, x, y) in [(0, 0, 0), (1, 0, 0), (1, 1, 1)] {
                    let _ = pack.tile(z, x, y);
                }
            }
        }
    }
}

#[test]
fn other_files_and_versions_are_refused_by_name() {
    damaged(open(b"GIF89a"), "magic");
    damaged(open(&patched(0, b"SQLite f")), "magic");
    damaged(open(&patched(0, b"PM\x02\0")), "PMTiles version 2");
    damaged(open(&patched(7, &[4])), "PMTiles version 4");
}

#[test]
fn other_tiles_and_schemas_are_refused_by_name() {
    schema(&patched(TILE_TYPE, &[2]), "Png");
    schema(&patched(TILE_COMPRESSION, &[3]), "Brotli");
    schema(&patched(MAX_ZOOM, &[16]), "0 to 16");
    schema(
        &with_metadata(&gzip(br#"{"name":"Old","version":"3.7.1"}"#)),
        "\"Old\" version 3.7.1",
    );
    schema(&with_metadata(&gzip(br#"{"version":"40.0"}"#)), "40.0");
    schema(&with_metadata(&gzip(br#"{"name":"Other"}"#)), "no version");
    schema(&with_metadata(&gzip(b"[]")), "no version");
}

#[test]
fn broken_metadata_and_bounds_are_refused() {
    damaged(open(&with_metadata(b"not gzip")), "metadata");
    damaged(open(&with_metadata(&gzip(b"{\"name\":"))), "metadata");
    damaged(open(&with_metadata(&gzip(&[b'['; 100_000]))), "metadata");
    damaged(open(&patched(WEST, &i32::MAX.to_le_bytes())), "bounds");
}

#[test]
fn absurd_lengths_are_refused() {
    for at in [ROOT_LENGTH, METADATA_LENGTH, LEAF_LENGTH, DATA_LENGTH] {
        for length in [u64::MAX, 1 << 40] {
            damaged(open(&patched(at, &length.to_le_bytes())), "past the end");
        }
    }
    // Also when the file is as large as it says: 8 GB here, with nothing in it.
    for (at, what) in [(ROOT_LENGTH, "directory"), (METADATA_LENGTH, "metadata")] {
        let file = saved(&patched(at, &(7_u64 << 30).to_le_bytes()));
        file.as_file().set_len(8 << 30).unwrap();
        damaged(Pack::open(file.path()), &format!("a {what} larger than"));
    }
    // A tile, then a leaf directory.
    for run in [1, 0] {
        let root = directory(&[[0, run, u64::from(u32::MAX), 0]]);
        let bytes = assemble(&root, &gzip(METADATA.as_bytes()), b"x", b"x");
        damaged(open(&bytes).unwrap().tile(0, 0, 0), "outside the pack");
    }
    let root = directory(&[[0, 1, 1, u64::MAX - 1]]);
    let bytes = assemble(&root, &gzip(METADATA.as_bytes()), &[], b"x");
    damaged(open(&bytes).unwrap().tile(0, 0, 0), "outside the pack");
}

#[test]
fn a_few_bytes_that_unpack_to_very_many_are_refused() {
    let tile = one_tile(&gzip(&vec![0; MAX_TILE + 1]));
    damaged(open(&tile).unwrap().tile(0, 0, 0), "a tile larger than");
    let largest = one_tile(&gzip(&vec![0; MAX_TILE]));
    assert_eq!(
        open(&largest)
            .unwrap()
            .tile(0, 0, 0)
            .unwrap()
            .unwrap()
            .len(),
        MAX_TILE
    );

    damaged(
        open(&with_metadata(&gzip(&vec![b' '; MAX_METADATA + 1]))),
        "a metadata larger than",
    );
    let root = gzip(&vec![0; MAX_DIRECTORY + 1]);
    let bytes = assemble(&root, &gzip(METADATA.as_bytes()), &[], &[]);
    damaged(open(&bytes), "a directory larger than");
}

#[test]
fn directories_in_a_circle_are_refused() {
    // The length of a leaf that points to itself is part of it, so look for the one that fits.
    let leaf = (1..100)
        .map(|length| directory(&[[0, 0, length, 0]]))
        .zip(1..)
        .find_map(|(leaf, length)| (leaf.len() == length).then_some(leaf))
        .unwrap();
    let bytes = assemble(&leaf, &gzip(METADATA.as_bytes()), &leaf, &[]);
    damaged(open(&bytes).unwrap().tile(0, 0, 0), "nested too deep");
}

/// Nova Scotia, `nova-scotia-20270101.pmtiles`, at the path in `DIONYSUS_TEST_PACK`; skipped without it.
#[test]
fn a_real_pack_is_read() {
    let Some(path) = std::env::var_os("DIONYSUS_TEST_PACK") else {
        return;
    };
    let pack = Pack::open(Path::new(&path)).unwrap();
    let info = pack.info();
    assert_eq!(info.name, "Protomaps Basemap");
    assert_eq!(info.bounds, [-66.5, 43.3, -59.6, 47.1]);
    assert_eq!((info.min_zoom, info.max_zoom), (0, 15));
    assert_eq!(info.schema, "4.15.2");
    assert_eq!(info.data_time, "2027-01-01T04:00:00Z");
    assert!(info.attribution.contains("OpenStreetMap"));
    assert_eq!(info.bytes, fs::metadata(&path).unwrap().len());

    let (lon, lat) = (-63.57_f64, 44.65_f64.to_radians());
    let across = (lon + 180.0) / 360.0;
    let down = (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0;
    for z in 0..=15 {
        let side = f64::from(1_u32 << z);
        let (x, y) = ((across * side) as u32, (down * side) as u32);
        let tile = pack.tile(z, x, y).unwrap().unwrap();
        assert!(!tile.is_empty() && !tile.starts_with(&[0x1f, 0x8b]), "{z}");
        // Layers, field 3 of a vector tile, are all it holds.
        assert_eq!(tile[0], 0x1a, "{z}");
    }
    // Florence.
    assert_eq!(pack.tile(12, 2176, 1493), Ok(None));
}
