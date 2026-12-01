//! DigitalRust #81–#88: the structure and architecture diagrams on ArchitectureCanvas (#63,
//! read-only), one generic fixture per notation, no app behind them: architecture, IT current
//! state, high level, deployment, nested, layer stack, architecture delta and medallion.
//! `cargo run --bin dionysus-architecture-gallery`; headless: `-- --scene NAME --snap out.png`,
//! where NAME is a notation's key (`architecture`, `current-state`, `high-level`,
//! `deployment`, `nested`, `layers`, `delta`, `medallion`) for the Dafrion dark look, with
//! `-light` for Enterprise Light.

#![forbid(unsafe_code)]

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::architecture::{Figure, Notation, delta, figure, order_flow};
use dionysus_visualization::architecture as fx;
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (1100.0, 560.0);

fn key(n: Notation) -> &'static str {
    match n {
        Notation::Architecture => "architecture",
        Notation::CurrentState => "current-state",
        Notation::HighLevel => "high-level",
        Notation::Deployment => "deployment",
        Notation::Nested => "nested",
        Notation::Layers => "layers",
        Notation::Delta => "delta",
        Notation::Medallion => "medallion",
    }
}

/// The notation's fixture, laid out: what a host would publish.
fn fixture(n: Notation) -> Figure {
    let made = match n {
        Notation::Architecture => figure(n, &fx::web_shop()),
        Notation::CurrentState => figure(n, &fx::statistics_office()),
        Notation::HighLevel => figure(n, &fx::analytics_stack()),
        Notation::Deployment => figure(n, &fx::production()),
        Notation::Nested => figure(n, &fx::blast_radius()),
        Notation::Layers => figure(n, &fx::app_stack()),
        Notation::Delta => {
            let (b, a) = order_flow();
            delta(&b, &a)
        }
        Notation::Medallion => figure(n, &fx::survey_tiers()),
    };
    made.expect("the gallery fixtures are well formed")
}

struct Gallery {
    look: Look,
    notation: Notation,
    arch: ArchitectureView,
}

impl HasArchitectureView for Gallery {
    fn arch(&self) -> &ArchitectureView {
        &self.arch
    }

    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.arch
    }
}

impl Gallery {
    fn new(notation: Notation, look: Look) -> Gallery {
        let mut arch = ArchitectureView::new(fixture(notation), SIZE);
        arch.export_name = key(notation).into();
        Gallery { look, notation, arch }
    }

    fn load(&mut self, n: Notation) {
        let as_list = self.arch.as_list;
        *self = Gallery::new(n, self.look);
        self.arch.as_list = as_list;
    }
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let picks = Notation::ALL.iter().map(|&n| {
        let on = n == s.notation;
        Button::new(capitalised(n.word()))
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Gallery| s.load(n))
            .build(k)
            .press_on_return()
            .label(format!("{}{}", n.word(), if on { ", shown" } else { "" }))
    });
    let f = &s.arch.figure;
    let label = format!("{} diagram, read-only: {}, {} elements, {} connections", capitalised(f.notation.word()), f.title, f.blocks.len(), f.wires.len());
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(text("Structure and architecture diagrams").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(row().gap(k.s(4.0)).flex_wrap().children(picks))
        .child(architecture_view::toolbar::<Gallery>(&s.arch, k))
        .child(architecture_view::main::<Gallery>(&s.arch, k, label))
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

// ---- Scenes ----

type Scene = fn(&mut Gallery);

macro_rules! scenes {
    ($($n:expr, $dark:literal, $light:literal;)*) => {
        &[$(
            ($dark, |s: &mut Gallery| s.load($n)),
            ($light, |s: &mut Gallery| {
                s.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
                s.load($n);
            }),
        )*]
    };
}

const SCENES: &[(&str, Scene)] = scenes! {
    Notation::Architecture, "architecture", "architecture-light";
    Notation::CurrentState, "current-state", "current-state-light";
    Notation::HighLevel, "high-level", "high-level-light";
    Notation::Deployment, "deployment", "deployment-light";
    Notation::Nested, "nested", "nested-light";
    Notation::Layers, "layers", "layers-light";
    Notation::Delta, "delta", "delta-light";
    Notation::Medallion, "medallion", "medallion-light";
};

fn init() -> Gallery {
    Gallery::new(Notation::Architecture, Look::default())
}

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Structure and architecture diagrams", (1180.0, 900.0), init, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Runtime};

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1180.0, 900.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    #[test]
    fn every_scene_draws_its_notation_within_budget() {
        assert_eq!(SCENES.len(), 16);
        for (name, f) in SCENES {
            let mut s = init();
            f(&mut s);
            assert_eq!(key(s.notation), name.trim_end_matches("-light"), "{name}");
            assert!(s.arch.figure.notes.is_empty(), "{name}: {:?}", s.arch.figure.notes);
            assert_eq!(s.look.theme == ThemeId::EnterpriseLight, name.ends_with("-light"));
            let rt = runtime(s);
            let named = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("arch-") || k.starts_with("wire-"))).count();
            assert!(named > 0, "{name} draws elements");
        }
    }

    /// Through Rune: a press on a node selects it and says so; Escape clears; + zooms; the
    /// list alternative names every block and connection.
    #[test]
    fn press_keys_and_the_list_alternative() {
        let mut rt = runtime(Gallery::new(Notation::Deployment, Look::default()));
        let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("arch-primary")).expect("the DB primary");
        let (x, y) = (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + 8.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.arch.selected.as_deref(), Some("primary"));
        assert!(rt.state.arch.selected_name().unwrap().contains("DB primary, MANAGED"));
        let zoom = rt.state.arch.view.zoom;
        for k in [Key::Text("+".into()), Key::Escape] {
            rt.update(|s, _| {
                s.arch.key(&KeyEvent { key: k.clone(), mods: rune::Mods::default() });
            });
        }
        rt.frame(2.0 / 60.0);
        assert!(rt.state.arch.view.zoom > zoom);
        assert_eq!(rt.state.arch.selected, None);
        rt.update(|s, _| s.arch.as_list = true);
        rt.frame(3.0 / 60.0);
        let f = rt.state.arch.figure.clone();
        let labels: Vec<String> = rt.elements().into_iter().filter_map(|e| e.label.clone()).collect();
        for name in f.blocks.iter().filter(|b| b.role != dionysus_visualization::architecture::Role::Chip).map(|b| &b.name).chain(f.wires.iter().map(|w| &w.name)) {
            assert!(labels.iter().any(|l| l.contains(name.as_str())), "the list names {name}");
        }
    }
}
