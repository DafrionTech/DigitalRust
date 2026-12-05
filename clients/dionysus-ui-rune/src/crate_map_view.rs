//! DigitalRust #177 and #178 on Rune: the crate map view. It draws a [`CrateMap`] on the
//! architecture canvas ([`crate::architecture_view`]: zoom, pan, keyboard, list alternative, SVG
//! export) with the header totals over it and a side panel beside it: the selected crate's
//! purpose, what it uses and what uses it. Selecting a crate on the canvas, in its list or in the
//! panel draws the map again with its neighbours in two tones. The *Function deep view* switch
//! (#178) lists each crate's functions in its card; a selected function shows its purpose, its
//! source paths and the functions it uses and that use it, each with its crate. Turning deep view
//! off keeps the crate selected, or the crate that owns the selected function.
//!
//! A host holds a [`CrateMapView`], gives the canvas through [`HasArchitectureView`], calls
//! [`CrateMapView::refresh`] from [`HasArchitectureView::selection_changed`], and gives the view
//! through [`HasCrateMapView`].

use crate::architecture_view::{self, ArchitectureView, HasArchitectureView, reach_colour};
use crate::render::{Skin, heading};
use dionysus_visualization::architecture::Reach;
use dionysus_visualization::crate_map::{
    Crate, CrateMap, DECORATORS, Function, Layout, figure_with, fill,
};
use dionysus_visualization::decorate::{Decorate, Decorators, TypeText};
use rune::{El, ScrollSpec, col, row, text};
use rune_kit::{Button, ButtonVariant, Switch};

const PANEL_W: f32 = 320.0;

/// The crate map's state: the map, whether function deep view is on, whether crates and
/// functions show their DAF stereotype (ADR-024), and the canvas drawing it, whose selection is
/// the view's. The map is laid out to fill the canvas ([`CrateMapView::resize`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CrateMapView {
    pub map: CrateMap,
    pub deep: bool,
    pub decorators: Decorators,
    /// The layout that fills the canvas best ([`fill`]), chosen again when the canvas's size or
    /// deep view changes.
    pub layout: Layout,
    pub arch: ArchitectureView,
}

/// A host state that holds a crate map view.
pub trait HasCrateMapView: HasArchitectureView {
    fn crate_map_mut(&mut self) -> &mut CrateMapView;

    /// Opens the twin's application component `iri` (a [`Crate::component`]); the panel offers
    /// it only to a host that overrides this, and shows the IRI otherwise.
    fn open_component(&mut self, _iri: &str) {}

    /// Whether [`HasCrateMapView::open_component`] does anything here.
    fn opens_components() -> bool {
        false
    }
}

impl CrateMapView {
    /// `map` drawn on a canvas `size` points large, deep view off, nothing selected, every
    /// element with its DAF stereotype's icon and its stereotype in text.
    pub fn new(map: CrateMap, size: (f32, f32)) -> CrateMapView {
        let layout = fill(&map, false, size);
        let mut arch =
            ArchitectureView::new(figure_with(&map, false, None, layout, DECORATORS), size);
        arch.export_name = "crate-map".into();
        CrateMapView {
            map,
            deep: false,
            decorators: DECORATORS,
            layout,
            arch,
        }
    }

    /// Draws the map again for the canvas's selection, in the chosen layout.
    pub fn refresh(&mut self) {
        self.arch.figure = figure_with(
            &self.map,
            self.deep,
            self.arch.selected.as_deref(),
            self.layout,
            self.decorators,
        );
    }

    /// The canvas is now `size` points large: the map is laid out again to fill it and fitted.
    /// Nothing happens when the size has not changed.
    pub fn resize(&mut self, size: (f32, f32)) {
        if size == self.arch.size {
            return;
        }
        self.arch.size = size;
        self.relayout();
    }

    /// Chooses the layout that fills the canvas, draws the map in it and fits it.
    fn relayout(&mut self) {
        self.layout = fill(&self.map, self.deep, self.arch.size);
        self.refresh();
        self.arch.fit();
    }

    /// Whether elements show their DAF stereotype's icon (`icons`) and say their stereotype in
    /// text (`words`), each on its own.
    pub fn set_decorators(&mut self, icons: bool, words: bool) {
        self.decorators = Decorators {
            show: if icons {
                Decorate::Always
            } else {
                Decorate::Never
            },
            type_text: if words {
                TypeText::Show
            } else {
                TypeText::Hide
            },
        };
        self.refresh();
    }

    /// Whether elements show their DAF stereotype's icon.
    pub fn icons(&self) -> bool {
        self.decorators.show != Decorate::Never
    }

    /// Whether elements say their DAF stereotype in text.
    pub fn stereotypes(&self) -> bool {
        self.decorators.type_text != TypeText::Hide
    }

    /// Selects a crate or a function (`None`: nothing) and draws the map again.
    pub fn select(&mut self, id: Option<String>) {
        self.arch.select(id);
        self.refresh();
    }

