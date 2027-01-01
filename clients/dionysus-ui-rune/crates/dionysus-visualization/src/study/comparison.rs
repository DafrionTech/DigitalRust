//! The comparison: one KPI over time in every scenario, and the part of the model it is bound to,
//! as in the pilot drawing of #237. The focus chooses the KPI, the scenario drawn on top, the time
//! read and the element marked; the other KPIs, the peaks and the deadline test are beside it.

use super::card::{Plane, Sheet, capital, fit, look};
use super::draw::{auto, details, firm, highlight, intro, link_word, part, source, stocks, tick, titled, when};
use super::evidence::{amount, bands, clock, course, range, reading, shown, spot, tell_deadline, tell_kpi};
use super::*;
use crate::architecture::{Align, Block, Head, Link, Outline, Role, Source, Tone, close_w, r, run, text_w, wrap};
use crate::hierarchy::fmt_value;
use crate::kit::block;
use crate::ink::{Fill, Hue, Ink, rounded};
use crate::{Point, pt};

/// The sheet's width, its left margin, and the width between its margins.
const WIDE: (f32, f32, f32) = (756.0, 26.0, 704.0);
/// The margin of a narrow sheet.
const EDGE: f32 = 12.0;
/// How much wider bold words are than the ones `fit` measures.
const BOLD: f32 = 1.03;
/// Labels of the plot.
const TINY: f32 = 11.0;

/// The linked comparison: the KPI the focus asks for over time in every scenario, with each one's
/// readout at the cursor, and the part of the model the KPI is bound to. 756 points wide and 678
/// high in the form of its design; under [`NARROW`] as wide as the focus.
pub fn compare(s: &Study, f: &Focus) -> Result<Figure, String> {
    s.check()?;
    let mut k = Sheet::new(f);
    let narrow = k.narrow();
    let (all, left, w) = if narrow { (k.w, 0.0, k.w - 2.0 * EDGE) } else { WIDE };
    k.w = w;
    let card = &s.comparison.card;
    // Numbers a person chose are not the result of an experiment.
    let chosen = s.series.iter().flat_map(|x| &x.samples).all(|p| p.value.is_none() || !firm(p.evidence));
    let standing = if chosen { Standing::Hypothesis } else { Standing::Result };
    intro(&mut k, s, f, standing);

    let kpi = f.kpi.as_deref().and_then(|id| s.kpi(id)).or(s.kpis.first());
    let title = kpi.map_or(s.title.clone(), |x| capital(card.name(&x.id, &x.name)));
    let b = k.label(kpi.map_or("title", |x| &x.id), (left, 33.0), Align::Start, &title, fit(&title, 22.0, w / BOLD), Tone::Strong);
    b.runs[0].bold = true;
    (b.rect.w, b.runs[0].rect.w) = (b.rect.w.min(w), b.rect.w.min(w));
    if let Some(x) = kpi {
        b.source = Source::Element(x.id.clone());
        if f.element.as_ref().is_some_and(|e| s.linked(e).contains(&x.id)) {
            b.accent = true;
            b.name = format!("{title}, linked to the selected element");
        }
    }
    let path = if s.comparison.path.is_empty() { format!("{} / {{time}} of {} / {}", s.model.title, fmt_value(s.clock.horizon), s.caution) } else { s.comparison.path.clone() };
    let path = super::card::filled(&path, s, card, f);
    let path = if chosen { format!("{} · {path}", standing.short()) } else { path };
    k.y = lines(&mut k, "path", &path, left, 56.0, w);
    if let Some(x) = kpi {
        chart(&mut k, s, f, x, left, w, narrow);
    }

    // What the KPI depends on.
    let (rule, top) = (k.y + 2.0, k.y + 31.0);
    k.stroke("model/rule", vec![pt(left, rule), pt(left + w, rule)], Head::None, "Above the model", Ink::new(Hue::Rule, 1.0));
    let bound = |x: &Kpi| card.name(&format!("{}/model", x.id), &format!("What {} depends on", x.name.to_lowercase())).to_owned();
    let heading = match kpi {
        _ if f.full => "The whole model".to_owned(),
        Some(x) if x.binds.is_empty() => format!("{} is bound to no model element", x.name),
        Some(x) => bound(x),
        None => "No KPI, so no part of the model".into(),
    };
    k.label("model/title", (left, top), Align::Start, &heading, fit(&heading, 18.0, w / BOLD), Tone::Strong).runs[0].bold = true;
    k.y = top + 10.0;
    let ids: BTreeSet<String> = kpi.into_iter().flat_map(|x| x.binds.iter().cloned()).chain(f.element.clone()).collect();
    let l = part(s, f, &ids);
    let drawn = !narrow && !f.full && kpi.is_some_and(|x| queue(&mut k, s, f, x, left));
    let mut right = all;
    if !drawn && !l.components.is_empty() {
        k.y += 14.0;
        let (from, wires) = (k.blocks.len(), k.wires.len());
        stocks(&mut k, s, &l, left)?;
        if !narrow {
            notation(&mut k, from, wires);
        }
        right = k.blocks[from..].iter().map(|b| b.rect.x + b.rect.w + left).fold(all, f32::max);
    }
    highlight(&mut k, s, f);

    k.tell("Marks: solid, dashed and dotted line, one scenario each, with its value at the cursor; shaded, its P10–P90; upright line, the time read. In the model: box, a stock; two triangles, a flow; thick line, material; thin line, information; ‖, a delay.", Tone::Weak);
    for x in kpi.into_iter().chain(s.kpis.iter().filter(|x| kpi.is_none_or(|k| k.id != x.id))) {
        tell_kpi(&mut k, s, f, x);
    }
    if let Some(d) = &s.deadline
        && let Some(x) = s.kpi(&d.kpi)
    {
        tell_deadline(&mut k, s, x);
    }
    details(&mut k, s, f);
    k.tell(&source(s), Tone::Weak);
    k.tell_marks();
    let h = k.y;
    let mut fig = k.done(Notation::Line, &titled(standing, &s.title));
    fig.bounds = r(if narrow { -EDGE } else { 0.0 }, 0.0, right, h);
    Ok(fig)
}

