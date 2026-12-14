# Limitations and open points

GroundSim 2.1 is a fictional computer game. Its pieces, parameters and results describe the game only: no physical system, real-world specification or real-world performance is modelled or claimed. Passing tests are evidence for the stated local scope, not certification.

## Game model

| Item | State |
|---|---|
| Distance metrics | Radar and weapon range use Euclidean distance on offset coordinates; movement, zones and service ranges use hex distance. Kept as is for compatibility and documented |
| ArmoredUnit agents | Without `+kinds`, driven by doctrines and networks trained only on GroundUnit; out of distribution. Network input and output dimensions were not changed. Opt-in kind agents and retrained `*-21` networks: [agents-and-training.md](agents-and-training.md) |
| Healing | ArmoredUnit and AerialUnit cannot be restored by MedicalUnits (recorded as a G confound). The `kinds::max_shield` comment says it is used for medical restoration, but `restore_health` still uses its own table and rejects 2.1 kinds |
| 0-fuel aircraft | An AerialUnit at 0 fuel stays alive and keeps spotting. Owner sign-off pending |
| Legacy single-resource transfer | No cap and no resource-type check for legacy kinds; kept for compatibility. 2.1 kinds are checked |
| Point costs | ArmoredUnit 3.0 and AerialUnit 0.75 are provisional; legacy-kind cost 1.0 is assumed. The runner's `point_cost` and the G/H research notes both include support pieces (4.0 per side) ([experimental-design.md](experimental-design.md#point-costs)) |
| Composition | Removing pieces keeps the lowest-numbered ids, which also changes the starting layout (recorded as a G and H confound) |
| Line-ups | The armor scenarios define 10 GroundUnit, 2 ArmoredUnit, 2 AerialUnit, 2 LogisticsUnit and 2 MedicalUnit per side, so the largest line-up is 10/2/2 plus support; 10/2/1 is the largest one trained on. More pieces need a new scenario file |
| Scaled boards | `board` stretches the 50×25 layout per axis (`scale_board`); it is not a designed scenario. Unit spacing grows with the board, positions are rounded per axis, and on the odd-r hex grid a mirrored pair on an odd row is not exactly symmetric (as on the stock board). Boards may only grow. The `board_duration` rule (time limit ∝ width + height) is a simple choice, not tuned |

## Observation

| Item | State |
|---|---|
| MCP `sd_stocks` under F | The faction view's `sd_stocks` shows current rather than delayed stocks under experiment F |
| Rune viewer fog | The Rune client has its own fog toggle that re-implements the radar rule instead of using `observation::picture`; existing gap against ADR-014 |

## Agents and interfaces

