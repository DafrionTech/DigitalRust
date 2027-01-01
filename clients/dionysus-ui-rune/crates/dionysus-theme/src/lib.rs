//! DUK §5 design system without a renderer: semantic colour tokens, geometry, density and motion
//! for the themes Dafrion, R3AKT, Enterprise Light, Aurora and Yara, and the WCAG contrast arithmetic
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
    Yara,
}

pub const THEMES: [ThemeId; 5] = [ThemeId::Dafrion, ThemeId::R3akt, ThemeId::EnterpriseLight, ThemeId::Aurora, ThemeId::Yara];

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
    /// The window behind every panel. `surface` is the panels' (cards') fill on it.
    pub ground: &'static str,
    /// The shell's bars: header, sidebar and status bar.
    pub chrome: &'static str,
    /// One level above `surface`: fields, secondary buttons, panel headers.
    pub raised: &'static str,
    /// Edges that separate and do not identify a control (cards, panels, rules). Decorative, so
    /// held to no contrast floor; a control's edge is `border`.
    pub divider: &'static str,
    /// Links and ghost actions.
    pub link: &'static str,
}

/// What a study's cards are painted in, `#RRGGBB`: text, rules and three series on `paper`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks {
    pub paper: &'static str,
    pub ink: &'static str,
    pub muted: &'static str,
    /// Grid lines and separators; held to no contrast floor, like [`Palette::divider`].
    pub rule: &'static str,
    /// Axes and plain connectors, which the labels beside them repeat.
    pub grey: &'static str,
    pub blue: &'static str,
    pub orange: &'static str,
    pub green: &'static str,
}

