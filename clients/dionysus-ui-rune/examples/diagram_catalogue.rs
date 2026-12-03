//! The diagram catalogue (#74) in one window: every diagram type the Dionysus Rune client
//! draws, grouped as the tracker groups them, each with its example fixture. Client only: no
//! server and no application behind it.
//!
//! `cargo run --example diagram_catalogue`. Pick a type in the sidebar, or step through them
//! with Previous and Next. On every diagram: Tab moves between elements and Return selects one
//! (its accessible name is shown), drag or the arrow keys pan, + and − zoom, 0 fits, "Show as
//! list" gives the text alternative, "Export SVG" writes `<type>.svg` to the current folder,
//! and Theme switches between the Dafrion dark and Enterprise Light looks.
//! Headless: `-- --scene KEY --snap out.png`, KEY a type's key (`flowchart`, `swimlane`,
//! `gantt`, `sankey`, …, `uml`, `er`), as listed in [`SCENES`].

#![forbid(unsafe_code)]

use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::class_editor::{self, ClassEditor, HasClassEditor};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::architecture::Notation;
use dionysus_visualization::class::{ClassStyle, checkout, shop_entities};
use dionysus_visualization::edit::Revision;
use dionysus_visualization::models;
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (900.0, 560.0);
const MIN: (f32, f32) = (360.0, 260.0);

/// The catalogue's groups, in the tracker's order.
const GROUPS: [&str; 7] = ["Structure and architecture", "Flow and process", "Models and dependencies", "Hierarchy and sets", "Planning and time", "Data charts", "Strategy and spatial"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Figure(Notation),
    /// The class editor's two notations: UML class (#98) and ER (#97).
    Uml,
    Er,
}

impl Page {
    fn name(self) -> String {
        match self {
            Page::Figure(n) => capitalised(n.word()),
            Page::Uml => "UML class".into(),
            Page::Er => "ER data model".into(),
        }
    }

    fn group(self) -> &'static str {
        match self {
            Page::Figure(n) => n.group(),
            _ => "Models and dependencies",
        }
    }

    fn issue(self) -> u32 {
        match self {
            Page::Figure(n) => n.issue(),
            Page::Uml => 98,
            Page::Er => 97,
        }
    }
}

/// Every page in sidebar order: group by group, the class editor's two with the models.
fn pages() -> Vec<Page> {
    let mut v = Vec::new();
    for g in GROUPS {
        v.extend(Notation::ALL.iter().filter(|n| n.group() == g).map(|&n| Page::Figure(n)));
        if g == "Models and dependencies" {
            v.extend([Page::Uml, Page::Er]);
        }
    }
    v
}

struct Catalogue {
    look: Look,
    page: Page,
    arch: ArchitectureView,
    editor: ClassEditor,
    size: (f32, f32),
}

impl HasArchitectureView for Catalogue {
    fn arch(&self) -> &ArchitectureView {
        &self.arch
    }
    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.arch
    }
}

impl HasClassEditor for Catalogue {
    fn editor(&self) -> &ClassEditor {
        &self.editor
    }
    fn editor_mut(&mut self) -> &mut ClassEditor {
        &mut self.editor
    }
}

fn figure_view(n: Notation, size: (f32, f32)) -> ArchitectureView {
    let mut a = ArchitectureView::new(models::example(n).expect("every catalogue fixture is well formed"), size);
    a.export_name = n.key().into();
    a
}

/// Read-only: no palette, so nothing is proposed.
fn class_view(page: Page, size: (f32, f32)) -> ClassEditor {
    let (model, style) = if page == Page::Er { (shop_entities(), ClassStyle::Er) } else { (checkout(), ClassStyle::Uml) };
    ClassEditor::new(model, Revision(1), None, size, None).with_style(style)
}

impl Catalogue {
    fn new() -> Catalogue {
        let first = Notation::Flowchart;
        Catalogue { look: Look::default(), page: Page::Figure(first), arch: figure_view(first, SIZE), editor: class_view(Page::Uml, SIZE), size: SIZE }
    }

    fn show(&mut self, page: Page) {
        self.page = page;
        match page {
            Page::Figure(n) => self.arch = figure_view(n, self.size),
            _ => self.editor = class_view(page, self.size),
        }
    }

