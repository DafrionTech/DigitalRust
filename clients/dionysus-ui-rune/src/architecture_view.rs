//! DigitalRust #63 on Rune: ArchitectureCanvas paints a [`Figure`] from
//! `dionysus_visualization::architecture` (scopes and bands, then wires, then nodes, chips and
//! ledger lines, then wire labels) and owns presentation: zoom, pan, selection, the list
//! alternative and SVG export. Every block is a focusable button named for assistive
//! technology; every wire is named on its label or, unlabelled, in the list alternative. Keys:
//! `arch-{id}` for blocks and `wire-{id}` for labels.
//!
//! With a host [`Metamodel`] ([`ArchitectureView::editable`]) it also creates: a toolbox offers
//! each element kind where it may go in the current context, and a quicklink on the selected
//! element offers each valid link to a new or an existing element. Every creation is a typed
//! [`Proposal::Canvas`] the host answers; once it publishes the new revision
//! ([`ArchitectureView::adopt`]) the figure is laid out again and the new element selected.
//! It edits the same way: the inspector shows the selected element's or link's stable id and
//! edits its name, tag and note (a link's label), moves an element to another scope or deletes
//! it; dragging an element onto another scope moves it there; Delete deletes the selection. Each
//! is a [`CanvasEdit`] proposal by id. Without a metamodel the canvas is read-only, and the
//! status line still names the selection's id.

use std::collections::BTreeSet;
use crate::graph_view::ring;
use crate::render::{Skin, hex, inks};
use dionysus_visualization::architecture::{Align, Block, Figure, Head, Landscape, Notation, Outline, Reach, Role, Run, Source, Swatch, Tone, arrow, figure, svg};
use dionysus_visualization::canvas::{CanvasEdit, Field, History, Metamodel, fresh, kind_of, name_for, place_of, quicklinks, toolbox, value};
use dionysus_visualization::decorate::{Decorators, Icon, Rgba, TypeIcon, decorate, frame};
use dionysus_visualization::ink::{Fill, Hue, Ink, barb, chevron, dash_runs, tint};
use dionysus_visualization::edit::{HostAnswer, Proposal, ProposalId, Proposals, Revision, Snapshot};
use dionysus_visualization::{Point, Viewport, dashes, pt};
use rune::{Color, Drag, El, Key, KeyEvent, LineCap, LiveRegion, Path, Phase, Shape, TextEdit, TextStyle, Tx, WheelEvent, canvas, col, row, text};
use rune_kit::{Button, ButtonVariant, TextInput};

const STEP: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;

/// The canvas's presentation state over a host's figure.
#[derive(Clone, Debug, PartialEq)]
pub struct ArchitectureView {
    pub figure: Figure,
    pub view: Viewport,
    pub size: (f32, f32),
    /// A block's or wire's id.
    pub selected: Option<String>,
    pub as_list: bool,
    /// The SVG file name, without `.svg`.
    pub export_name: String,
    pub notice: Option<String>,
    /// Creation, when the host gave a metamodel; `None` is read-only.
    pub editing: Option<Editing>,
    /// The pan when a background drag began.
    pub grab: Point,
    /// The inspector's fields for the selection, in [`Field::ALL`] order (a link: its label
    /// only), loaded from the host's last revision.
    pub drafts: Drafts,
    /// The element being dragged and how far, in screen points: drawn there until dropped.
    pub moving: Option<(String, f32, f32)>,
    /// When an editable canvas shows type decorators, and the host's icons ([`Self::with_types`]).
    pub types: (Decorators, Vec<TypeIcon>),
    /// Read-only figures whose element blocks the host lets people drag: a drop calls
    /// [`HasArchitectureView::dropped_at`] (ADR-023 step 8: a flow step snaps to a cell).
    pub movable: bool,
    /// The diagram is drawn and exported without its connectors' labels; they stay in the list.
    pub hide_labels: bool,
    /// The legend's entries are not shown under the diagram; over-budget notes still are.
    pub hide_legend: bool,
    /// Connectors are drawn in a theme colour per type ([`Self::connector_types`]), and the
    /// legend names each type. Always so while [`Self::hide_labels`], so a type stays readable.
    pub colour_by_type: bool,
}

/// The inspector's text fields. `TextEdit` has no `Debug`, so this says only their text.
#[derive(Clone, Default, PartialEq)]
pub struct Drafts(pub Vec<TextEdit>);

impl std::fmt::Debug for Drafts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.iter().map(|e| &e.text)).finish()
    }
}

/// What creation needs: the host's metamodel and its last published snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub metamodel: Metamodel,
    pub landscape: Landscape,
    pub notation: Notation,
    pub revision: Revision,
    pub proposals: Proposals,
    /// The quicklink menu is open on the selected element.
    pub quick: bool,
    /// The element the latest waiting creation makes, selected once the host publishes it.
    pub expect: Option<String>,
    /// The inverse of each accepted edit, for Undo.
    pub history: History,
    /// Components removed from this diagram, by id; the model keeps them (ADR-023).
    pub hidden: BTreeSet<String>,
}

/// The least zoom a delta opens at: its three panels scroll sideways rather than shrink to
/// illegible labels.
pub const DELTA_ZOOM: f32 = 0.8;

/// A host state that holds an architecture canvas.
pub trait HasArchitectureView: 'static {
    fn arch(&self) -> &ArchitectureView;
    fn arch_mut(&mut self) -> &mut ArchitectureView;
    /// The canvas just queued a proposal: a host that answers at once does so here (then
    /// [`ArchitectureView::answer`] and [`ArchitectureView::adopt`]); one that answers later
    /// leaves this empty.
    fn proposed(&mut self) {}
    /// Block `block` of a [`ArchitectureView::movable`] figure, showing element `element`, was
    /// pressed at world point `from` and dropped with it at `at`; `true` when something changed.
    fn dropped_at(&mut self, _block: &str, _element: &str, _from: Point, _at: Point) -> bool {
        false
    }
    /// A person changed the selection on the canvas or its list: a host whose figure depends on
    /// it (the crate map's emphasis) draws it again here.
    fn selection_changed(&mut self) {}
    /// A key on the canvas, before the canvas's own (arrows pan): `true` when the host used it.
    /// MatrixView moves its selection cell by cell here.
    fn canvas_key(&mut self, _ev: &KeyEvent) -> bool {
        false
    }
}

/// Selects `id` and tells the host.
fn pick<S: HasArchitectureView>(s: &mut S, id: Option<String>) {
    s.arch_mut().select(id);
    s.selection_changed();
}

impl ArchitectureView {
    pub fn new(figure: Figure, size: (f32, f32)) -> ArchitectureView {
        let view = Viewport::fit(size, &figure.bounds);
        let mut v = ArchitectureView { figure, view, size, selected: None, as_list: false, export_name: "architecture".into(), notice: None, editing: None, grab: pt(0.0, 0.0), drafts: Drafts::default(), moving: None, types: (Decorators::default(), Vec::new()), movable: false, hide_labels: false, hide_legend: false, colour_by_type: false };
        v.fit();
        v
    }

    /// A canvas that creates: `landscape` at `revision` drawn as `notation`, with `metamodel`.
    pub fn editable(landscape: Landscape, notation: Notation, revision: Revision, metamodel: Metamodel, size: (f32, f32)) -> Result<ArchitectureView, String> {
        if notation == Notation::Delta {
            return Err("an architecture delta compares two snapshots; it is not edited".into());
        }
        let mut v = ArchitectureView::new(figure(notation, &landscape)?, size);
        v.editing = Some(Editing { metamodel, landscape, notation, revision, proposals: Proposals::default(), quick: false, expect: None, history: History::default(), hidden: BTreeSet::new() });
        v.redraw();
        Ok(v)
    }

    /// An editable canvas's type decorators: when it shows them, whether a decorated element's
    /// tag still says its type, and the host's icons (a type without one shows letters). A read-only figure is decorated by its host
    /// ([`decorate`]) before it is shown.
    pub fn with_types(mut self, d: Decorators, icons: Vec<TypeIcon>) -> ArchitectureView {
        self.types = (d, icons);
        self.redraw();
        self
    }

    /// Queues `edit` as a proposal against the last published revision, remembering its undo.
    pub fn propose(&mut self, edit: CanvasEdit) {
        self.send(edit, false);
    }

    /// Proposes the inverse of the last accepted edit; the host may refuse it like any other.
    /// An undo is not itself undoable, so undoing again steps further back.
    pub fn undo(&mut self) {
        if let Some(edit) = self.editing.as_mut().and_then(|ed| ed.history.undo.pop()) {
            self.send(edit, true);
        }
    }

