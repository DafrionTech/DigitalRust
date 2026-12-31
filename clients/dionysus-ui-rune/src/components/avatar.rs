//! Avatar: a person's picture, or their initials on a soft colour of their own; a workspace as a
//! rounded square; an agent as its own pattern of squares, which twinkles while it works; and a
//! dot for whether they are there. [`AvatarGroup`] overlaps several and ends in "+N".

use super::icons::icon;
use super::{figures, glyph, grouped, wash};
use crate::render::Skin;
use rune::{Color, Cycle, El, Icon, Pixels, SurfaceFit, TextStyle, el, row, text};

icon!(NOBODY, "1.2", r#"<path d="M13.3 14c-.2-2.5-2.2-4.5-4.7-4.6H7.4C4.9 9.5 2.9 11.5 2.7 14"/><circle cx="8" cy="4.7" r="2.7"/>"#);

/// Whether someone is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    Away,
    Busy,
}

/// One avatar; a builder that ends in [`Avatar::build`].
#[derive(Clone)]
pub struct Avatar {
    name: String,
    seed: String,
    picture: Option<Pixels>,
    presence: Option<Presence>,
    square: bool,
    agent: bool,
    working: bool,
    size: f32,
    behind: Option<Color>,
}

impl Avatar {
    /// Who it is: the initials, the colour and what a screen reader says come from the name.
    pub fn new(name: impl Into<String>) -> Avatar {
        let name = name.into();
        Avatar { seed: name.trim().to_owned(), name, picture: None, presence: None, square: false, agent: false, working: false, size: 32.0, behind: None }
    }

    /// An agent: a square with a pattern made from its name.
    pub fn agent(name: impl Into<String>) -> Avatar {
        Avatar { agent: true, square: true, ..Avatar::new(name) }
    }

    /// What the colour and the pattern are made from in place of the name: an id, say, so that they
    /// stay when the name changes.
    pub fn seed(mut self, id: impl Into<String>) -> Self {
        self.seed = id.into();
        self
    }

    /// The picture, once the host has it; until then, and when it fails, the initials show.
    pub fn picture(mut self, picture: Option<Pixels>) -> Self {
        self.picture = picture;
        self
    }

    pub fn presence(mut self, presence: Presence) -> Self {
        self.presence = Some(presence);
        self
    }

    /// A rounded square, for workspaces and teams.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// The agent works: its squares twinkle in a wave.
    pub fn working(mut self, on: bool) -> Self {
        self.working = on;
        self
    }

    /// 32 points unless said; affectUI uses 20, 24, 32 and 40.
    pub fn size(mut self, points: f32) -> Self {
        self.size = points;
        self
    }

    /// The colour it stands on, which cuts out the dot; a panel's unless said.
    pub fn on(mut self, ground: Color) -> Self {
        self.behind = Some(ground);
        self
    }

    pub(super) fn name(&self) -> &str {
        self.name.trim()
    }

    fn radius(&self) -> f32 {
        if self.square { self.size / 4.0 } else { self.size / 2.0 }
    }

    pub fn build(self, k: &Skin) -> El {
        let (s, radius, behind) = (self.size, self.radius(), self.behind.unwrap_or(k.surface));
        let who = self.name.trim().to_owned();
        let said = match self.presence {
            _ if who.is_empty() => String::new(),
            Some(Presence::Online) => format!("{who}, online"),
            Some(Presence::Away) => format!("{who}, away"),
            Some(Presence::Busy) => format!("{who}, busy"),
            None => who,
        };
        let face = el().key("face").absolute(0.0, 0.0).size(s, s).radius(radius).center().a11y_hidden();
        let face = match &self.picture {
            Some(p) => face.pixels_fit(p, SurfaceFit::Fill).border(0.5, k.divider),
            None if self.agent => face.fill(k.raised).border(1.0, k.divider).child(self.squares(k)),
            None => {
                let letters = initials(&self.name);
                let face = face.fill(if self.seed.is_empty() { wash(k) } else { hue(k, &self.seed).alpha(0.24) });
                if letters.is_empty() { face.child(glyph(&NOBODY, s * 0.55, k.c.text_weak)) } else { face.child(text(letters).font(letter(s)).color(k.c.text_strong)) }
            }
        };
        let dot = self.presence.map(|p| {
            let d = (s * 0.28).round().max(6.0);
            let out = if self.square { -2.0 } else { 0.0 };
            let ink = match p {
                Presence::Online => k.c.success.fg,
                Presence::Away => k.c.warning.fg,
                Presence::Busy => k.c.danger.fg,
            };
            el().key("presence").pin(None, None, Some(out), Some(out)).size(d, d).radius(d / 2.0).fill(ink).outline(1.5, 0.0, behind)
        });
        let e = el().key(self.seed).size(s, s).child(face).children(dot);
        // With no name it is left to the words beside it.
        if said.is_empty() { e.a11y_hidden() } else { e.role("img").label(said) }
    }

