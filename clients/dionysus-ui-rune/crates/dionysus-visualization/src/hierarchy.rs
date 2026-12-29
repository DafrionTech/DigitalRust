//! Hierarchy and sets: tree, org chart, pyramid and funnel, Venn, treemap, fishbone, loop (#105–#111).
//!
//! DigitalRust #105–#111: hierarchy and sets, drawn as ArchitectureCanvas [`Figure`]s: tree
//! and org chart (one [`Tree`] snapshot, a tidy top-down layout), pyramid and funnel
//! ([`Ranked`]), Venn ([`Venn`]), treemap ([`Treemap`]), fishbone ([`Fishbone`]) and loop
//! ([`Cycle`]). Each says in words what its shapes and shades say.

use std::collections::BTreeSet;

use crate::architecture::{Block, Figure, Head, Notation, Outline, Role, Source, Swatch, Tone, Wire, budget, finish, r, text_w, wrap, upper};
use crate::kit::{around, block, centred, line, ln, measure, titled};
use crate::{Point, Rect, pt};

fn unique<'a>(ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.is_empty() || !seen.insert(id) {
            return Err(format!("id \"{id}\" is empty or used twice"));
        }
    }
    Ok(())
}

fn number(v: f64) -> String {
    let n = v.round() as i64;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub(crate) fn fmt_value(v: f64) -> String {
    if !v.is_finite() {
        return "?".into();
    }
    if v.fract().abs() < 1e-9 || v.abs() >= 100.0 { number(v) } else { format!("{v:.1}") }
}

// ---- Tree and org chart (#105, #106) ----

/// One node of a [`Tree`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeNode {
    /// Unique and not empty.
    pub id: String,
    /// Its parent, by id; `None` for a root. There may be several roots.
    pub parent: Option<String>,
    /// What it says; an org chart draws "Vacant" instead for a dashed one.
    pub label: String,
    /// A role, a size or a short note: a second line.
    pub note: String,
    /// The node that matters: in the accent.
    pub focal: bool,
    /// A vacancy, or a planned node: dashed, and said.
    pub dashed: bool,
    /// The model relationship joining this node to its parent: the wire's source. `None`: a
    /// synthesized `parent->child` id.
    pub link: Option<String>,
    /// That relationship is recorded from this node to its parent (an org chart's role → unit):
    /// the wire's points then run child to parent. The drawing is the same.
    pub link_up: bool,
    /// Further parents (a role in a second unit): each `(parent id, relationship id, up)`, `up`
    /// as `link_up`. Laid out under `parent` only; each extra drawn as a dashed second line.
    pub also: Vec<(String, String, bool)>,
}

/// A hierarchy, for [`tree`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    /// The figure's title.
    pub title: String,
    /// In any order; children of one parent go left to right in this order.
    pub nodes: Vec<TreeNode>,
}

