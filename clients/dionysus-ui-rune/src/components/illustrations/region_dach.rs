//! Region map: Germany, Austria and Switzerland, or another region, filled in the middle of its
//! neighbours' outlines, which fade towards the edges. A soft band of colour travels along the outer
//! border. A small menu in the corner changes the region; the old map fades as the new one comes.

use super::super::menu::{ActionMenu, MenuState};
use super::super::{Lens, chevron, ease, pressable, ui};
use super::region_maps as maps;
use super::stage::{band_at, dark, paper, picture, polygon, shade, span};
use crate::render::Skin;
use rune::{Area, Color, Cycle, El, FillRule, LineCap, Path, Shape, Transition, Tx, canvas, el, row, text};
use rune_kit::MenuItem;
use std::rc::Rc;

const SIZE: [f32; 2] = [540.0, 440.0];

type Piece = ([[f32; 2]; 2], f32);

/// A map drawn on a field of 540 by 440.
#[derive(Clone, Debug)]
pub struct Region {
    name: String,
    label: String,
    land: Area,
    /// The land's own outlines.
    coast: Vec<Vec<[f32; 2]>>,
    neighbours: Vec<Piece>,
    /// The outer border.
    border: Vec<Piece>,
    /// Where the neighbours fade out from, and how far.
    fade: ([f32; 2], f32),
}

impl Region {
    /// `name` is for the menu, `label` what a screen reader says of the map. The outlines are `x y`
    /// pairs on a field of 540 by 440 with a `;` between two rings; `border` is the ring the band
    /// travels on, and the land's first ring when it is empty.
    pub fn new(name: impl Into<String>, label: impl Into<String>, land: &str, neighbours: &str, border: &str) -> Region {
        let coast = rings(land);
        let around = rings(border).into_iter().next().or_else(|| coast.first().cloned()).unwrap_or_default();
        let closed: Vec<_> = around.iter().chain(around.first()).copied().collect();
        let area = coast.iter().fold(Path::new(), |p, r| p.polygon(r.clone()));
        Region { name: name.into(), label: label.into(), land: Area::new(&area, FillRule::NonZero), border: pieces(&closed), coast, neighbours: rings(neighbours).iter().flat_map(|l| pieces(l)).collect(), fade: ([270.0, 220.0], 240.0) }
    }

    /// Germany, Austria and Switzerland.
    pub fn dach() -> Region {
        let map = Region::new("DACH", "Map of the DACH region: Germany, Austria and Switzerland", maps::DACH_LAND, maps::DACH_NEIGHBOURS, maps::DACH_BORDER);
        Region { fade: ([260.0, 220.0], 220.0), ..map }
    }

    /// The contiguous United States.
    pub fn united_states() -> Region {
        Region::new("United States", "Map of the United States", maps::US_LAND, maps::US_NEIGHBOURS, "")
    }

    pub fn brazil() -> Region {
        Region::new("Brazil", "Map of Brazil", maps::BR_LAND, maps::BR_NEIGHBOURS, "")
    }

    pub fn japan() -> Region {
        Region::new("Japan", "Map of Japan", maps::JP_LAND, maps::JP_NEIGHBOURS, "")
    }
}

/// The rings of `x y` pairs in `data`; what is not a number is left out.
fn rings(data: &str) -> Vec<Vec<[f32; 2]>> {
    let ring = |r: &str| {
        let n: Vec<f32> = r.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        n.as_chunks::<2>().0.to_vec()
    };
    data.split(';').map(ring).filter(|r| r.len() > 1).collect()
}

/// A line in pieces no longer than 9 units, each with how far along it starts, from 0 to 1.
fn pieces(line: &[[f32; 2]]) -> Vec<Piece> {
    let (mut out, mut done) = (Vec::new(), 0.0);
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = (span(a, b) / 9.0).ceil().max(1.0) as usize;
        let at = |j: usize| [0, 1].map(|c| a[c] + (b[c] - a[c]) * j as f32 / n as f32);
        for (from, to) in (0..n).map(|j| (at(j), at(j + 1))).filter(|(from, to)| span(*from, *to) > 0.0) {
            out.push(([from, to], done));
            done += span(from, to);
        }
    }
    out.iter_mut().for_each(|(_, at)| *at /= done);
    out
}

/// The maps, which one shows, and the menu.
#[derive(Clone, Debug)]
pub struct RegionState {
    regions: Vec<Region>,
    shown: usize,
    menu: MenuState,
}