/// The stock-and-flow notation from block `from` and wire `wires` on, in the inks of this sheet.
fn notation(k: &mut Sheet, from: usize, wires: usize) {
    for b in &k.blocks[from..] {
        let ink = match (b.role, &b.shape) {
            (_, Outline::Text) => continue,
            (Role::Scope, _) => Ink::new(Hue::Rule, 1.0).radius(4.0),
            (_, Outline::Box) if b.role == Role::Node => Ink::new(Hue::Ink, 1.3).fill(Fill::Tint(6)).radius(2.0),
            _ => Ink::new(Hue::Ink, 1.3).fill(Fill::Paper).radius(6.0),
        };
        k.ink.insert(b.id.clone(), ink);
    }
    for w in &k.wires[wires..] {
        let ink = if w.dashed { Ink::new(Hue::Muted, 1.4).dash(5.0, 4.0) } else { Ink::new(Hue::Ink, 2.0) };
        k.ink.insert(w.id.clone(), ink.fill(Fill::Solid));
    }
}

/// `words` in the sheet's second size from baseline `y` down; the baseline after the last line.
fn lines(k: &mut Sheet, id: &str, words: &str, x: f32, y: f32, w: f32) -> f32 {
    // As many characters as the room takes of this text, not of an average one.
    let chars = words.chars().count() as f32 * w / close_w(words, 13.0, false).max(w);
    let v = if close_w(words, 13.0, false) <= w { vec![words.to_owned()] } else { wrap(words, chars as usize) };
    for (i, line) in v.iter().enumerate() {
        let b = k.label(format!("{id}-{i}"), (x, y + 17.0 * i as f32), Align::Start, line, fit(line, 13.0, w), Tone::Weak);
        (b.rect.w, b.runs[0].rect.w) = (b.rect.w.min(w), b.rect.w.min(w));
    }
    y + 17.0 * v.len() as f32
}

/// A scenario's line: the comparison's dashes are longer than a card's.
fn line(i: usize, key: bool) -> Ink {
    let (hue, dash, _) = look(i);
    let dash = match (i % 4, key) {
        // A key's ends are round, and add its width to each dash.
        (1, true) => Some((4.0, 7.0)),
        (1, false) => Some((8.0, 5.0)),
        (3, true) => Some((0.5, 4.5)),
        _ => dash,
    };
    Ink { dash, ..Ink::new(hue, if key { 3.0 } else if i % 4 == 3 { 2.0 } else { 2.6 }) }
}

