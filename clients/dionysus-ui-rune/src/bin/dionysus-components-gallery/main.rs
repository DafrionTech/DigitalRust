//! The component gallery: every component of `COMPONENTS.md` with its states,
//! live, in every theme. Sample content is invented.
//! `cargo run --bin dionysus-components-gallery`; headless: `-- --item tool-call-card --snap out.png`,
//! with `--look yara|enterprise|dafrion|…`, `--light`, `--tray`, `--still` and `--at SECONDS`;
//! `-- --list` prints the items.

#![forbid(unsafe_code)]

mod agent;
mod connections;
mod controls;
mod conversation;
mod display;
mod feedback;
mod illustrations;
mod moving;
mod overlays;
#[cfg(test)]
mod pressed;

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::components::{Style, small, ui};
use dionysus_ui_rune::render::{Skin, heading};
use rune::{AppSpec, Current, Cx, El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant};

/// Draws one item's states. Overlays go into the layer, which is mounted over the window.
type Draw = fn(&Gallery, &Skin, &mut Vec<El>) -> El;

/// One item: affectUI's slug for it, its name, and how its states are drawn.
pub struct Item {
    slug: &'static str,
    name: &'static str,
    draw: Draw,
}

/// The gallery's groups, in the order of the list.
const GROUPS: &[(&str, &[Item])] = &[
    ("Agent", agent::ITEMS),
    ("Reports", feedback::ITEMS),
    ("Conversation", conversation::ITEMS),
    ("Controls", controls::ITEMS),
    ("Display", display::ITEMS),
    ("Overlays", overlays::ITEMS),
    ("Blocks and motion", moving::ITEMS),
    ("Connections", connections::ITEMS),
    ("Illustrations", illustrations::ITEMS),
];

pub struct Gallery {
    look: Look,
    style: Style,
    item: &'static str,
    /// Only the item, without the list and the bar, as a picture shows it.
    bare: bool,
    agent: agent::Demo,
    feedback: feedback::Demo,
    conversation: conversation::Demo,
    controls: controls::Demo,
    display: display::Demo,
    overlays: overlays::Demo,
    moving: moving::Demo,
    connections: connections::Demo,
    illustrations: illustrations::Demo,
}

/// What `--open` asks for, for a picture of something open.
fn asked() -> String {
    let args = rune::extra_args();
    args.iter().position(|a| a == "--open").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default()
}

fn items() -> impl Iterator<Item = &'static Item> {
    GROUPS.iter().flat_map(|(_, items)| items.iter())
}

fn init() -> Gallery {
    let args = rune::extra_args();
    let on = |flag: &str| args.iter().any(|a| a == flag);
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str);
    let theme = value("--look").map_or(ThemeId::Yara, |t| ThemeId::parse(t).unwrap_or_else(|| panic!("no theme {t}")));
    let mut look = Look::new(theme, if on("--light") { Appearance::Light } else { Appearance::Dark });
    look.motion.energy_saving = on("--still");
    let item = value("--item").map(|want| items().find(|i| i.slug == want).unwrap_or_else(|| panic!("no item {want}")).slug);
    Gallery { look, style: if on("--tray") { Style::Tray } else { Style::Clean }, item: item.unwrap_or(GROUPS[0].1[0].slug), bare: item.is_some(), agent: agent::Demo::default(), feedback: feedback::Demo::default(), conversation: conversation::Demo::default(), controls: controls::Demo::default(), display: display::Demo::default(), overlays: overlays::Demo::default(), illustrations: illustrations::Demo::default(), connections: connections::Demo::default(), moving: moving::Demo::default() }
}

fn poll(s: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    // `|`, so every group is told the time.
    s.agent.poll(now, tx) | s.feedback.poll(now, tx) | s.conversation.poll(now, tx) | s.controls.poll(now, tx) | s.display.poll(now, tx) | s.overlays.poll(now, tx) | s.illustrations.poll(now, tx) | s.connections.poll(now, tx) | s.moving.poll(now, tx)
}

