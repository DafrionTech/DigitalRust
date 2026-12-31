//! Bounded deterministic layered placement. Cycles are condensed, never reversed.
//!
//! This is a node-placement helper only: it returns occurrence bounds, not a [`crate::View`],
//! connector routes, or rendered output. Repeated edges between the same occurrences are
//! deduplicated *for placement only*; routing must still draw each relationship by its own
//! identity.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Bounds, GeometryError};

/// Upper bound, in bytes, of an occurrence ID passed to the layout.
pub const MAX_LAYOUT_ID_BYTES: usize = 512;
/// Smallest accepted measured node extent.
pub const MIN_LAYOUT_NODE_EXTENT: f64 = 1.0;
/// Largest accepted measured node extent.
pub const MAX_LAYOUT_NODE_EXTENT: f64 = 4096.0;
/// Hard ceiling for [`GraphLayoutOptions::max_nodes`].
pub const LAYOUT_NODE_CEILING: usize = 2_000;
/// Hard ceiling for [`GraphLayoutOptions::max_edges`].
pub const LAYOUT_EDGE_CEILING: usize = 10_000;
/// Largest accepted margin or gap.
pub const MAX_LAYOUT_SPACING: f64 = 1024.0;

/// Primary rank axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphLayoutDirection {
    /// Ranks advance along x; members of a rank stack along y.
    #[default]
    LeftToRight,
    /// Ranks advance along y; members of a rank stack along x.
    TopToBottom,
}

/// Measured logical size supplied by the presentation owner.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphLayoutNode {
    /// Occurrence identity, unique within one layout call.
    pub id: String,
    /// Measured logical width.
    pub width: f64,
    /// Measured logical height.
    pub height: f64,
}

/// Validated spacing and work limits. Defaults reproduce the original placement.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphLayoutOptions {
    /// Rank axis.
    pub direction: GraphLayoutDirection,
    /// Offset of the first rank and first rank member from the origin.
    pub margin: f64,
    /// Gap between consecutive ranks.
    pub rank_gap: f64,
    /// Gap between members of one rank.
    pub node_gap: f64,
    /// Maximum accepted node count, at most [`LAYOUT_NODE_CEILING`].
    pub max_nodes: usize,
    /// Maximum accepted edge count, at most [`LAYOUT_EDGE_CEILING`].
    pub max_edges: usize,
    /// Most nodes placed side by side in one rank before it wraps into further rows; `0`
    /// keeps every rank on one row (the original placement).
    #[serde(default)]
    pub max_rank_size: usize,
}

impl Default for GraphLayoutOptions {
    fn default() -> Self {
        Self {
            direction: GraphLayoutDirection::LeftToRight,
            margin: 48.0,
            rank_gap: 96.0,
            node_gap: 80.0,
            max_nodes: 250,
            max_edges: 1000,
            max_rank_size: 0,
        }
    }
}

impl GraphLayoutOptions {
    /// Checks spacing is finite and bounded and limits stay within their ceilings.
    pub fn validate(&self) -> Result<(), GraphLayoutError> {
        for (field, value) in [
            ("margin", self.margin),
            ("rank_gap", self.rank_gap),
            ("node_gap", self.node_gap),
        ] {
            if !value.is_finite() || !(0.0..=MAX_LAYOUT_SPACING).contains(&value) {
                return Err(GraphLayoutError::InvalidSpacing { field, value });
            }
        }
        for (field, value, minimum, ceiling) in [
            ("max_nodes", self.max_nodes, 1, LAYOUT_NODE_CEILING),
            ("max_edges", self.max_edges, 0, LAYOUT_EDGE_CEILING),
            ("max_rank_size", self.max_rank_size, 0, LAYOUT_NODE_CEILING),
        ] {
            if !(minimum..=ceiling).contains(&value) {
                return Err(GraphLayoutError::InvalidLimit {
                    field,
                    value,
                    minimum,
                    ceiling,
                });
            }
        }
        Ok(())
    }
}