    /// The page `step` away in sidebar order, wrapping round.
    fn step(&mut self, step: isize) {
        let all = pages();
        let at = all.iter().position(|p| *p == self.page).unwrap_or(0) as isize;
        self.show(all[(at + step).rem_euclid(all.len() as isize) as usize]);
    }

    /// The diagram takes the main column's width and the window's height under the header.
    fn resize(&mut self, rect: [f32; 4]) {
        let size = ((rect[2] - 48.0).max(MIN.0), (rect[3] - 300.0).max(MIN.1));
        if size != self.size {
            self.size = size;
            self.arch.size = size;
            self.arch.fit();
            self.editor.size = size;
            self.editor.fit();
        }
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn view(s: &Catalogue, cx: &mut Cx<Catalogue>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let all = pages();
    let mut nav = col().gap(k.s(2.0));
    for g in GROUPS {
        nav = nav.child(text(g.to_uppercase()).font(k.ty.small_medium).color(k.c.text_weak).role("heading"));
        for p in all.iter().copied().filter(|p| p.group() == g) {
            let on = p == s.page;
            nav = nav.child(
                Button::new(p.name())
                    .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
                    .on_press(move |s: &mut Catalogue| s.show(p))
                    .build(k)
                    .press_on_return()
                    .label(format!("{}, #{}{}", p.name(), p.issue(), if on { ", shown" } else { "" })),
            );
        }
    }
    let sidebar = col()
        .key("nav")
        .w(k.s(230.0))
        .h_full()
        .padding(k.s(12.0))
        .gap(k.s(8.0))
        .fill(k.chrome)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(heading("Diagram catalogue", k))
        .child(text(format!("{} diagram types", all.len())).font(k.ty.small).color(k.c.text_weak))
        .child(Button::new(format!("Theme: {}", s.look.name())).variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.look = s.look.next()).build(k).press_on_return().key("theme"))
        .child(nav);
    let index = all.iter().position(|p| *p == s.page).unwrap_or(0) + 1;
    let stepper = row()
        .gap(k.s(8.0))
        .center_y()
        .child(Button::new("Previous").variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.step(-1)).build(k).press_on_return().key("previous"))
        .child(Button::new("Next").variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.step(1)).build(k).press_on_return().key("next"))
        .child(text(format!("{index} of {} · {} · issue #{}", all.len(), s.page.group(), s.page.issue())).font(k.ty.small).color(k.c.text_weak));
    let body = match s.page {
        Page::Figure(_) => {
            let f = &s.arch.figure;
            let label = format!("{} diagram: {}, {} elements, {} connections", capitalised(f.notation.word()), f.title, f.blocks.len(), f.wires.len());
            col()
                .gap(k.s(12.0))
                .child(text(format!("{}: {}", s.page.name(), f.title)).font(k.ty.body_medium).color(k.c.text_strong).role("heading").key("title"))
                .child(architecture_view::toolbar::<Catalogue>(&s.arch, k))
                .child(architecture_view::main::<Catalogue>(&s.arch, k, label))
        }
        _ => {
            let ed = &s.editor;
            let label = format!("{} diagram: {} classes, {} relations", s.page.name(), ed.graph.nodes.len(), ed.graph.edges.len());
            col().gap(k.s(12.0)).child(class_editor::toolbar::<Catalogue>(ed, k, &s.page.name())).child(class_editor::main::<Catalogue>(ed, k, label))
        }
    };
    let main = col()
        .key("page")
        .on_layout(|s: &mut Catalogue, rect| s.resize(rect))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(stepper)
        .child(body);
    let shell = row().key("shell").w_full().h_full().fill(k.c.page).items_stretch().child(sidebar).child(main);
    rune_kit::root(shell, Vec::new())
}

type Scene = fn(&mut Catalogue);

macro_rules! scenes {
    ($($name:literal => $page:expr;)*) => { &[$(($name, |s: &mut Catalogue| s.show($page)),)*] };
}