/// Radii and line widths, in points. The focus indicator is a ring of `focus_width` drawn
/// `focus_offset` outside the control: a change of shape, not only of colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Buttons and other controls.
    pub radius: f32,
    /// Text fields, selects and read-only value boxes.
    pub field_radius: f32,
    /// Cards and panels.
    pub card_radius: f32,
    /// Dialogs and popovers.
    pub dialog_radius: f32,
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
            ThemeId::Yara => "Yara",
        }
    }

    /// `dafrion`, `r3akt`, `enterprise`, `aurora` or `yara`.
    pub fn parse(s: &str) -> Option<ThemeId> {
        THEMES.into_iter().find(|t| t.slug() == s.to_ascii_lowercase())
    }

    pub fn slug(self) -> &'static str {
        match self {
            ThemeId::Dafrion => "dafrion",
            ThemeId::R3akt => "r3akt",
            ThemeId::EnterpriseLight => "enterprise",
            ThemeId::Aurora => "aurora",
            ThemeId::Yara => "yara",
        }
    }

    /// The appearances the theme has. R3AKT is light only (glare washes out dark surfaces
    /// outdoors), Enterprise Light is light by name, Aurora is a dark showcase, Yara is dark like
    /// REM's Night ops.
    pub fn appearances(self) -> &'static [Appearance] {
        match self {
            ThemeId::Dafrion => &[Appearance::Dark, Appearance::Light],
            ThemeId::R3akt | ThemeId::EnterpriseLight => &[Appearance::Light],
            ThemeId::Aurora | ThemeId::Yara => &[Appearance::Dark],
        }
    }

    pub fn palette(self, a: Appearance) -> Option<Palette> {
        use Appearance::*;
        Some(match (self, a) {
            // Dafrion desktop's product theme (index.css, .dafrion-host-shell): ground --background
            // #071019, panels --card #0D1D2B, fields --muted #162738, accent --primary/--ring #67E8F9.
            // Two deviate: the control border #284158 is 1.4:1 on a field and 1.6:1 on a card,
            // under the 3:1 floor for a control's edge, so `border` is it mixed 31 % toward the
            // foreground (as desktop's --foreground-NN mixes are), and #284158 is the `divider`;
            // the selection is the portaled menus' highlighted row #1C3850. The bars are the pet's
            // --background #0B1C2B, desktop's translucent chrome over its field. Statuses are the
            // atmosphere's dots (emerald, amber, red 400); desktop defines no pending or stale.
            (ThemeId::Dafrion, Dark) => Palette {
                surface: "#0D1D2B",
                foreground: "#F1F5F9",
                muted: "#94A8BD",
                accent: "#67E8F9",
                on_accent: "#071019",
                border: "#66798A",
                focus: "#67E8F9",
                selection: "#1C3850",
                success: "#34D399",
                warning: "#FBBF24",
                failure: "#F87171",
                pending: "#60A5FA",
                stale: "#FDBA74",
                ground: "#071019",
                chrome: "#0B1C2B",
                raised: "#162738",
                divider: "#284158",
                link: "#67E8F9",
            },
            // Desktop's Dafrion is dark only: the same cyan, darkened until white text on it passes.
            (ThemeId::Dafrion, Light) => Palette {
                surface: "#F9FAFB",
                foreground: "#111827",
                muted: "#4B5563",
                accent: "#0E7490",
                on_accent: "#FFFFFF",
                border: "#6B7280",
                focus: "#0E7490",
                selection: "#CFFAFE",
                success: "#047857",
                warning: "#92400E",
                failure: "#B91C1C",
                pending: "#1D4ED8",
                stale: "#78350F",
                // Not drawn: Dark's levels, light.
                ground: "#F3F4F6",
                chrome: "#FFFFFF",
                raised: "#FFFFFF",
                divider: "#E5E7EB",
                link: "#0E7490",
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
                // ThemeSwitch: white bars and fields, #75867C rules.
                ground: "#F5F7F2",
                chrome: "#FFFFFF",
                raised: "#FFFFFF",
                divider: "#75867C",
                link: "#1F5C14",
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
                // ThemeSwitch: white bars and fields, #D5DBE5 rules.
                ground: "#F0F3F8",
                chrome: "#FFFFFF",
                raised: "#FFFFFF",
                divider: "#D5DBE5",
                link: "#2B4FB0",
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
                // ThemeSwitch: bar #081120, fields #0F1E31, rules #1D3550.
                ground: "#0A1523",
                chrome: "#081120",
                raised: "#0F1E31",
                divider: "#1D3550",
                link: "#7FE7EE",
            },
            // §5: #06142F / #64BEFF, REM's Night ops tokens (yara.css). Solid where REM is
            // translucent: the field border #4F78B5, the focus ring rgb(116 218 255), and the
            // selected row rgb(100 190 255 / 14%) over the ground. The primary action's
            // #00A8FF → #14F0FF gradient is one colour here, the accent, with REM's ink #032748.
            (ThemeId::Yara, Dark) => Palette {
                surface: "#06142F",
                foreground: "#DEF1FF",
                muted: "#9CB3D6",
                accent: "#64BEFF",
                on_accent: "#032748",
                border: "#4F78B5",
                focus: "#74DAFF",
                selection: "#132C4C",
                success: "#2FFF73",
                warning: "#FFD36E",
                failure: "#FF6475",
                pending: "#6AC1FF",
                stale: "#FFCF7B",
                // yara.css, solid: .shell-top rgb(5 21 43), .panel's edge rgb(74 120 193 / 33%)
                // over the ground, the buttons' ink #8FDBFF. Its fields, rgb(8 22 50 / 82%), are
                // the ground itself once painted over it.
                ground: "#06142F",
                chrome: "#05152B",
                raised: "#06142F",
                divider: "#1E3560",
                link: "#8FDBFF",
            },
            _ => return None,
        })
    }

    /// The boards' radii (Main and ThemeSwitch: Dafrion r6 field, r10 card, r14 dialog; the other
    /// themes' field `r` and frame), and border widths.
    pub fn geometry(self) -> Geometry {
        let (radius, field_radius, card_radius, dialog_radius, border_width) = match self {
            ThemeId::R3akt => (4.0, 4.0, 6.0, 6.0, 2.0),
            ThemeId::EnterpriseLight => (6.0, 6.0, 10.0, 10.0, 1.0),
            // REM: fields 10, cards and menus 14 (its panels' 16 and buttons' 12 are not drawn here).
            ThemeId::Yara => (10.0, 10.0, 14.0, 14.0, 1.0),
            // Aurora's capsule buttons (btnR 999 on ThemeSwitch) are not drawn: rune-kit's selects
            // and menus share the control radius.
            ThemeId::Aurora => (8.0, 10.0, 16.0, 16.0, 1.0),
            ThemeId::Dafrion => (8.0, 6.0, 10.0, 14.0, 1.0),
        };
        Geometry { radius, field_radius, card_radius, dialog_radius, border_width, focus_width: 2.0, focus_offset: 2.0 }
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

impl Density {
    /// A table or list row's height: 40 points, 32 dense. Touch targets stay [`TOUCH_TARGET`].
    pub fn row_height(self) -> f32 {
        match self {
            Density::Regular => 40.0,
            Density::Dense => 32.0,
        }
    }
}

/// The smallest hit area on a touch screen, whatever the density.
pub const TOUCH_TARGET: f32 = 44.0;

/// The spacing scale, in points: every gap and padding is one of these (before density).
pub const SPACING: [f32; 7] = [4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0];

/// One step of the type scale: size and weight in points, letter spacing in em, and whether the
/// text is set in capitals (labels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStep {
    pub size: f32,
    pub weight: f32,
    pub tracking_em: f32,
    pub uppercase: bool,
}

