//! Can Rune's `NodeGraph` carry a read-only, Obsidian-style viewer of RDO objects? This is the
//! smallest viewer that answers it: Dionysus's galaxy layout gives the overview's positions, a
//! ring gives the neighbourhood's, and `NodeGraph` draws, pans, zooms, hits and focuses.
//! What NodeGraph does not bring is here: positions, centre-to-centre links, search and focus.

#![forbid(unsafe_code)]

pub mod model;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use dionysus_theme::Look;
use dionysus_visualization::galaxy::Galaxy;
use model::Rdo;
use rune::{Color, Cx, El, Path, TextStyle, Tx, col, el, row, text};
use rune_kit::node_graph::{ArrowKeys, EdgeMarkers, EdgeStroke, EdgeStyle, GraphEdge, GraphNode, GraphNodeId, GridStyle, MarqueeAction, NodeGraph, NodeGraphChange, NodeGraphState, NodeRenderCtx, PortEndpoint, PortSpec, WheelMode};
use rune_kit::Kit;

/// NodeGraph's smallest node is 24 × 24 world points; GalaxyView's stars are 26 apart.
pub const STAR: f32 = 24.0;
const SPREAD: f32 = 1.6;
const CARD: [f32; 2] = [168.0, 46.0];
const LANE: f32 = 16.0;

pub struct Viewer {
    pub rdo: Rdo,
    pub state: NodeGraphState,
    pub look: Look,
    /// `Some(object)` while one object's neighbourhood is shown.
    pub focus: Option<usize>,
    pub selected: Vec<GraphNodeId>,
    pub size: [f32; 2],
    pub labels: bool,
    pub events: usize,
    /// Rune's own lines from port to port, without markers or dashes: what the router costs.
    pub plain: bool,
    overview: Vec<[f32; 2]>,
}

fn hex(h: &str) -> Color {
    rune::color::hex(h).expect("theme colours are #RRGGBB")
}

impl Viewer {
    pub fn new(objects: usize, size: [f32; 2]) -> Viewer {
        let rdo = model::generate(objects, 12);
        let mut galaxy = Galaxy::default();
        galaxy.update(&rdo.graph, &rdo.cluster);
        let frame = galaxy.frame(&rdo.graph, None, 1.0);
        let mut overview = vec![[0.0; 2]; objects];
        for s in &frame.stars {
            overview[s.node] = [s.at.x * SPREAD, s.at.y * SPREAD];
        }
        let mut v = Viewer { rdo, state: NodeGraphState::new(), look: Look::default(), focus: None, selected: Vec::new(), size, labels: true, events: 0, plain: false, overview };
        v.show_overview();
        v
    }

    pub fn show_overview(&mut self) {
        self.focus = None;
        let at: BTreeMap<usize, [f32; 2]> = self.overview.iter().copied().enumerate().collect();
        self.load(&at, [STAR, STAR]);
    }

    /// One object in the middle and everything it is directly related to round it.
    pub fn show_neighbourhood(&mut self, of: usize) {
        let mut near: Vec<usize> = self.rdo.relationships.iter().filter_map(|r| if r.from == of { Some(r.to) } else if r.to == of { Some(r.from) } else { None }).collect();
        near.sort_unstable();
        near.dedup();
        let radius = (near.len() as f32 * CARD[0] * 1.15 / std::f32::consts::TAU).max(270.0);
        let mut at = BTreeMap::from([(of, [0.0, 0.0])]);
        for (k, &i) in near.iter().enumerate() {
            let a = k as f32 * std::f32::consts::TAU / near.len() as f32 - 0.6;
            at.insert(i, [radius * a.cos() * 1.3, radius * a.sin()]);
        }
        self.focus = Some(of);
        self.load(&at, CARD);
    }

