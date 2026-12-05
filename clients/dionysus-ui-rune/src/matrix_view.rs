//! DigitalRust #78 on Rune: MatrixView. It draws a [`MatrixData`] on the architecture canvas
//! ([`crate::architecture_view`]: zoom, pan, list alternative, legend, SVG export) with a
//! *Transpose* button and a side panel reading the selected cell in words with its evidence.
//! With a cell selected, the arrow keys move the selection cell by cell (without one they pan);
//! the selected cell's row and column headers are drawn in the accent. Read-only: the host owns
//! the values.
//!
//! A host holds a [`MatrixView`], gives the canvas through [`HasArchitectureView`], calls
//! [`MatrixView::refresh`] from [`HasArchitectureView::selection_changed`] and
//! [`MatrixView::key`] from [`HasArchitectureView::canvas_key`], and gives the view through
//! [`HasMatrixView`].

use crate::architecture_view::{self, ArchitectureView, HasArchitectureView};
use crate::render::{Skin, heading};
use dionysus_visualization::matrix::{MatrixData, cell_at, figure};
use rune::{El, Key, KeyEvent, col, row, text};
use rune_kit::{Button, ButtonVariant};

const PANEL_W: f32 = 300.0;

/// The matrix view's state: the host's matrix, whether it is transposed, and the canvas drawing
/// it, whose selection is the view's.
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixView {
    pub data: MatrixData,
    pub transposed: bool,
    pub arch: ArchitectureView,
}

/// A host state that holds a matrix view.
pub trait HasMatrixView: HasArchitectureView {
    fn matrix_mut(&mut self) -> &mut MatrixView;
}

impl MatrixView {
    /// `data` drawn on a canvas `size` points large, nothing selected; refused as
    /// [`figure`] refuses.
    pub fn new(data: MatrixData, size: (f32, f32)) -> Result<MatrixView, String> {
        let mut arch = ArchitectureView::new(figure(&data, false, None)?, size);
        arch.export_name = "matrix".into();
        Ok(MatrixView { data, transposed: false, arch })
    }

    /// The selected cell, in the host's order.
    pub fn selected_cell(&self) -> Option<(usize, usize)> {
        self.arch.selected.as_deref().and_then(cell_at)
    }

    /// Draws the matrix again for the canvas's selection.
    pub fn refresh(&mut self) {
        let f = figure(&self.data, self.transposed, self.selected_cell());
        self.arch.figure = f.expect("checked when the view was made");
    }

    /// Selects a cell (host order) and draws the matrix again.
    pub fn select(&mut self, at: Option<(usize, usize)>) {
        self.arch.select(at.map(|(r, c)| format!("cell-{r}-{c}")));
        self.refresh();
    }

    /// Swaps rows and columns on screen without asking the host again; the selection stays.
    pub fn transpose(&mut self) {
        self.transposed ^= true;
        self.refresh();
        self.arch.fit();
    }

    /// With a cell selected, the arrows move to the next cell on screen and Home goes to the
    /// row's first; `true` when the key was used.
    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        let Some(at) = self.selected_cell() else { return false };
        let d = match ev.key {
            Key::Left => (0, -1),
            Key::Right => (0, 1),
            Key::Up => (-1, 0),
            Key::Down => (1, 0),
            Key::Home => (0, -(self.data.rows.len().max(self.data.columns().len()) as i32)),
            _ => return false,
        };
        self.select(Some(self.data.step(at, self.transposed, d)));
        true
    }
}

/// The view: title and caption, the transpose button and the canvas's toolbar, the canvas and
/// the side panel.
pub fn view<S: HasMatrixView>(m: &MatrixView, k: &Skin) -> El {
    let header = col()
        .gap(k.s(4.0))
        .child(heading(m.data.title.clone(), k))
        .child(text(m.data.caption.clone()).font(k.ty.body).color(k.c.text_weak).wrap());
    let transpose = Button::new(if m.transposed { "Transpose back" } else { "Transpose" })
        .variant(ButtonVariant::Outline)
        .on_press(|s: &mut S| s.matrix_mut().transpose())
        .build(k)
        .press_on_return()
        .key("matrix-transpose");
    col()
        .key("matrix")
        .gap(k.s(12.0))
        .child(header)
        .child(row().gap(k.s(8.0)).align_y(rune::Align::Start).child(transpose).child(architecture_view::toolbar::<S>(&m.arch, k)))
        .child(row().gap(k.s(16.0)).align_y(rune::Align::Start).child(canvas::<S>(m, k)).child(panel(m, k)))
}

