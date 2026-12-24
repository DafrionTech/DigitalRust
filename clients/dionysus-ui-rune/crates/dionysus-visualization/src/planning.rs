//! Planning and time: timeline, Gantt, schedule network, steps, git graph, user journey (#112–#119).
//!
//! TimeView (#76) and ImpactView diagrams of planning and time, drawn as ArchitectureCanvas
//! [`Figure`]s: timeline (#112), Gantt (#113), schedule network with its critical path (#114),
//! steps (#117), git graph (#118) and user journey (#119). Time or order runs along one axis;
//! every mark says its date, duration or position in words too.

use std::collections::BTreeSet;

use crate::architecture::{Align, Block, Figure, Head, LABEL_H, Notation, Outline, Role, Source, Swatch, Tone, Wire, budget, finish, label_w, r, run, text_w, upper};
use crate::hierarchy::fmt_value;
use crate::kit::{Spec, around, block, centred, line, ln, measure, route, titled};
use crate::{Rect, pt};

fn unique<'a>(ids: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.is_empty() || !seen.insert(id) {
            return Err(format!("id \"{id}\" is empty or used twice"));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // one call per label; a struct would only rename them
fn text_block(id: impl Into<String>, role: Role, at: Rect, text: &str, size: f32, bold: bool, align: Align, tone: Tone, name: impl Into<String>) -> Block {
    Block { runs: vec![run(at, text, size, bold, align, tone)], ..block(id, role, Outline::Text, at, name) }
}

// ---- Timeline (#112) ----

/// One event of a [`Timeline`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// Where on the axis, in the axis's unit.
    pub at: f64,
    /// The date as it is said: "Mar 2024".
    pub when: String,
    /// What happened.
    pub title: String,
    /// A weaker line under the title; empty for none.
    pub note: String,
    /// The event that matters: in the accent.
    pub focal: bool,
    /// The model element the event shows: its card's and dot's source reference.
    pub element: Option<String>,
}

/// Events on one axis, for [`timeline`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    /// The figure's title.
    pub title: String,
    /// The axis's left end, in a unit of the host's choice.
    pub from: f64,
    /// The axis's right end; after `from`.
    pub to: f64,
    /// (position, label) along the axis.
    pub ticks: Vec<(f64, String)>,
    /// In this order their cards go above and below the axis by turns.
    pub events: Vec<Event>,
}

const AXIS_W: f32 = 960.0;

/// Events as cards above and below one axis, alternating, each on a stem to its point; a card
/// moves out a tier instead of covering another card or a stem. Refused for an empty range or
/// an event outside it.
pub fn timeline(t: &Timeline) -> Result<Figure, String> {
    if t.to <= t.from {
        return Err("the axis must run forward".into());
    }
    if let Some(e) = t.events.iter().find(|e| e.at < t.from || e.at > t.to) {
        return Err(format!("{} is outside the axis", e.title));
    }
    let x = |v: f64| ((v - t.from) / (t.to - t.from)) as f32 * AXIS_W;
    let mut blocks = Vec::new();
    let mut wires = vec![line("axis", vec![pt(-20.0, 0.0), pt(AXIS_W + 30.0, 0.0)], Head::Arrow, "Time axis")];
    let mut tick_labels = Vec::new();
    for (i, (v, label)) in t.ticks.iter().enumerate() {
        let tx = x(*v);
        wires.push(line(format!("tick-{i}"), vec![pt(tx, -5.0), pt(tx, 5.0)], Head::None, format!("Tick {label}")));
        let w = text_w(label, 9.0, false) + 6.0;
        tick_labels.push(text_block(format!("tick-{i}"), Role::Band, r(tx - w / 2.0, 8.0, w, 16.0), label, 9.0, false, Align::Middle, Tone::Weak, format!("{label} on the axis")));
    }
    // (left, right, tier) of cards placed so far, per side; (x, tier) of their stems.
    let mut cards: [Vec<(f32, f32, usize)>; 2] = [Vec::new(), Vec::new()];
    let mut stems: [Vec<(f32, usize)>; 2] = [Vec::new(), Vec::new()];
    const TIER: f32 = 74.0;
    let mut crossed = 0;
    for (i, e) in t.events.iter().enumerate() {
        let side = i % 2;
        let lines = { let mut v = vec![ln(upper(&e.when), 8.5, true, Tone::Weak)]; v.extend(titled(&e.title, 20, &e.note)); v };
        let (w, h) = around(&Outline::Box, measure(&lines), (110.0, 40.0));
        let cx = x(e.at);
        let (l, rt) = (cx - w / 2.0, cx + w / 2.0);
        // Bounded: events closer than a card on one side may leave no tier whose stem misses
        // every card nearer the axis; such an event goes one tier out and is noted.
        let placed = cards[side].len();
        let tier = (0..=placed).find(|&k| {
            !cards[side].iter().any(|&(a, b, tk)| tk == k && a < rt + 10.0 && l - 10.0 < b)
                && !cards[side].iter().any(|&(a, b, tk)| tk < k && a - 4.0 < cx && cx < b + 4.0)
                && !stems[side].iter().any(|&(sx, tk)| tk > k && l - 4.0 < sx && sx < rt + 4.0)
        }).unwrap_or_else(|| {
            crossed += 1;
            cards[side].iter().map(|c| c.2 + 1).max().unwrap_or(0)
        });
        cards[side].push((l, rt, tier));
        stems[side].push((cx, tier));
        let near = 34.0 + tier as f32 * TIER;
        let at = if side == 0 { r(l, -near - h, w, h) } else { r(l, near, w, h) };
        let edge = if side == 0 { at.y + at.h } else { at.y };
        wires.push(line(format!("stem-{i}"), vec![pt(cx, 0.0), pt(cx, edge)], Head::None, format!("Stem of {}", e.title)));
        let source = crate::charts::element(e.element.as_ref());
        blocks.push(Block { source: source.clone(), runs: centred(at, &lines), accent: e.focal, ..block(format!("event-{i}"), Role::Node, Outline::Box, at, format!("{}, {}{}{}", e.when, e.title, if e.note.is_empty() { String::new() } else { format!(", {}", e.note) }, if e.focal { ", focal" } else { "" })) });
        blocks.push(Block { source, depth: 0, accent: e.focal, ..block(format!("dot-{i}"), Role::Mark, Outline::Ellipse, r(cx - 5.0, -5.0, 10.0, 10.0), format!("{} on the axis", e.when)) });
    }
    // A tick label a stem below the axis would cross is left out: the card says its date.
    let below: Vec<f32> = stems[1].iter().map(|s| s.0).collect();
    blocks.extend(tick_labels.into_iter().filter(|b| !below.iter().any(|&x| x > b.rect.x - 2.0 && x < b.rect.x + b.rect.w + 2.0)));
    let mut legend = vec![(Swatch::Box, "an event on its date; cards alternate above and below".to_owned())];
    if t.events.iter().any(|e| e.focal) {
        legend.push((Swatch::AccentBox, "the event that matters".into()));
    }
    let mut f = finish(Notation::Timeline, &t.title, blocks, wires, legend);
    budget(&mut f.notes, "events", t.events.len(), 12, "split it into eras");
    if crossed > 0 {
        f.notes.push(format!("{crossed} event(s) too close to another to place without a stem crossing a card; widen the axis or split it into eras"));
    }
    Ok(f)
}

