//! Generic graphs for the gallery and tests: no model behind them.
//!
//! Generic graphs with no model behind them: a small one the gallery draws, a seeded generator
//! for stress tests, and a canonical text form so two runs can be compared byte for byte.

use std::collections::HashSet;
use std::fmt::Write;

use crate::{Edge, EdgeKind, Graph, Layout, Node, Point, Property, Rect};

/// Same rule as the crate's private `node_size`, so fixtures lay out like model graphs.
fn size(name: &str) -> (f32, f32) {
    ((name.chars().count() as f32 * 8.0 + 28.0).max(132.0), 46.0)
}

fn node(id: String, name: String, kind: &str) -> Node {
    Node {
        size: size(&name),
        properties: vec![Property { name: "Stable id", value: id.clone() }, Property { name: "Kind", value: kind.to_owned() }],
        note: id.clone(),
        id,
        name,
        class: None,
    }
}

fn edge(id: String, from: usize, to: usize, kind: EdgeKind, name: &str) -> Edge {
    Edge {
        properties: vec![Property { name: "Stable id", value: id.clone() }, Property { name: "Kind", value: kind.word().to_owned() }],
        id,
        from,
        to,
        kind,
        name: name.to_owned(),
        ends: None,
    }
}

/// The gallery's graph: a small pipeline, eight nodes and ten edges.
pub fn small() -> Graph {
    let names = ["Source", "Parser", "Validator", "Router", "Store", "Cache", "Indexer", "Reporter"];
    let nodes = names.iter().enumerate().map(|(i, n)| node(format!("n-{:02}", i + 1), (*n).to_owned(), "component")).collect();
    use EdgeKind::{Association as A, Link as L};
    let edges = [
        (0, 1, L, "feeds"),
        (1, 2, L, "feeds"),
        (2, 3, L, "feeds"),
        (3, 4, L, "writes"),
        (3, 5, L, "writes"),
        (4, 6, L, "feeds"),
        (6, 7, L, "feeds"),
        (5, 7, L, "reads"),
        (4, 5, A, "syncs"),
        (1, 7, A, "reports"),
    ];
    let edges = edges.iter().enumerate().map(|(k, &(f, t, kind, name))| edge(format!("e-{:02}", k + 1), f, t, kind, name)).collect();
    Graph { nodes, edges }
}

/// splitmix64: tiny, deterministic and good enough to scatter edges; no `rand` dependency.
pub(crate) fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `n` nodes and about 1.5 edges per node, the same for the same `seed`. Edges run from a lower
/// index to a higher one (a DAG, so layout ranks them), with no self loops or repeated pairs;
/// one in ten is an association.
pub fn stress(n: usize, seed: u64) -> Graph {
    let nodes = (0..n).map(|i| node(format!("n-{:04}", i + 1), format!("Node {}", i + 1), if i % 3 == 0 { "source" } else { "stage" })).collect();
    let target = (n * 3 / 2).min(n * n.saturating_sub(1) / 2);
    let (mut state, mut seen, mut edges) = (seed, HashSet::new(), Vec::with_capacity(target));
    while edges.len() < target {
        // target <= n(n-1)/2 means n >= 2 here, so `to` >= 1 and the ranges are non-empty.
        let to = 1 + (next(&mut state) % (n as u64 - 1)) as usize;
        let from = (next(&mut state) % to as u64) as usize;
        if !seen.insert((from, to)) {
            continue;
        }
        let r = next(&mut state);
        let (kind, name) = if r.is_multiple_of(10) { (EdgeKind::Association, "relates") } else { (EdgeKind::Link, ["reads", "writes", "feeds"][(r % 3) as usize]) };
        edges.push(edge(format!("e-{:04}", edges.len() + 1), from, to, kind, name));
    }
    Graph { nodes, edges }
}

/// `n` stars in `k` clusters ("Cluster A", "Cluster B", ...; earlier ones larger), with about 1.5
/// edges per node, six in seven inside a cluster. Returns the graph and each node's cluster.
pub fn clustered(n: usize, k: usize, seed: u64) -> (Graph, Vec<String>) {
    let k = k.clamp(1, 26);
    let mut state = seed;
    // The smaller of two draws: cluster sizes fall off, as real neighbourhoods do.
    let cluster: Vec<usize> = (0..n).map(|_| (next(&mut state) % k as u64).min(next(&mut state) % k as u64) as usize).collect();
    let names: Vec<String> = cluster.iter().map(|&c| format!("Cluster {}", (b'A' + c as u8) as char)).collect();
    let nodes = (0..n).map(|i| node(format!("n-{:04}", i + 1), format!("Star {}", i + 1), &names[i])).collect();
    let by: Vec<Vec<usize>> = (0..k).map(|c| (0..n).filter(|&i| cluster[i] == c).collect()).collect();
    let target = if n < 2 { 0 } else { n * 3 / 2 };
    let (mut seen, mut edges, mut tries) = (HashSet::new(), Vec::with_capacity(target), 0);
    while edges.len() < target && tries < target * 20 {
        tries += 1;
        let a = (next(&mut state) % n as u64) as usize;
        let pool = if next(&mut state).is_multiple_of(7) { None } else { Some(&by[cluster[a]]) };
        let b = match pool {
            Some(p) => p[(next(&mut state) % p.len() as u64) as usize],
            None => (next(&mut state) % n as u64) as usize,
        };
        if a == b || !seen.insert((a.min(b), a.max(b))) {
            continue;
        }
        edges.push(edge(format!("e-{:04}", edges.len() + 1), a, b, EdgeKind::Link, "links"));
    }
    (Graph { nodes, edges }, names)
}

