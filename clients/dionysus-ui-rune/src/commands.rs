//! The client's command palette (ADR-034): every list, and what the person may do with the entity on
//! screen, by ⌘K or Ctrl K. It holds the shell's own entries and the page's own actions, so nothing
//! is reached here that is not offered there.

use crate::components::{Command, Pressed, icons};
use crate::description::noun;
use crate::render::Ui;
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::view::ViewKind;
use rune::{KeyEvent, Tx};

/// The way to the Settings page.
#[doc(hidden)]
pub fn settings() -> Command {
    Command::new("settings", "Settings").group("Page").icon(&icons::PAGE).also("theme appearance density")
}

/// The way back, where there is one.
#[doc(hidden)]
pub fn back(may: bool) -> Command {
    Command::new("back", "Back").group("Page").also("previous").allowed(may)
}

/// What the person can go to and do from where they are.
pub fn commands(s: &Ui) -> Vec<Command> {
    let page = |id: String, label: &str| Command::new(id, label).group("Page").icon(&icons::PAGE);
    let may = |controller, action| s.app.client.permission(controller, action).offered();
    let mut all = Vec::new();
    if s.lookup.is_some() {
        all.push(page("inquiry".into(), "Inquiry"));
    }
    let kinds = &s.app.desc.kinds;
    // The entity on screen first: it is what the person is at.
    let at = s.app.location();
    if at.view == ViewKind::Detail && at.entity.as_ref().is_some_and(|id| s.app.client.entity(id).is_some()) && !s.settings.open {
        let name = crate::render::crumb(s, at);
        all.push(Command::new("edit", format!("Edit {name}")).group("Action").allowed(may(at.controller, "save")));
        for (i, a) in s.app.desc.page_actions.iter().enumerate().filter(|(_, a)| a.client == at.controller) {
            all.push(Command::new(format!("do-{i}"), a.label).group("Action").allowed(may(a.client, a.action)));
        }
        let asks = if s.app.delete_can_be_undone() { "" } else { "…" };
        all.push(Command::new("delete", format!("Delete {name}{asks}")).group("Action").also("remove").allowed(may(at.controller, "delete")));
    }
    all.extend(kinds.iter().map(|k| page(format!("list-{}", k.ty), k.plural)));
    all.extend(kinds.iter().map(|k| Command::new(format!("new-{}", k.ty), format!("New {}", noun(k.ty))).group("Action").also("create add").allowed(may(k.client, "create"))));
    all.push(page("model".into(), "Model diagram"));
    if s.settings.enabled {
        all.push(settings());
    }
    all.push(back(s.settings.open || s.app.client.can_go_back()));
    all
}

/// Does the command `id` of [`commands`].
pub fn run(s: &mut Ui, id: &str) {
    let kind = |of: &str| s.app.desc.kinds.iter().find(|k| k.ty == of);
    let at = s.app.location().clone();
    let choose = |action| Gesture::Choose { action, entity: at.entity.clone() };
    match id.split_once('-') {
        Some(("list", ty)) => {
            if let Some(k) = kind(ty) {
                s.go_to_list(k.client);
            }
        }
        Some(("new", ty)) => {
            if let Some(k) = kind(ty) {
                s.leave_functions();
                s.app.gesture(k.client, Gesture::Choose { action: "add", entity: None });
            }
        }
        Some(("do", i)) => {
            if let Some(a) = i.parse::<usize>().ok().and_then(|i| s.app.desc.page_actions.get(i)) {
                s.app.gesture(a.client, choose(a.action));
            }
        }
        _ => match id {
            "edit" => s.app.gesture(at.controller, choose("edit")),
            "delete" => s.app.delete(),
            "model" => s.go_to_model(),
            "settings" => s.settings.open = true,
            "inquiry" => s.go_to_inquiry(),
            "back" => s.go_back(),
            _ => {}
        },
    }
}

/// The window's keys that nothing in it took: undo, the palette's, and each command's own. None of
/// them works behind a question that waits for an answer.
pub fn key(s: &mut Ui, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.app.confirm.is_some() || s.app.removing.is_some() {
        return false;
    }
    #[cfg(feature = "map")]
    if s.maps.removing.is_some() || s.maps.replacing.is_some() {
        return false;
    }
    if let Some(id) = s.toasts.undo_key(ev, tx) {
        s.app.undo(&id);
        return true;
    }
    let commands = commands(s);
    match s.palette.key(ev, &commands, tx) {
        Pressed::No => false,
        Pressed::Taken => true,
        Pressed::Run(id) => {
            run(s, &id);
            true
        }
    }
}
