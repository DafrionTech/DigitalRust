//! Pagination: moves through pages of rows: the range shown ("1 to 20 of 1,284"), previous and next,
//! page numbers with "…" between them and, given sizes, a rows-per-page choice. The numbers keep one
//! count of places and one width, so nothing jumps from page to page. Where the row is too narrow
//! for them, only the range and the arrows stay.

use super::icons::icon;
use super::{ActionMenu, Ask, Lens, MenuState, chevron, figures, glyph, grouped, pressable, ui, wash};
use crate::render::Skin;
use rune::{Current, El, Icon, LiveRegion, Tx, el, row, text};
use rune_kit::MenuItem;
use std::rc::Rc;

icon!(PREVIOUS, "1.3", r#"<path d="m9.75 4.5-3.5 3.5 3.5 3.5"/>"#);
icon!(NEXT, "1.3", r#"<path d="m6.25 4.5 3.5 3.5-3.5 3.5"/>"#);

/// How much there is to page through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// All rows.
    Rows(u64),
    /// Pages, when nobody knows how many rows.
    Pages(u64),
}

/// The page shown, from 1, and how many rows it has.
#[derive(Clone, Debug)]
pub struct PageState {
    pub page: u64,
    pub size: u64,
    width: f32,
    sizes: MenuState,
}

impl PageState {
    pub fn new(page: u64, size: u64) -> PageState {
        PageState { page: page.max(1), size: size.max(1), width: 0.0, sizes: MenuState::default() }
    }

    /// Changes the rows on a page and goes to the page with the first row that showed.
    fn resize(&mut self, size: u64) {
        let first = (self.page.max(1) - 1) * self.size;
        self.size = size.max(1);
        self.page = first / self.size + 1;
    }
}

const TALL: f32 = 28.0;
const GAP: f32 = 2.0;
const DOTS: f32 = 20.0;

/// The pager for a [`PageState`].
pub struct Pagination<'a, S> {
    key: String,
    state: &'a PageState,
    at: Lens<S, PageState>,
    extent: Extent,
    sizes: Vec<u64>,
    beside: u64,
    compact: bool,
    waiting: bool,
    on_change: Option<Ask<S>>,
}

