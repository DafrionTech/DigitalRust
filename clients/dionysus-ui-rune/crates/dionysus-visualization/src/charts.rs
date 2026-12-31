//! Data charts: bar, line, scatter, radar, polar, waterfall, heatmap, Sankey, unit grid (#120–#128).
//!
//! ChartView (#75) and MatrixView (#78) data charts, drawn as ArchitectureCanvas [`Figure`]s:
//! bar (#120), line (#121), scatter (#122), radar (#123), polar (#124), waterfall (#125),
//! heatmap (#126), Sankey (#127) and unit grid (#128). Axes start at zero where length
//! carries the value; every mark's value is in its accessible name, and series are told apart
//! by shade and by name, never by colour alone.

use crate::architecture::{Align, Block, Figure, Head, Notation, Outline, Role, Source, Swatch, Tone, Wire, budget, finish, r, run, text_w, wrap};
use crate::hierarchy::fmt_value;
use crate::kit::{block, centred, line, ln, measure};
use crate::{Point, Rect, pt};

/// One named row of values, one per category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// What the legend and the marks' names call it.
    pub name: String,
    /// One finite value per category, by index.
    pub values: Vec<f64>,
    /// The series that matters: in the accent. In a [`bar`] chart of several series, only its bar in
    /// the focal category is.
    pub focal: bool,
}

/// Categories (bars, x labels, radar axes, polar segments, waterfall steps) and the series
/// measured on them, in `unit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// The figure's title.
    pub title: String,
    /// What the values are in; may be empty.
    pub unit: String,
    /// In drawing order; at least one.
    pub categories: Vec<String>,
    /// At least one; [`polar`] and [`waterfall`] draw only the first.
    pub series: Vec<Series>,
    /// The category that matters, if one does.
    pub focal: Option<usize>,
    /// Each category's model element, by index; a bar's source reference. May be short or empty.
    pub elements: Vec<Option<String>>,
}

/// The source reference of an optional element id.
pub(crate) fn element(id: Option<&String>) -> Source {
    id.map_or(Source::ViewOnly, |id| Source::Element(id.clone()))
}

impl Chart {
    fn check(&self) -> Result<(), String> {
        if self.categories.is_empty() || self.series.is_empty() {
            return Err("a chart needs categories and a series".into());
        }
        for s in &self.series {
            if s.values.len() != self.categories.len() {
                return Err(format!("{} has {} values for {} categories", s.name, s.values.len(), self.categories.len()));
            }
            if s.values.iter().any(|v| !v.is_finite()) {
                return Err(format!("{} has a value that is not a number", s.name));
            }
        }
        Ok(())
    }
}

/// Series shades, strongest first: series 1, 2, 3, 4.
const SHADES: [usize; 4] = [1, 0, 2, 3];

/// A round step and the top of a zero-based axis that holds `max`, about five ticks.
pub(crate) fn nice(max: f64) -> (f64, f64) {
    let max = if max > 0.0 { max } else { 1.0 };
    let raw = max / 5.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    (step, (max / step).ceil() * step)
}

#[allow(clippy::too_many_arguments)] // one call per label; a struct would only rename them
pub(crate) fn text(id: impl Into<String>, at: Rect, t: &str, size: f32, bold: bool, align: Align, tone: Tone, name: impl Into<String>) -> Block {
    Block { runs: vec![run(at, t, size, bold, align, tone)], ..block(id, Role::Band, Outline::Text, at, name) }
}

/// A vertical value axis from 0 to `top` on the left of a plot `w` wide and `h` high (y grows
/// down, the plot's bottom at `h`): tick labels, dashed grid lines and the base line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn value_axis(blocks: &mut Vec<Block>, wires: &mut Vec<Wire>, w: f32, h: f32, lo: f64, top: f64, step: f64, unit: &str) {
    let y = |v: f64| h - ((v - lo) / (top - lo)) as f32 * h;
    let mut v = lo;
    let mut i = 0;
    while v <= top + step * 1e-6 {
        let label = fmt_value(v);
        let tw = text_w(&label, 9.0, false) + 4.0;
        blocks.push(text(format!("tick-{i}"), r(-tw - 8.0, y(v) - 8.0, tw, 16.0), &label, 9.0, false, Align::End, Tone::Weak, format!("{label} {unit}")));
        wires.push(Wire { dashed: v != 0.0, ..line(format!("grid-{i}"), vec![pt(0.0, y(v)), pt(w, y(v))], Head::None, format!("{label} {unit}")) });
        v += step;
        i += 1;
    }
    if !unit.is_empty() {
        let tw = text_w(unit, 9.0, true) + 4.0;
        blocks.push(text("unit", r(-tw - 8.0, -28.0, tw, 16.0), unit, 9.0, true, Align::End, Tone::Weak, format!("Values in {unit}")));
    }
}

fn legend_series(c: &Chart) -> Vec<(Swatch, String)> {
    if c.series.len() < 2 {
        return Vec::new();
    }
    c.series.iter().enumerate().map(|(i, s)| (Swatch::Mark(SHADES[i % 4]), format!("{}{}", s.name, if s.focal { " (the series that matters)" } else { "" }))).collect()
}

fn category_labels(blocks: &mut Vec<Block>, c: &Chart, x: &dyn Fn(usize) -> f32, w: f32, y: f32) {
    for (i, name) in c.categories.iter().enumerate() {
        let lines: Vec<crate::kit::Line> = wrap(name, 12).into_iter().map(|l| ln(l, 9.5, c.focal == Some(i), Tone::Strong)).collect();
        let (tw, th) = measure(&lines);
        let at = r(x(i) - tw.max(w) / 2.0, y, tw.max(w), th + 4.0);
        blocks.push(Block { runs: centred(at, &lines), ..block(format!("category-{i}"), Role::Band, Outline::Text, at, format!("Category {name}")) });
    }
}

// ---- Bar (#120) ----

pub(crate) const PLOT_H: f32 = 300.0;

