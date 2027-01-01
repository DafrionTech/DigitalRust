//! The cards of the structure sheet: 01 Feedback, 04 Levers and hubs, 11 Open system, 15 Nested
//! systems.

use super::card::{CARD_W, NAME, SMALL, Sheet, capital, fit};
use super::draw::{auto, late, told};
use super::*;
use crate::architecture::{self, Align, Component, Head, Outline, Role, Run, Source, Tone, r, run, text_w, wrap};
use crate::decorate::Decoration;
use crate::ink::{Fill, Hue, Ink, rounded};
use crate::{Point, Rect, pt};

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus) -> Result<bool, String> {
    match (t.concept, &t.content) {
        (Concept::Feedback, Content::Loop(id)) => feedback(k, s, t, f, id),
        (Concept::LeversAndHubs, Content::Hub(id, v)) => hub(k, s, t, f, id, v),
        (Concept::OpenSystem, Content::Structure(_, l, same)) => Ok(boundary(k, t, l, same)),
        (Concept::NestedSystems, Content::Structure(_, l, same)) => Ok(nested(k, t, f, l, same)),
        _ => Ok(false),
    }
}

/// A stock, the flow that drains it with the information that drives it, and, where the loop has
/// one, the flow that returns part of it. Any other loop, and the whole model, are drawn in the
/// stock and flow notation.
fn feedback(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus, id: &str) -> Result<bool, String> {
    let m = &s.model;
    let Some(l) = s.loops.iter().find(|l| l.id == id).filter(|_| !f.full) else { return Ok(false) };
    let mut path = steps(m, l)?;
    let kind = |id: &str| m.component(id).map_or("", |c| c.kind.as_str());
    let Some(first) = path.iter().position(|p| kind(p.1) == "stock") else { return Ok(false) };
    path.rotate_left(first);
    let (stock, flow, back) = match path.iter().map(|p| (p.1, kind(p.1))).collect::<Vec<_>>()[..] {
        [(a, _), (b, "flow")] => (a, b, None),
        [(a, _), (b, "flow"), (c, "flow")] => (a, b, Some(c)),
        _ => return Ok(false),
    };
    let link = |from: &str, to: &str| m.links.iter().find(|x| x.kind == "flow" && x.from == from && x.to == to);
    // The loop's flow has to drain the stock.
    let Some(drain) = link(stock, flow) else { return Ok(false) };
    let name = |id: &str| capital(t.card.name(id, &m.name(id)));
    let of = |x: &architecture::Link| (Source::Relationship(x.id.clone()), format!("{} to {}{}", m.name(&x.from), m.name(&x.to), if x.label.is_empty() { String::new() } else { format!(": {}", x.label) }));
    // The dash ‖ marks a delay, as in the stock and flow notation.
    let wait = |x: &architecture::Link| if late(s, &x.id, &x.to).is_some() { " ‖" } else { "" };
    let level = |id: &str| s.level(id, &f.scenario, f.at).map(|(p, unit)| p.value.map_or("unknown".into(), |v| format!("{} ({})", auto(v, unit), p.evidence.word())));

    let (mid, valve) = (79.0, 206.0);
    let at = r(24.0, 54.0, 93.0, 50.0);
    let title = name(stock);
    let lines = if title.chars().count() > 13 { wrap(&title, 12) } else { vec![title.clone()] };
    let size = lines.iter().map(|w| fit(w, 14.0, at.w - 8.0)).fold(14.0, f32::min).min(44.0 / 1.2 / lines.len() as f32);
    let h = (size * 1.2).ceil();
    let top = at.y + (at.h - h * lines.len() as f32) / 2.0;
    let runs = lines.iter().enumerate().map(|(i, w)| run(r(at.x + 1.0, top + i as f32 * h, at.w - 2.0, h), w.clone(), size, false, Align::Middle, Tone::Strong)).collect();
    let b = k.shape(stock, Role::Node, Outline::Box, at, format!("Stock {title}"), Ink::new(Hue::Blue, 1.7).fill(Fill::Tint(7)).radius(1.0));
    (b.source, b.runs) = (Source::Element(stock.to_owned()), runs);

    // What drains the stock, through the valve, and where it goes.
    let main = Ink::new(Hue::Ink, 2.4);
    let (source, says) = of(drain);
    k.stroke(drain.id.clone(), vec![pt(117.0, mid), pt(valve - 8.0, mid)], Head::None, says, main).source = source;
    k.valve(flow, pt(valve, mid), &m.name(flow));
    k.label(format!("{flow}/label"), (valve, 62.0), Align::Middle, &name(flow), fit(&name(flow), NAME, 170.0), Tone::Strong);
    if let Some(out) = m.links.iter().find(|x| x.kind == "flow" && x.from == flow && Some(x.to.as_str()) != back) {
        let (source, says) = of(out);
        let (picture, named) = (t.card.picture(&out.to), m.name(&out.to));
        let (end, head) = if picture.is_some() { (307.0, Head::None) } else { (302.0, Head::Arrow) };
        k.stroke(out.id.clone(), vec![pt(valve + 8.0, mid), pt(end, mid)], head, says, main).source = source;
        match picture {
            Some(p) => k.picture(out.to.clone(), Source::Element(out.to.clone()), p, pt(318.0, 78.0), Hue::Blue, named),
            None => {
                let c = r(304.0, mid - 13.0, 26.0, 26.0);
                let b = k.shape(out.to.clone(), Role::Node, Outline::Ellipse, c, format!("Source or sink {named}"), Ink::new(Hue::Grey, 1.4).dash(3.0, 3.0));
                b.source = Source::Element(out.to.clone());
                k.label(format!("{}/label", out.to), (317.0, mid + 30.0), Align::Middle, &capital(&named), fit(&capital(&named), SMALL, 60.0), Tone::Weak);
            }
        }
    }

    // The information that drives the flow, over the top.
    let drives = &m.links[path[0].0];
    if drives.kind != "flow" {
        let (source, says) = of(drives);
        let corner = [pt(71.0, 48.0), pt(71.0, 21.0), pt(valve, 21.0), pt(valve, 44.0)];
        let words = format!("{}{}", capital(&drives.label), wait(drives));
        let w = k.stroke(drives.id.clone(), rounded(&corner, 16.0), Head::Arrow, says, Ink::new(Hue::Blue, 1.6).dash(4.0, 4.0));
        w.source = source;
        if !words.is_empty() {
            let size = fit(&words, NAME, 108.0);
            let room = (text_w(&words, size, true) + 10.0).ceil().min(110.0);
            w.label = Some(run(r((71.0 + valve - room) / 2.0, 10.0, room, 21.0), words, size, false, Align::Middle, Tone::Strong));
        }
    }

    // What returns, round the bottom through its own valve.
    if let (Some(back), [_, branch, home]) = (back, &path[..]) {
        let (branch, home) = (&m.links[branch.0], &m.links[home.0]);
        let ink = Ink::new(Hue::Orange, 2.6);
        let (x, bottom, middle) = (271.0, 145.0, 171.0);
        let (source, says) = of(branch);
        k.stroke(branch.id.clone(), rounded(&[pt(x, mid), pt(x, bottom), pt(middle + 8.0, bottom)], 20.0), Head::None, says, ink).source = source;
        let (source, says) = of(home);
        k.stroke(home.id.clone(), rounded(&[pt(middle - 8.0, bottom), pt(71.0, bottom), pt(71.0, 106.0)], 20.0), Head::Arrow, says, ink).source = source;
        k.shape(format!("{}/start", branch.id), Role::Mark, Outline::Ellipse, r(x - 3.3, mid - 3.3, 6.6, 6.6), "Where the return leaves the flow", Ink::new(Hue::Orange, 0.0).fill(Fill::Solid));
        k.valve(back, pt(middle, bottom), &m.name(back));
        k.label(format!("{back}/label"), (middle, 131.0), Align::Middle, &name(back), fit(&name(back), NAME, 180.0), Tone::Strong);
        let caption = format!("{}{}", capital(if home.label.is_empty() { &branch.label } else { &home.label }), wait(home));
        if !caption.is_empty() {
            k.label(format!("{}/label", home.id), (middle, 169.0), Align::Middle, &caption, fit(&caption, SMALL, 260.0), Tone::Weak);
        }
    }
    // Amounts at the cursor, where the host gives them over time.
    if let Some(words) = level(stock) {
        let (x, align) = if back.is_some() { (124.0, Align::Start) } else { (70.5, Align::Middle) };
        let y = if back.is_some() { 98.0 } else { 122.0 };
        k.label(format!("{stock}/level"), (x, y), align, &words, fit(&words, SMALL, 140.0), Tone::Weak);
    }
    if let Some(words) = level(flow).filter(|_| back.is_none()) {
        // Two lines: a rate's unit is long.
        for (i, w) in words.replacen(" (", "\n(", 1).lines().enumerate() {
            k.label(format!("{flow}/level-{i}"), (valve, 104.0 + i as f32 * 16.0), Align::Middle, w, fit(w, SMALL, 150.0), Tone::Weak);
        }
    }
    // The sign only where the host supplies it.
    if let Some((p, _)) = &l.polarity {
        let (word, letter) = if *p == Polarity::Positive { ("Reinforcing loop", "R") } else { ("Balancing loop", "B") };
        let c = if back.is_some() { pt(171.0, 108.0) } else { pt(140.0, 50.0) };
        let at = r(c.x - 9.0, c.y - 9.0, 18.0, 18.0);
        k.shape(format!("{}/sign", l.id), Role::Mark, Outline::Ellipse, at, word, Ink::new(Hue::Muted, 1.3).fill(Fill::Paper)).runs = vec![run(at, letter, SMALL, false, Align::Middle, Tone::Strong)];
    }
    k.tell("Marks: box, a stock; two triangles, a flow; solid line, material; dashed line, information; orange line, what returns; ‖, a delay.", Tone::Weak);
    told(k, s, l, &path);
    for x in s.relations.iter().filter(|x| [stock, flow].contains(&x.id.as_str()) || Some(x.id.as_str()) == back) {
        k.tell(&format!("{}: {} ({}: {})", m.name(&x.id), x.equation, x.evidence.word(), x.source), Tone::Strong);
    }
    Ok(true)
}

