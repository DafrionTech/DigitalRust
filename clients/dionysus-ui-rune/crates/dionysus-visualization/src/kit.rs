//! Shared constructors and the grid router of the catalogue's figures (#74).
//!
//! Shared pieces of the catalogue's figures (#74): block and line constructors, centred text,
//! and the grid router. The router ranks a directed graph, places each node in a rank and a
//! slot (a column of aligned cells), and routes every edge through the empty gaps between
//! ranks and slots only, so no wire runs through a node and the same input gives the same
//! picture. Flowcharts, swimlanes, process and data flow diagrams, state machines and schedule
//! networks are drawn with it.

use crate::architecture::{Align, Block, Head, LABEL_H, Outline, Role, Run, Source, Tone, Wire, label_w, r, run, text_w, wrap};
use crate::{Point, Rect, pt};

/// A block with no text, no source and no flags; set the rest with struct update syntax.
pub(crate) fn block(id: impl Into<String>, role: Role, shape: Outline, rect: Rect, name: impl Into<String>) -> Block {
    Block { shape, id: id.into(), source: Source::ViewOnly, role, rect, runs: Vec::new(), depth: 0, dashed: false, accent: false, name: name.into() }
}

/// A view-only line (an axis, a lifeline, a series) with `head` at its last point.
pub(crate) fn line(id: impl Into<String>, points: Vec<Point>, head: Head, name: impl Into<String>) -> Wire {
    Wire { id: id.into(), source: Source::ViewOnly, points, dashed: false, accent: false, label: None, name: name.into(), head }
}

/// A wire label on its pill, centred at `c`.
pub(crate) fn pill(c: Point, text: &str) -> Run {
    let w = label_w(text);
    run(r(c.x - w / 2.0, c.y - LABEL_H / 2.0, w, LABEL_H), text, 9.0, true, Align::Middle, Tone::Strong)
}

/// One line of centred text: its words, size, weight and tone.
pub(crate) type Line = (String, f32, bool, Tone);

pub(crate) fn ln(text: impl Into<String>, size: f32, bold: bool, tone: Tone) -> Line {
    (text.into(), size, bold, tone)
}

/// A line's height at its size.
pub(crate) fn lh(size: f32) -> f32 {
    (size * 1.45).ceil()
}

/// The width and height `lines` need.
pub(crate) fn measure(lines: &[Line]) -> (f32, f32) {
    let w = lines.iter().map(|l| text_w(&l.0, l.1, l.2)).fold(0.0, f32::max);
    (w.ceil(), lines.iter().map(|l| lh(l.1)).sum())
}

/// `lines` centred in `at`, one under the other.
pub(crate) fn centred(at: Rect, lines: &[Line]) -> Vec<Run> {
    let (_, h) = measure(lines);
    let mut y = at.y + (at.h - h) / 2.0;
    lines
        .iter()
        .map(|(t, size, bold, tone)| {
            let out = run(r(at.x, y, at.w, lh(*size)), t.clone(), *size, *bold, Align::Middle, *tone);
            y += lh(*size);
            out
        })
        .collect()
}

/// A title wrapped at `chars` characters, then an optional weaker note line: a node's lines.
pub(crate) fn titled(title: &str, chars: usize, note: &str) -> Vec<Line> {
    let mut v: Vec<Line> = wrap(title, chars).into_iter().map(|l| ln(l, 11.5, true, Tone::Strong)).collect();
    if !note.is_empty() {
        v.extend(wrap(note, chars + 6).into_iter().map(|l| ln(l, 9.5, false, Tone::Weak)));
    }
    v
}

/// The room a shape leaves for text in its box: a diamond's and an ellipse's middle.
pub(crate) fn inner(shape: &Outline, at: Rect) -> Rect {
    match shape {
        Outline::Diamond => r(at.x + at.w / 4.0, at.y + at.h / 4.0, at.w / 2.0, at.h / 2.0),
        Outline::Ellipse => r(at.x + at.w * 0.15, at.y + at.h * 0.15, at.w * 0.7, at.h * 0.7),
        Outline::Pill => {
            let e = Outline::pill_end(&at);
            r(at.x + e, at.y, (at.w - 2.0 * e).max(0.0), at.h)
        }
        Outline::Polygon(_) => r(at.x + 14.0, at.y, at.w - 28.0, at.h),
        _ => r(at.x + 10.0, at.y + 6.0, at.w - 20.0, at.h - 12.0),
    }
}

