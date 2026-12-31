//! Breadcrumb: the trail from the top of a hierarchy to the page the person is on. The middle of a
//! long trail folds into a "…" button that opens the hidden crumbs as a menu: past a number of
//! crumbs, and by itself when the row gets too narrow. A long name is cut short and shows whole
//! under the pointer.

use super::icons::icon;
use super::{ActionMenu, Lens, MenuState, Style, ease, glyph, pressable, ring, ui};
use crate::render::Skin;
use rune::{Current, El, Icon, Transition, Tx, col, el, row, text};
use rune_kit::MenuItem;
use std::rc::Rc;

icon!(MORE, "2.2", r#"<path d="M3.75 8h.01M8 8h.01M12.25 8h.01"/>"#);
icon!(NEXT, "1.2", r#"<path d="m6.25 4.5 3.5 3.5-3.5 3.5"/>"#);
icon!(NEST, "1.2", r#"<path d="M4 3v3.5a3 3 0 0 0 3 3h5"/><path d="m9.75 7.25 2.5 2.25-2.5 2.25"/>"#);

/// One step of the trail.
#[derive(Clone, Debug, Default)]
pub struct Crumb {
    pub label: String,
    pub icon: Option<&'static Icon>,
}

impl Crumb {
    pub fn new(label: impl Into<String>) -> Crumb {
        Crumb { label: label.into(), icon: None }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The row's width as laid out, and the menu of the folded crumbs.
#[derive(Clone, Debug, Default)]
pub struct BreadcrumbState {
    width: f32,
    menu: MenuState,
}

/// A name takes no more than this, unless it is the page itself.
const CAP: f32 = 200.0;
const SEPARATOR: f32 = 20.0;
const MORE_WIDTH: f32 = 24.0;

/// Goes to the crumb of this number.
type Go<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// The trail for a [`BreadcrumbState`]; its last crumb is the page the person is on.
pub struct Breadcrumb<'a, S> {
    key: String,
    crumbs: &'a [Crumb],
    state: &'a BreadcrumbState,
    at: Lens<S, BreadcrumbState>,
    most: usize,
    chevrons: bool,
    on_go: Option<Go<S>>,
}

impl<'a, S: 'static> Breadcrumb<'a, S> {
    pub fn new(key: impl Into<String>, crumbs: &'a [Crumb], state: &'a BreadcrumbState, at: impl Fn(&mut S) -> &mut BreadcrumbState + 'static) -> Self {
        Breadcrumb { key: key.into(), crumbs, state, at: Rc::new(at), most: 4, chevrons: false, on_go: None }
    }

    /// The most crumbs shown before the middle folds, 4 unless said; at least the first and the last.
    pub fn most(mut self, crumbs: usize) -> Self {
        self.most = crumbs.max(2);
        self
    }

    /// Chevrons between the crumbs, as [`Style::Tray`] has them, and not slashes.
    pub fn chevrons(mut self) -> Self {
        self.chevrons = true;
        self
    }

    pub fn style(self, style: Style) -> Self {
        if style == Style::Tray { self.chevrons() } else { self }
    }

    /// Makes the crumbs before the last one buttons; it is told which, by its place.
    pub fn on_go(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_go = Some(Rc::new(f));
        self
    }

    /// How many crumbs after the first fold away.
    fn folded(&self) -> usize {
        let n = self.crumbs.len();
        let can = n.saturating_sub(2);
        let mut hidden = n.saturating_sub(self.most).min(can);
        if self.state.width <= 0.0 {
            return hidden;
        }
        let wide = |i: usize| {
            let c = &self.crumbs[i];
            let words = rune::text::measure(&c.label, &[], ui(if i + 1 == n { 500.0 } else { 400.0 }), None).0.min(CAP);
            words + if c.icon.is_some() { 20.0 } else { 0.0 } + if i > 0 { SEPARATOR } else { 0.0 }
        };
        let widths: Vec<f32> = (0..n).map(wide).collect();
        while hidden < can {
            let shown: f32 = widths.iter().enumerate().filter(|(i, _)| *i == 0 || *i > hidden).map(|(_, w)| w).sum();
            if shown + if hidden > 0 { MORE_WIDTH + SEPARATOR } else { 0.0 } <= self.state.width + 1.0 {
                break;
            }
            hidden += 1;
        }
        hidden
    }

    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let n = self.crumbs.len();
        let hidden = self.folded();
        let at = self.at.clone();
        let mut trail = row().key(self.key.clone()).role("navigation").label("Breadcrumb").w_full().min_w(0.0).h(20.0).center_y().on_layout(move |s: &mut S, [_, _, w, _]| {
            let st = at(s);
            if (st.width - w).abs() >= 1.0 {
                st.width = w;
            }
        });
        let separator = |i: usize| {
            let mark = if self.chevrons { glyph(&NEXT, 14.0, k.c.text_weak).mirror_in_rtl() } else { text("/").font(ui(400.0)).color(k.c.text_weak) };
            el().key(format!("after{i}")).w(SEPARATOR).center().opacity(0.6).a11y_hidden().child(mark)
        };
        for (i, c) in self.crumbs.iter().enumerate() {
            if (1..=hidden).contains(&i) {
                if i == 1 {
                    trail = trail.child(separator(0)).child(self.more(k, hidden, layer));
                }
                continue;
            }
            if i > 0 {
                trail = trail.child(separator(i));
            }
            trail = trail.child(self.crumb(k, i, c, i + 1 == n));
        }
        trail
    }

    fn crumb(&self, k: &Skin, i: usize, c: &Crumb, last: bool) -> El {
        let ink = if last { k.c.text_strong } else { k.c.text_weak };
        let words = text(c.label.clone()).key("words").font(ui(if last { 500.0 } else { 400.0 })).color(ink).truncate().help_when_truncated(c.label.clone());
        let words = if last { words } else { words.max_w(CAP) };
        let e = row().key(format!("crumb{i}-{}", c.label)).min_w(0.0).gap(6.0).center_y().radius(4.0).children(c.icon.map(|i| glyph(i, 14.0, ink)));
        if last {
            let e = e.shrink().current(Current::Page).label(c.label.clone()).child(words.a11y_hidden());
            return if k.motion.overlay > 0.0 { e.transition(Transition::asymmetric(Transition::offset(-4.0, 0.0).combined(Transition::opacity()), Transition::identity())).transition_motion(ease(k, 0.26), ease(k, 0.0)) } else { e };
        }
        let Some(go) = self.on_go.clone() else { return e.child(words) };
        // The ink cannot change under the pointer, so a wash wider than the word shows the hover.
        let e = k.interactive_with(e.mx(-4.0).px(4.0).role("link").label(c.label.clone()).focusable(true).press_on_return(), super::wash(k), k.c.text_strong.alpha(0.1));
        ring(e, k, 0.0).on_press_tx(move |s: &mut S, tx| go(s, i, tx)).child(words.a11y_hidden())
    }

    /// The "…" and its menu: each hidden crumb a step further in than the one it is under.
    fn more(&self, k: &Skin, hidden: usize, layer: &mut Vec<El>) -> El {
        let label = if hidden == 1 { "Show 1 more crumb".to_owned() } else { format!("Show {hidden} more crumbs") };
        let names: Vec<&str> = self.crumbs[1..=hidden].iter().map(|c| c.label.as_str()).collect();
        let button = pressable(el().size(MORE_WIDTH, 20.0).center().radius(4.0), k, label).help(names.join(" / ")).child(glyph(&MORE, 16.0, k.c.text_weak));
        let at = self.at.clone();
        let mut menu = ActionMenu::new(format!("{}-more", self.key), &self.state.menu, move |s: &mut S| &mut at(s).menu);
        for (i, c) in self.crumbs.iter().enumerate().take(hidden + 1).skip(1) {
            let lead = col().pl((i - 1).min(3) as f32 * 12.0).child(glyph(c.icon.unwrap_or(&NEST), 14.0, k.c.text_weak));
            let item = MenuItem::new(c.label.clone()).lead(lead);
            menu = match self.on_go.clone() {
                Some(go) => menu.item(item, move |s, tx| go(s, i, tx)),
                None => menu.off(item),
            };
        }
        menu.dropdown(button, k, layer)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        crumbs: Vec<Crumb>,
        state: BreadcrumbState,
        width: f32,
        went: Vec<usize>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let e = Breadcrumb::new("b", &s.crumbs, &s.state, |s: &mut Host| &mut s.state).on_go(|s, i, _| s.went.push(i)).build(&skin(), &mut layer);
        rune_kit::root(row().child(row().w(s.width).child(e)), layer)
    }

    fn open(names: &[&str], width: f32) -> Window<Host> {
        let mut w = window(Host { crumbs: names.iter().map(|n| Crumb::new(*n)).collect(), state: BreadcrumbState::default(), width, went: Vec::new() }, view, |_, _, _| false);
        w.wait(0.4);
        w
    }

    const SIX: [&str; 6] = ["Site", "Halls", "Hall B", "Cooling loop", "Pumps", "Pump 4"];

    #[test]
    fn a_long_trail_folds_its_middle_and_the_menu_opens_it() {
        let mut w = open(&SIX, 500.0);
        assert_eq!(w.drawn().into_iter().filter(|t| t != "/").collect::<Vec<_>>(), ["Site", "Cooling loop", "Pumps", "Pump 4"]);
        w.tab_to("Show 2 more crumbs");
        w.key(Key::Enter);
        w.wait(0.3);
        w.key(Key::Down);
        assert_eq!(w.focused(), "Hall B");
        w.key(Key::Enter);
        w.wait(0.3);
        w.press("Site");
        assert_eq!(w.rt.state.went, [2, 0]);
    }

    #[test]
    fn a_narrow_row_folds_more_and_a_wider_one_gives_it_back() {
        let mut w = open(&SIX, 150.0);
        assert!(w.shows("Show 4 more crumbs"), "{:?}", w.read());
        w.rt.update(|s, _| s.width = 500.0);
        w.wait(0.4);
        assert!(w.shows("Show 2 more crumbs"), "{:?}", w.read());
    }

    #[test]
    fn short_trails_never_fold_and_a_long_page_name_is_cut() {
        assert!(!open(&["Site", "Pump 4"], 20.0).shows("more crumb"));
        assert_eq!(open(&["Site"], 300.0).drawn(), ["Site"]);
        assert!(open(&[], 300.0).drawn().is_empty());
        let w = open(&["Site", "The pump that was moved from hall A to hall B in the spring"], 200.0);
        let page = w.rt.elements().into_iter().find(|e| e.text_cut).expect("the page's name is cut");
        assert!(page.rect[0] + page.rect[2] <= 201.0, "{:?}", page.rect);
    }
}
