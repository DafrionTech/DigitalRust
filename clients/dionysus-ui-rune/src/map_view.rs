//! MapCanvas on Rune (ADR-036): the ground of a [`Camera`] and what a host lays on it.
//!
//! The ground is a [`BaseMap`]'s shapes, a host's picture tiles, or a grid alone, which works with no
//! network and no map at all. With the `map` feature it can also be offline map packs, which Galileo
//! draws (ADR-037): `MapCanvas::packs` says which, and `install` has the window draw them.
//!
//! Dragging pans, the wheel and a pinch zoom, a double press zooms in; the arrows pan, + and − zoom,
//! 0 shows everything. The state is a plain struct the host holds, as a component's is
//! ([`crate::components`]). Nothing here loads anything: tiles come from a function of the host's,
//! which answers with what it has.

use crate::components::{Ask, Lens, glyph, icons::icon, pressable, ring, small};
use crate::render::Skin;
use dionysus_theme::Appearance;
use dionysus_visualization::map::{BaseMap, Camera, GridLine, Ground, MAX_LEVEL, Place, Tile};
use dionysus_visualization::situation::overlap;
use dionysus_visualization::{Point, Rect, pt};
use rune::color::hex;
use rune::{Color, Drag, El, GesturePhase, Icon, Key, KeyEvent, LineCap, Path, Phase, Pixels, PointerEvent, Shape, Tx, WheelEvent, canvas, col, el, row, text};
use std::rc::Rc;

#[cfg(feature = "map")]
pub use packs::install;

