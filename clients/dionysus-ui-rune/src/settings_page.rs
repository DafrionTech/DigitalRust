//! The Settings page on Rune: the standard function every client has, whatever its model
//! ([`crate::settings`] keeps the choices). Apart from `render.rs` because it names the themes it
//! offers; the shell and floorplans never branch on a theme.

use crate::render::{Skin, Ui, hex, title};
use crate::settings::{Choice, Settings};
use dionysus_theme::{Appearance, Density, Look, THEMES, TYPE, ThemeId};
use rune::{Current, El, LiveRegion, TextStyle, col, row, text};

/// A program that has the page: the client of a description, the situation gallery, or an
/// application of its own.
pub trait Host: 'static {
    fn look(&self) -> Look;
    fn settings(&self) -> &Settings;
    fn settings_mut(&mut self) -> &mut Settings;
    /// Applies `choice` and saves it.
    fn choose(&mut self, choice: Choice);
    #[cfg(feature = "map")]
    fn maps(&self) -> &crate::map_packs::MapPacks;
    #[cfg(feature = "map")]
    fn maps_mut(&mut self) -> &mut crate::map_packs::MapPacks;
}

impl Host for Ui {
    fn look(&self) -> Look {
        self.look
    }
    fn settings(&self) -> &Settings {
        &self.settings
    }
    fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }
    fn choose(&mut self, choice: Choice) {
        Ui::choose(self, choice);
    }
    #[cfg(feature = "map")]
    fn maps(&self) -> &crate::map_packs::MapPacks {
        &self.maps
    }
    #[cfg(feature = "map")]
    fn maps_mut(&mut self) -> &mut crate::map_packs::MapPacks {
        &mut self.maps
    }
}

/// The page with Back over it, as the shell shows it, for a program without the shell. Its
/// questions go into `layer`.
pub fn screen<S: Host>(s: &S, k: &Skin, layer: &mut Vec<El>) -> El {
    #[cfg(feature = "map")]
    map_dialogs(s, k, layer);
    #[cfg(not(feature = "map"))]
    let _ = layer;
    crate::render::main(crumbs::<S>(k), page(s, k), k)
}

/// Settings sits over the view it was opened from; Back returns there.
pub(crate) fn crumbs<S: Host>(k: &Skin) -> El {
    let here = text("Settings").font(TextStyle::new(13.0, 600.0)).color(k.c.text_strong).current(Current::Location);
    crate::render::crumb_bar(k).child(crate::render::back(|s: &mut S| s.settings_mut().open = false, k)).child(here)
}

/// One option of a choice on the Settings page: a radio button, the chosen one filled and edged
/// in the accent (a change of shape too, not only of colour). `content` is drawn inside it;
/// assistive technology reads `label`.
fn option(key: String, label: &str, chosen: bool, content: El, k: &Skin) -> El {
    let e = col()
        .key(key)
        .role("radio")
        .label(label.to_owned())
        .checked(chosen)
        .focusable(true)
        .press_on_return()
        .padding(k.s(12.0))
        .gap(k.s(8.0))
        .radius(k.geometry.card_radius)
        .border(if chosen { 2.0 } else { 1.0 }, if chosen { k.accent } else { k.divider })
        .focus_ring(k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus)
        .child(content.a11y_hidden());
    if chosen { k.held(e.fill(k.selection)) } else { k.interactive(e.fill(k.surface)) }
}

/// A theme in miniature, as on the ThemeSwitch board: its bar, a panel with a line of text, a
/// field and the primary action, in its own colours.
fn swatch(t: ThemeId, appearance: Appearance) -> El {
    let p = Look::new(t, appearance).palette();
    let g = t.geometry();
    let r = g.radius.min(4.0);
    let bar = rune::el().w_full().h(10.0).fill(hex(p.chrome)).border_sides([0.0, 0.0, 1.0, 0.0], hex(p.divider));
    let body = col()
        .w_full()
        .grow(1.0)
        .padding(8.0)
        .gap(5.0)
        .fill(hex(p.surface))
        .child(rune::el().w(56.0).h(4.0).radius(2.0).fill(hex(p.foreground)))
        .child(rune::el().w(80.0).h(10.0).radius(r).fill(hex(p.raised)).border(g.border_width, hex(p.border)))
        .child(rune::el().w(30.0).h(10.0).radius(r).fill(hex(p.accent)));
    let corner = g.card_radius.min(8.0);
    col().w(132.0).h(66.0).fill(hex(p.ground)).radius(corner).border(1.0, hex(p.divider)).clip_rounded(corner).child(bar).child(body)
}

