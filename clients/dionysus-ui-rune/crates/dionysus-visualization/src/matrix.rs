//! MatrixView: two sets of elements compared cell by cell (#78).
//!
//! MatrixView (#78): two sets of elements compared cell by cell, drawn as an ArchitectureCanvas
//! [`Figure`]. The host gives the rows, the columns (another set, or the rows again), the
//! relationship a cell stands for, how a cell shows its value ([`Scale`]) and the cells, each
//! with its evidence. The view adds row totals, transpose, the selected cell's row and column
//! headers in the accent, and, when the rows stand against themselves, the diagonal, the marks
//! against the given order and each cycle as a block across the diagonal. A security matrix, a
//! heatmap and a dependency structure matrix are three configurations of it.
//!
//! A cell's id is `cell-{row}-{column}` in the host's order whether transposed or not, so a
//! selection survives a transpose.

use std::collections::BTreeMap;

use crate::architecture::{Align, Block, Figure, Head, Notation, Outline, Role, Swatch, Tone, Wire, budget, finish, r, run, text_w};
use crate::pt;
use crate::hierarchy::fmt_value;
use crate::kit::{block, centred, line, ln};

/// How a cell shows its value. Every value is also said in words.
#[derive(Clone, Debug, PartialEq)]
pub enum Scale {
    /// A mark where the relationship holds; nothing where it does not.
    Presence,
    /// Named levels, strongest first: (what the cell says, what it means). `none` is what a
    /// cell without a value means: "No access".
    Levels {
        /// (what the cell says, what it means), strongest first.
        levels: Vec<(String, String)>,
        /// What a cell without a value means.
        none: String,
    },
    /// A number on `lo` to `hi` in `unit`, shaded in four equal bins.
    Number {
        /// The scale's low end.
        lo: f64,
        /// The scale's high end.
        hi: f64,
        /// What the numbers are in; may be empty.
        unit: String,
    },
}

/// A cell's value, in its [`Scale`]'s terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// The relationship holds; there is nothing more to say of it.
    Present,
    /// An index into [`Scale::Levels`].
    Level(usize),
    /// A finite number; outside `lo` to `hi` it takes the nearer end's shade.
    Number(f64),
}

/// One cell the host gives: its row, column, value and the evidence behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Index into [`MatrixData::rows`].
    pub row: usize,
    /// Index into [`MatrixData::columns()`].
    pub col: usize,
    /// In the terms of the matrix's [`Scale`].
    pub value: Value,
    /// Where the value comes from (a relationship id, a policy rule); may be empty.
    pub evidence: String,
}

/// What the host gives a matrix view.
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixData {
    /// The figure's title.
    pub title: String,
    /// A line about the matrix for the page around it; the figure does not draw it.
    pub caption: String,
    /// Row elements, in the host's order.
    pub rows: Vec<String>,
    /// Column elements; `None`: the rows against themselves, square, with a diagonal.
    pub columns: Option<Vec<String>>,
    /// What a cell says of its row and column, read "row relationship column": "depends on".
    pub relationship: String,
    /// How a cell shows its value.
    pub scale: Scale,
    /// In any order; a cell not given has no value.
    pub cells: Vec<Entry>,
}

/// One selected cell in words, for a side panel: "Checkout" "on" "Fri", "9", its evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The row's element.
    pub row: String,
    /// [`MatrixData::relationship`].
    pub relationship: String,
    /// The column's element.
    pub col: String,
    /// The value in words, also when the cell has none.
    pub value: String,
    /// The entry's evidence; empty when there is none.
    pub evidence: String,
    /// Against the rows' order, in a cycle: said only for a matrix of one set.
    pub note: String,
}

impl MatrixData {
    /// The column elements: the rows again for a matrix of one set.
    pub fn columns(&self) -> &[String] {
        self.columns.as_deref().unwrap_or(&self.rows)
    }

    /// Whether the rows stand against themselves.
    pub fn one_set(&self) -> bool {
        self.columns.is_none()
    }

    fn by_pos(&self) -> BTreeMap<(usize, usize), &Entry> {
        self.cells.iter().map(|e| ((e.row, e.col), e)).collect()
    }