/// Vertical bars from zero, grouped by category when there are several series, each value
/// written over its bar. Refused for a negative value (use a waterfall).
pub fn bar(c: &Chart) -> Result<Figure, String> {
    c.check()?;
    if c.series.iter().flat_map(|s| &s.values).any(|v| *v < 0.0) {
        return Err("a bar chart starts at zero; a negative value needs a waterfall or a diverging chart".into());
    }
    let k = c.series.len();
    let max = c.series.iter().flat_map(|s| &s.values).copied().fold(0.0, f64::max);
    let (step, top) = nice(max);
    let bw = 30.0f32;
    let label_w = c.categories.iter().map(|n| wrap(n, 12).iter().map(|l| text_w(l, 9.5, true)).fold(0.0, f32::max)).fold(0.0, f32::max);
    let cw = (k as f32 * (bw + 4.0) + 20.0).max(label_w + 12.0);
    let w = cw * c.categories.len() as f32;
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    value_axis(&mut blocks, &mut wires, w, PLOT_H, 0.0, top, step, &c.unit);
    let y = |v: f64| PLOT_H - (v / top) as f32 * PLOT_H;
    let x = |i: usize| i as f32 * cw + cw / 2.0;
    for (j, s) in c.series.iter().enumerate() {
        for (i, v) in s.values.iter().enumerate() {
            let bx = x(i) - (k as f32 * (bw + 4.0) - 4.0) / 2.0 + j as f32 * (bw + 4.0);
            let at = r(bx, y(*v), bw, PLOT_H - y(*v));
            let focal = c.focal == Some(i) && (k == 1 || s.focal);
            let who = if k > 1 { format!("{}, ", s.name) } else { String::new() };
            blocks.push(Block { source: element(c.elements.get(i).and_then(Option::as_ref)), depth: SHADES[j % 4], accent: focal, ..block(format!("bar-{j}-{i}"), Role::Mark, Outline::Box, at, format!("{who}{}: {} {}{}", c.categories[i], fmt_value(*v), c.unit, if focal { ", focal" } else { "" })) });
            let label = fmt_value(*v);
            let tw = text_w(&label, 8.5, focal) + 2.0;
            blocks.push(text(format!("value-{j}-{i}"), r(bx + bw / 2.0 - tw / 2.0, y(*v) - 16.0, tw, 14.0), &label, 8.5, focal, Align::Middle, Tone::Strong, format!("{label} {}", c.unit)));
        }
    }
    category_labels(&mut blocks, c, &x, cw - 8.0, PLOT_H + 10.0);
    let mut legend = legend_series(c);
    legend.insert(0, (Swatch::Mark(1), format!("a bar: its height is the value, from zero{}", if c.unit.is_empty() { String::new() } else { format!(", in {}", c.unit) })));
    if c.focal.is_some() {
        legend.push((Swatch::AccentBox, "the bar that matters".into()));
    }
    let mut f = finish(Notation::Bar, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "categories", c.categories.len(), 12, "keep the top ones and an Other");
    budget(&mut f.notes, "series", k, 3, "use small multiples");
    Ok(f)
}

// ---- Line (#121) ----

/// One line per series across the categories in order, a dot at each value, its name at its
/// right end (moved apart so names never overlap); the focal series is the accent.
pub fn line_chart(c: &Chart) -> Result<Figure, String> {
    c.check()?;
    let vals = c.series.iter().flat_map(|s| &s.values).copied();
    let (lo_v, hi_v) = vals.clone().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let lo = if lo_v >= 0.0 { 0.0 } else { -nice(-lo_v).1 };
    let (step, top) = nice(hi_v - lo);
    let top = lo + top;
    let n = c.categories.len();
    let cw = c.categories.iter().map(|n| text_w(n, 9.5, true) + 16.0).fold(64.0, f32::max);
    let w = cw * (n as f32 - 1.0).max(1.0);
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    value_axis(&mut blocks, &mut wires, w, PLOT_H, lo, top, step, &c.unit);
    let x = |i: usize| i as f32 * cw;
    let y = |v: f64| PLOT_H - ((v - lo) / (top - lo)) as f32 * PLOT_H;
    let mut ends: Vec<(f32, usize)> = Vec::new();
    for (j, s) in c.series.iter().enumerate() {
        let pts: Vec<Point> = s.values.iter().enumerate().map(|(i, v)| pt(x(i), y(*v))).collect();
        wires.push(Wire { accent: s.focal, ..line(format!("series-{j}"), pts.clone(), Head::None, format!("Series {}: {}", s.name, s.values.iter().zip(&c.categories).map(|(v, k)| format!("{k} {}", fmt_value(*v))).collect::<Vec<_>>().join(", "))) });
        for (i, p) in pts.iter().enumerate() {
            blocks.push(Block { depth: SHADES[j % 4], accent: s.focal, ..block(format!("point-{j}-{i}"), Role::Mark, Outline::Ellipse, r(p.x - 4.0, p.y - 4.0, 8.0, 8.0), format!("{}, {}: {} {}", s.name, c.categories[i], fmt_value(s.values[i]), c.unit)) });
        }
        ends.push((pts.last().map_or(0.0, |p| p.y), j));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut last = f32::MIN;
    for (ey, j) in ends {
        let at_y = ey.max(last + 18.0);
        last = at_y;
        let s = &c.series[j];
        let label = format!("{} {}", s.name, fmt_value(*s.values.last().unwrap_or(&0.0)));
        let tw = text_w(&label, 10.0, s.focal) + 4.0;
        let at = r(w + 12.0, at_y - 8.0, tw, 16.0);
        blocks.push(Block { runs: vec![run(at, label.clone(), 10.0, s.focal, Align::Start, Tone::Strong)], accent: false, ..block(format!("end-{j}"), Role::Node, Outline::Text, at, format!("Series {}, ends at {} {}{}", s.name, fmt_value(*s.values.last().unwrap_or(&0.0)), c.unit, if s.focal { ", focal" } else { "" })) });
    }
    category_labels(&mut blocks, c, &x, cw - 8.0, PLOT_H + 10.0);
    let mut legend = vec![(Swatch::Line, "a series, named at its right end".to_owned())];
    if c.series.iter().any(|s| s.focal) {
        legend.push((Swatch::AccentLine, "the series that matters".into()));
    }
    let mut f = finish(Notation::Line, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "series", c.series.len(), 5, "highlight one and grey the rest, or use small multiples");
    Ok(f)
}

// ---- Scatter (#122) ----

/// One item of a [`Scatter`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dot {
    /// Its name, always in the dot's accessible name but drawn only for the focal one.
    pub label: String,
    /// Its position across: finite, zero or more.
    pub x: f64,
    /// Its position up: finite, zero or more.
    pub y: f64,
    /// What shades it: dots with the same group look alike. Empty for none.
    pub group: String,
    /// The model element the dot shows: its source reference.
    pub element: Option<String>,
}

/// Items at two measures each, for [`scatter`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scatter {
    /// The figure's title.
    pub title: String,
    /// What the horizontal axis measures.
    pub x_name: String,
    /// What the vertical axis measures.
    pub y_name: String,
    /// The items; a later one is painted over an earlier one.
    pub dots: Vec<Dot>,
    /// The dot that matters: labelled beside it.
    pub focal: Option<usize>,
}

pub(crate) const SCATTER_W: f32 = 520.0;

