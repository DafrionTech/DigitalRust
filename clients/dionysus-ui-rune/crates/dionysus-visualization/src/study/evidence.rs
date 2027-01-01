//! The cards of the evidence sheet: 10 Change over time, 12 Unpredictability, 13 Unknowns, 16
//! Multiple scales and levels.

use super::card::{NAME, Plane, SMALL, Sheet, capital, fit, look, scale};
use super::draw::{auto, firm};
use super::*;
use crate::architecture::{Align, Head, Outline, Role, Source, Tone, r, text_w};
use crate::hierarchy::fmt_value;
use crate::ink::{Fill, Hue, Ink};
use crate::{Point, pt};

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus) -> Result<bool, String> {
    let known = |id: &str| s.scenarios.iter().any(|x| s.samples(&x.id, id).iter().any(|p| p.value.is_some()));
    let kpis: Vec<&Kpi> = match &t.content {
        Content::Kpis(ids) => ids.iter().filter_map(|id| s.kpi(id)).collect(),
        _ => Vec::new(),
    };
    match (t.concept, &kpis[..]) {
        (Concept::ChangeOverTime, [kpi]) if known(&kpi.id) => courses(k, s, t, f, kpi),
        (Concept::Unpredictability, [kpi]) if known(&kpi.id) => spread(k, s, t, f, kpi),
        (Concept::Unknowns, _) if t.content == Content::Inputs => inputs(k, s, t),
        (_, [_, ..]) => rows(k, s, t, f, &kpis),
        _ => return Ok(false),
    }
    Ok(true)
}

/// 10: the median of each scenario shown, and of the selected one, with its reading at the cursor.
fn courses(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus, kpi: &Kpi) {
    let shown = shown(s, &t.card, f);
    let p = plane(k, s, t, kpi, shown.iter().flat_map(|x| s.samples(&x.id, &kpi.id)).filter_map(|q| q.value).collect());
    cursor(k, &p, f.at, 28.0, 144.0);
    // Two readings in a line; more than one line of them is smaller.
    let (size, line) = if shown.len() > 2 { (10.5, 13.0) } else { (NAME, 0.0) };
    let words = |x: &Scenario| format!("{} · {}", t.card.name(&x.id, &x.name), reading(&t.card, kpi, s.sample(&x.id, &kpi.id, f.at)));
    let size = shown.iter().map(|x| fit(&words(x), size, 128.0)).fold(size, f32::min);
    for (i, x) in shown.iter().enumerate() {
        let (hue, dash, outline) = look(t.card.look(&x.id, i));
        let ink = Ink { dash, ..Ink::new(hue, if x.id == f.scenario { 2.6 } else { 2.5 }) };
        course(k, &p, &x.id, s.samples(&x.id, &kpi.id), ink, &format!("{}, {}", kpi.name, x.name));
        let now = s.sample(&x.id, &kpi.id, f.at);
        let words = words(x);
        if let Some((q, v)) = now.and_then(|q| Some((q, q.value?))) {
            spot(k, format!("{}/now", x.id), (hue, outline), p.at(f.at, v), 9.3, !firm(q.evidence), words.clone());
        }
        let (left, y) = (12.0 + 170.0 * (i % 2) as f32, if line > 0.0 { 10.0 + line * (i / 2) as f32 } else { 16.0 });
        k.stroke(format!("{}/key", x.id), vec![pt(left, y - 4.0), pt(left + 19.0, y - 4.0)], Head::None, format!("Line of {}", x.name), ink);
        k.label(format!("{}/reading", x.id), (left + 27.0, y), Align::Start, &words, size, Tone::Strong).source = Source::Element(x.id.clone());
    }
    tell_kpi(k, s, f, kpi);
    tell_deadline(k, s, kpi);
}

