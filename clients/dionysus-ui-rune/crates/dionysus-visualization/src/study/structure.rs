//! The cards of the structure sheet: 01 Feedback, 04 Levers and hubs, 11 Open system, 15 Nested
//! systems.

use super::card::{NAME, SMALL, Sheet, capital, fit};
use super::draw::{auto, late, told};
use super::*;
use crate::architecture::{self, Align, Head, Outline, Role, Source, Tone, r, run, text_w, wrap};
use crate::ink::{Fill, Hue, Ink, rounded};
use crate::pt;

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, s: &Study, t: &Treatment, f: &Focus) -> Result<bool, String> {
    match (t.concept, &t.content) {
        (Concept::Feedback, Content::Loop(id)) => feedback(k, s, t, f, id),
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
