//! Models and dependencies drawn as ArchitectureCanvas figures: database schema, dependency
//! graph, requirement traceability, security matrix, data platform integration, SBGN (#99–#104).
//!
//! DigitalRust #99–#104: the models and dependencies diagrams, drawn as ArchitectureCanvas
//! [`Figure`]s so one painter, one SVG export, one keyboard model and one geometry check serve
//! them all. Nothing here invents a second data model where one exists:
//!
//! - [`schema`] reads a [`ClassModel`] (the class diagram's and ER's model, #59/#97/#98) as a
//!   physical schema: classes are tables, attributes typed columns, keyed relations foreign keys
//!   drawn column to column (#99).
//! - [`dependency`] reads a [`Graph`] (ImpactView's, #62) and reuses its strongly connected
//!   components to count cycles (#100).
//! - The crate-internal `integration`, `sbgn` and `stock_flow` lay out a [`Landscape`],
//!   ArchitectureCanvas's own snapshot (#102, #104; the stock and flow diagram has no tracker issue).
//! - [`trace`] and [`matrix`] take small typed snapshots of their own, because no existing model
//!   holds requirements or permissions (#101, #103).
//!
//! Each follows its diagram-design reference (Cathryn Lavery, MIT) for conventions and budget,
//! says in words what colour also says, and degrades with a note instead of overlapping.

use std::collections::{BTreeMap, BTreeSet};

use crate::architecture::{Align, Block, Component, Figure, Grid, Head, LABEL_H, Landscape, Link, Notation, Outline, PAD, Placed, Role, Run, SCOPE_PAD, SCOPE_TOP, Scope, Source, Swatch, Tone, Wire, bar_wires, bars, budget, finish, label_w, node_blocks, node_size, r, run, scope_block, text_w, wrap};
use crate::class::{Attribute, ClassModel};
use crate::impact::components;
use crate::{Edge, EdgeKind, Graph, Node, Point, Property, Rect, pt};

fn right(a: &Rect) -> f32 {
    a.x + a.w
}

fn bottom(a: &Rect) -> f32 {
    a.y + a.h
}

/// A wire label on its pill, centred at `c`.
fn pill(c: Point, text: &str, bold: bool, tone: Tone) -> Run {
    let w = label_w(text);
    run(r(c.x - w / 2.0, c.y - LABEL_H / 2.0, w, LABEL_H), text, 9.0, bold, Align::Middle, tone)
}

/// Spreads `n` attachments on one side of a box `room` long, `step` apart, around its middle.
fn spread(i: usize, n: usize, step: f32, room: f32) -> f32 {
    let step = if n > 1 { step.min((room - 12.0).max(0.0) / (n - 1) as f32) } else { step };
    (i as f32 - (n as f32 - 1.0) / 2.0) * step
}

fn wire(id: &str, points: Vec<Point>, label: Option<Run>, name: String) -> Wire {
    Wire { id: id.into(), source: Source::Relationship(id.into()), points, dashed: false, accent: false, label, name, head: Head::Arrow }
}

// ---- Database schema (#99) ----

/// Rows a table shows before "+ N more columns".
pub const SCHEMA_ROWS: usize = 8;
const HEAD_H: f32 = 32.0;
const ROW_H: f32 = 24.0;

/// The SQL schema a table is in when its class has no package.
pub const DEFAULT_SCHEMA: &str = "public";

fn schema_of(package: &str) -> &str {
    if package.is_empty() { DEFAULT_SCHEMA } else { package }
}

/// A column's constraint chips: PK, FK, UQ, NN (only where "1" is written: not null said
/// outright; an unwritten multiplicity is not called out on every row).
fn chips(a: &Attribute, fks: &BTreeSet<&str>) -> Vec<&'static str> {
    [(a.is_id, "PK"), (fks.contains(a.id.as_str()), "FK"), (a.unique, "UQ"), (a.multiplicity == "1", "NN")].into_iter().filter_map(|(on, w)| on.then_some(w)).collect()
}

/// A column's type as the diagram writes it: "uuid", or "uuid null" when it is nullable.
fn sql_type(a: &Attribute) -> String {
    if a.multiplicity == "0..1" { format!("{} null", a.ty) } else { a.ty.clone() }
}

const CHIP_W: f32 = 22.0;

/// The physical schema of `m`: one table per class, laid out in columns by foreign-key depth
/// (referenced tables to the left), each foreign key drawn from its referencing column to the
/// column it references, labelled with its delete action. The first `CASCADE` key and the
/// header of the table it cascades into are the accent. Tables in an SQL schema other than
/// `public` sit in a dashed frame. A relation with no column keys is a table-to-table link
/// between the headers, its cardinality as modelled or "unknown" (ADR-023: drawn, not assumed).
/// Refused when a relation's key names no column of its table.
pub fn schema(title: &str, m: &ClassModel) -> Result<Figure, String> {
    let n = m.classes.len();
    let index = |id: &str| m.classes.iter().position(|c| c.id == id);
    let mut keys = Vec::new();
    for rel in &m.relations {
        let keyed = !rel.keys.0.is_empty();
        let (Some(a), Some(b)) = (index(&rel.from), index(&rel.to)) else {
            // A keyless relation to a table not drawn is outside this view, as it always was.
            if !keyed {
                continue;
            }
            return Err(format!("{} joins a table that is not there", rel.id));
        };
        let row = |t: usize, key: &str| m.classes[t].attributes.iter().position(|x| x.id == key).map(Some).ok_or_else(|| format!("{} has no column {key}", m.classes[t].name));
        // (referenced table, its row, referencing table, its row, the relation); no rows: a
        // table-level link.
        keys.push((a, if keyed { row(a, &rel.keys.0)? } else { None }, b, if keyed { row(b, &rel.keys.1)? } else { None }, rel));
    }
    let fks = m.foreign_keys();
    // Ranks: a referencing table right of what it references; a table nothing references
    // (only referencing others) sits just left of its leftmost referrer.
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        for &(a, _, b, _, _) in &keys {
            if a != b && rank[b] <= rank[a] && rank[a] + 1 < n {
                rank[b] = rank[a] + 1;
            }
        }
    }
    for t in 0..n {
        if keys.iter().any(|k| k.2 == t) {
            continue;
        }
        if let Some(min) = keys.iter().filter(|k| k.0 == t && k.2 != t).map(|k| rank[k.2]).min() {
            rank[t] = min.saturating_sub(1);
        }
    }
    // Sizes from the content: name, chips and type columns, then the header.
    let shown = |t: usize| m.classes[t].attributes.len().min(SCHEMA_ROWS);
    let more = |t: usize| m.classes[t].attributes.len().saturating_sub(SCHEMA_ROWS);
    let head = |t: usize| format!("{}.{}", schema_of(&m.classes[t].package), m.classes[t].name);
    let widths: Vec<(f32, f32, f32)> = (0..n)
        .map(|t| {
            let cols = &m.classes[t].attributes[..shown(t)];
            let name = cols.iter().map(|a| text_w(&a.name, 11.0, false)).fold(0.0, f32::max);
            let chip = cols.iter().map(|a| chips(a, &fks).len() as f32 * (CHIP_W + 4.0)).fold(0.0, f32::max);
            let ty = cols.iter().map(|a| text_w(&sql_type(a), 9.0, false)).fold(0.0, f32::max);
            (name, chip, ty)
        })
        .collect();
    let size: Vec<(f32, f32)> = (0..n)
        .map(|t| {
            let (a, b, c) = widths[t];
            let rows = a + b + c + 4.0 * PAD;
            let header = text_w(&head(t), 12.0, true) + CHIP_W + 20.0 + 3.0 * PAD;
            let overflow = if more(t) > 0 { text_w(&format!("+ {} more columns", more(t)), 9.0, false) + 2.0 * PAD } else { 0.0 };
            (rows.max(header).max(overflow).max(200.0), HEAD_H + (shown(t) + usize::from(more(t) > 0)) as f32 * ROW_H + 4.0)
        })
        .collect();
    // Columns: the gap before each holds one lane per key arriving from it and the widest label.
    let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
    let label_of = |rel: &crate::class::Relation| match (&rel.keys.0, &rel.ends.0.multiplicity, &rel.ends.1.multiplicity) {
        (k, a, b) if k.is_empty() && !a.is_empty() && !b.is_empty() => format!("{a} to {b}"),
        (k, _, _) if k.is_empty() => "cardinality unknown".to_owned(),
        _ if rel.constraint.is_empty() => "delete action not stated".to_owned(),
        _ => rel.constraint.clone(),
    };
    let widest = keys.iter().map(|k| label_w(&label_of(k.4))).fold(0.0, f32::max);
    let into: Vec<usize> = (0..ranks).map(|c| keys.iter().filter(|k| rank[k.2] == c && rank[k.0] + 1 == c).count()).collect();
    let mut col_x = Vec::new();
    let mut x = 0.0;
    for (c, arriving) in into.iter().enumerate() {
        if c > 0 {
            x += 24.0 + *arriving as f32 * 10.0 + widest + 24.0;
        }
        col_x.push(x);
        x += (0..n).filter(|&t| rank[t] == c).map(|t| size[t].0).fold(0.0, f32::max);
    }
    // Stack each column: the default schema first, then each other schema in its frame.
    let mut at = vec![Rect::default(); n];
    let mut frames: Vec<(String, Rect)> = Vec::new();
    for (c, &cx) in col_x.iter().enumerate() {
        let mut tables: Vec<usize> = (0..n).filter(|&t| rank[t] == c).collect();
        tables.sort_by_key(|&t| (schema_of(&m.classes[t].package) != DEFAULT_SCHEMA, schema_of(&m.classes[t].package).to_owned(), t));
        let mut y = 0.0;
        let mut open: Option<(String, f32)> = None;
        let close = |open: &mut Option<(String, f32)>, y: &mut f32, frames: &mut Vec<(String, Rect)>, w: f32| {
            if let Some((p, top)) = open.take() {
                frames.push((p, r(cx - 12.0, top, w + 24.0, *y - top - 16.0)));
                *y += 12.0;
            }
        };
        let width = tables.iter().map(|&t| size[t].0).fold(0.0, f32::max);
        for t in tables {
            let p = schema_of(&m.classes[t].package).to_owned();
            if open.as_ref().map(|o| &o.0) != Some(&p) {
                close(&mut open, &mut y, &mut frames, width);
                if p != DEFAULT_SCHEMA {
                    open = Some((p, y));
                    y += SCOPE_TOP;
                }
            }
            at[t] = r(cx, y, size[t].0, size[t].1);
            y += size[t].1 + 28.0;
        }
        close(&mut open, &mut y, &mut frames, width);
    }
    // The accent: the first destructive key, and the header of the table it cascades into.
    let focal = keys.iter().position(|k| k.4.constraint.to_uppercase().contains("CASCADE"));
    let mut blocks = Vec::new();
    for (p, f) in &frames {
        blocks.push(Block { source: Source::ViewOnly, ..scope_block(&Scope { id: format!("schema-{p}-{}", f.x), name: format!("schema {p}"), ..Scope::default() }, *f, 1, true) });
    }
    let row_rect = |t: usize, i: usize| r(at[t].x, at[t].y + HEAD_H + i as f32 * ROW_H, at[t].w, ROW_H);
    for t in 0..n {
        let c = &m.classes[t];
        let a = at[t];
        let (nw, cw, _) = widths[t];
        let mut runs = Vec::new();
        let mut words = Vec::new();
        for (i, col) in c.attributes[..shown(t)].iter().enumerate() {
            let row = row_rect(t, i);
            runs.push(run(r(row.x + PAD, row.y, nw + 2.0, ROW_H), col.name.clone(), 11.0, false, Align::Start, Tone::Strong));
            runs.push(run(r(row.x + 2.0 * PAD + nw + cw, row.y, row.w - 3.0 * PAD - nw - cw, ROW_H), sql_type(col), 9.0, false, Align::End, Tone::Weak));
            let ch = chips(col, &fks);
            words.push(format!("{} {}{}", col.name, sql_type(col), ch.iter().map(|w| format!(" {w}")).collect::<String>()));
        }
        if more(t) > 0 {
            let row = row_rect(t, shown(t));
            runs.push(run(r(row.x + PAD, row.y, row.w - 2.0 * PAD, ROW_H), format!("+ {} more columns", more(t)), 9.0, false, Align::Start, Tone::Weak));
            words.push(format!("and {} more columns", more(t)));
        }
        let cascades = focal.is_some_and(|k| keys[k].2 == t);
        blocks.push(Block {
            shape: Outline::Box,
            id: c.id.clone(), source: Source::Element(c.id.clone()),
            role: Role::Node,
            rect: a,
            runs,
            depth: 0,
            dashed: false,
            accent: false,
            name: format!("Table {}, {}: {}{}", head(t), if words.len() == 1 { "1 column".into() } else { format!("{} columns", words.len()) }, words.join(", "), if cascades { ", focal: a delete cascades into it" } else { "" }),
        });
        // The header band: the name and a TABLE tag; the accent's tint when it is cascaded into.
        let band = r(a.x + 1.0, a.y + 1.0, a.w - 2.0, HEAD_H - 4.0);
        blocks.push(Block {
            shape: Outline::Box,
            id: format!("{}/head", c.id), source: Source::Element(c.id.clone()),
            role: Role::Chip,
            rect: band,
            runs: vec![run(r(band.x + PAD, band.y, band.w - 2.0 * PAD - CHIP_W - 16.0, band.h), head(t), 12.0, true, Align::Start, Tone::Strong), run(r(right(&band) - PAD - CHIP_W - 12.0, band.y, CHIP_W + 12.0, band.h), "TABLE", 8.0, true, Align::End, Tone::Weak)],
            depth: 1,
            dashed: false,
            accent: cascades,
            name: format!("{} header", head(t)),
        });
        for (i, col) in c.attributes[..shown(t)].iter().enumerate() {
            let row = row_rect(t, i);
            for (j, w) in chips(col, &fks).into_iter().enumerate() {
                let chip = r(row.x + 2.0 * PAD + nw + j as f32 * (CHIP_W + 4.0), row.y + 5.0, CHIP_W, ROW_H - 10.0);
                blocks.push(Block { shape: Outline::Box, id: format!("{}/{i}{w}", c.id), source: Source::Element(c.id.clone()), role: Role::Chip, rect: chip, runs: vec![run(chip, w, 8.0, true, Align::Middle, Tone::Weak)], depth: 1, dashed: false, accent: false, name: format!("{w} on {}", col.name) });
            }
        }
    }
    // Foreign keys: from the referencing row's left edge, through a lane of their own in the gap
    // right of the referenced column, to the referenced row's right edge; same-row ends fan out.
    let mut ends: BTreeMap<(usize, Option<usize>, bool), Vec<usize>> = BTreeMap::new();
    for (k, &(a, ra, b, rb, _)) in keys.iter().enumerate() {
        ends.entry((a, ra, true)).or_default().push(k);
        ends.entry((b, rb, false)).or_default().push(k);
    }
    let off = |t: usize, row: Option<usize>, referenced: bool, k: usize| {
        let v = &ends[&(t, row, referenced)];
        spread(v.iter().position(|&x| x == k).unwrap_or(0), v.len(), 12.0, ROW_H)
    };
    let top = at.iter().map(|a| a.y).fold(0.0, f32::min) - 24.0;
    let mut lane_used: BTreeMap<usize, usize> = BTreeMap::new();
    let mut over = 0usize;
    let mut wires = Vec::new();
    for (k, &(a, ra, b, rb, rel)) in keys.iter().enumerate() {
        // A keyed end at its row's middle; a table-level end at its header's.
        let mid = |t: usize, row: Option<usize>| row.map_or(at[t].y + HEAD_H / 2.0, |i| row_rect(t, i.min(shown(t))).y + ROW_H / 2.0);
        let start = pt(at[b].x, mid(b, rb) + off(b, rb, false, k));
        let end = pt(right(&at[a]), mid(a, ra) + off(a, ra, true, k));
        let col_right = (0..n).filter(|&t| rank[t] == rank[a]).map(|t| right(&at[t])).fold(0.0, f32::max);
        let used = lane_used.entry(rank[a]).or_default();
        let lane = col_right + 24.0 + *used as f32 * 10.0;
        *used += 1;
        let label = label_of(rel);
        let points = if rank[b] == rank[a] + 1 {
            vec![start, pt(lane, start.y), pt(lane, end.y), end]
        } else {
            // Skips a column, refers to its own table, or points back: over the top of
            // everything, each in its own lane a label's height apart.
            let y = top - over as f32 * (LABEL_H + 4.0);
            over += 1;
            vec![start, pt(start.x - 12.0, start.y), pt(start.x - 12.0, y), pt(lane, y), pt(lane, end.y), end]
        };
        let tone = if rel.constraint.is_empty() || ra.is_none() { Tone::Warn } else { Tone::Strong };
        // Beside the referencing column in the gap; over the top, on the top run.
        let label_at = if rank[b] == rank[a] + 1 { pt((start.x + lane) / 2.0 + 4.0, start.y) } else { pt((points[2].x + points[3].x) / 2.0, points[2].y) };
        let focal_here = focal == Some(k);
        let (ta, tb) = (&m.classes[a], &m.classes[b]);
        let says = match (ra, rb) {
            (Some(ra), Some(rb)) => format!("{}.{} references {}.{}", head(b), tb.attributes[rb].name, head(a), ta.attributes[ra].name),
            _ => format!("{} relates to {}, no column keys", head(b), head(a)),
        };
        let mut w = wire(&rel.id, points, Some(pill(label_at, &label, focal_here, tone)), format!("{says}, {label}{}", if focal_here { ", focal: destructive" } else { "" }));
        w.accent = focal_here;
        wires.push(w);
    }
    let keyless = keys.iter().any(|k| k.1.is_none());
    let mut legend: Vec<(Swatch, String)> = vec![
        (Swatch::Line, "foreign key: from the referencing column to the column it references, labelled with its delete action".to_owned()),
        (Swatch::AccentLine, "the destructive key (ON DELETE CASCADE) and the table it cascades into".into()),
        (Swatch::Box, "PK primary key · FK foreign key · UQ unique · NN not null; \"null\" after a type: nullable".into()),
        (Swatch::DashedBox, "an SQL schema other than public".into()),
    ]
    .into_iter()
    .filter(|(s, _)| match s {
        Swatch::AccentLine => focal.is_some(),
        Swatch::DashedBox => !frames.is_empty(),
        Swatch::Line => keys.iter().any(|k| k.1.is_some()),
        _ => true,
    })
    .collect();
    if keyless {
        legend.insert(1, (Swatch::Line, "relationship without column keys: header to header, labelled with its cardinality, or \"cardinality unknown\" where none is modelled".into()));
    }
    let mut f = finish(Notation::Schema, title, blocks, wires, legend);
    budget(&mut f.notes, "tables", n, 5, "show the subsystem, not the database");
    budget(&mut f.notes, "foreign keys", keys.len(), 6, "show the subsystem, not the database");
    for t in (0..n).filter(|&t| more(t) > 0) {
        f.notes.push(format!("{} shows {SCHEMA_ROWS} of its {} columns; the rest are counted, not drawn.", head(t), m.classes[t].attributes.len()));
    }
    let cascades = keys.iter().filter(|k| k.4.constraint.to_uppercase().contains("CASCADE")).count();
    if cascades > 1 {
        f.notes.push(format!("{cascades} destructive keys; only the first is in the accent."));
    }
    Ok(f)
}