/// The `i`th of `n` places on a card's width, `pitch` apart for two and closer for three.
fn spread(i: usize, n: usize, pitch: f32) -> f32 {
    CARD_W / 2.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * if n > 2 { 110.0 } else { pitch }
}

/// A quadratic curve from `a` to `b` that `c` pulls.
fn bend(a: Point, c: Point, b: Point) -> Vec<Point> {
    (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let (p, q, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            pt(p * a.x + q * c.x + w * b.x, p * a.y + q * c.y + w * b.y)
        })
        .collect()
}

/// A line of words centred in a box that holds more than one, its baseline at `y`.
fn centred(at: Rect, y: f32, words: &str, size: f32, tone: Tone) -> Run {
    let (size, h) = (fit(words, size, at.w - 6.0), (size * 1.2).ceil());
    run(r(at.x + 1.0, y - size * 0.35 - h / 2.0, at.w - 2.0, h), words, size, false, Align::Middle, tone)
}

/// How many pictograms the card lists for `id`.
fn count(t: &Treatment, id: &str) -> usize {
    t.card.pictures.iter().filter(|p| p.0 == id).count()
}

/// `n` of `id`'s pictogram in a row `pitch` apart around `c`: one block, so they are selected as
/// the one thing they stand for. `false` where the card has none.
#[allow(clippy::too_many_arguments)] // one call per element; a struct would only rename them
fn row(k: &mut Sheet, t: &Treatment, id: &str, source: Source, n: usize, c: Point, pitch: f32, hue: Hue, name: String) -> bool {
    let Some(picture) = t.card.picture(id) else { return false };
    let half = (n as f32 - 1.0) / 2.0 * pitch;
    let known = k.decorations.len();
    k.picture(id, source, picture, pt(c.x - half, c.y), hue, name);
    // A question mark is no icon: one is enough.
    if let Some(first) = k.decorations.get(known).cloned() {
        k.decorations.extend((1..n).map(|i| Decoration { rect: r(first.rect.x + i as f32 * pitch, first.rect.y, first.rect.w, first.rect.h), ..first.clone() }));
        k.blocks.last_mut().expect("just pushed").rect.w += 2.0 * half;
    }
    true
}

