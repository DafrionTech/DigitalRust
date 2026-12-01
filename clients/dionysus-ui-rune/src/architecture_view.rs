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
//! Without a metamodel the canvas is read-only.

use crate::graph_view::ring;
use crate::render::Skin;
use dionysus_visualization::architecture::{Align, Block, Figure, Head, Landscape, Notation, Role, Run, Swatch, Tone, arrow, figure, svg};
use dionysus_visualization::canvas::{CanvasEdit, Metamodel, fresh, name_for, quicklinks, toolbox};
use dionysus_visualization::edit::{HostAnswer, Proposal, ProposalId, Proposals, Revision, Snapshot};
use dionysus_visualization::{Point, Viewport, dashes, pt};
use rune::{Color, El, Key, KeyEvent, LineCap, LiveRegion, Path, Shape, TextStyle, Tx, WheelEvent, canvas, col, row, text};
use rune_kit::{Button, ButtonVariant};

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
}

impl ArchitectureView {
    pub fn new(figure: Figure, size: (f32, f32)) -> ArchitectureView {
        let view = Viewport::fit(size, &figure.bounds);
        let mut v = ArchitectureView { figure, view, size, selected: None, as_list: false, export_name: "architecture".into(), notice: None, editing: None };
        v.fit();
        v
    }

    /// A canvas that creates: `landscape` at `revision` drawn as `notation`, with `metamodel`.
    pub fn editable(landscape: Landscape, notation: Notation, revision: Revision, metamodel: Metamodel, size: (f32, f32)) -> Result<ArchitectureView, String> {
        if notation == Notation::Delta {
            return Err("an architecture delta compares two snapshots; it is not edited".into());
        }
        let mut v = ArchitectureView::new(figure(notation, &landscape)?, size);
        v.editing = Some(Editing { metamodel, landscape, notation, revision, proposals: Proposals::default(), quick: false, expect: None });
        Ok(v)
    }

    /// Queues `edit` as a proposal against the last published revision.
    pub fn propose(&mut self, edit: CanvasEdit) {
        let Some(ed) = &mut self.editing else { return };
        let title = ed.metamodel.title(&ed.landscape, &edit);
        ed.expect = edit.created().map(str::to_owned);
        ed.quick = false;
        ed.proposals.propose(Proposal::Canvas { edit, title }, &Snapshot { revision: ed.revision, graph: Default::default() });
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
        match figure(ed.notation, &landscape) {
            Ok(f) => self.figure = f,
            Err(e) => {
                self.notice = Some(format!("Could not draw revision {}: {e}.", revision.0));
                return;
            }
        }
        ed.revision = revision;
        ed.landscape = landscape;
        if let Some(id) = ed.expect.take().filter(|id| self.figure.block(id).is_some()) {
            self.selected = Some(id);
        }
        if self.selected.as_deref().is_some_and(|id| self.figure.block(id).is_none() && !self.figure.wires.iter().any(|w| w.id == id)) {
            self.selected = None;
        }
        self.fit();
    }

    /// The whole figure in view, except a delta too wide for that: it opens at [`DELTA_ZOOM`]
    /// with its Before panel at the left edge.
    pub fn fit(&mut self) {
        let b = self.figure.bounds;
        self.view = Viewport::fit(self.size, &b);
        if self.figure.notation == Notation::Delta && self.view.zoom < DELTA_ZOOM {
            self.view.zoom = DELTA_ZOOM;
            self.view.pan = pt(24.0 - b.x * DELTA_ZOOM, self.size.1 / 2.0 - b.center().y * DELTA_ZOOM);
        }
    }

    /// Whether part of the figure is out of view sideways.
    pub fn wider_than_view(&self) -> bool {
        let r = self.view.rect(&self.figure.bounds);
        r.x < 0.0 || r.x + r.w > self.size.0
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
        if id != self.selected
            && let Some(ed) = &mut self.editing
        {
            ed.quick = false;
        }
        self.selected = id;
    }

    /// What the selection is called, for the status line.
    pub fn selected_name(&self) -> Option<String> {
        let id = self.selected.as_deref()?;
        self.figure.blocks.iter().find(|b| b.id == id).map(|b| b.name.clone()).or_else(|| self.figure.wires.iter().find(|w| w.id == id).map(|w| w.name.clone()))
    }

    pub fn svg(&self) -> String {
        svg(&self.figure)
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
    /// Escape closes it or clears the selection.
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
            Key::Escape if self.selected.is_some() => self.selected = None,
            _ => return false,
        }
        true
    }
}