/// `t` as [`Notation::Tree`] or [`Notation::OrgChart`]: each parent centred over its children,
/// children left to right in the order given, elbow connectors from parent to child. Refused
/// when an id repeats, a parent is missing, or the parents make a cycle.
pub fn tree(n: Notation, t: &Tree) -> Result<Figure, String> {
    if !matches!(n, Notation::Tree | Notation::OrgChart) {
        return Err(format!("a {} is not drawn from a tree", n.word()));
    }
    unique(t.nodes.iter().map(|x| &x.id))?;
    let idx = |id: &str| t.nodes.iter().position(|x| x.id == id);
    let mut parent = Vec::new();
    for x in &t.nodes {
        parent.push(match &x.parent {
            Some(p) => Some(idx(p).ok_or_else(|| format!("{} has parent {p}, which is not in the tree", x.label))?),
            None => None,
        });
        for (k, (q, _, _)) in x.also.iter().enumerate() {
            idx(q).ok_or_else(|| format!("{} has parent {q}, which is not in the tree", x.label))?;
            if q == &x.id || x.parent.as_ref() == Some(q) || x.also[..k].iter().any(|o| &o.0 == q) {
                return Err(format!("{} has parent {q} twice", x.label));
            }
        }
    }
    let mut depth = vec![0usize; t.nodes.len()];
    for i in 0..t.nodes.len() {
        let mut p = parent[i];
        let mut d = 0;
        while let Some(q) = p {
            d += 1;
            if d > t.nodes.len() {
                return Err(format!("{} is its own ancestor", t.nodes[i].label));
            }
            p = parent[q];
        }
        depth[i] = d;
    }
    let parent_ref = &parent;
    let children = move |i: usize| (0..t.nodes.len()).filter(move |&j| parent_ref[j] == Some(i));
    let org = n == Notation::OrgChart;
    let lines: Vec<Vec<crate::kit::Line>> = t
        .nodes
        .iter()
        .map(|x| {
            if org {
                let mut v = vec![ln(if x.dashed { "Vacant".to_owned() } else { x.label.clone() }, 11.5, true, if x.dashed { Tone::Weak } else { Tone::Strong })];
                if !x.note.is_empty() {
                    v.push(ln(x.note.clone(), 9.5, false, Tone::Weak));
                }
                v
            } else {
                titled(&x.label, 18, &x.note)
            }
        })
        .collect();
    let size: Vec<(f32, f32)> = lines.iter().map(|l| around(&Outline::Box, measure(l), (if org { 140.0 } else { 100.0 }, 40.0))).collect();
    let levels = depth.iter().copied().max().map_or(0, |d| d + 1);
    let level_h: Vec<f32> = (0..levels).map(|d| (0..t.nodes.len()).filter(|&i| depth[i] == d).map(|i| size[i].1).fold(0.0, f32::max)).collect();
    let level_y: Vec<f32> = level_h.iter().scan(0.0, |y, h| {
        let at = *y;
        *y += h + 56.0;
        Some(at)
    }).collect();
    // Subtree widths, then positions: each child in its share, the parent over the middle.
    fn width(i: usize, size: &[(f32, f32)], kids: &dyn Fn(usize) -> Vec<usize>) -> f32 {
        let k = kids(i);
        let sum: f32 = k.iter().map(|&c| width(c, size, kids)).sum::<f32>() + 24.0 * k.len().saturating_sub(1) as f32;
        size[i].0.max(sum)
    }
    let kids = |i: usize| children(i).collect::<Vec<_>>();
    let mut x0 = vec![0.0f32; t.nodes.len()];
    let mut at = vec![Rect::default(); t.nodes.len()];
    let mut left = 0.0;
    for root in (0..t.nodes.len()).filter(|&i| parent[i].is_none()) {
        x0[root] = left;
        left += width(root, &size, &kids) + 48.0;
    }
    let mut order: Vec<usize> = (0..t.nodes.len()).collect();
    order.sort_by_key(|&i| (depth[i], i));
    for &i in &order {
        let w = width(i, &size, &kids);
        let k = kids(i);
        let sum: f32 = k.iter().map(|&c| width(c, &size, &kids)).sum::<f32>() + 24.0 * k.len().saturating_sub(1) as f32;
        let mut x = x0[i] + (w - sum) / 2.0;
        for &c in &k {
            x0[c] = x;
            x += width(c, &size, &kids) + 24.0;
        }
        let y = level_y[depth[i]] + (level_h[depth[i]] - size[i].1) / 2.0;
        at[i] = r(x0[i] + (w - size[i].0) / 2.0, y, size[i].0, size[i].1);
    }
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    for (i, x) in t.nodes.iter().enumerate() {
        let note = if x.note.is_empty() { String::new() } else { format!(", {}", x.note) };
        let under = parent[i].map_or(", the root".to_owned(), |p| format!(", {} {}", if org { "reports to" } else { "under" }, t.nodes[p].label));
        let label = if org && x.dashed { format!("Vacant position{note}") } else { format!("{}{note}", x.label) };
        let name = format!("{label}{under}{}{}", if x.dashed && !org { ", planned" } else { "" }, if x.focal { ", focal" } else { "" });
        blocks.push(Block { source: Source::Element(x.id.clone()), runs: centred(at[i], &lines[i]), depth: if depth[i] == 0 { 1 } else { 0 }, dashed: x.dashed, accent: x.focal, ..block(x.id.clone(), Role::Node, Outline::Box, at[i], name) });
        if let Some(p) = parent[i] {
            let (a, b) = (at[p], at[i]);
            let mid = a.y + a.h + (level_y[depth[i]] - (a.y + a.h)) / 2.0;
            let pts = vec![pt(a.center().x, a.y + a.h), pt(a.center().x, mid), pt(b.center().x, mid), pt(b.center().x, b.y)];
            let mut pts2 = pts.clone();
            pts2.dedup_by(|q, o| (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01);
            if x.link_up {
                pts2.reverse();
            }
            let rel = x.link.clone().unwrap_or_else(|| format!("{}->{}", t.nodes[p].id, x.id));
            wires.push(Wire { source: Source::Relationship(rel), ..line(format!("{}->{}", t.nodes[p].id, x.id), pts2, Head::None, format!("{} {} {}", x.label, if org { "reports to" } else { "is under" }, t.nodes[p].label)) });
        }
        // A second line: an elbow between the two boxes, a quarter off centre so it leaves the
        // tree's own stems, through the gap above the lower level or else below the upper one,
        // whichever runs through no other box.
        for (q, rel, up) in &x.also {
            let q = idx(q).unwrap_or_default();
            let (a, b) = (at[q], at[i]);
            let toward = |s: Rect, o: Rect| s.center().x + if o.center().x < s.center().x { -s.w / 4.0 } else { s.w / 4.0 };
            let end = |s: Rect, ds: usize, dother: usize| if ds < dother { s.y + s.h } else { s.y };
            let (lo, hi) = (depth[q].max(depth[i]), depth[q].min(depth[i]));
            let mut chans = vec![level_y[lo] - 16.0];
            if lo != hi {
                chans.push(level_y[hi] + level_h[hi] + 16.0);
            }
            let (pa, pb) = (pt(toward(a, b), end(a, depth[q], depth[i])), pt(toward(b, a), end(b, depth[i], depth[q])));
            let path = |c: f32| vec![pa, pt(pa.x, c), pt(pb.x, c), pb];
            let clear = |p: &Vec<Point>| !p.windows(2).any(|s| (0..at.len()).any(|k| k != i && k != q && crate::kit::hits(s[0], s[1], &at[k])));
            let mut pts = chans.iter().map(|&c| path(c)).find(clear).unwrap_or_else(|| path(chans[0]));
            if *up {
                pts.reverse();
            }
            let name = format!("{} {} {}", x.label, if org { "also reports to" } else { "is also under" }, t.nodes[q].label);
            wires.push(Wire { source: Source::Relationship(rel.clone()), dashed: true, ..line(format!("{}->{}/also", t.nodes[q].id, x.id), pts, Head::None, name) });
        }
    }
    let mut legend = vec![(Swatch::Line, if org { "reports to".to_owned() } else { "parent to child".into() }), (Swatch::StrongBox, "the root".into())];
    if t.nodes.iter().any(|x| !x.also.is_empty()) {
        legend.push((Swatch::Dashed, if org { "also reports to".into() } else { "also under".into() }));
    }
    if t.nodes.iter().any(|x| x.dashed) {
        legend.push((Swatch::DashedBox, if org { "vacant position".into() } else { "planned".into() }));
    }
    if t.nodes.iter().any(|x| x.focal) {
        legend.push((Swatch::AccentBox, "the node that matters".into()));
    }
    let mut f = finish(n, &t.title, blocks, wires, legend);
    budget(&mut f.notes, "levels", levels, if org { 4 } else { 5 }, "draw a subtree on its own");
    budget(&mut f.notes, "nodes", t.nodes.len(), if org { 20 } else { 25 }, "collapse branches into counts");
    let widest = (0..t.nodes.len()).map(|i| children(i).count()).max().unwrap_or(0);
    budget(&mut f.notes, "children under one parent", widest, 8, "group them");
    Ok(f)
}

// ---- Pyramid and funnel (#107) ----

/// One level or stage of a [`Ranked`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    /// The model element it shows, if any: the level's (or stage's bar and text's) source.
    pub id: Option<String>,
    /// What it is called.
    pub label: String,
    /// A funnel stage's value: required there, zero or more. A pyramid does not draw it.
    pub value: Option<f64>,
    /// A weaker line; empty for none.
    pub note: String,
    /// The level that matters: in the accent.
    pub focal: bool,
}

/// Levels top to bottom. A pyramid ranks them (the top is the smallest or most important); a
/// funnel is stages that drop off, each with its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ranked {
    /// The figure's title.
    pub title: String,
    /// Top to bottom.
    pub levels: Vec<Level>,
    /// Drawn as a funnel; otherwise as a pyramid.
    pub funnel: bool,
}

const LEVEL_H: f32 = 52.0;

