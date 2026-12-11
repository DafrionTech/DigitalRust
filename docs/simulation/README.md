# Simulation proof of concept

ADR-027 is proposed. This is a reference implementation, not certification. ADR-001, ADR-004 and ADR-005 continue to apply.

## Architecture

The `digitalrust-simulation` crate defines entities, goals, observations, actions, an authoritative world, metamodel validation, lifecycle and the behavior, rules, engine and publisher boundaries. External JSON declares types, required primitive properties, named relationships and integer bounds. [metamodel.schema.json](metamodel.schema.json) documents the file structure; the runtime implements the supported checks directly rather than executing an arbitrary JSON Schema. Relationships must reference existing entity IDs. An action is proposed from a snapshot, checked against the agent's capabilities, and passed to domain rules. Failed transitions or transitions violating the metamodel restore the previous world. Goal logic belongs to the domain. Entity creation after startup and arbitrary constraints are not supported.

The krABMaga adapter schedules autonomous IDs as they become active or inactive, with a stable sorted decision order. The authoritative entity state and coordinates remain in the generic world. A krABMaga sparse grid indexes metamodel-declared integer positions for co-location observations; domain rules validate and implement the game interaction. The index is rebuilt per observation, suitable for the small PoC rather than large simulations. The Fabric adapter publishes the broker's existing envelope to topic `synthetic.simulation` in a separate `synthetic-exercise:<run-id>` scope, with an explicit synthetic flag, simulation identity and time, sequence, entity identity and typed JSON payload. The console is an additional local observer. Broker acknowledgement means custody, not processing or delivery over Reticulum. Host-controlled scopes and a separate journal are required; labels are not an authorization boundary against an untrusted process with journal access.

The reference app provides GroundSim and a DAF-inspired activity; neither is imported by the core. GroundSim contains ten autonomous units, game-zone rules, group and individual goals, and a fictional score. The DAF example is illustrative only; it is not an implementation of the authoritative DAF metamodel. Run instructions are in [GroundSim](../../examples/groundsim/README.md).

Reproducibility covers event contents and order for the same model, seed, inputs, and software version. Broker envelope wall time and run ID intentionally vary. The scheduler executes serially; there is no distributed authority, playback, live mesh integration, event recovery after publication failure, or production trust claim. Real-time pacing does not guarantee hard deadlines: slow processing lengthens ticks. A publisher failure stops the caller after in-memory state may have changed, so recovery requires starting a new exercise. The krABMaga dependency includes substantial non-optional native visualization-related transitive dependencies despite disabling optional visualization features; broker requires Rust 1.89 and SQLite. Linux builds of the krABMaga adapter require Fontconfig development headers and pkg-config. Interfaces and dependencies require ADR review.

## Migration to RCH

1. Release or otherwise pin the three generic simulation crates and agree their interfaces under ADR-027.
2. Copy the GroundSim application and its data to RCH; replace its path dependencies with pinned versions. Keep business rules and scenarios in the application.
3. Implement an RCH-owned publisher using its authenticated Fabric/Reticulum adapter and preserve synthetic scope and event fields. Integrate the existing RCH map as a consumer; never let it own simulation state.
4. Verify real-peer delivery, isolation, reconnect behavior, load and real-time operation separately. Do not infer those results from the local journal tests.

## Validation and remaining work

Automated checks cover two domains, ten scheduled units, movement, abstract interactions, goal achievement, lifecycle, deterministic event streams, invalid models and a local broker subscriber. They do not qualify a mesh, RCH integration, hardware, long soak, or production operation. Planned follow-up: qualify the krABMaga spatial index and agent lifecycle under load; integrate a real Fabric transport and RCH subscriber; validate broader schema/constraint semantics, durable event recovery and resource limits; review dependency and interface decisions with the maintainer.

Evidence on 2026-12-11, pinned toolchain 1.99.1: `cargo test` passed for the workspace; targeted Clippy passed with `-D warnings`; and a real-time DAF run published 13 events while a separate local observer fetched the same 13 events in the same order, including `simulation.stopped` at simulation time 3000 ms. An accelerated GroundSim run with the spatial index produced 117 events, including 49 position updates, 20 abstract interactions and 29 goal-progress events, stopping at simulation time 9000 ms. The observer's batch acknowledgment occurs before console printing and is not a durable processing guarantee. Follow-up qualification is tracked in [#195](https://github.com/DafrionTech/DigitalRust/issues/195).

The simulation contracts also passed `cargo +1.85.0 check -p digitalrust-simulation --locked`; the krABMaga adapter passed `cargo +1.88.0 check -p digitalrust-simulation-krabmaga --locked`; GroundSim and its broker adapter passed `cargo +1.89.0 check -p groundsim --locked`. These are compile checks, not cross-platform qualification.
