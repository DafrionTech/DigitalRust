//! The menus that stand in the page as cards.

use super::super::{Gallery, state, states};
use super::at;
use dionysus_ui_rune::components::{Avatar, FilterGroup, FilterMenu, Presence, ProfileMenu, icons, small};
use dionysus_ui_rune::render::Skin;
use rune::{El, Icon, col, text};

/// Three sliders, for settings.
static SETTINGS: Icon = Icon {
    name: "gallery-settings",
    view: 16.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/></g>"#,
};
static LEAVE: Icon = Icon {
    name: "gallery-leave",
    view: 16.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M6 13.5H3.5a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1H6M10.5 11l3-3-3-3M13.5 8H6"/></g>"#,
};

pub fn profiles(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.overlays;
    let did = |words: &'static str| move |s: &mut Gallery, _: &mut rune::Tx| at(s).did = words.to_owned();
    const STEPS: [&str; 4] = ["Add a picture", "Pick your halls", "Say when you work", "Read the house rules"];
    let whole = ProfileMenu::new("Ada Brandt", "ada.brandt@example.org")
        .avatar(Avatar::new("Ada Brandt").presence(Presence::Online))
        .item(Some(&SETTINGS), "Settings", did("Settings"))
        .item(Some(&icons::PAGE), "Guides", did("Guides"))
        .item(Some(&icons::WRENCH), "Tools", did("Tools"))
        .badge("New")
        .item(Some(&LEAVE), "Log out", did("Logged out"))
        .setup(d.steps as u64, STEPS.len() as u64)
        .next(STEPS.get(d.steps).copied().unwrap_or_default(), |s, _| at(s).steps += 1)
        .style(s.style);
    let long = ProfileMenu::new("Maximiliane von Hohenberg-Sonnenfels", "maximiliane.hohenberg@waterworks.example.org")
        .item(Some(&SETTINGS), "Settings for every hall you look after", did("Settings"))
        .item(Some(&LEAVE), "Log out", did("Logged out"))
        .style(s.style);
    states(k, [state(k, "With a profile half set up", whole.build(k)), state(k, "Long names, no steps", long.build(k)), state(k, "Last", text(d.did.clone()).font(small(400.0)).color(k.c.text_strong))])
}

pub fn filters(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let groups = [
        FilterGroup::new("hall", "Hall").option("a", "Hall A").option("b", "Hall B").option("yard", "The yard"),
        FilterGroup::new("flow", "Flow").prefix("Flow: ").option("low", "Under half").option("rated", "Around its rated flow").option("none", "None"),
        FilterGroup::new("tag", "Tag").option("water", "Drinking water").dot(k.accent).option("late", "Late").dot(k.c.warning.fg).option("broken", "Broken").dot(k.c.danger.fg),
    ];
    let menus = [("With filters", "Pumps"), ("None yet", "Filters")].into_iter().enumerate().map(|(i, (name, title))| {
        let menu = FilterMenu::new(format!("filter{i}"), &s.overlays.filters[i], move |s: &mut Gallery| &mut at(s).filters[i], &groups).title(title).style(s.style);
        let menu = if i == 1 { menu.without_hints() } else { menu };
        state(k, name, menu.build(k))
    });
    states(k, [col().w_full().gap(32.0).children(menus)])
}
