//! The Situational Awareness template (DUK §4, ADR-036): who needs help, where everyone is, and
//! how old each report is.
//!
//! A map takes most of the window. Beside it, or under it in a narrow window, stands what calls
//! for help, which no choice hides, and under that either the lists of everything known or the one
//! thing a person picked. The host gives a [`Situation`], the time and what may be done; the view
//! never works out how grave, how old or how allowed something is.
//!
//! ```ignore
//! // A new snapshot from the server:
//! s.state.update(&next, now);
//! s.situation = next;
//! // The view:
//! SituationView::new("situation", &s.situation, &s.state, now, |s: &mut App| &mut s.state)
//!     .base(&s.island)
//!     .actions(vec![Act::new("Send a message", s.may("send_message"), |s, id, tx| s.write_to(id, tx))])
//!     .build(k)
//! ```

mod panel;
mod symbols;
#[cfg(test)]
mod tests;

pub use symbols::symbol;

use crate::components::{Badge, BadgeTone, Lens, Segment, Size, TextFieldState, ToggleGroup, Weight, figures, glyph, pressable, ring, small, small_button, ui};
use crate::map_view::{MapCanvas, MapState, dashes};
use crate::render::Skin;
#[cfg(feature = "map")]
use dionysus_map_pack::{Pack, Refusal};
use dionysus_visualization::map::{BaseMap, Camera, Place, Tile};
use dionysus_visualization::situation::{Freshness, Item, Layer, Link, Mark, Reach, Severity, Situation, Zone, age, marks, names, overlap};
use dionysus_visualization::{Point, Rect, pt};
use rune::{Color, El, LiveRegion, Pixels, Shape, TextStyle, Tx, canvas, col, el, row, text};
use std::rc::Rc;

/// Under this width the panel goes under the map.
const NARROW: f32 = 860.0;
/// The panel's width beside the map.
const PANEL: f32 = 384.0;
/// How large a mark is to a finger.
const MARK: f32 = dionysus_theme::TOUCH_TARGET;
/// How close the map goes to something picked from a list.
const CLOSE: f64 = 13.5;
/// From this width on the map keeps its layer switches open.
const ROOMY: f32 = 600.0;

/// What the view remembers; the host holds it.
pub struct SituationState {
    /// Where the map looks.
    pub map: MapState,
    selected: Option<String>,
    /// The layers switched off.
    off: Vec<Layer>,
    /// The switches are open where the map is too narrow to keep them so.
    switches: bool,
    /// The list that shows.
    tab: Layer,
    find: TextFieldState,
    width: f32,
    /// Something has been on the map, so a new snapshot no longer moves it.
    settled: bool,
}

impl Default for SituationState {
    fn default() -> SituationState {
        SituationState { map: MapState::default(), selected: None, off: Vec::new(), switches: false, tab: Layer::Team, find: TextFieldState::default(), width: 0.0, settled: false }
    }
}

impl SituationState {
    /// The host has another snapshot. The map goes to the first one with anything on it and stays
    /// where a person moved it from then on; the selection stays with its id.
    pub fn update(&mut self, next: &Situation, now: f64) {
        let places = next.places(now);
        if !self.settled && !places.is_empty() {
            self.map.show(places);
            self.settled = true;
        }
    }

    /// The id of what is picked.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Picks `id` in `s`, or nothing, and brings it into view.
    pub fn select(&mut self, s: &Situation, id: Option<&str>) {
        self.selected = id.map(str::to_owned);
        if let Some(place) = id.and_then(|id| place_of(s, id)) {
            self.map.reveal(place);
        }
    }

    /// Whether `layer` is on.
    pub fn shows(&self, layer: Layer) -> bool {
        !self.off.contains(&layer)
    }

    /// Switches `layer` on or off.
    pub fn show_layer(&mut self, layer: Layer, on: bool) {
        self.off.retain(|l| *l != layer);
        if !on {
            self.off.push(layer);
        }
    }

    /// The list that shows: the team, the events, the markers or the zones.
    pub fn show_list(&mut self, layer: Layer) {
        self.tab = layer;
    }

    /// What the lists are searched for.
    pub fn find(&mut self, words: &str) {
        self.find.set_text(words);
    }
}

fn place_of(s: &Situation, id: &str) -> Option<Place> {
    s.items.iter().find(|i| i.id == id).map_or_else(|| s.zones.iter().find(|z| z.id == id).and_then(Zone::middle), |i| i.place)
}