impl RegionState {
    /// The first of `regions` shows. With one there is no menu.
    pub fn new(regions: impl IntoIterator<Item = Region>) -> RegionState {
        RegionState { regions: regions.into_iter().collect(), shown: 0, menu: MenuState::default() }
    }

    pub fn shown(&self) -> usize {
        self.shown
    }

    pub fn show(&mut self, i: usize) {
        self.shown = i.min(self.regions.len().saturating_sub(1));
    }
}

type Change<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// The map and its menu; a builder that ends in [`RegionDach::build`].
pub struct RegionDach<'a, S> {
    key: String,
    state: &'a RegionState,
    at: Lens<S, RegionState>,
    width: f32,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> RegionDach<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a RegionState, at: impl Fn(&mut S) -> &mut RegionState + 'static) -> Self {
        RegionDach { key: key.into(), state, at: Rc::new(at), width: SIZE[0], on_change: None }
    }

    /// 540 points unless said, and 22 for every 27 as high.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// Somebody chose another region.
    pub fn on_change(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The map; its open menu goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let Some(region) = self.state.regions.get(self.state.shown) else { return el().key(self.key) };
        let map = drawing(k, region).key(format!("region{}", self.state.shown));
        let map = if k.motion.overlay > 0.0 {
            let (come, go) = (Transition::scale(0.94).combined(Transition::opacity()), Transition::scale(1.04).combined(Transition::opacity()));
            map.transition(Transition::asymmetric(come, go)).transition_motion(ease(k, 0.52), ease(k, 0.32))
        } else {
            map.transition(Transition::none())
        };
        let art = picture("map", &region.label, SIZE, self.width, [map]);
        let menu = (self.state.regions.len() > 1).then(|| {
            let at = self.at.clone();
            let mut menu = ActionMenu::new(format!("{}-menu", self.key), &self.state.menu, move |s: &mut S| &mut at(s).menu);
            for (i, r) in self.state.regions.iter().enumerate() {
                let (at, told) = (self.at.clone(), self.on_change.clone());
                menu = menu.choice(MenuItem::new(r.name.clone()), i == self.state.shown, move |s: &mut S, tx| {
                    let t = at(s);
                    let other = t.shown != i;
                    t.show(i);
                    // One of the maps shows, so the choice is made: the menu goes.
                    t.menu.close();
                    if let (true, Some(f)) = (other, &told) {
                        f(s, i, tx);
                    }
                });
            }
            let pill = row().key("trigger").h(28.0).pl(12.0).pr(8.0).gap(4.0).center_y().radius(14.0).fill(paper(k)).border(1.0, k.divider).box_shadow(shade(k, 1.0)).press_scale(0.96);
            let pill = pressable(pill, k, format!("Region: {}", region.name)).child(text(region.name.clone()).font(ui(500.0)).color(k.c.text_strong).a11y_hidden()).child(chevron(k, self.state.menu.is_open()));
            el().key("switch").absolute(12.0, 12.0).child(menu.dropdown(pill, k, layer))
        });
        el().key(self.key).size(self.width, SIZE[1] * self.width / SIZE[0]).child(art).children(menu)
    }
}

/// The band's light on one piece of the border as it passes: faint, stronger, whole, and back.
const LIGHT: &[(f32, f32)] = &[(0.0, 0.0), (0.03, 0.32), (0.06, 1.0), (0.14, 1.0), (0.17, 0.6), (0.2, 0.3), (0.215, 0.0), (1.0, 0.0)];

