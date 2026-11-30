//! DigitalRust #61 on Rune: GalaxyView, the global graph exploration widget. It draws a
//! [`Frame`] from `dionysus_visualization::galaxy` (links, cluster rims and stars in one
//! `Shape`, under focusable elements for clusters and stars) and leaves state, gestures and keys
//! to the view that owns it, as [`crate::graph_view`] does. Elements come cluster by cluster,
//! inner stars first, so Tab walks a cluster from its hub outward. Keys: `cluster-{key}` and
//! `star-{id}`.

use crate::graph_view::ring;
use crate::render::Skin;
use dionysus_visualization::galaxy::Frame;
use dionysus_visualization::{Graph, Viewport};
use rune::{Color, El, LineCap, LiveRegion, Shape, TextStyle, Tx, canvas, col, row, text};

/// What to draw: `frame` for `graph`, through `view`'s camera.
pub struct GalaxyView<'a> {
    pub graph: &'a Graph,
    pub frame: &'a Frame,
    pub view: Viewport,
    /// The selected graph node.
    pub selected: Option<usize>,
    /// Search matches, graph node indices.
    pub found: &'a [usize],
}

/// What the owning view does when a person acts on an element; plain function pointers.
pub struct Hooks<S> {
    /// A star pressed (graph node index), by pointer, Return or Space.
    pub star: fn(&mut S, usize, &mut Tx),
    /// A cluster's label or collapsed disc pressed (index into `Frame::clusters`).
    pub cluster: fn(&mut S, usize, &mut Tx),
    /// A star took focus: the view reveals it and may tell other widgets.
    pub focus: fn(&mut S, usize),
}

/// One colour per cluster, from the look's own tokens, by the cluster's `hue`. Colour is never
/// alone: every cluster is named on screen and in its stars' names.
pub fn hues(k: &Skin) -> [Color; 6] {
    let p = k.look.palette();
    [p.accent, p.success, p.pending, p.warning, p.focus, p.stale].map(|h| rune::color::hex(h).expect("theme colours are #RRGGBB"))
}

fn disc(cx: f32, cy: f32, r: f32, sides: usize) -> Vec<[f32; 2]> {
    (0..sides).map(|i| i as f32 * std::f32::consts::TAU / sides as f32).map(|a| [cx + r * a.cos(), cy + r * a.sin()]).collect()
}

fn shape(gv: &GalaxyView, k: &Skin, hue: &[Color; 6]) -> Shape {
    let (v, f) = (gv.view, gv.frame);
    let z = v.zoom;
    let mut s = Shape::new();
    for c in &f.clusters {
        let p = v.to_screen(c.centre);
        let colour = hue[c.hue % hue.len()];
        let mut rim = disc(p.x, p.y, c.rim * z, 64);
        if c.collapsed {
            s = s.fill(disc(p.x, p.y, c.rim * z * 0.45, 48), colour.alpha(0.35));
        } else {
            s = s.fill(rim.clone(), colour.alpha(0.06));
        }
        rim.push(rim[0]);
        s = s.stroke(rim, 1.0, colour.alpha(0.45));
    }
    // Links inside a cluster are faint; across clusters fainter still, wider when they stand for many.
    for l in &f.links {
        let (a, b) = (v.to_screen(l.a), v.to_screen(l.b));
        let w = (1.0 + (l.count as f32).ln()).min(4.0);
        s = s.line([a.x, a.y], [b.x, b.y], w, LineCap::Round, k.c.text_weak.alpha(if l.across { 0.18 } else { 0.32 }));
    }
    let sides = if f.stars.len() > 300 { 8 } else { 14 };
    for st in &f.stars {
        let p = v.to_screen(st.at);
        let r = (st.r * z).max(2.0);
        s = s.fill(disc(p.x, p.y, r, sides), hue[f.clusters[st.cluster].hue % hue.len()]);
        // Found: a ring in the text colour; selected: a thicker accent ring. Words say both too.
        if gv.found.contains(&st.node) {
            let mut o = disc(p.x, p.y, r + 3.0, 16);
            o.push(o[0]);
            s = s.stroke(o, 1.5, k.c.text_strong);
        }
        if gv.selected == Some(st.node) {
            let mut o = disc(p.x, p.y, r + 5.0, 20);
            o.push(o[0]);
            s = s.stroke(o, 3.0, k.c.bg_accent);
        }
    }
    s
}

