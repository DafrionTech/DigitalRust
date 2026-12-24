//! The crate map: a workspace's crates from the generated crate-map JSON (#177).
//!
//! The crate map (#177): a workspace's crates read from the generated crate-map JSON
//! (`digitalrust.crate-map/1`), the header totals, what a selected crate uses and what uses it,
//! and the figure: layers as bands, groups as panels, one card per crate, on the nested
//! ArchitectureCanvas display list, with the selection's neighbours in two [`Reach`] tones.
//! Function deep view (#178) lists each crate's functions in its card; a selected function's
//! neighbours are the functions it uses and those that use it, in any crate.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::architecture::{
    Block, Component, Figure, Head, Notation, PAD, Reach, Role, SCOPE_PAD, SCOPE_TOP, Scope,
    Source, Swatch, Wire, finish, node_blocks, node_size, r, scope_block,
};
use crate::decorate::{Decorate, Decorators, TypeText, daf_types, decorate};
use crate::{Point, Rect, pt};

/// The only schema [`CrateMap::from_json`] accepts.
pub const SCHEMA: &str = "digitalrust.crate-map/1";

/// A workspace's crates in their layers and groups, as the generated JSON holds them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CrateMap {
    /// [`SCHEMA`].
    pub schema: String,
    /// The workspace's name; the figure's title uses it.
    pub workspace: String,
    /// The commit the map was generated from.
    pub commit: String,
    /// Drawing order, top band first.
    pub layers: Vec<Layer>,
    /// Sorted by name.
    pub crates: Vec<Crate>,
}

/// One band of the map.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Layer {
    /// What [`Crate::layer`] names.
    pub id: String,
    /// Its heading.
    pub name: String,
    /// Its panels, left to right.
    pub groups: Vec<Group>,
}

/// One panel of a [`Layer`].
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    /// What [`Crate::group`] names.
    pub id: String,
    /// Its heading.
    pub name: String,
    /// Crate names, in placement order.
    pub crates: Vec<String>,
}

/// One crate of the workspace.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Crate {
    /// Its Cargo package name: its id and its block's.
    pub name: String,
    /// Its logical name: its card's title.
    pub logical: String,
    /// What it is for, in words.
    pub purpose: String,
    /// The [`Layer`] it is placed in, by id.
    pub layer: String,
    /// The [`Group`] of that layer it is placed in, by id.
    pub group: String,
    /// Workspace crates it uses (normal dependencies only).
    pub dependencies: Vec<String>,
    /// The names of its binary targets.
    pub binaries: Vec<String>,
    /// What it provides; may be empty. Drawn only in the function deep view.
    pub functions: Vec<Function>,
    /// The twin's application component (`dApplicationComponent`) this crate is, by IRI: named
    /// by the placement, or found by [`CrateMap::link_components`].
    #[serde(default)]
    pub component: Option<String>,
}

/// A function a crate provides: a capability the placement names, not one Rust `fn`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Function {
    /// `<crate name>::<placement id>`.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// What it does, in words.
    pub purpose: String,
    /// The code that implements it.
    pub paths: Vec<SourcePath>,
    /// Function ids it uses.
    pub uses: Vec<String>,
}

/// One place a [`Function`] is implemented.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SourcePath {
    /// The Rust path of the item or module: `digitalrust_axum::router`.
    pub path: String,
    /// Its source file, from the repository's root.
    pub file: String,
}

/// The header's totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Totals {
    /// Crates of the workspace.
    pub crates: usize,
    /// Crate-to-crate dependencies inside the workspace.
    pub dependencies: usize,
    /// Binary targets of all its crates.
    pub binaries: usize,
}

impl CrateMap {
    /// Reads and checks a generated map: the schema, and every crate, layer, group and dependency
    /// it names known.
    pub fn from_json(text: &str) -> Result<CrateMap, String> {
        let map: CrateMap =
            serde_json::from_str(text).map_err(|e| format!("not a crate map: {e}"))?;
        if map.schema != SCHEMA {
            return Err(format!("schema \"{}\" is not {SCHEMA}", map.schema));
        }
        for c in &map.crates {
            let placed = map.layers.iter().any(|l| {
                l.id == c.layer
                    && l.groups
                        .iter()
                        .any(|g| g.id == c.group && g.crates.contains(&c.name))
            });
            if !placed {
                return Err(format!(
                    "crate {} is not in group {} of layer {}",
                    c.name, c.group, c.layer
                ));
            }
            if let Some(d) = c.dependencies.iter().find(|d| map.krate(d).is_none()) {
                return Err(format!("crate {} depends on an unknown crate {d}", c.name));
            }
            for f in &c.functions {
                if let Some(u) = f.uses.iter().find(|u| map.function(u).is_none()) {
                    return Err(format!("function {} uses an unknown function {u}", f.id));
                }
            }
        }
        if let Some(n) = map
            .layers
            .iter()
            .flat_map(|l| &l.groups)
            .flat_map(|g| &g.crates)
            .find(|n| map.krate(n).is_none())
        {
            return Err(format!("a group places an unknown crate {n}"));
        }
        Ok(map)
    }