    /// Whether there is an accepted edit to undo.
    pub fn can_undo(&self) -> bool {
        self.editing.as_ref().is_some_and(|ed| !ed.history.undo.is_empty())
    }

    fn send(&mut self, edit: CanvasEdit, undo: bool) {
        let Some(ed) = &mut self.editing else { return };
        let title = ed.metamodel.title(&ed.landscape, &edit);
        let title = if undo { format!("Undo: {title}") } else { title };
        ed.expect = edit.created().map(str::to_owned);
        ed.quick = false;
        let id = ed.proposals.propose(Proposal::Canvas { edit: edit.clone(), title }, &Snapshot { revision: ed.revision, graph: Default::default() });
        if !undo {
            ed.history.sent(id, &edit, &ed.landscape);
        }
        self.notice = ed.proposals.log.last().map(|e| e.describe());
    }

    /// A new element of `kind` from the toolbox, placed for the selection; nothing when the
    /// metamodel allows it nowhere (the toolbox then shows it disabled, with the reason).
    pub fn create(&mut self, kind: &str) {
        let Some(ed) = &self.editing else { return };
        let Some(tool) = toolbox(&ed.metamodel, &ed.landscape, self.selected.as_deref()).into_iter().find(|t| t.kind.id == kind) else { return };
        let Ok(parent) = tool.place else { return };
        let edit = CanvasEdit::Create { kind: kind.into(), id: fresh(&ed.landscape, kind), name: name_for(&ed.landscape, &tool.kind), parent };
        self.propose(edit);
    }

    /// The selection's `i`th quicklink ([`quicklinks`]), proposed.
    pub fn quicklink(&mut self, i: usize) {
        let (Some(ed), Some(anchor)) = (&self.editing, self.selected.clone()) else { return };
        let Some(q) = quicklinks(&ed.metamodel, &ed.landscape, &anchor).into_iter().nth(i) else { return };
        let edit = q.edit(&ed.metamodel, &ed.landscape, &anchor);
        self.propose(edit);
    }

    /// Opens or closes the quicklink menu on the selected element.
    pub fn toggle_quick(&mut self) {
        let has = self.selected.is_some();
        if let Some(ed) = &mut self.editing {
            ed.quick = has && !ed.quick;
        }
    }

    /// The host's answer to proposal `id`.
    pub fn answer(&mut self, id: ProposalId, answer: HostAnswer) {
        let Some(ed) = &mut self.editing else { return };
        let accepted = matches!(answer, HostAnswer::Accepted { .. });
        ed.history.answered(id, &answer);
        if ed.proposals.answer(id, answer).is_ok() {
            self.notice = ed.proposals.log.last().map(|e| e.describe());
        }
        if !accepted {
            ed.expect = None;
        }
    }

    /// The host published `landscape` at `revision`: the figure is laid out again from it, the
    /// whole of it brought into view, and an element just created selected.
    pub fn adopt(&mut self, revision: Revision, landscape: Landscape) {
        let Some(ed) = &mut self.editing else { return };
        match figure(ed.notation, &landscape.without(&ed.hidden)) {
            Ok(f) => self.figure = f,
            Err(e) => {
                self.notice = Some(format!("Could not draw revision {}: {e}.", revision.0));
                return;
            }
        }
        // Fields the person edited and has not sent yet survive the new revision; the rest
        // show its values.
        let before = self.selected.clone();
        let edited: Vec<(usize, TextEdit)> = match before.as_deref() {
            Some(id) => self.drafts.0.iter().enumerate().filter(|(i, d)| value(&ed.landscape, id, Field::ALL[*i]).is_some_and(|v| v != d.text)).map(|(i, d)| (i, d.clone())).collect(),
            None => Vec::new(),
        };
        ed.revision = revision;
        ed.landscape = landscape;
        if let Some(id) = ed.expect.take().filter(|id| self.figure.block(id).is_some()) {
            self.selected = Some(id);
        }
        if self.selected.as_deref().is_some_and(|id| self.figure.block(id).is_none() && !self.figure.wires.iter().any(|w| w.id == id)) {
            self.selected = None;
        }
        self.load_drafts();
        if self.selected == before {
            for (i, d) in edited {
                if let Some(slot) = self.drafts.0.get_mut(i) {
                    *slot = d;
                }
            }
        }
        self.fit();
    }

    /// The inspector's fields from the host's last revision, for the selection.
    fn load_drafts(&mut self) {
        let fields = match (&self.editing, self.selected.as_deref()) {
            (Some(ed), Some(id)) => Field::ALL.iter().filter_map(|f| value(&ed.landscape, id, *f)).collect(),
            _ => Vec::new(),
        };
        self.drafts = Drafts(fields.into_iter().map(TextEdit::new).collect());
    }

    /// The selection is an element or link of the host's landscape (not a chip or a frame the
    /// figure adds), so it can be edited.
    pub fn editable_selection(&self) -> Option<&str> {
        let (ed, id) = (self.editing.as_ref()?, self.selected.as_deref()?);
        value(&ed.landscape, id, Field::Name).map(|_| id)
    }

    /// Proposes inspector field `i` ([`Field::ALL`] order) for the selection when it changed.
    /// Returns whether it proposed.
    pub fn set_field(&mut self, i: usize) -> bool {
        let (Some(id), Some(ed)) = (self.editable_selection().map(str::to_owned), &self.editing) else { return false };
        let (Some(field), Some(draft)) = (Field::ALL.get(i), self.drafts.0.get(i)) else { return false };
        if value(&ed.landscape, &id, *field).as_deref() == Some(draft.text.as_str()) {
            return false;
        }
        self.propose(CanvasEdit::Set { id, field: *field, value: draft.text.clone() });
        true
    }

    /// Proposes moving the selected element into `parent` (`None`: the top level).
    pub fn move_to(&mut self, id: &str, parent: Option<String>) {
        self.propose(CanvasEdit::Move { id: id.to_owned(), parent });
    }

    /// Removes the selected component from this diagram only: the model, and every other
    /// diagram, keep it (ADR-023). Its links go with it. Undone by
    /// [`ArchitectureView::show_hidden`].
    pub fn remove_from_diagram(&mut self) {
        let Some(id) = self.removable_selection().map(str::to_owned) else { return };
        let Some(ed) = &mut self.editing else { return };
        let name = ed.landscape.component(&id).map_or_else(|| id.clone(), |c| c.name.clone());
        ed.hidden.insert(id);
        self.selected = None;
        self.redraw();
        self.notice = Some(format!("Removed {name} from this diagram; the model still has it."));
    }

    /// Draws every component removed from this diagram again.
    pub fn show_hidden(&mut self) {
        let Some(ed) = &mut self.editing else { return };
        let n = std::mem::take(&mut ed.hidden).len();
        self.redraw();
        self.notice = Some(format!("Showing {n} removed {} again.", if n == 1 { "component" } else { "components" }));
    }

    /// The selection, when it is a component of the host's landscape: what can be removed from
    /// this diagram.
    pub fn removable_selection(&self) -> Option<&str> {
        let (ed, id) = (self.editing.as_ref()?, self.selected.as_deref()?);
        ed.landscape.component(id).map(|_| id)
    }

    /// Lays the host's last revision out again, without the hidden components.
    fn redraw(&mut self) {
        let Some(ed) = &self.editing else { return };
        match figure(ed.notation, &ed.landscape.without(&ed.hidden)) {
            Ok(mut f) => {
                let l = &ed.landscape;
                let tag = |id: &str| l.scope(id).map(|s| s.tag.clone()).or_else(|| l.component(id).map(|c| c.tag.clone())).unwrap_or_default();
                decorate(&mut f, |id| kind_of(l, id).map(|k| (k.to_owned(), tag(id))), &self.types.1, self.types.0);
                self.figure = f;
            }
            Err(e) => self.notice = Some(format!("Could not draw: {e}.")),
        }
        self.load_drafts();
    }

    /// Proposes deleting the selected element or link from the model: the host decides, and
    /// every diagram loses it.
    pub fn delete(&mut self) {
        if let Some(id) = self.editable_selection().map(str::to_owned) {
            self.propose(CanvasEdit::Delete { id });
        }
    }

    /// The scope under world point `p` that an element `id` dropped there goes in: the
    /// innermost scope of the landscape drawn there, not `id` itself; `None` for the top level.
    pub fn drop_target(&self, id: &str, p: Point) -> Option<String> {
        let ed = self.editing.as_ref()?;
        self.figure
            .blocks
            .iter()
            .filter(|b| matches!(&b.source, Source::Element(s) if s != id && ed.landscape.scope(s).is_some()) && b.rect.contains(p))
            .min_by(|a, b| (a.rect.w * a.rect.h).total_cmp(&(b.rect.w * b.rect.h)))
            .and_then(|b| b.source.id().map(str::to_owned))
    }