// ---- Dependency graph (#100) ----

/// Whether a node is a third-party dependency: its inspector says Origin is external.
pub fn external(n: &Node) -> bool {
    n.properties.iter().any(|p| p.name == "Origin" && p.value == "external")
}

/// `g` as a dependency graph: every edge reads "from depends on to". Nodes sit in rank rows by
/// depth (what nothing depends on at the top), each with a badge counting what depends on it
/// (the highest fan-in in bold). One edge against the rank order, the first a depth-first walk
/// meets, is the marked cycle: dashed, in the accent, routed around the left of the stack and
/// labelled CYCLE. External packages are dashed, leaves lighter. Cycles are counted with
/// ImpactView's strongly connected components.
pub fn dependency(title: &str, g: &Graph) -> Figure {
    let n = g.nodes.len();
    let edges: Vec<(usize, usize)> = g.edges.iter().map(|e| (e.from, e.to)).collect();
    // Depth-first from the entry points, in node and edge order: an edge to a node still on the
    // stack points back.
    let mut back = vec![false; edges.len()];
    let mut state = vec![0u8; n];
    let roots: Vec<usize> = (0..n).filter(|&i| !edges.iter().any(|&(a, b)| b == i && a != i)).chain(0..n).collect();
    for root in roots {
        if state[root] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        state[root] = 1;
        while let Some(&mut (v, ref mut next)) = stack.last_mut() {
            if let Some(k) = (*next..edges.len()).find(|&k| edges[k].0 == v) {
                *next = k + 1;
                let w = edges[k].1;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => back[k] = true,
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        for (k, &(a, b)) in edges.iter().enumerate() {
            if !back[k] && a != b && rank[b] <= rank[a] {
                rank[b] = rank[a] + 1;
            }
        }
    }
    let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
    let fan_in: Vec<usize> = (0..n).map(|i| edges.iter().filter(|&&(a, b)| b == i && a != i).count()).collect();
    let most = fan_in.iter().copied().max().unwrap_or(0);
    let leaf = |i: usize| !edges.iter().any(|&(a, _)| a == i);
    let badge = |i: usize| format!("{} in", fan_in[i]);
    let size: Vec<(f32, f32)> = g.nodes.iter().enumerate().map(|(i, nd)| ([text_w(&nd.name, 12.5, true), text_w(&nd.note, 10.0, false), text_w(&badge(i), 9.0, true) + 8.0].into_iter().fold(0.0, f32::max) + 2.0 * PAD, 2.0 * PAD + 16.0 + 20.0 + if nd.note.is_empty() { 0.0 } else { 16.0 })).map(|(w, h)| (w.max(160.0), h)).collect();
    let row_h = size.iter().map(|s| s.1).fold(56.0, f32::max);
    // Each band between rank rows holds one horizontal lane per edge that runs in it: every edge
    // leaves through the band under its source; a skip or a cycle also arrives through the band
    // over its target. The band is as tall as its busiest one needs, at least 80 points.
    let mut demand = vec![0usize; ranks + 1];
    for (k, &(a, b)) in edges.iter().enumerate().filter(|(_, e)| e.0 != e.1) {
        demand[rank[a] + 1] += 1;
        if back[k] || rank[b] != rank[a] + 1 {
            demand[rank[b]] += 1;
        }
    }
    let gap_h = (28.0 + 9.0 * demand.iter().copied().max().unwrap_or(0) as f32).max(80.0);
    // Order within a rank: by the mean position of what depends on it, node order first.
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for i in 0..n {
        rows[rank[i]].push(i);
    }
    let mut x_of = vec![0.0f32; n];
    for row in rows.iter_mut() {
        let mut keyed: Vec<(f32, usize)> = row
            .iter()
            .enumerate()
            .map(|(pos, &i)| {
                let parents: Vec<f32> = edges.iter().enumerate().filter(|&(k, &(a, b))| b == i && !back[k] && a != i).map(|(_, &(a, _))| x_of[a]).collect();
                (if parents.is_empty() { pos as f32 * 1000.0 } else { parents.iter().sum::<f32>() / parents.len() as f32 }, i)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        *row = keyed.into_iter().map(|(_, i)| i).collect();
        let width: f32 = row.iter().map(|&i| size[i].0).sum::<f32>() + 40.0 * row.len().saturating_sub(1) as f32;
        let mut x = -width / 2.0;
        for &i in row.iter() {
            x_of[i] = x + size[i].0 / 2.0;
            x += size[i].0 + 40.0;
        }
    }
    let at: Vec<Rect> = (0..n).map(|i| r(x_of[i] - size[i].0 / 2.0, rank[i] as f32 * (row_h + gap_h), size[i].0, size[i].1)).collect();
    let mut blocks = Vec::new();
    for (i, nd) in g.nodes.iter().enumerate() {
        let a = at[i];
        let mut runs = vec![run(r(a.x + PAD, a.y + PAD, a.w - 2.0 * PAD, 16.0), badge(i), 9.0, true, Align::End, if fan_in[i] == most && most > 0 { Tone::Strong } else { Tone::Weak })];
        runs.push(run(r(a.x + PAD, a.y + PAD + 16.0, a.w - 2.0 * PAD, 20.0), nd.name.clone(), 12.5, true, Align::Middle, Tone::Strong));
        if !nd.note.is_empty() {
            runs.push(run(r(a.x + PAD, a.y + PAD + 36.0, a.w - 2.0 * PAD, 16.0), nd.note.clone(), 10.0, false, Align::Middle, Tone::Weak));
        }
        let what = if external(nd) { ", external" } else if leaf(i) { ", leaf" } else { "" };
        let note = if nd.note.is_empty() { String::new() } else { format!(", {}", nd.note) };
        let most_word = if fan_in[i] == most && most > 1 { ", the most depended on" } else { "" };
        blocks.push(Block { shape: Outline::Box, id: nd.id.clone(), source: Source::Element(nd.id.clone()), role: Role::Node, rect: a, runs, depth: if leaf(i) && !external(nd) { 2 } else { 0 }, dashed: external(nd), accent: false, name: format!("{}{note}, {} depend on it{most_word}{what}, rank {}", nd.name, fan_in[i], rank[i] + 1) });
    }
    // Ports: out-edges fan along the bottom, in-edges along the top, by the far end's x.
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut ins: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, &(a, b)) in edges.iter().enumerate().filter(|(_, e)| e.0 != e.1) {
        outs[a].push(k);
        ins[b].push(k);
    }
    for v in outs.iter_mut() {
        v.sort_by(|&p, &q| x_of[edges[p].1].total_cmp(&x_of[edges[q].1]));
    }
    for v in ins.iter_mut() {
        v.sort_by(|&p, &q| x_of[edges[p].0].total_cmp(&x_of[edges[q].0]));
    }
    let port = |list: &[usize], k: usize, a: &Rect| a.x + a.w / 2.0 + spread(list.iter().position(|&x| x == k).unwrap_or(0), list.len(), 18.0, a.w);
    let (left, rightmost) = (at.iter().map(|a| a.x).fold(f32::MAX, f32::min), at.iter().map(right).fold(f32::MIN, f32::max));
    // Each gap between rank rows hands out horizontal lanes in turn, so no two edges share one.
    let mut lanes = vec![0usize; ranks + 1];
    let mut lane = |gap: usize| {
        let y = gap as f32 * (row_h + gap_h) - gap_h + 14.0 + lanes[gap] as f32 * 9.0;
        lanes[gap] += 1;
        y
    };
    let (mut right_gutter, mut left_gutter, mut marked, mut skips) = (0usize, 0usize, false, 0usize);
    let mut wires = Vec::new();
    for (k, e) in g.edges.iter().enumerate() {
        let (a, b) = (e.from, e.to);
        if a == b {
            continue;
        }
        let s = pt(port(&outs[a], k, &at[a]), bottom(&at[a]));
        let t = pt(port(&ins[b], k, &at[b]), at[b].y);
        let down = lane(rank[a] + 1);
        let (points, cycle) = if back[k] {
            let up = lane(rank[b]);
            let x = left - 48.0 - left_gutter as f32 * 12.0;
            left_gutter += 1;
            (vec![s, pt(s.x, down), pt(x, down), pt(x, up), pt(t.x, up), t], !marked)
        } else if rank[b] == rank[a] + 1 {
            (vec![s, pt(s.x, down), pt(t.x, down), t], false)
        } else {
            // Skips a rank: down a gap free in every row it passes, nearest the straight line,
            // else the right gutter. Each skip takes its own offset within the gap.
            let passed: Vec<Vec<(f32, f32)>> = (rank[a] + 1..rank[b])
                .map(|row| {
                    let mut xs: Vec<(f32, f32)> = rows[row].iter().map(|&i| (at[i].x, right(&at[i]))).collect();
                    xs.sort_by(|p, q| p.0.total_cmp(&q.0));
                    let mut gaps = vec![(f32::MIN, xs.first().map_or(f32::MAX, |x| x.0))];
                    gaps.extend(xs.windows(2).map(|w| (w[0].1, w[1].0)));
                    gaps.push((xs.last().map_or(f32::MIN, |x| x.1), f32::MAX));
                    gaps
                })
                .collect();
            let free = |x: f32| passed.iter().all(|gaps| gaps.iter().any(|&(lo, hi)| x > lo + 10.0 && x < hi - 10.0));
            let want = (s.x + t.x) / 2.0;
            let shift = skips as f32 * 8.0;
            skips += 1;
            // Between two nodes: the gap's middle; beside a row: 30 points out from its end.
            let mut candidates: Vec<f32> = passed
                .iter()
                .flatten()
                .map(|g| match (g.0 > f32::MIN, g.1 < f32::MAX) {
                    (true, true) => (g.0 + g.1) / 2.0 + shift,
                    (false, _) => g.1 - 30.0 - shift,
                    (_, false) => g.0 + 30.0 + shift,
                })
                .collect();
            candidates.sort_by(|p, q| (p - want).abs().total_cmp(&(q - want).abs()));
            let x = candidates.into_iter().find(|&x| free(x)).unwrap_or_else(|| {
                right_gutter += 1;
                rightmost + 24.0 + (right_gutter - 1) as f32 * 12.0
            });
            let up = lane(rank[b]);
            (vec![s, pt(s.x, down), pt(x, down), pt(x, up), pt(t.x, up), t], false)
        };
        marked |= cycle;
        let (na, nb) = (&g.nodes[a].name, &g.nodes[b].name);
        let label = cycle.then(|| pill(pt(points[2].x, (points[2].y + points[3].y) / 2.0), "CYCLE", true, Tone::Strong));
        let mut w = wire(&e.id, points, label, format!("{na} depends on {nb}{}", if cycle { ", the marked cycle: against the rank order" } else if back[k] { ", against the rank order, another cycle" } else { "" }));
        w.dashed = back[k];
        w.accent = cycle;
        wires.push(w);
    }
    let mut legend = vec![(Swatch::Line, "depends on: the arrow points at the dependency".to_owned())];
    if marked {
        legend.push((Swatch::AccentLine, "CYCLE: the one dependency against the rank order, dashed".into()));
    }
    if g.nodes.iter().any(external) {
        legend.push((Swatch::DashedBox, "external or third-party".into()));
    }
    legend.push((Swatch::WeakBox, "leaf: depends on nothing; \"N in\": how many depend on it".into()));
    let mut f = finish(Notation::Dependency, title, blocks, wires, legend);
    let comp = components(n, &edges);
    let cycles = (0..n).filter(|&c| comp.iter().filter(|&&x| x == c).count() > 1).count() + edges.iter().filter(|&&(a, b)| a == b).count();
    budget(&mut f.notes, "packages", n, 9, "collapse a leaf cluster into one node with its count");
    budget(&mut f.notes, "dependencies", edges.len(), 14, "collapse a leaf cluster into one node with its count");
    budget(&mut f.notes, "rank layers", ranks, 4, "split the graph by subsystem");
    if cycles > 1 {
        f.notes.push(format!("{cycles} cycles; only the first is marked. Draw one diagram per cycle."));
    }
    if g.edges.iter().any(|e| e.from == e.to) {
        f.notes.push("a package that depends on itself is not drawn as an edge.".into());
    }
    if n > 0 && edges.iter().all(|&(a, b)| a != b) && cycles == 0 && (0..n).all(|i| fan_in[i] <= 1) {
        f.notes.push("no shared dependency and no cycle: this is a tree; draw a tree.".into());
    }
    f
}

// ---- Requirement traceability (#101) ----

/// A linked element of a trace: its stable ID and short name or citation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cited {
    /// Its stable ID, drawn as given.
    pub id: String,
    /// Its short name or citation; may be empty.
    pub text: String,
}

/// One requirement and what it is linked to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceRow {
    /// The requirement's stable ID, e.g. "REQ-2".
    pub id: String,
    /// The requirement in words.
    pub statement: String,
    /// What the requirement derives from: an ID and its citation.
    pub source: Cited,
    /// The design element that satisfies it; `None` is shown as "No linked element".
    pub design: Option<Cited>,
    /// The test or inspection that verifies it; `None` is shown as "No verification".
    pub test: Option<Cited>,
    /// The row the figure exists to show; at most one.
    pub focal: bool,
}

/// The host's trace: rows in source order. Every ID comes from the host; nothing is inferred.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    /// The figure's title.
    pub title: String,
    /// One per requirement, top to bottom.
    pub rows: Vec<TraceRow>,
}

