use super::*;
use digitalrust_conformance::filmology::MODEL;

fn film() -> (Graph, Layout) {
    let g = Graph::from_model(&MODEL);
    let l = layout(&g);
    (g, l)
}

fn node(g: &Graph, name: &str) -> usize {
    g.nodes.iter().position(|n| n.name == name).unwrap()
}

fn edge(g: &Graph, name: &str, to: &str) -> usize {
    g.edges.iter().position(|e| e.name == name && g.nodes[e.to].name == to).unwrap()
}

#[test]
fn filmology_becomes_nine_nodes_six_inheritance_and_five_relationship_edges() {
    let (g, _) = film();
    assert_eq!(g.nodes.len(), 9);
    assert_eq!(g.edges.iter().filter(|e| e.kind == EdgeKind::Inheritance).count(), 6);
    let r: Vec<_> = g.edges.iter().filter(|e| e.kind != EdgeKind::Inheritance).map(|e| (e.name.as_str(), e.kind)).collect();
    use EdgeKind::*;
    assert_eq!(r, [("R1", Composition), ("R2", Aggregation), ("R3", Aggregation), ("R4", Aggregation), ("R5", Association)]);
    let r4 = &g.edges[edge(&g, "R4", "Movie")];
    assert_eq!(r4.title(&g), "R4 aggregation: Director director 1, Movie movies 0..*");
    assert_eq!(g.edges[edge(&g, "extends", "Director")].title(&g), "Director extends Person");
}

#[test]
fn multiplicities_are_written_as_uml() {
    let e = |min, max| End { entity_type: "T", role: "r", min, max, navigable: true };
    assert_eq!([multiplicity(&e(1, Some(1))), multiplicity(&e(0, Some(1))), multiplicity(&e(0, None)), multiplicity(&e(1, None)), multiplicity(&e(2, Some(5)))], ["1", "0..1", "0..*", "1..*", "2..5"]);
}

#[test]
fn the_property_view_model_shows_own_and_inherited_values() {
    let (g, _) = film();
    let movie = g.properties(Item::Node(node(&g, "Movie")));
    let get = |name: &str| movie.iter().find(|p| p.name == name).unwrap().value.clone();
    assert_eq!(get("Extends"), "EntityBaseExtended → EntityBase");
    assert!(get("Own values").contains("alias (text, at most 20 characters)"));
    assert!(get("Inherited values").contains("created") && get("Inherited values").contains("name"));
    assert_eq!(get("Value references"), "directorName (director.name)");
    assert!(get("Roles").contains("primaryPoster (Poster 1, R1)"));
    let r1 = g.properties(Item::Edge(edge(&g, "R1", "Poster")));
    assert_eq!(r1[1].value, "composition");
    assert_eq!(r1[2].value, "Movie as movie, 1");
}

