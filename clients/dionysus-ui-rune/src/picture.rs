//! Images a value points at (`Display::Image`, ADR-019): read off the UI thread with a byte cap,
//! decoded by Rune's `ImageCache` with pixel limits, and kept per location for the session.

use rune::{ImageCache, ImageLimits, Pixels};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The largest image file read: 10 MiB.
pub const MAX_BYTES: u64 = 10 * 1024 * 1024;
/// The largest image decoded: 4096 pixels a side, 16 megapixels.
pub const LIMITS: ImageLimits = ImageLimits::new().with_max_side(4096).with_max_pixels(4096 * 4096);

/// Where one location's image is.
#[derive(Clone)]
pub enum Picture {
    /// Being read or decoded.
    Loading,
    /// Read; Rune decodes it on its own workers.
    Read(rune::Image),
    /// Why it cannot be shown, in words.
    Failed(String),
}

/// What a view shows for a location now.
pub enum Shown {
    Loading,
    Loaded(Pixels),
    Failed(String),
}

/// The session's images by location. Only the view reads it; loading never blocks a frame.
pub struct Pictures {
    cache: Arc<ImageCache>,
    wake: rune::Waker,
    pub(crate) entries: Arc<Mutex<HashMap<String, Picture>>>,
}

impl Default for Pictures {
    fn default() -> Pictures {
        Pictures::new(Arc::new(|| {}))
    }
}

impl Pictures {
    /// `wake` redraws the window once an image is read or decoded.
    pub fn new(wake: rune::Waker) -> Pictures {
        Pictures { cache: Arc::new(ImageCache::new(wake.clone())), wake, entries: Arc::default() }
    }

    /// The image at `location`; the first ask starts reading it on its own thread.
    pub fn get(&self, location: &str) -> Shown {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let picture = entries.entry(location.to_owned()).or_insert_with(|| {
            let (entries, cache, wake, at) = (self.entries.clone(), self.cache.clone(), self.wake.clone(), location.to_owned());
            // shortcut: one short-lived thread per new location; use a bounded pool if lists of
            // hundreds of distinct images ever show at once.
            std::thread::spawn(move || {
                let picture = match read(&at) {
                    Ok(bytes) => Picture::Read(cache.load_with_limits(bytes, LIMITS)),
                    Err(why) => Picture::Failed(why),
                };
                entries.lock().unwrap_or_else(|e| e.into_inner()).insert(at, picture);
                wake();
            });
            Picture::Loading
        });
        match picture {
            Picture::Loading => Shown::Loading,
            Picture::Failed(why) => Shown::Failed(why.clone()),
            Picture::Read(image) => match image.error() {
                Some(e) => Shown::Failed(format!("not an image this client can show: {}", e.0)),
                None if image.is_ready() => Shown::Loaded(image.pixels().clone()),
                None => Shown::Loading,
            },
        }
    }
}

/// The file a location names: a path, or a `file://` URL on this computer.
// shortcut: web addresses are not fetched (the client's HTTP transport only calls operations and
// has no TLS); fetch their bytes here once it can.
pub fn path_of(location: &str) -> Result<PathBuf, String> {
    if let Some(rest) = location.strip_prefix("file://") {
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        if !path.starts_with('/') {
            return Err("a file URL of another computer is not read".into());
        }
        return decode(path).map(PathBuf::from).ok_or_else(|| "the file URL is not valid".into());
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Err("images on the web are not loaded yet; only files on this computer".into());
    }
    if location.contains("://") {
        return Err("only a path or a file:// URL is read".into());
    }
    Ok(PathBuf::from(location))
}

/// `%20` and the like in a URL's path, as UTF-8.
fn decode(path: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// The bytes at `location`, at most [`MAX_BYTES`].
fn read(location: &str) -> Result<Vec<u8>, String> {
    let path = path_of(location)?;
    let file = std::fs::File::open(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "no such file".to_owned(),
        _ => format!("the file cannot be read: {e}"),
    })?;
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err("a folder, not a file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| format!("the file cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("larger than {} MB", MAX_BYTES / (1024 * 1024)));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_is_a_path_or_a_file_url() {
        assert_eq!(path_of("/tmp/a.png"), Ok(PathBuf::from("/tmp/a.png")));
        assert_eq!(path_of("file:///tmp/my%20poster.png"), Ok(PathBuf::from("/tmp/my poster.png")));
        assert_eq!(path_of("file://localhost/tmp/a.png"), Ok(PathBuf::from("/tmp/a.png")));
        assert!(path_of("file://server/share/a.png").is_err());
        assert!(path_of("https://example.org/a.png").unwrap_err().contains("web"));
        assert!(path_of("ftp://example.org/a.png").is_err());
        assert!(path_of("file:///tmp/%zz.png").is_err());
    }

    #[test]
    fn a_missing_a_huge_and_a_broken_file_each_say_why() {
        let dir = std::env::temp_dir().join(format!("dionysus-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let huge = dir.join("huge.png");
        std::fs::File::create(&huge).unwrap().set_len(MAX_BYTES + 1).unwrap();
        let broken = dir.join("broken.png");
        std::fs::write(&broken, b"not an image").unwrap();
        let pictures = Pictures::default();
        let shown = |at: &str| {
            for _ in 0..500 {
                match pictures.get(at) {
                    Shown::Loading => std::thread::sleep(std::time::Duration::from_millis(5)),
                    Shown::Failed(why) => return why,
                    Shown::Loaded(_) => panic!("{at} is no image"),
                }
            }
            panic!("{at} never settled")
        };
        assert_eq!(shown(dir.join("missing.png").to_str().unwrap()), "no such file");
        assert_eq!(shown(huge.to_str().unwrap()), "larger than 10 MB");
        assert!(shown(broken.to_str().unwrap()).starts_with("not an image this client can show"));
        assert_eq!(shown(dir.to_str().unwrap()), "a folder, not a file");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