/// Each item a dot at (x, y) on zero-based axes, shaded by group; the focal dot labelled.
pub fn scatter(s: &Scatter) -> Result<Figure, String> {
    if s.dots.iter().any(|d| !d.x.is_finite() || !d.y.is_finite() || d.x < 0.0 || d.y < 0.0) {
        return Err("scatter values must be numbers of zero or more".into());
    }
    let (sx, tx) = nice(s.dots.iter().map(|d| d.x).fold(0.0, f64::max));
    let (sy, ty) = nice(s.dots.iter().map(|d| d.y).fold(0.0, f64::max));
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    value_axis(&mut blocks, &mut wires, SCATTER_W, PLOT_H, 0.0, ty, sy, &s.y_name);
    let x = |v: f64| (v / tx) as f32 * SCATTER_W;
    let y = |v: f64| PLOT_H - (v / ty) as f32 * PLOT_H;
    let mut v = sx;
    let mut i = 0;
    while v <= tx + 1e-9 {
        let label = fmt_value(v);
        let tw = text_w(&label, 9.0, false) + 4.0;
        blocks.push(text(format!("xtick-{i}"), r(x(v) - tw / 2.0, PLOT_H + 10.0, tw, 16.0), &label, 9.0, false, Align::Middle, Tone::Weak, format!("{label} {}", s.x_name)));
        wires.push(Wire { dashed: true, ..line(format!("xgrid-{i}"), vec![pt(x(v), 0.0), pt(x(v), PLOT_H)], Head::None, format!("{label} {}", s.x_name)) });
        v += sx;
        i += 1;
    }
    let xw = text_w(&s.x_name, 9.0, true) + 4.0;
    blocks.push(text("x-name", r(SCATTER_W - xw, PLOT_H + 30.0, xw, 16.0), &s.x_name, 9.0, true, Align::End, Tone::Weak, format!("Across: {}", s.x_name)));
    let mut groups: Vec<&str> = Vec::new();
    for d in &s.dots {
        if !groups.contains(&d.group.as_str()) {
            groups.push(&d.group);
        }
    }
    for (k, d) in s.dots.iter().enumerate() {
        let g = groups.iter().position(|g| *g == d.group).unwrap_or(0);
        let c = pt(x(d.x), y(d.y));
        let focal = s.focal == Some(k);
        blocks.push(Block { source: element(d.element.as_ref()), depth: SHADES[g % 4], accent: focal, ..block(format!("dot-{k}"), Role::Mark, Outline::Ellipse, r(c.x - 5.0, c.y - 5.0, 10.0, 10.0), format!("{}{}: {} {}, {} {}{}", d.label, if d.group.is_empty() { String::new() } else { format!(" ({})", d.group) }, s.x_name, fmt_value(d.x), s.y_name, fmt_value(d.y), if focal { ", focal" } else { "" })) });
        if focal {
            let tw = text_w(&d.label, 10.0, true) + 4.0;
            blocks.push(text("focal-label", r(c.x + 9.0, c.y - 20.0, tw, 16.0), &d.label, 10.0, true, Align::Start, Tone::Strong, format!("{} is the dot that matters", d.label)));
        }
    }
    let mut legend: Vec<(Swatch, String)> = if groups.len() > 1 { groups.iter().enumerate().map(|(i, g)| (Swatch::Mark(SHADES[i % 4]), (*g).to_owned())).collect() } else { vec![(Swatch::Mark(1), "an item at its two values".into())] };
    if s.focal.is_some() {
        legend.push((Swatch::AccentBox, "the item that matters, named".into()));
    }
    let mut f = finish(Notation::Scatter, &s.title, blocks, wires, legend);
    budget(&mut f.notes, "dots", s.dots.len(), 80, "bin them into a heatmap");
    budget(&mut f.notes, "groups", groups.len(), 4, "merge groups");
    Ok(f)
}

// ---- Radar (#123) and polar (#124) ----

pub(crate) const RADIUS: f32 = 150.0;

fn around_circle(k: usize, i: usize) -> f32 {
    (-90.0 + 360.0 * i as f32 / k as f32).to_radians()
}

fn axis_label(blocks: &mut Vec<Block>, id: String, a: f32, rad: f32, t: &str, bold: bool) {
    let tw = text_w(t, 9.5, bold) + 6.0;
    let p = pt((rad + 12.0) * a.cos(), (rad + 12.0) * a.sin());
    let x = if a.cos() > 0.2 { p.x } else if a.cos() < -0.2 { p.x - tw } else { p.x - tw / 2.0 };
    let y = if a.sin() > 0.5 { p.y } else if a.sin() < -0.5 { p.y - 16.0 } else { p.y - 8.0 };
    blocks.push(text(id, r(x, y, tw, 16.0), t, 9.5, bold, Align::Middle, Tone::Strong, format!("Axis {t}")));
}

/// One spoke per category from a common zero at the centre, rings at the scale's steps, and
/// each series a closed outline with a dot on every spoke. Refused for fewer than three axes
/// or a negative value.
pub fn radar(c: &Chart) -> Result<Figure, String> {
    c.check()?;
    let k = c.categories.len();
    if k < 3 || c.series.iter().flat_map(|s| &s.values).any(|v| *v < 0.0) {
        return Err("a radar needs three or more axes and values of zero or more".into());
    }
    let (step, top) = nice(c.series.iter().flat_map(|s| &s.values).copied().fold(0.0, f64::max));
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    let mut ring = step;
    let mut n = 0;
    while ring <= top + 1e-9 {
        let rad = (ring / top) as f32 * RADIUS;
        let pts: Vec<Point> = (0..=k).map(|i| pt(rad * around_circle(k, i % k).cos(), rad * around_circle(k, i % k).sin())).collect();
        wires.push(Wire { dashed: true, ..line(format!("ring-{n}"), pts, Head::None, format!("{} {}", fmt_value(ring), c.unit)) });
        let label = fmt_value(ring);
        let tw = text_w(&label, 8.5, false) + 4.0;
        blocks.push(text(format!("ring-{n}"), r(4.0, -rad + 1.0, tw, 13.0), &label, 8.5, false, Align::Start, Tone::Weak, format!("Ring at {label} {}", c.unit)));
        ring += step;
        n += 1;
    }
    for (i, name) in c.categories.iter().enumerate() {
        let a = around_circle(k, i);
        wires.push(line(format!("spoke-{i}"), vec![pt(0.0, 0.0), pt(RADIUS * a.cos(), RADIUS * a.sin())], Head::None, format!("Axis {name}")));
        axis_label(&mut blocks, format!("axis-{i}"), a, RADIUS, name, c.focal == Some(i));
    }
    for (j, s) in c.series.iter().enumerate() {
        let pts: Vec<Point> = (0..=k).map(|i| { let a = around_circle(k, i % k); let rad = (s.values[i % k] / top) as f32 * RADIUS; pt(rad * a.cos(), rad * a.sin()) }).collect();
        wires.push(Wire { accent: s.focal, dashed: j > 0 && !s.focal, ..line(format!("series-{j}"), pts.clone(), Head::None, format!("Series {}: {}", s.name, s.values.iter().zip(&c.categories).map(|(v, n)| format!("{n} {}", fmt_value(*v))).collect::<Vec<_>>().join(", "))) });
        for (i, p) in pts.iter().take(k).enumerate() {
            blocks.push(Block { depth: SHADES[j % 4], accent: s.focal, ..block(format!("point-{j}-{i}"), Role::Mark, Outline::Ellipse, r(p.x - 4.0, p.y - 4.0, 8.0, 8.0), format!("{}, {}: {} {}", s.name, c.categories[i], fmt_value(s.values[i]), c.unit)) });
        }
    }
    let mut legend: Vec<(Swatch, String)> = c.series.iter().enumerate().map(|(j, s)| (if s.focal { Swatch::AccentLine } else if j > 0 { Swatch::Dashed } else { Swatch::Line }, s.name.clone())).collect();
    legend.push((Swatch::Dashed, format!("rings: every {} {}", fmt_value(step), c.unit)));
    let mut f = finish(Notation::Radar, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "axes", k, 8, "drop the axes that do not separate the series");
    budget(&mut f.notes, "series", c.series.len(), 3, "use small multiples");
    Ok(f)
}