    /// Element `id` dragged by `(dx, dy)` screen points from world point `from` and let go:
    /// proposes moving it into the scope under the pointer, unless that is where it is.
    pub fn dropped(&mut self, id: &str, from: Point, dx: f32, dy: f32) -> bool {
        self.moving = None;
        let at = pt(from.x + dx / self.view.zoom, from.y + dy / self.view.zoom);
        let target = self.drop_target(id, at);
        let Some(ed) = &self.editing else { return false };
        if place_of(&ed.landscape, id) == target {
            return false;
        }
        self.move_to(id, target);
        true
    }

    /// The whole figure in view, except a delta too wide for that: it opens at [`DELTA_ZOOM`]
    /// with its Before panel at the left edge.
    pub fn fit(&mut self) {
        let b = self.figure.bounds;
        // A card brings its own margins and is read at any size: it fills the view, under the
        // zoom's readout.
        if self.inked() {
            let top = 24.0;
            let zoom = (self.size.0 / b.w).min((self.size.1 - top) / b.h).clamp(dionysus_visualization::MIN_ZOOM, dionysus_visualization::MAX_ZOOM);
            self.view.zoom = zoom;
            self.view.pan = pt((self.size.0 - b.w * zoom) / 2.0 - b.x * zoom, top + (self.size.1 - top - b.h * zoom) / 2.0 - b.y * zoom);
            return;
        }
        let rows = if self.hide_legend { 0 } else { self.figure.legend.len() + if self.colours_connectors() { self.connector_types().len() } else { 0 } };
        self.view = crate::graph_view::fit_above_legend(self.size, &b, rows);
        if self.figure.notation == Notation::Delta && self.view.zoom < DELTA_ZOOM {
            self.view.zoom = DELTA_ZOOM;
            self.view.pan = pt(24.0 - b.x * DELTA_ZOOM, self.size.1 / 2.0 - b.center().y * DELTA_ZOOM);
        }
    }

    /// Whether the figure is a card in inks of its own ([`dionysus_visualization::ink`]).
    fn inked(&self) -> bool {
        !self.figure.ink.is_empty()
    }

    /// Whether part of the figure is out of view sideways.
    pub fn wider_than_view(&self) -> bool {
        let r = self.view.rect(&self.figure.bounds);
        // A figure fitted by its width ends at the edge to a rounding error.
        r.x < -0.5 || r.x + r.w > self.size.0 + 0.5
    }

    pub fn zoom(&mut self, factor: f32) {
        let b = self.figure.bounds;
        self.view.zoom_at(factor, pt(self.size.0 / 2.0, self.size.1 / 2.0), &b);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let b = self.figure.bounds;
        self.view.pan_by(dx, dy, &b);
    }

    pub fn select(&mut self, id: Option<String>) {
        let changed = id != self.selected;
        if changed && let Some(ed) = &mut self.editing {
            ed.quick = false;
        }
        self.selected = id;
        if changed {
            self.load_drafts();
        }
    }

    /// What the selection is called, for the status line.
    pub fn selected_name(&self) -> Option<String> {
        let id = self.selected.as_deref()?;
        self.figure.blocks.iter().find(|b| b.id == id).map(|b| b.name.clone()).or_else(|| self.figure.wires.iter().find(|w| w.id == id).map(|w| w.name.clone()))
    }

    /// The figure's connector types in drawing order. A connector's type is its label's text
    /// (EuroCom labels a relationship with its type, an architecture link with what travels).
    pub fn connector_types(&self) -> Vec<String> {
        let mut types: Vec<String> = Vec::new();
        for l in self.figure.wires.iter().filter_map(|w| w.label.as_ref()) {
            if !types.contains(&l.text) {
                types.push(l.text.clone());
            }
        }
        types
    }

    /// Whether connectors are coloured by type now.
    pub fn colours_connectors(&self) -> bool {
        self.colour_by_type || self.hide_labels
    }

    pub fn svg(&self) -> String {
        // On a card the selection is exported as it is seen.
        let marked = self.selected.as_ref().filter(|_| self.inked());
        if !self.hide_labels && marked.is_none() {
            return svg(&self.figure);
        }
        let mut f = self.figure.clone();
        if let Some(id) = marked {
            f.blocks.iter_mut().filter(|b| b.id == *id).for_each(|b| b.accent = true);
            f.wires.iter_mut().filter(|w| w.id == *id).for_each(|w| w.accent = true);
        }
        if self.hide_labels {
            f.wires.iter_mut().for_each(|w| w.label = None);
        }
        svg(&f)
    }

    /// Writes [`ArchitectureView::svg`] to `<export_name>.svg` in the working directory.
    pub fn export_svg(&mut self) {
        let path = std::env::current_dir().unwrap_or_default().join(format!("{}.svg", self.export_name));
        self.notice = Some(match std::fs::write(&path, self.svg()) {
            Ok(()) => format!("Exported the diagram as SVG to {}.", path.display()),
            Err(e) => format!("Could not export to {}: {e}.", path.display()),
        });
    }

    /// Arrows pan, + and − zoom, 0 fits, Insert opens the quicklink menu on the selection,
    /// Escape closes it or clears the selection, Delete proposes deleting it, Ctrl+Z (⌘Z) undoes
    /// the last accepted edit.
    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        match &ev.key {
            Key::Left => self.pan(STEP, 0.0),
            Key::Right => self.pan(-STEP, 0.0),
            Key::Up => self.pan(0.0, STEP),
            Key::Down => self.pan(0.0, -STEP),
            Key::Text(t) if t == "+" || t == "=" => self.zoom(ZOOM_STEP),
            Key::Text(t) if t == "-" => self.zoom(1.0 / ZOOM_STEP),
            Key::Text(t) if t == "0" => self.fit(),
            Key::Insert if self.editing.is_some() && self.selected.is_some() => self.toggle_quick(),
            Key::Escape if self.editing.as_ref().is_some_and(|e| e.quick) => self.toggle_quick(),
            Key::Escape if self.selected.is_some() => self.select(None),
            Key::Delete if self.editable_selection().is_some() => self.delete(),
            Key::Text(t) if ev.mods.cmd && t.eq_ignore_ascii_case("z") && self.can_undo() => self.undo(),
            _ => return false,
        }
        true
    }
}

pub(crate) fn tone(k: &Skin, t: Tone) -> Color {
    match t {
        Tone::Strong => k.c.text_strong,
        Tone::Weak => k.c.text_weak,
        Tone::Warn => k.c.warning.fg,
        Tone::OnFill => k.c.text_strong,
    }
}

/// A hue's colour in the theme.
fn hue(k: &Skin, h: Hue) -> Color {
    hex(inks(&k.look).1(h))
}

fn paper(k: &Skin) -> Color {
    hex(inks(&k.look).0)
}

/// An inked block's fill, its edge's colour and the edge's width at 100 %. Emphasis keeps its own
/// colour and is at least 2 wide.
fn inked(k: &Skin, b: &Block, i: &Ink, reach: Option<Reach>) -> (Option<Color>, Color, f32) {
    let (ground, of) = inks(&k.look);
    let fill = match i.fill {
        Fill::Paper => Some(hex(ground)),
        Fill::Tint(p) => Some(hex(&tint(of(i.hue), ground, p))),
        Fill::Solid => Some(hex(of(i.hue))),
        Fill::Wash(p) => Some(Color { a: f32::from(p) / 100.0, ..hex(of(i.hue)) }),
        _ => None,
    };
    match reach {
        _ if b.accent => (fill, k.c.bg_accent, i.width.max(2.0)),
        Some(t) => (fill, reach_colour(k, t), i.width.max(2.0)),
        None => (fill, hex(of(i.hue)), i.width),
    }
}

