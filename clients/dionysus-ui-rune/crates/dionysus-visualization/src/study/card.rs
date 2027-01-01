//! What the study's figures are built from: the [`Sheet`] they are drawn on, the card's frame, and
//! the design's pieces (#237): inked lines and shapes, labels on a baseline, valves, pictograms,
//! axes, curves, marks. The four modules that draw the concepts only call these.
//!
//! A card's picture has its origin under the header. It is [`CARD_W`] wide and about 175 high.

use std::collections::BTreeMap;

use super::draw::{auto, firm};
use super::*;
use crate::architecture::{Align, Block, Head, Outline, Reach, Role, Source, Swatch, Tone, Wire, close_w, finish, r, run, text_w, wrap};
use crate::decorate::{Decoration, Icon, Rgba, TypeIcon, VectorPart};
use crate::hierarchy::fmt_value;
use crate::ink::{Fill, Hue, Ink, smooth};
use crate::kit::{block, line, valve};
use crate::{Point, Rect, pt};

pub(super) const GAP: f32 = 12.0;
/// The size of ordinary text on a sheet.
pub(super) const TEXT: f32 = 10.5;
/// A card's picture and rule.
pub(super) const CARD_W: f32 = 340.0;
/// From a card's rule down to its picture.
pub(super) const HEAD: f32 = 56.0;
/// A sheet of two cards in a row.
pub(super) const SHEET_W: f32 = 765.0;
/// Names and words in a card's picture.
pub(super) const NAME: f32 = 13.0;
/// Its axis labels, captions and other weaker words.
pub(super) const SMALL: f32 = 12.4;

pub(super) type Words = (String, bool, Tone);

/// A figure being drawn: blocks and lines added one by one, from `y` down where text flows.
pub(super) struct Sheet {
    pub w: f32,
    pub y: f32,
    n: usize,
    pub blocks: Vec<Block>,
    pub wires: Vec<Wire>,
    pub legend: Vec<(Swatch, String)>,
    pub notes: Vec<String>,
    pub reach: BTreeMap<String, Reach>,
    pub ink: BTreeMap<String, Ink>,
    pub types: Vec<TypeIcon>,
    pub decorations: Vec<Decoration>,
    /// What is said beside the drawing.
    pub details: Vec<(Tone, String)>,
}

/// `words` wrapped in a block `w` wide at (x, y), as high as they need.
#[allow(clippy::too_many_arguments)] // one call per paragraph; a struct would only rename them
pub(super) fn wrapped(id: String, source: Source, x: f32, y: f32, w: f32, words: &[Words], size: f32, name: String) -> Block {
    let h = (size * 1.45).ceil();
    let mut runs = Vec::new();
    for (t, bold, tone) in words {
        for l in wrap(t, (w / text_w("x", size, *bold)).floor().max(8.0) as usize) {
            runs.push(run(r(x, y + runs.len() as f32 * h, w, h), l, size, *bold, Align::Start, *tone));
        }
    }
    let at = r(x, y, w, runs.len() as f32 * h);
    Block { runs, source, ..block(id, Role::Band, Outline::Text, at, name) }
}

impl Sheet {
    pub fn new(f: &Focus) -> Sheet {
        Sheet { w: f.width.max(320.0), y: 0.0, n: 0, blocks: Vec::new(), wires: Vec::new(), legend: Vec::new(), notes: Vec::new(), reach: BTreeMap::new(), ink: BTreeMap::new(), types: Vec::new(), decorations: Vec::new(), details: Vec::new() }
    }

    pub fn narrow(&self) -> bool {
        self.w < NARROW
    }

    pub fn explain(&mut self, s: Swatch, words: &str) {
        if !self.legend.iter().any(|(_, w)| w == words) {
            self.legend.push((s, words.to_owned()));
        }
    }

    /// Words that explain the drawing, beside it.
    pub fn tell(&mut self, words: &str, tone: Tone) {
        self.details.push((tone, words.to_owned()));
    }

    pub fn para(&mut self, words: &str, size: f32, bold: bool, tone: Tone) {
        self.n += 1;
        let b = wrapped(format!("text/{}", self.n), Source::ViewOnly, 0.0, self.y, self.w, &[(words.to_owned(), bold, tone)], size, words.to_owned());
        self.y += b.rect.h + 4.0;
        self.blocks.push(b);
    }

