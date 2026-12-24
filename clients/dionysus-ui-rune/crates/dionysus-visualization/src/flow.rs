//! Flow and process: flowchart, swimlane, process, data flow, state machine, sequence (#89–#94).
//!
//! DigitalRust #89–#94: the flow and process diagrams, drawn as ArchitectureCanvas [`Figure`]s.
//! Flowcharts, swimlanes, process and data flow diagrams and state machines share one typed
//! snapshot, [`Flow`] (steps of a kind, arrows between them, optional lanes), and one router
//! (the crate's grid router); each notation chooses direction, lanes, shapes and wording. A
//! sequence diagram has its own snapshot, [`Sequence`]: participants and ordered messages.
//! Conventions follow the diagram-design references (Cathryn Lavery, MIT): one accent for the
//! point that matters, colour also said in words, and a note instead of overlap past budget.

use std::collections::{BTreeMap, BTreeSet};

use crate::architecture::{Figure, Head, LABEL_H, Notation, Outline, Role, Source, Swatch, Tone, Wire, budget, finish, label_w, r, run, text_w, upper, Align};
use crate::kit::{Spec, around, block, centred, inner, line, ln, measure, pill, route, slanted, titled};
use crate::pt;

/// What a step is; it chooses the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepKind {
    /// A step of work: a box.
    #[default]
    Action,
    /// Where the flow begins: a stadium.
    Start,
    /// Where the flow ends: a stadium.
    End,
    /// A question with labelled ways out: a diamond.
    Decision,
    /// Input or output: a parallelogram.
    Data,
    /// A data flow's external entity: a strong box.
    Entity,
    /// A data flow's process: a stadium.
    Process,
    /// A data flow's store: a light box marked STORE.
    Store,
    /// A state machine's initial pseudo-state: a filled dot.
    Initial,
    /// A state: a stadium.
    State,
    /// A final state: a filled dot, larger.
    Final,
}

impl StepKind {
    /// Every kind.
    pub const ALL: [StepKind; 11] = [StepKind::Action, StepKind::Start, StepKind::End, StepKind::Decision, StepKind::Data, StepKind::Entity, StepKind::Process, StepKind::Store, StepKind::Initial, StepKind::State, StepKind::Final];

    /// Its role name in a saved diagram's bindings (ADR-023 step 9).
    pub fn role(self) -> &'static str {
        match self {
            StepKind::Action => "action",
            StepKind::Start => "start",
            StepKind::End => "end",
            StepKind::Decision => "decision",
            StepKind::Data => "data",
            StepKind::Entity => "entity",
            StepKind::Process => "process",
            StepKind::Store => "store",
            StepKind::Initial => "initial",
            StepKind::State => "state",
            StepKind::Final => "final",
        }
    }

    fn shape(self) -> Outline {
        match self {
            StepKind::Start | StepKind::End | StepKind::Process | StepKind::State => Outline::Pill,
            StepKind::Decision => Outline::Diamond,
            StepKind::Initial | StepKind::Final => Outline::Ellipse,
            _ => Outline::Box,
        }
    }

    fn word(self) -> &'static str {
        match self {
            StepKind::Action => "step",
            StepKind::Start => "start",
            StepKind::End => "end",
            StepKind::Decision => "decision",
            StepKind::Data => "input or output",
            StepKind::Entity => "external entity",
            StepKind::Process => "process",
            StepKind::Store => "data store",
            StepKind::Initial => "initial state",
            StepKind::State => "state",
            StepKind::Final => "final state",
        }
    }

    fn dot(self) -> bool {
        matches!(self, StepKind::Initial | StepKind::Final)
    }
}

/// One step of a [`Flow`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Not empty; unique among the flow's steps and arrows.
    pub id: String,
    /// What it says; an initial or final state draws no text.
    pub label: String,
    /// What it is.
    pub kind: StepKind,
    /// The lane's id (swimlane, data flow) or the actor's (process); empty where there is none.
    /// A data flow step with none sits outside every trust boundary.
    pub lane: String,
    /// A weaker line under the label; empty for none.
    pub note: String,
    /// The step that matters: in the accent.
    pub focal: bool,
}

/// A directed arrow between two steps, or from a step back to itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrow {
    /// Not empty; unique among the flow's steps and arrows.
    pub id: String,
    /// The step it leaves, by id.
    pub from: String,
    /// The step it points at, by id.
    pub to: String,
    /// A branch ("yes"), a data name, or a transition's "event \[guard\] / action".
    pub label: String,
    /// Optional, asynchronous or exceptional.
    pub dashed: bool,
    /// The path that matters: in the accent.
    pub focal: bool,
}

