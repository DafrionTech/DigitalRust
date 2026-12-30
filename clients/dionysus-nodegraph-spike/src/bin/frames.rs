//! CPU time to build, lay out and paint one frame, without a GPU or a window: what a drag costs
//! while it pans, a selection, and a full rebuild. `cargo run --release --bin frames`.
#![forbid(unsafe_code)]
use std::time::Instant;

use dionysus_nodegraph_spike::{Viewer, view};
use rune::{Env, Runtime, Tx};

const SIZE: (f32, f32) = (1200.0, 800.0);

fn ms(mut v: Vec<f64>) -> String {
    v.sort_by(f64::total_cmp);
    format!("{:7.2} / {:7.2}", v[v.len() / 2], v[(v.len() - 1) * 95 / 100])
}

fn main() {
    // `plain`: Rune's own straight lines, no arrows or dashes. A number: only that many objects.
    let plain = std::env::args().any(|a| a == "plain");
    let only: Option<usize> = std::env::args().find_map(|a| a.parse().ok());
    println!("objects  relationships  drawn  elements  | load / first ms | pan p50 / p95 ms    | select p50 / p95 ms");
    for n in only.map_or(vec![100, 300, 1000, 2000], |n| vec![n]) {
        for whole in [true, false] {
            let start = Instant::now();
            let mut v = Viewer::new(n, [SIZE.0, SIZE.1]);
            let made = start.elapsed().as_secs_f64() * 1000.0;
            if plain {
                v.plain = true;
                v.show_overview();
            }
            v.state.measure_viewport([SIZE.0, SIZE.1], 32.0, 0.02, 8.0);
            if whole { v.state.fit_graph(&mut Tx::default()) } else { v.state.zoom_to_rect([-400.0, -260.0, 800.0, 520.0], &mut Tx::default()) }
            let edges = v.state.edges().len();
            let mut rt = Runtime::new(v, view, SIZE, Env::new(true, 1.0));
            rt.frame(0.0);
            let first = start.elapsed().as_secs_f64() * 1000.0 - made;
            let drawn = rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("rdo:node:"))).count();
            let all = rt.elements().len();
            // Drag the empty corner to and fro, one move per frame.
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
            let ids: Vec<_> = rt.state.state.nodes().iter().take(30).map(|n| n.id.clone()).collect();
            let mut select = Vec::new();
            for id in ids {
                let t = Instant::now();
                rt.state.state.select_node(&id, false);
                rt.invalidate();
                rt.frame(1.0 / 60.0);
                select.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{n:7}  {edges:13}  {drawn:5}  {all:8}  | {made:8.1} / {first:5.1} | {} | {}", ms(pan), ms(select));
        }
    }
}