    /// One line of text that stands for `source`.
    pub fn row(&mut self, id: String, source: Source, x: f32, words: String, bold: bool) {
        let b = wrapped(id, source, x, self.y, self.w - x, &[(words.clone(), bold, Tone::Strong)], TEXT, words);
        self.y += b.rect.h + 4.0;
        self.blocks.push(b);
    }

    /// Another layout's blocks and wires, moved by (dx, dy), with `prefix` before their ids.
    pub fn put(&mut self, f: Figure, dx: f32, dy: f32, prefix: &str) {
        let shift = |p: &mut Point| (p.x, p.y) = (p.x + dx, p.y + dy);
        let moved = |a: &mut Rect| (a.x, a.y) = (a.x + dx, a.y + dy);
        let known = self.types.len();
        self.types.extend(f.types);
        self.ink.extend(f.ink.into_iter().map(|(id, i)| (format!("{prefix}{id}"), i)));
        self.reach.extend(f.reach.into_iter().map(|(id, t)| (format!("{prefix}{id}"), t)));
        for mut d in f.decorations {
            moved(&mut d.rect);
            self.decorations.push(Decoration { block: format!("{prefix}{}", d.block), kind: known + d.kind, rect: d.rect });
        }
        for mut b in f.blocks {
            moved(&mut b.rect);
            b.runs.iter_mut().for_each(|t| moved(&mut t.rect));
            if let Outline::Polygon(p) = &mut b.shape {
                p.iter_mut().for_each(shift);
            }
            b.id = format!("{prefix}{}", b.id);
            self.blocks.push(b);
        }
        for mut w in f.wires {
            w.points.iter_mut().for_each(shift);
            if let Some(l) = &mut w.label {
                moved(&mut l.rect);
            }
            w.id = format!("{prefix}{}", w.id);
            self.wires.push(w);
        }
        for (s, w) in f.legend {
            self.explain(s, &w);
        }
        self.notes.extend(f.notes);
    }

    /// `f` under what is there, its left edge at `x`.
    pub fn under(&mut self, f: Figure, x: f32) {
        let b = f.bounds;
        self.put(f, x - b.x, self.y - b.y, "");
        self.y += b.h + GAP;
    }

    /// What the marks used mean, beside the drawing: a view's own legend would float over it.
    pub fn tell_marks(&mut self) {
        for (_, words) in std::mem::take(&mut self.legend) {
            self.tell(&format!("Marks: {words}"), Tone::Weak);
        }
    }

    pub fn done(self, n: Notation, title: &str) -> Figure {
        let mut f = finish(n, title, self.blocks, self.wires, Vec::new());
        (f.notes, f.reach, f.ink, f.types, f.decorations, f.details) = (self.notes, self.reach, self.ink, self.types, self.decorations, self.details);
        f
    }
}

/// The size, at most `size`, at which `words` take about `room`.
pub(super) fn fit(words: &str, size: f32, room: f32) -> f32 {
    (size * (room / close_w(words, size, false).max(1.0)).min(1.0)).max(7.0)
}

/// `words` with the placeholders of [`Treatment::title`] filled in for the focus. `names` has the
/// short names of scenarios.
pub(super) fn filled(words: &str, s: &Study, names: &Card, f: &Focus) -> String {
    let scenario = s.scenario(&f.scenario).map_or("no scenario", |x| names.name(&x.id, &x.name));
    words.replace("{scenario}", scenario).replace("{time}", &format!("{} {}", capital(&s.clock.unit), fmt_value(f.at)))
}

/// A quadratic curve from `a` to `b` that `c` pulls.
pub(super) fn bend(a: Point, c: Point, b: Point) -> Vec<Point> {
    (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let (p, q, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            pt(p * a.x + q * c.x + w * b.x, p * a.y + q * c.y + w * b.y)
        })
        .collect()
}

/// A value, or that it is unknown, with its evidence, source and range.
pub(super) fn known(v: &Value, unit: &str) -> String {
    let range = v.range.map_or(String::new(), |(a, b)| format!(", range {} to {}", auto(a, ""), auto(b, unit)));
    format!("{} ({}: {}{range})", v.amount.map_or("unknown".into(), |x| auto(x, unit)), v.evidence.word(), v.source)
}

/// `words` with a capital first letter.
pub(super) fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// How look `i` (0 to 3) is drawn: its hue, its dash, and the outline of its marks. The dash and
/// the outline tell looks apart without the hue.
pub(super) fn look(i: usize) -> (Hue, Option<(f32, f32)>, Outline) {
    match i % 4 {
        0 => (Hue::Blue, None, Outline::Ellipse),
        1 => (Hue::Orange, Some((6.0, 5.0)), Outline::Box),
        2 => (Hue::Green, Some((10.0, 4.0)), Outline::Diamond),
        _ => (Hue::Muted, Some((1.0, 5.0)), Outline::Pill),
    }
}