impl TypeStep {
    const fn new(size: f32, weight: f32) -> TypeStep {
        TypeStep { size, weight, tracking_em: 0.0, uppercase: false }
    }

    /// Letter spacing in points at this size.
    pub fn tracking(self) -> f32 {
        self.size * self.tracking_em
    }
}

/// The type scale every theme shares (Main board): Inter for the interface, JetBrains Mono for
/// code and identifiers. A theme changes colours and shapes, never the type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale {
    pub display: TypeStep,
    pub h1: TypeStep,
    pub h2: TypeStep,
    pub body: TypeStep,
    /// Captions and helper text under a control.
    pub caption: TypeStep,
    /// A field's or property's name above its value.
    pub label: TypeStep,
    /// Section and property labels: small capitals with open spacing.
    pub overline: TypeStep,
    pub code: TypeStep,
}

pub const TYPE: TypeScale = TypeScale {
    display: TypeStep { tracking_em: -0.02, ..TypeStep::new(32.0, 700.0) },
    h1: TypeStep::new(24.0, 600.0),
    h2: TypeStep::new(18.0, 600.0),
    body: TypeStep::new(14.0, 400.0),
    caption: TypeStep::new(12.0, 400.0),
    label: TypeStep::new(13.0, 500.0),
    overline: TypeStep { tracking_em: 0.08, uppercase: true, ..TypeStep::new(11.0, 600.0) },
    code: TypeStep::new(13.0, 400.0),
};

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

    /// The colours of a study's cards (#237). Enterprise Light has the design's own; every other
    /// theme keeps its text and rule colours, and a dark one lightens the series.
    pub fn inks(&self) -> Inks {
        let p = self.palette();
        let light = Inks { paper: p.raised, ink: p.foreground, muted: p.muted, rule: p.divider, grey: "#9DA4AD", blue: "#1266B1", orange: "#BA500D", green: "#087B68" };
        match (self.theme, self.appearance) {
            (ThemeId::EnterpriseLight, _) => Inks { ink: "#15273C", muted: "#485E74", rule: "#D8E2ED", ..light },
            (_, Appearance::Dark) => Inks { paper: p.surface, grey: "#8A939D", blue: "#6CB2F0", orange: "#F0935A", green: "#4CC4A8", ..light },
            _ => light,
        }
    }

    pub fn palette(&self) -> Palette {
        self.theme.palette(self.appearance).expect("Look::new keeps the appearance to the theme's own")
    }

    pub fn motion(&self) -> Motion {
        Motion::under(self.motion)
    }

    /// `#RRGGBB` of a map's ground where it has nothing to show (ADR-037 decision 10): the ground,
    /// darkened, and never the colour of water.
    pub fn no_map(&self) -> String {
        let p = self.palette();
        match self.appearance {
            Appearance::Dark => mix(p.ground, "#000000", 0.25),
            Appearance::Light => mix(p.ground, p.foreground, 0.17),
        }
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

    /// How surfaces are lit: Dafrion takes desktop's depth (dark: an accent glow; light: soft
    /// shadows, as a glow on white reads as dirt); the other themes stay flat.
    pub fn depth(&self) -> Depth {
        match (self.theme, self.appearance) {
            (ThemeId::Dafrion, Appearance::Dark) => Depth::Glow,
            (ThemeId::Dafrion, Appearance::Light) => Depth::Shadow,
            _ => Depth::Flat,
        }
    }
}

