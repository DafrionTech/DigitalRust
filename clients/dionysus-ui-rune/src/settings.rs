//! The Settings standard function, a frozen spot of every client ([`crate::Standard`]): the
//! person chooses the theme, its appearance and the density on the Settings page; the choice
//! applies at once and is kept per application (by its component) in the user's configuration
//! directory, `<config>/dionysus/<component>/settings.toml`.
//!
//! The file is three optional lines of TOML, written by the page and read at start-up:
//!
//! ```toml
//! theme = "yara"
//! appearance = "dark"
//! density = "dense"
//! ```
//!
//! Per setting, a command-line flag (`--duk-theme`, `--appearance`, `--dense`) wins for that run
//! and is not written back; else the saved choice; else the application's default theme, dark,
//! comfortable. A file that cannot be read or parsed never stops the start: the defaults apply and
//! the page says why in one line.

use crate::description::Standard;
use dionysus_theme::{Appearance, Density, Look, ThemeId};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The file's name inside the application's directory.
pub const FILE: &str = "settings.toml";

/// What the person chose on the Settings page; `None` where nothing was chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub theme: Option<ThemeId>,
    pub appearance: Option<Appearance>,
    pub density: Option<Density>,
}

/// The Settings page's state, beside the look it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// The application carries the function ([`Standard::settings`]): the shell offers the page.
    pub enabled: bool,
    /// The page is on screen in place of the current view.
    pub open: bool,
    /// Where a choice is written; `None` keeps choices for this run only (tests, no home).
    pub file: Option<PathBuf>,
    /// What the file holds, and what a choice writes back.
    pub saved: Saved,
    /// One line the page shows: the saved settings could not be read, or not written.
    pub notice: Option<String>,
}

/// One choice on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Theme(ThemeId),
    Appearance(Appearance),
    Density(Density),
}

/// `<base>/dionysus/<component>/settings.toml`. The base is `config_dir` (`--config-dir`), else
/// `$XDG_CONFIG_HOME`, else `$HOME/.config`, else `%APPDATA%`. `None` when there is none, or when
/// the component is not a plain name that stays inside that directory.
pub fn file(config_dir: Option<&Path>, component: &str) -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = config_dir.map(Path::to_path_buf).or_else(|| env("XDG_CONFIG_HOME")).or_else(|| env("HOME").map(|h| h.join(".config"))).or_else(|| env("APPDATA"));
    Some(of_component(base?, component)?.join(FILE))
}

/// `<base>/dionysus/<component>`; `None` when the component is not a plain name that stays inside it.
pub(crate) fn of_component(base: PathBuf, component: &str) -> Option<PathBuf> {
    let plain = !component.is_empty() && !component.starts_with('.') && component.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    plain.then(|| base.join("dionysus").join(component))
}

fn appearance_name(a: Appearance) -> &'static str {
    match a {
        Appearance::Light => "light",
        Appearance::Dark => "dark",
    }
}

fn density_name(d: Density) -> &'static str {
    match d {
        Density::Regular => "comfortable",
        Density::Dense => "dense",
    }
}

/// The file's text. A key of a later version is ignored; anything else that is not one of the
/// three settings with a known value is an error naming the line.
pub fn parse(text: &str) -> Result<Saved, String> {
    let mut saved = Saved::default();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || format!("line {} is not a setting: {line:?}", n + 1);
        let (key, value) = line.split_once('=').ok_or_else(bad)?;
        let value = value.trim().strip_prefix('"').and_then(|v| v.strip_suffix('"')).ok_or_else(bad)?;
        match key.trim() {
            "theme" => saved.theme = Some(ThemeId::parse(value).ok_or_else(bad)?),
            "appearance" => saved.appearance = Some([Appearance::Light, Appearance::Dark].into_iter().find(|&a| appearance_name(a) == value).ok_or_else(bad)?),
            "density" => saved.density = Some([Density::Regular, Density::Dense].into_iter().find(|&d| density_name(d) == value).ok_or_else(bad)?),
            _ => {}
        }
    }
    Ok(saved)
}

/// The file's text for `saved`: only what was chosen.
pub fn text(component: &str, saved: &Saved) -> String {
    let mut out = format!("# The Dionysus client's settings for {component}, written by its Settings page.\n");
    let lines = [("theme", saved.theme.map(ThemeId::slug)), ("appearance", saved.appearance.map(appearance_name)), ("density", saved.density.map(density_name))];
    for (key, value) in lines {
        if let Some(value) = value {
            out.push_str(&format!("{key} = \"{value}\"\n"));
        }
    }
    out
}

/// What `file` holds, and the notice to show when it cannot be read: a missing file is no
/// choice yet, not a problem.
pub fn load(file: &Path) -> (Saved, Option<String>) {
    let unreadable = |e: String| (Saved::default(), Some(format!("The saved settings could not be read, so the defaults apply ({e}).")));
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text).map_or_else(unreadable, |saved| (saved, None)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Saved::default(), None),
        Err(e) => unreadable(e.to_string()),
    }
}

/// Writes `text` to `file` atomically: a temporary file beside it, flushed, then renamed over it,
/// so a crash leaves the old file or the new one, never half of one.
pub fn save(file: &Path, text: &str) -> std::io::Result<()> {
    let dir = file.parent().ok_or_else(|| std::io::Error::other("the settings file has no directory"))?;
    std::fs::create_dir_all(dir)?;
    let temporary = dir.join(format!(".{FILE}.{}", std::process::id()));
    let mut out = std::fs::File::create(&temporary)?;
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&temporary, file)
}

