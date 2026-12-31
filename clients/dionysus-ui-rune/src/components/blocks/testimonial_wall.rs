//! Testimonial wall: quotes in one, two or three columns, as wide as the wall allows, that run up
//! and down for ever at speeds of their own and fade out at both ends. A column slows to a stop under
//! the pointer or the keyboard's focus and follows a drag; the card under the pointer lifts and the
//! others step back. With no loops allowed every quote stands there once.

use super::super::icons::DONE;
use super::super::{Avatar, Lens, Style, card, ease, glyph, ring, small, ui};
use super::lanes::{Lanes, found, lanes_of, watched};
use crate::render::Skin;
use rune::{Color, El, Icon, Pixels, Shadow, TextStyle, Tx, col, icon, row, text};
use std::rc::Rc;

static STAR: Icon = Icon {
    name: "affect-STAR",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M8 1.6l1.9 3.95 4.35.6-3.17 3.03.78 4.32L8 11.43 4.14 13.5l.78-4.32L1.75 6.15l4.35-.6L8 1.6z"/>"#,
};

/// One quote and who said it.
#[derive(Clone, Default)]
pub struct Testimonial {
    quote: String,
    name: String,
    role: String,
    company: String,
    picture: Option<Pixels>,
    stars: u8,
    verified: bool,
}

impl Testimonial {
    /// Mix short and long quotes: the wall looks better for it.
    pub fn new(quote: &str, name: &str) -> Testimonial {
        Testimonial { quote: quote.trim().into(), name: name.trim().into(), ..Testimonial::default() }
    }

    /// What they do and where; either may be empty.
    pub fn at(mut self, role: &str, company: &str) -> Self {
        (self.role, self.company) = (role.trim().into(), company.trim().into());
        self
    }

    /// Their picture; their initials stand in for it.
    pub fn picture(mut self, picture: Option<Pixels>) -> Self {
        self.picture = picture;
        self
    }

    /// A small row of stars over the quote, 1 to 5.
    pub fn stars(mut self, stars: u8) -> Self {
        self.stars = stars.min(5);
        self
    }

    /// A small tick beside the name.
    pub fn verified(mut self) -> Self {
        self.verified = true;
        self
    }
}

/// Where the columns are and how fast they run.
pub struct TestimonialWallState {
    lanes: Lanes,
    speed: f32,
    pauses: bool,
    /// The wall's width, once laid out.
    width: f32,
    columns: usize,
    /// The card under the pointer: its column, the copy and its place there.
    over: Option<[usize; 3]>,
}

/// Up, down, up, never quite in step.
const PACE: [f32; 3] = [1.0, -0.84, 1.12];
/// How far into its set each column starts, so the cards of a row do not line up.
const START: [f32; 3] = [0.0, 0.42, 0.18];

impl Default for TestimonialWallState {
    fn default() -> Self {
        TestimonialWallState::new(3)
    }
}

impl TestimonialWallState {
    /// At most `columns`, 1 to 3; there are two under 740 points of width and one under 480.
    pub fn new(columns: usize) -> TestimonialWallState {
        TestimonialWallState { lanes: Lanes::new(true, &START), speed: 28.0, pauses: true, width: 0.0, columns: columns.clamp(1, 3), over: None }
    }

    /// Points a second for the first column; the others are a little slower and faster.
    pub fn speed(mut self, points: f32) -> Self {
        self.speed = points;
        self
    }

    /// A column runs on under the pointer; the keyboard's focus still stops it.
    pub fn restless(mut self) -> Self {
        self.pauses = false;
        self
    }

    fn columns(&self, quotes: usize) -> usize {
        let fits = if self.width >= 740.0 || self.width == 0.0 { 3 } else if self.width >= 480.0 { 2 } else { 1 };
        self.columns.min(fits).min(quotes.max(1))
    }

    /// Moves the columns on; nothing it changes needs a new view.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let speed = self.speed;
        self.lanes.poll(now, tx, self.pauses, |i| speed * PACE[i]);
        false
    }
}

