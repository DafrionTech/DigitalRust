//! What shows beside the thing it is about: hover cards, popovers, tooltips.

use super::super::{Gallery, state, states};
use super::at;
use dionysus_ui_rune::components::{Avatar, Badge, HoverCard, Popover, Presence, BadgeTone, Weight, icon_button, icons, line, small, small_button, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, Side, col, row, text};
use rune_kit::{Checkbox, Placement};

/// A name to rest on, as a link.
fn link(k: &Skin, name: &'static str) -> El {
    let e = row().key("link").radius(3.0).role("link").label(name).focusable(true).press_on_return().focus_ring(k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus);
    k.held(e).on_press(move |s: &mut Gallery| at(s).did = format!("Went to {name}")).child(text(name).font(ui(500.0)).color(k.link).a11y_hidden())
}

fn words(k: &Skin, t: &str) -> El {
    text(t.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap()
}

pub fn hover_cards(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let quiet = |t: &str| text(t.to_owned()).font(small(400.0)).color(k.c.text_weak).wrap();
    let on = |name: &'static str| HoverCard::new(name, &s.overlays.hover, |s: &mut Gallery| &mut at(s).hover);
    let person = |name: &'static str, does: &'static str, presence| {
        let card = move || {
            let who = row().gap(10.0).center_y().child(Avatar::new(name).presence(presence).on(k.c.surface_raised).size(40.0).build(k)).child(col().child(text(name).font(ui(500.0)).color(k.c.text_strong)).child(quiet(does)));
            col().gap(10.0).child(who).child(words(k, "Looks after halls A and B, weekdays until four."))
        };
        (name, card)
    };
    let (ada, ada_card) = person("Ada Brandt", "Pumps and seals", Presence::Online);
    let (jonas, jonas_card) = person("Jonas Weil", "Electrical work", Presence::Away);
    let first = on(ada).build(k, link(k, ada), ada_card, layer);
    let second = on(jonas).build(k, link(k, jonas), jonas_card, layer);
    let people = row().gap(5.0).flex_wrap().child(words(k, "Planned by")).child(first).child(words(k, "with")).child(second);
    let run = || {
        let head = row().gap(8.0).center_y().child(text("Seal check").font(ui(500.0)).color(k.c.text_strong)).child(Badge::new("Done").tone(BadgeTone::Success).dot().build(k));
        let open = small_button(k, "Open the report", None, Weight::Secondary).on_press(|s: &mut Gallery| at(s).did = "Opened the report".into());
        col().gap(10.0).child(head).child(quiet("Twelve pumps in 4m 10s, one seal to replace.")).child(row().child(open))
    };
    let report = on("Seal check").controls().width(260.0).placement(Placement::RightStart).build(k, link(k, "Seal check"), run, layer);
    states(
        k,
        [
            state(k, "Rest on a name, or go to it with Tab", people),
            state(k, "Beside it, with a button in it", row().child(report)),
            state(k, "Last", text(s.overlays.did.clone()).font(ui(400.0)).color(k.c.text_strong)),
        ],
    )
}

pub fn popovers(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays;
    let on = |i: usize, key: &str, label: &str| Popover::new(key, &d.popovers[i], move |s: &mut Gallery| &mut at(s).popovers[i], label).style(s.style);
    let trigger = |name: &str| small_button(k, name, None, Weight::Secondary);
    let form = || {
        let rows = ["Flow", "Seal", "Last read"].into_iter().enumerate().map(|(i, name)| Checkbox::new(d.columns[i]).label(name).on_toggle(move |s: &mut Gallery| at(s).columns[i] ^= true).build(k).key(name));
        let done = small_button(k, "Done", None, Weight::Primary).on_press(|s: &mut Gallery| at(s).popovers[0].close());
        col().w_full().gap(8.0).children(rows).child(row().w_full().justify_end().pt(4.0).child(done))
    };
    let columns = on(0, "columns", "Columns").title("Columns").description("They show in every list of pumps.").width(240.0).build(k, trigger("Columns"), form, layer);
    let about = || col().gap(8.0).child(words(k, "The flow is read every ten minutes. A reading is late after half an hour and is then drawn in grey.")).child(line(k)).child(text("Last read at 6:50").font(small(400.0)).color(k.c.text_weak));
    let about = on(1, "about", "How it is read").placement(Placement::RightStart).build(k, trigger("How it is read"), about, layer);
    states(k, [state(k, "A few settings", row().child(columns)), state(k, "An explanation, beside its button", row().child(about))])
}

pub fn tooltips(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let tools = row().gap(2.0).children([
        icon_button(k, &icons::COPY, "Copy", 28.0).help_keys(["Ctrl", "C"]),
        icon_button(k, &icons::RETRY, "Read again", 28.0).help_keys(["Ctrl", "R"]),
        icon_button(k, &icons::SEARCH, "Find a pump", 28.0),
    ]);
    let sides = [("Above", Side::Top), ("Below", Side::Bottom), ("Left", Side::Left), ("Right", Side::Right)];
    let sides = row().gap(8.0).children(sides.map(|(name, side)| small_button(k, name, None, Weight::Secondary).help("Where it shows").help_side(side)));
    let long = small_button(k, "Late", None, Weight::Secondary).help("No reading for half an hour. The last one was taken at 6:50 by the sensor in hall B.");
    states(k, [state(k, "Tools, with their shortcuts", tools), state(k, "On each side", sides), state(k, "Longer words", row().child(long))])
}