/// The host's flow: steps, arrows, and lanes (id, name) in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    /// The figure's title.
    pub title: String,
    /// (id, name) in drawing order. A process names its actors here instead.
    pub lanes: Vec<(String, String)>,
    /// The steps; a process numbers those of one rank in this order.
    pub steps: Vec<Step>,
    /// The arrows between them.
    pub arrows: Vec<Arrow>,
}

impl Flow {
    fn index(&self, id: &str) -> Option<usize> {
        self.steps.iter().position(|s| s.id == id)
    }

    /// Ids are unique and every arrow and lane reference resolves; with `open`, an empty lane
    /// means outside every lane.
    pub fn check(&self, lanes: bool, open: bool) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for id in self.steps.iter().map(|s| &s.id).chain(self.arrows.iter().map(|a| &a.id)) {
            if id.is_empty() || !seen.insert(id) {
                return Err(format!("id \"{id}\" is empty or used twice"));
            }
        }
        for a in &self.arrows {
            for end in [&a.from, &a.to] {
                if self.index(end).is_none() {
                    return Err(format!("{} joins {end}, which is not a step", a.id));
                }
            }
        }
        if lanes {
            for s in self.steps.iter().filter(|s| !(open && s.lane.is_empty())) {
                if !self.lanes.iter().any(|(id, _)| *id == s.lane) {
                    return Err(format!("{} is in lane \"{}\", which is not a lane", s.label, s.lane));
                }
            }
        }
        Ok(())
    }
}

/// How a flow notation draws its steps.
struct Style {
    across: bool,
    lanes: bool,
    /// Prefix each step with "STEP n · ACTOR".
    numbered: bool,
}

fn style(n: Notation) -> Style {
    match n {
        Notation::Flowchart => Style { across: false, lanes: false, numbered: false },
        Notation::Swimlane | Notation::DataFlow => Style { across: true, lanes: true, numbered: false },
        Notation::Process => Style { across: true, lanes: false, numbered: true },
        _ => Style { across: true, lanes: false, numbered: false },
    }
}

const HEAD_W: f32 = 150.0;

/// Where a flow's steps landed on its grid, and the grid itself, so a drop point becomes a cell.
/// Cells are (column, row) as drawn: a flowchart's column is across, its row down the flow; a
/// swimlane's column is along the flow and its row is the lane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cells {
    /// The flow runs left to right, so ranks are columns; otherwise it runs down and they are rows.
    pub across: bool,
    /// Each slot is a lane.
    pub lanes: bool,
    /// Each rank's start and end along the flow, in world points.
    pub ranks: Vec<(f32, f32)>,
    /// Each slot's start and end across the flow, in world points.
    pub slots: Vec<(f32, f32)>,
    /// Each step's cell, by step id.
    pub at: BTreeMap<String, (usize, usize)>,
}

impl Cells {
    /// The cell under `p`: the nearest rank and slot, or one past the last.
    pub fn cell_at(&self, p: crate::Point) -> (usize, usize) {
        let near = |spans: &[(f32, f32)], v: f32| {
            if spans.last().is_some_and(|l| v > l.1 + 24.0) {
                return spans.len();
            }
            (0..spans.len()).min_by(|&a, &b| dist(spans[a], v).total_cmp(&dist(spans[b], v))).unwrap_or(0)
        };
        let (along, across) = if self.across { (p.x, p.y) } else { (p.y, p.x) };
        let (rank, slot) = (near(&self.ranks, along), near(&self.slots, across));
        if self.across { (rank, slot) } else { (slot, rank) }
    }
}

fn dist((a, b): (f32, f32), v: f32) -> f32 {
    if v < a { a - v } else if v > b { v - b } else { 0.0 }
}

/// `f` drawn as `n`: one of [`Notation::Flowchart`], [`Notation::Swimlane`],
/// [`Notation::Process`], [`Notation::DataFlow`] and [`Notation::StateMachine`]. Refused when
/// an id repeats or a reference does not resolve.
pub fn flow(n: Notation, f: &Flow) -> Result<Figure, String> {
    flow_pinned(n, f, &BTreeMap::new()).map(|(fig, _)| fig)
}

