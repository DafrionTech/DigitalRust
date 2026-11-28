//! DUK §5 design system without a renderer: semantic colour tokens, geometry, density and motion
//! for the themes Dafrion, R3AKT, Enterprise Light and Aurora, and the WCAG contrast arithmetic
//! that checks them. A renderer maps a [`Look`] onto its own token schema (Rune: `render::kit`).
//! A theme is only a look: nothing here names a controller, a view descriptor or an operation.

#![forbid(unsafe_code)]

/// The §5 themes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeId {
    Dafrion,
    R3akt,
    EnterpriseLight,
    Aurora,
}

pub const THEMES: [ThemeId; 4] = [ThemeId::Dafrion, ThemeId::R3akt, ThemeId::EnterpriseLight, ThemeId::Aurora];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// Semantic colours, `#RRGGBB`. Status colours are also used as text on `surface`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub surface: &'static str,
    pub foreground: &'static str,
    /// Secondary text (captions, placeholders), held to the same floor as `foreground`.
    pub muted: &'static str,
    /// The primary action's fill.
    pub accent: &'static str,
    /// Text and icons on `accent`.
    pub on_accent: &'static str,
    /// The edge that identifies a control.
    pub border: &'static str,
    pub focus: &'static str,
    /// Behind selected rows, under `foreground` text.
    pub selection: &'static str,
    pub success: &'static str,
    pub warning: &'static str,
    pub failure: &'static str,
    pub pending: &'static str,
    pub stale: &'static str,
}

/// Radius and line widths, in points. The focus indicator is a ring of `focus_width` drawn
/// `focus_offset` outside the control: a change of shape, not only of colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub radius: f32,
    pub border_width: f32,
    pub focus_width: f32,
    pub focus_offset: f32,
}

/// Contrast floors (WCAG 2.x ratio) a theme promises (§5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floors {
    pub text: f64,
    pub border: f64,
}

impl ThemeId {
    pub fn name(self) -> &'static str {
        match self {
            ThemeId::Dafrion => "Dafrion",
            ThemeId::R3akt => "R3AKT",
            ThemeId::EnterpriseLight => "Enterprise Light",
            ThemeId::Aurora => "Aurora",
        }
    }

    /// `dafrion`, `r3akt`, `enterprise` or `aurora`.
    pub fn parse(s: &str) -> Option<ThemeId> {
        THEMES.into_iter().find(|t| t.slug() == s.to_ascii_lowercase())
    }

    pub fn slug(self) -> &'static str {
        match self {
            ThemeId::Dafrion => "dafrion",
            ThemeId::R3akt => "r3akt",
            ThemeId::EnterpriseLight => "enterprise",
            ThemeId::Aurora => "aurora",
        }
    }

    /// The appearances the theme has. R3AKT is light only (glare washes out dark surfaces
    /// outdoors), Enterprise Light is light by name, Aurora is a dark showcase.
    pub fn appearances(self) -> &'static [Appearance] {
        match self {
            ThemeId::Dafrion => &[Appearance::Dark, Appearance::Light],
            ThemeId::R3akt | ThemeId::EnterpriseLight => &[Appearance::Light],
            ThemeId::Aurora => &[Appearance::Dark],
        }
    }

    pub fn palette(self, a: Appearance) -> Option<Palette> {
        use Appearance::*;
        Some(match (self, a) {
            // §5: #111827 / #A78BFA.
            (ThemeId::Dafrion, Dark) => Palette {
                surface: "#111827",
                foreground: "#F3F4F6",
                muted: "#9CA3AF",
                accent: "#A78BFA",
                on_accent: "#111827",
                border: "#7C8494",
                focus: "#93C5FD",
                selection: "#312E81",
                success: "#34D399",
                warning: "#FBBF24",
                failure: "#F87171",
                pending: "#60A5FA",
                stale: "#FCD34D",
            },
            // The same violet, darkened until white text on it passes.
            (ThemeId::Dafrion, Light) => Palette {
                surface: "#F9FAFB",
                foreground: "#111827",
                muted: "#4B5563",
                accent: "#6D28D9",
                on_accent: "#FFFFFF",
                border: "#6B7280",
                focus: "#1D4ED8",
                selection: "#EDE9FE",
                success: "#047857",
                warning: "#92400E",
                failure: "#B91C1C",
                pending: "#1D4ED8",
                stale: "#78350F",
            },
            // §5: #F5F7F2 / #24591A; brand green #92CB79 only as a tint behind dark text.
            (ThemeId::R3akt, Light) => Palette {
                surface: "#F5F7F2",
                foreground: "#0B1A08",
                muted: "#2E3B2A",
                accent: "#24591A",
                on_accent: "#FFFFFF",
                border: "#4A5A44",
                focus: "#0B3D91",
                selection: "#92CB79",
                success: "#14532D",
                warning: "#713F12",
                failure: "#8B1111",
                pending: "#123C8C",
                stale: "#6B3A00",
            },
            // §5: #F0F3F8 / #355CC9.
            (ThemeId::EnterpriseLight, Light) => Palette {
                surface: "#F0F3F8",
                foreground: "#1A2233",
                muted: "#4A5468",
                accent: "#355CC9",
                on_accent: "#FFFFFF",
                border: "#6A7385",
                focus: "#1E40AF",
                selection: "#DCE4F7",
                success: "#166534",
                warning: "#9A3412",
                failure: "#B91C1C",
                pending: "#1E40AF",
                stale: "#854D0E",
            },
            // §5: #0A1523 / #4ED9E3.
            (ThemeId::Aurora, Dark) => Palette {
                surface: "#0A1523",
                foreground: "#E6F1F8",
                muted: "#9FB3C8",
                accent: "#4ED9E3",
                on_accent: "#0A1523",
                border: "#62809E",
                focus: "#F0ABFC",
                selection: "#123A4F",
                success: "#4ADE80",
                warning: "#FACC15",
                failure: "#FB7185",
                pending: "#7DD3FC",
                stale: "#FDE68A",
            },
            _ => return None,
        })
    }

    pub fn geometry(self) -> Geometry {
        let (radius, border_width) = match self {
            ThemeId::R3akt => (4.0, 2.0),
            ThemeId::EnterpriseLight => (6.0, 1.0),
            ThemeId::Dafrion | ThemeId::Aurora => (8.0, 1.0),
        };
        Geometry { radius, border_width, focus_width: 2.0, focus_offset: 2.0 }
    }

    pub fn floors(self) -> Floors {
        match self {
            ThemeId::R3akt => Floors { text: 7.0, border: 4.5 },
            _ => Floors { text: 4.5, border: 3.0 },
        }
    }
}