    /// The agent's 3 by 3 pattern. The wave starts at the top left.
    fn squares(&self, k: &Skin) -> El {
        const STOPS: &[(f32, f32)] = &[(0.0, 1.0), (0.5, 0.2), (1.0, 1.0)];
        let (side, gap) = ((self.size / 8.0).round(), (self.size / 16.0 * 2.0).round() / 2.0);
        let mut e = el().key("squares").size(side * 3.0 + gap * 2.0, side * 3.0 + gap * 2.0);
        for (i, on) in pattern(&self.seed).into_iter().enumerate() {
            let (x, y) = ((i % 3) as f32, (i / 3) as f32);
            let square = el().key(format!("s{i}")).absolute(x * (side + gap), y * (side + gap)).size(side, side).radius(side / 4.0).fill(k.accent);
            let late = (x + y) * 0.12 / 1.2;
            e = e.children(match (self.working && k.motion.continuous, on) {
                (true, true) => Some(square.cycle(Cycle { period: 1.2, phase: 1.0 - late, stops: STOPS, still: 1.0, fps: 30.0 })),
                (true, false) => Some(square.opacity(0.16)),
                (false, true) => Some(square),
                (false, false) => None,
            });
        }
        e
    }
}

/// Several avatars, each over the edge of the one before; those past the first few are a number.
pub struct AvatarGroup {
    all: Vec<Avatar>,
    most: usize,
    total: usize,
    size: f32,
    behind: Option<Color>,
}

impl AvatarGroup {
    pub fn new(all: Vec<Avatar>) -> AvatarGroup {
        AvatarGroup { total: all.len(), all, most: 4, size: 32.0, behind: None }
    }

    /// How many show before the number, 4 unless said and at least one.
    pub fn most(mut self, avatars: usize) -> Self {
        self.most = avatars.max(1);
        self
    }

    /// How many there are in all, when the host passes only the first few.
    pub fn total(mut self, avatars: usize) -> Self {
        self.total = avatars.max(self.all.len());
        self
    }

    pub fn size(mut self, points: f32) -> Self {
        self.size = points;
        self
    }

    /// The colour the group stands on, which rings each avatar; a panel's unless said.
    pub fn on(mut self, ground: Color) -> Self {
        self.behind = Some(ground);
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (s, behind) = (self.size, self.behind.unwrap_or(k.surface));
        let shown = self.all.len().min(self.most);
        let more = self.total - shown;
        let square = self.all.get(shown.wrapping_sub(1)).is_some_and(|a| a.square);
        let place = |i: usize, radius: f32, child: El| {
            // An opaque ground under each, so the one before does not show through its tint.
            let e = el().key(format!("a{i}")).radius(radius).fill(behind).outline(2.0, 0.0, behind).child(child);
            // affectUI overlaps a quarter, which cuts two wide initials.
            if i > 0 { e.ml((s * -0.19).round()) } else { e }
        };
        let rest = (more > 0).then(|| {
            let radius = if square { s / 4.0 } else { s / 2.0 };
            let words = if more > 99 { "99+".to_owned() } else { format!("+{more}") };
            let e = row().min_w(s).h(s).px(4.0).center().radius(radius).fill(wash(k)).role("img").label(format!("{} more", grouped(more as u64)));
            place(shown, radius, e.child(text(words).font(figures(letter(s))).color(k.c.text_weak).a11y_hidden()))
        });
        let faces = self.all.into_iter().take(shown).enumerate().map(|(i, a)| {
            let a = a.size(s).on(behind);
            place(i, a.radius(), a.build(k))
        });
        row().role("group").center_y().children(faces).children(rest)
    }
}

fn letter(size: f32) -> TextStyle {
    TextStyle::new((size * 0.36).round().max(8.5), 500.0).lh(16.0)
}