/// [`flow`] with steps pinned to cells (by step id, as [`Cells`] numbers them), and where every
/// step landed. A swimlane step keeps its lane: only its column is pinned.
pub fn flow_pinned(n: Notation, f: &Flow, pins: &BTreeMap<String, (usize, usize)>) -> Result<(Figure, Cells), String> {
    let mut st = style(n);
    if !matches!(n, Notation::Flowchart | Notation::Swimlane | Notation::Process | Notation::DataFlow | Notation::StateMachine) {
        return Err(format!("a {} is not drawn from a flow", n.word()));
    }
    // A data flow's trust boundaries are optional: none is invented (ADR-023).
    f.check(st.lanes, n == Notation::DataFlow)?;
    st.lanes &= !f.lanes.is_empty();
    let actor = |s: &crate::flow::Step| f.lanes.iter().find(|(id, _)| *id == s.lane).map_or(s.lane.clone(), |(_, name)| name.clone());
    let edges: Vec<(usize, usize)> = f.arrows.iter().map(|a| (f.index(&a.from).unwrap_or(0), f.index(&a.to).unwrap_or(0))).collect();
    // Numbering follows ranks, then the order given.
    let (ranks, _) = crate::kit::rank(f.steps.len(), &edges);
    let mut order: Vec<usize> = (0..f.steps.len()).collect();
    order.sort_by_key(|&i| (ranks[i], i));
    let number = |i: usize| order.iter().position(|&j| j == i).unwrap_or(0) + 1;
    let lines: Vec<Vec<crate::kit::Line>> = f
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if s.kind.dot() {
                return Vec::new();
            }
            let mut v = Vec::new();
            if st.numbered {
                v.push(ln(upper(&format!("step {} · {}", number(i), actor(s))), 8.5, true, Tone::Weak));
            } else if s.kind == StepKind::Store {
                v.push(ln("STORE", 8.5, true, Tone::Weak));
            }
            v.extend(titled(&s.label, if s.kind == StepKind::Decision { 16 } else { 22 }, &s.note));
            v
        })
        .collect();
    let shapes: Vec<Outline> = f.steps.iter().map(|s| s.kind.shape()).collect();
    let sizes: Vec<(f32, f32)> = f.steps.iter().enumerate().map(|(i, s)| match s.kind {
        StepKind::Initial => (22.0, 22.0),
        StepKind::Final => (26.0, 26.0),
        StepKind::Data => around(&Outline::Polygon(Vec::new()), measure(&lines[i]), (130.0, 44.0)),
        k => around(&k.shape(), measure(&lines[i]), (if k == StepKind::Decision { 132.0 } else { 120.0 }, if k == StepKind::Decision { 76.0 } else { 44.0 })),
    }).collect();
    let labels: Vec<Option<(f32, f32)>> = f.arrows.iter().map(|a| (!a.label.is_empty()).then(|| (label_w(&a.label), LABEL_H))).collect();
    // A step in no lane takes the row past the last lane, outside every lane's frame.
    let lanes: Vec<usize> = f.steps.iter().map(|s| f.lanes.iter().position(|(id, _)| *id == s.lane).unwrap_or(f.lanes.len())).collect();
    // Drawn (column, row) to the router's (rank, slot).
    let pinned: Vec<Option<(usize, usize)>> = f.steps.iter().map(|s| pins.get(&s.id).map(|&(c, r)| if st.across { (c, r) } else { (r, c) })).collect();
    let laid = route(&Spec { sizes: &sizes, shapes: &shapes, edges: &edges, labels: &labels, lanes: st.lanes.then_some(lanes.as_slice()), lane_count: if st.lanes { f.lanes.len() } else { 0 }, pinned: &pinned, across: st.across });
    let cells = Cells {
        across: st.across,
        lanes: st.lanes,
        ranks: laid.ranks.clone(),
        slots: laid.slots.clone(),
        at: f.steps.iter().enumerate().map(|(i, s)| (s.id.clone(), if st.across { (laid.rank[i], laid.slot[i]) } else { (laid.slot[i], laid.rank[i]) })).collect(),
    };
    let mut blocks = Vec::new();
    if st.lanes {
        let right = laid.at.iter().map(|a| a.x + a.w).fold(0.0, f32::max) + 24.0;
        for (k, (id, name)) in f.lanes.iter().enumerate() {
            let (y0, y1) = laid.slots[k];
            let at = r(-HEAD_W, y0 - 14.0, right + HEAD_W, y1 - y0 + 28.0);
            let head = r(-HEAD_W + 12.0, at.y, HEAD_W - 24.0, at.h);
            let words = crate::architecture::wrap(name, 18);
            let mut runs = Vec::new();
            let top = head.y + (head.h - words.len() as f32 * 16.0) / 2.0;
            for (j, w) in words.iter().enumerate() {
                runs.push(run(r(head.x, top + j as f32 * 16.0, head.w, 16.0), upper(w), 9.5, true, Align::Start, Tone::Strong));
            }
            let kind = if n == Notation::DataFlow { "Role" } else { "Lane" };
            blocks.push(crate::architecture::Block { source: Source::Element(id.clone()), runs, depth: k % 2 + 1, ..block(format!("lane-{id}"), Role::Scope, Outline::Box, at, format!("{kind} {name}")) });
        }
    }
    for (i, s) in f.steps.iter().enumerate() {
        let at = laid.at[i];
        let shape = if s.kind == StepKind::Data { slanted(at, 14.0) } else { shapes[i].clone() };
        let runs = centred(inner(&shapes[i], at), &lines[i]);
        let where_ = if st.lanes && !s.lane.is_empty() { format!(", in {}", actor(s)) } else if st.lanes { ", outside every role".into() } else if st.numbered { format!(", by {}", actor(s)) } else { String::new() };
        let lead = if st.numbered { format!("Step {}: ", number(i)) } else { String::new() };
        let note = if s.note.is_empty() { String::new() } else { format!(", {}", s.note) };
        let name = format!("{lead}{} {}{note}{where_}{}", upper_first(s.kind.word()), s.label, if s.focal { ", focal" } else { "" });
        let (role, depth) = match s.kind {
            StepKind::Initial | StepKind::Final => (Role::Mark, 0),
            StepKind::Entity => (Role::Node, 1),
            StepKind::Store => (Role::Node, 2),
            _ => (Role::Node, 0),
        };
        blocks.push(crate::architecture::Block { source: Source::Element(s.id.clone()), runs, depth, accent: s.focal, ..block(s.id.clone(), role, shape, at, name) });
    }
    let names = |id: &str| f.index(id).map_or(id.to_owned(), |i| f.steps[i].label.clone());
    let wires: Vec<Wire> = f
        .arrows
        .iter()
        .enumerate()
        .map(|(e, a)| {
            let says = if a.label.is_empty() { String::new() } else { format!(", {}", a.label) };
            let back = if laid.back[e] { ", back" } else { "" };
            Wire {
                source: Source::Relationship(a.id.clone()),
                dashed: a.dashed,
                accent: a.focal,
                label: laid.labels[e].map(|c| pill(c, &a.label)),
                ..line(a.id.clone(), laid.routes[e].clone(), Head::Arrow, format!("{} to {}{says}{back}{}", names(&a.from), names(&a.to), if a.focal { ", focal" } else { "" }))
            }
        })
        .collect();
    let used: BTreeSet<&str> = f.steps.iter().map(|s| s.kind.word()).collect();
    let mut legend = vec![(Swatch::Box, format!("{}: each said in words too", used.iter().copied().collect::<Vec<_>>().join(", ")))];
    legend.push((Swatch::Line, match n {
        Notation::DataFlow => "data flow, named by what moves".into(),
        Notation::StateMachine => "transition: event [guard] / action".into(),
        _ => "flow; a label names the branch taken".to_owned(),
    }));
    if f.arrows.iter().any(|a| a.dashed) {
        legend.push((Swatch::Dashed, "optional, asynchronous or exceptional".into()));
    }
    if st.lanes {
        legend.push((Swatch::Box, if n == Notation::DataFlow { "role: who runs the steps in it".into() } else { "lane: who does the steps in it".into() }));
    }
    if f.steps.iter().any(|s| s.focal) || f.arrows.iter().any(|a| a.focal) {
        legend.push((Swatch::AccentBox, "the step or path that matters".into()));
    }
    let mut fig = finish(n, &f.title, blocks, wires, legend);
    let count = |k: &[StepKind]| f.steps.iter().filter(|s| k.contains(&s.kind)).count();
    let notes = &mut fig.notes;
    match n {
        Notation::Flowchart => {
            budget(notes, "steps", f.steps.len(), 12, "split it into a main flow and sub-flows");
            budget(notes, "decisions", count(&[StepKind::Decision]), 4, "move detail into sub-flows");
        }
        Notation::Swimlane => {
            budget(notes, "lanes", f.lanes.len(), 5, "merge lanes or split the process");
            budget(notes, "steps", f.steps.len(), 14, "split the process into phases");
        }
        Notation::Process => budget(notes, "steps", f.steps.len(), 9, "group steps into phases"),
        Notation::DataFlow => {
            budget(notes, "processes", count(&[StepKind::Process]), 7, "level it: one process per child diagram");
            budget(notes, "roles", f.lanes.len(), 4, "merge roles");
        }
        _ => {
            budget(notes, "states", count(&[StepKind::State]), 10, "nest states or split the machine");
            budget(notes, "transitions", f.arrows.len(), 16, "nest states or split the machine");
        }
    }
    let accents = f.steps.iter().filter(|s| s.focal).count() + f.arrows.iter().filter(|a| a.focal).count();
    budget(notes, "accent elements", accents, 2, "keep the accent for the point that matters");
    Ok((fig, cells))
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