fn tone(k: &Skin, t: Tone) -> Color {
    match t {
        Tone::Strong => k.c.text_strong,
        Tone::Weak => k.c.text_weak,
        Tone::Warn => k.c.warning.fg,
    }
}

/// A block's fill (none when dashed: it is outside, or gone) and border colour.
fn paint(k: &Skin, b: &Block) -> (Option<Color>, Color) {
    let border = if b.accent { k.c.bg_accent } else if b.role == Role::Scope { k.c.border_base } else { k.c.border_strong };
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
    };
    (fill, border)
}

fn run_el(t: &Run, v: &Viewport, k: &Skin) -> El {
    let r = v.rect(&t.rect);
    let align = match t.align {
        Align::Start => rune::Align::Start,
        Align::Middle => rune::Align::Center,
        Align::End => rune::Align::End,
    };
    // A box the run's height, centring one line of text across its width.
    let words = text(t.text.clone()).font(TextStyle::new(t.size * v.zoom, if t.bold { 650.0 } else { 400.0 })).color(tone(k, t.tone)).align(align).w(r.w);
    row().absolute(r.x, r.y).size(r.w, r.h).center_y().child(words).a11y_hidden()
}

/// One block and its text, as root children: the block a pressable, named button (a chip is
/// part of its node's name, so it is not focusable itself).
fn block_els<S: HasArchitectureView>(b: &Block, av: &ArchitectureView, k: &Skin) -> Vec<El> {
    let v = &av.view;
    let r = v.rect(&b.rect);
    let on = av.selected.as_deref() == Some(b.id.as_str());
    let (fill, border) = paint(k, b);
    let mut e = row().key(format!("arch-{}", b.id)).absolute(r.x, r.y).size(r.w, r.h).radius(6.0 * v.zoom);
    if let Some(c) = fill {
        e = e.fill(c);
    }
    // Selected: a three-point accent border and the word, not the colour alone.
    e = e.border(if on { 3.0 } else if b.accent { 2.0 } else { 1.0 }, if on { k.c.bg_accent } else { border });
    if b.dashed {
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
                .on_press(move |s: &mut S| s.arch_mut().select(Some(id.clone())))
                .press_on_return(),
        );
    } else {
        e = e.a11y_hidden();
    }
    std::iter::once(e).chain(b.runs.iter().map(|t| run_el(t, v, k))).collect()
}

