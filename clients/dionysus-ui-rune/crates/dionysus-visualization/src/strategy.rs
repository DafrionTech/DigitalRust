//! Strategy and spatial: quadrant, Wardley map, exploded axonometric, axonometric plan (#129–#132).
//!
//! Strategy and spatial diagrams, drawn as ArchitectureCanvas [`Figure`]s: quadrant (#129) and
//! Wardley map (#130) on ChartView's axes, and the two IsoView (#80) drawings, exploded
//! axonometric (#131) and axonometric plan (#132), in a 2:1 dimetric projection whose faces
//! are shaded by the side they face (top light, left mid, right dark), the same for every part.

use std::collections::BTreeSet;

use crate::architecture::{Align, Block, Figure, Head, Notation, Outline, Role, Swatch, Tone, Wire, budget, finish, r, run, text_w, upper};
use crate::kit::{block, centred, line, ln, measure, titled};
use crate::{Point, Rect, pt};

#[allow(clippy::too_many_arguments)] // one call per label; a struct would only rename them
fn text(id: impl Into<String>, role: Role, at: Rect, t: &str, size: f32, bold: bool, align: Align, tone: Tone, name: impl Into<String>) -> Block {
    Block { runs: vec![run(at, t, size, bold, align, tone)], ..block(id, role, Outline::Text, at, name) }
}

fn in_unit(v: f64) -> bool {
    (0.0..=1.0).contains(&v)
}

/// Moves `at` down in 16-point steps until it meets none of `taken`.
fn clear(mut at: Rect, taken: &[Rect]) -> Rect {
    for _ in 0..40 {
        if !taken.iter().any(|t| at.x < t.x + t.w && t.x < at.x + at.w && at.y < t.y + t.h && t.y < at.y + at.h) {
            break;
        }
        at.y += 16.0;
    }
    at
}

// ---- Quadrant (#129) ----

/// One item of a [`Quadrant`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// What it is called.
    pub label: String,
    /// 0 at the low end of the horizontal axis, 1 at the high end.
    pub x: f64,
    /// 0 at the low end of the vertical axis, 1 at the high end.
    pub y: f64,
    /// The item that matters: in the accent.
    pub focal: bool,
    /// The model element the item shows: its dot's source reference.
    pub element: Option<String>,
}

/// Items on two axes, for [`quadrant`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quadrant {
    /// The figure's title.
    pub title: String,
    /// (name, low end, high end).
    pub x_axis: (String, String, String),
    /// (name, low end, high end); the low end is at the bottom.
    pub y_axis: (String, String, String),
    /// Top left, top right, bottom left, bottom right.
    pub quadrants: [String; 4],
    /// The items; a later label moves down to clear an earlier one.
    pub items: Vec<Item>,
}

pub(crate) const Q: f32 = 480.0;