/// 12: the selected scenario's median in its P10–P90 band, with the band's ends at the cursor.
fn spread(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus, kpi: &Kpi) {
    let samples = s.samples(&f.scenario, &kpi.id);
    // The band counts for the scale even when it is hidden: the curve stays where it is.
    let p = plane(k, s, t, kpi, samples.iter().flat_map(|q| q.value.into_iter().chain(q.band.into_iter().flat_map(|b| [b.p10, b.p90]))).collect());
    let now = s.sample(&f.scenario, &kpi.id, f.at);
    let name = s.scenario(&f.scenario).map_or("none", |x| t.card.name(&x.id, &x.name));
    cursor(k, &p, f.at, 28.0, 144.0);
    if f.bands {
        for (i, (low, high)) in bands(k, &p, "", samples, Ink::new(Hue::Blue, 0.0).fill(Fill::Tint(21)), &format!("P10–P90 band of {name}")).into_iter().enumerate() {
            for (id, words, line) in [("p10", "P10", low), ("p90", "P90", high)] {
                k.stroke(format!("{id}-{i}"), line, Head::None, format!("{words} of {name}"), Ink::new(Hue::Blue, 1.0).dash(3.0, 4.0));
            }
        }
    }
    course(k, &p, "median", samples, Ink::new(Hue::Blue, 2.3), &format!("{}, {name}, median", kpi.name));
    let median = now.and_then(|q| Some((q, q.value?)));
    if f.bands {
        let band = now.and_then(|q| q.band);
        if let Some(b) = band {
            let (low, high) = (p.at(f.at, b.p10), p.at(f.at, b.p90));
            k.stroke("range", vec![low, high], Head::None, "P10 to P90 at the cursor", Ink::new(Hue::Ink, 2.0));
            for (id, c, v) in [("range-p10", low, b.p10), ("range-p90", high, b.p90)] {
                k.shape(id, Role::Mark, Outline::Ellipse, r(c.x - 3.5, c.y - 3.5, 7.0, 7.0), format!("{} {}", id[6..].to_uppercase(), kpi.say(v)), Ink::new(Hue::Ink, 1.4).fill(Fill::Paper));
            }
        }
        let words = format!("P10–P90 · {}", band.map_or("Unknown".into(), |b| range((b.p10, b.p90), kpi.decimals, &kpi.unit)));
        k.shape("band-key", Role::Mark, Outline::Box, r(10.0, 5.0, 21.0, 13.0), "Shaded: P10–P90", Ink::new(Hue::Blue, 0.0).fill(Fill::Tint(23)).radius(2.0));
        k.label("band-reading", (39.0, 16.0), Align::Start, &words, fit(&words, NAME, 290.0), Tone::Strong).source = Source::Element(f.scenario.clone());
    } else {
        if let Some((q, v)) = median {
            spot(k, "now".into(), (Hue::Blue, Outline::Ellipse), p.at(f.at, v), 9.3, !firm(q.evidence), kpi.say(v));
        }
        let words = format!("Median · {}", reading(&t.card, kpi, now));
        k.stroke("median-key", vec![pt(12.0, 12.0), pt(31.0, 12.0)], Head::None, "Line: the median", Ink::new(Hue::Blue, 2.3));
        k.label("median-reading", (39.0, 16.0), Align::Start, &words, fit(&words, NAME, 290.0), Tone::Strong).source = Source::Element(f.scenario.clone());
    }
    k.tell("Marks: line, the median; shaded area with dashed edges, P10–P90; hollow circles, its ends at the cursor.", Tone::Weak);
    tell_kpi(k, s, f, kpi);
}

