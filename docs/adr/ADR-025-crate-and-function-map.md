# ADR-025: Crate and function map

- **ID:** ADR-025
- **Date:** 2026-12-05
- **Last reviewed revision:** DigitalRust `main` at 9d8dc4b
- **Owner/approver:** repository owner; the capability was requested by the owner (#176, #178), the
  contract, command and dependency below are proposed for review
- **Decision status:** Proposed; owner review pending
- **Implementation status:** Partial: the generator (`cargo xtask crate-map`) is implemented and
  generates `docs/crate-map.json` for this workspace; the view is not part of this record's
  implementation
- **Related:** ADR-001 (Dafrion owns generation), ADR-014 (Dionysus, Rune), ADR-016 (analysis stays
  outside the runtime); issues [#176](https://github.com/FreeTAKTeam/DigitalRust/issues/176),
  [#177](https://github.com/FreeTAKTeam/DigitalRust/issues/177),
  [#178](https://github.com/FreeTAKTeam/DigitalRust/issues/178)

## Requirement and source

Dafrion keeps a crate map of its Core workspace, made by a Python script from `cargo metadata` and a
hand-edited placement table. #176 ports it to Rust so DigitalRust and generated applications can
use it on any Cargo workspace; Dafrion Studio runs it against Dafrion's Core workspace from a
DigitalRust checkout. #178 extends it to application components (DAF `dApplicationComponent`, one
per crate) and the application functions each provides (DAF `dApplicationFunction`), so a capability
spread over several crates becomes visible.

## Problem and constraints

- The map must work on any Cargo workspace, without building or running it.
- Layers, groups, logical names and function grouping are architectural judgement: they are read
  from a checked-in file, not invented by the generator.
- A map that silently drifts from the code is worse than none: placement and source must agree, or
  nothing is written.
- No runtime crate may depend on the tool; the portable core and wire contracts are unchanged.

## Options

1. Keep Dafrion's Python script. Not usable from a DigitalRust checkout without Python; no function
   level.
2. Use the `cargo_metadata` crate and rust-analyzer's crates for exact name resolution. Exact, but a
   large new dependency tree for a development tool.
3. **An `xtask` command**: `cargo metadata` parsed with `serde_json` (already a dependency), library
   source parsed as data with `syn` (already in the lockfile), and a simple path resolution whose
   limits are stated.

## Decision (proposed)

Option 3.

- `cargo xtask crate-map [--workspace <dir>] [--placement <file>] [--out <file>]`. Defaults: this
  repository, and `docs/crate-map.placement.json` and `docs/crate-map.json` in the workspace. It runs
  `cargo metadata --no-deps --format-version 1 --offline` in the workspace and records the commit
  (`git rev-parse HEAD`, or `""` outside a git checkout). It is a development tool in `xtask`,
  outside the runtime; nothing at run time reads the map.
- **Placement file** (input, hand-edited JSON): `workspace`, then layers (drawing order, top band
  first) → groups → crates, each with `logical`, `purpose` and optional `functions` (`id`, `name`,
  `purpose`, `paths`: Rust paths relative to the crate root, a module or an item).
- **Map** (output, `digitalrust.crate-map/1`): `schema`, `workspace`, `commit`, `layers` (ids, names,
  crate names), and `crates` sorted by name, each with `logical`, `purpose`, `layer`, `group`,
  `dependencies` (normal dependencies on workspace members only), `binaries`, and `functions`
  (`id` = `<crate>::<placement id>`, `name`, `purpose`, `paths` of `{path, file}`, `uses`). `uses`
  point the same way as crate dependencies (user → used) and are derived from source: code backing
  one function refers, by `use` or a qualified path, to code backing another, within the crate or
  along an existing workspace dependency. Dependents are not stored; a view derives them. Output is
  serde_json pretty-printed (keys in serde_json's sorted order) with a trailing newline, and is not
  rewritten when only `commit` would change.
- **Validation** (nothing written, each offender named): a workspace crate with no placement, a
  placement naming a crate not in the workspace, a crate placed twice; a function path that does not
  exist in the source; a public module (reachable from `lib.rs` through `pub mod`) that no function
  claims; a function id used twice in a crate. Binary-only crates need no functions.
- **Source analysis:** `mod foo;` is followed to `foo.rs` or `foo/mod.rs`, `#[path]` is honoured,
  `#[cfg(test)]` items are skipped. A reference is mapped to the most specific backing path (an
  item before its module, a module before its ancestor). Not done: macro expansion, glob imports,
  re-exports beyond one level, `#[cfg]` other than `cfg(test)`. The map is therefore an
  approximation from source, not proof of every dependency.
- **Dependency:** `syn` 2.0.119 becomes a direct dependency of `xtask` only, pinned to the locked
  version, with `default-features = false` and the features `full`, `parsing` and `visit`. It was
  already in `Cargo.lock` (through other crates), so the lockfile gains no crate. This needs owner
  approval.
- **View:** `dionysus_visualization::crate_map` reads the map (`CrateMap::from_json`), derives
  dependents and the neighbours of a crate or function, and turns map, deep view and selection into a
  nested ArchitectureCanvas `Figure`; the Rune `dionysus_ui_rune::crate_map_view` (`CrateMapView`,
  `HasCrateMapView`, `view`) draws it with the function deep view switch and side panel, so Dafrion
  Studio can embed it. No second rendering engine. It adds `serde` (derive) and `serde_json` as direct
  dependencies of `dionysus-visualization` (already locked through `digitalrust-view`; no new crate):
  needs owner approval. Status recorded under ADR-014 (2026-12-05).
  The map fills its canvas rather than running down it (`crate_map::{fill, Layout}`): of a few
  crate-column widths and, in deep view, function-column counts (functions sit side by side inside
  their crate's card), it draws the one that fits the canvas at the largest zoom, and chooses again
  when the canvas is resized or deep view changes (`CrateMapView::resize`). A layer is at least
  three crate columns wide (`Layout::NARROW`). Crates are DAF application components and functions
  DAF application functions (`crate_map::{CRATE_TYPE, FUNCTION_TYPE}`): each card says its stereotype
  («Application Component») and shows its DAF 7 icon as an ADR-024 decorator, both on by default
  and each switchable (`CrateMapView::set_decorators`, `stereotypes_switch`, `decorators_switch`).
  A selection draws one line to each neighbour in its
  tone and fades the cards outside it (`Wire`s keyed in `Figure::reach`; the Rune and SVG painters
  colour such wires, and the Rune painter fades unreached nodes whenever a figure has a reach).
  A host can place the parts itself: `crate_map_view::{canvas, details, deep_switch}` (Dafrion
  Studio puts the tools in its tab row, deep view in its settings and the details in its inspector).
- **Twin components:** a placement crate may name its twin's application component by IRI
  (`"component"`, copied to the map); `CrateMap::link_components` links the others by name to
  the twin's `dApplicationComponent`s, as Dafrion's Rust importer names one per Cargo package
  (`urn:dafrion:rust:component:{repository}:{package}`). A name two components share links
  neither. The map JSON gains the optional `component` key; everything else is unchanged.

## Consequences

- One generator for DigitalRust, Dafrion and generated applications; Python is no longer needed.
- The placement file must be kept with the code: a new public module or a removed path fails the
  command until the placement is updated.
- `uses` can miss references made only inside macros or through glob imports, and can include a
  reference that a `#[cfg]` would exclude.

## Not yet

- A CI step that runs the command and fails on a stale map.
- Owner approval of the contract and of `syn` as a direct `xtask` dependency.

## Acceptance

- `xtask/tests/crate_map.rs` on the fixture workspace `xtask/tests/fixtures/workspace`: normal
  workspace dependencies kept and dev and build dependencies left out; binaries; missing, stale and
  duplicate placement fail, name each crate and write nothing; a second run leaves the bytes and
  modification time unchanged; functions carry their paths and files; `uses` across and within
  crates, including one capability (agent runs) spread over three crates; a stale path, an unclaimed
  module and a duplicate function id fail and write nothing.
- `cargo xtask crate-map` passes on this workspace and `docs/crate-map.json` is generated from
  `docs/crate-map.placement.json`.

## Change history

- 2026-12-05: Proposed with the generator (#176, generator half of #178).
- 2026-12-05: The view fills its canvas (layout chosen per canvas size, functions in columns) and
  draws crates and functions with their DAF stereotypes and ADR-024 decorators, each switchable;
  Dafrion Studio offers both switches in the map's settings. No new dependency or wire change.
- 2026-12-11: Added the proposed simulation crates and GroundSim to the existing placement and regenerated the map; the map contract and generator are unchanged (ADR-027).
- 2026-12-16: Added `digitalrust-simulation-c2sim` (ADR-028, ADR-031) to the placement, together with the previously unplaced `digitalrust-simulation-hybrid` and GroundSim's public modules, without which the generator refused to write; regenerated the map. The map contract and generator are unchanged.
- 2026-12-16: Removed the `groundsim` placement (GroundSim moved to r3akt-simmanager, ADR-031) and regenerated the map. Contract and generator unchanged.
- 2026-12-18: Removed the `simulation` area (five crates) from the placement after they moved to dafrion-sim (ADR-032) and regenerated the map; the map contract and generator are unchanged.
