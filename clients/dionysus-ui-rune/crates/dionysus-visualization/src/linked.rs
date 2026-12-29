//! Every catalogue diagram built from linked model elements through a saved definition's role
//! bindings (ADR-023 step 9).
//!
//! ADR-023 step 9: every catalogue diagram built from the model on the server. A saved diagram's
//! [`Roles`] (its `DiagramDefinition`'s role bindings) say which element types fill each of its
//! notation's roles, which property supplies each value and which relationship type each link
//! is; [`build`] reads the linked elements and relationships through them into that notation's
//! snapshot, lays it out, and tags every mark with the model element or relationship it shows.
//! Derived marks (totals, float, shares) and view-only marks (axes, legends) stay untagged: they
//! are never edited.
//!
//! The roles of each notation, by name (resource roles are filled by elements, property roles
//! by one of their properties, relationship roles by relationships of a type):
//!
//! | Notations | Resource | Property | Relationship |
//! |---|---|---|---|
//! | architecture, IT current state, high level, deployment, nested, layer stack, medallion, data platform integration, SBGN | `component`, `scope` | `group` | `contains` (scope to member), `link`, `artifact` (host to what runs on it) |
//! | database schema | `table` | | `key` |
//! | dependency graph | `node` | | `depends` |
//! | requirement traceability | `requirement` | `statement`, `text` (of a cited element) | `derives`, `satisfies`, `verifies` |
//! | security matrix | `row`, `column` | | `access` (its label is the permission) |
//! | sequence | `participant` | | `message` |
//! | kanban, story map, service blueprint, event model | `card` | `column`, `row` | `link` |
//! | tree, org chart | `node` | | `parent` |
//! | pyramid or funnel | `level` | `rank`, `value` (a funnel) | |
//! | Venn | `set`, `member` | | `in_set` |
//! | treemap | `part` | `value`, `group` | |
//! | fishbone | `effect`, `category`, `cause` | | `causes` |
//! | loop | `stage`, `hub` | | `next` |
//! | timeline | `event` | `date` | |
//! | Gantt | `task` | `start`, `end`, `phase` | `after`, `lane` |
//! | schedule network | `activity` | `duration` | `after` |
//! | steps | `step` | `order`, `state` | |
//! | git graph | `commit` | `branch`, `order`, `tag` | `parent` |
//! | user journey | `moment` | `stage`, `feeling`, `note`, `order` | |
//! | bar, line, radar, polar, waterfall | `category` | `value` (one binding per series), `order` | |
//! | scatter plot | `item` | `x`, `y`, `group` | |
//! | heatmap | `row` | `value` (one binding per column) | |
//! | Sankey | `node` | `value` (on the flow relationship) | `flow` |
//! | unit grid | `part` | `count` | |
//! | quadrant | `item` | `x`, `y` | |
//! | Wardley map | `capability` | `visibility`, `evolution`, `moving_to` | `needs` |
//! | exploded axonometric | `part` | `order`, `width`, `depth`, `height` | |
//! | axonometric plan | `room` | `x`, `y`, `width`, `depth` | |
//!
//! Parameters: `unit`, `persona`, `columns` and `rows` (a board's order, comma-separated), axis
//! names. The flow notations keep their own editor ([`crate::flow_edit`]); the class diagrams
//! theirs; the architecture delta compares two revisions and is not built from one.

use std::collections::{BTreeMap, BTreeSet};

use digitalrust_view::{BindingDirection, BindingSpec, DiagramDefinition, ModelElementV1, ModelRelationshipV1};

use crate::architecture::{Block, Component, Figure, Landscape, Link, Notation, Outline, Role, Scope, Source, Swatch, figure, finish, r, union};
use crate::kit::{around, block, centred, measure, titled};
use crate::{board, charts, class, flow, hierarchy, models, planning, strategy};
use crate::{Edge, EdgeKind, Graph, Node, Property, node_size};

/// One property role: the element types it applies to and the property that supplies it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyRole {
    /// The element types it applies to, by IRI.
    pub classes: Vec<String>,
    /// The property, as [`ModelElementV1::properties`] keys it.
    pub predicate: String,
}

/// A saved diagram's role bindings, read for building.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    /// Resource role → the element types that fill it.
    pub resources: BTreeMap<String, Vec<String>>,
    /// Property role → its bindings, in the order saved (a chart's series, a heatmap's columns).
    pub properties: BTreeMap<String, Vec<PropertyRole>>,
    /// Relationship role → (relationship type, direction from the bound element).
    pub relationships: BTreeMap<String, Vec<(String, BindingDirection)>>,
    /// Named settings, such as `unit`; the module's page lists them.
    pub parameters: BTreeMap<String, String>,
}

impl Roles {
    /// The roles a saved definition's bindings and parameters give.
    pub fn from_definition(d: &DiagramDefinition) -> Roles {
        Roles::from_bindings(d.bindings(), d.parameters())
    }

    /// The roles these bindings and parameters give; bindings of one role add up.
    pub fn from_bindings(bindings: &[digitalrust_view::CustomBinding], parameters: &BTreeMap<String, String>) -> Roles {
        let mut r = Roles { parameters: parameters.clone(), ..Roles::default() };
        for b in bindings {
            let role = b.role.as_str().to_owned();
            match &b.binding {
                BindingSpec::Resource {} => r.resources.entry(role).or_default().extend(b.class_iris.iter().cloned()),
                BindingSpec::Property { predicate } => r.properties.entry(role).or_default().push(PropertyRole { classes: b.class_iris.clone(), predicate: predicate.clone() }),
                BindingSpec::Relationship { relationship_type, direction } => r.relationships.entry(role).or_default().push((relationship_type.clone(), *direction)),
            }
        }
        r
    }

    /// Whether `e` fills resource role `role`.
    pub fn is(&self, role: &str, e: &ModelElementV1) -> bool {
        self.resources.get(role).is_some_and(|c| c.contains(&e.kind))
    }

    /// `e`'s value for property role `role`, through the first binding that applies to it.
    pub fn value<'a>(&self, role: &str, e: &'a ModelElementV1) -> Option<&'a str> {
        self.properties.get(role)?.iter().filter(|p| p.classes.contains(&e.kind)).find_map(|p| e.properties.get(&p.predicate).map(String::as_str))
    }

    /// Every property role and predicate that applies to `e`: what an inspector may edit.
    pub fn editable(&self, e: &ModelElementV1) -> Vec<(String, String)> {
        self.properties.iter().flat_map(|(role, ps)| ps.iter().filter(|p| p.classes.contains(&e.kind)).map(move |p| (role.clone(), p.predicate.clone()))).collect()
    }

    /// The relationship types of relationship role `role`.
    pub fn types(&self, role: &str) -> Vec<&str> {
        self.relationships.get(role).map(|v| v.iter().map(|(t, _)| t.as_str()).collect()).unwrap_or_default()
    }

    fn param(&self, key: &str) -> Option<&str> {
        self.parameters.get(key).map(String::as_str)
    }
}

/// The linked model a diagram draws: its visible members and the relationships among them.
pub struct Model<'a> {
    /// The elements to draw; the caller leaves hidden ones out.
    pub elements: Vec<&'a ModelElementV1>,
    /// Relationships; one with an end that is not in `elements` is not drawn.
    pub links: &'a [ModelRelationshipV1],
}

impl<'a> Model<'a> {
    fn by_role(&self, roles: &Roles, role: &str) -> Vec<&'a ModelElementV1> {
        self.elements.iter().copied().filter(|e| roles.is(role, e)).collect()
    }

    fn element(&self, iri: &str) -> Option<&'a ModelElementV1> {
        self.elements.iter().copied().find(|e| e.iri == iri)
    }

    fn label(&self, iri: &str) -> String {
        self.element(iri).map_or_else(|| iri.to_owned(), |e| e.label.clone())
    }

    /// Relationships of role `role` between two drawn elements.
    fn links(&self, roles: &Roles, role: &str) -> Vec<&'a ModelRelationshipV1> {
        let types = roles.types(role);
        self.links.iter().filter(|l| types.contains(&l.kind.as_str()) && self.element(&l.source).is_some() && self.element(&l.target).is_some()).collect()
    }

    /// The element across a relationship of role `role` from `e`, in the saved direction
    /// (outgoing: `e` is the source).
    fn across(&self, roles: &Roles, role: &str, e: &str) -> Vec<&'a str> {
        let dirs = roles.relationships.get(role).cloned().unwrap_or_default();
        self.links
            .iter()
            .filter_map(|l| {
                let (_, dir) = dirs.iter().find(|(t, _)| *t == l.kind)?;
                let other = match dir {
                    BindingDirection::Outgoing if l.source == e => &l.target,
                    BindingDirection::Incoming if l.target == e => &l.source,
                    _ => return None,
                };
                self.element(other).map(|x| x.iri.as_str())
            })
            .collect()
    }
}

fn number(roles: &Roles, role: &str, e: &ModelElementV1) -> Result<f64, String> {
    let v = roles.value(role, e).ok_or_else(|| format!("{} has no {role}", e.label))?;
    v.trim().parse().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| format!("{}'s {role} `{v}` is not a number", e.label))
}

fn ordered<'a>(roles: &Roles, mut v: Vec<&'a ModelElementV1>) -> Vec<&'a ModelElementV1> {
    v.sort_by(|a, b| {
        let key = |e: &ModelElementV1| roles.value("order", e).and_then(|o| o.trim().parse::<f64>().ok());
        match (key(a), key(b)) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        }
    });
    v
}

/// A board's columns and rows, in order: the saved order (`columns`, `rows` parameters), then
/// any value the cards have that it does not list; one unnamed one where there is none.
fn board_axes(roles: &Roles, cards: &[&ModelElementV1]) -> (Vec<String>, Vec<String>) {
    let axis = |role: &str| -> Vec<String> {
        let mut v: Vec<String> = roles.param(&format!("{role}s")).map(|o| o.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        for x in cards.iter().filter_map(|c| roles.value(role, c)).collect::<BTreeSet<_>>() {
            if !v.iter().any(|k| k == x) {
                v.push(x.to_owned());
            }
        }
        if v.is_empty() {
            v.push(String::new());
        }
        v
    };
    (axis("column"), axis("row"))
}

/// A value change a drag proposes: the element, its new values by property, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct DragEdit {
    /// The changed element's IRI.
    pub element: String,
    /// New values by property.
    pub values: BTreeMap<String, String>,
    /// The change in words.
    pub what: String,
}

