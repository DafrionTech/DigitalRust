# Kind-specific agents and retraining

GroundSim is a fictional computer game; every number here is a game parameter or a game result. Status: implemented locally, decisions **Proposed** (ADR-029 GroundSim 2.1 amendment, decision 7), owner approval pending. Nothing below is evaluation evidence; evaluation results are in [experimental-results.md](experimental-results.md).

## Agents and names

| Name (runner `--red-agent`/`--blue-agent`, MCP `red_ai`/`blue_ai`) | What plays |
|---|---|
| `fsm`, `bt`, `utility`, `goap`, `bdi`, `rl`, `mlp`, `mlp2`, `mlp3`, `mlp4`, `mlp5` | Unchanged. Tank through the GroundUnit code path of the doctrine (cadence and fuel check added), drone through the scripted player |
| `mlp-21`, `mlp2-21`, `mlp3-21`, `mlp4-21`, `mlp5-21` | Retrained network, same architecture and dimensions as the old one, weights from `data/<name with -v21>-policy.json` (for example `data/mlp5-v21-policy.json`). A separate doctrine, so `mlp5-21` can play `mlp5`. Available only where the file exists (see results); otherwise the name is an error. Not available in the legacy `groundsim` binary |
| any of the above + `+kinds` (for example `mlp5-21+kinds`, `utility+kinds`) | Same, but that side's ArmoredUnit and AerialUnit use the kind-specific agents below |

`rl` was not retrained: in the runner and MCP no trained `rl` weights are loaded, so it plays exactly like `utility` ([limitations.md](limitations.md)).

## Kind-specific agents (`src/kind_agents.rs`)

Both are linear scorers over candidate actions, in the style of `SupportPolicy`. `Default` weights are a hand-written reference player; a trained JSON file, when present and embedded, is the learned player. With `+kinds` and no trained file the reference weights are used; the runner manifest (`manifest.kind_agent_weights`) and the MCP `start_session` output (`kind_agents.weights`) say `reference` or `trained` per kind.

Both read only their observation: in non-legacy modes `observation::restrict` (current sightings with id, kind, team, position, shield and weapon range) plus the piece's own beliefs. Remembered contacts are never shoot targets.

**`ArmorPolicy`** (14 weights). Coded rule: reload at the friendly depot when within 2 hexes and short of ammo or fuel. Candidates: shoot each visible hostile piece within both radar and weapon range (only with ammo > 0); move to each free neighbour (only on cadence ticks with enough fuel, enforced in code); hold; request supply (only when ammo or fuel is at most a quarter of capacity). Features: kill chance (target shield ≤ own damage), target frailty (1 / shots to kill), ammo fraction, progress towards the piece's goal zone (else the nearest zone), progress towards the nearest known enemy (current or `last_seen`), threats at the cell × (1 − shield / max shield), own armor × threats, adjacent allies, fuel fraction, progress towards the depot when low. Capacities, ranges, cadence and costs are read from the piece's properties.

**`AerialPolicy`** (8 weights). Never shoots. Coded rules (the same as the scripted player): reload at the depot; head home when the remaining orders only just cover the trip. Otherwise it scores every cell within `max_move_hexes` from which it can still get home, and holding: margin from the nearest known shooter's reach (distance − (range + 1), clipped to ±3), progress towards the nearest remembered but not currently seen enemy, contacts within radar of the cell, progress towards the zone visited longest ago, fuel margin, spacing from friendly drones, progress towards the friendly combat centroid, hold bias. Its memory (`last_seen` for 20 ticks, `zone_seen` within 3 hexes) is kept in its own beliefs by `observe`, only for a side that opted in.

## Trainer (`src/bin/train_v21.rs`)

One evolution-strategies loop over a flat weight vector: antithetic pairs, normalized fitness, Adam step, warm start from the old weights (networks) or the reference weights (kind agents; searched in units of each starting weight). Games are built with `experiment::build_experiment_with`, `shared` observation, authoritative scoring, 80 ticks. Fitness per game: 100 × win score (draw 0.5) + 0.5 × points difference clipped to ±60.

- Compositions: experiment G arm `armor_vs_ground` (5 GroundUnit + 1 ArmoredUnit against 8 GroundUnit) and experiment I (8 + 1 + 1 each side), alternating by seed. `aerial` uses I only, because G fields no drone.
- Opponent pool, rotated per seed: the frozen old network of the same family (networks) or the frozen ground doctrine without kind agents (`armor`, `aerial`), and `utility`.
- `armor` and `aerial` train with the trained side on `mlp5-21` if its gate passed, else `mlp5`. `armor` trains with the reference drone agent; `aerial` with the trained tank agent if `armor` passed, else the reference one.
- Seeds: generation `g` plays seeds `60000 + (g − 1) × 4` to `+ 3`, each mirrored (8 games per candidate). Validation: seeds 70000–70011 mirrored (24 games) every 4 generations and at the last one.
- Stopping: at most `--gens` generations; stop after 3 validations without a new best.
- Gate: a file is written only if the best validation win score is strictly greater than the starting weights' win score on the same 24 games. The old files are never written.
- Deterministic for a given command: all randomness is drawn in the main thread and results are collected in input order, so `--threads` does not change the outcome.