const TRACE_COLS: [(&str, f32); 4] = [("SOURCE · DERIVES", 210.0), ("REQUIREMENT", 280.0), ("SATISFIED BY", 210.0), ("VERIFIED BY", 210.0)];

/// The trace as a fixed four-column table, one row per requirement: source, requirement,
/// satisfied by, verified by. A missing link is a dashed cell that says so in words, never an
/// invented one. The focal row's gap (or, without one, its requirement) is the accent.
/// Refused when two rows share an ID.
pub fn trace(t: &Trace) -> Result<Figure, String> {
    let mut seen = BTreeSet::new();
    for row in &t.rows {
        if row.id.is_empty() || !seen.insert(&row.id) {
            return Err(format!("requirement ID \"{}\" is empty or used twice", row.id));
        }
    }
    let xs: Vec<f32> = TRACE_COLS.iter().scan(0.0, |x, (_, w)| {
        let at = *x;
        *x += w + 12.0;
        Some(at)
    }).collect();
    let mut blocks = Vec::new();
    for ((head, w), x) in TRACE_COLS.iter().zip(&xs) {
        blocks.push(Block { shape: Outline::Box, id: format!("column-{}", head.split(' ').next().unwrap_or(head).to_lowercase()), source: Source::ViewOnly, role: Role::Band, rect: r(*x, 0.0, *w, 28.0), runs: vec![run(r(x + PAD, 0.0, w - 2.0 * PAD, 28.0), *head, 9.0, true, Align::Start, Tone::Strong)], depth: 1, dashed: false, accent: false, name: format!("Column {}", head.to_lowercase()) });
    }
    let chars = |w: f32| ((w - 2.0 * PAD) / (10.0 * 0.56)) as usize;
    let mut y = 40.0;
    let focal_rows = t.rows.iter().filter(|r| r.focal).count();
    let mut first_focal = true;
    for row in &t.rows {
        let gap_cell = if row.design.is_none() { Some(2) } else if row.test.is_none() { Some(3) } else { None };
        let focal = row.focal && first_focal;
        first_focal &= !row.focal;
        let cells: [(String, Vec<String>, bool, &str); 4] = [
            (row.source.id.clone(), wrap(&row.source.text, chars(TRACE_COLS[0].1)), false, "derives"),
            (row.id.clone(), wrap(&row.statement, chars(TRACE_COLS[1].1)), false, "requirement"),
            row.design.as_ref().map_or(("No linked element".into(), Vec::new(), true, "satisfies"), |d| (d.id.clone(), wrap(&d.text, chars(TRACE_COLS[2].1)), false, "satisfies")),
            row.test.as_ref().map_or(("No verification".into(), Vec::new(), true, "verifies"), |d| (d.id.clone(), wrap(&d.text, chars(TRACE_COLS[3].1)), false, "verifies")),
        ];
        let h = cells.iter().map(|c| c.1.len()).max().unwrap_or(0) as f32 * 15.0 + 20.0 + 2.0 * 10.0;
        for (i, (id, lines, missing, rel)) in cells.iter().enumerate() {
            let (x, w) = (xs[i], TRACE_COLS[i].1);
            let mut runs = vec![run(r(x + PAD, y + 10.0, w - 2.0 * PAD, 20.0), id.clone(), 11.0, true, Align::Start, if *missing { Tone::Warn } else { Tone::Strong })];
            for (j, l) in lines.iter().enumerate() {
                runs.push(run(r(x + PAD, y + 30.0 + j as f32 * 15.0, w - 2.0 * PAD, 15.0), l.clone(), 10.0, false, Align::Start, Tone::Weak));
            }
            let accent = focal && gap_cell.map_or(i == 1, |g| g == i);
            let says = match (i, missing) {
                (0, _) => format!("{} derives from {id}: {}", row.id, lines.join(" ")),
                (1, _) => format!("{id}: {}", lines.join(" ")),
                (_, true) => format!("{} has {}", row.id, id.to_lowercase()),
                _ => format!("{id} {rel} {}: {}", row.id, lines.join(" ")),
            };
            blocks.push(Block { shape: Outline::Box, id: format!("{}:{}", row.id, ["source", "requirement", "design", "verification"][i]), source: Source::ViewOnly, role: Role::Node, rect: r(x, y, w, h), runs, depth: 0, dashed: *missing, accent, name: format!("{says}{}", if accent { ", focal" } else { "" }) });
        }
        y += h + 12.0;
    }
    let mut legend = vec![(Swatch::Box, "a linked element: its ID, then its name or citation; the column says the relationship".to_owned())];
    if t.rows.iter().any(|r| r.design.is_none() || r.test.is_none()) {
        legend.push((Swatch::DashedBox, "a missing link, said in words; never filled in".into()));
    }
    if t.rows.iter().any(|r| r.focal) {
        legend.push((Swatch::AccentBox, "the gap or requirement that matters".into()));
    }
    let mut f = finish(Notation::Trace, &t.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "requirements", t.rows.len(), 6, "split it into an overview and a detail, or use a table");
    if focal_rows > 1 {
        f.notes.push(format!("{focal_rows} focal rows; only the first is in the accent."));
    }
    Ok(f)
}

// ---- Security matrix (#103) ----

/// A permission level: the cell's look, always with its own words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// Full access or admin.
    Full,
    /// Read and write.
    ReadWrite,
    /// Read only, or sign-in only.
    Read,
    /// No access.
    #[default]
    None,
}

/// One given permission of a [`Matrix`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Index into [`Matrix::components`].
    pub row: usize,
    /// Index into [`Matrix::roles`].
    pub col: usize,
    /// What the cell says: "Admin", "R/W", "SELECT"…
    pub value: String,
    /// How strongly it is filled.
    pub level: Level,
    /// A second line, used by the focal cell.
    pub sub: String,
    /// The cell that matters; only the first is in the accent.
    pub focal: bool,
}

/// Components (rows) by roles (columns); a cell not given is `none_label` at [`Level::None`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matrix {
    /// The figure's title.
    pub title: String,
    /// (name, code): "Data engineers", "DL-DataEngineers".
    pub roles: Vec<(String, String)>,
    /// (name, hint): "Object store · raw", "S3 API".
    pub components: Vec<(String, String)>,
    /// In any order, each pair at most once.
    pub cells: Vec<Cell>,
    /// What a pair without a cell says; empty for "No access".
    pub none_label: String,
}