/// The property of role `role` that applies to `e`.
fn predicate(roles: &Roles, role: &str, e: &ModelElementV1) -> Option<String> {
    roles.properties.get(role)?.iter().find(|p| p.classes.contains(&e.kind)).map(|p| p.predicate.clone())
}

/// `v` written as the values it replaces are: whole when they all are, else to two decimals.
fn written(v: f64, whole: bool) -> String {
    let s = if whole { format!("{}", v.round()) } else { format!("{:.2}", v).trim_end_matches('0').trim_end_matches('.').to_owned() };
    // A small negative value rounds to a signed zero.
    if s == "-0" { "0".to_owned() } else { s }
}

fn whole(values: impl IntoIterator<Item = f64>) -> bool {
    values.into_iter().all(|v| v.fract().abs() < 1e-9)
}

/// The point of a chart mark that shows its value: a bar's or a step's top, a point's or a dot's
/// centre, a wedge's outer edge on its middle. Dragging moves it by as much as the pointer moved.
pub fn anchor(f: &Figure, block: &str) -> Option<crate::Point> {
    let b = f.block(block)?;
    let r = b.rect;
    Some(match b.shape.polygon(&r).filter(|_| block.starts_with("wedge-")) {
        Some(p) => p.iter().copied().max_by(|a, c| a.x.hypot(a.y).total_cmp(&c.x.hypot(c.y)))?,
        None if block.starts_with("bar-") || block.starts_with("step-") => crate::pt(r.x + r.w / 2.0, r.y),
        None => r.center(),
    })
}

/// What dropping `block` (drawn by [`build`] from `m` as `n`), pressed at world point `from`, at
/// `at` changes: a board card's column and row where it was dropped, or the value a chart mark's
/// [`anchor`] was dragged to. `None` when the drop changes nothing or the mark shows nothing that
/// can be set (a total, an axis).
pub fn drag(n: Notation, roles: &Roles, m: &Model, f: &Figure, block: &str, from: crate::Point, at: crate::Point) -> Option<DragEdit> {
    let iri = f.block(block)?.source.id()?.to_owned();
    // The scales come from what is placed; an element that waits under the figure has no value end.
    let m = &place(n, roles, m).0;
    // A chart mark's value end moves with the pointer; a card goes where it is dropped.
    let at = match (n, anchor(f, block)) {
        (Notation::Kanban | Notation::StoryMap | Notation::ServiceBlueprint | Notation::EventModeling, _) | (_, None) => at,
        (_, Some(a)) => crate::pt(a.x + at.x - from.x, a.y + at.y - from.y),
    };
    let e = m.element(&iri)?;
    let mut values = BTreeMap::new();
    let mut set = |role: &str, v: String| {
        if let Some(p) = predicate(roles, role, e).filter(|p| e.properties.get(p) != Some(&v)) {
            values.insert(p, v);
        }
    };
    match n {
        Notation::Kanban | Notation::StoryMap | Notation::ServiceBlueprint | Notation::EventModeling => {
            let cards = m.by_role(roles, "card");
            let (columns, rows) = board_axes(roles, &cards);
            let nearest = |prefix: &str, along: fn(&crate::Rect) -> (f32, f32), v: f32| {
                f.blocks.iter().filter_map(|b| Some((b.id.strip_prefix(prefix)?.parse::<usize>().ok()?, along(&b.rect)))).min_by(|a, b| dist(a.1, v).total_cmp(&dist(b.1, v))).map(|(i, _)| i)
            };
            if let Some(c) = nearest("column-", |r| (r.x, r.x + r.w), at.x).and_then(|i| columns.get(i)).filter(|c| !c.is_empty()) {
                set("column", c.clone());
            }
            if let Some(r) = nearest("row-", |r| (r.y, r.y + r.h), at.y).and_then(|i| rows.get(i)).filter(|r| !r.is_empty()) {
                set("row", r.clone());
            }
        }
        Notation::Bar | Notation::Line | Notation::Waterfall | Notation::Radar | Notation::Polar => {
            let cats = m.by_role(roles, "category");
            let series = roles.properties.get("value").cloned().unwrap_or_default();
            // Which series: a bar's or point's id says; a wedge or a step is the first.
            let j = block.strip_prefix("bar-").or_else(|| block.strip_prefix("point-")).and_then(|r| r.split('-').next()?.parse::<usize>().ok()).unwrap_or(0);
            let p = series.get(j)?.predicate.clone();
            let all: Vec<f64> = series.iter().flat_map(|s| cats.iter().filter_map(|c| c.properties.get(&s.predicate)?.trim().parse::<f64>().ok())).collect();
            let mine: Vec<f64> = cats.iter().filter_map(|c| c.properties.get(&p)?.trim().parse::<f64>().ok()).collect();
            let h = f64::from(charts::PLOT_H);
            let v = match n {
                Notation::Bar => {
                    let top = charts::nice(all.iter().copied().fold(0.0, f64::max)).1;
                    ((h - f64::from(at.y)) / h * top).max(0.0)
                }
                Notation::Line => {
                    let (lo_v, hi_v) = all.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                    let lo = if lo_v >= 0.0 { 0.0 } else { -charts::nice(-lo_v).1 };
                    let top = lo + charts::nice(hi_v - lo).1;
                    lo + (h - f64::from(at.y)) / h * (top - lo)
                }
                Notation::Waterfall => {
                    // The first value is the start total; each later one changes the total, so the
                    // drop point is the total after it.
                    let i = cats.iter().position(|c| c.iri == iri)?;
                    let totals: Vec<f64> = mine.iter().scan(0.0, |t, v| { *t += v; Some(*t) }).collect();
                    let top = charts::nice(totals.iter().copied().fold(0.0, f64::max)).1;
                    let at_v = ((h - f64::from(at.y)) / h * top).max(0.0);
                    if i == 0 { at_v } else { at_v - totals[i - 1] }
                }
                Notation::Radar => {
                    let top = charts::nice(all.iter().copied().fold(0.0, f64::max)).1;
                    f64::from(at.x.hypot(at.y) / charts::RADIUS) * top
                }
                _ => {
                    let top = charts::nice(mine.iter().copied().fold(0.0, f64::max)).1;
                    f64::from(at.x.hypot(at.y) / charts::RADIUS).powi(2) * top
                }
            };
            // Only a waterfall's change, or a line chart that already goes below zero, may be negative.
            let signed = n == Notation::Waterfall || n == Notation::Line && all.iter().any(|v| *v < 0.0);
            let v = if signed { v } else { v.max(0.0) };
            // The mark's own series: its property, not the role's first binding.
            let w = written(v, whole(mine));
            if e.properties.get(&p) != Some(&w) {
                values.insert(p, w);
            }
        }
        Notation::Scatter => {
            let items = m.by_role(roles, "item");
            let col = |r: &str| items.iter().filter_map(|x| roles.value(r, x)?.trim().parse::<f64>().ok()).collect::<Vec<_>>();
            let (xs, ys) = (col("x"), col("y"));
            let tx = charts::nice(xs.iter().copied().fold(0.0, f64::max)).1;
            let ty = charts::nice(ys.iter().copied().fold(0.0, f64::max)).1;
            set("x", written((f64::from(at.x / charts::SCATTER_W) * tx).max(0.0), whole(xs)));
            set("y", written(((f64::from(charts::PLOT_H) - f64::from(at.y)) / f64::from(charts::PLOT_H) * ty).max(0.0), whole(ys)));
        }
        Notation::Quadrant => {
            let items = m.by_role(roles, "item");
            let col = |r: &str| items.iter().filter_map(|x| roles.value(r, x)?.trim().parse::<f64>().ok()).collect::<Vec<_>>();
            let (xs, ys) = (col("x"), col("y"));
            let span = |v: &[f64]| v.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
            let ((x0, x1), (y0, y1)) = (span(&xs), span(&ys));
            let q = f64::from(strategy::Q);
            let nx = (f64::from(at.x) / q).clamp(0.0, 1.0);
            let ny = (1.0 - f64::from(at.y) / q).clamp(0.0, 1.0);
            // A position is relative to the values' range; the range's ends stay where they are.
            set("x", written(if x1 > x0 { x0 + nx * (x1 - x0) } else { x0 }, whole(xs)));
            set("y", written(if y1 > y0 { y0 + ny * (y1 - y0) } else { y0 }, whole(ys)));
        }
        _ => return None,
    }
    if values.is_empty() {
        return None;
    }
    let said: Vec<String> = values.iter().map(|(p, v)| format!("{} to {v}", short(p))).collect();
    Some(DragEdit { element: iri, values, what: format!("setting {}'s {}", e.label, said.join(" and ")) })
}

fn dist((a, b): (f32, f32), v: f32) -> f32 {
    if v < a { a - v } else if v > b { v - b } else { 0.0 }
}

/// A date `YYYY-MM-DD…` in years.
fn years(v: &str) -> Result<f64, String> {
    let p: Vec<f64> = v.get(..10).unwrap_or(v).split('-').map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<_>>().ok_or_else(|| format!("`{v}` is not a date"))?;
    if p.len() != 3 {
        return Err(format!("`{v}` is not a date"));
    }
    // shortcut: months as twelfths and days as 1/365, as the EuroCom source does; use a calendar
    // when periods shorter than a month matter.
    Ok(p[0] + (p[1] - 1.0) / 12.0 + (p[2] - 1.0) / 365.0)
}