impl<'a, S: 'static> Pagination<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a PageState, at: impl Fn(&mut S) -> &mut PageState + 'static, extent: Extent) -> Self {
        Pagination { key: key.into(), state, at: Rc::new(at), extent, sizes: Vec::new(), beside: 1, compact: false, waiting: false, on_change: None }
    }

    /// Offers these numbers of rows for a page.
    pub fn sizes(mut self, sizes: impl IntoIterator<Item = u64>) -> Self {
        self.sizes = sizes.into_iter().filter(|s| *s > 0).chain([self.size()]).collect();
        self.sizes.sort_unstable();
        self.sizes.dedup();
        self
    }

    /// Page numbers on each side of the current one, 1 unless said.
    pub fn beside(mut self, pages: u64) -> Self {
        self.beside = pages;
        self
    }

    /// The range and the arrows alone, under a small table.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// While rows load: shown, and nothing can be pressed.
    pub fn waiting(mut self, on: bool) -> Self {
        self.waiting = on;
        self
    }

    /// The page or the rows on it changed; the state holds both.
    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Rows on a page: at least one, whatever the host has written there.
    fn size(&self) -> u64 {
        self.state.size.max(1)
    }

    /// The number of pages, and the page shown, which is always one of them.
    fn pages(&self) -> (u64, u64) {
        let count = match self.extent {
            Extent::Rows(rows) => rows.div_ceil(self.size()),
            Extent::Pages(pages) => pages,
        }
        .max(1);
        (count, self.state.page.clamp(1, count))
    }

    fn go(&self, to: u64) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (at, told) = (self.at.clone(), self.on_change.clone());
        move |s, tx| {
            at(s).page = to;
            if let Some(f) = &told {
                f(s, tx);
            }
        }
    }

    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let (count, page) = self.pages();
        let font = figures(ui(400.0));
        let widest = rune::text::measure(&grouped(count), &[], figures(ui(500.0)), None).0;
        let each = (widest + 14.0).max(TALL);
        let places = places(page, count, self.beside);
        let numbers: f32 = places.iter().map(|p| if p.is_some() { each } else { DOTS } + GAP).sum();
        let fits = self.state.width <= 0.0 || numbers + 2.0 * TALL + GAP <= self.state.width + 1.0;
        let range = match self.extent {
            Extent::Rows(0) => "0 of 0".to_owned(),
            Extent::Rows(rows) => format!("{} to {} of {}", grouped((page - 1) * self.size() + 1), grouped((page * self.size()).min(rows)), grouped(rows)),
            Extent::Pages(_) => format!("Page {} of {}", grouped(page), grouped(count)),
        };
        let range = row().key("range").role("status").live_region(LiveRegion::Polite).label(range.clone()).child(text(range).font(font).color(k.c.text_strong).a11y_hidden());
        let size = (!self.sizes.is_empty()).then(|| self.size_choice(k, layer));
        let dim = |e: El| if self.waiting { e.opacity(0.5) } else { e };
        let mut pages = row().key("pages").gap(GAP).center_y().child(self.arrow(k, "Previous page", &PREVIOUS, page.checked_sub(1).filter(|p| *p > 0)));
        if !self.compact && fits {
            for (i, place) in places.into_iter().enumerate() {
                pages = pages.child(match place {
                    Some(p) => self.number(k, p, p == page, each),
                    None => el().key(format!("dots{i}")).size(DOTS, TALL).center().a11y_hidden().child(text("…").font(font).color(k.c.text_weak)),
                });
            }
        }
        let pages = pages.child(self.arrow(k, "Next page", &NEXT, Some(page + 1).filter(|p| *p <= count)));
        let at = self.at.clone();
        row()
            .key(self.key.clone())
            .role("navigation")
            .label("Pagination")
            .w_full()
            .min_w(0.0)
            .flex_wrap()
            .gaps(8.0, 16.0)
            .center_y()
            .justify_between()
            .on_layout(move |s: &mut S, [_, _, w, _]| {
                let p = at(s);
                if (p.width - w).abs() >= 1.0 {
                    p.width = w;
                }
            })
            .child(row().key("info").gap(16.0).center_y().children(size.map(dim)).child(range))
            .child(dim(pages))
    }

    fn arrow(&self, k: &Skin, label: &str, i: &'static Icon, to: Option<u64>) -> El {
        let e = el().key(label.to_owned()).size(TALL, TALL).center().radius((k.geometry.radius - 2.0).max(4.0));
        let mark = glyph(i, 16.0, k.c.text_weak).mirror_in_rtl();
        match to.filter(|_| !self.waiting) {
            Some(to) => pressable(e, k, label).on_press_tx(self.go(to)).child(mark),
            // It keeps its place in the order of Tab, so the focus is not lost at the last page.
            None => super::ring(e.role("button").label(label.to_owned()).focusable(true).aria_disabled(true), k, k.geometry.focus_offset).opacity(if self.waiting { 1.0 } else { 0.4 }).child(mark),
        }
    }

    fn number(&self, k: &Skin, p: u64, current: bool, width: f32) -> El {
        // Keyed by its page: after a press the focus goes with the page to its new place.
        let e = row().key(format!("page{p}")).min_w(width).h(TALL).px(7.0).center().radius((k.geometry.radius - 2.0).max(4.0));
        let words = text(grouped(p)).font(figures(ui(if current { 500.0 } else { 400.0 }))).color(if current { k.c.text_strong } else { k.c.text_weak }).a11y_hidden();
        let label = format!("Page {}", grouped(p));
        let e = if current || self.waiting { super::ring(e.role("button").label(label).focusable(true).aria_disabled(self.waiting), k, k.geometry.focus_offset) } else { pressable(e, k, label).on_press_tx(self.go(p)) };
        let e = if current { e.fill(k.c.text_strong.alpha(wash(k).a * 2.0)).current(Current::Page) } else { e };
        e.child(words)
    }

    fn size_choice(&self, k: &Skin, layer: &mut Vec<El>) -> El {
        let label = format!("Rows per page, {}", grouped(self.size()));
        let (open, page) = (self.state.sizes.is_open() && !self.waiting, self.pages().1);
        let field = pressable(row().h(TALL).pl(10.0).pr(6.0).gap(4.0).center_y().radius((k.geometry.radius - 2.0).max(4.0)).fill(k.raised).border(1.0, k.divider), k, label);
        let field = field.child(text(grouped(self.size())).font(figures(ui(500.0))).color(k.c.text_strong).a11y_hidden()).child(chevron(k, open));
        let row = |field: El| row().key("size").gap(8.0).center_y().child(text("Rows per page").font(ui(400.0)).color(k.c.text_weak).a11y_hidden()).child(field);
        if self.waiting {
            // Without the menu: `disabled` alone leaves a press its handler.
            return row(field.disabled(true));
        }
        let at = self.at.clone();
        let mut menu = ActionMenu::new(format!("{}-sizes", self.key), &self.state.sizes, move |s: &mut S| &mut at(s).sizes);
        for size in self.sizes.iter().copied() {
            let (at, told) = (self.at.clone(), self.on_change.clone());
            menu = menu.item(MenuItem::new(grouped(size)).checked(size == self.size()), move |s, tx| {
                if at(s).size != size {
                    // From the page that shows; the one stored can be past the end.
                    at(s).page = page;
                    at(s).resize(size);
                    if let Some(f) = &told {
                        f(s, tx);
                    }
                }
            });
        }
        row(menu.dropdown(field, k, layer))
    }
}

