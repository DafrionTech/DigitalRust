//! EuroCom examples for the diagram catalogue: the Dafrion EuroCom reference twin as Core drew it,
//! fed to the native renderer. Each [`Capture`] is one Core preview's resource and relationship
//! hits (IRI, label, role, recorded direction) with the asserted property values behind them, so a
//! native element's source reference is the model element's IRI. Nothing is added: an unknown
//! cell stays unknown and an open loop stays open; where Core has no drawing [`native_gap`] says
//! why. Read-only, captured at one model revision; not a live host.

mod data;
mod legacy;

use dionysus_visualization::architecture::{Component, Figure, Landscape, Link, Notation, Scope, Swatch, figure};
use dionysus_visualization::board::{Board, Card, CardLink, board};
use dionysus_visualization::charts::{Chart, Dot, Heat, Scatter, Series, bar, heatmap, scatter};
use dionysus_visualization::decorate::{Decorators, TypeIcon, decorate};
use dionysus_visualization::class::{Class, ClassModel, Relation};
use dionysus_visualization::flow::{Arrow, Flow, Step, StepKind, flow};
use dionysus_visualization::hierarchy::{Cycle, Level, Part, Ranked, Region, Tree, TreeNode, Treemap, Venn, flywheel, pyramid, tree, treemap, venn};
use dionysus_visualization::planning::{Event, Gantt, Task, Timeline, gantt, timeline};
use dionysus_visualization::strategy::{Item, Quadrant, quadrant};
use dionysus_visualization::{Edge, EdgeKind, Graph, Node, Property, models, node_size};

pub use data::{CAPTURES, GAPS};
pub use legacy::LEGACY;

/// A drawn model element, as Core's hit gave it.
pub struct N {
    pub iri: &'static str,
    pub label: &'static str,
    pub role: &'static str,
    /// The DAF class, as `dCapability`.
    pub class: &'static str,
    /// Asserted values the drawing binds: (property, lexical value).
    pub values: &'static [(&'static str, &'static str)],
}

/// A first-class relationship, in its recorded direction.
pub struct L {
    pub iri: &'static str,
    pub source: &'static str,
    pub target: &'static str,
    pub role: &'static str,
    /// The DAF relationship type, as `dGoalAggregatesGoal`.
    pub kind: &'static str,
}

/// One Core preview of EuroCom.
pub struct Capture {
    pub key: &'static str,
    pub core_type: &'static str,
    pub revision: &'static str,
    pub digest: &'static str,
    pub nodes: &'static [N],
    pub links: &'static [L],
}

impl N {
    fn value(&self, name: &str) -> Option<&'static str> {
        self.values.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }

    fn number(&self, name: &str) -> Result<f64, String> {
        let v = self.value(name).ok_or_else(|| format!("{} has no {name}", self.label))?;
        v.parse().map_err(|_| format!("{} {name} `{v}` is not a number", self.label))
    }
}

pub fn capture(key: &str) -> Option<&'static Capture> {
    CAPTURES.iter().find(|c| c.key == key)
}

/// Why a notation has no native EuroCom drawing: no Core capture (the acceptance run's reason).
pub fn native_gap(key: &str) -> Option<String> {
    GAPS.iter().find(|(k, ..)| *k == key).map(|(_, status, why)| format!("{status}: {why}"))
}

/// "dGoalAggregatesGoal" → "goal aggregates goal".
fn words(kind: &str) -> String {
    let mut s = String::new();
    for (i, ch) in kind.trim_start_matches('d').chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            s.push(' ');
        }
        s.extend(ch.to_lowercase());
    }
    s
}

fn nodes<'a>(c: &'a Capture, role: &'a str) -> impl Iterator<Item = &'a N> + 'a {
    c.nodes.iter().filter(move |n| n.role == role)
}

fn label_of(c: &Capture, iri: &str) -> String {
    c.nodes.iter().find(|n| n.iri == iri).map_or_else(|| iri.to_owned(), |n| n.label.to_owned())
}