/// A polar area chart: one wedge per category around the cycle, its radius the square root
/// of its value so its area is the value; rings at the scale's steps. The first series only.
pub fn polar(c: &Chart) -> Result<Figure, String> {
    c.check()?;
    let s = &c.series[0];
    if s.values.iter().any(|v| *v < 0.0) {
        return Err("a polar chart's values are zero or more".into());
    }
    let k = c.categories.len();
    let (step, top) = nice(s.values.iter().copied().fold(0.0, f64::max));
    let rad = |v: f64| (v / top).sqrt() as f32 * RADIUS;
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    let mut ring = step;
    let mut n = 0;
    while ring <= top + 1e-9 {
        let rr = rad(ring);
        let pts: Vec<Point> = (0..=72).map(|i| { let a = (i as f32 * 5.0).to_radians(); pt(rr * a.cos(), rr * a.sin()) }).collect();
        wires.push(Wire { dashed: true, ..line(format!("ring-{n}"), pts, Head::None, format!("{} {}", fmt_value(ring), c.unit)) });
        let label = fmt_value(ring);
        let tw = text_w(&label, 8.5, false) + 4.0;
        // Over the wedges, so a wedge never hides the scale.
        blocks.push(Block { role: Role::Node, ..text(format!("ring-{n}"), r(-tw / 2.0, rr - 14.0, tw, 13.0), &label, 8.5, false, Align::Middle, Tone::Weak, format!("Ring at {label} {}", c.unit)) });
        ring += step;
        n += 1;
    }
    for (i, name) in c.categories.iter().enumerate() {
        let (a0, a1) = (around_circle(k, i) - std::f32::consts::PI / k as f32, around_circle(k, i) + std::f32::consts::PI / k as f32);
        let rr = rad(s.values[i]);
        let mut poly = vec![pt(0.0, 0.0)];
        poly.extend((0..=16).map(|t| { let a = a0 + (a1 - a0) * t as f32 / 16.0; pt(rr * a.cos(), rr * a.sin()) }));
        let (lo, hi) = poly.iter().fold((pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN)), |(l, h), p| (pt(l.x.min(p.x), l.y.min(p.y)), pt(h.x.max(p.x), h.y.max(p.y))));
        let focal = c.focal == Some(i);
        blocks.push(Block { depth: [1, 0][i % 2], accent: focal, ..block(format!("wedge-{i}"), Role::Mark, Outline::Polygon(poly), r(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y), format!("{name}: {} {}{}", fmt_value(s.values[i]), c.unit, if focal { ", focal" } else { "" })) });
        axis_label(&mut blocks, format!("segment-{i}"), around_circle(k, i), RADIUS, name, focal);
    }
    let mut legend = vec![(Swatch::Mark(1), format!("a wedge: its area is the value, in {}", if c.unit.is_empty() { "the unit" } else { &c.unit }))];
    if c.focal.is_some() {
        legend.push((Swatch::AccentBox, "the segment that matters".into()));
    }
    let mut f = finish(Notation::Polar, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "segments", k, 12, "use coarser segments");
    if c.series.len() > 1 {
        f.notes.push(format!("{} series given; a polar chart draws the first, {}.", c.series.len(), s.name));
    }
    Ok(f)
}

// ---- Waterfall (#125) ----

/// The first value is the start, the rest signed changes; the end total is drawn last. Each
/// change floats from the running total before it to the one after, increases light and
/// decreases dark, each said with its sign; dashed connectors carry the total across.
pub fn waterfall(c: &Chart) -> Result<Figure, String> {
    c.check()?;
    let v = &c.series[0].values;
    let mut totals = vec![v[0]];
    for d in &v[1..] {
        totals.push(totals.last().copied().unwrap_or(0.0) + d);
    }
    let end = *totals.last().unwrap_or(&0.0);
    let lo_v = totals.iter().copied().fold(0.0, f64::min);
    if lo_v < 0.0 {
        return Err("the running total goes below zero; draw it as a diverging chart".into());
    }
    let (step, top) = nice(totals.iter().copied().fold(0.0, f64::max));
    let n = v.len() + 1;
    let labels: Vec<String> = c.categories.iter().cloned().chain(std::iter::once("End".to_owned())).collect();
    let cw = labels.iter().map(|n| wrap(n, 12).iter().map(|l| text_w(l, 9.5, true)).fold(0.0, f32::max) + 16.0).fold(64.0, f32::max);
    let w = cw * n as f32;
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    value_axis(&mut blocks, &mut wires, w, PLOT_H, 0.0, top, step, &c.unit);
    let y = |v: f64| PLOT_H - (v / top) as f32 * PLOT_H;
    let x = |i: usize| i as f32 * cw + cw / 2.0;
    let bw = (cw - 20.0).min(48.0);
    for i in 0..n {
        let (from, to, kind, said) = if i == 0 {
            (0.0, v[0], "start", fmt_value(v[0]))
        } else if i == n - 1 {
            (0.0, end, "end", fmt_value(end))
        } else {
            (totals[i - 1], totals[i], if v[i] >= 0.0 { "increase" } else { "decrease" }, format!("{}{}", if v[i] >= 0.0 { "+" } else { "−" }, fmt_value(v[i].abs())))
        };
        let (a, b) = (y(from.max(to)), y(from.min(to)));
        let at = r(x(i) - bw / 2.0, a, bw, (b - a).max(1.0));
        let focal = c.focal == Some(i);
        let depth = match kind { "increase" => 2, "decrease" => 1, _ => 0 };
        blocks.push(Block { depth, accent: focal, ..block(format!("step-{i}"), Role::Mark, Outline::Box, at, format!("{}: {kind} {said} {}, total {}{}", labels[i], c.unit, fmt_value(to), if focal { ", focal" } else { "" })) });
        let tw = text_w(&said, 9.0, true) + 4.0;
        blocks.push(text(format!("value-{i}"), r(x(i) - tw / 2.0, a - 16.0, tw, 14.0), &said, 9.0, true, Align::Middle, Tone::Strong, format!("{said} {}", c.unit)));
        if i + 1 < n {
            wires.push(Wire { dashed: true, ..line(format!("carry-{i}"), vec![pt(x(i) + bw / 2.0, y(to)), pt(x(i + 1) - bw / 2.0, y(to))], Head::None, format!("Total {} carried on", fmt_value(to))) });
        }
    }
    let cats = Chart { categories: labels.clone(), ..c.clone() };
    category_labels(&mut blocks, &cats, &x, cw - 8.0, PLOT_H + 10.0);
    let mut legend = vec![(Swatch::Mark(0), "start and end totals".to_owned()), (Swatch::Mark(2), "an increase, said with +".into()), (Swatch::Mark(1), "a decrease, said with −".into())];
    if c.focal.is_some() {
        legend.push((Swatch::AccentBox, "the change that matters".into()));
    }
    let mut f = finish(Notation::Waterfall, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "steps", v.len(), 10, "group small changes");
    Ok(f)
}

