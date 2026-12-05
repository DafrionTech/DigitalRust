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
use crate::{Point, Rect, pt};

pub const SCHEMA: &str = "digitalrust.crate-map/1";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CrateMap {
    pub schema: String,
    pub workspace: String,
    pub commit: String,
    /// Drawing order, top band first.
    pub layers: Vec<Layer>,
    /// Sorted by name.
    pub crates: Vec<Crate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Crate names, in placement order.
    pub crates: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Crate {
    pub name: String,
    pub logical: String,
    pub purpose: String,
    pub layer: String,
    pub group: String,
    /// Workspace crates it uses (normal dependencies only).
    pub dependencies: Vec<String>,
    pub binaries: Vec<String>,
    pub functions: Vec<Function>,
    /// The twin's application component (`dApplicationComponent`) this crate is, by IRI: named
    /// by the placement, or found by [`CrateMap::link_components`].
    #[serde(default)]
    pub component: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Function {
    /// `<crate name>::<placement id>`.
    pub id: String,
    pub name: String,
    pub purpose: String,
    pub paths: Vec<SourcePath>,
    /// Function ids it uses.
    pub uses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SourcePath {
    pub path: String,
    pub file: String,
}

/// The header's totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Totals {
    pub crates: usize,
    /// Crate-to-crate dependencies inside the workspace.
    pub dependencies: usize,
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

    pub fn krate(&self, name: &str) -> Option<&Crate> {
        self.crates.iter().find(|c| c.name == name)
    }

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

/// A crate's card: its logical name, its crate name, its binaries as chips and how many crates
/// use it.
fn card(map: &CrateMap, c: &Crate) -> Component {
    let users = map.dependents(&c.name).len();
    Component {
        id: c.name.clone(),
        name: c.logical.clone(),
        tag: format!("used by {users} crate{}", if users == 1 { "" } else { "s" }),
        note: c.name.clone(),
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
        ..Component::default()
    }
}

const GAP: f32 = 16.0;
const FN_GAP: f32 = 8.0;

/// The map drawn with `selected` (a block id) and its neighbours emphasised: what it uses in
/// [`Reach::Uses`], what uses it in [`Reach::UsedBy`]. With `deep` (function deep view, #178)
/// each crate's card lists its functions, and a selected function's neighbours are functions
/// in any card; without it the functions are not drawn at all.
pub fn figure(map: &CrateMap, deep: bool, selected: Option<&str>) -> Figure {
    let cards: BTreeMap<&str, Component> = map
        .crates
        .iter()
        .map(|c| (c.name.as_str(), card(map, c)))
        .collect();
    let functions = |name: &str| match map.krate(name) {
        Some(c) if deep => &c.functions[..],
        _ => &[],
    };
    // Every card as wide as the widest, so the columns line up down the bands.
    let w = cards
        .values()
        .map(|c| node_size(c, "").0)
        .chain(
            map.crates
                .iter()
                .flat_map(|c| functions(&c.name))
                .map(|f| node_size(&function_card(f), "").0 + 2.0 * PAD),
        )
        .fold(0.0, f32::max);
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
        // A layer with fewer groups than MIN_COLUMNS lays each group's crates out in columns.
        let per = MIN_COLUMNS.div_ceil(l.groups.len().max(1));
        for g in &l.groups {
            let cols = per.clamp(1, g.crates.len().max(1));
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
                let fh = list
                    .iter()
                    .map(|f| node_size(&function_card(f), "").1 + FN_GAP);
                let h = head + fh.sum::<f32>();
                blocks.extend(node_blocks(c, r(cx, row_top, w, h), "", false));
                // Functions under the card's own lines, inside it, as nodes of their own.
                let mut fy = row_top + head - PAD / 2.0;
                for f in list {
                    let fc = function_card(f);
                    let fh = node_size(&fc, "").1;
                    let mut b = node_blocks(&fc, r(cx + PAD, fy, w - 2.0 * PAD, fh), "", false);
                    b[0].depth = 1;
                    b[0].name = format!("Function {}, in {} ({})", f.name, c.name, c.id);
                    blocks.extend(b);
                    fy += fh + FN_GAP;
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
    emphasise(&mut f);
    f
}

/// A layer is at least this many crate columns wide, so the map is wider than it is tall.
const MIN_COLUMNS: usize = 3;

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
        assert_eq!(f.legend.len(), 2);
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
            assert_eq!(
                panel.rect.union(&card.rect),
                panel.rect,
                "{} sits in its group",
                c.name
            );
            assert!(
                card.runs.iter().any(|r| r.text == c.logical)
                    && card.runs.iter().any(|r| r.text == c.name)
            );
        }
        let server = f.block("agent-server").unwrap();
        assert!(server.runs.iter().any(|r| r.text == "USED BY 0 CRATES"));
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
                assert_eq!(card.union(&b.rect), card, "{} in {}", g.id, c.name);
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