/// A pyramid: stacked trapezoids widening downward, each named inside. A funnel: one centred
/// bar per stage, its width the stage's value, the value and the share kept from the stage
/// above said beside it. Refused when a funnel stage has no value or a value is negative.
pub fn pyramid(p: &Ranked) -> Result<Figure, String> {
    let k = p.levels.len();
    let mut blocks = Vec::new();
    if p.funnel {
        let mut vals = Vec::new();
        for l in &p.levels {
            match l.value {
                Some(v) if v >= 0.0 => vals.push(v),
                _ => return Err(format!("funnel stage {} needs a value of zero or more", l.label)),
            }
        }
        let max = vals.iter().copied().fold(0.0, f64::max).max(1e-9);
        let w = 520.0;
        for (i, l) in p.levels.iter().enumerate() {
            let bw = ((vals[i] / max) as f32 * w).max(6.0);
            let y = i as f32 * (LEVEL_H + 6.0);
            let bar = r((w - bw) / 2.0, y, bw, LEVEL_H);
            let kept = (i > 0 && vals[i - 1] > 0.0).then(|| format!("{:.0} % of {}", vals[i] / vals[i - 1] * 100.0, p.levels[i - 1].label.to_lowercase()));
            let mut lines = vec![ln(l.label.clone(), 11.5, true, Tone::Strong), ln(fmt_value(vals[i]), 10.0, false, Tone::Strong)];
            if let Some(k) = &kept {
                lines[1].0 = format!("{} · {k}", lines[1].0);
            }
            if !l.note.is_empty() {
                lines.push(ln(l.note.clone(), 9.5, false, Tone::Weak));
            }
            let (tw, th) = measure(&lines);
            let text = r(w + 24.0, y + (LEVEL_H - th) / 2.0 - 2.0, tw + 4.0, th + 4.0);
            let name = format!("Stage {} of {k}, {}: {}{}{}{}", i + 1, l.label, fmt_value(vals[i]), kept.as_ref().map_or(String::new(), |k| format!(", {k}")), if l.note.is_empty() { String::new() } else { format!(", {}", l.note) }, if l.focal { ", focal" } else { "" });
            let source = l.id.clone().map_or(Source::ViewOnly, Source::Element);
            blocks.push(Block { source: source.clone(), depth: if l.focal { 0 } else { 1 }, accent: l.focal, ..block(format!("bar-{i}"), Role::Mark, Outline::Box, bar, format!("Bar of {}", l.label)) });
            blocks.push(Block { source, runs: centred(text, &lines).into_iter().map(|mut r| { r.align = crate::architecture::Align::Start; r }).collect(), accent: false, ..block(format!("level-{i}"), Role::Node, Outline::Text, text, name) });
        }
        let mut f = finish(Notation::Pyramid, &p.title, blocks, Vec::new(), vec![(Swatch::Mark(1), "a stage: its width is its value".into()), (Swatch::AccentBox, "the drop-off that matters".into())]);
        if !p.levels.iter().any(|l| l.focal) {
            f.legend.pop();
        }
        budget(&mut f.notes, "stages", k, 7, "merge stages");
        return Ok(f);
    }
    let lines: Vec<Vec<crate::kit::Line>> = p.levels.iter().map(|l| {
        let mut v = vec![ln(l.label.clone(), 11.5, true, Tone::Strong)];
        if !l.note.is_empty() {
            v.push(ln(l.note.clone(), 9.5, false, Tone::Weak));
        }
        v
    }).collect();
    // Width at the top of level i is a share of the base; the base is wide enough that every
    // level's text fits its narrower top edge.
    let share = |i: usize| 0.22 + 0.78 * i as f32 / k.max(1) as f32;
    let base = (0..k).map(|i| (measure(&lines[i]).0 + 48.0) / share(i)).fold(360.0, f32::max);
    for (i, l) in p.levels.iter().enumerate() {
        let y = i as f32 * (LEVEL_H + 4.0);
        let (top, bottom) = (base * share(i), base * share(i + 1));
        let c = base / 2.0;
        let poly = vec![pt(c - top / 2.0, y), pt(c + top / 2.0, y), pt(c + bottom / 2.0, y + LEVEL_H), pt(c - bottom / 2.0, y + LEVEL_H)];
        let at = r(c - bottom / 2.0, y, bottom, LEVEL_H);
        let text = r(c - top / 2.0 + 12.0, y, top - 24.0, LEVEL_H);
        let name = format!("Level {} of {k} from the top, {}{}{}", i + 1, l.label, if l.note.is_empty() { String::new() } else { format!(", {}", l.note) }, if l.focal { ", focal" } else { "" });
        blocks.push(Block { source: l.id.clone().map_or(Source::ViewOnly, Source::Element), runs: centred(text, &lines[i]), depth: [1, 0, 2][i % 3], accent: l.focal, ..block(format!("level-{i}"), Role::Node, Outline::Polygon(poly), at, name) });
    }
    let mut legend = vec![(Swatch::Box, "a level: the narrower, the fewer or the more fundamental".to_owned())];
    if p.levels.iter().any(|l| l.focal) {
        legend.push((Swatch::AccentBox, "the level that matters".into()));
    }
    let mut f = finish(Notation::Pyramid, &p.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "levels", k, 6, "merge levels");
    Ok(f)
}

// ---- Venn (#108) ----

/// One label of a [`Venn`] and the region it goes in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    /// The model element (member) it shows, if any.
    pub id: Option<String>,
    /// The sets it is in, by index: `[0]` is only the first set, `[0, 1]` both of the first two.
    pub sets: Vec<usize>,
    /// What it says.
    pub label: String,
    /// The region that matters: in the accent.
    pub focal: bool,
}

/// Sets and what is in them, for [`venn`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Venn {
    /// The figure's title.
    pub title: String,
    /// Set names: two or three.
    pub sets: Vec<String>,
    /// The model element each set shows, by index as `sets`; missing or shorter: view-only.
    pub set_ids: Vec<String>,
    /// What is where; a region without an entry stays empty.
    pub regions: Vec<Region>,
}