const SCENES: &[(&str, Scene)] = scenes! {
    "architecture" => Page::Figure(Notation::Architecture);
    "current-state" => Page::Figure(Notation::CurrentState);
    "high-level" => Page::Figure(Notation::HighLevel);
    "deployment" => Page::Figure(Notation::Deployment);
    "nested" => Page::Figure(Notation::Nested);
    "layers" => Page::Figure(Notation::Layers);
    "delta" => Page::Figure(Notation::Delta);
    "medallion" => Page::Figure(Notation::Medallion);
    "flowchart" => Page::Figure(Notation::Flowchart);
    "swimlane" => Page::Figure(Notation::Swimlane);
    "process" => Page::Figure(Notation::Process);
    "data-flow" => Page::Figure(Notation::DataFlow);
    "sequence" => Page::Figure(Notation::Sequence);
    "state-machine" => Page::Figure(Notation::StateMachine);
    "service-blueprint" => Page::Figure(Notation::ServiceBlueprint);
    "event-model" => Page::Figure(Notation::EventModeling);
    "integration" => Page::Figure(Notation::Integration);
    "sbgn" => Page::Figure(Notation::Sbgn);
    "schema" => Page::Figure(Notation::Schema);
    "dependency" => Page::Figure(Notation::Dependency);
    "trace" => Page::Figure(Notation::Trace);
    "matrix" => Page::Figure(Notation::Matrix);
    "uml" => Page::Uml;
    "er" => Page::Er;
    "tree" => Page::Figure(Notation::Tree);
    "org-chart" => Page::Figure(Notation::OrgChart);
    "pyramid" => Page::Figure(Notation::Pyramid);
    "venn" => Page::Figure(Notation::Venn);
    "treemap" => Page::Figure(Notation::Treemap);
    "fishbone" => Page::Figure(Notation::Fishbone);
    "loop" => Page::Figure(Notation::Flywheel);
    "timeline" => Page::Figure(Notation::Timeline);
    "gantt" => Page::Figure(Notation::Gantt);
    "schedule-network" => Page::Figure(Notation::ScheduleNetwork);
    "kanban" => Page::Figure(Notation::Kanban);
    "story-map" => Page::Figure(Notation::StoryMap);
    "steps" => Page::Figure(Notation::Steps);
    "git-graph" => Page::Figure(Notation::GitGraph);
    "user-journey" => Page::Figure(Notation::UserJourney);
    "bar" => Page::Figure(Notation::Bar);
    "line" => Page::Figure(Notation::Line);
    "scatter" => Page::Figure(Notation::Scatter);
    "radar" => Page::Figure(Notation::Radar);
    "polar" => Page::Figure(Notation::Polar);
    "waterfall" => Page::Figure(Notation::Waterfall);
    "heatmap" => Page::Figure(Notation::Heatmap);
    "sankey" => Page::Figure(Notation::Sankey);
    "unit-grid" => Page::Figure(Notation::UnitGrid);
    "quadrant" => Page::Figure(Notation::Quadrant);
    "wardley" => Page::Figure(Notation::Wardley);
    "exploded" => Page::Figure(Notation::Exploded);
    "plan" => Page::Figure(Notation::Plan);
};

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Dionysus diagram catalogue", (1280.0, 900.0), Catalogue::new, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    /// All 52 types of the tracker, each once, each with a scene of its key, in sidebar order.
    #[test]
    fn every_type_is_listed_once_with_its_scene() {
        let all = pages();
        assert_eq!(all.len(), 52);
        let issues: std::collections::BTreeSet<u32> = all.iter().map(|p| p.issue()).collect();
        assert_eq!(issues, (81..=132).collect(), "issues #81 to #132, each once");
        assert_eq!(SCENES.len(), all.len());
        for ((name, f), p) in SCENES.iter().zip(&all) {
            let mut s = Catalogue::new();
            f(&mut s);
            assert_eq!(s.page, *p, "{name} is in sidebar order");
            if let Page::Figure(n) = p {
                assert_eq!(n.key(), *name);
            }
        }
    }

    /// Through Rune: every page draws named, focusable elements and is within its budget;
    /// Next steps through them all and back to the first.
    #[test]
    fn every_page_draws_and_next_wraps_round() {
        let mut rt = Runtime::new(Catalogue::new(), view, (1280.0, 900.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        let first = rt.state.page;
        for i in 0..pages().len() {
            let page = rt.state.page;
            if let Page::Figure(n) = page {
                assert!(rt.state.arch.figure.notes.is_empty(), "{}: {:?}", n.word(), rt.state.arch.figure.notes);
                let named = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("arch-")) && e.label.is_some()).count();
                assert!(named > 0, "{} draws named elements", n.word());
            }
            rt.update(|s, _| s.step(1));
            rt.frame(i as f64 + 1.0);
        }
        assert_eq!(rt.state.page, first);
    }
}