/// What the page was drawn from: Core's type, the model revision and Core's canonical digest.
pub fn provenance(key: &str) -> Option<String> {
    capture(key).map(|c| format!("From Dafrion Core `{}` preview of eurocom-reference, revision {}…, digest {}…", c.core_type, &c.revision[..12], &c.digest[..12]))
}

// Component, Scope and Link keep their emphasis crate-private, so they are filled field by field.
fn component(id: &str, name: &str, kind: &str, scope: Option<String>, tag: &str) -> Component {
    let mut k = Component::default();
    (k.id, k.name, k.kind, k.scope, k.tag) = (id.into(), name.into(), kind.into(), scope, tag.into());
    k
}

fn scope(id: &str, name: &str, kind: &str) -> Scope {
    let mut k = Scope::default();
    (k.id, k.name, k.kind) = (id.into(), name.into(), kind.into());
    k
}

fn link(l: &L) -> Link {
    let mut k = Link::default();
    (k.id, k.kind, k.from, k.to, k.label) = (l.iri.into(), l.kind.into(), l.source.into(), l.target.into(), words(l.kind));
    k
}

fn title(c: &Capture) -> String {
    format!("EuroCom — {}", c.key.replace('-', " "))
}

fn landscape(c: &Capture, scope_of: impl Fn(&N) -> Option<String>, scopes: Vec<Scope>) -> Landscape {
    let components = c
        .nodes
        .iter()
        .filter(|n| !scopes.iter().any(|s| s.id == n.iri))
        .map(|n| component(n.iri, n.label, n.class, scope_of(n), n.class.trim_start_matches('d')))
        .collect::<Vec<_>>();
    let drawn = |i: &str| components.iter().any(|k| k.id == i);
    let links = c.links.iter().filter(|l| drawn(l.source) && drawn(l.target)).map(link).collect();
    Landscape { title: title(c), axis: String::new(), scopes, components, links }
}

fn date_years(v: &str) -> Result<f64, String> {
    let p: Vec<f64> = v.get(..10).unwrap_or(v).split('-').map(|x| x.parse::<f64>()).collect::<Result<_, _>>().map_err(|_| format!("`{v}` is not a date"))?;
    // shortcut: months as twelfths and days as 1/365, enough to place bars on a yearly axis; use a calendar when periods shorter than a month matter.
    Ok(p[0] + (p[1] - 1.0) / 12.0 + (p[2] - 1.0) / 365.0)
}

fn class_model(c: &Capture, role: &str) -> ClassModel {
    let classes = nodes(c, role).map(|n| Class { id: n.iri.into(), name: n.label.into(), ..Class::default() }).collect::<Vec<_>>();
    let drawn = |i: &str| classes.iter().any(|k| k.id == i);
    let relations = c
        .links
        .iter()
        .filter(|l| drawn(l.source) && drawn(l.target))
        .map(|l| Relation { id: l.iri.into(), kind: EdgeKind::Association, from: l.source.into(), to: l.target.into(), name: words(l.kind), ends: Default::default(), constraint: String::new(), keys: Default::default() })
        .collect();
    ClassModel { classes, relations }
}

/// Legacy view `i` ([`LEGACY`]) as an architecture figure: the elements and relationships of the
/// converted diagram. The native canvas lays it out itself: it has no place for the EA positions
/// the converted diagram keeps as pins.
#[cfg(test)]
pub fn legacy(i: usize) -> Result<Figure, String> {
    legacy_with(i, Decorators::default())
}

/// [`legacy`] with the reader's decorator settings.
pub fn legacy_with(i: usize, d: Decorators) -> Result<Figure, String> {
    legacy_plain(i).map(|f| typed(f, d))
}

fn legacy_plain(i: usize) -> Result<Figure, String> {
    let (name, _, c) = &LEGACY[i];
    let mut l = landscape(c, |_| None, Vec::new());
    l.title = format!("EuroCom legacy view “{name}”");
    figure(Notation::Architecture, &l)
}