#[test]
fn layers_put_supertypes_and_composition_parents_above() {
    let (g, l) = film();
    let y = |name: &str| l.nodes[node(&g, name)].y;
    for (above, below) in [("EntityBase", "EntityBaseExtended"), ("EntityBaseExtended", "Person"), ("EntityBaseExtended", "Movie"), ("Person", "Actor"), ("Person", "Director"), ("Movie", "Poster"), ("Image", "Poster")] {
        assert!(y(above) < y(below), "{above} above {below}");
    }
    // Image sits just above its only child, not at the top.
    assert_eq!(y("Image"), y("Movie"));
    // No two nodes overlap.
    for (i, a) in l.nodes.iter().enumerate() {
        for b in &l.nodes[i + 1..] {
            assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn layout_is_deterministic_and_survives_a_cycle() {
    let (g, l) = film();
    assert_eq!(layout(&g), l);
    let mut cyclic = g.clone();
    let back = Edge { id: "Rx".into(), from: 4, to: 0, kind: EdgeKind::Composition, name: "Rx".into(), ends: None, properties: vec![] };
    cyclic.edges.push(back);
    let l = layout(&cyclic);
    assert_eq!(l.nodes.len(), 9);
    assert!(l.nodes.iter().all(|r| r.y.is_finite() && r.y < 9.0 * (46.0 + GAP_Y)));
}

#[test]
fn ports_lie_on_the_node_edges_and_parallel_edges_are_apart() {
    let (g, l) = film();
    for (e, [a, b]) in g.edges.iter().zip(&l.edges) {
        for (p, r) in [(a, l.nodes[e.from]), (b, l.nodes[e.to])] {
            let on_edge = (p.x - r.x).abs() < 0.01 || (p.x - r.x - r.w).abs() < 0.01 || (p.y - r.y).abs() < 0.01 || (p.y - r.y - r.h).abs() < 0.01;
            assert!(on_edge && r.contains(*p), "{} port {p:?} not on {r:?}", e.name);
        }
    }
    let (r2, r3) = (l.edges[edge(&g, "R2", "Movie")], l.edges[edge(&g, "R3", "Movie")]);
    assert!((r2[0].x - r3[0].x).abs() > 8.0 || (r2[0].y - r3[0].y).abs() > 8.0, "R2 and R3 drawn apart: {r2:?} {r3:?}");
}

#[test]
fn hit_testing_finds_nodes_then_edges_then_nothing() {
    let (g, l) = film();
    let movie = node(&g, "Movie");
    assert_eq!(hit(&l, l.nodes[movie].center(), 4.0), Some(Item::Node(movie)));
    let r1 = edge(&g, "R1", "Poster");
    let [a, b] = l.edges[r1];
    let mid = pt((a.x + b.x) / 2.0 + 2.0, (a.y + b.y) / 2.0);
    assert_eq!(hit(&l, mid, 4.0), Some(Item::Edge(r1)));
    assert_eq!(hit(&l, pt(l.bounds.x - 100.0, l.bounds.y - 100.0), 4.0), None);
}

#[test]
fn selection_follows_presses_at_any_zoom() {
    let (g, l) = film();
    let mut v = Viewport::fit((600.0, 480.0), &l.bounds);
    let mut s = Selection::default();
    let movie = node(&g, "Movie");
    assert_eq!(s.press(&l, &v, v.to_screen(l.nodes[movie].center())), Some(Item::Node(movie)));
    assert_eq!(s.press(&l, &v, pt(1.0, 1.0)), None);
    v.zoom_at(2.0, pt(300.0, 240.0), &l.bounds);
    let r4 = edge(&g, "R4", "Movie");
    let [a, b] = l.edges[r4];
    let on = v.to_screen(pt(a.x + (b.x - a.x) * 0.25, a.y + (b.y - a.y) * 0.25));
    assert_eq!(s.press(&l, &v, pt(on.x + 1.5, on.y)), Some(Item::Edge(r4)));
    assert_eq!(s.0, Some(Item::Edge(r4)));
}

#[test]
fn zoom_keeps_the_anchor_and_stays_within_limits() {
    let (_, l) = film();
    let mut v = Viewport::fit((600.0, 480.0), &l.bounds);
    assert!(v.zoom <= 1.0 && v.zoom >= MIN_ZOOM);
    let anchor = pt(250.0, 200.0);
    let world = v.to_world(anchor);
    v.zoom_at(1.5, anchor, &l.bounds);
    let back = v.to_screen(world);
    assert!((back.x - anchor.x).abs() < 0.01 && (back.y - anchor.y).abs() < 0.01);
    for _ in 0..20 {
        v.zoom_at(2.0, anchor, &l.bounds);
    }
    assert_eq!(v.zoom, MAX_ZOOM);
    for _ in 0..40 {
        v.zoom_at(0.5, anchor, &l.bounds);
    }
    assert_eq!(v.zoom, MIN_ZOOM);
}

#[test]
fn panning_never_loses_the_diagram() {
    let (_, l) = film();
    let mut v = Viewport::fit((600.0, 480.0), &l.bounds);
    for (dx, dy) in [(10_000.0, 0.0), (-20_000.0, 0.0), (0.0, 10_000.0), (0.0, -20_000.0)] {
        v.pan_by(dx, dy, &l.bounds);
        let b = v.rect(&l.bounds);
        assert!(b.x + b.w >= KEEP - 0.01 && b.x <= 600.0 - KEEP + 0.01 && b.y + b.h >= KEEP - 0.01 && b.y <= 480.0 - KEEP + 0.01, "{b:?}");
    }
}

#[test]
fn reveal_brings_a_node_into_view() {
    let (g, l) = film();
    let mut v = Viewport::fit((600.0, 480.0), &l.bounds);
    v.zoom_at(3.0, pt(0.0, 0.0), &l.bounds);
    let poster = l.nodes[node(&g, "Poster")];
    v.reveal(&poster, &l.bounds);
    let s = v.rect(&poster);
    assert!(s.x >= 0.0 && s.y >= 0.0 && s.x + s.w <= 600.0 && s.y + s.h <= 480.0, "{s:?}");
}

#[test]
fn markers_point_at_their_tip() {
    let tip = pt(0.0, 0.0);
    let d = marker(EdgeKind::Composition, tip, pt(0.0, 100.0), 6.0);
    assert_eq!(d.len(), 4);
    assert_eq!(d[0], tip);
    assert!((d[2].y - 12.0).abs() < 1e-4 && d[2].x.abs() < 1e-4);
    assert_eq!(marker(EdgeKind::Inheritance, tip, pt(100.0, 0.0), 6.0).len(), 3);
    assert!(marker(EdgeKind::Association, tip, pt(1.0, 0.0), 6.0).is_empty());
}

#[test]
fn every_edge_is_labelled_and_names_cover_no_node_or_other_name() {
    let (g, l) = film();
    let placed = labels(&g, &l);
    assert_eq!(placed, labels(&g, &l), "deterministic");
    // One name per edge; two ends per relationship (roles and multiplicity).
    assert_eq!(placed.iter().filter(|p| p.part == Part::Name).count(), 11);
    assert_eq!(placed.iter().filter(|p| p.part != Part::Name).count(), 10);
    assert!(placed.iter().any(|p| p.edge == edge(&g, "R4", "Movie") && p.part == Part::To && p.text == "movies 0..*"));
    let names: Vec<&EdgeLabel> = placed.iter().filter(|p| p.part == Part::Name).collect();
    for (i, a) in names.iter().enumerate() {
        assert!(l.nodes.iter().all(|n| cover(&a.rect, n) == 0.0), "{} covers a node", a.text);
        assert!(names[i + 1..].iter().all(|b| cover(&a.rect, &b.rect) == 0.0), "{} covers another name", a.text);
    }
}

/// Edge pairs whose straight lines cross, not counting pairs that share a node.
fn crossings(g: &Graph, l: &Layout) -> usize {
    let side = |a: Point, b: Point, c: Point| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).signum();
    let mut n = 0;
    for (i, e) in g.edges.iter().enumerate() {
        for (j, f) in g.edges.iter().enumerate().skip(i + 1) {
            if [e.from, e.to].iter().any(|k| *k == f.from || *k == f.to) {
                continue;
            }
            let ([a, b], [c, d]) = (l.edges[i], l.edges[j]);
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                n += 1;
            }
        }
    }
    n
}

/// ADR-023 acceptance for the layout merge: on shared fixtures the shared layout crosses no more
/// edges than either layout it replaced (Dionysus's own and Dafrion's `layout_graph` before the
/// merge), measured once with each and recorded here as `(fixture, Dionysus, Dafrion)`.
#[test]
fn shared_layout_crosses_no_more_than_the_layouts_it_replaced() {
    let fixtures = [
        ("filmology", Graph::from_model(&MODEL), 1, 4),
        ("small", crate::fixtures::small(), 1, 1),
        ("stress(100, 7)", crate::fixtures::stress(100, 7), 740, 1075),
        ("clustered(300, 6, 7)", crate::fixtures::clustered(300, 6, 7).0, 6276, 8275),
    ];
    for (name, g, dionysus, dafrion) in &fixtures {
        let n = crossings(g, &layout(g));
        assert!(n <= *dionysus.min(dafrion), "{name}: {n} crossings; Dionysus had {dionysus}, Dafrion {dafrion}");
    }
}