// ---- Gantt (#113) ----

/// One row of a [`Gantt`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    /// Unique and not empty.
    pub id: String,
    /// The phase it is under. A new band starts where this differs from the task before.
    pub phase: String,
    /// What it is called.
    pub name: String,
    /// In periods from the start.
    pub start: f64,
    /// In periods from the start: not before `start`, nor past the last period.
    pub end: f64,
    /// A point in time: a diamond at `start`.
    pub milestone: bool,
    /// The task that matters: in the accent.
    pub focal: bool,
    /// The model element of the task's lane (its phase): the lane band's source reference,
    /// taken from the lane's first task.
    pub lane_element: Option<String>,
}

/// Tasks on a calendar, for [`gantt`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gantt {
    /// The figure's title.
    pub title: String,
    /// One label per period: "W1", "Jan".
    pub periods: Vec<String>,
    /// One row each, top to bottom.
    pub tasks: Vec<Task>,
    /// (before, after): `after` starts when `before` ends.
    pub deps: Vec<(String, String)>,
}

const PERIOD_W: f32 = 56.0;
const ROW: f32 = 30.0;

/// Phases as banded rows, tasks as bars on the period grid, milestones as diamonds, and each
/// dependency an arrow from the end of one bar to the start of the next. Refused when a task
/// ends before it starts, runs past the last period, or a dependency names no task.
pub fn gantt(g: &Gantt) -> Result<Figure, String> {
    unique(g.tasks.iter().map(|t| &t.id))?;
    let span = g.periods.len() as f64;
    for t in &g.tasks {
        if t.end < t.start || t.start < 0.0 || t.end > span {
            return Err(format!("{} runs from {} to {}, outside 0 to {span} or backward", t.name, t.start, t.end));
        }
    }
    let find = |id: &str| g.tasks.iter().position(|t| t.id == id);
    let name_w = g.tasks.iter().map(|t| text_w(&t.name, 10.5, false)).chain(g.tasks.iter().map(|t| text_w(&upper(&t.phase), 9.0, true))).fold(120.0, f32::max) + 24.0;
    let x = |v: f64| name_w + v as f32 * PERIOD_W;
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    for (i, p) in g.periods.iter().enumerate() {
        blocks.push(text_block(format!("period-{i}"), Role::Band, r(x(i as f64), 0.0, PERIOD_W, 22.0), p, 9.0, true, Align::Middle, Tone::Weak, format!("Period {p}")));
    }
    let mut y = 30.0;
    let mut row_y = vec![0.0f32; g.tasks.len()];
    let mut phase = None;
    for (i, t) in g.tasks.iter().enumerate() {
        if phase != Some(&t.phase) {
            phase = Some(&t.phase);
            let at = r(0.0, y, x(span) + 8.0, 22.0);
            blocks.push(Block { source: crate::charts::element(t.lane_element.as_ref()), runs: vec![run(r(8.0, y, name_w - 16.0, 22.0), upper(&t.phase), 9.0, true, Align::Start, Tone::Strong)], depth: 1, ..block(format!("phase-{i}"), Role::Scope, Outline::Box, at, format!("Phase {}", t.phase)) });
            y += 26.0;
        }
        row_y[i] = y;
        let say = |v: f64| fmt_value(v);
        let when = if t.milestone { format!("at {} {}", g.periods.get(t.start as usize).map_or("end".into(), |p| p.clone()), say(t.start)) } else { format!("from period {} to {}, {} periods", say(t.start + 1.0), say(t.end), say(t.end - t.start)) };
        blocks.push(text_block(format!("name-{}", t.id), Role::Node, r(8.0, y, name_w - 16.0, ROW), &t.name, 10.5, t.focal, Align::Start, Tone::Strong, format!("{}{}, {when}{}", if t.milestone { "Milestone " } else { "Task " }, t.name, if t.focal { ", focal" } else { "" })));
        let mark = if t.milestone { r(x(t.start) - 8.0, y + 7.0, 16.0, 16.0) } else { r(x(t.start), y + 6.0, (x(t.end) - x(t.start)).max(4.0), ROW - 12.0) };
        blocks.push(Block { source: Source::Element(t.id.clone()), depth: 1, accent: t.focal, ..block(t.id.clone(), Role::Mark, if t.milestone { Outline::Diamond } else { Outline::Box }, mark, format!("Bar of {}", t.name)) });
        y += ROW;
    }
    // The period grid under the bars, from the header to the last row.
    for (i, p) in g.periods.iter().enumerate().skip(1) {
        wires.push(Wire { dashed: true, ..line(format!("grid-{i}"), vec![pt(x(i as f64), 24.0), pt(x(i as f64), y)], Head::None, format!("Start of {p}")) });
    }
    for (k, (a, b)) in g.deps.iter().enumerate() {
        let (Some(i), Some(j)) = (find(a), find(b)) else { return Err(format!("dependency {a} → {b} names a task that is not there")) };
        let (ta, tb) = (&g.tasks[i], &g.tasks[j]);
        let (ax, ay) = (x(if ta.milestone { ta.start } else { ta.end }) + if ta.milestone { 8.0 } else { 0.0 }, row_y[i] + ROW / 2.0);
        let (bx, by) = (x(tb.start) - if tb.milestone { 8.0 } else { 0.0 }, row_y[j] + ROW / 2.0);
        let points = if bx >= ax + 16.0 {
            vec![pt(ax, ay), pt(ax + 8.0, ay), pt(ax + 8.0, by), pt(bx, by)]
        } else {
            let mid = row_y[j] - 2.0;
            vec![pt(ax, ay), pt(ax + 8.0, ay), pt(ax + 8.0, mid), pt(bx - 10.0, mid), pt(bx - 10.0, by), pt(bx, by)]
        };
        wires.push(Wire { source: Source::Relationship(format!("{a}->{b}")), ..line(format!("dep-{k}"), points, Head::Arrow, format!("{} starts after {}", tb.name, ta.name)) });
    }
    let mut legend = vec![(Swatch::Mark(1), "a task: its bar runs from its start to its end".to_owned()), (Swatch::Line, "finish to start: the next task waits".into())];
    if g.tasks.iter().any(|t| t.milestone) {
        legend.push((Swatch::Mark(1), "a diamond: a milestone".into()));
    }
    if g.tasks.iter().any(|t| t.focal) {
        legend.push((Swatch::AccentBox, "the task that matters".into()));
    }
    let mut f = finish(Notation::Gantt, &g.title, blocks, wires, legend);
    budget(&mut f.notes, "tasks", g.tasks.len(), 20, "roll tasks up into phases");
    budget(&mut f.notes, "periods", g.periods.len(), 16, "use a coarser period");
    Ok(f)
}