/// Tags blocks by id with the element they show, and wires with their relationship.
fn tag(mut f: Figure, blocks: &[(String, String)], wires: &[(String, String)]) -> Figure {
    for (id, iri) in blocks {
        for b in f.blocks.iter_mut().filter(|b| b.id == *id || b.id.starts_with(&format!("{id}/"))) {
            b.source = Source::Element(iri.clone());
        }
    }
    for (id, iri) in wires {
        if let Some(w) = f.wires.iter_mut().find(|w| w.id == *id) {
            w.source = Source::Relationship(iri.clone());
        }
    }
    f
}

/// A scope's facts: every `fact` property that applies, named by its predicate.
fn facts(roles: &Roles, e: &ModelElementV1) -> Vec<(String, String)> {
    roles.properties.get("fact").map(|ps| ps.iter().filter(|p| p.classes.contains(&e.kind)).filter_map(|p| Some((short(&p.predicate), e.properties.get(&p.predicate)?.clone()))).collect()).unwrap_or_default()
}

fn short(iri: &str) -> String {
    iri.rsplit(['#', '/', ':']).next().unwrap_or(iri).to_owned()
}

/// Why value `what` cannot be used, said after its element's name; `None` when `reads` takes it.
fn unread(what: &str, value: Option<&str>, kind: &str, reads: impl Fn(&str) -> bool) -> Option<String> {
    match value.filter(|v| !v.trim().is_empty()) {
        None => Some(format!("has no {what}")),
        Some(v) if reads(v) => None,
        Some(v) => Some(format!("has {what} `{v}`, which is not {kind}")),
    }
}

/// The value `n` places `e` by and cannot read, said after its name ("has no value"); `None`
/// when it has all of them, or fills no role that needs one.
fn lacks(n: Notation, roles: &Roles, e: &ModelElementV1) -> Option<String> {
    let is_number = |v: &str| v.trim().parse::<f64>().is_ok_and(f64::is_finite);
    let numbers = |of: &[&str]| of.iter().find_map(|r| unread(r, roles.value(r, e), "a number", is_number));
    let dates = |of: &[&str]| of.iter().find_map(|r| unread(r, roles.value(r, e), "a date", |v| years(v).is_ok()));
    // One value per series or column, each its own property.
    let series = || roles.properties.get("value").into_iter().flatten().find_map(|p| unread(&short(&p.predicate), e.properties.get(&p.predicate).map(String::as_str), "a number", is_number));
    let (role, lack) = match n {
        Notation::StockFlow => {
            let kind = roles.value("kind", e).map_or_else(|| short(&e.kind), String::from);
            let known = models::STOCK_FLOW_KINDS.contains(&kind.as_str());
            ("component", (!known).then(|| unread("kind", roles.value("kind", e), "stock, flow, cloud or auxiliary", |_| false)).flatten())
        }
        Notation::Pyramid => ("level", numbers(if roles.properties.contains_key("value") { &["value"] } else { &["rank"] })),
        Notation::Treemap => ("part", numbers(&["value"])),
        Notation::Timeline => ("event", dates(&["date"])),
        Notation::Gantt => ("task", dates(&["start", "end"])),
        Notation::ScheduleNetwork => ("activity", numbers(&["duration"])),
        Notation::UserJourney => ("moment", numbers(&["feeling"])),
        Notation::Bar | Notation::Line | Notation::Radar | Notation::Polar | Notation::Waterfall => ("category", series()),
        Notation::Heatmap => ("row", series()),
        Notation::Scatter | Notation::Quadrant => ("item", numbers(&["x", "y"])),
        Notation::UnitGrid => ("part", numbers(&["count"])),
        Notation::Wardley => ("capability", numbers(&["visibility", "evolution"])),
        Notation::Exploded => ("part", numbers(&["width", "depth", "height"])),
        Notation::Plan => ("room", numbers(&["x", "y", "width", "depth"])),
        _ => return None,
    };
    lack.filter(|_| roles.is(role, e))
}

/// The stages of a closed loop of `next` links, in its order; empty when no links close one.
fn cycle<'a>(roles: &Roles, m: &Model<'a>) -> Vec<&'a ModelElementV1> {
    let mut on = m.by_role(roles, "stage");
    let leads: BTreeMap<&str, Vec<&str>> = on.iter().map(|s| (s.iri.as_str(), m.across(roles, "next", &s.iri).into_iter().filter(|o| *o != s.iri).collect())).collect();
    // A stage that leads to none of the others, or that none leads to, is on no loop; without it,
    // the one before or after it may be on none either.
    loop {
        let to = |a: &ModelElementV1, b: &ModelElementV1| leads[a.iri.as_str()].contains(&b.iri.as_str());
        let kept: Vec<&ModelElementV1> = on.iter().copied().filter(|s| on.iter().any(|o| to(s, o)) && on.iter().any(|o| to(o, s))).collect();
        if kept.len() == on.len() {
            break;
        }
        on = kept;
    }
    let mut order: Vec<&ModelElementV1> = on.first().copied().into_iter().collect();
    while let Some(last) = order.last() {
        let Some(next) = leads[last.iri.as_str()].iter().find_map(|i| on.iter().copied().find(|o| o.iri == *i)) else { return Vec::new() };
        if let Some(i) = order.iter().position(|o| o.iri == next.iri) {
            // Stages passed on the way into the loop are not on it.
            order.drain(..i);
            break;
        }
        order.push(next);
    }
    order
}

/// `m` without the elements `n` cannot place yet, and those, each with why: a value or link
/// its type needs is missing, as it is for every new element.
fn place<'a>(n: Notation, roles: &Roles, m: &Model<'a>) -> (Model<'a>, Vec<(&'a ModelElementV1, String)>) {
    let waiting: Vec<(&ModelElementV1, String)> = match n {
        Notation::Flywheel => {
            let on: BTreeSet<&str> = cycle(roles, m).iter().map(|s| s.iri.as_str()).collect();
            m.by_role(roles, "stage").into_iter().filter(|s| !on.contains(s.iri.as_str())).map(|s| (s, "is not on a closed loop".to_owned())).collect()
        }
        Notation::Venn => {
            let sets = m.by_role(roles, "set");
            let (drawn, over) = sets.split_at(sets.len().min(3));
            let in_set = m.links(roles, "in_set");
            let within = |x: &ModelElementV1, sets: &[&ModelElementV1]| in_set.iter().any(|l| sets.iter().any(|s| (l.source == x.iri && l.target == s.iri) || (l.source == s.iri && l.target == x.iri)));
            let member = |x: &ModelElementV1| if within(x, over) { Some("is in a set that is not drawn") } else if within(x, drawn) { None } else { Some("is in no set") };
            over.iter().map(|s| (*s, "is one set more than the three a Venn draws".to_owned())).chain(m.by_role(roles, "member").into_iter().filter_map(|x| Some((x, member(x)?.to_owned())))).collect()
        }
        _ => m.elements.iter().filter_map(|e| Some((*e, lacks(n, roles, e)?))).collect(),
    };
    let left: BTreeSet<&str> = waiting.iter().map(|(e, _)| e.iri.as_str()).collect();
    (Model { elements: m.elements.iter().copied().filter(|e| !left.contains(e.iri.as_str())).collect(), links: m.links }, waiting)
}

/// Draws each waiting element as a dashed box in rows under `f`, so it can still be selected
/// and given what it lacks, and notes why it waits.
fn set_below(f: &mut Figure, waiting: &[(&ModelElementV1, String)]) {
    const GAP: f32 = 12.0;
    let (left, right) = (f.bounds.x, f.bounds.x + f.bounds.w.max(400.0));
    let (mut x, mut y, mut row_h) = (left, f.bounds.y + f.bounds.h + 2.0 * GAP, 0.0f32);
    for (e, why) in waiting {
        let lines = titled(&e.label, 18, why);
        let (w, h) = around(&Outline::Box, measure(&lines), (120.0, 44.0));
        if x > left && x + w > right {
            (x, y, row_h) = (left, y + row_h + GAP, 0.0);
        }
        let at = r(x, y, w, h);
        f.blocks.push(Block { source: Source::Element(e.iri.clone()), runs: centred(at, &lines), dashed: true, ..block(e.iri.clone(), Role::Node, Outline::Box, at, format!("{}, not placed yet: it {why}", e.label)) });
        f.bounds = union(f.bounds, at);
        (x, row_h) = (x + w + GAP, row_h.max(h));
    }
    f.legend.push((Swatch::DashedBox, "not placed yet: it lacks a value or link".into()));
    // Each box says its own reason; the note names the first few.
    let named: Vec<String> = waiting.iter().take(5).map(|(e, why)| format!("{} {why}", e.label)).collect();
    let more = if waiting.len() > named.len() { format!("; and {} more", waiting.len() - named.len()) } else { String::new() };
    f.notes.push(format!("Not placed yet: {}{more}.", named.join("; ")));
}

/// `n` built from `m` through `roles`, titled `title`. An element without a value or link its
/// type needs does not stop the rest: it is a dashed box under the figure, and
/// [`Figure::notes`] says what it lacks.
pub fn build(n: Notation, title: &str, roles: &Roles, m: &Model) -> Result<Figure, String> {
    let (placed, waiting) = place(n, roles, m);
    if waiting.is_empty() {
        return drawn(n, title, roles, m);
    }
    let mut f = finish(n, title, Vec::new(), Vec::new(), Vec::new());
    if placed.elements.iter().any(|e| roles.resources.values().any(|c| c.contains(&e.kind))) {
        match drawn(n, title, roles, &placed) {
            Ok(rest) => f = rest,
            Err(e) => f.notes.push(format!("Not drawn: {e}.")),
        }
    }
    set_below(&mut f, &waiting);
    Ok(f)
}

