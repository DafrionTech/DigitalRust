//! Shimmer loader: grey blocks in the place of what loads, with one soft light that crosses all of
//! them together, as if they were cut out of one sheet. [`super::super::Skeleton`] is a block with
//! a light of its own; words with a light passing over them are [`super::super::shimmer`]. Wrap
//! either in [`super::super::loading`] to say what loads.

use crate::render::Skin;
use rune::{Color, Easing, El, LoopSpec, col, el, row};

/// Draws the blocks of a [`ShimmerLoader`] in one shade.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    ink: Color,
    radius: f32,
}

impl Block {
    /// A bar as wide as its place.
    pub fn line(&self, height: f32) -> El {
        el().w_full().h(height).radius(self.radius).fill(self.ink)
    }

    pub fn bar(&self, width: f32, height: f32) -> El {
        el().size(width, height).radius(self.radius).fill(self.ink)
    }

    /// A disc, for an avatar.
    pub fn round(&self, points: f32) -> El {
        self.bar(points, points).radius(points / 2.0)
    }
}

/// Blocks under one light; a builder that ends in [`ShimmerLoader::build`].
pub struct ShimmerLoader<F> {
    key: String,
    draw: F,
    seconds: f64,
}

impl<F: Fn(Block) -> El> ShimmerLoader<F> {
    /// `draw` lays the blocks out. It is called twice, for the blocks and for the light on them.
    pub fn new(key: impl Into<String>, draw: F) -> Self {
        ShimmerLoader { key: key.into(), draw, seconds: 2.2 }
    }

    /// How long one pass takes, 2.2 seconds unless said.
    pub fn seconds(mut self, seconds: f64) -> Self {
        self.seconds = seconds.max(0.1);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let radius = (k.geometry.radius * 0.6).round();
        let blocks = |share: f32| (self.draw)(Block { ink: k.c.text_strong.alpha(share), radius });
        let base = col().key(self.key.clone()).w_full().a11y_hidden().child(blocks(0.1));
        if !k.motion.continuous {
            return base;
        }
        // A window as wide as the loader slides across it, while the lighter copy inside slides back
        // by as much: the copy stays on the blocks and only the light moves.
        let sweep = |from: f32, to: f32| LoopSpec::slide(self.seconds, [from, 0.0], [to, 0.0]).easing(Easing::LINEAR);
        let copy = row().key("copy").w_full().h_full().looping(sweep(1.0, -1.0)).child(blocks(0.13));
        let light = row().key("light").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).clip_fade(180.0, 0.0, 180.0, 0.0).looping(sweep(-1.0, 1.0)).child(copy);
        base.clip_soft(0.0).child(light)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{skin, still, window};
    use super::*;
    use rune::Cx;

    fn blocks(b: Block) -> El {
        col().w_full().gap(8.0).child(b.round(32.0).key("face")).child(b.line(12.0).key("line"))
    }

    /// Where every copy of the block `key` stands.
    fn at(w: &super::super::super::testing::Window<()>, key: &str) -> Vec<[f32; 4]> {
        w.rt.elements().into_iter().filter(|e| e.key.as_deref() == Some(key)).map(|e| e.rect).collect()
    }

    #[test]
    fn the_light_crosses_while_its_copy_stays_on_the_blocks() {
        let mut w = window((), |_, _: &mut Cx<()>| ShimmerLoader::new("l", blocks).build(&skin()), |_, _, _| false);
        let mut lights = Vec::new();
        for _ in 0..4 {
            w.wait(0.4);
            let faces = at(&w, "face");
            assert_eq!(faces.len(), 2);
            assert!((faces[0][0] - faces[1][0]).abs() < 0.5, "{faces:?}");
            lights.push(at(&w, "light")[0][0]);
        }
        assert!(lights.windows(2).all(|p| p[1] > p[0] + 50.0), "{lights:?}");
        assert!(w.read().is_empty(), "blocks say nothing");
    }

    #[test]
    fn with_no_loops_only_the_blocks_are_left() {
        let w = window((), |_, _: &mut Cx<()>| ShimmerLoader::new("l", blocks).build(&still()), |_, _, _| false);
        assert_eq!((at(&w, "face").len(), at(&w, "light").len()), (1, 0));
        assert_eq!(at(&w, "line")[0][2], 520.0);
    }
}