/// The matrix as a grid: role banners across the top, component labels down the left, one cell
/// per pair saying its permission; full access filled strongest, read and write plain, read
/// only lighter, no access dashed. One focal cell may carry the accent and a second line.
/// Refused when a cell is outside the grid or given twice.
pub fn matrix(mx: &Matrix) -> Result<Figure, String> {
    let mut given: BTreeMap<(usize, usize), &Cell> = BTreeMap::new();
    for c in &mx.cells {
        if c.row >= mx.components.len() || c.col >= mx.roles.len() {
            return Err(format!("cell ({}, {}) is outside the {}×{} grid", c.row, c.col, mx.components.len(), mx.roles.len()));
        }
        if given.insert((c.row, c.col), c).is_some() {
            return Err(format!("cell ({}, {}) is given twice", c.row, c.col));
        }
    }
    let comp_w = mx.components.iter().map(|(n, h)| text_w(n, 11.0, true) + if h.is_empty() { 0.0 } else { text_w(h, 9.0, false) + 16.0 }).fold(180.0, f32::max) + 2.0 * PAD;
    let role_w = mx.roles.iter().map(|(n, c)| text_w(n, 11.0, true).max(text_w(c, 9.0, false))).chain(mx.cells.iter().map(|c| text_w(&c.value, 10.0, true).max(text_w(&c.sub, 8.5, false)))).fold(124.0, f32::max) + 2.0 * PAD;
    let col_x = |j: usize| comp_w + 12.0 + j as f32 * (role_w + 12.0);
    let (head_h, row_h, stride) = (52.0, 36.0, 40.0);
    let mut blocks = vec![Block { shape: Outline::Box, id: "corner".into(), source: Source::ViewOnly, role: Role::Band, rect: r(0.0, 0.0, comp_w, head_h), runs: vec![run(r(PAD, 8.0, comp_w - 2.0 * PAD, 18.0), "Component", 11.0, true, Align::Middle, Tone::Strong), run(r(PAD, 26.0, comp_w - 2.0 * PAD, 16.0), "by role", 9.0, false, Align::Middle, Tone::Weak)], depth: 1, dashed: false, accent: false, name: "Components by role".into() }];
    for (j, (name, code)) in mx.roles.iter().enumerate() {
        let x = col_x(j);
        blocks.push(Block { shape: Outline::Box, id: format!("role-{j}"), source: Source::ViewOnly, role: Role::Band, rect: r(x, 0.0, role_w, head_h), runs: vec![run(r(x + PAD, 8.0, role_w - 2.0 * PAD, 18.0), name.clone(), 11.0, true, Align::Middle, Tone::Strong), run(r(x + PAD, 26.0, role_w - 2.0 * PAD, 16.0), code.clone(), 9.0, false, Align::Middle, Tone::Weak)], depth: 1, dashed: false, accent: false, name: format!("Role {name}, {code}") });
    }
    let focal = mx.cells.iter().find(|c| c.focal).map(|c| (c.row, c.col));
    let none = if mx.none_label.is_empty() { "No access" } else { &mx.none_label };
    for (i, (name, hint)) in mx.components.iter().enumerate() {
        let y = head_h + 12.0 + i as f32 * stride;
        let mut runs = vec![run(r(PAD, y, comp_w - 2.0 * PAD, row_h), name.clone(), 11.0, true, Align::Start, Tone::Strong)];
        if !hint.is_empty() {
            runs.push(run(r(PAD, y, comp_w - 2.0 * PAD, row_h), hint.clone(), 9.0, false, Align::End, Tone::Weak));
        }
        blocks.push(Block { shape: Outline::Box, id: format!("component-{i}"), source: Source::ViewOnly, role: Role::Band, rect: r(0.0, y, comp_w, row_h), runs, depth: 0, dashed: false, accent: false, name: format!("Component {name}{}", if hint.is_empty() { String::new() } else { format!(", {hint}") }) });
        for (j, (role, _)) in mx.roles.iter().enumerate() {
            let x = col_x(j);
            let cell = given.get(&(i, j));
            let (value, level, sub) = cell.map_or((none.to_owned(), Level::None, String::new()), |c| (c.value.clone(), c.level, c.sub.clone()));
            let is_focal = focal == Some((i, j));
            let mut runs = Vec::new();
            if is_focal && !sub.is_empty() {
                runs.push(run(r(x + 6.0, y + 2.0, role_w - 12.0, 18.0), value.clone(), 10.0, true, Align::Middle, Tone::Strong));
                runs.push(run(r(x + 6.0, y + 18.0, role_w - 12.0, 16.0), sub.clone(), 8.5, false, Align::Middle, Tone::Strong));
            } else {
                runs.push(run(r(x + 6.0, y, role_w - 12.0, row_h), value.clone(), 10.0, level != Level::None, Align::Middle, if level == Level::None { Tone::Weak } else { Tone::Strong }));
            }
            let depth = match level {
                Level::Full => 1,
                Level::ReadWrite => 0,
                Level::Read | Level::None => 2,
            };
            let lvl = match level {
                Level::Full => "full access",
                Level::ReadWrite => "read and write",
                Level::Read => "read only",
                Level::None => "no access",
            };
            blocks.push(Block { shape: Outline::Box, id: format!("cell-{i}-{j}"), source: Source::ViewOnly, role: Role::Node, rect: r(x, y, role_w, row_h), runs, depth, dashed: level == Level::None && !is_focal, accent: is_focal, name: format!("{role} on {name}: {value}{}, {lvl}{}", if sub.is_empty() { String::new() } else { format!(", {sub}") }, if is_focal { ", focal" } else { "" }) });
        }
    }
    let used = |l: Level| mx.cells.iter().any(|c| c.level == l) || (l == Level::None && mx.cells.len() < mx.roles.len() * mx.components.len());
    let mut legend = Vec::new();
    for (l, s, w) in [(Level::Full, Swatch::StrongBox, "full access or admin"), (Level::ReadWrite, Swatch::Box, "read and write"), (Level::Read, Swatch::WeakBox, "read only, or sign-in only"), (Level::None, Swatch::DashedBox, "no access")] {
        if used(l) {
            legend.push((s, format!("{w}; the cell says the permission in words")));
        }
    }
    if focal.is_some() {
        legend.push((Swatch::AccentBox, "the access rule that matters".into()));
    }
    let mut f = finish(Notation::Matrix, &mx.title, blocks, Vec::new(), legend);
    budget(&mut f.notes, "roles", mx.roles.len(), 6, "split the roles into two matrices");
    budget(&mut f.notes, "components", mx.components.len(), 14, "split the platform into areas");
    let focals = mx.cells.iter().filter(|c| c.focal).count();
    if focals > 1 {
        f.notes.push(format!("{focals} focal cells; only the first is in the accent."));
    }
    Ok(f)
}

// ---- Data platform integration (#102) ----

/// One placed box of an integration or SBGN figure.
fn place(c: &Component, at: Rect) -> Vec<Block> {
    node_blocks(c, at, "", false)
}

/// Orthogonal route from `a` to `b`: sideways through `lane` (an x between them) when they do
/// not overlap across, else straight up or down through the middle of their overlap, ports
/// shifted by `oa` and `ob` along the side they leave and enter.
fn ortho(a: &Rect, b: &Rect, lane: f32, oa: f32, ob: f32) -> Vec<Point> {
    let (ay, by) = (a.y + a.h / 2.0 + oa, b.y + b.h / 2.0 + ob);
    if right(a) <= b.x {
        return vec![pt(right(a), ay), pt(lane, ay), pt(lane, by), pt(b.x, by)];
    }
    if right(b) <= a.x {
        return vec![pt(a.x, ay), pt(lane, ay), pt(lane, by), pt(right(b), by)];
    }
    let x = (a.x.max(b.x) + right(a).min(right(b))) / 2.0;
    if bottom(a) <= b.y { vec![pt(x + oa, bottom(a)), pt(x + oa, b.y)] } else { vec![pt(x + oa, a.y), pt(x + oa, bottom(b))] }
}