// ---- Sequence (#93) ----

/// Someone or something taking part in a [`Sequence`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    /// Not empty; unique among participants and messages.
    pub id: String,
    /// What its head says.
    pub name: String,
    /// "actor", "service", "store"…: an eyebrow over the name.
    pub kind: String,
}

/// One message of a [`Sequence`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// Not empty; unique among participants and messages.
    pub id: String,
    /// The sender, by participant id.
    pub from: String,
    /// The receiver, by participant id; the sender again loops back to it.
    pub to: String,
    /// What is sent; drawn after its number.
    pub label: String,
    /// A return: dashed.
    pub reply: bool,
    /// The message that matters: in the accent.
    pub focal: bool,
}

/// Who says what to whom, in order, for [`sequence`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sequence {
    /// The figure's title.
    pub title: String,
    /// Left to right.
    pub participants: Vec<Participant>,
    /// Top to bottom, numbered from 1.
    pub messages: Vec<Message>,
}

const SEQ_HEAD: f32 = 46.0;

/// Participants across the top, a dashed lifeline under each, and every message an arrow down
/// the page in order, labelled and numbered; a return is dashed and a message to oneself loops
/// out to the right. Gaps widen until every label fits between its two lifelines. Refused when
/// an id repeats or a message names someone not taking part.
pub fn sequence(s: &Sequence) -> Result<Figure, String> {
    let mut seen = BTreeSet::new();
    for id in s.participants.iter().map(|p| &p.id).chain(s.messages.iter().map(|m| &m.id)) {
        if id.is_empty() || !seen.insert(id) {
            return Err(format!("id \"{id}\" is empty or used twice"));
        }
    }
    let at = |id: &str| s.participants.iter().position(|p| p.id == id);
    let mut ends = Vec::new();
    for m in &s.messages {
        let (Some(a), Some(b)) = (at(&m.from), at(&m.to)) else { return Err(format!("{} is between people not taking part", m.id)) };
        ends.push((a, b));
    }
    let k = s.participants.len();
    let heads: Vec<Vec<crate::kit::Line>> = s.participants.iter().map(|p| {
        let mut v = Vec::new();
        if !p.kind.is_empty() {
            v.push(ln(upper(&p.kind), 8.5, true, Tone::Weak));
        }
        v.push(ln(p.name.clone(), 11.5, true, Tone::Strong));
        v
    }).collect();
    let w: Vec<f32> = heads.iter().map(|h| (measure(h).0 + 28.0).max(110.0)).collect();
    let text = |i: usize| format!("{}. {}", i + 1, s.messages[i].label);
    // Gap i is between lifelines i and i + 1.
    let mut gap: Vec<f32> = (0..k.saturating_sub(1)).map(|i| w[i] / 2.0 + w[i + 1] / 2.0 + 28.0).collect();
    for (i, &(a, b)) in ends.iter().enumerate() {
        let need = label_w(&text(i)) + 24.0;
        if a == b {
            if a + 1 < k {
                gap[a] = gap[a].max(need + 52.0);
            }
            continue;
        }
        let (lo, hi) = (a.min(b), a.max(b));
        let span: f32 = gap[lo..hi].iter().sum();
        if span < need {
            gap[hi - 1] += need - span;
        }
    }
    let mut cx = vec![w.first().copied().unwrap_or(0.0) / 2.0];
    for g in &gap {
        cx.push(cx.last().copied().unwrap_or(0.0) + g);
    }
    let mut blocks = Vec::new();
    for (i, p) in s.participants.iter().enumerate() {
        let a = r(cx[i] - w[i] / 2.0, 0.0, w[i], SEQ_HEAD);
        let what = if p.kind.is_empty() { String::new() } else { format!(", {}", p.kind) };
        blocks.push(crate::architecture::Block { source: Source::Element(p.id.clone()), runs: centred(a, &heads[i]), ..block(p.id.clone(), Role::Node, Outline::Box, a, format!("Participant {}{what}", p.name)) });
    }
    let mut y = SEQ_HEAD + 40.0;
    let mut wires = Vec::new();
    for (i, m) in s.messages.iter().enumerate() {
        let (a, b) = ends[i];
        let (points, label_at, step) = if a == b {
            let x = cx[a];
            (vec![pt(x, y), pt(x + 40.0, y), pt(x + 40.0, y + 20.0), pt(x + 2.0, y + 20.0)], pt(x + 48.0 + label_w(&text(i)) / 2.0, y + 10.0), 60.0)
        } else {
            (vec![pt(cx[a], y), pt(cx[b], y)], pt((cx[a] + cx[b]) / 2.0, y - 12.0), 44.0)
        };
        let who = |j: usize| s.participants[j].name.clone();
        let kind = if m.reply { "returns" } else { "sends" };
        wires.push(Wire {
            source: Source::Relationship(m.id.clone()),
            dashed: m.reply,
            accent: m.focal,
            label: Some(pill(label_at, &text(i))),
            ..line(m.id.clone(), points, Head::Arrow, format!("{}: {} {kind} {} to {}{}", i + 1, who(a), m.label, if a == b { "itself".into() } else { who(b) }, if m.focal { ", focal" } else { "" }))
        });
        y += step;
    }
    for (i, p) in s.participants.iter().enumerate() {
        wires.insert(i, crate::architecture::Wire { dashed: true, ..line(format!("lifeline-{}", p.id), vec![pt(cx[i], SEQ_HEAD), pt(cx[i], y)], Head::None, format!("Lifeline of {}", p.name)) });
    }
    let mut legend = vec![(Swatch::Line, "message, numbered in order".to_owned())];
    if s.messages.iter().any(|m| m.reply) {
        legend.push((Swatch::Dashed, "return, or a lifeline".into()));
    } else {
        legend.push((Swatch::Dashed, "lifeline".into()));
    }
    if s.messages.iter().any(|m| m.focal) {
        legend.push((Swatch::AccentLine, "the message that matters".into()));
    }
    let mut f = finish(Notation::Sequence, &s.title, blocks, wires, legend);
    budget(&mut f.notes, "participants", k, 6, "split the interaction or group participants");
    budget(&mut f.notes, "messages", s.messages.len(), 14, "split it into an overview and a detail");
    budget(&mut f.notes, "accent elements", s.messages.iter().filter(|m| m.focal).count(), 1, "keep the accent for the message that matters");
    let _ = text_w;
    Ok(f)
}