// ---- Schedule network (#114) ----

/// One activity of a [`Network`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    /// Unique and not empty.
    pub id: String,
    /// What it is called.
    pub name: String,
    /// How long it takes: zero or more.
    pub days: f64,
    /// The activities it waits for, by id.
    pub after: Vec<String>,
}

/// Activities and what each waits for, for [`schedule_network`] and [`critical_path`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    /// The figure's title.
    pub title: String,
    /// In any order; [`critical_path`] answers by this index.
    pub activities: Vec<Activity>,
}

/// One activity's critical path figures, in days.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    /// The earliest it can start, counted from 0.
    pub early_start: f64,
    /// `early_start` plus its duration.
    pub early_finish: f64,
    /// The latest it can start without delaying the end.
    pub late_start: f64,
    /// The latest it can finish without delaying the end.
    pub late_finish: f64,
    /// `late_start` less `early_start`: how long it can slip without delaying the end.
    pub float: f64,
}

impl Times {
    /// Whether it has no float, so it is on the critical path.
    pub fn critical(&self) -> bool {
        self.float.abs() < 1e-9
    }
}

/// The critical path method: a forward pass for early dates, a backward pass for late ones;
/// total float is their difference. Refused for a cycle, a negative duration or an unknown
/// predecessor.
pub fn critical_path(n: &Network) -> Result<Vec<Times>, String> {
    unique(n.activities.iter().map(|a| &a.id))?;
    let idx = |id: &str| n.activities.iter().position(|a| a.id == id);
    let mut edges = Vec::new();
    for (j, a) in n.activities.iter().enumerate() {
        if a.days < 0.0 {
            return Err(format!("{} has a negative duration", a.name));
        }
        for p in &a.after {
            edges.push((idx(p).ok_or_else(|| format!("{} waits for {p}, which is not an activity", a.name))?, j));
        }
    }
    let (rank, back) = crate::kit::rank(n.activities.len(), &edges);
    if back.iter().any(|b| *b) {
        return Err("the activities wait for each other in a cycle".into());
    }
    let mut order: Vec<usize> = (0..n.activities.len()).collect();
    order.sort_by_key(|&i| (rank[i], i));
    let mut t = vec![Times::default(); n.activities.len()];
    for &j in &order {
        let es = edges.iter().filter(|e| e.1 == j).map(|e| t[e.0].early_finish).fold(0.0, f64::max);
        t[j].early_start = es;
        t[j].early_finish = es + n.activities[j].days;
    }
    let end = t.iter().map(|x| x.early_finish).fold(0.0, f64::max);
    for &j in order.iter().rev() {
        let lf = edges.iter().filter(|e| e.0 == j).map(|e| t[e.1].late_start).fold(end, f64::min);
        t[j].late_finish = lf;
        t[j].late_start = lf - n.activities[j].days;
        t[j].float = t[j].late_start - t[j].early_start;
    }
    Ok(t)
}