/// How cards, diagram nodes and canvases are lit (ADR-020). Colours come from the palette: the
/// treatment adds none of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// Fills and edges only.
    Flat,
    /// A top-lit fill, soft drop shadows and a dot field; hover lifts a card; an active tab or
    /// row is written in the accent on the selection.
    Shadow,
    /// [`Depth::Shadow`], with the accent as a halo on a hovered or selected card.
    Glow,
}

/// `#RRGGBB` as 0–255 channels.
pub fn rgb(hex: &str) -> [u8; 3] {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6).unwrap_or_else(|| panic!("not #RRGGBB: {hex}"));
    std::array::from_fn(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or_else(|_| panic!("not hex: {hex}")))
}

/// `#RRGGBB` as linear light, 0 to 1.
fn linear(hex: &str) -> [f64; 3] {
    rgb(hex).map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

/// `t` of the way from `a` to `b` in Oklab: a mix in linear light turns dark colours grey.
fn mix(a: &str, b: &str, t: f64) -> String {
    let oklab = |hex| {
        let [r, g, b] = linear(hex);
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        [0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s]
    };
    let (from, to) = (oklab(a), oklab(b));
    let [light, a, b] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
    let l = (light + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (light - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (light - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let encoded = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s].map(|c: f64| {
        let c = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (c.clamp(0.0, 1.0) * 255.0).round() as u8
    });
    let [r, g, b] = encoded;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// WCAG 2.x relative luminance.
pub fn luminance(hex: &str) -> f64 {
    let [r, g, b] = linear(hex);
    0.2126 * r + 0.7152 * g + 0.0722 * b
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
    /// ADR-037's table, within 2 of 255 on every channel.
    #[test]
    fn where_there_is_no_map_dafrion_has_the_colours_of_the_adr() {
        for (appearance, wanted) in [(Appearance::Dark, "#03070D"), (Appearance::Light, "#C7CACF")] {
            let got = Look::new(ThemeId::Dafrion, appearance).no_map();
            assert!(rgb(wanted).iter().zip(rgb(&got)).all(|(w, g)| w.abs_diff(g) <= 2), "{appearance:?}: wanted {wanted}, got {got}");
        }
        assert_eq!(mix("#24591A", "#FFFFFF", 0.0), "#24591A");
        assert_eq!(mix("#24591A", "#F0F3F8", 1.0), "#F0F3F8");
    }

    #[test]
    fn card_inks_stand_out_from_their_paper() {
        for theme in THEMES {
            for a in theme.appearances() {
                let c = Look::new(theme, *a).inks();
                for (name, colour) in [("ink", c.ink), ("muted", c.muted), ("blue", c.blue), ("orange", c.orange), ("green", c.green)] {
                    let got = contrast(colour, c.paper);
                    assert!(got >= 4.5, "{theme:?} {a:?} {name}: {got:.2}");
                }
            }
        }
    }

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

    /// The Dafrion theme is Dafrion desktop's product theme, but for the control border, which the
    /// palette's comment explains.
    #[test]
    fn dafrion_is_the_designs_tokens() {
        let p = ThemeId::Dafrion.palette(Appearance::Dark).unwrap();
        let tokens = [
            (p.ground, "#071019"),
            (p.surface, "#0D1D2B"),
            (p.raised, "#162738"),
            (p.foreground, "#F1F5F9"),
            (p.muted, "#94A8BD"),
            (p.accent, "#67E8F9"),
            (p.on_accent, "#071019"),
            (p.divider, "#284158"),
            (p.selection, "#1C3850"),
            (p.success, "#34D399"),
            (p.warning, "#FBBF24"),
            (p.failure, "#F87171"),
            (p.pending, "#60A5FA"),
            (p.stale, "#FDBA74"),
            (p.focus, p.accent),
        ];
        for (ours, design) in tokens {
            assert_eq!(ours, design);
        }
        assert_ne!(p.pending, p.accent, "pending is not mistaken for the accent");
        assert!(contrast("#284158", p.raised) < 3.0 && contrast(p.border, p.raised) >= 3.0, "desktop's control border is below the floor; ours is not");
        let g = ThemeId::Dafrion.geometry();
        assert_eq!((g.field_radius, g.card_radius, g.dialog_radius, g.focus_width, g.focus_offset), (6.0, 10.0, 14.0, 2.0, 2.0));
        assert_eq!((TYPE.display.size, TYPE.display.weight, TYPE.h1.size, TYPE.h2.size, TYPE.body.size), (32.0, 700.0, 24.0, 18.0, 14.0));
        assert!(TYPE.overline.uppercase && TYPE.overline.size == 11.0 && (TYPE.overline.tracking() - 0.88).abs() < 1e-6);
        assert_eq!(SPACING, [4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0]);
        assert_eq!((Density::Regular.row_height(), Density::Dense.row_height(), TOUCH_TARGET), (40.0, 32.0, 44.0));
    }

    /// A panel sits on the ground and a field on a panel: each level stays apart from the one
    /// under it, and text and control edges keep their floors on a raised field too.
    #[test]
    fn surface_levels_keep_text_and_edges_readable() {
        let mut failed = Vec::new();
        for look in Look::all() {
            let (p, f) = (look.palette(), look.theme.floors());
            for (what, fg, bg, min) in [
                ("text on raised", p.foreground, p.raised, f.text),
                ("muted on raised", p.muted, p.raised, f.text),
                ("text on chrome", p.foreground, p.chrome, f.text),
                ("muted on chrome", p.muted, p.chrome, f.text),
                ("text on ground", p.foreground, p.ground, f.text),
                ("link on surface", p.link, p.surface, f.text),
                ("border on raised", p.border, p.raised, f.border),
            ] {
                let r = contrast(fg, bg);
                if r < min {
                    failed.push(format!("{}: {what} {r:.2} < {min}", look.name()));
                }
            }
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

    /// Yara's palette is REM's Night ops tokens as `yara.css` uses them, dark only, selectable by
    /// its slug.
    #[test]
    fn yara_is_rem_night_ops() {
        assert_eq!(ThemeId::parse("yara"), Some(ThemeId::Yara));
        assert_eq!(ThemeId::Yara.appearances(), &[Appearance::Dark]);
        assert_eq!(Look::new(ThemeId::Yara, Appearance::Light).appearance, Appearance::Dark);
        let p = ThemeId::Yara.palette(Appearance::Dark).unwrap();
        let tokens = [
            (p.surface, "#06142F"), // bg-gradient-bottom, the ground
            (p.foreground, "#DEF1FF"),
            (p.muted, "#9CB3D6"),
            (p.accent, "#64BEFF"),
            (p.on_accent, "#032748"),
            (p.border, "#4F78B5"), // .inp border, solid
            (p.success, "#2FFF73"), // .ready
            (p.warning, "#FFD36E"), // .offline
            (p.failure, "#FF6475"), // .err, .bad
            (p.pending, "#6AC1FF"), // .b-run
            (p.stale, "#FFCF7B"),   // .b-pend
        ];
        for (ours, rem) in tokens {
            assert_eq!(ours, rem);
        }
        assert_eq!(ThemeId::Yara.geometry().radius, 10.0, ".inp border-radius");
        assert!((contrast(p.border, p.surface) - 4.0).abs() < 0.1, "§5: solid #4F78B5 at 4.0:1");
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
        assert_eq!(seen.len(), 6);
        assert_eq!(Look::new(ThemeId::R3akt, Appearance::Dark).appearance, Appearance::Light);
        assert_eq!(ThemeId::parse("Enterprise"), Some(ThemeId::EnterpriseLight));
    }

    /// Only Dafrion is lit; its active tabs and rows write the accent on the selection, which
    /// must keep the text floor; light Dafrion has no glow.
    #[test]
    fn only_dafrion_has_depth_and_its_active_ink_is_readable() {
        for look in Look::all() {
            let p = look.palette();
            match look.depth() {
                Depth::Flat => assert_ne!(look.theme, ThemeId::Dafrion),
                d => {
                    assert_eq!(look.theme, ThemeId::Dafrion);
                    assert_eq!(d == Depth::Glow, look.appearance == Appearance::Dark, "no glow on a light ground");
                    assert!(contrast(p.accent, p.selection) >= look.theme.floors().text, "{}: accent on selection", look.name());
                }
            }
        }
    }
}
