//! How one block or line of a figure is painted when its role alone does not say it: a series
//! hue, a stroke width, a dash, a tint or a corner (ADR-039).
//!
//! [`crate::architecture::Figure::ink`] maps a block's or wire's id to an [`Ink`]; an item without
//! one is painted by its role as before. A [`Hue`] is a role, not a colour: each renderer's theme
//! maps it, and [`Hue::light`] is the map of the SVG export. Hue is never the only cue: give each
//! series its own dash or mark shape too.
//!
//! Curves need no new kind of line: [`rounded`] and [`smooth`] turn a few points into a polyline
//! fine enough to read as a curve, which every renderer, hit test and bound already handles.

use crate::{Point, pt};

/// What a colour stands for. A theme maps each to a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Hue {
    /// The main text and the main flow.
    #[default]
    Ink,
    /// Secondary text, a cursor, a plain arrow.
    Muted,
    /// A faint rule: grid lines, separators.
    Rule,
    /// Axes, connectors without a series.
    Grey,
    /// The first series.
    Blue,
    /// The second series.
    Orange,
    /// The third series.
    Green,
}

impl Hue {
    /// Every hue.
    pub const ALL: [Hue; 7] = [Hue::Ink, Hue::Muted, Hue::Rule, Hue::Grey, Hue::Blue, Hue::Orange, Hue::Green];

    /// Its colour on white, as `#rrggbb`: what the SVG export and a light theme use.
    pub fn light(self) -> &'static str {
        match self {
            Hue::Ink => "#15273c",
            Hue::Muted => "#485e74",
            Hue::Rule => "#d8e2ed",
            Hue::Grey => "#9da4ad",
            Hue::Blue => "#1266b1",
            Hue::Orange => "#ba500d",
            Hue::Green => "#087b68",
        }
    }
}

/// What is inside an inked block's outline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fill {
    /// Nothing: what is under it shows.
    #[default]
    None,
    /// The ground of the figure: a hollow mark, an opaque box.
    Paper,
    /// This many percent of the hue in the ground: a shaded zone, a light box.
    Tint(u8),
    /// This many percent of the hue over what is under it, which still shows: bands that overlap.
    Wash(u8),
    /// The hue.
    Solid,
}

/// How one block or wire is painted. Start from [`Ink::new`]; a field may be added later.
///
/// A text-only block takes the hue for its words. An icon on an inked block
/// ([`crate::decorate::Decoration`]) is a stencil without a frame: its white parts take the
/// ground's colour and all its other parts the hue. An inked wire ends in an open chevron where
/// its [`crate::architecture::Head`] says arrow, or in a filled one where its fill is
/// [`Fill::Solid`], and its label has no border.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Ink {
    /// The colour of the outline, the line or the words.
    pub hue: Hue,
    /// The inside of a block, or of a wire's arrowhead.
    pub fill: Fill,
    /// The line's width in world points, growing with the zoom; 0 draws no outline.
    pub width: f32,
    /// A dash and a gap in world points; `None` is solid. It wins over the item's `dashed`.
    pub dash: Option<(f32, f32)>,
    /// The corner radius of a box.
    pub radius: f32,
}

impl Ink {
    /// A solid line `width` points wide with nothing inside.
    pub fn new(hue: Hue, width: f32) -> Ink {
        Ink { hue, width, ..Ink::default() }
    }

    /// With this inside.
    pub fn fill(self, fill: Fill) -> Ink {
        Ink { fill, ..self }
    }

    /// Dashed: `on` points drawn, `off` left out.
    pub fn dash(self, on: f32, off: f32) -> Ink {
        Ink { dash: Some((on, off)), ..self }
    }

    /// With corners of this radius.
    pub fn radius(self, radius: f32) -> Ink {
        Ink { radius, ..self }
    }
}

