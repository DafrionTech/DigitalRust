//! What the illustrations share: a stage drawn in the original's own units, the band of soft colours,
//! glows, placeholder cards and lines cut into dashes.

use super::super::avatar::Avatar;
use super::super::Lens;
use crate::render::Skin;
use dionysus_theme::Appearance;
use rune::{Anim, Color, El, LineCap, Path, Shadow, Shape, canvas, el};
use std::f32::consts::{FRAC_PI_2, PI};

/// Which part of a drawing the pointer is over. The host keeps one for each drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Over(pub(super) Option<usize>);

impl Over {
    /// `e` as part `i`: under the pointer it is what [`Over`] names.
    pub(super) fn part<S: 'static>(e: El, i: usize, at: Lens<S, Over>) -> El {
        e.on_hover_change(move |s: &mut S, over, _| {
            let o = at(s);
            if over {
                o.0 = Some(i);
            } else if o.0 == Some(i) {
                o.0 = None;
            }
        })
    }
}

/// `parts` placed in units of a `size` drawing, shown `width` points wide.
pub(super) fn scaled(size: [f32; 2], width: f32, parts: impl IntoIterator<Item = El>) -> El {
    let u = width / size[0];
    el().size(width, size[1] * u).child(el().key("stage").absolute(0.0, 0.0).size(size[0], size[1]).origin(0.0, 0.0).scale(u).scale_motion(Anim::INSTANT).children(parts))
}

/// A drawing that is one picture for a screen reader, cut at its frame.
pub(super) fn picture(key: &str, label: &str, size: [f32; 2], width: f32, parts: impl IntoIterator<Item = El>) -> El {
    let art = scaled(size, width, parts).clip_soft(0.0).a11y_hidden();
    el().key(key.to_owned()).size(width, size[1] * width / size[0]).role("img").label(label.to_owned()).child(art)
}

pub(super) fn dark(k: &Skin) -> bool {
    k.look.appearance == Appearance::Dark
}

/// The band of four colours that runs through the drawings, in the look's own tones: red, amber,
/// a violet between red and the accent, and the accent.
pub(super) fn band(k: &Skin) -> [Color; 4] {
    [k.c.danger.fg, k.c.warning.fg, k.c.danger.fg.mix(k.accent, 0.6), k.accent]
}

/// The [`band`]'s colour at `t`, 0 at its start and 1 at its end.
pub(super) fn band_at(k: &Skin, t: f32) -> Color {
    let (b, x) = (band(k), t.clamp(0.0, 1.0) * 3.0);
    let i = (x as usize).min(2);
    b[i].mix(b[i + 1], x - i as f32)
}

/// The [`band`] as a gradient's stops.
pub(super) fn band_stops(k: &Skin, alpha: f32) -> [(f32, Color); 4] {
    let b = band(k);
    [(0.0, b[0].alpha(alpha)), (0.33, b[1].alpha(alpha)), (0.66, b[2].alpha(alpha)), (1.0, b[3].alpha(alpha))]
}

/// A soft light in the [`band`]'s colours, `rx` by `ry` about its centre.
pub(super) fn glow(k: &Skin, [cx, cy, rx, ry]: [f32; 4], blur: f32, alpha: f32) -> El {
    el().absolute(cx - rx, cy - ry).size(rx * 2.0, ry * 2.0).radius(rx.min(ry)).linear_gradient(FRAC_PI_2, band_stops(k, alpha)).blur(blur)
}

/// The shadow under something `lift` units above the page.
pub(super) fn shade(k: &Skin, lift: f32) -> Shadow {
    Shadow { y: lift, blur: lift * 2.6, color: Color::BLACK.alpha(if dark(k) { 0.36 } else { 0.08 }), ..Shadow::default() }
}

/// What a sheet of paper in a drawing is filled with: a step above the page in every look.
pub(super) fn paper(k: &Skin) -> Color {
    if dark(k) { k.raised.mix(k.c.text_strong, 0.007) } else { k.raised }
}

/// A raised sheet at `[x, y, w, h]` with a hairline edge and a soft shadow.
pub(super) fn sheet(k: &Skin, [x, y, w, h]: [f32; 4], radius: f32) -> El {
    el().absolute(x, y).size(w, h).radius(radius).fill(paper(k)).border(1.0, k.divider).box_shadow(shade(k, 3.0))
}

/// The lower edge of a `w` by `h` sheet in the [`band`]'s colours, fading into its hairline at both
/// ends.
pub(super) fn lit_edge(k: &Skin, w: f32, h: f32, radius: f32) -> El {
    let (y, n) = (h - 0.5, 24);
    let mut line: Vec<_> = arc([radius, y - radius], radius, PI, FRAC_PI_2).collect();
    line.extend((1..n).map(|i| [radius + (w - 2.0 * radius) * i as f32 / n as f32, y]));
    line.extend(arc([w - radius, y - radius], radius, FRAC_PI_2, 0.0));
    let ink = |[x, _]: [f32; 2]| k.divider.mix(band_at(k, x / w), 0.8 * (x.min(w - x) / (w * 0.17)).min(1.0));
    canvas(tinted(&line, 1.0, ink)).key("edge").absolute(0.0, 0.0).size(w, h)
}

