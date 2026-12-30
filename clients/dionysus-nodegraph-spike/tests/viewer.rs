//! What the evaluation claims about NodeGraph, through Rune's runtime without a window.
use dionysus_nodegraph_spike::{Viewer, view};
use rune::{Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, Tx};
use rune_kit::node_graph::GraphNodeId;

const SIZE: (f32, f32) = (1200.0, 800.0);

fn open(n: usize, setup: impl FnOnce(&mut Viewer)) -> Runtime<Viewer> {
    let mut v = Viewer::new(n, [SIZE.0, SIZE.1]);
    v.state.measure_viewport([SIZE.0, SIZE.1], 32.0, 0.05, 8.0);
    v.state.fit_graph(&mut Tx::default());
    setup(&mut v);
    let mut rt = Runtime::new(v, view, SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn keys(rt: &Runtime<Viewer>, prefix: &str) -> usize {
    rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with(prefix))).count()
}

fn centre(rt: &Runtime<Viewer>, i: usize) -> [f32; 2] {
    let r = rt.state.state.effective_node_rect(&GraphNodeId::from(rt.state.rdo.objects[i].id.as_str())).expect("shown");
    rt.state.state.world_to_screen([r[0] + r[2] / 2.0, r[1] + r[3] / 2.0])
}

fn tick(rt: &mut Runtime<Viewer>) {
    rt.frame(1.0 / 60.0);
}

/// Every relationship stays its own edge, and each of several between two objects can be hit.
#[test]
fn relationships_between_the_same_objects_stay_apart() {
    let rt = open(100, |_| ());
    let v = &rt.state;
    assert_eq!(v.state.edges().len(), v.rdo.relationships.len());
    let mut pairs = std::collections::BTreeMap::<_, Vec<_>>::new();
    for r in &v.rdo.relationships {
        pairs.entry((r.from.min(r.to), r.from.max(r.to))).or_default().push(r);
    }
    let three = pairs.values().find(|p| p.len() == 3).expect("three relationships");
    let mids: Vec<_> = three.iter().map(|r| v.state.resolve_edge_midpoint(v.state.edge(&r.id.as_str().into()).expect("edge")).expect("midpoint")).collect();
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        assert!((mids[a][0] - mids[b][0]).hypot(mids[a][1] - mids[b][1]) > 5.0, "{mids:?}");
    }
    // Zoomed on their neighbourhood, each is hit at its own middle.
    let mut rt = open(100, |v| v.show_neighbourhood(three_from(v)));
    tick(&mut rt);
    let v = &rt.state;
    for e in v.state.edges() {
        let m = v.state.resolve_edge_midpoint(e).expect("midpoint");
        assert_eq!(v.state.hit_test_edge(m).as_ref(), Some(&e.id));
    }
}

fn three_from(v: &Viewer) -> usize {
    v.rdo.relationships.iter().find(|r| r.id.ends_with("-2")).expect("a third relationship").from
}

/// Shift+drag from on top of a node zooms past 100 % and selects nothing (#13592); a plain drag on
/// a node pans (#13598); nothing in read-only mode moves or deletes; no port is on screen (#13597).
#[test]
fn read_only_pans_and_box_zooms_over_nodes() {
    let mut rt = open(100, |_| ());
    assert_eq!(keys(&rt, "rdo:port:"), 0);
    let (nodes, edges) = (rt.state.state.nodes().to_vec(), rt.state.state.edges().len());
    let at = centre(&rt, 0);
    let before = rt.state.state.world_to_screen([0.0, 0.0]);
    rt.pointer_down(at[0], at[1]);
    tick(&mut rt);
    rt.pointer_move(at[0] + 60.0, at[1] + 30.0);
    tick(&mut rt);
    rt.pointer_up(at[0] + 60.0, at[1] + 30.0);
    tick(&mut rt);
    let after = rt.state.state.world_to_screen([0.0, 0.0]);
    assert!((after[0] - before[0] - 60.0).abs() < 1.0 && (after[1] - before[1] - 30.0).abs() < 1.0, "{before:?} {after:?}");
    let at = centre(&rt, 0);
    rt.physical_input(PhysicalInput::Modifiers(Mods { shift: true, ..Mods::default() }));
    rt.pointer_down(at[0], at[1]);
    tick(&mut rt);
    rt.pointer_move(at[0] + 90.0, at[1] + 60.0);
    tick(&mut rt);
    rt.pointer_up(at[0] + 90.0, at[1] + 60.0);
    tick(&mut rt);
    assert!(rt.state.state.scale() > 1.0, "{}", rt.state.state.scale());
    assert!(rt.state.state.selected_nodes().is_empty());
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    rt.state.state.select_all();
    rt.key(KeyEvent { key: Key::Delete, mods: Mods::default() });
    tick(&mut rt);
    assert_eq!((rt.state.state.nodes(), rt.state.state.edges().len()), (nodes.as_slice(), edges));
}

/// Double-click opens the neighbourhood; arrows then move between its objects.
#[test]
fn double_click_opens_a_neighbourhood_and_arrows_walk_it() {
    let mut rt = open(100, |_| ());
    let at = centre(&rt, 3);
    for _ in 0..2 {
        rt.pointer_down(at[0], at[1]);
        rt.pointer_up(at[0], at[1]);
        tick(&mut rt);
    }
    assert_eq!(rt.state.focus, Some(3));
    rt.state.state.measure_viewport([SIZE.0, SIZE.1], 32.0, 0.05, 8.0);
    rt.state.state.fit_graph(&mut Tx::default());
    rt.invalidate();
    tick(&mut rt);
    let at = centre(&rt, 3);
    rt.pointer_down(at[0], at[1]);
    rt.pointer_up(at[0], at[1]);
    tick(&mut rt);
    let first = rt.state.selected.clone();
    rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    tick(&mut rt);
    if rt.state.selected == first {
        rt.key(KeyEvent { key: Key::Left, mods: Mods::default() });
        tick(&mut rt);
    }
    assert_ne!(rt.state.selected, first, "an arrow key moved the selection");
}

/// Objects off screen are not elements, so Tab and a screen reader's tree do not hold them.
#[test]
fn off_screen_objects_leave_the_tree() {
    let rt = open(1000, |v| v.state.zoom_to_rect([-200.0, -130.0, 400.0, 260.0], &mut Tx::default()));
    let shown = keys(&rt, "rdo:node:");
    assert!(shown > 0 && shown < 300, "{shown} of 1000");
}

/// Search is this viewer's own code; selecting and revealing are NodeGraph's.
#[test]
fn find_selects_and_reveals_a_non_latin_name() {
    let mut rt = open(100, |v| v.state.zoom_to_rect([-60.0, -40.0, 120.0, 80.0], &mut Tx::default()));
    let i = rt.state.find("東京", &mut Tx::default()).expect("found");
    rt.invalidate();
    tick(&mut rt);
    assert_eq!(i, 2);
    let c = centre(&rt, i);
    assert!((0.0..=SIZE.0).contains(&c[0]) && (0.0..=SIZE.1).contains(&c[1]), "{c:?}");
}
