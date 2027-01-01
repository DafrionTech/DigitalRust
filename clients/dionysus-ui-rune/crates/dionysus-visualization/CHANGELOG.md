# Changelog

Releases of `dionysus-visualization` on crates.io. While the version is 0.x, a breaking change comes only with a new minor version (ADR-026).

## Unreleased

### Breaking

- `architecture::Figure` has two new public fields, `ink` and `details`. Code that builds a `Figure` literal, or takes one apart without `..`, needs them. Figures from the crate's functions need no change, and a figure with both empty is drawn as before.

### Added

- `ink`: how a single block or line is painted when its role does not say it: a hue that each theme maps to a colour, stroke width, dash, fill (paper, tint, solid or a transparent wash) and corner radius. `ink::rounded` and `ink::smooth` make rounded connectors and smooth curves, `ink::chevron` an open arrowhead, `ink::barb` a filled one. `architecture::svg` draws them and writes `Figure::details` into the file's description.

- `compass`: SemanticCompass, one focused node with its neighbours in directional groups the host describes (relationship, way, role at the other end, depth, heading, tone). It has deterministic placement, recentring with back and forward, a filter by relationship, pins, a limit per group with expand, and selection, open, inspect, edit and connect as events the host answers. `compass::papers`, `by_relationship` and `by_role` are invented example data. Nothing existing changed.
- `map`: a Web Mercator camera with pan, zoom, fit, scale bar, grid and tile addresses, clipping of areas and lines to the window, across the date line too, and `BaseMap`, the ground of a map as shapes. No map data is included.
- `situation`: a host's picture of a team, events, markers and zones, put in order for a view: calls for help first, how old each report is, what lies together at a zoom, and which names fit. `situation::example` is an invented exercise on an invented island. ADR-036 describes both modules.
- `study`: a host's system dynamics study (scenarios over time with P10–P90 bands, KPIs bound to a stock and flow model, evidence for each value) drawn as one `Figure` with a time cursor: `study::compare` for one KPI in every scenario with the part of the model it depends on, `study::treatment` for a card of each of 16 concepts of complexity, `study::overview` for a sheet of cards. A card shows its standing; its claims, notes and source, and the comparison's other KPIs, peaks and deadline test, are in `Figure::details`. Two examples, `study::licensing` and `study::reservoir`. ADR-039 describes it.

### Changed

- A stock and flow diagram accepts material that goes from one flow to another, a branch of the pipe. It refused it.

### Fixed

- In a linked diagram, an element that lacks a value or link its type needs no longer leaves the whole figure undrawn. The rest is drawn, the element is a dashed box under it that can be selected and completed, and `Figure::notes` says what it lacks. `linked::build` returns that figure where it returned an error. This applies to the 21 types with note 4 in `EDITING.md`.
- `linked::drag` proposes the negative value when a point is dragged below zero in a line chart that has negative values. It proposed 0.
- Treemap parts with the same group and label get a `Block::id` each, and in a linked treemap each shows its own element. The first part keeps the id it had; the next ones end in `#2`, `#3`.
- `matrix::MatrixData::step` stays where it is in a matrix with no rows or no columns. It panicked.
- Relationships between the same two nodes no longer lie on one line when they point opposite ways, or after one of the nodes is moved (`layout`, `edit::Moves::apply`, impact view). Relationships that all point the same way are drawn where they were.
- A stock and flow diagram whose material returns to an earlier stock (rework) is laid out from left to right with the return over the top. The cycle pushed its elements far to the right.
- An auxiliary that is influenced and influences nothing is drawn right of what sets it. It was in the first column, with its arrow against the reading direction.

## 0.2.0

### Breaking

- `architecture::Notation` has a new variant, `StockFlow`, and `Notation::ALL` has 51 entries instead of 50. A `match` that lists every notation needs an arm for it. Nothing else in the public API changed or was removed, and saved diagrams stay valid.

### Added

- The stock and flow diagram (key `stock-flow`): stocks, flows, clouds and auxiliaries from an `architecture::Landscape`, with the example `models::town_population`. The crate now draws 53 diagram types.
- Documentation of every public item. The crate documentation sets out the API in five areas (diagram input, layout, rendering adapters, interaction and editing) and says what counts as a breaking change.
- `EDITING.md`, which says for each diagram type what can be navigated, edited, saved and undone.

### Known limits

- `linked::drag` proposes 0 when a negative line chart point is dragged.
- Two treemap parts with the same group and label get the same `Block::id`.
- `matrix::MatrixData::step` panics on a matrix with no rows. `MatrixData::check` refuses such a matrix.
- In a linked diagram, a new element that lacks a value or link its type needs leaves the whole figure undrawn. `EDITING.md` lists the types.

## 0.1.1 (2026-12-19)

- README, gallery of all diagram types and crate documentation. No API change.

## 0.1.0 (2026-12-11)

- First release.