/// Activities on nodes, left to right by dependency, each with its duration, early and late
/// dates and float; the critical path (zero float) is the accent, nodes and arrows.
pub fn schedule_network(n: &Network) -> Result<Figure, String> {
    let times = critical_path(n)?;
    let idx = |id: &str| n.activities.iter().position(|a| a.id == id).unwrap_or(0);
    let edges: Vec<(usize, usize)> = n.activities.iter().enumerate().flat_map(|(j, a)| a.after.iter().map(move |p| (p.clone(), j))).map(|(p, j)| (idx(&p), j)).collect();
    let v = fmt_value;
    let lines: Vec<Vec<crate::kit::Line>> = n.activities.iter().zip(&times).map(|(a, t)| vec![
        ln(a.name.clone(), 11.0, true, Tone::Strong),
        ln(format!("{} d · ES {} · EF {}", v(a.days), v(t.early_start), v(t.early_finish)), 9.0, false, Tone::Weak),
        ln(format!("LS {} · LF {} · float {}", v(t.late_start), v(t.late_finish), v(t.float)), 9.0, false, if t.critical() { Tone::Strong } else { Tone::Weak }),
    ]).collect();
    let sizes: Vec<(f32, f32)> = lines.iter().map(|l| around(&Outline::Box, measure(l), (150.0, 60.0))).collect();
    let shapes = vec![Outline::Box; sizes.len()];
    let labels = vec![None; edges.len()];
    let laid = route(&Spec { sizes: &sizes, shapes: &shapes, edges: &edges, labels: &labels, lanes: None, lane_count: 0, pinned: &[], across: true });
    let mut blocks = Vec::new();
    for (i, a) in n.activities.iter().enumerate() {
        let t = times[i];
        blocks.push(Block { source: Source::Element(a.id.clone()), runs: centred(laid.at[i], &lines[i]), accent: t.critical(), ..block(a.id.clone(), Role::Node, Outline::Box, laid.at[i], format!("{}, {} days, early start {}, early finish {}, late start {}, late finish {}, float {}{}", a.name, v(a.days), v(t.early_start), v(t.early_finish), v(t.late_start), v(t.late_finish), v(t.float), if t.critical() { ", on the critical path" } else { "" })) });
    }
    let wires: Vec<Wire> = edges.iter().enumerate().map(|(e, &(a, b))| {
        let crit = times[a].critical() && times[b].critical() && (times[a].early_finish - times[b].early_start).abs() < 1e-9;
        Wire { source: Source::Relationship(format!("{}->{}", n.activities[a].id, n.activities[b].id)), accent: crit, ..line(format!("{}->{}", n.activities[a].id, n.activities[b].id), laid.routes[e].clone(), Head::Arrow, format!("{} waits for {}{}", n.activities[b].name, n.activities[a].name, if crit { ", critical" } else { "" })) }
    }).collect();
    let end = times.iter().map(|t| t.early_finish).fold(0.0, f64::max);
    let legend = vec![(Swatch::Box, format!("an activity: duration, early and late start and finish, float (days); the project takes {} days", v(end))), (Swatch::Line, "waits for".into()), (Swatch::AccentBox, "the critical path: zero float, any delay delays the end".into())];
    let mut f = finish(Notation::ScheduleNetwork, &n.title, blocks, wires, legend);
    budget(&mut f.notes, "activities", n.activities.len(), 14, "roll activities up");
    Ok(f)
}

// ---- Steps (#117) ----

/// Numbered stages, for [`steps`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    /// The figure's title.
    pub title: String,
    /// (title, note) in order.
    pub steps: Vec<(String, String)>,
    /// The step under way: those before it are done.
    pub current: Option<usize>,
}

/// Numbered circles on one rail, each named under it: done ones filled, the current one the
/// accent, those to come plain.
pub fn steps(s: &Steps) -> Result<Figure, String> {
    if s.steps.is_empty() {
        return Err("steps need at least one step".into());
    }
    let lines: Vec<Vec<crate::kit::Line>> = s.steps.iter().map(|(t, n)| titled(t, 16, n)).collect();
    let col: Vec<f32> = lines.iter().map(|l| measure(l).0.max(90.0) + 32.0).collect();
    let (d, mut x) = (40.0f32, 0.0f32);
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    let mut centres = Vec::new();
    for (i, (t, n)) in s.steps.iter().enumerate() {
        let cx = x + col[i] / 2.0;
        centres.push(cx);
        let state = match s.current {
            Some(c) if i < c => "done",
            Some(c) if i == c => "under way",
            Some(_) => "to come",
            None => "",
        };
        let circle = r(cx - d / 2.0, 0.0, d, d);
        blocks.push(Block { runs: centred(circle, &[ln((i + 1).to_string(), 12.0, true, Tone::Strong)]), depth: if state == "done" { 1 } else { 0 }, accent: state == "under way", ..block(format!("step-{i}"), Role::Node, Outline::Ellipse, circle, format!("Step {} of {}, {t}{}{}", i + 1, s.steps.len(), if n.is_empty() { String::new() } else { format!(", {n}") }, if state.is_empty() { String::new() } else { format!(", {state}") })) });
        let (w, h) = measure(&lines[i]);
        let label = r(cx - w / 2.0 - 4.0, d + 10.0, w + 8.0, h + 4.0);
        blocks.push(Block { runs: centred(label, &lines[i]), ..block(format!("label-{i}"), Role::Band, Outline::Text, label, t.clone()) });
        x += col[i];
    }
    for i in 1..centres.len() {
        let done = s.current.is_some_and(|c| i <= c);
        wires.push(Wire { dashed: !done, ..line(format!("rail-{i}"), vec![pt(centres[i - 1] + d / 2.0, d / 2.0), pt(centres[i] - d / 2.0, d / 2.0)], Head::None, format!("From step {i} to step {}", i + 1)) });
    }
    let mut legend = vec![(Swatch::StrongBox, "done".to_owned()), (Swatch::Box, "to come".into()), (Swatch::Dashed, "the rail still ahead".into())];
    if s.current.is_some() {
        legend.push((Swatch::AccentBox, "the step under way".into()));
    }
    let mut f = finish(Notation::Steps, &s.title, blocks, wires, legend);
    budget(&mut f.notes, "steps", s.steps.len(), 7, "group steps into stages");
    Ok(f)
}