/// The matrix's canvas alone (with its legend), for a host with its own tools.
pub fn canvas<S: HasMatrixView>(m: &MatrixView, k: &Skin) -> El {
    let d = &m.data;
    let (rows, cols) = (d.rows.len(), d.columns().len());
    let label = format!(
        "Matrix: {}, {rows} rows by {cols} columns{}. Select a cell, then the arrow keys move cell by cell.",
        d.title,
        if m.transposed { ", transposed" } else { "" }
    );
    architecture_view::main::<S>(&m.arch, k, label)
}

/// The selected cell in words: row, relationship, column, value, the order note and the
/// evidence; or how to select one.
pub fn panel(m: &MatrixView, k: &Skin) -> El {
    let w = PANEL_W - 32.0;
    let say = |t: String| text(t).font(k.ty.body).color(k.c.text_strong).wrap().w(w);
    let weak = |t: String| text(t).font(k.ty.small).color(k.c.text_weak).wrap().w(w);
    let mut body = vec![text("Selected cell").font(k.ty.body_medium).color(k.c.text_strong).role("heading")];
    match m.selected_cell().and_then(|(r, c)| m.data.reading(r, c)) {
        Some(r) => {
            body.push(say(format!("{} {} {}", r.row, r.relationship, r.col)).key("matrix-reading"));
            body.push(say(r.value).key("matrix-value"));
            if !r.note.is_empty() {
                body.push(text(r.note).font(k.ty.small).color(k.c.warning.fg).wrap().w(w));
            }
            body.push(weak(if r.evidence.is_empty() { "No evidence given".into() } else { format!("Evidence: {}", r.evidence) }));
        }
        None => body.push(weak("Select a cell to read it here. The arrow keys then move cell by cell; Escape clears.".into())),
    }
    col()
        .key("matrix-panel")
        .w(PANEL_W)
        .padding(k.s(16.0))
        .gap(k.s(8.0))
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .role("group")
        .label("Selected cell")
        .children(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_visualization::matrix::{dependencies, heatmap};
    use rune::Mods;

    fn press(m: &mut MatrixView, key: Key) -> bool {
        m.key(&KeyEvent { key, mods: Mods::default() })
    }

    #[test]
    fn arrows_move_cell_by_cell_only_with_a_cell_selected() {
        let mut m = MatrixView::new(heatmap(), (900.0, 500.0)).unwrap();
        assert!(!press(&mut m, Key::Right), "without a selection the canvas pans");
        m.select(Some((0, 0)));
        assert!(press(&mut m, Key::Right) && press(&mut m, Key::Down));
        assert_eq!(m.selected_cell(), Some((1, 1)));
        assert!(m.arch.figure.block("row-1").unwrap().accent && m.arch.figure.block("column-1").unwrap().accent);
        // Transposed, Down on screen walks along the host's row.
        m.transpose();
        assert_eq!(m.selected_cell(), Some((1, 1)), "the selection survives");
        press(&mut m, Key::Down);
        assert_eq!(m.selected_cell(), Some((1, 2)));
        press(&mut m, Key::Home);
        assert_eq!(m.selected_cell(), Some((0, 2)), "Home goes to the first cell of the row on screen");
    }

    #[test]
    fn the_panel_reads_a_dependency_against_the_order() {
        let mut m = MatrixView::new(dependencies(), (900.0, 600.0)).unwrap();
        m.select(Some((3, 4)));
        let r = m.data.reading(3, 4).unwrap();
        assert_eq!(format!("{} {} {}", r.row, r.relationship, r.col), "Orders depends on Billing");
        assert!(r.note.contains("one cycle") && r.evidence == "uses-3-4");
        assert!(m.arch.svg().contains("Cycle of 3 elements"), "the export names the cycle");
    }
}
