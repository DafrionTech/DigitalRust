//! MatrixView (#78) offline: `cargo run --example matrix`. Three configurations of the one
//! widget: a security matrix (named levels), a heatmap (numbers) and a dependency structure
//! matrix (one set against itself, with the diagonal, marks against the order and a cycle).
//! `--svg OUT.svg` writes the dependency matrix, a cell in its cycle selected, and exits.
//! Scenes for `--snap`: `security`, `heatmap`, `dependencies`, `transposed` (the heatmap), each
//! with a cell selected, and each with `-light` in Enterprise Light.

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::matrix_view::{self, HasMatrixView, MatrixView};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::matrix::{MatrixData, dependencies, heatmap, security};
use rune::{AppSpec, Cx, El, KeyEvent, col, row};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (860.0, 560.0);

struct Page {
    example: usize,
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
    Page { example, matrix: MatrixView::new(EXAMPLES[example].1(), SIZE).expect("the examples are well formed"), look: Look::default() }
}

fn init() -> Page {
    page(0)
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
        ..AppSpec::new("MatrixView", (1280.0, 860.0), init, view)
    };
    rune::App::new(spec).run();
}