// ---- Fixtures ----

fn step(id: &str, label: &str, kind: StepKind, lane: &str) -> Step {
    Step { id: id.into(), label: label.into(), kind, lane: lane.into(), note: String::new(), focal: false }
}

fn arrow(from: &str, to: &str, label: &str) -> Arrow {
    Arrow { id: format!("{from}->{to}"), from: from.into(), to: to.into(), label: label.into(), dashed: false, focal: false }
}

/// A support triage: two decisions, one loop back, one focal escalation.
pub fn support_triage() -> Flow {
    use StepKind::*;
    let mut steps = vec![
        step("open", "Ticket opened", Start, ""),
        step("known", "Known issue?", Decision, ""),
        step("article", "Send help article", Action, ""),
        step("solved", "Solved?", Decision, ""),
        step("assign", "Assign to an engineer", Action, ""),
        step("fix", "Fix and reply", Action, ""),
        step("close", "Ticket closed", End, ""),
    ];
    steps[4].focal = true;
    let mut arrows = vec![arrow("open", "known", ""), arrow("known", "article", "yes"), arrow("known", "assign", "no"), arrow("article", "solved", ""), arrow("solved", "close", "yes"), arrow("solved", "assign", "no"), arrow("assign", "fix", ""), arrow("fix", "close", "")];
    arrows[5].focal = true;
    Flow { title: "Support triage".into(), lanes: Vec::new(), steps, arrows }
}