/// `l` as a data platform: sources in a column on the left, the platform's components in its
/// zone (a child scope is a row of nodes; a component directly in the platform is a full-width
/// bar), consumers on the right, unscoped components as cross-cutting bars underneath. Scopes
/// are found by kind: "sources", "platform", "consumers". Each wire carries its protocol.
pub(crate) fn integration(l: &Landscape) -> Figure {
    let kind = |k: &str| l.scopes.iter().find(|s| s.kind == k);
    let in_scope = |s: Option<&Scope>| -> Vec<&Component> { s.map_or(Vec::new(), |s| l.components.iter().filter(|c| c.scope.as_deref() == Some(s.id.as_str())).collect()) };
    let (sources, consumers) = (in_scope(kind("sources")), in_scope(kind("consumers")));
    let platform = kind("platform");
    // The platform's rows, in the order their first component appears.
    let mut rows: Vec<(usize, Vec<&Component>, bool)> = Vec::new();
    if let Some(p) = platform {
        for (i, c) in l.components.iter().enumerate() {
            if c.scope.as_deref() == Some(p.id.as_str()) {
                rows.push((i, vec![c], true));
            }
        }
        for s in l.scopes.iter().filter(|s| s.parent.as_deref() == Some(p.id.as_str())) {
            let cs: Vec<&Component> = l.components.iter().filter(|c| c.scope.as_deref() == Some(s.id.as_str())).collect();
            if let Some(i) = l.components.iter().position(|c| c.scope.as_deref() == Some(s.id.as_str())) {
                rows.push((i, cs, false));
            }
        }
    }
    rows.sort_by_key(|r| r.0);
    let sz = |c: &Component| node_size(c, "");
    let labels = |pick: &dyn Fn(&Link) -> bool| l.links.iter().filter(|k| pick(k)).map(|k| label_w(&k.label)).fold(0.0, f32::max);
    let is = |list: &[&Component], id: &str| list.iter().any(|c| c.id == id);
    let left_w = sources.iter().map(|c| sz(c).0).fold(160.0, f32::max);
    let right_w = consumers.iter().map(|c| sz(c).0).fold(160.0, f32::max);
    // A link to or from a cross-cutting bar has no lane in a gap (`bar_wires` draws it).
    let boxed = |k: &Link| [&k.from, &k.to].iter().all(|id| l.component(id).is_some_and(|c| c.scope.is_some()));
    let targets_in = l.links.iter().filter(|k| boxed(k) && is(&sources, &k.from)).map(|k| k.to.as_str()).collect::<BTreeSet<_>>().len();
    let targets_out = l.links.iter().filter(|k| boxed(k) && is(&consumers, &k.to)).map(|k| k.to.as_str()).collect::<BTreeSet<_>>().len();
    let gap_l = labels(&|k| is(&sources, &k.from)) + 40.0 + targets_in as f32 * 12.0;
    let gap_r = labels(&|k| is(&consumers, &k.to)) + 40.0 + targets_out as f32 * 12.0;
    let inner_gap = labels(&|k| !is(&sources, &k.from) && !is(&consumers, &k.to)) + 32.0;
    let row_w = |cs: &[&Component]| cs.iter().map(|c| sz(c).0).sum::<f32>() + inner_gap.max(48.0) * cs.len().saturating_sub(1) as f32;
    let inner = rows.iter().filter(|r| !r.2).map(|r| row_w(&r.1)).fold(480.0, f32::max);
    let zone_x = left_w + gap_l;
    let zone = |h: f32| r(zone_x, 0.0, inner + 2.0 * SCOPE_PAD, h);
    let mut at: BTreeMap<String, Rect> = BTreeMap::new();
    let mut y = SCOPE_TOP + 8.0;
    for (_, cs, bar) in &rows {
        if *bar {
            let h = sz(cs[0]).1;
            at.insert(cs[0].id.clone(), r(zone_x + SCOPE_PAD, y, inner, h));
            y += h + 48.0;
        } else {
            let h = cs.iter().map(|c| sz(c).1).fold(0.0, f32::max);
            let spare = (inner - row_w(cs)) / (cs.len() + 1) as f32;
            let mut x = zone_x + SCOPE_PAD + spare;
            for c in cs {
                let (w, ch) = sz(c);
                at.insert(c.id.clone(), r(x, y + (h - ch) / 2.0, w, ch));
                x += w + inner_gap.max(48.0) + spare;
            }
            y += h + 48.0;
        }
    }
    let column = |cs: &[&Component]| cs.iter().map(|c| sz(c).1 + 24.0).sum::<f32>() - 24.0;
    let zone_h = (y - 48.0 + SCOPE_PAD).max(column(&sources).max(column(&consumers)) + SCOPE_TOP + 2.0 * SCOPE_PAD);
    let z = zone(zone_h);
    for (cs, x, w) in [(&sources, 0.0, left_w), (&consumers, right(&z) + gap_r, right_w)] {
        let mut y = (zone_h - column(cs)) / 2.0;
        for c in cs.iter() {
            let (_, h) = sz(c);
            at.insert(c.id.clone(), r(x, y, w, h));
            y += h + 24.0;
        }
    }
    let mut blocks = Vec::new();
    if let Some(p) = platform {
        blocks.push(scope_block(p, z, 1, false));
    }
    for c in l.components.iter() {
        if let Some(a) = at.get(&c.id) {
            blocks.extend(place(c, *a));
        }
    }
    let total = r(0.0, 0.0, right(&z) + gap_r + right_w, 0.0);
    let first_bar = blocks.len();
    bars(l, total.x, total.w, zone_h + 16.0, &mut blocks);
    // Ports: links entering or leaving the same side of a box fan out 12 points apart.
    let side = |k: &Link, from: bool| -> (String, u8) {
        let (me, other) = if from { (&k.from, &k.to) } else { (&k.to, &k.from) };
        let (a, b) = (at[me], at[other]);
        let s = if right(&a) <= b.x { 0 } else if right(&b) <= a.x { 1 } else if bottom(&a) <= b.y { 2 } else { 3 };
        (me.clone(), s)
    };
    let drawn: Vec<&Link> = l.links.iter().filter(|k| at.contains_key(&k.from) && at.contains_key(&k.to)).collect();
    let mut sides: BTreeMap<(String, u8), Vec<(f32, usize)>> = BTreeMap::new();
    for (i, k) in drawn.iter().enumerate() {
        for from in [true, false] {
            let other = if from { &k.to } else { &k.from };
            let o = at[other];
            sides.entry(side(k, from)).or_default().push((o.y + o.x / 1000.0, i));
        }
    }
    for v in sides.values_mut() {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let off = |k: &Link, i: usize, from: bool| {
        let key = side(k, from);
        let v = &sides[&key];
        let room = if key.1 < 2 { at[&key.0].h } else { at[&key.0].w };
        // Twenty points apart: two labelled wires leaving one side keep their pills clear.
        spread(v.iter().position(|x| x.1 == i).unwrap_or(0), v.len(), 20.0, room)
    };
    // One lane per target in the gap on each side, nearest the target last.
    let lanes_for = |pick: &dyn Fn(&Link) -> bool| l.links.iter().filter(|k| boxed(k) && pick(k)).map(|k| k.to.clone()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    let into = lanes_for(&|k| is(&sources, &k.from));
    let out = lanes_for(&|k| is(&consumers, &k.to));
    let mut wires = Vec::new();
    for (i, k) in drawn.iter().enumerate() {
        let (a, b) = (at[&k.from], at[&k.to]);
        let lane = if is(&sources, &k.from) {
            left_w + labels(&|k| is(&sources, &k.from)) + 24.0 + into.iter().position(|t| *t == k.to).unwrap_or(0) as f32 * 12.0
        } else if is(&consumers, &k.to) {
            right(&z) + 16.0 + out.iter().position(|t| *t == k.to).unwrap_or(0) as f32 * 12.0
        } else {
            (right(&a).min(right(&b)) + a.x.max(b.x)) / 2.0
        };
        let points = ortho(&a, &b, lane, off(k, i, true), off(k, i, false));
        // The label sits on the run that is the link's own: beside its source on the left,
        // beside its consumer on the right, mid-way inside the platform.
        let label = (!k.label.is_empty()).then(|| {
            let (p, q) = if is(&consumers, &k.to) { (points[points.len() - 2], points[points.len() - 1]) } else if is(&sources, &k.from) { (points[0], points[1]) } else { (points[0], points[points.len() - 1]) };
            let c = pt((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
            let c = if is(&consumers, &k.to) { pt(right(&z) + 16.0 + out.len() as f32 * 12.0 + (b.x - right(&z) - 16.0 - out.len() as f32 * 12.0) / 2.0, q.y) } else { c };
            pill(c, &k.label, k.focal, Tone::Strong)
        });
        let manner = if k.dashed { ", federated or optional" } else { "" };
        let mut w = wire(&k.id, points, label, format!("{} to {}{}{manner}", l.name(&k.from), l.name(&k.to), if k.label.is_empty() { String::new() } else { format!(" over {}", k.label) }));
        w.dashed = k.dashed;
        w.accent = k.focal;
        wires.push(w);
    }
    // Links to or from a cross-cutting bar, routed as in the architecture notations (ADR-023).
    let cols = [(0.0, left_w), (zone_x + SCOPE_PAD, zone_x + SCOPE_PAD + inner), (right(&z) + gap_r, right(&z) + gap_r + right_w)];
    let col = |id: &str| if is(&sources, id) { 0 } else if is(&consumers, id) { 2 } else { 1 };
    let g = Grid { at: at.iter().map(|(id, a)| (id.clone(), Placed { rect: *a, col: col(id) })).collect(), cols: cols.to_vec(), frames: Vec::new(), bottom: zone_h };
    let bar_at: Vec<(&str, Rect)> = blocks[first_bar..].iter().map(|b| (b.id.as_str(), b.rect)).collect();
    let links: Vec<(&Link, String)> = l.links.iter().map(|k| (k, k.label.clone())).collect();
    let mut notes = Vec::new();
    let more = bar_wires(&links, &g, &bar_at, &wires, &blocks, &|id| l.name(id), &mut notes);
    wires.extend(more);
    let mut legend = vec![(Swatch::Line, "integration: the wire says its protocol".to_owned())];
    if l.links.iter().any(|k| k.dashed) {
        legend.push((Swatch::Dashed, "federated, triggered or optional".into()));
    }
    if l.components.iter().any(|c| c.focal) {
        legend.push((Swatch::AccentBox, "focal component".into()));
    }
    legend.push((Swatch::Box, "the data platform".into()));
    if l.components.iter().any(|c| c.scope.is_none()) {
        legend.push((Swatch::Box, "full-width bar underneath: a cross-cutting concern".into()));
    }
    Figure { notes, ..finish(Notation::Integration, &l.title, blocks, wires, legend) }
}

// ---- SBGN process description (#104) ----

const SPECIES: [&str; 2] = ["macromolecule", "simple chemical"];

/// `l` as an SBGN process description: species (components of kind "macromolecule" or "simple
/// chemical"), processes (kind "process", small squares) and sources or sinks (kind
/// "source-sink"), inside their compartment (a scope). Arcs are links of kind "consumption",
/// "production", "reversible" (two-headed) or "modulation" (an open circle). Laid out left to
/// right by flow, each target with a lane of its own. Refused unless every arc joins a species
/// to a process.
pub(crate) fn sbgn(l: &Landscape) -> Result<Figure, String> {
    let kind_of = |id: &str| l.component(id).map(|c| c.kind.as_str()).unwrap_or("");
    let species = |id: &str| SPECIES.contains(&kind_of(id)) || kind_of(id) == "source-sink";
    for k in &l.links {
        if !["consumption", "production", "reversible", "modulation"].contains(&k.kind.as_str()) {
            return Err(format!("{}'s role \"{}\" is not consumption, production, reversible or modulation", k.id, k.kind));
        }
        if species(&k.from) == species(&k.to) {
            return Err(format!("{} joins {} and {}: an arc joins a species and a process; put a process between them", k.id, l.name(&k.from), l.name(&k.to)));
        }
        if k.kind == "modulation" && !species(&k.from) {
            return Err(format!("{}: a modulation runs from a species to a process", k.id));
        }
    }
    let n = l.components.len();
    let index = |id: &str| l.components.iter().position(|c| c.id == id);
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        for k in &l.links {
            if let (Some(a), Some(b)) = (index(&k.from), index(&k.to))
                && rank[b] <= rank[a]
                && rank[a] + 1 < n
            {
                rank[b] = rank[a] + 1;
            }
        }
    }
    // A modulator sits just left of the process it modulates.
    for (i, c) in l.components.iter().enumerate() {
        if l.links.iter().any(|k| k.to == c.id) {
            continue;
        }
        if let Some(min) = l.links.iter().filter(|k| k.from == c.id).filter_map(|k| index(&k.to)).map(|j| rank[j]).min() {
            rank[i] = min.saturating_sub(1);
        }
    }
    let size = |c: &Component| match c.kind.as_str() {
        "process" => (32.0, 32.0),
        "source-sink" => (28.0, 28.0),
        _ => {
            let (w, h) = node_size(c, "");
            (w.max(144.0), h)
        }
    };
    let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
    let targets = |c: usize| l.links.iter().filter(|k| index(&k.from).is_some_and(|a| rank[a] == c)).map(|k| k.to.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    let mut col_x = Vec::new();
    let mut x = SCOPE_PAD;
    for c in 0..ranks {
        col_x.push(x);
        let w = (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).0).fold(0.0, f32::max);
        x += w + 40.0 + targets(c).len() as f32 * 10.0;
    }
    let heights: Vec<f32> = (0..ranks).map(|c| (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).1 + 28.0).sum::<f32>() - 28.0).collect();
    let tallest = heights.iter().copied().fold(0.0, f32::max);
    let mut at = vec![Rect::default(); n];
    for c in 0..ranks {
        let w = (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).0).fold(0.0, f32::max);
        let mut y = SCOPE_TOP + 16.0 + (tallest - heights[c]) / 2.0;
        for i in (0..n).filter(|&i| rank[i] == c) {
            let (cw, ch) = size(&l.components[i]);
            at[i] = r(col_x[c] + (w - cw) / 2.0, y, cw, ch);
            y += ch + 28.0;
        }
    }
    let mut blocks = Vec::new();
    let all = at.iter().skip(1).fold(at.first().copied().unwrap_or_default(), |a, b| crate::architecture::union(a, *b));
    let frame = r(0.0, 0.0, right(&all) + SCOPE_PAD, bottom(&all) + SCOPE_PAD);
    for s in &l.scopes {
        blocks.push(scope_block(s, frame, 1, false));
    }
    for (i, c) in l.components.iter().enumerate() {
        let a = at[i];
        match c.kind.as_str() {
            "process" => blocks.push(Block { shape: Outline::Box, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: a, runs: vec![run(a, c.tag.clone(), 8.0, true, Align::Middle, Tone::Strong)], depth: 1, dashed: false, accent: c.focal, name: format!("Process {}{}{}", c.name, if c.tag.is_empty() { String::new() } else { format!(" ({})", c.tag) }, if c.focal { ", focal" } else { "" }) }),
            "source-sink" => blocks.push(Block { shape: Outline::Box, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: a, runs: vec![run(a, "∅", 11.0, false, Align::Middle, Tone::Weak)], depth: 2, dashed: true, accent: false, name: format!("Source or sink {}", c.name) }),
            _ => {
                let mut b = place(c, a);
                if let Some(first) = b.first_mut() {
                    first.name = format!("{}, {}", c.kind, first.name);
                }
                blocks.extend(b);
            }
        }
    }
    // Ports fan along the side an arc leaves or enters; each target owns a lane in its gap.
    let mut outs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut ins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, link) in l.links.iter().enumerate() {
        if let (Some(a), Some(b)) = (index(&link.from), index(&link.to)) {
            outs.entry(a).or_default().push(k);
            ins.entry(b).or_default().push(k);
        }
    }
    let ends = |l2: &[Link], v: &mut Vec<usize>, far: &dyn Fn(&Link) -> usize| v.sort_by(|&p, &q| at[far(&l2[p])].y.total_cmp(&at[far(&l2[q])].y));
    for v in outs.values_mut() {
        ends(&l.links, v, &|k| index(&k.to).unwrap_or(0));
    }
    for v in ins.values_mut() {
        ends(&l.links, v, &|k| index(&k.from).unwrap_or(0));
    }
    let mut wires = Vec::new();
    let mut over = 0usize;
    for (k, link) in l.links.iter().enumerate() {
        let (Some(a), Some(b)) = (index(&link.from), index(&link.to)) else { continue };
        let oa = spread(outs[&a].iter().position(|&x| x == k).unwrap_or(0), outs[&a].len(), 12.0, at[a].h);
        let ob = spread(ins[&b].iter().position(|&x| x == k).unwrap_or(0), ins[&b].len(), 12.0, at[b].h);
        let points = if rank[b] > rank[a] {
            let col_right = (0..n).filter(|&i| rank[i] == rank[a]).map(|i| right(&at[i])).fold(0.0, f32::max);
            let lane = col_right + 20.0 + targets(rank[a]).iter().position(|t| *t == link.to).unwrap_or(0) as f32 * 10.0;
            ortho(&at[a], &at[b], lane, oa, ob)
        } else {
            // Against the flow: over the top of the map.
            let y = SCOPE_TOP + 4.0 - over as f32 * 8.0;
            over += 1;
            let (s, t) = (pt(at[a].x + at[a].w / 2.0 + oa, at[a].y), pt(at[b].x + at[b].w / 2.0 + ob, at[b].y));
            vec![s, pt(s.x, y), pt(t.x, y), t]
        };
        let head = match link.kind.as_str() {
            "reversible" => Head::Both,
            "modulation" => Head::Circle,
            _ => Head::Arrow,
        };
        let mut w = wire(&link.id, points, None, format!("{}: {} to {}{}", link.kind, l.name(&link.from), l.name(&link.to), if link.focal { ", focal" } else { "" }));
        w.head = head;
        w.accent = link.focal;
        wires.push(w);
    }
    let has = |kind: &str| l.links.iter().any(|k| k.kind == kind);
    let mut legend = Vec::new();
    if has("consumption") || has("production") {
        legend.push((Swatch::Line, "consumption (species to process) or production (process to species): filled arrow".to_owned()));
    }
    if has("reversible") {
        legend.push((Swatch::Line, "reversible: arrowheads at both ends".into()));
    }
    if has("modulation") {
        legend.push((Swatch::CircleLine, "modulation: open circle at the process".into()));
    }
    legend.push((Swatch::StrongBox, "small square: a process (its reaction id inside); rounded box: a species".into()));
    if !l.scopes.is_empty() {
        legend.push((Swatch::Box, "compartment".into()));
    }
    if l.components.iter().any(|c| c.focal) || l.links.iter().any(|k| k.focal) {
        legend.push((Swatch::AccentBox, "what the map exists to show".into()));
    }
    Ok(finish(Notation::Sbgn, &l.title, blocks, wires, legend))
}

// ---- Stock and flow diagram (system dynamics) ----

/// The component kinds a stock and flow diagram draws.
pub(crate) const STOCK_FLOW_KINDS: [&str; 4] = ["stock", "flow", "cloud", "auxiliary"];
const VALVE: f32 = 28.0;