    /// Links each crate the placement left without a component to the twin's application
    /// component named as the crate (`twin`: IRI and name pairs, as the Rust importer names them,
    /// one per Cargo package). A name two components share links neither. Returns the crates
    /// left without one.
    pub fn link_components(&mut self, twin: &[(String, String)]) -> Vec<String> {
        for c in self.crates.iter_mut().filter(|c| c.component.is_none()) {
            let mut named = twin.iter().filter(|(_, name)| *name == c.name);
            if let (Some((iri, _)), None) = (named.next(), named.next()) {
                c.component = Some(iri.clone());
            }
        }
        self.crates
            .iter()
            .filter(|c| c.component.is_none())
            .map(|c| c.name.clone())
            .collect()
    }

    /// The crate with this package name.
    pub fn krate(&self, name: &str) -> Option<&Crate> {
        self.crates.iter().find(|c| c.name == name)
    }

    /// The counts the header shows.
    pub fn totals(&self) -> Totals {
        Totals {
            crates: self.crates.len(),
            dependencies: self.crates.iter().map(|c| c.dependencies.len()).sum(),
            binaries: self.crates.iter().map(|c| c.binaries.len()).sum(),
        }
    }

    /// The crates that use `name`, by name.
    pub fn dependents(&self, name: &str) -> Vec<&Crate> {
        self.crates
            .iter()
            .filter(|c| c.dependencies.iter().any(|d| d == name))
            .collect()
    }

    /// What crate `name` uses and what uses it, each sorted by name.
    pub fn crate_neighbours(&self, name: &str) -> (Vec<&Crate>, Vec<&Crate>) {
        let uses = self.krate(name).map_or_else(Vec::new, |c| {
            c.dependencies
                .iter()
                .filter_map(|d| self.krate(d))
                .collect()
        });
        (uses, self.dependents(name))
    }

    /// Function `id` and the crate that provides it.
    pub fn function(&self, id: &str) -> Option<(&Crate, &Function)> {
        self.crates
            .iter()
            .find_map(|c| c.functions.iter().find(|f| f.id == id).map(|f| (c, f)))
    }

    /// The crate `id` names: itself, or the crate that provides function `id`.
    pub fn owner(&self, id: &str) -> Option<&Crate> {
        self.krate(id).or_else(|| self.function(id).map(|(c, _)| c))
    }

    /// What function `id` uses and the functions that use it, in every crate, each with its
    /// crate.
    #[allow(clippy::type_complexity)]
    pub fn function_neighbours(
        &self,
        id: &str,
    ) -> (Vec<(&Crate, &Function)>, Vec<(&Crate, &Function)>) {
        let uses = self.function(id).map_or_else(Vec::new, |(_, f)| {
            f.uses.iter().filter_map(|u| self.function(u)).collect()
        });
        let used_by = self
            .crates
            .iter()
            .flat_map(|c| c.functions.iter().map(move |f| (c, f)))
            .filter(|(_, f)| f.uses.iter().any(|u| u == id))
            .collect();
        (uses, used_by)
    }
}

/// The DAF class a crate is: the twin's application component (ADR-024 decorators).
pub const CRATE_TYPE: &str = "dApplicationComponent";
/// The DAF class a crate's function is.
pub const FUNCTION_TYPE: &str = "dApplicationFunction";

/// A DAF class's stereotype as an element states it in text: «Application Component».
fn stereotype(kind: &str) -> String {
    let name = daf_types()
        .into_iter()
        .find(|t| t.kind == kind)
        .map_or_else(|| kind.to_owned(), |t| t.name);
    format!("«{name}»")
}

/// A crate's card: its DAF stereotype, its logical name, its crate name and how many crates use
/// it, and its binaries as chips.
fn card(map: &CrateMap, c: &Crate) -> Component {
    let users = map.dependents(&c.name).len();
    Component {
        id: c.name.clone(),
        name: c.logical.clone(),
        kind: CRATE_TYPE.into(),
        tag: stereotype(CRATE_TYPE),
        note: format!(
            "{} · used by {users} crate{}",
            c.name,
            if users == 1 { "" } else { "s" }
        ),
        artifacts: c
            .binaries
            .iter()
            .map(|b| (b.clone(), "binary".to_owned()))
            .collect(),
        ..Component::default()
    }
}

/// A function's card inside its crate's card (#178).
fn function_card(f: &Function) -> Component {
    Component {
        id: f.id.clone(),
        name: f.name.clone(),
        kind: FUNCTION_TYPE.into(),
        tag: stereotype(FUNCTION_TYPE),
        ..Component::default()
    }
}

