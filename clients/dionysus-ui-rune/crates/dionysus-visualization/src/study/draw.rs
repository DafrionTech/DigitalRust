//! Lays a [`Study`] out as a [`Figure`]: the card of each treatment and the sheets of several. A concept
//! its sheet's module ([`super::structure`], [`super::dynamics`], [`super::decisions`],
//! [`super::evidence`]) does not draw yet gets the plots, rows and existing layouts below, under
//! each other in the same card. Text and readouts are [`Role::Band`], so a renderer that fades
//! what a selection does not reach fades only the model.

use std::collections::BTreeSet;

use super::card::{GAP, Sheet, TEXT, wrapped};
use super::*;
use crate::architecture::{self, Align, Block, Component, Head, Link, Outline, Reach, Role, Scope, Source, Swatch, Tone, Wire, finish, label_w, r, run, text_w};
use crate::charts::{PLOT_H, nice, text, value_axis};
use crate::hierarchy::fmt_value;
use crate::kit::{block, line, pill};
use crate::{Point, Rect, pt};

/// Room for a plot's value labels.
const LEFT: f32 = 64.0;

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

fn mark(id: String, i: usize, c: Point, size: f32, firm: bool, name: String) -> Block {
    let (shape, shade, _) = look(i);
    // Hollow, not dashed: dashes this small do not read.
    let depth = if firm { shade } else { 3 };
    // A diamond of the same box looks smaller than a square.
    let s = if shape == Outline::Diamond { size + 2.0 } else { size };
    Block { depth, ..block(id, Role::Mark, shape, r(c.x - s / 2.0, c.y - s / 2.0, s, s), name) }
}

/// Values a measurement, an experiment or a computation gave, as opposed to a choice.
pub(super) fn firm(e: Evidence) -> bool {
    !matches!(e, Evidence::Assumption | Evidence::Default)
}

/// `v` with up to two decimals, as many as it has.
pub(super) fn auto(v: f64, unit: &str) -> String {
    let d = (0..2).find(|d| ((v * 10f64.powi(*d)).round() - v * 10f64.powi(*d)).abs() < 1e-6).unwrap_or(2);
    say(v, d as usize, unit)
}

// ---- The plot ----

struct Trace {
    id: String,
    name: String,
    look: usize,
    /// (x, y, whether the value is firm).
    points: Vec<(f64, f64, bool)>,
    marks: bool,
    directed: bool,
}

/// A named place on the horizontal axis. Only the two ends of its line are drawn: a curve may run
/// straight up there.
struct Post {
    id: String,
    at: f64,
    label: String,
}

struct Plot {
    w: f32,
    h: f32,
    /// The horizontal axis: from, to, a tick every.
    x: (f64, f64, f64),
    x_unit: String,
    traces: Vec<Trace>,
    posts: Vec<Post>,
    span: Option<(String, f64, f64)>,
}

/// The plot with its origin at (0, 0): value labels left of it, posts' labels over it. Zero is
/// always on the value axis.
fn plot(p: &Plot) -> Figure {
    let values = p.traces.iter().flat_map(|t| t.points.iter().map(|q| q.1));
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
    value_axis(&mut blocks, &mut wires, p.w, p.h, lo, top, step, "");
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
    for (row, q) in p.posts.iter().enumerate() {
        let up = 14.0 * row as f32 + 2.0;
        for (id, a, b) in [(q.id.clone(), -up, 6.0), (format!("{}-foot", q.id), p.h - 6.0, p.h + 6.0)] {
            wires.push(line(id, vec![pt(x(q.at), a), pt(x(q.at), b)], Head::None, q.label.clone()));
        }
        let tw = text_w(&q.label, 9.0, true) + 4.0;
        let left = (x(q.at) - tw / 2.0).clamp(0.0, (p.w - tw).max(0.0));
        blocks.push(text(format!("{}-label", q.id), r(left, -up - 14.0, tw, 14.0), &q.label, 9.0, true, Align::Middle, Tone::Strong, q.label.clone()));
    }
    for t in &p.traces {
        let head = if t.directed { Head::Arrow } else { Head::None };
        wires.push(Wire { dashed: look(t.look).2, ..line(t.id.clone(), t.points.iter().map(|q| pt(x(q.0), y(q.1))).collect(), head, t.name.clone()) });
        for (k, (a, v, firm)) in t.points.iter().enumerate().filter(|_| t.marks) {
            blocks.push(mark(format!("{}-at-{k}", t.id), t.look, pt(x(*a), y(*v)), 7.0, *firm, format!("{}, {} {}: {}", t.name, p.x_unit, fmt_value(*a), fmt_value(*v))));
        }
    }
    finish(Notation::Line, "", blocks, wires, Vec::new())
}