/// A rejected layout request. Nothing is placed when any input is invalid.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum GraphLayoutError {
    /// No nodes were supplied.
    #[error("graph layout requires at least one node")]
    Empty,
    /// More nodes than the configured limit.
    #[error("graph layout received {count} nodes; the limit is {limit}")]
    TooManyNodes {
        /// Supplied count.
        count: usize,
        /// Configured limit.
        limit: usize,
    },
    /// More edges than the configured limit.
    #[error("graph layout received {count} edges; the limit is {limit}")]
    TooManyEdges {
        /// Supplied count.
        count: usize,
        /// Configured limit.
        limit: usize,
    },
    /// A spacing option is not finite or outside `0..=MAX_LAYOUT_SPACING`.
    #[error(
        "layout option `{field}` must be finite and within 0..={MAX_LAYOUT_SPACING}, got {value}"
    )]
    InvalidSpacing {
        /// Option name.
        field: &'static str,
        /// Rejected value.
        value: f64,
    },
    /// A work limit is outside its accepted range.
    #[error("layout option `{field}` = {value} must be within {minimum}..={ceiling}")]
    InvalidLimit {
        /// Option name.
        field: &'static str,
        /// Rejected value.
        value: usize,
        /// Smallest accepted value.
        minimum: usize,
        /// Hard ceiling.
        ceiling: usize,
    },
    /// An occurrence ID is empty or whitespace only.
    #[error("graph layout node at input position {index} has a blank ID")]
    BlankId {
        /// Input position of the node.
        index: usize,
    },
    /// An occurrence ID exceeds [`MAX_LAYOUT_ID_BYTES`].
    #[error(
        "graph layout node at input position {index} has a {length}-byte ID; the limit is {MAX_LAYOUT_ID_BYTES}"
    )]
    IdTooLong {
        /// Input position of the node.
        index: usize,
        /// Actual byte length.
        length: usize,
    },
    /// Two nodes share an occurrence ID.
    #[error("duplicate graph layout occurrence ID `{id}`")]
    DuplicateId {
        /// Repeated ID.
        id: String,
    },
    /// A node size is not finite or outside the accepted range.
    #[error(
        "graph layout node `{id}` {field} must be finite and within {MIN_LAYOUT_NODE_EXTENT}..={MAX_LAYOUT_NODE_EXTENT}, got {value}"
    )]
    InvalidSize {
        /// Node ID.
        id: String,
        /// `width` or `height`.
        field: &'static str,
        /// Rejected value.
        value: f64,
    },
    /// An edge references a node that was not supplied.
    #[error("graph layout edge {index} references absent {end} `{id}`")]
    MissingEndpoint {
        /// Input position of the edge.
        index: usize,
        /// `source` or `target`.
        end: &'static str,
        /// Missing ID.
        id: String,
    },
    /// An edge's label width is not finite or outside `0..=MAX_LAYOUT_NODE_EXTENT`.
    #[error(
        "graph layout edge {index} label width must be finite and within 0..={MAX_LAYOUT_NODE_EXTENT}, got {value}"
    )]
    InvalidLabelWidth {
        /// Input position of the edge.
        index: usize,
        /// Rejected value.
        value: f64,
    },
    /// A computed bound was rejected by the geometry model.
    #[error("graph layout produced invalid geometry for `{id}`: {source}")]
    Geometry {
        /// Node ID.
        id: String,
        /// Geometry failure.
        #[source]
        source: GeometryError,
    },
}

/// An edge for [`layout_graph_with`].
#[derive(Debug, Clone, PartialEq)]
pub struct GraphLayoutEdge {
    /// Source occurrence ID.
    pub source: String,
    /// Target occurrence ID.
    pub target: String,
    /// Whether the edge orders ranks (target after source). A non-ranking edge, such as a UML
    /// association, still pulls its ends together within and across ranks.
    pub ranks: bool,
    /// Room the edge's labels need: two rank neighbours it joins are at least this far apart.
    pub label_width: f64,
}

/// Places a directed multigraph without changing its meaning. Every edge ranks and has no
/// label; see [`layout_graph_with`].
pub fn layout_graph(
    nodes: &[GraphLayoutNode],
    edges: &[(String, String)],
    options: &GraphLayoutOptions,
) -> Result<BTreeMap<String, Bounds>, GraphLayoutError> {
    let edges: Vec<_> = edges
        .iter()
        .map(|(source, target)| GraphLayoutEdge {
            source: source.clone(),
            target: target.clone(),
            ranks: true,
            label_width: 0.0,
        })
        .collect();
    layout_graph_with(nodes, &edges, options)
}