    /// Turns function deep view on or off and fits the new figure. Off, a selected function
    /// gives way to the crate that owns it.
    pub fn set_deep(&mut self, on: bool) {
        self.deep = on;
        let owner = (!on)
            .then(|| {
                self.arch
                    .selected
                    .as_deref()
                    .and_then(|id| self.map.function(id))
            })
            .flatten()
            .map(|(c, _)| c.name.clone());
        if owner.is_some() {
            self.arch.select(owner);
        }
        self.relayout();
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

/// The view: the title and totals, the deep view switch and the canvas's toolbar, the canvas and
/// the side panel.
pub fn view<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    let f = &m.arch.figure;
    let header = row()
        .gap(k.s(16.0))
        .center_y()
        .child(heading(f.title.clone(), k))
        .child(
            text(m.totals_line())
                .font(k.ty.body)
                .color(k.c.text_weak)
                .key("crate-map-totals"),
        )
        .child(deep_switch::<S>(m, k))
        .child(stereotypes_switch::<S>(m, k))
        .child(decorators_switch::<S>(m, k));
    col()
        .key("crate-map")
        .gap(k.s(12.0))
        .child(header)
        .child(architecture_view::toolbar::<S>(&m.arch, k))
        .child(
            row()
                .gap(k.s(16.0))
                .align_y(rune::Align::Start)
                .child(canvas::<S>(m, k))
                .child(panel::<S>(m, k)),
        )
}

/// The *Function deep view* switch, for a host that places it itself.
pub fn deep_switch<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    Switch::new(m.deep)
        .label("Function deep view")
        .on_toggle(|s: &mut S| {
            let m = s.crate_map_mut();
            let on = !m.deep;
            m.set_deep(on);
        })
        .build(k)
}

/// The *Stereotypes* switch: elements say their DAF stereotype in text («Application Component»).
pub fn stereotypes_switch<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    Switch::new(m.stereotypes())
        .label("Stereotypes")
        .on_toggle(|s: &mut S| {
            let m = s.crate_map_mut();
            let (icons, words) = (m.icons(), !m.stereotypes());
            m.set_decorators(icons, words);
        })
        .build(k)
}

/// The *Decorators* switch: elements show their DAF stereotype's icon in their top right corner.
pub fn decorators_switch<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    Switch::new(m.icons())
        .label("Decorators")
        .on_toggle(|s: &mut S| {
            let m = s.crate_map_mut();
            let (icons, words) = (!m.icons(), m.stereotypes());
            m.set_decorators(icons, words);
        })
        .build(k)
}

/// The map's canvas alone (with its legend), for a host with its own tools: zoom, fit and
/// export are [`ArchitectureView`]'s own actions.
pub fn canvas<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    let label = format!(
        "Crate map of {}: {}, {} elements{}",
        m.map.workspace,
        m.totals_line(),
        m.arch.figure.blocks.len(),
        if m.deep { ", function deep view" } else { "" }
    );
    architecture_view::main::<S>(&m.arch, k, label)
}

/// The side panel: [`details`] in a framed, scrolling column as tall as the canvas.
fn panel<S: HasCrateMapView>(m: &CrateMapView, k: &Skin) -> El {
    col()
        .key("crate-map-panel")
        .w(PANEL_W)
        .padding(k.s(16.0))
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .role("group")
        .label("Selection")
        // As tall as the canvas; a long list scrolls inside it.
        .h(m.arch.size.1)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(details::<S>(m, k, PANEL_W - 32.0))
}

