//! A [`DiagramStore`] in files, so saved diagrams outlive a restart (ADR-023 step 8). The
//! durability mechanics are Dafrion's (`dafrion-server/src/diagram/store.rs`, Dafrion 584487a),
//! moved here behind the byte-level store interface:
//!
//! - one file per key, named from the SHA-256 of the key, so no IRI reaches the file system;
//! - a new file is published create-new (temporary file, fsync, hard link, directory fsync),
//!   so two writers can never both create it;
//! - a replacement is compare-and-swap on the bytes read, under a lock, then an atomic rename
//!   and a directory fsync;
//! - files are bounded in size, and temporary files never end in the store's suffix, so an
//!   abandoned write is never read as a diagram.
//!
//! What a file holds is the caller's (view state, membership). Dafrion's `*.view.json` files
//! hold its own document; this store names its files `diagram-<hash>.state.json` so neither
//! inventory reads the other's.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use serde::{Deserialize, Serialize};

use crate::id::ViewId;
use crate::source::{
    MemoryModel, MemoryModelSource, ModelElementV1, ModelProposalAnswer, ModelProposalRequest,
    ModelRelationshipV1, ModelRule, ModelSource,
};
use crate::store::{DiagramStore, StoreFailure};

/// Largest accepted file, as Dafrion's.
pub const MAX_STORED_FILE_BYTES: u64 = 16 * 1024 * 1024;

const SUFFIX: &str = ".state.json";

/// Saved diagram documents in a directory, created on first write. One instance serializes its
/// replacements; publication of a new file is atomic on its own, across instances too.
#[derive(Debug)]
pub struct FileDiagramStore {
    root: PathBuf,
    lock: Mutex<()>,
}

impl FileDiagramStore {
    /// Uses directory `root`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            lock: Mutex::new(()),
        }
    }

    /// The directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The file that holds `key`.
    #[must_use]
    pub fn path_for(&self, key: &ViewId) -> PathBuf {
        let digest: String = Sha256::digest(key.as_str().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.root.join(format!("diagram-{}{SUFFIX}", &digest[..32]))
    }
}

fn io(path: &Path, e: impl std::fmt::Display) -> StoreFailure {
    StoreFailure(format!("{}: {e}", path.display()))
}

impl DiagramStore for FileDiagramStore {
    fn read(&self, view: &ViewId) -> Result<Option<Vec<u8>>, StoreFailure> {
        read_bounded(&self.path_for(view))
    }

    fn swap(
        &self,
        view: &ViewId,
        expected: Option<&[u8]>,
        bytes: Vec<u8>,
    ) -> Result<bool, StoreFailure> {
        let path = self.path_for(view);
        if bytes.len() as u64 > MAX_STORED_FILE_BYTES {
            return Err(io(
                &path,
                format!("would exceed {MAX_STORED_FILE_BYTES} bytes"),
            ));
        }
        // Bounded critical section: local file I/O only.
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let current = read_bounded(&path)?;
        if current.as_deref() != expected {
            return Ok(false);
        }
        create_durable_directory(&self.root)?;
        let temporary = temporary_path(&path)?;
        write_synced(&temporary, &bytes)?;
        let published = if current.is_none() {
            // Create-new: another process that published first wins, and this one is told.
            match fs::hard_link(&temporary, &path) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(io(&path, e)),
            }
        } else {
            fs::rename(&temporary, &path)
                .map(|()| true)
                .map_err(|e| io(&path, e))
        };
        let _ = fs::remove_file(&temporary);
        let published = published?;
        if published {
            sync_directory(&self.root)?;
        }
        Ok(published)
    }
}

/// A host's model kept in one file: a [`MemoryModelSource`] whose every accepted change is
/// written there, with its revision, before the answer is given. If the write fails the change
/// is undone and the failure reported, so an accepted change is always on disk.
#[derive(Debug)]
pub struct FileModelSource {
    inner: MemoryModelSource,
    path: PathBuf,
    // Held across change, write and undo, so writes land in revision order and an undo never
    // takes back another proposal's accepted change.
    lock: Mutex<()>,
}

/// The file's content.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedModelV1 {
    revision: u64,
    model: MemoryModel,
}

impl FileModelSource {
    /// The model saved at `path`, or `initial()` at revision 1 when nothing is saved there yet.
    pub fn open(
        path: impl Into<PathBuf>,
        initial: impl FnOnce() -> MemoryModel,
        namespace: &str,
        rule: ModelRule,
    ) -> Result<FileModelSource, StoreFailure> {
        let path = path.into();
        let inner = match read_bounded(&path)? {
            Some(bytes) => {
                let saved: SavedModelV1 =
                    serde_json::from_slice(&bytes).map_err(|e| io(&path, e))?;
                MemoryModelSource::at_revision(saved.model, namespace, rule, saved.revision)
            }
            None => MemoryModelSource::new(initial(), namespace, rule),
        };
        Ok(FileModelSource {
            inner,
            path,
            lock: Mutex::new(()),
        })
    }
}

