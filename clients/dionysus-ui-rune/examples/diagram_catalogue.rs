//! The diagram catalogue (#74) in one window: every diagram type the Dionysus Rune client
//! draws, grouped as the tracker groups them, each with its example fixture. Client only: no
//! server and no application behind it.
//!
//! `cargo run --example diagram_catalogue`. Pick a type in the sidebar, or step through them
//! with Previous and Next. On every diagram: Tab moves between elements and Return selects one
//! (its accessible name is shown), drag or the arrow keys pan, + and − zoom, 0 fits, "Show as
//! list" gives the text alternative, "Export SVG" writes `<type>.svg` to the current folder,
//! and Theme switches between the Dafrion dark and Enterprise Light looks.
//! "Data" switches every page between its built-in example and the Dafrion EuroCom reference
//! twin as Dafrion Core drew it ([`eurocom`]); a type EuroCom cannot show says why instead.
//! Headless: `-- --scene KEY --snap out.png`, KEY a type's key (`flowchart`, `swimlane`,
//! `gantt`, `sankey`, …, `uml`, `er`), or `eurocom-KEY` for its EuroCom drawing, as listed in
//! [`SCENES`]. The two example system dynamics studies (#237) are pages after the types.

#![forbid(unsafe_code)]

#[path = "eurocom/mod.rs"]
mod eurocom;

use dionysus_theme::Look;
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::class_editor::{self, ClassEditor, HasClassEditor};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_ui_rune::study_view::{self, HasStudyView, StudyView};
use dionysus_visualization::architecture::Notation;
use dionysus_visualization::class::{ClassStyle, checkout, shop_entities};
use dionysus_visualization::decorate::{Decorate, Decorators, TypeText};
use dionysus_visualization::edit::Revision;
use dionysus_visualization::models;
use dionysus_visualization::study::{licensing, reservoir};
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
    /// A Dafrion-valid legacy (Sparx EA) EuroCom view, converted to the new engine: by index into
    /// [`eurocom::LEGACY`].
    Legacy(usize),
    /// An example system dynamics study (#237): by index into [`STUDIES`].
    Study(usize),
}

/// The sidebar group of the example studies, and their names.
const STUDY_GROUP: &str = "System dynamics";
const STUDIES: [&str; 2] = ["Municipal licensing", "Dry-year reservoir"];

/// The sidebar group of the converted legacy views.
const LEGACY_GROUP: &str = "EuroCom legacy views";

impl Page {
    fn name(self) -> String {
        match self {
            Page::Figure(n) => capitalised(n.word()),
            Page::Uml => "UML class".into(),
            Page::Er => "ER data model".into(),
            Page::Legacy(i) => eurocom::LEGACY[i].0.into(),
            Page::Study(i) => STUDIES[i].into(),
        }
    }