// ---- Heatmap (#126) ----

/// A value per row and column, for [`heatmap`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heat {
    /// The figure's title.
    pub title: String,
    /// What the values are in; may be empty.
    pub unit: String,
    /// Row names, top to bottom; at least one.
    pub rows: Vec<String>,
    /// Column names, left to right; at least one.
    pub columns: Vec<String>,
    /// By row, then column; `None`: unknown, drawn as "?" with no shade and left off the scale.
    pub values: Vec<Vec<Option<f64>>>,
    /// The cell that matters: (row, column).
    pub focal: Option<(usize, usize)>,
    /// Each row's model element, by index: the source reference of its label and cells.
    pub row_elements: Vec<Option<String>>,
}

/// Shades from lightest to darkest: four equal bins of the range.
const BINS: [usize; 4] = [3, 2, 0, 1];

/// One cell per row and column, shaded in four equal bins of the range and each saying its
/// value. Refused when the values do not match the rows and columns.
pub fn heatmap(h: &Heat) -> Result<Figure, String> {
    if h.rows.is_empty() || h.columns.is_empty() {
        return Err("a heatmap needs at least one row and one column".into());
    }
    if h.values.len() != h.rows.len() || h.values.iter().any(|r| r.len() != h.columns.len()) {
        return Err(format!("the values are not {} rows of {}", h.rows.len(), h.columns.len()));
    }
    let all = h.values.iter().flatten().flatten().copied();
    let (lo, hi) = all.clone().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (lo, hi) = if lo > hi { (0.0, 0.0) } else { (lo, hi) };
    let bin = |v: f64| if hi > lo { (((v - lo) / (hi - lo) * 4.0) as usize).min(3) } else { 0 };
    let row_w = h.rows.iter().map(|n| text_w(n, 10.0, true)).fold(60.0, f32::max) + 16.0;
    let cw = h.columns.iter().map(|n| text_w(n, 9.0, true) + 8.0).chain(all.map(|v| text_w(&fmt_value(v), 9.5, true) + 12.0)).fold(44.0, f32::max);
    let ch = 32.0;
    let mut blocks = Vec::new();
    for (j, c) in h.columns.iter().enumerate() {
        blocks.push(text(format!("column-{j}"), r(row_w + j as f32 * (cw + 2.0), 0.0, cw, 20.0), c, 9.0, true, Align::Middle, Tone::Weak, format!("Column {c}")));
    }
    for (i, row) in h.rows.iter().enumerate() {
        let y = 24.0 + i as f32 * (ch + 2.0);
        let source = element(h.row_elements.get(i).and_then(Option::as_ref));
        blocks.push(Block { source: source.clone(), ..text(format!("row-{i}"), r(0.0, y, row_w - 8.0, ch), row, 10.0, true, Align::End, Tone::Strong, format!("Row {row}")) });
        for (j, col) in h.columns.iter().enumerate() {
            let at = r(row_w + j as f32 * (cw + 2.0), y, cw, ch);
            let Some(v) = h.values[i][j] else {
                // Unknown, never zero: no scale shade, like MatrixView's empty cell.
                blocks.push(Block { source: source.clone(), runs: centred(at, &[ln("?", 9.5, false, Tone::Weak)]), dashed: true, accent: h.focal == Some((i, j)), ..block(format!("cell-{i}-{j}"), Role::Band, Outline::Box, at, format!("{row}, {col}: unknown")) });
                continue;
            };
            let b = bin(v);
            let focal = h.focal == Some((i, j));
            blocks.push(Block { source: source.clone(), runs: centred(at, &[ln(fmt_value(v), 9.5, focal || b == 3, Tone::Strong)]), depth: BINS[b], accent: focal, ..block(format!("cell-{i}-{j}"), Role::Mark, Outline::Box, at, format!("{row}, {col}: {} {}, {} quarter of the range{}", fmt_value(v), h.unit, ["lowest", "second", "third", "highest"][b], if focal { ", focal" } else { "" })) });
        }
    }
    let step = (hi - lo) / 4.0;
    let mut legend: Vec<(Swatch, String)> = (0..4).map(|b| (Swatch::Mark(BINS[b]), format!("{} to {} {}", fmt_value(lo + step * b as f64), fmt_value(lo + step * (b + 1) as f64), h.unit))).collect();
    if h.values.iter().flatten().any(Option::is_none) {
        legend.push((Swatch::DashedBox, "?: unknown, no value".into()));
    }
    if h.focal.is_some() {
        legend.push((Swatch::AccentBox, "the cell that matters".into()));
    }
    let mut f = finish(Notation::Heatmap, &h.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "cells", h.rows.len() * h.columns.len(), 240, "aggregate rows or columns");
    Ok(f)
}

// ---- Sankey (#127) ----

/// One flow of a [`Sankey`]. A node is any name a flow mentions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    /// The node it leaves, by name.
    pub from: String,
    /// The node it enters, by name.
    pub to: String,
    /// How much flows: above zero.
    pub value: f64,
}

