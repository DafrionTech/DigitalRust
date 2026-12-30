//! Evaluation only: the same measurement as dionysus-nodegraph-spike's `frames`, for GalaxyView.
use std::time::Instant;
use dionysus_theme::Look;
use dionysus_ui_rune::galaxy_view::{GalaxyView, Hooks, drawing};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::galaxy::{Frame, Galaxy};
use dionysus_visualization::{Graph, Rect, Viewport, fixtures, pt};
use rune::{Cx, Drag, El, Env, Phase, Runtime, Tx, col};
const SIZE: (f32, f32) = (1200.0, 800.0);
struct S { g: Graph, f: Frame, v: Viewport, sel: Option<usize>, grab: dionysus_visualization::Point, look: Look }
fn view(s: &S, _: &mut Cx<S>) -> El {
    let k = &Skin::new(s.look);
    let gv = GalaxyView { graph: &s.g, frame: &s.f, view: s.v, selected: s.sel, found: &[] };
    let hooks = Hooks { star: |s: &mut S, i, _| s.sel = Some(i), cluster: |_: &mut S, _, _| (), focus: |_: &mut S, _| () };
    col().size(SIZE.0, SIZE.1).child(drawing(&gv, k, "g".into(), hooks).on_drag(|s: &mut S, g: &mut Drag, _: &mut Tx| match g.phase {
        Phase::Down => s.grab = s.v.pan,
        Phase::Move => s.v.pan = pt(s.grab.x + g.dx, s.grab.y + g.dy),
        Phase::Up => {}
    }))
}
fn ms(mut v: Vec<f64>) -> String { v.sort_by(f64::total_cmp); format!("{:7.2} / {:7.2}", v[v.len() / 2], v[(v.len() - 1) * 95 / 100]) }
fn main() {
    println!("objects  links  stars  elements  | load+first ms | pan p50 / p95 ms    | select p50 / p95 ms");
    for n in [100, 1000, 2000, 5000] {
        for whole in [true, false] {
            let start = Instant::now();
            let (g, c) = fixtures::clustered(n, 12, 7);
            let mut x = Galaxy::default();
            x.update(&g, &c);
            let mut f = x.frame(&g, None, 1.0);
            let b = if whole { f.bounds } else { Rect { x: -250.0, y: -162.5, w: 500.0, h: 325.0 } };
            let mut v = Viewport::fit(SIZE, &b);
            if !whole { v.zoom = 2.4; v.pan = pt(600.0, 400.0); }
            f = x.frame(&g, None, v.zoom);
            let links = f.links.len();
            let mut rt = Runtime::new(S { g, f, v, sel: None, grab: pt(0.0, 0.0), look: Look::default() }, view, SIZE, ENV);
            rt.frame(0.0);
            let load = start.elapsed().as_secs_f64() * 1000.0;
            let (stars, all) = (rt.state.f.stars.len(), rt.elements().len());
            rt.pointer_down(3.0, 3.0);
            let mut pan = Vec::new();
            for i in 0..60 {
                let d = if i % 20 < 10 { i % 20 } else { 20 - i % 20 } as f32 * 6.0;
                let t = Instant::now();
                rt.pointer_move(3.0 + d, 3.0 + d / 2.0);
                rt.frame(1.0 / 60.0);
                pan.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            rt.pointer_up(3.0, 3.0);
            rt.frame(1.0 / 60.0);
            let mut select = Vec::new();
            for i in 0..30 {
                let t = Instant::now();
                rt.state.sel = Some(i);
                rt.invalidate();
                rt.frame(1.0 / 60.0);
                select.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{n:7}  {links:5}  {stars:5}  {all:8}  | {load:13.1} | {} | {}", ms(pan), ms(select));
        }
    }
}
