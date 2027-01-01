//! What is drawn of Protomaps' basemap schema 4, and how (ADR-037 decision 5): Galileo's style,
//! back to front. Every rule that fits a feature draws it, in this order.

use dionysus_theme::{TYPE, TypeStep};
use galileo::expr::{
    BoolExpr, ColorExpr, ControlPoint, Expr, ExprGeometryType, ExprValue, LinearInterpolation,
    NumExpr,
};
use galileo::layer::vector_tile_layer::style::{
    StyleRule, VectorTileLabelSymbol, VectorTileLineSymbol, VectorTilePolygonSymbol,
    VectorTileStyle, VectorTileSymbol, VtTextStyle,
};
use galileo::render::text::{FontStyle, FontWeight, HorizontalAlignment, VerticalAlignment};

use crate::Colours;

/// The names' font, which the compositor gives to Galileo.
pub(crate) const FONT: &str = "Inter";

const WOODS: &[&str] = &[
    "wood",
    "forest",
    "park",
    "national_park",
    "nature_reserve",
    "protected_area",
    "golf_course",
    "recreation_ground",
    "village_green",
    "cemetery",
    "garden",
    "allotments",
    "orchard",
];
const BUILT: &[&str] = &[
    "residential",
    "industrial",
    "commercial",
    "retail",
    "school",
    "college",
    "university",
    "hospital",
    "railway",
    "aerodrome",
    "airfield",
    "naval_base",
];
/// Pictures in the water that are not water, or too small to say anything.
const NOT_WATER: &[&str] = &["reef", "swimming_pool", "fountain"];
/// The scripts Inter has letters for; a name without one of the schema's `script` is Latin.
const LETTERS: &[&str] = &["Latin", "Greek", "Cyrillic"];

pub(crate) fn galileo_colour(c: rune::Color) -> galileo::Color {
    galileo::Color::try_from_hex(&c.hex()).expect("Rune writes #rrggbbaa")
}

fn paint(c: rune::Color) -> ColorExpr {
    galileo_colour(c).into()
}

fn is(key: &str, any: &[&str]) -> Expr {
    Expr::In {
        needle: Box::new(Expr::Get(key.into())),
        haystack: any.iter().map(|v| (*v).to_owned().into()).collect(),
    }
}

fn kind(any: &[&str]) -> Expr {
    is("kind", any)
}

fn detail(any: &[&str]) -> Expr {
    is("kind_detail", any)
}

fn not(e: Expr) -> Expr {
    Expr::Not(Box::new(e))
}

/// From level `z` on.
fn from(z: f64) -> Expr {
    Expr::Gte(Box::new(Expr::Zoom), Box::new(z.into()))
}

/// Up to and with level `z`.
fn to(z: f64) -> Expr {
    Expr::Lte(Box::new(Expr::Zoom), Box::new(z.into()))
}

fn area() -> Expr {
    Expr::Eq(
        Box::new(Expr::GeomType),
        Box::new(Expr::Value(ExprValue::GeomType(ExprGeometryType::Polygon))),
    )
}

/// A width in points at each level, straight between them.
/// shortcut: a tile's level ends at the pack's deepest, so roads stop widening there; give Galileo
/// the camera's level when streets need their true width close in.
fn width(at: &[(f64, f64)]) -> NumExpr {
    let control_points = at
        .iter()
        .map(|(z, w)| ControlPoint {
            input: (*z).into(),
            output: (*w).into(),
        })
        .collect();
    Expr::Linear(Box::new(LinearInterpolation {
        input: Expr::Zoom,
        control_points,
    }))
    .into()
}

fn rule(layer: &str, when: Vec<Expr>, symbol: VectorTileSymbol) -> StyleRule {
    StyleRule {
        layer_name: Some(layer.into()),
        filter: Some(BoolExpr::new(Expr::All(when))),
        symbol,
        ..StyleRule::default()
    }
}

fn fill(layer: &str, when: Vec<Expr>, c: rune::Color) -> StyleRule {
    rule(
        layer,
        when,
        VectorTileSymbol::Polygon(VectorTilePolygonSymbol {
            fill_color: paint(c),
        }),
    )
}

fn line(
    layer: &str,
    when: Vec<Expr>,
    c: rune::Color,
    width: NumExpr,
    dashes: Option<[f64; 2]>,
) -> StyleRule {
    let dasharray = dashes.map(|d| Expr::from(d.to_vec()).into());
    rule(
        layer,
        when,
        VectorTileSymbol::Line(VectorTileLineSymbol {
            width,
            stroke_color: paint(c),
            dasharray,
        }),
    )
}