/// The keys of the page that has any.
fn key(s: &mut Gallery, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    matches!(s.item, "toast" | "command-palette") && s.overlays.quick.key(ev, tx)
}

/// A labelled state on an item's page.
pub fn state(k: &Skin, words: &str, e: El) -> El {
    col().key(words.to_owned()).w_full().gap(k.s(8.0)).child(text(words.to_owned()).font(small(500.0)).color(k.c.text_weak)).child(e)
}

/// States one under the other, 32 points apart.
pub fn states(k: &Skin, all: impl IntoIterator<Item = El>) -> El {
    col().key("states").w_full().max_w(560.0).gap(k.s(32.0)).children(all)
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let k = &Skin::new(look);
    cx.help_look(dionysus_ui_rune::components::tooltip_look(k, s.style));
    let mut layer = Vec::new();
    let item = items().find(|i| i.slug == s.item).expect("the item is one of the list's");
    let page = col().key(item.slug).w_full().padding(k.s(32.0)).gap(k.s(24.0)).child(heading(item.name, k)).child((item.draw)(s, k, &mut layer));
    let page = k.scroll_bar(col().key("page").grow(1.0).min_w(0.0).h_full().scroll(ScrollSpec { stick_bottom: false }).child(page));
    let body = row().key("gallery").w_full().h_full().fill(k.ground);
    let body = if s.bare { body.child(page) } else { body.child(list(s, k)).child(page) };
    rune_kit::root(body, layer)
}

fn list(s: &Gallery, k: &Skin) -> El {
    let mut e = col().key("items").w_full().gap(2.0).padding(k.s(12.0));
    for (group, items) in GROUPS {
        e = e.child(k.overline(group, k.c.text_weak).px(10.0).pt(12.0).pb(4.0));
        for i in *items {
            let current = i.slug == s.item;
            let b = row().key(i.slug).w_full().h(30.0).px(10.0).center_y().radius(6.0).role("button").label(i.name).focusable(true).press_on_return().focus_ring(2.0, -2.0, k.c.border_focus);
            let b = if current { b.fill(k.selection).current(Current::Page) } else { k.interactive(b) };
            e = e.child(b.on_press(move |s: &mut Gallery| s.item = i.slug).child(text(i.name).font(ui(400.0)).color(k.c.text_strong).a11y_hidden()));
        }
    }
    let b = |label: String, f: fn(&mut Gallery)| Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return().w_full();
    let tools = col()
        .key("tools")
        .w_full()
        .padding(k.s(12.0))
        .gap(k.s(6.0))
        .border_sides([1.0, 0.0, 0.0, 0.0], k.divider)
        .child(b(s.look.name(), |s| s.look = s.look.next()))
        .child(b(format!("Style: {}", if s.style == Style::Clean { "clean" } else { "tray" }), |s| s.style = if s.style == Style::Clean { Style::Tray } else { Style::Clean }))
        .child(b(format!("Reduced motion: {}", if s.look.motion.reduced { "on" } else { "off" }), |s| s.look.motion.reduced ^= true));
    let e = k.scroll_bar(col().key("list").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(e));
    col().key("side").w(230.0).h_full().fill(k.chrome).border_sides([0.0, 1.0, 0.0, 0.0], k.divider).child(e).child(tools)
}

fn main() {
    if std::env::args().any(|a| a == "--list") {
        items().for_each(|i| println!("{}", i.slug));
        return;
    }
    let spec = AppSpec { poll: Some(poll), on_key: Some(key), ..AppSpec::new("Dionysus components", (1080.0, 820.0), init, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_changes_colour_while_it_is_pressed() {
        let mut silent = Vec::new();
        for item in items() {
            let mut s = init();
            (s.item, s.bare, s.look.motion.reduced) = (item.slug, true, true);
            let mut rt = rune::Runtime::new(s, view, (640.0, 3000.0), rune::Env { system_dark: true, scale: 1.0 });
            rt.frame(0.0);
            silent.extend(pressed::silent(&mut rt).into_iter().map(|c| format!("{}: {c}", item.slug)));
        }
        assert!(silent.is_empty(), "{silent:#?}");
    }
}