/// Four named quadrants split at the middle of two axes, each item a dot at its position with
/// its name beside it (moved down instead of covering another). Refused for a position
/// outside 0..1.
pub fn quadrant(q: &Quadrant) -> Result<Figure, String> {
    if let Some(i) = q.items.iter().find(|i| !in_unit(i.x) || !in_unit(i.y)) {
        return Err(format!("{} is outside the 0 to 1 square", i.label));
    }
    let h = Q / 2.0;
    let mut blocks = Vec::new();
    for (k, name) in q.quadrants.iter().enumerate() {
        let at = r((k % 2) as f32 * h, (k / 2) as f32 * h, h, h);
        let t = upper(name);
        let tw = text_w(&t, 9.5, true) + 4.0;
        let x = if k % 2 == 0 { at.x + 10.0 } else { at.x + at.w - 10.0 - tw };
        let y = if k < 2 { at.y + 8.0 } else { at.y + at.h - 24.0 };
        let where_ = ["top left", "top right", "bottom left", "bottom right"][k];
        blocks.push(Block { runs: vec![run(r(x, y, tw, 16.0), t, 9.5, true, if k % 2 == 0 { Align::Start } else { Align::End }, Tone::Weak)], depth: [1, 2, 2, 1][k], ..block(format!("quadrant-{k}"), Role::Scope, Outline::Box, at, format!("Quadrant {name}, {where_}")) });
    }
    let mut wires = vec![
        line("x-axis", vec![pt(0.0, Q + 12.0), pt(Q, Q + 12.0)], Head::Arrow, format!("{}: from {} to {}", q.x_axis.0, q.x_axis.1, q.x_axis.2)),
        line("y-axis", vec![pt(-12.0, Q), pt(-12.0, 0.0)], Head::Arrow, format!("{}: from {} to {}", q.y_axis.0, q.y_axis.1, q.y_axis.2)),
    ];
    let w = |t: &str, b: bool| text_w(t, 9.5, b) + 4.0;
    blocks.push(text("x-low", Role::Band, r(0.0, Q + 18.0, w(&q.x_axis.1, false), 16.0), &q.x_axis.1, 9.5, false, Align::Start, Tone::Weak, format!("{} low: {}", q.x_axis.0, q.x_axis.1)));
    blocks.push(text("x-high", Role::Band, r(Q - w(&q.x_axis.2, false), Q + 18.0, w(&q.x_axis.2, false), 16.0), &q.x_axis.2, 9.5, false, Align::End, Tone::Weak, format!("{} high: {}", q.x_axis.0, q.x_axis.2)));
    let xn = upper(&q.x_axis.0);
    blocks.push(text("x-name", Role::Band, r(h - w(&xn, true) / 2.0, Q + 18.0, w(&xn, true), 16.0), &xn, 9.5, true, Align::Middle, Tone::Strong, format!("Across: {}", q.x_axis.0)));
    let yn = upper(&q.y_axis.0);
    for (id, t, y, b) in [("y-high", &q.y_axis.2, 0.0, false), ("y-name", &yn, h - 8.0, true), ("y-low", &q.y_axis.1, Q - 16.0, false)] {
        blocks.push(text(id, Role::Band, r(-20.0 - w(t, b), y, w(t, b), 16.0), t, 9.5, b, Align::End, if b { Tone::Strong } else { Tone::Weak }, format!("{}: {t}", if id == "y-name" { "Up" } else { id })));
    }
    let mut taken: Vec<Rect> = Vec::new();
    for (k, i) in q.items.iter().enumerate() {
        let c = pt(i.x as f32 * Q, (1.0 - i.y as f32) * Q);
        let quad = usize::from(i.x >= 0.5) + 2 * usize::from(i.y < 0.5);
        blocks.push(Block { source: crate::charts::element(i.element.as_ref()), depth: 1, accent: i.focal, ..block(format!("dot-{k}"), Role::Mark, Outline::Ellipse, r(c.x - 5.0, c.y - 5.0, 10.0, 10.0), format!("{}: {} {:.0} %, {} {:.0} %, in {}{}", i.label, q.x_axis.0, i.x * 100.0, q.y_axis.0, i.y * 100.0, q.quadrants[quad], if i.focal { ", focal" } else { "" })) });
        let tw = text_w(&i.label, 10.0, i.focal) + 4.0;
        let at = clear(r(if c.x + 10.0 + tw > Q { c.x - 10.0 - tw } else { c.x + 10.0 }, c.y - 8.0, tw, 16.0), &taken);
        taken.push(at);
        blocks.push(text(format!("label-{k}"), Role::Band, at, &i.label, 10.0, i.focal, Align::Start, Tone::Strong, format!("Label {}", i.label)));
    }
    wires.push(Wire { dashed: true, ..line("split-x", vec![pt(h, 0.0), pt(h, Q)], Head::None, "Middle of the horizontal axis") });
    wires.push(Wire { dashed: true, ..line("split-y", vec![pt(0.0, h), pt(Q, h)], Head::None, "Middle of the vertical axis") });
    let mut legend = vec![(Swatch::Mark(1), "an item at its two scores".to_owned())];
    if q.items.iter().any(|i| i.focal) {
        legend.push((Swatch::AccentBox, "the item that matters".into()));
    }
    let mut f = finish(Notation::Quadrant, &q.title, blocks, wires, legend);
    budget(&mut f.notes, "items", q.items.len(), 16, "show the ones that carry the decision");
    Ok(f)
}

