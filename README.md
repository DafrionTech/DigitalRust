# DigitalRust

<p align="center">
  <img src="docs/brand/digitalrust-logo.svg" alt="DigitalRust logo: a blue D and an orange R joined by a circuit trace" height="160">
  &nbsp;&nbsp;
  <img src="docs/brand/digitalrust-icon.svg" alt="DigitalRust app icon: a blue D crossed by a trace ending in an orange node" height="160">
</p>

DigitalRust provides Rust infrastructure for both sides of a model-generated application. The native client implements Dionysus and the server implements Aphrodites 3.0. Both specifications are published in the [Digital Architecture Framework (DAF) repository][daf].

## Project structure

| Side | Specification | What DigitalRust provides |
|---|---|---|
| Client | [Dionysus 1.0][dionysus] | The Dionysus UI Kit renders model-defined views with Rune, manages navigation and client state, and calls the server's public operations. |
| Server | [Aphrodites 3.0][aphrodites] | The server runtime dispatches typed operations, enforces permissions, applies business rules, and manages persistence and events. |

![DigitalRust architecture. A native Dionysus client with Rune views calls an Aphrodites server component over HTTP with JSON.](docs/architecture/project-structure.png)

### From DAF model to running application

The DAF model defines the application's entities, relationships, operations, and views. Dafrion owns the generator and uses the same model to produce client and server code and descriptors. DigitalRust supplies the runtime infrastructure that the generated applications use. [Dafrion generator][dafrion]

The server can run as a standalone generated application, embed in a twin host, or run inside an R3AKT server. Standalone deployments can use the isolated SeaORM SQLite adapter. Embedded consumers own their runtime and storage adapters. [Server implementation specification](docs/DigitalRust_Implementation_Specification.md)

### A request from the client

A generated view invokes a public operation through the client HTTP transport. Axum hands the request to the dispatcher, which checks permissions and runs the operation and its rules within a unit of work. A successful write commits state and staged outbox entries together, and the client receives the operation's outcome.

![Sequence diagram of a successful write from the Dionysus client through Axum to the Aphrodites dispatcher and Store. The dispatcher applies rules, validates and commits before the outcome returns to the client.](docs/architecture/write-request.png)

## Implementation status

The standalone SQLite persistence adapter uses SeaORM. Its runnable Filmology example stores the required release date and optional premiere date in distinct relationships. Filmology's nine entity types and five relationships run on the descriptor-driven model (`digitalrust-core::graph`). Each request is one unit of work through the `Store` contract (`digitalrust-runtime::persistence`): in memory, or on SQLite through `GraphStore`, which maps any model's descriptors to tables, role columns and join tables. Requests run through the dispatcher (`digitalrust-runtime::dispatcher`) with typed operations, action keys and production rules (`digitalrust-runtime::rules`). They are served over HTTP with a generated OpenAPI description (`digitalrust-axum`). All 20 Filmology scenario steps pass over HTTP, against the Aphrodites references pinned in `crates/digitalrust-conformance/aphrodites`.

Step 2 is built: components installed, listed and removed while others serve (`ComponentManager`), manifests checked, action keys and references across components, events staged with a request and published only after commit, an outbox relayed between machines at least once with repeats recognised, typed settings with secrets redacted, and the access filter. Customer Inquiry and Policy Inquiry run side by side over HTTP (`/components/{id}/operations/{name}`), and the Policy Inquiry scenario passes. Calls and events also travel between processes over HTTP (`digitalrust-host::remote`): events as CloudEvents to `POST /events`, resent by `relay_every` until acknowledged, repeats recognised after a restart, and described at `GET /asyncapi.json`. Reticulum is not wired yet.

Step 3 is built: a manifest's binding is read, a component whose binding is missing or invalid runs unbound and says so, and a running instance states its component, version, build and manifest digests, deployment and instance (`GET /components/{id}/identity`). Digests are RFC 8785 and SHA-256 (`digitalrust-codecs::digest`), checked against the schemas' known answers. Every entity type also gets a generated `list_<type>` operation that finds by value, by related entity and by a related entity's value.

The Rune client covers Dionysus steps 1 to 4: Show, Work, Navigate and Stay current, and DUK Phase 5, visual certification: four themes with checked contrast, run-time theme switching, reduced motion, a gallery (`dionysus-gallery`) and reference screenshots with a regression check (`clients/dionysus-ui-rune/EVIDENCE.md`).

Step 4 is built: each execution is counted under its one outcome (`runtime::reporting::Metered`), and closing a period gives measure reports, which travel as events through the outbox. `digitalrust-host::twin::TwinHost` delivers them to the twin host as CloudEvents JSON (`codecs::evidence`), keeps them while the host is unreachable, and reads each receipt back. Lifecycle reports and corrections are made too. The Customer Inquiry T1 scenario runs end to end against a mock twin host; the existing twin host's real routes and credentials are not wired yet.