```sh
cargo build --release -p groundsim --bin train_v21
for t in mlp mlp2 mlp3 mlp4 mlp5 armor aerial; do
  ./target/release/train_v21 --target $t --threads 12 --pop-pairs 5 --gens 28
done
```

`--timing` plays only the baseline validation and prints seconds per game. After a run that saves a file, add it to `experiment::v21_policy_json` (networks) or `ArmorPolicy::trained` / `AerialPolicy::trained` (kind agents) with `include_str!`, so the binaries embed it.

## Training logs and results (round 1)

The round-1 logs and replaced files are kept as evidence under `examples/groundsim/data/hybrid/training/` with a `-round1` suffix (`<target>-v21-training-round1.json`, and `<file>-round1.json` for each policy file round 2 replaced); no code loads them. Each run writes `examples/groundsim/data/hybrid/training/<target>-v21-training.json` (generations run, seeds, validation history, baseline and best validation scores, saved or not, wall time under `timing`). These logs are the evidence; the table repeats them.

| Target | Output file | Generations run | Wall time (s, 12 threads) | Validation win score baseline → best (points diff) | Saved |
|---|---|---|---|---|---|
| `mlp` | `mlp-v21-policy.json` | 20 / 28 | 450 | 0.167 (-36.96) → 0.458 (-18.42) | yes |
| `mlp2` | `mlp2-v21-policy.json` | 24 / 28 | 494 | 0.417 (-7.21) → 0.625 (+13.04) | yes |
| `mlp3` | `mlp3-v21-policy.json` | 28 / 28 | 557 | 0.542 (+2.67) → 0.625 (+16.75) | yes |
| `mlp4` | `mlp4-v21-policy.json` | 12 / 28 | 238 | 0.625 (+14.79) → 0.625 (+14.79) | no: gate not passed, no file (round 2 produced one) |
| `mlp5` | `mlp5-v21-policy.json` | 16 / 28 | 315 | 0.500 (+5.58) → 0.542 (+6.67) | yes |
| `armor` | `armor-policy.json` | 28 / 28 | 558 | 0.500 (+5.62) → 0.583 (+11.54) | yes |
| `aerial` | `aerial-policy.json` | 16 / 28 | 434 | 0.667 (+27.21) → 0.708 (+26.17) | yes |

Run on 2026-12-13 with the command above (population 10 and 28 generations instead of 12 and 40, cut evenly to keep the set under about 90 minutes). Gains are 1 to 7 wins in 24 games (`mlp5`, `aerial`: one game; `armor`, `mlp3`: two); gains of one or two games are within the noise of 24 games. Baselines differ by target because the starting weights and the opponent pool differ.

A validation win score is measured on 24 games against the opponent pool above and is in-distribution for G and I; it is not an evaluation result. Experiment N (unseen configuration) is the held-out check ([experimental-results.md](experimental-results.md)).

## Round 2: board sizes and line-ups

The owner plans a larger line-up (one more tank, the drone) on a bigger board and has chosen **60×43** as the target. Round 2 trains over several boards and line-ups so the agents do not depend on one size, and keeps 70×51 out of training as the held-out check (experiment O, [experimental-design.md](experimental-design.md)).