/// Months count in half years, everything else in round numbers.
pub(super) fn tick(unit: &str, span: f64) -> f64 {
    if unit.eq_ignore_ascii_case("month") { 6.0 * (span / 60.0).ceil().max(1.0) } else { nice(span).0 }
}

// ---- The parts of a sheet ----

pub(super) fn when(s: &Study, at: f64) -> String {
    format!("{} {}", s.clock.unit, fmt_value(at))
}

fn runs(x: &Scenario) -> String {
    let runs = x.runs.map_or("number of runs not reported".into(), |n| format!("{n} runs"));
    let failed = x.failed.map_or("failed runs not reported".into(), |n| format!("{n} failed"));
    format!("{runs}, {failed}")
}

pub(super) fn source(s: &Study) -> String {
    format!("Source: {} Model {}, version {}, {}.", s.provenance, s.id, s.version, s.made)
}

/// What a figure claims to be, its caution, and what it was drawn for.
pub(super) fn intro(k: &mut Sheet, s: &Study, f: &Focus, standing: Standing) {
    k.tell(standing.word(), if standing == Standing::Hypothesis { Tone::Warn } else { Tone::Strong });
    k.tell(&s.caution, Tone::Warn);
    let name = s.scenario(&f.scenario).map_or("none", |x| x.name.as_str());
    k.tell(&format!("Selected: {name}, {}. Start ({} 0): {}.", when(s, f.at), s.clock.unit, s.clock.start), Tone::Strong);
    for x in &s.scenarios {
        k.tell(&format!("Scenario {}: {}", x.name, runs(x)), Tone::Weak);
    }
}

/// The model, or the part with `ids`, with each level at the cursor beside its element's name.
pub(super) fn part(s: &Study, f: &Focus, ids: &BTreeSet<String>) -> Landscape {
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
pub(super) fn highlight(sheet: &mut Sheet, s: &Study, f: &Focus) {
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
        sheet.tell(&format!("Linked to {}: {}.", k.name, names.join(", ")), Tone::Strong);
    }
    if selected.is_some() {
        sheet.explain(Swatch::AccentBox, "the selected element");
    }
}

pub(super) fn link_word(l: &Landscape, k: &Link) -> String {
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
        sheet.under(f, 0.0);
    }
    Ok(())
}

/// The model's part `l` with ‖ on every delayed link: the delay's own, or the one its element
/// feeds; its left edge at `x`.
pub(super) fn stocks(sheet: &mut Sheet, s: &Study, l: &Landscape, x: f32) -> Result<(), String> {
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
        sheet.under(f, x);
    }
    for (x, d) in s.relations.iter().filter_map(|x| Some((x, x.delay.as_ref()?))) {
        // Named from the model: the drawn part's names carry the level at the cursor.
        let drawn = l.component(&x.id).is_some() || l.links.iter().any(|k| k.id == x.id);
        if let Some(name) = s.model.component(&x.id).map(|c| c.name.clone()).or_else(|| s.model.links.iter().find(|k| k.id == x.id).map(|k| link_word(&s.model, k))).filter(|_| drawn) {
            sheet.tell(&format!("‖ Delay, {name}: {d} ({}).", x.evidence.word()), Tone::Strong);
        }
    }
    Ok(())
}