/// The wall for a [`TestimonialWallState`].
pub struct TestimonialWall<'a, S> {
    key: String,
    quotes: &'a [Testimonial],
    state: &'a TestimonialWallState,
    at: Lens<S, TestimonialWallState>,
    height: f32,
    label: String,
    style: Style,
}

impl<'a, S: 'static> TestimonialWall<'a, S> {
    pub fn new(key: impl Into<String>, quotes: &'a [Testimonial], state: &'a TestimonialWallState, at: impl Fn(&mut S) -> &mut TestimonialWallState + 'static) -> Self {
        TestimonialWall { key: key.into(), quotes, state, at: Rc::new(at), height: 600.0, label: "What customers say".into(), style: Style::default() }
    }

    /// 600 points unless said; a wall that stands still is as tall as its quotes.
    pub fn height(mut self, points: f32) -> Self {
        self.height = points;
        self
    }

    /// What a screen reader calls the wall.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    /// [`Style::Tray`] has larger faces and more room round a card's corners.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let e = col().key(self.key.clone()).w_full().role("region").label(self.label.clone());
        if self.quotes.is_empty() {
            return e.min_h(160.0).center().child(text("No quotes yet").font(ui(400.0)).color(k.c.text_weak));
        }
        let (count, gap) = (self.state.columns(self.quotes.len()), if self.state.width >= 740.0 { 16.0 } else { 12.0 });
        let (sized, lanes) = (self.at.clone(), lanes_of(&self.at, |s| &mut s.lanes));
        let e = e.on_layout_tx(move |s: &mut S, [_, _, w, _], tx| {
            if std::mem::replace(&mut sized(s).width, w) == w {
                tx.live_only();
            }
        });
        // Dealt in turn, so short and long ones mix in every column.
        let dealt = |i: usize| self.quotes.iter().enumerate().filter(move |(n, _)| n % count == i);
        let columns = row().key("columns").w_full().gap(gap).px(12.0);
        if !k.motion.continuous {
            let rest = lanes.clone();
            let still = (0..count).map(|i| col().key(format!("c{i}")).grow(1.0).w(0.0).gap(gap).role("list").children(dealt(i).map(|(n, t)| self.card(t, [i, 1, n], None, k))));
            return e.on_mount(move |s: &mut S, _| rest(s).rest()).child(columns.items_start().children(still));
        }
        let running = (0..count).map(|i| {
            let lane = self.state.lanes.build(i, &self.key, &lanes, |c, real| {
                let set = col().w_full().children(dealt(i).map(|(n, t)| self.card(t, [i, c, n], real.then_some(&lanes), k).mb(gap)));
                if real { set.role("list") } else { set }
            });
            lane.grow(1.0).w(0.0)
        });
        let fade = self.height.min(600.0) * 0.2;
        watched(e, &self.key, &self.state.lanes, count, &lanes).h(self.height).clip_fade(0.0, fade, 0.0, fade).child(columns.h_full().children(running))
    }

    fn card(&self, t: &Testimonial, place: [usize; 3], lane: Option<&Lens<S, Lanes>>, k: &Skin) -> El {
        let [i, c, n] = place;
        let tray = self.style == Style::Tray;
        let over = self.state.over.filter(|_| !self.state.lanes.dragging());
        let (lifted, back) = (over == Some(place), over.is_some_and(|o| o != place));
        let stars = (t.stars > 0).then(|| {
            let star = |on: bool| glyph(&STAR, if tray { 13.0 } else { 12.0 }, k.c.text_weak.alpha(if on { 0.8 } else { 0.22 }));
            row().key("stars").gap(2.0).mb(-6.0).role("img").label(format!("Rated {} out of 5", t.stars)).children((1..=5).map(|s| star(s <= t.stars)))
        });
        let quote = (!t.quote.is_empty()).then(|| text(t.quote.clone()).key("quote").font(TextStyle::new(14.0, 400.0).lh(22.0)).color(k.c.text_strong).wrap().wrap_anywhere().max_lines(10));
        // The dot stays with the role, so a second line starts with the company.
        let about = [&t.role, &t.company].into_iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join("\u{a0}· ");
        let name = text(t.name.clone()).font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere().max_lines(2).shrink().min_w(0.0);
        let tick = t.verified.then(|| icon(&DONE, 14.0).color(k.c.text_weak.alpha(0.7)).key("verified").role("img").label("Verified customer").mt(3.0));
        let who = col().key("who").grow(1.0).min_w(0.0).child(row().w_full().items_start().gap(4.0).child(name).children(tick));
        let who = who.children((!about.is_empty()).then(|| text(about).font(small(400.0)).color(k.c.text_weak).wrap().wrap_anywhere().max_lines(2)));
        let face = Avatar::new(t.name.clone()).picture(t.picture.clone()).size(if tray { 36.0 } else { 32.0 }).build(k).a11y_hidden();
        let hover = self.at.clone();
        let e = card(k, "card").w_full().padding(if self.state.width < 480.0 { 18.0 } else { 20.0 }).gap(16.0).radius(k.geometry.card_radius + if tray { 4.0 } else { 0.0 });
        let e = e.offset(0.0, if lifted { -2.0 } else { 0.0 }).offset_motion(ease(k, 0.32)).opacity(if back { 0.6 } else { 1.0 }).opacity_motion(ease(k, 0.32));
        let e = if lifted { e.box_shadow(Shadow { y: 10.0, blur: 22.0, spread: -8.0, color: Color::BLACK.alpha(0.3), ..Shadow::default() }) } else { e };
        let e = e.on_hover_change(move |s: &mut S, on, _| {
            let over = &mut hover(s).over;
            if on {
                *over = Some(place);
            } else if *over == Some(place) {
                *over = None;
            }
        });
        let e = e.role("article").label(t.name.clone()).children(stars).children(quote).child(row().key("by").w_full().gap(10.0).center_y().child(face).child(who));
        let e = match lane {
            Some(at) => found(ring(e.focusable(true), k, 2.0), at, i, &self.key, format!("{}-{c}-{n}-card", self.key)),
            None if k.motion.continuous => e,
            None => ring(e.focusable(true), k, 2.0),
        };
        col().key(format!("{c}-{n}")).w_full().role("listitem").child(e)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    struct Host {
        wall: TestimonialWallState,
        quotes: Vec<Testimonial>,
        still: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = if s.still { still() } else { skin() };
        col().w_full().child(TestimonialWall::new("w", &s.quotes, &s.wall, |s: &mut Host| &mut s.wall).height(400.0).build(&k))
    }

    fn open(quotes: usize, still: bool) -> Window<Host> {
        let quotes = (0..quotes).map(|i| Testimonial::new(&format!("Quote {i}. {}", "It holds up. ".repeat(i % 4 * 4)), &format!("Person {i}")).at("Planner", "Halden").stars(4)).collect();
        window(Host { wall: TestimonialWallState::default(), quotes, still }, view, |s, now, tx| s.wall.poll(now, tx))
    }

    /// Where every copy of the card of person `i` stands.
    fn cards(w: &Window<Host>, i: usize) -> Vec<[f32; 4]> {
        let name = format!("Person {i}");
        w.rt.elements().into_iter().filter(|e| e.role == "article" && e.label.as_deref() == Some(&name)).map(|e| e.rect).collect()
    }

    #[test]
    fn two_columns_run_against_each_other_and_read_each_quote_once() {
        let mut w = open(8, false);
        w.wait(3.0);
        let (a, b) = (cards(&w, 0)[1], cards(&w, 1)[1]);
        assert!(a[0] < 200.0 && b[0] > 250.0, "520 points take two columns: {a:?} {b:?}");
        w.wait(0.5);
        assert!((a[1] - cards(&w, 0)[1][1] - 14.0).abs() < 1.5 && cards(&w, 1)[1][1] > b[1] + 10.0);
        assert_eq!(w.read().iter().filter(|t| *t == "Article Person 3").count(), 1, "{:?}", w.read());
        // A gap would show as a stretch of a column with no card.
        for _ in 0..10 {
            w.wait(1.3);
            let mut spans: Vec<_> = (0..4).flat_map(|i| cards(&w, i * 2)).map(|r| (r[1], r[1] + r[3])).collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert!(spans[0].0 <= 0.0 && spans.last().unwrap().1 >= 400.0 && spans.windows(2).all(|p| (p[1].0 - p[0].1 - 12.0).abs() < 1.0), "{spans:?}");
        }
    }

    #[test]
    fn the_keyboard_stops_a_column_and_brings_the_card_in() {
        let mut w = open(8, false);
        w.wait(1.0);
        for i in [0, 2, 4] {
            w.tab_to(&format!("Person {i}"));
            w.wait(2.0);
            let r = w.rt.elements().into_iter().find(|e| e.focused).unwrap().rect;
            assert!(r[1] > 20.0 && r[1] + r[3] < 390.0, "card {i} is in view: {r:?}");
        }
        let other = cards(&w, 1)[1][1];
        w.wait(0.5);
        assert!(cards(&w, 1)[1][1] != other, "the other column runs on");
    }

    #[test]
    fn the_card_under_the_pointer_lifts_and_the_others_step_back() {
        let mut w = open(8, false);
        w.wait(1.0);
        w.rt.pointer_move(130.0, 200.0);
        w.wait(1.5);
        let shown: Vec<f32> = w.rt.elements().into_iter().filter(|e| e.role == "article").map(|e| e.opacity).collect();
        assert_eq!(shown.iter().filter(|o| **o > 0.95).count(), 1, "{shown:?}");
        w.rt.pointer_move(130.0, 600.0);
        w.wait(1.0);
        assert!(w.rt.elements().into_iter().filter(|e| e.role == "article").all(|e| e.opacity > 0.95));
    }

    #[test]
    fn with_no_loops_every_quote_stands_there_once_and_an_empty_wall_says_so() {
        let mut w = open(5, true);
        w.wait(0.5);
        assert!((0..5).all(|i| cards(&w, i).len() == 1));
        w.tab_to("Person 4");
        assert!(open(0, false).shows("No quotes yet"));
    }

    #[test]
    fn a_drag_that_starts_on_a_card_moves_its_column() {
        let mut w = open(8, false);
        w.wait(0.5);
        w.rt.pointer_move(130.0, 200.0);
        w.wait(3.0);
        // One of the set that is read out: the copies have no focus of their own.
        let r = (0..8).step_by(2).map(|i| cards(&w, i)[1]).find(|r| r[1] > 80.0 && r[1] < 300.0).unwrap();
        w.rt.pointer_move(130.0, r[1] + 20.0);
        w.wait(0.1);
        let before = cards(&w, 0)[1][1];
        w.rt.pointer_down(130.0, r[1] + 20.0);
        w.rt.pointer_move(130.0, r[1] + 60.0);
        w.wait(0.02);
        // It may have wrapped by a set on the way.
        let moved = (cards(&w, 0)[1][1] - before).rem_euclid(w.rt.state.wall.lanes.length(0));
        assert!((moved - 40.0).abs() < 1.0, "{moved}");
    }

    #[test]
    fn the_keyboard_stops_a_column_that_a_click_focused_first() {
        let mut w = open(8, false);
        w.wait(1.0);
        w.rt.pointer_move(130.0, 200.0);
        w.wait(3.0);
        let r = (0..8).step_by(2).map(|i| cards(&w, i)[1]).find(|r| r[1] > 80.0 && r[1] < 300.0).unwrap();
        w.rt.pointer_down(130.0, r[1] + 20.0);
        w.rt.pointer_up(130.0, r[1] + 20.0);
        w.rt.pointer_move(130.0, 650.0);
        w.key(rune::Key::Tab);
        w.wait(3.0);
        let at = w.rt.elements().into_iter().find(|e| e.focused).unwrap().rect[1];
        w.wait(0.5);
        assert_eq!(w.rt.elements().into_iter().find(|e| e.focused).unwrap().rect[1], at);
    }

    #[test]
    fn a_column_that_is_not_drawn_keeps_no_clock() {
        let mut w = open(8, false);
        w.wait(1.0);
        w.rt.update(|s, _| s.quotes.truncate(1));
        w.rt.pointer_move(130.0, 200.0);
        w.wait(4.0);
        assert!(!w.rt.state.wall.lanes.runs());
    }
}
