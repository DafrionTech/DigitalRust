//! Logo marquee: the "Trusted by" strip, an endless row of names and marks that fades out at both
//! ends, or two rows running against each other. It slows to a stop under the pointer or the
//! keyboard's focus, and a drag, a flick or the arrow keys move it. Each mark is quiet until the
//! pointer is over it. With no loops allowed it is one row that wraps and stands still.

use super::super::illustrations::Mark;
use super::super::{Lens, Style, ease, ring, small};
use super::lanes::{dragged, Lanes, found, lanes_of, watched};
use crate::render::Skin;
use rune::{El, Key, TextStyle, Tx, col, el, row, text};
use std::rc::Rc;

/// One name in the strip.
#[derive(Clone, Debug)]
pub struct Logo {
    mark: Mark,
    url: &'static str,
    scale: f32,
}

impl Logo {
    /// The mark's tint is what it lifts to under the pointer.
    pub const fn new(mark: Mark) -> Logo {
        Logo { mark, url: "", scale: 1.0 }
    }

    /// Opens `url` when pressed.
    pub const fn link(mut self, url: &'static str) -> Self {
        self.url = url;
        self
    }

    /// Evens out how large it looks: 0.9 for a heavy round mark.
    pub const fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

/// Where the names stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Names {
    /// Only a screen reader hears them.
    #[default]
    None,
    Below,
    /// Beside the mark, like a wordmark.
    Beside,
}

/// Where the strip is, how fast it runs and which way.
pub struct LogoMarqueeState {
    lanes: Lanes,
    speed: f32,
    pauses: bool,
}

impl Default for LogoMarqueeState {
    fn default() -> Self {
        LogoMarqueeState::new()
    }
}

impl LogoMarqueeState {
    /// One row that runs to the left, 40 points a second.
    pub fn new() -> LogoMarqueeState {
        LogoMarqueeState { lanes: Lanes::new(false, &[0.0]), speed: 40.0, pauses: true }
    }

    /// Two rows that run against each other; the logos are dealt to them in turn.
    pub fn two_rows() -> LogoMarqueeState {
        LogoMarqueeState { lanes: Lanes::new(false, &[0.0, 0.5]), ..LogoMarqueeState::new() }
    }

    /// Points a second; below 0 the first row runs to the right.
    pub fn speed(mut self, points: f32) -> Self {
        self.speed = points;
        self
    }

    /// It runs on under the pointer; the keyboard's focus still stops it.
    pub fn restless(mut self) -> Self {
        self.pauses = false;
        self
    }

    /// Moves the strip on; nothing it changes needs a new view.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let speed = self.speed;
        self.lanes.poll(now, tx, self.pauses, |i| if i == 0 { speed } else { -speed });
        false
    }
}

/// The strip for a [`LogoMarqueeState`], as wide as its place.
pub struct LogoMarquee<'a, S> {
    key: String,
    logos: &'a [Logo],
    state: &'a LogoMarqueeState,
    at: Lens<S, LogoMarqueeState>,
    gap: f32,
    names: Names,
    colours: bool,
    label: String,
    style: Style,
}