icon!(PLUS, "1.6", r#"<path d="M8 3.25v9.5M3.25 8h9.5"/>"#);
icon!(MINUS, "1.6", r#"<path d="M3.25 8h9.5"/>"#);
icon!(FIT, "1.5", r#"<path d="M2.75 6V3.75a1 1 0 0 1 1-1H6M10 2.75h2.25a1 1 0 0 1 1 1V6M13.25 10v2.25a1 1 0 0 1-1 1H10M6 13.25H3.75a1 1 0 0 1-1-1V10"/><circle cx="8" cy="8" r="1.4"/>"#);

/// How far an arrow key pans, in points.
const STEP: f32 = 60.0;
/// How far + and − zoom, in levels.
const ZOOM: f64 = 0.5;
/// Up to this width a map with packs leaves out what has no room beside its credit.
const NARROW: f32 = 580.0;

/// How far a mark and the name under it reach below its place, in points.
const MARK: f32 = 46.0;

/// Where a map looks, kept by the host.
#[derive(Clone, Debug)]
pub struct MapState {
    /// None until the first layout says how large the map is.
    camera: Option<Camera>,
    /// What the map was asked to show. It keeps showing that, also when its size changes, until a
    /// person or the host moves it.
    wanted: Option<Vec<Place>>,
    /// The camera when a drag began.
    grab: Option<Camera>,
    /// The place under the pointer.
    pointer: Option<Place>,
    /// What lies over the map's edges, which nothing asked for should be under.
    margins: [f32; 4],
    /// How high the map's own notices reach from its foot, 0 for none, and how high the last fit
    /// took them to.
    notices: f32,
    cleared: f32,
    /// The closest level its ground allows.
    closest: f64,
    /// Whether the page behind the packs' credit is open.
    #[cfg(feature = "map")]
    credit: crate::components::PopoverState,
    /// Whether what is wrong with the packs is open, where the map is too narrow to keep it so.
    #[cfg(feature = "map")]
    wrong: crate::components::PopoverState,
}

impl Default for MapState {
    fn default() -> MapState {
        MapState { camera: None, wanted: None, grab: None, pointer: None, margins: [56.0; 4], notices: 0.0, cleared: 0.0, closest: MAX_LEVEL, #[cfg(feature = "map")] credit: Default::default(), #[cfg(feature = "map")] wrong: Default::default() }
    }
}

impl MapState {
    /// The camera, once the map has been laid out.
    pub fn camera(&self) -> Option<&Camera> {
        self.camera.as_ref()
    }

    /// Shows all of `places`, now or as soon as the map has a size.
    pub fn show(&mut self, places: Vec<Place>) {
        self.wanted = Some(places);
        if let Some(c) = self.camera {
            self.fit(c.size());
        }
    }

    /// Shows what is wanted, clear of the margins and of the notices at the foot.
    fn fit(&mut self, size: (f32, f32)) {
        let [top, right, mut bottom, left] = self.margins;
        if self.notices > 0.0 {
            // On a map too low for both, the marks keep some room of their own.
            bottom = (self.notices + MARK).min(size.1 - top - 2.0 * MARK).max(bottom);
        }
        self.cleared = self.notices;
        self.camera = Some(Camera::fit_in(size, self.wanted.as_deref().unwrap_or_default(), [top, right, bottom, left]));
    }

    /// The notices reach `high` now. What a map says depends on where it looks, so only higher ones
    /// fit it again: a fit that did away with its own reason would go on for ever.
    #[cfg(feature = "map")]
    fn noticed(&mut self, high: f32) {
        self.notices = high;
        if let Some(c) = self.camera
            && self.wanted.is_some()
            && high > self.cleared
        {
            self.fit(c.size());
        }
    }

    /// Moves the map so that `place` is in the middle, at least at `level`.
    pub fn look_at(&mut self, place: Place, level: f64) {
        if let Some(c) = &mut self.camera {
            c.look_at(place);
            let (w, h) = c.size();
            c.zoom_by((level.min(self.closest) - c.level()).max(0.0), pt(w / 2.0, h / 2.0));
            self.wanted = None;
        } else {
            self.wanted = Some(vec![place]);
        }
    }

    /// Moves the map only if `place` is not on it, or right at its edge.
    pub fn reveal(&mut self, place: Place) {
        if let Some(c) = &mut self.camera
            && !c.shows(c.to_screen(place), -24.0)
        {
            c.look_at(place);
            self.wanted = None;
        }
    }

    /// `levels` closer in around the middle, or out.
    pub fn zoom(&mut self, levels: f64) {
        if let Some(c) = &mut self.camera {
            let (w, h) = c.size();
            self.zoom_at(levels, pt(w / 2.0, h / 2.0));
        }
    }

    fn zoom_at(&mut self, levels: f64, anchor: Point) {
        if let Some(c) = &mut self.camera {
            c.zoom_by(levels.min(self.closest - c.level()), anchor);
            self.wanted = None;
        }
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        if let Some(c) = &mut self.camera {
            c.pan_by(dx, dy);
            self.wanted = None;
        }
    }

    fn laid_out(&mut self, size: (f32, f32), margins: [f32; 4], closest: f64) {
        self.closest = closest;
        let same = std::mem::replace(&mut self.margins, margins) == margins;
        if size.0 < 1.0 || size.1 < 1.0 {
            return;
        }
        match &mut self.camera {
            Some(c) if c.size() == size && same => {}
            Some(c) if self.wanted.is_none() => c.resize(size),
            _ => self.fit(size),
        }
    }
}

/// The map's own colours, mixed from the theme's so that every theme has a map.
#[derive(Clone, Copy, Debug)]
pub struct Inks {
    /// The sea, and lakes.
    pub water: Color,
    /// The land.
    pub land: Color,
    green: Color,
    built: Color,
    coast: Color,
    road: Color,
    road_edge: Color,
    track: Color,
    grid: Color,
}

impl Inks {
    /// The colours for `k`'s look.
    pub fn new(k: &Skin) -> Inks {
        let (ground, ink) = (k.ground, k.c.text_strong);
        let dark = k.look.appearance == Appearance::Dark;
        let blue = k.c.info.fg;
        let level = ground.to_oklab()[0];
        // A status colour's hue at another lightness, `strong` of its colour kept.
        let hue = |c: Color, light: f32, strong: f32| {
            let [_, a, b, alpha] = c.to_oklab();
            Color::from_oklab([light, a * strong, b * strong, alpha])
        };
        let (water, land, green) = if dark {
            (ground.mix(hue(blue, level + 0.05, 0.3), 0.8), ground.mix(ink, 0.13), hue(k.c.success.fg, level + 0.17, 0.2))
        } else {
            (hue(blue, 0.87, 0.3), ground, hue(k.c.success.fg, 0.92, 0.5))
        };
        Inks {
            water,
            land,
            green,
            built: land.mix(ink, if dark { 0.12 } else { 0.13 }),
            coast: land.mix(ink, 0.32),
            road: if dark { land.mix(ink, 0.36) } else { k.c.page.mix(k.c.bg_base, 0.5) },
            road_edge: land.mix(ink, if dark { 0.06 } else { 0.45 }),
            track: land.mix(ink, 0.45),
            grid: ink.alpha(if dark { 0.09 } else { 0.12 }),
        }
    }
}

/// What lies under everything, where the ground says nothing: never the colour of water.
fn nowhere(k: &Skin) -> Color {
    hex(&k.look.no_map()).expect("theme colours are #RRGGBB")
}

fn points(p: &[Point]) -> Vec<[f32; 2]> {
    p.iter().map(|p| [p.x, p.y]).collect()
}

/// A line of dashes through `path`, `dash` points long and as far apart; closed, back to its start.
pub fn dashes(mut s: Shape, path: &[Point], closed: bool, width: f32, dash: f32, ink: Color) -> Shape {
    let back = closed.then(|| [path[path.len() - 1], path[0]]);
    // How far into a dash or a gap the last step ended.
    let mut past = 0.0;
    for w in path.windows(2).map(|w| [w[0], w[1]]).chain(back) {
        let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
        let long = dx.hypot(dy);
        if long <= 0.0 {
            continue;
        }
        let at = |d: f32| [w[0].x + dx * d / long, w[0].y + dy * d / long];
        let mut d = -past;
        while d < long {
            let (from, to) = (d.max(0.0), (d + dash).min(long));
            if to > from {
                s = s.line(at(from), at(to), width, LineCap::Butt, ink);
            }
            d += 2.0 * dash;
        }
        past = long - (d - 2.0 * dash);
    }
    s
}

/// Water, land, streets and borders, back to front, then the grid.
fn ground(c: &Camera, base: Option<&BaseMap>, grid: bool, i: &Inks) -> Shape {
    let mut s = Shape::new();
    for shape in base.iter().flat_map(|b| &b.shapes) {
        if shape.closed {
            let area = c.area(&shape.path);
            if area.is_empty() {
                continue;
            }
            let (fill, edge) = match shape.ground {
                Ground::Land => (i.land, Some(i.coast)),
                Ground::Green => (i.green, None),
                Ground::Built => (i.built, None),
                Ground::Water => (i.water, Some(i.coast)),
                Ground::Road | Ground::Track => (i.road, None),
                Ground::Border => (i.land.alpha(0.0), Some(i.coast)),
            };
            s = s.fill_path(&Path::new().polygon(points(&area)), fill);
            if let Some(edge) = edge {
                s = s.stroke_with(points(&area), true, 1.0, LineCap::Round, edge);
            }
            continue;
        }
        // A road is about as wide as it is, but never thinner than a line.
        let wide = c.metres_per_point(c.centre()).recip() as f32;
        for part in c.line(&shape.path) {
            s = match shape.ground {
                Ground::Road => {
                    let w = (9.0 * wide).clamp(2.0, 12.0);
                    s.stroke(points(&part), w + 1.5, i.road_edge).stroke(points(&part), w, i.road)
                }
                Ground::Track => dashes(s, &part, false, (3.0 * wide).clamp(1.25, 4.0), 5.0, i.track),
                Ground::Water => s.stroke(points(&part), (6.0 * wide).clamp(1.5, 10.0), i.water),
                _ => dashes(s, &part, false, 1.25, 6.0, i.coast),
            };
        }
    }
    if grid {
        for l in c.grid() {
            let r = if l.meridian { [l.at, 0.0, 1.0, c.size().1] } else { [0.0, l.at, c.size().0, 1.0] };
            s = s.rect(r, i.grid);
        }
    }
    s
}

/// Pictures of the ground the host has.
struct Tiles {
    side: f32,
    deepest: u8,
    credit: String,
    get: Box<dyn Fn(Tile) -> Option<Pixels>>,
}

/// The map; a builder that ends in [`MapCanvas::build`]. It fills the place it is in.
pub struct MapCanvas<'a, S> {
    key: String,
    label: String,
    state: &'a MapState,
    at: Lens<S, MapState>,
    base: Option<&'a BaseMap>,
    tiles: Option<Tiles>,
    all: Vec<Place>,
    over: Vec<El>,
    kept: Vec<Rect>,
    margins: [f32; 4],
    controls: f32,
    on_ground: Option<Ask<S>>,
    #[cfg(feature = "map")]
    packs: Option<&'a crate::map_packs::Packs>,
}

impl<'a, S: 'static> MapCanvas<'a, S> {
    /// `key` is unique in the window; `label` says what the map is of, for a screen reader.
    pub fn new(key: impl Into<String>, label: impl Into<String>, state: &'a MapState, at: impl Fn(&mut S) -> &mut MapState + 'static) -> Self {
        MapCanvas { key: key.into(), label: label.into(), state, at: Rc::new(at), base: None, tiles: None, all: Vec::new(), over: Vec::new(), kept: Vec::new(), margins: [56.0; 4], controls: dionysus_theme::TOUCH_TARGET, on_ground: None, #[cfg(feature = "map")] packs: None }
    }

    /// The ground as shapes.
    pub fn base(mut self, base: &'a BaseMap) -> Self {
        self.base = Some(base);
        self
    }

    /// The ground as pictures `side` points wide, which exist down to level `deepest`. `get` answers
    /// at once with a picture or with none yet; the host loads it and redraws. `credit` names
    /// their maker, as the licence asks.
    pub fn tiles(mut self, side: f32, deepest: u8, credit: impl Into<String>, get: impl Fn(Tile) -> Option<Pixels> + 'static) -> Self {
        self.tiles = Some(Tiles { side, deepest, credit: credit.into(), get: Box::new(get) });
        self
    }

    /// The ground is the open ones of these packs, the same as [`install`] was given, later ones over
    /// earlier ones; without any the map says that there is none. It also names, with the reason, what
    /// did not open and what has a damaged tile. One such map to a window.
    #[cfg(feature = "map")]
    pub fn packs(mut self, packs: &'a crate::map_packs::Packs) -> Self {
        self.packs = Some(packs);
        self
    }

    /// What "show everything" shows.
    pub fn all(mut self, places: Vec<Place>) -> Self {
        self.all = places;
        self
    }

    /// Elements laid over the ground, placed by the host with [`MapState::camera`].
    pub fn over(mut self, all: impl IntoIterator<Item = El>) -> Self {
        self.over.extend(all);
        self
    }

    /// Boxes of the screen that the ground's own names stay out of.
    pub fn keep_clear(mut self, boxes: Vec<Rect>) -> Self {
        self.kept = boxes;
        self
    }

    /// How much of the top, the right, the bottom and the left the host's own controls take, so that
    /// what the map is asked to show comes to stand beside them.
    pub fn margins(mut self, margins: [f32; 4]) -> Self {
        self.margins = margins;
        self
    }

    /// The ground was pressed and not dragged.
    pub fn on_ground(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_ground = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let i = Inks::new(k);
        let (at, margins, closest) = (self.at.clone(), self.margins, self.closest());
        let mut e = col().key(self.key.clone()).w_full().h_full().min_w(0.0).min_h(0.0).fill(nowhere(k)).clip_soft(0.0).role("group").label(self.label.clone()).focusable(true);
        e = e.on_layout(move |s: &mut S, [_, _, w, h]| at(s).laid_out((w, h), margins, closest));
        let Some(c) = &self.state.camera else { return e };
        let (w, h) = c.size();
        if let Some(t) = &self.tiles {
            let picture = |(tile, r): (Tile, Rect)| (t.get)(tile).map(|p| el().key(format!("tile-{}-{}-{}-{:.0}", tile.z, tile.x, tile.y, r.x)).absolute(r.x, r.y).size(r.w, r.h).pixels(&p).a11y_hidden());
            e = e.children(c.tiles(t.side, t.deepest).into_iter().filter_map(picture));
        }
        #[cfg(feature = "map")]
        let (kept, notices, wrong) = {
            e = e.children(self.packs_ground(c));
            let mut wrong = Vec::new();
            let (mut kept, notices) = (self.kept.clone(), self.notices(k, c, &mut wrong));
            kept.extend(notices.iter().filter_map(|n| n.1));
            (kept, notices.map(|n| n.0), wrong)
        };
        #[cfg(feature = "map")]
        let kept = &kept;
        #[cfg(not(feature = "map"))]
        let kept = &self.kept;
        let grid = self.tiles.is_none();
        e = e.child(canvas(ground(c, self.base, grid, &i)).key("ground").absolute(0.0, 0.0).size(w, h).a11y_hidden());
        e = e.children(self.names(k, c)).children(if grid { grid_labels(k, c, kept) } else { Vec::new() });
        e = self.gestures(e);
        let credit = [self.base.map(|b| b.credit.clone()), self.tiles.as_ref().map(|t| t.credit.clone())].into_iter().flatten().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" · ");
        let foot = self.foot(k, c, credit);
        let buttons = self.buttons(k, w);
        #[cfg(feature = "map")]
        let credit = self.credit(k, c);
        let e = ring(e.children(self.over), k, -k.geometry.focus_width).child(foot);
        #[cfg(feature = "map")]
        let e = e.children(notices);
        let e = e.child(buttons);
        #[cfg(feature = "map")]
        let e = e.children(wrong).children(credit);
        e
    }

    #[cfg(not(feature = "map"))]
    fn closest(&self) -> f64 {
        MAX_LEVEL
    }

    /// The names of areas that have room for them.
    fn names(&self, k: &Skin, c: &Camera) -> Vec<El> {
        let Some(base) = self.base else { return Vec::new() };
        let font = small(500.0);
        let mut taken: Vec<Rect> = self.kept.clone();
        let mut names = Vec::new();
        for s in base.shapes.iter().filter(|s| s.closed && !s.name.is_empty()) {
            let corners: Vec<Point> = s.path.iter().map(|p| c.to_screen(*p)).collect();
            let (low, high) = corners.iter().fold((pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN)), |(l, h), p| (pt(l.x.min(p.x), l.y.min(p.y)), pt(h.x.max(p.x), h.y.max(p.y))));
            let w = s.name.chars().count() as f32 * 7.0 + 8.0;
            let r = Rect { x: (low.x + high.x - w) / 2.0, y: (low.y + high.y) / 2.0 - 8.0, w, h: 16.0 };
            let clash = taken.iter().any(|t| overlap(&r, t));
            // The island's own name would lie on everything in it.
            if high.x - low.x < w || high.y - low.y < 24.0 || clash || !c.shows(pt(r.x, r.y), 0.0) || s.ground == Ground::Land && high.x - low.x > 240.0 {
                continue;
            }
            names.push(row().key(format!("name-{}", s.name)).absolute(r.x, r.y).size(w, 16.0).center().a11y_hidden().child(text(s.name.clone()).font(font).color(k.c.text_weak)));
            taken.push(r);
        }
        names
    }

    fn gestures(&self, e: El) -> El {
        let (drag, wheel, pinch, moved, keys) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone());
        let (left, all, ground) = (self.at.clone(), self.all.clone(), self.on_ground.clone());
        e.on_drag(move |s: &mut S, g: &mut Drag, tx: &mut Tx| {
            let m = drag(s);
            match g.phase {
                Phase::Down => m.grab = m.camera,
                Phase::Move => {
                    if let Some(mut c) = m.grab {
                        c.pan_by(g.dx, g.dy);
                        m.camera = Some(c);
                        if g.dx.abs() >= 4.0 || g.dy.abs() >= 4.0 {
                            m.wanted = None;
                        }
                    }
                }
                Phase::Up => {
                    let from = m.grab.take();
                    if g.cancelled() {
                        m.camera = from;
                    } else if g.dx.abs() < 4.0 && g.dy.abs() < 4.0 {
                        if g.clicks == 2 {
                            m.zoom_at(1.0, pt(g.x, g.y));
                        } else if let Some(f) = &ground {
                            f(s, tx);
                        }
                    }
                }
            }
        })
        .on_wheel(move |s: &mut S, e: WheelEvent, _: &mut Tx| {
            let m = wheel(s);
            if e.precise || e.touch {
                m.pan(e.dx, e.dy);
            } else {
                m.zoom_at(f64::from(e.dy) / 140.0, pt(e.x, e.y));
            }
            true
        })
        .on_magnify(move |s: &mut S, e, _: &mut Tx| {
            if e.phase != GesturePhase::Ended {
                pinch(s).zoom_at(f64::from((1.0 + e.delta).max(0.1)).log2(), pt(e.x, e.y));
            }
            true
        })
        .on_pointer_move_local(move |s: &mut S, p: PointerEvent, _: &mut Tx| {
            let m = moved(s);
            m.pointer = m.camera.map(|c| c.to_place(pt(p.x, p.y)));
        })
        .on_hover_change(move |s: &mut S, over, _: &mut Tx| {
            if !over {
                left(s).pointer = None;
            }
        })
        .on_key(move |s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            let m = keys(s);
            if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
                return false;
            }
            match &ev.key {
                Key::Left => m.pan(STEP, 0.0),
                Key::Right => m.pan(-STEP, 0.0),
                Key::Up => m.pan(0.0, STEP),
                Key::Down => m.pan(0.0, -STEP),
                Key::Text(t) if t == "+" || t == "=" => m.zoom(ZOOM),
                Key::Text(t) if t == "-" => m.zoom(-ZOOM),
                Key::Text(t) if t == "0" => m.show(all.clone()),
                _ => return false,
            }
            true
        })
    }

    /// Zoom in, zoom out and show everything, large enough for a glove.
    fn buttons(&self, k: &Skin, w: f32) -> El {
        let size = self.controls;
        let button = |key: &str, i, label: &str, f: Rc<dyn Fn(&mut MapState)>| {
            let at = self.at.clone();
            pressable(el().key(key.to_owned()).size(size, size).center(), k, label.to_owned()).help(label.to_owned()).child(glyph(i, 18.0, k.c.text_strong)).on_press(move |s: &mut S| f(at(s)))
        };
        let all = self.all.clone();
        let line = || rune::hairline(k.divider).w(size).a11y_hidden();
        let radius = k.geometry.radius;
        col()
            .key("map-buttons")
            .absolute(w - size - 12.0, 12.0)
            .w(size)
            .fill(k.surface)
            .radius(radius)
            .border(1.0, k.c.border_strong)
            .shadow(1.0, 4.0, Color::BLACK.alpha(0.25))
            .child(button("zoom-in", &PLUS, "Zoom in", Rc::new(|m| m.zoom(1.0))))
            .child(line())
            .child(button("zoom-out", &MINUS, "Zoom out", Rc::new(|m| m.zoom(-1.0))))
            .child(line())
            .child(button("show-all", &FIT, "Show everything", Rc::new(move |m| m.show(all.clone()))))
    }

    /// The scale, the place under the pointer or else in the middle, and who made the ground.
    fn foot(&self, k: &Skin, c: &Camera, credit: String) -> El {
        let bar = c.scale_bar(110.0);
        let ink = k.c.text_strong;
        let tick = Shape::new().stroke(vec![[1.0, 1.0], [1.0, 7.0], [bar.points + 1.0, 7.0], [bar.points + 1.0, 1.0]], 2.0, ink);
        let place = self.state.pointer.unwrap_or_else(|| c.centre());
        let chip = |key: &str| row().key(key.to_owned()).h(22.0).px(8.0).gap(8.0).center_y().radius(5.0).fill(k.surface.alpha(0.9));
        let words = |t: String| text(t).font(crate::components::figures(small(500.0))).color(ink);
        let scale = chip("scale").child(canvas(tick).size(bar.points + 2.0, 9.0).a11y_hidden()).child(words(bar.label));
        let spot = chip("place").child(words(place.words())).a11y_hidden();
        let mut foot = row().key("map-foot").pin(Some(12.0), None, Some(12.0), Some(10.0)).gap(8.0).items_end().child(scale);
        // The packs' credit stands in the same line, and is never cut short.
        let room = if self.closest() < MAX_LEVEL { NARROW } else { 420.0 };
        if c.size().0 > room {
            foot = foot.child(spot);
        }
        foot = foot.child(el().grow(1.0));
        if !credit.is_empty() {
            foot = foot.child(chip("credit").shrink().min_w(0.0).child(text(credit).font(small(400.0)).color(k.c.text_weak).truncate()));
        }
        foot
    }
}