/// 16: the selected scenario's KPIs under each other on one clock, each on its own scale.
fn rows(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus, kpis: &[&Kpi]) {
    const PITCH: f32 = 51.0;
    let x = clock(s);
    let whole = Plane { id: "", area: r(122.0, 8.0, 201.6, 33.0), x, y: (0.0, 1.0) };
    let foot = PITCH * kpis.len() as f32;
    cursor(k, &whole, f.at, 4.0, foot - 5.0);
    for (i, kpi) in kpis.iter().enumerate() {
        let (top, samples, hue) = (PITCH * i as f32, s.samples(&f.scenario, &kpi.id), look(i).0);
        let (lo, hi) = samples.iter().filter_map(|q| q.value).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        // A course without change runs through the middle of its row.
        let y = if hi > lo { (lo, hi) } else { (lo - 1.0, lo + 1.0) };
        let p = Plane { area: r(122.0, top + 8.0, 201.6, 33.0), y, ..whole };
        k.stroke(format!("{}/base", kpi.id), vec![pt(122.0, top + 42.0), pt(324.0, top + 42.0)], Head::None, format!("Foot of {}", kpi.name), Ink::new(Hue::Rule, 1.0));
        course(k, &p, &kpi.id, samples, Ink::new(hue, 2.2), &kpi.name);
        let now = s.sample(&f.scenario, &kpi.id, f.at);
        let (name, words) = (t.card.name(&kpi.id, &kpi.name), reading(&t.card, kpi, now));
        if let Some((q, v)) = now.and_then(|q| Some((q, q.value?))) {
            spot(k, format!("{}/now", kpi.id), (hue, Outline::Ellipse), p.at(f.at, v), 8.6, !firm(q.evidence), format!("{name}: {words}"));
        }
        for (id, y, words, size, tone) in [("name", 18.0, name, SMALL, Tone::Weak), ("reading", 37.0, words.as_str(), 14.0, Tone::Strong)] {
            k.label(format!("{}/{id}", kpi.id), (3.0, top + y), Align::Start, words, fit(words, size, 104.0), tone).source = Source::Element(kpi.id.clone());
        }
        if hi >= lo {
            k.tell(&format!("{}: its row runs from {} to {}.", kpi.name, kpi.say(lo), kpi.say(hi)), Tone::Strong);
        }
        tell_kpi(k, s, f, kpi);
    }
    let middle = (x.0 + x.1) / 2.0;
    for (i, (at, words)) in [(x.0, fmt_value(x.0)), (middle, format!("{} {}", capital(&s.clock.unit), auto(middle, ""))), (x.1, fmt_value(x.1))].into_iter().enumerate() {
        k.label(format!("xtick-{i}"), (whole.at(at, 0.0).x, foot + 12.0), Align::Middle, &words, SMALL, Tone::Weak);
    }
    k.y = foot + 12.0;
}

/// 13: the inputs the card names, or all, each with how well it is known.
fn inputs(k: &mut Sheet, s: &Study, t: &Treatment) {
    const PITCH: f32 = 58.0;
    let named = t.card.shows.iter().filter_map(|id| s.inputs.iter().find(|i| i.id == *id));
    let shown: Vec<&Input> = if t.card.shows.is_empty() { s.inputs.iter().collect() } else { named.collect() };
    for (n, i) in shown.iter().enumerate() {
        let (top, v) = (PITCH * n as f32, &i.value);
        let source = i.element.clone().map_or(Source::ViewOnly, Source::Element);
        let (name, value) = (t.card.name(&i.id, &i.name), amount(i));
        if n > 0 {
            k.stroke(format!("{}/rule", i.id), vec![pt(8.0, top - 1.0), pt(331.0, top - 1.0)], Head::None, "Between two inputs", Ink::new(Hue::Rule, 1.0));
        }
        let (c, id, says) = (pt(20.0, top + 28.0), format!("{}/bar", i.id), format!("{name}: {}", v.evidence.word()));
        match v.evidence {
            Evidence::Missing => k.picture(id, source.clone(), Picture::Unknown, c, Hue::Muted, says),
            _ if v.range.is_some() => k.picture(id, source.clone(), Picture::Range, c, Hue::Orange, says),
            e if firm(e) => k.picture(id, source.clone(), Picture::Check, c, Hue::Blue, says),
            // Chosen, and nobody said how far off it may be: neither a check nor a range.
            _ => {
                k.shape(id, Role::Node, Outline::Ellipse, r(10.0, c.y - 10.0, 20.0, 20.0), says, Ink::new(Hue::Orange, 2.0).fill(Fill::Paper)).source = source.clone();
                k.shape(format!("{}/dot", i.id), Role::Mark, Outline::Ellipse, r(c.x - 3.7, c.y - 3.7, 7.4, 7.4), "Chosen, no range given", Ink::new(Hue::Orange, 0.0).fill(Fill::Solid));
            }
        }
        let size = fit(&value, NAME, 140.0);
        k.label(format!("{}/value", i.id), (329.0, top + 26.0), Align::End, &value, size, Tone::Strong).source = source.clone();
        // A label's box is as wide as bold words.
        let room = (329.0 - 44.0 - text_w(&value, size, true) - 8.0) / 1.12;
        k.label(format!("{}/name", i.id), (44.0, top + 26.0), Align::Start, name, fit(name, 14.0, room), Tone::Strong).source = source;
        // The evidence is said once: by the source's own words where they have it.
        let why = v.source.split([';', ',']).next().unwrap_or_default();
        let why = if why.contains(v.evidence.word()) { capital(why) } else { format!("{} · {why}", capital(v.evidence.word())) };
        let id = format!("{}/evidence", i.id);
        let why = t.card.name(&id, &why);
        k.label(id.clone(), (44.0, top + 44.0), Align::Start, why, fit(why, SMALL, 270.0), Tone::Weak);
    }
    k.y = PITCH * shown.len() as f32 - 14.0;
    k.tell("Marks: check on a disc, observed, synthetic or derived; span with a mark, chosen within a range; dot in a ring, chosen without a range; question mark, unknown.", Tone::Weak);
    for i in &s.inputs {
        let middle = i.value.amount.filter(|_| i.value.range.is_some()).map_or(String::new(), |v| format!(", value used {}", auto(v, &i.unit)));
        let only = i.scenario.as_deref().and_then(|x| s.scenario(x)).map_or(String::new(), |x| format!(", {}", x.name));
        k.tell(&format!("{}{only}: {}{middle} ({}: {})", i.name, amount(i), i.value.evidence.word(), i.value.source), if i.value.amount.is_some() { Tone::Strong } else { Tone::Warn });
    }
}

