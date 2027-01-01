//! The application's map packs (ADR-037 decisions 7 and 8): PMTiles files a person added, kept in
//! its data folder, `<data>/dionysus/<component>/maps`, and read there in place. Adding one checks
//! it and copies it in; removing one deletes its file. The Settings page shows them
//! ([`crate::settings_page`]); a map takes [`MapPacks::packs`] as its ground.

use dionysus_map_pack::{Pack, Refusal};
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The packs that opened, and those that did not.
#[derive(Default)]
pub struct Packs {
    pub open: Vec<Arc<Pack>>,
    /// The file of each pack in `open`, in the same order.
    pub files: Vec<PathBuf>,
    /// File names, and why each was refused.
    pub refused: Vec<(String, Refusal)>,
}

impl Packs {
    /// Opens `files` where they are.
    pub fn read(files: impl IntoIterator<Item = PathBuf>) -> Packs {
        let mut packs = Packs::default();
        for file in files {
            match Pack::open(&file) {
                Ok(pack) => {
                    packs.open.push(Arc::new(pack));
                    packs.files.push(file);
                }
                Err(why) => packs.refused.push((name(&file), why)),
            }
        }
        packs
    }
}

/// A file's name, to show.
pub fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The data folder's `dionysus/<component>/maps`: under `$XDG_DATA_HOME`, else `~/.local/share`;
/// under `%APPDATA%` on Windows. `None` when there is none, or when the component is not a plain name.
pub fn folder(component: &str) -> Option<PathBuf> {
    folder_by(|key| std::env::var_os(key), cfg!(windows), component)
}

fn folder_by(var: impl Fn(&str) -> Option<OsString>, windows: bool, component: &str) -> Option<PathBuf> {
    let dir = |key: &str| var(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if windows { dir("APPDATA") } else { dir("XDG_DATA_HOME").or_else(|| dir("HOME").map(|h| h.join(".local/share"))) };
    Some(crate::settings::of_component(base?, component)?.join("maps"))
}

fn is_pack(file: &Path) -> bool {
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("pmtiles"))
}

/// The packs in `folder`, by file name; a folder that is not there yet has none.
pub fn list(folder: &Path) -> Packs {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Packs::default(),
        Err(e) => return Packs { refused: vec![(folder.display().to_string(), Refusal::Unreadable(e.to_string()))], ..Packs::default() },
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| is_pack(p)).collect();
    files.sort();
    Packs::read(files)
}

/// Checks the pack `from` and copies it into `folder`: its new place, and the pack opened there.
/// Otherwise why not, in words, and nothing of it stays behind. A file of its name that is there
/// already is refused, or with `replace` gives way once the new one is whole.
pub fn add(folder: &Path, from: &Path, replace: bool) -> Result<(PathBuf, Pack), String> {
    Pack::open(from).map_err(|why| why.to_string())?;
    if !is_pack(from) {
        return Err("its name does not end in .pmtiles".into());
    }
    let to = folder.join(from.file_name().unwrap_or_default());
    free(&to, replace)?;
    let source = File::open(from).map_err(|e| e.to_string())?;
    let pack = store(source, folder, &to, replace)?;
    Ok((to, pack))
}

fn free(to: &Path, replace: bool) -> Result<(), String> {
    if !replace && to.symlink_metadata().is_ok() { Err("a map file of this name is already on this device".into()) } else { Ok(()) }
}

/// Copies under a temporary name that no list takes for a pack, and renames once it is whole.
fn store(mut source: impl Read, folder: &Path, to: &Path, replace: bool) -> Result<Pack, String> {
    let io = |e: std::io::Error| format!("it could not be copied: {e}");
    std::fs::create_dir_all(folder).map_err(io)?;
    clear(folder);
    let part = folder.join(format!(".{}.part", std::process::id()));
    let copy = |source: &mut dyn Read| {
        let mut out = File::create(&part)?;
        // Tells another window of this application that the copy is alive; see `clear`.
        let _ = out.try_lock();
        std::io::copy(source, &mut out)?;
        out.sync_all()
    };
    let stored = copy(&mut source).map_err(io).and_then(|()| {
        let pack = Pack::open(&part).map_err(|why| why.to_string())?;
        free(to, replace)?;
        std::fs::rename(&part, to).map_err(io)?;
        Ok(pack)
    });
    if stored.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    stored
}

