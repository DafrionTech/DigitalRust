//! Integration grid: a wall of rounded tiles in three rows, each with a mark, the product's own on a
//! larger tile in the middle. The tiles pale towards the edges, the marks do not; the tile under the
//! pointer comes forward.

use super::mark::{Mark, tile};
use crate::render::Skin;
use rune::{El, el};

/// Between the middles of two tiles, in the drawing's own units.
const STEP: f32 = 160.0;

/// The wall; a builder that ends in [`IntegrationGrid::build`].
pub struct IntegrationGrid<'a> {
    marks: &'a [Mark],
    center: Mark,
    columns: usize,
    width: f32,
    label: String,
}

impl<'a> IntegrationGrid<'a> {
    /// The marks fill the tiles row by row round the middle one, again from the first where there
    /// are too few of them.
    pub fn new(marks: &'a [Mark], center: Mark) -> Self {
        IntegrationGrid { marks, center, columns: 9, width: 560.0, label: String::new() }
    }

    /// Tiles in the middle row: 5, 7 or 9. The rows over and under it have two fewer.
    pub fn columns(mut self, tiles: usize) -> Self {
        self.columns = tiles.clamp(5, 9) | 1;
        self
    }

    /// 560 points unless said.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// What the wall shows, for a screen reader; the names in it unless said.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let units = self.columns as f32 * STEP + 80.0;
        let (u, middle) = (self.width / units, units / 2.0);
        let mut art = el().key("art").size(self.width, 560.0 * u).a11y_hidden();
        let (mut n, mut center) = (0, None);
        for (row, count) in [self.columns - 2, self.columns, self.columns - 2].into_iter().enumerate() {
            for i in 0..count {
                let (dx, dy) = (i as f32 - (count - 1) as f32 / 2.0, row as f32 - 1.0);
                let place = |e: El, side: f32| e.absolute((middle + dx * STEP - side / 2.0) * u, (280.0 + dy * STEP - side / 2.0) * u);
                if dx == 0.0 && dy == 0.0 {
                    center = Some(place(tile(k, 168.0 * u, 168.0 * u, 28.0 * u).key("center").border(1.0, k.c.border_strong), 168.0).child(self.center.draw(72.0 * u, self.center.ink(k))));
                    continue;
                }
                let away = dx.hypot(dy);
                let e = tile(k, 140.0 * u, 140.0 * u, 22.0 * u).key(format!("tile{n}"));
                let e = e.fill(k.raised.alpha((0.8 - 0.12 * away).max(0.25))).border(1.0, k.divider.alpha(k.divider.a * (1.0 - 0.14 * away).max(0.4))).hover_fill(k.raised).hover_border(k.c.border_strong);
                let mark = (!self.marks.is_empty()).then(|| &self.marks[n % self.marks.len()]);
                art = art.child(place(e, 140.0).children(mark.map(|m| m.draw(56.0 * u, m.ink(k)))));
                n += 1;
            }
        }
        let names: Vec<&str> = self.marks.iter().take(n).map(Mark::name).collect();
        let label = if !self.label.is_empty() { self.label } else if names.is_empty() { self.center.name().to_owned() } else { format!("{} works with {}", self.center.name(), names.join(", ")) };
        el().size(self.width, 560.0 * u).role("img").label(label).child(art.children(center))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, col};

    const MARKS: [Mark; 3] = [Mark::new("Northwind"), Mark::new("Halden"), Mark::new("Orrery")];

    #[test]
    fn every_tile_is_filled_and_inside_at_each_size() {
        for (columns, tiles) in [(5, 10), (6, 16), (7, 16), (9, 22), (12, 22)] {
            let view = |columns: &usize, _: &mut Cx<usize>| col().child(IntegrationGrid::new(&MARKS, Mark::new("Acorn")).columns(*columns).width(500.0).build(&skin()));
            let w = window(columns, view, |_, _, _| false);
            let all: Vec<_> = w.rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("tile"))).collect();
            assert_eq!(all.len(), tiles, "{columns}");
            assert!(all.iter().all(|e| e.rect[0] > 0.0 && e.rect[0] + e.rect[2] < 500.0));
            assert_eq!(w.drawn().iter().filter(|t| *t != "A").count(), tiles, "the marks start over");
            assert_eq!(w.read(), ["Image Acorn works with Northwind, Halden, Orrery"]);
        }
    }

    #[test]
    fn the_tile_under_the_pointer_comes_forward_and_no_marks_are_no_trouble() {
        let mut w = window((), |_, _: &mut Cx<()>| col().child(IntegrationGrid::new(&[], Mark::new("Acorn")).width(500.0).build(&skin())), |_, _, _| false);
        let far = |w: &super::super::super::testing::Window<()>| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("tile7")).unwrap();
        let r = far(&w).rect;
        assert_eq!(far(&w).hover, 0.0);
        w.rt.pointer_move(r[0] + 5.0, r[1] + 5.0);
        w.wait(0.5);
        assert!(far(&w).hover > 0.9);
        assert_eq!(w.read(), ["Image Acorn"]);
    }
}