/// Two or three sets as circles (outlines only, so every edge stays visible), each named
/// outside it, and each region's label in that region. Refused for other set counts or a
/// region that names no set or one out of range.
pub fn venn(v: &Venn) -> Result<Figure, String> {
    let k = v.sets.len();
    if !(2..=3).contains(&k) {
        return Err(format!("a Venn has two or three sets, not {k}"));
    }
    let rad = 130.0f32;
    let centres: Vec<Point> = if k == 2 { vec![pt(-75.0, 0.0), pt(75.0, 0.0)] } else { (0..3).map(|i| { let a = (-90.0 + 120.0 * i as f32).to_radians(); pt(78.0 * a.cos(), 78.0 * a.sin()) }).collect() };
    let mut wires = Vec::new();
    let mut blocks = Vec::new();
    for (i, s) in v.sets.iter().enumerate() {
        let c = centres[i];
        let pts: Vec<Point> = (0..=72).map(|j| { let a = (j as f32 * 5.0).to_radians(); pt(c.x + rad * a.cos(), c.y + rad * a.sin()) }).collect();
        wires.push(line(format!("set-{i}"), pts, Head::None, format!("Set {s}")));
        // Its name just outside, away from the middle.
        let dir = if k == 2 { pt(if i == 0 { -1.0 } else { 1.0 }, -1.0) } else { pt(c.x / 78.0, c.y / 78.0) };
        let len = (dir.x * dir.x + dir.y * dir.y).sqrt();
        let edge = pt(c.x + dir.x / len * (rad + 20.0), c.y + dir.y / len * (rad + 20.0));
        let w = text_w(&upper(s), 10.0, true) + 8.0;
        let at = r(if dir.x < -0.2 { edge.x - w } else if dir.x > 0.2 { edge.x } else { edge.x - w / 2.0 }, edge.y - 10.0, w, 20.0);
        blocks.push(Block { source: v.set_ids.get(i).cloned().map_or(Source::ViewOnly, Source::Element), runs: centred(at, &[ln(upper(s), 10.0, true, Tone::Strong)]), ..block(format!("name-{i}"), Role::Band, Outline::Text, at, format!("Set {s}")) });
    }
    let all: Vec<usize> = (0..k).collect();
    for (j, g) in v.regions.iter().enumerate() {
        if g.sets.is_empty() || g.sets.iter().any(|&s| s >= k) {
            return Err(format!("region {} names no set or one that is not there", g.label));
        }
        // Its spot: away from the sets it is not in, toward those it is.
        let inside: Vec<Point> = g.sets.iter().map(|&s| centres[s]).collect();
        let mean = pt(inside.iter().map(|p| p.x).sum::<f32>() / inside.len() as f32, inside.iter().map(|p| p.y).sum::<f32>() / inside.len() as f32);
        let spot = if g.sets.len() == k {
            pt(0.0, 0.0)
        } else if g.sets.len() == 1 {
            let c = centres[g.sets[0]];
            let l = (c.x * c.x + c.y * c.y).sqrt();
            pt(c.x + c.x / l * 52.0, c.y + c.y / l * 52.0)
        } else {
            let out: Vec<usize> = all.iter().copied().filter(|s| !g.sets.contains(s)).collect();
            let o = centres[out[0]];
            let (dx, dy) = (mean.x - o.x, mean.y - o.y);
            let l = (dx * dx + dy * dy).sqrt();
            pt(mean.x + dx / l * 38.0, mean.y + dy / l * 38.0)
        };
        let lines: Vec<crate::kit::Line> = wrap(&g.label, 12).into_iter().map(|l| ln(l, 9.5, g.focal, Tone::Strong)).collect();
        let (w, h) = measure(&lines);
        let at = r(spot.x - w / 2.0 - 5.0, spot.y - h / 2.0 - 4.0, w + 10.0, h + 8.0);
        let names: Vec<&str> = g.sets.iter().map(|&s| v.sets[s].as_str()).collect();
        let where_ = if g.sets.len() == 1 { format!("only in {}", names[0]) } else { format!("in {}", names.join(" and ")) };
        blocks.push(Block { source: g.id.clone().map_or(Source::ViewOnly, Source::Element), runs: centred(at, &lines), accent: g.focal, ..block(format!("region-{j}"), Role::Node, if g.focal { Outline::Box } else { Outline::Text }, at, format!("{}: {where_}{}", g.label, if g.focal { ", focal" } else { "" })) });
    }
    let mut legend = vec![(Swatch::Line, "a set; where circles overlap, what is in both".to_owned())];
    if v.regions.iter().any(|g| g.focal) {
        legend.push((Swatch::AccentBox, "the overlap that matters".into()));
    }
    let mut f = finish(Notation::Venn, &v.title, blocks, wires, legend);
    budget(&mut f.notes, "accent elements", v.regions.iter().filter(|g| g.focal).count(), 1, "keep the accent for the overlap that matters");
    Ok(f)
}

// ---- Treemap (#109) ----

/// One part of a [`Treemap`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// The model element it shows, if any.
    pub id: Option<String>,
    /// The column it goes in, by name.
    pub group: String,
    /// What it is called; drawn only where it fits.
    pub label: String,
    /// Its share of the area: above zero.
    pub value: f64,
    /// The part that matters: in the accent.
    pub focal: bool,
}

/// Parts of a whole in groups, for [`treemap`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Treemap {
    /// The figure's title.
    pub title: String,
    /// "€ k", "GB": said after each value.
    pub unit: String,
    /// In any order; groups go left to right as first met here.
    pub parts: Vec<Part>,
}

/// Groups as columns, their widths their totals; parts stacked in each, their heights their
/// values, largest first; a part too small for its words keeps them in its name only. A part's
/// block is `part-{group index}-{label}`; the second part of a group with the same label ends in
/// `#2`, and so on in the order given. Refused for a value that is not positive.
pub fn treemap(t: &Treemap) -> Result<Figure, String> {
    if let Some(p) = t.parts.iter().find(|p| p.value.is_nan() || p.value <= 0.0) {
        return Err(format!("{} needs a value above zero", p.label));
    }
    let mut groups: Vec<&str> = Vec::new();
    for p in &t.parts {
        if !groups.contains(&p.group.as_str()) {
            groups.push(&p.group);
        }
    }
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let plain: Vec<String> = t.parts.iter().map(|p| format!("part-{}-{}", groups.iter().position(|g| *g == p.group).unwrap_or(0), p.label)).collect();
    let ids: Vec<String> = plain
        .iter()
        .map(|id| {
            // Never an id that another part has by its own label.
            let own = std::iter::once(id.clone()).chain((2..).map(|k| format!("{id}#{k}")).filter(|c| !plain.contains(c))).find(|c| !taken.contains(c)).unwrap_or_default();
            taken.insert(own.clone());
            own
        })
        .collect();
    let total: f64 = t.parts.iter().map(|p| p.value).sum();
    let (w, h, head) = (760.0f32, 440.0f32, 24.0f32);
    let mut x = 0.0;
    let mut blocks = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        let mut parts: Vec<(&Part, &String)> = t.parts.iter().zip(&ids).filter(|(p, _)| p.group == *g).collect();
        parts.sort_by(|a, b| b.0.value.total_cmp(&a.0.value));
        let sum: f64 = parts.iter().map(|(p, _)| p.value).sum();
        let gw = (sum / total) as f32 * (w - 4.0 * (groups.len() as f32 - 1.0));
        let frame = r(x, 0.0, gw, h + head);
        let gname = format!("{} · {} {}", upper(g), fmt_value(sum), t.unit);
        let fits = text_w(&gname, 9.0, true) <= gw - 8.0;
        blocks.push(Block { runs: if fits { vec![crate::architecture::run(r(x + 4.0, 4.0, gw - 8.0, 16.0), gname, 9.0, true, crate::architecture::Align::Start, Tone::Strong)] } else { Vec::new() }, depth: 1, ..block(format!("group-{gi}"), Role::Scope, Outline::Box, frame, format!("Group {g}, {} {}, {:.0} % of the whole", fmt_value(sum), t.unit, sum / total * 100.0)) });
        let mut y = head;
        for (p, id) in parts {
            let ph = (p.value / sum) as f32 * h;
            let at = r(x + 2.0, y + 1.0, gw - 4.0, (ph - 2.0).max(1.0));
            let lines = vec![ln(p.label.clone(), 10.5, true, Tone::Strong), ln(format!("{} {}", fmt_value(p.value), t.unit), 9.0, false, Tone::Weak)];
            let (tw, th) = measure(&lines);
            let runs = if tw <= at.w - 12.0 && th <= at.h - 6.0 { centred(at, &lines) } else { Vec::new() };
            let name = format!("{} in {g}: {} {}, {:.0} % of the whole{}", p.label, fmt_value(p.value), t.unit, p.value / total * 100.0, if p.focal { ", focal" } else { "" });
            blocks.push(Block { source: p.id.clone().map_or(Source::ViewOnly, Source::Element), runs, depth: [0, 2, 1][gi % 3], accent: p.focal, ..block(id.clone(), Role::Node, Outline::Box, at, name) });
            y += ph;
        }
        x += gw + 4.0;
    }
    let mut legend = vec![(Swatch::Box, "a part: its area is its value; a group's column, its total".to_owned())];
    if t.parts.iter().any(|p| p.focal) {
        legend.push((Swatch::AccentBox, "the part that matters".into()));
    }
    let mut f = finish(Notation::Treemap, &t.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "groups", groups.len(), 6, "merge small groups into Other");
    budget(&mut f.notes, "parts", t.parts.len(), 24, "merge small parts into Other");
    Ok(f)
}

