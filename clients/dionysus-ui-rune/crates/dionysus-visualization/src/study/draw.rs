//! Lays a [`Study`] out as a [`Figure`]: one sheet of text, plots and the existing layouts under
//! each other. Text and readouts are [`Role::Band`], so a renderer that fades what a selection
//! does not reach fades only the model.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::architecture::{self, Align, Block, Component, Head, Link, Outline, Reach, Role, Scope, Source, Swatch, Tone, Wire, finish, label_w, r, run, text_w, wrap};
use crate::charts::{PLOT_H, nice, text, value_axis};
use crate::hierarchy::fmt_value;
use crate::kit::{block, line, pill};
use crate::{Point, Rect, pt};

/// Room for a plot's value labels.
const LEFT: f32 = 64.0;
const GAP: f32 = 12.0;
/// The size of ordinary text.
const TEXT: f32 = 10.5;

/// How the nth scenario or curve is told apart without colour: its mark's outline and shade, and
/// whether its line is dashed.
fn look(i: usize) -> (Outline, usize, bool) {
    match i % 4 {
        0 => (Outline::Ellipse, 1, false),
        1 => (Outline::Diamond, 1, true),
        2 => (Outline::Box, 0, false),
        _ => (Outline::Diamond, 2, false),
    }
}

fn mark(id: String, i: usize, c: Point, size: f32, firm: bool, accent: bool, name: String) -> Block {
    let (shape, shade, _) = look(i);
    // Hollow, not dashed: dashes this small do not read.
    let depth = if firm { shade } else { 3 };
    // A diamond of the same box looks smaller than a square.
    let s = if shape == Outline::Diamond { size + 2.0 } else { size };
    Block { depth, accent, ..block(id, Role::Mark, shape, r(c.x - s / 2.0, c.y - s / 2.0, s, s), name) }
}

/// Values a measurement, an experiment or a computation gave, as opposed to a choice.
fn firm(e: Evidence) -> bool {
    !matches!(e, Evidence::Assumption | Evidence::Default)
}

/// `v` with up to two decimals, as many as it has.
fn auto(v: f64, unit: &str) -> String {
    let d = (0..2).find(|d| ((v * 10f64.powi(*d)).round() - v * 10f64.powi(*d)).abs() < 1e-6).unwrap_or(2);
    say(v, d as usize, unit)
}

type Words = (String, bool, Tone);

struct Sheet {
    w: f32,
    y: f32,
    n: usize,
    blocks: Vec<Block>,
    wires: Vec<Wire>,
    legend: Vec<(Swatch, String)>,
    notes: Vec<String>,
    reach: BTreeMap<String, Reach>,
}

