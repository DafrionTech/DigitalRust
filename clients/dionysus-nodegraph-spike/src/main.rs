//! `cargo run -- --scene NAME --snap out.png`: `overview`, `overview-100`, `zoomed`, `focus`.
#![forbid(unsafe_code)]
use dionysus_nodegraph_spike::{Viewer, view};
use rune::{AppSpec, Tx};

const SIZE: [f32; 2] = [1200.0, 800.0];
type Scene = fn(&mut Viewer);
const SCENES: &[(&str, Scene)] = &[
    ("overview", |v| fit(v)),
    ("overview-100", |v| {
        *v = Viewer::new(100, SIZE);
        fit(v);
    }),
    ("zoomed", |v| {
        *v = Viewer::new(100, SIZE);
        let _ = v.find("東京", &mut Tx::default());
        v.state.measure_viewport(SIZE, 0.0, 0.05, 8.0);
        v.state.zoom_to_rect([-200.0, -130.0, 400.0, 260.0], &mut Tx::default());
    }),
    ("focus", |v| {
        *v = Viewer::new(100, SIZE);
        v.show_neighbourhood(busiest(v));
        fit(v);
    }),
];

/// The object with the most relationships among the first six, whose names are not all Latin.
fn busiest(v: &Viewer) -> usize {
    (0..v.rdo.objects.len()).max_by_key(|&i| v.rdo.relationships.iter().filter(|r| r.from == i || r.to == i).map(|r| 1 + usize::from(r.from < 6 || r.to < 6)).sum::<usize>()).unwrap_or(0)
}

fn fit(v: &mut Viewer) {
    v.state.measure_viewport(SIZE, 32.0, 0.05, 8.0);
    v.state.fit_graph(&mut Tx::default());
}

fn init() -> Viewer {
    let mut v = Viewer::new(1000, SIZE);
    fit(&mut v);
    v
}

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("NodeGraph as an RDO viewer", (SIZE[0], SIZE[1]), init, view) };
    rune::App::new(spec).run();
}