// ---- Git graph (#118) ----

/// One commit of a [`GitGraph`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commit {
    /// Unique and not empty; drawn before the message.
    pub id: String,
    /// The branch it is on, as [`GitGraph::branches`] names it.
    pub branch: String,
    /// What it says.
    pub message: String,
    /// Its parents, by id; the first is the branch it continues.
    pub parents: Vec<String>,
    /// Its tag; empty for none.
    pub tag: String,
    /// The commit that matters: in the accent.
    pub focal: bool,
}

/// Commits on their branches, for [`git_graph`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitGraph {
    /// The figure's title.
    pub title: String,
    /// Branch names, left to right.
    pub branches: Vec<String>,
    /// Oldest first.
    pub commits: Vec<Commit>,
}

const LANE_W: f32 = 30.0;
const COMMIT_H: f32 = 34.0;

/// `git log --graph` turned upright: one row per commit, oldest at the top, one lane per
/// branch, the message and tag beside the lanes. A branch leaves its parent sideways on the
/// parent's row; a merge comes in sideways just above the merge commit. Refused when a parent
/// is not an earlier commit or a branch is not listed.
pub fn git_graph(g: &GitGraph) -> Result<Figure, String> {
    unique(g.commits.iter().map(|c| &c.id))?;
    let lane = |b: &str| g.branches.iter().position(|x| x == b);
    let mut lanes = Vec::new();
    for (i, c) in g.commits.iter().enumerate() {
        lanes.push(lane(&c.branch).ok_or_else(|| format!("{} is on branch {}, which is not listed", c.id, c.branch))?);
        for p in &c.parents {
            if !g.commits[..i].iter().any(|q| q.id == *p) {
                return Err(format!("{} has parent {p}, which is not an earlier commit", c.id));
            }
        }
    }
    let head = 28.0;
    let cx = |l: usize| 16.0 + l as f32 * LANE_W;
    let cy = |i: usize| head + 14.0 + i as f32 * COMMIT_H;
    let text_x = cx(g.branches.len()) + 10.0;
    let mut blocks = Vec::new();
    let names = g.branches.join(", ");
    let header = r(0.0, 0.0, text_w(&format!("BRANCHES: {}", upper(&names)), 9.0, true) + 8.0, 20.0);
    blocks.push(text_block("branches", Role::Band, header, &format!("BRANCHES: {}", upper(&names)), 9.0, true, Align::Start, Tone::Weak, format!("Branches, left to right: {names}")));
    let mut wires = Vec::new();
    for (i, c) in g.commits.iter().enumerate() {
        let (x, y) = (cx(lanes[i]), cy(i));
        let dot = r(x - 7.0, y - 7.0, 14.0, 14.0);
        let merge = c.parents.len() > 1;
        blocks.push(Block { source: Source::Element(c.id.clone()), depth: if merge { 0 } else { 1 }, accent: c.focal, ..block(c.id.clone(), Role::Node, Outline::Ellipse, dot, format!("Commit {} on {}: {}{}{}{}", c.id, c.branch, c.message, if merge { format!(", merges {}", c.parents[1..].join(", ")) } else { String::new() }, if c.tag.is_empty() { String::new() } else { format!(", tagged {}", c.tag) }, if c.focal { ", focal" } else { "" })) });
        let msg = format!("{} {}", c.id, c.message);
        let mw = text_w(&msg, 10.0, c.focal) + 6.0;
        blocks.push(Block { runs: vec![run(r(text_x, y - 9.0, mw, 18.0), msg.clone(), 10.0, c.focal, Align::Start, Tone::Strong)], ..block(format!("msg-{}", c.id), Role::Band, Outline::Text, r(text_x, y - 9.0, mw, 18.0), format!("Message of {}", c.id)) });
        if !c.tag.is_empty() {
            let tw = label_w(&c.tag);
            let at = r(text_x + mw + 8.0, y - LABEL_H / 2.0, tw, LABEL_H);
            blocks.push(Block { runs: vec![run(at, c.tag.clone(), 9.0, true, Align::Middle, Tone::Strong)], depth: 2, ..block(format!("tag-{}", c.id), Role::Band, Outline::Pill, at, format!("Tag {} on {}", c.tag, c.id)) });
        }
        for (k, p) in c.parents.iter().enumerate() {
            let j = g.commits.iter().position(|q| q.id == *p).unwrap_or(0);
            let (px, py) = (cx(lanes[j]), cy(j));
            let points = if lanes[j] == lanes[i] {
                vec![pt(px, py + 7.0), pt(x, y - 7.0)]
            } else if k == 0 {
                // Branching off: sideways on the parent's row, then down the new lane.
                vec![pt(px + if x > px { 7.0 } else { -7.0 }, py), pt(x, py), pt(x, y - 7.0)]
            } else {
                // Merging in: down the merged lane, sideways just above the merge.
                vec![pt(px, py + 7.0), pt(px, y - COMMIT_H / 2.0), pt(x, y - COMMIT_H / 2.0), pt(x, y - 7.0)]
            };
            wires.push(Wire { source: Source::Relationship(format!("{p}->{}", c.id)), accent: c.focal && k > 0, ..line(format!("{p}->{}", c.id), points, Head::None, format!("{} {} {p}", c.id, if k == 0 { "follows" } else { "merges" })) });
        }
    }
    let mut legend = vec![(Swatch::StrongBox, "a commit, on its branch's lane".to_owned()), (Swatch::Box, "a merge commit".into()), (Swatch::Line, "parent to child; sideways where a branch leaves or merges".into())];
    if g.commits.iter().any(|c| c.focal) {
        legend.push((Swatch::AccentBox, "the commit that matters".into()));
    }
    let mut f = finish(Notation::GitGraph, &g.title, blocks, wires, legend);
    budget(&mut f.notes, "branches", g.branches.len(), 5, "show the branches that matter");
    budget(&mut f.notes, "commits", g.commits.len(), 20, "squash or show a range");
    Ok(f)
}

