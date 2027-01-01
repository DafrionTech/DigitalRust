//! DigitalRust #81–#88: the structure and architecture diagrams on ArchitectureCanvas (#63,
//! read-only), one generic fixture per notation, no app behind them: architecture, IT current
//! state, high level, deployment, nested, layer stack, architecture delta and medallion.
//! `cargo run --bin dionysus-architecture-gallery`; headless: `-- --scene NAME --snap out.png`,
//! where NAME is a notation's key (`architecture`, `current-state`, `high-level`,
//! `deployment`, `nested`, `layers`, `delta`, `medallion`) for the Dafrion dark look, with
//! `-light` for Enterprise Light. *Create* is the web shop made editable through the canvas's
//! toolbox and quicklinks (#63), with an in-memory [`CanvasHost`] that answers at once; scenes
//! `create`, `create-quicklink`, `create-after` and `create-light`; `edit` shows the inspector
//! after a rename. Models and dependencies (#99–#104) draw on the same canvas: `schema`,
//! `dependency`, `trace`, `matrix`, `integration`, `sbgn` and `stock-flow`, each with `-light`. The rest of the
//! catalogue (#74) has a scene per notation key too (`flowchart`, …, `plan`), each with `-light`;
//! `cargo run --example diagram_catalogue` is the place to browse them. The system dynamics
//! studies (#237) have scenes `study-light` (the comparison), `study-NAME-light` per concept,
//! `study-NAME-sheet-light` per sheet of four, and `study-reservoir-light`.

#![forbid(unsafe_code)]

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::render::Skin;
use dionysus_ui_rune::study_view::{self, HasStudyView, StudyView};
use dionysus_visualization::architecture::{Figure, Notation};
use dionysus_visualization::models;
use dionysus_visualization::study::{Study, licensing, reservoir};
use dionysus_visualization::canvas::{CanvasHost, no_rule, typed_web_shop, web_shop_metamodel};
use dionysus_visualization::edit::{HostAnswer, Proposal, ProposalId};
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (1100.0, 560.0);
/// The editable canvas leaves room for the toolbox beside it.
const EDIT_SIZE: (f32, f32) = (860.0, 560.0);

fn key(n: Notation) -> &'static str {
    n.key()
}

/// The notation's example, laid out: what a host would publish.
fn fixture(n: Notation) -> Figure {
    models::example(n).expect("the gallery fixtures are well formed")
}

struct Gallery {
    look: Look,
    notation: Notation,
    arch: ArchitectureView,
    /// The editable web shop's host; `None` for the read-only fixtures.
    host: Option<CanvasHost>,
    /// A system dynamics study, shown instead of everything else.
    study: Option<StudyView>,
}

impl HasArchitectureView for Gallery {
    fn arch(&self) -> &ArchitectureView {
        self.study.as_ref().map_or(&self.arch, |v| &v.arch)
    }

    fn arch_mut(&mut self) -> &mut ArchitectureView {
        self.study.as_mut().map_or(&mut self.arch, |v| &mut v.arch)
    }

    fn selection_changed(&mut self) {
        if let Some(v) = &mut self.study {
            v.refresh();
        }
    }

    fn canvas_key(&mut self, ev: &rune::KeyEvent) -> bool {
        self.study.as_mut().is_some_and(|v| v.key(ev))
    }

    /// The host answers every waiting proposal at once; each accepted one publishes a revision
    /// the canvas adopts, laying the figure out again.
    fn proposed(&mut self) {
        let Some(host) = &mut self.host else { return };
        let Some(ed) = &self.arch.editing else { return };
        let waiting: Vec<(ProposalId, Proposal, dionysus_visualization::edit::Revision)> = ed.proposals.waiting().map(|(id, e)| (id, e.proposal.clone(), e.at)).collect();
        for (id, p, at) in waiting {
            let Proposal::Canvas { edit, .. } = p else { continue };
            let answer = host.answer(&edit, at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            self.arch.answer(id, answer);
            if accepted {
                self.arch.adopt(host.revision, host.landscape.clone());
            }
        }
    }
}

impl HasStudyView for Gallery {
    fn study_mut(&mut self) -> &mut StudyView {
        self.study.as_mut().expect("only the study's own controls ask for it")
    }
}

impl Gallery {
    fn new(notation: Notation, look: Look) -> Gallery {
        let mut arch = ArchitectureView::new(fixture(notation), SIZE);
        arch.export_name = key(notation).into();
        Gallery { look, notation, arch, host: None, study: None }
    }

