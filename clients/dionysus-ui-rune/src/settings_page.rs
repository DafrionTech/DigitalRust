//! The Settings page on Rune: the standard function every client has, whatever its model
//! ([`crate::settings`] keeps the choices). Apart from `render.rs` because it names the themes it
//! offers; the shell and floorplans never branch on a theme.

use crate::render::{Skin, Ui, hex, title};
use crate::settings::Choice;
use dionysus_theme::{Appearance, Density, Look, THEMES, TYPE, ThemeId};
use rune::{El, LiveRegion, col, row, text};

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
pub fn page(s: &Ui, k: &Skin) -> El {
    let look = s.look;
    let mut page = col().key("settings-page").w_full().gap(k.s(20.0)).child(title("Settings", k));
    if let Some(notice) = &s.settings.notice {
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
        themes = themes.child(option(format!("theme-{}", t.slug()), t.name(), chosen, content, k).description(kinds).on_press(move |s: &mut Ui| s.choose(Choice::Theme(t))));
    }
    let mut appearance = k.panel("appearance", "Appearance").child(k.overline("Theme", k.c.text_weak)).child(themes);
    if look.theme.appearances().len() > 1 {
        let mut modes = group("appearances", "Appearance");
        for a in look.theme.appearances().iter().copied() {
            let name = if a == Appearance::Dark { "Dark" } else { "Light" };
            let content = text(name).font(k.ty(TYPE.label)).color(k.c.text_strong);
            modes = modes.child(option(format!("appearance-{}", name.to_lowercase()), name, look.appearance == a, content, k).on_press(move |s: &mut Ui| s.choose(Choice::Appearance(a))));
        }
        appearance = appearance.child(k.overline("Light or dark", k.c.text_weak)).child(modes);
    }
    let mut density = group("densities", "Density");
    for (d, name, about) in [(Density::Regular, "Comfortable", "Rows 40 points tall"), (Density::Dense, "Dense", "Rows 32 points tall, half the gaps")] {
        let content = col().gap(2.0).child(text(name).font(k.ty(TYPE.label)).color(k.c.text_strong)).child(k.caption(about));
        density = density.child(option(format!("density-{}", name.to_lowercase()), name, look.density == d, content, k).description(about).on_press(move |s: &mut Ui| s.choose(Choice::Density(d))));
    }
    let kept = if s.settings.file.is_some() { "A choice applies at once and is kept for the next start of this application." } else { "A choice applies at once, for this run only: there is no configuration directory." };
    page.child(appearance.child(k.overline("Density", k.c.text_weak)).child(density).child(k.caption(kept)))
}