/// The readouts, the plot and the line that says what is plotted; `k.y` is the baseline after it.
fn chart(k: &mut Sheet, s: &Study, f: &Focus, kpi: &Kpi, left: f32, w: f32, narrow: bool) {
    let card = &s.comparison.card;
    let all: Vec<(&Scenario, usize)> = shown(s, card, f).into_iter().enumerate().map(|(i, x)| (x, card.look(&x.id, i))).collect();
    let pitch = if narrow { w } else { (w + 40.0) / all.len().max(3) as f32 };
    let first = k.y + 12.0;
    for (i, (x, look)) in all.iter().enumerate() {
        let (at, y) = if narrow { (left, first + 54.0 * i as f32) } else { (left + pitch * i as f32, first) };
        let room = pitch - if narrow { 0.0 } else { 40.0 };
        readout(k, s, f, kpi, x, *look, pt(at, y), room);
    }
    let top = first + 75.0 + if narrow { 54.0 * (all.len() as f32 - 1.0) } else { 0.0 };
    let area = if narrow { r(left + 34.0, top, w - 42.0, 160.0) } else { r(left + 28.0, top, w - 40.0, 192.0) };
    let (right, bottom) = (area.x + area.w, area.y + area.h);

    let samples = || all.iter().flat_map(|(x, _)| s.samples(&x.id, &kpi.id));
    if samples().all(|q| q.value.is_none()) {
        let at = r(area.x, area.y, area.w, area.h);
        let words = format!("Unknown: no values supplied for {}, so none is drawn.", kpi.name.to_lowercase());
        let b = k.shape(format!("{}/unknown", kpi.id), Role::Mark, Outline::Box, at, words.clone(), Ink::new(Hue::Muted, 1.3).dash(4.0, 4.0).radius(4.0));
        (b.source, b.dashed) = (Source::Element(kpi.id.clone()), true);
        b.runs = vec![run(r(at.x + 8.0, at.y + at.h / 2.0 - 24.0, at.w - 16.0, 24.0), "?", 18.0, true, Align::Middle, Tone::Warn), run(r(at.x + 8.0, at.y + at.h / 2.0, at.w - 16.0, 18.0), words.clone(), fit(&words, 13.0, at.w - 16.0), false, Align::Middle, Tone::Strong)];
        k.y = bottom + 36.0;
        return;
    }
    // The band counts for the scale even when it is hidden: the lines stay where they are.
    let (lo, hi) = samples().flat_map(|q| q.value.into_iter().chain(q.band.into_iter().flat_map(|b| [b.p10, b.p90]))).chain(kpi.target).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let step = crate::charts::nice(hi - lo).0;
    let (from, to) = ((lo / step).floor() as i64, (hi / step).ceil() as i64);
    let p = Plane { id: "plot/", area, x: clock(s), y: (from as f64 * step, to.max(from + 1) as f64 * step) };
    for (i, v) in (from..=to.max(from + 1)).map(|i| i as f64 * step).enumerate() {
        let (y, words) = (p.at(p.x.0, v).y, auto(v, ""));
        k.stroke(format!("plot/grid-{i}"), vec![pt(area.x, y), pt(right, y)], Head::None, words.clone(), Ink::new(Hue::Rule, 1.0));
        k.label(format!("plot/ytick-{i}"), (area.x - 7.0, y + 4.0), Align::End, &words, fit(&words, TINY, area.x - left + 18.0), Tone::Weak);
    }
    let every = tick(&s.clock.unit, p.x.1 - p.x.0) * if narrow { 2.0 } else { 1.0 };
    let mut v = p.x.0;
    while v <= p.x.1 + every * 1e-6 {
        k.label(format!("plot/xtick-{}", fmt_value(v)), (p.at(v, p.y.0).x, bottom + 19.0), Align::Middle, &fmt_value(v), TINY, Tone::Weak);
        v += every;
    }

    // The first scenario over the others, and the selected one over all.
    let mut order: Vec<_> = all.iter().rev().collect();
    order.sort_by_key(|(x, _)| x.id == f.scenario);
    for (x, i) in order.iter().filter(|_| f.bands) {
        let ink = Ink::new(look(*i).0, 0.0).fill(Fill::Wash(if *i == 3 { 7 } else { 13 }));
        let from = k.blocks.len();
        bands(k, &p, &format!("{}/{}/", kpi.id, x.id), s.samples(&x.id, &kpi.id), ink, &format!("P10–P90 band of {}", x.name));
        k.blocks[from..].iter_mut().for_each(|b| b.source = Source::Element(x.id.clone()));
    }
    if let Some(t) = kpi.target {
        let y = p.at(p.x.0, t).y;
        let words = card.name(&format!("{}/target", kpi.id), &format!("Target {}", auto(t, card.name(&kpi.unit, &kpi.unit)))).to_owned();
        k.stroke("plot/target", vec![pt(area.x, y), pt(right, y)], Head::None, format!("Target {}", kpi.say(t)), Ink::new(Hue::Muted, 1.0).dash(5.0, 4.0));
        k.label("plot/target-label", (area.x + 5.0, y - 6.0), Align::Start, &words, TINY, Tone::Strong).role = Role::Mark;
    }
    if let Some(d) = s.deadline.as_ref().filter(|d| d.kpi == kpi.id) {
        let x = p.at(d.at, p.y.0).x;
        let words = format!("Deadline{} {}", if d.about { " ≈" } else { "," }, when(s, d.at));
        let half = text_w(&words, TINY, true) / 2.0 + 1.0;
        k.stroke("plot/deadline", vec![pt(x, area.y), pt(x, bottom)], Head::None, words.clone(), Ink::new(Hue::Muted, 1.0).dash(3.0, 4.0));
        k.label("plot/deadline-label", (x.clamp(area.x + half, right - half), area.y - 9.0), Align::Middle, &words, TINY, Tone::Weak);
    }
    let x = p.at(f.at, p.y.0).x;
    k.stroke("plot/cursor", vec![pt(x, area.y), pt(x, bottom)], Head::None, format!("Cursor at {}", when(s, f.at)), Ink::new(Hue::Ink, 1.2));
    for (x, i) in order {
        let id = format!("{}/{}", kpi.id, x.id);
        course(k, &p, &id, s.samples(&x.id, &kpi.id), line(*i, false), &format!("{}, {}", kpi.name, x.name));
        if let Some((q, v)) = s.sample(&x.id, &kpi.id, f.at).and_then(|q| Some((q, q.value?))) {
            let (hue, _, outline) = look(*i);
            let size = if outline == Outline::Box { 7.8 } else { 8.7 };
            spot(k, format!("{id}/now"), (hue, outline), p.at(f.at, v), size, !firm(q.evidence), format!("{}, {}: {}", x.name, when(s, f.at), kpi.say(v)));
        }
    }

    let gaps: BTreeSet<u64> = s.times().windows(2).map(|t| (t[1] - t[0]).to_bits()).collect();
    let pace = match gaps.iter().map(|g| f64::from_bits(*g)).collect::<Vec<_>>()[..] {
        [g] if s.clock.unit.eq_ignore_ascii_case("month") => if g == 3.0 { "Quarterly medians" } else if g == 1.0 { "Monthly medians" } else { "Medians" },
        _ => "Medians",
    };
    let mut words = format!("{pace} in {}", kpi.unit);
    if !kpi.note.is_empty() {
        words += &format!(" ({})", kpi.note);
    }
    if f.bands && samples().any(|q| q.band.is_some()) {
        words += " / Shading shows the 10th–90th percentiles";
    }
    words += &format!(" / Time in {}s", s.clock.unit);
    k.y = lines(k, "plot/caption", &words, left, bottom + 52.0, w);
}