/// The look at start-up over the saved choices: a flag wins for this run, then the saved choice,
/// then `default_theme`, dark and comfortable. `--reduced-motion` and `--energy-saving` are flags
/// only.
pub fn look(args: &[String], saved: Saved, default_theme: ThemeId) -> Look {
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let has = |flag: &str| args.iter().any(|a| a == flag);
    // Existing behaviour of the flag: an unknown theme is a start-up error.
    let flag_theme = value("--duk-theme").map(|t| ThemeId::parse(t).unwrap_or_else(|| panic!("unknown theme {t}")));
    let flag_appearance = value("--appearance").map(|a| if a == "light" { Appearance::Light } else { Appearance::Dark });
    let theme = flag_theme.or(saved.theme).unwrap_or(default_theme);
    let appearance = flag_appearance.or(saved.appearance).unwrap_or(Appearance::Dark);
    let density = if has("--dense") { Density::Dense } else { saved.density.unwrap_or_default() };
    Look { density, motion: dionysus_theme::MotionPrefs { reduced: has("--reduced-motion"), energy_saving: has("--energy-saving") }, ..Look::new(theme, appearance) }
}

/// The look and the Settings page's state an application starts with. Without the function
/// ([`Standard::settings`] off) nothing is read or written and only the flags apply.
pub fn start(standard: Standard, component: &str, config_dir: Option<&Path>, default_theme: Option<ThemeId>, args: &[String]) -> (Look, Settings) {
    let default_theme = default_theme.unwrap_or(ThemeId::Dafrion);
    if !standard.settings {
        return (look(args, Saved::default(), default_theme), Settings::default());
    }
    let file = file(config_dir, component);
    let (saved, notice) = file.as_deref().map_or((Saved::default(), None), load);
    (look(args, saved, default_theme), Settings { enabled: true, open: false, file, saved, notice })
}

/// The look after `choice`, density and motion kept. A theme keeps the saved appearance (else the
/// current one) where it has it.
pub fn apply(look: Look, saved: &Saved, choice: Choice) -> Look {
    let keep = |l: Look| Look { density: look.density, motion: look.motion, ..l };
    match choice {
        Choice::Theme(t) => keep(Look::new(t, saved.appearance.unwrap_or(look.appearance))),
        Choice::Appearance(a) => keep(Look::new(look.theme, a)),
        Choice::Density(density) => Look { density, ..look },
    }
}

impl Settings {
    /// Records `choice` as saved and writes the file, if there is one. A failed write is said on
    /// the page; the choice still applies for this run.
    pub fn record(&mut self, component: &str, choice: Choice) {
        match choice {
            Choice::Theme(t) => self.saved.theme = Some(t),
            Choice::Appearance(a) => self.saved.appearance = Some(a),
            Choice::Density(d) => self.saved.density = Some(d),
        }
        if let Some(file) = &self.file {
            self.notice = save(file, &text(component, &self.saved)).err().map(|e| format!("The settings could not be saved, so they last for this run only ({e})."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_file_round_trips_and_ignores_comments_and_later_keys() {
        let saved = Saved { theme: Some(ThemeId::EnterpriseLight), appearance: Some(Appearance::Light), density: Some(Density::Dense) };
        let written = text("films", &saved);
        assert_eq!(written, "# The Dionysus client's settings for films, written by its Settings page.\ntheme = \"enterprise\"\nappearance = \"light\"\ndensity = \"dense\"\n");
        assert_eq!(parse(&written), Ok(saved));
        assert_eq!(parse("\n# x\nfont = \"big\"\n  theme = \"yara\"  \n"), Ok(Saved { theme: Some(ThemeId::Yara), ..Saved::default() }));
        for bad in ["theme = yara", "theme = \"sepia\"", "density = \"tiny\"", "appearance = \"dim\"", "just words", "<html>"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_file_lives_under_the_config_directory_by_component() {
        let base = Path::new("/cfg");
        assert_eq!(file(Some(base), "filmology"), Some(PathBuf::from("/cfg/dionysus/filmology/settings.toml")));
        for escape in ["", "..", ".hidden", "a/b", "a\\b", "x y"] {
            assert_eq!(file(Some(base), escape), None, "{escape:?}");
        }
    }

    #[test]
    fn a_flag_wins_over_the_saved_choice_which_wins_over_the_default() {
        let saved = Saved { theme: Some(ThemeId::Yara), appearance: None, density: Some(Density::Dense) };
        let l = look(&[], saved, ThemeId::Aurora);
        assert_eq!((l.theme, l.density), (ThemeId::Yara, Density::Dense));
        let l = look(&args(&["--duk-theme", "enterprise"]), saved, ThemeId::Aurora);
        assert_eq!((l.theme, l.appearance, l.density), (ThemeId::EnterpriseLight, Appearance::Light, Density::Dense));
        let l = look(&[], Saved::default(), ThemeId::R3akt);
        assert_eq!((l.theme, l.density), (ThemeId::R3akt, Density::Regular));
        let l = look(&args(&["--appearance", "light"]), Saved { appearance: Some(Appearance::Dark), ..Saved::default() }, ThemeId::Dafrion);
        assert_eq!(l.appearance, Appearance::Light);
    }

    #[test]
    fn without_the_function_nothing_is_read() {
        let dir = std::env::temp_dir().join(format!("duk-settings-off-{}", std::process::id()));
        let file = file(Some(&dir), "x").unwrap();
        save(&file, "theme = \"yara\"\n").unwrap();
        let (l, s) = start(Standard { settings: false }, "x", Some(&dir), None, &[]);
        assert_eq!((l.theme, s.enabled, s.file), (ThemeId::Dafrion, false, None));
        let (l, s) = start(Standard::ALL, "x", Some(&dir), None, &[]);
        assert_eq!((l.theme, s.enabled), (ThemeId::Yara, true));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
