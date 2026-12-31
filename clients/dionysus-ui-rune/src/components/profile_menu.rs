//! Profile menu: a card with who is signed in, what they can do, and how much of their profile is
//! set up, with the next step to take. It stands in a page or a side bar as it is; in a
//! [`Popover`](super::Popover) it opens from an avatar. rune-kit's `Menu` is only ever a popup
//! without a head or a foot, so the rows are drawn here.

use super::icons::icon;
use super::{Ask, Avatar, Badge, Style, BadgeTone, card, ease, figures, glide, glyph, grouped, line, pressable, small, tray, ui, wash};
use crate::render::Skin;
use rune::{Edge, El, Icon, ScrollSpec, Transition, Tx, col, el, row, spacer, text};
use std::rc::Rc;

icon!(NEXT, "1.4", r#"<path d="M3.5 8h9M8.75 4.25 12.5 8l-3.75 3.75"/>"#);

/// How tall the rows get before they scroll.
const TALLEST: f32 = 320.0;

struct Row<S> {
    icon: Option<&'static Icon>,
    label: String,
    badge: String,
    f: Ask<S>,
}

struct Setup<S> {
    done: u64,
    total: u64,
    next: Option<(String, Ask<S>)>,
}

/// The card; a builder that ends in [`ProfileMenu::build`].
pub struct ProfileMenu<S> {
    name: String,
    email: String,
    avatar: Option<Avatar>,
    rows: Vec<Row<S>>,
    setup: Option<Setup<S>>,
    style: Style,
}

impl<S: 'static> ProfileMenu<S> {
    /// Who is signed in.
    pub fn new(name: impl Into<String>, email: impl Into<String>) -> Self {
        ProfileMenu { name: name.into(), email: email.into(), avatar: None, rows: Vec::new(), setup: None, style: Style::default() }
    }

    /// Their picture; the initials of the name unless said. It is drawn at the card's own size.
    pub fn avatar(mut self, avatar: Avatar) -> Self {
        self.avatar = Some(avatar);
        self
    }

    /// Something they can do.
    pub fn item(mut self, icon: Option<&'static Icon>, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.rows.push(Row { icon, label: label.into(), badge: String::new(), f: Rc::new(f) });
        self
    }

    /// After [`item`](ProfileMenu::item): a word at the end of its row, such as "New".
    pub fn badge(mut self, words: impl Into<String>) -> Self {
        if let Some(r) = self.rows.last_mut() {
            r.badge = words.into();
        }
        self
    }

    /// How many steps of setting up the profile are done.
    pub fn setup(mut self, done: u64, total: u64) -> Self {
        self.setup = Some(Setup { done: done.min(total), total, next: None });
        self
    }

    /// After [`setup`](ProfileMenu::setup): the next step, while some are open.
    pub fn next(mut self, step: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        if let Some(s) = &mut self.setup {
            s.next = Some((step.into(), Rc::new(f)));
        }
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let on_tray = self.style == Style::Tray;
        let radius = k.geometry.card_radius;
        let who = self.who(k);
        let rows = self.rows.into_iter().enumerate().map(|(i, r)| action(k, r, i, on_tray));
        // One stop for Tab; the arrows, Home and End go through the rows.
        let rows = col().key("rows").w_full().role("menu").label("Account").focus_group().gap(if on_tray { 2.0 } else { 0.0 }).children(rows);
        let rows = k.scroll_bar(col().key("scroll").w_full().max_h(TALLEST).scroll(ScrollSpec { stick_bottom: false }).child(rows)).w_full();
        let setup = self.setup.map(|s| progress(k, s, on_tray));
        if on_tray {
            let inside = card(k, "card").w_full().clip_rounded(radius).child(who.px(18.0).pt(16.0).pb(12.0)).child(rows.px(8.0).pb(8.0));
            return tray(k, "profile").w_full().max_w(320.0).child(inside).children(setup.map(|s| s.px(14.0).pt(10.0).pb(8.0)));
        }
        let e = card(k, "profile").w_full().max_w(260.0).clip_rounded(radius).child(who.px(12.0).pt(12.0).pb(10.0)).child(line(k)).child(rows.padding(4.0));
        match setup {
            Some(s) => e.child(line(k)).child(s.px(12.0).pt(10.0).pb(8.0)),
            None => e,
        }
    }

    fn who(&self, k: &Skin) -> El {
        let on_tray = self.style == Style::Tray;
        let avatar = self.avatar.clone().unwrap_or_else(|| Avatar::new(&self.name)).size(if on_tray { 40.0 } else { 32.0 });
        let name = self.name.trim();
        let cut = |words: &str, e: El| e.truncate().help_when_truncated(words.to_owned());
        let name = (!name.is_empty()).then(|| cut(name, text(name.to_owned()).key("name").font(ui(500.0)).color(k.c.text_strong)));
        let email = cut(&self.email, text(self.email.clone()).key("email").font(small(400.0)).color(k.c.text_weak));
        // The words beside the picture say who it is.
        row().key("who").w_full().gap(if on_tray { 12.0 } else { 10.0 }).center_y().child(avatar.build(k).a11y_hidden()).child(col().shrink().min_w(0.0).children(name).child(email))
    }
}