/// Deletes what is left of a copy whose application was closed meanwhile. One under way is locked.
fn clear(folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()) {
        if file.extension().is_some_and(|e| e == "part") && File::open(&file).is_ok_and(|f| f.try_lock().is_ok()) {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Deletes the pack `file`. One that is gone already is no failure.
pub fn remove(file: &Path) -> std::io::Result<()> {
    std::fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

type Added = Result<(PathBuf, Pack), String>;

/// The application's packs and what the Settings page does with them.
#[derive(Default)]
pub struct MapPacks {
    /// Where they are kept; `None` when this device has no data folder.
    pub folder: Option<PathBuf>,
    pub packs: Packs,
    /// The name of the file being copied in.
    pub copying: Option<String>,
    /// The file whose removal waits for the person's confirmation.
    pub removing: Option<PathBuf>,
    /// The picked file whose name is in the folder already, waiting for the same.
    pub replacing: Option<PathBuf>,
    /// The copy under way takes an older file's place.
    replaces: bool,
    /// One line the page shows: what could not be added or removed, and why.
    pub notice: Option<String>,
    added: Arc<Mutex<Option<Added>>>,
    wake: Option<rune::Waker>,
}

impl MapPacks {
    /// Opens the packs in `folder`.
    pub fn open(folder: Option<PathBuf>) -> MapPacks {
        MapPacks { packs: folder.as_deref().map(list).unwrap_or_default(), folder, ..MapPacks::default() }
    }

    /// `wake` has the window take a finished copy.
    pub fn set_wake(&mut self, wake: rune::Waker) {
        self.wake = Some(wake);
    }

    /// Adds the pack `from`; asks first when a file of its name is there already.
    pub fn add(&mut self, from: PathBuf) {
        let clash = |folder: &PathBuf| is_pack(&from) && folder.join(from.file_name().unwrap_or_default()).symlink_metadata().is_ok();
        if self.copying.is_none() && self.folder.as_ref().is_some_and(clash) {
            self.replacing = Some(from);
        } else {
            self.start(from, false);
        }
    }

    /// The confirmed replacement.
    pub fn confirm_replace(&mut self) {
        if let Some(from) = self.replacing.take() {
            self.start(from, true);
        }
    }

    /// Copies on a thread of its own: a pack takes hundreds of megabytes.
    fn start(&mut self, from: PathBuf, replace: bool) {
        let Some(folder) = self.folder.clone().filter(|_| self.copying.is_none()) else { return };
        (self.copying, self.notice, self.replaces) = (Some(name(&from)), None, replace);
        let (added, wake) = (self.added.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let answer = add(&folder, &from, replace);
            *added.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    /// Takes a finished copy; true when there was one.
    pub fn poll(&mut self) -> bool {
        let Some(answer) = self.added.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
        let file = self.copying.take().unwrap_or_default();
        match answer {
            Ok((path, pack)) => {
                self.forget(&path);
                let at = self.packs.files.partition_point(|f| *f < path);
                self.packs.files.insert(at, path);
                self.packs.open.insert(at, Arc::new(pack));
            }
            Err(why) => self.notice = Some(format!("{file} was not {}: {why}.", if self.replaces { "replaced" } else { "added" })),
        }
        true
    }

    /// The confirmed removal.
    pub fn confirm_remove(&mut self) {
        let Some(file) = self.removing.take() else { return };
        self.notice = remove(&file).err().map(|e| format!("{} could not be removed: {e}.", name(&file)));
        if self.notice.is_none() {
            self.forget(&file);
        }
    }

    /// The file listed as unusable under `shown`, which may not spell a name that is not Unicode.
    pub fn refused_file(&self, shown: &str) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        let found = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).find(|f| name(f) == shown);
        Some(found.unwrap_or_else(|| folder.join(shown)))
    }

    /// Takes `file` off the list, usable or not; its pack closes with the last map that draws it.
    fn forget(&mut self, file: &Path) {
        if let Some(at) = self.packs.files.iter().position(|f| f == file) {
            self.packs.files.remove(at);
            self.packs.open.remove(at);
        } else if let Some(at) = self.packs.refused.iter().position(|(f, _)| *f == name(file)) {
            self.packs.refused.remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiny_pack;

    const NOVA_SCOTIA: [f64; 4] = [-66.5, 43.3, -59.6, 47.1];

    /// An empty scratch directory: what is picked in `from`, what is kept in `maps`.
    fn scratch(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("dionysus-map-packs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (dir.join("from"), dir.join("maps"), dir)
    }

    fn inside(folder: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| name(&e.path())).collect();
        all.sort();
        all
    }

    #[test]
    fn the_folder_is_the_data_folders_by_component() {
        let has = |set: &'static [(&str, &str)]| move |key: &str| set.iter().find(|(k, _)| *k == key).map(|(_, v)| OsString::from(v));
        let all = has(&[("XDG_DATA_HOME", "/data"), ("HOME", "/home/a"), ("APPDATA", "/roaming")]);
        assert_eq!(folder_by(all, false, "films"), Some("/data/dionysus/films/maps".into()));
        assert_eq!(folder_by(all, true, "films"), Some("/roaming/dionysus/films/maps".into()));
        let home = has(&[("XDG_DATA_HOME", "relative"), ("HOME", "/home/a")]);
        assert_eq!(folder_by(home, false, "films"), Some("/home/a/.local/share/dionysus/films/maps".into()));
        assert_eq!(folder_by(home, true, "films"), None);
        assert_eq!(folder_by(all, false, "../films"), None);
    }

    #[test]
    fn an_added_pack_is_copied_listed_and_removed() {
        let (from, maps, dir) = scratch("add");
        assert!(list(&maps).open.is_empty(), "no folder yet");
        let picked = tiny_pack::write(&from, "nova-scotia", NOVA_SCOTIA, "4.15.2");
        let (path, pack) = add(&maps, &picked, false).unwrap();
        assert_eq!((path.clone(), pack.info().bounds), (maps.join("nova-scotia.pmtiles"), NOVA_SCOTIA));
        assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&picked).unwrap());
        assert_eq!(inside(&maps), ["nova-scotia.pmtiles"], "no temporary file stays");
        let packs = list(&maps);
        assert_eq!((packs.files, packs.open.len(), packs.refused.len()), (vec![path.clone()], 1, 0));
        remove(&path).unwrap();
        assert!(inside(&maps).is_empty() && picked.exists());
        remove(&path).expect("gone already");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_refused_file_is_not_copied() {
        let (from, maps, dir) = scratch("refuse");
        let old = tiny_pack::write(&from, "old-harbour", NOVA_SCOTIA, "3.7.0");
        assert_eq!(add(&maps, &old, false).err().unwrap(), "not a Protomaps basemap 4 pack: \"old-harbour\" version 3.7.0");
        let other = from.join("nova-scotia.bin");
        std::fs::rename(tiny_pack::write(&from, "nova-scotia", NOVA_SCOTIA, "4.15.2"), &other).unwrap();
        assert!(add(&maps, &other, false).err().unwrap().contains(".pmtiles"), "it would never be listed");
        assert!(add(&maps, &from.join("missing.pmtiles"), false).is_err() && add(&maps, &from, false).is_err());
        assert!(!maps.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_pack_of_the_same_name_is_not_overwritten() {
        let (from, maps, dir) = scratch("clash");
        add(&maps, &tiny_pack::write(&from, "harbour", NOVA_SCOTIA, "4.15.2"), false).unwrap();
        let other = tiny_pack::write(&from, "harbour", [0.0, 0.0, 1.0, 1.0], "4.15.2");
        assert!(add(&maps, &other, false).err().unwrap().contains("already on this device"));
        assert_eq!(list(&maps).open[0].info().bounds, NOVA_SCOTIA);
        assert_eq!(inside(&maps), ["harbour.pmtiles"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Waits for the copy under way, as the window's `poll` does.
    fn finish(packs: &mut MapPacks) {
        for _ in 0..500 {
            if packs.poll() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the copy never ended");
    }

    const ELSEWHERE: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

    #[test]
    fn a_confirmed_replacement_takes_the_old_packs_place_and_closes_it() {
        let (from, maps, dir) = scratch("replace");
        tiny_pack::write(&maps, "a", NOVA_SCOTIA, "4.15.2");
        tiny_pack::write(&maps, "harbour", NOVA_SCOTIA, "4.15.2");
        tiny_pack::write(&maps, "old", NOVA_SCOTIA, "3.7.0");
        let mut packs = MapPacks::open(Some(maps.clone()));
        let old = Arc::downgrade(&packs.packs.open[1]);
        let picked = tiny_pack::write(&from, "harbour", ELSEWHERE, "4.15.2");
        packs.add(picked.clone());
        assert!(packs.copying.is_none() && packs.replacing == Some(picked), "it asks first");
        packs.confirm_replace();
        assert!(packs.copying.is_some() && old.upgrade().is_some(), "the old one serves until the new one is whole");
        finish(&mut packs);
        assert_eq!((packs.packs.files.len(), packs.packs.open[1].info().bounds, packs.notice.as_deref()), (2, ELSEWHERE, None));
        assert!(old.upgrade().is_none(), "the old file is closed");
        // One that could not be used gives way too.
        packs.add(tiny_pack::write(&from, "old", ELSEWHERE, "4.15.2"));
        packs.confirm_replace();
        finish(&mut packs);
        assert_eq!((packs.packs.files.len(), packs.packs.refused.len()), (3, 0));
        assert_eq!((list(&maps).open[1].info().bounds, inside(&maps)), (ELSEWHERE, vec!["a.pmtiles".into(), "harbour.pmtiles".into(), "old.pmtiles".into()]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_replacement_that_is_refused_or_breaks_off_keeps_the_old_pack() {
        let (from, maps, dir) = scratch("replace-not");
        let kept = tiny_pack::write(&maps, "harbour", NOVA_SCOTIA, "4.15.2");
        let before = std::fs::read(&kept).unwrap();
        let mut packs = MapPacks::open(Some(maps.clone()));
        packs.add(tiny_pack::write(&from, "harbour", ELSEWHERE, "3.7.0"));
        packs.confirm_replace();
        finish(&mut packs);
        assert_eq!(packs.notice.as_deref(), Some("harbour.pmtiles was not replaced: not a Protomaps basemap 4 pack: \"harbour\" version 3.7.0."));
        assert_eq!((packs.packs.files.len(), packs.packs.open[0].info().bounds), (1, NOVA_SCOTIA));
        let new = std::fs::read(tiny_pack::write(&from, "harbour", ELSEWHERE, "4.15.2")).unwrap();
        let half = &new[..new.len() / 2];
        assert!(store(half.chain(Pulled), &maps, &kept, true).is_err() && store(half, &maps, &kept, true).is_err());
        assert_eq!((std::fs::read(&kept).unwrap(), inside(&maps)), (before, vec!["harbour.pmtiles".into()]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_used_is_removed() {
        let (_, maps, dir) = scratch("remove-refused");
        tiny_pack::write(&maps, "harbour", NOVA_SCOTIA, "4.15.2");
        tiny_pack::write(&maps, "old", NOVA_SCOTIA, "3.7.0");
        #[cfg(target_os = "linux")]
        std::fs::write(maps.join(<OsString as std::os::unix::ffi::OsStringExt>::from_vec(b"\xff.pmtiles".to_vec())), "no map").unwrap();
        let mut packs = MapPacks::open(Some(maps.clone()));
        while let Some((shown, _)) = packs.packs.refused.first() {
            let (shown, left) = (shown.clone(), packs.packs.refused.len());
            packs.removing = packs.refused_file(&shown);
            packs.confirm_remove();
            assert_eq!((packs.packs.refused.len(), packs.notice.as_deref()), (left - 1, None));
        }
        assert_eq!((inside(&maps), packs.packs.files.len()), (vec!["harbour.pmtiles".into()], 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A source that fails.
    struct Pulled;
    impl Read for Pulled {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("the stick was pulled out"))
        }
    }

    #[test]
    fn a_copy_that_breaks_off_leaves_nothing() {
        let (from, maps, dir) = scratch("broken");
        let bytes = std::fs::read(tiny_pack::write(&from, "harbour", NOVA_SCOTIA, "4.15.2")).unwrap();
        let (half, to) = (&bytes[..bytes.len() / 2], maps.join("harbour.pmtiles"));
        assert_eq!(store(half.chain(Pulled), &maps, &to, false).err().unwrap(), "it could not be copied: the stick was pulled out");
        assert!(inside(&maps).is_empty());
        assert!(store(half, &maps, &to, false).is_err(), "a copy that ends early is no pack");
        assert!(inside(&maps).is_empty());
        // The application was closed during a copy, and another window is at one now.
        std::fs::write(maps.join(".1.part"), half).unwrap();
        let alive = File::create(maps.join(".2.part")).unwrap();
        alive.lock().unwrap();
        assert!(list(&maps).open.is_empty() && list(&maps).refused.is_empty());
        store(&bytes[..], &maps, &to, false).unwrap();
        assert_eq!(inside(&maps), [".2.part", "harbour.pmtiles"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_pack_is_listed_with_its_reason_beside_a_good_one() {
        let (_, maps, dir) = scratch("damaged");
        let good = tiny_pack::write(&maps, "nova-scotia", NOVA_SCOTIA, "4.15.2");
        let bytes = std::fs::read(&good).unwrap();
        std::fs::write(maps.join("cut.pmtiles"), &bytes[..bytes.len() - 5]).unwrap();
        std::fs::write(maps.join("notes.txt"), "not a map").unwrap();
        let packs = list(&maps);
        assert_eq!(packs.files, [good]);
        assert_eq!(packs.refused.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["cut.pmtiles"]);
        assert!(matches!(packs.refused[0].1, Refusal::Damaged(_)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
