# Architecture

All 2.1 code is in the GroundSim application (`examples/groundsim`). No simulation crate (`digitalrust-simulation`, `-krabmaga`, `-fabric`, `-hybrid`) and no `Cargo.toml` changed; no dependency was added.

## Modules

| Module | Responsibility |
|---|---|
| `src/kinds.rs` | Lifecycle predicates: the one definition of what each piece kind is (`alive`, `occupies`, `scores`, `combatant`, `max_shield`, `capacity`, `uses_declared_capacity`, `UNIT_KINDS`). Replaces the kind lists previously repeated in `lib.rs`, `hybrid.rs` and `mcp.rs` |
| `src/observation.rs` | Observation contract: `ObservationMode`, `ObservationPolicy`, `Sighting`, `picture`, `restrict`, `record_history` ([observation-model.md](observation-model.md)) |
| `src/result.rs` | `ScoringRule`, `SideResult`, `MatchResult`, `match_result`, `decided_early` |
| `src/experiment.rs` | `GroundExperimentExt` (2.1 fields of an experiment file), arm expansion, scenario and metamodel loading, `apply_composition`, `fielded_cost`, `trained_team_behaviour`, `build_experiment` |
| `src/llm_double.rs` | `commander_orders`: deterministic local test double of an LLM player. Reads `get_faction_view` JSON, returns `command_faction` orders. Calls no model and no network |
| `src/bench.rs` | `run_game` (one seeded game through the MCP server), per-side scorecard, `summarize`, `wilson_95`, `bootstrap_mean_95`, `strip_timing` |
| `src/hybrid.rs` (changed) | 2.1 piece rules in `HybridGroundRules::apply`, observation in `HybridGroundBehaviour`, scripted `AerialUnit` player, 2.1 ABM metrics |
| `src/mcp.rs` (changed) | 2.1 session arguments, observation-aware views, `piece` rules, authoritative result, event journal for the runner |
| `src/lib.rs` (changed) | `GroundRules` uses `kinds::combatant` and `kinds::scores` for goal failure, zone control and stop condition |
| `src/bin/bench_hybrid.rs` (changed) | `--experiment` runner; the pre-2.1 benchmark runs without that flag |

Data: `data/hybrid/ground-armor-layer.json`, `ground-hybrid-armor-scenario.json`, `ground-hybrid-armor-scenario-n.json`, `experiments/experiment_{g..n}_*.json`.

## Data flow of one runner game

1. `bench_hybrid` expands the experiment into arms (`load_experiment_arms`), applies flag overrides, and builds one `GameSpec` per arm, seed and side assignment.
2. `run_game` starts a `GroundSimMcpServer` session through `start_experiment`. Native agents run inside it; a side played by `llm-double` is claimed with `controlled_factions`.
3. Each tick: the runner samples the information metrics from `observation::picture`, lets each `llm-double` side read `get_faction_view` and send `command_faction`, then calls `step_simulation`.
4. When the session stops, `server.result()` returns `result::match_result` under the session's rule. The event journal feeds the scorecard ([metrics.md](metrics.md)).
5. `summarize` aggregates an arm; the runner writes `groundsim-2.1-experiment-result/1` JSON.

Native-agent games therefore use the MCP server path too. The coordinator, SD model (XMILE), bindings and Fabric-compatible event stream are those of GroundSim 2.0.

## Opt-in mechanics

| Mechanism | Pre-2.1 behaviour preserved by |
|---|---|
| Observation | `ObservationPolicy::default()` is `legacy`; every new branch is skipped |
| Metamodel | `load_metamodel_for` composes `ground-armor-layer.json` only when the scenario contains an `ArmoredUnit` or `AerialUnit` |
| Piece rules | New rule branches match only the new kinds; armor and evasion apply only when the target declares them |
| Resource caps | `uses_declared_capacity` is false for legacy kinds, which keep their fixed caps |
| Metrics | `{team}_alive_armored`, `{team}_abm_armored_{ammo,fuel}` and the aerial equivalents are emitted only when that kind is fielded, so A–F CSV columns are unchanged |
| Experiment fields | Read by a second parse of the same JSON into `GroundExperimentExt`; the generic `ExperimentConfig` ignores unknown fields |
| MCP result | `scoring`, `observation` and `detail` keys are added only when the session is not `legacy-mcp` with `legacy` observation |
| Scoring | A–F MCP sessions default to `legacy-mcp`; the runner defaults to `authoritative` for every experiment |

## Boundaries

- Behaviour and rules stay in the application, behind the existing `Behaviour` and `Rules` traits ([ADR-027](../../adr/ADR-027-simulation.md)).
- The new kinds extend `MilitaryUnit` through `Metamodel::compose` ([ADR-028](../../adr/ADR-028-c2sim-metamodel.md)).
- SD stocks stay authoritative in Simlin; 2.1 resource rules only change per-piece caps and costs on the ABM side ([ADR-029](../../adr/ADR-029-hybrid-simulation.md)).
- New event type `hybrid.defence_applied` travels in the existing event envelope.
- The GroundSim MCP server remains an example-local interface, not the reusable MCP adapter of ADR-007.
