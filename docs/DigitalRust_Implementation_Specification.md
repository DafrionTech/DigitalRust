# DigitalRust implementation specification

**Review draft 0.7 · 31 December 2026**  
**Baseline** · Aphrodites 3.0 testing release, DAF 7.0.0 Beta 7, repository commit `e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c`.

DigitalRust is a Rust framework intended to conform to Aphrodites 3.0. A developer writes a component once. It then runs in three settings: as a standalone generated application, embedded in a twin host, or inside an R3AKT server.

Aphrodites says what a framework must do, in 64 rules over seven steps, plus six rules for the generator. It does not say which parts a framework is built from. This document adds that: the framework's logical components, the order in which to build them, and the Rust choices behind them. Where it repeats nothing, it points to the Aphrodites rule. When a rule fails a test, record the failure against the rule before changing the design. [Aphrodites 3.0][spec]

**Changes from 0.6.** The status table below, the names in §3 and the storage and dispatcher notes now match the code at `438af68`. No design decision changed.

**Changes from 0.5.** SeaORM is the ORM for the standalone SQLite target. The first executable mapping covers Filmology’s two date roles (§4). Embedded consumers keep their own storage adapters.

**Open for the owner.** Three working proposals:
- Certify the server first. Mobile and edge products may use the portable crates without certification.
- After Filmology, adopt DigitalRust in a generated Customer Inquiry, in one operation of the twin host, and in one Reticulum Community Hub (RCH) operation.
- Start with HTTP on Axum, with SQLite for the standalone application, and with RCH's existing Reticulum adapter for the mesh.

**Status at `438af68`.** Built means code and tests are here. It is not certification, and no level is certified: see the [certification index](certification/README.md).