    /// The web shop, editable: its host owns the model and the metamodel.
    fn editable(look: Look) -> Gallery {
        let host = CanvasHost::new(typed_web_shop(), web_shop_metamodel(), no_rule);
        let mut arch = ArchitectureView::editable(host.landscape.clone(), Notation::Architecture, host.revision, host.metamodel.clone(), EDIT_SIZE).expect("the web shop is well formed");
        arch.export_name = "web-shop".into();
        Gallery { look, notation: Notation::Architecture, arch, host: Some(host), study: None }
    }

    fn load_editable(&mut self) {
        *self = Gallery::editable(self.look);
    }

    /// Selects the element called `name` and opens its quicklinks.
    fn quick_from(&mut self, name: &str) {
        let id = self.arch.figure.blocks.iter().find(|b| b.name.split(',').next() == Some(name)).map(|b| b.id.clone());
        self.arch.select(id);
        self.arch.toggle_quick();
    }

    /// Proposes the open quicklink labelled `label`.
    fn quick(&mut self, label: &str) {
        let (Some(ed), Some(anchor)) = (&self.arch.editing, self.arch.selected.clone()) else { return };
        if let Some(i) = dionysus_visualization::canvas::quicklinks(&ed.metamodel, &ed.landscape, &anchor).iter().position(|q| q.label == label) {
            self.arch.quicklink(i);
            self.proposed();
        }
    }