impl<'a, S: 'static> LogoMarquee<'a, S> {
    pub fn new(key: impl Into<String>, logos: &'a [Logo], state: &'a LogoMarqueeState, at: impl Fn(&mut S) -> &mut LogoMarqueeState + 'static) -> Self {
        LogoMarquee { key: key.into(), logos, state, at: Rc::new(at), gap: 56.0, names: Names::default(), colours: false, label: "Companies using the product".into(), style: Style::default() }
    }

    /// Room between two logos, 56 points unless said and less in a narrow place.
    pub fn gap(mut self, points: f32) -> Self {
        self.gap = points;
        self
    }

    pub fn names(mut self, names: Names) -> Self {
        self.names = names;
        self
    }

    /// The marks show their own colours all the time.
    pub fn colours(mut self) -> Self {
        self.colours = true;
        self
    }

    /// What a screen reader calls the strip.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    /// [`Style::Tray`] has larger marks and a shorter fade.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let lanes = &self.state.lanes;
        let at = lanes_of(&self.at, |s| &mut s.lanes);
        let wide = lanes.view();
        let narrow = wide > 0.0 && wide < 520.0;
        let tray = self.style == Style::Tray;
        let h = match (tray, narrow) {
            (false, false) => 24.0,
            (false, true) => 20.0,
            (true, false) => 28.0,
            (true, true) => 22.0,
        };
        let gap = if narrow { self.gap * 0.62 } else { self.gap };
        let e = col().key(self.key.clone()).w_full().role("region").label(self.label.clone());
        if self.logos.is_empty() {
            return el().key(self.key);
        }
        if !k.motion.continuous {
            let rest = at.clone();
            let all = self.logos.iter().enumerate().map(|(n, l)| self.item(l, format!("{}-{n}", self.key), h, k, None));
            return e.on_mount(move |s: &mut S, _| rest(s).rest()).child(row().key("all").w_full().flex_wrap().justify_center().center_y().gaps(gap * 0.5, gap).px(16.0).py(8.0).role("list").children(all));
        }
        let linked = self.logos.iter().any(|l| !l.url.is_empty());
        let rows = if self.logos.len() > 1 { self.state.lanes.count() } else { 1 };
        let fade = if tray { (wide * 0.14).min(120.0) } else { (wide * 0.2).min(168.0) };
        let strip = (0..rows).map(|i| {
            let of_row: Vec<_> = self.logos.iter().enumerate().filter(|(n, _)| n % rows == i).collect();
            let lane = lanes.build(i, &self.key, &at, |c, real| {
                let items = of_row.iter().map(|(n, l)| {
                    let key = format!("{}-{c}-{n}", self.key);
                    self.item(l, key, h, k, Some((i, &at, real))).mr(gap)
                });
                let set = if self.names == Names::Below { row().items_end() } else { row().center_y() }.children(items);
                if real { set.role("list") } else { set }
            });
            // Room for the focus ring, which the fade would cut.
            lane.py(if tray { 6.0 } else { 8.0 }).clip_fade(fade, 0.0, fade, 0.0)
        });
        let e = watched(e.gap(if narrow || tray { 20.0 } else { 24.0 }).children(strip), &self.key, lanes, rows, &at);
        if linked {
            return e;
        }
        // With nothing to focus in it, the strip itself takes the focus: it stops, and the arrows move it.
        let (held, focus) = (at.clone(), at.clone());
        let e = e.focusable(true).on_focus_change(move |s: &mut S, on, tx| {
            focus(s).focus(on && tx.focus_visible());
            tx.live_only();
            tx.request_poll();
        });
        ring(e, k, -k.geometry.focus_width).radius(k.geometry.radius).on_key(move |s: &mut S, ev, tx| {
            let by = match ev.key {
                Key::Left => -160.0,
                Key::Right => 160.0,
                _ => return false,
            };
            (0..rows).for_each(|i| held(s).seek(i, by));
            tx.live_only();
            tx.request_poll();
            true
        })
    }

    /// One logo; `lane` says which one it is in, and whether it can be focused there.
    fn item(&self, l: &Logo, key: String, h: f32, k: &Skin, lane: Option<(usize, &Lens<S, Lanes>, bool)>) -> El {
        let (quiet, lit) = (k.c.text_weak.alpha(0.75), l.mark.ink(k));
        let quiet = if self.colours { lit } else { quiet };
        let fade = ease(k, 0.24);
        let mark = if l.mark.has_glyph() {
            Some(l.mark.draw(h * l.scale, quiet).group_color(lit).group_motion(fade, fade))
        } else if self.names == Names::None {
            Some(el().size(h, h).center().radius(6.0).fill(k.surface).border(1.0, k.divider).a11y_hidden().child(l.mark.draw(h * 0.6, k.c.text_weak)))
        } else {
            None
        };
        let below = self.names == Names::Below;
        let name = (self.names != Names::None).then(|| {
            let font = if below { small(400.0) } else { TextStyle::new((h * 0.66).round(), 500.0).lh(h.round()) };
            let e = text(l.mark.name()).font(font).color(if below || self.colours { k.c.text_weak } else { quiet }).truncate().max_w(h * 9.0).a11y_hidden();
            if below { e } else { e.group_color(k.c.text_strong).group_motion(fade, fade) }
        });
        let body = if below { col().items_center().gap(8.0) } else { row().center_y().gap(h * 0.36) };
        let body = body.radius(6.0).hover_group().label(l.mark.name()).children(mark.map(|m| el().h(h).center().child(m))).children(name);
        if l.url.is_empty() {
            return el().key(key).role("listitem").child(body.role("img"));
        }
        let link = ring(k.held(body).role("link").href(l.url), k, 2.0);
        let link = match lane {
            Some((i, at, true)) => {
                let (next, before) = (self.neighbour(&key, l, true), self.neighbour(&key, l, false));
                let step = move |_: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
                    let to = match ev.key {
                        Key::Left => &before,
                        Key::Right => &next,
                        _ => return false,
                    };
                    to.iter().for_each(|to| tx.focus(to.clone(), true));
                    true
                };
                found(link.focusable(true).press_on_return(), at, i, &self.key, format!("{key}-link")).on_key(step)
            }
            Some((i, at, false)) => dragged(link.focusable(false), at, i),
            None => link.focusable(true).press_on_return(),
        };
        el().key(key).role("listitem").child(link)
    }

    /// The key of the link after (or before) `l` in the same row.
    fn neighbour(&self, key: &str, l: &Logo, after: bool) -> Option<String> {
        let rows = if self.logos.len() > 1 { self.state.lanes.count() } else { 1 };
        let (set, _) = key.rsplit_once('-')?;
        let n = self.logos.iter().position(|o| std::ptr::eq(o, l))?;
        let linked = |m: &usize| m % rows == n % rows && !self.logos[*m].url.is_empty();
        let m = if after { (n + 1..self.logos.len()).find(linked) } else { (0..n).rev().find(linked) }?;
        Some(format!("{set}-{m}-link"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    const LOGOS: [Logo; 3] = [Logo::new(Mark::new("Northwind")).link("https://example.com/n"), Logo::new(Mark::new("Halden")), Logo::new(Mark::new("Orrery")).link("https://example.com/o")];

    struct Host {
        strip: LogoMarqueeState,
        logos: Vec<Logo>,
        still: bool,
        gone: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = if s.still { still() } else { skin() };
        if s.gone {
            return col();
        }
        col().w_full().child(LogoMarquee::new("m", &s.logos, &s.strip, |s: &mut Host| &mut s.strip).names(Names::Beside).build(&k))
    }

    fn open(strip: LogoMarqueeState, logos: Vec<Logo>, still: bool) -> Window<Host> {
        window(Host { strip, logos, still, gone: false }, view, |s, now, tx| s.strip.poll(now, tx))
    }

    /// Where every copy of `name` starts.
    fn at(w: &Window<Host>, name: &str) -> Vec<f32> {
        w.rt.elements().into_iter().filter(|e| e.text.as_deref() == Some(name)).map(|e| e.rect[0]).collect()
    }

    #[test]
    fn it_runs_at_its_speed_with_no_gap_and_reads_each_name_once() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(4.0);
        let before = at(&w, "Halden");
        w.wait(0.5);
        let after = at(&w, "Halden");
        assert!((before[1] - after[1] - 20.0).abs() < 1.5, "40 points a second: {before:?} {after:?}");
        for _ in 0..12 {
            w.wait(0.9);
            let all: Vec<f32> = LOGOS.iter().flat_map(|l| at(&w, l.mark.name())).collect();
            assert!(all.iter().any(|x| *x < 60.0) && all.iter().any(|x| *x > 430.0), "{all:?}");
        }
        assert_eq!(w.read().iter().filter(|t| *t == "Link Northwind").count(), 1, "{:?}", w.read());
    }

    #[test]
    fn the_pointer_stops_it_and_a_drag_moves_it() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(1.0);
        w.rt.pointer_move(200.0, 20.0);
        w.wait(3.0);
        let rest = at(&w, "Halden")[1];
        w.wait(1.0);
        assert_eq!(at(&w, "Halden")[1], rest);
        w.rt.pointer_down(200.0, 20.0);
        for x in 1..=6 {
            w.rt.pointer_move(200.0 - 10.0 * x as f32, 20.0);
            w.wait(0.02);
        }
        assert!((at(&w, "Halden")[1] - rest + 60.0).abs() < 1.0, "it follows the pointer");
        w.rt.pointer_up(140.0, 20.0);
        w.wait(1.0);
        assert!(at(&w, "Halden")[1] < rest - 80.0 || at(&w, "Halden")[1] > rest, "a flick runs on");
    }

    #[test]
    fn the_keyboard_walks_the_links_or_moves_a_strip_without() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(1.0);
        w.tab_to("Northwind");
        w.key(Key::Right);
        assert_eq!(w.focused(), "Orrery", "past the one that is no link");
        w.wait(2.0);
        let r = w.rt.elements().into_iter().find(|e| e.focused).unwrap().rect;
        assert!(r[0] >= 60.0 && r[0] + r[2] <= 460.0, "it is in view: {r:?}");
        let plain = LOGOS.map(|l| Logo::new(l.mark)).to_vec();
        let mut w = open(LogoMarqueeState::two_rows(), plain, false);
        w.wait(1.0);
        w.tab_to("Companies using the product");
        w.wait(3.0);
        let before = at(&w, "Halden")[1];
        w.wait(0.5);
        assert_eq!(at(&w, "Halden")[1], before, "it stands still");
        w.key(Key::Right);
        w.wait(1.0);
        let set = w.rt.state.strip.lanes.length(1);
        let off = (before - at(&w, "Halden")[1] - 160.0).rem_euclid(set);
        assert!(off.min(set - off) < 1.0, "160 points on: {off} of {set}");
    }

    #[test]
    fn with_no_loops_each_logo_stands_there_once() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), true);
        w.wait(1.0);
        assert_eq!(at(&w, "Halden").len(), 1);
        w.tab_to("Orrery");
        assert!(open(LogoMarqueeState::new(), Vec::new(), false).read().is_empty(), "no logos, no strip");
    }

    #[test]
    fn a_drag_that_starts_on_a_link_moves_the_strip() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(1.0);
        let link = w.rt.elements().into_iter().find(|e| e.role == "link" && e.rect[0] > 60.0).unwrap().rect;
        let (x, y) = (link[0] + 5.0, link[1] + link[3] / 2.0);
        w.rt.pointer_move(x, y);
        w.wait(3.0);
        let link = w.rt.elements().into_iter().find(|e| e.role == "link" && e.rect[0] > 60.0).unwrap().rect;
        let (x, y) = (link[0] + 5.0, link[1] + link[3] / 2.0);
        w.rt.pointer_move(x, y);
        let before = at(&w, "Halden")[1];
        w.rt.pointer_down(x, y);
        w.rt.pointer_move(x - 40.0, y);
        w.wait(0.02);
        assert!((at(&w, "Halden")[1] - before + 40.0).abs() < 1.0, "{before} {:?}", at(&w, "Halden"));
    }

    #[test]
    fn it_stands_still_once_it_is_off_the_page() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(1.0);
        assert!(w.rt.state.strip.lanes.runs());
        w.rt.update(|s, _| s.gone = true);
        w.wait(2.2);
        assert!(!w.rt.state.strip.lanes.runs());
        w.rt.update(|s, _| s.gone = false);
        w.wait(0.2);
        assert!(w.rt.state.strip.lanes.runs());
        w.rt.update(|s, _| s.logos.clear());
        w.wait(2.2);
        assert!(!w.rt.state.strip.lanes.runs(), "nor with no logos");
    }

    #[test]
    fn one_small_logo_fills_a_wide_strip() {
        let tight: fn(&Host, &mut Cx<Host>) -> El = |s, _| col().w_full().child(LogoMarquee::new("m", &s.logos, &s.strip, |s: &mut Host| &mut s.strip).gap(4.0).build(&skin()));
        let mut w = window(Host { strip: LogoMarqueeState::new(), logos: vec![Logo::new(Mark::new("Aster"))], still: false, gone: false }, tight, |s, now, tx| s.strip.poll(now, tx));
        for _ in 0..5 {
            w.wait(0.3);
            assert!(at(&w, "A").into_iter().any(|x| x > 480.0), "{:?}", at(&w, "A"));
        }
    }

    #[test]
    fn moves_that_share_a_frame_make_one_speed() {
        let mut w = open(LogoMarqueeState::new(), LOGOS.to_vec(), false);
        w.wait(1.0);
        w.rt.pointer_move(400.0, 60.0);
        w.rt.pointer_move(400.0, 20.0);
        w.rt.pointer_down(400.0, 20.0);
        // 600 points a second, two moves a frame.
        for i in 1..=12 {
            w.rt.pointer_move(400.0 - 10.0 * i as f32 + 5.0, 20.0);
            w.rt.pointer_move(400.0 - 10.0 * i as f32, 20.0);
            w.wait(1.0 / 60.0);
        }
        let v = w.rt.state.strip.lanes.speed(0);
        assert!((v - 600.0).abs() < 60.0, "{v}");
    }
}