/// `words` wrapped in a block `w` wide at (x, y), as high as they need.
#[allow(clippy::too_many_arguments)] // one call per paragraph; a struct would only rename them
fn wrapped(id: String, source: Source, x: f32, y: f32, w: f32, words: &[Words], size: f32, name: String) -> Block {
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
    fn new(f: &Focus) -> Sheet {
        Sheet { w: f.width.max(320.0), y: 0.0, n: 0, blocks: Vec::new(), wires: Vec::new(), legend: Vec::new(), notes: Vec::new(), reach: BTreeMap::new() }
    }

    fn narrow(&self) -> bool {
        self.w < NARROW
    }

    fn explain(&mut self, s: Swatch, words: &str) {
        if !self.legend.iter().any(|(_, w)| w == words) {
            self.legend.push((s, words.to_owned()));
        }
    }

    fn para(&mut self, words: &str, size: f32, bold: bool, tone: Tone) {
        self.n += 1;
        let b = wrapped(format!("text/{}", self.n), Source::ViewOnly, 0.0, self.y, self.w, &[(words.to_owned(), bold, tone)], size, words.to_owned());
        self.y += b.rect.h + 4.0;
        self.blocks.push(b);
    }

    /// One line of text that stands for `source`.
    fn row(&mut self, id: String, source: Source, x: f32, words: String, bold: bool) {
        let b = wrapped(id, source, x, self.y, self.w - x, &[(words.clone(), bold, Tone::Strong)], TEXT, words);
        self.y += b.rect.h + 4.0;
        self.blocks.push(b);
    }

    /// Bold words in a frame no wider than they need.
    fn boxed(&mut self, id: String, words: String, size: f32, tone: Tone) -> &mut Block {
        let lines = wrap(&words, ((self.w - 17.0) / 1.06 / text_w("x", size, true)).floor() as usize);
        let h = (size * 1.5).ceil();
        let at = r(0.0, self.y, (lines.iter().map(|l| text_w(l, size, true)).fold(0.0, f32::max) * 1.06 + 17.0).ceil(), lines.len() as f32 * h + 6.0);
        let runs = lines.into_iter().enumerate().map(|(i, l)| run(r(8.0, at.y + 3.0 + i as f32 * h, at.w - 16.0, h), l, size, true, Align::Start, tone)).collect();
        self.y += at.h + 6.0;
        self.blocks.push(Block { runs, ..block(id, Role::Band, Outline::Box, at, words) });
        self.blocks.last_mut().expect("just pushed")
    }

    /// The tag that says what the part under it claims to be; a hypothesis is dashed.
    fn tag(&mut self, s: Standing, words: &str) {
        self.n += 1;
        let words = if words.is_empty() { s.word().to_owned() } else { format!("{}: {words}", s.word()) };
        let hypothesis = s == Standing::Hypothesis;
        self.boxed(format!("standing/{}", self.n), words, 10.0, if hypothesis { Tone::Warn } else { Tone::Strong }).dashed = hypothesis;
    }

    /// Another layout's blocks and wires, moved by (dx, dy), with `prefix` before their ids.
    fn put(&mut self, f: Figure, dx: f32, dy: f32, prefix: &str) {
        let shift = |p: &mut Point| (p.x, p.y) = (p.x + dx, p.y + dy);
        let moved = |a: &mut Rect| (a.x, a.y) = (a.x + dx, a.y + dy);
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

    /// `f` under what is there.
    fn under(&mut self, f: Figure) {
        let b = f.bounds;
        self.put(f, -b.x, self.y - b.y, "");
        self.y += b.h + GAP;
    }

    /// The legend goes on the sheet: a view's own legend floats over the drawing and would hide
    /// part of a sheet this long.
    fn finish(mut self, n: Notation, title: &str) -> Figure {
        let legend = std::mem::take(&mut self.legend);
        if !legend.is_empty() {
            self.y += GAP;
            self.para("Legend", TEXT, true, Tone::Strong);
        }
        let columns = if self.narrow() { 1 } else { 2 };
        let w = (self.w / columns as f32).floor();
        for (i, pair) in legend.chunks(columns).enumerate() {
            let mut h = 0f32;
            for (j, (swatch, words)) in pair.iter().enumerate() {
                let (id, x, y) = (format!("legend/{i}/{j}"), j as f32 * w, self.y);
                let text = wrapped(format!("{id}/words"), Source::ViewOnly, x + 36.0, y, w - 44.0, &[(words.clone(), false, Tone::Weak)], 10.0, words.clone());
                h = h.max(text.rect.h);
                self.blocks.push(text);
                let (at, mid) = (r(x, y + 2.0, 26.0, 10.0), y + 7.0);
                let shown = |depth, dashed, accent| Block { depth, dashed, accent, ..block(id.clone(), Role::Mark, Outline::Box, at, words.clone()) };
                match swatch {
                    Swatch::Line | Swatch::Dashed | Swatch::AccentLine | Swatch::CircleLine => {
                        self.wires.push(Wire { dashed: *swatch == Swatch::Dashed, accent: *swatch == Swatch::AccentLine, ..line(id, vec![pt(x, mid), pt(x + 26.0, mid)], Head::None, words.clone()) });
                    }
                    Swatch::Mark(d) => self.blocks.push(shown(*d, false, false)),
                    Swatch::StrongBox => self.blocks.push(shown(2, false, false)),
                    _ => self.blocks.push(shown(3, *swatch == Swatch::DashedBox, *swatch == Swatch::AccentBox)),
                }
            }
            self.y += h + 4.0;
        }
        let mut f = finish(n, title, self.blocks, self.wires, Vec::new());
        (f.notes, f.reach) = (self.notes, self.reach);
        f
    }
}

// ---- The plot ----

struct Trace {
    id: String,
    name: String,
    look: usize,
    accent: bool,
    /// (x, y, whether the value is firm); no y is a gap in the line.
    points: Vec<(f64, Option<f64>, bool)>,
    marks: bool,
    directed: bool,
}

/// A vertical line at a named place; no label where a plot above has it.
struct Post {
    id: String,
    at: f64,
    label: String,
    accent: bool,
    /// Only its two ends are drawn: a curve may run straight up at this place.
    stub: bool,
}

struct Plot {
    w: f32,
    h: f32,
    /// The horizontal axis: from, to, a tick every.
    x: (f64, f64, f64),
    unit: String,
    x_unit: String,
    traces: Vec<Trace>,
    /// (x, low, high); `None` is a gap.
    band: Vec<Option<(f64, f64, f64)>>,
    band_name: String,
    target: Option<(f64, String)>,
    posts: Vec<Post>,
    span: Option<(String, f64, f64)>,
}

/// The stretches of `v` without a gap.
fn stretches<T>(v: impl Iterator<Item = Option<T>>) -> Vec<Vec<T>> {
    let mut out = vec![Vec::new()];
    for x in v {
        match x {
            Some(x) => out.last_mut().expect("never empty").push(x),
            None => out.push(Vec::new()),
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The plot with its origin at (0, 0): value labels left of it, posts' labels over it. Zero is
/// always on the value axis.
fn plot(p: &Plot) -> Figure {
    let values = p.traces.iter().flat_map(|t| t.points.iter().filter_map(|q| q.1)).chain(p.band.iter().flatten().flat_map(|b| [b.1, b.2])).chain(p.target.iter().map(|t| t.0));
    let (low, high) = values.fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
    let step = nice(high - low).0;
    let lo = (low / step).floor() * step;
    let top = ((high / step).ceil() * step).max(lo + step);
    let (mut blocks, mut wires) = (Vec::new(), Vec::new());
    let x = |v: f64| ((v - p.x.0) / (p.x.1 - p.x.0)) as f32 * p.w;
    let y = |v: f64| p.h - ((v - lo) / (top - lo)) as f32 * p.h;
    if let Some((name, a, b)) = &p.span {
        blocks.push(Block { depth: 1, ..block("span", Role::Scope, Outline::Box, r(x(*a), 0.0, x(*b) - x(*a), p.h), format!("{name}: from {a} to {b}")) });
    }
    for (k, s) in stretches(p.band.iter().copied()).into_iter().enumerate() {
        let edge = s.iter().map(|b| pt(x(b.0), y(b.2))).chain(s.iter().rev().map(|b| pt(x(b.0), y(b.1))));
        let poly: Vec<Point> = edge.collect();
        let (a, b) = poly.iter().fold((poly[0], poly[0]), |(a, b), q| (pt(a.x.min(q.x), a.y.min(q.y)), pt(b.x.max(q.x), b.y.max(q.y))));
        blocks.push(Block { depth: 1, ..block(format!("band-{k}"), Role::Scope, Outline::Polygon(poly), r(a.x, a.y, b.x - a.x, b.y - a.y), p.band_name.clone()) });
    }
    value_axis(&mut blocks, &mut wires, p.w, p.h, lo, top, step, &p.unit);
    // Ticks instead of dashed grid lines: a dashed line here is a series.
    for w in wires.iter_mut().filter(|w| w.dashed) {
        w.dashed = false;
        w.points = vec![pt(-5.0, w.points[0].y), pt(0.0, w.points[0].y)];
    }
    let mut v = p.x.0;
    let mut i = 0;
    while v <= p.x.1 + p.x.2 * 1e-6 {
        let label = fmt_value(v);
        let tw = text_w(&label, 9.0, false) + 4.0;
        blocks.push(text(format!("xtick-{i}"), r(x(v) - tw / 2.0, p.h + 9.0, tw, 14.0), &label, 9.0, false, Align::Middle, Tone::Weak, format!("{} {label}", p.x_unit)));
        v += p.x.2;
        i += 1;
    }
    if let Some((v, name)) = &p.target {
        wires.push(line("target", vec![pt(0.0, y(*v)), pt(p.w, y(*v))], Head::None, name.clone()));
        let tw = text_w(name, 9.0, true) + 4.0;
        blocks.push(text("target-label", r(2.0, y(*v) + 1.0, tw, 13.0), name, 9.0, true, Align::Start, Tone::Strong, name.clone()));
    }
    let mut row = 0;
    for q in &p.posts {
        let up = if q.label.is_empty() { 0.0 } else { 14.0 * row as f32 + 2.0 };
        let name = if q.label.is_empty() { &q.id } else { &q.label };
        let mut stroke = |id: String, a: f32, b: f32| wires.push(Wire { accent: q.accent, ..line(id, vec![pt(x(q.at), a), pt(x(q.at), b)], Head::None, name.clone()) });
        if q.stub {
            stroke(q.id.clone(), -up, 6.0);
            stroke(format!("{}-foot", q.id), p.h - 6.0, p.h + 6.0);
        } else {
            stroke(q.id.clone(), -up, p.h);
        }
        if !q.label.is_empty() {
            let tw = text_w(&q.label, 9.0, true) + 4.0;
            let left = (x(q.at) - tw / 2.0).clamp(0.0, (p.w - tw).max(0.0));
            blocks.push(text(format!("{}-label", q.id), r(left, -up - 14.0, tw, 14.0), &q.label, 9.0, true, Align::Middle, Tone::Strong, q.label.clone()));
            row += 1;
        }
    }
    for t in &p.traces {
        for (k, s) in stretches(t.points.iter().map(|q| q.1.map(|v| pt(x(q.0), y(v))))).into_iter().enumerate() {
            let head = if t.directed { Head::Arrow } else { Head::None };
            wires.push(Wire { dashed: look(t.look).2, accent: t.accent, ..line(format!("{}-{k}", t.id), s, head, t.name.clone()) });
        }
        for (k, (a, v, firm)) in t.points.iter().enumerate().filter(|_| t.marks) {
            if let Some(v) = v {
                blocks.push(mark(format!("{}-at-{k}", t.id), t.look, pt(x(*a), y(*v)), 7.0, *firm, t.accent, format!("{}, {} {}: {}", t.name, p.x_unit, fmt_value(*a), fmt_value(*v))));
            }
        }
    }
    finish(Notation::Line, "", blocks, wires, Vec::new())
}

/// The room a plot's post labels take above it.
fn headroom(posts: &[Post]) -> f32 {
    posts.iter().filter(|q| !q.label.is_empty()).count() as f32 * 14.0 + 6.0
}

/// Months count in half years, everything else in round numbers.
fn tick(unit: &str, span: f64) -> f64 {
    if unit.eq_ignore_ascii_case("month") { 6.0 * (span / 60.0).ceil().max(1.0) } else { nice(span).0 }
}

// ---- The parts of a sheet ----

fn when(s: &Study, at: f64) -> String {
    format!("{} {}", s.clock.unit, fmt_value(at))
}

fn head(sheet: &mut Sheet, s: &Study, f: &Focus, title: &str, standing: Standing) {
    sheet.para(title, 15.0, true, Tone::Strong);
    sheet.tag(standing, "");
    sheet.para(&s.caution, 11.0, true, Tone::Warn);
    for (i, x) in s.scenarios.iter().enumerate() {
        let on = x.id == f.scenario;
        let runs = x.runs.map_or("number of runs not reported".into(), |n| format!("{n} runs"));
        let failed = x.failed.map_or("failed runs not reported".into(), |n| format!("{n} failed"));
        sheet.blocks.push(mark(format!("key/{}", x.id), i, pt(6.0, sheet.y + 8.0), 8.0, true, on, format!("Mark of {}", x.name)));
        sheet.row(format!("scenario/{}", x.id), Source::Element(x.id.clone()), 18.0, format!("{}{}: {runs}, {failed}", x.name, if on { " (selected)" } else { "" }), on);
    }
    let name = s.scenario(&f.scenario).map_or("none", |x| x.name.as_str());
    sheet.para(&format!("Selected: {name}, {}. Start ({} 0): {}.", when(s, f.at), s.clock.unit, s.clock.start), TEXT, false, Tone::Strong);
    sheet.y += 4.0;
}

fn foot(sheet: &mut Sheet, s: &Study) {
    sheet.para(&format!("Source: {} Model {}, version {}, {}.", s.provenance, s.id, s.version, s.made), 9.5, false, Tone::Weak);
}

/// These KPIs under each other on one time axis, each with every scenario's readout at the
/// cursor and its whole-run peak.
fn panels(sheet: &mut Sheet, s: &Study, f: &Focus, ids: &[&str]) {
    let marked = f.element.as_ref().map(|e| s.linked(e)).unwrap_or_default();
    let narrow = sheet.narrow();
    let pw = if narrow { sheet.w - LEFT - 8.0 } else { ((sheet.w - LEFT) * 0.58).floor() };
    let unit = s.clock.unit.as_str();
    let mut first = true;
    for k in ids.iter().filter_map(|id| s.kpi(id)) {
        // The KPI's name selects it.
        let on = f.element.is_none() && f.kpi.as_deref() == Some(&k.id);
        let bound = marked.contains(&k.id);
        let note = if k.note.is_empty() { String::new() } else { format!(", {}", k.note) };
        let state = if on { " · selected" } else if bound { " · linked to the selected element" } else { "" };
        let b = sheet.boxed(k.id.clone(), format!("{} ({}){note}{state}", k.name, k.unit), 11.0, Tone::Strong);
        (b.source, b.accent) = (Source::Element(k.id.clone()), on || bound);
        if s.scenarios.iter().all(|x| s.samples(&x.id, &k.id).iter().all(|p| p.value.is_none())) {
            let b = sheet.boxed(format!("{}/unknown", k.id), format!("? Unknown: no values supplied for {}, so none is drawn.", k.name.to_lowercase()), TEXT, Tone::Warn);
            (b.source, b.dashed) = (Source::Element(k.id.clone()), true);
            sheet.y += GAP;
            sheet.explain(Swatch::DashedBox, "dashed box with ?: unknown, not zero");
            continue;
        }
        let traces = s.scenarios.iter().enumerate().map(|(i, x)| Trace {
            id: format!("line-{}", x.id),
            name: format!("{}, {}", k.name, x.name),
            look: i,
            accent: x.id == f.scenario,
            points: s.samples(&x.id, &k.id).iter().map(|p| (p.at, p.value, firm(p.evidence))).collect(),
            marks: true,
            directed: false,
        });
        let band: Vec<_> = if f.bands { s.samples(&f.scenario, &k.id).iter().map(|p| p.band.map(|b| (p.at, b.p10, b.p90))).collect() } else { Vec::new() };
        if band.iter().any(Option::is_some) {
            sheet.explain(Swatch::Box, "shaded area: P10–P90 of the selected scenario");
        }
        let label = |t: String| if first { t } else { String::new() };
        let mut posts = vec![Post { id: "cursor".into(), at: f.at, label: label(format!("cursor, {}", when(s, f.at))), accent: true, stub: false }];
        if let Some(d) = s.deadline.as_ref().filter(|d| d.kpi == k.id) {
            posts.push(Post { id: "deadline".into(), at: d.at, label: format!("deadline{} {}", if d.about { " ≈" } else { "," }, when(s, d.at)), accent: false, stub: false });
        }
        let p = Plot {
            w: pw,
            h: 126.0,
            x: (0.0, s.clock.horizon, tick(unit, s.clock.horizon)),
            unit: String::new(),
            x_unit: unit.to_owned(),
            traces: traces.collect(),
            band,
            band_name: format!("P10–P90 band of {}", s.scenario(&f.scenario).map_or("", |x| x.name.as_str())),
            target: k.target.map(|t| (t, format!("target {}", k.say(t)))),
            posts,
            span: None,
        };
        let top = sheet.y + headroom(&p.posts);
        sheet.put(plot(&p), LEFT, top, &format!("{}/", k.id));
        // Readouts: beside the plot, or under it.
        let (rx, mut ry) = if narrow { (18.0, top + p.h + 28.0) } else { (LEFT + pw + 34.0, sheet.y) };
        for (i, x) in s.scenarios.iter().enumerate() {
            let on = x.id == f.scenario;
            let now = s.sample(&x.id, &k.id, f.at).and_then(|p| p.value.map(|v| (v, p)));
            let value = match now {
                Some((v, p)) => {
                    let band = p.band.map(|b| {
                        let own = if b.evidence == p.evidence { String::new() } else { format!(" ({})", b.evidence.word()) };
                        format!(", P10–P90 {:.*}–{:.*}{own}", k.decimals, b.p10, k.decimals, b.p90)
                    });
                    format!("{} ({}){}", k.say(v), p.evidence.word(), band.unwrap_or_default())
                }
                None => format!("unknown at {}", when(s, f.at)),
            };
            let peak = s.peak(&x.id, k).map(|(at, v)| format!("whole-run {} {} at {}", if k.peak == Peak::High { "peak" } else { "low" }, k.say(v), when(s, at)));
            let mut lines = vec![(x.name.clone(), on, Tone::Weak), (value.clone(), true, if now.is_none() { Tone::Warn } else { Tone::Strong })];
            lines.extend(peak.clone().map(|p| (p, false, Tone::Weak)));
            let name = format!("{}, {}, {}: {value}; {}", k.name, x.name, when(s, f.at), peak.unwrap_or("no whole-run peak".into()));
            sheet.blocks.push(mark(format!("{}/{}/mark", k.id, x.id), i, pt(rx - 10.0, ry + 7.0), 8.0, true, on, format!("Mark of {}", x.name)));
            let b = wrapped(format!("{}/{}", k.id, x.id), Source::Element(x.id.clone()), rx, ry, sheet.w - rx, &lines, 9.5, name);
            ry += b.rect.h + 5.0;
            sheet.blocks.push(b);
        }
        sheet.y = (top + p.h + 26.0).max(ry) + GAP;
        first = false;
    }
    sheet.explain(Swatch::AccentLine, "accent: the selected scenario, and the cursor");
    let used = |yes: bool| s.series.iter().filter(|x| ids.contains(&x.kpi.as_str())).flat_map(|x| &x.samples).any(|p| p.value.is_some() && firm(p.evidence) == yes);
    if used(true) {
        sheet.explain(Swatch::Mark(1), "filled mark: observed, synthetic or derived");
    }
    if used(false) {
        sheet.explain(Swatch::Mark(3), "hollow mark: an assumption or a default");
    }
}

fn deadline(sheet: &mut Sheet, s: &Study) {
    let Some(d) = &s.deadline else { return };
    let about = if d.about { "about " } else { "" };
    sheet.para(&format!("Deadline test: {}. Judged by the host on each run at the deadline ({about}{}), not read from the nearest plotted {}.", d.name, when(s, d.at), s.clock.unit), TEXT, true, Tone::Strong);
    for x in &s.scenarios {
        let met = d.met.iter().find(|m| m.0 == x.id).and_then(|m| m.1);
        let of = x.runs.map_or(String::new(), |n| format!(" of {n}"));
        let words = match met {
            Some(0) => format!("{}: not met in any{of} runs", x.name),
            Some(m) => format!("{}: met in {m}{of} runs", x.name),
            None => format!("{}: not reported", x.name),
        };
        sheet.para(&words, TEXT, false, if met.is_some() { Tone::Strong } else { Tone::Warn });
    }
    sheet.y += 6.0;
}

/// The model, or the part with `ids`, with each level at the cursor beside its element's name.
fn part(s: &Study, f: &Focus, ids: &BTreeSet<String>) -> Landscape {
    let mut l = if f.full { s.model.clone() } else { s.fragment(ids) };
    // The sheet has the title.
    l.title.clear();
    for c in &mut l.components {
        let Some((p, unit)) = s.level(&c.id, &f.scenario, f.at) else { continue };
        let now = p.value.map_or("unknown".into(), |v| format!("{} ({})", auto(v, unit), p.evidence.word()));
        if c.kind == "stock" { c.note = now } else { c.name = format!("{}: {now}", c.name) }
    }
    l
}

/// Marks the selected element, and in the whole model the KPI's elements, in words too.
fn highlight(sheet: &mut Sheet, s: &Study, f: &Focus) {
    let selected = f.element.as_deref();
    let kpi = f.kpi.as_deref().and_then(|k| s.kpi(k)).filter(|_| f.full);
    for b in &mut sheet.blocks {
        let Source::Element(id) = &b.source else { continue };
        if selected == Some(id) {
            b.accent = true;
            b.name += ", selected";
        } else if let Some(k) = kpi.filter(|k| k.binds.contains(id)) {
            sheet.reach.insert(b.id.clone(), Reach::Uses);
            b.name += &format!(", linked to {}", k.name);
        }
    }
    for w in sheet.wires.iter_mut().filter(|w| w.source.id().is_some() && w.source.id() == selected) {
        w.accent = true;
        w.name += ", selected";
    }
    if let Some(k) = kpi.filter(|k| !k.binds.is_empty()) {
        let names: Vec<String> = k.binds.iter().filter_map(|b| s.model.component(b)).map(|c| c.name.clone()).collect();
        sheet.explain(Swatch::Reach(Reach::Uses), &format!("linked to {}", k.name));
        sheet.para(&format!("Linked to {}: {}.", k.name, names.join(", ")), TEXT, false, Tone::Strong);
    }
    if selected.is_some() {
        sheet.explain(Swatch::AccentBox, "the selected element");
    }
}

fn link_word(l: &Landscape, k: &Link) -> String {
    let how = match k.kind.as_str() {
        "flow" => "material",
        "influence" => "information",
        other => other,
    };
    let more = [how, k.label.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    format!("{} → {}{}", l.name(&k.from), l.name(&k.to), if more.is_empty() { String::new() } else { format!(" ({more})") })
}

/// The narrow form of any landscape: its scopes, elements and outgoing links as rows.
fn listed(sheet: &mut Sheet, l: &Landscape) {
    fn element(sheet: &mut Sheet, l: &Landscape, c: &Component, at: f32) {
        let kind = if c.kind == "cloud" { "outside the model" } else { c.kind.as_str() };
        let more = [kind, c.tag.as_str(), c.note.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        sheet.row(c.id.clone(), Source::Element(c.id.clone()), at, if more.is_empty() { c.name.clone() } else { format!("{} ({more})", c.name) }, true);
        for k in l.links.iter().filter(|k| k.from == c.id) {
            sheet.row(k.id.clone(), Source::Relationship(k.id.clone()), at + 12.0, link_word(l, k), false);
        }
    }
    fn scope(sheet: &mut Sheet, l: &Landscape, s: &Scope, at: f32) {
        let more = if s.note.is_empty() { String::new() } else { format!(": {}", s.note) };
        sheet.row(s.id.clone(), Source::Element(s.id.clone()), at, format!("▸ {}{more}", s.name), true);
        l.components.iter().filter(|c| c.scope.as_deref() == Some(&s.id)).for_each(|c| element(sheet, l, c, at + 12.0));
        l.scopes.iter().filter(|x| x.parent.as_deref() == Some(&s.id)).for_each(|x| scope(sheet, l, x, at + 12.0));
    }
    l.components.iter().filter(|c| c.scope.is_none()).for_each(|c| element(sheet, l, c, 0.0));
    l.scopes.iter().filter(|s| s.parent.is_none()).for_each(|s| scope(sheet, l, s, 0.0));
    sheet.y += GAP;
}

/// `l` in its notation, or as a list where the sheet is narrow.
fn structure(sheet: &mut Sheet, n: Notation, l: &Landscape) -> Result<(), String> {
    if sheet.narrow() {
        listed(sheet, l);
    } else {
        let mut f = architecture::figure(n, l)?;
        for (_, words) in &mut f.legend {
            // The notation's own words are about software.
            let plain = match words.as_str() {
                "request or data flow" => "arrow: what acts on what, as labelled",
                "external system" => "dashed box: outside the system",
                "scope" => "a box around others: it contains them",
                "zone or trust boundary" => "dashed frame: a boundary",
                _ => continue,
            };
            *words = plain.into();
        }
        sheet.under(f);
    }
    Ok(())
}

/// The model's part `l` with ‖ on every delayed link: the delay's own, or the one its element
/// feeds.
fn stocks(sheet: &mut Sheet, s: &Study, l: &Landscape) -> Result<(), String> {
    if sheet.narrow() {
        listed(sheet, l);
    } else {
        let mut f = architecture::figure(Notation::StockFlow, l)?;
        for x in s.relations.iter().filter(|x| x.delay.is_some()) {
            let Some(w) = l.links.iter().find(|k| k.id == x.id).or_else(|| l.links.iter().find(|k| k.from == x.id)).and_then(|k| f.wires.iter().position(|w| w.id == k.id)) else { continue };
            if badge(&mut f, w, "‖") {
                sheet.explain(Swatch::Line, "‖ on a line: a delay");
            }
        }
        sheet.under(f);
    }
    for (x, d) in s.relations.iter().filter_map(|x| Some((x, x.delay.as_ref()?))) {
        // Named from the model: the drawn part's names carry the level at the cursor.
        let drawn = l.component(&x.id).is_some() || l.links.iter().any(|k| k.id == x.id);
        if let Some(name) = s.model.component(&x.id).map(|c| c.name.clone()).or_else(|| s.model.links.iter().find(|k| k.id == x.id).map(|k| link_word(&s.model, k))).filter(|_| drawn) {
            sheet.para(&format!("‖ Delay, {name}: {d} ({}).", x.evidence.word()), TEXT, false, Tone::Strong);
        }
    }
    Ok(())
}

/// What is known about the selected element or link: equation, delay, sign, inputs and links.
fn details(sheet: &mut Sheet, s: &Study, f: &Focus) {
    let m = &s.model;
    let Some(id) = f.element.as_deref() else {
        sheet.para("Select an element of the model for its equation, assumptions and links.", TEXT, false, Tone::Weak);
        return;
    };
    let link = m.links.iter().find(|l| l.id == id);
    let name = link.map_or_else(|| m.name(id), |l| link_word(m, l));
    let kpis: Vec<&str> = s.kpis_of(id).iter().map(|k| k.name.as_str()).collect();
    sheet.para(&format!("{name}. Linked KPIs: {}. ID: {id}.", if kpis.is_empty() { "none".into() } else { kpis.join(", ") }), 11.5, true, Tone::Strong);
    match s.relations.iter().find(|x| x.id == id) {
        Some(x) => {
            let sign = match x.polarity {
                Some(Polarity::Positive) => " Sign: +.",
                Some(Polarity::Negative) => " Sign: −.",
                None => "",
            };
            let delay = x.delay.as_ref().map_or(String::new(), |d| format!(" Delay: {d}."));
            sheet.para(&format!("{}.{delay}{sign} ({}: {})", x.equation, x.evidence.word(), x.source), TEXT, false, Tone::Strong);
        }
        None => sheet.para("Equation: not supplied.", TEXT, false, Tone::Warn),
    }
    if m.component(id).is_some_and(|c| c.kind == "stock" || c.kind == "flow") && s.level(id, &f.scenario, f.at).is_none() {
        sheet.para("Its course over time: not supplied, so no level is shown.", TEXT, false, Tone::Warn);
    }
    let rows: Vec<Row> = s.inputs.iter().filter(|i| i.element.as_deref() == Some(id)).map(|i| input_row(s, i)).collect();
    readings(sheet, &rows);
    for k in m.links.iter().filter(|k| k.from == id || k.to == id) {
        sheet.row(format!("link/{}", k.id), Source::Relationship(k.id.clone()), 12.0, link_word(m, k), false);
    }
    sheet.y += 6.0;
}

// ---- Values compared by length ----

struct Row {
    id: String,
    source: Source,
    group: String,
    name: String,
    unit: String,
    value: Value,
}

fn input_row(s: &Study, i: &Input) -> Row {
    let of = i.scenario.as_deref().and_then(|x| s.scenario(x)).map_or(String::new(), |x| format!(", {}", x.name));
    Row { id: i.id.clone(), source: i.element.clone().map_or(Source::ViewOnly, Source::Element), group: String::new(), name: format!("{}{of}", i.name), unit: i.unit.clone(), value: i.value.clone() }
}

fn reading_rows(v: &[Reading]) -> Vec<Row> {
    v.iter().map(|x| Row { id: x.id.clone(), source: Source::ViewOnly, group: x.group.clone(), name: x.name.clone(), unit: x.unit.clone(), value: x.value.clone() }).collect()
}

/// A row each: name, a bar on its group's scale, the value, its evidence, source and range. A
/// missing value is a dashed box with a question mark, never a bar of no length.
fn readings(sheet: &mut Sheet, rows: &[Row]) {
    let narrow = sheet.narrow();
    let (nw, bw) = if narrow { (sheet.w, sheet.w - 8.0) } else { ((sheet.w * 0.27).floor(), (sheet.w * 0.22).floor()) };
    let mut group = "";
    for x in rows {
        if x.group != group {
            sheet.para(&x.group, 11.0, true, Tone::Strong);
            group = &x.group;
        }
        let v = &x.value;
        let said = v.amount.map_or("unknown".to_owned(), |a| auto(a, &x.unit));
        let range = v.range.map_or(String::new(), |(a, b)| format!(", range {} to {}", auto(a, ""), auto(b, &x.unit)));
        let words = format!("{said} · {}{range}; {}", v.evidence.word(), v.source);
        let full = format!("{}: {words}", x.name);
        let name = wrapped(x.id.clone(), x.source.clone(), 0.0, sheet.y, nw - 8.0, &[(x.name.clone(), false, Tone::Strong)], TEXT, full.clone());
        let (bx, by) = if narrow { (0.0, sheet.y + name.rect.h + 2.0) } else { (nw, sheet.y + 1.0) };
        // Only a group shares a scale: ungrouped values have nothing to be compared with.
        let max = rows.iter().filter(|y| !x.group.is_empty() && y.group == x.group && y.unit == x.unit).filter_map(|y| y.value.amount).fold(0.0, f64::max);
        let bar = match v.amount {
            None => {
                let at = r(bx, by, bw, 15.0);
                Some(Block { dashed: true, runs: vec![run(at, "?", 10.0, true, Align::Middle, Tone::Warn)], ..block(format!("{}/bar", x.id), Role::Mark, Outline::Box, at, format!("{}: unknown", x.name)) })
            }
            Some(a) if a > 0.0 && max > 0.0 => Some(Block { depth: 1, dashed: !firm(v.evidence), ..block(format!("{}/bar", x.id), Role::Mark, Outline::Box, r(bx, by, ((a / max) as f32 * bw).max(2.0), 15.0), full.clone()) }),
            _ => None,
        };
        // Alone it has no bar, but its range shows how wide it may be off.
        if let (None, Some(a), Some((low, high))) = (&bar, v.amount, v.range)
            && low >= 0.0
            && high > 0.0
        {
            let at = |v: f64| bx + (v / high) as f32 * bw;
            sheet.blocks.push(Block { depth: 3, ..block(format!("{}/range", x.id), Role::Mark, Outline::Box, r(at(low), by + 4.0, at(high) - at(low), 7.0), format!("{}: range", x.name)) });
            sheet.blocks.push(Block { depth: 1, ..block(format!("{}/bar", x.id), Role::Mark, Outline::Box, r(at(a) - 2.5, by, 5.0, 15.0), full.clone()) });
            sheet.explain(Swatch::Mark(3), "hollow span: the range, with the value marked on it");
        }
        let ranged = bar.is_none() && v.range.is_some();
        let (tx, ty) = if narrow { (0.0, if ranged || bar.is_some() { by + 18.0 } else { by }) } else { (nw + bw + 14.0, sheet.y) };
        let tone = if v.amount.is_none() { Tone::Warn } else { Tone::Strong };
        let value = wrapped(format!("{}/value", x.id), Source::ViewOnly, tx, ty, sheet.w - tx, &[(words, false, tone)], TEXT, full);
        sheet.y = (name.rect.y + name.rect.h).max(value.rect.y + value.rect.h) + 7.0;
        if v.amount.is_none() {
            sheet.explain(Swatch::DashedBox, "dashed box with ?: unknown, not zero");
        } else if bar.is_some() && firm(v.evidence) {
            sheet.explain(Swatch::Mark(1), "filled bar: observed, synthetic or derived");
        } else if bar.is_some() {
            sheet.explain(Swatch::DashedBox, "hollow bar: an assumption or a default");
        }
        sheet.blocks.extend([name, value].into_iter().chain(bar));
    }
    if !rows.is_empty() {
        sheet.y += 6.0;
    }
}

// ---- Curves ----

fn curves(sheet: &mut Sheet, c: &Curves) {
    let xs = c.curves.iter().flat_map(|k| k.points.iter().map(|p| p.0)).chain(c.marks.iter().map(|m| m.1)).chain(c.span.iter().flat_map(|s| [s.1, s.2]));
    let (low, high) = xs.fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
    let step = nice(high - low).0;
    let lo = (low / step).floor() * step;
    let hi = ((high / step).ceil() * step).max(lo + step);
    let traces = c.curves.iter().enumerate().map(|(i, k)| Trace {
        id: k.id.clone(),
        name: k.name.clone(),
        look: i,
        accent: false,
        points: k.points.iter().map(|p| (p.0, Some(p.1), firm(k.evidence))).collect(),
        marks: k.form == Form::Sampled,
        directed: k.directed,
    });
    let p = Plot {
        w: sheet.w - LEFT - 24.0,
        h: if sheet.narrow() { 200.0 } else { PLOT_H },
        x: (lo, hi, step),
        unit: String::new(),
        x_unit: c.x.clone(),
        traces: traces.collect(),
        band: Vec::new(),
        band_name: String::new(),
        target: None,
        posts: c.marks.iter().enumerate().map(|(i, (name, at))| Post { id: format!("mark-{i}"), at: *at, label: name.clone(), accent: false, stub: true }).collect(),
        span: c.span.clone(),
    };
    sheet.para(&format!("↑ {}", c.y), TEXT, true, Tone::Strong);
    let top = sheet.y + headroom(&p.posts);
    sheet.put(plot(&p), LEFT, top, "curve/");
    sheet.y = top + p.h + 28.0;
    sheet.para(&format!("→ {}", c.x), TEXT, true, Tone::Strong);
    for (i, k) in c.curves.iter().enumerate() {
        let how = match &k.form {
            Form::Sampled => format!("{} sampled points; the line only joins them", k.points.len()),
            Form::Equation(e) => format!("the equation {e}"),
        };
        if k.form == Form::Sampled {
            sheet.blocks.push(mark(format!("curve/{}/key", k.id), i, pt(8.0, sheet.y + 8.0), 8.0, firm(k.evidence), false, format!("Mark of {}", k.name)));
            if !firm(k.evidence) {
                sheet.explain(Swatch::Mark(3), "hollow mark: an assumption or a default");
            }
        } else {
            sheet.wires.push(Wire { dashed: look(i).2, ..line(format!("curve/{}/key", k.id), vec![pt(0.0, sheet.y + 8.0), pt(16.0, sheet.y + 8.0)], Head::None, format!("Line of {}", k.name)) });
        }
        let dashed = if look(i).2 { ", dashed" } else { "" };
        let along = if k.directed { ", read along the arrow" } else { "" };
        sheet.row(format!("curve/{}/name", k.id), Source::ViewOnly, 22.0, format!("{}{dashed}: {how} ({}){along}", k.name, k.evidence.word()), false);
    }
    if let Some((name, a, b)) = &c.span {
        sheet.explain(Swatch::Box, "shaded area: the named interval");
        let at = |i: usize| c.curves.get(i).and_then(|k| k.points.iter().find(|p| (p.0 - b).abs() < 1e-9)).map(|p| p.1);
        let rest = match (at(0), at(1)) {
            (Some(x), Some(y)) => format!("At its end {} and {} differ by {} (derived).", c.curves[0].name, c.curves[1].name, auto((x - y).abs(), "")),
            _ => "The difference at its end is unknown: a curve has no point there.".into(),
        };
        sheet.para(&format!("{name}, {} to {}. {rest}", auto(*a, ""), auto(*b, "")), TEXT, false, Tone::Strong);
    }
    sheet.y += 4.0;
}

// ---- A loop ----

/// Puts `words` on wire `i` where they meet no block, label or other wire; `false` where there
/// is no such place, and the list of steps under the figure still says it.
fn badge(f: &mut Figure, i: usize, words: &str) -> bool {
    let w = label_w(words);
    let free = |a: &Rect, b: &Rect| a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h || b.y >= a.y + a.h;
    let clear = |c: &Point| {
        let at = r(c.x - w / 2.0 - 2.0, c.y - 10.0, w + 4.0, 20.0);
        f.blocks.iter().filter(|b| b.role != Role::Scope).all(|b| free(&at, &b.rect))
            && f.wires.iter().filter_map(|w| w.label.as_ref()).all(|l| free(&at, &l.rect))
            && f.wires.iter().enumerate().filter(|(j, _)| *j != i).all(|(_, o)| o.points.windows(2).all(|s| !crate::kit::hits(s[0], s[1], &at)))
    };
    let spots = f.wires[i].points.windows(2).flat_map(|s| [0.5, 0.35, 0.65, 0.2, 0.8].map(|t| pt(s[0].x + (s[1].x - s[0].x) * t, s[0].y + (s[1].y - s[0].y) * t)));
    let Some(c) = spots.into_iter().find(clear) else { return false };
    f.wires[i].label = Some(pill(c, words));
    true
}

fn feedback(sheet: &mut Sheet, s: &Study, f: &Focus, l: &Loop) -> Result<(), String> {
    let m = &s.model;
    let path = steps(m, l)?;
    let on: BTreeSet<String> = path.iter().map(|(_, a, _)| (*a).to_owned()).collect();
    let land = part(s, f, &on);
    let delay = |ids: [&str; 2]| s.relations.iter().filter(|x| ids.contains(&x.id.as_str())).find_map(|x| x.delay.clone());
    if sheet.narrow() {
        listed(sheet, &land);
    } else {
        let mut fig = architecture::figure(Notation::StockFlow, &land)?;
        for (n, (i, _, b)) in path.iter().enumerate() {
            let id = &m.links[*i].id;
            let Some(w) = fig.wires.iter().position(|w| w.id == *id) else { continue };
            fig.wires[w].accent = true;
            fig.wires[w].name += &format!(", step {} of {}", n + 1, l.name);
            let late = if delay([id, b]).is_some() { " ‖" } else { "" };
            badge(&mut fig, w, &format!("{}{late}", n + 1));
        }
        sheet.under(fig);
        sheet.explain(Swatch::AccentLine, "accent, numbered: a step of the loop; ‖ a delay");
    }
    sheet.para(&format!("{}, step by step", l.name), 11.5, true, Tone::Strong);
    for (n, (i, a, b)) in path.iter().enumerate() {
        let k = &m.links[*i];
        // Against the link: an outflow is drawn from the stock it drains.
        let how = match (k.kind.as_str(), k.from == *a) {
            ("flow", true) => "material",
            ("flow", false) => "material, drains it",
            _ => "information",
        };
        let label = if k.label.is_empty() { String::new() } else { format!(", {}", k.label) };
        let late = delay([&k.id, b]).map_or(String::new(), |d| format!("; ‖ delay: {d}"));
        sheet.row(format!("step/{}", k.id), Source::Relationship(k.id.clone()), 8.0, format!("{}. {} → {} ({how}{label}{late})", n + 1, m.name(a), m.name(b)), false);
    }
    match &l.polarity {
        Some((p, who)) => sheet.para(&format!("Loop polarity: {} ({who}).", if *p == Polarity::Positive { "reinforcing, R" } else { "balancing, B" }), TEXT, true, Tone::Strong),
        None => sheet.para("Loop polarity: not supplied, so none is shown.", TEXT, true, Tone::Warn),
    }
    Ok(())
}

// ---- The figures ----

/// The title travels in the export's metadata, so it says what a hypothesis is as well.
fn titled(s: Standing, title: &str) -> String {
    if s == Standing::Hypothesis { format!("Hypothesis: {title}") } else { title.to_owned() }
}

/// The linked comparison: every KPI over time for every scenario with the cursor's readouts, the
/// deadline test, and the part of the model the focus asks for with what is known about the
/// selected element.
pub fn compare(s: &Study, f: &Focus) -> Result<Figure, String> {
    s.check()?;
    let mut sheet = Sheet::new(f);
    // Numbers a person chose are not the result of an experiment.
    let chosen = s.series.iter().flat_map(|x| &x.samples).all(|p| p.value.is_none() || !firm(p.evidence));
    let standing = if chosen { Standing::Hypothesis } else { Standing::Result };
    head(&mut sheet, s, f, &s.title, standing);
    panels(&mut sheet, s, f, &s.kpis.iter().map(|k| k.id.as_str()).collect::<Vec<_>>());
    deadline(&mut sheet, s);
    let kpi = f.kpi.as_deref().and_then(|k| s.kpi(k));
    let ids: BTreeSet<String> = kpi.into_iter().flat_map(|k| k.binds.iter().cloned()).chain(f.element.clone()).collect();
    let what = match kpi {
        _ if f.full => "the whole model".to_owned(),
        Some(k) if k.binds.is_empty() => format!("{} is bound to no model element", k.name.to_lowercase()),
        Some(k) => format!("what {} is bound to", k.name.to_lowercase()),
        None => "select a KPI for its part of the model".into(),
    };
    sheet.tag(Standing::Structure, &what);
    let l = part(s, f, &ids);
    if !l.components.is_empty() {
        stocks(&mut sheet, s, &l)?;
    }
    highlight(&mut sheet, s, f);
    details(&mut sheet, s, f);
    foot(&mut sheet, s);
    Ok(sheet.finish(Notation::Line, &titled(standing, &s.title)))
}

/// The treatment `id` of the study.
pub fn treatment(s: &Study, id: &str, f: &Focus) -> Result<Figure, String> {
    s.check()?;
    let t = s.treatment(id).ok_or_else(|| format!("the study has no treatment \"{id}\""))?;
    let title = format!("{:02} {}: {}", t.concept.number(), t.concept.name(), t.title);
    let mut sheet = Sheet::new(f);
    head(&mut sheet, s, f, &title, t.standing);
    let notation = match &t.content {
        Content::Loop(id) => {
            if let Some(l) = s.loops.iter().find(|l| l.id == *id) {
                feedback(&mut sheet, s, f, l)?;
            }
            Notation::StockFlow
        }
        Content::Hub(id, v) => {
            let m = &s.model;
            let near: BTreeSet<String> = m.links.iter().filter(|l| l.from == *id || l.to == *id).flat_map(|l| [l.from.clone(), l.to.clone()]).chain([id.clone()]).collect();
            // And what sets its own flows: the lever is one step further back.
            let sets: Vec<String> = m.links.iter().filter(|l| m.links.iter().any(|x| x.from == l.to && x.to == *id)).map(|l| l.from.clone()).collect();
            let near: BTreeSet<String> = near.into_iter().chain(sets).collect();
            stocks(&mut sheet, s, &part(s, f, &near))?;
            let uses: Vec<String> = m.links.iter().filter(|l| l.from == *id).map(|l| m.name(&l.to)).collect();
            sheet.para(&format!("What depends on {}: {}.", m.name(id), uses.join(", ")), TEXT, true, Tone::Strong);
            readings(&mut sheet, &reading_rows(v));
            readings(&mut sheet, &s.inputs.iter().filter(|i| i.element.as_ref().is_some_and(|e| near.contains(e))).map(|i| input_row(s, i)).collect::<Vec<_>>());
            Notation::StockFlow
        }
        Content::Structure(n, l, same) => {
            let mut l = l.clone();
            if !f.expanded && *n == Notation::Nested {
                l.scopes.retain(|x| x.parent.is_none());
                l.components.retain(|c| c.scope.is_none());
                l.links.clear();
            }
            structure(&mut sheet, *n, &l)?;
            for b in &mut sheet.blocks {
                if let Some((_, e)) = same.iter().find(|(o, _)| b.source.id() == Some(o)) {
                    b.source = Source::Element(e.clone());
                    b.name += &format!(", one shared element: {e}");
                }
            }
            *n
        }
        Content::Change(both) => {
            if sheet.narrow() {
                for (word, l) in [("before", &both.0), ("after", &both.1)] {
                    sheet.para(&format!("{}{}", word[..1].to_uppercase(), &word[1..]), 11.5, true, Tone::Strong);
                    let from = sheet.blocks.len();
                    listed(&mut sheet, l);
                    sheet.blocks[from..].iter_mut().for_each(|b| b.id = format!("{word}/{}", b.id));
                }
            } else {
                sheet.under(architecture::delta(&both.0, &both.1)?);
            }
            Notation::Delta
        }
        Content::Curves(c) => {
            curves(&mut sheet, c);
            Notation::Line
        }
        Content::Kpis(ids) => {
            panels(&mut sheet, s, f, &ids.iter().map(String::as_str).collect::<Vec<_>>());
            if s.deadline.as_ref().is_some_and(|d| ids.contains(&d.kpi)) {
                deadline(&mut sheet, s);
            }
            Notation::Line
        }
        Content::Readings(v) => {
            readings(&mut sheet, &reading_rows(v));
            Notation::Bar
        }
        Content::Inputs => {
            readings(&mut sheet, &s.inputs.iter().map(|i| input_row(s, i)).collect::<Vec<_>>());
            Notation::Bar
        }
    };
    if matches!(t.content, Content::Loop(_) | Content::Hub(..)) {
        highlight(&mut sheet, s, f);
        if f.element.is_some() {
            details(&mut sheet, s, f);
        }
    }
    for c in &t.claims {
        match &c.support {
            Some(why) => sheet.para(&format!("Supported: {} Basis: {why}", c.text), TEXT, false, Tone::Strong),
            None => sheet.para(&format!("NOT ESTABLISHED: {}", c.text), TEXT, true, Tone::Warn),
        }
    }
    for n in &t.notes {
        sheet.para(n, TEXT, false, Tone::Strong);
    }
    foot(&mut sheet, s);
    Ok(sheet.finish(notation, &titled(t.standing, &title)))
}
