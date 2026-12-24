//! Type decorators: an element's model type as an icon, and in the legend (ADR-024).
//!
//! Type decorators (ADR-024): a small icon in an element's top right corner that says its model
//! type, as Dafrion draws a DAF stereotype's decoration, and the same icon in the legend with the
//! type's name. Optional per figure ([`Decorate`]): by default a figure shows them only when it
//! draws elements of more than one type, where they tell the types apart; a figure of one type
//! does without. Renderer-independent: [`decorate`] adds [`Figure::types`] and
//! [`Figure::decorations`] to any figure whose blocks name their model element, and each
//! renderer paints them. The host supplies the icons; a type it gives none shows letters. Where
//! an element shows its decorator, the text that names its type (its tag) is normally left out,
//! the icon saying it ([`TypeText`]).

use std::collections::BTreeSet;

use crate::Rect;
use crate::architecture::{Figure, Outline, Role, Source, Swatch, r};

/// When a figure shows type decorators.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Decorate {
    /// Only when it draws elements of two or more types.
    #[default]
    Auto,
    /// Whenever an element has a type.
    Always,
    /// Not at all.
    Never,
}

/// Whether an element's type is also said in text (its tag) when it has a decorator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypeText {
    /// Left out where a decorator shows the type; kept where none does.
    #[default]
    Auto,
    /// Kept everywhere, decorated or not.
    Show,
    /// Left out everywhere, decorated or not: the reader asked for names only.
    Hide,
}

/// A figure's decorator settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decorators {
    /// When the icons are drawn.
    pub show: Decorate,
    /// Whether the type is also said in text.
    pub type_text: TypeText,
}

/// A colour with alpha, as an icon's pixels have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

/// A type's drawing, scaled from its own grid into [`Decoration::rect`].
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    /// Filled cells of a square grid `size` units wide: a pixel icon.
    Cells {
        /// The grid's width and height, in units.
        size: f32,
        /// Rectangles in grid units, painted in order, each in its colour.
        cells: Vec<(Rect, Rgba)>,
    },
    /// A vector drawing on a square grid `size` units wide, painted part by part in order (DAF 7's
    /// icons are 24 by 24).
    Vector {
        /// The grid's width and height, in units.
        size: f32,
        /// Painted in order.
        parts: Vec<VectorPart>,
    },
    /// One or two letters in a ring, in the text colour: a type the host gave no icon.
    Letters(String),
}

/// One painted outline of a vector icon: SVG path data in the icon's grid, filled and then
/// stroked as given (`None`: not painted).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorPart {
    /// SVG path data, in grid units.
    pub d: String,
    /// The fill colour.
    pub fill: Option<Rgba>,
    /// Colour and width in grid units.
    pub stroke: Option<(Rgba, f32)>,
    /// A dashed stroke; renderers without dashes draw it solid.
    pub dashed: bool,
}

/// A model type's icon and what a person calls the type.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeIcon {
    /// The host's element kind, as the figure's elements carry it.
    pub kind: String,
    /// What a person calls the type, as the legend says it.
    pub name: String,
    /// Its drawing.
    pub icon: Icon,
}

/// One drawn decorator: on block `block`, the icon of [`Figure::types`]`[kind]`, at `rect`.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoration {
    /// The decorated block's id.
    pub block: String,
    /// Index into [`Figure::types`].
    pub kind: usize,
    /// Where the icon goes, in world points: [`ICON`] wide and high.
    pub rect: Rect,
}

