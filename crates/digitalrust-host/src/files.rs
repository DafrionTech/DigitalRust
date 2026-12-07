//! Files component: atomic reads and saves (supports Aphrodites 5.4 and 7.2).
//!
//! [`ChangeFile`] keeps a change engine's state in one file of JSON lines, so the revision, the
//! twin's settings and rules, a pending change and every outcome outlive the process (5.4).

use digitalrust_codecs::events::{from_cloudevent, to_cloudevent};
use digitalrust_core::concept::Value;
use digitalrust_runtime::change::{ChangeStore, Kept, Outcome, Pending, Step};
use serde_json::{Value as Json, json};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Mutex;

/// A [`ChangeStore`] in a file of lines `{"kept": state}`, each the state after an apply with the
/// outcomes it added. An append writes one line and syncs it before the change is answered, so a
/// crash leaves at most an unanswered last line without its newline, which a load ignores.
pub struct ChangeFile {
    path: PathBuf,
    /// Where the complete lines end, once loaded: the next line is written there.
    end: Mutex<Option<u64>>,
}

impl ChangeFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            end: Mutex::default(),
        }
    }

    /// The file before JSON lines was one state document, written whole by renaming: it is
    /// written again as one line the same way, so a crash leaves it old or new.
    fn migrate(&self, kept: &Kept) -> Result<u64, String> {
        let fail = |e: std::io::Error| format!("{}: {e}", self.path.display());
        let line = format!("{}\n", json!({"kept": write(kept)}));
        let mut next = self.path.clone().into_os_string();
        next.push(".next");
        let mut file = std::fs::File::create(&next).map_err(fail)?;
        file.write_all(line.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(fail)?;
        std::fs::rename(&next, &self.path).map_err(fail)?;
        sync_parent(&self.path).map_err(fail)?;
        Ok(line.len() as u64)
    }
}

impl ChangeStore for ChangeFile {
    fn load(&self) -> Result<Kept, String> {
        let damaged =
            |e: String| format!("{} is not a kept change state: {e}", self.path.display());
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(format!("{}: {e}", self.path.display())),
        };
        let complete = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        // Without a newline, the file is a torn first line or the old document, written whole.
        if complete == 0 && !bytes.is_empty() && !bytes.starts_with(b"{\"kept\"") {
            let json = serde_json::from_slice(&bytes).map_err(|e| damaged(e.to_string()))?;
            let kept = read(&json).map_err(damaged)?;
            *self.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.migrate(&kept)?);
            return Ok(kept);
        }
        let mut kept = Kept::default();
        for line in bytes[..complete]
            .split(|&b| b == b'\n')
            .filter(|l| !l.is_empty())
        {
            let json: Json = serde_json::from_slice(line).map_err(|e| damaged(e.to_string()))?;
            let mut next = read(&json["kept"]).map_err(damaged)?;
            kept.done.append(&mut next.done);
            next.done = std::mem::take(&mut kept.done);
            kept = next;
        }
        *self.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(complete as u64);
        Ok(kept)
    }

    fn append(&self, kept: &Kept) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", self.path.display());
        let mut end = self.end.lock().unwrap_or_else(|e| e.into_inner());
        let at = end.ok_or(format!("{} was not loaded", self.path.display()))?;
        let line = format!("{}\n", json!({"kept": write(kept)}));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&self.path)
            .map_err(fail)?;
        if at == 0 {
            // The file may be new: its name must outlive a power loss before a line is answered.
            sync_parent(&self.path).map_err(fail)?;
        }
        // Cutting at `at` first drops a torn line, or one whose append failed, before this one.
        let written = file
            .set_len(at)
            .and_then(|()| file.seek(SeekFrom::Start(at)))
            .and_then(|_| file.write_all(line.as_bytes()))
            .and_then(|()| file.sync_data());
        if let Err(e) = written {
            // shortcut: if this cut fails too and the process then stops, the next load may find the line whole and put a change in effect that was answered failed; poison the store once the engine has a warning sink.
            let _ = file.set_len(at).and_then(|()| file.sync_data());
            return Err(fail(e));
        }
        *end = Some(at + line.len() as u64);
        Ok(())
    }
}