/// The box `shape` needs around text `w` by `h`: the inverse of [`inner`], with a minimum.
pub(crate) fn around(shape: &Outline, (w, h): (f32, f32), min: (f32, f32)) -> (f32, f32) {
    let (w, h) = match shape {
        Outline::Diamond => (2.0 * w + 12.0, 2.0 * h + 12.0),
        Outline::Ellipse => (w / 0.7 + 8.0, h / 0.7 + 8.0),
        Outline::Pill => {
            // The ends take the height, so the height's minimum comes first.
            let h = (h + 16.0).max(min.1).ceil();
            (w + 2.0 * (h / 2.0).min(22.0) + 4.0, h)
        }
        Outline::Polygon(_) => (w + 32.0, h + 16.0),
        _ => (w + 24.0, h + 16.0),
    };
    (w.max(min.0).ceil(), h.max(min.1).ceil())
}

/// A parallelogram in `at`, slanted by `skew`: a flowchart's input or output.
pub(crate) fn slanted(at: Rect, skew: f32) -> Outline {
    Outline::Polygon(vec![pt(at.x + skew, at.y), pt(at.x + at.w, at.y), pt(at.x + at.w - skew, at.y + at.h), pt(at.x, at.y + at.h)])
}

/// A flow's valve in `at`: two triangles that meet in a waist `waist` points to each side.
pub(crate) fn valve(at: Rect, waist: f32) -> Outline {
    let (c, right, bottom) = (at.center(), at.x + at.w, at.y + at.h);
    Outline::Polygon(vec![pt(at.x, at.y), pt(c.x, c.y - waist), pt(right, at.y), pt(right, bottom), pt(c.x, c.y + waist), pt(at.x, bottom)])
}

/// Where the segment from `q` toward `p` (continued past it) first meets `poly`; `p` when it
/// misses. Moves a wire end from a shaped node's box onto its outline.
pub(crate) fn clip_end(q: Point, p: Point, poly: &[Point]) -> Point {
    let (dx, dy) = (p.x - q.x, p.y - q.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 || poly.len() < 3 {
        return p;
    }
    let far = pt(p.x + dx / len * 4000.0, p.y + dy / len * 4000.0);
    let mut best: Option<f32> = None;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if let Some(t) = hit(q, far, a, b) {
            best = Some(best.map_or(t, |x: f32| x.min(t)));
        }
    }
    best.map_or(p, |t| pt(q.x + (far.x - q.x) * t, q.y + (far.y - q.y) * t))
}

/// Does the segment p–q pass through the inside of `b`? (Liang–Barsky clipping.)
pub(crate) fn hits(p: Point, q: Point, b: &Rect) -> bool {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (pp, qq) in [(-dx, p.x - b.x), (dx, b.x + b.w - p.x), (-dy, p.y - b.y), (dy, b.y + b.h - p.y)] {
        if pp == 0.0 {
            if qq <= 0.0 {
                return false;
            }
        } else {
            let t = qq / pp;
            if pp < 0.0 { t0 = t0.max(t) } else { t1 = t1.min(t) }
        }
    }
    t0 < t1
}