- Boards: four slots 50×25, 50×35, 60×43, 60×43, so 60×43 is drawn for about half of the training games. The armor scenario is stretched per axis by `experiment::scale_board` (mirror pairs kept; zones spread over the extra rows); time limit `board_duration`: 80 × (W + H) / 75, rounded up (80, 91, 110 ticks).
- Line-ups per side (GroundUnit / ArmoredUnit / AerialUnit, plus 2 logistics and 2 medical units): 8/1/1, 10/1/1, 10/2/1, built from experiment I's settings; non-drone targets also train on experiment G `armor_vs_ground` (5/1/0 vs 8/0/0). The armor scenarios define 10/2/2 per side, so 10/2/1 is the largest line-up with one drone; no pieces were added.
- Per training game, board slot, line-up and opponent are drawn from `splitmix64(seed)`; seeds as in round 1 (60000 + (g − 1) × 4 … + 3, mirrored).
- Validation: seeds 70000–70011, each on all four board slots, line-up (seed + slot) mod 3 of the symmetric line-ups, opponent (seed + slot) mod 2, mirrored: **96 games, 48 on 60×43**. The 60×43 score is reported separately.
- Warm start from the round-1 file (`mlp4`: the old `mlp4` file; there is no round-1 `mlp4` file). Gate: a training checkpoint must have a strictly higher 96-game win score than **both** the original weights (old network file, or the reference kind weights) and the round-1 file. This is stricter than the brief's gate (original only): it keeps a round-1 file that is better than every round-2 checkpoint. A passing file replaces the round-1 file, which is first moved to `data/hybrid/training/` with a `-round1` suffix; the round-1 log is moved the same way.
- `armor` and `aerial` freeze the round-2 `mlp5-21` (trained first). `armor` plays with the round-1 trained drone agent as partner (round 1: reference drone); `aerial` with the round-2 tank agent.
- Commands: [reproducibility.md](reproducibility.md#commands) (`--pop-pairs 5 --gens 28`, 12 threads). Logs: `<target>-v21-training.json` (schema `groundsim-2.1-training-log/2`, with `validation_original`, `validation_round1`, `validation_best` and their `_60x43` subsets).

Results, run on 2026-12-13 (win score, draw = 0.5; W-L-D over 96 games, of which the 60×43 subset is 48):

| Target | Gens run (best) | Wall time (s) | Original weights | Round-1 file | Round-2 best | 60×43: original / round-1 / best | Outcome |
|---|---|---|---|---|---|---|---|
| `mlp` | 16 (4) | 894 | 0.250 (9-57-30) | 0.464 (40-47-9) | 0.604 (58-38-0) | 0.250 / 0.365 / 0.667 | replaced |
| `mlp2` | 12 (–) | 633 | 0.479 (46-50-0) | 0.646 (62-34-0) | no checkpoint above 0.646 | 0.521 / 0.708 / – | kept round-1 file |
| `mlp3` | 20 (8) | 1016 | 0.531 (51-45-0) | 0.594 (57-39-0) | 0.656 (63-33-0) | 0.604 / 0.625 / 0.625 | replaced |
| `mlp4` | 20 (8) | 931 | 0.542 (52-44-0) | none | 0.750 (72-24-0) | 0.604 / – / 0.708 | new file `mlp4-v21-policy.json`; `mlp4-21` now available |
| `mlp5` | 28 (20) | 1279 | 0.542 (52-44-0) | 0.531 (51-45-0) | 0.677 (65-31-0) | 0.542 / 0.500 / 0.729 | replaced |
| `armor` | 20 (8) | 985 | 0.604 (58-38-0) | 0.708 (68-28-0) | 0.750 (72-24-0) | 0.646 / 0.729 / 0.771 | replaced |
| `aerial` | 12 (–) | 707 | 0.719 (69-27-0) | 0.750 (72-24-0) | no checkpoint above 0.750 | 0.750 / 0.771 / – | kept round-1 file |

Total wall time about 107 minutes. Reading the table: these are validation scores against the training opponent pool, not evaluation results. Opponents differ by target (frozen old network of the same family, or frozen `mlp5-21` without kind agents), so rows are not comparable with each other. Round-1 `mlp5` did not beat the original `mlp5` on the larger boards (0.531 vs 0.542); round 2 did (0.677). The `armor` and `aerial` round-1 rows are measured with the round-2 `mlp5-21` and partner weights, not as in round 1. With 96 games, a win-score difference of about 0.1 is roughly two standard errors; the `armor` gain over its round-1 file (+4 games) is within noise.

### Development checks (seeds 1000–1009 mirrored, 20 games per arm)

Experiment O (held-out 70×51, 10/2/1, 130 ticks), 0 failed games, 0 conservation violations, seed-level bootstrap 95 % intervals:

| Arm | A W-L-D | Win score [interval] | Points diff [interval] |
|---|---|---|---|
| `control` utility vs utility | 10-10-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] |
| `mlp5-21` vs `mlp5` | 14-6-0 | 0.700 [0.500, 0.900] | +31.35 [−1.20, +66.80] |
| `mlp5-21` vs `utility` | 16-4-0 | 0.800 [0.650, 0.950] | +57.90 [+26.65, +85.10] |
| `mlp5-21+kinds` vs `mlp5-21` | 10-10-0 | 0.500 [0.300, 0.700] | +6.10 [−20.60, +31.65] |
| `utility+kinds` vs `utility` | 13-7-0 | 0.650 [0.450, 0.850] | +17.45 [−13.80, +49.15] |

60×43 target board (a training board, so in-distribution in size), 10/2/1, 110 ticks, scratch experiment file (O's settings with `board` 60×43): `mlp5-21+kinds` vs `mlp5` 14-6-0, 0.700 [0.500, 0.900], points +49.40 [+22.05, +74.05]; `mlp5-21+kinds` vs `utility` 19-1-0, 0.950 [0.850, 1.000], points +75.70 [+46.05, +106.05]. 0 failed games.

Ten seeds are a development check only. The O evaluation (40000–40199) and the round-2 re-run of the trained-agent arms of G–N are in [experimental-results.md](experimental-results.md); round-2 models lose every trained-agent arm of G, the one composition the round-2 gate does not play.
