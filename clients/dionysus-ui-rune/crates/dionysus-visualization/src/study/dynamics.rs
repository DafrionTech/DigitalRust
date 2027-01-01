//! The cards of the behaviour sheet: 05 Non-linearity, 06 Domains of stability, 08 Path
//! dependency, 09 Tipping points.

use super::card::{NAME, Plane, SMALL, Sheet, fit, scale};
use super::*;
use crate::architecture::{Align, Head, Tone, r};
use crate::ink::{Hue, Ink};
use crate::pt;

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(k: &mut Sheet, _s: &Study, t: &Treatment, _f: &Focus) -> Result<bool, String> {
    match (t.concept, &t.content) {
        // Several curves need a key, which this picture has no room for.
        (Concept::NonLinearity, Content::Curves(c)) if c.curves.len() == 1 => {
            response(k, t, c);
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