/// Offline map packs as the ground (ADR-037). The map itself is drawn by the window's compositor in
/// an effect slot; everything a person reads or presses stays Rune's.
#[cfg(feature = "map")]
mod packs {
    use super::{MapCanvas, MapState, NARROW};
    use crate::components::{Popover, Weight, pressable, small, small_button, ui};
    use crate::map_packs::name;
    use crate::render::Skin;
    use dionysus_map_galileo::{MAP_SLOT, MapCompositor, cover, damaged};
    use dionysus_map_pack::{Pack, Refusal};
    use dionysus_theme::{Look, TOUCH_TARGET};
    use dionysus_visualization::Rect;
    use dionysus_visualization::map::{Camera, MAX_LEVEL};
    use rune::{App, El, LiveRegion, ScrollSpec, Tx, col, effect, row, text};
    use rune_kit::Placement;
    use std::sync::Arc;

    /// Closer in, Galileo's ground moves against the marks (ADR-037, Evidence).
    const CLOSEST: f64 = 17.0;
    /// The page's height, and what stands over and under it on the map.
    const PAGE: f32 = 400.0;
    const AROUND: f32 = 130.0;
    /// How many packs with something wrong stand open at once; more scroll.
    const WRONG: usize = 2;
    const TITLE: &str = "Map files with a problem";
    const OSM: &str = "© OpenStreetMap contributors";
    /// The landcover layer's makers, as their licence asks.
    const LANDCOVER: &str = "© ESA WorldCover project / Contains modified Copernicus Sentinel data (2020) processed by ESA WorldCover consortium";
    /// What the credit leads to.
    const PAGES: [(&str, &str); 3] = [("OpenStreetMap's copyright and licence", "https://www.openstreetmap.org/copyright"), ("Open Database License (ODbL)", "https://opendatacommons.org/licenses/odbl/1-0/"), ("Protomaps, who made the map's tiles", "https://protomaps.com")];

