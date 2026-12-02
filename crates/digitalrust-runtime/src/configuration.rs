//! Configuration component: typed settings, refused at start, secrets redacted (Aphrodites 2.11, 2.12),
//! and live settings the twin changes while the component runs (5.4).
//!
//! A component declares its settings as `'static` descriptors and loads them once, before it serves
//! anything. Every value, given or default, is parsed then, so a wrong type never reaches a method.

use digitalrust_core::concept::Value;
use digitalrust_core::entity::Model;
use digitalrust_core::rule::ProductionRule;
use std::fmt;
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingType {
    Text,
    Integer,
    Bool,
}

/// One declared setting. The default is written as text and parsed like a loaded value,
/// so a default of the wrong type is refused at start as well.
// No `Debug`: a secret's default would show through it.
#[derive(Clone, Copy)]
pub struct Setting {
    pub name: &'static str,
    pub ty: SettingType,
    pub default: &'static str,
    pub secret: bool,
    /// A change to it takes effect at the next start, and is pending until then (5.4).
    pub restart: bool,
}

impl Setting {
    pub const fn new(name: &'static str, ty: SettingType, default: &'static str) -> Self {
        Self {
            name,
            ty,
            default,
            secret: false,
            restart: false,
        }
    }

    pub const fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub const fn restart(mut self) -> Self {
        self.restart = true;
        self
    }
}

/// Why loading refused to start. It names the setting and never carries the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingError {
    WrongType {
        setting: &'static str,
        expected: SettingType,
    },
    /// The source gives a value no setting declares: most likely a misspelt name.
    Unknown(String),
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongType { setting, expected } => {
                write!(f, "setting `{setting}` must be {expected:?}")
            }
            Self::Unknown(name) => write!(f, "no setting is named `{name}`"),
        }
    }
}

impl std::error::Error for SettingError {}

const REDACTED: &str = "[redacted]";

/// The loaded, typed settings of one component.
pub struct SettingsRegistry {
    values: Vec<(&'static Setting, Value)>,
}

impl SettingsRegistry {
    /// Parses every declared setting from `source`, a plain key-to-text map, or from its default.
    // shortcut: the source is any key/text pairs given in code; read environment variables or a file when a host needs them.
    pub fn load<K, V>(
        declared: &'static [Setting],
        source: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, SettingError>
    where
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut given: Vec<Option<String>> = vec![None; declared.len()];
        for (key, value) in source {
            let key = key.as_ref();
            let i = declared
                .iter()
                .position(|s| s.name == key)
                .ok_or_else(|| SettingError::Unknown(key.to_owned()))?;
            given[i] = Some(value.as_ref().to_owned());
        }
        let values = declared
            .iter()
            .zip(given)
            .map(|(setting, text)| {
                let text = text.as_deref().unwrap_or(setting.default);
                let value = match setting.ty {
                    SettingType::Text => Some(Value::text(text)),
                    SettingType::Integer => text.trim().parse().ok().map(Value::Int),
                    SettingType::Bool => text.trim().parse().ok().map(Value::Bool),
                };
                value.map(|v| (setting, v)).ok_or(SettingError::WrongType {
                    setting: setting.name,
                    expected: setting.ty,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { values })
    }

    /// Panics when no text setting has this name: that is a defect of the component, not of its configuration.
    pub fn text(&self, name: &str) -> &str {
        match self.get(name) {
            Value::Text(t) => t,
            _ => panic!("setting `{name}` is not text"),
        }
    }

    /// Panics when no integer setting has this name.
    pub fn integer(&self, name: &str) -> i64 {
        match self.get(name) {
            Value::Int(i) => *i,
            _ => panic!("setting `{name}` is not an integer"),
        }
    }

    /// Panics when no boolean setting has this name.
    pub fn bool(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(b) => *b,
            _ => panic!("setting `{name}` is not a boolean"),
        }
    }

    /// A copy with `changes` made, each type-checked as at start (2.11); `self` is left as it is.
    pub fn changed(&self, changes: &[(String, Value)]) -> Result<Self, SettingError> {
        let mut values = self.values.clone();
        for (name, value) in changes {
            let (setting, slot) = values
                .iter_mut()
                .find(|(s, _)| s.name == name)
                .ok_or_else(|| SettingError::Unknown(name.clone()))?;
            let fits = matches!(
                (setting.ty, value),
                (SettingType::Text, Value::Text(_))
                    | (SettingType::Integer, Value::Int(_))
                    | (SettingType::Bool, Value::Bool(_))
            );
            if !fits {
                return Err(SettingError::WrongType {
                    setting: setting.name,
                    expected: setting.ty,
                });
            }
            *slot = value.clone();
        }
        Ok(Self { values })
    }

    /// The declared setting with this name.
    pub fn setting(&self, name: &str) -> Option<&'static Setting> {
        self.values.iter().map(|(s, _)| *s).find(|s| s.name == name)
    }

    fn get(&self, name: &str) -> &Value {
        self.values
            .iter()
            .find(|(s, _)| s.name == name)
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("no setting is named `{name}`"))
    }