/// Places a directed multigraph without changing its meaning. Input ordering is irrelevant:
/// ranks start in occurrence-ID order and barycentre sweeps then reorder them to reduce
/// crossings. A source sits just above its highest successor, and a node no ranking edge touches
/// just above its highest neighbour. Duplicate identities are errors; callers wanting several
/// occurrences of one resource must provide different occurrence IDs. Self-loops and repeated
/// edges are accepted; they do not affect placement.
pub fn layout_graph_with(
    nodes: &[GraphLayoutNode],
    edges: &[GraphLayoutEdge],
    options: &GraphLayoutOptions,
) -> Result<BTreeMap<String, Bounds>, GraphLayoutError> {
    let ordered = checked_nodes(nodes, options)?;
    if edges.len() > options.max_edges {
        return Err(GraphLayoutError::TooManyEdges {
            count: edges.len(),
            limit: options.max_edges,
        });
    }
    let nodes: Vec<_> = ordered.into_values().collect();
    let indices: BTreeMap<_, _> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut outgoing = vec![BTreeSet::new(); nodes.len()];
    let mut incoming = outgoing.clone();
    let mut neighbours = outgoing.clone();
    let mut labels: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for (index, edge) in edges.iter().enumerate() {
        let endpoint = |end, id: &String| {
            indices
                .get(id.as_str())
                .copied()
                .ok_or_else(|| GraphLayoutError::MissingEndpoint {
                    index,
                    end,
                    id: id.clone(),
                })
        };
        let source = endpoint("source", &edge.source)?;
        let target = endpoint("target", &edge.target)?;
        let width = edge.label_width;
        if !width.is_finite() || !(0.0..=MAX_LAYOUT_NODE_EXTENT).contains(&width) {
            return Err(GraphLayoutError::InvalidLabelWidth {
                index,
                value: width,
            });
        }
        if source == target {
            continue;
        }
        if edge.ranks {
            outgoing[source].insert(target);
            incoming[target].insert(source);
        }
        neighbours[source].insert(target);
        neighbours[target].insert(source);
        let pair = (source.min(target), source.max(target));
        let room = labels.entry(pair).or_insert(0.0);
        *room = room.max(width);
    }
    let outgoing: Vec<Vec<usize>> = outgoing
        .into_iter()
        .map(|v| v.into_iter().collect())
        .collect();
    let (components, count) = strongly_connected_components(&outgoing, &incoming);
    let component_ranks = longest_path_ranks(&outgoing, &components, count);
    let mut ranks: Vec<usize> = components.iter().map(|&c| component_ranks[c]).collect();
    tighten(&mut ranks, &components, &outgoing, &incoming, &neighbours);

    let mut levels: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &rank) in ranks.iter().enumerate() {
        levels.entry(rank).or_default().push(i);
    }
    let mut levels: Vec<Vec<usize>> = levels.into_values().collect();
    reduce_crossings(&mut levels, &neighbours);
    let gap = |a: usize, b: usize| {
        labels
            .get(&(a.min(b), a.max(b)))
            .map_or(options.node_gap, |w| w.max(options.node_gap))
    };
    let mut placed = BTreeMap::new();
    let mut major = options.margin;
    let mut bands: Vec<Vec<usize>> = Vec::new();
    for level in levels {
        if options.max_rank_size == 0 {
            bands.push(level);
        } else {
            bands.extend(level.chunks(options.max_rank_size).map(<[_]>::to_vec));
        }
    }
    for band in bands {
        let mut minor = options.margin;
        let mut major_size: f64 = 0.0;
        for (k, &i) in band.iter().enumerate() {
            let node = nodes[i];
            let (x, y, extent, cross) = match options.direction {
                GraphLayoutDirection::LeftToRight => (major, minor, node.width, node.height),
                GraphLayoutDirection::TopToBottom => (minor, major, node.height, node.width),
            };
            let bounds = Bounds::new(x, y, node.width, node.height).map_err(|source| {
                GraphLayoutError::Geometry {
                    id: node.id.clone(),
                    source,
                }
            })?;
            placed.insert(node.id.clone(), bounds);
            minor += cross + band.get(k + 1).map_or(0.0, |&next| gap(i, next));
            major_size = major_size.max(extent);
        }
        major += major_size + options.rank_gap;
    }
    Ok(placed)
}

/// Width to height a [`layout_box`] aims for: a landscape page or window.
const BOX_ASPECT: f64 = 1.6;

/// Places nodes that nothing links, such as a catalog, in one box of aligned rows and columns.
/// Nodes keep the caller's order, read left to right and then down. The column count is the one
/// whose box comes closest to a landscape page; each column is as wide as its widest node and
/// each row as tall as its tallest. `node_gap` separates columns and `rank_gap` rows;
/// `direction`, `max_rank_size` and `max_edges` do not apply.
pub fn layout_box(
    nodes: &[GraphLayoutNode],
    options: &GraphLayoutOptions,
) -> Result<BTreeMap<String, Bounds>, GraphLayoutError> {
    checked_nodes(nodes, options)?;
    let tracks = |columns: usize| {
        let mut widths = vec![0.0_f64; columns];
        let mut heights = vec![0.0_f64; nodes.len().div_ceil(columns)];
        for (i, node) in nodes.iter().enumerate() {
            widths[i % columns] = widths[i % columns].max(node.width);
            heights[i / columns] = heights[i / columns].max(node.height);
        }
        (widths, heights)
    };
    let extent = |sizes: &[f64], gap: f64| sizes.iter().map(|size| size + gap).sum::<f64>() - gap;
    let mut best = (f64::INFINITY, tracks(1));
    for columns in 1..=nodes.len() {
        let (widths, heights) = tracks(columns);
        let aspect = extent(&widths, options.node_gap) / extent(&heights, options.rank_gap);
        let miss = (aspect / BOX_ASPECT).ln().abs();
        if miss < best.0 {
            best = (miss, (widths, heights));
        }
    }
    let (widths, heights) = best.1;
    let mut placed = BTreeMap::new();
    let mut y = options.margin;
    for (row, height) in nodes.chunks(widths.len()).zip(&heights) {
        let mut x = options.margin;
        for (node, width) in row.iter().zip(&widths) {
            let bounds = Bounds::new(x, y, node.width, node.height).map_err(|source| {
                GraphLayoutError::Geometry {
                    id: node.id.clone(),
                    source,
                }
            })?;
            placed.insert(node.id.clone(), bounds);
            x += width + options.node_gap;
        }
        y += height + options.rank_gap;
    }
    Ok(placed)
}

