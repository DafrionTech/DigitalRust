//! Dialogs and panels.

use super::super::{Gallery, state, states};
use super::at;
use dionysus_ui_rune::components::{Dialog, Weight, small_button, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, col, row, text};
use rune_kit::Checkbox;

pub fn dialogs(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays;
    let words = |t: &str| text(t.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap();
    let button = |i: usize, name: &str| row().child(small_button(k, name, None, Weight::Secondary).on_press(move |s: &mut Gallery| at(s).dialogs[i].open()));
    let close = |i: usize, name: &str, weight: Weight| small_button(k, name, None, weight).on_press(move |s: &mut Gallery| at(s).dialogs[i].close());
    let columns = col().w_full().gap(10.0).children(["Flow", "Seal", "Last read"].into_iter().enumerate().map(|(i, name)| Checkbox::new(s.overlays.columns[i]).label(name).on_toggle(move |s: &mut Gallery| at(s).columns[i] ^= true).build(k).key(name)));
    Dialog::new("columns", &d.dialogs[0], |s: &mut Gallery| &mut at(s).dialogs[0], "Choose the columns")
        .description("They show in every list of pumps.")
        .body(columns)
        .footer(row().gap(8.0).child(close(0, "Cancel", Weight::Secondary)).child(close(0, "Save", Weight::Primary)))
        .style(s.style)
        .build(k, layer);
    Dialog::new("remove", &d.dialogs[1], |s: &mut Gallery| &mut at(s).dialogs[1], "Delete the seal check?")
        .description("Its twelve reports go with it. This cannot be undone.")
        .confirm("Delete the check", |s, tx| {
            at(s).dialogs[1].set_busy(true);
            let due = tx.clock() + 1.6;
            at(s).done = Some(due);
            tx.wake_at(due);
        })
        .danger()
        .style(s.style)
        .build(k, layer);
    let long = col().w_full().gap(12.0).children((1..=14).map(|i| words(&format!("{i}. A pump that stands still for more than thirty days is turned by hand before it starts again, and the turn is written into its history.")).key(format!("p{i}"))));
    Dialog::new("rules", &d.dialogs[2], |s: &mut Gallery| &mut at(s).dialogs[2], "House rules for pumps").body(long).footer(close(2, "Understood", Weight::Primary)).style(s.style).build(k, layer);
    states(k, [state(k, "With content and actions", button(0, "Choose columns")), state(k, "An alert that waits for its work", button(1, "Delete the check")), state(k, "Content taller than the window", button(2, "Read the rules"))])
}