// ---- Wardley map (#130) ----

/// One capability of a [`Wardley`] map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capability {
    /// Unique; [`Wardley::needs`] names it.
    pub id: String,
    /// What it is called.
    pub name: String,
    /// 1 at the top (visible to the user) to 0 (invisible).
    pub visibility: f64,
    /// 0 genesis to 1 commodity.
    pub evolution: f64,
    /// Where it is moving to, if it is.
    pub moving_to: Option<f64>,
    /// The capability that matters: in the accent.
    pub focal: bool,
}

/// A value chain by evolution, for [`wardley`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wardley {
    /// The figure's title.
    pub title: String,
    /// The capabilities, in any order.
    pub capabilities: Vec<Capability>,
    /// (needs, is needed): the higher needs the lower.
    pub needs: Vec<(String, String)>,
}

const STAGES: [&str; 4] = ["Genesis", "Custom built", "Product", "Commodity"];
const MAP_W: f32 = 760.0;
const MAP_H: f32 = 460.0;

/// The value chain top to bottom by visibility, across the four stages of evolution; each
/// capability a dot with its name, each need a line down to what it needs, and a dashed arrow
/// where a capability is moving. Refused for positions outside 0..1 or an unknown id.
pub fn wardley(m: &Wardley) -> Result<Figure, String> {
    let mut seen = BTreeSet::new();
    for c in &m.capabilities {
        if !seen.insert(&c.id) {
            return Err(format!("id {} used twice", c.id));
        }
        if !in_unit(c.visibility) || !in_unit(c.evolution) || c.moving_to.is_some_and(|t| !in_unit(t)) {
            return Err(format!("{} is placed outside 0 to 1", c.name));
        }
    }
    let at = |c: &Capability| pt(c.evolution as f32 * MAP_W, (1.0 - c.visibility as f32) * MAP_H);
    let find = |id: &str| m.capabilities.iter().find(|c| c.id == id);
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    for (k, s) in STAGES.iter().enumerate() {
        let x = k as f32 * MAP_W / 4.0;
        if k > 0 {
            wires.push(Wire { dashed: true, ..line(format!("stage-{k}"), vec![pt(x, 0.0), pt(x, MAP_H)], Head::None, format!("Start of {s}")) });
        }
        let tw = text_w(&upper(s), 9.0, true) + 4.0;
        blocks.push(text(format!("stage-{k}"), Role::Band, r(x + MAP_W / 8.0 - tw / 2.0, MAP_H + 18.0, tw, 16.0), &upper(s), 9.0, true, Align::Middle, Tone::Weak, format!("Stage {s}")));
    }
    wires.push(line("evolution", vec![pt(0.0, MAP_H + 10.0), pt(MAP_W, MAP_H + 10.0)], Head::Arrow, "Evolution, from genesis to commodity"));
    wires.push(line("value-chain", vec![pt(-12.0, MAP_H), pt(-12.0, 0.0)], Head::Arrow, "Value chain, from invisible to visible to the user"));
    for (id, t, y) in [("visible", "VISIBLE", 0.0), ("invisible", "INVISIBLE", MAP_H - 16.0)] {
        let tw = text_w(t, 9.0, true) + 4.0;
        blocks.push(text(id, Role::Band, r(-20.0 - tw, y, tw, 16.0), t, 9.0, true, Align::End, Tone::Weak, format!("{} to the user", upper_first(&t.to_lowercase()))));
    }
    for (a, b) in &m.needs {
        let (Some(x), Some(y)) = (find(a), find(b)) else { return Err(format!("{a} needs {b}, and one is not on the map")) };
        wires.push(Wire { source: crate::architecture::Source::Relationship(format!("{a}->{b}")), ..line(format!("{a}->{b}"), vec![at(x), at(y)], Head::None, format!("{} needs {}", x.name, y.name)) });
    }
    let mut taken: Vec<Rect> = Vec::new();
    let segments: Vec<(Point, Point)> = m.needs.iter().filter_map(|(a, b)| Some((at(find(a)?), at(find(b)?)))).chain(m.capabilities.iter().filter_map(|c| c.moving_to.map(|t| (at(c), pt(t as f32 * MAP_W, at(c).y)))))
        .chain((1..4).map(|k| (pt(k as f32 * MAP_W / 4.0, 0.0), pt(k as f32 * MAP_W / 4.0, MAP_H))))
        .collect();
    for c in &m.capabilities {
        let p = at(c);
        let stage = STAGES[((c.evolution * 4.0) as usize).min(3)];
        let moving = c.moving_to.map_or(String::new(), |t| format!(", moving to {}", STAGES[((t * 4.0) as usize).min(3)].to_lowercase()));
        blocks.push(Block { source: crate::architecture::Source::Element(c.id.clone()), depth: 3, accent: c.focal, ..block(c.id.clone(), Role::Mark, Outline::Ellipse, r(p.x - 6.0, p.y - 6.0, 12.0, 12.0), format!("{}, {} visible, {}{moving}{}", c.name, ["barely", "somewhat", "quite", "very"][((c.visibility * 4.0) as usize).min(3)], stage.to_lowercase(), if c.focal { ", focal" } else { "" })) });
        if let Some(t) = c.moving_to {
            let q = pt(t as f32 * MAP_W, p.y);
            wires.push(Wire { dashed: true, accent: c.focal, ..line(format!("{}-moves", c.id), vec![pt(p.x + 8.0, p.y), pt(q.x - 8.0, q.y)], Head::Arrow, format!("{} evolves", c.name)) });
            blocks.push(Block { depth: 3, dashed: true, ..block(format!("{}-future", c.id), Role::Mark, Outline::Ellipse, r(q.x - 6.0, q.y - 6.0, 12.0, 12.0), format!("{} once it has moved", c.name)) });
        }
        let tw = text_w(&c.name, 10.0, c.focal) + 4.0;
        // The first spot beside its dot that no line runs through and no label takes.
        let free = |a: &Rect| !segments.iter().any(|(s, e)| crate::kit::hits(*s, *e, a)) && !taken.iter().any(|t| a.x < t.x + t.w && t.x < a.x + a.w && a.y < t.y + t.h && t.y < a.y + a.h);
        let spots = [r(p.x + 9.0, p.y - 20.0, tw, 16.0), r(p.x + 9.0, p.y + 4.0, tw, 16.0), r(p.x - 9.0 - tw, p.y - 20.0, tw, 16.0), r(p.x - 9.0 - tw, p.y + 4.0, tw, 16.0)];
        let spot = spots.iter().copied().find(free).unwrap_or_else(|| clear(spots[0], &taken));
        taken.push(spot);
        // A mark, so it is painted over the lines that meet its dot.
        blocks.push(text(format!("{}-name", c.id), Role::Mark, spot, &c.name, 10.0, c.focal, Align::Start, Tone::Strong, format!("Label {}", c.name)));
    }
    let mut legend = vec![(Swatch::Line, "needs: the capability above depends on the one below".to_owned()), (Swatch::Dashed, "where a capability is moving".into())];
    if m.capabilities.iter().any(|c| c.focal) {
        legend.push((Swatch::AccentBox, "the capability that matters".into()));
    }
    let mut f = finish(Notation::Wardley, &m.title, blocks, wires, legend);
    budget(&mut f.notes, "capabilities", m.capabilities.len(), 16, "map one user need at a time");
    Ok(f)
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

// ---- IsoView: the projection ----

/// 2:1 dimetric: x to the right and down, y to the left and down, z up; one unit is `scale`.
fn iso(x: f32, y: f32, z: f32, scale: f32) -> Point {
    pt((x - y) * scale, (x + y) * scale * 0.5 - z * scale)
}

fn bounds(p: &[Point]) -> Rect {
    let (lo, hi) = p.iter().fold((pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN)), |(l, h), q| (pt(l.x.min(q.x), l.y.min(q.y)), pt(h.x.max(q.x), h.y.max(q.y))));
    r(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y)
}

