//! Badge: a small status label, the one place a status gets its colour: a soft tint with text to
//! match, a dot or an icon before it, a dot that pulses while something runs, or a round count
//! ("7", "99+"). rune-kit's `Badge` has three fixed looks and no status colours, so this is drawn
//! here.

use super::{Style, figures, glyph, grouped, soft, wash};
use crate::render::Skin;
use rune::{Beat, El, Icon, Sequence, TextStyle, el, row, text};

/// What a badge says by its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
    #[default]
    Neutral,
    /// It runs.
    Info,
    Success,
    /// It needs a person.
    Warning,
    Danger,
    /// A kind and not a status, such as "Beta".
    Kind,
}

#[derive(Clone, Copy)]
enum Mark {
    None,
    Dot,
    Live,
    Icon(&'static Icon),
}

/// The label; a builder that ends in [`Badge::build`].
pub struct Badge {
    words: String,
    tone: BadgeTone,
    mark: Mark,
    count: bool,
    medium: bool,
    style: Style,
}

impl Badge {
    pub fn new(words: impl Into<String>) -> Badge {
        Badge { words: words.into(), tone: BadgeTone::default(), mark: Mark::None, count: false, medium: false, style: Style::default() }
    }

    /// A round count; above `max` it reads `max+`.
    pub fn count(n: u64, max: u64) -> Badge {
        let words = if n > max { format!("{}+", grouped(max)) } else { grouped(n) };
        Badge { count: true, ..Badge::new(words) }
    }

    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    /// A dot in the tone's colour before the words.
    pub fn dot(mut self) -> Self {
        self.mark = Mark::Dot;
        self
    }

    /// The dot pulses: running, live, recording.
    pub fn live(mut self) -> Self {
        self.mark = Mark::Live;
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.mark = Mark::Icon(icon);
        self
    }

    /// 12 point text and 2 points taller.
    pub fn medium(mut self) -> Self {
        self.medium = true;
        self
    }

    /// [`Style::Tray`] rounds the ends off and gives the words more room.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let ink = match self.tone {
            BadgeTone::Neutral => k.c.text_weak,
            BadgeTone::Info => k.c.info.fg,
            BadgeTone::Success => k.c.success.fg,
            BadgeTone::Warning => k.c.warning.fg,
            BadgeTone::Danger => k.c.danger.fg,
            BadgeTone::Kind => k.link,
        };
        let tray = self.style == Style::Tray;
        let more = if self.medium { 1.0 } else { 0.0 };
        let h = if tray { 20.0 } else { 18.0 } + 2.0 * more;
        let pad = if tray { 8.0 } else { 6.0 } + more;
        let lead = if matches!(self.mark, Mark::None) || self.count { pad } else { pad - 2.0 };
        let font = figures(TextStyle::new(11.0 + more, 500.0).lh(16.0));
        let mark = match self.mark {
            _ if self.count => None,
            Mark::None => None,
            Mark::Dot => Some(dot(k, ink, false)),
            Mark::Live => Some(dot(k, ink, true)),
            Mark::Icon(i) => Some(glyph(i, 12.0 + more, ink)),
        };
        let e = row().shrink().min_w(h).h(h).center_y().gap(4.0 + more).fill(if self.tone == BadgeTone::Neutral { wash(k) } else { soft(k, ink) });
        let e = if self.count { e.px(if tray { 6.0 } else { 5.0 }).justify_center() } else { e.pl(lead).pr(pad) };
        let e = e.radius(if tray || self.count { h / 2.0 } else { (k.geometry.radius * 0.5).round() });
        e.children(mark).children((!self.words.is_empty()).then(|| text(self.words).font(font).color(ink).truncate()))
    }
}

/// A 6 point dot; live, a halo grows out of it and fades, every 1.8 seconds.
fn dot(k: &Skin, ink: rune::Color, live: bool) -> El {
    const HALO: &[Beat] = &[Beat::new(0.0).opacity(0.5).scale(1.0), Beat::new(1.26).opacity(0.0).scale(2.6).easing(super::EASE), Beat::new(1.8).opacity(0.0).scale(2.6)];
    let round = || el().size(6.0, 6.0).radius(3.0).fill(ink);
    let halo = (live && k.motion.continuous).then(|| round().key("halo").absolute(0.0, 0.0).sequence(Sequence::new(HALO).repeating()));
    el().key("dot").size(6.0, 6.0).mx(1.0).a11y_hidden().children(halo).child(round().key("core").absolute(0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, still, window};
    use super::*;
    use rune::{Cx, col};

    #[test]
    fn a_count_is_grouped_and_capped() {
        assert_eq!([Badge::count(0, 99), Badge::count(99, 99), Badge::count(100, 99), Badge::count(1284, 9999), Badge::count(20_000, 9999)].map(|b| b.words), ["0", "99", "99+", "1,284", "9,999+"]);
    }

    #[test]
    fn a_long_label_is_cut_and_a_count_is_never_narrower_than_high() {
        let view: fn(&(), &mut Cx<()>) -> El = |_, _| {
            let k = &skin();
            col().items_start().child(row().w(120.0).child(Badge::new("Waiting for the supplier to confirm").tone(BadgeTone::Warning).dot().build(k).key("long"))).child(Badge::count(7, 99).build(k).key("count"))
        };
        let w = window((), view, |_, _, _| false);
        let at = |key: &str| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        assert!(at("long").rect[2] <= 120.0, "{:?}", at("long").rect);
        assert!(w.rt.elements().iter().any(|e| e.text_cut));
        let [_, _, width, height] = at("count").rect;
        assert!(width >= height, "{:?}", at("count").rect);
    }

    #[test]
    fn only_a_live_dot_moves_and_not_when_the_look_saves_energy() {
        let moves = |view: fn(&(), &mut Cx<()>) -> El| {
            let mut w = window((), view, |_, _, _| false);
            w.wait(0.5);
            w.rt.frame(1.0 / 60.0)
        };
        assert!(moves(|_, _| Badge::new("Running").tone(BadgeTone::Info).live().build(&skin())));
        assert!(!moves(|_, _| Badge::new("Done").tone(BadgeTone::Success).dot().build(&skin())));
        assert!(!moves(|_, _| Badge::new("Running").tone(BadgeTone::Info).live().build(&still())));
    }
}