| Item | State |
|---|---|
| LLM interface | Validated only with the deterministic test double (`llm_double`). No real LLM run, no paid inference used |
| `rl` doctrine | In the runner and MCP no trained `rl` weights are loaded (`trained_team_behaviour` never calls `with_rl_weights`), so `rl` plays with the hand-written `utility` weights and makes the same decisions as `utility`; only its `doctrine` belief differs. It was not retrained |
| Test double strength | Much weaker than the `utility` doctrine, so L and the `llm-double` arms of M confound "centralized" or "LLM interface" with "weak player" |
| Trained networks in MCP | MCP neural doctrines (`mlp`..`mlp5`) now load the trained model files; before 2.1 they used untrained seeded networks. A behaviour change for A–F MCP sessions too; to be confirmed by the owner |
| Pre-2.1 benchmark | `bench_hybrid` without `--experiment` now excludes failed simulations from its figures and prints their count; before, they were scored |
| Scoring rules | `doctrine.rs` tournament scoring is a separate fourth rule, out of scope. `LegacyBench` reproduces the pre-2.1 benchmark rule for the 2.1 runner, but the pre-2.1 benchmark path still computes its own result inline |
| Board-size dependence of the old networks | `mlp`..`mlp5` and their `-21` retrains keep their input definitions (legacy). Inputs that depend on absolute size or time: `tick_urgency` = tick / 100 clipped to 1 (`mlp2`, `mlp3`, `mlp4`, `mlp5`) saturates at tick 100, before the end of 110- or 130-tick matches on larger boards; `dist_to_zone_norm` = Manhattan distance / max(width, height) clipped to 1 (`mlp3`, `mlp4`, `mlp5`) shrinks for the same distance on a larger board; edge proximity (`1 − edge distance / 6`) and the count features (threats / 4, allies / 3, local outnumbering, radar balance over seen and shared enemies) are in absolute hexes and pieces, so a larger line-up shifts them. Step-wise progress features (enemy, ally, zone, memory) are ±1 per step and size-free. Round 2 trains over several boards so the weights adapt to these inputs; the inputs themselves are unchanged |
| Kind agents and board size | `ArmorPolicy` and `AerialPolicy` features are per-step progress (bounded by one hex for the tank and by `max_move_hexes` for the drone), local counts, fuel margin in units of reach and capped spacing (10 hexes); none uses absolute position or board size, so they were not changed. The fallback board (50×25) is used only when an observation has no `Environment` |
| Scripted drone | `propose_aerial` (drones without `+kinds`) changes its patrol zone every 6 ticks regardless of distance, so on larger boards it turns before reaching distant zones. Not changed: G–N results depend on it |
| Scripted roles | `HybridGroundBehaviour` legacy roles use fixed offsets from the board edges (for example flank lanes at rows 1 and height − 2, rear points width − 6 / 5); they follow the board size but not its proportions |
| Spectator | `clients/dionysus-ui-rune/examples/groundsim_hybrid.rs` reads `grid_w`/`grid_h` from the stream (default 60×43, clamped to 5–80) and fits the hexes to the panel, so it does not assume 50×25. `hybrid_director` sends the board size from the world; its `--board` flag applies the same `board_duration` rule as an experiment file's `board` field unless `--duration-ticks` is given (the SimManager passes `--duration-ticks`, so its match length is the one it chooses). `groundsim_mcp --watch` still hard-codes `grid_w=60|grid_h=43` in its spectator line, which is wrong on any other board: the watcher only reads `get_battlefield_summary` over MCP, which carries no board size, and adding one is a wire change needing ADR review, so it was not changed |
| Experiment fields | 2.1 fields rely on the hybrid `ExperimentConfig` ignoring unknown fields. Adding `deny_unknown_fields` there would break G–N |

## Experiments

| Item | State |
|---|---|
| H | Unequal starting cost in `aerial_added` (recorded in the file); `cost_adjusted` arm exists |
| N validation | N declares only held-out seeds; how it is validated without touching them is not determined |
| Results | Evaluation of I–O recorded in [experimental-results.md](experimental-results.md). The result JSON files are git-ignored; O was run only with round-2 models |
| **G regression of round-2 models** | With round-2 `*-21` files, every trained-agent arm of G (5 GroundUnit + 1 ArmoredUnit against 8 GroundUnit, no drone, 50×25) is below 0.500 and below its round-1 value with non-overlapping intervals (`mlp5-21` vs `mlp5` 0.507 → 0.362). Likely, not proven: round 2 trains mostly on drone line-ups and larger boards, G's composition on 50×25 is a small share of training, and the 96-game gate never plays G. Round-2 files should not be used for asymmetric drone-free line-ups without re-checking; round-1 files are kept under `data/hybrid/training/*-round1.json` ([experimental-results.md](experimental-results.md#g-regression)) |
| Side asymmetry | Blue wins more often in most arms; the N layout strongly (red/blue 132/268 in `layout_only`, 80/320 under `delayed:3`). Mirroring cancels it in the win score only |
| Balance | A 45–55 % win score is a screening criterion, not proof of fairness |
| Multiple comparisons | No correction applied |
| Legacy baseline | `data/hybrid/ground-hybrid-scenario.json` (experiments A–F) was resized to 60×43 by owner decision in a parallel change and the fixture was re-recorded (commit `d0b4a0b`); the board-size work in `experiment.rs` does not touch that file or the A–F path |
| Regression scope | The digest baseline covers A–F and the ground scenario through the hybrid coordinator only ([regression-baseline.md](regression-baseline.md#scope-limits)) |
