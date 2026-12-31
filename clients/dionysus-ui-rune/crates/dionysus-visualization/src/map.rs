//! MapCanvas: places on the earth, a camera over them, and a base map to draw them on (ADR-036).
//!
//! A [`Place`] is a checked WGS 84 position. A [`Camera`] shows the world in the Web Mercator
//! projection with the zoom levels web maps use, so level 12 means the same here as there. It turns
//! places into screen points and back, pans, zooms and fits, and says what a scale bar and a grid
//! read. The ground comes from the host: a [`BaseMap`] of shapes, picture tiles for the
//! [`Tile`]s [`Camera::tiles`] asks for, or neither, which leaves the grid. Nothing here fetches
//! anything or names a map provider.
//!
//! ```
//! use dionysus_visualization::map::{Camera, Place};
//!
//! let (post, boat) = (Place::new(-31.99, -20.02).unwrap(), Place::new(-32.01, -19.97).unwrap());
//! let camera = Camera::fit((800.0, 600.0), &[post, boat]);
//! let at = camera.to_screen(boat);
//! assert!(at.x > 400.0 && at.y > 300.0, "south east of the middle");
//! assert!(camera.to_place(at).metres_to(boat) < 1.0);
//! // A position nobody can be at is not a place.
//! assert_eq!(Place::new(91.0, 0.0), None);
//! ```

use std::f64::consts::{PI, TAU};

use crate::{Point, Rect, pt};

/// The earth's mean radius in metres.
const EARTH: f64 = 6_371_008.8;
/// Its radius at the equator, which the projection uses.
const EQUATOR: f64 = 6_378_137.0;
/// The latitude the projection ends at, where the world is a square.
const EDGE: f64 = 85.051_128_779_806_6;
/// The world's width at level 0, in points.
const WORLD: f64 = 512.0;
/// The farthest out a [`Camera`] goes.
pub const MIN_LEVEL: f64 = 1.0;
/// The closest in it goes: about 15 centimetres to a point at the equator.
pub const MAX_LEVEL: f64 = 19.0;
/// How close [`Camera::fit`] goes to places that lie together: a few streets.
pub const FIT_LEVEL: f64 = 15.0;

/// A checked position, WGS 84 degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    lat: f64,
    lon: f64,
}

/// A point of the projected world: 0 to 1 eastward from the date line and southward from the
/// northern edge. `x` runs on past 0 and 1 where a line crosses the date line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct World {
    x: f64,
    y: f64,
}

impl Place {
    /// The place at `lat` north and `lon` east; none for a number that is not finite or not on the
    /// earth. There is no place to fall back to: what has no position has none.
    pub fn new(lat: f64, lon: f64) -> Option<Place> {
        ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some(Place { lat, lon })
    }

    /// Degrees north.
    pub fn lat(self) -> f64 {
        self.lat
    }

    /// Degrees east.
    pub fn lon(self) -> f64 {
        self.lon
    }

    fn world(self) -> World {
        let lat = self.lat.clamp(-EDGE, EDGE).to_radians();
        World { x: self.lon / 360.0 + 0.5, y: 0.5 - (PI / 4.0 + lat / 2.0).tan().ln() / TAU }
    }

    /// How far it is to `other` over the ground.
    pub fn metres_to(self, other: Place) -> f64 {
        let (a, b) = (self.lat.to_radians(), other.lat.to_radians());
        let (dy, dx) = (b - a, (other.lon - self.lon).to_radians());
        let h = (dy / 2.0).sin().powi(2) + a.cos() * b.cos() * (dx / 2.0).sin().powi(2);
        2.0 * EARTH * h.sqrt().min(1.0).asin()
    }

    /// The direction to `other`, degrees clockwise from true north, 0 to 360.
    pub fn bearing_to(self, other: Place) -> f64 {
        let (a, b, dx) = (self.lat.to_radians(), other.lat.to_radians(), (other.lon - self.lon).to_radians());
        let y = dx.sin() * b.cos();
        let x = a.cos() * b.sin() - a.sin() * b.cos() * dx.cos();
        y.atan2(x).to_degrees().rem_euclid(360.0)
    }

