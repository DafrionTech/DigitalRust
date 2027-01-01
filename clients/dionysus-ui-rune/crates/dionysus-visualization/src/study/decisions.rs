//! The cards of the decisions sheet: 02 Emergence, 03 Self-organisation, 07 Adaptation, 14
//! Distributed control.

use super::card::{NAME, Plane, SMALL, Sheet, capital, fit, look, scale};
use super::draw::{auto, link_word};
use super::*;
use crate::architecture::{Align, Component, Head, Link, Outline, Role, Source, Tone, r, run, text_w};
use crate::ink::{Fill, Hue, Ink};
use crate::{Point, pt};

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, _s: &Study, t: &Treatment, _f: &Focus) -> Result<bool, String> {
    Ok(match (t.concept, &t.content) {
        (Concept::Emergence, Content::Readings(v)) => dumbbells(k, t, v),
        (Concept::SelfOrganisation, Content::Change(both)) => swarm(k, &both.0, &both.1),
        (Concept::Adaptation, Content::Curves(c)) => rules(k, t, c),
        (Concept::DistributedControl, Content::Structure(_, l, same)) => deciders(k, t, l, same),
        _ => false,
    })
}

/// The first group's readings as pairs on one scale: a row for each name, and in it the two
/// conditions, which [`Card::short`] names. Other groups are told beside the card. One to three
/// rows with the same two conditions.
fn dumbbells(k: &mut Sheet, t: &Treatment, v: &[Reading]) -> bool {
    let condition = |x: &Reading| capital(t.card.name(&x.id, &x.name));
    let Some(first) = v.first() else { return false };
    let plotted: Vec<&Reading> = v.iter().filter(|x| x.group == first.group).collect();
    let rows: Vec<&[&Reading]> = plotted.chunks(2).collect();
    let pair = |x: &[&Reading]| x.len() == 2 && x[0].name == x[1].name && x.iter().zip(rows[0]).all(|(a, b)| a.unit == first.unit && condition(a) == condition(b));
    if rows.len() > 3 || !rows.iter().all(|x| pair(x)) {
        return false;
    }
    let (ticks, x) = scale(&t.card.x, plotted.iter().filter_map(|x| x.value.amount));
    let p = Plane { id: "", area: r(92.0, 50.0, 216.0, 96.0), x, y: (0.0, 1.0) };
    k.label("x-title", (5.0, 15.0), Align::Start, &first.group, fit(&first.group, SMALL, 330.0), Tone::Weak);
    for (i, at) in [108.0, 190.0].into_iter().enumerate() {
        let words = condition(rows[0][i]);
        k.mark(format!("key-{i}"), i, pt(at, 35.0), 8.0, i == 0, format!("Mark of {words}"));
        k.label(format!("key-{i}/label"), (at + 11.0, 39.0), Align::Start, &words, fit(&words, 12.5, if i == 0 { 66.0 } else { 135.0 }), Tone::Strong);
    }
    for (i, v) in ticks.iter().enumerate() {
        let x = p.at(*v, 0.0).x;
        k.stroke(format!("grid-{i}"), vec![pt(x, 50.0), pt(x, 144.0)], Head::None, auto(*v, &t.card.x.unit), Ink::new(Hue::Rule, 1.0));
    }
    k.x_ticks(&p, &ticks, &t.card.x.unit);
    let pitch = 96.0 / rows.len() as f32;
    for (i, row) in rows.iter().enumerate() {
        let y = 55.0 + pitch * (i as f32 + 0.5);
        k.label(format!("row-{i}"), (3.0, y + 4.0), Align::Start, &row[0].name, fit(&row[0].name, 12.5, 84.0), Tone::Strong);
        let at = |x: &Reading| x.value.amount.map(|v| (p.at(v, 0.0).x, auto(v, "")));
        let ends = [at(row[0]), at(row[1])];
        // Two values close together push their numbers apart.
        let mut shift = 0.0;
        if let [Some((a, m)), Some((b, n))] = &ends {
            k.stroke(format!("row-{i}/span"), vec![pt(*a, y), pt(*b, y)], Head::None, format!("{}: from {m} to {n}", row[0].name), Ink::new(Hue::Grey, 2.1));
            let need = (text_w(m, NAME, true) + text_w(n, NAME, true)) / 2.0 + 3.0;
            shift = (need - (b - a).abs()).max(0.0) / 2.0 * if b < a { -1.0 } else { 1.0 };
        }
        for (j, (x, end)) in row.iter().zip(&ends).enumerate() {
            if let Some((at, words)) = end {
                k.mark(x.id.clone(), j, pt(*at, y), 10.0, j == 0, told(x, &condition(x)));
                // Larger than the key's mark, so its ring is thicker too; a filled one has none.
                k.ink.entry(x.id.clone()).and_modify(|i| i.width *= 1.25);
                k.label(format!("{}/value", x.id), (at + if j == 0 { -shift } else { shift }, y - 12.0), Align::Middle, words, NAME, Tone::Strong).role = Role::Mark;
            }
        }
        let gone: Vec<String> = row.iter().filter(|x| x.value.amount.is_none()).map(|x| condition(x)).collect();
        if !gone.is_empty() {
            let words = format!("{}: unknown", gone.join(", "));
            k.label(format!("row-{i}/unknown"), (97.0, y + 17.0), Align::Start, &words, fit(&words, SMALL, 210.0), Tone::Warn).role = Role::Mark;
        }
    }
    k.tell("Marks: hollow circle and filled square, the two conditions; the line between them, their difference.", Tone::Weak);
    for x in v {
        k.tell(&format!("{}. {}", x.group, told(x, &condition(x))), if x.value.amount.is_some() { Tone::Strong } else { Tone::Warn });
    }
    true
}