/// A scenario's line, name, value at the cursor and P10–P90, as one block that selects it.
#[allow(clippy::too_many_arguments)] // one call; a struct would only rename them
fn readout(k: &mut Sheet, s: &Study, f: &Focus, kpi: &Kpi, x: &Scenario, i: usize, at: Point, room: f32) {
    let card = &s.comparison.card;
    let id = format!("{}/{}", kpi.id, x.id);
    k.stroke(format!("{id}/key"), vec![pt(at.x + 1.5, at.y), pt(at.x + 24.5, at.y)], Head::None, format!("Line of {}", x.name), line(i, true));
    let now = s.sample(&x.id, &kpi.id, f.at);
    let (name, value) = (card.name(&x.id, &x.name), reading(card, kpi, now));
    let band = now.and_then(|q| q.band).filter(|_| f.bands).map(|b| range((b.p10, b.p90), kpi.decimals, card.name(&kpi.unit, &kpi.unit)));
    let size = fit(&value, 21.0, room / BOLD);
    // The range stands at 85 unless the value needs more.
    let after = (close_w(&value, size, true) + 10.0).max(85.0);
    let words = |x: f32, y: f32, w: f32, t: &str, size: f32, bold: bool, tone: Tone| run(r(x, y - size * 0.35 - size * 0.6, w, size * 1.2), t, size, bold, Align::Start, tone);
    let mut runs = vec![words(at.x + 34.0, at.y + 4.0, room - 34.0, name, fit(name, 14.0, (room - 34.0) / BOLD), true, Tone::Strong), words(at.x, at.y + 34.0, room, &value, size, true, if now.is_some_and(|q| q.value.is_some()) { Tone::Strong } else { Tone::Warn })];
    if let Some(b) = &band {
        runs[1].rect.w = after - 6.0;
        runs.push(words(at.x + after, at.y + 33.0, room - after, b, fit(b, 14.0, room - after), false, Tone::Weak));
    }
    let on = if x.id == f.scenario { ", selected" } else { "" };
    let evidence = now.map_or("", |q| q.evidence.word());
    let says = format!("{}{on}, {}, {}: {value}{}{}", x.name, kpi.name, when(s, f.at), if evidence.is_empty() { String::new() } else { format!(" ({evidence})") }, band.map_or(String::new(), |b| format!(", P10–P90 {b}")));
    // Without ink of its own: a text-only block would take one hue for all its words.
    k.blocks.push(Block { source: Source::Element(x.id.clone()), runs, ..block(id, Role::Mark, Outline::Text, r(at.x, at.y - 13.0, room, 54.0), says) });
}

