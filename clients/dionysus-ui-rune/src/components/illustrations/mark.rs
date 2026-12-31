//! A mark: a product, a company or a tool as a drawing shows it. The host brings the name and the
//! glyph; without a glyph the name's first letter stands for it.

use super::super::{avatar::initials, glyph};
use crate::render::Skin;
use rune::{Color, El, Icon, TextStyle, el, text};
use std::borrow::Cow;

/// A name with its glyph and colour.
#[derive(Clone, Debug)]
pub struct Mark {
    name: Cow<'static, str>,
    icon: Option<&'static Icon>,
    tint: Option<Color>,
}

impl Mark {
    pub const fn new(name: &'static str) -> Mark {
        Mark { name: Cow::Borrowed(name), icon: None, tint: None }
    }

    /// A name the host learned while it runs.
    pub fn named(name: String) -> Mark {
        Mark { name: Cow::Owned(name), icon: None, tint: None }
    }

    pub const fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Its own colour; the text's unless said.
    pub const fn tint(mut self, tint: Color) -> Self {
        self.tint = Some(tint);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub(in super::super) fn has_glyph(&self) -> bool {
        self.icon.is_some()
    }

    pub(in super::super) fn ink(&self, k: &Skin) -> Color {
        self.tint.unwrap_or(k.c.text_strong)
    }

    /// The glyph or the letter in `ink`, in a square of `size` points. It is not read out.
    pub(in super::super) fn draw(&self, size: f32, ink: Color) -> El {
        match self.icon {
            Some(i) => glyph(i, size, ink),
            None => {
                let first = initials(&self.name).chars().next().map_or_else(|| "?".to_owned(), |c| c.to_string());
                el().size(size, size).center().a11y_hidden().child(text(first).font(TextStyle::new((size * 0.8).round(), 600.0).lh(size)).color(ink))
            }
        }
    }
}

/// A tile a mark lies on: `w` by `h` points round `radius`, raised a little.
pub(super) fn tile(k: &Skin, w: f32, h: f32, radius: f32) -> El {
    let shade = Color::BLACK.alpha(if k.look.appearance == dionysus_theme::Appearance::Dark { 0.35 } else { 0.1 });
    el().size(w, h).center().radius(radius).fill(k.raised).border(1.0, k.divider).shadow(h * 0.05 + 1.0, h * 0.2, shade)
}
