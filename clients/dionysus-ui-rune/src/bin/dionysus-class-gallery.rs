//! DigitalRust #59: the class diagram editor gallery. A generic order-management model (no app
//! behind it) edited through the reusable [`class_editor`] widget, a read-only UML class diagram
//! using the whole relation vocabulary (#98), and a 100-class model for timing. An in-memory [`MemoryHost`] owns the model: it applies its own rules (a palette of
//! types; a part has one owner) and UML well-formedness, publishes revisions, refuses, or says
//! "stale". "Save and reopen" writes the host's model and this view's pins as text and reads
//! both back, as closing and opening the document would.
//! `cargo run --bin dionysus-class-gallery`; headless: `-- --scene NAME --snap out.png`;
//! frame timing in a real window: `-- --bench`.

#![forbid(unsafe_code)]

use std::sync::Mutex;

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::class_editor::{self, ClassEditor, HasClassEditor};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::class::{ClassEdit, ClassModel, ClassStyle, MemoryHost, checkout, shop_entities, order_management, order_palette, order_rule, stress_classes};
use dionysus_visualization::edit::{HostAnswer, ProposalId};
use dionysus_visualization::select::Mods;
use dionysus_visualization::{EdgeKind, Item};
use rune::{AppSpec, Cx, El, FrameEncoded, FrameOutcome, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

const SIZE: (f32, f32) = (720.0, 560.0);
const SEED: u64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixture {
    Order,
    /// Read-only: no palette, so the editor proposes nothing.
    Uml,
    /// The shop's data model as an ER diagram (#97): the same class engine, read-only.
    Er,
    Stress100,
}

const FIXTURES: [(Fixture, &str); 4] = [(Fixture::Order, "Order management"), (Fixture::Uml, "UML class, read-only"), (Fixture::Er, "ER data model, read-only"), (Fixture::Stress100, "Stress 100 classes")];

/// A host that allows anything well-formed: the stress model has no house rules.
fn no_rule(_: &ClassModel, _: &ClassEdit) -> Result<(), String> {
    Ok(())
}

struct Gallery {
    look: Look,
    fixture: Fixture,
    host: MemoryHost,
    editor: ClassEditor,
    panels: bool,
    /// The last "Save and reopen": the model text and the presentation text.
    saved: Option<(String, String)>,
    /// Pan direction while benchmarking; `None` otherwise.
    bench: Option<f32>,
}

impl HasClassEditor for Gallery {
    fn editor(&self) -> &ClassEditor {
        &self.editor
    }

    fn editor_mut(&mut self) -> &mut ClassEditor {
        &mut self.editor
    }
}

impl Gallery {
    fn new(fixture: Fixture) -> Gallery {
        let (model, rule) = match fixture {
            Fixture::Order => (order_management(), order_rule as fn(&ClassModel, &ClassEdit) -> Result<(), String>),
            Fixture::Uml => (checkout(), no_rule as fn(&ClassModel, &ClassEdit) -> Result<(), String>),
            Fixture::Er => (shop_entities(), no_rule as fn(&ClassModel, &ClassEdit) -> Result<(), String>),
            Fixture::Stress100 => (stress_classes(100, SEED), no_rule as fn(&ClassModel, &ClassEdit) -> Result<(), String>),
        };
        let host = MemoryHost::new(model, rule);
        let palette = (!matches!(fixture, Fixture::Uml | Fixture::Er)).then(order_palette);
        let style = if fixture == Fixture::Er { ClassStyle::Er } else { ClassStyle::Uml };
        let mut editor = ClassEditor::new(host.model.clone(), host.revision, palette, SIZE, None).with_style(style);
        editor.export_name = match fixture {
            Fixture::Order => "order-management".into(),
            Fixture::Uml => "uml-checkout".into(),
            Fixture::Er => "er-shop".into(),
            Fixture::Stress100 => "stress-100-classes".into(),
        };
        Gallery { look: Look::default(), fixture, host, editor, panels: true, saved: None, bench: None }
    }

    fn load(&mut self, fixture: Fixture) {
        let (look, panels) = (self.look, self.panels);
        *self = Gallery { look, panels, ..Gallery::new(fixture) };
    }

    /// The host answers every waiting proposal, oldest first; each accepted one publishes a
    /// revision the editor adopts before the next is answered.
    fn answer_waiting(&mut self) {
        let ids: Vec<ProposalId> = self.editor.proposals.waiting().map(|(id, _)| id).collect();
        for id in ids {
            // An earlier answer's refresh may have marked this one stale.
            let Some(e) = self.editor.proposals.get(id).filter(|e| e.answer.is_none()) else { continue };
            let dionysus_visualization::edit::Proposal::Class { edit, .. } = e.proposal.clone() else { continue };
            let answer = self.host.answer(&edit, e.at);
            let accepted = matches!(answer, HostAnswer::Accepted { .. });
            self.editor.answer(id, answer);
            if accepted {
                self.editor.adopt(self.host.revision, self.host.model.clone());
            }
        }
    }

    /// Someone else changes the class the oldest waiting proposal touches (else the primary
    /// class, else the first): they make it abstract or concrete, so the stale path shows.
    fn change_elsewhere(&mut self) {
        let waiting = self.editor.proposals.waiting().find_map(|(_, e)| match &e.proposal {
            dionysus_visualization::edit::Proposal::Class { edit, .. } => edit.touches().into_iter().find_map(|t| match t {
                dionysus_visualization::edit::ItemId::Node(id) => Some(id),
                dionysus_visualization::edit::ItemId::Edge(_) => None,
            }),
            _ => None,
        });
        let primary = self.editor.primary_class().map(|c| c.id.clone());
        let Some(id) = waiting.or(primary).or_else(|| self.host.model.classes.first().map(|c| c.id.clone())) else { return };
        let Some(c) = self.host.model.class(&id) else { return };
        let edit = ClassEdit::SetAbstract { class: id, is_abstract: !c.is_abstract };
        if self.host.change_elsewhere(&edit).is_ok() {
            self.editor.adopt(self.host.revision, self.host.model.clone());
        }
    }

    /// Writes the host's model and this view's presentation as text, then opens both again from
    /// that text alone: a new host and a new editor. Waiting proposals do not survive a close.
    fn save_and_reopen(&mut self) {
        let (model, presentation) = (self.host.model.to_text(), self.editor.presentation_text());
        let reopened = match ClassModel::from_text(&model) {
            Ok(m) => m,
            Err(e) => {
                self.editor.notice = Some(format!("Could not reopen: {e}."));
                return;
            }
        };
        let (rule, size, name) = (self.host.rule, self.editor.size, self.editor.export_name.clone());
        let revision = self.host.revision;
        self.host = MemoryHost::new(reopened, rule);
        self.host.revision = revision;
        let mut editor = ClassEditor::new(self.host.model.clone(), revision, self.editor.palette.clone(), size, None);
        editor.export_name = name;
        editor.load_presentation(&presentation);
        editor.view = self.editor.view;
        let same = self.host.model.to_text() == model;
        editor.notice = Some(format!("Saved and reopened at revision {}: {} classes, {} relations{}.", revision.0, self.host.model.classes.len(), self.host.model.relations.len(), if same { ", the same model" } else { ", but the text differs" }));
        self.editor = editor;
        self.saved = Some((model, presentation));
    }

    fn select_class(&mut self, name: &str, mods: Mods) {
        if let Some(i) = self.editor.node(name) {
            self.editor.select(Some(Item::Node(i)), mods);
        }
    }
}

fn button(label: impl Into<String>, k: &Skin, on: bool, f: fn(&mut Gallery)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(f).build(k).press_on_return()
}

fn events_panel(s: &Gallery, k: &Skin) -> El {
    let waiting = s.editor.proposals.waiting().count();
    let host = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .child(button(format!("Let the host answer ({waiting} waiting)"), k, waiting > 0, Gallery::answer_waiting))
        .child(button("Simulate a change by someone else", k, true, Gallery::change_elsewhere))
        .child(button("Save and reopen", k, true, Gallery::save_and_reopen));
    Card::new().title(format!("Edit events, revision {}", s.editor.shown.revision.0), None).child(class_editor::events::<Gallery>(&s.editor, k)).child(host).build(k).key("events").w(380.0)
}

/// Measured with `--bench` in a release build (EVIDENCE.md, class diagram gallery): frame
/// interval p95 while panning the 100-class model (the worse of two runs), and peak RSS. Not
/// measured live here.
const PERF: [(&str, &str, &str); 1] = [("100 classes", "16.97 ms", "69.0 MB")];
const PERF_NOTE: &str = "Measured 2026-11-30, release build, Linux, Intel Arc (MTL), 60 Hz display, with --bench.";

fn perf_panel(k: &Skin) -> El {
    let cell = |t: &str, strong: bool| text(t.to_owned()).color(if strong { k.c.text_strong } else { k.c.text_weak }).w(110.0);
    let line = |a: &str, b: &str, c: &str, strong: bool| row().gap(k.s(8.0)).child(cell(a, strong)).child(cell(b, strong)).child(cell(c, strong));
    let rows = PERF.iter().map(|(a, b, c)| line(a, b, c, true));
    Card::new().title("Performance", None).child(col().gap(k.s(4.0)).child(line("Fixture", "Frame p95", "Memory", false)).children(rows).child(text(PERF_NOTE).font(k.ty.small).color(k.c.text_weak).wrap())).build(k).key("performance").w(380.0)
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let pick = FIXTURES.iter().map(|&(f, label)| {
        let on = f == s.fixture;
        Button::new(label)
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut Gallery| s.load(f))
            .build(k)
            .press_on_return()
            .label(format!("{label}{}", if on { ", shown" } else { "" }))
    });
    let picks = row().gap(k.s(8.0)).flex_wrap().children(pick).child(button(if s.panels { "Hide panels" } else { "Show panels" }, k, true, |s| s.panels ^= true));
    let ed = &s.editor;
    let label = format!("Class diagram, editable: {} classes, {} relations, revision {}", ed.graph.nodes.len(), ed.graph.edges.len(), ed.shown.revision.0);
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(class_editor::main::<Gallery>(ed, k, label));
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(class_editor::edit_panel::<Gallery>(ed, k)).child(events_panel(s, k)).child(perf_panel(k)));
    }
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(class_editor::toolbar::<Gallery>(ed, k, "Class diagram editor"))
        .child(picks)
        .child(main)
        .child(
            text("Tab moves between classes, rows and relations; Return selects or edits. Arrows pan, Shift+arrows move, Ctrl+Shift+arrows resize, Alt+arrows follow a relation, + and − zoom, 0 fits. F2 renames, Insert adds a member, Delete deletes, Ctrl+Z undoes, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

// ---- Scenes and the benchmark ----

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    ("order", |s| s.select_class("Order", Mods::default())),
    // Accepted, refused by the host's palette, refused by its one-owner rule, and one waiting;
    // a pinned class; a collapsed class; a relation selected.
    ("order-events", |s| {
        let e = &mut s.editor;
        if let Some(i) = e.node("Address") {
            let r = e.layout.nodes[i];
            e.move_node("address", dionysus_visualization::pt(r.x + 40.0, r.y + 60.0));
        }
        e.open(e.node("Order").unwrap_or(0), Some((0, usize::MAX)));
        e.text = rune::TextEdit::new("+ due: Date [0..1]");
        e.commit_inline();
        e.open(e.node("Customer").unwrap_or(0), Some((0, usize::MAX)));
        e.text = rune::TextEdit::new("+ since: Timestamp");
        e.commit_inline();
        s.select_class("Customer", Mods::default());
        s.select_class("OrderLine", Mods { shift: true, ctrl: false });
        s.editor.connect(EdgeKind::Composition);
        s.answer_waiting();
        s.editor.selection.clear();
        s.select_class("Product", Mods::default());
        s.editor.toggle_collapse();
        s.editor.selection.clear();
        s.select_class("Payment", Mods::default());
        s.editor.toggle_abstract();
        if let Some(i) = s.editor.edge("contains {ordered}", "OrderLine") {
            s.editor.select(Some(Item::Edge(i)), Mods::default());
        }
    }),
    // Editing a row in place, with text the editor will not send.
    ("order-inline-error", |s| {
        let e = &mut s.editor;
        e.open(e.node("Order").unwrap_or(0), Some((1, 1)));
        e.text = rune::TextEdit::new("+ cancel(reason String): Boolean");
        e.commit_inline();
    }),
    // A waiting rename, then someone else changes the same class: the proposal goes stale.
    ("order-stale", |s| {
        let e = &mut s.editor;
        e.open(e.node("Product").unwrap_or(0), None);
        e.text = rune::TextEdit::new("Article");
        e.commit_inline();
        s.change_elsewhere();
        s.select_class("Product", Mods::default());
    }),
    // Zoomed out below the row threshold: names only (semantic zoom).
    ("order-overview", |s| {
        s.editor.view.zoom_at(0.5, dionysus_visualization::pt(SIZE.0 / 2.0, SIZE.1 / 2.0), &s.editor.layout.bounds.clone());
    }),
    // Several edits, then Save and reopen: the same model, the pins and the collapse kept.
    ("order-reopened", |s| {
        let e = &mut s.editor;
        e.move_node("supplier", dionysus_visualization::pt(-520.0, -40.0));
        s.select_class("Address", Mods::default());
        s.editor.toggle_collapse();
        s.editor.open(s.editor.node("Customer").unwrap_or(0), Some((1, usize::MAX)));
        s.editor.text = rune::TextEdit::new("+ loyaltyPoints(): Integer");
        s.editor.commit_inline();
        s.answer_waiting();
        s.save_and_reopen();
    }),
    // #98: every relation kind and the legend, in a dark and a light theme; an interface selected.
    ("uml", |s| {
        s.load(Fixture::Uml);
        s.select_class("PaymentMethod", Mods::default());
    }),
    ("uml-light", |s| {
        s.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
        s.load(Fixture::Uml);
    }),
    // #97: the shop's data model as ER, the aggregate root in the accent; dark and light.
    ("er", |s| {
        s.load(Fixture::Er);
        s.select_class("Product", Mods::default());
    }),
    ("er-light", |s| {
        s.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
        s.load(Fixture::Er);
    }),
    ("stress-100", |s| s.load(Fixture::Stress100)),
];

static FRAMES: Mutex<Vec<(std::time::Instant, f64)>> = Mutex::new(Vec::new());
const BENCH_FRAMES: usize = 300;

/// `--bench`: pans to and fro every frame and wakes at once, so the window draws back to back.
fn poll(s: &mut Gallery, now: f64, tx: &mut Tx) -> bool {
    let Some(dir) = s.bench else { return false };
    let drawn = FRAMES.lock().map_or(0, |f| f.len());
    if drawn >= BENCH_FRAMES {
        tx.close_window();
        return false;
    }
    let before = s.editor.view.pan;
    s.editor.pan(dir * 12.0, dir * 4.0);
    if s.editor.view.pan == before {
        s.bench = Some(-dir);
    }
    tx.wake_at(now);
    true
}

fn record(f: &FrameEncoded) {
    let (Some(start), Some(build), Some(encode)) = (f.started(), f.update_ms(), f.encode_ms()) else { return };
    if f.outcome() != FrameOutcome::Drawn {
        return;
    }
    let Ok(mut frames) = FRAMES.lock() else { return };
    frames.push((start, build + encode));
    if frames.len() == BENCH_FRAMES {
        report(&frames);
    }
}

fn percentile(mut v: Vec<f64>, p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(f64::NAN)
}

fn peak_rss() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmHWM:")).map_or_else(|| "unknown".into(), |v| v.trim().to_owned())
}