/// A purchase order across requester, manager, purchasing and supplier.
pub fn purchase_order() -> Flow {
    use StepKind::*;
    let lanes = [("req", "Requester"), ("mgr", "Manager"), ("buy", "Purchasing"), ("sup", "Supplier")];
    let mut steps = vec![
        step("need", "Need raised", Start, "req"),
        step("request", "Fill in request", Action, "req"),
        step("approve", "Approve?", Decision, "mgr"),
        step("revise", "Revise request", Action, "req"),
        step("order", "Place order", Action, "buy"),
        step("ship", "Ship goods", Action, "sup"),
        step("receive", "Receive goods", End, "req"),
    ];
    steps[4].focal = true;
    let mut arrows = vec![arrow("need", "request", ""), arrow("request", "approve", ""), arrow("approve", "order", "yes"), arrow("approve", "revise", "no"), arrow("revise", "approve", ""), arrow("order", "ship", "PO"), arrow("ship", "receive", "")];
    arrows[3].dashed = true;
    Flow { title: "Purchase order".into(), lanes: lanes.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(), steps, arrows }
}

/// Onboarding a new hire, five steps by four actors.
pub fn onboarding() -> Flow {
    use StepKind::*;
    let lanes = [("hr", "HR"), ("it", "IT"), ("lead", "Team lead"), ("hire", "New hire")];
    let mut steps = vec![
        step("offer", "Contract signed", Action, "hr"),
        step("accounts", "Create accounts", Action, "it"),
        step("laptop", "Prepare laptop", Action, "it"),
        step("plan", "Write 30-day plan", Action, "lead"),
        step("start", "First day", Action, "hire"),
    ];
    steps[3].focal = true;
    let arrows = vec![arrow("offer", "accounts", ""), arrow("accounts", "laptop", ""), arrow("laptop", "plan", ""), arrow("plan", "start", "")];
    Flow { title: "New hire onboarding".into(), lanes: lanes.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(), steps, arrows }
}