/// Every DAF 7 stereotype's vector icon, as Dafrion draws it in a decoration, keyed by DAF class
/// (`dApplicationComponent`) and named by its metatype ("Application Component").
pub fn daf_types() -> Vec<TypeIcon> {
    crate::daf_icons::ICONS
        .iter()
        .map(|(kind, name, cells)| {
            let rgba = |c: u32| (c != 0).then_some(Rgba((c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8, c as u8));
            let parts = cells.iter().map(|&(d, fill, stroke, width, dashed)| VectorPart { d: d.into(), fill: rgba(fill), stroke: rgba(stroke).map(|c| (c, width)), dashed }).collect();
            TypeIcon { kind: (*kind).into(), name: (*name).into(), icon: Icon::Vector { size: 24.0, parts } }
        })
        .collect()
}

/// A decorator's side, in world points.
pub const ICON: f32 = 16.0;

/// A vector icon's frame, as Dafrion draws it: a rounded rectangle outlined in the icon's own
/// domain colour (its first stroke), with a transparent inside. `None` for an icon with no stroke.
pub fn frame(parts: &[VectorPart]) -> Option<Rgba> {
    parts.iter().find_map(|p| p.stroke.map(|(c, _)| c))
}

/// Decorates `f`'s elements with their types' icons when `d.show` says so: `kind_of` gives an
/// element's kind (empty or `None`: untyped, not decorated) and the text that names its type on
/// the element (its tag; may be empty), `icons` the host's icons. Element blocks (nodes, scopes,
/// bands) big enough to hold one get it; a line that only names its type (that text, the type's
/// name or its kind) is left out unless `d.type_text` says
/// [`TypeText::Show`]; other text under it is narrowed to end before it; the type's name is added
/// to the block's accessible name and to the legend.
pub fn decorate(f: &mut Figure, kind_of: impl Fn(&str) -> Option<(String, String)>, icons: &[TypeIcon], d: Decorators) {
    let mode = d.show;
    let typed: Vec<(usize, String, String)> = f
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| matches!(b.role, Role::Node | Role::Scope | Role::Band) && b.shape != Outline::Text && b.rect.w >= 3.0 * ICON && b.rect.h >= 1.5 * ICON)
        .filter_map(|(i, b)| match &b.source {
            Source::Element(id) => kind_of(id).filter(|(k, _)| !k.is_empty()).map(|(k, text)| (i, k, text)),
            _ => None,
        })
        .collect();
    let kinds: BTreeSet<&str> = typed.iter().map(|(_, k, _)| k.as_str()).collect();
    if mode == Decorate::Never || kinds.is_empty() || (mode == Decorate::Auto && kinds.len() < 2) {
        if d.type_text == TypeText::Hide {
            for (i, kind, text) in &typed {
                let name = icons.iter().find(|t| t.kind == *kind).map_or_else(|| local(kind), |t| t.name.clone());
                untype(&mut f.blocks[*i], [text, &name, kind, &local(kind)]);
            }
        }
        return;
    }
    for (i, kind, text) in typed {
        let t = match f.types.iter().position(|t| t.kind == kind) {
            Some(t) => t,
            None => {
                let icon = icons.iter().find(|t| t.kind == kind).cloned().unwrap_or_else(|| {
                    let name = local(&kind);
                    TypeIcon { icon: Icon::Letters(letters(&name, &f.types)), kind: kind.clone(), name }
                });
                f.legend.push((Swatch::Type(f.types.len()), icon.name.clone()));
                f.types.push(icon);
                f.types.len() - 1
            }
        };
        let b = &mut f.blocks[i];
        let a = b.rect;
        // Inside a box's or a pill's top right corner; on a shaped block's bounding box corner.
        let inset = match b.shape {
            Outline::Box => 4.0,
            Outline::Pill => 4.0 + Outline::pill_end(&a) * 0.3,
            _ => 0.0,
        };
        let at = r(a.x + a.w - inset - ICON, a.y + if inset > 0.0 { 4.0 } else { 0.0 }, ICON, ICON);
        if d.type_text != TypeText::Show {
            untype(b, [&text, &f.types[t].name, &kind, &local(&kind)]);
        }
        for run in &mut b.runs {
            let beside = run.rect.y < at.y + at.h && run.rect.y + run.rect.h > at.y;
            if beside && run.rect.x + run.rect.w > at.x - 2.0 {
                run.rect.w = (at.x - 2.0 - run.rect.x).max(0.0);
            }
        }
        b.name = format!("{}, {}", b.name, f.types[t].name);
        f.decorations.push(Decoration { block: b.id.clone(), kind: t, rect: at });
    }
}