    /// The place `metres` away in direction `bearing`.
    pub fn along(self, bearing: f64, metres: f64) -> Place {
        let (lat, d, b) = (self.lat.to_radians(), metres / EARTH, bearing.to_radians());
        let to = (lat.sin() * d.cos() + lat.cos() * d.sin() * b.cos()).clamp(-1.0, 1.0).asin();
        let dx = (b.sin() * d.sin() * lat.cos()).atan2(d.cos() - lat.sin() * to.sin());
        Place { lat: to.to_degrees(), lon: (self.lon + dx.to_degrees() + 180.0).rem_euclid(360.0) - 180.0 }
    }

    /// As a person reads it: `31.9900° S, 20.0200° W`. Four decimals are about 11 metres.
    pub fn words(self) -> String {
        let side = |v: f64, plus: &str, minus: &str| format!("{:.4}° {}", v.abs(), if v < 0.0 { minus } else { plus });
        format!("{}, {}", side(self.lat, "N", "S"), side(self.lon, "E", "W"))
    }
}

/// `m` as a distance: `80 m`, `1.4 km`, `230 km`.
pub fn distance(m: f64) -> String {
    match m {
        m if m < 995.0 => format!("{:.0} m", m),
        m if m < 9_950.0 => format!("{:.1} km", m / 1000.0),
        m => format!("{:.0} km", m / 1000.0),
    }
}

/// Where the map looks, how close, and the size of its window in points. North is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    centre: World,
    level: f64,
    size: (f32, f32),
}

/// A bar of `points` that stands for `label` on the ground at the map's middle.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleBar {
    /// Its length on screen.
    pub points: f32,
    /// What it stands for: `500 m`.
    pub label: String,
}

/// A line of the grid: a meridian from top to bottom, or a parallel from left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct GridLine {
    /// Its place on the screen's other axis: `x` of a meridian, `y` of a parallel.
    pub at: f32,
    /// Whether it is a meridian.
    pub meridian: bool,
    /// What it reads: `20.05° W`.
    pub label: String,
}

/// A picture tile in the scheme web maps use: `z` the level, `x` eastward, `y` southward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tile {
    /// The level.
    pub z: u8,
    /// Eastward from the date line.
    pub x: u32,
    /// Southward from the northern edge.
    pub y: u32,
}

impl Camera {
    /// A map of `size` points with `centre` in its middle at `level`.
    pub fn new(size: (f32, f32), centre: Place, level: f64) -> Camera {
        let mut c = Camera { centre: centre.world(), level, size };
        c.hold();
        c
    }

    /// All of `places` with a margin, no closer than [`FIT_LEVEL`]. Without any, the whole world.
    pub fn fit(size: (f32, f32), places: &[Place]) -> Camera {
        Camera::fit_in(size, places, [56.0; 4])
    }

    /// As [`Camera::fit`], with `margins` kept free at the top, the right, the bottom and the left,
    /// for what lies over the map there.
    pub fn fit_in(size: (f32, f32), places: &[Place], margins: [f32; 4]) -> Camera {
        let Some(first) = places.first().map(|p| p.world()) else {
            return Camera::new(size, Place { lat: 0.0, lon: 0.0 }, MIN_LEVEL);
        };
        // The shorter way round for each place, so a group on both sides of the date line is one.
        let (mut low, mut high) = (first, first);
        for p in places {
            let w = near(p.world(), first.x);
            (low.x, low.y) = (low.x.min(w.x), low.y.min(w.y));
            (high.x, high.y) = (high.x.max(w.x), high.y.max(w.y));
        }
        let [top, right, bottom, left] = margins;
        let level = |span: f64, room: f32| (f64::from(room.max(1.0)) / WORLD / span.max(1e-12)).log2();
        let level = level(high.x - low.x, size.0 - left - right).min(level(high.y - low.y, size.1 - top - bottom)).min(FIT_LEVEL);
        let mut c = Camera { centre: World { x: (low.x + high.x) / 2.0, y: (low.y + high.y) / 2.0 }, level, size };
        c.hold();
        c.pan_by((left - right) / 2.0, (top - bottom) / 2.0);
        c
    }