/// Spacing density: dense halves the gaps and paddings (no control gets smaller than its hit area).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Density {
    #[default]
    Regular,
    Dense,
}

impl Density {
    pub fn space(self, points: f32) -> f32 {
        match self {
            Density::Regular => points,
            Density::Dense => (points * 0.5).round(),
        }
    }
}

/// The person's motion preferences. Both are mandatory for visual certification (§5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MotionPrefs {
    /// Removes travel and continuous animation; keeps only short fades.
    pub reduced: bool,
    /// Removes every animation and every frame drawn only to animate.
    pub energy_saving: bool,
}

/// Transition lengths in seconds (0 = the change lands in the frame it happens) and whether
/// anything may animate continuously (a spinner). There is no delay token: information is never
/// held back for an animation, and no animation stands for a success the server has not confirmed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub control: f32,
    pub overlay: f32,
    pub continuous: bool,
}

impl Motion {
    pub const STANDARD: Motion = Motion { control: 0.25, overlay: 0.25, continuous: true };

    pub fn under(prefs: MotionPrefs) -> Motion {
        if prefs.energy_saving {
            Motion { control: 0.0, overlay: 0.0, continuous: false }
        } else if prefs.reduced {
            Motion { control: 0.1, overlay: 0.1, continuous: false }
        } else {
            Motion::STANDARD
        }
    }
}

/// Everything a renderer needs to paint: theme, appearance, density and motion preferences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub theme: ThemeId,
    pub appearance: Appearance,
    pub density: Density,
    pub motion: MotionPrefs,
}

impl Default for Look {
    fn default() -> Self {
        Look::new(ThemeId::Dafrion, Appearance::Dark)
    }
}

impl Look {
    /// `appearance` if the theme has it, else the theme's own.
    pub fn new(theme: ThemeId, appearance: Appearance) -> Look {
        let appearance = if theme.appearances().contains(&appearance) { appearance } else { theme.appearances()[0] };
        Look { theme, appearance, density: Density::Regular, motion: MotionPrefs::default() }
    }

    pub fn palette(&self) -> Palette {
        self.theme.palette(self.appearance).expect("Look::new keeps the appearance to the theme's own")
    }

    pub fn motion(&self) -> Motion {
        Motion::under(self.motion)
    }

    /// Every theme and appearance in order, for galleries and screenshot sets.
    pub fn all() -> impl Iterator<Item = Look> {
        THEMES.into_iter().flat_map(|t| t.appearances().iter().map(move |&a| Look::new(t, a)))
    }

    /// The next theme and appearance in [`Look::all`], keeping density and motion.
    pub fn next(self) -> Look {
        let all: Vec<Look> = Look::all().collect();
        let i = all.iter().position(|l| (l.theme, l.appearance) == (self.theme, self.appearance)).unwrap_or(0);
        Look { density: self.density, motion: self.motion, ..all[(i + 1) % all.len()] }
    }

