//! Files component: atomic reads and saves (supports Aphrodites 5.4 and 7.2).
//!
//! [`ChangeFile`] keeps a change engine's state in one JSON file, so the revision, the twin's
//! settings and rules, a pending change and every outcome outlive the process (5.4).

use digitalrust_codecs::events::{from_cloudevent, to_cloudevent};
use digitalrust_core::concept::Value;
use digitalrust_runtime::change::{ChangeStore, Kept, Outcome, Pending, Step};
use serde_json::{Value as Json, json};
use std::io::Write;
use std::path::PathBuf;

/// A [`ChangeStore`] in a file. A save writes a new file beside it and renames it over the old
/// one, so a crash leaves the old state or the new one, never a mix.
pub struct ChangeFile(PathBuf);

impl ChangeFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }
}

impl ChangeStore for ChangeFile {
    fn load(&self) -> Result<Kept, String> {
        let bytes = match std::fs::read(&self.0) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Kept::default()),
            Err(e) => return Err(format!("{}: {e}", self.0.display())),
        };
        let json = serde_json::from_slice(&bytes).map_err(|e| e.to_string());
        json.and_then(|j| read(&j))
            .map_err(|e| format!("{} is not a kept change state: {e}", self.0.display()))
    }

    fn save(&self, kept: &Kept) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", self.0.display());
        let mut next = self.0.clone().into_os_string();
        next.push(".next");
        let mut file = std::fs::File::create(&next).map_err(fail)?;
        file.write_all(write(kept).to_string().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(fail)?;
        std::fs::rename(&next, &self.0).map_err(fail)?;
        // Once renamed, the new state is the one a restart reads, so the save has happened: a
        // failed directory sync must not report it failed (it would then be in effect unreported).
        // shortcut: the sync failure is dropped, as ChangeFile has no warning sink; report it once the engine has one.
        let _ = sync_parent(&self.0);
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

    #[test]
    fn a_kept_state_reads_back_as_saved() {
        let path =
            std::env::temp_dir().join(format!("digitalrust-kept-{}.json", std::process::id()));
        let file = ChangeFile::new(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(file.load().unwrap(), Kept::default());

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
        let kept = Kept {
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
        };
        file.save(&kept).unwrap();
        assert_eq!(file.load().unwrap(), kept);
        std::fs::write(&path, b"{}").unwrap();
        assert!(file.load().is_err(), "a damaged file refuses the start");
        std::fs::remove_file(&path).unwrap();
    }
}