/// The nodes by ID, once the options and every node are valid.
fn checked_nodes<'a>(
    nodes: &'a [GraphLayoutNode],
    options: &GraphLayoutOptions,
) -> Result<BTreeMap<&'a str, &'a GraphLayoutNode>, GraphLayoutError> {
    options.validate()?;
    if nodes.is_empty() {
        return Err(GraphLayoutError::Empty);
    }
    if nodes.len() > options.max_nodes {
        return Err(GraphLayoutError::TooManyNodes {
            count: nodes.len(),
            limit: options.max_nodes,
        });
    }
    let mut ordered = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        validate_node(index, node)?;
        if ordered.insert(node.id.as_str(), node).is_some() {
            return Err(GraphLayoutError::DuplicateId {
                id: node.id.clone(),
            });
        }
    }
    Ok(ordered)
}

/// Longest-path rank of each node, every cycle condensed into one rank: the ranks
/// [`layout_graph`] starts from, for callers that group rather than place. Edges naming an
/// unknown node, and self-loops, are ignored; a repeated ID is one node.
pub fn graph_ranks<'a>(ids: &[&'a str], edges: &[(&str, &str)]) -> BTreeMap<&'a str, usize> {
    let index: BTreeMap<&str, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let mut outgoing = vec![BTreeSet::new(); ids.len()];
    let mut incoming = outgoing.clone();
    for (source, target) in edges {
        if let (Some(&a), Some(&b)) = (index.get(source), index.get(target)) {
            if a != b {
                outgoing[a].insert(b);
                incoming[b].insert(a);
            }
        }
    }
    let outgoing: Vec<Vec<usize>> = outgoing
        .into_iter()
        .map(|v| v.into_iter().collect())
        .collect();
    let (components, count) = strongly_connected_components(&outgoing, &incoming);
    let ranks = longest_path_ranks(&outgoing, &components, count);
    index
        .into_iter()
        .map(|(id, i)| (id, ranks[components[i]]))
        .collect()
}

/// Moves a source component down to just above its highest successor, then a node no ranking
/// edge touches to just above its highest neighbour, so neither stretches its edges from the
/// first rank.
fn tighten(
    ranks: &mut [usize],
    components: &[usize],
    outgoing: &[Vec<usize>],
    incoming: &[BTreeSet<usize>],
    neighbours: &[BTreeSet<usize>],
) {
    let len = ranks.len();
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &component) in components.iter().enumerate() {
        members.entry(component).or_default().push(i);
    }
    for group in members.values() {
        let outside = |&j: &usize| components[j] != components[group[0]];
        if group.iter().any(|&i| incoming[i].iter().any(outside)) {
            continue;
        }
        if let Some(lowest) = group
            .iter()
            .flat_map(|&i| outgoing[i].iter().filter(|j| outside(j)))
            .map(|&j| ranks[j])
            .min()
        {
            for &i in group {
                ranks[i] = lowest.saturating_sub(1);
            }
        }
    }
    for i in 0..len {
        if !outgoing[i].is_empty() || !incoming[i].is_empty() {
            continue;
        }
        if let Some(lowest) = neighbours[i].iter().map(|&j| ranks[j]).min() {
            ranks[i] = lowest.saturating_sub(1);
        }
    }
}