// ---- Fishbone (#110) ----

/// One category of a [`Fishbone`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bone {
    /// What the category is called.
    pub name: String,
    /// Its causes, from the spine outward.
    pub causes: Vec<String>,
}

/// The grouped causes of one effect, for [`fishbone`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fishbone {
    /// The figure's title.
    pub title: String,
    /// What the causes lead to.
    pub effect: String,
    /// At least one; the first two are nearest the effect.
    pub bones: Vec<Bone>,
    /// The cause that matters: (bone, cause).
    pub focal: Option<(usize, usize)>,
}

const BONE_H: f32 = 170.0;

/// The effect at the head on the right, a spine into it, and categories on bones leaning back
/// from the spine, alternately above and below, their causes as ribs along each bone.
pub fn fishbone(fb: &Fishbone) -> Result<Figure, String> {
    if fb.bones.is_empty() {
        return Err("a fishbone needs at least one category".into());
    }
    let cause_w = fb.bones.iter().flat_map(|b| b.causes.iter()).map(|c| text_w(c, 10.0, false) + 10.0).fold(80.0, f32::max);
    let step = cause_w + 70.0;
    let pairs = fb.bones.len().div_ceil(2);
    let spine_end = pairs as f32 * step + 40.0;
    let eff_lines = titled(&fb.effect, 18, "");
    let (ew, eh) = around(&Outline::Box, measure(&eff_lines), (150.0, 60.0));
    let effect = r(spine_end, -eh / 2.0, ew, eh);
    let mut blocks = vec![Block { runs: centred(effect, &eff_lines), depth: 1, ..block("effect", Role::Node, Outline::Box, effect, format!("Effect: {}", fb.effect)) }];
    let mut wires = vec![line("spine", vec![pt(0.0, 0.0), pt(spine_end, 0.0)], Head::Arrow, format!("Spine into {}", fb.effect))];
    let lean = 70.0;
    for (i, b) in fb.bones.iter().enumerate() {
        let up = i % 2 == 0;
        let s = if up { -1.0 } else { 1.0 };
        let foot = pt(spine_end - 30.0 - (i / 2) as f32 * step, 0.0);
        let top = pt(foot.x - lean, s * BONE_H);
        wires.push(line(format!("bone-{i}"), vec![top, foot], Head::Arrow, format!("Category {} into the spine", b.name)));
        let name = upper(&b.name);
        let nw = text_w(&name, 10.0, true) + 20.0;
        let at = r(top.x - nw / 2.0, if up { top.y - 30.0 } else { top.y + 2.0 }, nw, 28.0);
        blocks.push(Block { runs: centred(at, &[ln(name, 10.0, true, Tone::Strong)]), depth: 2, ..block(format!("category-{i}"), Role::Band, Outline::Box, at, format!("Category {}, {} causes", b.name, b.causes.len())) });
        let n = b.causes.len();
        for (j, c) in b.causes.iter().enumerate() {
            let y = s * BONE_H * (j as f32 + 1.0) / (n as f32 + 1.0);
            let bx = foot.x - lean * (y / (s * BONE_H));
            let w = text_w(c, 10.0, false) + 10.0;
            let rib = pt(bx - 4.0, y);
            let at = r(rib.x - 18.0 - w, y - 9.0, w, 18.0);
            let focal = fb.focal == Some((i, j));
            wires.push(line(format!("rib-{i}-{j}"), vec![pt(at.x + at.w, y), rib], Head::None, format!("{c} under {}", b.name)));
            blocks.push(Block { runs: centred(at, &[ln(c.clone(), 10.0, focal, Tone::Strong)]), accent: focal, ..block(format!("cause-{i}-{j}"), Role::Node, if focal { Outline::Box } else { Outline::Text }, at, format!("Cause {c}, under {}{}", b.name, if focal { ", focal" } else { "" })) });
        }
    }
    let mut legend = vec![(Swatch::Line, "a category's bone, or the spine into the effect".to_owned())];
    if fb.focal.is_some() {
        legend.push((Swatch::AccentBox, "the root cause that matters".into()));
    }
    let mut f = finish(Notation::Fishbone, &fb.title, blocks, wires, legend);
    budget(&mut f.notes, "categories", fb.bones.len(), 6, "merge categories");
    for b in &fb.bones {
        budget(&mut f.notes, &format!("causes under {}", b.name), b.causes.len(), 5, "keep the likely ones");
    }
    Ok(f)
}

// ---- Loop / flywheel (#111) ----

/// A loop of stages, for [`flywheel`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cycle {
    /// The figure's title.
    pub title: String,
    /// What the loop builds or feeds, in the middle; empty for none.
    pub hub: String,
    /// (stage, note) in order; the last leads back to the first.
    pub stages: Vec<(String, String)>,
    /// The stage that matters, by index.
    pub focal: Option<usize>,
    /// The model's links as (from stage, to stage, relationship id); only these are drawn, each
    /// from a stage to the next. `None`: every stage leads to the next and the last to the first.
    pub links: Option<Vec<(usize, usize, String)>>,
    /// The model element each stage shows, by index as `stages`; missing or shorter: view-only.
    pub stage_ids: Vec<String>,
}