/// Makes a rename or create in `path`'s directory durable, so a power loss cannot bring the old
/// file back (5.4). shortcut: not synced on Windows, which has no portable directory sync; use `FlushFileBuffers` on a directory handle if a Windows host needs it.
pub(crate) fn sync_parent(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => std::path::Path::new("."),
        };
        std::fs::File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn write(kept: &Kept) -> Json {
    let pairs = |list: &[(String, Value)]| -> Vec<Json> {
        list.iter().map(|(n, v)| json!([n, value(v)])).collect()
    };
    let done: Vec<Json> = kept
        .done
        .values()
        .map(|o| {
            let (step, reason) = match &o.step {
                Step::Applied => ("applied", None),
                Step::Pending => ("pending", None),
                Step::Refused(r) => ("refused", Some(r)),
                Step::Failed(r) => ("failed", Some(r)),
            };
            let report: Json = serde_json::from_str(&to_cloudevent(&o.report)).unwrap_or_default();
            json!({"change": o.change, "step": step, "reason": reason, "revision": o.revision, "report": report})
        })
        .collect();
    json!({
        "revision": kept.revision,
        "settings": pairs(&kept.settings),
        "rules": kept.rules,
        "pending": kept.pending.as_ref().map(|p| json!({
            "change": p.change, "brings": p.brings, "settings": pairs(&p.settings)
        })),
        "done": done,
    })
}

fn value(v: &Value) -> Json {
    match v {
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        Value::Text(t) => json!(t),
    }
}