/// The Settings page: the standard function every client has, whatever its model. Appearance:
/// the theme among all of `dionysus-theme`'s, the appearance where the theme has two, and the
/// density. A choice applies at once and is saved for the next start.
pub fn page<S: Host>(s: &S, k: &Skin) -> El {
    let look = s.look();
    let mut page = col().key("settings-page").w_full().gap(k.s(20.0)).child(title("Settings", k));
    if let Some(notice) = &s.settings().notice {
        page = page.child(text(notice.clone()).key("settings-notice").font(k.ty(TYPE.body)).color(k.c.warning.fg).live_region(LiveRegion::Polite));
    }
    let group = |key: &str, label: &str| row().key(key.to_owned()).role("radiogroup").label(label.to_owned()).flex_wrap().gap(k.s(12.0));
    let mut themes = group("themes", "Theme");
    for t in THEMES {
        let chosen = look.theme == t;
        let kinds = match t.appearances() {
            [_, _, ..] => "Dark and light".to_owned(),
            [only] => format!("{} only", if *only == Appearance::Dark { "Dark" } else { "Light" }),
            [] => String::new(),
        };
        let content = col()
            .gap(k.s(8.0))
            .child(swatch(t, look.appearance))
            .child(text(t.name()).font(k.ty(TYPE.label)).color(k.c.text_strong))
            .child(k.caption(if chosen { format!("{kinds} · current") } else { kinds.clone() }));
        themes = themes.child(option(format!("theme-{}", t.slug()), t.name(), chosen, content, k).description(kinds).on_press(move |s: &mut S| s.choose(Choice::Theme(t))));
    }
    let mut appearance = k.panel("appearance", "Appearance").child(k.overline("Theme", k.c.text_weak)).child(themes);
    if look.theme.appearances().len() > 1 {
        let mut modes = group("appearances", "Appearance");
        for a in look.theme.appearances().iter().copied() {
            let name = if a == Appearance::Dark { "Dark" } else { "Light" };
            let content = text(name).font(k.ty(TYPE.label)).color(k.c.text_strong);
            modes = modes.child(option(format!("appearance-{}", name.to_lowercase()), name, look.appearance == a, content, k).on_press(move |s: &mut S| s.choose(Choice::Appearance(a))));
        }
        appearance = appearance.child(k.overline("Light or dark", k.c.text_weak)).child(modes);
    }
    let mut density = group("densities", "Density");
    for (d, name, about) in [(Density::Regular, "Comfortable", "Rows 40 points tall"), (Density::Dense, "Dense", "Rows 32 points tall, half the gaps")] {
        let content = col().gap(2.0).child(text(name).font(k.ty(TYPE.label)).color(k.c.text_strong)).child(k.caption(about));
        density = density.child(option(format!("density-{}", name.to_lowercase()), name, look.density == d, content, k).description(about).on_press(move |s: &mut S| s.choose(Choice::Density(d))));
    }
    let kept = if s.settings().file.is_some() { "A choice applies at once and is kept for the next start of this application." } else { "A choice applies at once, for this run only: there is no configuration directory." };
    let page = page.child(appearance.child(k.overline("Density", k.c.text_weak)).child(density).child(k.caption(kept)));
    #[cfg(feature = "map")]
    let page = page.child(maps::section(s, k));
    page
}

#[cfg(feature = "map")]
pub(crate) use maps::dialogs as map_dialogs;