// ---- User journey (#119) ----

/// One moment of a [`Journey`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// The stage it is in; neighbours with the same stage share a banner.
    pub stage: String,
    /// What the persona does.
    pub action: String,
    /// From −2 (angry) to 2 (delighted).
    pub feeling: i8,
    /// A pain point or a quote.
    pub note: String,
    /// The moment that matters: in the accent.
    pub focal: bool,
}

/// One persona's moments and feelings, for [`user_journey`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journey {
    /// The figure's title.
    pub title: String,
    /// Whose journey it is.
    pub persona: String,
    /// In order, left to right.
    pub moments: Vec<Moment>,
}

const FEELINGS: [&str; 5] = ["angry", "frustrated", "neutral", "happy", "delighted"];

/// Stages as banners over their moments, one action card per moment, the feeling under each
/// as a point on a five-level scale (named at the left) joined by a line, and pain points under
/// the scale. Refused for a feeling outside −2..2.
pub fn user_journey(j: &Journey) -> Result<Figure, String> {
    if let Some(m) = j.moments.iter().find(|m| !(-2..=2).contains(&m.feeling)) {
        return Err(format!("{} feels {}, outside −2 to 2", m.action, m.feeling));
    }
    let left = FEELINGS.iter().map(|f| text_w(&upper(f), 8.5, true)).fold(0.0, f32::max) + 24.0;
    let lines: Vec<Vec<crate::kit::Line>> = j.moments.iter().map(|m| titled(&m.action, 16, "")).collect();
    let w = lines.iter().map(|l| measure(l).0 + 28.0).fold(140.0, f32::max);
    let card_h = lines.iter().map(|l| measure(l).1 + 16.0).fold(44.0, f32::max);
    let x = |i: usize| left + i as f32 * (w + 12.0);
    let mut blocks = Vec::new();
    let mut wires = Vec::new();
    let persona = format!("PERSONA: {}", upper(&j.persona));
    blocks.push(text_block("persona", Role::Band, r(0.0, 0.0, text_w(&persona, 9.0, true) + 8.0, 18.0), &persona, 9.0, true, Align::Start, Tone::Weak, format!("Persona {}", j.persona)));
    let mut i = 0;
    while i < j.moments.len() {
        let stage = &j.moments[i].stage;
        let n = j.moments[i..].iter().take_while(|m| m.stage == *stage).count();
        let at = r(x(i), 26.0, n as f32 * (w + 12.0) - 12.0, 26.0);
        blocks.push(Block { runs: vec![run(r(at.x + 8.0, at.y, at.w - 16.0, at.h), upper(stage), 9.5, true, Align::Middle, Tone::Strong)], depth: 1, ..block(format!("stage-{i}"), Role::Band, Outline::Box, at, format!("Stage {stage}, {n} moments")) });
        i += n;
    }
    let card_y = 62.0;
    let scale_y = card_y + card_h + 28.0;
    let level_y = |f: i8| scale_y + (2 - f) as f32 * 24.0;
    for (k, name) in FEELINGS.iter().enumerate().rev() {
        let f = k as i8 - 2;
        blocks.push(text_block(format!("feeling-{f}"), Role::Band, r(0.0, level_y(f) - 8.0, left - 12.0, 16.0), &upper(name), 8.5, true, Align::End, Tone::Weak, format!("Feeling {name}")));
    }
    wires.push(Wire { dashed: true, ..line("neutral", vec![pt(left - 6.0, level_y(0)), pt(x(j.moments.len()) - 6.0, level_y(0))], Head::None, "Neutral") });
    let mut path = Vec::new();
    let note_y = level_y(-2) + 24.0;
    for (i, m) in j.moments.iter().enumerate() {
        let card = r(x(i), card_y, w, card_h);
        let feel = FEELINGS[(m.feeling + 2) as usize];
        blocks.push(Block { runs: centred(card, &lines[i]), accent: m.focal, ..block(format!("moment-{i}"), Role::Node, Outline::Box, card, format!("{}: {}, feels {feel}{}{}", m.stage, m.action, if m.note.is_empty() { String::new() } else { format!(", {}", m.note) }, if m.focal { ", focal" } else { "" })) });
        let c = pt(x(i) + w / 2.0, level_y(m.feeling));
        path.push(c);
        blocks.push(Block { depth: if m.feeling < 0 { 0 } else { 2 }, accent: m.focal, ..block(format!("dot-{i}"), Role::Mark, Outline::Ellipse, r(c.x - 6.0, c.y - 6.0, 12.0, 12.0), format!("{} feels {feel}", m.action)) });
        if !m.note.is_empty() {
            let nl: Vec<crate::kit::Line> = crate::architecture::wrap(&m.note, 18).into_iter().map(|l| ln(l, 9.5, false, if m.feeling < 0 { Tone::Warn } else { Tone::Weak })).collect();
            let (tw, th) = measure(&nl);
            let at = r(x(i) + (w - tw) / 2.0 - 4.0, note_y, tw + 8.0, th + 4.0);
            blocks.push(Block { runs: centred(at, &nl), ..block(format!("note-{i}"), Role::Band, Outline::Text, at, format!("{} at {}", if m.feeling < 0 { "Pain point" } else { "Note" }, m.action)) });
        }
    }
    wires.push(line("feeling", path, Head::None, "Feeling across the journey"));
    let mut legend = vec![(Swatch::Line, "how the persona feels at each moment, on the scale at the left".to_owned()), (Swatch::Mark(0), "a moment below neutral: its pain point is under it in the warning colour".into())];
    if j.moments.iter().any(|m| m.focal) {
        legend.push((Swatch::AccentBox, "the moment that matters".into()));
    }
    let mut f = finish(Notation::UserJourney, &j.title, blocks, wires, legend);
    budget(&mut f.notes, "moments", j.moments.len(), 10, "split the journey");
    Ok(f)
}