    /// Every setting with its type and the value to show: a secret shows `[redacted]`.
    pub fn listing(&self) -> Vec<(&'static str, SettingType, String)> {
        self.values
            .iter()
            .map(|(s, v)| {
                let shown = match v {
                    _ if s.secret => REDACTED.to_owned(),
                    Value::Text(t) => t.clone(),
                    Value::Int(i) => i.to_string(),
                    Value::Bool(b) => b.to_string(),
                };
                (s.name, s.ty, shown)
            })
            .collect()
    }
}

/// One `name = value` line per setting, secrets redacted.
impl fmt::Display for SettingsRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, _, shown) in self.listing() {
            writeln!(f, "{name} = {shown}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for SettingsRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.listing().into_iter().map(|(n, _, v)| (n, v)))
            .finish()
    }
}

/// The settings and changeable rules a running component reads at use time, with the revision they
/// belong to (5.4, 5.5, 6.2). A change replaces them at once, so a reader sees the old state or the
/// new one, never a mix. The rules are set by [`LiveSettings::with_rules`].
pub struct LiveSettings {
    pub(crate) current: RwLock<Live>,
    /// The model the rules work on and how rule content is read, for rule changes (6.3).
    pub(crate) rule_content: Option<(&'static Model, crate::rule_change::ContentReader)>,
}

#[derive(Clone)]
pub(crate) struct Live {
    pub(crate) revision: String,
    pub(crate) settings: Arc<SettingsRegistry>,
    pub(crate) rules: Arc<[ProductionRule]>,
}

impl LiveSettings {
    /// Starts at `revision`, the configured initial revision.
    pub fn new(settings: SettingsRegistry, revision: impl Into<String>) -> Self {
        Self {
            current: RwLock::new(Live {
                revision: revision.into(),
                settings: Arc::new(settings),
                rules: Arc::new([]),
            }),
            rule_content: None,
        }
    }

    /// The settings in effect now. Read them once per use, so one use sees one state.
    pub fn current(&self) -> Arc<SettingsRegistry> {
        self.read().settings.clone()
    }

    /// The revision in effect now.
    pub fn revision(&self) -> String {
        self.read().revision.clone()
    }

    /// Settings and their revision from one effective state.
    pub fn snapshot(&self) -> (Arc<SettingsRegistry>, String) {
        let live = self.read();
        (Arc::clone(&live.settings), live.revision.clone())
    }

    pub(crate) fn replace(&self, revision: String, settings: SettingsRegistry) {
        let mut live = self.current.write().unwrap_or_else(|e| e.into_inner());
        (live.revision, live.settings) = (revision, Arc::new(settings));
    }

    pub(crate) fn read(&self) -> std::sync::RwLockReadGuard<'_, Live> {
        // A replace holds the write lock throughout, so a poisoned lock still holds a whole state.
        self.current.read().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "hunter2-s3cr3t";

    static DECLARED: [Setting; 3] = [
        Setting::new("port", SettingType::Integer, "8080"),
        Setting::new("verbose", SettingType::Bool, "false"),
        Setting::new("db_password", SettingType::Text, "").secret(),
    ];

    fn loaded() -> SettingsRegistry {
        SettingsRegistry::load(&DECLARED, [("db_password", SECRET), ("verbose", "true")]).unwrap()
    }

    #[test]
    fn values_are_typed_and_defaults_fill_the_rest() {
        let settings = loaded();
        assert_eq!(settings.integer("port"), 8080);
        assert!(settings.bool("verbose"));
        assert_eq!(settings.text("db_password"), SECRET);
    }

    // Reviewer check 7: a wrong type refuses start, naming the setting; the listing hides the secret.
    #[test]
    fn a_wrong_type_refuses_start_and_the_listing_hides_the_secret() {
        let refused = SettingsRegistry::load(&DECLARED, [("port", "eighty")]).unwrap_err();
        assert_eq!(
            refused,
            SettingError::WrongType {
                setting: "port",
                expected: SettingType::Integer
            }
        );
        assert!(refused.to_string().contains("`port`"));
        assert!(!refused.to_string().contains("eighty"));

        let listing = loaded().listing();
        assert!(listing.contains(&("db_password", SettingType::Text, REDACTED.to_owned())));
        assert!(listing.contains(&("port", SettingType::Integer, "8080".to_owned())));
    }

    #[test]
    fn a_misspelt_setting_refuses_start() {
        let refused = SettingsRegistry::load(&DECLARED, [("prot", "1")]).unwrap_err();
        assert_eq!(refused, SettingError::Unknown("prot".into()));
    }

    #[test]
    fn a_secret_is_absent_from_every_formatted_output() {
        let settings = loaded();
        let listed = format!("{:?}", settings.listing());
        for shown in [
            format!("{settings}"),
            format!("{settings:?}"),
            format!("{settings:#?}"),
            listed,
        ] {
            assert!(!shown.contains(SECRET), "{shown}");
            assert!(shown.contains("db_password"), "{shown}");
        }

        static WRONG_SECRET: [Setting; 1] =
            [Setting::new("pin", SettingType::Integer, "0").secret()];
        let refused = SettingsRegistry::load(&WRONG_SECRET, [("pin", SECRET)]).unwrap_err();
        for shown in [refused.to_string(), format!("{refused:?}")] {
            assert!(!shown.contains(SECRET), "{shown}");
        }
    }
}