/// `l` as a stock and flow diagram: stocks (kind "stock", boxes: amounts that accumulate),
/// flows (kind "flow", small valves, the name under them: rates), clouds (kind "cloud", sources
/// or sinks outside the model) and auxiliaries (kind "auxiliary", ellipses: computed values).
/// Links of kind "flow" carry material between a valve and a stock or cloud; links of kind
/// "influence" (dashed) carry information into a flow or an auxiliary. Laid out left to right
/// by material flow only; an influence against it runs over the top, and a component with no
/// material flow sits one column left of what it influences. Scopes (sectors) frame the map.
pub(crate) fn stock_flow(l: &Landscape) -> Result<Figure, String> {
    let kind_of = |id: &str| l.component(id).map(|c| c.kind.as_str()).unwrap_or("");
    for c in &l.components {
        if !STOCK_FLOW_KINDS.contains(&c.kind.as_str()) {
            return Err(format!("{}'s kind \"{}\" is not stock, flow, cloud or auxiliary", c.name, c.kind));
        }
    }
    for k in &l.links {
        let (a, b) = (kind_of(&k.from), kind_of(&k.to));
        match k.kind.as_str() {
            "flow" => {
                let level = |x: &str| x == "stock" || x == "cloud";
                if !((level(a) && b == "flow") || (a == "flow" && level(b))) {
                    return Err(format!("{} joins {} and {}: a material flow joins a stock or cloud and a flow; put a flow between them", k.id, l.name(&k.from), l.name(&k.to)));
                }
            }
            "influence" => {
                if a == "cloud" || !(b == "flow" || b == "auxiliary") {
                    return Err(format!("{} runs from {} to {}: an influence runs from a stock, flow or auxiliary to a flow or auxiliary", k.id, l.name(&k.from), l.name(&k.to)));
                }
            }
            other => return Err(format!("{}'s kind \"{other}\" is not flow or influence", k.id)),
        }
    }
    let n = l.components.len();
    let index = |id: &str| l.components.iter().position(|c| c.id == id);
    let material = |k: &&Link| k.kind == "flow";
    // Ranked by material flow only: influences do not move a stock. Material that returns (rework)
    // closes a cycle; the link that closes it does not rank.
    let flows: Vec<(usize, usize)> = l.links.iter().filter(material).filter_map(|k| Some((index(&k.from)?, index(&k.to)?))).collect();
    let returns = crate::kit::rank(n, &flows).1;
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        for (&(a, b), back) in flows.iter().zip(&returns) {
            if !back
                && rank[b] <= rank[a]
                && rank[a] + 1 < n
            {
                rank[b] = rank[a] + 1;
            }
        }
    }
    // A component with no material flow sits just left of what it influences.
    let free: Vec<usize> = (0..n).filter(|&i| !l.links.iter().filter(material).any(|k| k.from == l.components[i].id || k.to == l.components[i].id)).collect();
    for _ in 0..free.len() {
        for &i in &free {
            if let Some(min) = l.links.iter().filter(|k| k.from == l.components[i].id).filter_map(|k| index(&k.to)).map(|j| rank[j]).min() {
                rank[i] = min.saturating_sub(1);
            } else if let Some(max) = l.links.iter().filter(|k| k.to == l.components[i].id).filter_map(|k| index(&k.from)).map(|j| rank[j]).max() {
                // One that influences nothing sits just right of what sets it.
                rank[i] = max + 1;
            }
        }
    }
    let lines = |c: &Component| wrap(&c.name, 22);
    // The slot a component takes in its column: a valve's includes its name underneath.
    let size = |c: &Component| match c.kind.as_str() {
        "flow" => (VALVE.max(text_w(&c.name, 9.0, false) + 4.0).ceil(), VALVE + 4.0 + LABEL_H),
        "cloud" => (VALVE, VALVE),
        "auxiliary" => crate::kit::around(&Outline::Ellipse, (lines(c).iter().map(|s| text_w(s, 10.0, false)).fold(0.0, f32::max), lines(c).len() as f32 * 13.0), (72.0, 36.0)),
        _ => {
            let (w, h) = node_size(c, "");
            (w.max(120.0), h)
        }
    };
    let ranks = rank.iter().copied().max().map_or(0, |x| x + 1);
    let targets = |c: usize| l.links.iter().filter(|k| index(&k.from).is_some_and(|a| rank[a] == c)).map(|k| k.to.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    let mut col_x = Vec::new();
    let mut x = SCOPE_PAD;
    for c in 0..ranks {
        col_x.push(x);
        let w = (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).0).fold(0.0, f32::max);
        x += w + 40.0 + targets(c).len() as f32 * 10.0;
    }
    let heights: Vec<f32> = (0..ranks).map(|c| (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).1 + 28.0).sum::<f32>() - 28.0).collect();
    let tallest = heights.iter().copied().fold(0.0, f32::max);
    let mut slot = vec![Rect::default(); n];
    for c in 0..ranks {
        let w = (0..n).filter(|&i| rank[i] == c).map(|i| size(&l.components[i]).0).fold(0.0, f32::max);
        let mut y = SCOPE_TOP + 16.0 + (tallest - heights[c]) / 2.0;
        for i in (0..n).filter(|&i| rank[i] == c) {
            let (cw, ch) = size(&l.components[i]);
            slot[i] = r(col_x[c] + (w - cw) / 2.0, y, cw, ch);
            y += ch + 28.0;
        }
    }
    // What wires meet: a valve is its bowtie at the top of its slot.
    let at: Vec<Rect> = (0..n).map(|i| if l.components[i].kind == "flow" { r(slot[i].x + (slot[i].w - VALVE) / 2.0, slot[i].y, VALVE, VALVE) } else { slot[i] }).collect();
    let mut blocks = Vec::new();
    let all = slot.iter().skip(1).fold(slot.first().copied().unwrap_or_default(), |a, b| crate::architecture::union(a, *b));
    let frame = r(0.0, 0.0, right(&all) + SCOPE_PAD, bottom(&all) + SCOPE_PAD);
    for s in &l.scopes {
        blocks.push(scope_block(s, frame, 1, false));
    }
    let focal = |c: &Component| if c.focal { ", focal" } else { "" };
    for (i, c) in l.components.iter().enumerate() {
        let a = at[i];
        match c.kind.as_str() {
            "flow" => {
                let (cx, cy) = (a.x + a.w / 2.0, a.y + a.h / 2.0);
                let bowtie = Outline::Polygon(vec![pt(a.x, a.y), pt(cx, cy - 2.0), pt(right(&a), a.y), pt(right(&a), bottom(&a)), pt(cx, cy + 2.0), pt(a.x, bottom(&a))]);
                blocks.push(Block { shape: bowtie, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: a, runs: Vec::new(), depth: 1, dashed: false, accent: c.focal, name: format!("Flow {}{}", c.name, focal(c)) });
                let under = r(slot[i].x, bottom(&a) + 4.0, slot[i].w, LABEL_H);
                blocks.push(Block { shape: Outline::Text, id: format!("{}/label", c.id), source: Source::ViewOnly, role: Role::Band, rect: under, runs: vec![run(under, c.name.clone(), 9.0, c.focal, Align::Middle, Tone::Strong)], depth: 0, dashed: false, accent: false, name: c.name.clone() });
            }
            "cloud" => blocks.push(Block { shape: Outline::Ellipse, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: a, runs: vec![run(a, "∅", 11.0, false, Align::Middle, Tone::Weak)], depth: 2, dashed: true, accent: false, name: format!("Source or sink {}", c.name) }),
            "auxiliary" => {
                let ls = lines(c);
                let top = a.y + (a.h - ls.len() as f32 * 13.0) / 2.0;
                let inner = crate::kit::inner(&Outline::Ellipse, a);
                let runs = ls.into_iter().enumerate().map(|(j, s)| run(r(inner.x, top + j as f32 * 13.0, inner.w, 13.0), s, 10.0, false, Align::Middle, Tone::Strong)).collect();
                blocks.push(Block { shape: Outline::Ellipse, id: c.id.clone(), source: Source::Element(c.id.clone()), role: Role::Node, rect: a, runs, depth: 0, dashed: false, accent: c.focal, name: format!("Auxiliary {}{}", c.name, focal(c)) });
            }
            _ => {
                let mut b = place(c, a);
                if let Some(first) = b.first_mut() {
                    first.name = format!("Stock {}", first.name);
                }
                blocks.extend(b);
            }
        }
    }
    // Ports fan along the side a link leaves or enters; each target owns a lane in its gap.
    let mut outs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut ins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, link) in l.links.iter().enumerate() {
        if let (Some(a), Some(b)) = (index(&link.from), index(&link.to)) {
            outs.entry(a).or_default().push(k);
            ins.entry(b).or_default().push(k);
        }
    }
    let ends = |v: &mut Vec<usize>, far: &dyn Fn(&Link) -> usize| v.sort_by(|&p, &q| at[far(&l.links[p])].y.total_cmp(&at[far(&l.links[q])].y));
    for v in outs.values_mut() {
        ends(v, &|k| index(&k.to).unwrap_or(0));
    }
    for v in ins.values_mut() {
        ends(v, &|k| index(&k.from).unwrap_or(0));
    }
    let mut wires = Vec::new();
    let mut over = 0usize;
    for (k, link) in l.links.iter().enumerate() {
        let (Some(a), Some(b)) = (index(&link.from), index(&link.to)) else { continue };
        let oa = spread(outs[&a].iter().position(|&x| x == k).unwrap_or(0), outs[&a].len(), 12.0, at[a].h);
        let ob = spread(ins[&b].iter().position(|&x| x == k).unwrap_or(0), ins[&b].len(), 12.0, at[b].h);
        let points = if rank[b] > rank[a] {
            let col_right = (0..n).filter(|&i| rank[i] == rank[a]).map(|i| right(&slot[i])).fold(0.0, f32::max);
            let lane = col_right + 20.0 + targets(rank[a]).iter().position(|t| *t == link.to).unwrap_or(0) as f32 * 10.0;
            ortho(&at[a], &at[b], lane, oa, ob)
        } else {
            // shortcut: against the flow runs over the top, clear only for the top item of each column; route around properly if real models need it.
            let y = SCOPE_TOP + 4.0 - over as f32 * 8.0;
            over += 1;
            let (s, t) = (pt(at[a].x + at[a].w / 2.0 + oa, at[a].y), pt(at[b].x + at[b].w / 2.0 + ob, at[b].y));
            vec![s, pt(s.x, y), pt(t.x, y), t]
        };
        let mut w = wire(&link.id, points, None, format!("{}: {} to {}{}", link.kind, l.name(&link.from), l.name(&link.to), if link.focal { ", focal" } else { "" }));
        w.dashed = link.kind == "influence";
        w.accent = link.focal;
        wires.push(w);
    }
    let kinds = |kind: &str| l.components.iter().any(|c| c.kind == kind);
    let mut legend = vec![(Swatch::Box, "stock: an amount that accumulates".to_owned()), (Swatch::StrongBox, "valve: a flow, the rate that fills or drains a stock".into())];
    if kinds("cloud") {
        legend.push((Swatch::DashedBox, "cloud: a source or sink outside the model".into()));
    }
    if kinds("auxiliary") {
        legend.push((Swatch::Box, "ellipse: an auxiliary, a value computed from others".into()));
    }
    legend.push((Swatch::Line, "solid arrow: what flows".into()));
    if l.links.iter().any(|k| k.kind == "influence") {
        legend.push((Swatch::Dashed, "dashed arrow: an influence on a rate".into()));
    }
    if !l.scopes.is_empty() {
        legend.push((Swatch::Box, "sector".into()));
    }
    if l.components.iter().any(|c| c.focal) || l.links.iter().any(|k| k.focal) {
        legend.push((Swatch::AccentBox, "what the model exists to show".into()));
    }
    Ok(finish(Notation::StockFlow, &l.title, blocks, wires, legend))
}

// ---- Fixtures: one generic example per diagram, no app behind them ----

pub(crate) fn comp(id: &str, name: &str, kind: &str, scope: &str, tag: &str, note: &str) -> Component {
    Component { id: id.into(), name: name.into(), kind: kind.into(), scope: (!scope.is_empty()).then(|| scope.into()), tag: tag.into(), note: note.into(), ..Component::default() }
}

pub(crate) fn link(id: &str, kind: &str, from: &str, to: &str, label: &str) -> Link {
    Link { id: id.into(), kind: kind.into(), from: from.into(), to: to.into(), label: label.into(), ..Link::default() }
}

/// A statistics office's data platform: four sources, a query engine over an object store and
/// ingest, notebooks and a scheduler, four consumer surfaces, a directory underneath that signs
/// users in to the query engine.
pub fn data_platform() -> Landscape {
    let scope = |id: &str, name: &str, kind: &str, parent: Option<&str>| Scope { id: id.into(), name: name.into(), kind: kind.into(), parent: parent.map(Into::into), ..Scope::default() };
    let mut components = vec![
        comp("db", "Databases", "source", "sources", "", "SQL · MariaDB"),
        comp("sftp", "SFTP drops", "source", "sources", "", "scheduled pulls"),
        comp("mail", "Email", "source", "sources", "", "IMAP attachments"),
        comp("legacy", "Mainframe", "source", "sources", "", "file export"),
        comp("query", "Query engine", "core", "platform", "SQL", "federated query · push-down"),
        comp("ingest", "Ingest flows", "core", "core-row", "INGEST", "flow-based ETL"),
        comp("store", "Object store", "core", "core-row", "STORE", "S3 · medallion tiers"),
        comp("notebooks", "Notebooks", "core", "core-row", "NOTEBOOK", "Python · R"),
        comp("scheduler", "Scheduler", "core", "platform", "DAG", "triggers · backfill"),
        comp("desktop", "Desktop apps", "consumer", "consumers", "", "statistics packages"),
        comp("bi", "BI & reports", "consumer", "consumers", "", "dashboards"),
        comp("web", "Public website", "consumer", "consumers", "", "open data portal"),
        comp("api", "API gateway", "consumer", "consumers", "", "third parties · OAuth2"),
        comp("directory", "Directory", "identity", "", "", "LDAP · SSO · group roles"),
    ];
    components[4].focal = true;
    let mut links = vec![
        link("db-ingest", "", "db", "ingest", "JDBC"),
        link("db-query", "", "db", "query", "FEDERATE"),
        link("sftp-ingest", "", "sftp", "ingest", "SFTP"),
        link("mail-ingest", "", "mail", "ingest", "IMAP"),
        link("legacy-ingest", "", "legacy", "ingest", "FILE"),
        link("ingest-store", "", "ingest", "store", "WRITE"),
        link("store-notebooks", "", "store", "notebooks", "READ"),
        link("store-query", "", "store", "query", ""),
        link("query-desktop", "", "query", "desktop", "ODBC"),
        link("query-bi", "", "query", "bi", "JDBC"),
        link("query-web", "", "query", "web", "HTTPS"),
        link("query-api", "", "query", "api", "REST"),
        link("scheduler-ingest", "", "scheduler", "ingest", ""),
        link("scheduler-notebooks", "", "scheduler", "notebooks", ""),
        link("directory-query", "", "directory", "query", "SSO"),
    ];
    for k in links.iter_mut().filter(|k| k.id == "db-query" || k.id.starts_with("scheduler")) {
        k.dashed = true;
    }
    Landscape {
        title: "Statistics data platform".into(),
        axis: String::new(),
        scopes: vec![scope("sources", "Sources", "sources", None), scope("platform", "Data platform", "platform", None), scope("core-row", "Core", "row", Some("platform")), scope("consumers", "Consumers", "consumers", None)],
        components,
        links,
    }
}

/// An illustrative carotenoid cleavage map in the cytosol: two cleavages of β-carotene, each
/// modulated by its enzyme, and a reversible reduction of retinal. Illustrative, not curated.
pub fn carotenoid_cleavage() -> Landscape {
    let mut components = vec![
        comp("bcar", "β-carotene", "simple chemical", "cyt", "", ""),
        comp("ccd", "CCD1", "macromolecule", "cyt", "", "enzyme"),
        comp("bco", "BCO1", "macromolecule", "cyt", "", "enzyme"),
        comp("v1", "cleavage at 9′,10′", "process", "cyt", "v1", ""),
        comp("v2", "cleavage at 15,15′", "process", "cyt", "v2", ""),
        comp("apo", "β-apo-10′-carotenal", "simple chemical", "cyt", "", ""),
        comp("ion", "β-ionone", "simple chemical", "cyt", "", ""),
        comp("ret", "retinal", "simple chemical", "cyt", "", ""),
        comp("v3", "reduction", "process", "cyt", "v3", ""),
        comp("rol", "retinol", "simple chemical", "cyt", "", ""),
    ];
    components[0].focal = true;
    let links = vec![
        link("c1", "consumption", "bcar", "v1", ""),
        link("m1", "modulation", "ccd", "v1", ""),
        link("p1", "production", "v1", "apo", ""),
        link("p2", "production", "v1", "ion", ""),
        link("c2", "consumption", "bcar", "v2", ""),
        link("m2", "modulation", "bco", "v2", ""),
        link("p3", "production", "v2", "ret", ""),
        link("r1", "reversible", "ret", "v3", ""),
        link("r2", "reversible", "v3", "rol", ""),
    ];
    Landscape { title: "Carotenoid cleavage (illustrative)".into(), axis: String::new(), scopes: vec![Scope { id: "cyt".into(), name: "Cytosol".into(), kind: "compartment".into(), ..Scope::default() }], components, links }
}