/// Names may hold anything; tabs and newlines would break the one-line-per-item form.
pub(crate) fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn props(out: &mut String, ps: &[Property]) {
    for p in ps {
        let _ = write!(out, "\t{}={}", esc(p.name), esc(&p.value));
    }
}

/// One line per node, then per edge, in graph order; floats with two decimals so the text does
/// not depend on float formatting details.
pub fn canonical(g: &Graph) -> String {
    let mut out = String::new();
    for n in &g.nodes {
        let _ = write!(out, "node\t{}\t{}\t{}\t{:.2}\t{:.2}", esc(&n.id), esc(&n.name), esc(&n.note), n.size.0, n.size.1);
        props(&mut out, &n.properties);
        out.push('\n');
    }
    for e in &g.edges {
        let _ = write!(out, "edge\t{}\t{}\t{}\t{}\t{}", esc(&e.id), e.from, e.to, e.kind.word(), esc(&e.name));
        if let Some((a, b)) = &e.ends {
            let _ = write!(out, "\t{} {}\t{} {}", esc(&a.role), esc(&a.multiplicity), esc(&b.role), esc(&b.multiplicity));
        }
        props(&mut out, &e.properties);
        out.push('\n');
    }
    out
}

fn rect(out: &mut String, tag: &str, r: &Rect) {
    let _ = writeln!(out, "{tag}\t{:.2}\t{:.2}\t{:.2}\t{:.2}", r.x, r.y, r.w, r.h);
}

/// The layout as text: node rectangles, edge endpoints, then bounds.
pub fn canonical_layout(l: &Layout) -> String {
    let mut out = String::new();
    for r in &l.nodes {
        rect(&mut out, "node", r);
    }
    for [Point { x: ax, y: ay }, Point { x: bx, y: by }] in &l.edges {
        let _ = writeln!(out, "edge\t{ax:.2}\t{ay:.2}\t{bx:.2}\t{by:.2}");
    }
    rect(&mut out, "bounds", &l.bounds);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{labels, layout};
    use std::time::Instant;

    #[test]
    fn small_has_eight_nodes_ten_edges_and_unique_ids() {
        let g = small();
        assert_eq!((g.nodes.len(), g.edges.len()), (8, 10));
        assert_eq!(g.nodes.iter().map(|n| &n.id).collect::<HashSet<_>>().len(), 8);
        assert_eq!(g.edges.iter().map(|e| &e.id).collect::<HashSet<_>>().len(), 10);
        assert!(g.edges.iter().all(|e| e.from != e.to && e.ends.is_none()));
        assert_eq!(g.nodes[0].note, "n-01");
    }

    #[test]
    fn stress_is_deterministic_per_seed() {
        for n in [100, 1000] {
            let g = stress(n, 7);
            assert_eq!(canonical(&g), canonical(&stress(n, 7)));
            assert_eq!(g.edges.len(), n * 3 / 2);
            assert!(g.edges.iter().all(|e| e.from < e.to && e.to < n));
            assert_eq!(g.edges.iter().map(|e| (e.from, e.to)).collect::<HashSet<_>>().len(), g.edges.len());
        }
        assert_ne!(canonical(&stress(100, 7)), canonical(&stress(100, 8)));
        assert_eq!(stress(1, 7).edges.len(), 0);
        assert_eq!(stress(3, 7).edges.len(), 3);
    }

    #[test]
    fn clustered_is_deterministic_and_mostly_inside() {
        let (g, c) = clustered(1000, 12, 7);
        assert_eq!(canonical(&g), canonical(&clustered(1000, 12, 7).0));
        assert_eq!((g.nodes.len(), g.edges.len(), c.len()), (1000, 1500, 1000));
        assert!(g.edges.iter().all(|e| e.from != e.to));
        let inside = g.edges.iter().filter(|e| c[e.from] == c[e.to]).count();
        assert!(inside * 10 > g.edges.len() * 8, "{inside} of 1500 inside");
        assert_eq!(clustered(1, 3, 7).0.edges.len(), 0);
    }

    #[test]
    fn canonical_escapes_separators() {
        let mut g = small();
        g.nodes[0].name = "a\tb\nc".into();
        assert!(canonical(&g).lines().next().is_some_and(|l| l.contains("a\\tb\\nc")));
        assert_eq!(canonical(&g).lines().count(), 18);
    }

    #[test]
    fn stress_layout_is_deterministic_and_timed() {
        for n in [100, 1000] {
            let g = stress(n, 7);
            let t = Instant::now();
            let l = layout(&g);
            let laid = t.elapsed();
            let ls = labels(&g, &l);
            eprintln!("stress({n}): layout {laid:?}, labels {:?} ({} labels)", t.elapsed() - laid, ls.len());
            assert_eq!(canonical_layout(&l), canonical_layout(&layout(&g)));
            assert_eq!((l.nodes.len(), l.edges.len()), (n, g.edges.len()));
            assert!(ls.iter().all(|x| x.edge < g.edges.len()));
        }
    }
}