    /// The entry at `row` and `col`, if the host gave one.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Entry> {
        self.cells.iter().find(|e| e.row == row && e.col == col)
    }

    /// Refused when a cell is outside the grid, given twice, or not in the scale's terms.
    pub fn check(&self) -> Result<(), String> {
        let (n, m) = (self.rows.len(), self.columns().len());
        if n == 0 || m == 0 {
            return Err("a matrix needs at least one row and one column".into());
        }
        let mut seen = BTreeMap::new();
        for e in &self.cells {
            if e.row >= n || e.col >= m {
                return Err(format!("cell ({}, {}) is outside the {n}×{m} grid", e.row, e.col));
            }
            if seen.insert((e.row, e.col), ()).is_some() {
                return Err(format!("cell ({}, {}) is given twice", e.row, e.col));
            }
            let fits = match (&self.scale, e.value) {
                (Scale::Presence, Value::Present) => true,
                (Scale::Levels { levels, .. }, Value::Level(l)) => l < levels.len(),
                (Scale::Number { .. }, Value::Number(v)) => v.is_finite(),
                _ => false,
            };
            if !fits {
                return Err(format!("cell ({}, {}) is not a value of the matrix's scale", e.row, e.col));
            }
        }
        Ok(())
    }

    /// Whether a cell of a one-set matrix points down the order: a row using an element listed
    /// after it, where the host lists providers first.
    pub fn against_order(&self, row: usize, col: usize) -> bool {
        self.one_set() && col > row && self.cell(row, col).is_some()
    }

    /// For a one-set matrix of presence, each cycle of two or more elements (Tarjan's strongly
    /// connected components), its members in order; empty otherwise.
    pub fn cycles(&self) -> Vec<Vec<usize>> {
        if !self.one_set() || self.scale != Scale::Presence {
            return Vec::new();
        }
        let n = self.rows.len();
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
        for e in &self.cells {
            if e.row != e.col {
                out[e.row].push(e.col);
            }
        }
        let mut t = Tarjan { out: &out, index: vec![None; n], low: vec![0; n], on: vec![false; n], stack: Vec::new(), next: 0, found: Vec::new() };
        for v in 0..n {
            if t.index[v].is_none() {
                t.visit(v);
            }
        }
        let mut found: Vec<Vec<usize>> = t.found.into_iter().filter(|c| c.len() > 1).collect();
        found.iter_mut().for_each(|c| c.sort_unstable());
        found.sort();
        found
    }

    /// The cell at `row`, `col` in words.
    pub fn reading(&self, row: usize, col: usize) -> Option<Reading> {
        (row < self.rows.len() && col < self.columns().len()).then(|| self.read(row, col, self.cell(row, col), &self.cycle_of()))
    }

    /// Each element's cycle, by index into [`MatrixData::cycles`]; `None` outside any.
    fn cycle_of(&self) -> Vec<Option<usize>> {
        let mut of = vec![None; self.rows.len()];
        for (k, c) in self.cycles().iter().enumerate() {
            c.iter().for_each(|&i| of[i] = Some(k));
        }
        of
    }

    /// [`MatrixData::reading`] for a cell inside the grid, its entry and the cycles found once.
    fn read(&self, row: usize, col: usize, e: Option<&Entry>, cycle_of: &[Option<usize>]) -> Reading {
        let (rn, cn) = (&self.rows[row], &self.columns()[col]);
        let value = match (&self.scale, e.map(|e| e.value)) {
            (_, None) if self.one_set() && row == col => "The element itself".to_owned(),
            (Scale::Presence, Some(_)) => "Yes".to_owned(),
            (Scale::Presence, None) => "No".to_owned(),
            (Scale::Levels { levels, .. }, Some(Value::Level(l))) => format!("{} · {}", levels[l].0, levels[l].1),
            (Scale::Levels { none, .. }, _) => none.clone(),
            (Scale::Number { unit, .. }, Some(Value::Number(v))) => format!("{} {unit}", fmt_value(v)).trim_end().to_owned(),
            (Scale::Number { .. }, _) => "No reading".to_owned(),
        };
        let in_cycle = self.one_set() && cycle_of[row].is_some() && cycle_of[row] == cycle_of[col];
        let note = match (self.one_set() && col > row && e.is_some(), in_cycle) {
            (true, true) => "Against the order: both are in one cycle, so each reaches the other.",
            (true, false) => "Against the order: it uses an element listed after it.",
            (false, _) if e.is_some() && self.one_set() && self.scale == Scale::Presence => "In the order: it uses an element listed before it.",
            _ => "",
        };
        Reading { row: rn.clone(), relationship: self.relationship.clone(), col: cn.clone(), value, evidence: e.map(|e| e.evidence.clone()).unwrap_or_default(), note: note.into() }
    }

    /// The row totals the view adds, as (heading, one value per displayed row): a one-set
    /// presence matrix counts what each element uses and what uses it; two sets count the
    /// cells a row has; numbers give each row's peak and total. Transposed, two sets total the
    /// displayed rows, which are the host's columns.
    pub fn totals(&self, transposed: bool) -> Vec<(String, Vec<String>)> {
        let lines = if transposed { self.columns().len() } else { self.rows.len() };
        let of_line = |k: usize| self.cells.iter().filter(move |e| if transposed { e.col == k } else { e.row == k });
        match &self.scale {
            Scale::Presence if self.one_set() => {
                let uses: Vec<usize> = (0..lines).map(|k| self.cells.iter().filter(|e| e.row == k && e.col != k).count()).collect();
                let used: Vec<usize> = (0..lines).map(|k| self.cells.iter().filter(|e| e.col == k && e.row != k).count()).collect();
                let s = |v: Vec<usize>| v.into_iter().map(|n| n.to_string()).collect();
                // The displayed rows are the same elements either way.
                vec![("Uses".into(), s(uses)), ("Used by".into(), s(used))]
            }
            Scale::Number { .. } => {
                let v = |k: usize| of_line(k).filter_map(|e| if let Value::Number(x) = e.value { Some(x) } else { None }).collect::<Vec<f64>>();
                let peak = (0..lines).map(|k| v(k).into_iter().fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x)))).map_or("–".into(), fmt_value)).collect();
                let total = (0..lines).map(|k| fmt_value(v(k).into_iter().sum())).collect();
                vec![("Peak".into(), peak), ("Total".into(), total)]
            }
            _ => vec![("Cells".into(), (0..lines).map(|k| of_line(k).count().to_string()).collect())],
        }
    }

    /// The cell `(dr, dc)` steps from `at` on screen, where `at` is in the host's order; stays at
    /// the edge, and at `at` in a matrix with no cells.
    pub fn step(&self, at: (usize, usize), transposed: bool, (dr, dc): (i32, i32)) -> (usize, usize) {
        let (rows, cols) = (self.rows.len(), self.columns().len());
        if rows == 0 || cols == 0 {
            return at;
        }
        let (dr, dc) = if transposed { (dc, dr) } else { (dr, dc) };
        let mv = |v: usize, d: i32, n: usize| (v as i32 + d).clamp(0, n as i32 - 1) as usize;
        (mv(at.0, dr, rows), mv(at.1, dc, cols))
    }
}