// ---- Shared by these cards ----

/// The scenarios the card names, in its order, or all; and the selected one.
pub(super) fn shown<'a>(s: &'a Study, card: &Card, f: &Focus) -> Vec<&'a Scenario> {
    let mut v: Vec<&Scenario> = if card.shows.is_empty() { s.scenarios.iter().collect() } else { card.shows.iter().filter_map(|id| s.scenario(id)).collect() };
    v.extend(s.scenario(&f.scenario).filter(|x| !v.contains(x)));
    v
}

/// Each stretch of a P10–P90 band as `ID`band-N, and its two edges, low and high.
pub(super) fn bands(k: &mut Sheet, p: &Plane, id: &str, samples: &[Sample], ink: Ink, name: &str) -> Vec<(Vec<Point>, Vec<Point>)> {
    let mut edges = Vec::new();
    for (i, part) in samples.split(|q| q.band.is_none()).filter(|v| v.len() > 1).enumerate() {
        let edge = |of: fn(Band) -> f64| part.iter().filter_map(|q| q.band.map(|b| p.at(q.at, of(b)))).collect::<Vec<Point>>();
        let (low, high) = (edge(|b| b.p10), edge(|b| b.p90));
        let area: Vec<Point> = high.iter().chain(low.iter().rev()).copied().collect();
        let (top, bottom) = area.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
        let at = r(low[0].x, top, low[low.len() - 1].x - low[0].x, bottom - top);
        k.shape(format!("{id}band-{i}"), Role::Scope, Outline::Polygon(area), at, name, ink);
        edges.push((low, high));
    }
    edges
}

/// "3–6 months", "€3–6k".
pub(super) fn range((low, high): (f64, f64), decimals: usize, unit: &str) -> String {
    let (a, b) = (say(low, decimals, unit), say(high, decimals, unit));
    // Only a unit behind the number, and no minus, can be said once.
    match b.strip_prefix(&format!("{high:.decimals$}")) {
        Some(after) if low >= 0.0 => format!("{}–{b}", a.strip_suffix(after).unwrap_or(&a)),
        _ => format!("{a} to {b}"),
    }
}

