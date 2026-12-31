//! What opens over the page: menus, dialogs, hover cards. For a picture, `--open NAME` starts with
//! one of them open: `dialog`, `alert`, `long`, `menu`, `columns`, `empty`, `card`, `report`, `popover`,
//! `about`, `palette`, `search`, `undo` and `toasts`.

mod cards;
mod floating;
mod menus;
mod panels;
mod quick;

use super::{Gallery, Item};
use dionysus_ui_rune::components::{DialogState, FilterState, HoverCardState, MenuState, PopoverState};
use rune::Tx;

pub const ITEMS: &[Item] = &[
    Item { slug: "command-palette", name: "Command palette", draw: quick::palette },
    Item { slug: "context-menu", name: "Context menu", draw: menus::context },
    Item { slug: "dialog", name: "Dialog", draw: panels::dialogs },
    Item { slug: "dropdown-menu", name: "Dropdown menu", draw: menus::dropdowns },
    Item { slug: "filter-menu", name: "Filter menu", draw: cards::filters },
    Item { slug: "hover-card", name: "Hover card", draw: floating::hover_cards },
    Item { slug: "popover", name: "Popover", draw: floating::popovers },
    Item { slug: "profile-menu", name: "Profile menu", draw: cards::profiles },
    Item { slug: "toast", name: "Toast", draw: quick::toasts },
    Item { slug: "tooltip", name: "Tooltip", draw: floating::tooltips },
];

/// What `--open` asks for.
fn asked() -> String {
    let args = rune::extra_args();
    args.iter().position(|a| a == "--open").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default()
}

pub struct Demo {
    dialogs: [DialogState; 3],
    /// When the alert's work is done.
    done: Option<f64>,
    menus: [MenuState; 4],
    /// The density a menu picked, and the columns it shows.
    density: usize,
    columns: [bool; 3],
    hover: HoverCardState,
    popovers: [PopoverState; 2],
    filters: [FilterState; 2],
    /// How many steps of the profile are done.
    steps: usize,
    /// The last thing a menu did.
    did: String,
    pub quick: quick::Demo,
}

impl Default for Demo {
    fn default() -> Demo {
        let ask = asked();
        let dialog = |name: &str| {
            let mut d = DialogState::default();
            if ask == name {
                d.open();
            }
            d
        };
        let menu = |name: &str| if ask == name { MenuState::opened() } else { MenuState::default() };
        let popover = |name: &str| if ask == name { PopoverState::opened() } else { PopoverState::default() };
        Demo {
            dialogs: [dialog("dialog"), dialog("alert"), dialog("long")],
            done: None,
            menus: [menu("menu"), menu("columns"), menu("empty"), MenuState::default()],
            density: 1,
            columns: [true, true, false],
            hover: match ask.as_str() {
                "card" => HoverCardState::opened("Ada Brandt"),
                "report" => HoverCardState::opened("Seal check"),
                _ => HoverCardState::default(),
            },
            popovers: [popover("popover"), popover("about")],
            filters: [
                FilterState::open(["tag"]).with("hall", "a").with("flow", "low").with("flow", "none").with("tag", "late").with("tag", "broken"),
                FilterState::open(["hall"]),
            ],
            steps: 1,
            did: "Nothing yet".into(),
            quick: quick::Demo::new(&ask),
        }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.dialogs.iter_mut().fold(self.hover.poll(now, tx) | self.quick.poll(now, tx), |changed, d| changed | d.poll(now, tx));
        if let Some(due) = self.done {
            if now >= due {
                self.done = None;
                self.dialogs[1].close();
                changed = true;
            } else {
                tx.wake_at(due);
            }
        }
        changed
    }
}

/// The overlays' state, from the gallery.
fn at(s: &mut Gallery) -> &mut Demo {
    &mut s.overlays
}