struct Tarjan<'a> {
    out: &'a [Vec<usize>],
    index: Vec<Option<usize>>,
    low: Vec<usize>,
    on: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    found: Vec<Vec<usize>>,
}

impl Tarjan<'_> {
    // shortcut: recursive, so a chain thousands of elements deep could overflow the stack; a
    // matrix that size is far past the view's budget anyway.
    fn visit(&mut self, v: usize) {
        self.index[v] = Some(self.next);
        self.low[v] = self.next;
        self.next += 1;
        self.stack.push(v);
        self.on[v] = true;
        for &w in &self.out[v] {
            match self.index[w] {
                None => {
                    self.visit(w);
                    self.low[v] = self.low[v].min(self.low[w]);
                }
                Some(i) if self.on[w] => self.low[v] = self.low[v].min(i),
                Some(_) => {}
            }
        }
        if Some(self.low[v]) == self.index[v] {
            let mut c = Vec::new();
            while let Some(w) = self.stack.pop() {
                self.on[w] = false;
                c.push(w);
                if w == v {
                    break;
                }
            }
            self.found.push(c);
        }
    }
}

/// Parses a cell id `cell-{row}-{col}`.
pub fn cell_at(id: &str) -> Option<(usize, usize)> {
    let (a, b) = id.strip_prefix("cell-")?.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Shades from lightest to darkest, as the heatmap's: four equal bins of the scale.
const BINS: [usize; 4] = [3, 2, 0, 1];

const GAP: f32 = 2.0;
const HEAD_H: f32 = 28.0;

/// The matrix laid out, transposed or not, with `selected` (host order) giving its row and
/// column headers the accent. Refused when [`MatrixData::check`] refuses.
pub fn figure(m: &MatrixData, transposed: bool, selected: Option<(usize, usize)>) -> Result<Figure, String> {
    m.check()?;
    let one = m.one_set();
    // Displayed rows and columns, and the host position of a displayed cell.
    let (rows, cols) = if transposed { (m.columns(), m.rows.as_slice()) } else { (m.rows.as_slice(), m.columns()) };
    let host = |i: usize, j: usize| if transposed { (j, i) } else { (i, j) };
    let by_pos = m.by_pos();
    let cycles = m.cycles();
    let cycle_of = m.cycle_of();
    let (n_rows, n_cols) = (rows.len(), cols.len());
    // One set: rows are numbered and the columns carry the numbers only.
    let row_label = |i: usize| if one { format!("{} {}", i + 1, rows[i]) } else { rows[i].clone() };
    let col_label = |j: usize| if one { (j + 1).to_string() } else { cols[j].clone() };
    let cell_text = |e: Option<&&Entry>, i: usize, j: usize| -> String {
        let (hr, hc) = host(i, j);
        match (&m.scale, e.map(|e| e.value)) {
            (Scale::Presence, Some(_)) if one && hc > hr => "◆".into(),
            (Scale::Presence, Some(_)) => "●".into(),
            (Scale::Levels { levels, .. }, Some(Value::Level(l))) => levels[l].0.clone(),
            (Scale::Levels { .. }, None) if !(one && i == j) => "—".into(),
            (Scale::Number { .. }, Some(Value::Number(v))) => fmt_value(v),
            _ => String::new(),
        }
    };
    let head_w = (0..n_rows).map(|i| text_w(&row_label(i), 10.0, true)).fold(80.0, f32::max) + 16.0;
    let mut cw = (0..n_cols).map(|j| text_w(&col_label(j), 9.0, true) + 10.0).fold(if one { 26.0 } else { 44.0 }, f32::max);
    for i in 0..n_rows {
        for j in 0..n_cols {
            cw = cw.max(text_w(&cell_text(by_pos.get(&host(i, j)), i, j), 9.5, true) + 12.0);
        }
    }
    let ch: f32 = if one { 26.0 } else { 32.0 };
    let totals = m.totals(transposed);
    let tot_w: Vec<f32> = totals.iter().map(|(h, v)| v.iter().map(|s| text_w(s, 9.5, false)).chain([text_w(h, 9.0, true)]).fold(28.0, f32::max) + 12.0).collect();
    let x_of = |j: usize| head_w + j as f32 * (cw + GAP);
    let y_of = |i: usize| HEAD_H + 4.0 + i as f32 * (ch + GAP);
    let (sel_r, sel_c) = selected.map(|(a, b)| if transposed { (Some(b), Some(a)) } else { (Some(a), Some(b)) }).unwrap_or((None, None));

    let mut blocks = Vec::new();
    // Column headers, then row headers: the selection's two in the accent.
    for (j, col) in cols.iter().enumerate() {
        let at = r(x_of(j), 0.0, cw, HEAD_H);
        let on = sel_c == Some(j);
        blocks.push(Block { runs: vec![run(at, col_label(j), 9.0, true, Align::Middle, if on { Tone::Strong } else { Tone::Weak })], accent: on, ..block(format!("column-{j}"), Role::Band, if on { Outline::Box } else { Outline::Text }, at, format!("Column {col}")) });
    }
    let grid_right = x_of(n_cols) - GAP;
    for (t, (h, _)) in totals.iter().enumerate() {
        let x = grid_right + 8.0 + tot_w[..t].iter().sum::<f32>();
        let at = r(x, 0.0, tot_w[t], HEAD_H);
        blocks.push(Block { runs: vec![run(r(x, 0.0, tot_w[t] - 4.0, HEAD_H), h.clone(), 9.0, true, Align::End, Tone::Weak)], ..block(format!("total-{t}"), Role::Band, Outline::Text, at, format!("Row total: {h}")) });
    }
    for i in 0..n_rows {
        let y = y_of(i);
        let on = sel_r == Some(i);
        let at = r(0.0, y, head_w - 6.0, ch);
        blocks.push(Block { runs: vec![run(r(4.0, y, head_w - 14.0, ch), row_label(i), 10.0, true, Align::End, Tone::Strong)], accent: on, ..block(format!("row-{i}"), Role::Band, if on { Outline::Box } else { Outline::Text }, at, format!("Row {}", rows[i])) });
        for (j, col) in cols.iter().enumerate() {
            let (hr, hc) = host(i, j);
            let at = r(x_of(j), y, cw, ch);
            let e = by_pos.get(&(hr, hc));
            let words = m.read(hr, hc, e.copied(), &cycle_of);
            let name = if transposed {
                format!("{col}, {}: {}", rows[i], words.value)
            } else {
                format!("{}, {col}: {}", rows[i], words.value)
            };
            let name = if words.note.is_empty() { name } else { format!("{name}. {}", words.note) };
            let id = format!("cell-{hr}-{hc}");
            let t = cell_text(e, i, j);
            let diagonal = one && i == j && e.is_none();
            let against = matches!(m.scale, Scale::Presence) && one && hc > hr && e.is_some();
            let tone = if against { Tone::Warn } else if e.is_none() { Tone::Weak } else { Tone::Strong };
            let runs = if t.is_empty() { Vec::new() } else { centred(at, &[ln(t, 9.5, e.is_some(), tone)]) };
            let b = match (&m.scale, e.map(|e| e.value)) {
                _ if diagonal => Block { depth: 1, ..block(id, Role::Node, Outline::Box, at, name) },
                (Scale::Number { lo, hi, .. }, Some(Value::Number(v))) => {
                    let bin = if hi > lo { (((v - lo) / (hi - lo) * 4.0).max(0.0) as usize).min(3) } else { 0 };
                    let runs = runs.into_iter().map(|t| crate::architecture::Run { tone: Tone::OnFill, ..t }).collect();
                    Block { runs, depth: BINS[bin], ..block(id, Role::Mark, Outline::Box, at, name) }
                }
                // Strongest level filled strongest, the next plain, the rest lighter.
                (Scale::Levels { .. }, Some(Value::Level(l))) => Block { runs, depth: [1, 0, 2][l.min(2)], ..block(id, Role::Node, Outline::Box, at, name) },
                (Scale::Presence, Some(_)) => Block { runs, ..block(id, Role::Node, Outline::Box, at, name) },
                (Scale::Levels { .. }, None) => Block { runs, dashed: true, ..block(id, Role::Node, Outline::Box, at, name) },
                _ => Block { runs, ..block(id, Role::Band, Outline::Box, at, name) },
            };
            blocks.push(b);
        }
        for (t, (h, v)) in totals.iter().enumerate() {
            let x = grid_right + 8.0 + tot_w[..t].iter().sum::<f32>();
            blocks.push(Block { runs: vec![run(r(x, y, tot_w[t] - 4.0, ch), v[i].clone(), 9.5, false, Align::End, Tone::Strong)], ..block(format!("total-{t}-{i}"), Role::Band, Outline::Text, r(x, y, tot_w[t], ch), format!("{}: {h} {}", rows[i], v[i])) });
        }
    }
    // Each cycle whose members are next to each other: a dashed block across the diagonal.
    let mut notes = Vec::new();
    let mut wires = Vec::new();
    for (k, c) in cycles.iter().enumerate() {
        let (a, b) = (c[0], c[c.len() - 1]);
        if b - a + 1 != c.len() {
            notes.push(format!("A cycle of {} elements is not listed together; order them side by side to see it as one block.", c.len()));
            continue;
        }
        let at = r(x_of(a) - 3.0, y_of(a) - 3.0, (b - a + 1) as f32 * (cw + GAP) - GAP + 6.0, (b - a + 1) as f32 * (ch + GAP) - GAP + 6.0);
        let names: Vec<&str> = c.iter().map(|&i| rows[i].as_str()).collect();
        blocks.push(block(format!("cycle-{k}"), Role::Scope, Outline::Text, at, format!("Cycle of {} elements: {}", c.len(), names.join(", "))));
        // The outline is a dashed line: a scope's border is too faint over the cells' grid.
        let (x2, y2) = (at.x + at.w, at.y + at.h);
        wires.push(Wire { dashed: true, ..line(format!("cycle-{k}-outline"), vec![pt(at.x, at.y), pt(x2, at.y), pt(x2, y2), pt(at.x, y2), pt(at.x, at.y)], Head::None, format!("Outline of cycle {}", k + 1)) });
    }

    let mut legend = Vec::new();
    let present = |f: &dyn Fn(&Value) -> bool| m.cells.iter().any(|e| f(&e.value));
    match &m.scale {
        Scale::Presence => {
            legend.push((Swatch::Box, format!("● {}", m.relationship)));
            if one && m.cells.iter().any(|e| e.col > e.row) {
                legend.push((Swatch::Box, "◆ against the order: it uses an element listed after it".into()));
            }
        }
        Scale::Levels { levels, none } => {
            for (l, (code, words)) in levels.iter().enumerate() {
                if present(&|v| *v == Value::Level(l)) {
                    legend.push(([Swatch::StrongBox, Swatch::Box, Swatch::WeakBox][l.min(2)], format!("{code}: {words}")));
                }
            }
            legend.push((Swatch::DashedBox, format!("—: {none}")));
        }
        Scale::Number { lo, hi, unit } => {
            let step = (hi - lo) / 4.0;
            for (b, d) in BINS.iter().enumerate() {
                legend.push((Swatch::Mark(*d), format!("{} to {} {unit}", fmt_value(lo + step * b as f64), fmt_value(lo + step * (b + 1) as f64)).trim_end().to_owned()));
            }
        }
    }
    if one {
        legend.push((Swatch::StrongBox, "the element itself (the diagonal)".into()));
    }
    if !cycles.is_empty() {
        legend.push((Swatch::Dashed, "around a cycle: each element reaches every other".into()));
    }
    if selected.is_some() {
        legend.push((Swatch::AccentBox, "the selected cell's row and column".into()));
    }
    let notation = if matches!(m.scale, Scale::Number { .. }) { Notation::Heatmap } else { Notation::Matrix };
    let mut f = finish(notation, &m.title, blocks, wires, legend);
    f.notes = notes;
    budget(&mut f.notes, "cells", n_rows * n_cols, 900, "filter or group the rows and columns");
    Ok(f)
}

// ---- Example configurations: the three the design shows ----

fn entry(row: usize, col: usize, value: Value, evidence: &str) -> Entry {
    Entry { row, col, value, evidence: evidence.into() }
}

/// Roles by data zone, at named levels.
pub fn security() -> MatrixData {
    let grid = [["RW", "RW", "RW", "RW"], ["RW", "R", "RW", ""], ["", "", "R", "R"], ["", "", "", "R"]];
    let roles = ["Admin", "Engineer", "Analyst", "Partner"];
    let zones = ["Raw", "PII", "Marts", "Exports"];
    let mut cells = Vec::new();
    for (i, row) in grid.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            let l = match *v {
                "RW" => 0,
                "R" => 1,
                _ => continue,
            };
            cells.push(entry(i, j, Value::Level(l), &format!("policy {}-{}", roles[i].to_lowercase(), zones[j].to_lowercase())));
        }
    }
    MatrixData {
        title: "Security matrix · access by role".into(),
        caption: "What each role may do in each data zone.".into(),
        rows: roles.iter().map(|s| (*s).into()).collect(),
        columns: Some(zones.iter().map(|s| (*s).into()).collect()),
        relationship: "is granted on".into(),
        scale: Scale::Levels { levels: vec![("RW".into(), "read and write".into()), ("R".into(), "read only".into())], none: "No access".into() },
        cells,
    }
}