/// The DAF types' DAF 7 vector icons, as Dafrion draws them in a decoration.
pub fn type_icons() -> Vec<TypeIcon> {
    dionysus_visualization::decorate::daf_types()
}

/// `f` with its elements' DAF types as decorators, as `d` says. The default is the rule: icons
/// only where the figure draws more than one type, and the type's name in text only where no
/// icon shows it.
fn typed(mut f: Figure, d: Decorators) -> Figure {
    // The tag a landscape gives an element is its class without DAF's `d` prefix.
    let class = |iri: &str| CAPTURES.iter().chain(LEGACY.iter().map(|(_, _, c)| c)).flat_map(|c| c.nodes).find(|n| n.iri == iri).map(|n| (n.class.to_owned(), n.class.trim_start_matches('d').to_owned()));
    decorate(&mut f, class, &type_icons(), d);
    f
}

pub fn legacy_provenance(i: usize) -> String {
    let (_, file, c) = &LEGACY[i];
    format!("Converted from `{file}` (Dafrion-valid) and drawn by Dafrion Core `architecture`, revision {}…, digest {}…; laid out natively, not at the EA positions", &c.revision[..12], &c.digest[..12])
}

/// The UML class (`uml`) or ER (`er`) model of the captured EuroCom classes and entities.
pub fn classes(key: &str) -> Option<ClassModel> {
    let c = capture(key)?;
    Some(class_model(c, if key == "er" { "entity" } else { "class" }))
}

/// The native drawing of EuroCom for `n`: `None` where [`native_gap`] has the reason.
#[cfg(test)]
pub fn native(n: Notation) -> Option<Result<Figure, String>> {
    native_with(n, Decorators::default())
}

/// [`native`] with the reader's decorator settings.
pub fn native_with(n: Notation, d: Decorators) -> Option<Result<Figure, String>> {
    let key = n.key();
    if native_gap(key).is_some() {
        return None;
    }
    let c = capture(key)?;
    Some(draw(n, c).map(|f| typed(f, d)))
}

