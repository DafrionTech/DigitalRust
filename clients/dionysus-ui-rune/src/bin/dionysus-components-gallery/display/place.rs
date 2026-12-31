//! Where the person is, and how a page is divided.

use super::super::{Gallery, state, states};
use dionysus_ui_rune::components::{Breadcrumb, Crumb, Extent, Pagination, Resizable, Separator, card, icon_button, icons, small, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, ScrollSpec, col, row, text};
use rune_kit::ScrollBar;

pub fn breadcrumbs(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let crumbs: Vec<Crumb> = ["Site", "Halls", "Hall B", "Cooling loop", "Pumps", "Pump 4"].map(Crumb::new).into();
    let mut few = crumbs[..2].to_vec();
    few[0] = few[0].clone().icon(&icons::PAGE);
    few.push(Crumb::new("Hall B").icon(&icons::WRENCH));
    let long = [Crumb::new("Site"), Crumb::new("The pump that was moved from hall A to hall B in the spring of last year, and its seal")];
    let mut trail = |i: usize, all: &[Crumb]| {
        let names: Vec<String> = all.iter().map(|c| c.label.clone()).collect();
        Breadcrumb::new(format!("trail{i}"), all, &s.display.trails[i], move |s: &mut Gallery| &mut s.display.trails[i]).style(s.style).on_go(move |s, at, _| s.display.went = names[at].clone()).build(k, layer)
    };
    let all = [state(k, "Three crumbs, with icons", trail(0, &few)), state(k, "Six, the middle folded", trail(1, &crumbs)), state(k, "Six in 150 points", row().w(150.0).child(trail(2, &crumbs))), state(k, "A long page name", row().w(320.0).child(trail(3, &long)))];
    states(k, all).child(state(k, "Last", text(s.display.went.clone()).font(ui(400.0)).color(k.c.text_strong)))
}

pub fn pages(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.display;
    let mut pager = |i: usize, extent: Extent, f: fn(Pagination<Gallery>) -> Pagination<Gallery>| f(Pagination::new(format!("pages{i}"), &d.pages[i], move |s: &mut Gallery| &mut s.display.pages[i], extent)).build(k, layer);
    let all = [
        state(k, "Rows, with a choice of how many", pager(0, Extent::Rows(1284), |p| p.sizes([10, 20, 50]))),
        state(k, "Pages alone", pager(1, Extent::Pages(5), |p| p)),
        state(k, "Compact", pager(2, Extent::Rows(96), |p| p.compact())),
        state(k, "While rows load", pager(3, Extent::Rows(1284), |p| p.waiting(true))),
        state(k, "In 200 points", row().w(200.0).child(Pagination::new("narrow", &d.pages[0], |s: &mut Gallery| &mut s.display.pages[0], Extent::Rows(1284)).build(k, layer))),
    ];
    states(k, all)
}

pub fn panes(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let pane = |title: &str, words: &str| col().w_full().h_full().padding(14.0).gap(4.0).child(text(title.to_owned()).font(ui(500.0)).color(k.c.text_strong).truncate()).child(text(words.to_owned()).font(small(400.0)).color(k.c.text_weak).wrap());
    let framed = |key: &str, h: f32, e: El| card(k, key.to_owned()).w_full().h(h).clip_rounded(k.geometry.card_radius).child(e);
    let d = &s.display;
    let beside = Resizable::new("beside", &d.beside, |s: &mut Gallery| &mut s.display.beside).grips().build(k, [pane("Halls", "Drag the line. Past half its smallest the pane folds; Enter on the line folds it too."), pane("Pump 4", "Runs at 82 % of its rated flow.")]);
    let stacked = Resizable::new("stacked", &d.stacked, |s: &mut Gallery| &mut s.display.stacked).stacked().build(k, [pane("Plan", "What to do, and in which order."), pane("Log", "What was done.")]);
    let sizes = d.beside.sizes().iter().map(|s| format!("{s:.0} %")).collect::<Vec<_>>().join(", ");
    states(k, [state(k, "Side by side, the first folds away", framed("beside-card", 200.0, beside)), state(k, "Sizes", text(sizes).font(ui(400.0)).color(k.c.text_strong)), state(k, "Stacked", framed("stacked-card", 220.0, stacked))])
}

pub fn scrolling(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let line = |i: usize| row().key(format!("l{i}")).h(32.0).px(14.0).center_y().child(text(format!("Reading {i}, taken at {}:{:02}", 6 + i / 6, i % 6 * 10)).font(ui(400.0)).color(k.c.text_strong));
    let list = || col().w_full().py(6.0).children((1..=24).map(line));
    let view = |name: &str| col().key("view").w_full().h(170.0).scroll(ScrollSpec { stick_bottom: false }).focusable(true).role("region").label(name.to_owned()).focus_ring(k.geometry.focus_width, -k.geometry.focus_width, k.c.border_focus);
    let wide = row().gap(10.0).padding(12.0).children((1..=12).map(|i| col().key(format!("c{i}")).size(110.0, 70.0).center().radius(k.geometry.radius).fill(k.raised).border(1.0, k.divider).child(text(format!("Pump {i}")).font(ui(400.0)).color(k.c.text_strong))));
    let framed = |key: &str, e: El| card(k, key.to_owned()).w_full().max_w(360.0).clip_rounded(k.geometry.card_radius).child(e);
    states(
        k,
        [
            state(k, "Down, its bar over the content", framed("down", k.scroll_bar(view("Readings").child(list())))),
            state(k, "With soft edges where there is more", framed("soft", k.scroll_bar(view("Readings with soft edges").scroll_edge_fade(24.0).child(list())))),
            state(k, "Sideways", framed("side", row().key("side-view").w_full().scroll_x().scroll_edge_fade(24.0).child(wide).scroll_bar(k))),
        ],
    )
}

pub fn separators(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let words = |t: &str| text(t.to_owned()).font(ui(400.0)).color(k.c.text_strong);
    let tools = row().gap(8.0).center_y().child(icon_button(k, &icons::COPY, "Copy", 28.0)).child(icon_button(k, &icons::RETRY, "Read again", 28.0)).child(Separator::upright().build(k)).child(icon_button(k, &icons::SEARCH, "Search", 28.0));
    states(
        k,
        [
            state(k, "Across", col().w_full().gap(12.0).child(words("Sign in with your badge")).child(Separator::new().build(k)).child(words("Sign in with a password"))),
            state(k, "With a word", col().w_full().gap(12.0).child(Separator::new().label("or").build(k)).child(Separator::new().label("Earlier").build(k))),
            state(k, "Upright, between tools", tools),
        ],
    )
}
