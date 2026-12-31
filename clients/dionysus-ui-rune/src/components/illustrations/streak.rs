//! A streak of light that runs along a line: bright at its head and fading to its tail. It moves by
//! live values, so a frame of it builds no view.

use rune::{Color, El, Live, Path, LineCap, Shape, canvas, el};

/// Each piece ends at the head; the shorter ones lie on the longer, which brightens the head.
const PIECES: [(f32, f32); 5] = [(1.0, 0.16), (0.8, 0.2), (0.6, 0.26), (0.4, 0.36), (0.2, 0.6)];

/// Where the streak is on its line, as shares of the line.
pub(super) struct Streak {
    spans: [Live<[f32; 2]>; PIECES.len()],
    shown: Live<f32>,
}

impl Default for Streak {
    fn default() -> Self {
        Streak { spans: std::array::from_fn(|_| Live::new([0.0, 0.0])), shown: Live::new(0.0) }
    }
}

impl Streak {
    /// From `tail` to `head`, either of which may lie past the line's ends, at `strength`.
    pub fn put(&self, tail: f32, head: f32, strength: f32) {
        for (span, (share, _)) in self.spans.iter().zip(PIECES) {
            span.set([(head - (head - tail) * share).clamp(0.0, 1.0), head.clamp(0.0, 1.0)]);
        }
        self.shown.set(strength);
    }

    pub fn hide(&self) {
        self.shown.set(0.0);
    }

    #[cfg(test)]
    pub fn shows(&self) -> bool {
        self.shown.get() > 0.0
    }

    /// The streak on `line`, `width` points wide, over a box of `size`.
    pub fn draw(&self, key: String, line: &Path, size: [f32; 2], width: f32, ink: Color) -> El {
        let whole = |e: El| e.absolute(0.0, 0.0).size(size[0], size[1]);
        let piece = |i: usize, wide: f32, ink: Color| whole(canvas(Shape::new().stroke_path(line, wide, LineCap::Butt, ink))).live_trim(&self.spans[i]);
        let glow = piece(1, width * 3.0, ink.alpha(0.16));
        let pieces = PIECES.iter().enumerate().map(|(i, (_, a))| piece(i, width, if i + 1 == PIECES.len() { ink.mix(Color::WHITE, 0.45) } else { ink }.alpha(*a)));
        whole(el()).key(key).live_opacity(&self.shown).child(glow).children(pieces)
    }
}
