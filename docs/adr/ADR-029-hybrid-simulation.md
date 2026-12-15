# ADR-029: Hybrid System Dynamics and Agent-Based Simulation

- Date: 2026-12-12
- Last reviewed revision: `feat/groundsim-2-hybrid`
- Owner/approver: DigitalRust owner; approved 2026-12-12
- Decision status: Adopted
- Implementation status: Implemented (local unit/integration tests, 6 experiments A–F, Exercise Director, Rune visualization; not operational/RCH certification)

## Context

[ADR-027](ADR-027-simulation.md) established `digitalrust-simulation` as a domain-independent agent-based simulation (ABM) runtime with replaceable `krABMaga` scheduling and isolated synthetic Fabric publication. [ADR-028](ADR-028-c2sim-metamodel.md) introduced the layered C2SIM-aligned metamodel.

To experiment with autonomous agents operating under finite shared resources, interdependent stocks and flows, reinforcing/balancing feedback loops, service delays, external disruptions, information latency, and human-in-the-loop interventions—and to establish a reusable Management Flight Simulator foundation for Dafrion enterprise simulations—DigitalRust needs a generic hybrid simulation layer coupling System Dynamics (SD) with ABM.

## Decision

1. **Introduce a domain-independent crate `crates/digitalrust-simulation-hybrid`:**
   - Contains zero GroundSim-specific types or dependencies so Dafrion and other enterprise domains can reuse it directly.
   - Keeps `crates/digitalrust-simulation` free of system-dynamics dependencies.
2. **Separate four responsibilities:**
   - **System Dynamics (`SystemDynamicsEngine` trait + `SimlinAdapter`):** Owns aggregate resource stocks, inflows/outflows, accumulated service backlogs, feedback equations, time delays, and aggregate system behaviour via external XMILE models.
   - **Agent-Based Simulation (`digitalrust-simulation` + domain app):** Owns individual entities, individual inventories (`Entity.resources`) and health, goals, beliefs, observations, decisions, action validation, and individual service interactions.
   - **Hybrid Coordinator (`HybridCoordinator`):** Owns deterministic time synchronization, external variable bindings (`SD -> ABM` and `ABM -> SD`), event aggregation, resource conservation and overdraft prevention, information-delay buffering, validated/timestamped human exercise-director interventions, experiment configuration, and time-series recording/export (CSV/JSON).
   - **Fabric (`digitalrust-simulation-fabric`):** Distributes synthetic simulation, SD state, measurement, and intervention events to external observers (including RCH and future Dafrion/REM consumers) without becoming authoritative state.
3. **Integrate `simlin-engine` behind a replaceable adapter:**
   - Pin `simlin-engine` (Apache-2.0) to the same revision used by Dafrion (`https://github.com/bpowers/simlin`, rev `40ae5e95f3b9a421405d26eb3cce257b33c19b4f`, `default-features = false`).
   - Use `simlin_engine::open_xmile` + `compile_sim` + incremental `Vm` stepping (`run_initials`, `run_until`, `get_value_now`, `set_value` on constant auxiliary inputs) under Euler integration so XMILE remains the single authoritative equation format.
4. **Enforce single source of truth and conservation invariants:**
   - Shared resource stocks are authoritative in Simlin; individual entity inventories and health are authoritative in DigitalRust ABM. The same quantity is never independently maintained in both engines.
   - Resource transfers (stock -> entity inventory) are distinct from consumption (entity inventory -> spent) to prevent double counting.
   - Concurrent withdrawal requests within a synchronization step cannot exceed available stock.
5. **Preserve legacy execution and existing AI providers:**
   - GroundSim continues to run with SD disabled; existing decision providers (`TeamBehaviour`, `Doctrine`, `MlpPolicy` v1–v3) remain untouched and un-retrained.
   - Visualization reuses Dionysus (`dionysus-visualization` + Rune UI) for game state, stock-and-flow/causal diagrams, time-series graphs, backlogs, and intervention history.

## Alternatives and consequences

- **Hardcoding resource counters in Rust inside `GroundRules`:** Rejected; lacks declarative XMILE equations, loses reusability for Dafrion enterprise models, and risks ad-hoc feedback bugs.
- **Putting `simlin-engine` directly in `digitalrust-simulation`:** Rejected; bloats the portable ABM core and forces SD dependencies on pure-ABM consumers.
- **Running Simlin offline in batch mode per tick (`run_to_end`):** Rejected; `simlin-engine`'s `Vm` supports native incremental `run_until` + `set_value`, avoiding re-simulating history on every tick.
- **Consequence:** `simlin-engine` is a git dependency (not yet on crates.io), matching Dafrion's `dafrion-dynamics` pin. `digitalrust-simulation-hybrid` requires `edition = "2024"` and tracks the workspace MSRV policy; `simlin-engine` transitives remain isolated to `digitalrust-simulation-hybrid` and its consumers.

## Physical components and boundary contracts

- `crates/digitalrust-simulation-hybrid`: `SystemDynamicsEngine`, `SimlinAdapter`, `BindingSpec`, `ExperimentConfig`, `HybridCoordinator`, `HumanIntervention`, `TimeSeriesRecorder` (CSV/JSON).
- `examples/groundsim`: extended 3-layer metamodel (`MedicalUnit`, `LogisticsUnit`), external XMILE models, binding definitions, six experiment configs (A–F), Exercise Director CLI/event interface, and Rune hybrid dashboard.
- `docs/simulation/`: stock-and-flow diagram, causal loop diagram, and Dafrion applicability assessment.

## Evidence and outstanding decisions

- Owner approved ADR-029, `crates/digitalrust-simulation-hybrid`, `simlin-engine` rev `40ae5e95`, and Rune visualization on 2026-12-12.
- Verification evidence (unit, integration, conservation, determinism, 6 experiments, legacy regression, and crate isolation checks) will be recorded in `docs/simulation/hybrid-applicability.md` upon completion.

Initial Experiment Manager characterization reproduced a lost withdrawal pulse with one-tick bindings and a two-tick SD interval. A separate one-tick fixture balanced SD stock plus participant holdings and observed feedback after replenishment resumed. A one-tick GroundSim fixture also balanced all four resource categories against entity holdings, capacity-bounded replenishment, and recorded consumption at every boundary. GroundSim accounting for other scenario variants remains open. [Reproduction and batch limits](../simulation/experiment-manager-plan.md#engine-qualification-and-admission)

## Change history

- 2026-12-12: Owner approved adoption of ADR-029 (`digitalrust-simulation-hybrid`, `simlin-engine` rev `40ae5e95`, Rune visualization).