/// A queue and the capacity that empties it: a stock with one flow in and one out, part of which may
/// return, and the stock whose capacity sets the flow out, filled by hiring toward a set number.
/// `false`, with nothing drawn, for any other part of the model.
fn queue(k: &mut Sheet, s: &Study, f: &Focus, kpi: &Kpi, left: f32) -> bool {
    let m = &s.model;
    let kind = |id: &str| m.component(id).map_or("", |c| c.kind.as_str());
    let bound = |id: &str| kpi.binds.iter().any(|b| b == id);
    let out = |id: &str, how: &str| m.links.iter().filter(|x| x.from == id && x.kind == how).collect::<Vec<&Link>>();
    let into = |id: &str, how: &str| m.links.iter().filter(|x| x.to == id && x.kind == how).collect::<Vec<&Link>>();
    // The capacity is another stock's influence on the flow that empties the queue.
    let found = kpi.binds.iter().filter(|b| kind(b) == "stock").find_map(|q| {
        let [drain] = out(q, "flow")[..] else { return None };
        let limits: Vec<&Link> = into(&drain.to, "influence").into_iter().filter(|x| x.from != *q && kind(&x.from) == "stock" && bound(&x.from)).collect();
        let [limit] = limits[..] else { return None };
        Some((q.as_str(), drain, limit))
    });
    let Some((queue, drain, limit)) = found else { return false };
    let done = drain.to.as_str();
    // Where the work goes, and what of it comes back.
    let (back, gone): (Vec<&Link>, Vec<&Link>) = out(done, "flow").into_iter().partition(|x| kind(&x.to) == "flow");
    let home = match back[..] {
        [] => None,
        [b] => match out(&b.to, "flow")[..] {
            [h] if h.to == queue => Some((b, h)),
            _ => return false,
        },
        _ => return false,
    };
    let fills: Vec<&Link> = into(queue, "flow").into_iter().filter(|x| home.is_none_or(|(_, h)| h.id != x.id)).collect();
    let ([gone], [fill]) = (&gone[..], &fills[..]) else { return false };
    let [source] = into(&fill.from, "flow")[..] else { return false };
    let staff = limit.from.as_str();
    let [hired] = into(staff, "flow")[..] else { return false };
    let [set] = into(&hired.from, "influence")[..] else { return false };
    let placed = [queue, done, staff, &fill.from, &hired.from, &set.from].into_iter().chain(home.map(|(b, _)| b.to.as_str())).collect::<BTreeSet<&str>>();
    // A stock or flow left out would be a part of the answer left out; anything else is told.
    if kpi.binds.iter().any(|b| matches!(kind(b), "stock" | "flow") && !placed.contains(b.as_str())) {
        return false;
    }

    let (card, top) = (&s.comparison.card, k.y);
    let at = |x: f32, y: f32| pt(left + x, top + y);
    let name = |id: &str| capital(card.name(id, &m.name(id)));
    let element = |id: &str| Source::Element(id.to_owned());
    let of = |x: &Link| (Source::Relationship(x.id.clone()), link_word(m, x));
    let thick = Ink::new(Hue::Ink, 2.0).fill(Fill::Solid);
    let thin = Ink::new(Hue::Muted, 1.4).fill(Fill::Solid);
    let wire = |k: &mut Sheet, id: &str, x: &Link, points: Vec<Point>, head: Head, ink: Ink| {
        let (source, says) = of(x);
        k.stroke(id, points, head, says, ink).source = source;
    };
    let level = |k: &mut Sheet, id: &str, c: Point, align: Align, room: f32| {
        if let Some((p, unit)) = s.level(id, &f.scenario, f.at) {
            let words = format!("{} ({})", p.value.map_or("unknown".into(), |v| auto(v, unit)), p.evidence.word());
            k.label(format!("{id}/level"), (c.x, c.y), align, &words, fit(&words, TINY, room), Tone::Weak).source = element(id);
        }
    };

    // What sets the capacity: the number asked for, the wait, the staff.
    let asked: Vec<&Input> = s.inputs.iter().filter(|i| i.element.as_deref() == Some(set.from.as_str()) && i.value.amount.is_some()).collect();
    let mut values: Vec<String> = Vec::new();
    for v in asked.iter().filter_map(|i| i.value.amount).map(|v| auto(v, "")) {
        if !values.contains(&v) {
            values.push(v);
        }
    }
    let (first, second) = match asked.first() {
        Some(i) => (values.join(" or "), if i.unit.is_empty() { name(&set.from) } else { i.unit.clone() }),
        None => (name(&set.from), String::new()),
    };
    let c = at(91.5, 40.0);
    let box_ = r(c.x - 43.0, c.y - 14.0, 86.0, 34.0);
    let words = |y: f32, t: &str, tone: Tone| run(r(box_.x, y - 13.0 * 0.95, box_.w, 15.6), t, fit(t, 13.0, box_.w), false, Align::Middle, tone);
    let runs = vec![words(c.y, &first, Tone::Strong), words(c.y + 15.0, &second, Tone::Weak)];
    k.blocks.push(Block { source: element(&set.from), runs, ..block(&set.from, Role::Node, Outline::Text, box_, format!("{}: {first} {second}", name(&set.from))) });
    wire(k, &set.id, set, vec![at(134.5, 44.0), at(253.8, 44.0)], Head::Arrow, thin);
    let wait = s.relations.iter().find(|x| x.id == hired.from || x.id == set.id || x.id == hired.id).and_then(|x| x.delay.clone());
    if let Some(wait) = &wait {
        for (i, x) in [192.14, 196.14].into_iter().enumerate() {
            k.stroke(format!("{}/delay-{i}", set.id), vec![at(x, 39.0), at(x, 49.0)], Head::None, format!("Delay: {wait}"), Ink::new(Hue::Muted, 1.4));
        }
    }
    let lag = s.inputs.iter().find(|i| i.element.as_deref() == Some(hired.from.as_str()) && i.value.amount.is_some()).filter(|_| wait.is_some());
    let words = lag.map(|i| format!("{} · {}", i.name, amount(i))).or(wait.clone()).unwrap_or_else(|| name(&hired.from));
    let b = k.label(hired.from.clone(), (at(197.1, 0.0).x, at(0.0, 19.0).y), Align::Middle, &words, fit(&words, TINY, 200.0), Tone::Weak);
    (b.source, b.name) = (element(&hired.from), format!("Flow {}: {words}", m.name(&hired.from)));
    let stock = |k: &mut Sheet, id: &str, y: f32| {
        let (rect, words) = (r(at(256.76, 0.0).x, at(0.0, y).y, 106.0, 34.0), name(id));
        let b = k.shape(id, Role::Node, Outline::Box, rect, format!("Stock {}", m.name(id)), Ink::new(Hue::Ink, 1.3).fill(Fill::Tint(6)).radius(2.0));
        (b.source, b.runs) = (element(id), vec![run(rect, words.clone(), fit(&words, 13.0, 98.0), false, Align::Middle, Tone::Strong)]);
    };
    stock(k, staff, 27.0);
    level(k, staff, at(309.8, 77.0), Align::Middle, 200.0);

    // Its capacity, on the valve that empties the queue.
    wire(k, &format!("{}/from", limit.id), limit, vec![at(365.8, 44.0), at(463.4, 44.0)], Head::Arrow, thin);
    let words = if limit.label.is_empty() { format!("{} capacity", m.name(done)) } else { limit.label.clone() };
    let v = wrap(&capital(&words), (words.chars().count() / 2 + 2).max(9));
    let h = 15.0 * v.len().max(1) as f32;
    let rect = r(at(467.4, 0.0).x, at(0.0, 45.0).y - h / 2.0, 100.0, h);
    let b = k.shape(format!("{}/label", limit.id), Role::Node, Outline::Text, rect, format!("{}: {words}", link_word(m, limit)), Ink::new(Hue::Ink, 0.0));
    b.source = Source::Relationship(limit.id.clone());
    b.runs = v.iter().enumerate().map(|(i, t)| run(r(rect.x, rect.y + 15.0 * i as f32, rect.w, 15.0), t.clone(), fit(t, 13.0, rect.w), false, Align::Middle, Tone::Strong)).collect();
    wire(k, &limit.id, limit, vec![at(517.4, 63.0), at(517.4, 109.0)], Head::Arrow, thin);

    // The queue: what comes, what waits, what leaves and what returns.
    let y = 119.0;
    wire(k, &source.id, source, vec![at(5.0, y), at(121.9, y)], Head::None, thick);
    wire(k, &fill.id, fill, vec![at(135.9, y), at(252.8, y)], Head::Arrow, thick);
    k.valve(&fill.from, at(128.9, y), (14.0, 12.0), &m.name(&fill.from));
    stock(k, queue, 102.0);
    wire(k, &drain.id, drain, vec![at(365.8, y), at(510.4, y)], Head::None, thick);
    wire(k, &gone.id, gone, vec![at(524.4, y), at(698.0, y)], Head::Arrow, thick);
    k.valve(done, at(517.4, y), (14.0, 12.0), &m.name(done));
    let label = |k: &mut Sheet, id: &str, c: Point, room: f32| {
        let words = name(id);
        k.label(format!("{id}/label"), (c.x, c.y), Align::Middle, &words, fit(&words, 13.0, room), Tone::Strong).source = element(id);
    };
    label(k, &fill.from, at(128.9, 104.0), 230.0);
    label(k, done, at(610.7, 105.0), 160.0);
    level(k, &fill.from, at(128.9, 141.0), Align::Middle, 230.0);
    level(k, queue, at(300.0, 152.0), Align::End, 250.0);
    level(k, done, at(524.0, 141.0), Align::Middle, 110.0);
    if let Some((b, h)) = home {
        let (rework, low) = (b.to.as_str(), 167.0);
        wire(k, &b.id, b, rounded(&[at(640.6, y), at(640.6, low), at(471.6, low)], 12.0), Head::None, thick);
        wire(k, &h.id, h, rounded(&[at(457.6, low), at(309.8, low), at(309.8, 139.0)], 12.0), Head::Arrow, thick);
        k.valve(rework, at(464.6, low), (14.0, 12.0), &m.name(rework));
        label(k, rework, at(464.6, 186.0), 200.0);
        level(k, rework, at(464.6, 203.0), Align::Middle, 200.0);
    }
    k.y = top + 216.0;

    k.tell(&format!("{} serves: {}.", m.name(staff), m.links.iter().filter(|x| x.from == staff).map(|x| m.name(&x.to)).collect::<Vec<_>>().join(", ")), Tone::Strong);
    let drawn: BTreeSet<&str> = k.wires.iter().filter_map(|w| w.source.id()).collect();
    let left: Vec<String> = m.links.iter().filter(|x| !drawn.contains(x.id.as_str()) && x.id != hired.id && bound(&x.from) && bound(&x.to)).map(|x| link_word(m, x)).collect();
    if !left.is_empty() {
        k.tell(&format!("Linked too, and not drawn: {}.", left.join("; ")), Tone::Strong);
    }
    for x in s.relations.iter().filter(|x| x.delay.is_some() && bound(&x.id)) {
        k.tell(&format!("‖ Delay, {}: {} ({}).", m.name(&x.id), x.delay.as_deref().unwrap_or_default(), x.evidence.word()), Tone::Strong);
    }
    true
}