type Run<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// Something a person can do with what is picked.
pub struct Act<S> {
    label: String,
    allowed: Option<bool>,
    run: Run<S>,
}

impl<S> Act<S> {
    /// `allowed` is what the server said; none while that is not known, and then it is not offered.
    /// `run` gets the id of what is picked.
    pub fn new(label: impl Into<String>, allowed: Option<bool>, run: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Act<S> {
        Act { label: label.into(), allowed, run: Rc::new(run) }
    }
}

type TileSource = (f32, u8, String, Box<dyn Fn(Tile) -> Option<Pixels>>);

/// The screen; a builder that ends in [`SituationView::build`]. It fills the place it is in.
pub struct SituationView<'a, S> {
    key: String,
    s: &'a Situation,
    state: &'a SituationState,
    now: f64,
    at: Lens<S, SituationState>,
    base: Option<&'a BaseMap>,
    tiles: Option<TileSource>,
    #[cfg(feature = "map")]
    packs: Option<crate::map_view::Packs<'a>>,
    actions: Vec<Act<S>>,
}

/// The colour of `severity`, MECP's: red, yellow, green, blue. Never alone: its word or its shape
/// says it too.
pub fn tone(k: &Skin, severity: Severity) -> Color {
    match severity {
        Severity::Mayday => k.c.danger.fg,
        Severity::Urgent => k.c.warning.fg,
        Severity::Safety => k.c.success.fg,
        Severity::Routine => k.c.info.fg,
        Severity::None => k.accent,
    }
}

/// `n` of something: `1 silent`, `3 people`.
fn plural(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// How fresh a report is, in a word; what does not age has none.
fn fresh_word(item: &Item, f: Freshness) -> &'static str {
    match f {
        Freshness::Live if item.stale_after.is_none() => "",
        Freshness::Live => "Live",
        Freshness::Earlier => "Earlier",
        Freshness::Stale | Freshness::Gone => "Silent",
    }
}