pub(super) fn amount(i: &Input) -> String {
    let decimals = |v: f64| (0..2).find(|d| (v * 10f64.powi(*d)).fract().abs() < 1e-6).unwrap_or(2) as usize;
    match (i.value.amount, i.value.range) {
        (None, _) => "Unknown".into(),
        (_, Some((a, b))) => range((a, b), decimals(a).max(decimals(b)), &i.unit),
        (Some(v), None) => auto(v, &i.unit),
    }
}

/// The KPI's value with the card's short form of its unit, or "Unknown".
pub(super) fn reading(card: &Card, kpi: &Kpi, now: Option<Sample>) -> String {
    now.and_then(|q| q.value).map_or("Unknown".into(), |v| say(v, kpi.decimals, card.name(&kpi.unit, &kpi.unit)))
}

/// The ends of the time axis.
pub(super) fn clock(s: &Study) -> (f64, f64) {
    let times = s.times();
    let lo = times.first().map_or(0.0, |t| t.min(0.0));
    (lo, times.last().map_or(s.clock.horizon, |t| t.max(s.clock.horizon)).max(lo + 1e-3))
}

/// The plot of 10 and 12: `kpi` over the whole clock, a faint line and a label per value.
fn plane(k: &mut Sheet, s: &Study, t: &Treatment, kpi: &Kpi, values: Vec<f64>) -> Plane {
    let x = clock(s);
    // Labels the host chose may leave 0 out; without them the axis starts there.
    let (ys, y) = match t.card.y.ticks.as_deref() {
        Some(v @ [_, _, ..]) => (v.to_vec(), v.iter().chain(&values).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)))),
        _ => scale(&t.card.y, values.into_iter()),
    };
    let p = Plane { id: "", area: r(30.0, 32.4, 289.8, 111.6), x, y };
    for (i, v) in ys.iter().enumerate() {
        let (at, words) = (p.at(x.0, *v), auto(*v, &t.card.y.unit));
        k.stroke(format!("grid-{i}"), vec![at, pt(320.0, at.y)], Head::None, words.clone(), Ink::new(Hue::Rule, 1.0));
        k.label(format!("ytick-{i}"), (22.0, at.y + 4.0), Align::End, &words, fit(&words, SMALL, 24.0), Tone::Weak);
    }
    let xs = t.card.x.ticks.clone().unwrap_or_else(|| {
        let span = x.1 - x.0;
        // Months count in quarters, halves and years.
        let months = [1.0, 3.0, 6.0, 12.0, 24.0, 60.0, 120.0].into_iter().filter(|_| s.clock.unit.eq_ignore_ascii_case("month")).find(|m| span / m <= 4.0);
        let step = months.unwrap_or_else(|| crate::charts::nice(span).0);
        // The last label is the end of the clock, and the one before keeps clear of it.
        (0..).map(|i| x.0 + f64::from(i) * step).take_while(|v| *v < x.1 - step * 0.45).chain([x.1]).collect()
    });
    for (i, v) in xs.iter().enumerate() {
        k.label(format!("xtick-{i}"), (p.at(*v, y.0).x, 163.0), Align::Middle, &fmt_value(*v), SMALL, Tone::Weak);
    }
    k.tell(&format!("Horizontal axis: {}, {} to {}. Vertical axis: {} in {}, {} to {}.", s.clock.unit, auto(x.0, ""), auto(x.1, ""), kpi.name, kpi.unit, auto(y.0, ""), auto(y.1, "")), Tone::Strong);
    p
}

fn cursor(k: &mut Sheet, p: &Plane, at: f64, top: f32, bottom: f32) {
    let x = p.at(at, p.y.0).x;
    k.stroke("cursor", vec![pt(x, top), pt(x, bottom)], Head::None, format!("Cursor at {}", fmt_value(at)), Ink::new(Hue::Muted, 1.2).dash(4.0, 3.0));
}