/// WCAG relative luminance; Rune's colours are already linear sRGB.
fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// The strong text colour or the page colour, whichever contrasts more with `fill`.
fn on_fill(k: &Skin, fill: Color) -> Color {
    let ratio = |a: Color| {
        let (x, y) = (luminance(a), luminance(fill));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    if ratio(k.c.page) > ratio(k.c.text_strong) { k.c.page } else { k.c.text_strong }
}

/// A [`Reach`] tone's colour: the warning (amber) colour for what the selection uses, the
/// success (green) colour for what uses it. Accent stays the selection's; the link colour is
/// too close to it in several themes.
pub fn reach_colour(k: &Skin, t: Reach) -> Color {
    match t {
        Reach::Uses => k.c.warning.fg,
        Reach::UsedBy => k.c.success.fg,
    }
}

/// A block's fill (none when dashed: it is outside, or gone) and border colour, in its
/// [`Reach`] tone if it has one.
fn paint(k: &Skin, b: &Block, reach: Option<Reach>) -> (Option<Color>, Color) {
    let border = if b.accent {
        k.c.bg_accent
    } else if let Some(t) = reach {
        reach_colour(k, t)
    } else if b.role == Role::Scope {
        k.c.border_base
    } else {
        k.c.border_strong
    };
    if b.dashed {
        return (None, border);
    }
    let fill = match b.role {
        Role::Scope => [None, Some(k.c.layer_01), Some(k.c.layer_02), Some(k.c.layer_03)][b.depth.min(3)],
        Role::Band => Some(if b.depth.is_multiple_of(2) { k.c.layer_01 } else { k.c.layer_02 }),
        // A node's depth is its level where the figure has levels: 1 stronger, 2 weaker.
        Role::Node => Some([k.c.layer_02, k.c.layer_03, k.c.layer_01][b.depth.min(2)]),
        Role::Chip => Some(k.c.layer_03),
        Role::Ledger => Some(k.c.layer_01),
        // A data mark's depth is its series or level: the strongest is the text colour, weakest none.
        Role::Mark => Some([k.c.border_strong, k.c.text_weak, k.c.layer_03, k.c.page][b.depth.min(3)]),
    };
    (fill, border)
}

/// One line of text. `words`: its colour, where neither a fill nor a warning decides it.
fn run_el(t: &Run, v: &Viewport, k: &Skin, fill: Option<Color>, words: Option<Color>) -> El {
    let r = v.rect(&t.rect);
    let align = match t.align {
        Align::Start => rune::Align::Start,
        Align::Middle => rune::Align::Center,
        Align::End => rune::Align::End,
    };
    // A box the run's height, centring one line of text across its width.
    let words = text(t.text.clone()).font(TextStyle::new(t.size * v.zoom, if t.bold { 650.0 } else { 400.0 })).color(match (t.tone, fill) {
        (Tone::OnFill, Some(f)) => on_fill(k, f),
        (Tone::Strong | Tone::Weak, _) if words.is_some() => words.unwrap_or(k.c.text_strong),
        _ => tone(k, t.tone),
    }).align(align).w(r.w);
    row().absolute(r.x, r.y).size(r.w, r.h).center_y().child(words).a11y_hidden()
}

/// One block and its text, as root children: the block a pressable, named button (a chip is
/// part of its node's name, so it is not focusable itself).
fn block_els<S: HasArchitectureView>(b: &Block, av: &ArchitectureView, k: &Skin) -> Vec<El> {
    // Every occurrence of a dragged element, its chips with it, drawn where the pointer took it.
    let shifted = av.moving.as_ref().filter(|(id, ..)| b.source.id() == Some(id.as_str())).map(|(_, dx, dy)| Viewport { pan: pt(av.view.pan.x + dx, av.view.pan.y + dy), ..av.view });
    let v = &shifted.unwrap_or(av.view);
    let r = v.rect(&b.rect);
    let on = av.selected.as_deref() == Some(b.id.as_str());
    let (fill, border) = paint(k, b, av.figure.reach.get(&b.id).copied());
    let mut e = row().key(format!("arch-{}", b.id)).absolute(r.x, r.y).size(r.w, r.h).radius(if b.role == Role::Mark { 2.0 } else { 6.0 } * v.zoom);
    // A shaped block's outline is drawn by `outlines`; its box is only the button.
    let boxed = b.shape == Outline::Box;
    let ink = av.figure.ink.get(&b.id);
    let (fill, border, width) = match ink {
        Some(i) => inked(k, b, i, av.figure.reach.get(&b.id).copied()),
        None => (fill, border, if b.accent || av.figure.reach.contains_key(&b.id) { 2.0 } else { 1.0 }),
    };
    let width = if ink.is_some() { width * v.zoom } else { width };
    if let Some(i) = ink {
        // An inked edge straddles the outline, as in SVG; a border is drawn inside its box.
        let out = if boxed { width / 2.0 } else { 0.0 };
        e = e.absolute(r.x - out, r.y - out).size(r.w + 2.0 * out, r.h + 2.0 * out).radius(i.radius * v.zoom + out);
    }
    if let Some(c) = fill.filter(|_| boxed) {
        e = e.fill(c);
    }
    // Selected: a three-point accent border and the word, not the colour alone. Words and pictograms
    // have no outline to colour, so emphasis on a card frames them.
    if (boxed && width > 0.0) || on || (av.inked() && b.shape == Outline::Text && (b.accent || av.figure.reach.contains_key(&b.id))) {
        let width = if boxed { width } else { width.max(2.0) };
        if av.inked() && b.shape == Outline::Text {
            // The frame stands clear of the words.
            e = e.absolute(r.x - 4.0, r.y - 3.0).size(r.w + 8.0, r.h + 6.0);
        }
        e = e.border(if on { width.max(3.0) } else { width }, if on { k.c.bg_accent } else { border });
    }
    // A node card is lit; scopes, bands, chips and marks stay flat.
    if let Some(c) = fill.filter(|_| boxed && ink.is_none() && b.role == Role::Node) {
        e = k.card(e, c, if on { 3.0 } else { 1.0 }, [r.w, r.h, 6.0 * v.zoom], on);
    }
    if let Some((on, off)) = ink.filter(|_| boxed).and_then(|i| i.dash) {
        e = e.border_dash(on * v.zoom, off * v.zoom);
    } else if b.dashed && boxed {
        e = e.border_dash(4.0 * v.zoom.max(0.5), 4.0 * v.zoom.max(0.5));
    }
    if b.role != Role::Chip {
        let id = b.id.clone();
        e = ring(
            k,
            e.role("button")
                .label(format!("{}{}", b.name, if on { ", selected" } else { "" }))
                .focusable(true)
                .focus_selected(on)
                .on_press(move |s: &mut S| pick(s, Some(id.clone())))
                .press_on_return(),
        );
        // An element of the host's landscape moves by dragging it onto another scope.
        // A movable figure's element marks drag: its nodes, and its data marks (a bar, a dot).
        let movable = av.movable && matches!(b.role, Role::Node | Role::Mark);
        if let Some(element) = b.source.id().filter(|id| movable || av.editing.as_ref().is_some_and(|ed| kind_of(&ed.landscape, id).is_some())) {
            let (id, from, block) = (element.to_owned(), pt(b.rect.x, b.rect.y), b.id.clone());
            e = e.on_drag(move |s: &mut S, g: &mut Drag, _: &mut Tx| {
                let a = s.arch_mut();
                let far = g.dx.abs() >= 4.0 || g.dy.abs() >= 4.0;
                match g.phase {
                    Phase::Down => {}
                    Phase::Move if far => a.moving = Some((id.clone(), g.dx, g.dy)),
                    Phase::Move => {}
                    Phase::Up if g.cancelled() || !far => a.moving = None,
                    Phase::Up => {
                        let z = a.view.zoom;
                        // The press point in world coordinates: the block's corner plus where on it.
                        let press = pt(from.x + g.start_x / z, from.y + g.start_y / z);
                        if a.editing.is_none() {
                            a.moving = None;
                            s.dropped_at(&block, &id, press, pt(press.x + g.dx / z, press.y + g.dy / z));
                        } else if a.dropped(&id, press, g.dx, g.dy) {
                            s.proposed();
                        }
                    }
                }
            });
        }
    } else {
        e = e.a11y_hidden();
    }
    let o = if faded(av, b) { 0.3 } else { 1.0 };
    // On a card the words take the ink colours; a text-only block may have a hue of its own.
    let words = |t: &Run| av.inked().then(|| hue(k, ink.filter(|_| b.shape == Outline::Text).map_or(if t.tone == Tone::Weak { Hue::Muted } else { Hue::Ink }, |i| i.hue)));
    std::iter::once(e).chain(b.runs.iter().map(|t| run_el(t, v, k, fill, words(t)))).map(|e| e.opacity(o)).collect()
}

/// With a selection that reaches others (the crate map's), a node outside it fades: one that is
/// neither selected nor reached, nor holds one that is.
fn faded(av: &ArchitectureView, b: &Block) -> bool {
    let f = &av.figure;
    if f.reach.is_empty() || b.role != Role::Node {
        return false;
    }
    let lit = |id: &str| av.selected.as_deref() == Some(id) || f.reach.contains_key(id);
    let holds = |o: &Block| {
        o.rect.x >= b.rect.x && o.rect.y >= b.rect.y && o.rect.x + o.rect.w <= b.rect.x + b.rect.w && o.rect.y + o.rect.h <= b.rect.y + b.rect.h
    };
    !f.blocks.iter().any(|o| o.role == Role::Node && lit(&o.id) && holds(o))
}

/// The outlines of the shaped blocks among `blocks` (diamonds, pills, ellipses, polygons): fill,
/// then border, dashed when the block is.
fn outlines<'a>(blocks: impl Iterator<Item = &'a Block>, av: &ArchitectureView, k: &Skin) -> Shape {
    let mut shape = Shape::new();
    for b in blocks {
        let Some(poly) = b.shape.polygon(&b.rect) else { continue };
        let v = av.moving.as_ref().filter(|(id, ..)| b.source.id() == Some(id.as_str())).map(|(_, dx, dy)| Viewport { pan: pt(av.view.pan.x + dx, av.view.pan.y + dy), ..av.view }).unwrap_or(av.view);
        let pts: Vec<Point> = poly.iter().map(|p| v.to_screen(*p)).collect();
        let (fill, border) = paint(k, b, av.figure.reach.get(&b.id).copied());
        let Some((first, rest)) = pts.split_first() else { continue };
        let path = rest.iter().fold(Path::new().move_to([first.x, first.y]), |p, q| p.line_to([q.x, q.y])).close();
        if let Some(i) = av.figure.ink.get(&b.id) {
            let (fill, edge, width) = inked(k, b, i, av.figure.reach.get(&b.id).copied());
            if let Some(c) = fill {
                shape = shape.fill_path(&path, c);
            }
            let closed: Vec<Point> = pts.iter().chain(std::iter::once(first)).copied().collect();
            shape = match i.dash {
                _ if width <= 0.0 => shape,
                Some((on, off)) => dash_runs(&closed, on * v.zoom, off * v.zoom).into_iter().fold(shape, |s, run| polyline(s, &run, width * v.zoom, edge)),
                None => shape.stroke_path(&path, width * v.zoom, LineCap::Round, edge),
            };
            continue;
        }
        if let Some(c) = fill {
            shape = shape.fill_path(&path, c);
        }
        let width = if b.accent || av.figure.reach.contains_key(&b.id) { 2.0 } else { 1.0 };
        if b.dashed {
            let z = v.zoom.max(0.5);
            for s in pts.iter().chain(std::iter::once(first)).collect::<Vec<_>>().windows(2) {
                for [a, c] in dashes(*s[0], *s[1], 4.0 * z, 4.0 * z) {
                    shape = shape.line([a.x, a.y], [c.x, c.y], width, LineCap::Butt, border);
                }
            }
        } else {
            shape = shape.stroke_path(&path, width, LineCap::Butt, border);
        }
    }
    shape
}