/// Quantities that split and merge, for [`sankey`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sankey {
    /// The figure's title.
    pub title: String,
    /// What the values are in; may be empty.
    pub unit: String,
    /// The flows; they must not form a cycle.
    pub flows: Vec<Flow>,
    /// The flow that matters, by index.
    pub focal: Option<usize>,
}

/// Nodes in columns by depth, each as tall as what passes through it; every flow a band as
/// wide as its value from its source's right side to its target's left. Refused for a value
/// that is not positive or flows in a cycle.
pub fn sankey(s: &Sankey) -> Result<Figure, String> {
    let mut names: Vec<String> = Vec::new();
    for f in &s.flows {
        if f.value.is_nan() || f.value <= 0.0 {
            return Err(format!("{} → {} needs a value above zero", f.from, f.to));
        }
        for n in [&f.from, &f.to] {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
    }
    let idx = |n: &str| names.iter().position(|x| x == n).unwrap_or(0);
    let edges: Vec<(usize, usize)> = s.flows.iter().map(|f| (idx(&f.from), idx(&f.to))).collect();
    let (rank, back) = crate::kit::rank(names.len(), &edges);
    if back.iter().any(|b| *b) {
        return Err("the flows go round in a cycle".into());
    }
    let through: Vec<f64> = (0..names.len()).map(|i| {
        let inn: f64 = s.flows.iter().zip(&edges).filter(|(_, e)| e.1 == i).map(|(f, _)| f.value).sum();
        let out: f64 = s.flows.iter().zip(&edges).filter(|(_, e)| e.0 == i).map(|(f, _)| f.value).sum();
        inn.max(out)
    }).collect();
    let cols = rank.iter().copied().max().map_or(0, |x| x + 1);
    let col_total = (0..cols).map(|c| (0..names.len()).filter(|&i| rank[i] == c).map(|i| through[i]).sum::<f64>()).fold(0.0, f64::max);
    let per_col = |c: usize| (0..names.len()).filter(|&i| rank[i] == c).count();
    let max_nodes = (0..cols).map(per_col).max().unwrap_or(1);
    let h = 380.0f32;
    let scale = (h - 20.0 * (max_nodes as f32 - 1.0)) / col_total as f32;
    let label_room = names.iter().map(|n| text_w(n, 10.0, true)).fold(0.0, f32::max) + 80.0;
    let col_x = |c: usize| c as f32 * (label_room + 120.0);
    let nw = 14.0;
    let mut at = vec![Rect::default(); names.len()];
    for c in 0..cols {
        let mut y = 0.0;
        for i in (0..names.len()).filter(|&i| rank[i] == c) {
            let nh = (through[i] as f32 * scale).max(2.0);
            at[i] = r(col_x(c), y, nw, nh);
            y += nh + 20.0;
        }
    }
    // Band slots: outgoing in the order of their targets' heights, incoming of their sources'.
    let mut out_y = vec![0.0f32; s.flows.len()];
    let mut in_y = vec![0.0f32; s.flows.len()];
    for i in 0..names.len() {
        let mut outs: Vec<usize> = (0..s.flows.len()).filter(|&e| edges[e].0 == i).collect();
        outs.sort_by(|a, b| at[edges[*a].1].y.total_cmp(&at[edges[*b].1].y));
        let mut y = at[i].y;
        for e in outs {
            out_y[e] = y;
            y += s.flows[e].value as f32 * scale;
        }
        let mut ins: Vec<usize> = (0..s.flows.len()).filter(|&e| edges[e].1 == i).collect();
        ins.sort_by(|a, b| at[edges[*a].0].y.total_cmp(&at[edges[*b].0].y));
        let mut y = at[i].y;
        for e in ins {
            in_y[e] = y;
            y += s.flows[e].value as f32 * scale;
        }
    }
    let mut blocks = Vec::new();
    for (e, f) in s.flows.iter().enumerate() {
        let (a, b) = (at[edges[e].0], at[edges[e].1]);
        let t = f.value as f32 * scale;
        let (x0, x1) = (a.x + a.w, b.x);
        let curve = |y0: f32, y1: f32| (0..=20).map(move |k| { let u = k as f32 / 20.0; let s = u * u * (3.0 - 2.0 * u); pt(x0 + (x1 - x0) * u, y0 + (y1 - y0) * s) });
        let mut poly: Vec<Point> = curve(out_y[e], in_y[e]).collect();
        poly.extend(curve(out_y[e] + t, in_y[e] + t).collect::<Vec<_>>().into_iter().rev());
        let top = out_y[e].min(in_y[e]);
        let bottom = (out_y[e] + t).max(in_y[e] + t);
        let focal = s.focal == Some(e);
        blocks.push(Block { depth: 2, accent: focal, ..block(format!("flow-{e}"), Role::Mark, Outline::Polygon(poly), r(x0, top, x1 - x0, bottom - top), format!("{} to {}: {} {}{}", f.from, f.to, fmt_value(f.value), s.unit, if focal { ", focal" } else { "" })) });
    }
    for (i, n) in names.iter().enumerate() {
        blocks.push(Block { depth: 1, ..block(format!("node-{i}"), Role::Mark, Outline::Box, at[i], format!("Node {n}")) });
        let lines = vec![ln(n.clone(), 10.0, true, Tone::Strong), ln(format!("{} {}", fmt_value(through[i]), s.unit), 9.0, false, Tone::Weak)];
        let (tw, th) = measure(&lines);
        let last = rank[i] + 1 == cols;
        let lx = if last { at[i].x + nw + 6.0 } else if rank[i] == 0 { at[i].x - tw - 10.0 } else { at[i].x + nw + 6.0 };
        let box_ = r(lx, at[i].center().y - th / 2.0 - 2.0, tw + 4.0, th + 4.0);
        blocks.push(Block { runs: centred(box_, &lines).into_iter().map(|mut r| { r.align = if lx < at[i].x { Align::End } else { Align::Start }; r }).collect(), ..block(format!("label-{i}"), Role::Node, Outline::Text, box_, format!("{n}: {} {} through it", fmt_value(through[i]), s.unit)) });
    }
    let mut legend = vec![(Swatch::Mark(2), format!("a flow: its width is its value, in {}", s.unit)), (Swatch::Mark(1), "a node, as tall as what passes through it".into())];
    if s.focal.is_some() {
        legend.push((Swatch::AccentBox, "the flow that matters".into()));
    }
    let mut f = finish(Notation::Sankey, &s.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "nodes", names.len(), 12, "merge small nodes");
    budget(&mut f.notes, "flows", s.flows.len(), 20, "merge small flows into Other");
    Ok(f)
}

// ---- Unit grid (#128) ----

/// Counted units by category, for [`unit_grid`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Units {
    /// The figure's title.
    pub title: String,
    /// What one square stands for: "1 % of respondents".
    pub each: String,
    /// (category, squares) in order.
    pub parts: Vec<(String, usize)>,
    /// The category that matters, by index into `parts`.
    pub focal: Option<usize>,
}