fn read(j: &Json) -> Result<Kept, String> {
    let text = |j: &Json, name: &str| {
        j[name]
            .as_str()
            .map(str::to_owned)
            .ok_or(format!("`{name}` must be text"))
    };
    let list = |j: &Json, name: &str| {
        j[name]
            .as_array()
            .cloned()
            .ok_or(format!("`{name}` must be a list"))
    };
    let pair = |p: &Json| -> Result<(String, Json), String> {
        match p.as_array().map(Vec::as_slice) {
            Some([Json::String(n), v]) => Ok((n.clone(), v.clone())),
            _ => Err("a pair must be [name, value]".into()),
        }
    };
    let settings = |j: &Json| -> Result<Vec<(String, Value)>, String> {
        list(j, "settings")?
            .iter()
            .map(|p| {
                let (n, v) = pair(p)?;
                let v = match v {
                    Json::Bool(b) => Value::Bool(b),
                    Json::String(t) => Value::Text(t),
                    Json::Number(i) if i.is_i64() => Value::Int(i.as_i64().unwrap_or_default()),
                    _ => {
                        return Err(format!(
                            "setting `{n}` must be text, a whole number or a bool"
                        ));
                    }
                };
                Ok((n, v))
            })
            .collect()
    };
    let rules = list(j, "rules")?
        .iter()
        .map(|p| match pair(p)? {
            (key, Json::String(content)) => Ok((key, content)),
            (key, _) => Err(format!("the content of rule `{key}` must be text")),
        })
        .collect::<Result<_, String>>()?;
    let pending = match &j["pending"] {
        Json::Null => None,
        p => Some(Pending {
            change: text(p, "change")?,
            brings: text(p, "brings")?,
            settings: settings(p)?,
        }),
    };
    let mut done = std::collections::BTreeMap::new();
    for o in list(j, "done")? {
        let reason = || text(&o, "reason");
        let step = match text(&o, "step")?.as_str() {
            "applied" => Step::Applied,
            "pending" => Step::Pending,
            "refused" => Step::Refused(reason()?),
            "failed" => Step::Failed(reason()?),
            other => return Err(format!("`{other}` is no step")),
        };
        let report = from_cloudevent(o["report"].to_string().as_bytes())?;
        let change = text(&o, "change")?;
        let revision = text(&o, "revision")?;
        done.insert(
            change.clone(),
            Outcome {
                change,
                step,
                revision,
                report,
            },
        );
    }
    Ok(Kept {
        revision: match &j["revision"] {
            Json::Null => None,
            _ => Some(text(j, "revision")?),
        },
        settings: settings(j)?,
        rules,
        pending,
        done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_core::event::Event;

    fn sample() -> Kept {
        let report = |step: &str| {
            Event::new(
                "urn:example:lab",
                "change",
                [
                    ("step".to_owned(), Value::text(step)),
                    ("attempt".to_owned(), Value::Int(-3)),
                    ("final".to_owned(), Value::Bool(true)),
                ]
                .into(),
            )
        };
        let outcome = |change: &str, step: Step| Outcome {
            change: change.into(),
            step,
            revision: "revision-2".into(),
            report: report(change),
        };
        Kept {
            revision: Some("revision-2".into()),
            settings: vec![
                ("retry_after_seconds".into(), Value::Int(30)),
                ("name".into(), Value::text("lab")),
            ],
            rules: vec![("film.color".into(), r#"{"set": {"color": "x"}}"#.into())],
            pending: Some(Pending {
                change: "change-0003".into(),
                brings: "revision-3".into(),
                settings: vec![("verbose".into(), Value::Bool(true))],
            }),
            done: [
                outcome("change-0001", Step::Applied),
                outcome("change-0002", Step::Refused("stale".into())),
                outcome("change-0003", Step::Pending),
                outcome("change-0004", Step::Failed("did not start".into())),
            ]
            .into_iter()
            .map(|o| (o.change.clone(), o))
            .collect(),
        }
    }

    fn fresh(name: &str) -> (PathBuf, ChangeFile) {
        let path = std::env::temp_dir().join(format!(
            "digitalrust-changes-{name}-{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let file = ChangeFile::new(&path);
        assert_eq!(file.load().unwrap(), Kept::default());
        (path, file)
    }

    /// Appends each of `kept`'s outcomes on its own, as one apply each, with the state after it.
    fn apply_each(file: &ChangeFile, kept: &Kept) {
        for (change, outcome) in &kept.done {
            let one = Kept {
                done: [(change.clone(), outcome.clone())].into(),
                ..kept.clone()
            };
            file.append(&one).unwrap();
        }
    }

    #[test]
    fn a_kept_state_reads_back_as_saved() {
        let (path, file) = fresh("kept");
        let kept = sample();
        file.append(&kept).unwrap();
        assert_eq!(file.load().unwrap(), kept);
        std::fs::write(&path, b"{}").unwrap();
        assert!(file.load().is_err(), "a damaged file refuses the start");
        std::fs::write(&path, b"{\"kept\": 1}\n").unwrap();
        assert!(file.load().is_err(), "a damaged line refuses the start");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn each_apply_appends_one_line_and_leaves_the_earlier_ones() {
        let (path, file) = fresh("appends");
        let kept = sample();
        let mut before = Vec::new();
        for (n, (change, outcome)) in kept.done.iter().enumerate() {
            let one = Kept {
                done: [(change.clone(), outcome.clone())].into(),
                ..kept.clone()
            };
            file.append(&one).unwrap();
            let now = std::fs::read(&path).unwrap();
            assert!(now.starts_with(&before), "earlier bytes rewritten");
            assert_eq!(now.iter().filter(|&&b| b == b'\n').count(), n + 1);
            before = now;
        }
        assert_eq!(ChangeFile::new(&path).load().unwrap(), kept);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_torn_last_line_is_ignored_and_cut_by_the_next_append() {
        let (path, file) = fresh("torn");
        let kept = sample();
        apply_each(&file, &kept);
        let whole = std::fs::read(&path).unwrap();
        let mut torn = whole.clone();
        torn.extend_from_slice(br#"{"kept":{"done":[{"change":"change-0009""#);
        std::fs::write(&path, &torn).unwrap();

        let again = ChangeFile::new(&path);
        assert_eq!(again.load().unwrap(), kept, "every complete change intact");
        let mut next = kept.clone();
        next.revision = Some("revision-3".into());
        let mut outcome = kept.done["change-0001"].clone();
        outcome.change = "change-0005".into();
        next.done = [(outcome.change.clone(), outcome)].into();
        again.append(&next).unwrap();
        let after = std::fs::read(&path).unwrap();
        assert!(after.starts_with(&whole) && !after.windows(11).any(|w| w == b"change-0009"));
        let loaded = ChangeFile::new(&path).load().unwrap();
        assert_eq!(loaded.revision.as_deref(), Some("revision-3"));
        assert_eq!(loaded.done.len(), 5);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_torn_first_line_is_no_change() {
        let (path, file) = fresh("torn-first");
        std::fs::write(&path, br#"{"kept":{"done":[{"chan"#).unwrap();
        assert_eq!(file.load().unwrap(), Kept::default());
        std::fs::remove_file(&path).unwrap();
    }
}
