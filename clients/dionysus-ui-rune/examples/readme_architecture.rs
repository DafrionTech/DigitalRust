//! Render the README's architecture diagrams with Rune's headless `--snap` option.

use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::architecture::{
    Component, Figure, Landscape, Link, Notation, figure_with,
};
use dionysus_visualization::flow::{Message, Participant, Sequence, sequence};
use rune::{AppSpec, Cx, El, col, text};

const SIZE: (f32, f32) = (900.0, 275.0);

struct Page {
    canvas: ArchitectureView,
    subtitle: &'static str,
}

impl Page {
    fn new(figure: Figure, size: (f32, f32), subtitle: &'static str) -> Self {
        assert!(figure.notes.is_empty(), "{:?}", figure.notes);
        Self {
            canvas: ArchitectureView::new(figure, size),
            subtitle,
        }
    }
}

impl HasArchitectureView for Page {
    fn arch(&self) -> &ArchitectureView {
        &self.canvas
    }

    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.canvas
    }
}

fn project() -> Page {
    let components = [
        (
            "generator",
            "Model and generation",
            "Dafrion generator",
            "Input: approved DAF 7 model",
        ),
        (
            "client-app",
            "Client · Dionysus",
            "Native Rust client",
            "Rune views and client runtime",
        ),
        (
            "server-app",
            "Server · Aphrodites 3.0",
            "Rust server component",
            "Dispatcher, rules and persistence",
        ),
    ]
    .into_iter()
    .map(|(id, tag, name, note)| {
        let mut component = Component::default();
        component.id = id.into();
        component.tag = tag.into();
        component.external = id == "generator";
        component.name = name.into();
        component.note = note.into();
        component
    })
    .collect();
    let links = [
        (
            "client-output",
            "generator",
            "client-app",
            "Client descriptors",
        ),
        (
            "server-output",
            "generator",
            "server-app",
            "Server descriptors",
        ),
        ("operation", "client-app", "server-app", "HTTP / JSON"),
    ]
    .into_iter()
    .map(|(id, from, to, label)| {
        let mut link = Link::default();
        link.id = id.into();
        link.from = from.into();
        link.to = to.into();
        link.label = label.into();
        link
    })
    .collect();
    let landscape = Landscape {
        title: "DigitalRust architecture".into(),
        components,
        links,
        ..Landscape::default()
    };
    let focal = ["operation".into()].into_iter().collect();
    Page::new(
        figure_with(Notation::Architecture, &landscape, &focal).unwrap(),
        (852.0, 167.0),
        "One DAF model drives the generated client and server.",
    )
}

fn request() -> Page {
    let participants = [
        ("client", "Dionysus client", "Rune"),
        ("http", "HTTP adapter", "Axum"),
        ("runtime", "Aphrodites runtime", "Dispatcher"),
        ("store", "Persistence", "Store"),
    ]
    .into_iter()
    .map(|(id, name, kind)| Participant {
        id: id.into(),
        name: name.into(),
        kind: kind.into(),
    })
    .collect();
    let messages = [
        ("call", "client", "http", "Invoke public operation", false),
        (
            "dispatch",
            "http",
            "runtime",
            "Forward operation input",
            false,
        ),
        (
            "rules",
            "runtime",
            "runtime",
            "Apply rules and validate",
            false,
        ),
        (
            "commit",
            "runtime",
            "store",
            "Commit changes and outbox",
            false,
        ),
        ("outcome", "runtime", "http", "Typed outcome", true),
        ("response", "http", "client", "HTTP response", true),
    ]
    .into_iter()
    .map(|(id, from, to, label, reply)| Message {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        label: label.into(),
        reply,
        focal: id == "commit",
    })
    .collect();
    Page::new(
        sequence(&Sequence {
            title: "A successful write request".into(),
            participants,
            messages,
        })
        .unwrap(),
        (752.0, 432.0),
        "The server owns business rules, authorization and the unit of work.",
    )
}

fn view(page: &Page, _: &mut Cx<Page>) -> El {
    let skin = &Skin::new(Look::default());
    let title = &page.canvas.figure.title;
    let content = col()
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(8.0)
        .fill(skin.c.layer_01)
        .child(heading(title, skin))
        .child(
            text(page.subtitle)
                .font(skin.ty.body)
                .color(skin.c.text_weak),
        )
        .child(architecture_view::drawing::<Page>(
            &page.canvas,
            skin,
            title.clone(),
        ));
    rune_kit::root(content, Vec::new())
}

fn main() {
    let spec = AppSpec {
        scenes: &[("request", |page| *page = request())],
        ..AppSpec::new("DigitalRust architecture", SIZE, project, view)
    };
    rune::App::new(spec).run();
}