    fn group(self) -> &'static str {
        match self {
            Page::Figure(n) => n.group(),
            Page::Legacy(_) => LEGACY_GROUP,
            Page::Study(_) => STUDY_GROUP,
            _ => "Models and dependencies",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Page::Figure(n) => n.key(),
            Page::Uml => "uml",
            Page::Er => "er",
            Page::Legacy(_) => "architecture",
            Page::Study(_) => "line",
        }
    }

    fn issue(self) -> u32 {
        match self {
            Page::Figure(n) => n.issue(),
            Page::Uml => 98,
            Page::Er => 97,
            // The catalogue's own tracker issue.
            Page::Legacy(_) => 74,
            Page::Study(_) => 237,
        }
    }

    /// How the sidebar and stepper name its origin: the tracker issue, or the legacy file.
    fn origin(self) -> String {
        match self {
            Page::Legacy(i) => format!("legacy view {}", eurocom::LEGACY[i].1),
            _ if self.issue() == 0 => "added after the tracker".into(),
            _ => format!("issue #{}", self.issue()),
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

/// The catalogue's types, then the example studies and the converted legacy EuroCom views.
fn all_pages() -> Vec<Page> {
    let mut v = pages();
    v.extend((0..STUDIES.len()).map(Page::Study));
    v.extend((0..eurocom::LEGACY.len()).map(Page::Legacy));
    v
}

struct Catalogue {
    look: Look,
    page: Page,
    arch: ArchitectureView,
    editor: ClassEditor,
    /// The study of a [`Page::Study`].
    study: Option<StudyView>,
    size: (f32, f32),
    /// Show the EuroCom twin instead of the built-in examples.
    eurocom: bool,
    /// Why the page has no EuroCom drawing.
    gap: Option<String>,
    /// Each EuroCom diagram's decorator settings, where the reader changed them from the rule.
    decorators: Vec<(Page, Decorators)>,
}

impl HasArchitectureView for Catalogue {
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
}

impl HasStudyView for Catalogue {
    fn study_mut(&mut self) -> &mut StudyView {
        self.study.as_mut().expect("only the study's own controls ask for it")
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

fn figure_view(n: Notation, size: (f32, f32), euro: bool, d: Decorators) -> Result<ArchitectureView, String> {
    let f = if euro { eurocom::native_with(n, d).unwrap_or_else(|| Err(eurocom::native_gap(n.key()).unwrap_or_default()))? } else { models::example(n).expect("every catalogue fixture is well formed") };
    let mut a = ArchitectureView::new(f, size);
    a.export_name = if euro { format!("eurocom-{}", n.key()) } else { n.key().into() };
    Ok(a)
}

/// Read-only: no palette, so nothing is proposed.
fn class_view(page: Page, size: (f32, f32), euro: bool) -> ClassEditor {
    let style = if page == Page::Er { ClassStyle::Er } else { ClassStyle::Uml };
    let model = match (euro, page) {
        (true, Page::Er) => eurocom::classes("er"),
        (true, _) => eurocom::classes("uml"),
        _ => None,
    };
    let model = model.unwrap_or_else(|| if page == Page::Er { shop_entities() } else { checkout() });
    ClassEditor::new(model, Revision(1), None, size, None).with_style(style)
}

impl Catalogue {
    fn new() -> Catalogue {
        let first = Notation::Flowchart;
        Catalogue { look: Look::default(), page: Page::Figure(first), arch: figure_view(first, SIZE, false, Decorators::default()).expect("built-in example"), editor: class_view(Page::Uml, SIZE, false), study: None, size: SIZE, eurocom: false, gap: None, decorators: Vec::new() }
    }

    fn show(&mut self, page: Page) {
        self.page = page;
        self.gap = None;
        self.study = None;
        match page {
            Page::Study(i) => self.study = Some(StudyView::new(if i == 0 { licensing::study() } else { reservoir::study() }, self.size).expect("the example studies add up")),
            Page::Figure(n) => match figure_view(n, self.size, self.eurocom, self.decorators()) {
                Ok(a) => self.arch = a,
                Err(why) => self.gap = Some(why),
            },
            Page::Legacy(i) => match eurocom::legacy_with(i, self.decorators()) {
                Ok(f) => {
                    let mut a = ArchitectureView::new(f, self.size);
                    a.export_name = format!("eurocom-legacy-{}", i + 1);
                    self.arch = a;
                }
                Err(why) => self.gap = Some(why),
            },
            _ => self.editor = class_view(page, self.size, self.eurocom),
        }
    }

    /// The shown diagram's decorator settings: the rule unless the reader changed them.
    fn decorators(&self) -> Decorators {
        self.decorators.iter().find(|(p, _)| *p == self.page).map_or_else(Decorators::default, |(_, d)| *d)
    }

    /// Whether the shown page is a EuroCom diagram, whose elements have DAF types.
    fn typed_page(&self) -> bool {
        self.gap.is_none() && (matches!(self.page, Page::Legacy(_)) || (self.eurocom && matches!(self.page, Page::Figure(_))))
    }

    /// Changes the shown diagram's settings and redraws it; the view's zoom and pan are kept.
    fn set_decorators(&mut self, change: impl FnOnce(&mut Decorators)) {
        let mut d = self.decorators();
        change(&mut d);
        self.decorators.retain(|(p, _)| *p != self.page);
        if d != Decorators::default() {
            self.decorators.push((self.page, d));
        }
        let a = &self.arch;
        let kept = (a.view, a.selected.clone(), a.as_list, a.hide_labels, a.hide_legend, a.colour_by_type);
        self.show(self.page);
        let a = &mut self.arch;
        (a.view, a.selected, a.as_list, a.hide_labels, a.hide_legend, a.colour_by_type) = kept;
    }

    fn page_key(&self) -> &'static str {
        self.page.key()
    }

    fn set_eurocom(&mut self, on: bool) {
        self.eurocom = on;
        self.show(self.page);
    }

    /// The page `step` away in sidebar order, wrapping round.
    fn step(&mut self, step: isize) {
        let all = all_pages();
        let at = all.iter().position(|p| *p == self.page).unwrap_or(0) as isize;
        self.show(all[(at + step).rem_euclid(all.len() as isize) as usize]);
    }

    /// The diagram takes the main column's width and the window's height under the header; its
    /// legend is inside it.
    fn resize(&mut self, rect: [f32; 4]) {
        let size = ((rect[2] - 48.0).max(MIN.0), (rect[3] - 260.0).max(MIN.1));
        if size != self.size {
            self.size = size;
            self.arch.size = size;
            self.arch.fit();
            if let Some(v) = &mut self.study {
                v.resize(size);
            }
            self.editor.size = size;
            self.editor.fit();
        }
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The shown diagram's two decorator switches: icons and type names. Each says what the rule
/// (Auto) decided for this diagram, and a press steps to the next choice.
fn decorator_bar(s: &Catalogue, k: &Skin) -> El {
    let d = s.decorators();
    let f = &s.arch.figure;
    let shown = !f.decorations.is_empty();
    let icons = match d.show {
        Decorate::Auto if shown => format!("Icons: auto, shown ({} types)", f.types.len()),
        Decorate::Auto => "Icons: auto, off (one type)".to_owned(),
        Decorate::Always => "Icons: always".to_owned(),
        Decorate::Never => "Icons: never".to_owned(),
    };
    let names = match d.type_text {
        TypeText::Auto if shown => "Type names: auto, hidden under icons".to_owned(),
        TypeText::Auto => "Type names: auto, shown".to_owned(),
        TypeText::Show => "Type names: always".to_owned(),
        TypeText::Hide => "Type names: never".to_owned(),
    };
    row()
        .gap(k.s(8.0))
        .center_y()
        .child(
            Button::new(icons)
                .variant(ButtonVariant::Outline)
                .on_press(|s: &mut Catalogue| s.set_decorators(|d| d.show = match d.show { Decorate::Auto => Decorate::Always, Decorate::Always => Decorate::Never, Decorate::Never => Decorate::Auto }))
                .build(k)
                .press_on_return()
                .key("icons"),
        )
        .child(
            Button::new(names)
                .variant(ButtonVariant::Outline)
                .on_press(|s: &mut Catalogue| s.set_decorators(|d| d.type_text = match d.type_text { TypeText::Auto => TypeText::Show, TypeText::Show => TypeText::Hide, TypeText::Hide => TypeText::Auto }))
                .build(k)
                .press_on_return()
                .key("type-names"),
        )
        .child(text("Auto: icons where a diagram mixes types; the type name in text only where no icon says it.").font(k.ty.small).color(k.c.text_weak))
}

fn view(s: &Catalogue, cx: &mut Cx<Catalogue>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let all = all_pages();
    let mut nav = col().gap(k.s(2.0));
    for g in GROUPS.into_iter().chain([STUDY_GROUP, LEGACY_GROUP]) {
        nav = nav.child(text(g.to_uppercase()).font(k.ty.small_medium).color(k.c.text_weak).role("heading"));
        for p in all.iter().copied().filter(|p| p.group() == g) {
            let on = p == s.page;
            nav = nav.child(
                Button::new(p.name())
                    .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
                    .on_press(move |s: &mut Catalogue| s.show(p))
                    .build(k)
                    .press_on_return()
                    .label(format!("{}, {}{}", p.name(), p.origin(), if on { ", shown" } else { "" })),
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
        .child(text(format!("{} types · {} legacy views", pages().len(), eurocom::LEGACY.len())).font(k.ty.small).color(k.c.text_weak))
        .child(Button::new(format!("Theme: {}", s.look.name())).variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.look = s.look.next()).build(k).press_on_return().key("theme"))
        .child(Button::new(if s.eurocom { "Data: EuroCom twin" } else { "Data: built-in examples" }).variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.set_eurocom(!s.eurocom)).build(k).press_on_return().key("data"))
        .child(nav);
    let index = all.iter().position(|p| *p == s.page).unwrap_or(0) + 1;
    let stepper = row()
        .gap(k.s(8.0))
        .center_y()
        .child(Button::new("Previous").variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.step(-1)).build(k).press_on_return().key("previous"))
        .child(Button::new("Next").variant(ButtonVariant::Outline).on_press(|s: &mut Catalogue| s.step(1)).build(k).press_on_return().key("next"))
        .child(text(format!("{index} of {} · {} · {}", all.len(), s.page.group(), s.page.origin())).font(k.ty.small).color(k.c.text_weak));
    let body = match (s.page, &s.gap) {
        (Page::Study(_), _) => col().gap(k.s(12.0)).children(s.study.as_ref().map(|v| study_view::view::<Catalogue>(v, k))),
        (Page::Figure(_) | Page::Legacy(_), Some(why)) => col().gap(k.s(12.0)).child(text(format!("{}: no EuroCom drawing", s.page.name())).font(k.ty.body_medium).color(k.c.text_strong).role("heading").key("title")).child(text(why.clone()).font(k.ty.small).color(k.c.text_weak).key("gap")),
        (Page::Figure(_) | Page::Legacy(_), None) => {
            let f = &s.arch.figure;
            let label = format!("{} diagram: {}, {} elements, {} connections", capitalised(f.notation.word()), f.title, f.blocks.len(), f.wires.len());
            col()
                .gap(k.s(12.0))
                .child(text(if matches!(s.page, Page::Legacy(_)) { f.title.clone() } else { format!("{}: {}", s.page.name(), f.title) }).font(k.ty.body_medium).color(k.c.text_strong).role("heading").key("title"))
                .children(match s.page { Page::Legacy(i) => Some(eurocom::legacy_provenance(i)), _ => s.eurocom.then(|| eurocom::provenance(s.page_key())).flatten() }.map(|p| text(p).font(k.ty.small).color(k.c.text_weak).key("provenance")))
                .child(architecture_view::toolbar::<Catalogue>(&s.arch, k))
                .children(s.typed_page().then(|| decorator_bar(s, k)))
                .child(architecture_view::main::<Catalogue>(&s.arch, k, label))
        }
        (_, _) => {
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

/// Each type twice: its built-in example as KEY, and its EuroCom drawing as `eurocom-KEY`.
macro_rules! scenes {
    ($($name:literal => $page:expr;)*) => { &[$(($name, |s: &mut Catalogue| s.show($page)), (concat!("eurocom-", $name), |s: &mut Catalogue| { s.eurocom = true; s.show($page) }),)*] };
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
    "stock-flow" => Page::Figure(Notation::StockFlow);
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

macro_rules! legacy_scenes {
    ($($i:literal)*) => { [$(|s: &mut Catalogue| s.show(Page::Legacy($i)),)*] };
}

/// One scene per legacy view; the count is checked against [`eurocom::LEGACY`] in the tests.
const LEGACY_SCENES: [Scene; 36] = legacy_scenes!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35);

fn main() {
    // Each legacy view as `eurocom-legacy-N` (1-based), after the catalogue's own scenes.
    let legacy = (0..eurocom::LEGACY.len()).map(|i| (&*Box::leak(format!("eurocom-legacy-{}", i + 1).into_boxed_str()), LEGACY_SCENES[i]));
    let scenes: &'static [(&'static str, Scene)] = Box::leak(SCENES.iter().copied().chain(legacy).collect::<Vec<_>>().into_boxed_slice());
    let spec = AppSpec { scenes, ..AppSpec::new("Dionysus diagram catalogue", (1280.0, 900.0), Catalogue::new, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    /// All 52 types of the tracker and the stock and flow diagram added after it (issue 0), each
    /// once, each with a scene of its key, in sidebar order.
    #[test]
    fn every_type_is_listed_once_with_its_scene() {
        let all = pages();
        assert_eq!(all.len(), 53);
        let issues: std::collections::BTreeSet<u32> = all.iter().map(|p| p.issue()).filter(|i| *i != 0).collect();
        assert_eq!(issues, (81..=132).collect(), "issues #81 to #132, each once");
        assert_eq!(SCENES.len(), 2 * all.len());
        for ((name, f), p) in SCENES.iter().step_by(2).zip(&all) {
            let mut s = Catalogue::new();
            f(&mut s);
            assert_eq!(s.page, *p, "{name} is in sidebar order");
            if let Page::Figure(n) = p {
                assert_eq!(n.key(), *name);
            }
        }
    }

    /// EuroCom: every type either draws the captured Core preview natively or says why not.
    /// Every native element and relationship refers to a model IRI Core drew, in its recorded
    /// direction, so nothing is invented; elements the native snapshot keeps only as text are
    /// counted, not hidden. `--nocapture` prints the coverage the acceptance report quotes.
    #[test]
    fn eurocom_pages_show_daf_type_icons_only_where_types_mix() {
        use std::collections::BTreeSet;
        let mut mixed = Vec::new();
        let figures = Notation::ALL.iter().filter_map(|n| eurocom::native(*n)).chain((0..eurocom::LEGACY.len()).map(|i| Some(eurocom::legacy(i))).flatten());
        for f in figures {
            let f = f.unwrap();
            let kinds: BTreeSet<usize> = f.decorations.iter().map(|d| d.kind).collect();
            // Decorated only when two or more types are drawn, and every type so drawn has its icon
            // and its name in the legend.
            assert!(f.decorations.is_empty() || kinds.len() >= 2, "{}: {kinds:?}", f.title);
            for t in &f.types {
                assert!(matches!(t.icon, dionysus_visualization::decorate::Icon::Vector { .. }), "{}: {} has no DAF 7 icon", f.title, t.kind);
                assert!(f.legend.iter().any(|(_, w)| *w == t.name), "{}: {} not in the legend", f.title, t.name);
            }
            // The icon says the type: the element's tag no longer repeats it.
            for d in &f.decorations {
                let t = &f.types[d.kind];
                let said = [t.kind.trim_start_matches('d'), t.name.as_str(), t.kind.as_str()].map(str::to_uppercase);
                assert!(f.block(&d.block).unwrap().runs.iter().all(|r| !said.contains(&r.text.trim().to_uppercase())), "{}: {} still says its type", f.title, d.block);
            }
            if !kinds.is_empty() {
                mixed.push(f.title.clone());
            }
        }
        assert!(!mixed.is_empty());
        // The legacy views draw application components only: no decorators.
        assert!(eurocom::legacy(0).unwrap().decorations.is_empty());
        eprintln!("decorated: {mixed:?}");
    }

    #[test]
    fn eurocom_pages_draw_core_facts_or_say_why() {
        use dionysus_visualization::architecture::Source;
        let mut drawn = 0;
        for n in Notation::ALL {
            let key = n.key();
            let Some(f) = eurocom::native(n) else {
                assert!(eurocom::native_gap(key).is_some_and(|w| !w.is_empty()), "{key}: no drawing and no reason");
                continue;
            };
            let f = f.unwrap_or_else(|e| panic!("{key}: {e}"));
            let c = eurocom::capture(key).expect("a drawing comes from a capture");
            let nodes: std::collections::BTreeSet<&str> = c.nodes.iter().map(|x| x.iri).collect();
            let mut refs = std::collections::BTreeSet::new();
            for b in &f.blocks {
                if let Source::Element(id) = &b.source {
                    // A current-state group is the asserted ApplicationType value, not an element.
                    if id.starts_with("group:") {
                        continue;
                    }
                    assert!(nodes.contains(id.as_str()), "{key}: {id} is not an element Core drew");
                    refs.insert(id.clone());
                }
            }
            // Gantt lane memberships are emitted from the model, not Core hits; Core shows them by row too.
            let links: std::collections::BTreeSet<&str> = c.links.iter().filter(|l| l.role != "lane").map(|l| l.iri).collect();
            let mut wired = std::collections::BTreeSet::new();
            for w in &f.wires {
                if let Source::Relationship(id) = &w.source {
                    assert!(links.contains(id.as_str()), "{key}: {id} is not a relationship Core drew");
                    wired.insert(id.as_str());
                    // A tree or org chart wire runs from the recorded source (the child) to its parent.
                    if matches!(key, "tree" | "org-chart") {
                        let l = c.links.iter().find(|l| l.iri == id).unwrap();
                        let (p, b) = (w.points[0], f.block(l.source).unwrap().rect);
                        assert!((p.y - b.y).abs() < 1.0 && (b.x..=b.x + b.w).contains(&p.x), "{key}: {id} does not start at its recorded source");
                    }
                }
            }
            let shows = |iri: &str| f.blocks.iter().filter(|b| b.source == Source::Element(iri.into())).map(|b| b.rect).collect::<Vec<_>>();
            let inside = |a: dionysus_visualization::Rect, b: dionysus_visualization::Rect| a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;
            // Hosting and containment are drawn by nesting: the target inside the source.
            let nested = |l: &eurocom::L| matches!(key, "deployment" | "nested") && shows(l.target).iter().any(|t| shows(l.source).iter().any(|s| inside(*t, *s)));
            // Venn membership is drawn by position: each member's mark lies wholly inside the circle of
            // every set it is recorded (member -> set) to belong to and wholly outside every other.
            let mut placed = std::collections::BTreeSet::new();
            if key == "venn" {
                let role = |iri: &str| c.nodes.iter().find(|x| x.iri == iri).unwrap().role;
                assert!(c.links.iter().all(|l| (role(l.source), role(l.target)) == ("member", "set")), "venn: a membership not recorded member -> set");
                for m in c.nodes.iter().filter(|x| x.role == "member") {
                    let [a] = shows(m.iri)[..] else { panic!("venn: {} is not one mark", m.iri) };
                    for s in c.nodes.iter().filter(|x| x.role == "set") {
                        let i = f.blocks.iter().find(|b| b.source == Source::Element(s.iri.into())).unwrap().id.trim_start_matches("name-").to_owned();
                        let ring = &f.wires.iter().find(|w| w.id == format!("set-{i}")).unwrap().points[1..];
                        let (cx, cy) = (ring.iter().map(|p| p.x).sum::<f32>() / ring.len() as f32, ring.iter().map(|p| p.y).sum::<f32>() / ring.len() as f32);
                        let rad = (ring[0].x - cx).hypot(ring[0].y - cy);
                        let ins = [(a.x, a.y), (a.x + a.w, a.y), (a.x, a.y + a.h), (a.x + a.w, a.y + a.h)].map(|(x, y)| (x - cx).hypot(y - cy) < rad);
                        let link = c.links.iter().find(|l| (l.source, l.target) == (m.iri, s.iri));
                        assert_eq!(ins, [link.is_some(); 4], "venn: {} and set {}", m.label, s.label);
                        placed.extend(link.map(|l| l.iri));
                    }
                }
            }
            let missing: Vec<&str> = c.links.iter().filter(|l| links.contains(l.iri) && !wired.contains(l.iri) && !nested(l) && !placed.contains(l.iri)).map(|l| l.iri).collect();
            // A deployment node's further hosting locations are wires with their IRI. An org chart draws all.
            assert!(missing.is_empty(), "{key}: Core-drawn relationships not drawn: {missing:?}");
            let rels = wired.len();
            // Budget notes are the renderer's advice on a busy selection, reported rather than hidden.
            println!("{key}: {} of {} elements and {rels} of {} relationships with source references; {} blocks; notes {:?}", refs.len(), nodes.len(), links.len(), f.blocks.len(), f.notes);
            drawn += 1;
        }
        for key in ["uml", "er"] {
            let m = eurocom::classes(key).expect("captured");
            assert!(!m.classes.is_empty() && !m.relations.is_empty(), "{key}");
            println!("{key}: {} classes, {} relations (class editor)", m.classes.len(), m.relations.len());
        }
        println!("{drawn} notations drawn natively from EuroCom");
        assert!(drawn > 0);
    }

    /// Every converted legacy view draws natively from exactly its own elements and relationships,
    /// with one scene each.
    #[test]
    fn legacy_views_draw_their_own_elements() {
        use dionysus_visualization::architecture::Source;
        assert_eq!(LEGACY_SCENES.len(), eurocom::LEGACY.len());
        for (i, (name, _, c)) in eurocom::LEGACY.iter().enumerate() {
            let f = eurocom::legacy(i).unwrap_or_else(|e| panic!("{name}: {e}"));
            let nodes: std::collections::BTreeSet<&str> = c.nodes.iter().map(|x| x.iri).collect();
            let drawn: std::collections::BTreeSet<&str> = f.blocks.iter().filter_map(|b| if let Source::Element(id) = &b.source { Some(id.as_str()) } else { None }).collect();
            assert_eq!(drawn, nodes, "{name}: every element, nothing else");
            let rels = f.wires.iter().filter(|w| matches!(&w.source, Source::Relationship(id) if c.links.iter().any(|l| l.iri == id))).count();
            assert_eq!(rels, c.links.len(), "{name}: every relationship");
            let mut s = Catalogue::new();
            LEGACY_SCENES[i](&mut s);
            assert_eq!(s.page, Page::Legacy(i));
            assert!(s.gap.is_none(), "{name}");
            println!("{name}: {} elements, {rels} relationships; notes {:?}", nodes.len(), f.notes);
        }
    }

    /// Every EuroCom diagram can turn icons and type names on or off; Auto is the rule (icons
    /// where types mix, type names only where no icon shows); a choice belongs to its diagram.
    #[test]
    fn each_eurocom_diagram_manages_its_icons_and_type_names() {
        let mut s = Catalogue::new();
        s.set_eurocom(true);
        // Deployment mixes locations and nodes: Auto shows icons and drops the type names.
        s.show(Page::Figure(Notation::Deployment));
        assert!(s.typed_page() && !s.arch.figure.decorations.is_empty());
        let tagged = |s: &Catalogue| s.arch.figure.blocks.iter().any(|b| b.runs.iter().any(|r| ["NODE", "LOCATION", "DEPLOYMENTNODE"].contains(&r.text.trim().to_uppercase().as_str())));
        assert!(!tagged(&s), "Auto: an icon says the type");
        s.set_decorators(|d| d.type_text = TypeText::Show);
        assert!(!s.arch.figure.decorations.is_empty() && tagged(&s), "type names shown beside the icons");
        s.set_decorators(|d| d.show = Decorate::Never);
        assert!(s.arch.figure.decorations.is_empty() && s.arch.figure.types.is_empty());
        // Another diagram keeps the rule; coming back restores this one's choice.
        s.show(Page::Legacy(0));
        assert_eq!(s.decorators(), Decorators::default());
        assert!(s.arch.figure.decorations.is_empty(), "one type: Auto shows no icons");
        s.set_decorators(|d| d.show = Decorate::Always);
        assert!(!s.arch.figure.decorations.is_empty(), "Always decorates a one-type diagram");
        s.set_decorators(|d| d.type_text = TypeText::Hide);
        s.show(Page::Figure(Notation::Deployment));
        assert_eq!(s.decorators(), Decorators { show: Decorate::Never, type_text: TypeText::Show });
        // Hide drops the type names even without icons; back to Auto forgets the choice.
        s.set_decorators(|d| d.type_text = TypeText::Hide);
        assert!(s.arch.figure.decorations.is_empty() && !tagged(&s));
        s.set_decorators(|d| *d = Decorators::default());
        assert!(!s.decorators.iter().any(|(p, _)| *p == Page::Figure(Notation::Deployment)));
        // Built-in examples have no DAF types: no switches.
        s.set_eurocom(false);
        assert!(!s.typed_page());
    }

    /// The EuroCom switch keeps the page and shows the reason where EuroCom has no drawing.
    #[test]
    fn data_switch_shows_eurocom_or_its_gap() {
        let mut s = Catalogue::new();
        s.show(Page::Figure(Notation::Architecture));
        s.set_eurocom(true);
        assert_eq!(s.page, Page::Figure(Notation::Architecture));
        assert!(s.gap.is_none() && s.arch.figure.title.starts_with("EuroCom"));
        s.show(Page::Figure(Notation::Sbgn));
        assert!(s.gap.as_deref().is_some_and(|g| g.starts_with("OUT_OF_SCOPE")));
        s.set_eurocom(false);
        assert!(s.gap.is_none());
    }

    /// Through Rune: every page draws named, focusable elements and is within its budget;
    /// Next steps through them all and back to the first.
    #[test]
    fn every_page_draws_and_next_wraps_round() {
        let mut rt = Runtime::new(Catalogue::new(), view, (1280.0, 900.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        let first = rt.state.page;
        for i in 0..all_pages().len() {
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