/// A box's three visible faces: top, left (facing +y), right (facing +x); each a mark.
fn iso_box(id: &str, (x, y, z): (f32, f32, f32), (w, d, h): (f32, f32, f32), scale: f32, name: &str, accent: bool) -> Vec<Block> {
    let p = |a: f32, b: f32, c: f32| iso(x + a, y + b, z + c, scale);
    let top = vec![p(0.0, 0.0, h), p(w, 0.0, h), p(w, d, h), p(0.0, d, h)];
    let left = vec![p(0.0, d, h), p(w, d, h), p(w, d, 0.0), p(0.0, d, 0.0)];
    let right = vec![p(w, 0.0, h), p(w, d, h), p(w, d, 0.0), p(w, 0.0, 0.0)];
    [("top", top, 2), ("left", left, 0), ("right", right, 1)]
        .into_iter()
        .map(|(face, poly, depth)| Block { depth, accent: accent && face == "top", ..block(format!("{id}/{face}"), Role::Mark, Outline::Polygon(poly.clone()), bounds(&poly), format!("{name}, {face} face")) })
        .collect()
}

// ---- Exploded axonometric (#131) ----

/// One part of an [`Exploded`] assembly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// What it is called.
    pub name: String,
    /// A weaker line under the name; empty for none.
    pub note: String,
    /// Width, depth and height in model units.
    pub size: (f32, f32, f32),
    /// The part that matters: its top face in the accent.
    pub focal: bool,
}