/// Names of `places`. In the local language, or in English where Inter lacks its letters.
/// `scale` is the screen's: Galileo applies it to lines and not to names.
fn names(when: Vec<Expr>, step: TypeStep, c: &Colours, scale: f32) -> [StyleRule; 2] {
    let local = || {
        Expr::Any(vec![
            Expr::Eq(
                Box::new(Expr::Get("script".into())),
                Box::new(ExprValue::Null.into()),
            ),
            is("script", LETTERS),
        ])
    };
    [("{name}", local()), ("{name:en}", not(local()))].map(|(pattern, script)| {
        let text_style = VtTextStyle {
            font_family: vec![FONT.into()],
            font_size: f64::from(step.size * scale).into(),
            font_color: paint(c.names),
            horizontal_alignment: HorizontalAlignment::Center,
            vertical_alignment: VerticalAlignment::Middle,
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
            // Centred on the letter's outline, so half of it shows.
            outline_width: f64::from(3.0 * scale).into(),
            outline_color: paint(c.edge),
        };
        let when = when.iter().cloned().chain([script]).collect();
        rule(
            "places",
            when,
            VectorTileSymbol::Label(VectorTileLabelSymbol {
                pattern: pattern.into(),
                text_style,
            }),
        )
    })
}

/// The whole map in `c`, for a screen of `scale` device pixels to a point.
pub(crate) fn style(c: &Colours, scale: f32) -> VectorTileStyle {
    let roads = |when: Vec<Expr>, ink, at: &[(f64, f64)]| line("roads", when, ink, width(at), None);
    let mut rules = vec![
        fill("earth", vec![area()], c.land),
        // Landcover ends at level 7, where landuse takes over.
        fill("landcover", vec![kind(&["forest"])], c.woods),
        fill("landcover", vec![kind(&["urban_area"])], c.built),
        fill("landuse", vec![kind(BUILT)], c.built),
        fill("landuse", vec![kind(WOODS)], c.woods),
        fill("water", vec![not(kind(NOT_WATER))], c.water),
        line(
            "water",
            vec![kind(&["river", "canal"])],
            c.water,
            width(&[(8.0, 1.0), (12.0, 2.0), (15.0, 5.0)]),
            None,
        ),
        line(
            "water",
            vec![kind(&["stream"]), from(13.0)],
            c.water,
            width(&[(13.0, 1.0), (15.0, 2.0)]),
            None,
        ),
        fill("landuse", vec![kind(&["pier"])], c.built),
        fill("buildings", vec![from(14.0)], c.building),
        line(
            "roads",
            vec![
                kind(&["path"]),
                detail(&[
                    "track",
                    "path",
                    "footway",
                    "cycleway",
                    "pedestrian",
                    "steps",
                ]),
                from(14.0),
            ],
            c.main_road,
            width(&[(14.0, 1.0), (15.0, 1.5)]),
            Some([3.0, 2.0]),
        ),
        line(
            "roads",
            vec![kind(&["rail"]), from(11.0)],
            c.highway,
            width(&[(11.0, 1.0), (15.0, 1.5)]),
            None,
        ),
        roads(
            vec![kind(&["minor_road", "other"]), from(12.0)],
            c.road,
            &[(12.0, 0.75), (14.0, 2.5), (15.0, 5.0)],
        ),
        roads(
            vec![kind(&["aeroway"])],
            c.road,
            &[(9.0, 1.0), (12.0, 4.0), (15.0, 16.0)],
        ),
        roads(
            vec![
                kind(&["major_road"]),
                not(detail(&["primary", "trunk"])),
                from(9.0),
            ],
            c.main_road,
            &[(9.0, 0.75), (12.0, 2.0), (14.0, 4.0), (15.0, 7.0)],
        ),
        roads(
            vec![kind(&["major_road"]), detail(&["primary", "trunk"])],
            c.main_road,
            &[
                (6.0, 0.75),
                (9.0, 1.5),
                (12.0, 3.0),
                (14.0, 5.5),
                (15.0, 9.0),
            ],
        ),
        roads(
            vec![kind(&["highway"])],
            c.highway,
            &[
                (5.0, 1.0),
                (9.0, 2.0),
                (12.0, 4.0),
                (14.0, 7.0),
                (15.0, 11.0),
            ],
        ),
        line(
            "boundaries",
            vec![kind(&["country", "unrecognized_country"])],
            c.border,
            1.5.into(),
            None,
        ),
        line(
            "boundaries",
            vec![kind(&["region"]), from(4.0)],
            c.border,
            1.0.into(),
            Some([5.0, 3.0]),
        ),
    ];
    // The largest places first: where two names overlap, the first one stays.
    rules.extend(
        [
            (vec![kind(&["country"]), to(6.0)], TYPE.body),
            (vec![kind(&["region"]), from(4.0), to(7.0)], TYPE.label),
            (
                vec![kind(&["locality"]), detail(&["city"]), from(5.0)],
                TYPE.body,
            ),
            (
                vec![kind(&["locality"]), detail(&["town"]), from(8.0)],
                TYPE.label,
            ),
            (
                vec![kind(&["locality"]), detail(&["village"]), from(10.0)],
                TYPE.caption,
            ),
            (
                vec![kind(&["macrohood", "neighbourhood"]), from(12.0)],
                TYPE.caption,
            ),
            (
                vec![
                    kind(&["locality"]),
                    detail(&["hamlet", "locality"]),
                    from(13.0),
                ],
                TYPE.caption,
            ),
        ]
        .into_iter()
        .flat_map(|(when, step)| names(when, step, c, scale)),
    );
    // Each pack is a layer over the others, so the ground beside its tiles is the renderer's.
    VectorTileStyle {
        rules,
        background: galileo::Color::TRANSPARENT.into(),
    }
}
