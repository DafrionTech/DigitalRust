# Agent contract

Two kinds of player exist: native agents (Rust `Behaviour` implementations run by the engine) and external players over the GroundSim MCP server (`groundsim_mcp`, stdio JSON-RPC). In a non-legacy observation mode both receive their knowledge of hostile pieces from the same function, `observation::picture` ([observation-model.md](observation-model.md)), and both act only through actions that `HybridGroundRules::apply` validates. Neither reads the full world.

## Native agents

`HybridGroundBehaviour` wraps the side's doctrine (`TeamBehaviour`) and the support policies.

| Hook | Legacy mode | Non-legacy mode |
|---|---|---|
| `observe` (combatants) | doctrine sees the full observation (pre-2.1) | doctrine sees `restrict(observation)`; contacts in the picture that the piece's own radar did not produce are added to `last_seen` and to a `shared_enemies` belief (the pre-2.1 relay shape); posture `investigate`/`advance` becomes `intercept` when such contacts exist; belief `observation_mode` is set |
| `observe` (other kinds) | own beliefs unchanged | unchanged |
| `propose` (every kind) | full observation | `restrict(observation)` |

Per kind: GroundUnit and ArmoredUnit use the doctrine's GroundUnit code path (ArmoredUnit adds its move cadence and fuel check); LogisticsUnit and MedicalUnit use the V4 support policies; AerialUnit uses the scripted player ([game-rules.md](game-rules.md#rules-of-the-new-kinds)). Doctrines: `fsm`, `bt`, `utility`, `goap`, `bdi`, `rl`, `mlp`, `mlp2`, `mlp3`, `mlp4`, `mlp5`. The runner and MCP load the trained model files for the neural doctrines (`trained_team_behaviour`).

Opt-in agents ([agents-and-training.md](agents-and-training.md)): the retrained networks `mlp-21`, `mlp2-21`, `mlp3-21`, `mlp4-21`, `mlp5-21` (separate doctrines with their own weight files; a name whose file was not produced is an error), and the `+kinds` suffix on a side's agent name (for example `mlp5-21+kinds`, `utility+kinds`), which gives that side's ArmoredUnit and AerialUnit the kind-specific agents of `kind_agents.rs`. Those agents read the same `restrict(observation)` as the doctrine plus the piece's own beliefs: the tank its `last_seen`, the drone a `last_seen` and `zone_seen` memory that it keeps itself in `observe`. Without the suffix every path above is unchanged.

## MCP players

| Tool | 2.1 behaviour |
|---|---|
| `start_session` | Accepts `experiment` `a`..`n`, `scenario`, `observation_mode`, `scoring`, `composition`, plus the existing `seed`, `duration_ticks`, `red_ai`, `blue_ai`, `controlled_units`, `controlled_factions`. `controlled_factions` claims every piece of all five kinds |
| `get_unit_state` | Non-legacy: `visible_enemies` is `picture(viewer = this piece)` with `id`, `kind`, `x`, `y`, `hex_distance`, `in_weapon_range` (current sightings only), `shield`, `age`, `current`, `spotted_by`. Always: `observation_mode`, `piece` |
| `get_faction_view` | Non-legacy: `spotted_enemies` is `picture(viewer = none)`, the side-level picture, as `Sighting` objects. Always: `observation_mode`; each `friendly_units[]` entry has `piece` |
| `command_unit`, `command_faction` | `move` by `direction`, by `dx`/`dy`, or by absolute `x`/`y` (how an AerialUnit flies) |
| `step_simulation` | Stops the session when `decided_early` holds under the session's scoring rule |
| `list_units` | `kind` filter accepts `ArmoredUnit` and `AerialUnit` |

`piece` lists the declared 2.1 rules a player needs to plan (`armor`, `evasion`, `max_shield`, `move_interval_ticks`, `fuel_per_hex`, `max_move_hexes`, `fuel_per_move`, `ammo_capacity`, `fuel_capacity`, `shares_sightings`); it is `null` for legacy kinds. Orders sent after reading a view are applied on the next tick.

A faction view is a commander's view: it fuses every friendly report, so `local` and `shared` give a commander the same picture. A native piece in `local` mode sees less. This is intended (experiment L compares the two architectures) and is a difference in viewer, not in contract.

## MCP wire changes

All changes are additive; owner sign-off pending.

| Where | Change | Present in pre-2.1 (A–F, legacy) sessions |
|---|---|---|
| `start_session` input | `scenario`, `observation_mode`, `scoring`, `composition` | optional; `composition` is accepted but not declared in the tool's `inputSchema` |
| `start_session` input/output | `red_ai`/`blue_ai` accept the `*-21` names and the `+kinds` suffix; output `kind_agents` (`red`, `blue`, `weights`: `reference` or `trained` per kind) | output key only when a side uses `+kinds` |
| `command_unit` / `command_faction` input | `x`, `y` for `move` | optional |
| `get_unit_state` output | `observation_mode`, `piece` | yes (`"legacy"`, `null`) |
| `visible_enemies[]`, `spotted_enemies[]` | `Sighting` fields (`age`, `current`, `spotted_by`, ...) | no (pre-2.1 shape kept) |
| `get_faction_view` output | `observation_mode`, `friendly_units[].piece` | yes |
| `match_result` | `scoring`, `observation`, `detail` (full `MatchResult`) | no: only when the rule is not `legacy-mcp` or observation is not `legacy` |

Rust API added on `GroundSimMcpServer` for in-process consumers: `start_experiment`, `enable_event_journal`, `take_event_journal`, `world`, `result`, `experiment_summary`.

## LLM test double

`llm_double::commander_orders` plays a whole side through `get_faction_view` and `command_faction`, exactly as a language-model player would. It is deterministic, local and rule-based: focus fire on the weakest reachable current sighting, resupply when empty, advance towards sightings or zones, scripted aircraft patrol, logistics serves the neediest shooter, medics treat the most damaged GroundUnit. It is not an LLM and results obtained with it say nothing about any language model. It is much weaker than the `utility` doctrine ([limitations.md](limitations.md)). No real LLM has been run against the 2.1 interface.