    /// The zoom level, between [`MIN_LEVEL`] and [`MAX_LEVEL`]; each doubles the one before.
    pub fn level(&self) -> f64 {
        self.level
    }

    /// The window's width and height in points.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// The place in the middle.
    pub fn centre(&self) -> Place {
        self.to_place(pt(self.size.0 / 2.0, self.size.1 / 2.0))
    }

    /// Another window size, the middle staying where it is.
    pub fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        self.hold();
    }

    /// Moves the middle to `place`.
    pub fn look_at(&mut self, place: Place) {
        self.centre = place.world();
        self.hold();
    }

    /// Moves the map with a pointer that went `dx` right and `dy` down.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.centre.x -= f64::from(dx) / self.points();
        self.centre.y -= f64::from(dy) / self.points();
        self.hold();
    }

    /// `levels` closer in, or out when negative, the place under `anchor` staying there.
    pub fn zoom_by(&mut self, levels: f64, anchor: Point) {
        let before = self.world_at(anchor);
        self.level = (self.level + levels).clamp(MIN_LEVEL, MAX_LEVEL);
        let after = self.world_at(anchor);
        self.centre.x += before.x - after.x;
        self.centre.y += before.y - after.y;
        self.hold();
    }

    /// Keeps the level in its limits, the middle on the first world, and the window inside the
    /// northern and southern edge where the world is taller than it.
    fn hold(&mut self) {
        self.level = self.level.clamp(MIN_LEVEL, MAX_LEVEL);
        self.centre.x = self.centre.x.rem_euclid(1.0);
        let half = f64::from(self.size.1) / 2.0 / self.points();
        self.centre.y = if half >= 0.5 { 0.5 } else { self.centre.y.clamp(half, 1.0 - half) };
    }

    /// The world's width in points.
    fn points(&self) -> f64 {
        WORLD * self.level.exp2()
    }

    fn world_at(&self, p: Point) -> World {
        let k = self.points();
        World { x: self.centre.x + f64::from(p.x - self.size.0 / 2.0) / k, y: self.centre.y + f64::from(p.y - self.size.1 / 2.0) / k }
    }

    fn screen(&self, w: World) -> Point {
        let k = self.points();
        pt(((w.x - self.centre.x) * k) as f32 + self.size.0 / 2.0, ((w.y - self.centre.y) * k) as f32 + self.size.1 / 2.0)
    }

    /// Where `place` is on screen, on the copy of the world nearest the middle.
    pub fn to_screen(&self, place: Place) -> Point {
        self.screen(near(place.world(), self.centre.x))
    }

    /// The place under a screen point.
    pub fn to_place(&self, p: Point) -> Place {
        let w = self.world_at(p);
        let lat = (2.0 * ((0.5 - w.y) * TAU).exp().atan() - PI / 2.0).to_degrees();
        Place { lat: lat.clamp(-90.0, 90.0), lon: (w.x.rem_euclid(1.0) - 0.5) * 360.0 }
    }

    /// Whether `p` is on screen, or at most `margin` points outside.
    pub fn shows(&self, p: Point, margin: f32) -> bool {
        p.x >= -margin && p.y >= -margin && p.x <= self.size.0 + margin && p.y <= self.size.1 + margin
    }

    /// How many metres of ground a point covers at `place`; it shrinks toward the poles.
    pub fn metres_per_point(&self, place: Place) -> f64 {
        TAU * EQUATOR * place.lat.clamp(-EDGE, EDGE).to_radians().cos() / self.points()
    }

    /// The longest bar of a round length that fits in `widest` points, right at the map's middle.
    pub fn scale_bar(&self, widest: f32) -> ScaleBar {
        let per = self.metres_per_point(self.centre());
        let most = per * f64::from(widest);
        let ten = 10f64.powf(most.log10().floor());
        let m = [5.0, 2.0, 1.0].into_iter().map(|n| n * ten).find(|m| *m <= most).unwrap_or(ten);
        let label = if m < 1000.0 { format!("{m} m") } else { format!("{} km", m / 1000.0) };
        ScaleBar { points: (m / per) as f32, label }
    }

    /// Meridians and parallels at a round step, 90 to 200 points or so apart.
    pub fn grid(&self) -> Vec<GridLine> {
        const STEPS: [f64; 17] = [45.0, 20.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001, 0.0005, 0.0002];
        const APART: f64 = 90.0;
        let step = STEPS.into_iter().rev().find(|s| s / 360.0 * self.points() >= APART).unwrap_or(STEPS[0]);
        let places = if step >= 1.0 { 0 } else { (-step.log10()).ceil() as usize };
        let read = |v: f64, plus: &str, minus: &str| {
            let side = if v.abs() < step / 2.0 { "" } else if v < 0.0 { minus } else { plus };
            format!("{:.places$}°{}{side}", v.abs(), if side.is_empty() { "" } else { " " })
        };
        let (from, to) = (self.world_at(pt(0.0, 0.0)), self.world_at(pt(self.size.0, self.size.1)));
        let mut lines = Vec::new();
        let (west, east) = ((from.x - 0.5) * 360.0, (to.x - 0.5) * 360.0);
        for i in (west / step).ceil() as i64..=(east / step).floor() as i64 {
            let lon = i as f64 * step;
            let turned = (lon + 180.0).rem_euclid(360.0) - 180.0;
            lines.push(GridLine { at: self.screen(World { x: lon / 360.0 + 0.5, y: 0.0 }).x, meridian: true, label: read(turned, "E", "W") });
        }
        let (north, south) = (self.to_place(pt(0.0, 0.0)).lat, self.to_place(pt(0.0, self.size.1)).lat);
        for i in (south / step).ceil() as i64..=(north / step).floor() as i64 {
            let lat = i as f64 * step;
            if lat.abs() < EDGE {
                lines.push(GridLine { at: self.screen(Place { lat, lon: 0.0 }.world()).y, meridian: false, label: read(lat, "N", "S") });
            }
        }
        lines
    }

    /// The tiles that cover the window and where each one goes, for pictures `side` points wide
    /// that exist up to level `deepest`. Closer in, the deepest ones are drawn larger.
    pub fn tiles(&self, side: f32, deepest: u8) -> Vec<(Tile, Rect)> {
        let z = (self.points() / f64::from(side)).log2().round().clamp(0.0, f64::from(deepest.min(24))) as u8;
        let n = 1i64 << z;
        let (from, to) = (self.world_at(pt(0.0, 0.0)), self.world_at(pt(self.size.0, self.size.1)));
        let across = |v: f64| (v * n as f64).floor() as i64;
        let mut tiles = Vec::new();
        for y in across(from.y).max(0)..=across(to.y).min(n - 1) {
            for x in across(from.x)..=across(to.x) {
                let corner = |x: i64, y: i64| self.screen(World { x: x as f64 / n as f64, y: y as f64 / n as f64 });
                let (a, b) = (corner(x, y), corner(x + 1, y + 1));
                tiles.push((Tile { z, x: x.rem_euclid(n) as u32, y: y as u32 }, Rect { x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y }));
            }
        }
        tiles
    }

    /// `path` on screen, each step the shorter way round the world, on the copy nearest the middle.
    fn walk(&self, path: &[Place]) -> Vec<[f64; 2]> {
        let k = self.points();
        let mut world: Vec<World> = Vec::with_capacity(path.len());
        for p in path {
            let to = world.last().map_or(self.centre.x, |w| w.x);
            world.push(near(p.world(), to));
        }
        // The whole of it as near the middle as its own middle can be.
        let (low, high) = world.iter().fold((f64::MAX, f64::MIN), |(l, h), w| (l.min(w.x), h.max(w.x)));
        let turn = (self.centre.x - (low + high) / 2.0).round();
        world.iter().map(|w| [(w.x + turn - self.centre.x) * k + f64::from(self.size.0) / 2.0, (w.y - self.centre.y) * k + f64::from(self.size.1) / 2.0]).collect()
    }

    /// The part of a closed ring the window shows, as one outline to fill; empty when none is.
    pub fn area(&self, ring: &[Place]) -> Vec<Point> {
        let mut out = self.walk(ring);
        // Sutherland and Hodgman: cut at one side of the window after the other.
        for side in self.sides() {
            let cut = std::mem::take(&mut out);
            for (i, b) in cut.iter().enumerate() {
                let a = cut[(i + cut.len() - 1) % cut.len()];
                let (da, db) = (side.inside(a), side.inside(*b));
                if (da < 0.0) != (db < 0.0) {
                    out.push(between(a, *b, da / (da - db)));
                }
                if db >= 0.0 {
                    out.push(*b);
                }
            }
        }
        if out.len() < 3 { Vec::new() } else { out.iter().map(|p| pt(p[0] as f32, p[1] as f32)).collect() }
    }

    /// The parts of a line the window shows, in order.
    pub fn line(&self, path: &[Place]) -> Vec<Vec<Point>> {
        let mut parts: Vec<Vec<Point>> = Vec::new();
        let mut open = false;
        for step in self.walk(path).windows(2) {
            let (mut t0, mut t1) = (0.0f64, 1.0f64);
            for side in self.sides() {
                let (da, db) = (side.inside(step[0]), side.inside(step[1]));
                match (da < 0.0, db < 0.0) {
                    (true, true) => t1 = -1.0,
                    (true, false) => t0 = t0.max(da / (da - db)),
                    (false, true) => t1 = t1.min(da / (da - db)),
                    (false, false) => {}
                }
            }
            if t0 > t1 {
                open = false;
                continue;
            }
            let at = |t: f64| between(step[0], step[1], t);
            let point = |p: [f64; 2]| pt(p[0] as f32, p[1] as f32);
            match parts.last_mut().filter(|_| open && t0 == 0.0) {
                Some(part) => part.push(point(at(t1))),
                None => parts.push(vec![point(at(t0)), point(at(t1))]),
            }
            open = t1 == 1.0;
        }
        parts
    }

    /// The window's four sides, a line's width outside it.
    fn sides(&self) -> [Side; 4] {
        const MARGIN: f64 = 8.0;
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        [Side { axis: 0, at: -MARGIN, sign: 1.0 }, Side { axis: 0, at: w + MARGIN, sign: -1.0 }, Side { axis: 1, at: -MARGIN, sign: 1.0 }, Side { axis: 1, at: h + MARGIN, sign: -1.0 }]
    }
}