/// An open line with round caps and joints.
fn polyline(shape: Shape, points: &[Point], width: f32, colour: Color) -> Shape {
    shape.stroke(points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), width, colour)
}

/// Every wire: its segments (dashed when it says so) and an arrowhead at its end.
fn wires_shape(av: &ArchitectureView, k: &Skin) -> Shape {
    let v = &av.view;
    let z = v.zoom;
    let mut shape = Shape::new();
    let types = if av.colours_connectors() { av.connector_types() } else { Vec::new() };
    for w in &av.figure.wires {
        let on = av.selected.as_deref() == Some(w.id.as_str());
        let typed = w.label.as_ref().and_then(|l| types.iter().position(|t| *t == l.text));
        let colour = if on || w.accent {
            k.c.bg_accent
        } else if let Some(t) = av.figure.reach.get(&w.id) {
            reach_colour(k, *t)
        } else {
            typed.map_or(k.c.text_weak, |i| type_colour(k, i))
        };
        let width = if on { 3.0 } else { 1.5 };
        let pts: Vec<Point> = w.points.iter().map(|p| v.to_screen(*p)).collect();
        if let Some(i) = av.figure.ink.get(&w.id) {
            let marked = on || w.accent || av.figure.reach.contains_key(&w.id);
            let colour = if marked { colour } else { hue(k, i.hue) };
            let width = i.width * z + if on { 1.5 } else { 0.0 };
            let head = |shape: Shape, a: Point, b: Point| match i.fill {
                Fill::Solid => shape.fill(barb(a, b, i.width * z).iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), colour),
                _ => polyline(shape, &chevron(a, b, z), 1.5 * z, colour),
            };
            shape = match i.dash {
                Some((on, off)) => dash_runs(&pts, on * z, off * z).into_iter().fold(shape, |s, run| polyline(s, &run, width, colour)),
                None => polyline(shape, &pts, width, colour),
            };
            if let ([a, b, ..], [.., c, d]) = (pts.as_slice(), pts.as_slice()) {
                if matches!(w.head, Head::Arrow | Head::Both) {
                    shape = head(shape, *c, *d);
                }
                if w.head == Head::Both {
                    shape = head(shape, *b, *a);
                }
            }
            continue;
        }
        for s in pts.windows(2) {
            if w.dashed {
                for [a, b] in dashes(s[0], s[1], 4.0 * z.max(0.5), 3.0 * z.max(0.5)) {
                    shape = shape.line([a.x, a.y], [b.x, b.y], width, LineCap::Butt, colour);
                }
            } else {
                shape = shape.line([s[0].x, s[0].y], [s[1].x, s[1].y], width, LineCap::Butt, colour);
            }
        }
        let size = 6.0 * z.max(0.6);
        let tip = |shape: Shape, a: Point, b: Point| shape.fill(arrow(a, b, size).iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), colour);
        if let [.., a, b] = pts.as_slice() {
            shape = match w.head {
                Head::Circle => ring_at(shape, *b, size * 0.8, width, colour),
                Head::None => shape,
                _ => tip(shape, *a, *b),
            };
        }
        if let (Head::Both, [a, b, ..]) = (w.head, pts.as_slice()) {
            shape = tip(shape, *b, *a);
        }
    }
    shape
}

/// An open circle of radius `r` at `c`: a modulation arc's head, one stroked path of four
/// cubic quarter arcs (fewer antialiased seams than short segments, so rasterizers agree).
fn ring_at(shape: Shape, c: Point, r: f32, width: f32, colour: Color) -> Shape {
    let k = 0.552_284_8 * r;
    let path = Path::new()
        .move_to([c.x + r, c.y])
        .cubic_to([c.x + r, c.y + k], [c.x + k, c.y + r], [c.x, c.y + r])
        .cubic_to([c.x - k, c.y + r], [c.x - r, c.y + k], [c.x - r, c.y])
        .cubic_to([c.x - r, c.y - k], [c.x - k, c.y - r], [c.x, c.y - r])
        .cubic_to([c.x + k, c.y - r], [c.x + r, c.y - k], [c.x + r, c.y])
        .close();
    shape.stroke_path(&path, width, LineCap::Butt, colour)
}

