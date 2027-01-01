//! The cards of the behaviour sheet: 05 Non-linearity, 06 Domains of stability, 08 Path
//! dependency, 09 Tipping points.

use super::card::{CARD_W, NAME, Plane, SMALL, Sheet, fit, look, scale};
use super::draw::auto;
use super::*;
use crate::architecture::{Align, Head, Outline, Role, Tone, r, wrap};
use crate::ink::{Fill, Hue, Ink, smooth};
use crate::{Point, pt};

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, _s: &Study, t: &Treatment, _f: &Focus) -> Result<bool, String> {
    match (t.concept, &t.content) {
        // Several curves need a key, which this picture has no room for.
        (Concept::NonLinearity, Content::Curves(c)) if c.curves.len() == 1 => {
            response(k, t, c);
            Ok(true)
        }
        (Concept::DomainsOfStability, Content::Curves(c)) => {
            recovery(k, t, c);
            Ok(true)
        }
        (Concept::PathDependency, Content::Curves(c)) => {
            paths(k, t, c);
            Ok(true)
        }
        (Concept::TippingPoints, Content::Curves(c)) => {
            sweeps(k, t, c);
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// One response curve on labelled axes, with the zones it runs through. A mark of the data at a
/// zone's edge, but not at the end of the axis, is a threshold: a dashed post and a hollow mark; any other is a point to read off.
fn response(k: &mut Sheet, t: &Treatment, c: &Curves) {
    let card = &t.card;
    let curve = &c.curves[0];
    let look = card.look(&curve.id, 0);
    let marks = || c.marks.iter().map(|m| m.1);
    let zone = |along: Along| card.zones.iter().filter(move |z| z.along == along).flat_map(|z| [z.from, z.to]);
    let (xs, x) = scale(&card.x, curve.points.iter().map(|p| p.0).chain(marks()).chain(zone(Along::X)));
    let (ys, y) = scale(&card.y, curve.points.iter().map(|p| p.1).chain(zone(Along::Y)));
    let p = Plane { id: "", area: r(44.0, 33.0, 260.0, 107.0), x, y };
    k.label("y-title", (6.0, 14.0), Align::Start, &c.y, fit(&c.y, SMALL, 320.0), Tone::Weak);
    k.zones(&p, &card.zones, 7.0);
    // One 0 in the corner serves both axes.
    let ys: Vec<f64> = ys.into_iter().filter(|v| *v != 0.0 || p.y.0 != 0.0 || !xs.contains(&0.0) || p.x.0 != 0.0).collect();
    k.y_ticks(&p, &ys, &card.y.unit);
    k.axes(&p, 9.0);
    k.x_ticks(&p, &xs, &card.x.unit);
    k.label("x-title", (174.0, 174.0), Align::Middle, &c.x, fit(&c.x, NAME, 330.0), Tone::Strong);
    let edge = |at: f64| at > p.x.0 && at < p.x.1 && zone(Along::X).any(|e| (e - at).abs() < 1e-9);
    for (i, (name, at)) in c.marks.iter().enumerate().filter(|(_, m)| edge(m.1)) {
        let foot = p.at(*at, p.y.0);
        k.stroke(format!("post-{i}"), vec![pt(foot.x, p.area.y - 9.0), foot], Head::None, name.clone(), Ink::new(Hue::Grey, 1.3).dash(4.0, 4.0));
    }
    k.curve(&p, curve, look, 3.0, false);
    for (i, (name, at)) in c.marks.iter().enumerate() {
        // Only on a point the host gave: nothing is read off between two.
        if let Some(q) = curve.points.iter().find(|q| (q.0 - at).abs() < 1e-9) {
            let hollow = edge(*at);
            k.mark(format!("mark-{i}"), look, p.at(q.0, q.1), if hollow { 9.0 } else { 9.5 }, hollow, name.clone());
        }
    }
    k.plane_words(&p, &card.words);
    k.tell_curves(c, card);
}

/// Courses that settle: a hollow ring where each starts, a disc where it ends, bands behind them.
/// Courses that share a look are one group; the bands and where they end tell groups apart.
fn recovery(k: &mut Sheet, t: &Treatment, c: &Curves) {
    let p = frame(k, t, c, r(35.0, 25.0, 189.0, 121.0), (10.0, 170.0), 21.0, &c.x);
    k.zones(&Plane { id: "", area: r(25.0, p.area.y, 293.0, p.area.h), ..p }, &t.card.zones, 0.0);
    let mut ends: Vec<(Hue, Point)> = Vec::new();
    for (i, curve) in c.curves.iter().enumerate() {
        let hue = look(t.card.look(&curve.id, i)).0;
        let line = smooth(&on(&p, curve));
        let (first, last) = (line[0], line[line.len() - 1]);
        // The arrow stops short of the disc.
        let (head, short) = if curve.directed { (Head::Arrow, 8.0) } else { (Head::None, 4.0) };
        k.stroke(&curve.id, cut(&line, 5.0, length(&line) - short), head, &curve.name, Ink::new(hue, 1.7));
        k.shape(format!("{}/start", curve.id), Role::Mark, Outline::Ellipse, r(first.x - 3.1, first.y - 3.1, 6.2, 6.2), format!("{}: start", curve.name), Ink::new(hue, 1.4).fill(Fill::Paper));
        if !ends.contains(&(hue, last)) {
            ends.push((hue, last));
            k.shape(format!("{}/end", curve.id), Role::Mark, Outline::Ellipse, r(last.x - 4.2, last.y - 4.2, 8.4, 8.4), format!("{}: end", curve.name), Ink::new(hue, 0.0).fill(Fill::Solid));
        }
    }
    k.plane_words(&p, &t.card.words);
    k.tell("Ring: where a course starts. Disc: where it ends.", Tone::Weak);
    k.tell_curves(c, &t.card);
    tell_span(k, c);
}

/// What was done above what came of it, on one time axis, with the interval where what is done is
/// the same. Without [`Card::above`] the outcome takes the whole height.
fn paths(k: &mut Sheet, t: &Treatment, c: &Curves) {
    let card = &t.card;
    let above = card.above.as_ref();
    let all = || above.into_iter().chain([c]).flat_map(|c| &c.curves);
    let (_, x) = scale(&card.x, all().flat_map(|k| k.points.iter().map(|p| p.0)).chain(c.marks.iter().map(|m| m.1)).chain(c.span.iter().flat_map(|s| [s.1, s.2])).chain(card.zones.iter().filter(|z| z.along == Along::X).flat_map(|z| [z.from, z.to])));
    let (_, y) = scale(&card.y, c.curves.iter().flat_map(|k| k.points.iter().map(|p| p.1)).chain(card.zones.iter().filter(|z| z.along == Along::Y).flat_map(|z| [z.from, z.to])));
    let lower = Plane { id: "", area: if above.is_some() { r(70.0, 88.0, 248.0, 60.0) } else { r(70.0, 32.0, 248.0, 116.0) }, x, y };
    let whole = Plane { id: "", area: r(70.0, 25.0, 248.0, 123.0), x, y };
    k.zones(&lower, &card.zones, 0.0);
    if let Some((name, from, to)) = &c.span {
        k.zones(&Plane { id: "span/", ..whole }, &[Zone { name: name.clone(), from: *from, to: *to, ..Zone::default() }], 2.0);
        let (a, b) = (whole.at(*from, y.0), whole.at(*to, y.0));
        // Room for the marks at the end of the axis.
        if let Some(z) = k.blocks.last_mut().filter(|_| b.x > 317.0) {
            z.rect.w += 5.0;
        }
        k.stroke("span/post", vec![pt(a.x, 25.0), pt(a.x, 149.0)], Head::None, name, Ink::new(Hue::Grey, 1.1).dash(3.0, 4.0));
        let middle = (a.x + b.x) / 2.0;
        k.label("span/name", (middle, 15.0), Align::Middle, name, fit(name, SMALL, 2.0 * middle.min(CARD_W - middle)), Tone::Weak);
    }
    if let Some(a) = above {
        let y = scale(&Axis { ticks: Some(Vec::new()), ..Axis::default() }, a.curves.iter().flat_map(|k| k.points.iter().map(|p| p.1))).1;
        let p = Plane { id: "above/", area: r(70.0, 32.0, 248.0, 41.0), x, y };
        side(k, "above/name", 39.0, &a.y, Tone::Weak);
        floor(k, &p);
        for (i, curve) in a.curves.iter().enumerate() {
            let look = card.look(&curve.id, i);
            k.stroke(format!("above/{}", curve.id), pieces(&p, curve, &[]).concat(), Head::None, format!("{}: {}", a.y, curve.name), dashes(look, if i == 0 { 2.8 } else { 2.4 }, 5.0));
        }
    }
    side(k, "name", 114.0, &c.y, Tone::Strong);
    floor(k, &lower);
    for (i, curve) in c.curves.iter().enumerate() {
        let look = card.look(&curve.id, i);
        let line = smooth(&on(&lower, curve));
        let last = line[line.len() - 1];
        k.stroke(&curve.id, line, Head::None, &curve.name, dashes(look, 2.6, 4.0));
        k.mark(format!("{}/end", curve.id), look, last, 8.0, false, format!("{}: end", curve.name));
    }
    let mut keys: Vec<(&Curve, usize)> = Vec::new();
    for (i, curve) in c.curves.iter().enumerate().chain(above.iter().flat_map(|a| a.curves.iter().enumerate())) {
        if !keys.iter().any(|(k, _)| k.id == curve.id) {
            keys.push((curve, card.look(&curve.id, i)));
        }
    }
    for (i, (curve, look)) in keys.iter().enumerate() {
        let (x, y) = (52.0 + 130.0 * (i % 2) as f32, 166.0 + 17.0 * (i / 2) as f32);
        let name = card.name(&curve.id, &curve.name);
        k.stroke(format!("key/{}", curve.id), vec![pt(x, y), pt(x + 22.0, y)], Head::None, name, dashes(*look, 2.5, 4.0));
        k.label(format!("key/{}/name", curve.id), (x + 29.0, y + 4.0), Align::Start, name, fit(name, 12.5, 95.0), Tone::Strong);
        k.y = y + 4.0;
    }
    k.plane_words(&lower, &card.words);
    if let Some(a) = above {
        k.tell_curves(a, &Card::default());
    }
    k.tell_curves(c, card);
    if card.x.ticks != Some(Vec::new()) || card.y.ticks != Some(Vec::new()) {
        k.tell(&format!("The axes are drawn without labels: {} from {} to {}, {} from {} to {}.", c.x, auto(x.0, &card.x.unit), auto(x.1, &card.x.unit), c.y, auto(y.0, &card.y.unit), auto(y.1, &card.y.unit)), Tone::Strong);
    }
    tell_span(k, c);
}

/// Sweeps up and down one axis, with arrows along each jump and the stretch before it, and a named
/// post at each possible threshold. A sweep back is dashed.
fn sweeps(k: &mut Sheet, t: &Treatment, c: &Curves) {
    let p = frame(k, t, c, r(31.0, 36.0, 288.0, 104.0), (7.0, 177.0), 24.0, &format!("{} →", c.x));
    k.zones(&Plane { id: "", area: r(p.area.x, 30.0, p.area.w, 107.0), ..p }, &t.card.zones, 0.0);
    for (i, (name, at)) in c.marks.iter().enumerate() {
        let x = p.at(*at, p.y.0).x;
        k.stroke(format!("post-{i}"), vec![pt(x, 25.0), pt(x, 140.0)], Head::None, name, Ink::new(Hue::Grey, 1.1).dash(3.0, 4.0));
        let short = t.card.name(name, name);
        // Outside the two thresholds, where the sweeps agree.
        let (x, align, room) = if x < p.area.x + p.area.w / 2.0 { (x - 8.0, Align::End, x - 34.0) } else { (x + 10.0, Align::Start, 330.0 - x) };
        k.label(format!("post-{i}/name"), (x, 79.5), align, short, fit(short, 12.5, room), Tone::Strong).role = Role::Mark;
    }
    for (i, curve) in c.curves.iter().enumerate() {
        let hue = look(t.card.look(&curve.id, i)).0;
        let back = curve.points[curve.points.len() - 1].0 < curve.points[0].0;
        let ink = Ink::new(hue, if back { 2.4 } else { 2.5 });
        let runs = pieces(&p, curve, &c.marks);
        let jumps: Vec<usize> = (0..runs.len()).filter(|j| jump(&runs[*j])).collect();
        let head = if curve.directed && jumps.is_empty() { Head::Arrow } else { Head::None };
        k.stroke(&curve.id, runs.concat(), head, &curve.name, if back { ink.dash(6.0, 4.0) } else { ink });
        for j in jumps.into_iter().filter(|_| curve.directed) {
            let before = j.checked_sub(1).filter(|b| !jump(&runs[*b]));
            for (b, from, to) in before.map(|b| (b, 0.3, 0.58)).into_iter().chain([(j, 0.09, 0.62)]) {
                let l = length(&runs[b]);
                k.stroke(format!("{}/arrow-{b}", curve.id), cut(&runs[b], l * from, l * to), Head::Arrow, format!("{}: direction", curve.name), ink);
            }
        }
        k.tell(&format!("{}: {} line.", curve.name, if back { "dashed" } else { "solid" }), Tone::Weak);
    }
    for (i, w) in t.card.words.iter().enumerate() {
        let at = p.at(w.x, w.y);
        k.label(format!("note-{i}"), (at.x, at.y + SMALL * 0.35), Align::Middle, &w.words, SMALL, Tone::Weak).role = Role::Mark;
    }
    k.tell_curves(c, &t.card);
    tell_span(k, c);
}

/// The axes and their titles round curves drawn in `area`, whose axis lines stand off it; the
/// titles start at and are centred on `titles`, the lower one `under` the axis.
fn frame(k: &mut Sheet, t: &Treatment, c: &Curves, mut area: crate::Rect, titles: (f32, f32), under: f32, x_title: &str) -> Plane {
    let card = &t.card;
    let zone = |along: Along| card.zones.iter().filter(move |z| z.along == along).flat_map(|z| [z.from, z.to]);
    let (xs, x) = scale(&card.x, c.curves.iter().flat_map(|k| k.points.iter().map(|p| p.0)).chain(c.marks.iter().map(|m| m.1)).chain(zone(Along::X)));
    let (ys, y) = scale(&card.y, c.curves.iter().flat_map(|k| k.points.iter().map(|p| p.1)).chain(zone(Along::Y)));
    let bottom = area.y + area.h;
    // Labels take room that the drawings, whose axes have no unit, do not need.
    let left = if ys.is_empty() { 22.0 } else { 44.0 };
    area.w -= left - 22.0;
    area.x += left - 22.0;
    let p = Plane { id: "", area, x, y };
    k.label("y-title", (titles.0, 14.0), Align::Start, &c.y, fit(&c.y, SMALL, 320.0), Tone::Weak);
    k.stroke("axes", vec![pt(left, 25.5), pt(left, bottom), pt(326.0, bottom)], Head::None, "Axes", Ink::new(Hue::Grey, 1.1));
    k.y_ticks(&Plane { id: "", area: r(left, area.y, 326.0 - left, area.h), x, y }, &ys, &card.y.unit);
    k.x_ticks(&p, &xs, &card.x.unit);
    let drop = if xs.is_empty() { under } else { 34.0 };
    k.label("x-title", (titles.1, bottom + drop), Align::Middle, x_title, fit(x_title, SMALL, 320.0), Tone::Weak);
    p
}

/// The line under a plot without axes.
fn floor(k: &mut Sheet, p: &Plane) {
    let y = p.area.y + p.area.h;
    k.stroke(format!("{}floor", p.id), vec![pt(p.area.x, y), pt(p.area.x + p.area.w + 4.0, y)], Head::None, "Axis", Ink::new(Hue::Rule, 1.2));
}

/// A plot's name left of it, a word or two to a line; the lines after the first in tone `rest`.
fn side(k: &mut Sheet, id: &str, y: f32, name: &str, rest: Tone) {
    for (i, line) in wrap(name, 8).iter().enumerate() {
        let (size, tone) = if i == 0 || rest == Tone::Strong { (NAME, Tone::Strong) } else { (SMALL, rest) };
        k.label(format!("{id}-{i}"), (5.0, y + 17.0 * i as f32), Align::Start, line, fit(line, size, 60.0), tone);
    }
}

/// Look `i` as a line, its dash, where it has one, 5 long and `off` apart.
fn dashes(i: usize, width: f32, off: f32) -> Ink {
    let (hue, dash, _) = look(i);
    // The other looks' dashes tell them apart from this one.
    let dash = if i == 1 { Some((5.0, off)) } else { dash };
    Ink { dash, ..Ink::new(hue, width) }
}

/// Says a named interval and what is left between the first two curves at its end.
fn tell_span(k: &mut Sheet, c: &Curves) {
    let Some((name, from, to)) = &c.span else { return };
    let at = |i: usize| c.curves.get(i).and_then(|k| k.points.iter().find(|p| (p.0 - to).abs() < 1e-9)).map(|p| p.1);
    let rest = match (at(0), at(1)) {
        (Some(a), Some(b)) => format!("At its end {} and {} differ by {} (derived).", c.curves[0].name, c.curves[1].name, auto((a - b).abs(), "")),
        _ => "The difference at its end is unknown: a curve has no point there.".into(),
    };
    k.tell(&format!("{name}, {} to {}. {rest}", auto(*from, ""), auto(*to, "")), Tone::Strong);
}

fn on(p: &Plane, c: &Curve) -> Vec<Point> {
    c.points.iter().map(|q| p.at(q.0, q.1)).collect()
}

/// A stretch straight up or down.
fn jump(s: &[Point]) -> bool {
    s.len() == 2 && (s[0].x - s[1].x).abs() < 0.01
}

/// A curve in stretches that start where the last one ended: each jump is one, and what is
/// between jumps and `marks` is smooth.
fn pieces(p: &Plane, c: &Curve, marks: &[(String, f64)]) -> Vec<Vec<Point>> {
    let points = on(p, c);
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..points.len() {
        let steep = |a: usize| points.get(a..a + 2).is_some_and(jump);
        if i + 1 == points.len() || steep(i - 1) || steep(i) || marks.iter().any(|m| (m.1 - c.points[i].0).abs() < 1e-9) {
            out.push(smooth(&points[from..=i]));
            from = i;
        }
    }
    if out.is_empty() { vec![points] } else { out }
}

fn length(line: &[Point]) -> f32 {
    line.windows(2).map(|s| (s[1].x - s[0].x).hypot(s[1].y - s[0].y)).sum()
}

/// The part of `line` between two distances along it; all of it where that leaves nothing.
fn cut(line: &[Point], from: f32, to: f32) -> Vec<Point> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for s in line.windows(2) {
        let l = length(s);
        let (a, b) = ((from - at).max(0.0), (to - at).min(l));
        if a < b {
            let point = |d: f32| pt(s[0].x + (s[1].x - s[0].x) * d / l, s[0].y + (s[1].y - s[0].y) * d / l);
            if out.is_empty() {
                out.push(point(a));
            }
            out.push(point(b));
        }
        at += l;
    }
    if out.is_empty() { line.to_vec() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::{Figure, tests::assert_clean};

    fn card(s: &Study, id: &str) -> Figure {
        let f = treatment(s, id, &Focus::new(s)).unwrap();
        assert_clean(&f);
        assert_eq!((f.bounds.w, f.bounds.h), (380.0, 285.0), "{id}");
        f
    }

    fn curves<'a>(s: &'a mut Study, id: &str) -> (&'a mut Curves, &'a mut Card) {
        let t = s.treatments.iter_mut().find(|t| t.id == id).unwrap();
        let Content::Curves(c) = &mut t.content else { unreachable!() };
        (c, &mut t.card)
    }

    fn wire<'a>(f: &'a Figure, id: &str) -> &'a [Point] {
        &f.wires.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("no wire {id}")).points
    }

    fn said(f: &Figure, words: &str) -> bool {
        f.details.iter().any(|d| d.1.contains(words))
    }

    #[test]
    fn courses_settle_where_the_data_ends() {
        let mut s = licensing::study();
        let f = card(&s, "c06-domains-of-stability");
        let count = |f: &Figure, end: &str| f.blocks.iter().filter(|b| b.id.ends_with(end)).count();
        assert_eq!((count(&f, "/start"), count(&f, "/end")), (6, 2), "one disc where courses meet");
        // A course that does not converge ends in a disc of its own.
        curves(&mut s, "c06-domains-of-stability").0.curves[1].points.last_mut().unwrap().1 = 60.0;
        assert_eq!(count(&card(&s, "c06-domains-of-stability"), "/end"), 3);
        // An axis with a unit gets its labels.
        curves(&mut s, "c06-domains-of-stability").1.y = Axis::default();
        assert!(card(&s, "c06-domains-of-stability").block("ytick-1").is_some());
    }

    #[test]
    fn two_histories_share_an_interval_and_differ_at_its_end() {
        let mut s = licensing::study();
        let f = card(&s, "c08-path-dependency");
        let (zone, post) = (f.block("span/zone-0").unwrap().rect, wire(&f, "span/post")[0].x);
        assert!((zone.x - post).abs() < 0.01);
        // The late step is where the interval starts, and both end on the same posts.
        let (early, late) = (wire(&f, "above/early-hire"), wire(&f, "above/late-hire"));
        assert!(late.iter().filter(|p| (p.x - post).abs() < 0.01).count() >= 2 && early.last() == late.last());
        assert!(said(&f, "differ by 37.4 (derived)") && said(&f, "Vertical axis: Posts allowed"));
        let c = curves(&mut s, "c08-path-dependency");
        c.0.curves[1].points.pop();
        c.1.above = None;
        let f = card(&s, "c08-path-dependency");
        assert!(said(&f, "difference at its end is unknown") && f.wires.iter().all(|w| !w.id.starts_with("above/")));
    }

    #[test]
    fn a_sweep_shows_its_way_at_each_jump() {
        let mut s = licensing::study();
        let f = card(&s, "c09-tipping-points");
        let arrows = |f: &Figure, c: &str| f.wires.iter().filter(|w| w.id.starts_with(&format!("{c}/arrow-"))).map(|w| (w.points[0], *w.points.last().unwrap())).collect::<Vec<_>>();
        let (up, down) = (arrows(&f, "rising"), arrows(&f, "falling"));
        assert!(up.len() == 2 && up[0].1.x > up[0].0.x && up[1].1.y < up[1].0.y, "{up:?}");
        assert!(down.len() == 2 && down[0].1.x < down[0].0.x && down[1].1.y > down[1].0.y, "{down:?}");
        assert!(f.ink["falling"].dash.is_some() && f.ink["rising"].dash.is_none());
        assert!(said(&f, "Marked at 27.1: possible recovery"));
        // Without a jump in the data none is drawn: the arrow is at the curve's end.
        let c = curves(&mut s, "c09-tipping-points").0;
        c.curves[0].points = vec![(0.0, 10.0), (50.0, 40.0), (100.0, 100.0)];
        let f = card(&s, "c09-tipping-points");
        assert!(arrows(&f, "rising").is_empty() && f.wires.iter().any(|w| w.id == "rising" && w.head == Head::Arrow));
    }

    #[test]
    fn a_line_is_cut_by_the_way_along_it() {
        let l = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)];
        assert_eq!(cut(&l, 4.0, 15.0), [pt(4.0, 0.0), pt(10.0, 0.0), pt(10.0, 5.0)]);
        assert_eq!(cut(&l[..1], 4.0, 15.0), l[..1]);
    }
}