// ---- Fixtures ----

/// A product's year.
pub fn product_year() -> Timeline {
    let e = |at: f64, when: &str, title: &str, note: &str| Event { at, when: when.into(), title: title.into(), note: note.into(), focal: false, element: None };
    let mut events = vec![e(0.5, "Jan", "Beta opens", "200 teams"), e(2.0, "Mar", "Pricing launched", ""), e(3.2, "Apr", "SOC 2 audit", ""), e(5.5, "Jun", "1.0 released", "general availability"), e(8.0, "Sep", "EU region", ""), e(10.5, "Nov", "Mobile app", "")];
    events[3].focal = true;
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    Timeline { title: "Product year".into(), from: 0.0, to: 12.0, ticks: months.iter().enumerate().map(|(i, m)| (i as f64, (*m).to_owned())).collect(), events }
}

/// A website relaunch over ten weeks.
pub fn relaunch() -> Gantt {
    let t = |id: &str, phase: &str, name: &str, start: f64, end: f64| Task { id: id.into(), phase: phase.into(), name: name.into(), start, end, milestone: false, focal: false, lane_element: None };
    let mut tasks = vec![
        t("research", "Discover", "User research", 0.0, 2.0),
        t("ia", "Discover", "Information architecture", 1.0, 3.0),
        t("design", "Build", "Visual design", 3.0, 5.0),
        t("build", "Build", "Front-end build", 4.0, 8.0),
        t("content", "Build", "Content migration", 5.0, 8.0),
        t("qa", "Launch", "Testing", 8.0, 9.0),
        t("live", "Launch", "Go live", 9.0, 9.0),
    ];
    tasks[6].milestone = true;
    tasks[3].focal = true;
    let deps = [("research", "design"), ("ia", "design"), ("design", "build"), ("build", "qa"), ("content", "qa"), ("qa", "live")].iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
    Gantt { title: "Website relaunch".into(), periods: (1..=10).map(|w| format!("W{w}")).collect(), tasks, deps }
}

/// Building a small house extension.
pub fn extension() -> Network {
    let a = |id: &str, name: &str, days: f64, after: &[&str]| Activity { id: id.into(), name: name.into(), days, after: after.iter().map(|x| (*x).into()).collect() };
    Network {
        title: "House extension schedule".into(),
        activities: vec![
            a("permit", "Permit", 10.0, &[]),
            a("order", "Order materials", 4.0, &[]),
            a("found", "Foundations", 6.0, &["permit"]),
            a("frame", "Frame", 8.0, &["found", "order"]),
            a("wiring", "Wiring", 3.0, &["frame"]),
            a("roof", "Roof", 5.0, &["frame"]),
            a("finish", "Finishing", 4.0, &["wiring", "roof"]),
        ],
    }
}

/// Setting up an account, step three under way.
pub fn account_setup() -> Steps {
    let s = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    Steps { title: "Account setup".into(), steps: vec![s("Create account", ""), s("Verify email", ""), s("Invite your team", "optional"), s("Connect data", ""), s("First report", "")], current: Some(2) }
}

/// A release branch with a hotfix.
pub fn release_history() -> GitGraph {
    let c = |id: &str, branch: &str, message: &str, parents: &[&str], tag: &str| Commit { id: id.into(), branch: branch.into(), message: message.into(), parents: parents.iter().map(|p| (*p).into()).collect(), tag: tag.into(), focal: false };
    let mut commits = vec![
        c("a1f", "main", "Initial commit", &[], ""),
        c("b27", "main", "Add login", &["a1f"], ""),
        c("c3d", "feature", "Start search", &["b27"], ""),
        c("d44", "main", "Fix typo", &["b27"], ""),
        c("e59", "feature", "Search filters", &["c3d"], ""),
        c("f6a", "main", "Merge search", &["d44", "e59"], "v1.0"),
        c("071", "hotfix", "Patch session bug", &["f6a"], ""),
        c("182", "main", "Merge hotfix", &["f6a", "071"], "v1.0.1"),
    ];
    commits[5].focal = true;
    GitGraph { title: "Release history".into(), branches: vec!["main".into(), "feature".into(), "hotfix".into()], commits }
}