/// A value, or that it is unknown, with its evidence, source and range.
fn known(v: &Value, unit: &str) -> String {
    let range = v.range.map_or(String::new(), |(a, b)| format!(", range {} to {}", auto(a, ""), auto(b, unit)));
    format!("{} ({}: {}{range})", v.amount.map_or("unknown".into(), |x| auto(x, unit)), v.evidence.word(), v.source)
}

/// One shared resource, the work that draws on it, and a reading per scenario. The whole model,
/// and more than three of either, are drawn in the stock and flow notation.
fn hub(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus, id: &str, v: &[Reading]) -> Result<bool, String> {
    let m = &s.model;
    let uses: Vec<&architecture::Link> = m.links.iter().filter(|l| l.from == id).collect();
    let targets: BTreeSet<&str> = uses.iter().map(|l| l.to.as_str()).collect();
    if f.full || uses.is_empty() || uses.len() > 3 || targets.len() < uses.len() || v.len() > 3 || v.iter().any(|x| x.group != v[0].group) {
        return Ok(false);
    }
    let mid = CARD_W / 2.0;
    let (whole, pool) = (m.name(id), Source::Element(id.to_owned()));
    let title = capital(t.card.name(id, &whole));
    let pictured = row(k, t, id, pool.clone(), count(t, id), pt(mid, 36.0), 20.0, Hue::Blue, whole.clone());
    let (own, y) = if pictured { (format!("{id}/name"), 16.0) } else { (id.to_owned(), 40.0) };
    k.label(own, (mid, y), Align::Middle, &title, fit(&title, 14.0, 320.0), Tone::Strong).source = pool;
    for (i, l) in uses.iter().enumerate() {
        let x = spread(i, uses.len(), 174.0);
        // Outer arrows leave the pool to their side, a middle one straight down.
        let side = ((x - mid) / 10.0).clamp(-1.0, 1.0);
        let mut points = bend(pt(mid + side * 14.0, 51.0), pt(mid + side * 15.0, 68.0), pt(x, 68.0));
        points.push(pt(x, 80.0));
        let to = m.name(&l.to);
        k.stroke(l.id.clone(), points, Head::Arrow, format!("{whole} to {to}{}", if l.label.is_empty() { String::new() } else { format!(": {}", l.label) }), Ink::new(Hue::Blue, 1.7)).source = Source::Relationship(l.id.clone());
        let words = capital(t.card.name(&l.to, &to));
        k.label(l.to.clone(), (x, 96.0), Align::Middle, &words, fit(&words, NAME, 100.0), Tone::Strong).source = Source::Element(l.to.clone());
    }
    if let Some(first) = v.first() {
        k.stroke("readings/rule", vec![pt(14.0, 108.0), pt(326.0, 108.0)], Head::None, "Above the readings", Ink::new(Hue::Rule, 1.0));
        // A group has no id: its heading is its key.
        let heading = t.card.name(&first.group, &first.group);
        k.label("readings/group", (mid, 126.0), Align::Middle, heading, fit(heading, SMALL, 320.0), Tone::Weak);
        for (i, x) in v.iter().enumerate() {
            let (c, words, name) = (spread(i, v.len(), 180.0), x.value.amount.map_or("unknown".into(), |a| auto(a, &x.unit)), t.card.name(&x.id, &x.name));
            k.label(x.id.clone(), (c, 149.0), Align::Middle, &words, fit(&words, 14.0, 64.0), Tone::Strong).name = format!("{}, {}: {words}", x.group, x.name);
            k.label(format!("{}/name", x.id), (c, 167.0), Align::Middle, name, fit(name, SMALL, 100.0), Tone::Weak);
            if i + 1 < v.len() {
                let next = spread(i + 1, v.len(), 180.0);
                k.stroke(format!("{}/next", x.id), vec![pt(c + 37.0, 144.0), pt(next - 38.0, 144.0)], Head::Arrow, format!("{} compared with {}", x.name, v[i + 1].name), Ink::new(Hue::Orange, 2.0));
            }
        }
        k.tell("Marks: blue arrow, what draws on the shared resource; orange arrow, from one scenario to the next, not a course in time.", Tone::Weak);
    }
    if pictured {
        k.tell(&format!("The pictograms stand for {whole}; their number is not a count."), Tone::Weak);
    }
    k.tell(&format!("What depends on {whole}: {}.", uses.iter().map(|l| m.name(&l.to)).collect::<Vec<_>>().join(", ")), Tone::Strong);
    for x in v {
        k.tell(&format!("{}. {}: {}", x.group, x.name, known(&x.value, &x.unit)), Tone::Strong);
    }
    // What sets the resource's own flows is where it can be changed.
    let sets = m.links.iter().filter(|l| m.links.iter().any(|x| x.from == l.to && x.to == id)).map(|l| l.from.as_str());
    let near: BTreeSet<&str> = targets.into_iter().chain(m.links.iter().filter(|l| l.to == id).map(|l| l.from.as_str())).chain(sets).chain([id]).collect();
    for i in s.inputs.iter().filter(|i| i.element.as_deref().is_some_and(|e| near.contains(e))) {
        let of = i.scenario.as_deref().and_then(|x| s.scenario(x)).map_or(String::new(), |x| format!(", {}", x.name));
        k.tell(&format!("{}{of}: {}", i.name, known(&i.value, &i.unit)), Tone::Strong);
    }
    Ok(true)
}

