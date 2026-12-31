//! MapCanvas on Rune (ADR-036): the ground of a [`Camera`] and what a host lays on it.
//!
//! The ground is a [`BaseMap`]'s shapes, a host's picture tiles, or a grid alone, which works with no
//! network and no map at all. Dragging pans, the wheel and a pinch zoom, a double press zooms in; the
//! arrows pan, + and − zoom, 0 shows everything. The state is a plain struct the host holds, as a
//! component's is ([`crate::components`]). Nothing here loads anything: tiles come from a function
//! of the host's, which answers with what it has.

use crate::components::{Ask, Lens, glyph, icons::icon, pressable, ring, small};
use crate::render::Skin;
use dionysus_theme::Appearance;
use dionysus_visualization::map::{BaseMap, Camera, GridLine, Ground, Place, Tile};
use dionysus_visualization::situation::overlap;
use dionysus_visualization::{Point, Rect, pt};
use rune::{Color, Drag, El, GesturePhase, Icon, Key, KeyEvent, LineCap, Path, Phase, Pixels, PointerEvent, Shape, Tx, WheelEvent, canvas, col, el, row, text};
use std::rc::Rc;

icon!(PLUS, "1.6", r#"<path d="M8 3.25v9.5M3.25 8h9.5"/>"#);
icon!(MINUS, "1.6", r#"<path d="M3.25 8h9.5"/>"#);
icon!(FIT, "1.5", r#"<path d="M2.75 6V3.75a1 1 0 0 1 1-1H6M10 2.75h2.25a1 1 0 0 1 1 1V6M13.25 10v2.25a1 1 0 0 1-1 1H10M6 13.25H3.75a1 1 0 0 1-1-1V10"/><circle cx="8" cy="8" r="1.4"/>"#);

/// How far an arrow key pans, in points.
const STEP: f32 = 60.0;
/// How far + and − zoom, in levels.
const ZOOM: f64 = 0.5;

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
}

impl Default for MapState {
    fn default() -> MapState {
        MapState { camera: None, wanted: None, grab: None, pointer: None, margins: [56.0; 4] }
    }
}

impl MapState {
    /// The camera, once the map has been laid out.
    pub fn camera(&self) -> Option<&Camera> {
        self.camera.as_ref()
    }

    /// Shows all of `places`, now or as soon as the map has a size.
    pub fn show(&mut self, places: Vec<Place>) {
        if let Some(c) = &mut self.camera {
            *c = Camera::fit_in(c.size(), &places, self.margins);
        }
        self.wanted = Some(places);
    }

    /// Moves the map so that `place` is in the middle, at least at `level`.
    pub fn look_at(&mut self, place: Place, level: f64) {
        if let Some(c) = &mut self.camera {
            c.look_at(place);
            let (w, h) = c.size();
            c.zoom_by((level - c.level()).max(0.0), pt(w / 2.0, h / 2.0));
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
            c.zoom_by(levels, anchor);
            self.wanted = None;
        }
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        if let Some(c) = &mut self.camera {
            c.pan_by(dx, dy);
            self.wanted = None;
        }
    }

    fn laid_out(&mut self, size: (f32, f32), margins: [f32; 4]) {
        let same = std::mem::replace(&mut self.margins, margins) == margins;
        if size.0 < 1.0 || size.1 < 1.0 {
            return;
        }
        match &mut self.camera {
            Some(c) if c.size() == size && same => {}
            Some(c) => match &self.wanted {
                Some(places) => *c = Camera::fit_in(size, places, self.margins),
                None => c.resize(size),
            },
            None => self.camera = Some(Camera::fit_in(size, self.wanted.as_deref().unwrap_or_default(), self.margins)),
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
}

impl<'a, S: 'static> MapCanvas<'a, S> {
    /// `key` is unique in the window; `label` says what the map is of, for a screen reader.
    pub fn new(key: impl Into<String>, label: impl Into<String>, state: &'a MapState, at: impl Fn(&mut S) -> &mut MapState + 'static) -> Self {
        MapCanvas { key: key.into(), label: label.into(), state, at: Rc::new(at), base: None, tiles: None, all: Vec::new(), over: Vec::new(), kept: Vec::new(), margins: [56.0; 4], controls: dionysus_theme::TOUCH_TARGET, on_ground: None }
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
        let (at, margins) = (self.at.clone(), self.margins);
        let mut e = col().key(self.key.clone()).w_full().h_full().min_w(0.0).min_h(0.0).fill(i.water).clip_soft(0.0).role("group").label(self.label.clone()).focusable(true);
        e = e.on_layout(move |s: &mut S, [_, _, w, h]| at(s).laid_out((w, h), margins));
        let Some(c) = &self.state.camera else { return e };
        let (w, h) = c.size();
        if let Some(t) = &self.tiles {
            let picture = |(tile, r): (Tile, Rect)| (t.get)(tile).map(|p| el().key(format!("tile-{}-{}-{}-{:.0}", tile.z, tile.x, tile.y, r.x)).absolute(r.x, r.y).size(r.w, r.h).pixels(&p).a11y_hidden());
            e = e.children(c.tiles(t.side, t.deepest).into_iter().filter_map(picture));
        }
        let grid = self.tiles.is_none();
        e = e.child(canvas(ground(c, self.base, grid, &i)).key("ground").absolute(0.0, 0.0).size(w, h).a11y_hidden());
        e = e.children(self.names(k, c)).children(if grid { grid_labels(k, c, &self.kept) } else { Vec::new() });
        e = self.gestures(e);
        let credit = [self.base.map(|b| b.credit.clone()), self.tiles.as_ref().map(|t| t.credit.clone())].into_iter().flatten().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" · ");
        let foot = self.foot(k, c, credit);
        let buttons = self.buttons(k, w);
        ring(e.children(self.over), k, -k.geometry.focus_width).child(foot).child(buttons)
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
        if c.size().0 > 420.0 {
            foot = foot.child(spot);
        }
        foot = foot.child(el().grow(1.0));
        if !credit.is_empty() {
            foot = foot.child(chip("credit").shrink().min_w(0.0).child(text(credit).font(small(400.0)).color(k.c.text_weak).truncate()));
        }
        foot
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

    #[test]
    fn dashes_go_on_round_a_corner() {
        let long = |s: &Shape| format!("{s:?}").matches("Stroke").count();
        let straight = dashes(Shape::new(), &[pt(0.0, 0.0), pt(100.0, 0.0)], false, 1.0, 5.0, Color::BLACK);
        let bent = dashes(Shape::new(), &[pt(0.0, 0.0), pt(50.0, 0.0), pt(50.0, 50.0)], false, 1.0, 5.0, Color::BLACK);
        assert_eq!((long(&straight), long(&bent)), (10, 10));
    }
}