/// A plot's area and the values at its edges.
pub(super) struct Plane {
    /// Before the ids of what is drawn on it, so two planes can share a card.
    pub id: &'static str,
    pub area: Rect,
    pub x: (f64, f64),
    pub y: (f64, f64),
}

impl Plane {
    pub fn at(&self, x: f64, y: f64) -> Point {
        let share = |v: f64, (a, b): (f64, f64)| ((v - a) / (b - a)) as f32;
        pt(self.area.x + share(x, self.x) * self.area.w, self.area.y + self.area.h - share(y, self.y) * self.area.h)
    }
}

/// An axis's labels and its ends for `values` ([`Axis::ticks`]).
pub(super) fn scale(a: &Axis, values: impl Iterator<Item = f64>) -> (Vec<f64>, (f64, f64)) {
    let (lo, hi) = values.chain(a.ticks.iter().flatten().copied()).fold((0.0f64, 0.0f64), |(x, y), v| (x.min(v), y.max(v)));
    let hi = if hi > lo { hi } else { lo + 1.0 };
    match &a.ticks {
        Some(t) => (t.clone(), (lo, hi)),
        None => {
            let step = crate::charts::nice(hi - lo).0;
            let (from, to) = ((lo / step).floor() as i64, (hi / step).ceil() as i64);
            ((from..=to).map(|i| i as f64 * step).collect(), (from as f64 * step, to as f64 * step))
        }
    }
}

/// The parts of a pictogram's stencil on a square grid: dark parts take the hue, white ones the
/// ground ([`Ink`]).
fn stencil(p: Picture) -> (f32, Vec<VectorPart>) {
    let (dark, white) = (Rgba(0, 0, 0, 255), Rgba(255, 255, 255, 255));
    let part = |d: &str, fill: Option<Rgba>, stroke: Option<(Rgba, f32)>| VectorPart { d: d.into(), fill, stroke, dashed: false };
    let sheet = |lines: &str| vec![part("M7 3H22L29 10V33H7Z", Some(white), Some((dark, 1.45))), part(&format!("M22 3V10H29M12 15H23M12 20H19{lines}"), None, Some((dark, 1.2)))];
    match p {
        Picture::Person => (20.0, vec![part("M6.3 4A3.7 3.7 0 1 0 13.7 4A3.7 3.7 0 1 0 6.3 4Z", Some(dark), None), part("M4 17V14Q4 8 10 8T16 14V17Z", Some(dark), None)]),
        Picture::Document => (36.0, sheet("M12 25H22")),
        Picture::Done => {
            let mut v = sheet("");
            v.extend([part("M19 28A8 8 0 1 0 35 28A8 8 0 1 0 19 28Z", Some(dark), None), part("M23 28L26 31L31 25", None, Some((white, 1.8)))]);
            (36.0, v)
        }
        Picture::Check => (20.0, vec![part("M0 10A10 10 0 1 0 20 10A10 10 0 1 0 0 10Z", Some(dark), None), part("M5 10L9 14L16 5", None, Some((white, 2.0)))]),
        Picture::Range => (22.0, vec![part("M1 11H21M1 5V17M21 5V17", None, Some((dark, 2.0))), part("M4.3 11A3.7 3.7 0 1 0 11.7 11A3.7 3.7 0 1 0 4.3 11Z", Some(dark), None)]),
        Picture::Unknown => (20.0, Vec::new()),
    }
}

/// The pieces of the design. Each returns what it added, to set its source, dash or depth on.
impl Sheet {
    /// A shape painted with `ink`.
    pub fn shape(&mut self, id: impl Into<String>, role: Role, outline: Outline, at: Rect, name: impl Into<String>, ink: Ink) -> &mut Block {
        let id = id.into();
        self.ink.insert(id.clone(), ink);
        self.blocks.push(block(id, role, outline, at, name));
        self.blocks.last_mut().expect("just pushed")
    }

    /// A line painted with `ink`; its arrowhead is an open chevron.
    pub fn stroke(&mut self, id: impl Into<String>, points: Vec<Point>, head: Head, name: impl Into<String>, ink: Ink) -> &mut Wire {
        let id = id.into();
        self.ink.insert(id.clone(), ink);
        self.wires.push(line(id, points, head, name));
        self.wires.last_mut().expect("just pushed")
    }