/// The drawing: a focusable group (key `architecture`, named `label`). Dragging the background
/// or the arrows pan, + and − zoom, 0 fits, Escape clears; the wheel zooms, a trackpad pans.
/// A press on the background that does not move clears the selection.
pub fn drawing<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin, label: String) -> El {
    let v = &av.view;
    let (w, h) = av.size;
    let mut children: Vec<El> = Vec::new();
    let under = || av.figure.blocks.iter().filter(|b| b.role.under());
    let over = || av.figure.blocks.iter().filter(|b| !b.role.under());
    children.push(canvas(outlines(under(), av, k)).absolute(0.0, 0.0).size(w, h).a11y_hidden());
    for b in under() {
        children.extend(block_els::<S>(b, av, k));
    }
    children.push(canvas(wires_shape(av, k)).absolute(0.0, 0.0).size(w, h).a11y_hidden());
    children.push(canvas(outlines(over(), av, k)).absolute(0.0, 0.0).size(w, h).a11y_hidden());
    for b in over() {
        children.extend(block_els::<S>(b, av, k));
    }
    for d in &av.figure.decorations {
        let Some(b) = av.figure.block(&d.block) else { continue };
        let v = av.moving.as_ref().filter(|(id, ..)| b.source.id() == Some(id.as_str())).map(|(_, dx, dy)| Viewport { pan: pt(av.view.pan.x + dx, av.view.pan.y + dy), ..av.view }).unwrap_or(av.view);
        let r = v.rect(&d.rect);
        children.push(icon_el(&av.figure.types[d.kind].icon, r.w, k, av.figure.ink.get(&d.block).map(|i| i.hue)).absolute(r.x, r.y));
    }
    for wire in av.figure.wires.iter().filter(|_| !av.hide_labels) {
        let Some(l) = &wire.label else { continue };
        let on = av.selected.as_deref() == Some(wire.id.as_str());
        let r = v.rect(&l.rect);
        let id = wire.id.clone();
        let inked = av.figure.ink.contains_key(&wire.id);
        let edge = if on { 2.5 } else if inked && !wire.accent { 0.0 } else { 1.0 };
        let pill = row()
            .key(format!("wire-{}", wire.id))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .radius(if inked { 3.0 * v.zoom } else { r.h / 2.0 })
            .fill(if inked { paper(k) } else { k.c.page })
            .border(edge, if on || wire.accent { k.c.bg_accent } else { k.c.border_base })
            .child(text(l.text.clone()).font(TextStyle::new(l.size * v.zoom, if on || l.bold { 700.0 } else if inked { 400.0 } else { 500.0 })).color(if inked { hue(k, Hue::Ink) } else { k.c.text_strong }))
            .role("button")
            .label(format!("{}{}", wire.name, if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press(move |s: &mut S| pick(s, Some(id.clone())))
            .press_on_return();
        children.push(ring(k, pill));
    }
    children.extend(quicklink::<S>(av, k));
    let zoom = row().absolute(8.0, 8.0).px(6.0).py(2.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(format!("Zoom {:.0} %", v.zoom * 100.0)).font(k.ty.small).color(k.c.text_weak)).live_region(LiveRegion::Polite);
    let ground = col().key("architecture").size(w, h);
    // A card has a plain ground; any other figure the theme's canvas.
    let el = if av.inked() { ground.fill(paper(k)) } else { k.field(ground.fill(k.c.page), w, h, v) }
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .role("group")
        .label(label)
        .focusable(true)
        .children(children)
        .child(zoom)
        .children(crate::graph_view::legend_panel("architecture-legend", "Legend", legend_rows(av, k), h, k))
        .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            let before = s.arch().selected.clone();
            let handled = s.canvas_key(ev) || s.arch_mut().key(ev);
            // Delete may have queued a proposal: a host that answers at once does so now.
            if handled && s.arch().editing.as_ref().is_some_and(|ed| ed.proposals.waiting().next().is_some()) {
                s.proposed();
            }
            if s.arch().selected != before {
                s.selection_changed();
            }
            handled
        })
        .on_drag(|s: &mut S, g: &mut Drag, _: &mut Tx| {
            let a = s.arch_mut();
            match g.phase {
                Phase::Down => a.grab = a.view.pan,
                Phase::Move => {
                    a.view.pan = pt(a.grab.x + g.dx, a.grab.y + g.dy);
                    a.view.clamp(&a.figure.bounds);
                }
                Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 && a.selected.is_some() => pick(s, None),
                Phase::Up => {}
            }
        })
        .on_wheel(|s: &mut S, e: WheelEvent, _: &mut Tx| {
            let a = s.arch_mut();
            if e.precise || e.touch {
                a.pan(e.dx, e.dy);
            } else {
                let b = a.figure.bounds;
                a.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &b);
            }
            true
        });
    ring(k, el)
}

/// The list alternative: every block and every wire as a named, pressable row, same selection.
pub fn list<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> El {
    let entry = |id: &str, words: &str| {
        let on = av.selected.as_deref() == Some(id);
        let id = id.to_owned();
        Button::new(if on { format!("{words} (selected)") } else { words.to_owned() })
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut S| pick(s, Some(id.clone())))
            .build(k)
            .press_on_return()
    };
    let f = &av.figure;
    let blocks = f.blocks.iter().filter(|b| b.role != Role::Chip).map(|b| entry(&b.id, &b.name));
    let wires = f.wires.iter().map(|w| entry(&w.id, &w.name));
    col()
        .key("architecture-list")
        .w(av.size.0)
        .gap(k.s(6.0))
        .child(text("Elements").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Elements").gap(k.s(2.0)).children(blocks))
        .child(text("Connections").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Connections").gap(k.s(2.0)).children(wires))
}

/// A type decorator's icon, `side` points square: its cells, or its letters in a ring. With a hue
/// a vector icon is a stencil: white parts are the ground, all others the hue, without a frame.
fn icon_el(icon: &Icon, side: f32, k: &Skin, ink: Option<Hue>) -> El {
    match icon {
        Icon::Cells { size, cells } => {
            let s = side / size.max(1.0);
            let shape = cells.iter().filter(|(_, Rgba(.., a))| *a > 0).fold(Shape::new(), |sh, (c, Rgba(r, g, b, a))| {
                let colour = rune::color::hex(&format!("#{r:02x}{g:02x}{b:02x}")).unwrap_or(k.c.text_strong).alpha(*a as f32 / 255.0);
                sh.rect([c.x * s, c.y * s, c.w * s, c.h * s], colour)
            });
            canvas(shape).size(side, side).a11y_hidden()
        }
        Icon::Vector { size, parts } => {
            // Stroke widths stay in points under a view box: scale them with the icon. Rune draws
            // dashed strokes solid.
            let inner = if ink.is_some() { side } else { side - 2.0 };
            let stencil = ink.map(|h| (hue(k, h), paper(k)));
            let k = inner / size.max(1.0);
            let colour = |Rgba(r, g, b, a): Rgba| if let Some((dark, white)) = stencil { if (r, g, b) == (255, 255, 255) { white } else { dark } } else { rune::color::hex(&format!("#{r:02x}{g:02x}{b:02x}")).unwrap_or(Color::WHITE).alpha(a as f32 / 255.0) };
            let shape = parts.iter().fold(Shape::new().view_box(*size, *size), |sh, p| {
                let sh = match p.fill {
                    Some(c) => sh.fill_svg(&p.d, colour(c)),
                    None => sh,
                };
                match p.stroke {
                    Some((c, w)) => sh.stroke_svg(&p.d, w * k, LineCap::Round, colour(c)),
                    None => sh,
                }
            });
            // In a rounded frame of its own colour, transparent inside, as Dafrion draws it.
            let framed = row().size(side, side).center().radius(3.0).child(canvas(shape).size(inner, inner)).a11y_hidden();
            match frame(parts).filter(|_| ink.is_none()) {
                Some(c) => framed.border(0.75, colour(c)),
                None => framed,
            }
        }
        Icon::Letters(l) => row()
            .size(side, side)
            .center()
            .radius(side / 2.0)
            .fill(k.c.page)
            .border(1.0, k.c.border_strong)
            .child(text(l.clone()).font(TextStyle::new(side * if l.chars().count() > 1 { 0.42 } else { 0.6 }, 700.0)).color(k.c.text_strong))
            .a11y_hidden(),
    }
}

/// The figure's legend rows: what its lines and boxes mean, in words.
fn legend_rows(av: &ArchitectureView, k: &Skin) -> Vec<El> {
    let shown = if av.hide_legend { &[][..] } else { &av.figure.legend[..] };
    let types = if av.hide_legend || !av.colours_connectors() { Vec::new() } else { av.connector_types() };
    let connectors = types.into_iter().enumerate().map(|(i, t)| {
        let colour = type_colour(k, i);
        let mark = canvas(Shape::new().line([2.0, 7.0], [36.0, 7.0], 2.0, LineCap::Butt, colour)).size(42.0, 14.0).a11y_hidden();
        row().gap(k.s(6.0)).center_y().child(mark).child(text(t).font(k.ty.small).color(k.c.text_strong))
    });
    let entries = shown.iter().map(|(swatch, words)| {
        let mark = match swatch {
            Swatch::Line | Swatch::Dashed | Swatch::AccentLine | Swatch::CircleLine => {
                let colour = if *swatch == Swatch::AccentLine { k.c.bg_accent } else { k.c.text_weak };
                let segs = if *swatch == Swatch::Dashed { dashes(pt(2.0, 7.0), pt(40.0, 7.0), 4.0, 3.0) } else { vec![[pt(2.0, 7.0), pt(36.0, 7.0)]] };
                let mut shape = segs.into_iter().fold(Shape::new(), |s, [a, b]| s.line([a.x, a.y], [b.x, b.y], 1.5, LineCap::Butt, colour));
                if *swatch == Swatch::CircleLine {
                    shape = ring_at(shape, pt(36.0, 7.0), 4.0, 1.5, colour);
                }
                canvas(shape).size(42.0, 14.0).a11y_hidden()
            }
            Swatch::Type(t) => row().size(42.0, 14.0).center().child(icon_el(&av.figure.types[*t].icon, 14.0, k, None)).a11y_hidden(),
            _ => {
                let mut b = row().size(36.0, 12.0).radius(2.0);
                b = match swatch {
                    Swatch::AccentBox => b.fill(k.c.layer_02).border(2.0, k.c.bg_accent),
                    Swatch::DashedBox => b.border(1.0, k.c.border_strong).border_dash(4.0, 3.0),
                    Swatch::StrongBox => b.fill(k.c.layer_03).border(1.0, k.c.border_strong),
                    Swatch::WeakBox => b.fill(k.c.layer_01).border(1.0, k.c.border_strong),
                    Swatch::Mark(d) => b.fill([k.c.border_strong, k.c.text_weak, k.c.layer_03, k.c.page][(*d).min(3)]).border(1.0, k.c.border_strong),
                    Swatch::Reach(t) => b.fill(k.c.layer_02).border(2.0, reach_colour(k, *t)),
                    _ => b.fill(k.c.layer_02).border(1.0, k.c.border_strong),
                };
                row().size(42.0, 14.0).center().child(b).a11y_hidden()
            }
        };
        row().gap(k.s(6.0)).center_y().child(mark).child(text(words.clone()).font(k.ty.small).color(k.c.text_strong))
    });
    entries.chain(connectors).collect()
}

/// Over-budget notes, under the drawing.
fn notes(av: &ArchitectureView, k: &Skin) -> El {
    let notes = av.figure.notes.iter().map(|n| text(format!("Over budget: {n}")).font(k.ty.small).color(k.c.warning.fg).wrap());
    col().w(av.size.0).gap(k.s(2.0)).children(notes).live_region(LiveRegion::Polite)
}

/// The legend and the notes under the list alternative; the drawing holds its own legend.
pub fn legend(av: &ArchitectureView, k: &Skin) -> El {
    col().key("architecture-legend").w(av.size.0).gap(k.s(2.0)).role("list").label("Legend").children(legend_rows(av, k)).child(notes(av, k))
}

/// A connector type's colour: the theme's distinct colours in turn. Accent is left out, as it
/// marks the selection and the view's emphasis.
fn type_colour(k: &Skin, i: usize) -> Color {
    [k.link, k.c.success.fg, k.c.warning.fg, k.c.danger.fg, k.stale][i % 5]
}

fn tool<S: HasArchitectureView>(label: &str, k: &Skin, f: fn(&mut ArchitectureView)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).on_press(move |s: &mut S| f(s.arch_mut())).build(k).press_on_return()
}