    fn load(&mut self, at: &BTreeMap<usize, [f32; 2]>, size: [f32; 2]) {
        let mut g = NodeGraphState::new().with_allow_cycles(true).with_allow_parallel_edges(true).with_wheel_mode(WheelMode::Zoom);
        if !self.plain {
            g.set_default_edge_markers(EdgeMarkers::directed());
        }
        for (&i, p) in at {
            let o = &self.rdo.objects[i];
            // An edge must leave an output port and enter an input port, so each object carries one
            // of each, never shown.
            g.add_node(GraphNode::new(o.id.as_str(), o.name.as_str(), [p[0] - size[0] / 2.0, p[1] - size[1] / 2.0]).subtitle(o.twin.as_str()).size(size[0], size[1]).draggable(false).port(PortSpec::output("o", "")).port(PortSpec::input("i", "")));
        }
        // Lanes: relationships between the same two objects side by side, never merged.
        let mut pair: HashMap<(usize, usize), usize> = HashMap::new();
        let shown: Vec<_> = self.rdo.relationships.iter().filter(|r| at.contains_key(&r.from) && at.contains_key(&r.to) && self.focus.is_none_or(|f| r.from == f || r.to == f)).collect();
        for r in &shown {
            *pair.entry((r.from.min(r.to), r.from.max(r.to))).or_default() += 1;
        }
        let mut used: HashMap<(usize, usize), usize> = HashMap::new();
        let mut routes: HashMap<String, ([f32; 2], [f32; 2], f32)> = HashMap::with_capacity(shown.len());
        for r in &shown {
            let key = (r.from.min(r.to), r.from.max(r.to));
            let k = used.entry(key).or_default();
            let lane = (*k as f32 - (pair[&key] - 1) as f32 / 2.0) * LANE * if self.focus.is_some() { 3.0 } else { 1.0 };
            *k += 1;
            routes.insert(r.id.clone(), (at[&r.from], at[&r.to], if r.from <= r.to { lane } else { -lane }));
            let ends = r.roles.map_or(String::new(), |(a, b)| format!(" ({a} → {b})"));
            let edge = GraphEdge::new(r.id.as_str(), PortEndpoint::new(self.rdo.objects[r.from].id.as_str(), "o"), PortEndpoint::new(self.rdo.objects[r.to].id.as_str(), "i")).style(EdgeStyle::Straight).label(format!("{}{ends}", r.kind));
            // An owner other than the source's twin is dashed.
            if self.plain || r.owner == self.rdo.objects[r.from].twin { g.add_edge(edge) } else { g.add_edge_with_stroke(edge, EdgeStroke::new().with_dash([6.0, 4.0])) }
        }
        let clip = [size[0] / 2.0, size[1] / 2.0];
        let round = self.focus.is_none();
        if !self.plain {
            g.set_edge_router(move |_, _, _, _, e| routes.get(e.id.as_str()).map(|&(a, b, lane)| link(a, b, lane, clip, round)));
        }
        self.state = g;
    }

    /// Selects and reveals the first object whose name or id contains `query`.
    pub fn find(&mut self, query: &str, tx: &mut Tx) -> Option<usize> {
        let q = query.to_lowercase();
        let i = self.rdo.objects.iter().position(|o| o.name.to_lowercase().contains(&q) || o.id.contains(&q))?;
        let id = GraphNodeId::from(self.rdo.objects[i].id.as_str());
        self.state.select_node(&id, false);
        self.state.reveal_node(&id, tx);
        Some(i)
    }
}

/// From border to border along the line of centres, bowed by `lane`.
fn link(a: [f32; 2], b: [f32; 2], lane: f32, half: [f32; 2], round: bool) -> Path {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / len, dy / len);
    let gap = if round { 9.0 } else { (half[0] / ux.abs().max(1e-3)).min(half[1] / uy.abs().max(1e-3)) + 3.0 };
    let gap = gap.min(len * 0.45);
    let (s, t) = ([a[0] + ux * gap - uy * lane * 0.4, a[1] + uy * gap + ux * lane * 0.4], [b[0] - ux * gap - uy * lane * 0.4, b[1] - uy * gap + ux * lane * 0.4]);
    let p = Path::new().move_to(s);
    if lane == 0.0 { p.line_to(t) } else { p.quad_to([(a[0] + b[0]) / 2.0 - uy * lane * 1.6, (a[1] + b[1]) / 2.0 + ux * lane * 1.6], t) }
}