impl ModelSource for FileModelSource {
    fn revision(&self) -> Result<String, StoreFailure> {
        self.inner.revision()
    }
    fn elements(&self, iris: &[String]) -> Result<Vec<ModelElementV1>, StoreFailure> {
        self.inner.elements(iris)
    }
    fn relationships_among(
        &self,
        iris: &[String],
    ) -> Result<Vec<ModelRelationshipV1>, StoreFailure> {
        self.inner.relationships_among(iris)
    }
    fn search(&self, text: &str, limit: usize) -> Result<Vec<ModelElementV1>, StoreFailure> {
        self.inner.search(text, limit)
    }
    fn propose(&self, request: &ModelProposalRequest) -> Result<ModelProposalAnswer, StoreFailure> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (before, revision) = self.inner.snapshot_at();
        let answer = self.inner.propose(request)?;
        if matches!(answer, ModelProposalAnswer::Accepted { .. }) {
            let (model, revision_now) = self.inner.snapshot_at();
            let written = serde_json::to_vec_pretty(&SavedModelV1 {
                revision: revision_now,
                model,
            })
            .map_err(|e| io(&self.path, e))
            .and_then(|bytes| write_file_durably(&self.path, &bytes));
            if let Err(e) = written {
                self.inner.restore(before, revision);
                return Err(e);
            }
        }
        Ok(answer)
    }
}

/// Writes `bytes` to `path` durably, replacing what is there: a temporary file, fsync, an
/// atomic rename and a directory fsync. For a host's own files beside its diagrams.
pub fn write_file_durably(path: &Path, bytes: &[u8]) -> Result<(), StoreFailure> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    create_durable_directory(directory)?;
    let temporary = temporary_path(path)?;
    write_synced(&temporary, bytes)?;
    if let Err(e) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(io(path, e));
    }
    sync_directory(directory)
}

/// The bytes of `path`, `None` when it does not exist; refused past the size bound.
pub fn read_bounded(path: &Path) -> Result<Option<Vec<u8>>, StoreFailure> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(path, e)),
    };
    let mut bytes = Vec::new();
    file.take(MAX_STORED_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io(path, e))?;
    if bytes.len() as u64 > MAX_STORED_FILE_BYTES {
        return Err(io(path, format!("exceeds {MAX_STORED_FILE_BYTES} bytes")));
    }
    Ok(Some(bytes))
}

fn temporary_path(path: &Path) -> Result<PathBuf, StoreFailure> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| io(path, e))?
        .as_nanos();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("diagram");
    // Never ends in the store's suffix, so readers ignore abandoned writes.
    Ok(path.with_file_name(format!(".{name}.tmp-{}-{nonce}", std::process::id())))
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), StoreFailure> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| io(path, e))?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(io(path, e));
    }
    Ok(())
}

fn create_durable_directory(path: &Path) -> Result<(), StoreFailure> {
    if path.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(path).map_err(|e| io(path, e))?;
    sync_directory(path)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        sync_directory(parent)?;
    }
    Ok(())
}