/// A reading in words, with its evidence and source.
fn told(x: &Reading, condition: &str) -> String {
    let v = &x.value;
    let amount = v.amount.map_or("unknown".into(), |a| auto(a, &x.unit));
    let range = v.range.map_or(String::new(), |(a, b)| format!(", range {} to {}", auto(a, ""), auto(b, &x.unit)));
    format!("{}, {condition}: {amount} ({}{range}: {})", x.name, v.evidence.word(), v.source)
}

/// The same agents before and after, each at its own place in a grid of four columns, its shape
/// its tag; a dotted line joins neighbours the data links. At most 16 agents and two tags.
fn swarm(k: &mut Sheet, before: &Landscape, after: &Landscape) -> bool {
    let mut ids: Vec<&str> = Vec::new();
    let mut tags: Vec<&str> = Vec::new();
    for c in before.components.iter().chain(&after.components) {
        if !ids.contains(&c.id.as_str()) {
            ids.push(&c.id);
        }
        if !tags.contains(&c.tag.as_str()) {
            tags.push(&c.tag);
        }
    }
    if ids.is_empty() || ids.len() > 16 || tags.len() > 2 {
        return false;
    }
    let tinted = |i: usize, width: f32| Ink::new(look(i).0, width).fill(Fill::Tint(22));
    for (when, l, left, middle) in [("before", before, 30.0, 79.0), ("after", after, 213.0, 262.0)] {
        let title = capital(&l.title);
        k.label(format!("{when}/title"), (middle, 16.0), Align::Middle, &title, fit(&title, SMALL, 150.0), Tone::Weak);
        let at = |id: &str| ids.iter().position(|x| *x == id).map(|i| (i % 4, i / 4)).map(|(x, y)| pt(left + 32.0 * x as f32, 39.0 + 29.0 * y as f32));
        for x in &l.links {
            let (Some(a), Some(b)) = (at(&x.from), at(&x.to)) else { continue };
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let ends = match (dx.abs(), dy.abs()) {
                (32.0, 0.0) => [pt(a.x + 9.0 * dx.signum(), a.y), pt(b.x - 9.0 * dx.signum(), b.y)],
                (0.0, 29.0) => [pt(a.x, a.y + 10.0 * dy.signum()), pt(b.x, b.y - 10.0 * dy.signum())],
                // A line between two that are not neighbours would run through others.
                _ => {
                    k.tell(&format!("{title}: {}.", link_word(l, x)), Tone::Strong);
                    continue;
                }
            };
            k.stroke(format!("{when}/{}", x.id), ends.to_vec(), Head::None, link_word(l, x), Ink::new(Hue::Grey, 1.1).dash(2.0, 3.0)).source = Source::Relationship(x.id.clone());
        }
        for c in &l.components {
            let (Some(p), Some(i)) = (at(&c.id), tags.iter().position(|t| *t == c.tag)) else { continue };
            let size = if i == 0 { 14.0 } else { 13.0 };
            let place = c.scope.as_deref().map_or(String::new(), |s| format!(", {}", l.name(s)));
            let name = format!("{}{place}, {when}: {}", c.name, c.tag);
            k.shape(format!("{when}/{}", c.id), Role::Node, look(i).2, r(p.x - size / 2.0, p.y - size / 2.0, size, size), name, tinted(i, 1.7).radius(2.0)).source = Source::Element(c.id.clone());
        }
    }
    k.stroke("change", vec![pt(148.0, 83.0), pt(190.0, 83.0)], Head::Arrow, "From before to after", Ink::new(Hue::Muted, 1.8));
    for (i, tag) in tags.iter().enumerate() {
        let (x, words) = ([65.0, 192.0][i], capital(tag));
        k.shape(format!("key-{i}"), Role::Mark, look(i).2, r(x - 5.0, 155.0, 10.0, 10.0), format!("Mark of {words}"), tinted(i, 1.6).radius(1.0));
        k.label(format!("key-{i}/label"), ([77.0, 205.0][i], 164.0), Align::Start, &words, fit(&words, 12.5, [102.0, 130.0][i]), Tone::Strong);
    }
    k.tell("Marks: a circle or a square, one agent and what it does, at the same place before and after; dotted line, neighbours who work together.", Tone::Weak);
    let changed: Vec<String> = before.components.iter().filter_map(|a| after.component(&a.id).filter(|b| b.tag != a.tag).map(|b| format!("{}, {} to {}", a.name, a.tag, b.tag))).collect();
    if !changed.is_empty() {
        k.tell(&format!("Changed: {}.", changed.join("; ")), Tone::Strong);
    }
    true
}