fn action<S: 'static>(k: &Skin, r: Row<S>, i: usize, on_tray: bool) -> El {
    let label = if r.badge.is_empty() { r.label.clone() } else { format!("{}, {}", r.label, r.badge) };
    let e = row().key(format!("row{i}")).w_full().h(if on_tray { 36.0 } else { 32.0 }).px(if on_tray { 10.0 } else { 8.0 }).gap(10.0).center_y().radius((k.geometry.radius - 2.0).max(4.0));
    let e = super::ring(pressable(e, k, label), k, -k.geometry.focus_width).role("menuitem").on_press_tx(move |s: &mut S, tx| (r.f)(s, tx));
    let icon = el().key("icon").size(16.0, 16.0).children(r.icon.map(|i| glyph(i, 16.0, k.c.text_weak)));
    let words = text(r.label.clone()).font(ui(400.0)).color(k.c.text_strong).truncate().help_when_truncated(r.label).grow(1.0).min_w(0.0).a11y_hidden();
    e.child(icon).child(words).children((!r.badge.is_empty()).then(|| Badge::new(r.badge).tone(BadgeTone::Info).style(if on_tray { Style::Tray } else { Style::Clean }).build(k).a11y_hidden()))
}

fn progress<S: 'static>(k: &Skin, s: Setup<S>, on_tray: bool) -> El {
    let part = if s.total == 0 { 0.0 } else { s.done as f32 / s.total as f32 };
    let count = format!("{}/{}", grouped(s.done), grouped(s.total));
    let (title, count) = (text("Profile setup").font(small(500.0)).color(k.c.text_strong), text(count).font(figures(small(400.0))).color(k.c.text_weak));
    let head = row().key("head").w_full().center_y().a11y_hidden().child(title).child(spacer()).child(count);
    let fill = el().key("fill").h_full().w_frac(part).radius(2.0).fill(k.accent).motion(glide(k));
    // It fills from its start as the card comes in.
    let fill = if k.motion.overlay > 0.0 { fill.transition(Transition::reveal(Edge::Leading)).transition_motion(ease(k, 0.9), ease(k, 0.1)).enter_delay(0.15) } else { fill };
    let bar = el().key("bar").w_full().h(4.0).radius(2.0).fill(k.c.text_strong.alpha(wash(k).a * 2.0));
    let bar = bar.role("progressbar").label("Profile setup").range_value(f64::from(part * 100.0).round(), 0.0, 100.0).child(fill);
    let next = s.next.filter(|_| s.done < s.total).map(|(step, f)| {
        let e = row().key("next").h(28.0).px(8.0).mx(-8.0).gap(8.0).center_y().radius((k.geometry.radius - 2.0).max(4.0));
        let e = super::ring(pressable(e, k, format!("Next: {step}")), k, -k.geometry.focus_width).on_press_tx(move |s: &mut S, tx| f(s, tx));
        let font = if on_tray { ui(400.0) } else { small(400.0) };
        let words = text(step.clone()).font(font).color(k.c.text_strong).truncate().help_when_truncated(step).grow(1.0).min_w(0.0).a11y_hidden();
        e.child(text("Next:").font(font).color(k.c.text_weak).a11y_hidden()).child(words).child(glyph(&NEXT, 16.0, k.c.text_weak).mirror_in_rtl())
    });
    col().key("setup").w_full().gap(8.0).child(head).child(bar).children(next)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        done: u64,
        said: Vec<&'static str>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let menu = ProfileMenu::new("Ada Brandt", "ada@example.org")
            .item(None, "Settings", |s: &mut Host, _| s.said.push("settings"))
            .item(None, "Apps", |s: &mut Host, _| s.said.push("apps"))
            .badge("New")
            .item(None, "Log out", |s: &mut Host, _| s.said.push("out"))
            .setup(s.done, 4)
            .next("Add a picture", |s: &mut Host, _| s.done += 1);
        rune_kit::root(row().child(row().w(300.0).child(menu.build(&skin()))), Vec::new())
    }

    fn open(done: u64) -> Window<Host> {
        window(Host { done, ..Host::default() }, view, |_, _, _| false)
    }

    #[test]
    fn the_arrows_go_through_the_rows_and_tab_goes_on() {
        let mut w = open(1);
        w.tab_to("Settings");
        w.key(Key::Up);
        assert_eq!(w.focused(), "Log out", "it goes round");
        w.key(Key::Home);
        w.key(Key::Down);
        assert_eq!(w.focused(), "Apps, New");
        w.key(Key::Enter);
        assert_eq!(w.rt.state.said, ["apps"]);
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Next: Add a picture");
        w.press("Log out");
        assert_eq!(w.rt.state.said, ["apps", "out"]);
    }

    #[test]
    fn the_next_step_goes_when_all_are_done() {
        let mut w = open(2);
        let bar = |w: &Window<Host>| w.rt.accessibility_tree().nodes.iter().find(|(_, n)| n.label() == Some("Profile setup")).and_then(|(_, n)| n.numeric_value());
        assert_eq!(bar(&w), Some(50.0));
        w.press("Next: Add a picture");
        assert_eq!((bar(&w), w.shows("3/4")), (Some(75.0), true));
        w.press("Next: Add a picture");
        w.wait(0.5);
        assert_eq!((bar(&w), w.shows("Next:")), (Some(100.0), false));
        // More done than there are is all of them, and none at all is an empty bar.
        assert!(open(9).shows("4/4"));
    }
}
