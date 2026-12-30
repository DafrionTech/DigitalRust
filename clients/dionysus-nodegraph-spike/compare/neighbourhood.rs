//! Evaluation only: one object's neighbourhood drawn by Dionysus's existing graph renderer, on the
//! same data as dionysus-nodegraph-spike's `focus` scene.
#[path = "MODEL"]
mod model;
use dionysus_theme::Look;
use dionysus_ui_rune::graph_view::{GraphEditor, GraphView, Hooks, drawing};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::{Edge, EdgeKind, EndLabel, Graph, Item, Viewport, pt};
use rune::{AppSpec, Cx, El, Env, Runtime, Tx, col};
const SIZE: (f32, f32) = (1200.0, 800.0);
struct S { ed: GraphEditor, look: Look, sel: std::collections::BTreeSet<Item> }
fn init() -> S {
    let rdo = model::generate(100, 12);
    let n = rdo.objects.len();
    let of = (0..n).max_by_key(|&i| rdo.relationships.iter().filter(|r| r.from == i || r.to == i).map(|r| 1 + usize::from(r.from < 6 || r.to < 6)).sum::<usize>()).unwrap_or(0);
    let rel: Vec<_> = rdo.relationships.iter().filter(|r| r.from == of || r.to == of).collect();
    let mut near: Vec<usize> = rel.iter().map(|r| if r.from == of { r.to } else { r.from }).collect();
    near.sort_unstable();
    near.dedup();
    let mut ids = vec![of];
    ids.extend(&near);
    let at = |i: usize| ids.iter().position(|&x| x == i).unwrap_or(0);
    let end = |role: Option<&str>, to: bool| EndLabel { role: role.unwrap_or("").into(), multiplicity: String::new(), navigable: to };
    let nodes = ids.iter().map(|&i| { let mut n = rdo.graph.nodes[i].clone(); n.name = rdo.objects[i].name.clone(); n.note = rdo.objects[i].twin.clone(); n.size = (168.0, 46.0); n }).collect();
    let edges = rel.iter().map(|r| Edge { id: r.id.clone(), from: at(r.from), to: at(r.to), kind: EdgeKind::Association, name: r.kind.into(), ends: Some((end(r.roles.map(|x| x.0), false), end(r.roles.map(|x| x.1), true))), properties: Vec::new() }).collect();
    let mut ed = GraphEditor::new(Graph { nodes, edges }, SIZE);
    for (k, &i) in ids.iter().enumerate() {
        let a = (k as f32 - 1.0) * std::f32::consts::TAU / near.len() as f32 - 0.6;
        let p = if k == 0 { pt(0.0, 0.0) } else { pt(410.0 * a.cos(), 290.0 * a.sin()) };
        ed.moves.0.insert(rdo.objects[i].id.clone(), pt(p.x - 84.0, p.y - 23.0));
    }
    ed.relayout();
    ed.view = Viewport::fit(SIZE, &ed.layout.bounds);
    S { ed, look: Look::default(), sel: [Item::Node(0)].into() }
}
fn view(s: &S, _: &mut Cx<S>) -> El {
    let k = &Skin::new(s.look);
    let gv = GraphView { graph: &s.ed.shown.graph, layout: &s.ed.layout, labels: &s.ed.labels, view: s.ed.view, selected: &s.sel };
    let hooks = Hooks { press: |s: &mut S, i, _: &mut Tx| s.sel = [i].into(), focus: |_: &mut S, _| (), drag_node: None, open: None };
    col().size(SIZE.0, SIZE.1).child(drawing(&gv, k, "neighbourhood".into(), hooks))
}
fn main() {
    if std::env::args().any(|a| a == "--check") {
        let mut rt = Runtime::new(init(), view, SIZE, ENV);
        rt.frame(0.0);
        for e in rt.elements().iter().filter(|e| e.role == "button") { println!("{}", e.label.clone().unwrap_or_default()); }
        println!("labels: {:?}", rt.state.ed.labels.iter().map(|l| l.text.clone()).collect::<Vec<_>>());
        return;
    }
    rune::App::new(AppSpec::new("Neighbourhood", SIZE, init, view)).run();
}