/// One of the look's colours, always the same for the same name or id.
fn hue(k: &Skin, seed: &str) -> Color {
    let all = [k.accent, k.c.success.fg, k.c.warning.fg, k.c.danger.fg, k.stale, k.link, k.c.info.fg];
    let h = seed.chars().fold(7u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
    all[h as usize % all.len()]
}

/// The initials of the first and the last word: "Mara Lindqvist" is ML, "Cher" C, "(Ana) Ruiz" AR,
/// "🦊 Fox team" 🦊. "Jr." and "III" close a name and are no initial.
pub(super) fn initials(name: &str) -> String {
    const CLOSING: [&str; 10] = ["jr", "sr", "ii", "iii", "iv", "vi", "phd", "md", "esq", "dds"];
    let words: Vec<&str> = name.split_whitespace().collect();
    let Some(lead) = words.first().and_then(|w| w.chars().next()) else { return String::new() };
    // A picture sign before the name stands for it; quotes and brackets do not.
    if !lead.is_alphanumeric() && lead as u32 >= 0x2190 {
        return words[0].to_owned().chars().take_while(|c| !c.is_alphanumeric()).collect();
    }
    let last = words.len() - 1;
    let firsts: Vec<String> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| !(*i > 0 && *i == last && CLOSING.contains(&w.trim_end_matches('.').to_lowercase().as_str())))
        .filter_map(|(_, w)| {
            let mut rest = w.chars().skip_while(|c| !c.is_alphanumeric());
            let first = rest.next()?;
            // An accent written as its own character stays on its letter.
            Some(std::iter::once(first).chain(rest.take_while(|c| ('\u{300}'..='\u{36f}').contains(c))).collect())
        })
        .collect();
    match firsts.as_slice() {
        [] => lead.to_string(),
        [one] => one.to_uppercase(),
        [one, .., end] => format!("{one}{end}").to_uppercase(),
    }
}

/// An agent's own pattern, the same left and right, never with fewer than five squares.
fn pattern(seed: &str) -> [bool; 9] {
    let mut h = seed.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
    for i in 0..64 {
        let bits = h >> (i % 26) & 63;
        let mut cells = [false; 9];
        for r in 0..3 {
            let (side, middle) = (bits >> (r * 2) & 1 == 1, bits >> (r * 2 + 1) & 1 == 1);
            (cells[r * 3], cells[r * 3 + 1], cells[r * 3 + 2]) = (side, middle, side);
        }
        if cells.iter().filter(|c| **c).count() >= 5 {
            return cells;
        }
        h = h.wrapping_mul(1_103_515_245).wrapping_add(12345);
    }
    [true, false, true, false, true, false, true, false, true]
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, still, window};
    use super::*;
    use rune::{Cx, col};

    #[test]
    fn initials_come_from_the_first_and_the_last_word() {
        let names = [("Mara Lindqvist", "ML"), ("Cher", "C"), ("(Ana) Maria Ruiz", "AR"), ("🦊 Fox team", "🦊"), ("Christopher Montgomery III", "CM"), ("  ", ""), ("ünal öz", "ÜÖ"), ("\"\"", "\""), ("e\u{301}lodie", "E\u{301}"), ("III", "I")];
        for (name, want) in names {
            assert_eq!(initials(name), want, "{name}");
        }
    }

    #[test]
    fn a_pattern_is_the_agents_own_and_never_thin() {
        for seed in ["", "Scout", "Planner", "a", "7f3c", "日本"] {
            let p = pattern(seed);
            assert_eq!(p, pattern(seed));
            assert!(p.iter().filter(|c| **c).count() >= 5 && (0..3).all(|r| p[r * 3] == p[r * 3 + 2]), "{seed}: {p:?}");
        }
        assert_ne!(pattern("Scout"), pattern("Planner"));
    }

    #[test]
    fn a_group_shows_the_first_few_and_counts_the_rest() {
        let view: fn(&usize, &mut Cx<usize>) -> El = |total, _| {
            let all = ["Mara Lindqvist", "Ana Ruiz", "Cher"].map(|n| Avatar::new(n).presence(Presence::Away)).to_vec();
            col().child(AvatarGroup::new(all).most(2).total(*total).build(&skin()))
        };
        assert_eq!(window(0, view, |_, _, _| false).read(), ["Image Mara Lindqvist, away", "Image Ana Ruiz, away", "Image 1 more"]);
        let w = window(1500, view, |_, _, _| false);
        assert!(w.shows("1,498 more") && w.drawn().contains(&"99+".to_owned()), "{:?}", w.read());
        let empty: fn(&(), &mut Cx<()>) -> El = |_, _| col().child(AvatarGroup::new(Vec::new()).build(&skin()));
        assert!(window((), empty, |_, _, _| false).drawn().is_empty());
    }

    #[test]
    fn a_working_agent_shows_every_square_unless_nothing_may_move() {
        let squares = |view: fn(&(), &mut Cx<()>) -> El| window((), view, |_, _, _| false).rt.elements().iter().filter(|e| e.path.contains("squares/s")).count();
        let own = pattern("Scout").iter().filter(|c| **c).count();
        assert_eq!(squares(|_, _| Avatar::agent("Scout").working(true).build(&skin())), 9);
        assert_eq!(squares(|_, _| Avatar::agent("Scout").build(&skin())), own);
        assert_eq!(squares(|_, _| Avatar::agent("Scout").working(true).build(&still())), own);
    }
}