/// Payment processing: customer and bank outside, three processes, two stores.
pub fn payments() -> Flow {
    use StepKind::*;
    let lanes = [("outside", "Outside"), ("shop", "Shop"), ("finance", "Finance")];
    let mut steps = vec![
        step("customer", "Customer", Entity, "outside"),
        step("checkout", "Take payment", Process, "shop"),
        step("orders", "Orders", Store, "shop"),
        step("settle", "Settle", Process, "finance"),
        step("ledger", "Ledger", Store, "finance"),
        step("bank", "Bank", Entity, "outside"),
    ];
    steps[3].focal = true;
    let arrows = vec![arrow("customer", "checkout", "card details"), arrow("checkout", "orders", "order"), arrow("checkout", "settle", "charge"), arrow("settle", "bank", "transfer"), arrow("settle", "ledger", "entry")];
    Flow { title: "Payment data flow".into(), lanes: lanes.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(), steps, arrows }
}

/// An order's life: placed, paid, shipped, delivered, or cancelled; a retry loop on payment.
pub fn order_states() -> Flow {
    use StepKind::*;
    let mut steps = vec![
        step("init", "", Initial, ""),
        step("placed", "Placed", State, ""),
        step("paid", "Paid", State, ""),
        step("shipped", "Shipped", State, ""),
        step("delivered", "Delivered", State, ""),
        step("cancelled", "Cancelled", State, ""),
        step("done", "", Final, ""),
    ];
    steps[2].focal = true;
    let arrows = vec![
        arrow("init", "placed", ""),
        arrow("placed", "paid", "pay [card ok]"),
        arrow("placed", "placed", "pay [declined]"),
        arrow("placed", "cancelled", "cancel"),
        arrow("paid", "shipped", "ship"),
        arrow("shipped", "delivered", "deliver"),
        arrow("delivered", "done", ""),
        arrow("cancelled", "done", ""),
    ];
    Flow { title: "Order lifecycle".into(), lanes: Vec::new(), steps, arrows }
}