    pub fn name(&self) -> String {
        let a = match self.appearance {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        };
        format!("{} ({a})", self.theme.name())
    }
}

/// `#RRGGBB` as 0–255 channels.
pub fn rgb(hex: &str) -> [u8; 3] {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6).unwrap_or_else(|| panic!("not #RRGGBB: {hex}"));
    std::array::from_fn(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or_else(|_| panic!("not hex: {hex}")))
}

/// WCAG 2.x relative luminance.
pub fn luminance(hex: &str) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let [r, g, b] = rgb(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// WCAG 2.x contrast ratio, 1 to 21.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_matches_known_values() {
        assert!((contrast("#000000", "#FFFFFF") - 21.0).abs() < 1e-9);
        assert!((contrast("#777777", "#FFFFFF") - 4.48).abs() < 0.01, "WCAG's classic #777 on white");
        assert_eq!(contrast("#123456", "#123456"), 1.0);
    }

    /// The §5 contrast targets, per theme and appearance. `--nocapture` prints the table that
    /// EVIDENCE.md quotes.
    #[test]
    fn every_theme_meets_its_contrast_floors() {
        let mut failed = Vec::new();
        println!("| Look | text | muted text | on accent | accent vs surface | border | focus | statuses (min) | text on selection |");
        for look in Look::all() {
            let (p, f) = (look.palette(), look.theme.floors());
            let statuses = [p.success, p.warning, p.failure, p.pending, p.stale].map(|s| contrast(s, p.surface));
            let min_status = statuses.iter().copied().fold(f64::MAX, f64::min);
            let checks = [
                ("text", contrast(p.foreground, p.surface), f.text),
                ("muted text", contrast(p.muted, p.surface), f.text),
                ("on accent", contrast(p.on_accent, p.accent), f.text),
                ("accent vs surface", contrast(p.accent, p.surface), 3.0),
                ("border", contrast(p.border, p.surface), f.border),
                ("focus", contrast(p.focus, p.surface), 3.0),
                ("statuses", min_status, f.text),
                ("text on selection", contrast(p.foreground, p.selection), f.text),
            ];
            println!("| {} | {} |", look.name(), checks.iter().map(|(_, r, min)| format!("{r:.1} (≥{min})")).collect::<Vec<_>>().join(" | "));
            failed.extend(checks.iter().filter(|(_, r, min)| r < min).map(|(n, r, min)| format!("{}: {n} {r:.2} < {min}", look.name())));
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn focus_is_shape_not_only_colour() {
        for t in THEMES {
            let g = t.geometry();
            assert!(g.focus_width >= 2.0 && g.focus_offset > 0.0, "{}: a 2 pt ring outside the control", t.name());
        }
    }

    #[test]
    fn r3akt_is_light_with_2pt_borders_and_its_tint_only_behind_text() {
        assert_eq!(ThemeId::R3akt.appearances(), &[Appearance::Light]);
        assert_eq!(ThemeId::R3akt.geometry().border_width, 2.0);
        let p = ThemeId::R3akt.palette(Appearance::Light).unwrap();
        assert!(contrast("#92CB79", p.surface) < 3.0, "the tint is not a boundary colour");
        assert_eq!(p.selection, "#92CB79");
        for (role, c) in [("text", p.foreground), ("accent", p.accent), ("border", p.border), ("focus", p.focus)] {
            assert_ne!(c, "#92CB79", "the tint is never {role}");
        }
    }

    #[test]
    fn reduced_motion_and_energy_saving_shorten_or_remove_animation() {
        let std = Motion::STANDARD;
        let reduced = Motion::under(MotionPrefs { reduced: true, energy_saving: false });
        let saving = Motion::under(MotionPrefs { reduced: false, energy_saving: true });
        assert!(reduced.control < std.control && reduced.overlay < std.overlay && !reduced.continuous);
        assert_eq!(saving, Motion { control: 0.0, overlay: 0.0, continuous: false });
        assert_eq!(Motion::under(MotionPrefs { reduced: true, energy_saving: true }), saving);
    }

    #[test]
    fn looks_cycle_through_every_theme_and_keep_preferences() {
        let start = Look { density: Density::Dense, motion: MotionPrefs { reduced: true, energy_saving: false }, ..Look::default() };
        let mut l = start;
        let mut seen = Vec::new();
        for _ in 0..Look::all().count() {
            seen.push(l.name());
            l = l.next();
            assert_eq!((l.density, l.motion), (start.density, start.motion));
        }
        assert_eq!(l, start);
        assert_eq!(seen.len(), 5);
        assert_eq!(Look::new(ThemeId::R3akt, Appearance::Dark).appearance, Appearance::Light);
        assert_eq!(ThemeId::parse("Enterprise"), Some(ThemeId::EnterpriseLight));
    }
}