/// The parts of an assembly, for [`exploded`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exploded {
    /// The figure's title.
    pub title: String,
    /// Top first, as assembled.
    pub parts: Vec<Part>,
    /// The least gap between two parts, in model units; wider where their drawings would overlap.
    pub gap: f32,
}

const ISO_SCALE: f32 = 26.0;

/// The parts of an assembly stacked on one vertical axis, pulled apart by a gap, each centred
/// on the axis and named at the right on a leader line.
pub fn exploded(e: &Exploded) -> Result<Figure, String> {
    if e.parts.is_empty() || e.parts.iter().any(|p| p.size.0 <= 0.0 || p.size.1 <= 0.0 || p.size.2 <= 0.0) {
        return Err("every part needs a positive size".into());
    }
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    // Elevations: the last part on the ground, each above it a gap higher.
    // The gap is at least what keeps a part's drawing clear of the one under it: in this
    // projection a top face reaches (w + d) / 4 above and below its middle.
    let mut z = 0.0;
    let mut elev = vec![0.0f32; e.parts.len()];
    for i in (0..e.parts.len()).rev() {
        elev[i] = z;
        let (w, d, h) = e.parts[i].size;
        z += h;
        if i > 0 {
            let (w2, d2, _) = e.parts[i - 1].size;
            z += e.gap.max((w + d) / 4.0 + (w2 + d2) / 4.0 + 0.4);
        }
    }
    let top = iso(0.0, 0.0, z, ISO_SCALE);
    wires.push(Wire { dashed: true, ..line("axis", vec![iso(0.0, 0.0, -0.5, ISO_SCALE), top], Head::None, "Assembly axis") });
    let right = e.parts.iter().map(|p| iso(p.size.0 / 2.0, -p.size.1 / 2.0, 0.0, ISO_SCALE).x).fold(0.0, f32::max) + 60.0;
    // Bottom first, so upper parts are painted over lower ones.
    let mut labels: Vec<Rect> = Vec::new();
    for (i, p) in e.parts.iter().enumerate().rev() {
        let (w, d, h) = p.size;
        blocks.extend(iso_box(&format!("part-{i}"), (-w / 2.0, -d / 2.0, elev[i]), (w, d, h), ISO_SCALE, &p.name, p.focal));
        let lines = titled(&p.name, 20, &p.note);
        let (tw, th) = measure(&lines);
        let anchor = iso(w / 2.0, -d / 2.0, elev[i] + h / 2.0, ISO_SCALE);
        let at = clear(r(right, anchor.y - th / 2.0 - 2.0, tw + 8.0, th + 4.0), &labels);
        labels.push(at);
        wires.push(line(format!("leader-{i}"), vec![anchor, pt(at.x, at.center().y)], Head::None, format!("Leader to {}", p.name)));
        blocks.push(Block { runs: centred(at, &lines).into_iter().map(|mut r| { r.align = Align::Start; r }).collect(), accent: false, ..block(format!("label-{i}"), Role::Node, Outline::Text, at, format!("Part {} of {} from the top, {}{}{}", i + 1, e.parts.len(), p.name, if p.note.is_empty() { String::new() } else { format!(", {}", p.note) }, if p.focal { ", focal" } else { "" })) });
    }
    let mut legend = vec![(Swatch::Mark(2), "top face; the sides are darker the further they turn from the light".to_owned()), (Swatch::Dashed, "the axis the parts were pulled apart along".into())];
    if e.parts.iter().any(|p| p.focal) {
        legend.push((Swatch::AccentBox, "the part that matters".into()));
    }
    let mut f = finish(Notation::Exploded, &e.title, blocks, wires, legend);
    budget(&mut f.notes, "parts", e.parts.len(), 7, "explode one sub-assembly at a time");
    Ok(f)
}

