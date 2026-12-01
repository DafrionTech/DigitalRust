//! DigitalRust #63 on Rune, read-only: ArchitectureCanvas paints a [`Figure`] from
//! `dionysus_visualization::architecture` (scopes and bands, then wires, then nodes, chips and
//! ledger lines, then wire labels) and owns only presentation: zoom, pan, selection, the list
//! alternative and SVG export. Every block is a focusable button named for assistive
//! technology; every wire is named on its label or, unlabelled, in the list alternative. Keys:
//! `arch-{id}` for blocks and `wire-{id}` for labels. The host owns the model; nothing here
//! proposes an edit.

use crate::graph_view::ring;
use crate::render::Skin;
use dionysus_visualization::architecture::{Align, Block, Figure, Notation, Role, Run, Swatch, Tone, arrow, svg};
use dionysus_visualization::{Point, Viewport, dashes, pt};
use rune::{Color, El, Key, KeyEvent, LineCap, LiveRegion, Shape, TextStyle, Tx, WheelEvent, canvas, col, row, text};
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
}

/// The least zoom a delta opens at: its three panels scroll sideways rather than shrink to
/// illegible labels.
pub const DELTA_ZOOM: f32 = 0.8;

/// A host state that holds an architecture canvas.
pub trait HasArchitectureView: 'static {
    fn arch(&self) -> &ArchitectureView;
    fn arch_mut(&mut self) -> &mut ArchitectureView;
}

impl ArchitectureView {
    pub fn new(figure: Figure, size: (f32, f32)) -> ArchitectureView {
        let view = Viewport::fit(size, &figure.bounds);
        let mut v = ArchitectureView { figure, view, size, selected: None, as_list: false, export_name: "architecture".into(), notice: None };
        v.fit();
        v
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

    /// Arrows pan, + and − zoom, 0 fits, Escape clears the selection.
    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        match &ev.key {
            Key::Left => self.pan(STEP, 0.0),
            Key::Right => self.pan(-STEP, 0.0),
            Key::Up => self.pan(0.0, STEP),
            Key::Down => self.pan(0.0, -STEP),
            Key::Text(t) if t == "+" || t == "=" => self.zoom(ZOOM_STEP),
            Key::Text(t) if t == "-" => self.zoom(1.0 / ZOOM_STEP),
            Key::Text(t) if t == "0" => self.fit(),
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
        Role::Node => Some(k.c.layer_02),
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
        if let [.., a, b] = pts.as_slice() {
            let head: Vec<[f32; 2]> = arrow(*a, *b, 6.0 * z.max(0.6)).iter().map(|p| [p.x, p.y]).collect();
            shape = shape.fill(head, colour);
        }
    }
    shape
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
            Swatch::Line | Swatch::Dashed | Swatch::AccentLine => {
                let colour = if *swatch == Swatch::AccentLine { k.c.bg_accent } else { k.c.text_weak };
                let segs = if *swatch == Swatch::Dashed { dashes(pt(2.0, 7.0), pt(40.0, 7.0), 4.0, 3.0) } else { vec![[pt(2.0, 7.0), pt(40.0, 7.0)]] };
                let shape = segs.into_iter().fold(Shape::new(), |s, [a, b]| s.line([a.x, a.y], [b.x, b.y], 1.5, LineCap::Butt, colour));
                canvas(shape).size(42.0, 14.0).a11y_hidden()
            }
            _ => {
                let mut b = row().size(36.0, 12.0).radius(2.0);
                b = match swatch {
                    Swatch::AccentBox => b.fill(k.c.layer_02).border(2.0, k.c.bg_accent),
                    Swatch::DashedBox => b.border(1.0, k.c.border_strong).border_dash(4.0, 3.0),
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
        (None, None) => "Read-only. Tab moves between elements; Return selects. Arrows pan, + and − zoom, 0 fits.".to_owned(),
    };
    let status = if av.wider_than_view() { format!("Wider than the view: arrows or a trackpad pan to the rest. {status}") } else { status };
    col().gap(k.s(6.0)).child(tools).child(text(status).font(k.ty.small).color(k.c.text_weak).wrap().live_region(LiveRegion::Polite))
}

/// The drawing (or its list alternative) and the legend under it.
pub fn main<S: HasArchitectureView>(av: &ArchitectureView, k: &Skin, label: String) -> El {
    col().gap(k.s(8.0)).child(if av.as_list { list::<S>(av, k) } else { drawing::<S>(av, k, label) }).child(legend(av, k))
}