pub fn view(v: &Viewer, _: &mut Cx<Viewer>) -> El {
    let p = v.look.palette();
    let (ground, surface, ink, muted, accent) = (hex(p.ground), hex(p.surface), hex(p.foreground), hex(p.muted), hex(p.accent));
    let hues: Rc<[Color]> = [p.accent, p.success, p.pending, p.warning, p.focus, p.stale].iter().map(|h| hex(h)).collect();
    let hue: HashMap<String, Color> = v.rdo.objects.iter().map(|o| o.twin.clone()).collect::<HashSet<_>>().into_iter().map(|t| { let c = hues[t.bytes().last().unwrap_or(0) as usize % hues.len()]; (t, c) }).collect();
    let focus = v.focus.map(|i| v.rdo.objects[i].id.clone());
    let kit = Kit::neutral(true);
    let overview = v.focus.is_none();
    let graph = NodeGraph::new(|v: &mut Viewer| &mut v.state)
        .key("rdo")
        .label(format!("RDO graph: {} objects, {} relationships", v.state.nodes().len(), v.state.edges().len()))
        .grid(GridStyle::None)
        .read_only(true)
        .show_ports(false)
        .min_scale(0.05)
        .show_edge_labels(v.labels && !overview)
        .focusable_edges(!overview)
        .arrow_keys(ArrowKeys::Focus)
        .marquee_action(MarqueeAction::Zoom)
        .with_look(move |l| {
            (l.pane_fill, l.edge, l.edge_hover, l.edge_selected, l.focus_ring, l.marquee_border) = (ground, muted.alpha(if overview { 0.45 } else { 0.9 }), ink, accent, accent, accent);
            l.marquee_fill = accent.alpha(0.14);
            l.edge_width = 1.25;
        })
        .on_change(|v: &mut Viewer, c, _| {
            v.events += 1;
            if let NodeGraphChange::SelectionChanged { nodes, .. } = c {
                v.selected = nodes;
            }
        })
        .on_node_activate(|v: &mut Viewer, id, _| {
            if let Some(i) = v.rdo.objects.iter().position(|o| o.id == id.as_str()) {
                v.show_neighbourhood(i);
            }
        })
        .node_view(move |n: &GraphNode, c: NodeRenderCtx, _: &Kit| {
            let colour = n.subtitle.as_deref().and_then(|t| hue.get(t)).copied().unwrap_or(accent);
            if overview {
                let mut e = el().child(el().absolute(5.0, 5.0).size(14.0, 14.0).radius(7.0).fill(colour).border(if c.selected { 3.0 } else { 0.0 }, ink));
                if c.scale >= 1.2 || c.selected {
                    e = e.child(text(n.title.clone()).font(TextStyle::new(9.0, 500.0)).color(ink).absolute(24.0, 5.0).size(120.0, 14.0).a11y_hidden());
                }
                return e;
            }
            let main = focus.as_deref() == Some(n.id.as_str());
            col().radius(8.0).fill(surface).border(if main || c.selected { 2.5 } else { 1.0 }, if main || c.selected { accent } else { colour }).px(10.0).py(5.0).child(text(n.title.clone()).font(TextStyle::new(13.0, 600.0)).color(ink)).child(text(n.subtitle.clone().unwrap_or_default()).font(TextStyle::new(11.0, 400.0)).color(muted))
        })
        .build(&v.state, v.size, &kit);
    row().size(v.size[0], v.size[1]).fill(ground).child(graph)
}
