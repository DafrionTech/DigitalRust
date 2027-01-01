# dionysus-visualization

Renderer-independent diagram data and interaction algorithms for the [Dionysus UI Kit](https://github.com/DafrionTech/DigitalRust/blob/main/docs/Dionysus_UI_Kit_Specification.md), part of [DigitalRust](https://github.com/DafrionTech/DigitalRust).

The crate turns your data into diagrams that any renderer can paint. It lays out graphs, hit-tests and selects, zooms and pans, and builds 53 diagram types as display lists: 51 catalogue notations and two class diagram styles. It also writes every figure as SVG. It contains no drawing or windowing code. DigitalRust's native Rune client paints these display lists, and so can your own renderer.

| Flowchart | Wardley map | Deployment |
|---|---|---|
| ![Flowchart](https://raw.githubusercontent.com/DafrionTech/DigitalRust/main/clients/dionysus-ui-rune/evidence/catalogue/flowchart.png) | ![Wardley map](https://raw.githubusercontent.com/DafrionTech/DigitalRust/main/clients/dionysus-ui-rune/evidence/catalogue/wardley.png) | ![Deployment diagram](https://raw.githubusercontent.com/DafrionTech/DigitalRust/main/clients/dionysus-ui-rune/evidence/architecture/deployment.png) |

The [gallery](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md) shows all 53 types and the interactive views.

## Install

```toml
[dependencies]
dionysus-visualization = "0.2"
```

The minimum supported Rust version is 1.88. Dependencies: `digitalrust-core` and `digitalrust-view` 0.1 (DigitalRust's model descriptors and shared layered layout), `serde` and `serde_json`. The crate forbids `unsafe` code.

## Use

Lay out a graph and handle a click:

```rust
use dionysus_visualization::{Item, Selection, Viewport, fixtures, layout};

let graph = fixtures::small();
let placed = layout(&graph);
let view = Viewport::fit((800.0, 600.0), &placed.bounds);
let mut selection = Selection::default();
let pressed = selection.press(&placed, &view, view.to_screen(placed.nodes[0].center()));
assert_eq!(pressed, Some(Item::Node(0)));
```

Build a catalogue diagram and write it as SVG:

```rust
use dionysus_visualization::architecture::{Notation, svg};
use dionysus_visualization::models::example;

let figure = example(Notation::Flowchart).expect("every notation has an example");
std::fs::write("flowchart.svg", svg(&figure)).unwrap();
```

Your own data goes in through each family's typed snapshot: `flow::Flow` for flowcharts, swimlanes, process, data flow and state machines, `planning` for timelines and Gantt charts, `charts` for data charts, `class::ClassModel` for class and entity–relationship diagrams, and `Graph::from_model` for a DAF model. The [API documentation](https://docs.rs/dionysus-visualization) describes every public item and sets out the API by area: diagram input, layout, rendering adapters, interaction and editing.

A standalone project that uses this crate from crates.io is in [`examples/dionysus-svg`](https://github.com/DafrionTech/DigitalRust/tree/main/examples/dionysus-svg).

## What it does

- **Graphs and class models:** deterministic layered layout, edge routing with parallel edges spread apart, ports, UML markers, edge labels placed clear of nodes and other labels, and an inspector's property rows.
- **Interaction:** hit-testing, single and multiple selection, keyboard navigation, and a zoom and pan viewport that keeps the diagram in view.
- **Editing:** presentation edits stay local. Semantic changes are typed proposals that your host accepts, refuses or reports as stale, and undo is the inverse proposal. The class model and ArchitectureCanvas edit this way, and `editing::DiagramEditor` gives catalogue diagrams linked to model elements one editing interface (ADR-023). The [editing matrix](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/crates/dionysus-visualization/EDITING.md) says what each type supports and what is partial or read-only.
- **Catalogue:** 51 notations across structure and architecture, models and dependencies, flow and process, hierarchy and sets, planning and time, data charts, and strategy and spatial. Each figure reports in `notes` where it exceeds its notation's budget or left something out.
- **Views:** GalaxyView for large graphs, ImpactView for dependency traversal and comparison, SemanticCompass for moving from element to element along their relationships, MatrixView, and the crate map.
- **Situational awareness:** a map camera that needs no map engine and no network, and a team's picture put in order: calls for help first, then where everyone is and how old each report is. No map data is included.

## Limitations

- No renderer is published. The Rune client that draws these display lists, with keyboard access, themes and the screen-reader tree, is in the DigitalRust repository but not on crates.io, because it depends on a pinned Rune revision and its forks.
- A figure built from a plain snapshot is read-only. Editing needs a diagram linked to model elements and a host that answers proposals. Text widths are estimated, not measured.
- The layout adds no dummy nodes, so an edge that skips a layer may pass under a node. Past 2,000 nodes or 10,000 edges, `layout` places every node at the origin.
- The client kit is not certified. Its [certification sheet](https://github.com/DafrionTech/DigitalRust/blob/main/docs/certification/Dionysus_DUK.md) lists the open rows, including a screen-reader run and a design review.

## Performance

[Benchmarks](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/BENCHMARKS.md) of layout, SVG writing, hit-testing and memory at up to 2,000 nodes, with the command that repeats them. They do not measure frame times in a window.

## Versioning

The public API is a semver commitment ([ADR-026](https://github.com/DafrionTech/DigitalRust/blob/main/docs/adr/README.md)). While the version is 0.x, a breaking change comes only with a new minor version. `digitalrust-core` and `digitalrust-view` are public dependencies and follow the same rule. The [changelog](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/crates/dionysus-visualization/CHANGELOG.md) lists what each release changed.

## Build from the repository

The crate lives in the Rune client's Cargo workspace. From the repository root:

```bash
cargo test --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization --example catalogue_svg -- catalogue-svg
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example diagram_catalogue
```

The second command writes all 51 catalogue examples as SVG. The third opens the catalogue in the Rune client; add `-- --scene KEY --snap out.png` to capture one type headless.

## License

[Eclipse Public License 2.0](LICENSE).