/// Stages around a circle, clockwise from the top, each leading to the next by an arc and the
/// last back to the first; the hub in the middle. With the model's links given, only those arcs
/// are drawn and a missing one is noted. Refused for fewer than three stages, or a link that
/// does not lead from a stage to the next.
pub fn flywheel(c: &Cycle) -> Result<Figure, String> {
    let k = c.stages.len();
    if k < 3 {
        return Err(format!("a loop needs at least three stages, not {k}"));
    }
    if let Some((a, b, id)) = c.links.iter().flatten().find(|(a, b, _)| *a >= k || *b != (*a + 1) % k) {
        return Err(format!("link {id} from stage {a} to {b} does not lead to the next stage; order the stages along the links"));
    }
    // The relationship each stage leads on by; view-only for a closed loop the host did not detail.
    let link = |i: usize| match &c.links {
        None => Some(Source::ViewOnly),
        Some(ls) => ls.iter().find(|l| l.0 == i).map(|l| Source::Relationship(l.2.clone())),
    };
    let lines: Vec<Vec<crate::kit::Line>> = c.stages.iter().map(|(s, n)| titled(s, 16, n)).collect();
    let size: Vec<(f32, f32)> = lines.iter().map(|l| around(&Outline::Box, measure(l), (120.0, 44.0))).collect();
    let hub_lines = titled(&c.hub, 14, "");
    let hub = if c.hub.is_empty() { (0.0, 0.0) } else { around(&Outline::Ellipse, measure(&hub_lines), (120.0, 80.0)) };
    let span = |i: usize| size[i].0.hypot(size[i].1) / 2.0;
    let chord = (0..k).map(|i| span(i) + span((i + 1) % k) + 40.0).fold(0.0, f32::max);
    let rad = (chord / (2.0 * (std::f32::consts::PI / k as f32).sin())).max(hub.0.max(hub.1) / 2.0 + (0..k).map(span).fold(0.0, f32::max) + 40.0).max(170.0);
    let angle = |i: usize| (-90.0 + 360.0 * i as f32 / k as f32).to_radians();
    let at: Vec<Rect> = (0..k).map(|i| r(rad * angle(i).cos() - size[i].0 / 2.0, rad * angle(i).sin() - size[i].1 / 2.0, size[i].0, size[i].1)).collect();
    let mut blocks = Vec::new();
    if !c.hub.is_empty() {
        let h = r(-hub.0 / 2.0, -hub.1 / 2.0, hub.0, hub.1);
        blocks.push(Block { runs: centred(crate::kit::inner(&Outline::Ellipse, h), &hub_lines), depth: 1, ..block("hub", Role::Node, Outline::Ellipse, h, format!("Hub: {}", c.hub)) });
    }
    let mut wires = Vec::new();
    for (i, (s, n)) in c.stages.iter().enumerate() {
        let focal = c.focal == Some(i);
        let next = if link(i).is_some() { format!(", leads to {}", c.stages[(i + 1) % k].0) } else { String::new() };
        blocks.push(Block { source: c.stage_ids.get(i).cloned().map_or(Source::ViewOnly, Source::Element), runs: centred(at[i], &lines[i]), accent: focal, ..block(format!("stage-{i}"), Role::Node, Outline::Box, at[i], format!("Stage {} of {k}, {s}{}{next}{}", i + 1, if n.is_empty() { String::new() } else { format!(", {n}") }, if focal { ", focal" } else { "" })) });
    }
    let grow = |a: Rect| r(a.x - 8.0, a.y - 8.0, a.w + 16.0, a.h + 16.0);
    let mut open = Vec::new();
    for i in 0..k {
        let j = (i + 1) % k;
        let Some(source) = link(i) else {
            open.push(format!("{} to {}", c.stages[i].0, c.stages[j].0));
            continue;
        };
        let (a0, a1) = (angle(i).to_degrees(), angle(i).to_degrees() + 360.0 / k as f32);
        let pts: Vec<Point> = (0..=360).map(|s| a0 + (a1 - a0) * s as f32 / 360.0).map(|d| pt(rad * d.to_radians().cos(), rad * d.to_radians().sin())).filter(|p| !grow(at[i]).contains(*p) && !grow(at[j]).contains(*p)).collect();
        wires.push(Wire { source, accent: c.focal == Some(i), ..line(format!("arc-{i}"), pts, Head::Arrow, format!("{} leads to {}", c.stages[i].0, c.stages[j].0)) });
    }
    let mut legend = vec![(Swatch::Line, if open.is_empty() { "leads to; the last stage feeds the first".to_owned() } else { "leads to".into() })];
    if c.focal.is_some() {
        legend.push((Swatch::AccentBox, "the stage that matters".into()));
    }
    let mut f = finish(Notation::Flywheel, &c.title, blocks, wires, legend);
    budget(&mut f.notes, "stages", k, 7, "merge stages");
    if !open.is_empty() {
        f.notes.push(format!("The loop is open: the model has no link from {}; none is drawn.", open.join(", nor from ")));
    }
    Ok(f)
}

// ---- Fixtures ----

/// A product's documentation: three sections, eight pages, one planned.
pub fn docs_tree() -> Tree {
    let n = |id: &str, parent: Option<&str>, label: &str| TreeNode { id: id.into(), parent: parent.map(Into::into), label: label.into(), note: String::new(), ..TreeNode::default() };
    let mut nodes = vec![
        n("docs", None, "Documentation"),
        n("start", Some("docs"), "Getting started"),
        n("guides", Some("docs"), "Guides"),
        n("ref", Some("docs"), "Reference"),
        n("install", Some("start"), "Install"),
        n("first", Some("start"), "First project"),
        n("deploy", Some("guides"), "Deploy"),
        n("scale", Some("guides"), "Scale out"),
        n("api", Some("ref"), "HTTP API"),
        n("cli", Some("ref"), "Command line"),
        n("config", Some("ref"), "Configuration"),
    ];
    nodes[7].dashed = true;
    nodes[6].focal = true;
    Tree { title: "Documentation structure".into(), nodes }
}

/// A small engineering org with one vacancy.
pub fn engineering_org() -> Tree {
    let n = |id: &str, parent: Option<&str>, label: &str, role: &str| TreeNode { id: id.into(), parent: parent.map(Into::into), label: label.into(), note: role.into(), ..TreeNode::default() };
    let mut nodes = vec![
        n("cto", None, "Maria Rossi", "CTO"),
        n("plat", Some("cto"), "Jon Park", "Head of platform"),
        n("prod", Some("cto"), "Aisha Bello", "Head of product eng."),
        n("sre", Some("plat"), "Leo Weber", "SRE lead"),
        n("data", Some("plat"), "", "Data lead"),
        n("web", Some("prod"), "Sara Lind", "Web lead"),
        n("mobile", Some("prod"), "Tom Diaz", "Mobile lead"),
    ];
    nodes[4].dashed = true;
    nodes[4].focal = true;
    Tree { title: "Engineering organisation".into(), nodes }
}

/// The testing pyramid.
pub fn testing_pyramid() -> Ranked {
    let l = |label: &str, note: &str| Level { label: label.into(), value: None, note: note.into(), ..Level::default() };
    let mut levels = vec![l("Manual", "exploratory"), l("End to end", "slow, few"), l("Integration", "services together"), l("Unit", "fast, many")];
    levels[2].focal = true;
    Ranked { title: "Testing pyramid".into(), levels, funnel: false }
}