const UNIT: f32 = 16.0;
const PER_ROW: usize = 20;

/// Equal squares, filled in order category by category, row by row; each category a shade
/// and named with its count. Refused for more than 400 squares.
pub fn unit_grid(u: &Units) -> Result<Figure, String> {
    let total = u.parts.iter().fold(0usize, |a, p| a.saturating_add(p.1));
    if total == 0 || total > 400 {
        return Err(format!("a unit grid draws 1 to 400 squares, not {total}"));
    }
    let mut blocks = Vec::new();
    let mut k = 0;
    for (c, (name, n)) in u.parts.iter().enumerate() {
        let focal = u.focal == Some(c);
        for j in 0..*n {
            let (row, col) = (k / PER_ROW, k % PER_ROW);
            let at = r(col as f32 * (UNIT + 3.0), row as f32 * (UNIT + 3.0), UNIT, UNIT);
            blocks.push(Block { depth: SHADES[c % 4], accent: focal, ..block(format!("unit-{k}"), Role::Mark, Outline::Box, at, format!("{name}, {} of {n}", j + 1)) });
            k += 1;
        }
    }
    let rows = total.div_ceil(PER_ROW);
    let mut y = rows as f32 * (UNIT + 3.0) + 10.0;
    for (c, (name, n)) in u.parts.iter().enumerate() {
        let focal = u.focal == Some(c);
        let t = format!("{name}: {n} ({:.0} %)", *n as f64 / total as f64 * 100.0);
        let at = r(0.0, y, text_w(&t, 10.0, focal) + 4.0, 16.0);
        blocks.push(Block { runs: vec![run(at, t.clone(), 10.0, focal, Align::Start, Tone::Strong)], ..block(format!("part-{c}"), Role::Node, Outline::Text, at, format!("{t}{}", if focal { ", focal" } else { "" })) });
        y += 18.0;
    }
    let mut legend: Vec<(Swatch, String)> = u.parts.iter().enumerate().map(|(c, (name, _))| (Swatch::Mark(SHADES[c % 4]), name.clone())).collect();
    legend.insert(0, (Swatch::Box, format!("one square: {}", u.each)));
    if u.focal.is_some() {
        legend.push((Swatch::AccentBox, "the category that matters".into()));
    }
    let mut f = finish(Notation::UnitGrid, &u.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "categories", u.parts.len(), 4, "merge small categories into Other");
    Ok(f)
}

// ---- Fixtures ----