    /// Has `app`'s window draw `packs` where a [`MapCanvas`] has them as its ground; the host may
    /// change them while it runs. `shown` is that map's state and the look it is drawn in. A window
    /// has one Rune compositor, and this is it.
    ///
    /// # Errors
    /// When the operating system gives no threads to read tiles on.
    pub fn install<S: 'static>(app: App<S>, packs: impl Fn(&S) -> &[Arc<Pack>] + 'static, shown: impl Fn(&S) -> (&MapState, Look) + 'static) -> std::io::Result<App<S>> {
        let window = app.handle();
        let shown = move |s: &S| {
            let (map, look) = shown(s);
            map.camera.map(|c| (c, look))
        };
        // An update and not a bare wake: Rune may skip the frame of a wake that changed nothing.
        let map = MapCompositor::new(packs, shown, move || window.update(|_, _| ()))?;
        Ok(app.compositor(map))
    }

    impl<S: 'static> MapCanvas<'_, S> {
        fn open(&self) -> &[Arc<Pack>] {
            self.packs.map_or(&[], |p| &p.open)
        }

        pub(super) fn closest(&self) -> f64 {
            if self.open().is_empty() { MAX_LEVEL } else { CLOSEST }
        }

        /// The place the compositor draws the packs in.
        pub(super) fn packs_ground(&self, c: &Camera) -> Option<El> {
            let (w, h) = c.size();
            (!self.open().is_empty()).then(|| effect(MAP_SLOT).key("packs").absolute(0.0, 0.0).size(w, h).a11y_hidden())
        }

        /// What the map has to say about its ground, over the credit's corner, and the box of its
        /// first line: that there is no map, what is wrong with a pack, and the landcover's credit.
        /// It tells the state how high it reaches, with nothing to say too. What opens from it goes
        /// into `layer`.
        pub(super) fn notices(&self, k: &Skin, c: &Camera, layer: &mut Vec<El>) -> Option<(El, Option<Rect>)> {
            let packs = self.packs?;
            let cover = cover(&packs.open, c);
            let missing = match packs.open[..] {
                [] if self.base.is_none() && self.tiles.is_none() => Some("No map on this device"),
                [_, ..] if !cover.middle => Some("No map here"),
                _ => None,
            };
            let (w, h) = c.size();
            let chip = |key: &str| row().key(key.to_owned()).px(8.0).py(3.0).radius(5.0).fill(k.surface);
            let mut all = Vec::new();
            // In short, and with the reason.
            let refused = packs.refused.iter().map(|(name, why)| (format!("{name}: cannot be used"), format!("{name}: {why}")));
            let damaged = packs.files.iter().zip(&packs.open).filter_map(|(file, pack)| {
                let (Refusal::Unreadable(why) | Refusal::Damaged(why) | Refusal::Schema(why)) = damaged(pack)?;
                let name = name(file);
                Some((format!("{name}: part cannot be read"), format!("{name}: part of this map cannot be read: {why}")))
            });
            let wrong: Vec<(String, String)> = refused.chain(damaged).collect();
            let folded = w <= NARROW && !wrong.is_empty();
            if !wrong.is_empty() {
                let list = || {
                    let list = col().w_full().gap(4.0).children(wrong.iter().map(|(_, line)| text(line.clone()).font(small(500.0)).color(k.c.text_strong).wrap().wrap_anywhere()));
                    if wrong.len() > WRONG { k.scroll_bar(col().key("refused-scroll").w_full().h(80.0).scroll(ScrollSpec { stick_bottom: false }).child(list)) } else { list }
                };
                if folded {
                    all.push(self.one_line(k, &wrong, (w - 24.0).min(360.0), list, layer));
                } else {
                    all.push(chip("refused").w((w - 24.0).min(360.0)).border(1.0, k.c.warning.fg).role("status").label(TITLE).child(list()));
                }
            }
            all.extend(missing.map(|words| chip("no-map").child(text(words).font(ui(600.0)).color(k.c.text_strong).live_region(LiveRegion::Polite))));
            if cover.landcover {
                all.push(chip("landcover").w((w - 24.0).min(420.0)).child(text(LANDCOVER).font(small(400.0)).color(k.c.text_strong).wrap().w(0.0).grow(1.0)));
            }
            let at = self.at.clone();
            if all.is_empty() {
                // A place of its own, so that the next notice stands at once and does not grow out of it.
                return Some((col().key("map-quiet").pin(None, None, Some(12.0), Some(38.0)).on_layout(move |s: &mut S, _| at(s).noticed(0.0)), None));
            }
            // A line that is pressed stands clear of the credit, which is pressed too.
            let low = if folded { TOUCH_TARGET } else { 38.0 };
            let notices = col().key("map-notices").pin(None, None, Some(12.0), Some(low)).gap(6.0).items_end().children(all);
            let notices = notices.on_layout(move |s: &mut S, [_, _, _, h]| at(s).noticed(h + low));
            // No coordinate looks out from behind it.
            let wide = if cover.landcover { 432.0 } else if missing.is_some() { 200.0 } else { 372.0 };
            Some((notices, Some(Rect { x: w - wide, y: h - low - 26.0, w: wide, h: 26.0 })))
        }

        /// What is wrong with the packs as one line, which leaves the marks in sight; pressed, it says
        /// it all.
        fn one_line(&self, k: &Skin, wrong: &[(String, String)], width: f32, list: impl FnOnce() -> El, layer: &mut Vec<El>) -> El {
            let words = match wrong {
                [(short, _)] => short.clone(),
                all => format!("{} map files with a problem", all.len()),
            };
            let at = self.at.clone();
            let page = Popover::new(format!("{}-wrong", self.key), &self.state.wrong, move |s: &mut S| &mut at(s).wrong, TITLE).title(TITLE).placement(Placement::TopEnd).width(width);
            // As the credit's: its box to a finger is taller than what is seen of it.
            let line = row().h(22.0).max_w(width).px(8.0).center_y().radius(5.0).fill(k.surface).border(1.0, k.c.warning.fg).a11y_hidden().child(text(words.clone()).font(small(500.0)).color(k.c.text_strong).truncate());
            let trigger = pressable(row().h(TOUCH_TARGET).items_end().radius(5.0), k, words).focus_ring(k.geometry.focus_width, -k.geometry.focus_width, k.c.border_focus).child(line);
            row().key("refused").role("status").label(TITLE).child(page.build(k, trigger, list, layer))
        }

        /// Who made the packs' data, on the map for as long as it is; pressed, it says more.
        pub(super) fn credit(&self, k: &Skin, c: &Camera) -> Vec<El> {
            if self.open().is_empty() {
                return Vec::new();
            }
            let at = self.at.clone();
            let page = Popover::new(format!("{}-credit", self.key), &self.state.credit, move |s: &mut S| &mut at(s).credit, "About this map's data").title("About this map's data").placement(Placement::TopEnd).width((c.size().0 - 24.0).min(360.0));
            // Its box to a finger is taller than what is seen of it, which stands in line with the scale.
            let chip = row().h(22.0).px(8.0).center_y().radius(5.0).fill(k.surface).a11y_hidden().child(text(OSM).font(small(500.0)).color(k.c.text_strong));
            let trigger = pressable(row().h(TOUCH_TARGET).pt(2.0).center_y().radius(5.0), k, OSM).focus_ring(k.geometry.focus_width, -k.geometry.focus_width, k.c.border_focus).child(chip);
            let content = || {
                let words = |t: &str| text(t.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap();
                let link = |(name, url): (&str, &'static str)| {
                    let address = text(url.trim_start_matches("https://")).font(small(400.0)).color(k.c.text_weak).wrap().wrap_anywhere();
                    let link = small_button(k, name, None, Weight::Secondary).role("link").min_h(TOUCH_TARGET).on_press_tx(move |_: &mut S, tx: &mut Tx| {
                        tx.open_url(url).ok();
                    });
                    col().w_full().gap(3.0).child(row().w_full().child(link)).child(address)
                };
                let page = col().w_full().gap(12.0).child(words("The map is made from OpenStreetMap, which is open data under the Open Database License (ODbL).")).children(PAGES.map(link)).child(words(&format!("Woods and built areas far out: {LANDCOVER} (CC BY 4.0).")));
                // It stays on the map, which on a phone is lower than the page.
                let room = c.size().1 - AROUND;
                if room < PAGE { k.scroll_bar(col().key("credit-scroll").w_full().h(room.max(TOUCH_TARGET)).scroll(ScrollSpec { stick_bottom: false }).child(page)) } else { page }
            };
            let mut layer = Vec::new();
            let trigger = page.build(k, trigger, content, &mut layer);
            layer.insert(0, trigger.pin(None, None, Some(12.0), Some(0.0)));
            layer
        }
    }
}