// ---- Axonometric plan (#132) ----

/// One room of a [`Plan`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    /// What it is called.
    pub name: String,
    /// The corner nearest the plate's origin, in metres.
    pub at: (f32, f32),
    /// Width and depth on the plan, in metres.
    pub size: (f32, f32),
    /// The room that matters: its floor in the accent.
    pub focal: bool,
}

/// Rooms on one plate, for [`plan`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The figure's title.
    pub title: String,
    /// The plate the rooms stand on, in metres.
    pub plate: (f32, f32),
    /// In any order; none may overlap another or leave the plate.
    pub rooms: Vec<Room>,
}

const PLAN_SCALE: f32 = 30.0;

/// Rooms as low blocks on one plate, seen from above at an angle and painted back to front,
/// each named on its floor with its area. Refused for a room off the plate or two rooms that
/// overlap.
pub fn plan(p: &Plan) -> Result<Figure, String> {
    for (i, a) in p.rooms.iter().enumerate() {
        if a.at.0 < 0.0 || a.at.1 < 0.0 || a.at.0 + a.size.0 > p.plate.0 || a.at.1 + a.size.1 > p.plate.1 {
            return Err(format!("{} is off the plate", a.name));
        }
        for b in &p.rooms[i + 1..] {
            if a.at.0 < b.at.0 + b.size.0 && b.at.0 < a.at.0 + a.size.0 && a.at.1 < b.at.1 + b.size.1 && b.at.1 < a.at.1 + a.size.1 {
                return Err(format!("{} and {} overlap", a.name, b.name));
            }
        }
    }
    let mut blocks = iso_box("plate", (0.0, 0.0, -0.3), (p.plate.0, p.plate.1, 0.3), PLAN_SCALE, "Plate", false);
    for b in &mut blocks {
        b.depth = 3;
        b.dashed = false;
    }
    let mut order: Vec<usize> = (0..p.rooms.len()).collect();
    order.sort_by(|&a, &b| (p.rooms[a].at.0 + p.rooms[a].at.1).total_cmp(&(p.rooms[b].at.0 + p.rooms[b].at.1)));
    let wall = 0.6;
    let mut labels = Vec::new();
    for &i in &order {
        let room = &p.rooms[i];
        let inset = 0.08;
        blocks.extend(iso_box(&format!("room-{i}"), (room.at.0 + inset, room.at.1 + inset, 0.0), (room.size.0 - 2.0 * inset, room.size.1 - 2.0 * inset, wall), PLAN_SCALE, &room.name, room.focal));
        let area = room.size.0 * room.size.1;
        let lines = vec![ln(room.name.clone(), 10.5, true, Tone::Strong), ln(format!("{area:.0} m²"), 9.0, false, Tone::Strong)];
        let (tw, th) = measure(&lines);
        let c = iso(room.at.0 + room.size.0 / 2.0, room.at.1 + room.size.1 / 2.0, wall, PLAN_SCALE);
        let at = r(c.x - tw / 2.0 - 3.0, c.y - th / 2.0 - 2.0, tw + 6.0, th + 4.0);
        labels.push(Block { runs: centred(at, &lines), ..block(format!("label-{i}"), Role::Node, Outline::Text, at, format!("{}, {area:.0} square metres, {:.1} by {:.1} m{}", room.name, room.size.0, room.size.1, if room.focal { ", focal" } else { "" })) });
    }
    blocks.extend(labels);
    let mut legend = vec![(Swatch::Mark(2), "a room's floor, named with its area; walls shaded by the side they face".to_owned())];
    if p.rooms.iter().any(|r| r.focal) {
        legend.push((Swatch::AccentBox, "the room that matters".into()));
    }
    let mut f = finish(Notation::Plan, &p.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "rooms", p.rooms.len(), 10, "draw one floor or one wing at a time");
    Ok(f)
}