/// What is known about the selected element or link: equation, delay, sign, inputs and links.
pub(super) fn details(sheet: &mut Sheet, s: &Study, f: &Focus) {
    let m = &s.model;
    let Some(id) = f.element.as_deref() else {
        sheet.tell("Select an element of the model for its equation, assumptions and links.", Tone::Weak);
        return;
    };
    let link = m.links.iter().find(|l| l.id == id);
    let name = link.map_or_else(|| m.name(id), |l| link_word(m, l));
    let kpis: Vec<&str> = s.kpis_of(id).iter().map(|k| k.name.as_str()).collect();
    let title = format!("{name}. Linked KPIs: {}. ID: {id}.", if kpis.is_empty() { "none".into() } else { kpis.join(", ") });
    sheet.tell(&title, Tone::Strong);
    match s.relations.iter().find(|x| x.id == id) {
        Some(x) => {
            let sign = match x.polarity {
                Some(Polarity::Positive) => " Sign: +.",
                Some(Polarity::Negative) => " Sign: −.",
                None => "",
            };
            let delay = x.delay.as_ref().map_or(String::new(), |d| format!(" Delay: {d}."));
            sheet.tell(&format!("{}.{delay}{sign} ({}: {})", x.equation, x.evidence.word(), x.source), Tone::Strong);
        }
        None => sheet.tell("Equation: not supplied.", Tone::Warn),
    }
    if m.component(id).is_some_and(|c| c.kind == "stock" || c.kind == "flow") && s.level(id, &f.scenario, f.at).is_none() {
        sheet.tell("Its course over time: not supplied, so no level is shown.", Tone::Warn);
    }
    for x in s.inputs.iter().filter(|i| i.element.as_deref() == Some(id)).map(|i| input_row(s, i)) {
        sheet.tell(&format!("{}: {}", x.name, x.words()), if x.value.amount.is_none() { Tone::Warn } else { Tone::Strong });
    }
    for k in m.links.iter().filter(|k| k.from == id || k.to == id) {
        sheet.tell(&link_word(m, k), Tone::Strong);
    }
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

impl Row {
    /// Value, evidence, range and source.
    fn words(&self) -> String {
        let v = &self.value;
        let said = v.amount.map_or("unknown".to_owned(), |a| auto(a, &self.unit));
        let range = v.range.map_or(String::new(), |(a, b)| format!(", range {} to {}", auto(a, ""), auto(b, &self.unit)));
        format!("{said} · {}{range}; {}", v.evidence.word(), v.source)
    }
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
        let words = x.words();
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
        points: k.points.iter().map(|p| (p.0, p.1, firm(k.evidence))).collect(),
        marks: k.form == Form::Sampled,
        directed: k.directed,
    });
    let p = Plot {
        w: sheet.w - LEFT - 24.0,
        h: if sheet.narrow() { 200.0 } else { PLOT_H },
        x: (lo, hi, step),
        x_unit: c.x.clone(),
        traces: traces.collect(),
        posts: c.marks.iter().enumerate().map(|(i, (name, at))| Post { id: format!("mark-{i}"), at: *at, label: name.clone() }).collect(),
        span: c.span.clone(),
    };
    sheet.para(&format!("↑ {}", c.y), TEXT, true, Tone::Strong);
    let top = sheet.y + p.posts.len() as f32 * 14.0 + 6.0;
    sheet.put(plot(&p), LEFT, top, "curve/");
    sheet.y = top + p.h + 28.0;
    sheet.para(&format!("→ {}", c.x), TEXT, true, Tone::Strong);
    for (i, k) in c.curves.iter().enumerate() {
        let how = match &k.form {
            Form::Sampled => format!("{} sampled points; the line only joins them", k.points.len()),
            Form::Equation(e) => format!("the equation {e}"),
        };
        if k.form == Form::Sampled {
            sheet.blocks.push(mark(format!("curve/{}/key", k.id), i, pt(8.0, sheet.y + 8.0), 8.0, firm(k.evidence), format!("Mark of {}", k.name)));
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
    if sheet.narrow() {
        listed(sheet, &land);
    } else {
        let mut fig = architecture::figure(Notation::StockFlow, &land)?;
        for (n, (i, _, b)) in path.iter().enumerate() {
            let id = &m.links[*i].id;
            let Some(w) = fig.wires.iter().position(|w| w.id == *id) else { continue };
            fig.wires[w].accent = true;
            fig.wires[w].name += &format!(", step {} of {}", n + 1, l.name);
            let mark = if late(s, id, b).is_some() { " ‖" } else { "" };
            badge(&mut fig, w, &format!("{}{mark}", n + 1));
        }
        sheet.under(fig, 0.0);
        sheet.explain(Swatch::AccentLine, "accent, numbered: a step of the loop; ‖ a delay");
    }
    told(sheet, s, l, &path);
    Ok(())
}

/// The delay of a loop's step: its link's, or that of the element it reaches.
pub(super) fn late(s: &Study, link: &str, to: &str) -> Option<String> {
    s.relations.iter().filter(|x| [link, to].contains(&x.id.as_str())).find_map(|x| x.delay.clone())
}

/// A loop's steps and its sign, in words.
pub(super) fn told(sheet: &mut Sheet, s: &Study, l: &Loop, path: &[(usize, &str, &str)]) {
    let m = &s.model;
    for (n, (i, a, b)) in path.iter().enumerate() {
        let k = &m.links[*i];
        // Against the link: an outflow is drawn from the stock it drains.
        let how = match (k.kind.as_str(), k.from == *a) {
            ("flow", true) => "material",
            ("flow", false) => "material, drains it",
            _ => "information",
        };
        let label = if k.label.is_empty() { String::new() } else { format!(", {}", k.label) };
        let wait = late(s, &k.id, b).map_or(String::new(), |d| format!("; ‖ delay: {d}"));
        sheet.tell(&format!("{}, step {}: {} → {} ({how}{label}{wait})", l.name, n + 1, m.name(a), m.name(b)), Tone::Strong);
    }
    match &l.polarity {
        Some((p, who)) => sheet.tell(&format!("Loop polarity: {} ({who}).", if *p == Polarity::Positive { "reinforcing, R" } else { "balancing, B" }), Tone::Strong),
        None => sheet.tell("Loop polarity: not supplied, so none is shown.", Tone::Warn),
    }
}

// ---- The figures ----

/// The title travels in the export's metadata, so it says what a hypothesis is as well.
pub(super) fn titled(s: Standing, title: &str) -> String {
    if s == Standing::Hypothesis { format!("Hypothesis: {title}") } else { title.to_owned() }
}

/// The treatment `id` of the study as a card, 380 by 285 points where its picture is a card's.
pub fn treatment(s: &Study, id: &str, f: &Focus) -> Result<Figure, String> {
    s.check()?;
    let t = s.treatment(id).ok_or_else(|| format!("the study has no treatment \"{id}\""))?;
    // A card never gets narrower than its picture: a renderer scales it down instead.
    let (sheet, n) = card(s, t, &Focus { width: (f.width - 40.0).max(card::CARD_W), ..f.clone() })?;
    Ok(sheet.close(s, t, f, n, &titled(t.standing, &heading(s, t, f)), true))
}

fn heading(s: &Study, t: &Treatment, f: &Focus) -> String {
    format!("{:02} {}: {}", t.concept.number(), t.concept.name(), card::filled(&t.title, s, &t.card, f))
}

/// The overview `id` of the study: its title and cards, two in a row, or one where the focus is
/// narrower than two cards.
pub fn overview(s: &Study, id: &str, f: &Focus) -> Result<Figure, String> {
    s.check()?;
    let o = s.overview(id).ok_or_else(|| format!("the study has no overview \"{id}\""))?;
    let columns = if f.width < card::SHEET_W { 1 } else { 2 };
    let mut out = Sheet::new(&Focus { width: card::SHEET_W, ..f.clone() });
    let room = if columns == 1 { card::CARD_W } else { card::SHEET_W - 48.0 };
    out.label("sheet/title", (24.0, 33.0), Align::Start, &o.title, card::fit(&o.title, 22.0, room), Tone::Strong).runs[0].bold = true;
    let lines = architecture::wrap(&card::filled(&o.path, s, &s.comparison.card, f), (room / text_w("n", 13.0, true)) as usize);
    for (i, line) in lines.iter().enumerate() {
        out.label(format!("sheet/path-{i}"), (24.0, 56.0 + 17.0 * i as f32), Align::Start, line, 13.0, Tone::Weak);
    }
    let mut y = 75.0 + 17.0 * (lines.len() - 1) as f32;
    for row in o.treatments.chunks(columns) {
        let mut pitch = 255f32;
        for (i, t) in row.iter().filter_map(|id| s.treatment(id)).enumerate() {
            let (sheet, n) = card(s, t, &Focus { width: card::CARD_W, ..f.clone() })?;
            let mut fig = sheet.close(s, t, f, n, &heading(s, t, f), false);
            pitch = pitch.max(fig.bounds.h);
            out.details.push((Tone::Strong, titled(t.standing, &heading(s, t, f))));
            for d in std::mem::take(&mut fig.details) {
                if !out.details.contains(&d) {
                    out.details.push(d);
                }
            }
            out.put(fig, 24.0 + i as f32 * 377.0, y + card::HEAD, &format!("{}/", t.id));
        }
        y += pitch;
    }
    let mut fig = out.done(Notation::Line, &o.title);
    fig.bounds = r(0.0, 0.0, if columns == 1 { card::CARD_W + 48.0 } else { card::SHEET_W }, y - 3.0);
    Ok(fig)
}

/// The inside of a treatment's card, its origin under the header, and the words beside it.
fn card(s: &Study, t: &Treatment, f: &Focus) -> Result<(Sheet, Notation), String> {
    let mut sheet = Sheet::new(f);
    intro(&mut sheet, s, f, t.standing);
    let drawn = match t.concept {
        Concept::Feedback | Concept::LeversAndHubs | Concept::OpenSystem | Concept::NestedSystems => structure::draw(&mut sheet, s, t, f)?,
        Concept::NonLinearity | Concept::DomainsOfStability | Concept::PathDependency | Concept::TippingPoints => dynamics::draw(&mut sheet, s, t, f)?,
        Concept::Emergence | Concept::SelfOrganisation | Concept::Adaptation | Concept::DistributedControl => decisions::draw(&mut sheet, s, t, f)?,
        Concept::ChangeOverTime | Concept::Unpredictability | Concept::Unknowns | Concept::MultipleScales => evidence::draw(&mut sheet, s, t, f)?,
    };
    if drawn {
        sheet.w = card::CARD_W;
    }
    let n = if drawn { notation(&t.content) } else { generic(&mut sheet, s, t, f)? };
    // Only these two draw the study's own model, so only they can show all of it.
    let model = matches!(t.content, Content::Loop(_) | Content::Hub(..));
    highlight(&mut sheet, s, &Focus { full: f.full && model, ..f.clone() });
    if f.element.is_some() {
        details(&mut sheet, s, f);
    }
    for c in &t.claims {
        match &c.support {
            Some(why) => sheet.tell(&format!("Supported: {} Basis: {why}", c.text), Tone::Strong),
            None => sheet.tell(&format!("NOT ESTABLISHED: {}", c.text), Tone::Warn),
        }
    }
    for n in &t.notes {
        sheet.tell(n, Tone::Strong);
    }
    sheet.tell(&source(s), Tone::Weak);
    Ok((sheet, n))
}

fn notation(c: &Content) -> Notation {
    match c {
        Content::Loop(_) | Content::Hub(..) => Notation::StockFlow,
        Content::Structure(n, ..) => *n,
        Content::Change(_) => Notation::Delta,
        Content::Curves(_) | Content::Kpis(_) => Notation::Line,
        Content::Readings(_) | Content::Inputs => Notation::Bar,
    }
}

/// A card's content as rows, plots and the existing layouts: for a concept, or data, its own
/// picture does not fit.
fn generic(sheet: &mut Sheet, s: &Study, t: &Treatment, f: &Focus) -> Result<Notation, String> {
    match &t.content {
        Content::Loop(id) => {
            if let Some(l) = s.loops.iter().find(|l| l.id == *id) {
                feedback(sheet, s, f, l)?;
            }
        }
        Content::Hub(id, v) => {
            let m = &s.model;
            let near: BTreeSet<String> = m.links.iter().filter(|l| l.from == *id || l.to == *id).flat_map(|l| [l.from.clone(), l.to.clone()]).chain([id.clone()]).collect();
            // And what sets its own flows: the lever is one step further back.
            let sets: Vec<String> = m.links.iter().filter(|l| m.links.iter().any(|x| x.from == l.to && x.to == *id)).map(|l| l.from.clone()).collect();
            let near: BTreeSet<String> = near.into_iter().chain(sets).collect();
            stocks(sheet, s, &part(s, f, &near), 0.0)?;
            let uses: Vec<String> = m.links.iter().filter(|l| l.from == *id).map(|l| m.name(&l.to)).collect();
            sheet.para(&format!("What depends on {}: {}.", m.name(id), uses.join(", ")), TEXT, true, Tone::Strong);
            readings(sheet, &reading_rows(v));
            readings(sheet, &s.inputs.iter().filter(|i| i.element.as_ref().is_some_and(|e| near.contains(e))).map(|i| input_row(s, i)).collect::<Vec<_>>());
        }
        Content::Structure(n, l, same) => {
            let mut l = l.clone();
            if !f.expanded && *n == Notation::Nested {
                l.scopes.retain(|x| x.parent.is_none());
                l.components.retain(|c| c.scope.is_none());
                l.links.clear();
            }
            structure(sheet, *n, &l)?;
            for b in &mut sheet.blocks {
                if let Some((_, e)) = same.iter().find(|(o, _)| b.source.id() == Some(o)) {
                    b.source = Source::Element(e.clone());
                    b.name += &format!(", one shared element: {e}");
                }
            }
        }
        Content::Change(both) => {
            if sheet.narrow() {
                for (word, l) in [("before", &both.0), ("after", &both.1)] {
                    sheet.para(&format!("{}{}", word[..1].to_uppercase(), &word[1..]), 11.5, true, Tone::Strong);
                    let from = sheet.blocks.len();
                    listed(sheet, l);
                    sheet.blocks[from..].iter_mut().for_each(|b| b.id = format!("{word}/{}", b.id));
                }
            } else {
                sheet.under(architecture::delta(&both.0, &both.1)?, 0.0);
            }
        }
        Content::Curves(c) => {
            curves(sheet, c);
        }
        // Nothing to draw: the sheet's module takes any other list.
        Content::Kpis(_) => {}
        Content::Readings(v) => {
            readings(sheet, &reading_rows(v));
        }
        Content::Inputs => {
            readings(sheet, &s.inputs.iter().map(|i| input_row(s, i)).collect::<Vec<_>>());
        }
    }
    Ok(notation(&t.content))
}