impl<'a, S: 'static> SituationView<'a, S> {
    /// `now` is the time in seconds since 1970; the host wakes at [`Situation::next_change`] to
    /// give it again. `key` is unique in the window.
    pub fn new(key: impl Into<String>, s: &'a Situation, state: &'a SituationState, now: f64, at: impl Fn(&mut S) -> &mut SituationState + 'static) -> Self {
        SituationView { key: key.into(), s, state, now, at: Rc::new(at), base: None, tiles: None, #[cfg(feature = "map")] packs: None, actions: Vec::new() }
    }

    /// The ground as shapes; without it, and without tiles, the map has a grid alone.
    pub fn base(mut self, base: &'a BaseMap) -> Self {
        self.base = Some(base);
        self
    }

    /// The ground as pictures, as [`MapCanvas::tiles`] takes them.
    pub fn tiles(mut self, side: f32, deepest: u8, credit: impl Into<String>, get: impl Fn(Tile) -> Option<Pixels> + 'static) -> Self {
        self.tiles = Some((side, deepest, credit.into(), Box::new(get)));
        self
    }

    /// The ground as open map packs, and what did not open, as [`MapCanvas::packs`] takes them.
    #[cfg(feature = "map")]
    pub fn packs(mut self, packs: &'a [std::sync::Arc<Pack>], refused: &'a [(String, Refusal)]) -> Self {
        self.packs = Some(crate::map_view::Packs { open: packs, refused });
        self
    }

    /// What can be done with what is picked. The host looks at [`SituationState::selected`].
    pub fn actions(mut self, actions: Vec<Act<S>>) -> Self {
        self.actions = actions;
        self
    }

    pub fn build(mut self, k: &Skin) -> El {
        let at = self.at.clone();
        let root = col().key(self.key.clone()).w_full().h_full().min_h(0.0).min_w(0.0).fill(k.ground);
        let root = root.on_layout(move |s: &mut S, [_, _, w, _]| {
            let st = at(s);
            if (st.width - w).abs() >= 1.0 {
                st.width = w;
            }
        });
        let narrow = self.state.width < NARROW;
        let map = self.map(k);
        let panel = self.panel(k);
        let body = if narrow {
            let panel = panel.w_full().h(0.0).grow(9.0).border_sides([1.0, 0.0, 0.0, 0.0], k.divider);
            col().key("body").w_full().grow(1.0).min_h(0.0).child(map.w_full().h(0.0).grow(11.0)).child(panel)
        } else {
            let panel = panel.w(PANEL).h_full().border_sides([0.0, 0.0, 0.0, 1.0], k.divider);
            row().key("body").w_full().grow(1.0).min_h(0.0).items_stretch().child(map.w(0.0).grow(1.0)).child(panel)
        };
        root.child(self.head(k, narrow)).children(self.banner(k)).child(body).child(self.alarm())
    }

    /// The picture's name, how the team is and whether it is kept up to date.
    fn head(&self, k: &Skin, narrow: bool) -> El {
        let name = text(self.s.name.clone()).font(k.ty(dionysus_theme::TYPE.h2)).color(k.c.text_strong).role("heading").truncate().shrink().min_w(0.0);
        let t = self.s.team(self.now);
        let count = |key: &str, words: String, ink: Color, hollow: bool| {
            let dot = el().size(10.0, 10.0).radius(5.0).a11y_hidden();
            let dot = if hollow { dot.border(2.0, ink) } else { dot.fill(ink) };
            row().key(key.to_owned()).gap(6.0).center_y().child(dot).child(text(words).font(figures(small(500.0))).color(k.c.text_strong))
        };
        let mut e = row().key("head").w_full().min_h(52.0).px(16.0).py(8.0).gap(16.0).center_y().fill(k.chrome).border_sides([0.0, 0.0, 1.0, 0.0], k.divider).child(name).child(el().grow(1.0));
        // Out of reach, nobody can say how the team is.
        if !narrow && self.s.link == Link::Live {
            e = e.children((t.live > 0).then(|| count("live", format!("{} live", t.live), k.accent, false)));
            e = e.children((t.silent > 0).then(|| count("silent", format!("{} silent", t.silent), k.stale, true)));
            e = e.children((t.unplaced > 0).then(|| count("unplaced", format!("{} without a position", t.unplaced), k.c.text_weak, true)));
        }
        let (words, tone) = match self.s.link {
            Link::Waiting => ("Waiting for the first picture", BadgeTone::Neutral),
            Link::Live => ("Up to date", BadgeTone::Success),
            Link::Lost { .. } => ("Out of reach", BadgeTone::Danger),
        };
        e.child(row().key("link").role("status").label(words).child(Badge::new(words).tone(tone).dot().medium().build(k)))
    }

    /// Said over everything while the server is out of reach: this is an earlier picture.
    fn banner(&self, k: &Skin) -> Option<El> {
        let Link::Lost { since } = self.s.link else { return None };
        let words = format!("The server is out of reach. This is the picture from {} ({}). It may have changed since.", clock(since), age(since, self.now));
        let e = row().key("earlier").w_full().px(16.0).py(8.0).fill(k.surface.mix(k.stale, 0.12)).border_sides([0.0, 0.0, 2.0, 0.0], k.stale);
        Some(e.child(text(words).font(crate::components::ui(500.0)).color(k.c.text_strong).wrap().w(0.0).grow(1.0).live_region(LiveRegion::Polite)))
    }

    /// The gravest call for help, for a screen reader, at once when it changes.
    fn alarm(&self) -> El {
        let calls = self.s.attention();
        let words = match calls.first().map(|&i| &self.s.items[i]) {
            Some(i) => format!("{}: {}, {}. {} in all.", i.severity.word(), i.name, i.summary, plural(calls.len(), "call", "calls")),
            None => String::new(),
        };
        el().key("alarm").absolute(0.0, 0.0).size(1.0, 1.0).role("status").live_region(LiveRegion::Assertive).label(words)
    }

    fn fresh(&self, i: &Item) -> Freshness {
        self.s.freshness(i, self.now)
    }

    fn map(&mut self, k: &Skin) -> El {
        let (at, ground) = (self.at.clone(), self.at.clone());
        let mut m = MapCanvas::new("map", format!("Map of {}", self.s.name), &self.state.map, move |s: &mut S| &mut at(s).map).all(self.s.places(self.now)).on_ground(move |s: &mut S, _| {
            let st = ground(s);
            (st.selected, st.switches) = (None, false);
        });
        // The switches' height, on one line or folded, and the zoom buttons' width.
        let roomy = self.state.map.camera().is_none_or(|c| c.size().0 >= ROOMY);
        m = m.margins([if roomy { 108.0 } else { 84.0 }, 72.0, 72.0, 56.0]);
        if let Some(b) = self.base {
            m = m.base(b);
        }
        if let Some((side, deepest, credit, get)) = self.tiles.take() {
            m = m.tiles(side, deepest, credit, get);
        }
        #[cfg(feature = "map")]
        if let Some(p) = &self.packs {
            m = m.packs(p.open, p.refused);
        }
        if let Some(c) = self.state.map.camera() {
            let (over, kept) = self.over(k, c);
            m = m.over(over).keep_clear(kept).over([self.layers(k, c.size().0)]);
        }
        m.build(k)
    }

    /// Zones, what sensors see, trails and marks, back to front, and the boxes they take.
    fn over(&self, k: &Skin, c: &Camera) -> (Vec<El>, Vec<Rect>) {
        let (w, h) = c.size();
        let picked = self.state.selected();
        let mut s = Shape::new();
        let shown = |l| self.state.shows(l);
        let drawn = marks(self.s, c, self.now, shown, picked);
        let mut words = Vec::new();
        let mut kept: Vec<Rect> = Vec::new();
        let flat = |p: &[Point]| p.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>();
        for z in self.s.zones.iter().filter(|z| self.state.shows(Layer::Zones) || picked == Some(z.id.as_str())) {
            let ring = c.area(&z.ring);
            if ring.is_empty() {
                continue;
            }
            let (ink, on) = (tone(k, z.severity), picked == Some(z.id.as_str()));
            s = s.fill(flat(&ring), ink.alpha(if on { 0.2 } else { 0.1 })).stroke_with(flat(&ring), true, if on { 3.0 } else { 1.75 }, rune::LineCap::Round, ink);
            if let Some(r) = self.zone_box(z, &ring, &drawn, &kept, (w, h)) {
                words.push(self.zone_name(k, z, r, ink));
                kept.push(r);
            }
        }
        for i in self.s.items.iter().filter(|i| i.on_map(self.now)) {
            let Some(place) = i.place else { continue };
            let (from, on, live) = (c.to_screen(place), picked == Some(i.id.as_str()), self.fresh(i) == Freshness::Live);
            // What a sensor saw is not where it looks now, so an old report draws none of it.
            if let Some(sector) = i.sector.filter(|_| live && self.state.shows(Layer::Sensors) && self.state.shows(i.layer)) {
                let ink = k.c.warning.fg;
                let area = c.area(&sector.outline(place));
                if !area.is_empty() {
                    s = s.fill(flat(&area), ink.alpha(0.2));
                    s = if matches!(sector.reach, Reach::Limit(_)) { dashes(s, &area, true, 1.5, 6.0, ink) } else { s.stroke_with(flat(&area), true, 1.5, rune::LineCap::Round, ink) };
                }
                let far = match sector.reach {
                    Reach::Measured(m) | Reach::Limit(m) => c.to_screen(place.along(sector.azimuth, m)),
                    Reach::Unknown => along(from, sector.azimuth, 60.0),
                };
                s = s.line([from.x, from.y], [far.x, far.y], 1.5, rune::LineCap::Round, ink);
            }
            if (on || i.severity == Severity::Mayday) && !i.trail.is_empty() {
                let ink = tone(k, i.severity);
                let path: Vec<Place> = i.trail.iter().copied().chain([place]).collect();
                for part in c.line(&path) {
                    s = s.stroke(flat(&part), 5.0, k.ground.alpha(0.7)).stroke(flat(&part), 2.5, ink);
                }
                for p in i.trail.iter().map(|p| c.to_screen(*p)) {
                    s = s.fill(disc(p, 3.0), ink);
                }
            }
            if let Some(m) = i.accuracy.filter(|_| on) {
                let r = (m / c.metres_per_point(place)) as f32;
                if r > 16.0 {
                    let ring = disc(from, r);
                    s = s.fill(ring.clone(), tone(k, i.severity).alpha(0.1)).stroke_with(ring, true, 1.0, rune::LineCap::Round, tone(k, i.severity));
                }
            }
        }
        let font = small(600.0);
        let labels: Vec<String> = drawn.iter().map(|m| self.name(m)).collect();
        let sizes: Vec<(f32, f32)> = labels.iter().zip(&drawn).map(|(l, m)| (self.width(m), if l.is_empty() { 0.0 } else { rune::text::measure(l, &[], font, None).0 + 10.0 })).collect();
        let at = names(&drawn, c, &kept, 18.0, &sizes);
        kept.extend(at.iter().flatten());
        kept.extend(drawn.iter().map(mark_box));
        let mut all = vec![canvas(s).key("lines").absolute(0.0, 0.0).size(w, h).a11y_hidden()];
        all.extend(words);
        for (label, r) in labels.into_iter().zip(&at).filter_map(|(l, r)| r.map(|r| (l, r))) {
            // Names are read on whatever the map shows, so they bring their own ground.
            all.push(row().absolute(r.x, r.y).size(r.w, r.h).center().radius(4.0).fill(k.surface.alpha(0.9)).a11y_hidden().child(text(label).font(font).color(k.c.text_strong)));
        }
        all.extend(drawn.iter().map(|m| self.mark(k, c, m)));
        (all, kept)
    }

    /// How wide a mark is with what stands out of it.
    fn width(&self, m: &Mark) -> f32 {
        match m.items[..] {
            [i] if self.s.items[i].severity == Severity::Mayday => 42.0,
            [i] if self.s.items[i].course.is_some() && self.fresh(&self.s.items[i]) == Freshness::Live => 50.0,
            _ => 34.0,
        }
    }

    /// Where a zone's name goes: on its top edge, or its bottom edge where the top is taken. A zone
    /// too small for its name on screen has none unless it is picked.
    fn zone_box(&self, z: &Zone, ring: &[Point], marks: &[Mark], kept: &[Rect], (w, h): (f32, f32)) -> Option<Rect> {
        let wide = rune::text::measure(&z.name, &[], small(600.0), None).0 + 12.0;
        let across = ring.iter().map(|p| p.x).fold(f32::MIN, f32::max) - ring.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let picked = self.state.selected() == Some(z.id.as_str());
        if across < wide * 0.7 && !picked {
            return None;
        }
        let spot = |p: Point| Rect { x: p.x - wide / 2.0, y: p.y - 11.0, w: wide, h: 22.0 };
        let fits = |r: &Rect| r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w && r.y + r.h <= h;
        let top = ring.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y))?;
        let low = ring.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y))?;
        let spots = [spot(top), spot(low)].into_iter().filter(fits).collect::<Vec<_>>();
        spots.iter().find(|r| !kept.iter().any(|t| overlap(r, t)) && !marks.iter().any(|m| overlap(r, &mark_box(m)))).or(spots.first()).copied()
    }

    fn zone_name(&self, k: &Skin, z: &Zone, r: Rect, ink: Color) -> El {
        let font = small(600.0);
        let (at, id) = (self.at.clone(), z.id.clone());
        let label = [format!("Zone {}", z.name), z.severity.word().to_owned(), z.summary.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
        // Its box to a finger is taller than its name; marks lie over it and are pressed first.
        let wide = r.w.max(MARK);
        let e = row().key(format!("zone-{}", z.id)).absolute(r.x - (wide - r.w) / 2.0, r.y - (MARK - r.h) / 2.0).size(wide, MARK).center().radius(k.geometry.radius).press(held(k));
        let e = ring(e.role("button").label(label).focusable(true).press_on_return(), k, -4.0);
        let name = row().size(r.w, r.h).center().radius(4.0).fill(k.surface).border(1.5, ink).a11y_hidden();
        e.child(name.child(text(z.name.clone()).font(font).color(k.c.text_strong))).on_press(move |s: &mut S| at(s).selected = Some(id.clone()))
    }

    /// The name beside a mark; an old report's age stands with it.
    fn name(&self, m: &Mark) -> String {
        match m.items[..] {
            [i] => {
                let item = &self.s.items[i];
                if self.fresh(item) == Freshness::Live { item.name.clone() } else { format!("{} · {}", item.name, age(item.reported, self.now)) }
            }
            _ => match self.silent(m) {
                0 => String::new(),
                n => format!("{n} silent"),
            },
        }
    }

    /// How many of a group had stopped reporting.
    fn silent(&self, m: &Mark) -> usize {
        m.items.iter().filter(|&&i| self.fresh(&self.s.items[i]) >= Freshness::Stale).count()
    }

    /// One mark: a disc for the team, a diamond for an event, a square for a marker; filled while
    /// its report holds, hollow with a dashed edge when it is old; ringed for a mayday.
    fn mark(&self, k: &Skin, c: &Camera, m: &Mark) -> El {
        /// The drawing reaches past the pressable box, for the course arrow.
        const DRAW: f32 = 68.0;
        let mid = pt(DRAW / 2.0, DRAW / 2.0);
        let ink = tone(k, m.severity);
        let place = |e: El| e.absolute(m.at.x - MARK / 2.0, m.at.y - MARK / 2.0).size(MARK, MARK).center().radius(MARK / 2.0).press(held(k)).role("button").focusable(true).press_on_return();
        let picture = |s: Shape| canvas(s).absolute((MARK - DRAW) / 2.0, (MARK - DRAW) / 2.0).size(DRAW, DRAW).a11y_hidden();
        let at = self.at.clone();
        let &[i] = &m.items[..] else {
            let old = m.old == m.items.len();
            let s = edge(Shape::new().fill(disc(mid, 19.0), k.ground.alpha(0.8)).fill(disc(mid, 17.0), k.surface), &disc_points(mid, 16.0), if old { k.stale } else { ink }, old);
            let layer = self.s.items[m.items[0]].layer;
            let silent = match self.silent(m) {
                0 => String::new(),
                n => format!(", {n} silent"),
            };
            let label = format!("{} {} here{silent}, press to come closer", m.items.len(), layer.name().to_lowercase());
            let (to, level) = (c.to_place(m.at), c.level() + 2.0);
            let e = place(el().key(format!("group-{}", self.s.items[m.items[0]].id))).label(label).child(picture(s)).child(text(m.items.len().to_string()).font(figures(TextStyle::new(13.0, 700.0))).color(k.c.text_strong).a11y_hidden());
            return ring(e, k, -2.0).on_press(move |s: &mut S| at(s).map.look_at(to, level));
        };
        let item = &self.s.items[i];
        let (fresh, on) = (self.fresh(item), self.state.selected() == Some(item.id.as_str()));
        let live = fresh == Freshness::Live;
        let plain = item.layer == Layer::Markers && item.severity == Severity::None;
        let line = match () {
            () if !live && !item.severity.calls() => k.stale,
            () if plain => k.c.text_strong,
            () => ink,
        };
        let outline = |grow: f32| match item.layer {
            Layer::Events => vec![pt(mid.x, mid.y - 17.0 - grow * 1.4), pt(mid.x + 17.0 + grow * 1.4, mid.y), pt(mid.x, mid.y + 17.0 + grow * 1.4), pt(mid.x - 17.0 - grow * 1.4, mid.y)],
            Layer::Markers => {
                let r = 12.5 + grow;
                vec![pt(mid.x - r, mid.y - r), pt(mid.x + r, mid.y - r), pt(mid.x + r, mid.y + r), pt(mid.x - r, mid.y + r)]
            }
            _ => disc_points(mid, 14.0 + grow),
        };
        let flat = |p: Vec<Point>| p.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>();
        let mut s = Shape::new();
        if on {
            s = s.fill(flat(outline(8.0)), k.c.border_focus);
        }
        s = s.fill(flat(outline(if item.severity == Severity::Mayday { 6.5 } else { 2.0 })), k.ground);
        if item.severity == Severity::Mayday {
            s = s.stroke_with(flat(outline(5.0)), true, 2.5, rune::LineCap::Round, ink);
        }
        let filled = live && !plain;
        s = s.fill(flat(outline(0.0)), if filled { ink } else { k.surface });
        if !filled {
            s = edge(s, &outline(-1.0), line, !live);
        }
        if let Some(course) = item.course.filter(|_| live) {
            let reach = if item.severity == Severity::Mayday { 22.0 } else { 17.0 };
            let (tip, a, b) = (along(mid, course, reach + 9.0), along(along(mid, course, reach), course + 90.0, 6.0), along(along(mid, course, reach), course - 90.0, 6.0));
            s = s.fill(flat(vec![tip, a, b]), ink).stroke_with(flat(vec![tip, a, b]), true, 1.0, rune::LineCap::Round, k.ground);
        }
        let label = [
            item.name.clone(),
            item.severity.word().to_owned(),
            item.summary.clone(),
            fresh_word(item, fresh).to_lowercase(),
            format!("reported {}", age(item.reported, self.now)),
            if on { "picked".into() } else { String::new() },
        ];
        let label = label.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
        let id = item.id.clone();
        // On a filled mark the drawing is in the panel's colour, which every theme keeps readable on
        // its status colours.
        let e = place(el().key(format!("mark-{id}"))).label(label).focus_selected(on).child(picture(s)).child(glyph(symbol(item.symbol), 17.0, if filled { k.surface } else { line }));
        ring(e, k, -2.0).on_press(move |s: &mut S| at(s).selected = Some(id.clone()))
    }

    /// The switches for what the map shows, on the map's corner. On a narrow map one button opens
    /// them and says how many are off.
    fn layers(&self, k: &Skin, w: f32) -> El {
        let bar = row().key("layer-bar").radius(k.geometry.radius + 4.0).fill(k.surface.alpha(0.94)).border(1.0, k.divider);
        let narrow = w < ROOMY;
        if narrow && !self.state.switches {
            let at = self.at.clone();
            let words = match self.state.off.len() {
                0 => "Layers".to_owned(),
                n => format!("Layers, {n} off"),
            };
            let e = pressable(row().key("open-layers").h(MARK).px(16.0).center().radius(k.geometry.radius + 4.0), k, words.clone()).expanded(false);
            return bar.absolute(12.0, 12.0).child(e.child(text(words).font(ui(500.0)).color(k.c.text_strong).a11y_hidden()).on_press(move |s: &mut S| at(s).switches = true));
        }
        let at = self.at.clone();
        let on = Layer::ALL.map(|l| self.state.shows(l));
        let group = ToggleGroup::new("layers", "Shown on the map", Layer::ALL.map(|l| Segment::new(l.name())), &on).size(Size::Touch).on_change(move |s: &mut S, on: Vec<bool>, _| {
            for (l, on) in Layer::ALL.into_iter().zip(on) {
                at(s).show_layer(l, on);
            }
        });
        if !narrow {
            return bar.absolute(12.0, 12.0).padding(5.0).child(group.build(k));
        }
        let at = self.at.clone();
        // They wrap left of the zoom buttons.
        let close = small_button(k, "Close the layers", None, Weight::Quiet).min_h(MARK).on_press(move |s: &mut S| at(s).switches = false);
        bar.pin(Some(12.0), Some(12.0), Some(68.0), None).padding(5.0).child(col().grow(1.0).w(0.0).gap(4.0).child(group.build(k)).child(row().child(close)))
    }
}