    /// One line of words whose baseline is at `y`, starting, centred or ending at `x`. Over a
    /// plot's lines, make it a [`Role::Mark`].
    pub fn label(&mut self, id: impl Into<String>, (x, y): (f32, f32), align: Align, words: &str, size: f32, tone: Tone) -> &mut Block {
        // Both renderers put the baseline 0.35 of the size under the middle.
        let (w, h) = ((close_w(words, size, true) + 1.0).ceil(), (size * 1.2).ceil());
        let left = match align {
            Align::Start => x,
            Align::Middle => x - w / 2.0,
            Align::End => x - w,
        };
        let at = r(left, y - size * 0.35 - h / 2.0, w, h);
        self.blocks.push(Block { runs: vec![run(at, words, size, false, align, tone)], ..block(id, Role::Band, Outline::Text, at, words) });
        self.blocks.last_mut().expect("just pushed")
    }

    /// `picture` centred at `c` in `hue`, standing for `source`.
    pub fn picture(&mut self, id: impl Into<String>, source: Source, picture: Picture, c: Point, hue: Hue, name: impl Into<String>) {
        let id = id.into();
        let (size, parts) = stencil(picture);
        let at = r(c.x - size / 2.0, c.y - size / 2.0, size, size);
        if picture == Picture::Unknown {
            let b = self.shape(id, Role::Node, Outline::Ellipse, at, name, Ink::new(hue, 1.5).fill(Fill::Paper));
            (b.source, b.runs) = (source, vec![run(at, "?", 15.0, false, Align::Middle, Tone::Strong)]);
            return;
        }
        let kind = format!("picture/{picture:?}");
        let kind = self.types.iter().position(|t| t.kind == kind).unwrap_or_else(|| {
            self.types.push(TypeIcon { kind, name: format!("{picture:?}"), icon: Icon::Vector { size, parts } });
            self.types.len() - 1
        });
        self.decorations.push(Decoration { block: id.clone(), kind, rect: at });
        self.shape(id, Role::Node, Outline::Text, at, name, Ink::new(hue, 0.0)).source = source;
    }

    /// `n` of `picture` in a row `pitch` apart around `c`: one block, so they are selected as the one
    /// thing they stand for.
    #[allow(clippy::too_many_arguments)] // one call per element; a struct would only rename them
    pub fn pictures(&mut self, id: &str, source: Source, picture: Picture, n: usize, c: Point, pitch: f32, hue: Hue, name: String) {
        let half = (n as f32 - 1.0) / 2.0 * pitch;
        let known = self.decorations.len();
        self.picture(id, source, picture, pt(c.x - half, c.y), hue, name);
        // A question mark is no icon: one is enough.
        if let Some(first) = self.decorations.get(known).cloned() {
            self.decorations.extend((1..n).map(|i| Decoration { rect: r(first.rect.x + i as f32 * pitch, first.rect.y, first.rect.w, first.rect.h), ..first.clone() }));
            self.blocks.last_mut().expect("just pushed").rect.w += 2.0 * half;
        }
    }

    /// A flow's valve centred at `c`, `size` large.
    pub fn valve(&mut self, id: &str, c: Point, size: (f32, f32), name: &str) {
        let at = r(c.x - size.0 / 2.0, c.y - size.1 / 2.0, size.0, size.1);
        self.shape(id, Role::Node, valve(at, 0.0), at, format!("Flow {name}"), Ink::new(Hue::Ink, 1.6).fill(Fill::Paper)).source = Source::Element(id.to_owned());
    }

    /// A mark of look `i` centred at `c`, `size` wide: hollow for a threshold, a start, or a value
    /// that somebody chose.
    pub fn mark(&mut self, id: impl Into<String>, i: usize, c: Point, size: f32, hollow: bool, name: impl Into<String>) -> &mut Block {
        let (hue, _, outline) = look(i);
        let ink = if hollow { Ink::new(hue, 2.0).fill(Fill::Paper) } else { Ink::new(hue, 0.0).fill(Fill::Solid) };
        self.shape(id, Role::Mark, outline, r(c.x - size / 2.0, c.y - size / 2.0, size, size), name, ink.radius(1.0))
    }