/// What the grid's lines read, along the foot and the left, where nothing else stands.
fn grid_labels(k: &Skin, c: &Camera, kept: &[Rect]) -> Vec<El> {
    let (w, h) = c.size();
    let place = |l: &GridLine| if l.meridian { pt(l.at + 4.0, h - 52.0) } else { pt(6.0, l.at + 2.0) };
    // Not under the buttons, the scale or each other in the corner.
    let clear = |l: &GridLine| {
        let p = place(l);
        let r = Rect { x: p.x, y: p.y, w: 56.0, h: 16.0 };
        (if l.meridian { l.at > 60.0 && l.at < w - 130.0 } else { l.at > 64.0 && l.at < h - 60.0 }) && !kept.iter().any(|t| overlap(&r, t))
    };
    let label = |l: GridLine| {
        let p = place(&l);
        text(l.label).font(small(400.0)).color(k.c.text_weak).absolute(p.x, p.y).a11y_hidden()
    };
    c.grid().into_iter().filter(clear).map(label).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::testing::{Window, skin, window};
    use rune::Cx;

    #[derive(Default)]
    struct Host {
        map: MapState,
        pressed: u32,
        asked: Rc<std::cell::RefCell<Vec<Tile>>>,
    }

    fn places() -> Vec<Place> {
        vec![Place::new(-31.9, -20.1).unwrap(), Place::new(-32.1, -19.9).unwrap()]
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let asked = s.asked.clone();
        MapCanvas::new("map", "Test map", &s.map, |s: &mut Host| &mut s.map)
            .all(places())
            .tiles(256.0, 10, "Test tiles", move |t| {
                asked.borrow_mut().push(t);
                None
            })
            .on_ground(|s: &mut Host, _| s.pressed += 1)
            .build(&skin())
    }

    fn open() -> Window<Host> {
        let mut host = Host::default();
        host.map.show(places());
        let mut w = window(host, view, |_, _, _| false);
        w.wait(0.1);
        w
    }

    fn camera(w: &Window<Host>) -> Camera {
        *w.rt.state.map.camera().expect("laid out")
    }

    #[test]
    fn it_opens_on_what_the_host_wants_shown() {
        let w = open();
        let c = camera(&w);
        assert_eq!(c.size(), (520.0, 700.0));
        assert!(places().iter().all(|p| c.shows(c.to_screen(*p), 0.0)));
        assert!(w.shows("Test tiles"), "the maker is named");
        assert!(!w.rt.state.asked.borrow().is_empty(), "the host is asked for its tiles");
    }

    #[test]
    fn dragging_pans_and_a_press_that_stays_is_a_press() {
        let mut w = open();
        let before = camera(&w);
        w.rt.pointer_down(200.0, 300.0);
        w.rt.pointer_move(260.0, 320.0);
        w.rt.pointer_up(260.0, 320.0);
        w.rt.frame(0.0);
        let after = camera(&w);
        let moved = after.to_screen(before.to_place(pt(200.0, 300.0)));
        assert!((moved.x - 260.0).abs() < 0.5 && (moved.y - 320.0).abs() < 0.5, "{moved:?}");
        assert_eq!(w.rt.state.pressed, 0);
        w.wait(1.0);
        w.rt.pointer_down(100.0, 400.0);
        w.rt.pointer_up(100.0, 400.0);
        w.rt.frame(0.0);
        assert_eq!((w.rt.state.pressed, camera(&w)), (1, after));
    }

    #[test]
    fn keys_and_buttons_move_the_map() {
        let mut w = open();
        let start = camera(&w);
        w.tab_to("Test map");
        w.key(Key::Text("+".into()));
        assert!((camera(&w).level() - start.level() - ZOOM).abs() < 1e-9);
        w.key(Key::Right);
        assert!(camera(&w).centre().lon() > start.centre().lon());
        w.press("Zoom out");
        assert!(camera(&w).level() < start.level());
        w.key(Key::Text("0".into()));
        w.press("Show everything");
        assert_eq!(camera(&w), start);
    }

    /// ADR-037 decision 6, with the `map` feature and without it.
    #[test]
    fn where_the_ground_says_nothing_is_never_the_colour_of_water() {
        for look in dionysus_theme::Look::all() {
            let w = window((MapState::default(), look), |s: &(MapState, dionysus_theme::Look), _| MapCanvas::new("map", "Test map", &s.0, |s: &mut (MapState, dionysus_theme::Look)| &mut s.0).build(&Skin::new(s.1)), |_, _, _| false);
            let fill = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("map")).expect("the map").fill;
            assert_eq!(Some(fill), hex(&look.no_map()), "{}", look.name());
            let (a, b) = (fill.to_oklab(), Inks::new(&Skin::new(look)).water.to_oklab());
            let apart = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
            assert!(apart > 0.02, "{}: {apart}", look.name());
        }
    }

    #[test]
    fn dashes_go_on_round_a_corner() {
        let long = |s: &Shape| format!("{s:?}").matches("Stroke").count();
        let straight = dashes(Shape::new(), &[pt(0.0, 0.0), pt(100.0, 0.0)], false, 1.0, 5.0, Color::BLACK);
        let bent = dashes(Shape::new(), &[pt(0.0, 0.0), pt(50.0, 0.0), pt(50.0, 50.0)], false, 1.0, 5.0, Color::BLACK);
        assert_eq!((long(&straight), long(&bent)), (10, 10));
    }

    #[cfg(feature = "map")]
    mod packs {
        use super::*;
        use crate::map_packs::Packs;
        use crate::tiny_pack;
        use dionysus_map_pack::Refusal;

        const NOVA_SCOTIA: [f64; 4] = [-66.5, 43.3, -59.6, 47.1];

        #[derive(Default)]
        struct Host {
            map: MapState,
            packs: Packs,
        }

        fn view(s: &Host, _: &mut Cx<Host>) -> El {
            MapCanvas::new("map", "Test map", &s.map, |s: &mut Host| &mut s.map).packs(&s.packs).build(&crate::components::testing::still())
        }

        fn written(name: &str, bounds: [f64; 4], schema: &str) -> Packs {
            let dir = std::env::temp_dir().join(format!("dionysus-map-view-{}-{:?}", std::process::id(), std::thread::current().id()));
            let packs = Packs::read([tiny_pack::write(&dir, name, bounds, schema)]);
            std::fs::remove_dir_all(dir).expect("remove the pack");
            packs
        }

        /// A map over `places`, `width` points wide, with a pack of Nova Scotia or with none.
        fn over(places: &[(f64, f64)], width: f32, pack: bool) -> Window<Host> {
            let mut host = Host::default();
            if pack {
                host.packs = written("nova-scotia", NOVA_SCOTIA, "4.15.2");
                assert_eq!(host.packs.open.len(), 1);
            }
            host.map.show(places.iter().map(|(lat, lon)| Place::new(*lat, *lon).unwrap()).collect());
            let mut w = window(host, view, |_, _, _| false);
            w.rt.set_viewport((width, 420.0), 1.0);
            // The window takes its new size in steps.
            w.wait(1.0);
            w
        }

        fn rect(w: &Window<Host>, key: &str) -> Option<[f32; 4]> {
            w.rt.elements().into_iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
        }

        const HALIFAX: &[(f64, f64)] = &[(44.6, -63.6), (44.7, -63.5)];

        #[test]
        fn a_place_without_a_map_is_said_to_have_none() {
            let w = over(HALIFAX, 520.0, false);
            assert!(w.shows("No map on this device") && !w.shows("No map here") && !w.shows("OpenStreetMap"), "{:#?}", w.drawn());
            assert!(w.shows("44.65° N"), "the grid reads on: {:#?}", w.drawn());
            assert!(rect(&w, "packs").is_none(), "nothing for Galileo to draw in");

            let w = over(HALIFAX, 520.0, true);
            assert!(!w.shows("No map") && w.shows("© OpenStreetMap contributors"), "{:#?}", w.drawn());
            let (map, ground) = (rect(&w, "map"), rect(&w, "packs"));
            assert!(map.is_some() && map == ground, "the packs' ground is the whole map: {map:?} {ground:?}");

            let w = over(&[(-32.0, -20.0), (-32.1, -20.1)], 520.0, true);
            assert!(w.shows("No map here") && !w.shows("No map on this device"), "{:#?}", w.drawn());
            assert!(w.shows("32.05° S"), "{:#?}", w.drawn());
        }

        /// The pack covers them all, and far out its one tile does. Galileo alone lost it at level 5.
        #[test]
        fn no_level_says_that_a_covered_place_has_no_map() {
            let mut w = over(&[(44.65, -63.57)], 375.0, true);
            for _ in 0..30 {
                assert!(!w.shows("No map here"), "at level {}", w.rt.state.map.camera().unwrap().level());
                w.rt.state.map.zoom(-0.5);
                w.wait(0.02);
            }
        }

        #[test]
        fn a_refused_pack_is_named_with_its_reason_and_the_others_go_on() {
            let mut w = over(HALIFAX, 620.0, true);
            w.rt.state.packs.refused = written("old-harbour", NOVA_SCOTIA, "3.7.0").refused;
            w.rt.state.packs.refused.push(("cut.pmtiles".into(), Refusal::Damaged("the tiles reach past the end of the file".into())));
            w.wait(0.1);
            assert!(w.shows("old-harbour.pmtiles: not a Protomaps basemap 4 pack: \"old-harbour\" version 3.7.0"), "{:#?}", w.drawn());
            assert!(w.shows("cut.pmtiles: not a usable PMTiles 3 file: the tiles reach past the end of the file"));
            assert!(rect(&w, "packs").is_some() && w.shows("© OpenStreetMap contributors"));
            let said = rect(&w, "refused").unwrap();
            assert!(said[0] >= 0.0 && said[0] + said[2] <= 620.0, "{said:?}");
            // Any number of them leaves the map in sight.
            w.rt.state.packs.refused = (0..40).map(|n| (format!("{n}.pmtiles"), Refusal::Unreadable("gone".into()))).collect();
            w.wait(0.1);
            assert!(rect(&w, "refused").unwrap()[3] < 100.0);
        }

        #[test]
        fn a_pack_keeps_the_map_from_coming_too_close() {
            let level = |w: &Window<Host>| w.rt.state.map.camera().unwrap().level();
            let mut w = over(HALIFAX, 520.0, true);
            w.rt.state.map.zoom(9.0);
            assert_eq!(level(&w), 17.0);
            w.rt.state.map.look_at(Place::new(44.65, -63.57).unwrap(), 19.0);
            assert_eq!(level(&w), 17.0);
            let mut w = over(HALIFAX, 520.0, false);
            w.rt.state.map.zoom(9.0);
            assert_eq!(level(&w), MAX_LEVEL);
        }

        #[test]
        fn the_credit_stays_whole_on_a_phone_and_leads_to_its_page() {
            let mut w = over(HALIFAX, 360.0, true);
            let credit = "© OpenStreetMap contributors";
            let e = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some(credit)).expect("the credit").rect;
            assert!(e[0] >= 0.0 && e[0] + e[2] <= 360.0 && e[1] + e[3] <= 420.0 && e[3] >= 44.0, "{e:?}");
            let scale = rect(&w, "scale").unwrap();
            assert!(scale[0] + scale[2] <= e[0], "{scale:?} {e:?}");
            assert!(rect(&w, "landcover").is_none());
            w.tab_to(credit);
            w.key(Key::Enter);
            w.wait(0.4);
            for words in ["www.openstreetmap.org/copyright", "Open Database License (ODbL)", "protomaps.com", "© ESA WorldCover project"] {
                assert!(w.shows(words), "{words}: {:#?}", w.drawn());
            }
            assert_eq!(w.focused(), "OpenStreetMap's copyright and licence");
            w.key(Key::Escape);
            w.wait(0.4);
            assert!(!w.shows("protomaps.com"));
            assert_eq!(w.focused(), credit);
        }

        #[test]
        fn far_out_the_landcovers_makers_are_named_too() {
            let mut w = over(&[(43.5, -66.0), (47.0, -60.0)], 360.0, true);
            assert!(w.shows("© ESA WorldCover project / Contains modified Copernicus Sentinel data (2020) processed by ESA WorldCover consortium"), "{:#?}", w.drawn());
            let r = rect(&w, "landcover").unwrap();
            assert!(r[0] >= 0.0 && r[0] + r[2] <= 360.0 && r[3] > 30.0, "it wraps: {r:?}");
            // Level 7's tiles show until level 8 begins.
            let level = w.rt.state.map.camera().unwrap().level();
            for (to, named) in [(7.9, true), (8.1, false)] {
                w.rt.state.map.zoom(to - w.rt.state.map.camera().unwrap().level());
                w.wait(0.1);
                assert_eq!(rect(&w, "landcover").is_some(), named, "level {to}, from {level}");
            }
        }

        /// The pack's last tile, which shows at the left, ends at 59.41° W.
        #[test]
        fn no_map_here_is_judged_at_the_middle_of_the_window() {
            let mut w = over(HALIFAX, 520.0, true);
            for (lon, outside) in [(-59.43, false), (-59.40, true)] {
                let level = w.rt.state.map.camera().unwrap().level();
                w.rt.state.map.zoom(10.5 - level);
                w.rt.state.map.look_at(Place::new(45.0, lon).unwrap(), 10.5);
                w.wait(0.1);
                let c = *w.rt.state.map.camera().unwrap();
                assert!(c.shows(c.to_screen(Place::new(45.0, -59.45).unwrap()), 0.0), "the pack is in sight");
                assert_eq!(w.shows("No map here"), outside, "{lon}");
            }
        }

        /// Draws `w` with the map's own compositor until `done`.
        fn draw_until(w: &mut Window<Host>, size: (u32, u32), done: impl Fn(&Window<Host>) -> bool) {
            use rune::Compositor;
            use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
            let shown = |s: &Host| s.map.camera.map(|c| (c, dionysus_theme::Look::default()));
            let mut map = dionysus_map_galileo::MapCompositor::new(|s: &Host| &s.packs.open, shown, || ()).expect("threads");
            let gpu = Gpu::headless();
            let (target, mut ui) = (Offscreen::new(&gpu.device, size.0, size.1), Renderer::new(&gpu.device, OFFSCREEN_FORMAT));
            w.rt.track_marks = true;
            for _ in 0..500 {
                w.wait(0.01);
                if done(w) {
                    return;
                }
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                map.render(&mut rune::Frame { device: &gpu.device, queue: &gpu.queue, encoder: &mut encoder, target: &target.view, format: OFFSCREEN_FORMAT, size, dt: 0.0, update_ms: 0.0, rt: &mut w.rt, ui: &mut ui });
                gpu.queue.submit([encoder.finish()]);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("never: {:#?}", w.drawn());
        }

        #[test]
        fn a_damaged_tile_is_said_once_by_its_packs_name_until_the_pack_goes() {
            const WORLD: [f64; 4] = [-180.0, -85.0, 180.0, 85.0];
            let dir = std::env::temp_dir().join(format!("dionysus-map-view-damaged-{}", std::process::id()));
            let (bad, good) = (&[0xff; 9][..], tiny_pack::LAND);
            let files = [("harbour", [bad, good, bad, good]), ("whole", [good; 4])].map(|(name, tiles)| tiny_pack::write_tiles(&dir, name, WORLD, "4.15.2", &tiles));
            let mut w = over(&[(0.0, 0.0)], 700.0, false);
            w.rt.state.packs = Packs::read(files);
            w.rt.state.map.look_at(Place::new(0.0, 0.0).unwrap(), 0.0);
            let level = w.rt.state.map.camera().unwrap().level();
            w.rt.state.map.zoom(1.2 - level);
            w.wait(0.1);
            assert!(!w.shows("cannot be read"));
            let line = "harbour.pmtiles: part of this map cannot be read: tile: ";
            draw_until(&mut w, (700, 420), |w| w.shows(line));
            assert_eq!(w.drawn().iter().filter(|t| t.contains("cannot be read")).count(), 1, "{:#?}", w.drawn());
            assert!(rect(&w, "packs").is_some(), "the map goes on");
            w.rt.state.packs.open.remove(0);
            w.rt.state.packs.files.remove(0);
            w.wait(0.1);
            assert!(!w.shows("cannot be read") && rect(&w, "packs").is_some());
            std::fs::remove_dir_all(dir).expect("remove the packs");
        }

        #[test]
        fn in_a_narrow_window_a_refusal_is_one_line_that_opens_the_reason() {
            let why = "old-harbour.pmtiles: not a Protomaps basemap 4 pack: \"old-harbour\" version 3.7.0";
            let short = "old-harbour.pmtiles: cannot be used";
            let refused = || vec![("old-harbour.pmtiles".to_owned(), Refusal::Schema("\"old-harbour\" version 3.7.0".into()))];
            let button = |w: &Window<Host>, name: &str| w.rt.elements().into_iter().find(|e| !e.exiting && e.role == "button" && e.label.as_deref() == Some(name)).map(|e| e.rect);
            let mut w = over(HALIFAX, NARROW + 1.0, true);
            w.rt.state.packs.refused = refused();
            w.wait(0.1);
            assert!(w.shows(why) && !w.shows(short), "a wide window says it all at once");

            let mut w = over(HALIFAX, 375.0, true);
            w.rt.state.packs.refused = refused();
            w.wait(0.1);
            let (line, credit) = (button(&w, short).expect("the line"), button(&w, "© OpenStreetMap contributors").expect("the credit"));
            assert!(line[0] >= 0.0 && line[0] + line[2] <= 375.0 && line[2] >= 44.0 && line[3] == 44.0, "{line:?}");
            assert!(line[1] + line[3] <= credit[1], "neither takes the other's press: {line:?} {credit:?}");
            assert!(!w.shows(why));
            w.tab_to(short);
            w.key(Key::Enter);
            w.wait(0.4);
            assert!(w.shows(why), "the whole reason: {:#?}", w.drawn());
            w.key(Key::Escape);
            w.wait(0.4);
            assert!(!w.shows(why));
            assert_eq!(w.focused(), short);
            // Any number of them stays one line.
            w.rt.state.packs.refused = (0..40).map(|n| (format!("{n}.pmtiles"), Refusal::Unreadable("gone".into()))).collect();
            w.wait(0.1);
            assert!(!w.shows("39.pmtiles") && rect(&w, "refused").unwrap()[3] == 44.0);
            w.press("40 map files with a problem");
            w.wait(0.4);
            assert!(w.shows("39.pmtiles: the map file cannot be read: gone"));
            assert_eq!(crate::pressed::silent(&mut w.rt), Vec::<String>::new());
        }
    }
}