// ---- Fixtures ----

/// Features by value and effort.
pub fn features() -> Quadrant {
    let i = |label: &str, x: f64, y: f64| Item { label: label.into(), x, y, focal: false, element: None };
    let mut items = vec![i("Dark mode", 0.2, 0.35), i("SSO", 0.75, 0.85), i("CSV export", 0.15, 0.7), i("Offline sync", 0.85, 0.4), i("Search filters", 0.35, 0.8), i("Custom themes", 0.7, 0.15), i("Audit log", 0.6, 0.65)];
    items[2].focal = true;
    Quadrant {
        title: "Features by value and effort".into(),
        x_axis: ("effort".into(), "low".into(), "high".into()),
        y_axis: ("value".into(), "low".into(), "high".into()),
        quadrants: ["Quick wins".into(), "Big bets".into(), "Fill-ins".into(), "Money pits".into()],
        items,
    }
}

/// A tea shop's value chain.
pub fn tea_shop() -> Wardley {
    let c = |id: &str, name: &str, visibility: f64, evolution: f64| Capability { id: id.into(), name: name.into(), visibility, evolution, moving_to: None, focal: false };
    let mut capabilities = vec![
        c("customer", "Customer", 0.98, 0.7),
        c("cup", "Cup of tea", 0.85, 0.82),
        c("tea", "Tea", 0.62, 0.9),
        c("water", "Hot water", 0.62, 0.72),
        c("kettle", "Kettle", 0.42, 0.62),
        c("power", "Power", 0.12, 0.95),
        c("blend", "House blend", 0.7, 0.3),
    ];
    capabilities[4].moving_to = Some(0.85);
    capabilities[6].focal = true;
    let needs = [("customer", "cup"), ("cup", "tea"), ("cup", "water"), ("cup", "blend"), ("water", "kettle"), ("kettle", "power")].iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
    Wardley { title: "Tea shop".into(), capabilities, needs }
}

