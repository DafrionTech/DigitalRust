//! Menus of actions and choices.

use super::super::{Gallery, state, states};
use super::at;
use dionysus_ui_rune::components::{ActionMenu, Weight, icons, opens_menu, small, small_button, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, row, spacer, text};
use rune_kit::MenuItem;

pub fn dropdowns(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays;
    let did = |words: &'static str| move |s: &mut Gallery, _: &mut rune::Tx| at(s).did = words.to_owned();
    let trigger = |words: &str| small_button(k, words, None, Weight::Secondary);
    let actions = ActionMenu::new("actions", &d.menus[0], |s: &mut Gallery| &mut at(s).menus[0])
        .title("Pump 4")
        .item(MenuItem::new("Read again").icon(&icons::RETRY).shortcut("⌘R"), did("Read again"))
        .item(MenuItem::new("Plan the work").icon(&icons::WRENCH).description("Pick a day and who does it"), did("Planned"))
        .more(MenuItem::new("Move to"), "move", |m| m.item(MenuItem::new("Hall A"), did("Moved to hall A")).item(MenuItem::new("Hall B"), did("Moved to hall B")))
        .off(MenuItem::new("Copy its report").icon(&icons::COPY))
        .line()
        .item(MenuItem::new("Take out of service").icon(&icons::ERROR).danger(true), did("Taken out of service"))
        .dropdown(trigger("Actions"), k, layer);
    let mut choices = ActionMenu::new("choices", &d.menus[1], |s: &mut Gallery| &mut at(s).menus[1]).title("Row height");
    for (i, name) in ["Compact", "Comfortable", "Large"].into_iter().enumerate() {
        choices = choices.choice(MenuItem::new(name), d.density == i, move |s, _| at(s).density = i);
    }
    choices = choices.line();
    for (i, name) in ["Flow", "Seal", "Last read"].into_iter().enumerate() {
        choices = choices.choice(MenuItem::new(name), d.columns[i], move |s, _| at(s).columns[i] ^= true);
    }
    let choices = choices.end().dropdown(trigger("Rows and columns"), k, layer);
    let empty = ActionMenu::new("empty", &d.menus[2], |s: &mut Gallery| &mut at(s).menus[2]).dropdown(trigger("Recent reports"), k, layer);
    states(
        k,
        [
            state(k, "Actions, with a submenu", row().gap(12.0).center_y().child(actions).child(text(format!("Last: {}", d.did)).font(small(400.0)).color(k.c.text_weak))),
            state(k, "Choices, which keep it open", row().w_full().child(spacer()).child(choices)),
            state(k, "Nothing in it", row().child(empty)),
        ],
    )
}

pub fn context(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays;
    let line = |name: &'static str, words: &str| {
        let e = row().key(name).w_full().h(40.0).px(12.0).gap(10.0).center_y().radius(k.geometry.radius).role("button").label(name).focusable(true).focus_ring(k.geometry.focus_width, -2.0, k.c.border_focus);
        let e = if d.menus[3].is_open() && d.menus[3].about() == name { e.fill(k.selection) } else { k.interactive(e.hit()) };
        opens_menu(e, name, |s: &mut Gallery| &mut at(s).menus[3]).child(text(name).font(ui(500.0)).color(k.c.text_strong)).child(spacer()).child(text(words.to_owned()).font(small(400.0)).color(k.c.text_weak))
    };
    let list = dionysus_ui_rune::components::card(k, "files").w_full().padding(4.0).child(line("Weekly report", "Monday")).child(line("Seal check", "Tuesday")).child(line("Price list", "1 March"));
    let about = d.menus[3].about().to_owned();
    let did = move |what: &'static str| {
        let about = about.clone();
        move |s: &mut Gallery, _: &mut rune::Tx| at(s).did = format!("{what} {about}")
    };
    let list = ActionMenu::new("files", &d.menus[3], |s: &mut Gallery| &mut at(s).menus[3])
        .title(d.menus[3].about())
        .item(MenuItem::new("Open").shortcut("↵"), did("Opened"))
        .item(MenuItem::new("Copy a link").icon(&icons::COPY), did("Copied"))
        .line()
        .item(MenuItem::new("Delete").danger(true), did("Deleted"))
        .context(list, k, layer);
    states(k, [state(k, "Press a row with the second button, or Shift F10 on it", list), state(k, "Last", text(d.did.clone()).font(ui(400.0)).color(k.c.text_strong))])
}
