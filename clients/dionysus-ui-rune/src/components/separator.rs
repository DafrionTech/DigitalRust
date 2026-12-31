//! Separator: a hairline between groups, across a card or upright between tools, with a short word
//! in its middle if need be ("or", "Earlier"). rune-kit's `Divider` is the line alone.
//!
//! The line is decoration and a screen reader hears only the word: Rune passes no separator on that
//! cannot be moved.

use super::{line, small};
use crate::render::Skin;
use rune::{Align, El, el, row, text};

/// The line; a builder that ends in [`Separator::build`].
#[derive(Clone, Debug, Default)]
pub struct Separator {
    label: String,
    upright: bool,
}

impl Separator {
    /// Across the width of its place.
    pub fn new() -> Separator {
        Separator::default()
    }

    /// 16 points tall, for a row of tools.
    pub fn upright() -> Separator {
        Separator { upright: true, ..Separator::default() }
    }

    /// A short word in the middle of a line across.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    pub fn build(self, k: &Skin) -> El {
        if self.upright {
            return el().w(1.0).h(16.0).self_center().fill(k.divider).a11y_hidden();
        }
        if self.label.is_empty() {
            return line(k);
        }
        // The lines keep 12 points each, so a long label wraps between them.
        let side = |key: &str| line(k).key(key.to_owned()).grow(1.0).min_w(12.0);
        let words = text(self.label).key("label").font(small(400.0)).color(k.c.text_weak).wrap().align(Align::Center).shrink();
        row().w_full().gap(10.0).center_y().child(side("before")).child(words).child(side("after"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, col};

    #[test]
    fn only_its_word_is_read_and_an_upright_line_is_as_tall_as_text() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| {
            let k = &skin();
            col().child(Separator::new().build(k)).child(Separator::new().label("or").build(k)).child(row().h(30.0).child(Separator::upright().build(k).key("up")))
        };
        let w = window((), view, |_, _, _| false);
        assert_eq!(w.read(), ["Label or"]);
        let up = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("up")).unwrap().rect;
        assert_eq!([up[2], up[3]], [1.0, 16.0]);
    }

    #[test]
    fn a_long_word_wraps_between_the_lines() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| row().child(row().w(160.0).child(Separator::new().label("Everything that was read before the pump was moved").build(&skin())));
        let w = window((), view, |_, _, _| false);
        let label = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("label")).unwrap().rect;
        assert!(label[2] <= 116.5 && label[3] > 20.0, "{label:?}");
    }
}