Step 5 is built: a change package is read (`codecs::package`) and checked five ways before it is applied (`runtime::change::ChangeEngine`): the proof, the approval digest, the component, manifest and expected revision, validity, and what the manifest's `control` allows. Settings change live (`LiveSettings`), whole or not at all and at most once, under one revision per component, and every package gives a change report. `POST /components/{id}/changes` takes packages (`digitalrust_axum::change_handler`). The Customer Inquiry T2 scenario runs over HTTP: the reference's own package sets `Retry-After` to 30. The proof is the schemas' example HMAC; the real signature is undecided.

Step 6 is built: a rule listed in the manifest's `control.rules` can be changed at run time by a class L2 package, checked like a setting change and moving the same revision. DigitalRust writes rule content as JSON (`{"if": [...], "set": {...}}`, see `runtime::rule_change`); new content must stay within what the rule may read and change. Step 7 is built: a class L3 package replaces a component by a verified build from the host's artifact store (`host::installation`), keeping its data, settings, rule contents and revision, and falling back to the old build when the new one fails to start. The Customer Inquiry T3 scenario runs over HTTP. Replacement runs in process; the specification's supervised-process design is not built yet.

The Rune client also includes the `dionysus-visualization` diagram engine (DUK Phase 6), and every aggregation widget offers a selection among all existing candidates and the creation of a new element, from either end. The plan is in [docs/DigitalRust_Implementation_Specification.md](docs/DigitalRust_Implementation_Specification.md).

Concepts coordinated by declarative synchronization rules also work. They are described in [docs/Concepts_and_Synchronization.md](docs/Concepts_and_Synchronization.md).