/// Somebody in a round bubble 84 units wide about `[x, y]`; `there` adds the green dot.
pub(super) fn person(k: &Skin, who: &Avatar, [x, y]: [f32; 2], there: Option<El>) -> El {
    // A little wider than the hole, which cuts an agent's square and any picture's edge round.
    let face = el().key("face").absolute(5.0, 5.0).size(74.0, 74.0).clip_rounded(37.0).child(who.clone().size(78.0).on(paper(k)).build(k).absolute(-2.0, -2.0));
    sheet(k, [x - 42.0, y - 42.0, 84.0, 84.0], 42.0).box_shadow(shade(k, 9.0)).child(face).children(there)
}

/// The green dot at a [`person`]'s lower right.
pub(super) fn online(k: &Skin) -> El {
    let ring = paper(k).mix(k.c.success.fg, if dark(k) { 0.03 } else { 0.14 });
    el().key("online").absolute(59.0, 57.0).size(24.0, 24.0).radius(12.0).fill(ring).child(el().absolute(7.0, 7.0).size(10.0, 10.0).radius(5.0).fill(k.c.success.fg))
}

/// The polyline of a cubic curve.
pub(super) fn curve(from: [f32; 2], c1: [f32; 2], c2: [f32; 2], to: [f32; 2]) -> Vec<[f32; 2]> {
    const N: usize = 48;
    let at = |t: f32, i: usize| {
        let u = 1.0 - t;
        u * u * u * from[i] + 3.0 * u * u * t * c1[i] + 3.0 * u * t * t * c2[i] + t * t * t * to[i]
    };
    (0..=N).map(|n| n as f32 / N as f32).map(|t| [at(t, 0), at(t, 1)]).collect()
}

/// An arc about `c` from angle `from` to `to`, in radians from the right, clockwise.
pub(super) fn arc(c: [f32; 2], r: f32, from: f32, to: f32) -> impl Iterator<Item = [f32; 2]> {
    let n = ((to - from).abs() * r.max(4.0).sqrt() * 2.0).ceil().max(4.0) as usize;
    (0..=n).map(move |i| from + (to - from) * i as f32 / n as f32).map(move |a| [c[0] + r * a.cos(), c[1] + r * a.sin()])
}

pub(super) fn span(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The line as dashes `on` long with gaps `off` long between them.
pub(super) fn dashes(line: &[[f32; 2]], on: f32, off: f32) -> Vec<Vec<[f32; 2]>> {
    let (mut out, mut piece, mut left, mut drawing) = (Vec::new(), vec![line[0]], on, true);
    for w in line.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        while span(a, b) > left {
            let t = left / span(a, b);
            a = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if drawing {
                piece.push(a);
                out.push(std::mem::take(&mut piece));
            } else {
                piece = vec![a];
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= span(a, b);
        if drawing {
            piece.push(b);
        }
    }
    if drawing && piece.len() > 1 {
        out.push(piece);
    }
    out
}

/// `line` with a colour of its own for each point along it. The pieces have flat ends, which would
/// show as beads where round ones overlap.
pub(super) fn tinted(line: &[[f32; 2]], width: f32, ink: impl Fn([f32; 2]) -> Color) -> Shape {
    line.windows(2).fold(Shape::new(), |s, w| s.line(w[0], w[1], width, LineCap::Butt, ink([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0])))
}

/// What of the closed outline lies below `y`.
pub(super) fn below(outline: &[[f32; 2]], y: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for (i, &b) in outline.iter().enumerate() {
        let a = outline[(i + outline.len() - 1) % outline.len()];
        if (a[1] >= y) != (b[1] >= y) {
            out.push([a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]), y]);
        }
        if b[1] >= y {
            out.push(b);
        }
    }
    out
}

/// The closed outline through `points`.
pub(super) fn polygon(points: impl IntoIterator<Item = [f32; 2]>) -> Path {
    Path::new().polygon(points.into_iter().collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_is_cut_level() {
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(below(&square, 4.0), [[0.0, 4.0], [10.0, 4.0], [10.0, 10.0], [0.0, 10.0]]);
        assert_eq!(below(&square, -1.0), square);
        assert!(below(&square, 11.0).is_empty());
    }

    #[test]
    fn dashes_keep_their_length_across_corners() {
        let d = dashes(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 6.0, 2.0);
        assert_eq!(d.len(), 3);
        assert_eq!(d[1], [[8.0, 0.0], [10.0, 0.0], [10.0, 4.0]]);
        let long: f32 = d[0].windows(2).map(|w| span(w[0], w[1])).sum();
        assert_eq!(long, 6.0);
        assert_eq!(d[2], [[10.0, 6.0], [10.0, 10.0]], "the last is cut at the end");
    }
}