/// The quicklink handle at the selected element's top-right corner and, when open, its menu:
/// every valid link from there to a new or an existing element, nothing else.
fn quicklink<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> Vec<El> {
    let (Some(ed), Some(id)) = (&av.editing, av.selected.as_deref()) else { return Vec::new() };
    let Some(b) = av.figure.block(id).filter(|b| matches!(b.role, Role::Node | Role::Scope | Role::Band)) else { return Vec::new() };
    let r = av.view.rect(&b.rect);
    let (x, y) = (r.x + r.w - 10.0, r.y - 10.0);
    let options = quicklinks(&ed.metamodel, &ed.landscape, id);
    let handle = row()
        .key("quicklink")
        .absolute(x, y)
        .size(20.0, 20.0)
        .center()
        .radius(10.0)
        .fill(k.c.bg_accent)
        .child(text(if ed.quick { "×" } else { "+" }).font(k.ty.small_medium).color(k.c.page))
        .role("button")
        .label(format!("Quicklink from {}: {} valid links. Insert opens it too.", b.name.split(',').next().unwrap_or(""), options.len()))
        .focusable(true)
        .on_press(|s: &mut S| s.arch_mut().toggle_quick())
        .press_on_return();
    let mut out = vec![ring(k, handle)];
    if ed.quick {
        let items: Vec<El> = if options.is_empty() {
            vec![text("No valid link from here.").font(k.ty.small).color(k.c.text_weak)]
        } else {
            options
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    Button::new(q.label.clone())
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut S| {
                            s.arch_mut().quicklink(i);
                            s.proposed();
                        })
                        .build(k)
                        .press_on_return()
                        .key(format!("quick-{i}"))
                })
                .collect()
        };
        let menu = col().key("quicklink-menu").absolute(x + 24.0, y).padding(k.s(4.0)).gap(k.s(2.0)).radius(k.radius.md).fill(k.c.layer_02).border(1.0, k.c.border_strong).role("menu").label("Quicklinks").children(items);
        out.push(menu);
    }
    out
}