/// [`build`] of a model whose every element can be placed.
fn drawn(n: Notation, title: &str, roles: &Roles, m: &Model) -> Result<Figure, String> {
    let t = title.to_owned();
    let id = |e: &ModelElementV1| (e.iri.clone(), e.iri.clone());
    match n {
        Notation::Architecture | Notation::CurrentState | Notation::HighLevel | Notation::Deployment | Notation::Nested | Notation::Layers | Notation::Medallion | Notation::Integration | Notation::Sbgn | Notation::StockFlow => {
            let mut scopes: Vec<Scope> = m
                .by_role(roles, "scope")
                .iter()
                .map(|s| {
                    let mut k = Scope::default();
                    (k.id, k.name, k.kind) = (s.iri.clone(), s.label.clone(), roles.value("kind", s).map_or_else(|| short(&s.kind), String::from));
                    (k.tag, k.note) = (roles.value("tag", s).unwrap_or_default().to_owned(), roles.value("note", s).unwrap_or_default().to_owned());
                    k.facts = facts(roles, s);
                    k
                })
                .collect();
            // A scope's parent: the scope that contains it.
            for i in 0..scopes.len() {
                let me = scopes[i].id.clone();
                scopes[i].parent = m.links(roles, "contains").iter().find(|l| l.target == me && scopes.iter().any(|s| s.id == l.source)).map(|l| l.source.clone());
            }
            let mut groups = BTreeSet::new();
            let components: Vec<Component> = m
                .by_role(roles, "component")
                .iter()
                .map(|c| {
                    let mut k = Component::default();
                    (k.id, k.name, k.kind) = (c.iri.clone(), c.label.clone(), roles.value("kind", c).map_or_else(|| short(&c.kind), String::from));
                    k.tag = roles.value("tag", c).map_or_else(|| short(&c.kind).trim_start_matches('d').to_owned(), String::from);
                    k.note = roles.value("note", c).unwrap_or_default().to_owned();
                    k.scope = m.links(roles, "contains").iter().find(|l| l.target == c.iri && scopes.iter().any(|s| s.id == l.source)).map(|l| l.source.clone());
                    if let (None, Some(g)) = (&k.scope, roles.value("group", c)) {
                        groups.insert(g.to_owned());
                        k.scope = Some(format!("group:{g}"));
                    }
                    k.artifacts = m.across(roles, "artifact", &c.iri).iter().map(|a| (m.label(a), String::new())).collect();
                    k.artifact_ids = m.across(roles, "artifact", &c.iri).iter().map(|a| a.to_string()).collect();
                    k
                })
                .collect();
            for g in groups {
                let mut k = Scope::default();
                (k.id, k.name) = (format!("group:{g}"), g);
                scopes.push(k);
            }
            // A link joins components, or tiers (a medallion's promotions).
            let drawn = |i: &str| components.iter().any(|c| c.id == i) || scopes.iter().any(|s| s.id == i);
            let links = m
                .links(roles, "link")
                .iter()
                .filter(|l| drawn(&l.source) && drawn(&l.target))
                .map(|l| {
                    let mut k = Link::default();
                    (k.id, k.kind, k.from, k.to, k.label) = (l.iri.clone(), short(&l.kind), l.source.clone(), l.target.clone(), l.label.clone());
                    k
                })
                .collect();
            figure(n, &Landscape { title: t, axis: roles.param("axis").unwrap_or_default().to_owned(), scopes, components, links })
        }
        Notation::Delta => Err("an architecture delta compares two revisions of the model; it is drawn, not edited".into()),
        Notation::Schema => {
            let tables = m.by_role(roles, "table");
            let classes = tables.iter().map(|x| class::Class { id: x.iri.clone(), name: x.label.clone(), ..class::Class::default() }).collect();
            let relations = m.links(roles, "key").iter().map(|l| class::Relation { id: l.iri.clone(), kind: EdgeKind::Association, from: l.source.clone(), to: l.target.clone(), name: l.label.clone(), ends: Default::default(), constraint: String::new(), keys: Default::default() }).collect();
            models::schema(&t, &class::ClassModel { classes, relations })
        }
        Notation::Dependency => {
            let nodes = m.by_role(roles, "node");
            let at = |i: &str| nodes.iter().position(|x| x.iri == i);
            let g = Graph {
                nodes: nodes.iter().map(|x| Node { id: x.iri.clone(), name: x.label.clone(), note: short(&x.kind), size: node_size(&x.label), properties: vec![Property { name: "IRI", value: x.iri.clone() }], class: None }).collect(),
                edges: m.links(roles, "depends").iter().filter_map(|l| Some(Edge { id: l.iri.clone(), from: at(&l.source)?, to: at(&l.target)?, kind: EdgeKind::Link, name: l.label.clone(), ends: None, properties: Vec::new() })).collect(),
            };
            Ok(models::dependency(&t, &g))
        }
        Notation::Trace => {
            let cite = |role: &str, r: &str| m.links(roles, role).iter().find_map(|l| if l.source == r { Some(l.target.clone()) } else if l.target == r { Some(l.source.clone()) } else { None }).map(|o| models::Cited { id: m.label(&o), text: m.element(&o).and_then(|e| roles.value("text", e)).unwrap_or_default().to_owned() });
            let reqs = m.by_role(roles, "requirement");
            let rows = reqs.iter().map(|r| models::TraceRow { id: r.label.clone(), statement: roles.value("statement", r).unwrap_or_default().to_owned(), source: cite("derives", &r.iri).unwrap_or_default(), design: cite("satisfies", &r.iri), test: cite("verifies", &r.iri), focal: false }).collect();
            let f = models::trace(&models::Trace { title: t, rows })?;
            let mut tags = Vec::new();
            for r in &reqs {
                tags.push((format!("{}:requirement", r.label), r.iri.clone()));
                for (role, cell) in [("derives", "source"), ("satisfies", "design"), ("verifies", "verification")] {
                    if let Some(o) = m.links(roles, role).iter().find_map(|l| if l.source == r.iri { Some(l.target.clone()) } else if l.target == r.iri { Some(l.source.clone()) } else { None }) {
                        tags.push((format!("{}:{cell}", r.label), o));
                    }
                }
            }
            Ok(tag(f, &tags, &[]))
        }
        Notation::Matrix => {
            let (rows, cols) = (m.by_role(roles, "row"), m.by_role(roles, "column"));
            let mut cells = Vec::new();
            let mut tags: Vec<(String, String)> = rows.iter().enumerate().map(|(i, r)| (format!("component-{i}"), r.iri.clone())).chain(cols.iter().enumerate().map(|(j, c)| (format!("role-{j}"), c.iri.clone()))).collect();
            for l in m.links(roles, "access") {
                let (Some(i), Some(j)) = (rows.iter().position(|r| r.iri == l.source || r.iri == l.target), cols.iter().position(|c| c.iri == l.source || c.iri == l.target)) else { continue };
                let w = l.label.to_lowercase();
                let level = if w.contains("admin") || w.contains("full") { models::Level::Full } else if w.contains("write") || w.contains("r/w") { models::Level::ReadWrite } else { models::Level::Read };
                cells.push(models::Cell { row: i, col: j, value: l.label.clone(), level, sub: String::new(), focal: false });
                tags.push((format!("cell-{i}-{j}"), l.source.clone()));
            }
            let f = models::matrix(&models::Matrix { title: t, roles: cols.iter().map(|c| (c.label.clone(), String::new())).collect(), components: rows.iter().map(|r| (r.label.clone(), String::new())).collect(), cells, none_label: "No access".into() })?;
            Ok(tag(f, &tags, &[]))
        }
        Notation::Sequence => {
            let participants = m.by_role(roles, "participant").iter().map(|p| flow::Participant { id: p.iri.clone(), name: p.label.clone(), kind: short(&p.kind).trim_start_matches('d').to_lowercase() }).collect();
            let messages = m.links(roles, "message").iter().map(|l| flow::Message { id: l.iri.clone(), from: l.source.clone(), to: l.target.clone(), label: if l.label.is_empty() { short(&l.kind) } else { l.label.clone() }, reply: false, focal: false }).collect();
            flow::sequence(&flow::Sequence { title: t, participants, messages })
        }
        Notation::Kanban | Notation::StoryMap | Notation::ServiceBlueprint | Notation::EventModeling => {
            let cards = m.by_role(roles, "card");
            let (columns, rows) = board_axes(roles, &cards);
            let at = |v: &[String], x: Option<&str>| v.iter().position(|k| Some(k.as_str()) == x).unwrap_or(0);
            let cards_v = cards.iter().map(|c| board::Card { id: c.iri.clone(), row: at(&rows, roles.value("row", c)), col: at(&columns, roles.value("column", c)), text: c.label.clone(), ..board::Card::default() }).collect();
            let links = m.links(roles, "link").iter().map(|l| board::CardLink { from: l.source.clone(), to: l.target.clone(), label: l.label.clone(), id: None }).collect();
            board::board(n, &board::Board { title: t, columns, rows, cards: cards_v, links, ..board::Board::default() })
        }
        Notation::Tree | Notation::OrgChart => {
            let nodes = m.by_role(roles, "node");
            let tn = nodes.iter().map(|x| hierarchy::TreeNode { id: x.iri.clone(), parent: m.across(roles, "parent", &x.iri).first().map(|p| (*p).to_owned()), label: x.label.clone(), note: roles.value("note", x).unwrap_or_default().to_owned(), ..hierarchy::TreeNode::default() }).collect();
            let f = hierarchy::tree(n, &hierarchy::Tree { title: t, nodes: tn })?;
            // A connector is the relationship it stands for, found by its two ends.
            let wires: Vec<(String, String)> = f.wires.iter().filter_map(|w| {
                let (p, c) = w.id.split_once("->")?;
                m.links(roles, "parent").iter().find(|l| (l.source == p && l.target == c) || (l.source == c && l.target == p)).map(|l| (w.id.clone(), l.iri.clone()))
            }).collect();
            Ok(tag(f, &[], &wires))
        }
        Notation::Pyramid => {
            let funnel = roles.properties.contains_key("value");
            let mut levels = m.by_role(roles, "level").into_iter().map(|x| Ok((if funnel { -number(roles, "value", x)? } else { number(roles, "rank", x)? }, x))).collect::<Result<Vec<_>, String>>()?;
            levels.sort_by(|a, b| a.0.total_cmp(&b.0));
            let f = hierarchy::pyramid(&hierarchy::Ranked { title: t, levels: levels.iter().map(|(v, x)| hierarchy::Level { label: x.label.clone(), value: funnel.then_some(-*v), note: if funnel { String::new() } else { format!("rank {v}") }, ..hierarchy::Level::default() }).collect(), funnel })?;
            let tags: Vec<(String, String)> = levels.iter().enumerate().flat_map(|(i, (_, x))| [(format!("level-{i}"), x.iri.clone()), (format!("bar-{i}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Venn => {
            let sets = m.by_role(roles, "set");
            let members = m.by_role(roles, "member");
            let in_set = m.links(roles, "in_set");
            let regions = members.iter().map(|x| hierarchy::Region { sets: sets.iter().enumerate().filter(|(_, s)| in_set.iter().any(|l| (l.source == x.iri && l.target == s.iri) || (l.source == s.iri && l.target == x.iri))).map(|(i, _)| i).collect(), label: x.label.clone(), ..hierarchy::Region::default() }).collect();
            let f = hierarchy::venn(&hierarchy::Venn { title: t, sets: sets.iter().map(|s| s.label.clone()).collect(), regions, ..hierarchy::Venn::default() })?;
            let tags: Vec<(String, String)> = members.iter().enumerate().map(|(j, x)| (format!("region-{j}"), x.iri.clone())).chain(sets.iter().enumerate().map(|(i, s)| (format!("name-{i}"), s.iri.clone()))).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Treemap => {
            let parts = m.by_role(roles, "part");
            let built = parts.iter().map(|x| Ok(hierarchy::Part { id: Some(x.iri.clone()), group: roles.value("group", x).unwrap_or("All").to_owned(), label: x.label.clone(), value: number(roles, "value", x)?, ..hierarchy::Part::default() })).collect::<Result<Vec<_>, String>>()?;
            hierarchy::treemap(&hierarchy::Treemap { title: t, unit: roles.param("unit").unwrap_or_default().to_owned(), parts: built })
        }
        Notation::Fishbone => {
            let effect = m.by_role(roles, "effect").first().map_or_else(|| "Effect".to_owned(), |e| e.label.clone());
            let cats = m.by_role(roles, "category");
            let causes = m.by_role(roles, "cause");
            let of = |c: &ModelElementV1| -> Vec<&ModelElementV1> { causes.iter().copied().filter(|x| m.links(roles, "causes").iter().any(|l| (l.source == x.iri && l.target == c.iri) || (l.source == c.iri && l.target == x.iri))).collect() };
            let bones = cats.iter().map(|c| hierarchy::Bone { name: c.label.clone(), causes: of(c).iter().map(|x| x.label.clone()).collect() }).collect();
            let f = hierarchy::fishbone(&hierarchy::Fishbone { title: t, effect, bones, focal: None })?;
            let mut tags: Vec<(String, String)> = m.by_role(roles, "effect").iter().map(|e| ("effect".to_owned(), e.iri.clone())).collect();
            for (i, c) in cats.iter().enumerate() {
                tags.push((format!("category-{i}"), c.iri.clone()));
                tags.extend(of(c).iter().enumerate().map(|(j, x)| (format!("cause-{i}-{j}"), x.iri.clone())));
            }
            Ok(tag(f, &tags, &[]))
        }
        Notation::Flywheel => {
            let order = cycle(roles, m);
            if order.is_empty() {
                return Err("a loop needs stages whose links close a cycle; it would invent the missing link".into());
            }
            let hub = m.by_role(roles, "hub").first().map(|h| h.label.clone()).unwrap_or_default();
            let f = hierarchy::flywheel(&hierarchy::Cycle { title: t, hub, stages: order.iter().map(|s| (s.label.clone(), String::new())).collect(), focal: None, links: None, stage_ids: Vec::new() })?;
            let mut tags: Vec<(String, String)> = order.iter().enumerate().map(|(i, s)| (format!("stage-{i}"), s.iri.clone())).collect();
            tags.extend(m.by_role(roles, "hub").iter().map(|h| ("hub".to_owned(), h.iri.clone())));
            Ok(tag(f, &tags, &[]))
        }
        Notation::Timeline => {
            let mut events = m.by_role(roles, "event").into_iter().map(|x| Ok((years(roles.value("date", x).unwrap_or_default())?, x))).collect::<Result<Vec<_>, String>>()?;
            events.sort_by(|a, b| a.0.total_cmp(&b.0));
            let from = events.first().map_or(0.0, |e| e.0.floor());
            let to = events.last().map_or(1.0, |e| e.0.floor() + 1.0);
            let ticks = (from as i32..=to as i32).map(|y| (f64::from(y) - from, y.to_string())).collect();
            let ev = events.iter().map(|(at, x)| planning::Event { at: at - from, when: roles.value("date", x).unwrap_or_default().to_owned(), title: x.label.clone(), note: String::new(), focal: false, element: None }).collect();
            let f = planning::timeline(&planning::Timeline { title: t, from: 0.0, to: (to - from).max(1.0), ticks, events: ev })?;
            let tags: Vec<(String, String)> = events.iter().enumerate().flat_map(|(i, (_, x))| [(format!("event-{i}"), x.iri.clone()), (format!("dot-{i}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Gantt => {
            let items = m.by_role(roles, "task").into_iter().map(|x| Ok((years(roles.value("start", x).unwrap_or_default())?, years(roles.value("end", x).unwrap_or_default())?, x))).collect::<Result<Vec<_>, String>>()?;
            let from = items.iter().map(|i| i.0).fold(f64::MAX, f64::min).floor();
            let to = items.iter().map(|i| i.1).fold(f64::MIN, f64::max).ceil().max(from + 1.0);
            let phase = |x: &ModelElementV1| roles.value("phase", x).map(String::from).or_else(|| m.across(roles, "lane", &x.iri).first().map(|l| m.label(l))).unwrap_or_default();
            let mut tasks: Vec<planning::Task> = items.iter().map(|(s, e, x)| planning::Task { id: x.iri.clone(), phase: phase(x), name: x.label.clone(), start: s - from, end: e - from, milestone: (e - s).abs() < 1e-9, focal: false, lane_element: None }).collect();
            tasks.sort_by(|a, b| a.phase.cmp(&b.phase).then(a.start.total_cmp(&b.start)));
            let deps = m.links(roles, "after").iter().map(|l| (l.source.clone(), l.target.clone())).collect();
            planning::gantt(&planning::Gantt { title: t, periods: (from as i32..to as i32).map(|y| y.to_string()).collect(), tasks, deps })
        }
        Notation::ScheduleNetwork => {
            let acts = m.by_role(roles, "activity");
            let activities = acts.iter().map(|x| Ok(planning::Activity { id: x.iri.clone(), name: x.label.clone(), days: number(roles, "duration", x)?, after: m.links(roles, "after").iter().filter(|l| l.target == x.iri).map(|l| l.source.clone()).collect() })).collect::<Result<_, String>>()?;
            planning::schedule_network(&planning::Network { title: t, activities })
        }
        Notation::Steps => {
            let steps = ordered(roles, m.by_role(roles, "step"));
            let current = steps.iter().position(|s| roles.value("state", s).is_some_and(|v| v.eq_ignore_ascii_case("current")));
            let f = planning::steps(&planning::Steps { title: t, steps: steps.iter().map(|s| (s.label.clone(), String::new())).collect(), current })?;
            let tags: Vec<(String, String)> = steps.iter().enumerate().flat_map(|(i, s)| [(format!("step-{i}"), s.iri.clone()), (format!("label-{i}"), s.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::GitGraph => {
            let commits = ordered(roles, m.by_role(roles, "commit"));
            let mut branches: Vec<String> = Vec::new();
            for c in &commits {
                let b = roles.value("branch", c).unwrap_or("main").to_owned();
                if !branches.contains(&b) {
                    branches.push(b);
                }
            }
            let cs = commits.iter().map(|c| planning::Commit { id: c.iri.clone(), branch: roles.value("branch", c).unwrap_or("main").to_owned(), message: c.label.clone(), parents: m.across(roles, "parent", &c.iri).iter().map(|p| (*p).to_owned()).collect(), tag: roles.value("tag", c).unwrap_or_default().to_owned(), focal: false }).collect();
            planning::git_graph(&planning::GitGraph { title: t, branches, commits: cs })
        }
        Notation::UserJourney => {
            let moments = ordered(roles, m.by_role(roles, "moment"));
            let ms = moments.iter().map(|x| Ok(planning::Moment { stage: roles.value("stage", x).unwrap_or_default().to_owned(), action: x.label.clone(), feeling: number(roles, "feeling", x)?.round().clamp(-2.0, 2.0) as i8, note: roles.value("note", x).unwrap_or_default().to_owned(), focal: false })).collect::<Result<_, String>>()?;
            let f = planning::user_journey(&planning::Journey { title: t, persona: roles.param("persona").unwrap_or("Person").to_owned(), moments: ms })?;
            let tags: Vec<(String, String)> = moments.iter().enumerate().flat_map(|(i, x)| [(format!("moment-{i}"), x.iri.clone()), (format!("dot-{i}"), x.iri.clone()), (format!("note-{i}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Bar | Notation::Line | Notation::Radar | Notation::Polar | Notation::Waterfall => {
            let cats = ordered(roles, m.by_role(roles, "category"));
            let series_roles = roles.properties.get("value").cloned().unwrap_or_default();
            let mut series = Vec::new();
            for p in &series_roles {
                let values = cats.iter().map(|c| c.properties.get(&p.predicate).ok_or_else(|| format!("{} has no {}", c.label, short(&p.predicate))).and_then(|v| v.trim().parse::<f64>().map_err(|_| format!("{}'s {} `{v}` is not a number", c.label, short(&p.predicate))))).collect::<Result<Vec<_>, String>>()?;
                series.push(charts::Series { name: short(&p.predicate), values, focal: false });
            }
            let c = charts::Chart { title: t, unit: roles.param("unit").unwrap_or_default().to_owned(), categories: cats.iter().map(|c| c.label.clone()).collect(), series, focal: None, elements: Vec::new() };
            let f = match n {
                Notation::Bar => charts::bar(&c),
                Notation::Line => charts::line_chart(&c),
                Notation::Radar => charts::radar(&c),
                Notation::Polar => charts::polar(&c),
                _ => charts::waterfall(&c),
            }?;
            let mut tags: Vec<(String, String)> = Vec::new();
            for (i, x) in cats.iter().enumerate() {
                for j in 0..c.series.len() {
                    tags.extend([(format!("bar-{j}-{i}"), x.iri.clone()), (format!("point-{j}-{i}"), x.iri.clone())]);
                }
                tags.extend([(format!("wedge-{i}"), x.iri.clone()), (format!("step-{i}"), x.iri.clone()), (format!("category-{i}"), x.iri.clone())]);
            }
            Ok(tag(f, &tags, &[]))
        }
        Notation::Scatter => {
            let items = m.by_role(roles, "item");
            let (xs, ys) = (roles.properties.get("x").and_then(|v| v.first()).map(|p| short(&p.predicate)).unwrap_or_else(|| "x".into()), roles.properties.get("y").and_then(|v| v.first()).map(|p| short(&p.predicate)).unwrap_or_else(|| "y".into()));
            let dots = items.iter().map(|x| Ok(charts::Dot { label: x.label.clone(), x: number(roles, "x", x)?, y: number(roles, "y", x)?, group: roles.value("group", x).unwrap_or_default().to_owned(), element: None })).collect::<Result<_, String>>()?;
            let f = charts::scatter(&charts::Scatter { title: t, x_name: xs, y_name: ys, dots, focal: None })?;
            let tags: Vec<(String, String)> = items.iter().enumerate().map(|(k, x)| (format!("dot-{k}"), x.iri.clone())).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Heatmap => {
            let rows = m.by_role(roles, "row");
            let cols = roles.properties.get("value").cloned().unwrap_or_default();
            let values = rows.iter().map(|r| cols.iter().map(|p| r.properties.get(&p.predicate).and_then(|v| v.trim().parse::<f64>().ok()).map(Some).ok_or_else(|| format!("{} has no number for {}", r.label, short(&p.predicate)))).collect::<Result<Vec<_>, String>>()).collect::<Result<Vec<_>, String>>()?;
            let f = charts::heatmap(&charts::Heat { title: t, unit: roles.param("unit").unwrap_or_default().to_owned(), rows: rows.iter().map(|r| r.label.clone()).collect(), columns: cols.iter().map(|p| short(&p.predicate)).collect(), values, focal: None, row_elements: Vec::new() })?;
            let tags: Vec<(String, String)> = rows.iter().enumerate().flat_map(|(i, r)| std::iter::once((format!("row-{i}"), r.iri.clone())).chain((0..cols.len()).map(move |j| (format!("cell-{i}-{j}"), r.iri.clone())))).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Sankey => {
            let pred = roles.properties.get("value").and_then(|v| v.first()).map(|p| p.predicate.clone()).unwrap_or_else(|| "value".into());
            let flows_l = m.links(roles, "flow");
            let flows = flows_l.iter().map(|l| Ok(charts::Flow { from: m.label(&l.source), to: m.label(&l.target), value: l.properties.get(&pred).and_then(|v| v.trim().parse().ok()).ok_or_else(|| format!("flow {} has no {}", l.iri, short(&pred)))? })).collect::<Result<_, String>>()?;
            let f = charts::sankey(&charts::Sankey { title: t, unit: roles.param("unit").unwrap_or_default().to_owned(), flows, focal: None })?;
            // Nodes are named in order of first appearance in the flows.
            let mut names: Vec<&str> = Vec::new();
            for l in &flows_l {
                for e in [&l.source, &l.target] {
                    if !names.contains(&e.as_str()) {
                        names.push(e);
                    }
                }
            }
            let mut tags: Vec<(String, String)> = names.iter().enumerate().flat_map(|(i, e)| [(format!("node-{i}"), (*e).to_owned()), (format!("label-{i}"), (*e).to_owned())]).collect();
            // A flow band shows its relationship: tagged by its source end, selected as the relationship.
            tags.extend(flows_l.iter().enumerate().map(|(e, l)| (format!("flow-{e}"), l.source.clone())));
            Ok(tag(f, &tags, &[]))
        }
        Notation::UnitGrid => {
            let parts = m.by_role(roles, "part");
            let counts = parts.iter().map(|x| Ok(number(roles, "count", x)?.round().max(0.0) as usize)).collect::<Result<Vec<_>, String>>()?;
            let f = charts::unit_grid(&charts::Units { title: t, each: roles.param("each").unwrap_or("one").to_owned(), parts: parts.iter().zip(&counts).map(|(x, c)| (x.label.clone(), *c)).collect(), focal: None })?;
            let mut tags: Vec<(String, String)> = parts.iter().enumerate().map(|(c, x)| (format!("part-{c}"), x.iri.clone())).collect();
            let mut k = 0;
            for (x, c) in parts.iter().zip(&counts) {
                for _ in 0..*c {
                    tags.push((format!("unit-{k}"), x.iri.clone()));
                    k += 1;
                }
            }
            Ok(tag(f, &tags, &[]))
        }
        Notation::Quadrant => {
            let items = m.by_role(roles, "item");
            let pts = items.iter().map(|x| Ok((number(roles, "x", x)?, number(roles, "y", x)?))).collect::<Result<Vec<_>, String>>()?;
            let span = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
            let at = |v: f64, lo: f64, hi: f64| if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
            let name = |r: &str| roles.properties.get(r).and_then(|v| v.first()).map(|p| short(&p.predicate)).unwrap_or_else(|| r.into());
            let q = |k: &str| roles.param(k).unwrap_or_default().to_owned();
            let f = strategy::quadrant(&strategy::Quadrant {
                title: t,
                x_axis: (name("x"), x0.to_string(), x1.to_string()),
                y_axis: (name("y"), y0.to_string(), y1.to_string()),
                quadrants: [q("top_left"), q("top_right"), q("bottom_left"), q("bottom_right")],
                items: items.iter().zip(&pts).map(|(x, (a, b))| strategy::Item { label: x.label.clone(), x: at(*a, x0, x1), y: at(*b, y0, y1), focal: false, element: None }).collect(),
            })?;
            let tags: Vec<(String, String)> = items.iter().enumerate().flat_map(|(k, x)| [(format!("dot-{k}"), x.iri.clone()), (format!("label-{k}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Wardley => {
            let caps = m.by_role(roles, "capability");
            let capabilities = caps.iter().map(|x| Ok(strategy::Capability { id: x.iri.clone(), name: x.label.clone(), visibility: number(roles, "visibility", x)?, evolution: number(roles, "evolution", x)?, moving_to: roles.value("moving_to", x).and_then(|v| v.trim().parse().ok()), focal: false })).collect::<Result<_, String>>()?;
            let needs = m.links(roles, "needs").iter().map(|l| (l.source.clone(), l.target.clone())).collect();
            let f = strategy::wardley(&strategy::Wardley { title: t, capabilities, needs })?;
            let tags: Vec<(String, String)> = caps.iter().map(|x| (format!("{}-name", x.iri), x.iri.clone())).collect();
            let wires: Vec<(String, String)> = m.links(roles, "needs").iter().map(|l| (format!("{}->{}", l.source, l.target), l.iri.clone())).collect();
            Ok(tag(f, &tags, &wires))
        }
        Notation::Exploded => {
            let parts = ordered(roles, m.by_role(roles, "part"));
            let ps = parts.iter().map(|x| Ok(strategy::Part { name: x.label.clone(), note: String::new(), size: (number(roles, "width", x)? as f32, number(roles, "depth", x)? as f32, number(roles, "height", x)? as f32), focal: false })).collect::<Result<_, String>>()?;
            let f = strategy::exploded(&strategy::Exploded { title: t, parts: ps, gap: 1.0 })?;
            let tags: Vec<(String, String)> = parts.iter().enumerate().flat_map(|(i, x)| [(format!("part-{i}"), x.iri.clone()), (format!("label-{i}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Plan => {
            let rooms = m.by_role(roles, "room");
            let rs = rooms.iter().map(|x| Ok(strategy::Room { name: x.label.clone(), at: (number(roles, "x", x)? as f32, number(roles, "y", x)? as f32), size: (number(roles, "width", x)? as f32, number(roles, "depth", x)? as f32), focal: false })).collect::<Result<Vec<_>, String>>()?;
            let plate = rs.iter().fold((0.0f32, 0.0f32), |(w, d), r| (w.max(r.at.0 + r.size.0), d.max(r.at.1 + r.size.1)));
            let f = strategy::plan(&strategy::Plan { title: t, plate, rooms: rs })?;
            let tags: Vec<(String, String)> = rooms.iter().enumerate().flat_map(|(i, x)| [(format!("room-{i}"), x.iri.clone()), (format!("label-{i}"), x.iri.clone())]).collect();
            Ok(tag(f, &tags, &[]))
        }
        Notation::Flowchart | Notation::Swimlane | Notation::Process | Notation::DataFlow | Notation::StateMachine => Err(format!("a {} is edited by the flow editor", n.word())),
    }
    .map(|f| {
        // Marks a builder gave an element's IRI as their id (board cards, tree nodes, tasks, …)
        // already name it; ids are tagged here once more for the ones that did not.
        let tags: Vec<(String, String)> = m.elements.iter().map(|e| id(e)).collect();
        let mut f = tag(f, &tags, &[]);
        // Wires drawn from a model relationship keep its IRI.
        for w in f.wires.iter_mut() {
            if m.links.iter().any(|l| l.iri == w.id) {
                w.source = Source::Relationship(w.id.clone());
            }
        }
        // Only model facts are named: a mark the diagram made up (a group from a value, an axis,
        // a total) is view-only, and so never edited as an element.
        for b in f.blocks.iter_mut() {
            if b.source.id().is_some_and(|x| m.element(x).is_none()) {
                b.source = Source::ViewOnly;
            }
        }
        for w in f.wires.iter_mut() {
            if w.source.id().is_some_and(|x| !m.links.iter().any(|l| l.iri == x)) {
                w.source = Source::ViewOnly;
            }
        }
        f
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::Role;
    use crate::architecture::tests::assert_clean;
    use crate::linked_fixtures::fixture;

    /// Every editable notation builds from its fixture model: drawn cleanly, every element that
    /// fills a role drawn and named on a mark, every tag a model element or relationship.
    #[test]
    fn every_notation_builds_from_the_model_and_names_its_elements() {
        let mut built = 0;
        for n in Notation::ALL {
            let Some(fx) = fixture(n) else { continue };
            let roles = Roles::from_bindings(&fx.bindings, &fx.parameters);
            let model = Model { elements: fx.model.elements.iter().collect(), links: &fx.model.relationships };
            let f = build(n, &fx.title, &roles, &model).unwrap_or_else(|e| panic!("{}: {e}", n.word()));
            assert_clean(&f);
            let iris: BTreeSet<&str> = fx.model.elements.iter().map(|e| e.iri.as_str()).collect();
            let rels: BTreeSet<&str> = fx.model.relationships.iter().map(|r| r.iri.as_str()).collect();
            for b in &f.blocks {
                if let Source::Element(e) = &b.source {
                    assert!(iris.contains(e.as_str()), "{}: block {} names {e}, not in the model", n.word(), b.id);
                }
            }
            for w in &f.wires {
                if let Source::Relationship(r) = &w.source {
                    assert!(rels.contains(r.as_str()), "{}: wire {} names {r}", n.word(), w.id);
                }
            }
            let tagged: BTreeSet<&str> = f.blocks.iter().filter(|b| matches!(b.role, Role::Node | Role::Mark | Role::Scope | Role::Band)).filter_map(|b| b.source.id()).collect();
            // The integration diagram's sources and consumers are columns, not frames.
            let unframed = |e: &ModelElementV1| n == Notation::Integration && roles.is("scope", e) && !e.kind.ends_with("platform");
            for e in fx.model.elements.iter().filter(|e| roles.resources.values().any(|c| c.contains(&e.kind)) && !unframed(e)) {
                assert!(tagged.contains(e.iri.as_str()), "{}: {} has no mark", n.word(), e.label);
            }
            built += 1;
        }
        assert_eq!(built, 45, "every notation but the five flows (their own editor) and the delta");
    }

    /// Dragging a board card or a chart mark asks for the values that put it where it was
    /// dropped: applied as the host would, and drawn again, the mark is there.
    #[test]
    fn a_dragged_mark_lands_where_it_was_dropped() {
        use crate::{Point, Rect};
        let centre = |r: &Rect| r.center();
        let radius = |f: &Figure, id: &str| f.block(id).and_then(|b| b.shape.polygon(&b.rect)).map(|p| p.iter().map(|q| q.x.hypot(q.y)).fold(0.0, f32::max)).unwrap();
        // (notation, mark, where to drop it, how far off the mark may land)
        type Case<'a> = (Notation, &'a str, Box<dyn Fn(&Figure) -> Point + 'a>, Box<dyn Fn(&Figure, Point) -> f32 + 'a>);
        let cases: Vec<Case> = vec![
            (Notation::Kanban, "urn:fixture:kanban:a", Box::new(|f| centre(&f.block("column-2").unwrap().rect)), Box::new(|f, at| (centre(&f.block("urn:fixture:kanban:a").unwrap().rect).x - at.x).abs())),
            (Notation::StoryMap, "urn:fixture:story-map:search", Box::new(|f| Point { x: centre(&f.block("column-1").unwrap().rect).x, y: centre(&f.block("row-2").unwrap().rect).y }), Box::new(|f, at| { let r = f.block("urn:fixture:story-map:search").unwrap().rect; let (row, col) = (f.block("row-2").unwrap().rect, f.block("column-1").unwrap().rect); if r.y >= row.y && r.y + r.h <= row.y + row.h && r.x >= col.x - 1.0 && r.x + r.w <= col.x + col.w + 1.0 { 0.0 } else { (r.center().x - at.x).abs() + (r.center().y - at.y).abs() } })),
            (Notation::Bar, "bar-0-0", Box::new(|_| Point { x: 40.0, y: 150.0 }), Box::new(|f, at| (f.block("bar-0-0").unwrap().rect.y - at.y).abs())),
            (Notation::Bar, "bar-1-2", Box::new(|_| Point { x: 40.0, y: 60.0 }), Box::new(|f, at| (f.block("bar-1-2").unwrap().rect.y - at.y).abs())),
            (Notation::Line, "point-1-1", Box::new(|_| Point { x: 0.0, y: 120.0 }), Box::new(|f, at| (centre(&f.block("point-1-1").unwrap().rect).y - at.y).abs())),
            (Notation::Waterfall, "step-1", Box::new(|_| Point { x: 0.0, y: 30.0 }), Box::new(|f, at| (f.block("step-1").unwrap().rect.y - at.y).abs())),
            (Notation::Scatter, "dot-0", Box::new(|_| Point { x: 260.0, y: 100.0 }), Box::new(|f, at| { let c = centre(&f.block("dot-0").unwrap().rect); (c.x - at.x).abs().max((c.y - at.y).abs()) })),
            (Notation::Radar, "point-0-1", Box::new(|_| Point { x: 90.0, y: 0.0 }), Box::new(|f, at| (centre(&f.block("point-0-1").unwrap().rect).x.hypot(centre(&f.block("point-0-1").unwrap().rect).y) - at.x.hypot(at.y)).abs())),
            (Notation::Polar, "wedge-1", Box::new(|_| Point { x: 110.0, y: 0.0 }), Box::new(move |f, at| (radius(f, "wedge-1") - at.x.hypot(at.y)).abs())),
            // Whole scores snap: effort 6 of 1..8 and value 5 of 3..9 (one score point is 80 points here).
            (Notation::Quadrant, "dot-3", Box::new(|_| Point { x: 5.0 / 7.0 * 480.0, y: (1.0 - 2.0 / 6.0) * 480.0 }), Box::new(|f, at| { let c = centre(&f.block("dot-3").unwrap().rect); (c.x - at.x).abs().max((c.y - at.y).abs()) })),
        ];
        for (n, mark, target, off) in cases {
            let fx = fixture(n).unwrap();
            let roles = Roles::from_bindings(&fx.bindings, &fx.parameters);
            let mut model = fx.model.clone();
            let f = build(n, &fx.title, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }).unwrap();
            let at = target(&f);
            // Pressed on the mark's value end, so the end goes where it is dropped.
            let from = anchor(&f, mark).unwrap_or(at);
            let edit = drag(n, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }, &f, mark, from, at).unwrap_or_else(|| panic!("{}: {mark} changes nothing", n.word()));
            let e = model.elements.iter_mut().find(|e| e.iri == edit.element).unwrap();
            e.properties.extend(edit.values.clone());
            let after = build(n, &fx.title, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }).unwrap();
            let missed = off(&after, at);
            assert!(missed <= 3.0, "{} {mark}: {:?} landed {missed} points off", n.word(), edit.values);
        }
        // A mark that shows no settable value: a waterfall's end total (derived), an axis.
        let fx = fixture(Notation::Waterfall).unwrap();
        let roles = Roles::from_bindings(&fx.bindings, &fx.parameters);
        let m = Model { elements: fx.model.elements.iter().collect(), links: &fx.model.relationships };
        let f = build(Notation::Waterfall, &fx.title, &roles, &m).unwrap();
        let o = Point { x: 0.0, y: 0.0 };
        assert_eq!(drag(Notation::Waterfall, &roles, &m, &f, "step-3", o, o), None, "the end total is derived");
        assert_eq!(drag(Notation::Waterfall, &roles, &m, &f, "tick-1", o, o), None);
        // Pressed in a bar's middle and dragged up 40 points: its top goes up 40 points.
        let fx = fixture(Notation::Bar).unwrap();
        let roles = Roles::from_bindings(&fx.bindings, &fx.parameters);
        let mut model = fx.model.clone();
        let f = build(Notation::Bar, &fx.title, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }).unwrap();
        let bar = f.block("bar-0-1").unwrap().rect;
        let press = bar.center();
        let edit = drag(Notation::Bar, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }, &f, "bar-0-1", press, Point { x: press.x, y: press.y - 40.0 }).unwrap();
        model.elements.iter_mut().find(|e| e.iri == edit.element).unwrap().properties.extend(edit.values);
        let after = build(Notation::Bar, &fx.title, &roles, &Model { elements: model.elements.iter().collect(), links: &model.relationships }).unwrap();
        assert!((after.block("bar-0-1").unwrap().rect.y - (bar.y - 40.0)).abs() <= 1.0, "the top moved with the pointer");
    }

    /// `n`'s fixture, for a test to change.
    fn opened(n: Notation) -> (Roles, Vec<ModelElementV1>, Vec<ModelRelationshipV1>) {
        let fx = fixture(n).unwrap();
        (Roles::from_bindings(&fx.bindings, &fx.parameters), fx.model.elements, fx.model.relationships)
    }

    fn drawn_from(n: Notation, roles: &Roles, elements: &[ModelElementV1], links: &[ModelRelationshipV1]) -> Figure {
        let f = build(n, n.word(), roles, &Model { elements: elements.iter().collect(), links }).unwrap_or_else(|e| panic!("{}: {e}", n.word()));
        assert_clean(&f);
        f
    }

    /// A line chart that goes below zero: its points drag to negative values too, and a chart of
    /// zero and more stays so.
    #[test]
    fn a_negative_line_point_drags_to_the_value_it_was_dropped_at() {
        let (roles, mut elements, links) = opened(Notation::Line);
        let q1 = crate::linked_fixtures::prop("Q1");
        // Moves `mark` by `dy`: the value proposed for it.
        let moved = |elements: &[ModelElementV1], mark: &str, dy: f32| -> f64 {
            let f = drawn_from(Notation::Line, &roles, elements, &links);
            let from = f.block(mark).unwrap().rect.center();
            let edit = drag(Notation::Line, &roles, &Model { elements: elements.iter().collect(), links: &links }, &f, mark, from, crate::pt(from.x, from.y + dy)).unwrap();
            edit.values[&q1].parse().unwrap()
        };
        assert_eq!(moved(&elements, "point-0-2", 400.0), 0.0, "no value here is negative");
        elements[2].properties.insert(q1.clone(), "-180".into());
        assert!(moved(&elements, "point-0-2", 20.0) < -180.0);
        assert!((-179.0..0.0).contains(&moved(&elements, "point-0-2", -20.0)));
        // Email's 420 down past zero: Phone's -180 and Chat's 460 hold the scale, so it lands there.
        let y = |elements: &[ModelElementV1]| drawn_from(Notation::Line, &roles, elements, &links).block("point-0-0").unwrap().rect.center().y;
        let before = y(&elements);
        let v = moved(&elements, "point-0-0", 190.0);
        assert!((-180.0..0.0).contains(&v), "{v}");
        elements[0].properties.insert(q1.clone(), v.to_string());
        assert!((y(&elements) - before - 190.0).abs() <= 1.0, "landed off");
        assert_eq!((written(-0.4, true), written(-0.001, false), written(-0.5, false)), ("0".into(), "0".into(), "-0.5".into()));
    }

    /// Two treemap parts of one group with the same label are two marks, each its own element.
    #[test]
    fn treemap_parts_with_one_label_keep_their_own_elements() {
        let (roles, mut elements, links) = opened(Notation::Treemap);
        elements[1].label = elements[0].label.clone();
        let f = drawn_from(Notation::Treemap, &roles, &elements, &links);
        let mut shown: Vec<&str> = f.blocks.iter().filter(|b| b.id.starts_with("part-")).filter_map(|b| b.source.id()).collect();
        shown.sort_unstable();
        let mut all: Vec<&str> = elements.iter().map(|e| e.iri.as_str()).collect();
        all.sort_unstable();
        assert_eq!(shown, all);
    }

    /// A new element has a type and a name only. In every notation and role the rest stays as
    /// it was, and where the element cannot be placed it is a mark of its own that says why.
    #[test]
    fn a_new_element_never_blanks_the_diagram() {
        let mut waited = BTreeSet::new();
        for n in Notation::ALL {
            let Some(fx) = fixture(n) else { continue };
            let (roles, elements, links) = opened(n);
            let before = drawn_from(n, &roles, &elements, &links);
            for class in fx.bindings.iter().filter(|b| b.binding == BindingSpec::Resource {}).flat_map(|b| &b.class_iris) {
                let mut with = elements.clone();
                with.push(ModelElementV1 { iri: "urn:t:new".into(), kind: class.clone(), label: "New".into(), properties: BTreeMap::new() });
                let f = build(n, n.word(), &roles, &Model { elements: with.iter().collect(), links: &links }).unwrap_or_else(|e| panic!("{}: {e}", n.word()));
                let Some(note) = f.notes.iter().find(|x| x.starts_with("Not placed yet")) else { continue };
                assert_clean(&f);
                assert!(note.starts_with("Not placed yet: New "), "{}: {note}", n.word());
                let (mark, rest) = f.blocks.split_last().unwrap();
                assert_eq!((mark.source.id(), mark.dashed), (Some("urn:t:new"), true), "{}", n.word());
                assert_eq!((rest, &f.wires), (before.blocks.as_slice(), &before.wires), "{}: the rest is unchanged", n.word());
                assert!(f.bounds.contains(mark.rect.center()), "{}", n.word());
                // It is no value of the chart: dragging it proposes nothing.
                let at = mark.rect.center();
                assert_eq!(drag(n, &roles, &Model { elements: with.iter().collect(), links: &links }, &f, &mark.id, at, crate::pt(at.x, at.y - 90.0)), None);
                // The first element of an empty diagram is a mark too.
                let f = drawn_from(n, &roles, &with[elements.len()..], &[]);
                assert_eq!(f.blocks.iter().filter_map(|b| b.source.id()).collect::<Vec<_>>(), ["urn:t:new"], "{}", n.word());
                waited.insert(n.key());
            }
        }
        assert_eq!(waited.len(), 21, "{waited:?}");
    }

    /// Once it has what it lacked, the element is drawn like the others.
    #[test]
    fn a_waiting_element_is_placed_once_it_has_what_it_lacks() {
        let waits = |f: &Figure| f.notes.iter().find(|x| x.starts_with("Not placed yet")).cloned();
        let new = |class: &str| ModelElementV1 { iri: "urn:t:new".into(), kind: crate::linked_fixtures::class(class), label: "New".into(), properties: BTreeMap::new() };
        let rel = |ty: &str, a: &str, b: &str| ModelRelationshipV1 { iri: format!("urn:t:{a}-{b}"), kind: crate::linked_fixtures::rel(ty), source: a.into(), target: b.into(), label: String::new(), properties: BTreeMap::new() };
        // A bar of two series, given one value, then a word, then both.
        let (roles, mut elements, links) = opened(Notation::Bar);
        let before = drawn_from(Notation::Bar, &roles, &elements, &links);
        elements.push(new("channel"));
        let mut told = Vec::new();
        for (p, v) in [("Q1", "9000"), ("Q2", "many"), ("Q2", "200")] {
            elements[3].properties.insert(crate::linked_fixtures::prop(p), v.into());
            let f = drawn_from(Notation::Bar, &roles, &elements, &links);
            if let Some(w) = waits(&f) {
                // The value it has does not move the scale the others are drawn and dragged on.
                let top = before.block("bar-0-0").unwrap().rect;
                assert_eq!(f.block("bar-0-0").unwrap().rect, top);
                let m = Model { elements: elements.iter().collect(), links: &links };
                let of = crate::pt(top.x, top.y);
                let edit = drag(Notation::Bar, &roles, &m, &f, "bar-0-0", of, crate::pt(of.x, of.y + 30.0)).unwrap();
                assert!(edit.values.values().all(|v| v.parse::<f64>().unwrap() < 420.0), "{edit:?}");
                told.push(w);
            } else {
                assert_eq!(f.block("bar-1-3").unwrap().source.id(), Some("urn:t:new"));
                told.push("placed".into());
            }
        }
        assert_eq!(told, ["Not placed yet: New has no Q2.", "Not placed yet: New has Q2 `many`, which is not a number.", "placed"]);
        // Without any values every bar waits, and the note stays short.
        let bare: Vec<ModelElementV1> = (0..7).map(|i| ModelElementV1 { iri: format!("urn:t:{i}"), ..new("channel") }).collect();
        let f = drawn_from(Notation::Bar, &roles, &bare, &links);
        assert_eq!(f.blocks.len(), 7);
        assert!(waits(&f).unwrap().ends_with("; and 2 more."), "{:?}", f.notes);
        // A stage joins the loop once the links run through it.
        let (roles, mut elements, mut links) = opened(Notation::Flywheel);
        let (buyers, sellers) = (elements[3].iri.clone(), elements[1].iri.clone());
        elements.push(new("stage"));
        links.push(rel("leads", &buyers, "urn:t:new"));
        assert_eq!(waits(&drawn_from(Notation::Flywheel, &roles, &elements, &links)).unwrap(), "Not placed yet: New is not on a closed loop.");
        links.push(rel("leads", "urn:t:new", &sellers));
        assert!(waits(&drawn_from(Notation::Flywheel, &roles, &elements, &links)).is_some(), "buyers still lead straight to sellers");
        links.retain(|l| !(l.source == buyers && l.target == sellers));
        let f = drawn_from(Notation::Flywheel, &roles, &elements, &links);
        assert_eq!((waits(&f), f.block("stage-3").unwrap().source.id()), (None, Some("urn:t:new")));
        // An open loop keeps its stages as marks, so the missing link can be drawn between them.
        links.pop();
        let f = drawn_from(Notation::Flywheel, &roles, &elements, &links);
        assert!(f.notes[0].starts_with("Not drawn: a loop needs") && elements[1..].iter().all(|e| f.block(&e.iri).is_some()), "{:?}", f.notes);
        // A Venn draws three sets: a fourth, and a member in it, wait rather than being left out.
        let (roles, mut elements, mut links) = opened(Notation::Venn);
        for (i, class) in ["field", "field", "skill"].into_iter().enumerate() {
            elements.push(ModelElementV1 { iri: format!("urn:t:{i}"), label: format!("New {i}"), ..new(class) });
        }
        assert_eq!(waits(&drawn_from(Notation::Venn, &roles, &elements, &links)).unwrap(), "Not placed yet: New 1 is one set more than the three a Venn draws; New 2 is in no set.");
        links.push(rel("in", "urn:t:2", "urn:t:1"));
        assert!(waits(&drawn_from(Notation::Venn, &roles, &elements, &links)).unwrap().ends_with("New 2 is in a set that is not drawn."));
        links.push(rel("in", "urn:t:2", "urn:t:0"));
        assert!(waits(&drawn_from(Notation::Venn, &roles, &elements, &links)).is_some(), "drawing it in one of its two sets would be wrong");
    }

    /// What an inspector offers is the bound properties of the selected element.
    #[test]
    fn the_editable_values_are_the_bound_properties() {
        let fx = fixture(Notation::Gantt).unwrap();
        let roles = Roles::from_bindings(&fx.bindings, &fx.parameters);
        let task = &fx.model.elements[0];
        let mut got = roles.editable(task);
        got.sort();
        assert_eq!(got, vec![("end".to_owned(), crate::linked_fixtures::prop("finishDate")), ("phase".into(), crate::linked_fixtures::prop("phase")), ("start".into(), crate::linked_fixtures::prop("startDate"))]);
        assert_eq!(roles.value("start", task), Some("2025-01-01"));
    }

    #[test]
    fn dates_and_order_read_from_properties() {
        assert!((years("2025-07-01").unwrap() - 2025.5).abs() < 1e-9);
        assert!(years("soon").is_err());
        assert!(years("inf-01-01").is_err() && years("2025-NaN-01").is_err());
        assert_eq!(short("https://x/y#dCapability"), "dCapability");
    }
}