/// What shows round a mark or a name while it is held (ADR-034), strong enough on any ground.
fn held(k: &Skin) -> Color {
    k.c.text_strong.alpha(0.35)
}

/// The box a mark covers.
fn mark_box(m: &Mark) -> Rect {
    Rect { x: m.at.x - 17.0, y: m.at.y - 17.0, w: 34.0, h: 34.0 }
}

/// An outline, dashed for what is old.
fn edge(s: Shape, path: &[Point], ink: Color, old: bool) -> Shape {
    if old {
        // Four and a bit dashes a quarter, so that they read as dashes at this size.
        dashes(s, path, true, 2.5, 4.0, ink)
    } else {
        s.stroke_with(path.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), true, 2.0, rune::LineCap::Round, ink)
    }
}

fn disc_points(c: Point, r: f32) -> Vec<Point> {
    let n = (r.max(1.0).sqrt() * 8.0).clamp(12.0, 96.0) as usize;
    (0..n).map(|i| i as f32 * std::f32::consts::TAU / n as f32).map(|a| pt(c.x + r * a.cos(), c.y + r * a.sin())).collect()
}

fn disc(c: Point, r: f32) -> Vec<[f32; 2]> {
    disc_points(c, r).iter().map(|p| [p.x, p.y]).collect()
}

/// `points` from `from` in direction `bearing`, clockwise from up.
fn along(from: Point, bearing: f64, points: f32) -> Point {
    let a = (bearing as f32).to_radians();
    pt(from.x + points * a.sin(), from.y - points * a.cos())
}

/// Hours and minutes, UTC, as the client's other marks of earlier data.
fn clock(at: f64) -> String {
    let s = at.max(0.0) as u64 % 86_400;
    format!("{:02}:{:02} UTC", s / 3600, s / 60 % 60)
}