/// The element that occurrence `id` shows, and the words that say so.
fn shown(same: &[(String, String)], id: &str) -> (Source, String) {
    match same.iter().find(|x| x.0 == id) {
        Some((_, e)) => (Source::Element(e.clone()), format!(", one shared element: {e}")),
        None => (Source::Element(id.to_owned()), String::new()),
    }
}

/// A system's boundary with what enters from outside and what arises inside, both to one element.
/// Any other structure is drawn in its notation.
fn boundary(k: &mut Sheet, t: &Treatment, l: &Landscape, same: &[(String, String)]) -> bool {
    let mut systems = l.scopes.iter().filter(|x| !x.external);
    let (Some(system), None) = (systems.next(), systems.next()) else { return false };
    let (inside, outside): (Vec<&Component>, Vec<&Component>) = l.components.iter().partition(|c| !c.external && c.scope.as_ref() == Some(&system.id));
    let [outer] = outside[..] else { return false };
    let Some(enters) = l.links.iter().find(|x| x.from == outer.id) else { return false };
    let Some(target) = inside.iter().find(|c| c.id == enters.to) else { return false };
    let arises = l.links.iter().find(|x| x.to == target.id && x.id != enters.id);
    let inner = arises.and_then(|x| inside.iter().find(|c| c.id == x.from && c.id != target.id));
    // Nothing of the structure may be left out of the picture.
    if l.links.len() != 1 + usize::from(arises.is_some()) || inside.len() != 1 + usize::from(inner.is_some()) || arises.is_some() != inner.is_some() {
        return false;
    }
    let amount = |c: &Component| if c.note.is_empty() { "unknown".to_owned() } else { c.note.clone() };

    let frame = r(111.0, 11.0, 223.0, 155.0);
    let name = t.card.name(&system.id, &system.name);
    let size = fit(name, SMALL, 200.0);
    let b = k.shape(system.id.clone(), Role::Scope, Outline::Box, frame, format!("System {}", system.name), Ink::new(Hue::Blue, 0.0).fill(Fill::Tint(4)).radius(14.0));
    (b.source, b.runs) = (shown(same, &system.id).0, vec![run(r(124.0, 31.0 - size * 0.35 - 8.0, 206.0, 16.0), name, size, false, Align::Start, Tone::Weak)]);
    k.stroke(format!("{}/boundary", system.id), vec![pt(111.0, 165.0), pt(111.0, 12.0), pt(334.0, 12.0), pt(334.0, 165.0), pt(111.0, 165.0)], Head::None, format!("Boundary of {}", system.name), Ink::new(Hue::Grey, 1.2).dash(5.0, 5.0));

    // Who or what a flow starts from: pictograms, or a dashed circle, over an amount and a name.
    let origin = |k: &mut Sheet, c: &Component, at: Point, hue: Hue, size: f32, y: f32, line: f32| {
        let (source, more) = shown(same, &c.id);
        let name = format!("{}: {}{}{more}", c.name, amount(c), if c.external { ", outside the system" } else { "" });
        if !row(k, t, &c.id, source.clone(), if c.id == outer.id { 1 } else { count(t, &c.id) }, at, 18.0, hue, name.clone()) {
            k.shape(c.id.clone(), Role::Node, Outline::Ellipse, r(at.x - 11.0, at.y - 11.0, 22.0, 22.0), name, Ink::new(Hue::Grey, 1.4).dash(3.0, 3.0)).source = source.clone();
        }
        // Centred on the column, not on a stack's front sheet.
        let x = if c.id == outer.id { 42.0 } else { 276.0 };
        let (words, label) = (amount(c), t.card.name(&c.id, &c.name));
        let b = k.label(format!("{}/amount", c.id), (x, y), Align::Middle, &words, size, Tone::Strong);
        b.rect = r(x - 38.0, y - 14.0, 76.0, line + 18.0);
        (b.source, b.name, b.runs) = (source, format!("{}: {words}", c.name), vec![centred(b.rect, y, &words, size, Tone::Strong), centred(b.rect, y + line, label, SMALL, Tone::Weak)]);
    };
    // A second picture is a sheet behind the first, not one beside it.
    let stacked = count(t, &outer.id) > 1;
    if let Some(p) = t.card.picture(&outer.id).filter(|_| stacked) {
        k.picture(format!("{}/behind", outer.id), shown(same, &outer.id).0, p, pt(32.0, 53.0), Hue::Grey, format!("{}, more of them", outer.name));
        // A node may not overlap another.
        k.blocks.last_mut().expect("just pushed").role = Role::Mark;
    }
    origin(k, outer, pt(if stacked { 41.0 } else { 42.0 }, 48.0), Hue::Blue, 14.0, 84.0, 17.0);
    k.stroke(enters.id.clone(), vec![pt(63.0, 50.0), pt(159.0, 50.0), pt(159.0, 76.0)], Head::Arrow, format!("{} to {}: {}, from outside", outer.name, target.name, enters.label), Ink::new(Hue::Blue, 2.0)).source = Source::Relationship(enters.id.clone());

    let at = r(128.0, 80.0, 94.0, 47.0);
    let (source, more) = shown(same, &target.id);
    let b = k.shape(target.id.clone(), Role::Node, Outline::Box, at, format!("{}: {}{more}", target.name, amount(target)), Ink::new(Hue::Blue, 1.6).fill(Fill::Paper).radius(2.0));
    (b.source, b.runs) = (source, vec![centred(at, 100.0, &amount(target), 14.0, Tone::Strong), centred(at, 117.0, t.card.name(&target.id, &target.name), SMALL, Tone::Weak)]);

    if let (Some(c), Some(x)) = (inner, arises) {
        origin(k, c, pt(277.0, 54.0), Hue::Orange, NAME, 79.0, 15.0);
        k.stroke(x.id.clone(), vec![pt(277.0, 102.0), pt(277.0, 145.0), pt(175.0, 145.0), pt(175.0, 132.0)], Head::Arrow, format!("{} to {}: {}, from inside", c.name, target.name, x.label), Ink::new(Hue::Orange, 2.0)).source = Source::Relationship(x.id.clone());
        if !x.label.is_empty() {
            // On the zone's ground, where a line's own label would be white.
            let at = r(203.0, 135.0, 66.0, 19.0);
            let b = k.shape(format!("{}/label", x.id), Role::Mark, Outline::Box, at, x.label.clone(), Ink::new(Hue::Blue, 0.0).fill(Fill::Tint(4)).radius(3.0));
            (b.source, b.runs) = (Source::Relationship(x.id.clone()), vec![centred(at, 149.0, &x.label, NAME, Tone::Strong)]);
        }
    }
    k.tell(&format!("Marks: dashed frame, the boundary of {}; blue, what enters from outside; orange, what arises inside.", system.name), Tone::Weak);
    for (x, where_) in [(Some(enters), "from outside"), (arises, "from inside")] {
        if let Some(x) = x {
            k.tell(&format!("{} → {}, {where_}: {}", l.name(&x.from), l.name(&x.to), if x.label.is_empty() { "amount unknown" } else { &x.label }), Tone::Strong);
        }
    }
    true
}