/// A town's population and workforce as a stock and flow diagram: births and deaths fill and
/// drain the population, hiring and attrition the workforce; the population drives its own
/// births and deaths, two auxiliaries set the rates.
pub fn town_population() -> Landscape {
    let mut components = vec![
        comp("born", "births source", "cloud", "town", "", ""),
        comp("births", "births", "flow", "town", "", ""),
        comp("pop", "Population", "stock", "town", "", "residents"),
        comp("deaths", "deaths", "flow", "town", "", ""),
        comp("died", "deaths sink", "cloud", "town", "", ""),
        comp("fert", "birth rate", "auxiliary", "town", "", ""),
        comp("market", "labour market", "cloud", "town", "", ""),
        comp("hiring", "hiring", "flow", "town", "", ""),
        comp("staff", "Workforce", "stock", "town", "", "people employed"),
        comp("attrition", "attrition", "flow", "town", "", ""),
        comp("left", "leavers", "cloud", "town", "", ""),
        comp("quit", "quit rate", "auxiliary", "town", "", ""),
    ];
    components[2].focal = true;
    let links = vec![
        link("f1", "flow", "born", "births", ""),
        link("f2", "flow", "births", "pop", ""),
        link("f3", "flow", "pop", "deaths", ""),
        link("f4", "flow", "deaths", "died", ""),
        link("f5", "flow", "market", "hiring", ""),
        link("f6", "flow", "hiring", "staff", ""),
        link("f7", "flow", "staff", "attrition", ""),
        link("f8", "flow", "attrition", "left", ""),
        link("i1", "influence", "pop", "births", ""),
        link("i2", "influence", "pop", "deaths", ""),
        link("i3", "influence", "fert", "births", ""),
        link("i4", "influence", "staff", "attrition", ""),
        link("i5", "influence", "quit", "attrition", ""),
    ];
    Landscape { title: "Town population and workforce (illustrative)".into(), axis: String::new(), scopes: vec![Scope { id: "town".into(), name: "Town".into(), kind: "sector".into(), ..Scope::default() }], components, links }
}

/// Nine packages of a service, two of them third-party, with shared dependencies (the core,
/// the log) and one cycle (the core and auth call each other).
pub fn packages() -> Graph {
    let pkgs = [
        ("web", "web", "HTTP front end", false),
        ("cli", "cli", "operator tool", false),
        ("api", "api", "request handlers", false),
        ("auth", "auth", "sessions · roles", false),
        ("core", "core", "domain rules", false),
        ("db", "db", "storage adapter", false),
        ("log", "log", "structured events", false),
        ("serde", "serde", "v1.0 · crates.io", true),
        ("tokio", "tokio", "v1.40 · crates.io", true),
    ];
    let nodes = pkgs
        .iter()
        .map(|(id, name, note, ext)| Node {
            id: (*id).into(),
            name: (*name).into(),
            note: (*note).into(),
            size: crate::node_size(name),
            properties: vec![Property { name: "Package", value: (*name).into() }, Property { name: "Origin", value: if *ext { "external".into() } else { "internal".into() } }],
            class: None,
        })
        .collect::<Vec<_>>();
    let deps = [("web", "api"), ("web", "auth"), ("cli", "core"), ("api", "core"), ("api", "db"), ("api", "auth"), ("core", "log"), ("core", "serde"), ("core", "auth"), ("db", "tokio"), ("db", "log"), ("auth", "core")];
    let at = |id: &str| pkgs.iter().position(|p| p.0 == id).unwrap_or(0);
    let edges = deps
        .iter()
        .map(|(a, b)| Edge { id: format!("{a}->{b}"), from: at(a), to: at(b), kind: EdgeKind::Link, name: "depends on".into(), ends: None, properties: vec![Property { name: "Dependency", value: format!("{a} depends on {b}") }] })
        .collect();
    Graph { nodes, edges }
}

/// Illustrative account-access requirements: five rows from two cited sources, one without a
/// design element and one, the focal gap, without verification.
pub fn account_access() -> Trace {
    let c = |id: &str, text: &str| Cited { id: id.into(), text: text.into() };
    let row = |id: &str, statement: &str, source: Cited, design: Option<Cited>, test: Option<Cited>| TraceRow { id: id.into(), statement: statement.into(), source, design, test, focal: false };
    let mut rows = vec![
        row("REQ-1", "Every account signs in with a second factor.", c("POL-7", "Access policy §2.1"), Some(c("D-3", "Sign-in service")), Some(c("T-11", "Second-factor test"))),
        row("REQ-2", "Sessions end after 15 minutes idle.", c("POL-7", "Access policy §2.4"), Some(c("D-3", "Sign-in service")), Some(c("T-12", "Idle timeout test"))),
        row("REQ-3", "Locked accounts cannot reset their own password.", c("AUD-2", "Audit finding 2025-04"), Some(c("D-5", "Recovery flow")), None),
        row("REQ-4", "Role changes are logged with who and when.", c("AUD-2", "Audit finding 2025-04"), None, Some(c("I-2", "Log inspection"))),
        row("REQ-5", "Administrators review access every quarter.", c("POL-7", "Access policy §3.1"), Some(c("D-8", "Access review report")), Some(c("I-4", "Quarterly review record"))),
    ];
    rows[2].focal = true;
    Trace { title: "Account access (illustrative)".into(), rows }
}

/// Four roles by seven components of a data platform; one focal rule: report readers may only
/// query the curated catalog.
pub fn platform_access() -> Matrix {
    let roles = [("Platform admins", "DP-Admins"), ("Data engineers", "DP-Engineers"), ("Analysts", "DP-Analysts"), ("Report readers", "DP-Readers")];
    let components = [("Identity provider", "SSO"), ("Object store · raw", "S3 API"), ("Object store · curated", "S3 API"), ("Query · raw catalog", "SQL"), ("Query · curated catalog", "SQL"), ("Notebooks", ""), ("Ingest flows", "")];
    use Level::*;
    let grid: [[(&str, Level); 4]; 7] = [
        [("Admin", Full), ("Sign-in", Read), ("Sign-in", Read), ("Sign-in", Read)],
        [("Full", Full), ("R/W", ReadWrite), ("No access", None), ("No access", None)],
        [("Full", Full), ("R/W", ReadWrite), ("Read", Read), ("No access", None)],
        [("Full", Full), ("R/W", ReadWrite), ("No access", None), ("No access", None)],
        [("Full", Full), ("R/W", ReadWrite), ("SELECT", Read), ("SELECT only", Read)],
        [("Admin", Full), ("Use", ReadWrite), ("Use", ReadWrite), ("No access", None)],
        [("Admin", Full), ("Edit", ReadWrite), ("No access", None), ("No access", None)],
    ];
    let mut cells = Vec::new();
    for (i, row) in grid.iter().enumerate() {
        for (j, (value, level)) in row.iter().enumerate() {
            if *level != None {
                cells.push(Cell { row: i, col: j, value: (*value).into(), level: *level, sub: String::new(), focal: false });
            }
        }
    }
    if let Some(c) = cells.iter_mut().find(|c| c.row == 4 && c.col == 3) {
        c.focal = true;
        c.sub = "their only access".into();
    }
    Matrix { title: "Platform access by role".into(), roles: roles.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(), components: components.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(), cells, none_label: "No access".into() }
}

/// Every models-and-dependencies figure, laid out from its fixture.
pub fn gallery() -> Vec<Figure> {
    vec![
        schema("Shop schema", &crate::class::shop_schema()).expect("the schema fixture is well formed"),
        dependency("Service packages", &packages()),
        trace(&account_access()).expect("the trace fixture is well formed"),
        matrix(&platform_access()).expect("the matrix fixture is well formed"),
        crate::architecture::figure(Notation::Integration, &data_platform()).expect("the platform fixture is well formed"),
        crate::architecture::figure(Notation::Sbgn, &carotenoid_cleavage()).expect("the SBGN fixture is well formed"),
        crate::architecture::figure(Notation::StockFlow, &town_population()).expect("the stock and flow fixture is well formed"),
    ]
}

// ---- One example per notation ----