/// The toolbox: each element kind of the host's metamodel, enabled only where the selection
/// lets it go, saying where a new one goes or why it cannot. Empty when read-only.
pub fn toolbox_panel<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> El {
    let Some(ed) = &av.editing else { return col() };
    let name = |id: &Option<String>| id.as_deref().map_or_else(|| "the top level".to_owned(), |p| ed.landscape.scope(p).map_or_else(|| p.to_owned(), |s| s.name.clone()));
    let tools = toolbox(&ed.metamodel, &ed.landscape, av.selected.as_deref()).into_iter().map(|t| {
        let (ok, says) = match &t.place {
            Ok(p) => (true, format!("in {}", name(p))),
            Err(why) => (false, format!("Not here: {why}.")),
        };
        let kind = t.kind.id.clone();
        let button = Button::new(t.kind.name.clone())
            .variant(ButtonVariant::Outline)
            .disabled(!ok)
            .on_press(move |s: &mut S| {
                s.arch_mut().create(&kind);
                s.proposed();
            })
            .build(k)
            .press_on_return()
            .key(format!("tool-{}", t.kind.id))
            .label(format!("Add a {} {says}", t.kind.name.to_lowercase()));
        col().gap(k.s(2.0)).child(button).child(text(says).font(k.ty.small).color(if ok { k.c.text_weak } else { k.c.warning.fg }).wrap())
    });
    col()
        .key("toolbox")
        .w(220.0)
        .gap(k.s(8.0))
        .role("toolbar")
        .label("Toolbox")
        .child(text("Toolbox").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(text("Select a zone to add into it. Only what the host's metamodel allows here is enabled.").font(k.ty.small).color(k.c.text_weak).wrap())
        .children(tools)
}

/// Zoom, fit, the list alternative, connector labels and colours, the legend and SVG export, then the notice and the selection.
pub fn toolbar<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> El {
    let tools = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .child(tool::<S>("Zoom in", k, |a| a.zoom(ZOOM_STEP)))
        .child(tool::<S>("Zoom out", k, |a| a.zoom(1.0 / ZOOM_STEP)))
        .child(tool::<S>("Fit", k, ArchitectureView::fit))
        .child(tool::<S>(if av.as_list { "Show as drawing" } else { "Show as list" }, k, |a| a.as_list ^= true))
        .child(tool::<S>(if av.hide_labels { "Show connector labels" } else { "Hide connector labels" }, k, |a| a.hide_labels ^= true))
        .children((!av.hide_labels).then(|| tool::<S>(if av.colour_by_type { "One colour" } else { "Colour by type" }, k, |a| a.colour_by_type ^= true)))
        .children((!av.figure.legend.is_empty() || av.colours_connectors()).then(|| tool::<S>(if av.hide_legend { "Show legend" } else { "Hide legend" }, k, |a| a.hide_legend ^= true)))
        .child(tool::<S>("Export SVG", k, ArchitectureView::export_svg))
        .children(av.editing.as_ref().map(|_| {
            Button::new("Undo")
                .variant(ButtonVariant::Outline)
                .disabled(!av.can_undo())
                .on_press(|s: &mut S| {
                    s.arch_mut().undo();
                    s.proposed();
                })
                .build(k)
                .press_on_return()
                .key("undo")
                .label(if av.can_undo() { "Undo the last change (Ctrl+Z)" } else { "Undo: nothing to undo" })
        }))
        // View edits: the model keeps what is removed here (ADR-023).
        .children(av.removable_selection().map(|_| tool::<S>("Remove from diagram", k, ArchitectureView::remove_from_diagram).key("remove-from-diagram")))
        .children(av.editing.as_ref().filter(|ed| !ed.hidden.is_empty()).map(|ed| tool::<S>(&format!("Show {} removed", ed.hidden.len()), k, ArchitectureView::show_hidden).key("show-removed")));
    let status = match (&av.notice, av.selected_name()) {
        (Some(n), _) => n.clone(),
        (None, Some(s)) => format!("Selected: {s} (ID {})", av.selected.as_deref().unwrap_or_default()),
        (None, None) if av.editing.is_some() => "Add from the toolbox, or select an element to edit it in the inspector, use its + quicklink (Insert), drag it into another zone or delete it (Delete); Ctrl+Z undoes. Drag the background or arrows pan, + and − zoom, 0 fits.".to_owned(),
        (None, None) => "Read-only. Tab moves between elements; Return selects. Drag or arrows pan, + and − zoom, 0 fits.".to_owned(),
    };
    let status = if av.wider_than_view() { format!("Wider than the view: drag, arrows or a trackpad pan to the rest. {status}") } else { status };
    col().gap(k.s(6.0)).child(tools).child(text(status).font(k.ty.small).color(k.c.text_weak).wrap().live_region(LiveRegion::Polite))
}

/// The inspector: the selection's stable id and kind, its name, tag and note (a link: its
/// label) to edit, the scopes it may move to, and Delete. Return in a field, or *Apply*,
/// proposes what changed; each is a proposal the host answers. Empty when read-only or
/// nothing editable is selected.
pub fn inspector<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> El {
    let (Some(ed), Some(id)) = (&av.editing, av.editable_selection()) else {
        return col().key("inspector").w(220.0).gap(k.s(6.0)).child(text("Inspector").font(k.ty.body_medium).color(k.c.text_strong).role("heading")).child(text("Select an element or a connection to edit it.").font(k.ty.small).color(k.c.text_weak).wrap());
    };
    let l = &ed.landscape;
    let link = l.links.iter().find(|x| x.id == id);
    let kind = match link {
        Some(x) => ed.metamodel.link(&x.kind).map_or_else(|| "Link".to_owned(), |k| format!("Link: {}", k.name)),
        None => kind_of(l, id).and_then(|k| ed.metamodel.element(k)).map_or_else(|| "Element".to_owned(), |k| k.name.clone()),
    };
    let fields = av.drafts.0.iter().enumerate().map(|(i, draft)| {
        let word = if link.is_some() { "Label" } else { ["Name", "Tag", "Note"][i] };
        let input = TextInput::new(draft)
            .label(word)
            .placeholder(if i == 0 && link.is_none() { "required" } else { "empty" })
            .width(None)
            .on_edit(move |s: &mut S| &mut s.arch_mut().drafts.0[i])
            .on_submit(move |s: &mut S, _: &mut Tx| {
                if s.arch_mut().set_field(i) {
                    s.proposed();
                }
            })
            .build(k)
            .key(format!("field-{i}"));
        // The field's name on screen too, not only for assistive technology.
        col().gap(k.s(2.0)).child(text(word).font(k.ty.small).color(k.c.text_weak)).child(input)
    });
    let apply = Button::new("Apply")
        .variant(ButtonVariant::Submit)
        .on_press(|s: &mut S| {
            // One proposal per changed field; a host that answers at once publishes each before
            // the next is proposed, so none goes stale.
            for i in 0..Field::ALL.len() {
                if s.arch_mut().set_field(i) {
                    s.proposed();
                }
            }
        })
        .build(k)
        .press_on_return()
        .key("apply");
    let delete = Button::new("Delete from model")
        .variant(ButtonVariant::Danger)
        .on_press(|s: &mut S| {
            s.arch_mut().delete();
            s.proposed();
        })
        .build(k)
        .press_on_return()
        .key("delete");
    let mut panel = col()
        .key("inspector")
        .w(220.0)
        .gap(k.s(8.0))
        .role("group")
        .label("Inspector")
        .child(text("Inspector").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(text(format!("ID {id}")).font(k.ty.small_medium).color(k.c.text_strong).key("inspector-id"))
        .child(text(kind).font(k.ty.small).color(k.c.text_weak))
        .children(fields)
        .child(row().gap(k.s(8.0)).child(apply).child(delete));
    if link.is_none() {
        // Where it may go: the top level and every scope the metamodel allows, but not here.
        let here = place_of(l, id);
        let kind = kind_of(l, id).unwrap_or_default();
        let places = std::iter::once(None).chain(l.scopes.iter().filter(|s| s.id != id).map(|s| Some(s.id.clone()))).filter(|p| *p != here && !inside(l, p.as_deref(), id) && ed.metamodel.placeable(l, kind, p.as_deref()).is_ok());
        let moves: Vec<El> = places
            .map(|p| {
                let name = p.as_deref().map_or_else(|| "the top level".to_owned(), |p| l.scope(p).map_or_else(|| p.to_owned(), |s| s.name.clone()));
                let (target, who) = (p.clone(), id.to_owned());
                Button::new(format!("Move to {name}"))
                    .variant(ButtonVariant::Outline)
                    .on_press(move |s: &mut S| {
                        s.arch_mut().move_to(&who, target.clone());
                        s.proposed();
                    })
                    .build(k)
                    .press_on_return()
                    .key(format!("move-{}", p.as_deref().unwrap_or("top")))
            })
            .collect();
        if !moves.is_empty() {
            panel = panel.child(col().gap(k.s(4.0)).children(moves));
        }
    }
    panel
}

/// Whether scope `p` is `id` or one of its scopes, so `id` cannot move there.
fn inside<'a>(l: &'a Landscape, mut p: Option<&'a str>, id: &str) -> bool {
    while let Some(s) = p {
        if s == id {
            return true;
        }
        p = l.scope(s).and_then(|x| x.parent.as_deref());
    }
    false
}

/// The drawing (or its list alternative) and the legend under it; the toolbox and the
/// inspector beside them when the canvas edits.
pub fn main<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin, label: String) -> El {
    let body = if av.as_list { col().gap(k.s(8.0)).child(list::<S>(av, k)).child(legend(av, k)) } else { col().gap(k.s(8.0)).child(drawing::<S>(av, k, label)).child(notes(av, k)) };
    if av.editing.is_none() {
        return body;
    }
    // The inspector first: once something is selected it is what a person works in.
    let side = col().gap(k.s(20.0)).child(inspector::<S>(av, k)).child(toolbox_panel::<S>(av, k));
    row().gap(k.s(16.0)).align_y(rune::Align::Start).child(side).child(body)
}

#[cfg(test)]
mod remove_tests {
    use super::*;
    use dionysus_visualization::canvas::{typed_web_shop, web_shop_metamodel};

    // ADR-023 step 5: removing from a diagram is a view edit; deleting is a model proposal.
    #[test]
    fn remove_from_diagram_leaves_the_model_and_delete_proposes() {
        let l = typed_web_shop();
        let c = l.components.iter().find(|c| l.links.iter().any(|k| k.from == c.id || k.to == c.id)).unwrap().id.clone();
        let mut av = ArchitectureView::editable(l.clone(), Notation::Architecture, Revision(1), web_shop_metamodel(), (900.0, 600.0)).unwrap();
        av.selected = Some(c.clone());
        av.remove_from_diagram();
        let ed = av.editing.as_ref().unwrap();
        assert_eq!(ed.landscape, l, "the model is unchanged");
        assert!(ed.proposals.log.is_empty(), "nothing was sent to the host");
        assert!(av.figure.blocks.iter().all(|b| b.source.id() != Some(c.as_str())), "no occurrence of it is drawn");
        assert!(av.figure.wires.iter().all(|w| l.links.iter().find(|k| Some(k.id.as_str()) == w.source.id()).is_none_or(|k| k.from != c && k.to != c)), "nor its links");
        // A new revision keeps it removed; showing brings it back.
        av.adopt(Revision(2), l.clone());
        assert!(av.figure.block(&c).is_none());
        av.show_hidden();
        assert!(av.figure.block(&c).is_some());
        // Delete from model is a proposal the host answers.
        av.selected = Some(c);
        av.delete();
        assert_eq!(av.editing.as_ref().unwrap().proposals.log.len(), 1);
        assert_eq!(av.editing.as_ref().unwrap().landscape, l, "nothing changes until the host answers");
    }
    #[test]
    fn hidden_connector_labels_are_left_out_of_the_export_and_survive_a_revision() {
        let l = typed_web_shop();
        let mut av = ArchitectureView::editable(l.clone(), Notation::Architecture, Revision(1), web_shop_metamodel(), (900.0, 600.0)).unwrap();
        // A label is drawn on a pill, the only rectangle with this corner radius.
        let pill = r##"rx="8" fill="white" stroke="#bbb""##;
        assert!(av.svg().contains(pill), "the web shop labels its links");
        av.hide_labels = true;
        assert!(!av.svg().contains(pill), "no label in the export");
        assert!(av.figure.wires.iter().any(|w| w.label.is_some()), "the figure keeps them for the list");
        av.adopt(Revision(2), l);
        assert!(av.hide_labels);
        // Hidden labels colour the connectors by type, so the legend can name them.
        assert!(av.colours_connectors() && !av.colour_by_type);
        let types = av.connector_types();
        let labelled: BTreeSet<&str> = av.figure.wires.iter().filter_map(|w| w.label.as_ref()).map(|l| l.text.as_str()).collect();
        assert_eq!(types.len(), labelled.len(), "one entry per type: {types:?}");
        av.hide_labels = false;
        assert!(!av.colours_connectors());
        av.colour_by_type = true;
        assert!(av.colours_connectors());
    }
}