const GAP: f32 = 16.0;
const FN_GAP: f32 = 8.0;

/// The crate map's decorators by default: every crate and function shows its DAF stereotype's
/// icon and says its stereotype in text.
pub const DECORATORS: Decorators = Decorators {
    show: Decorate::Always,
    type_text: TypeText::Show,
};

/// How the map is laid out: the width a layer may fill with crate columns (0: the narrowest,
/// [`MIN_COLUMNS`]) and how many columns of functions a crate's card holds in deep view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// World points a layer may fill with crate columns.
    pub width: f32,
    /// Columns of functions in a card; 0 counts as 1.
    pub function_columns: usize,
}

impl Layout {
    /// The narrowest: [`MIN_COLUMNS`] crate columns a layer, one column of functions.
    pub const NARROW: Layout = Layout {
        width: 0.0,
        function_columns: 1,
    };
}

/// The layout that fills a canvas `size` points large best: of the candidate crate-column widths
/// and function-column counts, the one whose map fits the canvas at the largest zoom, so it
/// takes the canvas's width rather than running down it. Ties keep the narrower.
pub fn fill(map: &CrateMap, deep: bool, size: (f32, f32)) -> Layout {
    let most = if deep {
        map.crates
            .iter()
            .map(|c| c.functions.len())
            .max()
            .unwrap_or(1)
    } else {
        1
    };
    let candidates = (1..=most.max(1)).flat_map(|function_columns| {
        [1.0, 1.5, 2.0, 3.0, 4.0].map(|k| Layout {
            width: size.0 * k,
            function_columns,
        })
    });
    let zoom = |l: &Layout| {
        let b = figure_with(map, deep, None, *l, DECORATORS).bounds;
        (size.0 / b.w.max(1.0)).min(size.1 / b.h.max(1.0))
    };
    candidates
        .map(|l| (zoom(&l), l))
        .fold((0.0, Layout::NARROW), |best, c| {
            if c.0 > best.0 + 1e-3 { c } else { best }
        })
        .1
}

/// [`figure_with`] at the narrowest layout ([`MIN_COLUMNS`] crate columns a layer) with the
/// default [`DECORATORS`].
pub fn figure(map: &CrateMap, deep: bool, selected: Option<&str>) -> Figure {
    figure_with(map, deep, selected, Layout::NARROW, DECORATORS)
}