fn drawing(k: &Skin, r: &Region) -> El {
    let full = |shape: Shape, key: &str| canvas(shape).key(key.to_owned()).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]);
    let (centre, reach) = r.fade;
    let quiet = k.c.text_weak;
    // Whole near the middle, slower at first, gone at the fade's edge.
    let ink = |p: [f32; 2]| {
        let d = span(p, centre) / reach;
        quiet.alpha(0.8 * if d < 0.65 { 0.9 - 0.46 * d } else { (0.6 - 1.7 * (d - 0.65)).max(0.0) })
    };
    let around = r.neighbours.iter().fold(Shape::new(), |s, ([a, b], _)| s.line(*a, *b, 0.8, LineCap::Butt, ink([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])));
    let edge = k.divider.mix(quiet, 0.3);
    let land = r.coast.iter().fold(Shape::new().fill_area(&r.land, paper(k)), |s, c| s.stroke_path(&polygon(c.iter().copied()), 0.9, LineCap::Round, edge));
    let under = full(Shape::new().fill_area(&r.land, Color::BLACK.alpha(if dark(k) { 0.5 } else { 0.12 })), "shadow").offset(0.0, 3.0).blur(3.5);

    // Each piece of the border lights up as the band comes by, once in 14 seconds.
    let light = |i: usize, [from, to]: [[f32; 2]; 2], at: f32, width: f32| {
        let hue = band_at(k, (from[0] / SIZE[0] * 0.8 + from[1] / SIZE[1] * 0.3).min(1.0));
        let mut cycle = Cycle { period: 14.0, phase: at, stops: LIGHT, still: 0.0, fps: 30.0 };
        cycle.still = cycle.sample(2.0);
        let e = full(Shape::new().line(from, to, width, LineCap::Round, hue), &format!("piece{i}"));
        if k.motion.continuous { e.cycle(cycle) } else { e.opacity(cycle.still) }
    };
    let group = |key: &str| el().key(key.to_owned()).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]);
    let pieces = |width: f32| r.border.iter().enumerate().filter(move |(i, _)| width < 3.0 || i % 2 == 0).map(move |(i, (piece, at))| light(i, *piece, *at, width));
    // The glow lies under the land, so it only shows outside the border.
    let glow = group("glow").children(pieces(7.0)).blur(4.0).opacity(0.6);
    group("region").child(full(around, "neighbours")).child(under).child(glow).child(full(land, "land")).child(group("band").children(pieces(1.6)))
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        map: RegionState,
        told: Vec<usize>,
    }

    fn open(regions: Vec<Region>, view: fn(&Host, &mut Cx<Host>) -> El) -> Window<Host> {
        window(Host { map: RegionState::new(regions), told: Vec::new() }, view, |_, _, _| false)
    }

    fn draw(s: &Host, k: &Skin) -> El {
        let mut layer = Vec::new();
        let e = RegionDach::new("map", &s.map, |s: &mut Host| &mut s.map).width(400.0).on_change(|s, i, _| s.told.push(i)).build(k, &mut layer);
        rune_kit::root(el().child(e), layer)
    }

    #[test]
    fn every_map_lies_on_its_field_and_its_border_goes_round_once() {
        for r in [Region::dach(), Region::united_states(), Region::brazil(), Region::japan()] {
            assert!(r.coast.iter().flatten().all(|p| (0.0..=540.0).contains(&p[0]) && (0.0..=440.0).contains(&p[1])), "{}", r.name);
            assert!(r.border.windows(2).all(|w| w[0].1 < w[1].1) && r.border[0].1 == 0.0 && r.border.last().unwrap().1 < 1.0, "{}", r.name);
            assert_eq!(r.border[0].0[0], r.border.last().unwrap().0[1], "{} closes", r.name);
        }
        // Munich, Vienna and Zurich are land; the North Sea is not.
        let dach = Region::dach().land;
        assert!([[290.0, 320.0], [425.0, 325.0], [180.0, 360.0]].iter().all(|p| dach.contains(*p)) && !dach.contains([80.0, 40.0]));
    }

    #[test]
    fn the_menu_changes_the_map_by_pointer_and_by_keys() {
        let mut w = open(vec![Region::dach(), Region::brazil(), Region::japan()], |s, _| draw(s, &skin()));
        assert!(w.read().contains(&"Image Map of the DACH region: Germany, Austria and Switzerland".to_owned()), "{:?}", w.read());
        w.press("Region: DACH");
        w.wait(0.3);
        w.press("Brazil");
        w.wait(0.8);
        assert!(w.shows("Image Map of Brazil") && !w.shows("Map of the DACH") && !w.rt.state.map.menu.is_open(), "{:?}", w.read());
        w.tab_to("Region: Brazil");
        w.key(Key::Down);
        w.wait(0.3);
        w.key(Key::End);
        w.key(Key::Enter);
        w.wait(0.8);
        assert_eq!((w.rt.state.map.shown(), w.rt.state.told.clone()), (2, vec![1, 2]));
    }

    #[test]
    fn one_map_has_no_menu_and_none_draws_nothing() {
        let w = open(vec![Region::new("Isle", "Map of an isle", "100 100 200 100 150 200", "", "")], |s, _| draw(s, &still()));
        assert_eq!(w.read(), ["Image Map of an isle"]);
        assert!(open(Vec::new(), |s, _| draw(s, &still())).read().is_empty());
    }
}
