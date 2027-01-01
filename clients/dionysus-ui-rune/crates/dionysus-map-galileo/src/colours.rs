//! The map's colours, mixed from the theme's (ADR-037 decision 10), so there is no second list of
//! colours to keep in step. Nothing here needs a GPU.

use dionysus_theme::{Appearance, Look};
use rune::Color;
use rune::color::hex;

/// What each part of the map is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub land: Color,
    pub water: Color,
    /// Woods and parks.
    pub woods: Color,
    /// Built areas.
    pub built: Color,
    /// Single buildings, close in. Not in the ADR's table: between `built` and `highway`.
    pub building: Color,
    pub road: Color,
    pub main_road: Color,
    pub highway: Color,
    /// Borders, one thin line each. Not in the ADR's table and not a ground.
    pub border: Color,
    /// Where no pack has a map: never the colour of water.
    pub no_map: Color,
    pub names: Color,
    /// The thin edge around names.
    pub edge: Color,
}

/// `t` of the way from `a` to `b` in Oklab. Rune's `Color::mix` blends in linear light, which turns
/// dark mixes grey.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b) = (a.to_oklab(), b.to_oklab());
    Color::from_oklab(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}

fn is_blue(c: Color) -> bool {
    c.to_oklab()[2] < 0.0
}

impl Colours {
    pub fn new(look: &Look) -> Colours {
        let p = look.palette();
        let [ground, surface, text, muted, success] =
            [p.ground, p.surface, p.foreground, p.muted, p.success].map(theme);
        let accent = theme(p.accent);
        let blue = if is_blue(accent) {
            accent
        } else {
            theme(p.pending)
        };
        let dark = look.appearance == Appearance::Dark;
        let land = if dark {
            mix(mix(ground, surface, 0.6), muted, 0.1)
        } else {
            mix(mix(ground, surface, 0.2), text, 0.04)
        };
        let (road, main_road) = if dark {
            (mix(land, muted, 0.2), mix(land, muted, 0.27))
        } else {
            (theme(p.raised), theme(p.raised))
        };
        // The weights reproduce the ADR's table for Dafrion dark and light; the other looks follow.
        let [water, woods, built, building, highway] = if dark {
            [0.26, 0.17, 0.13, 0.17, 0.34]
        } else {
            [0.27, 0.16, 0.14, 0.18, 0.22]
        };
        Colours {
            land,
            water: mix(surface, blue, water),
            woods: mix(land, success, woods),
            built: mix(land, muted, built),
            building: mix(land, muted, building),
            road,
            main_road,
            highway: mix(land, muted, highway),
            border: mix(land, muted, 0.6),
            no_map: if dark {
                mix(ground, Color::BLACK, 0.25)
            } else {
                mix(ground, text, 0.17)
            },
            names: text,
            edge: ground,
        }
    }
}

fn theme(c: &str) -> Color {
    hex(c).expect("theme colours are #RRGGBB")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_theme::{ThemeId, contrast, rgb};

    fn rgb_hex(c: Color) -> String {
        c.hex()[..7].to_owned()
    }

    fn grounds(c: &Colours) -> [(&'static str, String); 9] {
        [
            ("land", c.land),
            ("water", c.water),
            ("woods", c.woods),
            ("built", c.built),
            ("building", c.building),
            ("road", c.road),
            ("main road", c.main_road),
            ("highway", c.highway),
            ("no map", c.no_map),
        ]
        .map(|(n, c)| (n, rgb_hex(c)))
    }

    /// Each colour of the ADR's table, within `OFF` of 255 on every channel.
    #[test]
    fn dafrion_gets_the_colours_of_the_adr() {
        const OFF: u8 = 2;
        let table = [
            (
                Appearance::Dark,
                [
                    "#162431", "#24495c", "#1e3e42", "#243341", "#2d3c4a", "#354454", "#3d4d5d",
                    "#03070d",
                ],
            ),
            (
                Appearance::Light,
                [
                    "#eaebee", "#bfd5de", "#cad8d4", "#d2d5d9", "#ffffff", "#ffffff", "#c4c8ce",
                    "#c7cacf",
                ],
            ),
        ];
        for (appearance, wanted) in table {
            let c = Colours::new(&Look::new(ThemeId::Dafrion, appearance));
            let got = [
                c.land,
                c.water,
                c.woods,
                c.built,
                c.road,
                c.main_road,
                c.highway,
                c.no_map,
            ]
            .map(rgb_hex);
            println!("{appearance:?}\n  adr {wanted:?}\n  got {got:?}");
            for (w, g) in wanted.iter().zip(&got) {
                assert!(
                    rgb(w).iter().zip(rgb(g)).all(|(w, g)| w.abs_diff(g) <= OFF),
                    "{appearance:?}: wanted {w}, got {g}"
                );
            }
        }
    }

    /// Decision 10: names reach the theme's text floor (4.5:1, R3AKT 7:1) and marks 3:1 on every
    /// ground, for every look, so a new theme cannot ship an unreadable map.
    #[test]
    fn names_and_marks_stand_out_on_every_ground() {
        // The one miss the ADR records: 2.9:1. Listed, so that it can neither grow nor be joined.
        const KNOWN: [(&str, &str, &str, f64); 1] = [("Yara (dark)", "failure", "highway", 2.85)];
        let mut low = Vec::new();
        for look in Look::all() {
            let (p, c) = (look.palette(), Colours::new(&look));
            let worst = |ink: &str| {
                grounds(&c)
                    .into_iter()
                    .map(|(n, g)| (contrast(ink, &g), n))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("grounds")
            };
            let names = worst(&rgb_hex(c.names));
            if names.0 < look.theme.floors().text {
                low.push(format!(
                    "{}: names {:.2} on {}",
                    look.name(),
                    names.0,
                    names.1
                ));
            }
            let marks = [
                ("accent", p.accent),
                ("failure", p.failure),
                ("warning", p.warning),
                ("success", p.success),
            ];
            println!(
                "{}: names {:.1} on {}; {}",
                look.name(),
                names.0,
                names.1,
                marks
                    .map(|(n, m)| format!("{n} {:.2} on {}", worst(m).0, worst(m).1))
                    .join(", ")
            );
            for (mark, ink) in marks {
                for (ground, g) in grounds(&c) {
                    let floor = KNOWN
                        .iter()
                        .find(|k| (k.0, k.1, k.2) == (&*look.name(), mark, ground))
                        .map_or(3.0, |k| k.3);
                    if contrast(ink, &g) < floor {
                        low.push(format!(
                            "{}: {mark} {:.2} on {ground} ({g})",
                            look.name(),
                            contrast(ink, &g)
                        ));
                    }
                }
            }
        }
        assert!(low.is_empty(), "{low:#?}");
    }

    #[test]
    fn no_map_is_never_the_colour_of_water() {
        for look in Look::all() {
            let c = Colours::new(&look);
            let (a, b) = (c.no_map.to_oklab(), c.water.to_oklab());
            let apart = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
            println!("{}: {apart:.3}", look.name());
            // Two hundredths of Oklab is about the least a person sees side by side. Dafrion light is
            // the closest, 0.030, with exactly the ADR's two colours.
            assert!(apart > 0.02, "{}: {apart}", look.name());
        }
    }
}