/// The map drawn with `selected` (a block id) and its neighbours emphasised: what it uses in
/// [`Reach::Uses`], what uses it in [`Reach::UsedBy`]. With `deep` (function deep view, #178)
/// each crate's card lists its functions, and a selected function's neighbours are functions
/// in any card; without it the functions are not drawn at all. Each layer spreads its groups'
/// crates over as many columns as fit in `width` points (at least [`MIN_COLUMNS`]), so the map
/// fills the canvas across rather than growing down. `d` says whether crates and functions show
/// their DAF stereotype's icon and their stereotype in text.
pub fn figure_with(
    map: &CrateMap,
    deep: bool,
    selected: Option<&str>,
    layout: Layout,
    d: Decorators,
) -> Figure {
    let width = layout.width;
    let cards: BTreeMap<&str, Component> = map
        .crates
        .iter()
        .map(|c| (c.name.as_str(), card(map, c)))
        .collect();
    let functions = |name: &str| match map.krate(name) {
        Some(c) if deep => &c.functions[..],
        _ => &[],
    };
    // Every card as wide as the widest, so the columns line up down the bands; functions sit in
    // `fcols` columns inside it.
    let fcols = layout.function_columns.max(1);
    let fw0 = map
        .crates
        .iter()
        .flat_map(|c| functions(&c.name))
        .map(|f| node_size(&function_card(f), "").0)
        .fold(0.0, f32::max);
    let w = cards
        .values()
        .map(|c| node_size(c, "").0)
        .fold(fcols as f32 * (fw0 + FN_GAP) - FN_GAP + 2.0 * PAD, f32::max);
    let fw = (w - 2.0 * PAD - (fcols - 1) as f32 * FN_GAP) / fcols as f32;
    let mut blocks: Vec<Block> = Vec::new();
    let mut bands = Vec::new();
    let mut band_w: f32 = 0.0;
    let mut y = 0.0;
    for (i, l) in map.layers.iter().enumerate() {
        let band = blocks.len();
        blocks.push(scope_block(
            &Scope::default(),
            r(0.0, 0.0, 0.0, 0.0),
            0,
            false,
        ));
        let mut deepest: f32 = 0.0;
        let mut x = SCOPE_PAD;
        let columns = layer_columns(l, width, w);
        for (g, &cols) in l.groups.iter().zip(&columns) {
            let panel_w = cols as f32 * (w + GAP) - GAP + 2.0 * SCOPE_PAD;
            let top = y + SCOPE_TOP;
            let panel = blocks.len();
            blocks.push(scope_block(
                &Scope::default(),
                r(0.0, 0.0, 0.0, 0.0),
                0,
                false,
            ));
            let (mut row_top, mut row_h) = (top + SCOPE_TOP, 0.0_f32);
            let placed = g.crates.iter().filter_map(|n| cards.get(n.as_str()));
            for (k, c) in placed.enumerate() {
                if k > 0 && k % cols == 0 {
                    row_top += row_h + GAP;
                    row_h = 0.0;
                }
                let cx = x + SCOPE_PAD + (k % cols) as f32 * (w + GAP);
                let (head, list) = (node_size(c, "").1, functions(&c.id));
                // Each row of functions as tall as its tallest.
                let rows: Vec<f32> = list
                    .chunks(fcols)
                    .map(|row| {
                        row.iter()
                            .map(|f| node_size(&function_card(f), "").1)
                            .fold(0.0, f32::max)
                    })
                    .collect();
                let h = head + rows.iter().map(|h| h + FN_GAP).sum::<f32>();
                blocks.extend(node_blocks(c, r(cx, row_top, w, h), "", false));
                // Functions under the card's own lines, inside it, as nodes of their own.
                let mut fy = row_top + head - PAD / 2.0;
                for (row, rh) in list.chunks(fcols).zip(&rows) {
                    for (j, f) in row.iter().enumerate() {
                        let fc = function_card(f);
                        let fx = cx + PAD + j as f32 * (fw + FN_GAP);
                        let mut b = node_blocks(&fc, r(fx, fy, fw, *rh), "", false);
                        b[0].depth = 1;
                        b[0].name = format!("Function {}, in {} ({})", f.name, c.name, c.id);
                        blocks.extend(b);
                    }
                    fy += rh + FN_GAP;
                }
                row_h = row_h.max(h);
            }
            let h = (row_top + row_h - top + SCOPE_PAD).max(SCOPE_TOP + GAP);
            let scope = Scope {
                id: format!("group/{}/{}", l.id, g.id),
                name: g.name.clone(),
                ..Scope::default()
            };
            blocks[panel] = scope_block(&scope, r(x, top, panel_w, h), 3, false);
            deepest = deepest.max(h);
            x += panel_w + GAP;
        }
        band_w = band_w.max(x - GAP + SCOPE_PAD);
        let h = SCOPE_TOP + deepest + SCOPE_PAD;
        bands.push((band, i, l, y, h));
        y += h + GAP;
    }
    // Every band as wide as the widest layer.
    for (band, i, l, y, h) in bands {
        let scope = Scope {
            id: format!("layer/{}", l.id),
            name: l.name.clone(),
            ..Scope::default()
        };
        blocks[band] = Block {
            role: Role::Band,
            depth: i % 2,
            name: format!("Layer {} of {}, {}", i + 1, map.layers.len(), l.name),
            ..scope_block(&scope, r(0.0, y, band_w, h), 0, false)
        };
    }
    let mut reach: Vec<(String, Reach)> = Vec::new();
    if let Some(name) = selected.filter(|s| map.krate(s).is_some()) {
        let (uses, used_by) = map.crate_neighbours(name);
        reach.extend(uses.iter().map(|c| (c.name.clone(), Reach::Uses)));
        reach.extend(used_by.iter().map(|c| (c.name.clone(), Reach::UsedBy)));
    } else if let Some(id) = selected.filter(|s| deep && map.function(s).is_some()) {
        let (uses, used_by) = map.function_neighbours(id);
        reach.extend(uses.iter().map(|(_, g)| (g.id.clone(), Reach::Uses)));
        reach.extend(used_by.iter().map(|(_, g)| (g.id.clone(), Reach::UsedBy)));
    }
    // One line from the selection to each neighbour, in the user's direction: the arrow points
    // at what is used.
    let rect = |id: &str| blocks.iter().find(|b| b.id == id).map(|b| b.rect);
    let wires: Vec<(Wire, Reach)> = selected
        .into_iter()
        .flat_map(|sel| reach.iter().map(move |(id, t)| (sel, id.as_str(), *t)))
        .filter_map(|(sel, id, t)| {
            let (from, to) = match t {
                Reach::Uses => (sel, id),
                Reach::UsedBy => (id, sel),
            };
            let wire = Wire {
                id: format!("link/{from}/{to}"),
                source: Source::ViewOnly,
                points: route(rect(from)?, rect(to)?),
                dashed: false,
                accent: false,
                label: None,
                name: format!("{from} uses {to}"),
                head: Head::Arrow,
            };
            Some((wire, t))
        })
        .collect();
    let mut f = finish(
        Notation::Nested,
        &format!("{} crate map", map.workspace),
        blocks,
        Vec::new(),
        Vec::new(),
    );
    f.reach.extend(reach);
    for (wire, t) in wires {
        f.reach.insert(wire.id.clone(), t);
        f.wires.push(wire);
    }
    let kind_of = |id: &str| match map.krate(id) {
        Some(_) => Some((CRATE_TYPE.to_owned(), stereotype(CRATE_TYPE))),
        None => map
            .function(id)
            .map(|_| (FUNCTION_TYPE.to_owned(), stereotype(FUNCTION_TYPE))),
    };
    decorate(&mut f, kind_of, &daf_types(), d);
    emphasise(&mut f);
    f
}