    /// The two axis lines of a plane, `over` points higher than its area.
    pub fn axes(&mut self, p: &Plane, over: f32) {
        let (a, bottom) = (p.area, p.area.y + p.area.h);
        self.stroke(format!("{}axes", p.id), vec![pt(a.x, a.y - over), pt(a.x, bottom), pt(a.x + a.w, bottom)], Head::None, "Axes", Ink::new(Hue::Grey, 1.2));
    }

    /// Labels under the horizontal axis.
    pub fn x_ticks(&mut self, p: &Plane, ticks: &[f64], unit: &str) {
        for (i, v) in ticks.iter().enumerate() {
            let words = tick(*v, unit);
            self.label(format!("{}xtick-{i}", p.id), (p.at(*v, p.y.0).x, p.area.y + p.area.h + 16.0), Align::Middle, &words, SMALL, Tone::Weak);
        }
    }

    /// A faint line up from each of the horizontal axis's labels, `over` points short of its foot.
    pub fn x_grid(&mut self, p: &Plane, ticks: &[f64], unit: &str, over: f32) {
        for (i, v) in ticks.iter().enumerate() {
            let x = p.at(*v, p.y.0).x;
            self.stroke(format!("{}grid-{i}", p.id), vec![pt(x, p.area.y), pt(x, p.area.y + p.area.h - over)], Head::None, tick(*v, unit), Ink::new(Hue::Rule, 1.0));
        }
    }

    /// Labels left of the vertical axis, each with a faint line across, except at the axis itself.
    pub fn y_ticks(&mut self, p: &Plane, ticks: &[f64], unit: &str) {
        for (i, v) in ticks.iter().enumerate() {
            let (words, y) = (tick(*v, unit), p.at(p.x.0, *v).y);
            self.label(format!("{}ytick-{i}", p.id), (p.area.x - 5.0, y + 4.0), Align::End, &words, SMALL, Tone::Weak);
            if y < p.area.y + p.area.h - 0.5 {
                self.stroke(format!("{}grid-{i}", p.id), vec![pt(p.area.x, y), pt(p.area.x + p.area.w, y)], Head::None, words, Ink::new(Hue::Rule, 1.0));
            }
        }
    }

    /// The shaded zones of a plane, `over` points higher than its area, with `percent` of their hue.
    pub fn zones(&mut self, p: &Plane, zones: &[Zone], over: f32, percent: u8) {
        for (i, z) in zones.iter().enumerate() {
            let (a, b) = match z.along {
                Along::X => (pt(p.at(z.from, p.y.0).x, p.area.y - over), p.at(z.to, p.y.0)),
                Along::Y => (p.at(p.x.0, z.to), p.at(p.x.1, z.from)),
            };
            let hue = z.look.map_or(Hue::Grey, |l| look(l).0);
            self.shape(format!("{}zone-{i}", p.id), Role::Scope, Outline::Box, r(a.x, a.y, b.x - a.x, b.y - a.y), format!("{}: from {} to {}", z.name, fmt_value(z.from), fmt_value(z.to)), Ink::new(hue, 0.0).fill(Fill::Tint(percent)));
        }
    }

    /// A curve in look `i`, `width` wide. A hypothesis is drawn `soft`, as a smooth curve; any
    /// other is joined straight, and a sampled one shows its points.
    pub fn curve(&mut self, p: &Plane, c: &Curve, i: usize, width: f32, soft: bool) -> &mut Wire {
        let points: Vec<Point> = c.points.iter().map(|q| p.at(q.0, q.1)).collect();
        if c.form == Form::Sampled && !soft {
            for (k, (at, q)) in points.iter().zip(&c.points).enumerate() {
                self.mark(format!("{}{}-at-{k}", p.id, c.id), i, *at, 6.0, !firm(c.evidence), format!("{}: {}, {}", c.name, fmt_value(q.0), fmt_value(q.1)));
            }
        }
        let (hue, dash, _) = look(i);
        let head = if c.directed { Head::Arrow } else { Head::None };
        self.stroke(format!("{}{}", p.id, c.id), if soft { smooth(&points) } else { points }, head, c.name.clone(), Ink { dash, ..Ink::new(hue, width) })
    }

    /// The card's words on a plane.
    pub fn plane_words(&mut self, p: &Plane, words: &[Note]) {
        for (i, w) in words.iter().enumerate() {
            let c = p.at(w.x, w.y);
            self.label(format!("{}note-{i}", p.id), (c.x, c.y + NAME * 0.35), Align::Middle, &w.words, NAME, Tone::Strong).role = Role::Mark;
        }
    }

