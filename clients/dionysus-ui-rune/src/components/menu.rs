//! Dropdown and context menu: actions and choices that open from a button, or where a row or a
//! canvas was pressed with the second button (Shift F10 and the menu key too). The menu itself is
//! rune-kit's `Menu`: icons, second lines, shortcuts, danger, checks, submenus, arrow keys and
//! type-ahead. Added here: the state a host keeps, closing after a pick, Up and Down on a closed
//! trigger, one menu for many rows, a quiet line for an empty menu.

use super::{Ask, Lens};
use crate::render::Skin;
use rune::{El, Key, Mods, PointerPress, Tx};
use rune_kit::{Kit, Menu, MenuEntry, MenuItem, Placement, context_menu};
use std::rc::Rc;

/// Whether a menu is open, where, and on what.
#[derive(Clone, Debug, Default)]
pub struct MenuState {
    open: bool,
    /// Where the second button was pressed; `None` for a menu under its trigger.
    at: Option<PointerPress>,
    about: String,
    /// The names on the way to the innermost open submenu, each after a "/".
    inner: Option<String>,
}

impl MenuState {
    /// A dropdown that is open from the start.
    pub fn opened() -> MenuState {
        MenuState { open: true, ..MenuState::default() }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What a context menu is about: the name given to [`opens_menu`].
    pub fn about(&self) -> &str {
        &self.about
    }

    pub fn close(&mut self) {
        (self.open, self.at, self.inner) = (false, None, None);
    }
}

/// Makes `area` open the context menu kept at `at`, about `about`. Rows of one list can share a
/// menu, each with its own name.
pub fn opens_menu<S: 'static>(area: El, about: impl Into<String>, at: impl Fn(&mut S) -> &mut MenuState + 'static) -> El {
    let about = about.into();
    area.on_secondary_press(move |s: &mut S, p, _| *at(s) = MenuState { open: true, at: Some(p), about: about.clone(), inner: None })
}

/// The menu for a [`MenuState`]. Give each entry's look as a rune-kit [`MenuItem`] and what it does
/// beside it.
pub struct ActionMenu<'a, S> {
    key: String,
    /// The names on the way to this submenu, as in [`MenuState`]; empty for the menu itself.
    path: String,
    state: &'a MenuState,
    at: Lens<S, MenuState>,
    title: String,
    end: bool,
    above: bool,
    entries: Vec<MenuEntry>,
    /// The key of the last entry that can be picked, where Up opens the menu.
    last: Option<String>,
}