/// A sensor box, exploded.
pub fn sensor_box() -> Exploded {
    let p = |name: &str, note: &str, size: (f32, f32, f32)| Part { name: name.into(), note: note.into(), size, focal: false };
    let mut parts = vec![p("Lid", "snap fit", (4.0, 3.0, 0.4)), p("Gasket", "IP67 seal", (4.0, 3.0, 0.15)), p("Circuit board", "sensor and radio", (3.4, 2.4, 0.3)), p("Battery", "2 × AA", (2.4, 1.6, 0.6)), p("Base", "wall mount", (4.0, 3.0, 1.0))];
    parts[2].focal = true;
    Exploded { title: "Sensor box assembly".into(), parts, gap: 1.6 }
}

/// A small flat.
pub fn flat() -> Plan {
    let room = |name: &str, at: (f32, f32), size: (f32, f32)| Room { name: name.into(), at, size, focal: false };
    let mut rooms = vec![room("Living", (0.0, 0.0), (6.0, 4.5)), room("Kitchen", (6.0, 0.0), (3.5, 4.5)), room("Bedroom", (0.0, 4.5), (4.5, 4.0)), room("Bath", (4.5, 4.5), (2.5, 2.5)), room("Hall", (7.0, 4.5), (2.5, 4.0)), room("Study", (4.5, 7.0), (2.5, 1.5))];
    rooms[1].focal = true;
    Plan { title: "Flat, ground floor".into(), plate: (9.5, 8.5), rooms }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::assert_clean;

    #[test]
    fn an_item_carries_its_element() {
        let mut q = features();
        q.items[1].element = Some("urn:sso".into());
        let f = quadrant(&q).unwrap();
        assert_eq!(f.block("dot-1").unwrap().source, crate::architecture::Source::Element("urn:sso".into()));
        assert_eq!(f.block("dot-0").unwrap().source, crate::architecture::Source::ViewOnly);
    }

    fn all() -> Vec<Figure> {
        vec![quadrant(&features()).unwrap(), wardley(&tea_shop()).unwrap(), exploded(&sensor_box()).unwrap(), plan(&flat()).unwrap()]
    }

    #[test]
    fn strategy_and_spatial_figures_are_clean_and_within_budget() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
    }

    #[test]
    fn positions_mean_what_they_say() {
        let q = quadrant(&features()).unwrap();
        assert!(q.block("dot-2").unwrap().name.ends_with("in Quick wins, focal"));
        assert!(q.block("dot-1").unwrap().name.contains("in Big bets"));
        let w = wardley(&tea_shop()).unwrap();
        // No need or movement line runs through a capability's name.
        for b in w.blocks.iter().filter(|b| b.id.ends_with("-name")) {
            for l in w.wires.iter().filter(|l| l.id.contains("->") || l.id.ends_with("-moves") || l.id.starts_with("stage-")) {
                assert!(!l.points.windows(2).any(|s| crate::kit::hits(s[0], s[1], &b.rect)), "{} runs through {}", l.name, b.name);
            }
        }
        assert!(w.block("kettle").unwrap().name.contains("product, moving to commodity"));
        assert!(w.block("customer").unwrap().rect.y < w.block("power").unwrap().rect.y, "visible above invisible");
        let e = exploded(&sensor_box()).unwrap();
        assert!(e.block("part-0/top").unwrap().rect.y < e.block("part-4/top").unwrap().rect.y, "the lid is on top");
        assert!(e.block("part-2/top").unwrap().accent);
        // The same projection: x goes right and down, y left and down, z up.
        assert_eq!(iso(1.0, 0.0, 0.0, 10.0), pt(10.0, 5.0));
        assert_eq!(iso(0.0, 1.0, 0.0, 10.0), pt(-10.0, 5.0));
        assert_eq!(iso(0.0, 0.0, 1.0, 10.0), pt(0.0, -10.0));
        let mut clash = flat();
        clash.rooms[1].at.0 = 5.0;
        assert!(plan(&clash).is_err());
        assert!(plan(&flat()).unwrap().blocks.iter().any(|b| b.name == "Kitchen, 16 square metres, 3.5 by 4.5 m, focal"));
    }
}