fn report(frames: &[(std::time::Instant, f64)]) {
    // The first frames build the tree and upload glyphs; steady panning is what is measured.
    let steady = &frames[frames.len().min(30)..];
    let cost: Vec<f64> = steady.iter().map(|f| f.1).collect();
    let gaps: Vec<f64> = steady.windows(2).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
    println!(
        "bench: {} frames; build+encode ms p50 {:.2} p95 {:.2}; frame interval ms p50 {:.2} p95 {:.2}; peak RSS {}",
        steady.len(),
        percentile(cost.clone(), 0.5),
        percentile(cost, 0.95),
        percentile(gaps.clone(), 0.5),
        percentile(gaps, 0.95),
        peak_rss()
    );
}

fn init() -> Gallery {
    let args = rune::extra_args();
    if args.iter().any(|a| a == "--bench") {
        // Zoomed in to where rows show, so the benchmark draws class boxes in full.
        let mut g = Gallery { bench: Some(1.0), ..Gallery::new(Fixture::Stress100) };
        g.editor.zoom(2.5);
        return g;
    }
    Gallery::new(Fixture::Order)
}

fn main() {
    let spec = AppSpec { scenes: SCENES, poll: Some(poll), ..AppSpec::new("Class diagram editor", (1180.0, 860.0), init, view) };
    rune::App::new(spec).on_frame_encoded(record).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_visualization::edit::EditEvent;
    use rune::{Env, Key, KeyEvent, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new(Fixture::Order);
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn said(s: &Gallery) -> Vec<String> {
        s.editor.proposals.log.iter().map(EditEvent::describe).collect()
    }

    #[test]
    fn the_uml_scene_is_read_only_within_budget_and_names_every_kind() {
        for name in ["uml", "uml-light"] {
            let s = scene(name);
            assert!(!s.editor.editable(), "{name} proposes nothing");
            assert!(dionysus_visualization::class::over_budget(&s.editor.graph).is_empty());
            let svg = s.editor.svg();
            assert!(svg.contains("«interface»") && svg.contains("implements") && svg.contains("charges dependency"));
        }
        assert_eq!(scene("uml-light").look.theme, ThemeId::EnterpriseLight);
        let s = scene("uml");
        let picked = s.editor.selection.primary().map(|i| s.editor.graph.properties(i).to_vec());
        assert_eq!(picked.and_then(|p| p.into_iter().find(|p| p.name == "Kind")).map(|p| p.value), Some("interface".into()));
    }

    #[test]
    fn the_er_scene_is_read_only_within_budget_with_keys_and_one_root() {
        for name in ["er", "er-light"] {
            let s = scene(name);
            assert!(!s.editor.editable(), "{name} proposes nothing");
            assert!(dionysus_visualization::class::over_budget(&s.editor.graph).is_empty());
            let svg = s.editor.svg();
            assert!(svg.contains("AGGREGATE ROOT") && svg.contains("# id") && svg.contains("→ customer_id") && svg.contains(">N<"), "{name}");
            assert!(!svg.contains("«interface»") && !svg.contains("association"), "{name}: ER words, not UML's");
        }
        let s = scene("er");
        let picked = s.editor.selection.primary().map(|i| s.editor.graph.properties(i).to_vec());
        assert_eq!(picked.and_then(|p| p.into_iter().find(|p| p.name == "Fields")).map(|p| p.value), Some("# id (UUID); → category_id (UUID); sku (String); name (String)".into()));
    }

    #[test]
    fn the_events_scene_accepts_refuses_and_keeps_presentation_local() {
        let s = scene("order-events");
        let log = said(&s);
        assert!(log[0].starts_with("Moved Address to ") && log[0].ends_with("Kept in this view. Not sent to the host."), "{log:#?}");
        assert_eq!(log[1..], [
            "Add attribute + due: Date [0..1] in Order. Sent at revision 1. Waiting for the host.",
            "Add attribute + since: Timestamp in Customer. Sent at revision 1. Waiting for the host.",
            "Add composition from Customer to OrderLine. Sent at revision 1. Waiting for the host.",
            "Add attribute + due: Date [0..1] in Order. Committed as revision 2.",
            "Add attribute + since: Timestamp in Customer. Refused: the type Timestamp is not in this host's palette. Nothing changed.",
            "Add composition from Customer to OrderLine. Refused: OrderLine is already a part of Order; a part has one owner. Nothing changed.",
            "Make Payment concrete. Sent at revision 2. Waiting for the host.",
        ]);
        assert!(s.editor.collapsed.contains("product"));
        assert!(s.editor.moves.0.contains_key("address"));
        assert_eq!(s.host.model.class("order").map(|c| c.attributes.len()), Some(4));
        assert_eq!(s.editor.primary_relation().map(|r| r.id.as_str()), Some("lines"));
    }

    #[test]
    fn text_the_editor_cannot_read_is_shown_and_not_sent() {
        let s = scene("order-inline-error");
        let inline = s.editor.inline.as_ref().expect("still editing");
        assert_eq!(inline.error.as_deref(), Some("\"reason String\" is not a valid parameter name"));
        assert!(s.editor.proposals.log.is_empty());
    }

    #[test]
    fn a_rename_goes_stale_when_someone_else_changes_the_class() {
        let mut s = scene("order-stale");
        assert_eq!(said(&s)[1..], ["The model moved to revision 2 while you edited.", "Rename Product to Article. Stale: the model is at revision 2. Nothing changed."]);
        s.answer_waiting();
        assert_eq!(s.host.model.class("product").map(|c| c.name.as_str()), Some("Product"));
    }

    #[test]
    fn accepted_edits_survive_save_and_reopen_with_their_pins() {
        let s = scene("order-reopened");
        let (model, presentation) = s.saved.clone().expect("saved");
        assert!(model.contains("operation\tcustomer-1\t+\tloyaltyPoints\tInteger"), "{model}");
        assert_eq!(s.host.model.to_text(), model);
        assert_eq!(s.editor.presentation_text(), presentation);
        let supplier = s.editor.node("Supplier").unwrap();
        assert_eq!((s.editor.layout.nodes[supplier].x, s.editor.layout.nodes[supplier].y), (-520.0, -40.0));
        assert!(s.editor.collapsed.contains("address"));
        assert_eq!(s.editor.shown.revision, s.host.revision);
        assert!(s.editor.notice.as_deref().is_some_and(|n| n.ends_with(", the same model.")), "{:?}", s.editor.notice);
    }

    #[test]
    fn undo_proposes_the_inverse_and_the_host_applies_it() {
        let mut s = Gallery::new(Fixture::Order);
        let before = s.host.model.to_text();
        s.select_class("Supplier", Mods::default());
        s.editor.delete();
        s.answer_waiting();
        assert!(s.host.model.class("supplier").is_none() && s.host.model.relation("supplies").is_none());
        s.editor.undo();
        s.answer_waiting();
        assert_eq!(s.host.model.to_text(), before, "the class and both its relations are back where they were");
        assert_eq!(said(&s).last().map(String::as_str), Some("Restore Supplier, inheritance, supplies. Committed as revision 3."));
    }

    #[test]
    fn relation_fields_change_roles_multiplicity_constraint_and_kind() {
        let mut s = Gallery::new(Fixture::Order);
        let i = s.editor.edge("places", "Order").unwrap();
        s.editor.select(Some(Item::Edge(i)), Mods::default());
        assert_eq!(s.editor.fields.iter().map(|f| f.text.as_str().to_owned()).collect::<Vec<_>>(), ["places", "customer 1", "orders 0..*"]);
        s.editor.fields = [rune::TextEdit::new("places {ordered}"), rune::TextEdit::new("buyer 1"), rune::TextEdit::new("2..5")];
        s.editor.apply_fields();
        s.answer_waiting();
        s.editor.toggle_navigable(false);
        s.editor.cycle_kind();
        s.answer_waiting();
        let r = s.host.model.relation("places").unwrap();
        assert_eq!((r.name.as_str(), r.constraint.as_str(), r.ends.0.role.as_str(), r.ends.1.role.as_str(), r.ends.1.multiplicity.as_str()), ("places", "ordered", "buyer", "", "2..5"));
        assert!(!r.ends.0.navigable, "only the first of the two toggles landed: the second was made at the old revision and went stale");
        assert_eq!(r.kind, EdgeKind::Association);
        s.editor.cycle_kind();
        s.answer_waiting();
        assert_eq!(s.host.model.relation("places").unwrap().kind, EdgeKind::Aggregation);
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1180.0, 860.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn origin(rt: &Runtime<Gallery>) -> (f32, f32) {
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("diagram")).expect("the drawing");
        (e.rect[0], e.rect[1])
    }

    fn key(rt: &mut Runtime<Gallery>, k: Key, mods: rune::Mods) {
        rt.key(KeyEvent { key: k, mods });
        rt.frame(1.0 / 60.0);
    }

    /// Through Rune: a press selects, a drag pins, a row press opens it in place, typing and
    /// Return proposes, Shift+arrows move, Ctrl+Shift+arrows resize, Escape clears.
    #[test]
    fn mouse_and_keys_edit_in_place_and_move_and_resize() {
        let mut rt = runtime(Gallery::new(Fixture::Order));
        rt.update(|s, _| {
            s.editor.zoom(1.6);
            let order = s.editor.node("Order").expect("Order");
            s.editor.reveal(Item::Node(order));
        });
        rt.frame(1.0 / 60.0);
        let (ox, oy) = origin(&rt);
        let order = rt.state.editor.node("Order").expect("Order");
        let r = rt.state.editor.layout.nodes[order];
        let head = rt.state.editor.view.to_screen(dionysus_visualization::pt(r.x + r.w / 2.0, r.y + 10.0));
        rt.pointer_down(ox + head.x, oy + head.y);
        rt.pointer_up(ox + head.x, oy + head.y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.editor.selection.items, [Item::Node(order)]);
        assert!(rt.state.editor.inline.is_none());
        // Later (not a double press), a drag on the box pins it, in this view only.
        rt.frame(2.0);
        rt.pointer_down(ox + head.x, oy + head.y);
        rt.pointer_move(ox + head.x + 20.0, oy + head.y + 10.0);
        rt.pointer_move(ox + head.x + 40.0, oy + head.y + 20.0);
        rt.pointer_up(ox + head.x + 40.0, oy + head.y + 20.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.editor.moves.0.contains_key("order"));
        assert!(rt.state.editor.proposals.waiting().next().is_none());
        // The second attribute row, pressed, opens in place.
        let r = rt.state.editor.layout.nodes[order];
        let (rows, _) = dionysus_visualization::class_rows(&r, rt.state.editor.graph.nodes[order].class.as_ref().unwrap());
        let at = rt.state.editor.view.to_screen(rows[1].2.center());
        rt.pointer_down(ox + at.x, oy + at.y);
        rt.pointer_up(ox + at.x, oy + at.y);
        rt.frame(1.0 / 60.0);
        let inline = rt.state.editor.inline.clone().expect("editing in place");
        assert_eq!(inline.target, class_editor::Target::Member { compartment: 0, id: Some("order.placed".into()) });
        assert_eq!(rt.state.editor.text.text.as_str(), "+ placedAt: Date");
        rt.update(|s, _| {
            s.editor.text = rune::TextEdit::new("+ placedOn: Date");
            s.editor.text.focused = true;
        });
        rt.frame(1.0 / 60.0);
        key(&mut rt, Key::Enter, rune::Mods::default());
        assert!(rt.state.editor.inline.is_none());
        assert_eq!(said(&rt.state).last().map(String::as_str), Some("Change attribute + placedOn: Date in Order. Sent at revision 1. Waiting for the host."));
        // Keys on the drawing: focus it first.
        rt.update(|_, tx| tx.focus("diagram", true));
        rt.frame(1.0 / 60.0);
        let before = rt.state.editor.layout.nodes[order];
        key(&mut rt, Key::Right, rune::Mods { shift: true, ..Default::default() });
        assert_eq!(rt.state.editor.layout.nodes[order].x, before.x + 10.0);
        key(&mut rt, Key::Down, rune::Mods { shift: true, ctrl: true, cmd: true, ..Default::default() });
        assert_eq!(rt.state.editor.layout.nodes[order].h, before.h + 10.0);
        key(&mut rt, Key::Escape, rune::Mods::default());
        assert!(rt.state.editor.selection.items.is_empty());
    }
}