impl<'a, S: 'static> ActionMenu<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a MenuState, at: impl Fn(&mut S) -> &mut MenuState + 'static) -> Self {
        ActionMenu { key: key.into(), path: String::new(), state, at: Rc::new(at), title: String::new(), end: false, above: false, entries: Vec::new(), last: None }
    }

    /// A quiet heading over the entries; it also names the menu.
    pub fn title(mut self, words: impl Into<String>) -> Self {
        self.title = words.into();
        self
    }

    /// The menu's right edge on the trigger's, for a trigger at the right of its row.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }

    /// Opens over its trigger. Either way it turns round where there is no room.
    pub fn above(mut self) -> Self {
        self.above = true;
        self
    }

    fn push(&mut self, item: MenuItem) {
        let key = format!("{}-entry{}", self.key, self.entries.len());
        self.last = Some(key.clone());
        self.entries.push(MenuEntry::item(item.key(key)));
    }

    /// An action; picking it closes the menu.
    pub fn item(mut self, item: MenuItem, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        let at = self.at.clone();
        self.push(item.on_select_tx(move |s: &mut S, tx| {
            at(s).close();
            f(s, tx);
        }));
        self
    }

    /// A choice that is `on` or not; the menu stays open, so several can be picked.
    pub fn choice(mut self, item: MenuItem, on: bool, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.push(item.checked(on).on_select_tx(f));
        self
    }

    /// Shown, but it cannot be picked.
    pub fn off(mut self, item: MenuItem) -> Self {
        let last = self.last.clone();
        self.push(item.disabled(true));
        self.last = last;
        self
    }

    /// A line between groups.
    pub fn line(mut self) -> Self {
        self.entries.push(MenuEntry::Separator);
        self
    }

    /// An entry that opens `entries` beside it. `name` tells it from the menu's other submenus.
    pub fn more(mut self, item: MenuItem, name: &str, entries: impl FnOnce(Self) -> Self) -> Self {
        let at = self.at.clone();
        let (above, path) = (self.path.clone(), format!("{}/{name}", self.path));
        let inside = entries(ActionMenu { key: format!("{}-{name}", self.key), path: path.clone(), state: self.state, at: at.clone(), title: String::new(), end: false, above: false, entries: Vec::new(), last: None });
        let open = shows(&self.state.inner, &path);
        self.push(item.submenu(inside.entries, open).on_submenu(move |s: &mut S, open| {
            let inner = &mut at(s).inner;
            // A row that closes late leaves the submenu opened since alone.
            if open {
                *inner = Some(path.clone());
            } else if shows(inner, &path) {
                *inner = (!above.is_empty()).then(|| above.clone());
            }
        }));
        self
    }

    fn fill(self, menu: Menu) -> Menu {
        let mut menu = menu;
        if !self.title.is_empty() {
            menu = menu.label(self.title.clone()).group_label(self.title);
        }
        if self.entries.is_empty() {
            menu = menu.group_label("Nothing here yet");
        }
        for e in self.entries {
            menu = match e {
                MenuEntry::Item(i) => menu.item(*i),
                MenuEntry::Separator => menu.separator(),
                MenuEntry::Label(l) => menu.group_label(l),
            };
        }
        let at = self.at;
        menu.on_close(move |s: &mut S| at(s).close())
    }

    /// The menu under `trigger`, a button without a handler of its own: a press opens it, and so
    /// do Down and, on its last entry, Up.
    pub fn dropdown(self, trigger: El, k: &Skin, layer: &mut Vec<El>) -> El {
        let open = self.state.open && self.state.at.is_none();
        let show: Ask<S> = {
            let at = self.at.clone();
            Rc::new(move |s, _| *at(s) = MenuState { open: true, ..MenuState::default() })
        };
        let (pressed, last) = (show.clone(), self.last.clone());
        let trigger = trigger.on_press_tx(move |s: &mut S, tx| pressed(s, tx)).on_key(move |s: &mut S, e, tx| {
            if open || e.mods != Mods::default() || !matches!(e.key, Key::Down | Key::Up) {
                return false;
            }
            show(s, tx);
            if let (Key::Up, Some(last)) = (&e.key, &last) {
                tx.focus_when_shown(last.clone(), true);
            }
            true
        });
        let placement = match (self.above, self.end) {
            (false, false) => Placement::BottomStart,
            (false, true) => Placement::BottomEnd,
            (true, false) => Placement::TopStart,
            (true, true) => Placement::TopEnd,
        };
        let menu = Menu::new(self.key.clone()).trigger(trigger).placement(placement).open(open);
        self.fill(menu).build(&quiet(k), layer)
    }

    /// The menu where `area`, or a row in it, was pressed; mark those with [`opens_menu`].
    pub fn context(self, area: El, k: &Skin, layer: &mut Vec<El>) -> El {
        let menu = context_menu(self.key.clone(), area, self.state.at.filter(|_| self.state.open && !self.entries.is_empty()));
        self.fill(menu).build(&quiet(k), layer)
    }
}