    /// What the curves of a card are, beside it: axes with units, how each is known, zones, marks.
    pub fn tell_curves(&mut self, c: &Curves, card: &Card) {
        let unit = |a: &Axis| if a.unit.is_empty() { String::new() } else { format!(", in {}", a.unit) };
        self.tell(&format!("Horizontal axis: {}{}. Vertical axis: {}{}.", c.x, unit(&card.x), c.y, unit(&card.y)), Tone::Strong);
        for k in &c.curves {
            let how = match &k.form {
                Form::Sampled => format!("{} sampled points; the line only joins them", k.points.len()),
                Form::Equation(e) => format!("the equation {e}"),
            };
            let along = if k.directed { ", read along the arrow" } else { "" };
            self.tell(&format!("{}: {how} ({}){along}", k.name, k.evidence.word()), Tone::Strong);
        }
        for z in &card.zones {
            self.tell(&format!("Shaded: {}, {} to {}.", z.name, auto(z.from, ""), auto(z.to, "")), Tone::Strong);
        }
        for (name, at) in &c.marks {
            self.tell(&format!("Marked at {}: {name}.", auto(*at, "")), Tone::Strong);
        }
        if let Some((name, from, to)) = &c.span {
            let at = |i: usize| c.curves.get(i).and_then(|k| k.points.iter().find(|p| (p.0 - to).abs() < 1e-9)).map(|p| p.1);
            let rest = match (at(0), at(1)) {
                (Some(a), Some(b)) => format!("At its end {} and {} differ by {} (derived).", c.curves[0].name, c.curves[1].name, auto((a - b).abs(), "")),
                _ => "The difference at its end is unknown: a curve has no point there.".into(),
            };
            self.tell(&format!("{name}, {} to {}. {rest}", auto(*from, ""), auto(*to, "")), Tone::Strong);
        }
    }

    /// The finished card: the picture with its rule, number, title, standing and, with `credit`,
    /// the line at its foot.
    pub fn close(mut self, s: &Study, t: &Treatment, f: &Focus, n: Notation, title: &str, credit: bool) -> Figure {
        self.tell_marks();
        self.stroke("card/rule", vec![pt(0.0, -HEAD), pt(self.w, -HEAD)], Head::None, "Top of the card", Ink::new(Hue::Rule, 1.0));
        let number = format!("{:02}", t.concept.number());
        self.label("card/number", (0.0, 24.0 - HEAD), Align::Start, &number, 14.0, Tone::Strong);
        self.ink.insert("card/number".into(), Ink::new(Hue::Blue, 0.0));
        self.label("card/title", (30.0, 24.0 - HEAD), Align::Start, t.concept.name(), 16.0, Tone::Strong).runs[0].bold = true;
        // A hypothesis says so whatever the host calls it.
        let basis = if t.standing == Standing::Hypothesis || t.card.basis.is_empty() { t.standing.short() } else { &t.card.basis };
        let under = if t.title.is_empty() { basis.to_owned() } else { format!("{basis} · {}", filled(&t.title, s, &t.card, f)) };
        let room = self.w;
        let b = self.label("card/standing", (0.0, 45.0 - HEAD), Align::Start, &under, fit(&under, 12.5, room), Tone::Weak);
        // A label's box is as wide as bold words; these are not bold.
        (b.rect.w, b.runs[0].rect.w) = (b.rect.w.min(room), b.rect.w.min(room));
        let foot = (271.0 - 14.0 - HEAD).max(self.y + 24.0);
        if credit {
            let words = match [&t.card.credit, &s.credit].into_iter().find(|c| !c.is_empty()) {
                Some(c) => filled(c, s, &t.card, f),
                None => format!("{} / {}", s.model.title, s.caution),
            };
            let b = self.label("card/credit", (0.0, foot), Align::Start, &words, fit(&words, 11.5, room), Tone::Weak);
            (b.rect.w, b.runs[0].rect.w) = (b.rect.w.min(room), b.rect.w.min(room));
        }
        let w = self.w;
        let mut f = self.done(n, title);
        f.bounds = if credit { r(-20.0, -HEAD - 14.0, w + 40.0, foot + 14.0 + HEAD + 14.0) } else { r(0.0, -HEAD, w, foot + HEAD - 2.0) };
        f
    }
}

/// An axis label; 0 needs no unit.
fn tick(v: f64, unit: &str) -> String {
    if v == 0.0 { "0".into() } else { auto(v, unit) }
}