/// The selected crate's or function's purpose, its twin component, its source paths and both
/// lists, or how to select; text wraps at `w`. A host may show it in its own inspector.
pub fn details<S: HasCrateMapView>(m: &CrateMapView, k: &Skin, w: f32) -> El {
    let say = |t: String| text(t).font(k.ty.body).color(k.c.text_strong).wrap().w(w);
    let title = |t: &str, under: String| {
        [
            text(t.to_owned())
                .font(k.ty.body_medium)
                .color(k.c.text_strong)
                .role("heading"),
            text(under).font(k.ty.small).color(k.c.text_weak),
        ]
    };
    let selected = m.arch.selected.as_deref();
    let function = selected
        .filter(|_| m.deep)
        .and_then(|id| m.map.function(id));
    let body: Vec<El> = match (selected.and_then(|id| m.map.krate(id)), function) {
        (Some(c), _) => {
            let (uses, used_by) = m.map.crate_neighbours(&c.name);
            let entries = |v: Vec<&Crate>| {
                v.into_iter()
                    .map(|d| (d.name.clone(), d.logical.clone()))
                    .collect()
            };
            let mut v = Vec::from(title(&c.logical, c.name.clone()));
            v.push(say(c.purpose.clone()));
            if !c.binaries.is_empty() {
                v.push(say(format!("Binaries: {}", c.binaries.join(", "))));
            }
            v.push(component::<S>(c, k, w));
            v.push(list::<S>("Uses", Reach::Uses, entries(uses), k, w));
            v.push(list::<S>("Used by", Reach::UsedBy, entries(used_by), k, w));
            v
        }
        (None, Some((c, f))) => {
            let (uses, used_by) = m.map.function_neighbours(&f.id);
            // Each entry names its component.
            let entries = |v: Vec<(&Crate, &Function)>| {
                v.into_iter()
                    .map(|(d, g)| (g.id.clone(), format!("{} · {}", g.name, d.logical)))
                    .collect()
            };
            let mut v = Vec::from(title(
                &f.name,
                format!("Function of {} ({})", c.logical, c.name),
            ));
            v.push(say(f.purpose.clone()));
            v.push(component::<S>(c, k, w));
            v.push(
                text("Source paths")
                    .font(k.ty.body_medium)
                    .color(k.c.text_strong)
                    .role("heading"),
            );
            let paths = f.paths.iter().map(|p| {
                col()
                    .child(say(p.path.clone()))
                    .child(text(p.file.clone()).font(k.ty.small).color(k.c.text_weak))
            });
            v.push(
                col()
                    .role("list")
                    .label("Source paths")
                    .gap(k.s(4.0))
                    .children(paths),
            );
            v.push(list::<S>("Uses", Reach::Uses, entries(uses), k, w));
            v.push(list::<S>("Used by", Reach::UsedBy, entries(used_by), k, w));
            v
        }
        (None, None) => vec![say(if m.deep {
            "Select a crate or a function to see its purpose, what it uses and what uses it.".into()
        } else {
            "Select a crate to see its purpose, what it uses and what uses it.".into()
        })],
    };
    col().key("crate-map-details").gap(k.s(8.0)).children(body)
}

/// The twin's application component a crate is: a button opening it where the host can, else
/// its IRI; or that the twin has none.
fn component<S: HasCrateMapView>(c: &Crate, k: &Skin, w: f32) -> El {
    let Some(iri) = c.component.clone() else {
        return text("Not an application component of the twin")
            .font(k.ty.small)
            .color(k.c.text_weak);
    };
    if !S::opens_components() {
        return text(format!("Twin component: {iri}"))
            .font(k.ty.small)
            .color(k.c.text_weak)
            .wrap()
            .w(w);
    }
    row().child(
        Button::new("Open twin component")
            .on_press(move |s: &mut S| s.open_component(&iri))
            .build(k),
    )
}

/// A titled list in a [`Reach`] tone: each entry `(id, words)` a button that selects it.
fn list<S: HasArchitectureView>(
    title: &str,
    tone: Reach,
    entries: Vec<(String, String)>,
    k: &Skin,
    w: f32,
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
                            text(words).font(style).color(colour).wrap().w(w - 32.0)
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
            .gap(k.s(8.0))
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

    #[test]
    fn a_wider_canvas_lays_the_map_out_again_and_switches_keep_their_settings() {
        let mut m = fixture();
        m.set_deep(true);
        m.resize((200.0, 640.0));
        assert_eq!(
            m.arch.figure,
            figure_with(
                &m.map,
                true,
                None,
                fill(&m.map, true, (200.0, 640.0)),
                DECORATORS
            )
        );
        m.resize((3000.0, 640.0));
        assert_eq!(
            m.arch.figure,
            figure_with(
                &m.map,
                true,
                None,
                fill(&m.map, true, (3000.0, 640.0)),
                DECORATORS
            ),
            "laid out to the new width"
        );
        m.set_decorators(false, true);
        assert!(m.arch.figure.decorations.is_empty() && m.stereotypes() && !m.icons());
        m.select(Some("governance".into()));
        assert!(
            m.arch.figure.decorations.is_empty(),
            "a selection keeps the settings"
        );
        m.set_decorators(true, false);
        assert!(!m.arch.figure.decorations.is_empty() && !m.stereotypes());
    }

    // #178: turning deep view off returns to the component map and keeps the owning component.
    #[test]
    fn deep_view_off_keeps_the_owning_component_selected() {
        let mut m = fixture();
        let component_map = m.arch.figure.clone();
        m.set_deep(true);
        assert!(m.arch.figure.block("governance::run-approval").is_some());
        m.select(Some("governance::run-approval".into()));
        assert_eq!(
            m.arch.figure.reach.get("agent-server::run-api"),
            Some(&Reach::UsedBy)
        );
        m.set_deep(false);
        assert_eq!(m.arch.selected.as_deref(), Some("governance"));
        assert_eq!(
            m.arch.figure,
            figure_with(&m.map, false, Some("governance"), m.layout, DECORATORS),
            "#177's map with the crate selected"
        );
        m.select(None);
        assert_eq!(m.arch.figure, component_map);
        // A crate stays selected across both switches.
        m.select(Some("store-file".into()));
        m.set_deep(true);
        m.set_deep(false);
        assert_eq!(m.arch.selected.as_deref(), Some("store-file"));
    }
}