/// The median over time as lines `ID/line-N`, broken where a value is missing. A value between
/// two gaps is a dot.
pub(super) fn course(k: &mut Sheet, p: &Plane, id: &str, samples: &[Sample], ink: Ink, name: &str) {
    for (i, part) in samples.split(|q| q.value.is_none()).filter(|v| !v.is_empty()).enumerate() {
        let points: Vec<Point> = part.iter().filter_map(|q| Some(p.at(q.at, q.value?))).collect();
        if let [c] = points[..] {
            k.shape(format!("{id}/line-{i}"), Role::Mark, Outline::Ellipse, r(c.x - 2.0, c.y - 2.0, 4.0, 4.0), name, Ink::new(ink.hue, 0.0).fill(Fill::Solid));
        } else {
            k.stroke(format!("{id}/line-{i}"), points, Head::None, name, ink);
        }
    }
}

/// A mark on a line at the cursor, set off from it by a rim of the ground. Hollow: somebody chose
/// the value.
pub(super) fn spot(k: &mut Sheet, id: String, (hue, outline): (Hue, Outline), c: Point, size: f32, hollow: bool, name: String) {
    let at = |s: f32| r(c.x - s / 2.0, c.y - s / 2.0, s, s);
    // A square looks larger than a disc as wide.
    let size = if outline == Outline::Box { size - 1.2 } else { size - 1.0 };
    k.shape(format!("{id}-rim"), Role::Mark, outline.clone(), at(size + 2.8), name.clone(), Ink::new(hue, 0.0).fill(Fill::Paper).radius(1.0));
    let ink = if hollow { Ink::new(hue, 2.0).fill(Fill::Paper) } else { Ink::new(hue, 0.0).fill(Fill::Solid) };
    k.shape(id, Role::Mark, outline, at(size), name, ink.radius(1.0));
}

/// Every scenario's reading at the cursor and its whole-run peak, and the target, beside the card.
pub(super) fn tell_kpi(k: &mut Sheet, s: &Study, f: &Focus, kpi: &Kpi) {
    let when = |at: f64| format!("{} {}", s.clock.unit, fmt_value(at));
    let note = if kpi.note.is_empty() { String::new() } else { format!(" ({})", kpi.note) };
    for x in &s.scenarios {
        let now = s.sample(&x.id, &kpi.id, f.at).and_then(|q| Some((q, q.value?)));
        let value = now.map_or(format!("unknown at {}", when(f.at)), |(q, v)| {
            let band = q.band.map_or(String::new(), |b| format!(", P10–P90 {} ({})", range((b.p10, b.p90), kpi.decimals, &kpi.unit), b.evidence.word()));
            format!("{} at {} ({}){band}", kpi.say(v), when(f.at), q.evidence.word())
        });
        let peak = s.peak(&x.id, kpi).map_or(String::new(), |(at, v)| format!("; whole-run {} {} at {}", if kpi.peak == Peak::High { "peak" } else { "low" }, kpi.say(v), when(at)));
        k.tell(&format!("{}{note}, {}: {value}{peak}.", kpi.name, x.name), if now.is_some() { Tone::Strong } else { Tone::Warn });
    }
    if let Some(v) = kpi.target {
        k.tell(&format!("{}: target {}.", kpi.name, kpi.say(v)), Tone::Strong);
    }
}

