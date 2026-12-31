//! Kbd: a key chip for shortcuts in menus, tooltips and help: one key ("Esc") or a chord in one
//! chip ("⌘K", "Ctrl K"). `mod` is ⌘ on a Mac and Ctrl elsewhere, and a screen reader hears the keys
//! spelled out. rune-kit's `Keybind` draws one cap per key and reads what is drawn.

use super::Style;
use crate::render::Skin;
use rune::{Direction, El, TextStyle, row, text};

/// A named key: as a Mac shows it, as others do, and both as they are said.
type Named = (&'static str, &'static str, &'static str, &'static str, &'static str);

const NAMED: &[Named] = &[
    ("mod", "⌘", "Ctrl", "Command", "Control"),
    ("cmd", "⌘", "⌘", "Command", "Command"),
    ("ctrl", "⌃", "Ctrl", "Control", "Control"),
    ("alt", "⌥", "Alt", "Option", "Alt"),
    ("shift", "⇧", "Shift", "Shift", "Shift"),
    ("enter", "↵", "Enter", "Return", "Enter"),
    ("esc", "Esc", "Esc", "Escape", "Escape"),
    ("tab", "Tab", "Tab", "Tab", "Tab"),
    ("space", "Space", "Space", "Space", "Space"),
    ("backspace", "⌫", "Backspace", "Delete", "Backspace"),
    ("delete", "⌦", "Del", "Forward delete", "Delete"),
    ("up", "↑", "↑", "Up arrow", "Up arrow"),
    ("down", "↓", "↓", "Down arrow", "Down arrow"),
    ("left", "←", "←", "Left arrow", "Left arrow"),
    ("right", "→", "→", "Right arrow", "Right arrow"),
    ("pageup", "PgUp", "PgUp", "Page up", "Page up"),
    ("pagedown", "PgDn", "PgDn", "Page down", "Page down"),
    ("home", "Home", "Home", "Home", "Home"),
    ("end", "End", "End", "End", "End"),
];

/// Marks a screen reader may skip.
const SPOKEN: &[(&str, &str)] = &[
    (".", "Period"),
    (",", "Comma"),
    ("/", "Slash"),
    ("\\", "Backslash"),
    ("?", "Question mark"),
    ("[", "Left bracket"),
    ("]", "Right bracket"),
    ("-", "Minus"),
    ("+", "Plus"),
    ("=", "Equals"),
    (";", "Semicolon"),
    ("'", "Quote"),
    ("`", "Backtick"),
];

/// A key as it is drawn and as it is said.
fn describe(key: &str, mac: bool) -> (String, String) {
    let id = key.to_lowercase();
    let id = match id.as_str() {
        "command" | "meta" | "super" => "cmd",
        "control" => "ctrl",
        "option" | "opt" => "alt",
        "return" => "enter",
        "escape" => "esc",
        "del" => "delete",
        other => other,
    };
    if let Some(&(_, on_mac, elsewhere, said_mac, said)) = NAMED.iter().find(|n| n.0 == id) {
        let (label, said) = if mac { (on_mac, said_mac) } else { (elsewhere, said) };
        return (label.to_owned(), said.to_owned());
    }
    // One letter reads as a capital, as on the key itself.
    let label = if key.chars().count() == 1 { key.to_uppercase() } else { key.to_owned() };
    let said = SPOKEN.iter().find(|(mark, _)| *mark == key).map_or(label.clone(), |(_, said)| (*said).to_owned());
    (label, said)
}

/// The chip; a builder that ends in [`Kbd::build`].
#[derive(Clone)]
pub struct Kbd {
    keys: String,
    mac: bool,
    medium: bool,
    style: Style,
}

impl Kbd {
    /// The keys with spaces between them: `"mod shift p"`, `"esc"`, `"?"`.
    pub fn new(keys: impl Into<String>) -> Kbd {
        Kbd { keys: keys.into(), mac: cfg!(target_os = "macos"), medium: false, style: Style::default() }
    }

    /// Draws the keys as a Mac names them or not, whatever this computer is.
    pub fn mac(mut self, mac: bool) -> Self {
        self.mac = mac;
        self
    }

    /// 20 points tall and not 16, for lists and help.
    pub fn medium(mut self) -> Self {
        self.medium = true;
        self
    }

    /// [`Style::Tray`] draws a keycap with an edge, heavier at the bottom.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let cap = self.style == Style::Tray;
        let more = if self.medium { 4.0 } else { 0.0 } + if cap { 2.0 } else { 0.0 };
        let size = if self.medium { 12.0 } else { 10.5 };
        let keys: Vec<(String, String)> = self.keys.split_whitespace().map(|key| describe(key, self.mac)).collect();
        let said: Vec<&str> = keys.iter().map(|(_, said)| said.as_str()).collect();
        let e = row().role("group").label(said.join(" ")).dir(Direction::Ltr).min_w(16.0 + more).h(16.0 + more).px(if self.medium { 5.0 } else { 4.0 }).gap(if self.mac { 1.0 } else { 3.0 }).center().radius((k.geometry.radius * 0.5).round());
        let e = if cap {
            // The heavier foot is a second edge a point lower, under the cap.
            e.fill(k.raised).border(1.0, k.divider).box_shadow(rune::Shadow { y: 1.0, color: k.divider, ..rune::Shadow::default() })
        } else {
            e.fill(super::wash(k)).border(0.5, k.divider)
        };
        let ink = if cap { k.c.text_strong } else { k.c.text_weak };
        e.children(keys.into_iter().enumerate().map(|(i, (label, _))| {
            // The symbols are small beside letters in most faces.
            let symbol = label.chars().count() == 1 && !label.is_ascii();
            let font = TextStyle::new(if symbol { size * 1.1 } else { size }, 500.0).lh(14.0);
            text(label).key(format!("key{i}")).font(super::figures(font)).color(ink).a11y_hidden()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, col};

    #[test]
    fn a_chord_is_named_for_its_computer_and_spelled_out() {
        let on = |keys: &str, mac: bool| -> (Vec<String>, Vec<String>) { keys.split_whitespace().map(|key| describe(key, mac)).unzip() };
        assert_eq!(on("mod shift p", true), (vec!["⌘".into(), "⇧".into(), "P".into()], vec!["Command".into(), "Shift".into(), "P".into()]));
        assert_eq!(on("Mod K", false).0, ["Ctrl", "K"]);
        assert_eq!(on("Option return ? F5", true).1, ["Option", "Return", "Question mark", "F5"]);
    }

    #[test]
    fn a_screen_reader_hears_words_and_not_symbols() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| col().child(Kbd::new("mod /").mac(true).build(&skin()));
        let w = window((), view, |_, _, _| false);
        assert_eq!(w.read(), ["Group Command Slash"]);
        assert_eq!(w.drawn(), ["⌘", "/"]);
    }
}