/// A goal with the targets it is made of inside it. What each box holds is told; a structure of
/// more levels, or of more than three boxes, is drawn in its notation.
fn nested(k: &mut Sheet, t: &Treatment, f: &Focus, l: &Landscape, same: &[(String, String)]) -> bool {
    let mut roots = l.scopes.iter().filter(|x| x.parent.is_none());
    let (Some(root), None) = (roots.next(), roots.next()) else { return false };
    let parts: Vec<&architecture::Scope> = l.scopes.iter().filter(|x| x.parent.as_ref() == Some(&root.id)).collect();
    if parts.is_empty() || parts.len() > 3 || parts.len() + 1 < l.scopes.len() || !l.links.is_empty() {
        return false;
    }
    let frame = r(7.0, 8.0, 326.0, 158.0);
    let b = k.shape(root.id.clone(), Role::Scope, Outline::Box, frame, format!("Goal {}", root.name), Ink::new(Hue::Blue, 0.0).fill(Fill::Tint(5)).radius(9.0));
    (b.source, b.runs) = (shown(same, &root.id).0, vec![centred(frame, 31.0, t.card.name(&root.id, &root.name), 14.0, Tone::Strong)]);
    // The frame is grey and the ground is not, so the frame is a line of its own.
    let corners = [pt(170.0, 8.0), pt(333.0, 8.0), pt(333.0, 166.0), pt(7.0, 166.0), pt(7.0, 8.0), pt(170.0, 8.0)];
    k.stroke(format!("{}/frame", root.id), rounded(&corners, 9.0), Head::None, format!("Frame of {}", root.name), Ink::new(Hue::Grey, 1.3));
    if f.expanded {
        let w = (302.0 - 8.0 * (parts.len() as f32 - 1.0)) / parts.len() as f32;
        for (i, x) in parts.iter().enumerate() {
            let (hue, _, _) = super::card::look(i);
            let at = r(19.0 + i as f32 * (w + 8.0), 47.0, w, 106.0);
            let (source, more) = shown(same, &x.id);
            // A light edge is a tinted box under a white one: an outline has the hue in full.
            let edge = |e: f32| r(at.x - e, at.y - e, at.w + 2.0 * e, at.h + 2.0 * e);
            k.shape(x.id.clone(), Role::Scope, Outline::Box, edge(0.65), format!("{}, part of {}{more}", x.name, root.name), Ink::new(hue, 0.0).fill(Fill::Tint(55)).radius(6.65)).source = source.clone();
            // "≤ 14 days, end of 2028": the target, then by when.
            let (target, by) = x.note.split_once(", ").unwrap_or((&x.note, ""));
            let target = if target.is_empty() { "unknown" } else { target };
            let b = k.shape(format!("{}/target", x.id), Role::Scope, Outline::Box, edge(-0.65), format!("{}: {target}{}", x.name, if by.is_empty() { String::new() } else { format!(", {by}") }), Ink::new(hue, 0.0).fill(Fill::Paper).radius(5.35));
            b.source = source;
            b.runs = vec![centred(at, 69.0, t.card.name(&x.id, &x.name), NAME, Tone::Strong), centred(at, 109.0, target, 18.0, Tone::Strong)];
            if !by.is_empty() {
                b.runs.push(centred(at, 133.0, &capital(by), SMALL, Tone::Weak));
            }
            k.shape(format!("{}/rule", x.id), Role::Mark, Outline::Box, r(at.x + 24.0, 79.3, at.w - 48.0, 1.4), format!("Under {}", x.name), Ink::new(hue, 0.0).fill(Fill::Tint(35)).radius(0.7));
        }
    } else {
        let words = format!("{} inside, closed", parts.len());
        k.label(format!("{}/closed", root.id), (170.0, 96.0), Align::Middle, &words, SMALL, Tone::Weak);
    }
    k.tell("Marks: a box inside another is a part of it.", Tone::Weak);
    k.tell(&format!("{} is made of: {}.", root.name, parts.iter().map(|x| if x.note.is_empty() { format!("{} (target unknown)", x.name) } else { format!("{} ({})", x.name, x.note) }).collect::<Vec<_>>().join("; ")), Tone::Strong);
    // One resource in two places is said once, with both.
    let of = |c: &Component| shown(same, &c.id).0;
    for (i, c) in l.components.iter().enumerate().filter(|(i, c)| l.components[..*i].iter().all(|x| of(x) != of(c))) {
        let places: Vec<String> = l.components[i..].iter().filter(|x| of(x) == of(c)).map(|x| x.scope.as_ref().map_or("no goal".into(), |s| l.name(s))).collect();
        let one = if places.len() > 1 { ", one shared resource" } else { "" };
        k.tell(&format!("{}{one} (ID: {}), is in {}.", c.name, of(c).id().unwrap_or(&c.id), places.join(" and ")), Tone::Strong);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::{Figure, tests::assert_clean};

    fn card(s: &Study, id: &str, f: &Focus) -> Figure {
        let fig = treatment(s, id, f).unwrap();
        assert_clean(&fig);
        fig
    }

    fn drawn(f: &Figure, id: &str) -> String {
        f.block(id).unwrap_or_else(|| panic!("no block {id}")).runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" | ")
    }

    fn said(f: &Figure) -> String {
        f.details.iter().map(|d| d.1.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// The study with treatment `i`'s content changed.
    fn with(i: usize, change: impl FnOnce(&mut Treatment)) -> Study {
        let mut s = licensing::study();
        change(&mut s.treatments[i]);
        s.check().unwrap();
        s
    }

    #[test]
    fn levers_and_hubs_shows_the_pool_its_uses_and_both_scenarios() {
        let s = licensing::study();
        let f = card(&s, "c04-levers-and-hubs", &Focus::new(&s));
        assert_eq!((f.bounds.w, f.bounds.h), (380.0, 285.0));
        assert_eq!(f.decorations.iter().filter(|d| d.block == "officers").count(), 6);
        for (id, words) in [("officers/name", "Licensing officers"), ("completions", "Casework"), ("inspections", "Inspection"), ("readings/group", "Peak demand / capacity · median"), ("peak-load-18", "1.46×"), ("peak-load-18/name", "18 posts"), ("peak-load-20", "1.02×"), ("peak-load-20/name", "20 posts")] {
            assert_eq!(drawn(&f, id), words);
        }
        let all = said(&f);
        assert!(all.contains("NOT ESTABLISHED: that the officer pool is a lever") && all.contains("Peak casework demand") && all.contains("their number is not a count"), "{all}");
        // A value nobody supplied is unknown, and a fourth one does not fit the picture.
        let gap = with(3, |t| {
            if let Content::Hub(_, v) = &mut t.content {
                v[1].value = Value::missing("not run");
            }
        });
        let f = card(&gap, "c04-levers-and-hubs", &Focus::new(&gap));
        assert!(drawn(&f, "peak-load-20") == "unknown" && said(&f).contains("unknown (missing: not run)"));
        let many = with(3, |t| {
            if let Content::Hub(_, v) = &mut t.content {
                let more: Vec<Reading> = v.iter().map(|x| Reading { id: format!("{}-again", x.id), ..x.clone() }).collect();
                v.extend(more);
            }
        });
        assert!(card(&many, "c04-levers-and-hubs", &Focus::new(&many)).block("readings/group").is_none());
    }

    #[test]
    fn open_system_keeps_what_enters_apart_from_what_arises_inside() {
        let s = licensing::study();
        let f = card(&s, "c11-open-system", &Focus::new(&s));
        assert_eq!((f.bounds.w, f.bounds.h), (380.0, 285.0));
        let system = f.block("inside").unwrap().rect;
        assert!(f.block("newcomers").unwrap().rect.x < system.x && f.block("population").unwrap().rect.x > system.x);
        for (id, words) in [("newcomers/amount", "35 / mo | External"), ("all-arrivals", "385 / mo | Arrivals"), ("population/amount", "4,200 | licensees"), ("from-inside/label", "350 / mo")] {
            assert_eq!(drawn(&f, id), words);
        }
        assert_eq!((f.ink["from-outside"].hue, f.ink["from-inside"].hue), (Hue::Blue, Hue::Orange));
        assert_eq!(f.block("population").unwrap().source, Source::Element("licensees".into()));
        // Without an amount and pictures it is still drawn, and says so.
        let bare = with(10, |t| {
            t.card.pictures.clear();
            if let Content::Structure(_, l, _) = &mut t.content {
                l.components[0].note.clear();
            }
        });
        assert_eq!(drawn(&card(&bare, "c11-open-system", &Focus::new(&bare)), "newcomers/amount"), "unknown | External");
        // A second source outside does not fit the picture: the notation draws it.
        let two = with(10, |t| {
            if let Content::Structure(_, l, _) = &mut t.content {
                l.components.push(Component { id: "others".into(), name: "Others".into(), external: true, scope: Some("outside".into()), ..Component::default() });
            }
        });
        let f = card(&two, "c11-open-system", &Focus::new(&two));
        assert!(f.block("others").is_some() && f.block("newcomers/amount").is_none());
    }

    #[test]
    fn nested_systems_open_into_targets_and_name_the_shared_resource_once() {
        let s = licensing::study();
        let f = card(&s, "c15-nested-systems", &Focus::new(&s));
        assert_eq!((f.bounds.w, f.bounds.h), (380.0, 285.0));
        assert_eq!(drawn(&f, "reliable"), "Reliable business licensing");
        assert_eq!(drawn(&f, "goal-time/target"), "Decision time | ≤ 14 days | End of 2028");
        assert_eq!(drawn(&f, "goal-lapse/target"), "Annual lapse | ≤ 7% | Mid-2029");
        assert_eq!(said(&f).matches("Licensing officers, one shared resource (ID: officers), is in Decision time and Annual lapse.").count(), 1);
        let closed = card(&s, "c15-nested-systems", &Focus { expanded: false, ..Focus::new(&s) });
        assert!(closed.block("goal-time").is_none() && drawn(&closed, "reliable/closed") == "2 inside, closed");
        let gap = with(14, |t| {
            if let Content::Structure(_, l, _) = &mut t.content {
                l.scopes[1].note.clear();
            }
        });
        assert_eq!(drawn(&card(&gap, "c15-nested-systems", &Focus::new(&gap)), "goal-time/target"), "Decision time | unknown");
    }
}