/// The host's own test of the outcome, beside the card.
pub(super) fn tell_deadline(k: &mut Sheet, s: &Study, kpi: &Kpi) {
    let Some(d) = s.deadline.as_ref().filter(|d| d.kpi == kpi.id) else { return };
    k.tell(&format!("Deadline test: {}. Judged by the host on each run at the deadline ({}{} {}), not read from the nearest plotted {}.", d.name, if d.about { "about " } else { "" }, s.clock.unit, fmt_value(d.at), s.clock.unit), Tone::Strong);
    for x in &s.scenarios {
        let of = x.runs.map_or(String::new(), |n| format!(" of {n}"));
        match d.met.iter().find(|m| m.0 == x.id).and_then(|m| m.1) {
            Some(0) => k.tell(&format!("{}: not met in any{of} runs.", x.name), Tone::Strong),
            Some(n) => k.tell(&format!("{}: met in {n}{of} runs.", x.name), Tone::Strong),
            None => k.tell(&format!("{}: not reported.", x.name), Tone::Warn),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::{Figure, tests::assert_clean};

    fn at(s: &Study, scenario: &str, month: f64) -> Focus {
        let mut f = Focus::new(s);
        assert!(f.pick(s, scenario));
        f.seek(s, month);
        f
    }

    fn card(s: &Study, id: &str, f: &Focus) -> Figure {
        let fig = treatment(s, id, f).unwrap();
        assert_clean(&fig);
        assert_eq!((fig.bounds.w, fig.bounds.h), (380.0, 285.0), "{id}");
        fig
    }

    fn says(f: &Figure, id: &str) -> String {
        f.block(id).unwrap_or_else(|| panic!("no block {id}")).runs[0].text.clone()
    }

    fn middle(f: &Figure, id: &str) -> Point {
        let a = f.block(id).unwrap_or_else(|| panic!("no block {id}")).rect;
        pt(a.x + a.w / 2.0, a.y + a.h / 2.0)
    }

    fn told(f: &Figure, words: &str) -> bool {
        f.details.iter().any(|d| d.1.contains(words))
    }

    fn near(a: Point, x: f32, y: f32) {
        assert!((a.x - x).abs() < 0.1 && (a.y - y).abs() < 0.1, "{a:?} is not {x}, {y}");
    }

    #[test]
    fn courses_follow_the_cursor_and_the_selection() {
        let s = licensing::study();
        let f = card(&s, "c10-change-over-time", &at(&s, "replace-18", 12.0));
        assert_eq!((says(&f, "replace-18/reading"), says(&f, "replace-20/reading")), ("18 posts · 31.7 d".into(), "20 posts · 24.2 d".into()));
        // Where the drawing has them, to the rounding of the fixture's values.
        near(middle(&f, "replace-18/now"), 112.8, 63.28);
        near(middle(&f, "replace-20/now"), 112.8, 91.18);
        assert!(f.ink["replace-18/line-0"].dash.is_none() && f.ink["replace-20/line-0"].dash.is_some());
        assert!(f.block("no-change/reading").is_none() && told(&f, "No change: 22.0 days at month 12") && told(&f, "target 14.0 days") && told(&f, "not met in any of 200 runs"));
        // The baseline joins when it is selected, and nobody changes looks.
        let base = card(&s, "c10-change-over-time", &at(&s, "no-change", 24.0));
        assert_eq!((says(&base, "replace-18/reading"), says(&base, "no-change/reading")), ("18 posts · 35.0 d".into(), "No change · 23.3 d".into()));
        assert_eq!(base.ink["replace-20/line-0"].hue, f.ink["replace-20/line-0"].hue);
        let r = reservoir::study();
        let f = card(&r, "r10-change-over-time", &at(&r, "restricted", 6.0));
        assert!(says(&f, "restricted/reading").ends_with("37 hm³") && f.ink["restricted/now"].fill == Fill::Paper, "an assumption is hollow");
    }

    #[test]
    fn a_gap_breaks_the_line_and_reads_unknown() {
        let mut s = licensing::study();
        let p = &mut s.series[1].samples[4];
        (p.value, p.evidence, p.band) = (None, Evidence::Missing, None);
        let f = at(&s, "replace-18", 12.0);
        let ten = card(&s, "c10-change-over-time", &f);
        assert_eq!(says(&ten, "replace-18/reading"), "18 posts · Unknown");
        assert!(ten.block("replace-18/now").is_none() && ten.ink.contains_key("replace-18/line-1"));
        let twelve = card(&s, "c12-unpredictability", &f);
        assert_eq!(says(&twelve, "band-reading"), "P10–P90 · Unknown");
        assert!(twelve.block("band-1").is_some() && twelve.block("range-p10").is_none());
        assert_eq!(says(&card(&s, "c16-multiple-scales", &f), "decision-time/reading"), "Unknown");
        let none = card(&s, "c16-multiple-scales", &at(&s, "replace-20", 12.0));
        assert!(says(&none, "cash/reading") == "Unknown" && !none.ink.contains_key("cash/line-0"));
    }

    #[test]
    fn the_band_is_the_selected_scenarios_and_can_be_hidden() {
        let s = licensing::study();
        let mut f = at(&s, "replace-18", 12.0);
        let on = card(&s, "c12-unpredictability", &f);
        assert_eq!(says(&on, "band-reading"), "P10–P90 · 29.3–34.1 days");
        near(middle(&on, "range-p10"), 112.8, 72.2);
        near(middle(&on, "range-p90"), 112.8, 54.35);
        assert!(told(&on, "NOT ESTABLISHED: that the system is chaotic"));
        f.bands = false;
        let off = card(&s, "c12-unpredictability", &f);
        assert!(off.blocks.iter().all(|b| !b.id.starts_with("band-") && !b.id.starts_with("range-")) && !off.ink.contains_key("p10-0"));
        assert_eq!(says(&off, "median-reading"), "Median · 31.7 d");
        let line = |f: &Figure| f.wires.iter().find(|w| w.id == "median/line-0").unwrap().points.clone();
        assert_eq!(line(&on), line(&off));
        assert_eq!(says(&card(&s, "c12-unpredictability", &at(&s, "replace-20", 12.0)), "band-reading"), "P10–P90 · 22.4–26.2 days");
    }

    #[test]
    fn inputs_show_how_well_they_are_known() {
        let s = licensing::study();
        let f = card(&s, "c13-unknowns", &Focus::new(&s));
        for (id, name, value, why) in [("opening-time", "Decision time", "21 days", "Specified in the synthetic twin"), ("hiring-lag", "Hiring delay", "3–6 months", "Assumption · low confidence"), ("fee-baseline", "Fee income", "Unknown", "Missing baseline")] {
            assert_eq!([says(&f, &format!("{id}/name")), says(&f, &format!("{id}/value")), says(&f, &format!("{id}/evidence"))], [name, value, why]);
        }
        assert!(says(&f, "fee-baseline/bar") == "?" && f.types.iter().map(|t| t.kind.as_str()).eq(["picture/Check", "picture/Range"]));
        assert!(s.inputs.iter().all(|i| told(&f, &i.value.source)), "what the card leaves out is beside it");
        let r = reservoir::study();
        let f = card(&r, "r13-unknowns", &Focus::new(&r));
        assert!(says(&f, "capacity/evidence") == "Assumption · invented for this example" && says(&f, "leakage/value") == "Unknown" && f.types.is_empty());
        // Any number of inputs: the card grows.
        let mut all = s.clone();
        all.treatments[12].card.shows.clear();
        let f = treatment(&all, "c13-unknowns", &Focus::new(&all)).unwrap();
        assert_clean(&f);
        assert!(f.bounds.h > 700.0);
    }

    #[test]
    fn each_scale_has_its_row_on_one_clock() {
        let s = licensing::study();
        let f = card(&s, "c16-multiple-scales", &at(&s, "replace-18", 12.0));
        assert_eq!(["decision-time", "lapse", "cash"].map(|k| says(&f, &format!("{k}/reading"))), ["31.7 d", "8.65%", "−€250k"]);
        for (k, y) in [("decision-time", 13.5), ("lapse", 79.7), ("cash", 122.1)] {
            near(middle(&f, &format!("{k}/now")), 179.6, y);
        }
        assert_eq!(f.wires.iter().filter(|w| w.id == "cursor").count(), 1);
        assert_eq!(says(&f, "card/standing"), "Experiment · 18 posts · Medians on a shared clock");
        // A course without change is a line, not a division by nothing.
        let flat = card(&s, "c16-multiple-scales", &at(&s, "no-change", 12.0));
        assert!(says(&flat, "cash/reading") == "€0k" && flat.wires.iter().flat_map(|w| &w.points).all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn a_range_says_its_unit_once() {
        assert_eq!(range((3.0, 6.0), 0, "months"), "3–6 months");
        assert_eq!(range((2.0, 4.5), 1, "%"), "2.0–4.5%");
        assert_eq!(range((3.0, 6.0), 0, "€k"), "€3k to €6k");
        assert_eq!(range((-3.0, 6.0), 0, "°C"), "−3 °C to 6 °C");
    }
}
