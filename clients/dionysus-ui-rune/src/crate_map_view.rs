//! DigitalRust #177 on Rune: the crate map view. It draws a [`CrateMap`] on the architecture
//! canvas ([`crate::architecture_view`]: zoom, pan, keyboard, list alternative, SVG export) with
//! the header totals over it and a side panel beside it: the selected crate's purpose, what it
//! uses and what uses it. Selecting a crate on the canvas, in its list or in the panel draws the
//! map again with its neighbours in two tones.
//!
//! A host holds a [`CrateMapView`], gives the canvas through [`HasArchitectureView`], and calls
//! [`CrateMapView::refresh`] from [`HasArchitectureView::selection_changed`].

use crate::architecture_view::{self, ArchitectureView, HasArchitectureView, reach_colour};
use crate::render::{Skin, heading};
use dionysus_visualization::architecture::Reach;
use dionysus_visualization::crate_map::{CrateMap, figure};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const PANEL_W: f32 = 320.0;

/// The crate map's state: the map and the canvas drawing it, whose selection is the view's.
#[derive(Clone, Debug, PartialEq)]
pub struct CrateMapView {
    pub map: CrateMap,
    pub arch: ArchitectureView,
}

impl CrateMapView {
    /// `map` drawn on a canvas `size` points large, nothing selected.
    pub fn new(map: CrateMap, size: (f32, f32)) -> CrateMapView {
        let mut arch = ArchitectureView::new(figure(&map, None), size);
        arch.export_name = "crate-map".into();
        CrateMapView { map, arch }
    }

    /// Draws the map again for the canvas's selection.
    pub fn refresh(&mut self) {
        self.arch.figure = figure(&self.map, self.arch.selected.as_deref());
    }

    /// Selects a crate (`None`: nothing) and draws the map again.
    pub fn select(&mut self, id: Option<String>) {
        self.arch.select(id);
        self.refresh();
    }

    /// The header line: crates, internal dependencies, binaries.
    pub fn totals_line(&self) -> String {
        let t = self.map.totals();
        format!(
            "{} crates · {} internal dependencies · {} binaries",
            t.crates, t.dependencies, t.binaries
        )
    }
}

/// The view: the title and totals, the canvas's toolbar, the canvas and the side panel.
pub fn view<S: HasArchitectureView>(m: &CrateMapView, k: &Skin) -> El {
    let f = &m.arch.figure;
    let label = format!(
        "Crate map of {}: {}, {} elements",
        m.map.workspace,
        m.totals_line(),
        f.blocks.len()
    );
    let header = row()
        .gap(k.s(16.0))
        .center_y()
        .child(heading(f.title.clone(), k))
        .child(
            text(m.totals_line())
                .font(k.ty.body)
                .color(k.c.text_weak)
                .key("crate-map-totals"),
        );
    col()
        .key("crate-map")
        .gap(k.s(12.0))
        .child(header)
        .child(architecture_view::toolbar::<S>(&m.arch, k))
        .child(
            row()
                .gap(k.s(16.0))
                .align_y(rune::Align::Start)
                .child(architecture_view::main::<S>(&m.arch, k, label))
                .child(panel::<S>(m, k)),
        )
}

/// The side panel: the selected crate's purpose and both lists, or how to select one.
fn panel<S: HasArchitectureView>(m: &CrateMapView, k: &Skin) -> El {
    let say = |t: String| {
        text(t)
            .font(k.ty.body)
            .color(k.c.text_strong)
            .wrap()
            .w(PANEL_W - 32.0)
    };
    let body: Vec<El> = match m.arch.selected.as_deref().and_then(|id| m.map.krate(id)) {
        None => vec![say(
            "Select a crate to see its purpose, what it uses and what uses it.".into(),
        )],
        Some(c) => {
            let (uses, used_by) = m.map.crate_neighbours(&c.name);
            let entries = |v: Vec<&dionysus_visualization::crate_map::Crate>| {
                v.into_iter()
                    .map(|d| (d.name.clone(), format!("{} ({})", d.logical, d.name)))
                    .collect()
            };
            let mut v = vec![
                text(c.logical.clone())
                    .font(k.ty.body_medium)
                    .color(k.c.text_strong)
                    .role("heading"),
                text(c.name.clone()).font(k.ty.small).color(k.c.text_weak),
                say(c.purpose.clone()),
            ];
            if !c.binaries.is_empty() {
                v.push(say(format!("Binaries: {}", c.binaries.join(", "))));
            }
            v.push(list::<S>("Uses", Reach::Uses, entries(uses), k));
            v.push(list::<S>("Used by", Reach::UsedBy, entries(used_by), k));
            v
        }
    };
    col()
        .key("crate-map-panel")
        .w(PANEL_W)
        .padding(k.s(16.0))
        .gap(k.s(8.0))
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .role("group")
        .label("Selection")
        .children(body)
}

/// A titled list in a [`Reach`] tone: each entry `(id, words)` a button that selects it.
pub(crate) fn list<S: HasArchitectureView>(
    title: &str,
    tone: Reach,
    entries: Vec<(String, String)>,
    k: &Skin,
) -> El {
    let mark = row()
        .size(12.0, 12.0)
        .radius(2.0)
        .fill(k.c.layer_02)
        .border(2.0, reach_colour(k, tone))
        .a11y_hidden();
    let head = row().gap(k.s(6.0)).center_y().child(mark).child(
        text(format!("{title} ({})", entries.len()))
            .font(k.ty.body_medium)
            .color(k.c.text_strong)
            .role("heading"),
    );
    let items: Vec<El> = if entries.is_empty() {
        vec![text("None").font(k.ty.small).color(k.c.text_weak)]
    } else {
        entries
            .into_iter()
            .map(|(id, words)| {
                // In a row, so the button keeps its own width and starts at the left edge.
                row().child(
                    Button::new(words.clone())
                        .variant(ButtonVariant::Ghost)
                        // Wrapped, so a long crate or function name stays inside the panel.
                        .label_with(move |style, colour| {
                            text(words)
                                .font(style)
                                .color(colour)
                                .wrap()
                                .w(PANEL_W - 64.0)
                        })
                        .on_press(move |s: &mut S| {
                            s.arch_mut().select(Some(id.clone()));
                            s.selection_changed();
                        })
                        .build(k)
                        .press_on_return(),
                )
            })
            .collect()
    };
    col().gap(k.s(2.0)).child(head).child(
        col()
            .role("list")
            .label(title)
            .gap(k.s(2.0))
            .children(items),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CrateMapView {
        CrateMapView::new(
            CrateMap::from_json(include_str!("../examples/crate_map/fixture.json")).unwrap(),
            (900.0, 640.0),
        )
    }

    #[test]
    fn selecting_a_crate_emphasises_both_ways_and_clearing_it_removes_the_emphasis() {
        let mut m = fixture();
        assert_eq!(
            m.totals_line(),
            "6 crates · 8 internal dependencies · 2 binaries"
        );
        m.select(Some("governance".into()));
        assert_eq!(m.arch.figure.reach.get("core-model"), Some(&Reach::Uses));
        assert_eq!(
            m.arch.figure.reach.get("agent-server"),
            Some(&Reach::UsedBy)
        );
        assert!(
            m.arch.svg().contains("#2e7d32"),
            "the export shows the tones"
        );
        m.select(None);
        assert!(m.arch.figure.reach.is_empty());
    }
}