/// One side of the window.
struct Side {
    axis: usize,
    at: f64,
    sign: f64,
}

impl Side {
    /// How far inside `p` is; negative outside.
    fn inside(&self, p: [f64; 2]) -> f64 {
        (p[self.axis] - self.at) * self.sign
    }
}

fn between(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The copy of `w` closest to `x`.
fn near(w: World, x: f64) -> World {
    World { x: w.x + (x - w.x).round(), ..w }
}

/// What a shape of a [`BaseMap`] is; the theme chooses its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ground {
    /// Land in the sea.
    Land,
    /// Woods, parks and fields.
    Green,
    /// Streets with houses, or one large building.
    Built,
    /// A lake or a river's surface; with [`Shape::closed`] off, a stream.
    Water,
    /// A road.
    Road,
    /// A path or a track.
    Track,
    /// A border.
    Border,
}

/// One area or line of a [`BaseMap`].
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// What it is.
    pub ground: Ground,
    /// Its name, drawn where there is room; may be empty.
    pub name: String,
    /// Its corners. An area's last one joins its first; do not repeat it.
    pub path: Vec<Place>,
    /// An area to fill; otherwise a line.
    pub closed: bool,
}

/// The ground as shapes, drawn in order over the sea.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseMap {
    /// Areas and lines, back to front.
    pub shapes: Vec<Shape>,
    /// Who made it, as its licence wants it said; always on the map unless empty.
    pub credit: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(lat: f64, lon: f64) -> Place {
        Place::new(lat, lon).expect("on the earth")
    }

    #[test]
    fn a_position_that_is_not_on_the_earth_is_no_place() {
        for (lat, lon) in [(90.1, 0.0), (0.0, -180.5), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
            assert_eq!(Place::new(lat, lon), None);
        }
        assert_eq!(place(-31.99, -20.02).words(), "31.9900° S, 20.0200° W");
    }

    #[test]
    fn distances_and_bearings_are_those_over_the_ground() {
        let a = place(0.0, 0.0);
        assert!((a.metres_to(place(0.0, 1.0)) - 111_195.0).abs() < 1.0);
        assert!((a.bearing_to(place(0.0, 1.0)) - 90.0).abs() < 1e-9);
        assert!((a.bearing_to(place(-1.0, 0.0)) - 180.0).abs() < 1e-9);
        let b = place(-32.0, 179.99).along(90.0, 5_000.0);
        assert!(b.lon() < -179.9, "over the date line: {}", b.words());
        assert!((place(-32.0, 179.99).metres_to(b) - 5_000.0).abs() < 0.01);
        assert_eq!([80.4, 996.0, 1_440.0, 229_800.0].map(distance), ["80 m", "1.0 km", "1.4 km", "230 km"]);
    }

    #[test]
    fn a_place_goes_to_the_screen_and_back() {
        for level in [1.0, 6.5, 19.0] {
            let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), level);
            for p in [pt(0.0, 0.0), pt(400.0, 300.0), pt(731.0, 12.0)] {
                let back = c.to_screen(c.to_place(p));
                assert!((back.x - p.x).abs() < 0.05 && (back.y - p.y).abs() < 0.05, "level {level}: {p:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn zooming_keeps_the_place_under_the_pointer_and_stays_in_the_limits() {
        let mut c = Camera::new((800.0, 600.0), place(-32.0, -20.0), 10.0);
        let at = pt(120.0, 480.0);
        let before = c.to_place(at);
        c.zoom_by(1.5, at);
        assert!(before.metres_to(c.to_place(at)) < 1.0);
        c.zoom_by(40.0, at);
        assert_eq!(c.level(), MAX_LEVEL);
        c.zoom_by(-40.0, at);
        assert_eq!(c.level(), MIN_LEVEL);
        c.pan_by(0.0, 1e6);
        assert!(c.to_place(pt(400.0, 0.0)).lat() > 80.0, "it stops at the northern edge");
    }

    #[test]
    fn fitting_shows_every_place_and_not_a_doorstep() {
        let all = [place(-31.9, -20.3), place(-32.2, -19.9), place(-32.0, -20.0)];
        let c = Camera::fit((800.0, 600.0), &all);
        assert!(all.iter().all(|p| c.shows(c.to_screen(*p), -40.0)));
        assert_eq!(Camera::fit((800.0, 600.0), &all[..1]).level(), FIT_LEVEL);
        let c = Camera::fit_in((800.0, 600.0), &all, [200.0, 100.0, 20.0, 10.0]);
        assert!(all.iter().map(|p| c.to_screen(*p)).all(|p| p.x >= 9.9 && p.x <= 700.1 && p.y >= 199.9 && p.y <= 580.1));
        assert_eq!(Camera::fit((800.0, 600.0), &[]).level(), MIN_LEVEL);
        // A window smaller than the margins still gives a camera.
        assert!(Camera::fit((40.0, 40.0), &all).level() >= MIN_LEVEL);
    }

    #[test]
    fn places_on_both_sides_of_the_date_line_are_neighbours() {
        let (west, east) = (place(-17.0, 179.9), place(-17.0, -179.9));
        let c = Camera::fit((800.0, 600.0), &[west, east]);
        let (a, b) = (c.to_screen(west), c.to_screen(east));
        assert!(a.x < b.x && c.shows(a, 0.0) && c.shows(b, 0.0), "{a:?} {b:?}");
        let line = c.line(&[west, east]);
        assert_eq!(line.len(), 1);
        assert!((line[0][0].x - a.x).abs() < 0.1 && (line[0][1].x - b.x).abs() < 0.1);
        let area = c.area(&[place(-16.9, 179.9), place(-16.9, -179.9), place(-17.1, -179.9), place(-17.1, 179.9)]);
        let width = area.iter().map(|p| p.x).fold(f32::MIN, f32::max) - area.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        assert!((width - (b.x - a.x)).abs() < 0.5, "not round the globe: {width}");
    }

    #[test]
    fn only_what_the_window_shows_is_drawn() {
        let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), 14.0);
        // A continent round the window fills it and no more.
        let land = c.area(&[place(0.0, -60.0), place(0.0, 20.0), place(-60.0, 20.0), place(-60.0, -60.0)]);
        assert_eq!(land.len(), 4);
        assert!(land.iter().all(|p| c.shows(*p, 8.5)));
        assert!(c.area(&[place(10.0, 10.0), place(11.0, 10.0), place(11.0, 11.0)]).is_empty());
        // A road through it, out of it and back in is two lines.
        let (m, out) = (c.centre(), c.to_place(pt(400.0, -4000.0)));
        let road = c.line(&[c.to_place(pt(100.0, 300.0)), out, c.to_place(pt(700.0, 300.0))]);
        assert_eq!(road.len(), 2);
        assert_eq!(c.line(&[m, c.to_place(pt(500.0, 300.0)), c.to_place(pt(600.0, 200.0))])[0].len(), 3, "a line inside stays one");
        assert!(c.line(&[out, out.along(90.0, 10.0)]).is_empty());
    }

    #[test]
    fn the_scale_bar_is_round_and_true() {
        for level in 1..19 {
            let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), f64::from(level));
            let bar = c.scale_bar(120.0);
            assert!(bar.points > 45.0 && bar.points <= 120.0, "{level}: {bar:?}");
            assert!(["1", "2", "5"].iter().any(|d| bar.label.trim_start_matches(['0', '.']).starts_with(d)), "{bar:?}");
        }
        let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), 14.0);
        let bar = c.scale_bar(120.0);
        let (a, b) = (c.to_place(pt(400.0, 300.0)), c.to_place(pt(400.0 + bar.points, 300.0)));
        let metres: f64 = if let Some(km) = bar.label.strip_suffix(" km") { km.parse::<f64>().unwrap() * 1000.0 } else { bar.label.trim_end_matches(" m").parse().unwrap() };
        assert!((a.metres_to(b) / metres - 1.0).abs() < 0.005, "{} is {}", bar.label, a.metres_to(b));
    }

    #[test]
    fn the_grid_has_a_few_lines_at_every_level_and_reads_round_numbers() {
        for level in 1..19 {
            let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), f64::from(level));
            let (m, p): (Vec<_>, Vec<_>) = c.grid().into_iter().partition(|l| l.meridian);
            assert!((3..=9).contains(&m.len()) && (1..=9).contains(&p.len()), "{level}: {} by {}", m.len(), p.len());
        }
        let c = Camera::new((800.0, 600.0), place(0.0, 179.9), 9.0);
        let read: Vec<String> = c.grid().into_iter().filter(|l| l.meridian).map(|l| l.label).collect();
        assert!(read.iter().any(|l| l.ends_with('E')) && read.iter().any(|l| l.ends_with('W')), "{read:?}");
        assert!(c.grid().iter().any(|l| !l.meridian && l.label == "0.0°"), "the equator has no side");
    }

    #[test]
    fn tiles_cover_the_window_and_stop_at_the_deepest_level() {
        let c = Camera::new((800.0, 600.0), place(-32.0, -20.0), 12.0);
        let tiles = c.tiles(256.0, 15);
        assert!(tiles.iter().all(|(t, _)| t.z == 13), "two 256 point tiles across a level's 512");
        for p in [pt(0.0, 0.0), pt(799.0, 0.0), pt(0.0, 599.0), pt(799.0, 599.0), pt(400.0, 300.0)] {
            assert_eq!(tiles.iter().filter(|(_, r)| r.contains(p)).count(), 1, "{p:?}");
        }
        // The usual formula for a tile's number gives the same one.
        let (t, r) = tiles[0];
        let p = c.to_place(pt(r.x + 1.0, r.y + 1.0));
        assert_eq!(f64::from(t.x), ((p.lon() + 180.0) / 360.0 * 8192.0).floor());
        let c = Camera::new((800.0, 600.0), place(-32.0, 179.99), 18.0);
        let tiles = c.tiles(256.0, 14);
        assert!(tiles.iter().all(|(t, r)| t.z == 14 && r.w > 4000.0));
        let c = Camera::new((800.0, 600.0), place(0.0, 180.0), 4.0);
        assert!(c.tiles(512.0, 14).iter().any(|(t, _)| t.x == 0) && c.tiles(512.0, 14).iter().any(|(t, _)| t.x == 15), "both sides of the date line");
    }
}