fn draw(n: Notation, c: &Capture) -> Result<Figure, String> {
    let t = title(c);
    match n {
        Notation::Architecture | Notation::HighLevel => figure(n, &landscape(c, |_| None, Vec::new())),
        Notation::CurrentState => {
            let groups: std::collections::BTreeSet<&str> = c.nodes.iter().filter_map(|x| x.value("ApplicationType")).collect();
            let scopes = groups.iter().map(|g| scope(&format!("group:{g}"), g, "")).collect();
            figure(n, &landscape(c, |x| x.value("ApplicationType").map(|g| format!("group:{g}")), scopes))
        }
        Notation::Deployment => {
            // Zones are locations, hosts are nodes, and an application is an artifact of the node it runs in.
            let host_zone = |h: &str| c.links.iter().find(|l| l.kind == "dLocationHostsNode" && l.target == h).map(|l| l.source.to_owned());
            let scopes = nodes(c, "zone").map(|z| scope(z.iri, z.label, z.class)).collect();
            let host = |i: &str| nodes(c, "host").any(|h| h.iri == i);
            let components: Vec<Component> = nodes(c, "host")
                .map(|h| {
                    let mut k = component(h.iri, h.label, h.class, host_zone(h.iri), "NODE");
                    let runs: Vec<&L> = c.links.iter().filter(|l| l.kind == "dApplicationRunsInNode" && l.source == h.iri).collect();
                    k.artifacts = runs.iter().map(|l| (label_of(c, l.target), String::new())).collect();
                    k.artifact_ids = runs.iter().map(|l| l.target.to_owned()).collect();
                    k
                })
                .collect();
            // A recorded link between two nodes is drawn as a connection; a node's further hosting
            // locations (it is nested in its first) as a "hosts" link from that location.
            let more = |l: &&L| l.kind == "dLocationHostsNode" && host_zone(l.target).as_deref() != Some(l.source);
            let links: Vec<Link> = c.links.iter().filter(|l| host(l.source) && host(l.target)).map(link).chain(c.links.iter().filter(more).map(|l| {
                let mut k = link(l);
                k.label = "hosts".into();
                // Dashed: told apart from a network path (zone frames are dashed boxes, not lines).
                k.dashed = true;
                k
            })).collect();
            let mut f = figure(n, &Landscape { title: t, axis: String::new(), scopes, components, links })?;
            if c.links.iter().any(|l| more(&l)) {
                // The only dashed wires here are hosts links: say so instead of the generic dashed entry.
                f.legend.retain(|(s, _)| *s != Swatch::Dashed);
                f.legend.push((Swatch::Dashed, "hosts: the location also hosts the node".into()));
            }
            Ok(f)
        }
        Notation::Nested => {
            let scopes = nodes(c, "container").map(|s| scope(s.iri, s.label, s.class)).collect();
            let within = |m: &N| c.links.iter().find(|l| l.role == "containment" && l.target == m.iri).map(|l| l.source.to_owned());
            figure(n, &landscape(c, within, scopes))
        }
        Notation::Flowchart | Notation::Process | Notation::DataFlow => {
            let kind = |x: &N| match (n, x.class) {
                (Notation::DataFlow, "dDataEntity") => StepKind::Store,
                (Notation::DataFlow, _) => StepKind::Process,
                _ => StepKind::Action,
            };
            let steps = c.nodes.iter().map(|x| Step { id: x.iri.into(), label: x.label.into(), kind: kind(x), ..Step::default() }).collect();
            let arrows = c.links.iter().map(|l| Arrow { id: l.iri.into(), from: l.source.into(), to: l.target.into(), label: words(l.kind), ..Arrow::default() }).collect();
            flow(n, &Flow { title: t, lanes: Vec::new(), steps, arrows })
        }
        Notation::Dependency => {
            let at = |i: &str| c.nodes.iter().position(|x| x.iri == i);
            let nodes = c.nodes.iter().map(|x| Node { id: x.iri.into(), name: x.label.into(), note: x.class.into(), size: node_size(x.label), properties: vec![Property { name: "IRI", value: x.iri.into() }], class: None }).collect();
            let edges = c
                .links
                .iter()
                .filter_map(|l| Some(Edge { id: l.iri.into(), from: at(l.source)?, to: at(l.target)?, kind: EdgeKind::Link, name: words(l.kind), ends: None, properties: vec![Property { name: "IRI", value: l.iri.into() }] }))
                .collect();
            Ok(models::dependency(&t, &Graph { nodes, edges }))
        }
        Notation::Schema => models::schema(&t, &class_model(c, "table")),
        Notation::Tree | Notation::OrgChart => {
            // Both are recorded child to parent, as Core draws them: a goal to the goal that aggregates it,
            // a role to the unit it is associated to. A node is laid out under its first recorded link;
            // any further one (a role in two units) is its dashed second line.
            let nodes = c
                .nodes
                .iter()
                .map(|x| {
                    let mut ls = c.links.iter().filter(|l| l.source == x.iri);
                    let l = ls.next();
                    let also = ls.map(|l| (l.target.to_owned(), l.iri.to_owned(), true)).collect();
                    TreeNode { id: x.iri.into(), parent: l.map(|l| l.target.to_owned()), link: l.map(|l| l.iri.to_owned()), link_up: true, label: x.label.into(), note: x.class.trim_start_matches('d').into(), also, ..TreeNode::default() }
                })
                .collect();
            tree(n, &Tree { title: t, nodes })
        }
        Notation::Pyramid => {
            let mut levels = nodes(c, "level").map(|x| Ok((x.number("Priority")?, x))).collect::<Result<Vec<_>, String>>()?;
            levels.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.label.cmp(b.1.label)));
            pyramid(&Ranked { title: t, levels: levels.iter().map(|(p, x)| Level { id: Some(x.iri.into()), label: x.label.into(), value: None, note: format!("priority {p}"), focal: false }).collect(), funnel: false })
        }
        Notation::Venn => {
            let sets: Vec<&N> = nodes(c, "set").collect();
            let regions = nodes(c, "member")
                .map(|m| Region { id: Some(m.iri.into()), sets: sets.iter().enumerate().filter(|(_, s)| c.links.iter().any(|l| (l.source, l.target) == (m.iri, s.iri) || (l.source, l.target) == (s.iri, m.iri))).map(|(i, _)| i).collect(), label: m.label.into(), focal: false })
                .collect();
            venn(&Venn { title: t, sets: sets.iter().map(|s| s.label.to_owned()).collect(), set_ids: sets.iter().map(|s| s.iri.to_owned()).collect(), regions })
        }
        Notation::Treemap => {
            let parts = nodes(c, "node").map(|x| Ok(Part { id: Some(x.iri.into()), group: String::new(), label: x.label.into(), value: x.number("amount")?, focal: false })).collect::<Result<_, String>>()?;
            treemap(&Treemap { title: t, unit: "FTE".into(), parts })
        }
        Notation::Timeline => {
            let mut events = nodes(c, "event").map(|x| Ok((date_years(x.value("startDate").unwrap_or_default())?, x))).collect::<Result<Vec<_>, String>>()?;
            events.sort_by(|a, b| a.0.total_cmp(&b.0));
            let from = events.first().map_or(0.0, |e| e.0.floor());
            let to = events.last().map_or(1.0, |e| e.0.floor() + 1.0);
            let ticks = (from as i32..=to as i32).map(|y| (f64::from(y) - from, y.to_string())).collect();
            let events = events.iter().map(|(at, x)| Event { at: at - from, when: x.value("startDate").unwrap_or_default().into(), title: x.label.into(), note: "start".into(), focal: false, element: Some(x.iri.into()) }).collect();
            timeline(&Timeline { title: t, from: 0.0, to: to - from, ticks, events })
        }
        Notation::Gantt => {
            let lane_of = |x: &N| c.links.iter().find(|l| l.role == "lane" && l.source == x.iri).map(|l| l.target);
            let lane = |x: &N| lane_of(x).map_or_else(String::new, |i| label_of(c, i));
            let items = nodes(c, "item").map(|x| Ok((date_years(x.value("startDate").unwrap_or_default())?, date_years(x.value("finishDate").unwrap_or_default())?, x))).collect::<Result<Vec<_>, String>>()?;
            let from = items.iter().map(|i| i.0).fold(f64::MAX, f64::min).floor();
            let to = items.iter().map(|i| i.1).fold(f64::MIN, f64::max).ceil();
            // Grouped by lane so each lane heads its tasks once; a task's first recorded lane names it.
            let mut tasks: Vec<Task> = items.iter().map(|(s, e, x)| Task { id: x.iri.into(), phase: lane(x), name: x.label.into(), start: s - from, end: e - from, milestone: false, focal: false, lane_element: lane_of(x).map(String::from) }).collect();
            tasks.sort_by(|a, b| a.phase.cmp(&b.phase).then(a.start.total_cmp(&b.start)));
            gantt(&Gantt { title: t, periods: (from as i32..to as i32).map(|y| y.to_string()).collect(), tasks, deps: Vec::new() })
        }
        Notation::Kanban => {
            let columns: Vec<String> = nodes(c, "item").filter_map(|x| x.value("status")).collect::<std::collections::BTreeSet<_>>().into_iter().map(String::from).collect();
            let cards = nodes(c, "item").map(|x| Card { id: x.iri.into(), row: 0, col: columns.iter().position(|k| Some(k.as_str()) == x.value("status")).unwrap_or(0), text: x.label.into(), ..Card::default() }).collect();
            board(n, &Board { title: t, columns, rows: vec![String::new()], cards, ..Board::default() })
        }
        Notation::StoryMap => {
            let mut cards = Vec::new();
            for (row, role) in ["activity", "task", "story"].iter().enumerate() {
                cards.extend(nodes(c, role).map(|x| Card { id: x.iri.into(), row, col: 0, text: x.label.into(), note: x.class.trim_start_matches('d').into(), ..Card::default() }));
            }
            let links = c.links.iter().map(|l| CardLink { from: l.source.into(), to: l.target.into(), label: words(l.kind), id: Some(l.iri.into()) }).collect();
            board(n, &Board { title: t, columns: vec![String::new()], rows: ["Activity", "Task", "Story"].map(String::from).to_vec(), cards, links, ..Board::default() })
        }
        Notation::Bar => {
            let cats: Vec<&N> = nodes(c, "category").collect();
            let values = cats.iter().map(|x| x.number("amount")).collect::<Result<_, _>>()?;
            bar(&Chart { title: t, unit: "FTE".into(), categories: cats.iter().map(|x| x.label.to_owned()).collect(), series: vec![Series { name: "amount".into(), values, focal: false }], focal: None, elements: cats.iter().map(|x| Some(x.iri.to_owned())).collect() })
        }
        Notation::Scatter => {
            let dots = nodes(c, "item").map(|x| Ok(Dot { label: x.label.into(), x: x.number("Criticality")?, y: x.number("Risk")?, group: String::new(), element: Some(x.iri.into()) })).collect::<Result<_, String>>()?;
            scatter(&Scatter { title: t, x_name: "Criticality".into(), y_name: "Risk".into(), dots, focal: None })
        }
        Notation::Quadrant => {
            let pts = nodes(c, "item").map(|x| Ok((x.number("Criticality")?, x.number("Risk")?, x))).collect::<Result<Vec<_>, String>>()?;
            let span = |f: fn(&(f64, f64, &N)) -> f64| pts.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
            // Positions are relative to the asserted values' range (no thresholds are asserted), as the axis ends say.
            let at = |v: f64, lo: f64, hi: f64| if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
            let items = pts.iter().map(|(x, y, e)| Item { label: e.label.into(), x: at(*x, x0, x1), y: at(*y, y0, y1), focal: false, element: Some(e.iri.into()) }).collect();
            quadrant(&Quadrant { title: t, x_axis: ("Criticality".into(), x0.to_string(), x1.to_string()), y_axis: ("Risk".into(), y0.to_string(), y1.to_string()), quadrants: Default::default(), items })
        }
        Notation::Flywheel => {
            // Stages in Core's order; only the recorded links are drawn, so the loop stays open where the model leaves it open.
            let at = |i: &str| c.nodes.iter().position(|x| x.iri == i);
            let links = c.links.iter().map(|l| Ok((at(l.source).ok_or("link source not drawn")?, at(l.target).ok_or("link target not drawn")?, l.iri.to_owned()))).collect::<Result<_, String>>()?;
            flywheel(&Cycle { title: t, hub: String::new(), stages: c.nodes.iter().map(|x| (x.label.to_owned(), String::new())).collect(), focal: None, links: Some(links), stage_ids: c.nodes.iter().map(|x| x.iri.to_owned()).collect() })
        }
        Notation::Heatmap => {
            // Core's daf:capability_heatmap columns, rows by label as Core orders them; a non-numeric value is unknown ("?"), never zero.
            let cols = [("Criticality", "Criticality"), ("Increments", "Increments"), ("Increments To Be", "IncrementsToBe"), ("Risk", "Risk")];
            let mut rows: Vec<&N> = nodes(c, "row").collect();
            rows.sort_by_key(|x| x.label);
            let values = rows.iter().map(|x| cols.iter().map(|(_, p)| x.value(p).and_then(|v| v.parse().ok())).collect()).collect();
            heatmap(&Heat { title: t, unit: String::new(), rows: rows.iter().map(|x| x.label.to_owned()).collect(), columns: cols.iter().map(|(h, _)| (*h).to_owned()).collect(), values, focal: None, row_elements: rows.iter().map(|x| Some(x.iri.to_owned())).collect() })
        }
        _ => Err(format!("{key}: no native adapter", key = n.key())),
    }
}