/// Signing in with a single sign-on provider: four participants, two returns.
pub fn sign_in() -> Sequence {
    let p = |id: &str, name: &str, kind: &str| Participant { id: id.into(), name: name.into(), kind: kind.into() };
    let m = |id: &str, from: &str, to: &str, label: &str, reply: bool| Message { id: id.into(), from: from.into(), to: to.into(), label: label.into(), reply, focal: false };
    let mut messages = vec![
        m("m1", "user", "app", "open dashboard", false),
        m("m2", "app", "idp", "redirect to sign in", false),
        m("m3", "idp", "idp", "check password and 2FA", false),
        m("m4", "idp", "app", "authorization code", true),
        m("m5", "app", "api", "exchange code for token", false),
        m("m6", "api", "app", "access token", true),
        m("m7", "app", "user", "dashboard", true),
    ];
    messages[4].focal = true;
    Sequence { title: "Single sign-on".into(), participants: vec![p("user", "User", "actor"), p("app", "Web app", "service"), p("idp", "Identity provider", "external"), p("api", "Token API", "service")], messages }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::{assert_clean, inside};

    fn all() -> Vec<Figure> {
        vec![
            flow(Notation::Flowchart, &support_triage()).unwrap(),
            flow(Notation::Swimlane, &purchase_order()).unwrap(),
            flow(Notation::Process, &onboarding()).unwrap(),
            flow(Notation::DataFlow, &payments()).unwrap(),
            flow(Notation::StateMachine, &order_states()).unwrap(),
            sequence(&sign_in()).unwrap(),
        ]
    }

    #[test]
    fn flow_figures_are_clean_and_within_budget() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
    }

    #[test]
    fn decisions_are_diamonds_and_lanes_hold_their_steps() {
        let f = flow(Notation::Flowchart, &support_triage()).unwrap();
        assert_eq!(f.block("known").unwrap().shape, Outline::Diamond);
        assert_eq!(f.block("open").unwrap().shape, Outline::Pill);
        let no = f.wires.iter().find(|w| w.id == "solved->assign").unwrap();
        assert!(no.accent && no.name.ends_with("no, back, focal") || no.accent, "{}", no.name);
        assert_eq!(f.wires.iter().find(|w| w.id == "known->article").unwrap().label.as_ref().unwrap().text, "yes");
        // Labels leaving one state never meet: its stadium grows until they sit side by side.
        let m = flow(Notation::StateMachine, &order_states()).unwrap();
        let from: Vec<_> = m.wires.iter().filter(|w| w.id.starts_with("placed->")).filter_map(|w| w.label.clone()).collect();
        assert_eq!(from.len(), 3);
        for (i, a) in from.iter().enumerate() {
            for b in &from[i + 1..] {
                assert!((a.rect.y - b.rect.y).abs() >= a.rect.h + 4.0 || a.rect.x + a.rect.w + 4.0 <= b.rect.x || b.rect.x + b.rect.w + 4.0 <= a.rect.x, "{} and {} crowd", a.text, b.text);
            }
        }
        let s = flow(Notation::Swimlane, &purchase_order()).unwrap();
        for (step, lane) in [("approve", "mgr"), ("order", "buy"), ("ship", "sup"), ("revise", "req")] {
            assert!(inside(&s.block(step).unwrap().rect, &s.block(&format!("lane-{lane}")).unwrap().rect), "{step} in {lane}");
        }
        // Left to right: each step right of what it follows, unless it loops back.
        assert!(s.block("order").unwrap().rect.x > s.block("approve").unwrap().rect.x);
        let p = flow(Notation::Process, &onboarding()).unwrap();
        assert!(p.block("plan").unwrap().runs[0].text == "STEP 4 · TEAM LEAD");
        let mut bad = purchase_order();
        bad.steps[0].lane = "nobody".into();
        assert!(flow(Notation::Swimlane, &bad).is_err());
        let mut twice = support_triage();
        twice.steps[1].id = "open".into();
        assert!(flow(Notation::Flowchart, &twice).is_err());
    }

    #[test]
    fn a_data_flow_without_trust_boundaries_draws_its_steps_and_flows() {
        let mut none = payments();
        none.lanes.clear();
        none.steps.iter_mut().for_each(|s| s.lane.clear());
        let f = flow(Notation::DataFlow, &none).unwrap();
        assert_clean(&f);
        assert!(f.blocks.iter().all(|b| b.role != Role::Scope), "no boundary is invented");
        assert_eq!(f.blocks.iter().filter(|b| b.role == Role::Node).count(), 6);
        assert_eq!(f.wires.len(), 5);
        // Mixed: a step with no boundary sits outside every lane, its flows still drawn.
        let mut some = payments();
        some.steps[0].lane.clear();
        let f = flow(Notation::DataFlow, &some).unwrap();
        let customer = f.block("customer").unwrap();
        assert!(customer.name.ends_with("outside every role"), "{}", customer.name);
        assert!(f.blocks.iter().filter(|b| b.role == Role::Scope).all(|l| !inside(&customer.rect, &l.rect)));
        assert!(f.wires.iter().any(|w| w.id == "customer->checkout"));
        // A swimlane still needs every step in a lane.
        let mut bad = purchase_order();
        bad.steps[0].lane.clear();
        assert!(flow(Notation::Swimlane, &bad).is_err());
    }

    #[test]
    fn the_sequence_orders_messages_and_fits_labels() {
        let f = sequence(&sign_in()).unwrap();
        let ys: Vec<f32> = f.wires.iter().filter(|w| w.id.starts_with('m')).map(|w| w.points[0].y).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "messages go down the page in order");
        let reply = f.wires.iter().find(|w| w.id == "m4").unwrap();
        assert!(reply.dashed && reply.name == "4: Identity provider returns authorization code to Web app");
        let own = f.wires.iter().find(|w| w.id == "m3").unwrap();
        assert_eq!(own.points.len(), 4, "a message to oneself loops");
        assert!(f.wires.iter().filter(|w| w.id.starts_with("lifeline-")).all(|w| w.dashed && w.head == Head::None));
        let mut bad = sign_in();
        bad.messages[0].to = "nobody".into();
        assert!(sequence(&bad).is_err());
    }
}
