//! MatrixView (#78) offline: `cargo run --example matrix`. Three configurations of the one
//! widget: a security matrix (named levels), a heatmap (numbers) and a dependency structure
//! matrix (one set against itself, with the diagonal, marks against the order and a cycle).
//! `--svg OUT.svg` writes the dependency matrix, a cell in its cycle selected, and exits.
//! Scenes for `--snap`: `security`, `heatmap`, `dependencies`, `transposed` (the heatmap), each
//! with a cell selected, and each with `-light` in Enterprise Light.
//!
//! `--bench pan-N` or `--bench step-N` times frames in a real window on a generated N×N
//! dependency matrix (EVIDENCE.md, MatrixView): `pan` pans to and fro at 100 % zoom, `step`
//! moves the selected cell every frame, so the figure is laid out again each frame.

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::bench;
use dionysus_ui_rune::matrix_view::{self, HasMatrixView, MatrixView};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::matrix::{Entry, MatrixData, Scale, Value, dependencies, heatmap, security};
use rune::{AppSpec, Cx, El, KeyEvent, Tx, col, row};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (860.0, 560.0);

#[derive(Clone, Copy, PartialEq)]
enum Bench {
    Pan(f32),
    Step,
}

struct Page {
    example: usize,
    bench: Option<Bench>,
    matrix: MatrixView,
    look: Look,
}

type Example = (&'static str, fn() -> MatrixData);

const EXAMPLES: [Example; 3] = [("Security", security), ("Heatmap", heatmap), ("Dependencies", dependencies)];

impl HasArchitectureView for Page {
    fn arch(&self) -> &ArchitectureView {
        &self.matrix.arch
    }

    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.matrix.arch
    }

    fn selection_changed(&mut self) {
        self.matrix.refresh();
    }

    fn canvas_key(&mut self, ev: &KeyEvent) -> bool {
        self.matrix.key(ev)
    }
}

impl HasMatrixView for Page {
    fn matrix_mut(&mut self) -> &mut MatrixView {
        &mut self.matrix
    }
}

fn page(example: usize) -> Page {
    Page { example, bench: None, matrix: MatrixView::new(EXAMPLES[example].1(), SIZE).expect("the examples are well formed"), look: Look::default() }
}

/// An `n`×`n` dependency matrix: each component uses the three listed before it, and every
/// tenth closes a cycle of five back to the first of its group. Deterministic.
fn generated(n: usize) -> MatrixData {
    let mut cells = Vec::new();
    for i in 0..n {
        for d in 1..=3 {
            if i >= d {
                cells.push(Entry { row: i, col: i - d, value: Value::Present, evidence: format!("uses-{i}-{}", i - d) });
            }
        }
        if i % 10 == 4 && i >= 4 {
            cells.push(Entry { row: i - 4, col: i, value: Value::Present, evidence: format!("uses-{}-{i}", i - 4) });
        }
    }
    MatrixData {
        title: format!("Generated dependencies · {n} components"),
        caption: "A row depends on a column; providers listed first.".into(),
        rows: (0..n).map(|i| format!("Component {:03}", i + 1)).collect(),
        columns: None,
        relationship: "depends on".into(),
        scale: Scale::Presence,
        cells,
    }
}

fn init() -> Page {
    let args = rune::extra_args();
    let Some(spec) = args.iter().position(|a| a == "--bench").and_then(|i| args.get(i + 1)) else { return page(0) };
    let (kind, n) = spec.split_once('-').unwrap_or_else(|| panic!("--bench pan-N or step-N, not {spec}"));
    let n: usize = n.parse().unwrap_or_else(|_| panic!("--bench {spec}: N is not a number"));
    let mut p = page(2);
    p.matrix = MatrixView::new(generated(n), SIZE).expect("the generated matrix is well formed");
    p.bench = Some(if kind == "step" { Bench::Step } else { Bench::Pan(1.0) });
    p.matrix.select(Some((0, 0)));
    // At 100 %, so a large matrix has room to pan and its text is drawn at full size.
    let z = p.matrix.arch.view.zoom;
    p.matrix.arch.zoom(1.0 / z);
    p
}

/// `--bench`: pans to and fro or steps the selection every frame, and wakes at once, so the
/// window draws back to back.
fn poll(p: &mut Page, now: f64, tx: &mut Tx) -> bool {
    let Some(b) = p.bench else { return false };
    if bench::drawn() >= bench::FRAMES {
        tx.close_window();
        return false;
    }
    match b {
        Bench::Pan(dir) => {
            let before = p.matrix.arch.view.pan;
            p.matrix.arch.pan(dir * 12.0, dir * 4.0);
            if p.matrix.arch.view.pan == before {
                p.bench = Some(Bench::Pan(-dir));
            }
        }
        Bench::Step => {
            let n = p.matrix.data.rows.len();
            let (r, c) = p.matrix.selected_cell().unwrap_or((0, 0));
            p.matrix.select(Some(if c + 1 < n { (r, c + 1) } else { ((r + 1) % n, 0) }));
        }
    }
    tx.wake_at(now);
    true
}

fn show(p: &mut Page, example: usize, cell: (usize, usize)) {
    let look = p.look;
    *p = page(example);
    p.look = look;
    p.matrix.select(Some(cell));
}

fn light(p: &mut Page) {
    p.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
}

fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let mut look = p.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let picker = row().gap(k.s(8.0)).role("group").label("Example").children(EXAMPLES.iter().enumerate().map(|(i, (name, _))| {
        Button::new(*name)
            .variant(if i == p.example { ButtonVariant::Contrast } else { ButtonVariant::Outline })
            .on_press(move |s: &mut Page| show(s, i, (0, 0)))
            .build(k)
            .press_on_return()
            .label(format!("{name} example{}", if i == p.example { ", shown" } else { "" }))
    }));
    let content = col().w_full().h_full().fill(k.c.page).padding(k.s(20.0)).gap(k.s(12.0)).child(picker).child(matrix_view::view::<Page>(&p.matrix, k));
    rune_kit::root(content, Vec::new())
}

fn main() {
    let args = rune::extra_args();
    if let Some(i) = args.iter().position(|a| a == "--svg") {
        let out = args.get(i + 1).expect("--svg needs a file");
        let mut p = init();
        show(&mut p, 2, (3, 4));
        std::fs::write(out, p.matrix.arch.svg()).unwrap_or_else(|e| panic!("cannot write {out}: {e}"));
        return;
    }
    let spec = AppSpec {
        scenes: &[
            ("security", |p| show(p, 0, (1, 1))),
            ("heatmap", |p| show(p, 1, (0, 4))),
            ("dependencies", |p| show(p, 2, (3, 4))),
            ("transposed", |p| {
                show(p, 1, (0, 4));
                p.matrix.transpose();
            }),
            ("security-light", |p| {
                light(p);
                show(p, 0, (1, 1));
            }),
            ("heatmap-light", |p| {
                light(p);
                show(p, 1, (0, 4));
            }),
            ("dependencies-light", |p| {
                light(p);
                show(p, 2, (3, 4));
            }),
            ("transposed-light", |p| {
                light(p);
                show(p, 1, (0, 4));
                p.matrix.transpose();
            }),
        ],
        poll: Some(poll),
        ..AppSpec::new("MatrixView", (1280.0, 860.0), init, view)
    };
    rune::App::new(spec).on_frame_encoded(bench::record).run();
}