/// The parameter along p–q where it crosses a–b, if it does.
fn hit(p: Point, q: Point, a: Point, b: Point) -> Option<f32> {
    let (rx, ry, sx, sy) = (q.x - p.x, q.y - p.y, b.x - a.x, b.y - a.y);
    let d = rx * sy - ry * sx;
    if d.abs() < 1e-6 {
        return None;
    }
    let t = ((a.x - p.x) * sy - (a.y - p.y) * sx) / d;
    let u = ((a.x - p.x) * ry - (a.y - p.y) * rx) / d;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// Spreads `n` attachments on a side `room` long, `step` apart, around its middle.
pub(crate) fn spread(i: usize, n: usize, step: f32, room: f32) -> f32 {
    let step = if n > 1 { step.min((room - 12.0).max(0.0) / (n - 1) as f32) } else { step };
    (i as f32 - (n as f32 - 1.0) / 2.0) * step
}

// ---- The grid router ----

/// What to lay out: node sizes and outlines, edges and their label sizes, all as drawn.
pub(crate) struct Spec<'a> {
    pub sizes: &'a [(f32, f32)],
    pub shapes: &'a [Outline],
    pub edges: &'a [(usize, usize)],
    /// Each edge's label size, if it has one.
    pub labels: &'a [Option<(f32, f32)>],
    /// A fixed slot (lane) per node; `None` lets the router choose.
    pub lanes: Option<&'a [usize]>,
    /// The number of slots when they are fixed (empty lanes still get their room).
    pub lane_count: usize,
    /// A pinned (rank, slot) per node, in the router's own terms; empty for none. A pinned node
    /// keeps its cell (with lanes, only its rank: its lane is its slot) and the rest flow round.
    pub pinned: &'a [Option<(usize, usize)>],
    /// Left to right instead of top to bottom.
    pub across: bool,
}

/// The router's result, as drawn.
#[derive(Clone, Debug, Default)]
pub(crate) struct Laid {
    pub at: Vec<Rect>,
    pub routes: Vec<Vec<Point>>,
    /// Each label's centre.
    pub labels: Vec<Option<Point>>,
    pub rank: Vec<usize>,
    pub slot: Vec<usize>,
    /// Each slot's start and end across the flow (x top to bottom, y left to right).
    pub slots: Vec<(f32, f32)>,
    /// Each rank's start and end along the flow (y top to bottom, x left to right).
    pub ranks: Vec<(f32, f32)>,
    /// Edges that point back against the flow (cycles and self loops).
    pub back: Vec<bool>,
}

const LANE_STEP: f32 = 10.0;

/// Ranks: the longest path over forward edges. Back edges are those a depth-first walk in
/// input order finds closing a cycle (self loops included).
pub(crate) fn rank(n: usize, edges: &[(usize, usize)]) -> (Vec<usize>, Vec<bool>) {
    let mut back = vec![false; edges.len()];
    let mut state = vec![0u8; n]; // 0 new, 1 on the stack, 2 done
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        // (node, next edge index to look at)
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some(top) = stack.len().checked_sub(1) {
            let (u, from) = stack[top];
            if let Some(e) = (from..edges.len()).find(|&e| edges[e].0 == u) {
                stack[top].1 = e + 1;
                let v = edges[e].1;
                match state[v] {
                    0 => {
                        state[v] = 1;
                        stack.push((v, 0));
                    }
                    1 => back[e] = true,
                    _ => {}
                }
            } else {
                state[u] = 2;
                stack.pop();
            }
        }
    }
    let mut rank = vec![0usize; n];
    relax(&mut rank, edges, &back);
    (rank, back)
}

fn relax(rank: &mut [usize], edges: &[(usize, usize)], back: &[bool]) {
    relax_free(rank, edges, back, &[]);
}