/// A sign-up funnel; the biggest drop is focal.
pub fn signup_funnel() -> Ranked {
    let l = |label: &str, v: f64| Level { label: label.into(), value: Some(v), ..Level::default() };
    let mut levels = vec![l("Visited", 12000.0), l("Started sign-up", 3400.0), l("Verified email", 2900.0), l("First project", 1100.0)];
    levels[3].focal = true;
    Ranked { title: "Sign-up funnel".into(), levels, funnel: true }
}

/// Skills of three roles.
pub fn skills() -> Venn {
    let g = |sets: &[usize], label: &str| Region { sets: sets.to_vec(), label: label.into(), ..Region::default() };
    let mut regions = vec![g(&[0], "Statistics"), g(&[1], "Software"), g(&[2], "Domain"), g(&[0, 1], "Machine learning"), g(&[1, 2], "Tools"), g(&[0, 2], "Research"), g(&[0, 1, 2], "Data science")];
    regions[6].focal = true;
    Venn { title: "Where data science sits".into(), sets: vec!["Maths".into(), "Code".into(), "Business".into()], regions, ..Venn::default() }
}

/// A cloud bill by service.
pub fn cloud_bill() -> Treemap {
    let p = |group: &str, label: &str, value: f64| Part { group: group.into(), label: label.into(), value, ..Part::default() };
    let mut parts = vec![
        p("Compute", "Web servers", 18.0),
        p("Compute", "Batch jobs", 9.0),
        p("Compute", "CI runners", 5.0),
        p("Storage", "Object store", 12.0),
        p("Storage", "Backups", 4.0),
        p("Data", "Warehouse", 21.0),
        p("Data", "Streaming", 6.0),
        p("Network", "Egress", 8.0),
    ];
    parts[5].focal = true;
    Treemap { title: "Monthly cloud bill".into(), unit: "k€".into(), parts }
}

/// Why releases slip.
pub fn late_releases() -> Fishbone {
    let b = |name: &str, causes: &[&str]| Bone { name: name.into(), causes: causes.iter().map(|c| (*c).into()).collect() };
    Fishbone {
        title: "Why releases slip".into(),
        effect: "Releases ship late".into(),
        bones: vec![b("People", &["On-call load", "Single reviewer"]), b("Process", &["Manual sign-off", "Late QA"]), b("Tools", &["Flaky tests", "Slow CI"]), b("Scope", &["Changing asks", "No cut line"])],
        focal: Some((2, 0)),
    }
}