/// `percent` of colour `hue` in colour `ground`, both and the result `#rrggbb`.
pub fn tint(hue: &str, ground: &str, percent: u8) -> String {
    let parts = |c: &str| [1, 3, 5].map(|i| c.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).map_or(0.0, f32::from));
    let (a, b, t) = (parts(hue), parts(ground), f32::from(percent.min(100)) / 100.0);
    let [r, g, b] = [0, 1, 2].map(|i| (b[i] + (a[i] - b[i]) * t).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// An open arrowhead at `tip` for a line arriving from `from`, scaled by `k`: a polyline to stroke
/// 1.5 `k` points wide.
pub fn chevron(from: Point, tip: Point, k: f32) -> [Point; 3] {
    let [_, a, b] = crate::architecture::arrow(from, tip, k * 5.0);
    // `arrow` is 1.4 long and 0.6 to each side of its size; a chevron is 1 by 0.6.
    let back = |p: Point| pt(p.x + (tip.x - (a.x + b.x) / 2.0) * (0.4 / 1.4), p.y + (tip.y - (a.y + b.y) / 2.0) * (0.4 / 1.4));
    [back(a), tip, back(b)]
}

/// A filled arrowhead where a line `width` wide arrives at `tip` from `from`; its point stands a
/// little past the line's end, so that end does not show.
pub fn barb(from: Point, tip: Point, width: f32) -> [Point; 3] {
    let l = len(from, tip).max(1e-3);
    let (ux, uy) = ((tip.x - from.x) / l, (tip.y - from.y) / l);
    let at = |along: f32, across: f32| pt(tip.x + (ux * along - uy * across) * width, tip.y + (uy * along + ux * across) * width);
    [at(0.75, 0.0), at(-5.25, 3.0), at(-5.25, -3.0)]
}

fn len(a: Point, b: Point) -> f32 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// The drawn stretches of a dashed polyline: the dash runs on round its corners, as in SVG.
pub fn dash_runs(points: &[Point], on: f32, off: f32) -> Vec<Vec<Point>> {
    let (on, off) = (on.max(0.5), off.max(0.5));
    let mut out: Vec<Vec<Point>> = Vec::new();
    let (mut drawing, mut left) = (true, on);
    for s in points.windows(2) {
        let (l, mut at) = (len(s[0], s[1]), 0.0);
        if l < 1e-3 {
            continue;
        }
        if drawing && out.is_empty() {
            out.push(vec![s[0]]);
        }
        while at + left < l {
            at += left;
            let p = mix(s[0], s[1], at / l);
            if drawing {
                out.last_mut().expect("started").push(p);
            } else {
                out.push(vec![p]);
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= l - at;
        if drawing {
            out.last_mut().expect("started").push(s[1]);
        }
    }
    out
}

/// `points` with each corner rounded by up to `radius`, as far as its two sides have room.
pub fn rounded(points: &[Point], radius: f32) -> Vec<Point> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut out = vec![points[0]];
    for i in 1..n - 1 {
        let (a, c, b) = (points[i - 1], points[i], points[i + 1]);
        // A side between two corners is shared by both.
        let room = |l: f32, shared: bool| if shared { l / 2.0 } else { l };
        let r = radius.min(room(len(a, c), i > 1)).min(room(len(c, b), i + 2 < n));
        if r < 0.1 {
            out.push(c);
            continue;
        }
        let (p, q) = (mix(c, a, r / len(a, c)), mix(c, b, r / len(c, b)));
        out.extend((0..=8).map(|k| {
            let t = k as f32 / 8.0;
            mix(mix(p, c, t), mix(c, q, t), t)
        }));
    }
    out.push(points[n - 1]);
    out
}

/// A smooth curve through `points`, without a rise or dip they do not have (monotone cubic).
/// Points that do not run one way along x, such as a sweep with a jump, come back as they are.
pub fn smooth(points: &[Point]) -> Vec<Point> {
    let n = points.len();
    let dir = if n > 1 && points[1].x < points[0].x { -1.0 } else { 1.0 };
    if n < 3 || points.windows(2).any(|w| (w[1].x - w[0].x) * dir < 1e-3) {
        return points.to_vec();
    }
    let slope: Vec<f32> = points.windows(2).map(|w| (w[1].y - w[0].y) / (w[1].x - w[0].x)).collect();
    let tangent = |i: usize| {
        if i == 0 {
            slope[0]
        } else if i == n - 1 {
            slope[n - 2]
        } else if slope[i - 1] * slope[i] <= 0.0 {
            0.0
        } else {
            // The harmonic mean keeps the curve between its points.
            2.0 * slope[i - 1] * slope[i] / (slope[i - 1] + slope[i])
        }
    };
    let mut out = vec![points[0]];
    for i in 0..n - 1 {
        let (a, b, h) = (points[i], points[i + 1], points[i + 1].x - points[i].x);
        out.extend((1..=12).map(|k| {
            let t = k as f32 / 12.0;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * a.y + (t3 - 2.0 * t2 + t) * h * tangent(i) + (3.0 * t2 - 2.0 * t3) * b.y + (t3 - t2) * h * tangent(i + 1);
            pt(a.x + h * t, y)
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dash_runs_on_round_a_corner_and_covers_its_share() {
        let corner = [pt(0.0, 0.0), pt(6.0, 0.0), pt(6.0, 10.0)];
        let d = dash_runs(&corner, 4.0, 4.0);
        assert_eq!(d, [vec![pt(0.0, 0.0), pt(4.0, 0.0)], vec![pt(6.0, 2.0), pt(6.0, 6.0)]]);
        assert_eq!(dash_runs(&corner, 8.0, 4.0)[0], [pt(0.0, 0.0), pt(6.0, 0.0), pt(6.0, 2.0)]);
        assert!(dash_runs(&[pt(1.0, 1.0)], 4.0, 4.0).is_empty());
    }

    #[test]
    fn curves_meet_their_points_and_add_no_rise_or_dip() {
        let p = [pt(0.0, 0.0), pt(10.0, 0.0), pt(20.0, 30.0), pt(30.0, 31.0), pt(40.0, 10.0)];
        let s = smooth(&p);
        assert!(p.iter().all(|q| s.iter().any(|x| len(*x, *q) < 1e-3)));
        assert!(s.iter().all(|q| q.y > -1e-3 && q.y < 31.001));
        // A jump straight up is not a curve over x.
        let jump = [pt(0.0, 0.0), pt(5.0, 1.0), pt(5.0, 9.0)];
        assert_eq!(smooth(&jump), jump);
        let r = rounded(&[pt(0.0, 0.0), pt(20.0, 0.0), pt(20.0, 20.0)], 8.0);
        assert!(r.contains(&pt(12.0, 0.0)) && r.contains(&pt(20.0, 8.0)) && !r.contains(&pt(20.0, 0.0)));
    }

    #[test]
    fn tints_and_chevrons() {
        assert_eq!(tint("#1266b1", "#ffffff", 0), "#ffffff");
        assert_eq!(tint("#1266b1", "#ffffff", 100), "#1266b1");
        assert_eq!(tint("#1266b1", "#ffffff", 22), "#cbddee");
        let c = chevron(pt(0.0, 0.0), pt(10.0, 0.0), 1.0);
        assert!((c[0].x - 5.0).abs() < 1e-3 && (c[0].y.abs() - 3.0).abs() < 1e-3 && c[1] == pt(10.0, 0.0), "{c:?}");
        assert_eq!(barb(pt(0.0, 0.0), pt(10.0, 0.0), 2.0), [pt(11.5, 0.0), pt(-0.5, 6.0), pt(-0.5, -6.0)]);
    }
}
