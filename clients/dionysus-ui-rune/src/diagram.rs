//! DUK §8 on Rune: the Filmology model as a UML class diagram, drawn by the reusable class
//! diagram editor ([`crate::class_editor`], DigitalRust #59) in read-only mode: classes with
//! their values as attributes and the server's operations about them, and every relationship
//! with its kind, roles, multiplicities and navigability. The model is the component's, so no
//! semantic edit is offered; moving, resizing, collapsing, auto layout, zoom, pan and SVG export
//! are this view's own. Commands go to the view's one controller ([`DIAGRAM`]) as gestures and
//! route by action key; the inspector rows are the server's property view model.

use crate::app::DIAGRAM;
use crate::description::AppDescription;
use crate::class_editor::{self, ClassEditor, HasClassEditor};
use crate::render::{PRIMARY, Skin, Ui};
use digitalrust_client_core::controller::Gesture;
use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::operation::Operation;
use dionysus_visualization::class::ClassModel;
use dionysus_visualization::edit::Revision;
use dionysus_visualization::select::Mods;
use dionysus_visualization::{Graph, Item, Property};
use rune::{El, LiveRegion, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

/// The drawing's size in points.
// shortcut: a fixed viewport, so layout, fit and limits need no measured size; measure the
// element (Rune's layout callbacks) when the diagram must fill a resizable pane.
pub const SIZE: (f32, f32) = (600.0, 480.0);

/// The diagram's state is the class editor's.
pub type Diagram = ClassEditor;

impl HasClassEditor for Ui {
    fn editor(&self) -> &ClassEditor {
        &self.diagram
    }

    fn editor_mut(&mut self) -> &mut ClassEditor {
        &mut self.diagram
    }
}

/// The application's classes from its model and the operations its server describes; read-only.
pub fn new(desc: &AppDescription, operations: &[Operation]) -> Diagram {
    // shortcut: the inspector's hook is a plain `fn` and cannot carry the model, so only Filmology's
    // inspector has the server's property rows; pass the model to the hook when another needs them.
    let decorate = std::ptr::eq(desc.model, &MODEL).then_some(server_properties as fn(&mut Graph));
    let mut d = ClassEditor::new(ClassModel::from_model(desc.model, operations), Revision(1), None, SIZE, decorate);
    d.export_name = format!("{}-model", desc.title.to_lowercase());
    d
}

/// The inspector rows of the server's own property view model ([`Graph::from_model`]), by id,
/// with the class's operations added.
fn server_properties(g: &mut Graph) {
    let film = Graph::from_model(&MODEL);
    for n in &mut g.nodes {
        let ops = n.class.as_ref().and_then(|c| c.compartments.get(1)).filter(|o| !o.is_empty()).map_or_else(|| "none".to_owned(), |o| o.join("; "));
        if let Some(f) = film.node_index(&n.id) {
            n.properties = film.nodes[f].properties.clone();
        }
        n.properties.push(Property { name: "Operations", value: ops });
    }
    for e in &mut g.edges {
        if let Some(f) = film.edge_index(&e.id) {
            e.properties = film.edges[f].properties.clone();
        }
    }
}

/// The diagram page: tools, the drawing (or its list alternative) and the inspector.
pub fn page(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let title = s.desc().title;
    let label = format!("{title} model diagram: {} entity types, {} edges", d.graph.nodes.len(), d.graph.edges.len());
    col()
        .key("diagram-page")
        .w_full()
        .gap(k.s(12.0))
        .child(class_editor::toolbar::<Ui>(d, k, &format!("{title} model")))
        .child(row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(class_editor::main::<Ui>(d, k, label)).child(inspector(s, k)))
        .child(
            text("Tab moves between classes and relations; Return or Space selects. Arrow keys pan, Shift+arrows move the selected class, Ctrl+Shift+arrows resize it, + and − zoom, 0 fits, Escape clears. Drag to pan or move a class; the wheel zooms.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

/// The selection's properties, and the model-driven commands it offers.
fn inspector(s: &Ui, k: &Skin) -> El {
    let d = &s.diagram;
    let mut body = col().gap(k.s(8.0));
    let title = match d.selection.primary() {
        None => {
            body = body.child(text("Select a node or an edge to see its properties.").color(k.c.text_weak).wrap());
            "Nothing selected".to_owned()
        }
        Some(item) => {
            for p in d.graph.properties(item) {
                body = body.child(col().gap(1.0).child(text(p.name).font(k.ty.small).color(k.c.text_weak)).child(text(p.value.clone()).color(k.c.text_strong).wrap()));
            }
            match item {
                Item::Node(i) => {
                    let n = &d.graph.nodes[i];
                    body = match s.desc().kind_of_type(&n.name) {
                        // Model-driven: the type's own List Report, through the diagram's controller.
                        Some(kind) => body.child(
                            Button::new(format!("Open the {} list", kind.plural.to_lowercase()))
                                .variant(PRIMARY)
                                .on_press(move |s: &mut Ui| s.app.gesture(DIAGRAM, Gesture::Choose { action: kind.list, entity: None }))
                                .build(k)
                                .press_on_return(),
                        ),
                        None if n.note == "abstract" => body.child(text("Abstract: it has no list of its own; its concrete subtypes do.").color(k.c.text_weak).wrap()),
                        None => body.child(text("No list: the server offers no public operation for this type.").color(k.c.text_weak).wrap()),
                    };
                    format!("Entity type {}", n.name)
                }
                Item::Edge(i) => {
                    let e = &d.graph.edges[i];
                    for end in [e.from, e.to] {
                        body = body.child(
                            Button::new(format!("Select {}", d.graph.nodes[end].name))
                                .variant(ButtonVariant::Outline)
                                .on_press(move |s: &mut Ui| s.diagram.select(Some(Item::Node(end)), Mods::default()))
                                .build(k)
                                .press_on_return(),
                        );
                    }
                    e.title(&d.graph)
                }
            }
        }
    };
    Card::new()
        .title("Inspector", None)
        .child(text(title).font(k.ty.body_medium).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite))
        .child(body)
        .build(k)
        .key("inspector")
        .w(300.0)
}