/// Barycentre sweeps, down then up: each node moves to the mean position of its neighbours in
/// the rank just swept. A node with none keeps its place; ties keep the current order.
fn reduce_crossings(levels: &mut [Vec<usize>], neighbours: &[BTreeSet<usize>]) {
    const SWEEPS: usize = 4;
    let depth = levels.len();
    for sweep in 0..SWEEPS {
        let down = sweep % 2 == 0;
        let order: Vec<usize> = if down {
            (1..depth).collect()
        } else {
            (0..depth.saturating_sub(1)).rev().collect()
        };
        for l in order {
            let other = if down { l - 1 } else { l + 1 };
            let position: BTreeMap<usize, usize> = levels[other]
                .iter()
                .enumerate()
                .map(|(p, &i)| (i, p))
                .collect();
            let mut keyed: Vec<(f64, usize)> = levels[l]
                .iter()
                .enumerate()
                .map(|(at, &i)| {
                    let near: Vec<f64> = neighbours[i]
                        .iter()
                        .filter_map(|j| position.get(j))
                        .map(|&p| p as f64)
                        .collect();
                    let key = if near.is_empty() {
                        at as f64
                    } else {
                        near.iter().sum::<f64>() / near.len() as f64
                    };
                    (key, i)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            levels[l] = keyed.into_iter().map(|(_, i)| i).collect();
        }
    }
}

fn validate_node(index: usize, node: &GraphLayoutNode) -> Result<(), GraphLayoutError> {
    if node.id.trim().is_empty() {
        return Err(GraphLayoutError::BlankId { index });
    }
    if node.id.len() > MAX_LAYOUT_ID_BYTES {
        return Err(GraphLayoutError::IdTooLong {
            index,
            length: node.id.len(),
        });
    }
    for (field, value) in [("width", node.width), ("height", node.height)] {
        if !value.is_finite() || !(MIN_LAYOUT_NODE_EXTENT..=MAX_LAYOUT_NODE_EXTENT).contains(&value)
        {
            return Err(GraphLayoutError::InvalidSize {
                id: node.id.clone(),
                field,
                value,
            });
        }
    }
    Ok(())
}

/// Iterative Kosaraju; recursion depth is never tied to user-provided graphs. Returns the
/// component of each node and the component count.
fn strongly_connected_components(
    outgoing: &[Vec<usize>],
    incoming: &[BTreeSet<usize>],
) -> (Vec<usize>, usize) {
    let len = outgoing.len();
    let mut visited = vec![false; len];
    let mut finished = Vec::with_capacity(len);
    for start in 0..len {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&child) = outgoing[*node].get(*next) {
                *next += 1;
                if !visited[child] {
                    visited[child] = true;
                    stack.push((child, 0));
                }
            } else {
                finished.push(*node);
                stack.pop();
            }
        }
    }
    let mut components = vec![usize::MAX; len];
    let mut count = 0;
    for start in finished.into_iter().rev() {
        if components[start] != usize::MAX {
            continue;
        }
        let mut stack = vec![start];
        components[start] = count;
        while let Some(node) = stack.pop() {
            for &parent in &incoming[node] {
                if components[parent] == usize::MAX {
                    components[parent] = count;
                    stack.push(parent);
                }
            }
        }
        count += 1;
    }
    (components, count)
}