/// A rule before and after on one scale. A mark of the data is where the curve that has a point
/// there starts to respond; the arrow runs from the first curve's start to the second's.
fn rules(k: &mut Sheet, t: &Treatment, c: &Curves) -> bool {
    let [before, after] = &c.curves[..] else { return false };
    let card = &t.card;
    let zone = |along: Along| card.zones.iter().filter(move |z| z.along == along).flat_map(|z| [z.from, z.to]);
    let points = || c.curves.iter().flat_map(|x| &x.points);
    let (xs, x) = scale(&card.x, points().map(|p| p.0).chain(c.marks.iter().map(|m| m.1)).chain(zone(Along::X)));
    let (ys, y) = scale(&card.y, points().map(|p| p.1).chain(zone(Along::Y)));
    // Labelled axes need room for their labels.
    let left = if ys.is_empty() { 27.0 } else { 44.0 };
    let p = Plane { id: "", area: r(left, 44.0, 321.0 - left, 96.5), x, y };
    // Where each curve is steepest; a rule that never answers has no such place.
    let ramp = |x: &Curve| x.points.windows(2).map(|w| (p.at(w[0].0, w[0].1), p.at(w[1].0, w[1].1))).filter(|(a, b)| (a.y - b.y).abs() > 1.0).max_by(|a, b| ((a.1.y - a.0.y).abs() / (a.1.x - a.0.x).abs().max(0.1)).total_cmp(&((b.1.y - b.0.y).abs() / (b.1.x - b.0.x).abs().max(0.1))));
    let (Some(old), Some(new)) = (ramp(before), ramp(after)) else { return false };

    k.label("y-title", (8.0, 14.0), Align::Start, &c.y, fit(&c.y, SMALL, 320.0), Tone::Weak);
    k.zones(&p, &card.zones, 11.0);
    for i in card.zones.iter().enumerate().filter(|(_, z)| z.look.is_some() && z.along == Along::X).map(|(i, _)| i) {
        k.ink.entry(format!("zone-{i}")).and_modify(|i| i.fill = Fill::Tint(8));
    }
    k.y_ticks(&p, &ys, &card.y.unit);
    k.stroke("axes", vec![pt(left - 3.0, 27.0), pt(left - 3.0, 141.0), pt(326.0, 141.0)], Head::None, "Axes", Ink::new(Hue::Grey, 1.1));
    k.x_ticks(&p, &xs, &card.x.unit);
    let under = format!("{} →", c.x);
    k.label("x-title", (170.0, if xs.is_empty() { 164.0 } else { 173.0 }), Align::Middle, &under, fit(&under, SMALL, 320.0), Tone::Weak);

    let looks = [card.look(&before.id, 0), card.look(&after.id, 1)];
    for (x, l) in c.curves.iter().zip(looks) {
        let (hue, dash, _) = look(l);
        // A rule has corners, so neither smoothed nor marked at each of its points.
        k.stroke(x.id.clone(), x.points.iter().map(|q| p.at(q.0, q.1)).collect(), if x.directed { Head::Arrow } else { Head::None }, x.name.clone(), Ink { dash, ..Ink::new(hue, 2.6) });
    }
    let mut starts = [None, None];
    for (i, (name, at)) in c.marks.iter().enumerate() {
        let found = c.curves.iter().enumerate().find_map(|(j, x)| x.points.iter().find(|q| (q.0 - at).abs() < 1e-9).map(|q| (j, p.at(q.0, q.1))));
        if let Some((j, q)) = found {
            k.mark(format!("mark-{i}"), looks[j], q, if looks[j] == 0 { 8.6 } else { 8.0 }, false, name.clone());
            starts[j].get_or_insert(q);
        }
    }
    if let [Some(a), Some(b)] = starts {
        let way = (b.x - a.x).signum();
        if (b.x - a.x).abs() > 30.0 {
            let y = a.y.min(b.y) - 22.0;
            k.stroke("shift", vec![pt(a.x + 7.0 * way, y), pt(b.x - 8.0 * way, y)], Head::Arrow, format!("From {} to {}", before.name, after.name), Ink::new(Hue::Muted, 1.6));
        }
    }
    // The ramp further left is named on its left, the other on its right, each with a leader.
    let first = old.0.x + old.1.x < new.0.x + new.1.x;
    for (x, (a, b), left) in [(before, old, first), (after, new, !first)] {
        let share = if left { 0.37 } else { 0.55 };
        let q = pt(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share);
        let (label, from) = if left { (pt(q.x - 63.0, q.y - 29.0), pt(q.x - 38.0, q.y - 24.0)) } else { (pt(q.x + 15.0, q.y + 24.0), pt(q.x + 10.0, q.y + 11.0)) };
        let words = capital(card.name(&x.id, &x.name));
        let size = fit(&words, NAME, 100.0);
        let half = text_w(&words, size, true) / 2.0 + 1.0;
        let middle = label.x.clamp(p.area.x + half, 340.0 - half);
        k.label(format!("{}/label", x.id), (middle, label.y), Align::Middle, &words, size, Tone::Strong).role = Role::Mark;
        k.stroke(format!("{}/leader", x.id), vec![from, q], Head::None, format!("Names {}", x.name), Ink::new(Hue::Grey, 1.0));
    }
    k.plane_words(&p, &card.words);
    k.tell_curves(c, card);
    true
}