/// A marketplace flywheel.
pub fn marketplace() -> Cycle {
    let s = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    Cycle { title: "Marketplace flywheel".into(), hub: "Growth".into(), stages: vec![s("More sellers", ""), s("More choice", ""), s("Better experience", ""), s("More buyers", ""), s("Lower prices", "")], focal: Some(2), links: None, stage_ids: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::assert_clean;

    fn all() -> Vec<Figure> {
        vec![
            tree(Notation::Tree, &docs_tree()).unwrap(),
            tree(Notation::OrgChart, &engineering_org()).unwrap(),
            pyramid(&testing_pyramid()).unwrap(),
            pyramid(&signup_funnel()).unwrap(),
            venn(&skills()).unwrap(),
            treemap(&cloud_bill()).unwrap(),
            fishbone(&late_releases()).unwrap(),
            flywheel(&marketplace()).unwrap(),
        ]
    }

    #[test]
    fn hierarchy_figures_are_clean_and_within_budget() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
    }

    #[test]
    fn layouts_keep_their_meaning() {
        let t = tree(Notation::Tree, &docs_tree()).unwrap();
        let (root, kids) = (t.block("docs").unwrap().rect, ["start", "guides", "ref"].map(|k| t.block(k).unwrap().rect));
        assert!(kids.iter().all(|k| k.y > root.y + root.h));
        assert!((root.center().x - (kids[0].center().x + kids[2].center().x) / 2.0).abs() < 60.0, "the root sits over its children");
        let o = tree(Notation::OrgChart, &engineering_org()).unwrap();
        assert!(o.block("data").unwrap().name.starts_with("Vacant position, Data lead, reports to Jon Park"));
        let f = pyramid(&signup_funnel()).unwrap();
        assert!(f.block("level-3").unwrap().name.contains("1,100, 38 % of verified email"));
        assert!(f.block("bar-0").unwrap().rect.w > f.block("bar-3").unwrap().rect.w);
        let tm = treemap(&cloud_bill()).unwrap();
        let area = |id: &str| { let a = tm.block(id).unwrap().rect; a.w * a.h };
        assert!(area("part-2-Warehouse") > area("part-0-Web servers"));
        let mut bad = docs_tree();
        bad.nodes[0].parent = Some("install".into());
        assert!(tree(Notation::Tree, &bad).is_err(), "a cycle");
        assert!(venn(&Venn { sets: vec!["a".into()], ..Venn::default() }).is_err());
        let mut gone = cloud_bill();
        gone.parts[0].value = 0.0;
        assert!(treemap(&gone).is_err());
        assert_eq!(fmt_value(12000.0), "12,000");
        assert_eq!((fmt_value(f64::MIN), fmt_value(f64::INFINITY)), ("-9,223,372,036,854,775,808".to_owned(), "?".to_owned()), "never an overflow");
    }

    // ADR-023: an org chart's wire is the model's relationship, kept in its recorded direction.
    #[test]
    fn org_chart_wires_keep_the_recorded_relationship_and_direction() {
        let mut t = engineering_org();
        t.nodes[1].link = Some("rel:plat-in-cto".into());
        t.nodes[1].link_up = true;
        let plain = tree(Notation::OrgChart, &engineering_org()).unwrap();
        let o = tree(Notation::OrgChart, &t).unwrap();
        let w = o.wires.iter().find(|w| w.id == "cto->plat").unwrap();
        assert_eq!(w.source, Source::Relationship("rel:plat-in-cto".into()));
        let (child, unit) = (o.block("plat").unwrap().rect, o.block("cto").unwrap().rect);
        assert!(child.y > unit.y + unit.h, "the unit stays above the role");
        assert!((w.points[0].y - child.y).abs() < 0.01 && (w.points.last().unwrap().y - (unit.y + unit.h)).abs() < 0.01, "points run role to unit, as recorded");
        let p = plain.wires.iter().find(|w| w.id == "cto->plat").unwrap();
        assert_eq!(w.points.iter().rev().collect::<Vec<_>>(), p.points.iter().collect::<Vec<_>>(), "the same line");
        assert_eq!(p.source, Source::Relationship("cto->plat".into()), "unchanged without a link");
    }

    // ADR-023: a second parent is drawn too, as a dashed second line with its own relationship.
    #[test]
    fn a_second_parent_is_a_dashed_wire_with_its_relationship() {
        let plain = tree(Notation::OrgChart, &engineering_org()).unwrap();
        let mut t = engineering_org();
        t.nodes[5].also = vec![("plat".into(), "rel:web-in-plat".into(), true)];
        let o = tree(Notation::OrgChart, &t).unwrap();
        assert_clean(&o);
        let w = o.wires.iter().find(|w| w.source == Source::Relationship("rel:web-in-plat".into())).unwrap();
        assert!(w.dashed);
        let (web, plat) = (o.block("web").unwrap().rect, o.block("plat").unwrap().rect);
        let (s, e) = (w.points[0], *w.points.last().unwrap());
        assert!((s.y - web.y).abs() < 0.01 && (web.x..=web.x + web.w).contains(&s.x), "starts at the role, as recorded");
        assert!((e.y - (plat.y + plat.h)).abs() < 0.01 && (plat.x..=plat.x + plat.w).contains(&e.x), "ends at the second unit");
        assert!(o.legend.iter().any(|l| l.0 == Swatch::Dashed) && !plain.legend.iter().any(|l| l.0 == Swatch::Dashed));
        assert_eq!((o.blocks.clone(), o.wires.len()), (plain.blocks.clone(), plain.wires.len() + 1), "the layout is unchanged");
        assert!(plain.wires.iter().all(|p| o.wires.contains(p)));
        t.nodes[5].also[0].0 = "nobody".into();
        assert!(tree(Notation::OrgChart, &t).is_err(), "an unknown parent");
    }

    // ADR-023: levels, stages, sets, members and parts name the element they show.
    #[test]
    fn ranked_venn_and_treemap_marks_carry_their_element() {
        let mut p = signup_funnel();
        p.levels[0].id = Some("e:visited".into());
        let f = pyramid(&p).unwrap();
        assert_eq!([f.block("bar-0").unwrap().source.id(), f.block("level-0").unwrap().source.id(), f.block("bar-1").unwrap().source.id()], [Some("e:visited"), Some("e:visited"), None]);
        let mut p = testing_pyramid();
        p.levels[2].id = Some("e:integration".into());
        assert_eq!(pyramid(&p).unwrap().block("level-2").unwrap().source, Source::Element("e:integration".into()));
        let mut v = skills();
        v.set_ids = vec!["e:maths".into()];
        v.regions[6].id = Some("e:ds".into());
        let f = venn(&v).unwrap();
        assert_eq!([f.block("name-0").unwrap().source.id(), f.block("name-1").unwrap().source.id(), f.block("region-6").unwrap().source.id()], [Some("e:maths"), None, Some("e:ds")]);
        let mut tm = cloud_bill();
        tm.parts[5].id = Some("e:warehouse".into());
        assert_eq!(treemap(&tm).unwrap().block("part-2-Warehouse").unwrap().source, Source::Element("e:warehouse".into()));
    }

    // Same group and label: each part keeps its own mark, and the first keeps the id it had.
    #[test]
    fn treemap_parts_with_one_label_have_ids_of_their_own() {
        let part = |label: &str, value: f64, id: &str| Part { id: Some(id.into()), group: "Compute".into(), label: label.into(), value, ..Part::default() };
        let t = Treemap { parts: vec![part("Web", 4.0, "a"), part("Web", 9.0, "b"), part("Web#2", 2.0, "c"), part("Web", 1.0, "d")], ..Treemap::default() };
        let f = treemap(&t).unwrap();
        assert_clean(&f);
        let shown: Vec<(&str, &str)> = ["part-0-Web", "part-0-Web#3", "part-0-Web#2", "part-0-Web#4"].iter().map(|id| (*id, f.block(id).unwrap().source.id().unwrap())).collect();
        assert_eq!(shown, [("part-0-Web", "a"), ("part-0-Web#3", "b"), ("part-0-Web#2", "c"), ("part-0-Web#4", "d")]);
        let ids: BTreeSet<&str> = f.blocks.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids.len(), f.blocks.len());
    }

    // ADR-023: membership is shown by position: a region's mark is inside exactly the circles of its sets.
    #[test]
    fn a_region_sits_inside_exactly_its_sets() {
        for v in [skills(), Venn { sets: vec!["a".into(), "b".into()], regions: [&[0][..], &[1], &[0, 1]].map(|s| Region { sets: s.to_vec(), label: "Member".into(), ..Region::default() }).to_vec(), ..Venn::default() }] {
            let f = venn(&v).unwrap();
            for (j, g) in v.regions.iter().enumerate() {
                let a = f.block(&format!("region-{j}")).unwrap().rect;
                // A two-set label's padded corner may reach a third circle (skills: 123 and 127 of 130), so only its centre counts.
                let pts = if g.sets.len() == 1 { vec![pt(a.x, a.y), pt(a.x + a.w, a.y), pt(a.x, a.y + a.h), pt(a.x + a.w, a.y + a.h), a.center()] } else { vec![a.center()] };
                for i in 0..v.sets.len() {
                    let ring = &f.wires.iter().find(|w| w.id == format!("set-{i}")).unwrap().points[1..];
                    let c = pt(ring.iter().map(|p| p.x).sum::<f32>() / ring.len() as f32, ring.iter().map(|p| p.y).sum::<f32>() / ring.len() as f32);
                    let rad = ((ring[0].x - c.x).powi(2) + (ring[0].y - c.y).powi(2)).sqrt();
                    let ins = pts.iter().map(|p| ((p.x - c.x).powi(2) + (p.y - c.y).powi(2)).sqrt() < rad).collect::<Vec<_>>();
                    assert!(ins.iter().all(|&x| x == g.sets.contains(&i)), "{} and set {i}: {ins:?}", g.label);
                }
            }
        }
    }

    // An open loop draws only the model's links and says it is open; no edge is invented.
    #[test]
    fn an_open_loop_draws_only_its_links_and_is_noted() {
        let mut c = marketplace();
        c.links = Some((0..4).map(|i| (i, i + 1, format!("rel:{i}"))).collect());
        let f = flywheel(&c).unwrap();
        assert_eq!(f.wires.len(), 4);
        assert!(f.wires.iter().all(|w| matches!(&w.source, Source::Relationship(r) if r.starts_with("rel:"))));
        assert!(f.wires.iter().all(|w| w.id != "arc-4"), "no link from the last stage to the first");
        assert!(f.notes.iter().any(|n| n.contains("open") && n.contains("Lower prices to More sellers")), "{:?}", f.notes);
        assert!(!f.block("stage-4").unwrap().name.contains("leads to"));
        assert_clean(&f);
        c.stage_ids = vec!["e:sellers".into()];
        let f = flywheel(&c).unwrap();
        assert_eq!([f.block("stage-0").unwrap().source.id(), f.block("stage-1").unwrap().source.id()], [Some("e:sellers"), None]);
        c.links = Some(vec![(0, 2, "rel:skip".into())]);
        assert!(flywheel(&c).is_err(), "a link that skips a stage");
        let closed = flywheel(&marketplace()).unwrap();
        assert_eq!((closed.wires.len(), closed.notes.len()), (5, 0), "closed as before without links");
    }
}