/// The drawing: a focusable group (key `galaxy`, named `label`) with the shape, then each
/// cluster's label and stars, and the zoom badge. The caller adds key, wheel and background drag
/// handlers, then [`ring`].
// shortcut: every star is an element each frame, on screen or not, like graph_view; cull to the
// viewport (keeping Tab order) if 1,000 stars must pan at 60 Hz on slower GPUs.
pub fn drawing<S: 'static>(gv: &GalaxyView, k: &Skin, label: String, hooks: Hooks<S>) -> El {
    let (g, f, v) = (gv.graph, gv.frame, gv.view);
    let hue = hues(k);
    let (w, h) = v.size;
    let mut els = Vec::with_capacity(f.stars.len() + f.clusters.len());
    let (press_star, press_cluster, focus) = (hooks.star, hooks.cluster, hooks.focus);
    let at: std::collections::HashMap<usize, usize> = f.stars.iter().enumerate().map(|(si, s)| (s.node, si)).collect();
    for (ci, c) in f.clusters.iter().enumerate() {
        let p = v.to_screen(c.centre);
        let state = if c.collapsed { "collapsed, press to expand" } else { "press to collapse" };
        let words = format!("{} · {}", c.key, c.members.len());
        let tag = if c.collapsed {
            // The disc itself is the control.
            let d = (c.rim * v.zoom * 0.9).max(28.0);
            col().absolute(p.x - d / 2.0, p.y - d / 2.0).size(d, d).radius(d / 2.0).center().child(text(words).font(k.ty.small).color(k.c.text_strong))
        } else {
            // Inside the rim's top when the disc is big enough, so neighbours' labels never
            // collide (rims never overlap); above it otherwise. Width from the text's length.
            let (r, tw) = (c.rim * v.zoom, words.chars().count() as f32 * 7.0 + 20.0);
            let y = if r > 40.0 { p.y - r + 4.0 } else { p.y - r - 22.0 };
            row().absolute(p.x - tw / 2.0, y).size(tw, 20.0).center().radius(10.0).fill(k.c.bg_base).border(1.0, hue[c.hue % hue.len()]).child(text(words).font(k.ty.small).color(k.c.text_strong))
        };
        let tag = tag
            .key(format!("cluster-{}", c.key))
            .role("button")
            .label(format!("{}, {} stars, {state}", c.key, c.members.len()))
            .focusable(true)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| press_cluster(s, ci, tx))
            .press_on_return();
        els.push(ring(k, tag));
        if c.collapsed {
            continue;
        }
        for &i in &c.members {
            let Some(st) = at.get(&i).map(|&si| &f.stars[si]) else { continue };
            let n = &g.nodes[i];
            let p = v.to_screen(st.at);
            let r = (st.r * v.zoom).max(6.0);
            let on = gv.selected == Some(i);
            let found = gv.found.contains(&i);
            let mut e = row().key(format!("star-{}", n.id)).absolute(p.x - r, p.y - r).size(2.0 * r, 2.0 * r).radius(r);
            if st.named || on || found {
                let weight = if on { 700.0 } else { 500.0 };
                e = e.child(text(n.name.clone()).font(TextStyle::new(11.0, weight)).color(k.c.text_strong).absolute(2.0 * r + 4.0, r - 8.0).size(140.0, 16.0).a11y_hidden());
            }
            let marks = format!("{}{}", if on { ", selected" } else { "" }, if found { ", found" } else { "" });
            let e = e
                .role("button")
                .label(format!("{}, {}{marks}", n.name, c.key))
                .focusable(true)
                .focus_selected(on)
                .on_press_tx(move |s: &mut S, tx: &mut Tx| press_star(s, i, tx))
                .press_on_return()
                .on_focus_change(move |s: &mut S, got: bool, _: &mut Tx| {
                    if got {
                        focus(s, i);
                    }
                });
            els.push(ring(k, e));
        }
    }
    let zoom = row()
        .absolute(8.0, h - 26.0)
        .px(6.0)
        .py(2.0)
        .radius(4.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(text(format!("Zoom {:.0} %", v.zoom * 100.0)).font(k.ty.small).color(k.c.text_weak))
        .live_region(LiveRegion::Polite);
    col()
        .key("galaxy")
        .size(w, h)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .role("group")
        .label(label)
        .focusable(true)
        .child(canvas(shape(gv, k, &hue)).absolute(0.0, 0.0).size(w, h).a11y_hidden())
        .children(els)
        .child(zoom)
}