/// Renting a car.
pub fn car_rental() -> Journey {
    let m = |stage: &str, action: &str, feeling: i8, note: &str| Moment { stage: stage.into(), action: action.into(), feeling, note: note.into(), focal: false };
    let mut moments = vec![
        m("Plan", "Compare prices", 1, ""),
        m("Plan", "Book online", 1, ""),
        m("Pick up", "Queue at desk", -2, "40 minutes, one clerk"),
        m("Pick up", "Get the keys", 0, ""),
        m("Drive", "Drive away", 2, ""),
        m("Return", "Return the car", -1, "fuel charge surprise"),
    ];
    moments[2].focal = true;
    Journey { title: "Renting a car".into(), persona: "Business traveller".into(), moments }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::{assert_clean, meets};

    #[test]
    fn an_event_carries_its_element() {
        let mut t = product_year();
        t.events[3].element = Some("urn:ga".into());
        let f = timeline(&t).unwrap();
        for id in ["event-3", "dot-3"] {
            assert_eq!(f.block(id).unwrap().source, Source::Element("urn:ga".into()));
        }
        assert_eq!(f.block("event-0").unwrap().source, Source::ViewOnly);
    }

    #[test]
    fn a_lane_carries_its_element() {
        let mut g = relaunch();
        g.tasks[2].lane_element = Some("urn:build".into()); // first task of the Build lane
        let f = gantt(&g).unwrap();
        assert_eq!(f.block("phase-2").unwrap().source, Source::Element("urn:build".into()));
        assert_eq!(f.block("phase-0").unwrap().source, Source::ViewOnly);
    }

    fn all() -> Vec<Figure> {
        vec![
            timeline(&product_year()).unwrap(),
            gantt(&relaunch()).unwrap(),
            schedule_network(&extension()).unwrap(),
            steps(&account_setup()).unwrap(),
            git_graph(&release_history()).unwrap(),
            user_journey(&car_rental()).unwrap(),
        ]
    }

    #[test]
    fn planning_figures_are_clean_and_within_budget() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
        // Timeline cards never meet, on either side, and no stem crosses a tick label.
        let t = timeline(&product_year()).unwrap();
        for b in t.blocks.iter().filter(|b| b.id.starts_with("tick-")) {
            for s in t.wires.iter().filter(|w| w.id.starts_with("stem-")) {
                assert!(!crate::kit::hits(s.points[0], s.points[1], &b.rect), "{} crosses {}", s.name, b.name);
            }
        }
        let cards: Vec<_> = t.blocks.iter().filter(|b| b.id.starts_with("event-")).collect();
        for (i, a) in cards.iter().enumerate() {
            for b in &cards[i + 1..] {
                assert!(!meets(&a.rect, &b.rect));
            }
        }
    }

    /// Events on one date (EuroCom has three initiatives starting 2018-01-02) used to search for
    /// a free tier forever; they now finish, cards apart, with the crossing noted.
    #[test]
    fn events_on_one_date_are_placed_and_noted() {
        let e = |title: &str| Event { at: 1.0, when: "2 Jan 2018".into(), title: title.into(), note: String::new(), focal: false, element: None };
        let t = timeline(&Timeline { title: "Same day".into(), from: 0.0, to: 4.0, ticks: Vec::new(), events: ["A", "B", "C", "D", "E"].map(e).to_vec() }).unwrap();
        let cards: Vec<_> = t.blocks.iter().filter(|b| b.id.starts_with("event-")).collect();
        assert_eq!(cards.len(), 5);
        for (i, a) in cards.iter().enumerate() {
            for b in &cards[i + 1..] {
                assert!(!meets(&a.rect, &b.rect), "{} meets {}", a.name, b.name);
            }
        }
        assert!(t.notes.iter().any(|n| n.contains("too close")), "{:?}", t.notes);
    }

    #[test]
    fn the_critical_path_has_zero_float() {
        let t = critical_path(&extension()).unwrap();
        // Permit 10 → foundations 6 → frame 8 → roof 5 → finishing 4 = 33 days.
        assert_eq!(t[6].early_finish, 33.0);
        let critical: Vec<bool> = t.iter().map(|x| x.critical()).collect();
        assert_eq!(critical, vec![true, false, true, true, false, true, true]);
        assert_eq!(t[1].float, 12.0, "materials can slip 12 days");
        assert_eq!(t[4].float, 2.0, "wiring can slip 2");
        let mut cycle = extension();
        cycle.activities[0].after.push("finish".into());
        assert!(critical_path(&cycle).is_err());
        let f = schedule_network(&extension()).unwrap();
        assert!(f.block("roof").unwrap().accent && !f.block("wiring").unwrap().accent);
    }

    #[test]
    fn time_marks_say_where_they_are() {
        let g = gantt(&relaunch()).unwrap();
        assert!(g.blocks.iter().any(|b| b.name == "Task Front-end build, from period 5 to 8, 4 periods, focal"));
        assert_eq!(g.block("live").unwrap().shape, Outline::Diamond);
        let mut bad = relaunch();
        bad.tasks[0].end = 12.0;
        assert!(gantt(&bad).is_err());
        let s = steps(&account_setup()).unwrap();
        assert!(s.block("step-2").unwrap().accent && s.block("step-0").unwrap().name.ends_with("done"));
        let gg = git_graph(&release_history()).unwrap();
        assert!(gg.block("f6a").unwrap().name.contains("merges e59, tagged v1.0"));
        let mut orphan = release_history();
        orphan.commits[1].parents = vec!["zzz".into()];
        assert!(git_graph(&orphan).is_err());
        let j = user_journey(&car_rental()).unwrap();
        assert!(j.block("dot-2").unwrap().rect.y > j.block("dot-4").unwrap().rect.y, "angry is lower than delighted");
    }
}