/// Longest-path rank of each component in the condensed DAG.
fn longest_path_ranks(outgoing: &[Vec<usize>], components: &[usize], count: usize) -> Vec<usize> {
    let mut component_edges = vec![BTreeSet::new(); count];
    let mut indegree = vec![0usize; count];
    for (source, targets) in outgoing.iter().enumerate() {
        for &target in targets {
            let (a, b) = (components[source], components[target]);
            if a != b && component_edges[a].insert(b) {
                indegree[b] += 1;
            }
        }
    }
    let mut ready: BTreeSet<_> = (0..count).filter(|&i| indegree[i] == 0).collect();
    let mut ranks = vec![0usize; count];
    while let Some(component) = ready.pop_first() {
        for &target in &component_edges[component] {
            ranks[target] = ranks[target].max(ranks[component] + 1);
            indegree[target] -= 1;
            if indegree[target] == 0 {
                ready.insert(target);
            }
        }
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sized(id: &str, width: f64, height: f64) -> GraphLayoutNode {
        GraphLayoutNode {
            id: id.into(),
            width,
            height,
        }
    }

    fn node(id: &str) -> GraphLayoutNode {
        sized(id, 200.0, 110.0)
    }

    /// Bit-exact origin; placement is deterministic arithmetic, so no tolerance is needed.
    fn origin(bounds: &Bounds) -> (u64, u64) {
        (bounds.x().to_bits(), bounds.y().to_bits())
    }

    fn at(x: f64, y: f64) -> (u64, u64) {
        (x.to_bits(), y.to_bits())
    }

    fn edge(source: &str, target: &str) -> (String, String) {
        (source.into(), target.into())
    }

    fn assert_no_overlap(result: &BTreeMap<String, Bounds>) {
        for (id, a) in result {
            for (other, b) in result {
                if id != other {
                    assert!(
                        a.x() + a.width() <= b.x()
                            || b.x() + b.width() <= a.x()
                            || a.y() + a.height() <= b.y()
                            || b.y() + b.height() <= a.y(),
                        "{id} overlaps {other}"
                    );
                }
            }
        }
    }

    #[test]
    fn ordering_cycles_parallel_edges_and_disconnected_nodes_are_stable() {
        let options = GraphLayoutOptions::default();
        let nodes = vec![node("c"), node("a"), node("z"), node("b")];
        let edges = vec![
            edge("a", "b"),
            edge("b", "a"),
            edge("b", "c"),
            edge("b", "c"),
            edge("z", "z"),
        ];
        let result = layout_graph(&nodes, &edges, &options).unwrap();
        let reversed_nodes: Vec<_> = nodes.iter().rev().cloned().collect();
        let reversed_edges: Vec<_> = edges.iter().rev().cloned().collect();
        assert_eq!(
            result,
            layout_graph(&reversed_nodes, &reversed_edges, &options).unwrap()
        );
        assert_eq!(result["a"].x().to_bits(), result["b"].x().to_bits());
        assert!(result["c"].x() > result["b"].x());
        assert_eq!(result.len(), 4);
        assert_no_overlap(&result);
    }

    #[test]
    fn default_options_reproduce_original_spacing() {
        let result = layout_graph(
            &[node("a"), node("b"), node("c")],
            &[edge("a", "b"), edge("a", "c")],
            &GraphLayoutOptions::default(),
        )
        .unwrap();
        assert_eq!(origin(&result["a"]), at(48.0, 48.0));
        assert_eq!(origin(&result["b"]), at(48.0 + 200.0 + 96.0, 48.0));
        assert_eq!(origin(&result["c"]), at(344.0, 48.0 + 110.0 + 80.0));
    }

    #[test]
    fn crowded_ranks_wrap_into_rows() {
        let mut nodes = vec![sized("hub", 100.0, 40.0)];
        let mut edges = Vec::new();
        for i in 0..5 {
            nodes.push(sized(&format!("leaf{i}"), 100.0, 40.0));
            edges.push(("hub".to_owned(), format!("leaf{i}")));
        }
        let options = GraphLayoutOptions {
            direction: GraphLayoutDirection::TopToBottom,
            max_rank_size: 2,
            ..GraphLayoutOptions::default()
        };
        let result = layout_graph(&nodes, &edges, &options).unwrap();
        let rows: std::collections::BTreeSet<u64> = (0..5)
            .map(|i| result[&format!("leaf{i}")].y().to_bits())
            .collect();
        assert_eq!(rows.len(), 3, "five leaves in rows of two");
        assert!((0..5).all(|i| result[&format!("leaf{i}")].y() > result["hub"].y()));
        let unwrapped = layout_graph(
            &nodes,
            &edges,
            &GraphLayoutOptions {
                direction: GraphLayoutDirection::TopToBottom,
                ..GraphLayoutOptions::default()
            },
        )
        .unwrap();
        let single: std::collections::BTreeSet<u64> = (0..5)
            .map(|i| unwrapped[&format!("leaf{i}")].y().to_bits())
            .collect();
        assert_eq!(single.len(), 1, "0 keeps the original single row");
        assert!(
            GraphLayoutOptions {
                max_rank_size: LAYOUT_NODE_CEILING + 1,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn top_to_bottom_uses_measured_unequal_sizes() {
        let options = GraphLayoutOptions {
            direction: GraphLayoutDirection::TopToBottom,
            margin: 10.0,
            rank_gap: 20.0,
            node_gap: 5.0,
            ..GraphLayoutOptions::default()
        };
        let nodes = vec![
            sized("root", 300.0, 40.0),
            sized("tall", 50.0, 400.0),
            sized("wide", 600.0, 30.0),
        ];
        let result = layout_graph(
            &nodes,
            &[edge("root", "tall"), edge("root", "wide")],
            &options,
        )
        .unwrap();
        assert_eq!(origin(&result["root"]), at(10.0, 10.0));
        // Rank 1 starts after root's height; members stack along x by their widths.
        assert_eq!(origin(&result["tall"]), at(10.0, 70.0));
        assert_eq!(origin(&result["wide"]), at(65.0, 70.0));
        assert_eq!(result["tall"].height().to_bits(), 400.0_f64.to_bits());
        assert_no_overlap(&result);
    }

    #[test]
    fn exact_limits_are_accepted_and_one_more_is_rejected() {
        let options = GraphLayoutOptions {
            max_nodes: 3,
            max_edges: 2,
            ..Default::default()
        };
        let nodes = vec![
            sized("a", MIN_LAYOUT_NODE_EXTENT, MAX_LAYOUT_NODE_EXTENT),
            node("b"),
            sized(&"x".repeat(MAX_LAYOUT_ID_BYTES), 1.0, 1.0),
        ];
        let edges = vec![edge("a", "b"), edge("b", "a")];
        assert_eq!(layout_graph(&nodes, &edges, &options).unwrap().len(), 3);

        let mut extra = nodes.clone();
        extra.push(node("d"));
        assert_eq!(
            layout_graph(&extra, &edges, &options),
            Err(GraphLayoutError::TooManyNodes { count: 4, limit: 3 })
        );
        let mut more_edges = edges.clone();
        more_edges.push(edge("a", "a"));
        assert_eq!(
            layout_graph(&nodes, &more_edges, &options),
            Err(GraphLayoutError::TooManyEdges { count: 3, limit: 2 })
        );
        assert!(matches!(
            layout_graph(&[sized("a", 4096.5, 10.0)], &[], &options),
            Err(GraphLayoutError::InvalidSize { field: "width", .. })
        ));
        assert!(matches!(
            layout_graph(&[sized("a", 10.0, 0.5)], &[], &options),
            Err(GraphLayoutError::InvalidSize {
                field: "height",
                ..
            })
        ));
    }

    #[test]
    fn invalid_inputs_fail_instead_of_dropping_members() {
        let options = GraphLayoutOptions::default();
        assert_eq!(
            layout_graph(&[], &[], &options),
            Err(GraphLayoutError::Empty)
        );
        assert_eq!(
            layout_graph(&[node("a"), node("a")], &[], &options),
            Err(GraphLayoutError::DuplicateId { id: "a".into() })
        );
        assert_eq!(
            layout_graph(&[node("a")], &[edge("a", "b")], &options),
            Err(GraphLayoutError::MissingEndpoint {
                index: 0,
                end: "target",
                id: "b".into()
            })
        );
        assert_eq!(
            layout_graph(&[node("a")], &[edge("a", "a"), edge("q", "a")], &options),
            Err(GraphLayoutError::MissingEndpoint {
                index: 1,
                end: "source",
                id: "q".into()
            })
        );
        assert_eq!(
            layout_graph(&[node("a"), node(" \t")], &[], &options),
            Err(GraphLayoutError::BlankId { index: 1 })
        );
        assert_eq!(
            layout_graph(&[node(&"x".repeat(MAX_LAYOUT_ID_BYTES + 1))], &[], &options),
            Err(GraphLayoutError::IdTooLong {
                index: 0,
                length: MAX_LAYOUT_ID_BYTES + 1
            })
        );
        let mut invalid = node("a");
        invalid.width = f64::NAN;
        assert!(matches!(
            layout_graph(&[invalid], &[], &options),
            Err(GraphLayoutError::InvalidSize { field: "width", .. })
        ));
    }

    #[test]
    fn invalid_options_are_rejected() {
        let nodes = [node("a")];
        for options in [
            GraphLayoutOptions {
                margin: -1.0,
                ..Default::default()
            },
            GraphLayoutOptions {
                rank_gap: f64::INFINITY,
                ..Default::default()
            },
            GraphLayoutOptions {
                node_gap: MAX_LAYOUT_SPACING + 1.0,
                ..Default::default()
            },
        ] {
            assert!(matches!(
                layout_graph(&nodes, &[], &options),
                Err(GraphLayoutError::InvalidSpacing { .. })
            ));
        }
        for options in [
            GraphLayoutOptions {
                max_nodes: 0,
                ..Default::default()
            },
            GraphLayoutOptions {
                max_nodes: LAYOUT_NODE_CEILING + 1,
                ..Default::default()
            },
            GraphLayoutOptions {
                max_edges: LAYOUT_EDGE_CEILING + 1,
                ..Default::default()
            },
        ] {
            assert!(matches!(
                layout_graph(&nodes, &[], &options),
                Err(GraphLayoutError::InvalidLimit { .. })
            ));
        }
    }

    fn labelled(source: &str, target: &str, ranks: bool, label_width: f64) -> GraphLayoutEdge {
        GraphLayoutEdge {
            source: source.into(),
            target: target.into(),
            ranks,
            label_width,
        }
    }

    #[test]
    fn graph_ranks_condense_cycles_and_ignore_unknown_ends() {
        let ranks = graph_ranks(
            &["a", "b", "c", "d", "a"],
            &[
                ("a", "b"),
                ("b", "c"),
                ("c", "b"),
                ("c", "d"),
                ("d", "d"),
                ("q", "a"),
            ],
        );
        assert_eq!(
            ranks.into_iter().collect::<Vec<_>>(),
            [("a", 0), ("b", 1), ("c", 1), ("d", 2)]
        );
    }

    #[test]
    fn barycentre_ordering_uncrosses_a_rank() {
        // In ID order a→y and b→x cross; the sweep puts y above x.
        let result = layout_graph(
            &[node("a"), node("b"), node("x"), node("y")],
            &[edge("a", "y"), edge("b", "x")],
            &GraphLayoutOptions::default(),
        )
        .unwrap();
        assert!(result["a"].y() < result["b"].y());
        assert!(result["y"].y() < result["x"].y());
    }

    #[test]
    fn sources_and_unranked_nodes_sit_next_to_their_neighbours() {
        let options = GraphLayoutOptions {
            direction: GraphLayoutDirection::TopToBottom,
            ..GraphLayoutOptions::default()
        };
        let result = layout_graph_with(
            &[node("a"), node("b"), node("c"), node("late"), node("loose")],
            &[
                labelled("a", "b", true, 0.0),
                labelled("b", "c", true, 0.0),
                labelled("late", "c", true, 0.0),
                labelled("loose", "b", false, 0.0),
            ],
            &options,
        )
        .unwrap();
        assert_eq!(result["late"].y().to_bits(), result["b"].y().to_bits());
        assert_eq!(result["loose"].y().to_bits(), result["a"].y().to_bits());
    }

    #[test]
    fn rank_neighbours_leave_room_for_labels() {
        let options = GraphLayoutOptions {
            direction: GraphLayoutDirection::TopToBottom,
            node_gap: 10.0,
            ..GraphLayoutOptions::default()
        };
        let result = layout_graph_with(
            &[node("a"), node("b"), node("c")],
            &[labelled("a", "b", false, 300.0)],
            &options,
        )
        .unwrap();
        let (a, b, c) = (&result["a"], &result["b"], &result["c"]);
        assert_eq!(b.x() - (a.x() + a.width()), 300.0);
        assert_eq!(c.x() - (b.x() + b.width()), 10.0);
        assert!(matches!(
            layout_graph_with(
                &[node("a")],
                &[labelled("a", "a", true, f64::NAN)],
                &options
            ),
            Err(GraphLayoutError::InvalidLabelWidth { index: 0, .. })
        ));
    }

    #[test]
    fn a_box_aligns_rows_and_columns_in_the_callers_order() {
        let nodes: Vec<_> = (0..50)
            .map(|i| {
                sized(
                    &format!("n{:02}", 49 - i),
                    150.0 + f64::from(i % 7) * 15.0,
                    70.0,
                )
            })
            .collect();
        let options = GraphLayoutOptions::default();
        let placed = layout_box(&nodes, &options).unwrap();
        assert_no_overlap(&placed);
        let at: Vec<_> = nodes.iter().map(|n| placed[&n.id]).collect();
        let columns = at.iter().take_while(|b| b.y() == at[0].y()).count();
        for (i, bounds) in at.iter().enumerate() {
            assert_eq!(bounds.x(), at[i % columns].x(), "column of {i}");
            assert_eq!(bounds.y(), at[i - i % columns].y(), "row of {i}");
        }
        let right = at.iter().map(|b| b.x() + b.width()).fold(0.0, f64::max);
        let bottom = at.iter().map(|b| b.y() + b.height()).fold(0.0, f64::max);
        let aspect = (right - options.margin) / (bottom - options.margin);
        assert!((1.1..2.3).contains(&aspect), "{columns} columns, {aspect}");

        assert_eq!(layout_box(&nodes[..1], &options).unwrap().len(), 1);
        assert_eq!(layout_box(&[], &options), Err(GraphLayoutError::Empty));
        let twice = [node("a"), node("a")];
        assert!(matches!(
            layout_box(&twice, &options),
            Err(GraphLayoutError::DuplicateId { .. })
        ));
    }

    #[test]
    fn dense_cyclic_graph_is_deterministic_and_non_overlapping() {
        // Deterministic pseudo-random multigraph: two large cycles joined by a chain, plus
        // repeated edges and self-loops.
        let ids: Vec<String> = (0..120).map(|i| format!("n{i:03}")).collect();
        let nodes: Vec<_> = (0_u32..)
            .zip(&ids)
            .map(|(i, id)| sized(id, f64::from(40 + i % 7 * 30), f64::from(30 + i % 5 * 20)))
            .collect();
        let mut edges = Vec::new();
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..900 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let a = (state >> 33) as usize % ids.len();
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let b = (state >> 33) as usize % ids.len();
            edges.push((ids[a].clone(), ids[b].clone()));
        }
        let options = GraphLayoutOptions::default();
        let result = layout_graph(&nodes, &edges, &options).unwrap();
        assert_eq!(result.len(), nodes.len());
        assert_no_overlap(&result);
        let mut shuffled_nodes = nodes.clone();
        shuffled_nodes.reverse();
        shuffled_nodes.rotate_left(17);
        let mut shuffled_edges = edges.clone();
        shuffled_edges.reverse();
        assert_eq!(
            result,
            layout_graph(&shuffled_nodes, &shuffled_edges, &options).unwrap()
        );
    }
}
