//! DUK Phase 0 gallery: a few DUK components on Rune + rune-kit in the "Dafrion" theme (DUK §5).
//! `cargo run` opens a window; `cargo run -- --snap evidence/gallery.png` renders headless.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use rune::{AppSpec, Cx, El, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, PaletteSeed, Select, Table, TableColumn, TableState, TextField, TextInput};

const FILMS: [(&str, &str, &str); 4] = [
    ("f1", "Metropolis", "1927"),
    ("f2", "Stalker", "1979"),
    ("f3", "Solaris", "1972"),
    ("f4", "Playtime", "1967"),
];
const GENRES: [&str; 4] = ["Drama", "Science fiction", "Comedy", "Documentary"];

struct State {
    title: TextEdit,
    film_id: TextEdit,
    genre: Option<String>,
    select_open: bool,
    table: TableState,
    saved: u32,
}

impl Default for State {
    fn default() -> Self {
        State {
            title: TextEdit::new("Stalker"),
            film_id: TextEdit::new("f2"),
            genre: Some("Science fiction".into()),
            select_open: false,
            table: TableState::new().key("films"),
            saved: 0,
        }
    }
}

/// DUK §5 "Dafrion": surface #111827, accent #A78BFA.
fn dafrion() -> Kit {
    let c = |h| rune::color::hex(h).expect("valid hex");
    Kit::from_palette(PaletteSeed { bg: c("#111827"), fg: c("#F3F4F6"), accent: c("#A78BFA") })
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let k = &dafrion();
    let mut layer = Vec::new();

    let title = TextField::new("Title", &s.title).placeholder("Film title").on_edit(|s: &mut State| &mut s.title).build(k);
    let id = Field::new()
        .label("Film id (read-only)")
        .control(TextInput::new(&s.film_id).label("Film id").read_only(true).width(None).on_edit(|s: &mut State| &mut s.film_id).build(k))
        .build(k);
    let genre = Select::new("genre", &GENRES)
        .label("Genre")
        .placeholder("Pick a genre")
        .current(s.genre.as_deref())
        .open(s.select_open)
        .on_toggle(|s: &mut State| s.select_open = !s.select_open)
        .on_close(|s: &mut State| s.select_open = false)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.genre = Some(v.into());
            s.select_open = false;
        })
        .build(k, &mut layer);
    let save = Button::new("Save").variant(ButtonVariant::Contrast).on_press(|s: &mut State| s.saved += 1).build(k)
        // Rune follows AppKit: Return goes to the default button, Space presses the focused one. Opt in to Return.
        .press_on_return();
    let table = Table::new(|s: &State| &s.table, |s: &mut State| &mut s.table, |_| FILMS.len(), |_, i| Cow::Borrowed(FILMS[i].0))
        .name("Films")
        .column(TableColumn::new("title", "Title").flex(1.0))
        .column(TableColumn::new("year", "Year").width(64.0))
        .cell(|_, i, c| Cell::text(if c == "year" { FILMS[i].2 } else { FILMS[i].1 }))
        .build(s, k);

    let body = col()
        .key("gallery")
        .w_full()
        .h_full()
        .gap(14.0)
        .padding(20.0)
        .fill(k.c.bg_base)
        .child(text("Dionysus UI Kit: Rune Phase 0").font(k.ty.body_medium).color(k.c.text_strong))
        .child(title)
        .child(id)
        .child(row().gap(12.0).center_y().child(genre).child(save).child(text(format!("Saved {} times", s.saved)).color(k.c.text_weak)))
        .child(table.h(170.0));
    rune_kit::root(body, layer)
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[("select-open", |s| s.select_open = true)],
        ..AppSpec::new("DUK Rune gallery", (560.0, 520.0), State::default, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    fn runtime() -> Runtime<State> {
        let mut rt = Runtime::new(State::default(), view, (560.0, 520.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<State>, key: Key) {
        rt.key(KeyEvent { key, mods: Mods::default() });
        for _ in 0..20 {
            rt.frame(1.0 / 60.0);
        }
    }

    /// (path, role, label) of the focused element.
    fn focused(rt: &Runtime<State>) -> Option<(String, &'static str, String)> {
        rt.elements().iter().find(|e| e.focused).map(|e| (e.path.clone(), e.role, e.label.clone().unwrap_or_default()))
    }

    fn tab_to(rt: &mut Runtime<State>, want: impl Fn(&(String, &'static str, String)) -> bool) {
        for _ in 0..12 {
            press(rt, Key::Tab);
            if focused(rt).as_ref().is_some_and(&want) {
                return;
            }
        }
        panic!("Tab never reached the wanted control");
    }

    #[test]
    fn tab_order_visits_every_control() {
        let mut rt = runtime();
        let mut seen = Vec::new();
        for _ in 0..6 {
            press(&mut rt, Key::Tab);
            seen.push(focused(&rt).expect("Tab always lands on a control"));
        }
        println!("Tab order: {seen:#?}");
        for part in ["Title", "Film id", "genre", "Save", "films"] {
            assert!(seen.iter().any(|(p, _, l)| p.contains(part) || l.contains(part)), "Tab reaches {part}: {seen:?}");
        }
    }

    #[test]
    fn keyboard_activates_save() {
        let mut rt = runtime();
        tab_to(&mut rt, |(_, _, l)| l == "Save");
        press(&mut rt, Key::Text(" ".into()));
        assert_eq!(rt.state.saved, 1, "Space presses the focused button");
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.saved, 2, "Enter presses it too (with press_on_return)");
    }

    #[test]
    fn read_only_field_is_focusable_but_not_editable() {
        let mut rt = runtime();
        tab_to(&mut rt, |(_, _, l)| l == "Film id");
        press(&mut rt, Key::Text("x".into()));
        assert_eq!(rt.state.film_id.text.as_str(), "f2", "typing does not change a read-only field");
    }

    #[test]
    fn keyboard_opens_and_chooses_in_select() {
        let mut rt = runtime();
        tab_to(&mut rt, |(p, _, _)| p.contains("genre"));
        press(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.select_open, "Space opens the Select (Enter does not: AppKit convention)");
        press(&mut rt, Key::Down);
        press(&mut rt, Key::Enter);
        assert!(!rt.state.select_open, "Enter chooses and closes");
        assert_eq!(rt.state.genre.as_deref(), Some("Comedy"), "ArrowDown moved from Science fiction to Comedy");
    }

    #[test]
    fn accesskit_tree_names_the_controls() {
        let rt = runtime();
        let tree = rt.accessibility_tree();
        let nodes: Vec<String> = tree
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().map(|l| format!("{:?} {l:?}", n.role())))
            .collect();
        println!("AccessKit nodes with names ({} nodes total):\n{}", tree.nodes.len(), nodes.join("\n"));
        for want in ["Button \"Save\"", "\"Title\"", "\"Film id\"", "\"Genre\"", "\"Films\""] {
            assert!(nodes.iter().any(|n| n.contains(want)), "{want} in the AccessKit tree");
        }
    }
}