/// Pushes every free node (not in `fixed`) at least a rank past its forward predecessors.
fn relax_free(rank: &mut [usize], edges: &[(usize, usize)], back: &[bool], fixed: &[bool]) {
    for _ in 0..rank.len() {
        let mut changed = false;
        for (e, &(a, b)) in edges.iter().enumerate() {
            if !back[e] && !fixed.get(b).copied().unwrap_or(false) && rank[b] < rank[a] + 1 {
                rank[b] = rank[a] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

pub(crate) fn route(spec: &Spec) -> Laid {
    let n = spec.sizes.len();
    let flip = |(w, h): (f32, f32)| if spec.across { (h, w) } else { (w, h) };
    let label: Vec<Option<(f32, f32)>> = spec.labels.iter().map(|l| l.map(flip)).collect();
    let edges = spec.edges;
    // A node with several labelled edges out is widened across the flow until their labels sit
    // side by side; the caller draws it at the size returned in `at`.
    let size: Vec<(f32, f32)> = spec
        .sizes
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let (w, h) = flip(s);
            let outs: Vec<f32> = (0..edges.len()).filter(|&e| edges[e].0 == i).filter_map(|e| label[e].map(|l| l.0 + 8.0)).collect();
            let need = if outs.len() > 1 { outs.iter().copied().fold(0.0, f32::max) * outs.len() as f32 + 12.0 } else { 0.0 };
            (w.max(need), h)
        })
        .collect();
    let (mut rank, back) = rank(n, edges);
    let pin = |i: usize| spec.pinned.get(i).copied().flatten();
    let fixed: Vec<bool> = (0..n).map(|i| pin(i).is_some()).collect();
    if fixed.iter().any(|f| *f) {
        for (i, r) in rank.iter_mut().enumerate() {
            if let Some((pr, _)) = pin(i) {
                *r = pr;
            }
        }
        relax_free(&mut rank, edges, &back, &fixed);
    }
    // Slots: fixed lanes (two nodes in one cell push the later one a rank on), or each node
    // under its predecessors' mean slot, never left of its rank neighbour.
    let mut slot = vec![0usize; n];
    if let Some(lanes) = spec.lanes {
        slot.copy_from_slice(lanes);
        for _ in 0..n * n + 1 {
            // Of two nodes in one cell, the free one (else the later) moves a rank on.
            let clash = (0..n).find_map(|b| (0..b).find(|&a| rank[a] == rank[b] && slot[a] == slot[b]).map(|a| (a, b)));
            let Some((a, b)) = clash else { break };
            let moved = if fixed[b] && !fixed[a] { a } else { b };
            rank[moved] += 1;
            relax_free(&mut rank, edges, &back, &fixed);
        }
    } else {
        let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
        let mut placed = vec![false; n];
        for g in 0..ranks {
            let mut here: Vec<(f32, usize)> = (0..n)
                .filter(|&i| rank[i] == g)
                .map(|i| {
                    let preds: Vec<f32> = edges.iter().enumerate().filter(|&(e, &(a, b))| b == i && !back[e] && placed[a]).map(|(_, &(a, _))| slot[a] as f32).collect();
                    (if preds.is_empty() { 0.0 } else { preds.iter().sum::<f32>() / preds.len() as f32 }, i)
                })
                .collect();
            here.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            // Pinned nodes hold their slots; the others take the next free one.
            let held: Vec<usize> = here.iter().filter_map(|&(_, i)| pin(i).map(|p| p.1)).collect();
            let mut next = 0usize;
            for (want, i) in here {
                if let Some((_, s)) = pin(i) {
                    slot[i] = s;
                } else {
                    let mut s = (want.round() as usize).max(next);
                    while held.contains(&s) {
                        s += 1;
                    }
                    slot[i] = s;
                    next = s + 1;
                }
                placed[i] = true;
            }
        }
    }
    let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
    let slots = slot.iter().copied().max().map_or(0, |x| x + 1).max(spec.lane_count);
    // Which gaps each edge runs through: row gap g is above rank g; column gap k left of slot k.
    // (row gap below the source, column gap, row gap above the target) — the last two only
    // when the edge does not go straight to the next rank.
    let mut row_lanes = vec![0usize; ranks + 1];
    let mut col_lanes = vec![0usize; slots + 1];
    // (lane below the source, then (column gap, its lane, lane above the target)).
    type Use = (usize, Option<(usize, usize, usize)>);
    let mut uses: Vec<Use> = Vec::new();
    for &(s, t) in edges {
        let below = row_lanes[rank[s] + 1];
        row_lanes[rank[s] + 1] += 1;
        if rank[t] == rank[s] + 1 && s != t {
            uses.push((below, None));
        } else {
            let k = if slot[t] > slot[s] { slot[t] } else { slot[t] + 1 };
            let (c, a) = (col_lanes[k], row_lanes[rank[t]]);
            col_lanes[k] += 1;
            row_lanes[rank[t]] += 1;
            uses.push((below, Some((k, c, a))));
        }
    }
    // Room: labels leave from the rank above a row gap, in a zone of their own over the lanes.
    let mut zone = vec![0.0f32; ranks + 1];
    for (e, &(s, _)) in edges.iter().enumerate() {
        if let Some((_, h)) = label[e] {
            zone[rank[s] + 1] = zone[rank[s] + 1].max(h + 10.0);
        }
    }
    let row_gap: Vec<f32> = (0..=ranks).map(|g| (zone[g] + 16.0 + row_lanes[g] as f32 * LANE_STEP).max(if g == 0 || g == ranks { 16.0 } else { 44.0 })).collect();
    let col_gap: Vec<f32> = (0..=slots).map(|k| (24.0 + col_lanes[k] as f32 * LANE_STEP).max(if k == 0 || k == slots { 16.0 } else { 40.0 })).collect();
    let slot_w: Vec<f32> = (0..slots).map(|k| (0..n).filter(|&i| slot[i] == k).map(|i| size[i].0).fold(40.0, f32::max)).collect();
    let rank_h: Vec<f32> = (0..ranks).map(|g| (0..n).filter(|&i| rank[i] == g).map(|i| size[i].1).fold(0.0, f32::max)).collect();
    let mut slot_x = Vec::new();
    let mut x = 0.0;
    for k in 0..slots {
        x += col_gap[k];
        slot_x.push(x);
        x += slot_w[k];
    }
    let mut rank_y = Vec::new();
    let mut y = 0.0;
    for g in 0..ranks {
        y += row_gap[g];
        rank_y.push(y);
        y += rank_h[g];
    }
    let at: Vec<Rect> = (0..n).map(|i| r(slot_x[slot[i]] + (slot_w[slot[i]] - size[i].0) / 2.0, rank_y[rank[i]] + (rank_h[rank[i]] - size[i].1) / 2.0, size[i].0, size[i].1)).collect();
    let row_lane = |g: usize, j: usize| {
        let top = if g == 0 { 0.0 } else { rank_y[g - 1] + rank_h[g - 1] };
        top + zone[g] + 10.0 + j as f32 * LANE_STEP
    };
    let col_lane = |k: usize, j: usize| {
        let left = if k == 0 { 0.0 } else { slot_x[k - 1] + slot_w[k - 1] };
        left + 14.0 + j as f32 * LANE_STEP
    };
    // Ports: a node's outgoing edges spread along its bottom in the order of their targets,
    // incoming along its top in the order of their sources; wide labels spread them wider.
    let order = |mine: &dyn Fn(usize) -> bool, other: &dyn Fn(usize) -> usize| {
        let mut v: Vec<usize> = (0..edges.len()).filter(|&e| mine(e)).collect();
        v.sort_by_key(|&e| (slot[other(e)], rank[other(e)], e));
        v
    };
    let mut out_x = vec![0.0f32; edges.len()];
    let mut in_x = vec![0.0f32; edges.len()];
    for (i, a) in at.iter().enumerate() {
        let outs = order(&|e| edges[e].0 == i, &|e| edges[e].1);
        let step = outs.iter().filter_map(|&e| label[e].map(|l| l.0 + 8.0)).fold(14.0, f32::max);
        for (j, &e) in outs.iter().enumerate() {
            out_x[e] = a.center().x + spread(j, outs.len(), step, a.w);
        }
        let ins = order(&|e| edges[e].1 == i, &|e| edges[e].0);
        for (j, &e) in ins.iter().enumerate() {
            in_x[e] = a.center().x + spread(j, ins.len(), 14.0, a.w);
        }
    }
    let mut routes = Vec::new();
    let mut labels = Vec::new();
    for (e, &(s, t)) in edges.iter().enumerate() {
        let (a, b) = (at[s], at[t]);
        let y1 = row_lane(rank[s] + 1, uses[e].0);
        let mut p = vec![pt(out_x[e], a.y + a.h), pt(out_x[e], y1)];
        match uses[e].1 {
            None => p.extend([pt(in_x[e], y1), pt(in_x[e], b.y)]),
            Some((k, c, j)) => {
                let (xc, y2) = (col_lane(k, c), row_lane(rank[t], j));
                p.extend([pt(xc, y1), pt(xc, y2), pt(in_x[e], y2), pt(in_x[e], b.y)]);
            }
        }
        p.dedup_by(|q, o| (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01);
        labels.push(label[e].map(|(_, h)| pt(out_x[e], a.y + a.h + (rank_h[rank[s]] - a.h) / 2.0 + 5.0 + h / 2.0)));
        routes.push(p);
    }
    let mut laid = Laid {
        at,
        routes,
        labels,
        rank,
        slot,
        slots: (0..slots).map(|k| (slot_x[k], slot_x[k] + slot_w[k])).collect(),
        ranks: (0..ranks).map(|g| (rank_y[g], rank_y[g] + rank_h[g])).collect(),
        back,
    };
    if spec.across {
        let t = |p: Point| pt(p.y, p.x);
        for a in &mut laid.at {
            *a = r(a.y, a.x, a.h, a.w);
        }
        for p in laid.routes.iter_mut().flatten() {
            *p = t(*p);
        }
        for p in laid.labels.iter_mut().flatten() {
            *p = t(*p);
        }
    }
    // Ends onto the outlines of shaped nodes.
    for (e, &(s, t)) in edges.iter().enumerate() {
        let p = &mut laid.routes[e];
        let m = p.len();
        if let Some(poly) = spec.shapes[t].polygon(&laid.at[t]) {
            p[m - 1] = clip_end(p[m - 2], p[m - 1], &poly);
        }
        if let Some(poly) = spec.shapes[s].polygon(&laid.at[s]) {
            p[0] = clip_end(p[1], p[0], &poly);
        }
    }
    laid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_skip_back_edges_and_routes_avoid_nodes() {
        // a → b → c → a (a cycle), a → c (a skip), c → c (a self loop).
        let edges = [(0, 1), (1, 2), (2, 0), (0, 2), (2, 2)];
        let (rank, back) = rank(3, &edges);
        assert_eq!(rank, vec![0, 1, 2]);
        assert_eq!(back, vec![false, false, true, false, true]);
        for across in [false, true] {
            let shapes = vec![Outline::Box, Outline::Diamond, Outline::Pill];
            let labels = vec![Some((40.0, 16.0)), None, None, Some((30.0, 16.0)), None];
            let l = route(&Spec { sizes: &[(120.0, 40.0), (120.0, 80.0), (100.0, 40.0)], shapes: &shapes, edges: &edges, labels: &labels, lanes: None, lane_count: 0, pinned: &[], across });
            for (e, p) in l.routes.iter().enumerate() {
                for s in p.windows(2) {
                    for (i, a) in l.at.iter().enumerate() {
                        let core = inner(&shapes[i], *a);
                        assert!(!crate::architecture::tests::crosses(s[0], s[1], &core), "edge {e} runs through node {i} ({across})");
                    }
                }
            }
            // Same input, same picture.
            let again = route(&Spec { sizes: &[(120.0, 40.0), (120.0, 80.0), (100.0, 40.0)], shapes: &shapes, edges: &edges, labels: &labels, lanes: None, lane_count: 0, pinned: &[], across });
            assert_eq!(format!("{:?}", l.routes), format!("{:?}", again.routes));
        }
        // Fixed lanes: two nodes in one cell are pushed apart along the flow.
        let l = route(&Spec { sizes: &[(80.0, 40.0); 3], shapes: &[Outline::Box, Outline::Box, Outline::Box], edges: &[(0, 2)], labels: &[None], lanes: Some(&[0, 0, 1]), lane_count: 3, pinned: &[], across: true });
        assert_eq!((l.rank.clone(), l.slots.len()), (vec![0, 1, 1], 3));
        assert!(l.at[0].y == l.at[1].y && l.at[1].x > l.at[0].x);
    }

    #[test]
    fn clip_end_lands_on_the_outline() {
        let d = Outline::Diamond.polygon(&r(0.0, 0.0, 100.0, 60.0)).unwrap();
        let p = clip_end(pt(50.0, -40.0), pt(50.0, 0.0), &d);
        assert!((p.y - 0.0).abs() < 0.01);
        let p = clip_end(pt(70.0, -40.0), pt(70.0, 0.0), &d);
        assert!((p.y - 12.0).abs() < 0.01, "on the slanted edge: {p:?}");
    }
}