/// Service load by day.
pub fn heatmap() -> MatrixData {
    let load = [[2.0, 3.0, 5.0, 8.0, 9.0, 4.0, 2.0], [1.0, 1.0, 2.0, 2.0, 3.0, 1.0, 1.0], [3.0, 4.0, 4.0, 5.0, 6.0, 7.0, 6.0], [1.0, 2.0, 1.0, 1.0, 2.0, 1.0, 1.0]];
    let cells = load.iter().enumerate().flat_map(|(i, row)| row.iter().enumerate().map(move |(j, v)| entry(i, j, Value::Number(*v), "sample data"))).collect();
    MatrixData {
        title: "Heatmap · service load by day".into(),
        caption: "One reading per service and day, on a 0 to 10 scale.".into(),
        rows: ["Checkout", "Ledger", "Search", "Identity"].iter().map(|s| (*s).into()).collect(),
        columns: Some(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].iter().map(|s| (*s).into()).collect()),
        relationship: "on".into(),
        scale: Scale::Number { lo: 0.0, hi: 10.0, unit: String::new() },
        cells,
    }
}

/// A dependency structure matrix: providers first, with one cycle of three.
pub fn dependencies() -> MatrixData {
    let names = ["Identifiers", "Core model", "Storage", "Orders", "Billing", "Invoicing", "Web shop", "Back office"];
    let uses: [(usize, usize); 13] = [(1, 0), (2, 1), (3, 1), (3, 2), (4, 3), (4, 5), (5, 3), (5, 2), (3, 4), (6, 3), (6, 1), (7, 4), (7, 6)];
    MatrixData {
        title: "Dependencies · order platform".into(),
        caption: "A row depends on a column; providers listed first.".into(),
        rows: names.iter().map(|s| (*s).into()).collect(),
        columns: None,
        relationship: "depends on".into(),
        scale: Scale::Presence,
        cells: uses.iter().map(|&(a, b)| entry(a, b, Value::Present, &format!("uses-{a}-{b}"))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: &crate::Rect, b: &crate::Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn every_example_lays_out_without_overlap_and_names_every_cell() {
        for m in [security(), heatmap(), dependencies()] {
            for t in [false, true] {
                let f = figure(&m, t, Some((1, 2))).unwrap();
                let cells: Vec<&Block> = f.blocks.iter().filter(|b| b.id.starts_with("cell-")).collect();
                assert_eq!(cells.len(), m.rows.len() * m.columns().len(), "{}", m.title);
                // Headers, cells and totals never overlap (cycles are drawn around cells on purpose).
                let solid: Vec<&Block> = f.blocks.iter().filter(|b| !b.id.starts_with("cycle-")).collect();
                for (i, a) in solid.iter().enumerate() {
                    for b in &solid[i + 1..] {
                        assert!(!overlap(&a.rect, &b.rect), "{}: {} overlaps {}", m.title, a.id, b.id);
                    }
                    for run in &a.runs {
                        assert!(text_w(&run.text, run.size, run.bold) <= run.rect.w + 0.5, "{}: {} is clipped in {}", m.title, run.text, a.id);
                    }
                    assert!(!a.name.is_empty());
                }
                assert!(f.notes.is_empty(), "{:?}", f.notes);
                assert!(f.block("row-1").unwrap().accent ^ t, "the selected row is in the accent");
            }
        }
    }

    #[test]
    fn transpose_swaps_positions_and_keeps_cell_ids_and_selection() {
        let m = heatmap();
        let a = figure(&m, false, None).unwrap();
        let b = figure(&m, true, None).unwrap();
        let (ca, cb) = (a.block("cell-0-4").unwrap(), b.block("cell-0-4").unwrap());
        assert_eq!(ca.runs[0].text, "9");
        assert_eq!(cb.runs[0].text, "9");
        assert!(ca.rect.x > cb.rect.x && ca.rect.y < cb.rect.y, "Friday moves from a column to a row");
        assert_eq!(m.totals(false)[0].1[0], "9", "Checkout peaks at 9");
        assert_eq!(m.totals(true)[1].1[4], "20", "Friday totals 20");
        // Down on screen is a column step in the host's order when transposed.
        assert_eq!(m.step((0, 4), false, (1, 0)), (1, 4));
        assert_eq!(m.step((0, 4), true, (1, 0)), (0, 5));
        assert_eq!(m.step((0, 0), false, (-1, -1)), (0, 0), "stays at the edge");
        // With no rows or no columns there is no cell to step to.
        for (rows, columns) in [(vec![], None), (vec![], m.columns.clone()), (m.rows.clone(), Some(vec![]))] {
            let none = MatrixData { rows, columns, cells: Vec::new(), ..m.clone() };
            assert!(none.check().is_err());
            for t in [false, true] {
                assert_eq!(none.step((0, 0), t, (1, 1)), (0, 0));
            }
        }
    }

    #[test]
    fn a_dependency_matrix_marks_the_diagonal_the_order_and_its_cycle() {
        let m = dependencies();
        assert_eq!(m.cycles(), vec![vec![3, 4, 5]]);
        let f = figure(&m, false, None).unwrap();
        assert_eq!(f.block("cell-1-0").unwrap().runs[0].text, "●");
        let against = f.block("cell-3-4").unwrap();
        assert_eq!((against.runs[0].text.as_str(), against.runs[0].tone), ("◆", Tone::Warn));
        assert!(against.name.contains("one cycle"));
        assert!(f.block("cell-2-2").unwrap().name.contains("itself"));
        let cycle = f.block("cycle-0").unwrap();
        assert!(cycle.name.starts_with("Cycle of 3 elements: Orders, Billing, Invoicing"));
        assert!(f.wires.iter().any(|w| w.id == "cycle-0-outline" && w.dashed), "drawn as a dashed outline");
        let totals = m.totals(false);
        assert_eq!((totals[0].1[3].as_str(), totals[1].1[3].as_str()), ("3", "3"), "Orders uses 3, is used by 3");
        assert_eq!(m.totals(true), totals, "one set: an element's totals do not change with a transpose");
        // A cycle listed apart is said, not drawn.
        let mut apart = m.clone();
        apart.rows.truncate(3);
        apart.cells = vec![entry(0, 2, Value::Present, ""), entry(2, 0, Value::Present, "")];
        assert!(figure(&apart, false, None).unwrap().notes.iter().any(|n| n.contains("not listed together")));
    }

    #[test]
    fn levels_say_their_words_and_bad_cells_are_refused() {
        let m = security();
        let r = m.reading(2, 0).unwrap();
        assert_eq!((r.value.as_str(), r.relationship.as_str()), ("No access", "is granted on"));
        assert_eq!(m.reading(0, 0).unwrap().value, "RW · read and write");
        let f = figure(&m, false, None).unwrap();
        assert!(f.block("cell-2-0").unwrap().dashed);
        let mut bad = m.clone();
        bad.cells.push(entry(0, 0, Value::Level(0), ""));
        assert!(bad.check().unwrap_err().contains("twice"));
        let mut bad = m.clone();
        bad.cells[0].value = Value::Number(1.0);
        assert!(bad.check().is_err());
        let mut bad = m;
        bad.cells.push(entry(9, 0, Value::Level(0), ""));
        assert!(bad.check().unwrap_err().contains("outside"));
        assert_eq!(cell_at("cell-12-3"), Some((12, 3)));
        assert_eq!(cell_at("row-1"), None);
    }

    #[test]
    fn the_same_snapshot_gives_the_same_figure() {
        let m = dependencies();
        assert_eq!(figure(&m, false, Some((3, 4))), figure(&m, false, Some((3, 4))));
    }
}