/// Whether the submenu at `path` is open, itself or on the way to one inside it.
fn shows(inner: &Option<String>, path: &str) -> bool {
    inner.as_deref().and_then(|i| i.strip_prefix(path)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The kit with the lines between a menu's groups as faint as a card's, not a control's edge.
fn quiet(k: &Skin) -> Kit {
    let mut kit = k.kit.clone();
    kit.c.border_muted = k.divider;
    kit
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::super::{Weight, small_button};
    use super::*;
    use rune::{Cx, KeyEvent, col, row, text};

    #[derive(Default)]
    struct Host {
        menu: MenuState,
        rows: MenuState,
        said: Vec<String>,
        wrap: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let menu = ActionMenu::new("m", &s.menu, |s: &mut Host| &mut s.menu)
            .item(MenuItem::new("Rename"), |s, _| s.said.push("rename".into()))
            .choice(MenuItem::new("Wrap lines"), s.wrap, |s, _| s.wrap ^= true)
            .more(MenuItem::new("Move to"), "move", |m| m.item(MenuItem::new("Archive"), |s, _| s.said.push("archive".into())))
            .item(MenuItem::new("Delete").danger(true), |s, _| s.said.push("delete".into()))
            .off(MenuItem::new("Restore"))
            .dropdown(small_button(k, "Actions", None, Weight::Secondary), k, &mut layer);
        let line = |name: &'static str| opens_menu(row().h(30.0).w(200.0).role("button").label(name).focusable(true), name, |s: &mut Host| &mut s.rows).child(text(name));
        let about = s.rows.about().to_owned();
        let rows = ActionMenu::new("r", &s.rows, |s: &mut Host| &mut s.rows).title(about.clone()).item(MenuItem::new("Open"), move |s, _| s.said.push(format!("open {about}")));
        let rows = rows.context(col().child(line("a.txt")).child(line("b.txt")), k, &mut layer);
        rune_kit::root(col().child(menu).child(rows), layer)
    }

    fn open() -> Window<Host> {
        window(Host::default(), view, |_, _, _| false)
    }

    #[test]
    fn a_pick_closes_the_menu_and_a_choice_does_not() {
        let mut w = open();
        w.press("Actions");
        w.wait(0.3);
        w.press("Wrap lines");
        w.wait(0.3);
        assert!(w.rt.state.wrap && w.rt.state.menu.is_open());
        w.press("Restore");
        assert!(w.rt.state.menu.is_open(), "what is off does nothing");
        w.press("Rename");
        w.wait(0.3);
        assert!(!w.rt.state.menu.is_open());
        assert_eq!(w.rt.state.said, ["rename"]);
    }

    #[test]
    fn the_arrows_open_it_on_its_first_or_last_entry() {
        let mut w = open();
        w.tab_to("Actions");
        w.key(Key::Down);
        w.wait(0.3);
        assert_eq!(w.focused(), "Rename");
        w.key(Key::Escape);
        w.wait(0.3);
        assert_eq!(w.focused(), "Actions", "the focus comes back");
        w.key(Key::Up);
        w.wait(0.3);
        assert_eq!(w.focused(), "Delete", "Restore is off");
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!(w.rt.state.said, ["delete"]);
        assert_eq!(w.focused(), "Actions");
    }

    #[test]
    fn the_keyboard_goes_into_a_submenu_and_back() {
        let mut w = open();
        w.tab_to("Actions");
        w.key(Key::Enter);
        w.wait(0.3);
        w.key(Key::Text("m".into()));
        assert_eq!(w.focused(), "Move to", "a letter jumps to the entry");
        w.key(Key::Right);
        w.wait(0.3);
        assert_eq!(w.focused(), "Archive");
        w.key(Key::Left);
        w.wait(0.3);
        assert_eq!(w.focused(), "Move to");
        w.key(Key::Right);
        w.wait(0.3);
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!(w.rt.state.said, ["archive"]);
        assert!(!w.rt.state.menu.is_open());
    }

    #[test]
    fn one_context_menu_serves_every_row() {
        let mut w = open();
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("b.txt")).unwrap().rect;
        w.rt.secondary_down(r[0] + 20.0, r[1] + 10.0);
        w.rt.secondary_up(r[0] + 20.0, r[1] + 10.0);
        w.wait(0.3);
        w.press("Open");
        w.wait(0.3);
        w.tab_to("a.txt");
        w.rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
        w.wait(0.3);
        assert!(w.shows("Open"), "{:?}", w.read());
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!(w.rt.state.said, ["open b.txt", "open a.txt"]);
        assert_eq!(w.focused(), "a.txt");
    }

    #[test]
    fn a_submenu_opens_inside_a_submenu() {
        let view: fn(&MenuState, &mut Cx<MenuState>) -> El = |s, _| {
            let (k, mut layer) = (&skin(), Vec::new());
            let menu = ActionMenu::new("m", s, |s: &mut MenuState| s)
                .more(MenuItem::new("Site"), "a", |m| m.more(MenuItem::new("Hall"), "b", |m| m.item(MenuItem::new("Pump"), |_, _| {})).more(MenuItem::new("Yard"), "c", |m| m.item(MenuItem::new("Gate"), |_, _| {})))
                .dropdown(small_button(k, "Go to", None, Weight::Secondary), k, &mut layer);
            rune_kit::root(row().child(menu), layer)
        };
        let mut w = window(MenuState::default(), view, |_, _, _| false);
        w.tab_to("Go to");
        w.key(Key::Enter);
        w.wait(0.3);
        for (key, focus) in [(Key::Right, "Hall"), (Key::Right, "Pump"), (Key::Left, "Hall"), (Key::Down, "Yard"), (Key::Right, "Gate"), (Key::Left, "Yard"), (Key::Left, "Site")] {
            w.key(key.clone());
            w.wait(0.3);
            assert_eq!(w.focused(), focus, "after {key:?}");
        }
        assert!(!w.shows("Hall"), "{:?}", w.read());
    }
}