/// Up to three who decide, each between the one signal it receives and the action it controls,
/// and the outcome they share. Anything more in the structure needs the general layout.
fn deciders(k: &mut Sheet, t: &Treatment, l: &Landscape, same: &[(String, String)]) -> bool {
    let mut ends = l.components.iter().filter(|c| l.links.iter().all(|x| x.from != c.id));
    let (Some(outcome), None) = (ends.next(), ends.next()) else { return false };
    let mut parts: Vec<(&Component, &Link, &Component, &Link)> = Vec::new();
    for acts in l.links.iter().filter(|x| x.to == outcome.id) {
        let mut seen = l.links.iter().filter(|x| x.to == acts.from);
        let (Some(sees), None) = (seen.next(), seen.next()) else { return false };
        let (Some(signal), Some(who)) = (l.component(&sees.from), l.component(&acts.from)) else { return false };
        parts.push((signal, sees, who, acts));
    }
    // Every element and link once: no signal shared, none that nobody uses.
    let n = parts.len();
    let used: BTreeSet<&str> = parts.iter().flat_map(|x| [x.0.id.as_str(), x.2.id.as_str()]).collect();
    if n == 0 || n > 3 || used.len() != 2 * n || l.components.len() != 2 * n + 1 || l.links.len() != 2 * n {
        return false;
    }
    let element = |id: &str| Source::Element(same.iter().find(|x| x.0 == id).map_or(id, |x| &x.1).to_owned());
    let name = |c: &Component| capital(t.card.name(&c.id, &c.name));
    const PITCH: f32 = 116.0;
    for (i, (signal, sees, who, acts)) in parts.iter().enumerate() {
        let hue = look(i).0;
        let x = 170.0 + (i as f32 - (n - 1) as f32 / 2.0) * PITCH;
        let line = |k: &mut Sheet, id: String, source: Source, y: f32, words: &str, size: f32, tone: Tone| {
            k.label(id, (x, y), Align::Middle, words, fit(words, size, PITCH - 12.0), tone).source = source;
        };
        line(k, signal.id.clone(), element(&signal.id), 15.0, &name(signal), NAME, Tone::Strong);
        k.stroke(sees.id.clone(), vec![pt(x, 23.0), pt(x, 38.0)], Head::Arrow, link_word(l, sees), Ink::new(Hue::Muted, 1.5)).source = Source::Relationship(sees.id.clone());
        k.shape(format!("{}/ring", who.id), Role::Mark, Outline::Ellipse, r(x - 13.0, 41.0, 26.0, 26.0), who.name.clone(), Ink::new(hue, 1.3).fill(Fill::Tint(10))).source = element(&who.id);
        k.picture(who.id.clone(), element(&who.id), t.card.picture(&who.id).unwrap_or(Picture::Person), pt(x, 54.0), hue, format!("Decision maker {}", who.name));
        line(k, format!("{}/label", who.id), element(&who.id), 84.0, &name(who), 14.0, Tone::Strong);
        let action = capital(&acts.label);
        if !action.is_empty() {
            line(k, format!("{}/label", acts.id), Source::Relationship(acts.id.clone()), 103.0, &action, SMALL, Tone::Weak);
        }
        k.stroke(acts.id.clone(), feed(x), Head::Arrow, link_word(l, acts), Ink::new(hue, 1.6)).source = Source::Relationship(acts.id.clone());
        let does = if action.is_empty() { "an action that is not supplied" } else { &acts.label };
        k.tell(&format!("{} receives {} and controls {does}, which acts on {}.", who.name, signal.name, outcome.name), Tone::Strong);
    }
    let (at, words) = (r(77.0, 146.0, 186.0, 28.0), name(outcome));
    let b = k.shape(outcome.id.clone(), Role::Node, Outline::Box, at, format!("Shared outcome {}", outcome.name), Ink::new(Hue::Grey, 1.3).fill(Fill::Tint(12)).radius(4.0));
    (b.source, b.runs) = (element(&outcome.id), vec![run(at, words.clone(), fit(&words, NAME, 166.0), false, Align::Middle, Tone::Strong)]);
    k.tell("Marks: a person in a ring, who decides; above it the signal received, under it the action controlled; coloured arrow, what the action acts on.", Tone::Weak);
    true
}