    /// `study` in Enterprise Light: treatment or overview `id` or, empty, the comparison; `scenario` at month 12.
    fn load_study(&mut self, study: Study, id: &str, scenario: &str) {
        self.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
        let mut v = StudyView::new(study, SIZE).expect("the example studies add up");
        v.show((!id.is_empty()).then(|| id.to_owned()));
        v.look(|s, f| {
            f.pick(s, scenario);
            f.seek(s, 12.0);
        });
        self.study = Some(v);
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
    if let Some(v) = &s.study {
        return col()
            .key("gallery")
            .w_full()
            .h_full()
            .fill(k.c.page)
            .padding(k.s(20.0))
            .scroll(rune::ScrollSpec { stick_bottom: false })
            // The canvas takes the window under the controls.
            .on_layout(|s: &mut Gallery, r| s.study_mut().resize(((r[2] - 40.0).max(320.0), (r[3] - 380.0).max(320.0))))
            .child(study_view::view::<Gallery>(v, k));
    }
    let editing = s.host.is_some();
    let create = Button::new("Create (editable)")
        .variant(if editing { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
        .on_press(|s: &mut Gallery| s.load_editable())
        .build(k)
        .press_on_return()
        .label(format!("Create: the web shop, editable{}", if editing { ", shown" } else { "" }));
    // Buttons for this gallery's two groups; every notation has a scene, and the whole catalogue
    // is browsed in the `diagram_catalogue` example.
    let picks = Notation::ALL.iter().filter(|n| matches!(n.group(), "Structure and architecture" | "Models and dependencies")).map(|&n| {
        let on = n == s.notation && !editing;
        Button::new(capitalised(n.word()))
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Gallery| s.load(n))
            .build(k)
            .press_on_return()
            .label(format!("{}{}", n.word(), if on { ", shown" } else { "" }))
    });
    let f = &s.arch.figure;
    let label = format!("{} diagram, {}: {}, {} elements, {} connections", capitalised(f.notation.word()), if editing { "editable" } else { "read-only" }, f.title, f.blocks.len(), f.wires.len());
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(text("Structure, architecture, models and dependencies").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(row().gap(k.s(4.0)).flex_wrap().children(picks).child(create))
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
    ($($n:expr, $dark:literal, $light:literal;)* $(@ $name:literal => $f:expr;)*) => {
        &[$(
            ($dark, |s: &mut Gallery| s.load($n)),
            ($light, |s: &mut Gallery| {
                s.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
                s.load($n);
            }),
        )* $(($name, $f),)*]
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
    // #99–#104: models and dependencies on the same canvas.
    Notation::Schema, "schema", "schema-light";
    Notation::Dependency, "dependency", "dependency-light";
    Notation::Trace, "trace", "trace-light";
    Notation::Matrix, "matrix", "matrix-light";
    Notation::Integration, "integration", "integration-light";
    Notation::Sbgn, "sbgn", "sbgn-light";
    Notation::StockFlow, "stock-flow", "stock-flow-light";
    // #74: the rest of the catalogue, flow to spatial.
    Notation::Flowchart, "flowchart", "flowchart-light";
    Notation::Swimlane, "swimlane", "swimlane-light";
    Notation::Process, "process", "process-light";
    Notation::DataFlow, "data-flow", "data-flow-light";
    Notation::Sequence, "sequence", "sequence-light";
    Notation::StateMachine, "state-machine", "state-machine-light";
    Notation::ServiceBlueprint, "service-blueprint", "service-blueprint-light";
    Notation::EventModeling, "event-model", "event-model-light";
    Notation::Tree, "tree", "tree-light";
    Notation::OrgChart, "org-chart", "org-chart-light";
    Notation::Pyramid, "pyramid", "pyramid-light";
    Notation::Venn, "venn", "venn-light";
    Notation::Treemap, "treemap", "treemap-light";
    Notation::Fishbone, "fishbone", "fishbone-light";
    Notation::Flywheel, "loop", "loop-light";
    Notation::Timeline, "timeline", "timeline-light";
    Notation::Gantt, "gantt", "gantt-light";
    Notation::ScheduleNetwork, "schedule-network", "schedule-network-light";
    Notation::Kanban, "kanban", "kanban-light";
    Notation::StoryMap, "story-map", "story-map-light";
    Notation::Steps, "steps", "steps-light";
    Notation::GitGraph, "git-graph", "git-graph-light";
    Notation::UserJourney, "user-journey", "user-journey-light";
    Notation::Bar, "bar", "bar-light";
    Notation::Line, "line", "line-light";
    Notation::Scatter, "scatter", "scatter-light";
    Notation::Radar, "radar", "radar-light";
    Notation::Polar, "polar", "polar-light";
    Notation::Waterfall, "waterfall", "waterfall-light";
    Notation::Heatmap, "heatmap", "heatmap-light";
    Notation::Sankey, "sankey", "sankey-light";
    Notation::UnitGrid, "unit-grid", "unit-grid-light";
    Notation::Quadrant, "quadrant", "quadrant-light";
    Notation::Wardley, "wardley", "wardley-light";
    Notation::Exploded, "exploded", "exploded-light";
    Notation::Plan, "plan", "plan-light";
    // #63 creation: the toolbox; a quicklink menu open; after three creations, each laid out again.
    @ "create" => |s: &mut Gallery| s.load_editable();
    @ "create-quicklink" => |s: &mut Gallery| {
        s.load_editable();
        s.quick_from("Orders service");
    };
    @ "create-after" => |s: &mut Gallery| {
        s.load_editable();
        s.quick_from("Orders service");
        s.quick("SQL → new Store");
        s.quick_from("Orders service");
        s.quick("calls → new Service");
        s.arch.select(Some("data".into()));
        s.arch.create("store");
        s.proposed();
    };
    // Editing by id: Orders service selected, its id and fields in the inspector, renamed.
    @ "edit" => |s: &mut Gallery| {
        s.load_editable();
        s.arch.select(Some("orders".into()));
        s.arch.drafts.0[0] = rune::TextEdit::new("Order service");
        s.arch.set_field(0);
        s.proposed();
    };
    @ "create-light" => |s: &mut Gallery| {
        s.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
        s.load_editable();
        s.quick_from("Orders service");
    };
    // #237: the linked comparison, an element selected in it, the 16 concepts, another domain.
    @ "study-light" => |s: &mut Gallery| s.load_study(licensing::study(), "", "replace-18");
    @ "study-selected-light" => |s: &mut Gallery| {
        s.load_study(licensing::study(), "", "replace-20");
        s.study_mut().arch.select(Some("hiring".into()));
        s.selection_changed();
    };
    @ "study-feedback-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c01-feedback", "replace-18");
    @ "study-emergence-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c02-emergence", "replace-18");
    @ "study-self-organisation-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c03-self-organisation", "replace-18");
    @ "study-levers-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c04-levers-and-hubs", "replace-18");
    @ "study-non-linearity-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c05-non-linearity", "replace-18");
    @ "study-stability-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c06-domains-of-stability", "replace-18");
    @ "study-adaptation-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c07-adaptation", "replace-18");
    @ "study-path-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c08-path-dependency", "replace-18");
    @ "study-tipping-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c09-tipping-points", "replace-18");
    @ "study-change-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c10-change-over-time", "replace-18");
    @ "study-open-system-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c11-open-system", "replace-18");
    @ "study-spread-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c12-unpredictability", "replace-18");
    @ "study-unknowns-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c13-unknowns", "replace-18");
    @ "study-control-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c14-distributed-control", "replace-18");
    @ "study-nested-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c15-nested-systems", "replace-18");
    @ "study-scales-light" => |s: &mut Gallery| s.load_study(licensing::study(), "c16-multiple-scales", "replace-18");
    @ "study-structure-sheet-light" => |s: &mut Gallery| s.load_study(licensing::study(), "sheet-structure", "replace-18");
    @ "study-dynamics-sheet-light" => |s: &mut Gallery| s.load_study(licensing::study(), "sheet-dynamics", "replace-18");
    @ "study-decisions-sheet-light" => |s: &mut Gallery| s.load_study(licensing::study(), "sheet-decisions", "replace-18");
    @ "study-evidence-sheet-light" => |s: &mut Gallery| s.load_study(licensing::study(), "sheet-evidence", "replace-18");
    @ "study-reservoir-sheet-light" => |s: &mut Gallery| s.load_study(reservoir::study(), "sheet-reservoir", "restricted");
    @ "study-reservoir-light" => |s: &mut Gallery| s.load_study(reservoir::study(), "", "restricted");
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
        assert_eq!(SCENES.len(), 131);
        for (name, f) in SCENES {
            let mut s = init();
            f(&mut s);
            if s.host.is_none() && s.study.is_none() {
                assert_eq!(key(s.notation), name.trim_end_matches("-light"), "{name}");
            }
            // A fixture is within budget; creating may take it over, which shows as a note.
            assert!(s.arch().figure.notes.is_empty() || s.host.is_some(), "{name}: {:?}", s.arch().figure.notes);
            assert_eq!(s.look.theme == ThemeId::EnterpriseLight, name.ends_with("-light"));
            let rt = runtime(s);
            let named = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("arch-") || k.starts_with("wire-"))).count();
            assert!(named > 0, "{name} draws elements");
        }
    }

    /// Through Rune: dragging the background pans (the delta is wider than the view), and a
    /// press on empty space that does not move clears the selection.
    #[test]
    fn dragging_the_background_pans_and_a_click_clears() {
        let mut rt = runtime(Gallery::new(Notation::Delta, Look::default()));
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("architecture")).expect("the drawing");
        let (x, y) = (e.rect[0] + 12.0, e.rect[1] + 12.0);
        rt.update(|s, _| s.arch.select(Some("after/queue".into())));
        let pan = rt.state.arch.view.pan;
        rt.pointer_down(x + 200.0, y);
        rt.pointer_move(x + 170.0, y + 1.0);
        rt.pointer_move(x + 140.0, y + 2.0);
        rt.pointer_up(x + 140.0, y + 2.0);
        rt.frame(1.0 / 60.0);
        let moved = rt.state.arch.view.pan;
        assert!((moved.x - pan.x + 60.0).abs() < 1.0, "{pan:?} -> {moved:?}");
        assert_eq!(rt.state.arch.selected.as_deref(), Some("after/queue"), "a drag keeps the selection");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(2.0 / 60.0);
        assert_eq!(rt.state.arch.selected, None);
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

    fn press(rt: &mut Runtime<Gallery>, key: &str) {
        let el = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key}"));
        let (x, y) = (el.rect[0] + el.rect[2] / 2.0, el.rect[1] + el.rect[3] / 2.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(rt.state.arch.view.zoom as f64);
    }

    fn hit_key(rt: &mut Runtime<Gallery>, k: Key) {
        rt.key(KeyEvent { key: k, mods: rune::Mods::default() });
        rt.frame(rt.state.arch.view.zoom as f64 + 0.5);
    }

    /// Drags the centre of element `from` to the centre of element `to`, in steps.
    fn drag(rt: &mut Runtime<Gallery>, from: &str, to: &str) {
        let at = |rt: &Runtime<Gallery>, k: &str| rt.elements().into_iter().find(|e| e.key.as_deref() == Some(k)).map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0)).unwrap_or_else(|| panic!("no element {k}"));
        let ((x0, y0), (x1, y1)) = (at(rt, from), at(rt, to));
        rt.pointer_down(x0, y0);
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            rt.pointer_move(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            rt.frame(0.1 * i as f64);
        }
        rt.pointer_up(x1, y1);
        rt.frame(1.0);
    }

    /// Through Rune, every element and link edited by its id (Dafrion's rule): the inspector
    /// names the id; typing a new name and Return renames; dragging a service onto the data zone
    /// is refused with the reason and changes nothing, onto a new service zone moves it; the
    /// Delete key deletes a selected link, and the inspector's Delete an element with its links.
    #[test]
    fn the_inspector_drag_and_delete_edit_by_id() {
        let mut rt = runtime(Gallery::editable(Look::default()));
        press(&mut rt, "arch-orders");
        let id = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("inspector-id")).and_then(|e| e.text.or(e.label)).unwrap_or_default();
        assert!(id.contains("orders"), "{id:?}");
        press(&mut rt, "field-0");
        hit_key(&mut rt, Key::End);
        for _ in 0.."Orders service".len() {
            hit_key(&mut rt, Key::Backspace);
        }
        hit_key(&mut rt, Key::Text("Order service".into()));
        hit_key(&mut rt, Key::Enter);
        let host = |rt: &Runtime<Gallery>| rt.state.host.as_ref().unwrap().landscape.clone();
        assert_eq!(host(&rt).component("orders").unwrap().name, "Order service");
        assert!(rt.state.arch.figure.block("orders").unwrap().name.starts_with("Order service"), "drawn from the new revision");
        assert_eq!(rt.state.arch.selected.as_deref(), Some("orders"), "the selection follows the id");

        let revision = rt.state.host.as_ref().unwrap().revision;
        drag(&mut rt, "arch-catalog", "arch-data");
        assert_eq!(host(&rt).component("catalog").unwrap().scope.as_deref(), Some("app"));
        assert_eq!(rt.state.host.as_ref().unwrap().revision, revision, "refused: nothing changed");
        let notice = rt.state.arch.notice.clone().unwrap_or_default();
        assert!(notice.contains("Refused: a service cannot go in Data"), "{notice}");

        rt.update(|s, _| s.arch.select(None));
        rt.frame(2.0);
        press(&mut rt, "tool-service-zone");
        let zone = rt.state.arch.selected.clone().expect("the new zone is selected");
        drag(&mut rt, "arch-catalog", &format!("arch-{zone}"));
        assert_eq!(host(&rt).component("catalog").unwrap().scope.as_deref(), Some(zone.as_str()), "{:?}", rt.state.arch.notice);

        press(&mut rt, "wire-l1");
        assert_eq!(rt.state.arch.selected.as_deref(), Some("l1"));
        hit_key(&mut rt, Key::Delete);
        assert!(!host(&rt).links.iter().any(|k| k.id == "l1"), "{:?}", rt.state.arch.notice);

        press(&mut rt, "arch-orders");
        press(&mut rt, "delete");
        let l = host(&rt);
        assert!(l.component("orders").is_none() && !l.links.iter().any(|k| k.from == "orders" || k.to == "orders"), "{:?} {:?}", rt.state.arch.selected, rt.state.arch.notice);
        assert_eq!(rt.state.arch.selected, None, "the deleted element is no longer selected");
    }

    /// Apply with two fields edited sends both: the first answer's new revision does not reset
    /// the second field before it is sent.
    #[test]
    fn apply_sends_every_edited_field() {
        let mut rt = runtime(Gallery::editable(Look::default()));
        press(&mut rt, "arch-orders");
        rt.update(|s, _| {
            s.arch.drafts.0[0] = rune::TextEdit::new("Order service");
            s.arch.drafts.0[2] = rune::TextEdit::new("Rust · gRPC");
        });
        press(&mut rt, "apply");
        let c = rt.state.host.as_ref().unwrap().landscape.component("orders").cloned().unwrap();
        assert_eq!((c.name.as_str(), c.note.as_str()), ("Order service", "Rust · gRPC"), "{:?}", rt.state.arch.notice);
    }

    /// Through Rune, undo: the button and Ctrl+Z each propose the inverse of the last accepted
    /// edit, newest first; a deleted element comes back with its links and is selected, a
    /// rename and a move are put back, and with nothing left the button is disabled.
    #[test]
    fn undo_puts_back_each_edit_newest_first() {
        let mut rt = runtime(Gallery::editable(Look::default()));
        let original = rt.state.host.as_ref().unwrap().landscape.clone();
        let host = |rt: &Runtime<Gallery>| rt.state.host.as_ref().unwrap().landscape.clone();
        let undo_label = |rt: &Runtime<Gallery>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("undo")).and_then(|e| e.label).unwrap_or_default();
        assert!(undo_label(&rt).contains("nothing to undo"));
        press(&mut rt, "arch-orders");
        rt.update(|s, _| s.arch.drafts.0[0] = rune::TextEdit::new("Order service"));
        press(&mut rt, "apply");
        press(&mut rt, "tool-service-zone");
        let zone = rt.state.arch.selected.clone().unwrap();
        drag(&mut rt, "arch-catalog", &format!("arch-{zone}"));
        press(&mut rt, "arch-orders");
        press(&mut rt, "delete");
        assert!(host(&rt).component("orders").is_none());

        press(&mut rt, "undo");
        let l = host(&rt);
        assert_eq!(l.component("orders").unwrap().name, "Order service", "the deleted service is back");
        assert_eq!(l.links.iter().filter(|k| k.from == "orders" || k.to == "orders").count(), 2, "with its links");
        assert_eq!(rt.state.arch.selected.as_deref(), Some("orders"), "and selected");
        assert!(rt.state.arch.notice.as_deref().unwrap().starts_with("Undo: Restore Order service and its 2 links"));
        press(&mut rt, "arch-catalog");
        rt.key(KeyEvent { key: Key::Text("z".into()), mods: rune::Mods { cmd: true, ctrl: true, ..rune::Mods::default() } });
        rt.frame(9.0);
        assert_eq!(host(&rt).component("catalog").unwrap().scope.as_deref(), Some("app"), "Ctrl+Z moved it back");
        press(&mut rt, "undo");
        press(&mut rt, "undo");
        assert_eq!(host(&rt), original, "everything undone");
        assert!(undo_label(&rt).contains("nothing to undo"));
    }

    /// Through Rune: select a service, open its quicklink, pick "SQL → new Store": the host
    /// accepts, the figure is laid out again, and the new store is drawn, in the data zone,
    /// selected. The toolbox then adds a service; a kind with nowhere to go stays disabled.
    #[test]
    fn quicklink_and_toolbox_create_only_valid_elements_and_relayout() {
        let mut rt = runtime(Gallery::editable(Look::default()));
        press(&mut rt, "arch-orders");
        assert_eq!(rt.state.arch.selected.as_deref(), Some("orders"));
        press(&mut rt, "quicklink");
        let menu: Vec<String> = rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("quick-"))).filter_map(|e| e.label.clone()).collect();
        assert!(menu.iter().any(|l| l.contains("SQL → new Store")) && !menu.iter().any(|l| l.contains("HTTPS")), "{menu:?}");
        let i = dionysus_visualization::canvas::quicklinks(&web_shop_metamodel(), &typed_web_shop(), "orders").iter().position(|q| q.label == "SQL → new Store").unwrap();
        let before = rt.state.arch.figure.clone();
        press(&mut rt, &format!("quick-{i}"));
        let host = rt.state.host.as_ref().unwrap();
        assert_eq!(host.revision.0, 2);
        assert_eq!(rt.state.arch.selected.as_deref(), Some("store-1"), "the new store is selected");
        let store = rt.state.arch.figure.block("store-1").expect("drawn");
        let zone = rt.state.arch.figure.block("data").unwrap();
        assert!(store.rect.x >= zone.rect.x && store.rect.x + store.rect.w <= zone.rect.x + zone.rect.w, "inside the data zone");
        assert_ne!(rt.state.arch.figure, before, "laid out again");
        assert!(rt.state.arch.notice.as_deref().unwrap().contains("Committed as revision 2"));
        // The toolbox, with the store selected: a service goes in the service zone.
        rt.frame(1.0);
        press(&mut rt, "tool-service");
        assert!(rt.state.host.as_ref().unwrap().landscape.component("service-1").is_some_and(|c| c.scope.as_deref() == Some("app")));
        // With no service zone, the service tool is disabled and pressing it creates nothing.
        rt.update(|s, _| {
            let mut l = s.host.as_ref().unwrap().landscape.clone();
            l.scopes.retain(|z| z.id != "app");
            l.components.retain(|c| c.scope.as_deref() != Some("app"));
            l.links.retain(|k| l.components.iter().any(|c| c.id == k.from) && l.components.iter().any(|c| c.id == k.to));
            let h = s.host.as_mut().unwrap();
            h.landscape = l.clone();
            h.revision.0 += 1;
            let r = h.revision;
            s.arch.adopt(r, l);
            s.arch.select(None);
        });
        rt.frame(2.0);
        let count = rt.state.host.as_ref().unwrap().landscape.components.len();
        press(&mut rt, "tool-service");
        assert_eq!(rt.state.host.as_ref().unwrap().landscape.components.len(), count);
        let label = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("tool-service")).and_then(|e| e.label).unwrap();
        assert!(label.contains("Not here: a service cannot go in the top level"), "{label}");
    }
}
