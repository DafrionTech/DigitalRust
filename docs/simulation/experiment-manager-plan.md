# R3AKT Experiment Manager implementation plan

## Source baseline

Upstream `main` at `52fac887` includes the GroundSim hybrid merge (#199) and the first audit merge (#200). Later GroundSim 2.1 work on `fix/simulation-groundsim-audit` at `5c6ebfd7` and the SimManager work at `40513f7` are additional integration inputs. They include experiments G–O, seeded and mirrored arm selection, legacy digest tests, additional scenario options, and newer live Director controls. Preserve their consumers and coordinate final Rune changes with the live viewer branch. Use the original A–F JSON files as the migration oracle. The later viewer's armor scenario, board, and line-up overrides belong to its live preset. Persist them explicitly whenever a user selects that preset.

| Existing component | Reuse |
|---|---|
| `digitalrust-simulation` | Scenario and metamodel validation, world and simulation lifecycle, publisher, behavior and rules contracts |
| `digitalrust-simulation-krabmaga` | Existing GroundSim scheduler and spatial adapter |
| `digitalrust-simulation-fabric` | Optional exercise journal for live and recorded domain events |
| `digitalrust-simulation-hybrid` | Coordinator, Simlin adapter, bindings, run config, intervention commands, recorder, report and summary |
| GroundSim `hybrid_director.rs` | Existing live process and stream, with interactive intervention entry |
| GroundSim `bench_hybrid.rs` and 2.1 experiment code | Existing domain benchmark, regression evidence and policy selection. Reuse domain construction and keep mirrored scoring in the benchmark |
| Rune `groundsim_hybrid.rs` | Live map, inventories, existing Director and stock-and-flow/causal diagrams. Reuse Dionysus line and bar charts for results |

## Metamodel and ownership

| Concept | Proposed representation and ownership |
|---|---|
| ExperimentTemplate | Immutable published ID and version with category, compatibility, model references, base config, parameters, variables, measurements and hypothesis |
| ParameterDefinition | Typed value, optional typed default, required flag, constraints, units, semantic ID and typed destination bindings |
| ExperimentDefinition | Resolved parameter values and config, pinned template and model artifacts, and planned intervention schedule |
| ExperimentVariable | Semantic ID and a role of independent, dependent or controlled. Maps to a parameter, measurement or pinned condition |
| ExperimentBatch | Ordered plan containing one or more validated run plans with a mode, limits and configuration |
| ParameterSweep | One or more typed axes using explicit values or inclusive intervals. Preview the checked Cartesian product before allocating plans |
| ExperimentRun | Assigned run and batch IDs, resolved seed, state, progress and elapsed wall time |
| Intervention | Reuse `HumanIntervention` for commands and `RecordedIntervention` for outcomes. Add ordering and timing information needed for replay at the host boundary |
| MeasurementDefinition | Semantic ID, source, unit, time axis, aggregation rule and required coverage |
| ExperimentResult | Existing report, calculated measurements, explicit missing observations, hypothesis outcomes and immutable receipt |
| ExperimentComparison | Compatible result references, controlled-condition differences, aligned series and statistics |
| ExperimentHypothesis | Versioned rule over named measurement operands, with a required comparison or threshold and explicit inconclusive outcome |

Lifecycle: a template is instantiated as a definition. A batch schedules runs. Each run produces a terminal receipt and, where available, a result. Definitions may be reused by several batches. Results and operator decision records belong to a run. The UML uses the native Dionysus class-diagram renderer.

![Experiment design and template metamodel](experiment-design.png)

![Experiment execution and result metamodel](experiment-execution.png)

[Editable Dionysus model](experiment-metamodel.uml)

From the repository root, regenerate the diagram with:

```sh
for view in design execution; do
  cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml \
    -p dionysus-visualization --example experiment_metamodel -- "$view" \
    > "/tmp/experiment-$view.svg"
  ffmpeg -y -i "/tmp/experiment-$view.svg" -frames:v 1 "docs/simulation/experiment-$view.png"
done
```

## Version 1 template file schema

The v1 JSON Schema describes the approved declarative template format. Runtime validation must additionally enforce unique IDs, finite values, default membership, valid references, compatible models and distinct bound destinations. Conditions in parameter constraints resolve parameter IDs. Hypothesis conditions resolve comparable measurement IDs. An omitted optional parameter leaves the base configuration intact. `use_base_at_default` preserves an absent base override when the displayed default originates in the model. Disruption duration derives the inclusive end tick from the final start tick and a positive duration, and is mutually exclusive with a direct end-tick binding. Bindings cannot request execution of user-provided code.

[JSON Schema](../../experiments/schemas/experiment-template-v1.schema.json)

## P0 and first vertical slice

1. Characterize one-tick and multi-tick synchronization using the current coordinator and a stock/holdings balance equation. Qualify a caused change in the next ABM decision. Keep separate evidence for the fixture's transfers and the GroundSim inventory and consumption ledger.
2. Specify the file format and build the typed loader and library. Validate IDs, versions and duplicates, required/default values, units, finite ranges and cross-field conditions. Check each target against a scoped typed config field or a declared permitted XMILE input. Validate paths within the library or an explicitly imported artifact bundle.
3. Use A to prove discovery, generated fields in Rune, execution via the existing coordinator, report persistence, and replay from a verified manifest. Include the seed and complete effective model inputs. Compare the original and migrated config and report using the same executor and initial conditions.
4. Migrate B–F with default-equivalence tests against the authoritative JSON fixtures. A exposes initial stocks, replenishment and duration. B uses typed resource category selectors and scarcity intensity with a default that preserves its current shared limit. C preserves both scheduled outages by default with editable type, time and restoration. D preserves the existing per-service delays. E exposes the scheduled command values and timing, with an explicit permitted command set. F preserves latency and the outage, and requires explicit definitions for which observations may be unavailable. Treat any new availability behavior as opt-in.
5. Exercise library create, duplicate, edit-as-new-version, refresh, validate, import and export. Save definitions with complete resolved inputs so the library can evolve without changing persisted definitions.

## P1 execution and replay

- Add single, repeated, sweep and controlled comparative plans. Save seed assignment before execution. Use distinct deterministic seeds for independent runs and paired seeds for controlled comparisons. Bound run count, ticks, worker concurrency and recorded observations. Preserve cancellation at a coordinator step boundary and mark each failed or cancelled run independently.
- Track Draft and Validated for definitions and Queued, Running, Paused and terminal states for runs. Distinguish a pause from completion and record early operator termination explicitly. Keep transient status separate from the immutable terminal manifest. Persist files through a staged commit so a partial write cannot masquerade as a completed run.
- Save resolved template and parameters, exact model and binding bytes, input hashes, loaded metamodel ID and layers, provider IDs, versions and weight hashes, DigitalRust source and build identity, Simlin revision, seed, both clock scales, binding intervals and ordered interventions. Handle missing provenance as a visible reproduction blocker. Verify every digest on replay and refuse substitution. Replay accepted decisions at their recorded boundary, preserving the original rejected attempts in the receipt. Use a new run ID for reproduction.
- Test corrupt and missing artifacts, an updated template alongside a pinned definition, cancellation, worker failure, persistence failure, independent seeds, deterministic replay, and known batch cardinalities. A same-seed replay result and a multiple-seed statistical estimate answer different questions.

## P2 Rune views

Retain the live viewport, controls and Director. Add Template Library, Experiment Designer, Execution Monitor, Results Explorer and Experiment Comparison around it. Drive the designer from the parameter declarations and show per-field and cross-field diagnostics. Show run count before enqueue. Use typed run events to render progress and accepted/rejected commands. Keep domain labels and visualizations supplied by the host. Verify in the actual Rune app by adding a template from disk, editing values, running, cancelling and reproducing.

## P3 measurements and Dafrion pilot

Use semantic IDs and units for stock levels, consumption, backlogs, completions, service availability, aggregate condition, conservation, recovery and intervention frequency. Define sample statistics separately from integration over elapsed time. Integrate rates over observed intervals and compute cumulative counter changes using endpoints. Declare interpolation, the threshold equality rule and the recovery reference boundary. Represent missing samples as absent and show coverage. Compare like dimensions and units and align by simulation time, preserving SD boundary positions. Use sample standard deviation and confidence intervals over independent seed-level estimates, with paired differences where appropriate. Show insufficient sample sizes and missing operands as inconclusive.

Demonstrate a civilian service queue with a replenished capacity resource, interruption, alternate restoration schedules and independent seeds. Use the existing simulation engine, the same template loader and report analysis, and a small domain adapter with no GroundSim dependency. The Dafrion host would map approved DAF classes and XMILE inputs to the experiment template, provide domain policy and intervention permissions, and supply host-owned storage and visualization. Treat calculated findings as simulation evidence and keep generated application behavior and twin state outside the experiment library. This pilot supports enterprise service outages and process delay experiments and establishes the initial pattern for workforce, supply-chain and growth models.

## Engine qualification and admission

`simulation_time_ms` is ABM tick multiplied by `tick_ms`. The director separately advances an operator-step counter to process commands while the simulation is paused. SD advances by `sync_interval_ticks × dt` at each SD boundary. At intermediate ABM ticks the sampled SD clock can repeat. Live playback speed is independent of both simulated clocks.

At wider synchronization intervals the coordinator can drain a pulse on an intermediate ABM tick and overwrite it before the SD advance. The reservation ledger also resets per ABM tick from an SD snapshot that can be unchanged across a window. An incomplete final synchronization window is currently left unapplied. Qualify combinations of coordinator interval, binding interval and final partial window separately. Fixing delivery and accounting requires preserving committed signals exactly once and preventing the domain from crediting transfers that are later clipped by SD. Initial batch admission accepts a coordinator interval and binding intervals of one, subject to domain-specific conservation evidence.

For GroundSim, prove opening stock plus measured imports equals closing SD stock plus participant/depot holdings plus measured consumption, losses and exports, graded per resource and boundary. Establish the transfer semantics of any depot mirrored in SD. A non-negative result or an isolated conservation counter is insufficient. Require this evidence before accepting large GroundSim batches.


### Local characterization at merged baseline `52fac887`

- The one-tick test balances SD stock plus ABM holdings against measured fixture replenishment on every sample. An exhausted stock causes requests and backlog. The scheduled replenishment intervention lets the ABM resume drawing supplies. The fixture uses `tick_ms = 250` and XMILE `dt = 1`.
- Running the two-tick conservation test explicitly fails at tick 2. Opening balance is 20 with no replenishment or consumption. Participants receive 6 and SD stock falls to 17, for a closing balance of 23. The tagged test remains ignored by default while the coordinator defect is open.
- A one-tick GroundSim fixture starts from A with an empty supply carrier at its depot. For both sides and all four resource categories, opening SD stock and entity holdings plus capacity-bounded replenishment equals SD stock plus holdings plus recorded actual usage at every boundary. The fixture requires an SD-to-ABM withdrawal and consumption. Existing integration tests separately verify ABM-to-ABM transfer. Qualification covers the fixture and does not extend to other scenario variants or synchronization combinations.
- XMILE's GroundSim `cumulative_*_consumed` stocks integrate SD outflow to inventories. They measure withdrawals. Use the ABM consumption and medical completion events for actual usage. The existing ABM display metrics also omit support-unit inventories, so use world holdings for conservation checks.
- All 14 pre-existing GroundSim hybrid integration tests pass, including the six original configs. The selected simulation and GroundSim suites pass serially after an initial timeout in the live observer regression. Rune launch evidence is separate from the engine qualification.

```sh
cargo test --locked -p digitalrust-simulation-hybrid -p groundsim --lib --test hybrid_experiments
cargo test --locked -p groundsim --test hybrid_experiments \
  groundsim_accounts_for_sd_stock_held_inventory_replenishment_and_consumption
cargo test --locked -p digitalrust-simulation-hybrid \
  multi_tick_synchronization_must_integrate_every_committed_transfer_once -- --ignored
```

[Experiment Manager user guide](../../experiments/README.md) documents supported commands, persistence and replay.

### Reference implementation evidence

- All six templates loaded from disk, resolved to the original A–F configs, and ran to their default durations through the existing coordinator. The loader also discovered a new test template without a rebuild and rejected an out-of-range override.
- A scripted Rune session configured Baseline to four ticks, ran it using the live Director, and archived its report. The same local director reproduced the report digest. A distinct-seed batch completed three runs. A declarative two-axis sweep previewed six runs, rejected a five-run cap, and executed six runs. Two saved definitions completed a controlled comparison with identical starting conditions. Cancelling a running batch wrote cancelled receipts for both running and queued work.
- The civilian desk example ran with no GroundSim dependency. Earlier and later restoration produced simulated peak backlogs of 3 and 7 requests in a paired comparison.
- Verification applies to the local merged-baseline reference implementation. The later GroundSim 2.1 experiment/launcher branch remains a separate integration input, and wider-window conservation remains open. The work does not establish real-world predictive validity or field qualification.