/// Drops `b`'s lines that only name its type: its tag, the type's name, its kind or the kind's
/// last segment, whichever the notation drew.
fn untype(b: &mut crate::architecture::Block, said: [&String; 4]) {
    let said = said.map(|w| w.trim().to_lowercase());
    b.runs.retain(|r| !said.iter().any(|w| !w.is_empty() && r.text.trim().to_lowercase() == *w));
}

/// A kind IRI's last segment: "dController" for "…/model#dController".
fn local(kind: &str) -> String {
    kind.rsplit(['#', '/', ':']).next().unwrap_or(kind).to_owned()
}

/// Letters for `name` that no other type in `taken` shows: its first capital, else its first
/// two capitals, else its first two letters, else a number.
fn letters(name: &str, taken: &[TypeIcon]) -> String {
    let caps: String = name.chars().filter(|c| c.is_uppercase()).collect();
    let first = name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    let two: String = name.chars().take(2).collect::<String>();
    let used = |s: &str| taken.iter().any(|t| t.icon == Icon::Letters(s.to_owned()));
    [caps.chars().take(1).collect::<String>(), caps.chars().take(2).collect(), first, two]
        .into_iter()
        .find(|s| !s.is_empty() && !used(s))
        .unwrap_or_else(|| (taken.len() + 1).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::{Component, Landscape, Notation, figure};

    fn two_kinds() -> Landscape {
        let c = |id: &str, kind: &str| Component { id: id.into(), name: format!("The {id} element"), kind: kind.into(), ..Component::default() };
        Landscape { title: "t".into(), components: vec![c("a", "urn:m#dController"), c("b", "urn:m#dTable"), c("c", "urn:m#dTable")], ..Landscape::default() }
    }

    fn kinds(l: &Landscape) -> impl Fn(&str) -> Option<(String, String)> + '_ {
        |id| l.component(id).map(|c| (c.kind.clone(), c.tag.clone()))
    }

    fn with(show: Decorate) -> Decorators {
        Decorators { show, ..Decorators::default() }
    }

    #[test]
    fn two_types_are_decorated_and_listed_one_type_is_not() {
        let l = two_kinds();
        let mut f = figure(Notation::Architecture, &l).unwrap();
        let table = TypeIcon { kind: "urn:m#dTable".into(), name: "Table".into(), icon: Icon::Cells { size: 16.0, cells: vec![(r(0.0, 0.0, 16.0, 16.0), Rgba(1, 2, 3, 255))] } };
        decorate(&mut f, kinds(&l), std::slice::from_ref(&table), with(Decorate::Auto));
        assert_eq!(f.decorations.len(), 3);
        assert_eq!(f.types.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["dController", "Table"]);
        assert_eq!(f.types[0].icon, Icon::Letters("C".into()));
        assert!(f.legend.contains(&(Swatch::Type(1), "Table".into())));
        // Each sits in its block's top right corner, and no text runs under it.
        for d in &f.decorations {
            let b = f.block(&d.block).unwrap();
            assert!(d.rect.x + d.rect.w <= b.rect.x + b.rect.w && d.rect.y >= b.rect.y, "{d:?}");
            assert!(b.runs.iter().all(|t| t.rect.y >= d.rect.y + d.rect.h || t.rect.y + t.rect.h <= d.rect.y || t.rect.x + t.rect.w <= d.rect.x), "{b:?}");
            assert!(b.name.ends_with(&f.types[d.kind].name));
        }

        let one = Landscape { components: l.components[1..].to_vec(), ..l.clone() };
        let mut g = figure(Notation::Architecture, &one).unwrap();
        let before = g.clone();
        decorate(&mut g, kinds(&one), &[table], with(Decorate::Auto));
        assert_eq!(g, before, "one type: nothing to tell apart");
        decorate(&mut g, kinds(&one), &[], with(Decorate::Always));
        assert_eq!(g.decorations.len(), 2);

        let mut h = figure(Notation::Architecture, &l).unwrap();
        decorate(&mut h, kinds(&l), &[], with(Decorate::Never));
        assert!(h.decorations.is_empty() && h.types.is_empty());
    }

    #[test]
    fn a_decorated_element_leaves_its_type_text_out_unless_told_to_show_it() {
        let mut l = two_kinds();
        for c in &mut l.components {
            c.tag = c.kind.rsplit('#').next().unwrap().to_owned();
        }
        let has_tag = |f: &Figure| f.blocks.iter().any(|b| b.runs.iter().any(|t| t.text == "DTABLE"));
        let plain = figure(Notation::Architecture, &l).unwrap();
        assert!(has_tag(&plain));
        let mut auto = plain.clone();
        decorate(&mut auto, kinds(&l), &[], Decorators::default());
        assert!(!has_tag(&auto) && auto.blocks.iter().any(|b| b.name.contains("dTable")), "the icon and the name say it");
        let mut shown = plain.clone();
        decorate(&mut shown, kinds(&l), &[], Decorators { type_text: TypeText::Show, ..Decorators::default() });
        assert!(has_tag(&shown));
        let mut undecorated = plain.clone();
        decorate(&mut undecorated, kinds(&l), &[], with(Decorate::Never));
        assert!(has_tag(&undecorated), "no decorator: the text keeps saying the type");
        // Hide: the reader asked for names only, decorated or not.
        for show in [Decorate::Auto, Decorate::Never] {
            let mut hidden = plain.clone();
            decorate(&mut hidden, kinds(&l), &[], Decorators { show, type_text: TypeText::Hide });
            assert!(!has_tag(&hidden), "{show:?}");
            assert!(hidden.blocks.iter().any(|b| b.runs.iter().any(|t| t.text == "The b element")), "the name stays");
        }
    }

    /// A vector icon (DAF 7's) is exported as its paths, scaled from its grid into the decorator.
    #[test]
    fn a_vector_icon_is_exported_as_paths() {
        let l = two_kinds();
        let mut f = figure(Notation::Architecture, &l).unwrap();
        let part = VectorPart { d: "M4 8l4-4h12".into(), fill: Some(Rgba(0xDF, 0xE5, 0xEE, 255)), stroke: Some((Rgba(0x44, 0x53, 0x6A, 255), 1.75)), dashed: true };
        let table = TypeIcon { kind: "urn:m#dTable".into(), name: "Table".into(), icon: Icon::Vector { size: 24.0, parts: vec![part] } };
        decorate(&mut f, kinds(&l), &[table], Decorators::default());
        let svg = crate::architecture::svg(&f);
        assert!(svg.contains(r##"<path d="M4 8l4-4h12" fill="#dfe5ee" stroke="#44536a" stroke-width="1.75" stroke-dasharray="3 2.25"/>"##), "{svg}");
        assert!(svg.contains(&format!("scale({:.4})", (ICON - 2.0) / 24.0)), "the icon sits inside its tile");
        assert!(svg.contains(r##"rx="3" fill="none" stroke="#44536a""##), "framed in its own colour, transparent inside");
    }

    #[test]
    fn letters_differ_between_types() {
        let mut taken = Vec::new();
        for name in ["Table", "Team", "TeamTable", "Tx"] {
            let icon = Icon::Letters(letters(name, &taken));
            taken.push(TypeIcon { kind: name.into(), name: name.into(), icon });
        }
        let shown: BTreeSet<_> = taken.iter().map(|t| format!("{:?}", t.icon)).collect();
        assert_eq!(shown.len(), 4, "{taken:?}");
    }
}