fn sync_directory(path: &Path) -> Result<(), StoreFailure> {
    fs::File::open(path)
        .and_then(|d| d.sync_all())
        .map_err(|e| io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{
        DiagramPinV1, DiagramStateUpdateRequest, DiagramViewStateV1, read_diagram_state,
        update_diagram_state,
    };

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "digitalrust-files-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    const VIEW: &str = "urn:digitalrust:customer-inquiry:diagram:flow";

    fn save(
        store: &dyn DiagramStore,
        expected: &str,
        x: f64,
    ) -> Result<String, crate::DiagramStateError> {
        let request = DiagramStateUpdateRequest {
            schema_version: "1.0".into(),
            iri: VIEW.into(),
            expected_version: expected.into(),
            state: DiagramViewStateV1 {
                pins: vec![DiagramPinV1 {
                    occurrence_id: format!("{VIEW}:node:abc"),
                    x,
                    y: 0.0,
                }],
                hidden: vec![],
                collapsed: vec![],
            },
        };
        update_diagram_state(store, &request).map(|r| r.version)
    }

    #[test]
    fn saved_state_outlives_the_store_and_stale_writers_are_refused() {
        let dir = scratch("restart");
        assert_eq!(
            read_diagram_state(&FileDiagramStore::new(&dir), VIEW)
                .unwrap()
                .version,
            "",
            "a missing directory is an empty store"
        );
        let first = save(&FileDiagramStore::new(&dir), "", 1.0).unwrap();
        // A new store on the same directory: as after a restart.
        let reopened = FileDiagramStore::new(&dir);
        let read = read_diagram_state(&reopened, VIEW).unwrap();
        assert_eq!(
            (read.version.as_str(), read.state.pins[0].x),
            (first.as_str(), 1.0)
        );
        assert!(
            matches!(
                save(&reopened, "", 2.0),
                Err(crate::DiagramStateError::Conflict { .. })
            ),
            "never saved is stale now"
        );
        let second = save(&reopened, &first, 2.0).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            read_diagram_state(&FileDiagramStore::new(&dir), VIEW)
                .unwrap()
                .state
                .pins[0]
                .x,
            2.0
        );
        // Only the store's own files are there; no IRI in a file name.
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(
            names.len() == 1 && names[0].starts_with("diagram-") && names[0].ends_with(SUFFIX),
            "{names:?}"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_stores_cannot_both_create_and_abandoned_writes_are_ignored() {
        let dir = scratch("race");
        let (a, b) = (FileDiagramStore::new(&dir), FileDiagramStore::new(&dir));
        let key = ViewId::new(VIEW).unwrap();
        assert!(a.swap(&key, None, b"one".to_vec()).unwrap());
        assert!(
            !b.swap(&key, None, b"two".to_vec()).unwrap(),
            "the second creator is told"
        );
        assert_eq!(b.read(&key).unwrap().as_deref(), Some(&b"one"[..]));
        // A writer that died after writing its temporary file left nothing a reader sees.
        fs::write(
            dir.join(format!(
                ".{}.tmp-1-1",
                a.path_for(&key).file_name().unwrap().to_str().unwrap()
            )),
            b"half",
        )
        .unwrap();
        assert_eq!(a.read(&key).unwrap().as_deref(), Some(&b"one"[..]));
        let big = vec![b' '; MAX_STORED_FILE_BYTES as usize + 1];
        assert!(a.swap(&key, Some(b"one"), big).is_err());
        // A model source in a file: an accepted change outlives the source; a refused one is
        // never written.
        let path = dir.join("model").join("model.json");
        let initial = || MemoryModel {
            elements: vec![ModelElementV1 {
                iri: "urn:x:a".into(),
                kind: "urn:x:K".into(),
                label: "A".into(),
                properties: Default::default(),
            }],
            relationships: vec![],
        };
        let src = FileModelSource::open(
            &path,
            initial,
            "urn:digitalrust:x",
            crate::source::allow_all,
        )
        .unwrap();
        let ask = |src: &FileModelSource, rev: &str, label: &str| {
            src.propose(&ModelProposalRequest {
                schema_version: "1.0".into(),
                expected_revision: rev.into(),
                proposal: crate::ModelProposalV1::CreateElement {
                    element_kind: "urn:x:K".into(),
                    label: label.into(),
                },
            })
            .unwrap()
        };
        assert!(matches!(
            ask(&src, "1", "B"),
            ModelProposalAnswer::Accepted { .. }
        ));
        assert!(matches!(
            ask(&src, "1", "C"),
            ModelProposalAnswer::Refused { .. }
        ));
        let again = FileModelSource::open(
            &path,
            || panic!("the saved model is read"),
            "urn:digitalrust:x",
            crate::source::allow_all,
        )
        .unwrap();
        assert_eq!(
            (
                again.revision().unwrap().as_str(),
                again.search("", 9).unwrap().len()
            ),
            ("2", 2)
        );
        let model = dir.join("model.json");
        write_file_durably(&model, b"{}").unwrap();
        write_file_durably(&model, b"{\"a\":1}").unwrap();
        assert_eq!(
            read_bounded(&model).unwrap().as_deref(),
            Some(&b"{\"a\":1}"[..])
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn concurrent_accepted_changes_are_written_in_revision_order() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = scratch("concurrent");
        let path = dir.join("model.json");
        let src = FileModelSource::open(
            &path,
            MemoryModel::default,
            "urn:digitalrust:x",
            crate::source::allow_all,
        )
        .unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            // The saved revision never goes back while proposals race.
            let watcher = scope.spawn(|| {
                let mut last = 0;
                while !done.load(Ordering::Relaxed) {
                    if let Some(bytes) = read_bounded(&path).unwrap() {
                        let saved: SavedModelV1 = serde_json::from_slice(&bytes).unwrap();
                        assert!(saved.revision >= last, "{} after {last}", saved.revision);
                        last = saved.revision;
                    }
                }
            });
            let proposers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        let mut accepted = 0;
                        while accepted < 25 {
                            let answer = src
                                .propose(&ModelProposalRequest {
                                    schema_version: "1.0".into(),
                                    expected_revision: src.revision().unwrap(),
                                    proposal: crate::ModelProposalV1::CreateElement {
                                        element_kind: "urn:x:K".into(),
                                        label: "E".into(),
                                    },
                                })
                                .unwrap();
                            if matches!(answer, ModelProposalAnswer::Accepted { .. }) {
                                accepted += 1;
                            }
                        }
                    })
                })
                .collect();
            for p in proposers {
                p.join().unwrap();
            }
            done.store(true, Ordering::Relaxed);
            watcher.join().unwrap();
        });
        let saved: SavedModelV1 =
            serde_json::from_slice(&read_bounded(&path).unwrap().unwrap()).unwrap();
        assert_eq!((saved.revision, saved.model.elements.len()), (201, 200));
        fs::remove_dir_all(&dir).unwrap();
    }
}