/// Each notation's example (the fixtures above and in [`crate::architecture`]), laid out: what a
/// host would publish. The galleries and the showcase draw these.
pub fn example(n: Notation) -> Result<Figure, String> {
    use crate::architecture::{self as fx, delta, figure};
    match n {
        Notation::Architecture => figure(n, &fx::web_shop()),
        Notation::CurrentState => figure(n, &fx::statistics_office()),
        Notation::HighLevel => figure(n, &fx::analytics_stack()),
        Notation::Deployment => figure(n, &fx::production()),
        Notation::Nested => figure(n, &fx::blast_radius()),
        Notation::Layers => figure(n, &fx::app_stack()),
        Notation::Delta => {
            let (b, a) = fx::order_flow();
            delta(&b, &a)
        }
        Notation::Medallion => figure(n, &fx::survey_tiers()),
        Notation::Integration => figure(n, &data_platform()),
        Notation::Sbgn => figure(n, &carotenoid_cleavage()),
        Notation::StockFlow => figure(n, &town_population()),
        Notation::Schema => schema("Shop schema", &crate::class::shop_schema()),
        Notation::Dependency => Ok(dependency("Service packages", &packages())),
        Notation::Trace => trace(&account_access()),
        Notation::Matrix => matrix(&platform_access()),
        Notation::Flowchart => crate::flow::flow(n, &crate::flow::support_triage()),
        Notation::Swimlane => crate::flow::flow(n, &crate::flow::purchase_order()),
        Notation::Process => crate::flow::flow(n, &crate::flow::onboarding()),
        Notation::DataFlow => crate::flow::flow(n, &crate::flow::payments()),
        Notation::StateMachine => crate::flow::flow(n, &crate::flow::order_states()),
        Notation::Sequence => crate::flow::sequence(&crate::flow::sign_in()),
        Notation::Kanban => crate::board::board(n, &crate::board::team_board()),
        Notation::StoryMap => crate::board::board(n, &crate::board::food_order_map()),
        Notation::ServiceBlueprint => crate::board::board(n, &crate::board::hotel_stay()),
        Notation::EventModeling => crate::board::board(n, &crate::board::event_registration()),
        Notation::Tree => crate::hierarchy::tree(n, &crate::hierarchy::docs_tree()),
        Notation::OrgChart => crate::hierarchy::tree(n, &crate::hierarchy::engineering_org()),
        Notation::Pyramid => crate::hierarchy::pyramid(&crate::hierarchy::signup_funnel()),
        Notation::Venn => crate::hierarchy::venn(&crate::hierarchy::skills()),
        Notation::Treemap => crate::hierarchy::treemap(&crate::hierarchy::cloud_bill()),
        Notation::Fishbone => crate::hierarchy::fishbone(&crate::hierarchy::late_releases()),
        Notation::Flywheel => crate::hierarchy::flywheel(&crate::hierarchy::marketplace()),
        Notation::Timeline => crate::planning::timeline(&crate::planning::product_year()),
        Notation::Gantt => crate::planning::gantt(&crate::planning::relaunch()),
        Notation::ScheduleNetwork => crate::planning::schedule_network(&crate::planning::extension()),
        Notation::Steps => crate::planning::steps(&crate::planning::account_setup()),
        Notation::GitGraph => crate::planning::git_graph(&crate::planning::release_history()),
        Notation::UserJourney => crate::planning::user_journey(&crate::planning::car_rental()),
        Notation::Bar => crate::charts::bar(&crate::charts::tickets()),
        Notation::Line => crate::charts::line_chart(&crate::charts::active_users()),
        Notation::Scatter => crate::charts::scatter(&crate::charts::cities()),
        Notation::Radar => crate::charts::radar(&crate::charts::laptops()),
        Notation::Polar => crate::charts::polar(&crate::charts::rentals()),
        Notation::Waterfall => crate::charts::waterfall(&crate::charts::profit_bridge()),
        Notation::Heatmap => crate::charts::heatmap(&crate::charts::visits()),
        Notation::Sankey => crate::charts::sankey(&crate::charts::energy()),
        Notation::UnitGrid => crate::charts::unit_grid(&crate::charts::survey()),
        Notation::Quadrant => crate::strategy::quadrant(&crate::strategy::features()),
        Notation::Wardley => crate::strategy::wardley(&crate::strategy::tea_shop()),
        Notation::Exploded => crate::strategy::exploded(&crate::strategy::sensor_box()),
        Notation::Plan => crate::strategy::plan(&crate::strategy::flat()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::svg;
    use crate::architecture::tests::{assert_clean, inside, meets};

    #[test]
    fn every_figure_is_clean_within_budget_and_deterministic() {
        assert_eq!(gallery(), gallery());
        for f in gallery() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{} is within budget: {:?}", f.notation.word(), f.notes);
            assert!(!f.legend.is_empty(), "{} has a legend", f.notation.word());
            let s = svg(&f);
            assert_eq!(s, svg(&f));
            for b in f.blocks.iter().filter(|b| b.role == Role::Node) {
                assert!(s.contains(&crate::class::xml(&b.name)), "{} names {}", f.notation.word(), b.name);
            }
            let accents = f.blocks.iter().filter(|b| b.accent).count() + f.wires.iter().filter(|w| w.accent).count();
            assert!(accents <= 2, "{}: {accents} accents", f.notation.word());
        }
    }

    #[test]
    fn schema_keys_run_column_to_column_with_their_action() {
        let m = crate::class::shop_schema();
        let f = schema("Shop schema", &m).unwrap();
        let items = f.block("order_items").unwrap().rect;
        let orders = f.block("orders").unwrap().rect;
        let w = f.wires.iter().find(|w| w.id == "fk_items_order").unwrap();
        let (s, e) = (w.points[0], *w.points.last().unwrap());
        // order_items.order_id is row 1, orders.id row 0: each end at its row's height.
        assert!((s.y - (items.y + HEAD_H + ROW_H * 1.5)).abs() <= 6.0 && s.x == items.x, "starts on order_items.order_id");
        assert!((e.y - (orders.y + HEAD_H + ROW_H * 0.5)).abs() <= 6.0 && e.x == orders.x + orders.w, "ends on orders.id");
        assert!(w.accent && w.label.as_ref().unwrap().text == "ON DELETE CASCADE");
        assert!(f.block("order_items/head").unwrap().accent && !f.block("orders/head").unwrap().accent, "the header it cascades into");
        // Two keys end on orders.id: their ends fan out instead of meeting.
        let to_orders: Vec<Point> = f.wires.iter().filter(|w| w.name.contains("references public.orders.id")).map(|w| *w.points.last().unwrap()).collect();
        assert_eq!(to_orders.len(), 2);
        assert!((to_orders[0].y - to_orders[1].y).abs() >= 12.0);
        let billing = f.blocks.iter().find(|b| b.role == Role::Scope).unwrap();
        assert!(billing.dashed && inside(&f.block("invoices").unwrap().rect, &billing.rect));
        assert!(f.block("invoices").unwrap().name.contains("order_id uuid null FK"));
        // A key on its own table (a product's parent) goes over the top, its label clear of it.
        let mut tree = m.clone();
        let Ok(crate::class::Member::Attribute(parent)) = crate::class::parse_member("+ parent_id: uuid [0..1]", "products.parent_id") else { panic!("an attribute") };
        tree.classes.iter_mut().find(|c| c.id == "products").unwrap().attributes.push(parent);
        let mut own = tree.relations[2].clone();
        (own.id, own.to, own.keys) = ("fk_products_parent".into(), "products".into(), ("products.id".into(), "products.parent_id".into()));
        tree.relations.push(own);
        let f = schema("Shop schema", &tree).unwrap();
        assert_clean(&f);
        let label = f.wires.iter().find(|w| w.id == "fk_products_parent").unwrap().label.clone().unwrap();
        assert!(bottom(&label.rect) <= f.block("products").unwrap().rect.y, "above the table");
        let mut bad = m.clone();
        bad.relations[0].keys.1 = "orders.gone".into();
        assert_eq!(schema("x", &bad).unwrap_err(), "orders has no column orders.gone");
    }

    #[test]
    fn a_relation_without_column_keys_is_a_table_link_with_its_id() {
        let mut m = crate::class::shop_schema();
        let mut loose = m.relations[0].clone();
        (loose.id, loose.from, loose.to, loose.keys, loose.ends, loose.constraint) = ("rel_customer_invoices".into(), "customers".into(), "invoices".into(), Default::default(), Default::default(), String::new());
        m.relations.push(loose);
        let f = schema("Shop schema", &m).unwrap();
        assert_clean(&f);
        let w = f.wires.iter().find(|w| w.id == "rel_customer_invoices").expect("drawn");
        assert_eq!(w.source, Source::Relationship("rel_customer_invoices".into()));
        assert_eq!(w.label.as_ref().unwrap().text, "cardinality unknown");
        assert!(w.name.contains("no column keys"), "{}", w.name);
        // Header to header.
        let (customers, invoices) = (f.block("customers").unwrap().rect, f.block("invoices").unwrap().rect);
        assert!((w.points[0].y - (invoices.y + HEAD_H / 2.0)).abs() <= 6.0 && (w.points.last().unwrap().y - (customers.y + HEAD_H / 2.0)).abs() <= 6.0);
        assert_eq!(f.wires.len(), 5, "the four keyed foreign keys stay");
    }

    #[test]
    fn the_dependency_graph_ranks_counts_fan_in_and_marks_one_cycle() {
        let f = dependency("Service packages", &packages());
        let cycle: Vec<&Wire> = f.wires.iter().filter(|w| w.accent).collect();
        assert_eq!(cycle.len(), 1);
        assert!(cycle[0].dashed && cycle[0].label.as_ref().unwrap().text == "CYCLE");
        // The cycle runs outside the stack, left of every node.
        let left = f.blocks.iter().map(|b| b.rect.x).fold(f32::MAX, f32::min);
        assert!(cycle[0].points.iter().any(|p| p.x < left));
        assert!(f.block("core").unwrap().name.contains("3 depend on it, the most depended on"));
        assert!(f.block("serde").unwrap().dashed && f.block("log").unwrap().depth == 2);
        // Forward edges never point up.
        for w in f.wires.iter().filter(|w| !w.dashed) {
            let (s, e) = (w.points[0], *w.points.last().unwrap());
            assert!(e.y > s.y, "{} points down", w.name);
        }
        // Three packages each depending on the same four: twelve edges through one band (within
        // the budget), each in a lane of its own, so no two horizontal runs lie on each other.
        let mut dense = packages();
        dense.edges.clear();
        for (a, b) in [0, 1, 8].into_iter().flat_map(|a| [2, 3, 5, 6].into_iter().map(move |b| (a, b))) {
            dense.edges.push(Edge { id: format!("{a}-{b}"), from: a, to: b, kind: EdgeKind::Link, name: "depends on".into(), ends: None, properties: Vec::new() });
        }
        let d = dependency("Dense", &dense);
        assert_clean(&d);
        let runs: Vec<(usize, f32, f32, f32)> = d.wires.iter().enumerate().flat_map(|(i, w)| w.points.windows(2).filter(|s| s[0].y == s[1].y && s[0].x != s[1].x).map(move |s| (i, s[0].y, s[0].x.min(s[1].x), s[0].x.max(s[1].x)))).collect();
        for (j, p) in runs.iter().enumerate() {
            for q in &runs[j + 1..] {
                assert!(p.0 == q.0 || (p.1 - q.1).abs() >= 1.0 || p.3 <= q.2 || q.3 <= p.2, "two dependencies share a lane at y {}", p.1);
            }
        }
        let mut tree = packages();
        tree.edges.retain(|e| e.id == "web->api" || e.id == "api->db");
        assert!(dependency("t", &tree).notes.iter().any(|n| n.contains("this is a tree")));
    }

    #[test]
    fn the_trace_says_missing_links_and_refuses_duplicate_ids() {
        let f = trace(&account_access()).unwrap();
        let gap = f.block("REQ-3:verification").unwrap();
        assert!(gap.dashed && gap.accent && gap.name == "REQ-3 has no verification, focal");
        let none = f.block("REQ-4:design").unwrap();
        assert!(none.dashed && !none.accent && none.runs[0].text == "No linked element");
        // A row's four cells share one line, left to right.
        let cells: Vec<Rect> = ["source", "requirement", "design", "verification"].iter().map(|c| f.block(&format!("REQ-1:{c}")).unwrap().rect).collect();
        assert!(cells.windows(2).all(|w| w[0].y == w[1].y && w[0].x + w[0].w < w[1].x));
        let mut twice = account_access();
        twice.rows[1].id = "REQ-1".into();
        assert!(trace(&twice).is_err());
    }

    #[test]
    fn the_matrix_fills_every_cell_and_refuses_cells_outside() {
        let mx = platform_access();
        let f = matrix(&mx).unwrap();
        assert_eq!(f.blocks.iter().filter(|b| b.id.starts_with("cell-")).count(), 28);
        let focal = f.block("cell-4-3").unwrap();
        assert!(focal.accent && focal.name.contains("SELECT only, their only access, read only, focal"));
        let none = f.block("cell-1-2").unwrap();
        assert!(none.dashed && none.runs[0].text == "No access");
        assert_eq!(f.block("cell-0-0").unwrap().depth, 1, "full access is filled strongest");
        let mut bad = mx.clone();
        bad.cells.push(Cell { row: 9, col: 0, ..Cell::default() });
        assert!(matrix(&bad).is_err());
    }

    #[test]
    fn integration_and_sbgn_keep_their_grammar() {
        let f = crate::architecture::figure(Notation::Integration, &data_platform()).unwrap();
        let zone = f.block("platform").unwrap().rect;
        for id in ["query", "ingest", "store", "notebooks", "scheduler"] {
            assert!(inside(&f.block(id).unwrap().rect, &zone), "{id} is in the platform");
        }
        for id in ["db", "api"] {
            assert!(!meets(&f.block(id).unwrap().rect, &zone), "{id} is outside it");
        }
        assert!(f.wires.iter().find(|w| w.id == "query-api").unwrap().label.as_ref().is_some_and(|l| l.text == "REST"));
        assert_eq!(f.block("directory").unwrap().role, Role::Band);
        let g = crate::architecture::figure(Notation::Sbgn, &carotenoid_cleavage()).unwrap();
        let head = |id: &str| g.wires.iter().find(|w| w.id == id).unwrap().head;
        assert_eq!((head("c1"), head("m1"), head("r1")), (Head::Arrow, Head::Circle, Head::Both));
        assert!(g.block("v1").unwrap().rect.w == 32.0);
        let mut bad = carotenoid_cleavage();
        bad.links.push(link("x", "production", "apo", "ion", ""));
        assert!(crate::architecture::figure(Notation::Sbgn, &bad).unwrap_err().contains("put a process between them"));
    }

    #[test]
    fn a_stock_and_flow_diagram_keeps_its_grammar() {
        let sf = |l: &Landscape| crate::architecture::figure(Notation::StockFlow, l);
        let f = sf(&town_population()).unwrap();
        assert_clean(&f);
        assert!(f.notes.is_empty(), "{:?}", f.notes);
        let b = |id: &str| f.block(id).unwrap();
        assert!(matches!(b("births").shape, Outline::Polygon(_)) && b("births").rect.w == 28.0);
        assert_eq!(b("births").name, "Flow births");
        assert!(b("births/label").rect.y > b("births").rect.y + 28.0, "a valve's name is under it");
        assert!(b("pop").name.starts_with("Stock Population"));
        assert_eq!(b("born").name, "Source or sink births source");
        assert!(b("born").dashed);
        let w = |id: &str| f.wires.iter().find(|w| w.id == id).unwrap();
        assert!(!w("f2").dashed && w("i1").dashed && w("i1").head == Head::Arrow);
        assert_eq!(w("i2").name, "influence: Population to deaths");
        // Material flow ranks: cloud, valve, stock, valve, cloud, left to right.
        let x = |id: &str| b(id).rect.x;
        assert!(x("born") < x("births") && x("births") < x("pop") && x("pop") < x("deaths") && x("deaths") < x("died"));
        // Against the flow (Population to births): over the top of the map.
        let top = f.blocks.iter().filter(|b| b.role == Role::Node).map(|b| b.rect.y).fold(f32::MAX, f32::min);
        assert!(w("i1").points.iter().any(|p| p.y < top));
        // An influence never moves a stock: without them the stocks stay where they were.
        let mut quiet = town_population();
        quiet.links.retain(|k| k.kind == "flow");
        let g = sf(&quiet).unwrap();
        // A column is a distinct node centre, counted from the left.
        let col = |f: &Figure, id: &str| {
            let mid = |b: &Block| (b.rect.x + b.rect.w / 2.0).round() as i32;
            let cols: BTreeSet<i32> = f.blocks.iter().filter(|b| b.role == Role::Node).map(mid).collect();
            cols.iter().position(|c| *c == mid(f.block(id).unwrap())).unwrap()
        };
        for (id, want) in [("born", 0), ("births", 1), ("pop", 2), ("staff", 2), ("deaths", 3), ("died", 4)] {
            assert_eq!((col(&f, id), col(&g, id)), (want, want), "{id} is ranked by material flow only");
        }
        assert_eq!((col(&f, "fert"), col(&f, "quit")), (0, 2), "an auxiliary sits left of what it influences");
        let words: Vec<&str> = f.legend.iter().map(|(_, w)| w.as_str()).collect();
        for want in ["stock: an amount", "valve: a flow", "cloud: a source or sink", "solid arrow: what flows", "dashed arrow: an influence", "auxiliary"] {
            assert!(words.iter().any(|w| w.contains(want)), "legend says {want}: {words:?}");
        }
        let mut bad = town_population();
        bad.links.push(link("x", "flow", "pop", "staff", ""));
        assert!(sf(&bad).unwrap_err().contains("put a flow between them"));
        let mut bad = town_population();
        bad.links.push(link("x", "causes", "pop", "births", ""));
        assert!(sf(&bad).unwrap_err().contains("is not flow or influence"));
        let mut bad = town_population();
        bad.links.push(link("x", "influence", "births", "pop", ""));
        assert!(sf(&bad).unwrap_err().contains("to a flow or auxiliary"));
        let mut bad = town_population();
        bad.components[0].kind = "tank".into();
        assert!(sf(&bad).is_err());
    }

    #[test]
    fn an_integration_draws_links_to_its_bars() {
        let base = crate::architecture::figure(Notation::Integration, &data_platform()).unwrap();
        let mut l = data_platform();
        let new = [("b0", "db", "directory", "LDAP"), ("b1", "store", "directory", ""), ("b2", "directory", "query", "SSO"), ("b3", "scheduler", "directory", "")];
        l.links.extend(new.iter().map(|(id, a, b, t)| link(id, "", a, b, t)));
        l.links.push(link("x", "", "store", "core-row", ""));
        let f = crate::architecture::figure(Notation::Integration, &l).unwrap();
        assert_clean(&f);
        crate::architecture::tests::assert_bar_wires_clear(&f, &["directory-query", "b0", "b1", "b2", "b3"]);
        crate::architecture::tests::assert_bar_wires_clear(&base, &["directory-query"]);
        let on_edge = |p: Point, b: &Rect| (((p.x - b.x).abs() < 0.01 || (p.x - b.x - b.w).abs() < 0.01) && b.y - 0.01 <= p.y && p.y <= b.y + b.h + 0.01) || (((p.y - b.y).abs() < 0.01 || (p.y - b.y - b.h).abs() < 0.01) && b.x - 0.01 <= p.x && p.x <= b.x + b.w + 0.01);
        for (id, from, to, _) in new {
            let w = f.wires.iter().find(|w| w.id == id).unwrap_or_else(|| panic!("{id} is drawn"));
            assert_eq!(w.source, Source::Relationship(id.into()));
            assert!(on_edge(w.points[0], &f.block(from).unwrap().rect), "{id} leaves {from}: {:?}", w.points);
            assert!(on_edge(*w.points.last().unwrap(), &f.block(to).unwrap().rect), "{id} ends on {to}: {:?}", w.points);
            for s in w.points.windows(2) {
                assert!(f.blocks.iter().filter(|b| b.role != Role::Scope).all(|b| !crate::architecture::tests::crosses(s[0], s[1], &b.rect)), "{id} runs through no box");
            }
        }
        assert!(f.wires.iter().find(|w| w.id == "b2").unwrap().label.as_ref().is_some_and(|t| t.text == "SSO"));
        assert_eq!(f.notes, vec!["Object store to Core (x) is not drawn: an end is not a box or bar here.".to_owned()]);
        assert_eq!(f.blocks, base.blocks, "the blocks stay where they were");
    }
}