Simulation libraries are built too: engine-independent simulation contracts and a layered, C2SIM-aligned metamodel ([ADR-027](docs/adr/ADR-027-simulation.md), [ADR-028](docs/adr/ADR-028-c2sim-metamodel.md)), a krABMaga scheduling adapter, a Fabric journal publisher, and hybrid System Dynamics and agent-based simulation with experiment templates, runs and analysis ([ADR-029](docs/adr/ADR-029-hybrid-simulation.md)). They are tested offline; nothing is operationally qualified. The SimManager application and GroundSim moved to [FreeTAKTeam/r3akt-simmanager](https://github.com/FreeTAKTeam/r3akt-simmanager) on 16 December 2026 ([ADR-031](docs/adr/ADR-031-simmanager-repository.md)), which uses these crates by git revision.

**Certification (29 November 2026, re-reviewed).** Steps 1, 6 and 7 are compliant. Steps 4 and 5 are not certified: nothing fails, and rules that need the twin host are unchecked. Step 2 fails on 2.10 (no component declares its event types) and Step 3 on 3.3 (a mismatched build is refused, not warned about). The client kit is not compliant. Each sheet names the rules still failing or unchecked, and what closes them: [docs/certification](docs/certification/README.md). The framework states level C, which needs Step 2. These verdicts come from the reviews of 28 and 29 November 2026; changes merged since then have not been re-reviewed ([#38](https://github.com/DafrionTech/DigitalRust/issues/38)).

## Published crates

`digitalrust-core`, `digitalrust-view` and [`dionysus-visualization`](clients/dionysus-ui-rune/crates/dionysus-visualization) 0.1.0 are on crates.io ([ADR-026](docs/adr/README.md)). `dionysus-visualization` is Dionysus's renderer-independent diagram engine: layout, hit-testing, selection, zoom and pan, and 52 diagram types as display lists and SVG. Its [README](clients/dionysus-ui-rune/crates/dionysus-visualization/README.md) covers installation and limitations, and its [gallery](clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md) shows every type. [`examples/dionysus-svg`](examples/dionysus-svg) is a standalone project that uses it from crates.io. The other crates and the Rune client are not published.

## Architecture decisions

See the [Architecture Decision Register](docs/adr/README.md) for adopted, proposed and deferred choices, implementation status, evidence and linked issues. Contributors and coding agents must follow the [maintenance instructions](AGENTS.md) and update affected decisions in the same pull request.

## Repository layout

![Nested diagram grouping DigitalRust crates by role. The Dionysus client contains the client contracts, runtime, HTTP transport, Rune renderer, theme and visualization crates. The Aphrodites server contains the HTTP adapter, runtime, host, SQLite adapter and conformance runner. Core, codecs and diagram view state are shared crates.](docs/architecture/crates-and-components.png)

### Server and shared crates

| Crate | Holds | Depends on |
|---|---|---|
| `digitalrust-core` | Identifiers, entity and relationship descriptors, operations and their endings, action keys, rule declarations, validation, events, the manifest's component part, the clock, the concept contract and synchronization rules | nothing outside Rust (minimum Rust 1.85) |
| `digitalrust-runtime` | The dispatcher, persistence and the outbox, rules, events, configuration, network routing, component management, the access filter, the synchronization engine | `digitalrust-core` |
| `digitalrust-axum` | The HTTP adapter (minimum Rust 1.88) | `digitalrust-runtime` |
| `digitalrust-host` | Server assembly and Main, files, telemetry, security, installation | `digitalrust-runtime` |
| `digitalrust-codecs` | Codec registry, the JSON codec, CloudEvents and AsyncAPI, the manifest reader | `digitalrust-core` |
| `digitalrust-conformance` | The Aphrodites conformance runner | `digitalrust-runtime` |
| `digitalrust-view` | Diagram views of model elements: occurrences that refer to model elements by IRI, geometry, presentation, diagram definition and view state, layered layout; compatible with Dafrion's saved views (ADR-023) | `oxiri`, `serde`, `thiserror` (minimum Rust 1.85) |

### Simulation crates

| Crate | Holds | Depends on |
|---|---|---|
| `digitalrust-simulation` | Engine-independent simulation contracts, the metamodel schema and validator, `Metamodel::compose` (ADR-027, ADR-028) | `serde`, `serde_json` |
| `digitalrust-simulation-c2sim` | The C2SIM-aligned Core and SMX metamodel layers, shipped as data for `Metamodel::compose` (ADR-028); not SISO C2SIM certification | nothing outside Rust |
| `digitalrust-simulation-krabmaga` | krABMaga scheduling adapter; no krABMaga types cross the simulation interface | `digitalrust-simulation`, `krabmaga` |
| `digitalrust-simulation-fabric` | Publishes simulation events to an isolated Fabric broker journal | `digitalrust-simulation`, `r3akt-event-broker` |
| `digitalrust-simulation-hybrid` | Hybrid System Dynamics (Simlin) and agent-based simulation coordinator, experiment templates, runs and analysis (ADR-029, ADR-030) | `digitalrust-simulation`, `simlin-engine`, `sha2` |

Each module's first line names its component and the Aphrodites rules it serves. Phase 4 components (service management, health, translation, other codecs, federation, provisioning) get a module when a consumer needs them. Storage and broker adapters for an existing product are built in that product's own workspace, not here.

### Client crates

| Path | Responsibility |
|---|---|
| [`digitalrust-client-core`](crates/digitalrust-client-core) | Renderer-independent client contracts, views, and operations |
| [`digitalrust-client-runtime`](crates/digitalrust-client-runtime) | Client state and navigation |
| [`digitalrust-client-http`](crates/digitalrust-client-http) | HTTP transport for public server operations |
| [`clients/dionysus-ui-rune`](clients/dionysus-ui-rune) | Native Rune renderer, themes, and diagram engine in a separate Cargo workspace |
| [`dionysus-visualization`](clients/dionysus-ui-rune/crates/dionysus-visualization) | Renderer-independent diagram data and interaction algorithms, in the Rune workspace; published on crates.io |
| [`dionysus-theme`](clients/dionysus-ui-rune/crates/dionysus-theme) | The design system without a renderer: colour, geometry, density and motion tokens per theme, and their contrast checks; in the Rune workspace |

See the proposed [Dionysus UI Kit implementation specification](docs/Dionysus_UI_Kit_Specification.md) and the [client certification sheet](docs/certification/Dionysus_DUK.md). Rune is the primary renderer. GPUI + GPUI Kit is deferred.

## Build

```bash
cargo build --workspace
```

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Check that the portable crates still build at their minimum Rust version:

```bash
cargo +1.85 check -p digitalrust-core -p digitalrust-codecs -p digitalrust-view
```

### Standalone SQLite persistence

The [SeaORM adapter](adapters/seaorm-sqlite) has its own Cargo workspace and lockfile. This keeps its native SQLite dependency out of embedded applications. Generated repositories run their entity operations inside one `SqliteStore::transaction` callback per request. The example bootstraps a fresh database for the two date roles.

```bash
cargo run --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_dates
cargo test --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets
```

The Filmology HTTP host takes typed settings as `name=value` arguments (`digitalrust_host::serving`). A setting that does not work stops the start, with a message naming it. Ctrl-C or SIGTERM gives requests in flight up to 30 seconds to finish before it exits.

```bash
cargo run --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_http -- database='sqlite://filmology.db?mode=rwc' address=127.0.0.1:8080
```

### Dionysus diagram engine

`dionysus-visualization` lives in the Rune client's workspace. The external example builds it from crates.io instead.

```bash
cargo test --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization
cargo run --locked --manifest-path examples/dionysus-svg/Cargo.toml -- out
```

### Regenerate the architecture screenshots

The [Rune example](clients/dionysus-ui-rune/examples/readme_architecture.rs) captures all three diagrams in the Dafrion light theme. Run these commands from the repository root.

```bash
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --snap docs/architecture/project-structure.png
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --scene request --size 800x540 --snap docs/architecture/write-request.png
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --scene crates --size 896x688 --snap docs/architecture/crates-and-components.png
```

## License

[Eclipse Public License 2.0](LICENSE).

[daf]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework
[dionysus]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Dionysus/Dionysus_1_Specification.md
[aphrodites]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Aphrodites/Aphrodites_3_Specification.md
[dafrion]: https://github.com/FreeTAKTeam/Dafrion