| Part | Built | Not built or not shown |
|---|---|---|
| Step 1 | All of it, in memory and on SQLite | Generated Filmology (§6) |
| Step 2 | Components, calls and events between processes over HTTP, settings, access | Mesh ([#35](https://github.com/DafrionTech/DigitalRust/issues/35)); event types declared by every component |
| Step 3 | Binding, identity, digests | A generated binding ([#31](https://github.com/DafrionTech/DigitalRust/issues/31)); running unbound on a mismatched build |
| Step 4 | Measures, reports, delivery to a mock twin host, optional traces | The real twin host ([#32](https://github.com/DafrionTech/DigitalRust/issues/32)) |
| Step 5 | Checked change packages, live settings | The real signature and trust ([#33](https://github.com/DafrionTech/DigitalRust/issues/33)) |
| Step 6 | Rule changes | — |
| Step 7 | Replacement in process | A supervised process ([#34](https://github.com/DafrionTech/DigitalRust/issues/34)) |
| Generator | Nothing in this repository | The whole gate of §6 ([#31](https://github.com/DafrionTech/DigitalRust/issues/31)) |

No program in this repository wires steps 4 to 7 together; tests do.

## 1. Build order

### Step 1: Run Filmology

Filmology is the reference application: movies, their posters, dates and director. Creating one movie exercises identity, defaults, validation, rules and storage in one request. [Filmology rev. 2][film]

1. Pin the Aphrodites commit, the three references, the Step 1 certification sheet and the schema vectors in the conformance suite.
2. Build Filmology's nine entity types and five relationships in memory. Show these behaviours:
   - `releaseDate` and `premiereDate` are separate roles.
   - Creating a movie gives it a default poster, release date and director where none is supplied. The premiere date is optional.
   - IDs are stable before anything is stored.
   - An invalid change is refused in memory and leaves the entity unchanged.
3. Add the SQLite adapter and the storage operations of rule 1.8, one transaction per request (1.9). Inject store faults. When the director reference is invalid, the movie and its poster roll back together.
4. Add the dispatcher (§2) and serve Filmology over HTTP. Run the cross-controller action key and both production rules.

**Done when** the whole Step 1 certification sheet passes: the 20 actions, the short runs, the reviewer checks and the source inspections, all 22 rows shown. A failed row means noncompliant. An unchecked row with no failure means uncertified. A hand-written Filmology is enough for this step. The generated one waits for the generator gate (§6). [Step 1 sheet][cert]

Notes for the implementer:
- **Types.** Generated concrete types share descriptors. Only concrete types have constructors.
- **Defaults.** Required children and related defaults are created with the entity, with valid values, when the same component owns them. A default owned by another component is still open in Aphrodites (§15, decision 11), so DigitalRust does not generate one.
- **Value references.** A value reference such as `Movie.directorName` reads through its relationship and has no setter.
- **Rules.** Production rules are typed conditions and assignments. The first evaluator needs comparisons, reads through relationships and the string building Filmology uses. A rule reads and changes only the entities it declares (1.16). All assignments of one firing apply, or none do (1.19).
- **Action 20.** DigitalRust also rolls back the change that triggered the rule. This is a DigitalRust choice, recorded on the sheet.

### Step 2: Operate Policy Inquiry beside Customer Inquiry

Step 2 adds the following:
- Installing and removing components while the others keep serving.
- Routing between components through public operations.
- Events: delivered after commit, isolated when a subscriber fails, and sent across machines.
- Settings checked at start, with secrets redacted.
- The access filter.

The rules are 2.1–2.14. [Policy Inquiry][policy]

Two distinctions matter. A component whose **component part** is invalid, or that needs more than the framework offers, is refused (2.2). A missing or invalid **binding** is a Step 3 matter, and the component still runs, unbound (3.3).

**Done when** the seven Policy Inquiry actions and all eight Step 2 reviewer checks pass, including:
- With the Customer owner stopped, Policy answers `holder_unavailable` (503). After a restore it shows the current data.
- An invalid component part is refused, and none of its routes appear.
- An event is suppressed after a rollback.
- A failing subscriber is warned about and does not affect the others.
- An event sent from one machine reaches a subscriber on another, and a repeat is recognised.
- A component with no permissions configured is listed as unrestricted.

This reaches level **C**, the first certifiable level. A component's `needs.level` is the minimum it requires. The framework states the highest step it has demonstrated, never more.

## 2. How a request runs

The dispatcher runs every request in this order:

1. Resolve the operation, then decode and check the input (1.13).
2. Check the caller's permission. From Step 2 this is the access filter (2.13). At Step 1 every operation is allowed.
3. Open the unit of work.
4. Run the method and its action sequence (1.15). They stage changes and events.
5. Evaluate the rules on the staged changes. Every construction or change, including those made by rules, is checked in memory before the next action or rule can see it (1.3, 1.19).
6. Commit the changes, and an outbox row for each event, in one transaction (1.9). On any failure, roll back and discard the staged events.
7. Publish the events only after the commit succeeds (2.7), to subscribers by type. A failing subscriber is isolated, and the framework warns (2.8). Across machines, the outbox row is relayed at least once, keeping the event's source and ID, so the receiver can recognise a repeat (2.9, 2.10).
8. Translate the result, refusal or failure for the interface (1.14, 1.22).

Event staging, outbox rows and publication begin at Step 2. A method can stage changes and events. It cannot commit, skip validation or send anything on a network itself. Until a separate decision is tested, a request commits changes to its own component's entities only. A reference to another component's entity holds the owner ID and the entity ID, and is read through the owner's public operation (2.14). If the owner cannot be reached, that is a failure, never "not found".

**No ZManager.** DigitalPy split this work into a Subject, routing workers and an Integration Manager, joined by ZeroMQ. Rust does not need that split:
- Tokio schedules the work.
- Tower layers bound admission. Excess work is turned away as unavailable (HTTP 503) before it becomes an operation.
- The dispatcher routes the request, and the reply is the request's own future.

**Design consideration: distributed workers.** DigitalPy planned to run operations on workers on other machines. Aphrodites does not require this, and DigitalRust does not build it now. Two properties keep the option open:
- An operation's input, output and ending are plain values.
- No transaction ever crosses processes. A remote worker would run a whole operation next to the store of the component that owns the data.

The dispatcher implements the `Component` trait, not Tower's `Service`; Tower layers sit in front of it in the HTTP adapter. A remote executor would be one more implementation of `Component`.

## 3. The logical components

The list starts from the DigitalPy catalogue, because it names the parts a framework of this kind needs. It does not copy DigitalPy's design. A component is built in the phase where an Aphrodites rule first needs it. Steps are still judged by their rules and checks, not by this table. Phase 4 holds parts that no rule of version 3.0 requires. [DigitalPy catalogue][dpcatalog]

| Component | Phase | Job | First implementation | Rules |
|---|---|---|---|---|
| Core assembly | 1 | Builds the server from settings, the dispatcher and the chosen networks | `host::assembly` | 1.20, 1.21 |
| Main | 1 | The standalone binary: load settings, start listeners, drain on shutdown. An embedding host opens no listener of ours. | `host::serving`: settings, address and shutdown. The host program is the application's own | 1.21 |
| Configuration | 1 | Typed settings with defaults. A wrong type is refused at start. Secrets are redacted. | `runtime::SettingsRegistry` | 2.11, 2.12 |
| Files | 1 | Atomic reads and saves of settings, resources and builds | `host::files::ChangeFile`, `host::remote::SeenFile` | supports 7.2 |
| Util | 1 | Shared helpers, starting with an injectable clock | `core::clock`, `runtime::reporting::Clock` | supports 5.3 |
| Validation | 1 | In-memory checks of values, relationships and operation input, with errors that name the field | `core::validation`, `core::graph::Graph` | 1.2–1.4, 1.13, 1.19 |
| Persistence | 1 | Storage operations in one unit of work. SQLite standalone, or the host's store when embedded. Absent, busy and failed are kept apart. | `runtime::persistence`: `Store`, `Outbox`, `MemoryStore`; `GraphStore` on SQLite | 1.8–1.11 |
| Queries | 1 | Typed queries, including by a related entity's value | The dispatcher's `read_` and `list_` operations; `runtime::queries` is an empty module | 1.8, 1.10 |
| Logic | 1 | The dispatcher of §2: operations, action keys, rules, events after commit | `runtime::Dispatcher` | 1.12–1.19, 2.4, 2.6–2.8 |
| Serialization | 1 | Picks the codec by media type. An unknown format is refused before any method runs. | `codecs::CodecRegistry` | supports 1.13 |
| JSON | 1 | Serde codec. RFC 8785 bytes for digests. | `codecs::JsonCodec` | supports 1.13 |
| Network | 1, 2 | HTTP first, with a machine-readable service description. From Step 2, decorated action keys are routed over the network. | `runtime::network::Network`, `host::remote`, `digitalrust-axum` | 1.20–1.22, 2.5 |
| Network: mesh | 2 | Events across machines through the outbox and RCH's Reticulum/LXMF adapter, described in AsyncAPI. Reuses RCH's MessagePack codec. | RCH adapter, not built. Events over HTTP: `host::remote::CloudEventsHttp` | 2.9, 2.10 |
| Component management | 2 | Install, list and remove components while others serve. Refuses an invalid component part. | `runtime::ComponentManager` | 2.2, 2.3 |
| Registration | 2 | Registers a component's identity and public operations atomically, and releases them on removal | `runtime::ComponentManager` | 2.1, 2.2 |
| Identity and access management (IAM) | 2 | Access filter with a local identity provider. Unrestricted while no permission is configured. | `runtime::AccessFilter` | 2.13 |
| Telemetry | 3 | Technical traces and metrics to the deployer's collector | `host::telemetry::Telemetry`, optional | 4.7 |
| Security | 3 | Trusted twin-host key and component credentials in the host's store. Verifies change-package proofs. | Not built: `host::security` is an empty module. `ChangeEngine` takes the verifier as a function | 2.12, 5.3 |
| Client updates | 2 | ADR-035: what one caller may do, and a stream of what changed for whoever is connected. | `runtime::ComponentManager`, `digitalrust-axum` | supports 2.13; Dionysus 2.1, 4.1 |
| Undoable deletes | 1 | ADR-035, switched on per type: a delete sets the entity aside, `undelete_<type>` brings it back, and the host erases it after 30 days. | `runtime::Controller`, `host::upkeep` | supports 1.8 |
| Installation | 3 | Stage, verify, activate and recover a replacement build | `host::installation::Installation`, in process | 7.1–7.5 |
| Service management | 4 | Start and stop services at run time. Until then, services start at boot. | Not built | Aphrodites §14 |
| Health | 4 | Health and threshold notices for operators | Not built | Aphrodites §14 |
| Translation | 4 | Messages in the caller's language. Codes and field paths never change. | Not built | — |
| XML, Protobuf, KML codecs | 4 | Added when a consumer needs the format | Not built | — |
| IAM federation | 4 | OIDC first, then LDAP, SAML and WS-Federation as needed | Not built | — |
| Installation: provisioning | 4 | Provision and remove whole deployments on virtual machines, when a deployment consumer needs it | Not built | — |

A component is done when the step that uses it passes. A trait, an empty module or a stub is not an implementation.

## 4. Rust boundaries

| Crate | Owns | May depend on |
|---|---|---|
| `digitalrust-core` | IDs, entity and relationship descriptors, operation types and endings, action keys, rule declarations, validation, the clock | Rust and value types only |
| `digitalrust-runtime` | Dispatcher, units of work, rules, settings, queries, components, access filter, network routing, binding and change state | Core, narrow adapter traits and optional tracing instrumentation |
| `digitalrust-axum` | HTTP mounting and optional W3C trace context, shared by standalone and embedded servers | Axum, Tower, Tokio and optional OpenTelemetry propagation |
| `digitalrust-host` | Assembly, Main, files, installation, telemetry, credentials and governed flag evaluation | Runtime and selected providers |
| `digitalrust-codecs` | Codec registry and codecs | Format libraries chosen for the build |
| `digitalrust-conformance` | Scenario runner, fault injection, fixtures, evidence | Public contracts and the adapters under test |
| `digitalrust-view` | Diagram views: occurrences referring to model elements by IRI, geometry, presentation, definition, view state, layered and box layout (ADR-023) | `oxiri`, `serde`, `thiserror` |

Four boundary rules:
1. **Portable crates stay plain.** No Tokio, SQLite, Axum, Fabric, JNI or UniFFI in `digitalrust-core`. Minimum Rust: 1.85 for portable crates and 1.88 for the server adapter, checked in CI.
2. **Storage and broker adapters live with their consumer.** Two first consumers lock different `libsqlite3-sys` versions, and Cargo allows only one per binary. So each SQLite adapter is built in its consumer's own workspace.
3. **The host keeps its runtime.** A standalone binary owns Tokio and its listeners. An embedded one uses the host's.
4. **Existing wire contracts stay.** API types, business codes, broker receipts and mesh payloads keep their public form. DigitalRust maps them at the boundary. Mesh payloads are declared per peer, and an unsupported one gets an explicit diagnostic.

Generated code and hand-written code live in separate modules. A regeneration never touches a hand-written method.

### SeaORM mapping for the standalone SQLite target

Use SeaORM for the relational implementation of Persistence and Queries. The application owns its generated entity mappings and schema migrations. The standalone adapter owns connections, request transactions and SQLite error classification. Domain methods receive repository operations from their dispatcher. The adapter and generated infrastructure modules may use SeaORM types internally.

| Approved model declaration | Relational implementation |
|---|---|
| Entity with a stable ID | Use a SeaORM entity and a primary key assigned before insertion. Preserve opaque identifiers and leading zeros. Use approved table, key, column and database type names when supplied. |
| Required or optional local to-one role | Generate a distinct foreign-key column and SeaORM relation for each role. A lower bound of one requires a non-null key. A lower bound of zero allows NULL. |
| Filmology release and premiere | `movie.release_date_id` is required. `movie.premiere_date_id` is optional. Both reference `film_date.id`. A referenced date cannot be deleted while a referencing row remains in this mapping. Application-level relationship changes must still follow the model's rules. |
| Lookup and request outcome | An absent ID returns a successful empty optional result. Busy/locked SQLite results map to `StorageFailure::Busy`; other database failures map to `StorageFailure::Failed`. Commit once per successful request and roll back on error. |

The reference adapter and example live in [adapters/seaorm-sqlite](../adapters/seaorm-sqlite). Its isolated lockfile resolves SeaORM 1.1.20 and SQLx 0.8.6. The real SQLite tests exercise role identity, nullability, durable reads, contention and rollback. The example builds tables in a fresh database. `GraphStore`, in the same crate, maps all five Filmology relationships and any other model from its descriptors, keeps the outbox, and runs the scenario across a reopen. It creates missing tables and does not migrate existing ones. Versioned migrations ([#51](https://github.com/DafrionTech/DigitalRust/issues/51)) and emitting the mappings from approved generator input ([#31](https://github.com/DafrionTech/DigitalRust/issues/31)) remain open.

## 5. Roadmap: Steps 3–7

Each step has its rules and reviewer checks in Aphrodites. The fields, digests and examples are in the published schemas. [Schemas][schemas]

| Step | Level | What a reviewer sees | Notes |
|---|---|---|---|
| 3 · Identify · 3.1–3.6 | C | Two instances of one build state the same component, build and manifest, and different instance IDs. With the model revision removed, the service continues, is shown as unbound and reports nothing. | Changeable rule keys arrive with Step 6. |
| 4 · Report · 4.1–4.7 | T1 | Customer Inquiry found, missing, contention and unavailable storage: the twin records four counts of one, confirmed by reading the receipt back. Service continues while disconnected. | Each execution is counted under exactly one outcome. Undeliverable reports are queued for retry, with a warning. A correction puts the value from the original report's receipt in `supersedes_digest`. For the existing twin host, a compatibility adapter covers the four inquiry indicators only. That is a limited proof, not a full host test. [Customer Inquiry][customer] |
| 5 · Change a setting · 5.1–5.7 | T1 | `retry_after_seconds` goes from 5 to 30 and shows in the HTTP header. A replay is applied once, a stale revision is refused, and 5 is restored by a new change. | Reports applied, pending, refused or failed, with the reason for a refusal or failure, and names the effective revision in lifecycle reports (5.5). A difference from the approved model is reported, never written back (5.7). The example HMAC key is for fixtures only. The real signature is chosen with the host owner. |
| 6 · Change a rule · 6.1–6.3 | T2 | `silent_era_color` moves from before 1930 to before 1935, and a 1932 movie now matches. An out-of-scope write is refused. | Each request sees one rule version: a DigitalRust choice. Rule content is the declared rule's condition and assignments as JSON, for example `{"if": [{"less": ["releaseDate.year", 1935]}, {"empty": "color"}], "set": {"color": "black and white"}}`, with the conditions `less`, `between`, `empty` and `all`, and text, whole-number or `append` values. The rule's key, triggers, reads and may-change stay as declared. Content is read only once the package passes the five checks of step 5; plain-text content, such as the pinned example's, is then refused as unreadable. Only rules in the manifest's `control.rules` can change (open decision 2); the content form is DigitalRust's own (open decision 3). [Rule change][rule-change] |
| 7 · Replace · 7.1–7.5 | T3 | Customer Inquiry 1.0.0 becomes 1.0.1 with its data, header value and revision intact. A digest mismatch is refused. On a failed start, the old build keeps serving. | In an L3 package, `expects` and `brings` are component versions. Before activation, check the candidate's ID, promised version and binding. On failure, the old build returns with its data, settings, rules and revision. Built: replacement in process. The design still to build: a supervised process with an external store, writes paused during cutover, activation journalled. Start with replacements that keep the data layout. Replacement is the only way code in a running component changes (7.5). |

### Digital Thread standards

[ADR-004](adr/ADR-004-digital-thread.md) defines three DigitalRust paths.

- **OpenTelemetry.** Enable `telemetry` on `digitalrust-host` and on the HTTP adapter. Install
  `Telemetry` at startup with a service name and a trace sample ratio. Use the standard
  `OTEL_EXPORTER_OTLP_ENDPOINT` for the deployer's OTLP/HTTP collector. Run installation and
  shutdown outside the async request path. Operation, storage, rule, synchronization and
  peer-call spans omit inputs and values. The runtime exports operation counts and latency as
  technical metrics. The HTTP adapter extracts W3C trace context and the peer adapter propagates
  it. The outbox and twin reporting carry business evidence.
- **CloudEvents.** Supply `Dispatcher::with_event_types` and an event source. The HTTP operation
  router serves those declarations at `GET /asyncapi.json`. Undeclared events and invalid fields
  cause the unit of work to roll back. Committed events use the existing CloudEvents JSON codec
  and outbox, which retain their source and ID on retry.
- **OpenFeature.** Enable `openfeature` on `digitalrust-host` and register `SettingsProvider`
  with the SDK for the component. Supply the component's `LiveSettings` and the eligible setting
  names. Evaluation returns typed boolean, integer or string values and the effective revision
  from a single snapshot. Only the ChangeEngine applies governed updates.

## 6. Generator

The DigitalRust generator is a backend of the twin host's generator. It meets G1–G6 independently of the runtime steps. [Specification §6][spec]

| DAF input | DigitalRust output |
|---|---|
| Model classes, values, value references, generalization, both ends of each association | Entity types, inherited members, restrictions and role names. Filmology's two Movie–Date links need approved role names, never guessed ones. |
| The paths component → function → controller → class and component → service → API → schema → class | One owning component where both paths agree, and references from the others. If ownership is disputed or open, generation stops and returns the paths. |
| Controller operations, actions, action keys, rules | Typed operations, action routes and rule declarations. Unresolved targets are refused. |
| Services, APIs, events, settings, permissions, measurement indicators | Endpoints, event metadata, one permission per public operation, count bindings |

**Gate.**
1. Prepare the Filmology generator input from the reference and have it approved.
2. Generate it, build it and pass the scenario.
3. Generate again from the same input and compare the bytes.
4. Change the model, regenerate, and see that a hand-written method survives.
5. Give a value no type and see generation stop and name the value.
6. A missing manual method returns an explicit "unimplemented" failure.

Only then claim generated Filmology support.

## Appendix A: Compatibility evidence

**Versions observed at the linked revisions.** Both first consumers resolve Axum 0.8.9, Tokio 1.53.3 and Tower 0.5.3. The first twin-host consumer uses rusqlite 0.40.2 (`libsqlite3-sys` 0.38.2). RCH uses rusqlite 0.41.1 (`libsqlite3-sys` 0.39.1) and Fabric 0.17.0. [RCH manifest][rch] · [RCH lock][rchlock]

| Project | Relevant facts |
|---|---|
| R3AKTClient, REM | Client crates: minimum Rust 1.85. REM builds Android bindings with UniFFI 0.32.2. JNI and packaging stay in REM. [Client][clientman] · [REM][remman] |
| Fabric (LXMF-rs) | Durable event broker with fetch, resume and stored receipts. [Broker][fablib] · [Tests][fabtest] |
| SIGIL, R3AKT UAS | Portability consumers with their own Fabric pins and UniFFI 0.28.3 in UAS. [SIGIL][sigilman] · [UAS][uasman] |

**Probes on 27 November 2026** (isolated packages):

| Probe | Result |
|---|---|
| Merge an Axum router with host state into a parent router | Passed |
| Combine both rusqlite versions in one binary | Failed at Cargo's `sqlite3` link check, as expected |
| Send a MessagePack heartbeat RCH → client → RCH, then an RCH-only payload | The heartbeat survived intact. The client refused `OriginSensorTelemetry`. |

**Before releasing to a consumer:**
- Add only the intended crate and review the lockfile diff.
- Run `cargo metadata --locked`, `cargo tree -d` and the consumer's tests under its own lockfile.
- For RCH, also run its diagnostics tests, the client wire fixtures and the broker storage tests.
- For REM, also compile the Android bindings and make one boundary call.

## Appendix B: Adoption pilots

| Pilot | Done when |
|---|---|
| Generated Customer Inquiry | A stored customer, an absent customer, store contention and an unavailable store give 200/00, 404/01, 503/01 and 500/90, as in the existing characterization. Customer numbers keep their leading zeroes. |
| RCH topic diagnostics through the dispatcher | The existing fixtures give the same counts and response. An offline receiver later gets the event with the same source, ID, type, time and data, and a repeat changes the subscriber's state only once. [RCH source][rchtopic] |
| Twin-host operation | Tracked outside this document. |

Each pilot stays small enough to remove on its own. Linking the crate is not adoption. Preserved behaviour is.

[spec]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Specification.md
[cert]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Step1_Certification.md
[film]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Reference_Filmology.md
[policy]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Reference_Policy_Inquiry.md
[customer]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Reference_Customer_Inquiry.md
[schemas]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/e1070693d9bb00ae26bef67fbc3bec56a5c3ce9c/Aphrodites/Aphrodites_3_Schemas/README.md
[rule-change]: ../crates/digitalrust-runtime/src/rule_change.rs
[rch]: https://github.com/FreeTAKTeam/Reticulum-Community-Hub/blob/ad2e2e0a80e171a3fc195aea96b6b195803cd5da/Cargo.toml
[rchlock]: https://github.com/FreeTAKTeam/Reticulum-Community-Hub/blob/ad2e2e0a80e171a3fc195aea96b6b195803cd5da/Cargo.lock
[rchtopic]: https://github.com/FreeTAKTeam/Reticulum-Community-Hub/blob/ad2e2e0a80e171a3fc195aea96b6b195803cd5da/crates/r3akt-rch-server/src/topic_diagnostics.rs
[clientman]: https://github.com/FreeTAKTeam/R3AKTClient/blob/90d97633ad2401a6b4a9c9c8714cf79706a6fb21/Cargo.toml
[remman]: https://github.com/FreeTAKTeam/reticulum_mobile_emergency_management/blob/d10801dfb9f458b0cf04a379f8436c73ea539dba/crates/reticulum_mobile/Cargo.toml
[fablib]: https://github.com/FreeTAKTeam/LXMF-rs/blob/99fc770e83ed56eec81a23d8b4b864fe2cfde80e/crates/libs/r3akt-event-broker/src/lib.rs
[fabtest]: https://github.com/FreeTAKTeam/LXMF-rs/blob/99fc770e83ed56eec81a23d8b4b864fe2cfde80e/crates/libs/r3akt-event-broker/tests/core_contract.rs
[sigilman]: https://github.com/FreeTAKTeam/sigil/blob/6f91caae1aca9c60c8a5520c0269c5fc21465e3d/Cargo.toml
[uasman]: https://github.com/FreeTAKTeam/r3akt-uas/blob/1314251cc25fa6c129987037d97e4731f04878d8/Cargo.toml
[dpcatalog]: https://github.com/FreeTAKTeam/DigitalPy/blob/910745e09d79451feadf10120a1a15eaadd2ed48/README.md#digitalpy-components


## Simulation proof of concept (ADR-027)

The standalone, metamodel-driven simulation proof of concept and its adopted engine and Fabric boundaries are described in [dafrion-sim's `docs/simulation`](https://github.com/DafrionTech/dafrion-sim/tree/main/docs/simulation); the simulation crates moved to [DafrionTech/dafrion-sim](https://github.com/DafrionTech/dafrion-sim) by ADR-032 (see [simulation/README.md](simulation/README.md)). This addition is partial and does not change adopted Aphrodites or DAF contracts. krABMaga spatial and lifecycle load qualification and live Fabric transport qualification remain open.

### Experiment Manager (ADR-030)

The Experiment Manager design adds versioned experiment definitions, bounded local execution, immutable provenance and report-based analysis to the existing hybrid simulation architecture. The hybrid crate, now in dafrion-sim (ADR-032), owns reusable experiment semantics. GroundSim (moved to [r3akt-simmanager](https://github.com/FreeTAKTeam/r3akt-simmanager), ADR-031) and future Dafrion hosts own their domain adapters, execution runtime and storage. The owner approved the architecture on 2026-12-14. Implementation evidence is tracked in the decision register. [ADR-030](adr/ADR-030-experiment-manager.md)