/// A layer is at least this many crate columns wide, so the map is wider than it is tall.
pub const MIN_COLUMNS: usize = 3;

/// How many crate columns each of `l`'s groups gets: as many as fit side by side in `width`
/// (cards `w` wide; at least [`MIN_COLUMNS`] in all), each group at least one and at most its
/// crate count, each further column going to the group with the most rows.
fn layer_columns(l: &Layer, width: f32, w: f32) -> Vec<usize> {
    let n = l.groups.len();
    // Each panel pads both sides and panels are a gap apart; one column more costs a card and a gap.
    let fixed = 2.0 * SCOPE_PAD + n as f32 * (2.0 * SCOPE_PAD + GAP) - GAP - GAP * n as f32;
    let fit = ((width - fixed) / (w + GAP)).floor().max(0.0) as usize;
    let budget = fit.max(MIN_COLUMNS).max(n);
    let size = |g: &Group| g.crates.len().max(1);
    let mut cols = vec![1; n];
    for _ in n..budget {
        let rows = |i: usize| size(&l.groups[i]).div_ceil(cols[i]);
        match (0..n)
            .filter(|&i| cols[i] < size(&l.groups[i]))
            .max_by_key(|&i| (rows(i), std::cmp::Reverse(i)))
        {
            Some(i) => cols[i] += 1,
            None => break,
        }
    }
    cols
}

/// An orthogonal line from `a` to `b`. Side by side, or one under the other in the same
/// column, it leaves `a`'s side; otherwise its bottom or top.
fn route(a: Rect, b: Rect) -> Vec<Point> {
    let (acx, acy, bcx, bcy) = (
        a.x + a.w / 2.0,
        a.y + a.h / 2.0,
        b.x + b.w / 2.0,
        b.y + b.h / 2.0,
    );
    let elbow = |s: Point, e: Point, across: bool| {
        if across {
            let m = (s.x + e.x) / 2.0;
            vec![s, pt(m, s.y), pt(m, e.y), e]
        } else {
            let m = (s.y + e.y) / 2.0;
            vec![s, pt(s.x, m), pt(e.x, m), e]
        }
    };
    let same_column = a.x < b.x + b.w && b.x < a.x + a.w;
    if same_column {
        // Around the right of both, in the gap beside the column.
        let m = (a.x + a.w).max(b.x + b.w) + GAP / 2.0;
        return vec![
            pt(a.x + a.w, acy),
            pt(m, acy),
            pt(m, bcy),
            pt(b.x + b.w, bcy),
        ];
    }
    if b.y >= a.y + a.h {
        elbow(pt(acx, a.y + a.h), pt(bcx, b.y), false)
    } else if b.y + b.h <= a.y {
        elbow(pt(acx, a.y), pt(bcx, b.y + b.h), false)
    } else if b.x >= a.x + a.w {
        elbow(pt(a.x + a.w, acy), pt(b.x, bcy), true)
    } else {
        elbow(pt(a.x, acy), pt(b.x + b.w, bcy), true)
    }
}