/// From under a decision maker at `x` round one wide bend to the top of the outcome.
fn feed(x: f32) -> Vec<Point> {
    let dx = 170.0 - x;
    if dx.abs() < 1.0 {
        return vec![pt(x, 111.0), pt(x, 142.0)];
    }
    let bend = (0..=12).map(|i| i as f32 / 12.0).map(|t| pt(x + 0.3 * dx * t * t, 119.0 + 11.0 * (2.0 * t - t * t)));
    let to = x + 0.55 * dx;
    std::iter::once(pt(x, 111.0)).chain(bend).chain([pt(to, 130.0), pt(to, 142.0)]).collect()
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

    fn content<'a>(s: &'a mut Study, id: &str) -> &'a mut Content {
        &mut s.treatments.iter_mut().find(|t| t.id == id).unwrap().content
    }

    fn middle(f: &Figure, id: &str) -> Point {
        let b = f.block(id).unwrap_or_else(|| panic!("no block {id}")).rect;
        pt(b.x + b.w / 2.0, b.y + b.h / 2.0)
    }

    fn near(a: Point, x: f32, y: f32) {
        assert!((a.x - x).abs() < 1.3 && (a.y - y).abs() < 1.3, "{a:?} is not at {x}, {y}");
    }

    #[test]
    fn emergence_compares_medians_and_says_what_is_unknown() {
        let mut s = licensing::study();
        let f = card(&s, "c02-emergence");
        for (id, x, y) in [("case-alone", 248.6, 79.0), ("case-together", 297.2, 79.0), ("portal-alone", 183.8, 127.0), ("portal-together", 294.5, 127.0)] {
            near(middle(&f, id), x, y);
        }
        assert!(f.details.iter().any(|d| d.1.contains("Case system, Together: 56%")) && f.details.iter().any(|d| d.1.contains("Portal, Alone: unknown")));
        // A missing median has no mark and no number, only the word; close values stay readable.
        if let Content::Readings(v) = content(&mut s, "c02-emergence") {
            v[0].value = Value::missing("lost");
            v[2].value.amount = Some(37.0);
        }
        let f = card(&s, "c02-emergence");
        assert!(f.block("case-alone").is_none() && f.block("case-alone/value").is_none());
        assert_eq!(f.block("row-0/unknown").unwrap().runs[0].text, "Alone: unknown");
        let (a, b) = (f.block("portal-alone/value").unwrap().rect, f.block("portal-together/value").unwrap().rect);
        assert!(a.x + a.w <= b.x, "{a:?} {b:?}");
        // Three readings are no pairs.
        if let Content::Readings(v) = content(&mut s, "c02-emergence") {
            v.remove(0);
        }
        assert!(treatment(&s, "c02-emergence", &Focus::new(&s)).unwrap().block("key-0").is_none());
    }

    #[test]
    fn officers_keep_their_place_and_identity() {
        let mut s = licensing::study();
        let f = card(&s, "c03-self-organisation");
        for i in 1..=16 {
            let (a, b) = (middle(&f, &format!("before/officer-{i}")), middle(&f, &format!("after/officer-{i}")));
            near(pt(b.x - a.x, b.y - a.y), 183.0, 0.0);
        }
        assert_eq!(f.block("after/officer-3").unwrap().name, "Officer 3, North office, after: inspection");
        assert_eq!((&f.block("before/officer-3").unwrap().shape, &f.block("after/officer-3").unwrap().shape), (&Outline::Ellipse, &Outline::Box));
        assert_eq!(f.wires.iter().filter(|w| w.source != Source::ViewOnly).count(), 16);
        if let Content::Change(both) = content(&mut s, "c03-self-organisation") {
            both.1.components[2].tag = "casework".into();
        }
        assert_eq!(card(&s, "c03-self-organisation").block("after/officer-3").unwrap().shape, Outline::Ellipse);
    }

    #[test]
    fn the_shift_runs_from_the_old_rule_to_the_new() {
        let mut s = licensing::study();
        let f = card(&s, "c07-adaptation");
        near(middle(&f, "mark-0"), 115.0, 128.0);
        near(middle(&f, "mark-1"), 220.0, 128.0);
        assert!(f.ink["rule-before"].dash.is_some() && f.ink["rule-after"].dash.is_none());
        let way = |f: &Figure| {
            let w = f.wires.iter().find(|w| w.id == "shift").unwrap();
            w.points[1].x - w.points[0].x
        };
        assert!(way(&f) < 0.0);
        if let Content::Curves(c) = content(&mut s, "c07-adaptation") {
            let (a, b) = (c.curves[0].points.clone(), c.curves[1].points.clone());
            (c.curves[0].points, c.curves[1].points) = (b, a);
        }
        assert!(way(&card(&s, "c07-adaptation")) > 0.0);
    }

    #[test]
    fn each_decider_has_its_signal_and_action() {
        let mut s = licensing::study();
        let f = card(&s, "c14-distributed-control");
        for (signal, who, action, x) in [("vacancies", "hr", "Recruit", 54.0), ("queue", "operations", "Add shifts", 170.0), ("it-load", "it", "Reschedule", 286.0)] {
            near(middle(&f, who), x, 54.0);
            assert!((middle(&f, signal).x - x).abs() < 1.0);
            assert_eq!(f.block(&format!("{who}-capacity/label")).unwrap().runs[0].text, action);
        }
        // Two deciders on one signal do not fit three columns.
        if let Content::Structure(_, l, _) = content(&mut s, "c14-distributed-control") {
            l.links.push(Link { id: "extra".into(), from: "queue".into(), to: "hr".into(), ..Link::default() });
        }
        assert!(treatment(&s, "c14-distributed-control", &Focus::new(&s)).unwrap().block("hr/ring").is_none());
    }
}