/// Every wire: its segments (dashed when it says so) and an arrowhead at its end.
fn wires_shape(av: &ArchitectureView, k: &Skin) -> Shape {
    let v = &av.view;
    let z = v.zoom;
    let mut shape = Shape::new();
    for w in &av.figure.wires {
        let on = av.selected.as_deref() == Some(w.id.as_str());
        let colour = if on || w.accent { k.c.bg_accent } else { k.c.text_weak };
        let width = if on { 3.0 } else { 1.5 };
        let pts: Vec<Point> = w.points.iter().map(|p| v.to_screen(*p)).collect();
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

/// The drawing: a focusable group (key `architecture`, named `label`). Arrows pan, + and −
/// zoom, 0 fits, Escape clears; the wheel zooms, a trackpad pans.
pub fn drawing<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin, label: String) -> El {
    let v = &av.view;
    let (w, h) = av.size;
    let mut children: Vec<El> = Vec::new();
    for b in av.figure.blocks.iter().filter(|b| b.role.under()) {
        children.extend(block_els::<S>(b, av, k));
    }
    children.push(canvas(wires_shape(av, k)).absolute(0.0, 0.0).size(w, h).a11y_hidden());
    for b in av.figure.blocks.iter().filter(|b| !b.role.under()) {
        children.extend(block_els::<S>(b, av, k));
    }
    for wire in &av.figure.wires {
        let Some(l) = &wire.label else { continue };
        let on = av.selected.as_deref() == Some(wire.id.as_str());
        let r = v.rect(&l.rect);
        let id = wire.id.clone();
        let pill = row()
            .key(format!("wire-{}", wire.id))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .radius(r.h / 2.0)
            .fill(k.c.bg_base)
            .border(if on { 2.5 } else { 1.0 }, if on || wire.accent { k.c.bg_accent } else { k.c.border_base })
            .child(text(l.text.clone()).font(TextStyle::new(l.size * v.zoom, if on || l.bold { 700.0 } else { 500.0 })).color(k.c.text_strong))
            .role("button")
            .label(format!("{}{}", wire.name, if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press(move |s: &mut S| s.arch_mut().select(Some(id.clone())))
            .press_on_return();
        children.push(ring(k, pill));
    }
    children.extend(quicklink::<S>(av, k));
    let zoom = row().absolute(8.0, h - 26.0).px(6.0).py(2.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(format!("Zoom {:.0} %", v.zoom * 100.0)).font(k.ty.small).color(k.c.text_weak)).live_region(LiveRegion::Polite);
    let el = col()
        .key("architecture")
        .size(w, h)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .role("group")
        .label(label)
        .focusable(true)
        .children(children)
        .child(zoom)
        .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| s.arch_mut().key(ev))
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
            .on_press(move |s: &mut S| s.arch_mut().select(Some(id.clone())))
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

/// The figure's legend (what its lines and boxes mean, in words) and any over-budget notes.
pub fn legend(av: &ArchitectureView, k: &Skin) -> El {
    let entries = av.figure.legend.iter().map(|(swatch, words)| {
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
            _ => {
                let mut b = row().size(36.0, 12.0).radius(2.0);
                b = match swatch {
                    Swatch::AccentBox => b.fill(k.c.layer_02).border(2.0, k.c.bg_accent),
                    Swatch::DashedBox => b.border(1.0, k.c.border_strong).border_dash(4.0, 3.0),
                    Swatch::StrongBox => b.fill(k.c.layer_03).border(1.0, k.c.border_strong),
                    Swatch::WeakBox => b.fill(k.c.layer_01).border(1.0, k.c.border_strong),
                    _ => b.fill(k.c.layer_02).border(1.0, k.c.border_strong),
                };
                row().size(42.0, 14.0).center().child(b).a11y_hidden()
            }
        };
        row().gap(k.s(6.0)).center_y().child(mark).child(text(words.clone()).font(k.ty.small).color(k.c.text_strong))
    });
    let notes = av.figure.notes.iter().map(|n| text(format!("Over budget: {n}")).font(k.ty.small).color(k.c.warning.fg).wrap());
    col().key("architecture-legend").w(av.size.0).gap(k.s(2.0)).role("list").label("Legend").children(entries).child(col().gap(k.s(2.0)).children(notes).live_region(LiveRegion::Polite))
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
        .child(text(if ed.quick { "×" } else { "+" }).font(k.ty.small_medium).color(k.c.bg_base))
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

/// Zoom, fit, the list alternative and SVG export, then the notice and the selection.
pub fn toolbar<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin) -> El {
    let tools = row()
        .gap(k.s(8.0))
        .flex_wrap()
        .child(tool::<S>("Zoom in", k, |a| a.zoom(ZOOM_STEP)))
        .child(tool::<S>("Zoom out", k, |a| a.zoom(1.0 / ZOOM_STEP)))
        .child(tool::<S>("Fit", k, ArchitectureView::fit))
        .child(tool::<S>(if av.as_list { "Show as drawing" } else { "Show as list" }, k, |a| a.as_list ^= true))
        .child(tool::<S>("Export SVG", k, ArchitectureView::export_svg));
    let status = match (&av.notice, av.selected_name()) {
        (Some(n), _) => n.clone(),
        (None, Some(s)) => format!("Selected: {s}"),
        (None, None) if av.editing.is_some() => "Add from the toolbox, or select an element and use its + quicklink (Insert). Arrows pan, + and − zoom, 0 fits.".to_owned(),
        (None, None) => "Read-only. Tab moves between elements; Return selects. Arrows pan, + and − zoom, 0 fits.".to_owned(),
    };
    let status = if av.wider_than_view() { format!("Wider than the view: arrows or a trackpad pan to the rest. {status}") } else { status };
    col().gap(k.s(6.0)).child(tools).child(text(status).font(k.ty.small).color(k.c.text_weak).wrap().live_region(LiveRegion::Polite))
}

/// The drawing (or its list alternative) and the legend under it; the toolbox beside them when
/// the canvas creates.
pub fn main<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin, label: String) -> El {
    let body = col().gap(k.s(8.0)).child(if av.as_list { list::<S>(av, k) } else { drawing::<S>(av, k, label) }).child(legend(av, k));
    if av.editing.is_none() {
        return body;
    }
    row().gap(k.s(16.0)).align_y(rune::Align::Start).child(toolbox_panel::<S>(av, k)).child(body)
}