/// The Maps section (ADR-037 decision 7): the packs on this device, adding one and removing one.
#[cfg(feature = "map")]
mod maps {
    use crate::civil::Date;
    use crate::map_packs::name;
    use super::Host;
    use crate::render::Skin;
    use dionysus_map_pack::PackInfo;
    use dionysus_theme::TYPE;
    use dionysus_visualization::map::Place;
    use rune::{El, FileDialogOptions, FileDialogResult, LiveRegion, Tx, col, row, text};
    use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Spinner};

    /// The corners of a pack's area, south-west and north-east.
    fn area(info: &PackInfo) -> String {
        let [west, south, east, north] = info.bounds;
        let corner = |lat, lon| Place::new(lat, lon).map(Place::words).unwrap_or_default();
        format!("From {} to {}", corner(south, west), corner(north, east))
    }

    /// The day its data was taken, and how much room it takes.
    fn date_and_size(info: &PackInfo) -> String {
        let day = info.data_time.split('T').next().and_then(Date::parse).map_or("Date not given".to_owned(), |d| format!("Map data of {d}"));
        let size = match info.bytes as f64 {
            b if b < 999_500.0 => format!("{:.0} kB", (b / 1e3).ceil()),
            b if b < 999.5e6 => format!("{:.0} MB", b / 1e6),
            b => format!("{:.1} GB", b / 1e9),
        };
        format!("{day} · {size}")
    }

    fn choose<S: Host>(s: &mut S, tx: &mut Tx) {
        if s.maps().copying.is_some() {
            return;
        }
        let options = FileDialogOptions { title: "Add a map".into(), ..FileDialogOptions::default() }.filter("Map packs", &["pmtiles"]);
        tx.open_file(options, |s: &mut S, answer: FileDialogResult, _: &mut Tx| match answer {
            Ok(Some(path)) => s.maps_mut().add(path),
            Ok(None) => {}
            Err(e) => s.maps_mut().notice = Some(format!("The file chooser could not open: {e}")),
        });
    }

    fn remove_button<S: Host>(file: &str, press: impl Fn(&mut S) + 'static, k: &Skin) -> El {
        Button::new(format!("Remove {file}…"))
            .control_size(ControlSize::ExtraLarge)
            .label_with(|font, ink| text("Remove…").font(font).color(ink))
            .on_press(press)
            .build(k)
            .press_on_return()
            .has_popup(rune::HasPopup::Dialog)
    }

    pub(super) fn section<S: Host>(s: &S, k: &Skin) -> El {
        let maps = s.maps();
        let about = |t: String| k.caption(t).wrap().wrap_anywhere();
        let named = |file: &str| text(file.to_owned()).font(k.ty(TYPE.label)).color(k.c.text_strong).wrap().wrap_anywhere();
        // Where there is no room beside the words, the button goes under them.
        let line = |key: String| row().key(key).w_full().flex_wrap().gap(k.s(12.0)).center_y().role("listitem");
        let words = || col().w(240.0).grow(1.0).shrink().min_w(0.0).gap(k.s(2.0));
        let packs = maps.packs.open.iter().zip(&maps.packs.files).map(|(pack, path)| {
            let (file, path) = (name(path), path.clone());
            let remove = remove_button(&file, move |s: &mut S| s.maps_mut().removing = Some(path.clone()), k);
            line(format!("map-{file}")).child(words().child(named(&file)).child(about(area(pack.info()))).child(about(date_and_size(pack.info())))).child(remove)
        });
        let refused = maps.packs.refused.iter().map(|(file, why)| {
            // The folder itself stands here when it cannot be read.
            let is_file = maps.folder.as_ref().is_some_and(|f| f.display().to_string() != *file);
            let shown = file.clone();
            let remove = is_file.then(|| remove_button(file, move |s: &mut S| s.maps_mut().removing = s.maps().refused_file(&shown), k));
            line(format!("refused-{file}")).child(words().child(named(file)).child(text(format!("Cannot be used: {why}")).font(k.ty(TYPE.caption)).color(k.c.warning.fg).wrap().wrap_anywhere())).children(remove)
        });
        let mut list = packs.chain(refused).peekable();
        let shown = if list.peek().is_some() { col().key("map-list").w_full().gap(k.s(16.0)).role("list").label("Maps on this device").children(list) } else { about("No map on this device.".into()) };
        let mut section = k.panel("maps", "Maps").child(shown);
        if let Some(file) = &maps.copying {
            let copying = row().key("map-copying").w_full().gap(k.s(12.0)).center_y().busy(true).live_region(LiveRegion::Polite).children(k.motion.continuous.then(|| Spinner::new().build(k)));
            section = section.child(copying.child(words().child(text(format!("Copying {file}…")).font(k.ty(TYPE.body)).color(k.c.text_strong).wrap().wrap_anywhere())));
        }
        if let Some(notice) = &maps.notice {
            section = section.child(text(notice.clone()).key("maps-notice").font(k.ty(TYPE.body)).color(k.c.warning.fg).wrap().wrap_anywhere().live_region(LiveRegion::Polite));
        }
        // One copy at a time. Meanwhile the button keeps the focus and its place.
        let add = Button::new("Add map…").control_size(ControlSize::ExtraLarge).disabled(maps.folder.is_none()).on_press_tx(choose::<S>).build(k).key("add-map").aria_disabled(maps.copying.is_some() || maps.folder.is_none()).press_on_return().has_popup(rune::HasPopup::Dialog);
        let kept = if maps.folder.is_some() { "A map is a .pmtiles file. It is checked and copied into this application's data folder." } else { "Maps cannot be added: there is no data folder." };
        section.child(row().key("map-actions").w_full().child(add)).child(about(kept.into()))
    }

    fn remove<S: Host>(s: &mut S, tx: &mut Tx) {
        s.maps_mut().confirm_remove();
        // The button the dialog came from is gone with its map.
        tx.focus_when_shown("add-map", tx.focus_visible());
    }

    /// Dialogs: removing a map deletes its file, and so does replacing it, so each waits for
    /// confirmation, as every delete that cannot be undone.
    pub(crate) fn dialogs<S: Host>(s: &S, k: &Skin, layer: &mut Vec<El>) {
        if let Some(path) = &s.maps().removing {
            let title = format!("Remove {}?", name(path));
            question("remove-map", title, "This deletes the map's file from this device.", "Remove map", |s: &mut S| s.maps_mut().removing = None, remove, k, layer);
        }
        if let Some(path) = &s.maps().replacing {
            let title = format!("Replace {}?", name(path));
            let about = "A map file of this name is already on this device. It is deleted once the new one is checked and copied.";
            question("replace-map", title, about, "Replace map", |s: &mut S| s.maps_mut().replacing = None, |s, _| s.maps_mut().confirm_replace(), k, layer);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn question<S: Host>(key: &str, title: String, about: &str, yes: &str, keep: fn(&mut S), act: fn(&mut S, &mut Tx), k: &Skin, layer: &mut Vec<El>) {
        let actions = row()
            .w_full()
            .gap(k.s(8.0))
            .child(col().grow(1.0))
            .child(Button::new("Keep").control_size(ControlSize::Large).on_press(keep).build(k).press_on_return())
            .child(Button::new(yes).variant(ButtonVariant::Danger).control_size(ControlSize::Large).on_press_tx(act).build(k).press_on_return());
        Dialog::new(key, title)
            .description(about)
            .open(true)
            .fit()
            .on_close(keep)
            .child(col().gap(k.s(12.0)).padding(k.s(22.0)).w_full().child(actions))
            .build(k, layer);
    }
    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_packs_date_and_size_are_read_as_a_person_says_them() {
            let words = |data_time: &str, bytes| date_and_size(&PackInfo { name: String::new(), bounds: [0.0; 4], min_zoom: 0, max_zoom: 15, schema: "4.15.2".into(), data_time: data_time.into(), attribution: String::new(), bytes });
            assert_eq!(words("2027-01-01T04:00:00Z", 268_700_000), "Map data of 2027-01-01 · 269 MB");
            assert_eq!(words("", 215), "Date not given · 1 kB");
            assert_eq!(words("<b>today</b>", 999_600_000), "Date not given · 1.0 GB");
            assert_eq!(words("2027-02-30", 999_600), "Date not given · 1 MB");
        }
    }
}