/// Says each [`Reach`] tone in its blocks' names and the legend, as colour is never alone.
fn emphasise(f: &mut Figure) {
    for b in &mut f.blocks {
        match f.reach.get(&b.id) {
            Some(Reach::Uses) => b.name.push_str(", used by the selection"),
            Some(Reach::UsedBy) => b.name.push_str(", uses the selection"),
            None => {}
        }
    }
    for (t, words) in [
        (Reach::Uses, "used by the selection"),
        (Reach::UsedBy, "uses the selection"),
    ] {
        if f.reach.values().any(|v| *v == t) {
            f.legend.push((Swatch::Reach(t), words.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example's fixture: six crates on three layers.
    fn fixture() -> CrateMap {
        CrateMap::from_json(include_str!("../../../examples/crate_map/fixture.json"))
            .expect("the fixture is a crate map")
    }

    /// `a` lies within `b`, give or take float rounding.
    fn inside(a: Rect, b: Rect) -> bool {
        let e = 0.01;
        a.x >= b.x - e && a.y >= b.y - e && a.x + a.w <= b.x + b.w + e && a.y + a.h <= b.y + b.h + e
    }

    // The map fills the width it is given instead of growing down.
    #[test]
    fn a_wider_canvas_spreads_each_layer_across() {
        // Every crate in one group of one layer: three columns at the narrowest, one row when wide.
        let mut map = fixture();
        let all: Vec<String> = map.crates.iter().map(|c| c.name.clone()).collect();
        map.layers.truncate(1);
        map.layers[0].groups.truncate(1);
        map.layers[0].groups[0].crates = all;
        let (layer, group) = (map.layers[0].id.clone(), map.layers[0].groups[0].id.clone());
        for c in &mut map.crates {
            (c.layer, c.group) = (layer.clone(), group.clone());
        }
        let narrow = figure(&map, false, None);
        let wide = figure_with(
            &map,
            false,
            None,
            Layout {
                width: 4000.0,
                function_columns: 1,
            },
            DECORATORS,
        );
        let (n, w) = (narrow.bounds, wide.bounds);
        assert!(w.w > n.w && w.h < n.h, "wider and shorter: {n:?} → {w:?}");
        // A group never gets more columns than crates, so the width is bounded by the map.
        let l = &map.layers[0];
        let cols = layer_columns(l, 1e6, 100.0);
        assert!(
            cols.iter()
                .zip(&l.groups)
                .all(|(c, g)| *c == g.crates.len().max(1))
        );
        // Too narrow for even one column each: one each.
        assert_eq!(layer_columns(l, 0.0, 100.0).len(), l.groups.len());
        for c in &map.crates {
            let panel = wide
                .block(&format!("group/{}/{}", c.layer, c.group))
                .unwrap();
            assert!(
                inside(wide.block(&c.name).unwrap().rect, panel.rect),
                "{}",
                c.name
            );
        }
    }

    // Deep view on a wide canvas: functions sit side by side in their cards, and the chosen
    // layout fits at a zoom no smaller than the narrowest one's.
    #[test]
    fn deep_view_fills_a_wide_canvas_with_functions_side_by_side() {
        let map = fixture();
        let size = (1600.0, 900.0);
        let l = fill(&map, true, size);
        let zoom = |l: Layout| {
            let b = figure_with(&map, true, None, l, DECORATORS).bounds;
            (size.0 / b.w).min(size.1 / b.h)
        };
        assert!(zoom(l) >= zoom(Layout::NARROW), "{l:?}");
        let f = figure_with(
            &map,
            true,
            None,
            Layout {
                width: size.0,
                function_columns: 2,
            },
            DECORATORS,
        );
        for c in &map.crates {
            let card = f.block(&c.name).unwrap().rect;
            let fs: Vec<Rect> = c
                .functions
                .iter()
                .map(|g| f.block(&g.id).unwrap().rect)
                .collect();
            assert!(fs.iter().all(|r| inside(*r, card)), "{}", c.name);
            if let [a, b, ..] = fs[..] {
                assert!(
                    a.y == b.y && a.x + a.w <= b.x,
                    "{}: first two side by side",
                    c.name
                );
            }
            // No two functions overlap.
            for (i, a) in fs.iter().enumerate() {
                assert!(fs[i + 1..].iter().all(|b| a.x + a.w <= b.x
                    || b.x + b.w <= a.x
                    || a.y + a.h <= b.y
                    || b.y + b.h <= a.y));
            }
        }
    }

    // ADR-024: every crate and function shows its DAF stereotype's icon and says it in text, and
    // each can be turned off.
    #[test]
    fn crates_and_functions_carry_their_daf_stereotype_and_both_can_be_hidden() {
        let map = fixture();
        let f = figure(&map, true, None);
        let decorated = |f: &Figure, id: &str| f.decorations.iter().any(|d| d.block == id);
        let said = |f: &Figure, id: &str, words: &str| {
            f.block(id).unwrap().runs.iter().any(|r| r.text == words)
        };
        let kinds: Vec<&str> = f.types.iter().map(|t| t.kind.as_str()).collect();
        assert_eq!(kinds, [CRATE_TYPE, FUNCTION_TYPE]);
        assert!(
            f.types
                .iter()
                .all(|t| matches!(t.icon, crate::decorate::Icon::Vector { .. })),
            "DAF 7 icons, not letters"
        );
        for c in &map.crates {
            assert!(
                decorated(&f, &c.name) && said(&f, &c.name, "«APPLICATION COMPONENT»"),
                "{}",
                c.name
            );
            for g in &c.functions {
                assert!(
                    decorated(&f, &g.id) && said(&f, &g.id, "«APPLICATION FUNCTION»"),
                    "{}",
                    g.id
                );
            }
        }
        let bare = figure_with(
            &map,
            true,
            None,
            Layout::NARROW,
            Decorators {
                show: Decorate::Never,
                type_text: TypeText::Hide,
            },
        );
        assert!(bare.decorations.is_empty() && bare.types.is_empty());
        assert!(
            map.crates
                .iter()
                .all(|c| !said(&bare, &c.name, "«APPLICATION COMPONENT»"))
        );
        let icons_only = figure_with(
            &map,
            true,
            None,
            Layout::NARROW,
            Decorators {
                show: Decorate::Always,
                type_text: TypeText::Auto,
            },
        );
        assert!(map.crates.iter().all(|c| decorated(&icons_only, &c.name)
            && !said(&icons_only, &c.name, "«APPLICATION COMPONENT»")));
    }

    fn names(v: &[&Crate]) -> Vec<String> {
        v.iter().map(|c| c.name.clone()).collect()
    }

    #[test]
    fn crates_link_to_the_twin_components_named_as_them() {
        let mut map = fixture();
        let first = map.crates[0].name.clone();
        let second = map.crates[1].name.clone();
        map.crates[1].component = Some("urn:placed".into());
        let twin = vec![
            ("urn:a".to_owned(), first.clone()),
            ("urn:b".to_owned(), second.clone()),
            ("urn:c".to_owned(), "not-a-crate".to_owned()),
        ];
        let left = map.link_components(&twin);
        assert_eq!(
            map.krate(&first).unwrap().component.as_deref(),
            Some("urn:a")
        );
        // The placement's component wins over a match by name.
        assert_eq!(
            map.krate(&second).unwrap().component.as_deref(),
            Some("urn:placed")
        );
        assert_eq!(left.len(), map.crates.len() - 2);
        // Two components with one crate's name: neither is linked.
        let mut map = fixture();
        let twice = vec![
            ("urn:x".to_owned(), first.clone()),
            ("urn:y".to_owned(), first.clone()),
        ];
        map.link_components(&twice);
        assert_eq!(map.krate(&first).unwrap().component, None);
    }

    #[test]
    fn selecting_a_crate_gives_its_dependencies_and_dependents() {
        let map = fixture();
        assert_eq!(
            map.totals(),
            Totals {
                crates: 6,
                dependencies: 8,
                binaries: 2
            }
        );
        let (uses, used_by) = map.crate_neighbours("agent-runtime");
        assert_eq!(names(&uses), ["core-model"]);
        assert_eq!(names(&used_by), ["agent-server", "studio-app"]);
        let (uses, used_by) = map.crate_neighbours("core-model");
        assert!(uses.is_empty());
        assert_eq!(
            names(&used_by),
            ["agent-runtime", "governance", "store-file", "studio-app"]
        );
        // The figure says the same in its two tones, and in words.
        let f = figure(&map, false, Some("agent-runtime"));
        // One line to each neighbour, in the user's direction, in its neighbour's tone.
        let wires: Vec<&str> = f.wires.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(
            wires,
            [
                "link/agent-runtime/core-model",
                "link/agent-server/agent-runtime",
                "link/studio-app/agent-runtime"
            ]
        );
        assert_eq!(f.reach["link/agent-runtime/core-model"], Reach::Uses);
        assert!(f.wires.iter().all(|w| w.points.len() == 4));
        let tones: Vec<(&str, Reach)> = f
            .reach
            .iter()
            .filter(|(k, _)| !k.starts_with("link/"))
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        assert_eq!(
            tones,
            [
                ("agent-server", Reach::UsedBy),
                ("core-model", Reach::Uses),
                ("studio-app", Reach::UsedBy)
            ]
        );
        assert!(
            f.block("core-model")
                .unwrap()
                .name
                .ends_with("used by the selection")
        );
        assert_eq!(f.legend.len(), 3, "the crates' DAF type and both tones");
        assert!(figure(&map, false, None).reach.is_empty());
    }

    #[test]
    fn layers_are_bands_groups_panels_and_crates_cards() {
        let map = fixture();
        let f = figure(&map, false, None);
        let bands: Vec<&Block> = f.blocks.iter().filter(|b| b.role == Role::Band).collect();
        assert_eq!(bands.len(), 3);
        assert!(
            bands
                .windows(2)
                .all(|w| w[0].rect.y + w[0].rect.h <= w[1].rect.y),
            "top band first"
        );
        for c in &map.crates {
            let card = f.block(&c.name).unwrap();
            let panel = f.block(&format!("group/{}/{}", c.layer, c.group)).unwrap();
            assert!(
                inside(card.rect, panel.rect),
                "{} sits in its group",
                c.name
            );
            assert!(
                card.runs.iter().any(|r| r.text == c.logical)
                    && card
                        .runs
                        .iter()
                        .any(|r| r.text.starts_with(&format!("{} · used by", c.name)))
            );
        }
        let server = f.block("agent-server").unwrap();
        assert!(
            server
                .runs
                .iter()
                .any(|r| r.text == "«APPLICATION COMPONENT»")
        );
        assert!(
            server
                .runs
                .iter()
                .any(|r| r.text == "agent-server · used by 0 crates")
        );
        assert!(
            f.block("agent-server/0")
                .unwrap()
                .runs
                .iter()
                .any(|r| r.text == "agent-server"),
            "its binary"
        );
        assert!(f.notes.is_empty());
    }

    #[test]
    fn a_map_naming_unknown_crates_is_refused() {
        let text = include_str!("../../../examples/crate_map/fixture.json");
        assert!(
            CrateMap::from_json(&text.replace(
                "\"governance\",\n        \"store-file\"",
                "\"governance\",\n        \"gone\""
            ))
            .unwrap_err()
            .contains("gone")
        );
        assert!(CrateMap::from_json(&text.replace(SCHEMA, "other/1")).is_err());
        let stale = text.replace(
            "\"governance::run-approval\",\n            \"store",
            "\"governance::gone\",\n            \"store",
        );
        assert!(
            CrateMap::from_json(&stale)
                .unwrap_err()
                .contains("governance::gone")
        );
    }

    // #178: with deep view off the view is #177's component map as it is.
    #[test]
    fn deep_view_off_is_the_component_map() {
        let map = fixture();
        let mut bare = map.clone();
        bare.crates.iter_mut().for_each(|c| c.functions.clear());
        for sel in std::iter::once(None).chain(map.crates.iter().map(|c| Some(c.name.as_str()))) {
            assert_eq!(
                figure(&map, false, sel),
                figure(&bare, false, sel),
                "{sel:?}"
            );
        }
        // Byte for byte the #177 export in the evidence, functions or not.
        let svg = crate::architecture::svg(&figure(&map, false, Some("agent-runtime")));
        assert_eq!(
            svg,
            include_str!("../../../evidence/crate-map/crate-map.svg")
        );
        // A function selected while deep view is off emphasises nothing.
        assert!(
            figure(&map, false, Some("agent-runtime::runs"))
                .reach
                .is_empty()
        );
    }

    #[test]
    fn deep_view_lists_functions_in_their_components() {
        let map = fixture();
        let f = figure(&map, true, None);
        for c in &map.crates {
            let card = f.block(&c.name).unwrap().rect;
            for g in &c.functions {
                let b = f.block(&g.id).unwrap();
                assert!(inside(b.rect, card), "{} in {}", g.id, c.name);
                assert_eq!(b.role, Role::Node);
            }
        }
        // The cross-cutting capability: agent runs, a function in each of four components.
        let runs: Vec<&str> = map
            .crates
            .iter()
            .filter(|c| c.functions.iter().any(|g| g.name.starts_with("Agent run")))
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(
            runs,
            ["agent-runtime", "agent-server", "governance", "store-file"]
        );
        assert!(f.notes.is_empty());
    }

    #[test]
    fn selecting_a_function_gives_its_neighbours_across_components() {
        let map = fixture();
        let pairs = |v: Vec<(&Crate, &Function)>| -> Vec<(String, String)> {
            v.into_iter()
                .map(|(c, g)| (c.name.clone(), g.id.clone()))
                .collect()
        };
        let (uses, used_by) = map.function_neighbours("agent-runtime::runs");
        let p = |c: &str, g: &str| (c.to_owned(), g.to_owned());
        assert_eq!(
            pairs(uses),
            [
                p("core-model", "core-model::events"),
                p("core-model", "core-model::ids")
            ]
        );
        assert_eq!(
            pairs(used_by),
            [
                p("agent-server", "agent-server::run-api"),
                p("studio-app", "studio-app::views")
            ]
        );
        let (uses, used_by) = map.function_neighbours("agent-server::run-api");
        assert_eq!(pairs(uses).len(), 3, "runtime, governance and storage");
        assert!(used_by.is_empty());
        assert_eq!(
            map.owner("governance::run-approval").unwrap().name,
            "governance"
        );
        // The figure emphasises the functions themselves, not their cards.
        let f = figure(&map, true, Some("agent-runtime::runs"));
        let tones: Vec<(&str, Reach)> = f
            .reach
            .iter()
            .filter(|(k, _)| !k.starts_with("link/"))
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        assert_eq!(
            tones,
            [
                ("agent-server::run-api", Reach::UsedBy),
                ("core-model::events", Reach::Uses),
                ("core-model::ids", Reach::Uses),
                ("studio-app::views", Reach::UsedBy)
            ]
        );
        assert!(
            f.block("studio-app::views")
                .unwrap()
                .name
                .contains("in Studio (studio-app)")
        );
    }
}