fn series(name: &str, values: &[f64]) -> Series {
    Series { name: name.into(), values: values.to_vec(), focal: false }
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// Support tickets by channel, two quarters.
pub fn tickets() -> Chart {
    let mut s = vec![series("Q1", &[420.0, 310.0, 180.0, 95.0]), series("Q2", &[380.0, 460.0, 150.0, 120.0])];
    s[1].focal = true;
    Chart { title: "Support tickets by channel".into(), unit: "tickets".into(), categories: names(&["Email", "Chat", "Phone", "Forum"]), series: s, focal: Some(1), elements: Vec::new() }
}

/// Monthly active users of three apps.
pub fn active_users() -> Chart {
    let mut s = vec![series("Web", &[12.0, 13.5, 15.0, 15.5, 17.0, 18.2]), series("iOS", &[6.0, 7.5, 9.0, 11.0, 13.0, 15.5]), series("Android", &[8.0, 8.2, 8.1, 8.6, 8.9, 9.3])];
    s[1].focal = true;
    Chart { title: "Monthly active users".into(), unit: "thousand".into(), categories: names(&["Jan", "Feb", "Mar", "Apr", "May", "Jun"]), series: s, focal: None, elements: Vec::new() }
}

/// Cities by cost and quality of life.
pub fn cities() -> Scatter {
    let d = |label: &str, x: f64, y: f64, group: &str| Dot { label: label.into(), x, y, group: group.into(), element: None };
    Scatter {
        title: "Cost and quality of life".into(),
        x_name: "monthly cost (€)".into(),
        y_name: "quality score".into(),
        dots: vec![d("Lisbon", 1800.0, 72.0, "South"), d("Madrid", 2100.0, 75.0, "South"), d("Rome", 2300.0, 68.0, "South"), d("Berlin", 2600.0, 78.0, "North"), d("Vienna", 2500.0, 86.0, "North"), d("Oslo", 3600.0, 84.0, "North"), d("Zurich", 4200.0, 88.0, "North"), d("Athens", 1600.0, 61.0, "South")],
        focal: Some(4),
    }
}

/// Two laptops on five qualities.
pub fn laptops() -> Chart {
    let mut s = vec![series("Model A", &[8.0, 6.0, 9.0, 5.0, 7.0]), series("Model B", &[6.0, 9.0, 6.0, 8.0, 6.0])];
    s[0].focal = true;
    Chart { title: "Laptop comparison".into(), unit: "points".into(), categories: names(&["Speed", "Battery", "Screen", "Weight", "Price"]), series: s, focal: None, elements: Vec::new() }
}

/// Bicycle rentals by month.
pub fn rentals() -> Chart {
    Chart { title: "Bike rentals by month".into(), unit: "rentals".into(), categories: names(&["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]), series: vec![series("2025", &[120.0, 140.0, 260.0, 480.0, 720.0, 900.0, 1100.0, 1040.0, 760.0, 420.0, 200.0, 130.0])], focal: Some(6), elements: Vec::new() }
}

/// Profit bridge from last year to this year.
pub fn profit_bridge() -> Chart {
    Chart { title: "Profit, last year to this year".into(), unit: "k€".into(), categories: names(&["Last year", "Price rise", "Volume", "Costs", "Currency"]), series: vec![series("bridge", &[480.0, 90.0, 60.0, -140.0, -30.0])], focal: Some(3), elements: Vec::new() }
}

/// Website visits by weekday and hour band.
pub fn visits() -> Heat {
    Heat {
        title: "Visits by day and time".into(),
        unit: "visits".into(),
        rows: names(&["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]),
        columns: names(&["0–6", "6–9", "9–12", "12–15", "15–18", "18–21", "21–24"]),
        values: vec![
            vec![12.0, 80.0, 150.0, 140.0, 130.0, 90.0, 40.0],
            vec![10.0, 85.0, 160.0, 150.0, 140.0, 95.0, 42.0],
            vec![11.0, 82.0, 170.0, 155.0, 138.0, 92.0, 41.0],
            vec![12.0, 79.0, 165.0, 152.0, 136.0, 99.0, 45.0],
            vec![14.0, 70.0, 140.0, 120.0, 100.0, 110.0, 60.0],
            vec![20.0, 30.0, 90.0, 120.0, 115.0, 105.0, 70.0],
            vec![18.0, 25.0, 70.0, 100.0, 95.0, 80.0, 50.0],
        ]
        .into_iter()
        .map(|r| r.into_iter().map(Some).collect())
        .collect(),
        focal: Some((2, 2)),
        row_elements: Vec::new(),
    }
}

/// A household's energy, source to use.
pub fn energy() -> Sankey {
    let f = |from: &str, to: &str, value: f64| Flow { from: from.into(), to: to.into(), value };
    Sankey {
        title: "Household energy".into(),
        unit: "kWh".into(),
        flows: vec![f("Solar", "Battery", 120.0), f("Solar", "Home", 180.0), f("Grid", "Home", 220.0), f("Battery", "Home", 110.0), f("Home", "Heating", 240.0), f("Home", "Appliances", 150.0), f("Home", "Car", 120.0)],
        focal: Some(4),
    }
}

/// A survey's answers, one square per respondent.
pub fn survey() -> Units {
    Units { title: "Would you recommend us?".into(), each: "one respondent".into(), parts: vec![("Yes".into(), 58), ("Maybe".into(), 27), ("No".into(), 15)], focal: Some(2) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::assert_clean;

    #[test]
    fn bars_and_dots_carry_their_elements() {
        let mut c = tickets();
        c.elements = vec![None, Some("urn:chat".into())];
        let b = bar(&c).unwrap();
        assert_eq!(b.block("bar-0-1").unwrap().source, Source::Element("urn:chat".into()));
        assert_eq!(b.block("bar-1-1").unwrap().source, Source::Element("urn:chat".into()));
        assert_eq!(b.block("bar-0-0").unwrap().source, Source::ViewOnly);
        assert_eq!(b.block("bar-0-3").unwrap().source, Source::ViewOnly, "elements may be shorter than the categories");
        let mut s = cities();
        s.dots[4].element = Some("urn:vienna".into());
        let f = scatter(&s).unwrap();
        assert_eq!(f.block("dot-4").unwrap().source, Source::Element("urn:vienna".into()));
        assert_eq!(f.block("dot-0").unwrap().source, Source::ViewOnly);
    }

    #[test]
    fn an_unknown_cell_is_not_zero_and_leaves_the_scale_alone() {
        let known = heatmap(&visits()).unwrap();
        let mut h = visits();
        h.values[0][0] = None; // 12, not the minimum (10)
        h.values[1][0] = None; // 10, the minimum
        h.row_elements = vec![Some("urn:mon".into())];
        let f = heatmap(&h).unwrap();
        let cell = f.block("cell-1-0").unwrap();
        assert_eq!(cell.name, "Tue, 0–6: unknown");
        assert_eq!(cell.runs[0].text, "?");
        assert!(cell.role != Role::Mark && cell.depth == 0, "no scale shade");
        // The scale now runs from 11 (Wed 0–6), not from zero or the unknown 10.
        assert!(f.legend.iter().any(|(_, l)| l.starts_with("11 to ")), "{:?}", f.legend);
        assert!(f.legend.iter().any(|(_, l)| l == "?: unknown, no value"));
        assert_eq!(f.block("cell-2-2").unwrap().depth, known.block("cell-2-2").unwrap().depth);
        assert_eq!(f.block("row-0").unwrap().source, Source::Element("urn:mon".into()));
        assert_eq!(f.block("cell-0-3").unwrap().source, Source::Element("urn:mon".into()));
        assert_eq!(f.block("cell-0-0").unwrap().source, Source::Element("urn:mon".into()));
        assert_eq!(f.block("row-1").unwrap().source, Source::ViewOnly);
        assert!(!known.legend.iter().any(|(_, l)| l.starts_with('?')), "nothing new when every value is known");
    }

    fn all() -> Vec<Figure> {
        vec![
            bar(&tickets()).unwrap(),
            line_chart(&active_users()).unwrap(),
            scatter(&cities()).unwrap(),
            radar(&laptops()).unwrap(),
            polar(&rentals()).unwrap(),
            waterfall(&profit_bridge()).unwrap(),
            heatmap(&visits()).unwrap(),
            sankey(&energy()).unwrap(),
            unit_grid(&survey()).unwrap(),
        ]
    }

    #[test]
    fn charts_are_clean_and_within_budget() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
    }

    #[test]
    fn marks_measure_their_values() {
        assert_eq!(nice(460.0), (100.0, 500.0));
        assert_eq!(nice(9.0), (2.0, 10.0));
        let b = bar(&tickets()).unwrap();
        let (email, chat) = (b.block("bar-0-0").unwrap().rect, b.block("bar-1-1").unwrap().rect);
        assert!((email.h / chat.h - 420.0 / 460.0).abs() < 0.01, "heights in proportion");
        assert!(b.block("bar-1-1").unwrap().accent && b.block("bar-1-1").unwrap().name == "Q2, Chat: 460 tickets, focal");
        let w = waterfall(&profit_bridge()).unwrap();
        assert!(w.block("step-5").unwrap().name.starts_with("End: end 460 k€"));
        assert!(w.block("step-3").unwrap().name.starts_with("Costs: decrease −140"));
        let p = polar(&rentals()).unwrap();
        let area = |id: &str| { let a = p.block(id).unwrap().rect; (a.w * a.h).sqrt() };
        assert!(area("wedge-6") > area("wedge-0"));
        let s = sankey(&energy()).unwrap();
        let home = s.block("node-2").unwrap().rect;
        assert!((home.h - s.block("node-0").unwrap().rect.h * 510.0 / 300.0).abs() < 1.0, "home carries 510 to solar's 300");
        let u = unit_grid(&survey()).unwrap();
        assert_eq!(u.blocks.iter().filter(|b| b.id.starts_with("unit-")).count(), 100);
        let mut cyc = energy();
        cyc.flows.push(Flow { from: "Car".into(), to: "Solar".into(), value: 1.0 });
        assert!(sankey(&cyc).is_err());
        let mut short = tickets();
        short.series[0].values.pop();
        assert!(bar(&short).is_err());
    }

    #[test]
    fn a_unit_grid_refuses_counts_that_overflow() {
        let u = Units { parts: vec![("Many".into(), usize::MAX), ("Few".into(), 2)], ..survey() };
        assert!(unit_grid(&u).is_err());
    }
}