/// The page numbers, `None` for "…". Past the pages that all fit there are always as many places:
/// the first, the last, the current one with those beside it, and a "…" on either side.
fn places(page: u64, count: u64, beside: u64) -> Vec<Option<u64>> {
    let n = 2 * beside + 5;
    let run = |from: u64, to: u64| (from..=to).map(Some);
    if count <= n {
        run(1, count).collect()
    } else if page <= beside + 3 {
        run(1, n - 2).chain([None, Some(count)]).collect()
    } else if page + beside >= count - 2 {
        [Some(1), None].into_iter().chain(run(count - (n - 3), count)).collect()
    } else {
        [Some(1), None].into_iter().chain(run(page - beside, page + beside)).chain([None, Some(count)]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        pages: PageState,
        rows: u64,
        width: f32,
        waiting: bool,
        told: Vec<(u64, u64)>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let e = Pagination::new("p", &s.pages, |s: &mut Host| &mut s.pages, Extent::Rows(s.rows)).sizes([10, 50]).waiting(s.waiting).on_change(|s, _| s.told.push((s.pages.page, s.pages.size))).build(&skin(), &mut layer);
        rune_kit::root(row().child(row().w(s.width).child(e)), layer)
    }

    fn open(page: u64, rows: u64, width: f32) -> Window<Host> {
        let mut w = window(Host { pages: PageState::new(page, 20), rows, width, waiting: false, told: Vec::new() }, view, |_, _, _| false);
        w.wait(0.1);
        w
    }

    #[test]
    fn the_numbers_keep_one_count_of_places() {
        let show = |page, count, beside| places(page, count, beside).into_iter().map(|p| p.map_or("…".to_owned(), |p| p.to_string())).collect::<Vec<_>>().join(" ");
        assert_eq!(show(1, 7, 1), "1 2 3 4 5 6 7");
        assert_eq!(show(4, 65, 1), "1 2 3 4 5 … 65");
        assert_eq!(show(5, 65, 1), "1 … 4 5 6 … 65");
        assert_eq!(show(62, 65, 1), "1 … 61 62 63 64 65");
        for count in [8, 9, 20, 10_000] {
            assert!((1..=count.min(30)).chain([count]).all(|p| places(p, count, 1).len() == 7 && places(p, count, 1).contains(&Some(p))), "{count}");
        }
    }

    #[test]
    fn numbers_and_arrows_go_and_the_focus_stays_on_the_page() {
        let mut w = open(4, 1284, 520.0);
        assert!(w.shows("61 to 80 of 1,284"), "{:?}", w.read());
        w.tab_to("Page 5");
        w.key(Key::Enter);
        w.wait(0.1);
        assert_eq!(w.focused(), "Page 5");
        w.press("Previous page");
        w.press("Page 65");
        w.press("Next page");
        assert_eq!(w.rt.state.told, [(5, 20), (4, 20), (65, 20)], "there is nothing after the last");
        assert!(w.shows("1,281 to 1,284 of 1,284"));
    }

    #[test]
    fn a_new_size_keeps_the_first_row_in_sight() {
        let mut w = open(4, 1284, 520.0);
        w.press("Rows per page, 20");
        w.wait(0.3);
        assert_eq!(w.focused(), "20", "it opens on the size in use");
        w.press("50");
        w.wait(0.3);
        assert_eq!(w.rt.state.told, [(2, 50)], "row 61 is on the second page of fifty");
    }

    #[test]
    fn little_room_no_rows_and_loading_are_all_fine() {
        assert!(!open(4, 1284, 180.0).shows("Page 5"));
        let mut w = open(9, 0, 520.0);
        assert!(w.shows("0 of 0"));
        w.press("Previous page");
        w.rt.update(|s, _| (s.rows, s.waiting) = (1284, true));
        w.wait(0.1);
        w.press("Page 8");
        w.press("Next page");
        assert!(w.rt.state.told.is_empty());
    }

    #[test]
    fn nothing_opens_the_sizes_while_rows_load() {
        let mut w = open(4, 1284, 520.0);
        w.press("Rows per page, 20");
        w.wait(0.3);
        w.rt.update(|s, _| s.waiting = true);
        w.wait(0.3);
        assert!(!w.shows("MenuItem"), "a list open when loading starts goes: {:?}", w.read());
        w.press("Rows per page, 20");
        w.wait(0.3);
        assert!(!w.shows("MenuItem"), "{:?}", w.read());
        assert!(w.rt.state.told.is_empty());
    }

    #[test]
    fn a_new_size_counts_from_the_page_that_shows() {
        let mut w = open(65, 100, 520.0);
        assert!(w.shows("81 to 100 of 100"));
        w.press("Rows per page, 20");
        w.wait(0.3);
        w.press("10");
        w.wait(0.3);
        assert_eq!(w.rt.state.told, [(9, 10)], "row 81 is on the ninth page of ten");
        w.rt.update(|s, _| (s.pages.page, s.pages.size) = (0, 0));
        w.wait(0.1);
        assert!(w.shows("1 to 1 of 100"), "a host's own zero is the first page, of one row");
    }
}
