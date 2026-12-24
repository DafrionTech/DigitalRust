# Changelog

Releases of `dionysus-visualization` on crates.io. While the version is 0.x, a breaking change comes only with a new minor version (ADR-026).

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
