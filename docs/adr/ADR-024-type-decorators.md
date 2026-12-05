# ADR-024: Type decorators on diagram elements

- **Date:** 2026-12-03
- **Owner/approver:** repository owner; the capability was requested by the owner, the interface below is proposed for review
- **Decision status:** Proposed; owner review pending
- **Implementation status:** Implemented for every figure of `dionysus-visualization` (SVG and Rune); not yet persisted per diagram
- **Related:** ADR-014 (renderer-independent display list), ADR-023 (diagram views of model elements); Dafrion `dafrion-notation` decorations (`DAF_NOTATION.md`)

## Problem

Dafrion draws a DAF element with its stereotype's decoration: the type's small icon at the
north-east corner of the element's shape, from the DAF notation profile. DigitalRust's diagrams
said an element's type only in words (a tag), so a diagram that mixes types (a deployment's
locations and nodes, a nested view's networks and nodes) did not show them apart at a glance,
and the legend did not explain them. A diagram of one type needs no decorator: it would repeat the
same icon on every element.

## Options

1. Keep types in words only (the tag). No new interface; mixed diagrams stay hard to read.
2. Evaluate Dafrion's ShapeScript decorations in DigitalRust. Duplicates Dafrion's notation
   evaluator (ADR-001: Dafrion owns DAF notation) and ties the framework to DAF.
3. **A renderer-independent decoration pass over any figure**, with icons supplied by the host. The
   framework stays model-neutral; a DAF host supplies Dafrion's icons.

## Decision (proposed)

Option 3. `dionysus_visualization::decorate`:

- `decorate(figure, kind_of, icons, Decorators)` decorates every element block (node, scope, band)
  that names a model element of a known kind and has room: an icon `ICON` (14 points) square in its
  top right corner, text under it narrowed to end before it, the type's name added to the block's
  accessible name. Each type is listed once in the legend (`Swatch::Type`) with its icon and name.
- Where an element shows its decorator, a line that only names its type (its tag, the type's
  name or its kind, as the notation drew it) is left out: the
  icon, the legend and the accessible name say it. `TypeText::Show` keeps it. Both settings form
  `Decorators { show, type_text }`; by default decorators show only where types mix, and the type
  text only where no decorator does.
- Optional per figure: `Decorate::Auto` (the default) decorates only when the figure draws two or
  more types, `Always`, `Never`.
- Icons are host data (`TypeIcon { kind, name, icon }`): `Icon::Cells`, a pixel grid such as a
  16 × 16 DAF icon, or, for a type the host gave none, `Icon::Letters` in a ring, distinct between
  the figure's types. No image files or decoders: cells are filled rectangles.
- `Figure` gains `types` and `decorations`; the SVG export and the Rune canvas and legend paint
  them. An editable Rune canvas decorates from its landscape's kinds
  (`ArchitectureView::with_types`); a read-only figure is decorated by its host.

The EuroCom catalogue decorates with the DAF 7 icon set (DAF 7.0.0 Beta 10, imported into Dafrion's
notation as `assets/icons/vector` by Dafrion `a5c0355`; EPL-2.0, as DigitalRust), vendored as Rust
data by `evidence/eurocom/tools/emit_icons.py`. They are vector drawings on a 24 by 24 grid:
`Icon::Vector` holds their outlines as SVG path data (`VectorPart`: fill, stroke, width, dash),
which the SVG export writes as paths and the Rune canvas paints with its SVG path support (dashes
drawn solid). As Dafrion draws them, a vector icon sits in a rounded frame outlined in its own
domain colour (`frame`: its first stroke), transparent inside: no filled tile, and the pale body
tints DAF 7 gives its icons for a light element are left out by `emit_icons.py` (solid fills that
draw part of an icon stay), so the element's own fill shows through in either theme. The decorator is 16 points square (`ICON`).

## Consequences

- No new dependency, wire format or model data; the model's element kind is the only input.
- Decorators sit inside the element's box, so layout and routing are unchanged. Text in the top
  right corner is narrowed, never moved; a very narrow element (under 42 by 21 points) is not
  decorated. Shaped blocks (diamonds, ellipses) carry it at their bounding box's corner.
- Chart marks (bars, dots, wedges) are values, not typed elements, and are not decorated.

## Not yet

- A saved diagram's choice (`Decorate` as a diagram definition parameter, ADR-023). The reader's
  switches exist in the catalogue (below) but are kept per session, not saved with the diagram.
- Icons for relationship types.

## Acceptance

- `decorate::tests`: two types are decorated, listed with their icons and named; one type is not
  (Auto), is with Always, never with Never; text never runs under an icon; letters differ; a
  decorated element's tag is left out unless `TypeText::Show`, and kept when undecorated.
- `diagram_catalogue` `eurocom_pages_show_daf_type_icons_only_where_types_mix`: every EuroCom page
  that mixes types shows each type's DAF icon in the legend and drops the decorated elements'
  type tags; a one-type page shows none.

## Reader's switches

The catalogue gives every EuroCom diagram two switches beside its toolbar:

- **Icons:** Auto, Always or Never (`Decorate`).
- **Type names:** Auto, Always or Never. `TypeText` gains `Hide`, which leaves the type's name out of
  every typed element, decorated or not.

Auto is the rule above, and each switch says what Auto decided for that diagram ("auto, shown
(2 types)", "auto, off (one type)", "auto, hidden under icons"). A choice belongs to its diagram,
returning to Auto forgets it, and redrawing keeps the reader's zoom, pan, selection and list view.
Test: `each_eurocom_diagram_manages_its_icons_and_type_names`; `TypeText::Hide` in
`a_decorated_element_leaves_its_type_text_out_unless_told_to_show_it`.

## DAF icon set in the library

The DAF 7 icons live in `dionysus-visualization` (`daf_icons.rs`, generated from Dafrion's
`assets/icons/vector` by `clients/dionysus-ui-rune/evidence/eurocom/tools/emit_icons.py`, EPL-2.0)
and are given out by `decorate::daf_types()`: all 78 DAF 7 stereotypes with a vector icon, keyed by
DAF class and named by metatype, not only the classes EuroCom uses. A host that draws DAF elements
(the EuroCom catalogue, the crate map, Dafrion Studio through it) takes its icons from there instead
of vendoring its own copy. Test: `crates_and_functions_carry_their_daf_stereotype_and_both_can_be_hidden`
(every crate and function decorated with a vector icon, not letters).

## Change history

- 2026-12-03: Proposed with its first implementation.
- 2026-12-03: DAF 7 vector icons (`Icon::Vector`, `VectorPart`, `frame`) replace the DAF 6 pixel
  icons in the EuroCom catalogue; `ICON` 14 → 16 points.
- 2026-12-03: Reader's switches for icons and type names per diagram in the catalogue; `TypeText::Hide`.
- 2026-12-05: The DAF 7 icon set moves from the EuroCom example into the library, all 78 icons
  (`decorate::daf_types`); the crate map draws its crates and functions with them (ADR-025).
