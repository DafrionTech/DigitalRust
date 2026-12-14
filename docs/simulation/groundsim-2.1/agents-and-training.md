# Kind-specific agents and retraining

GroundSim is a fictional computer game; every number here is a game parameter or a game result. Status: implemented locally, decisions **Proposed** (ADR-029 GroundSim 2.1 amendment, decision 7), owner approval pending. Nothing below is evaluation evidence: the evaluation and held-out seed sets were not played.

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

## Training logs and results

Each run writes `examples/groundsim/data/hybrid/training/<target>-v21-training.json` (generations run, seeds, validation history, baseline and best validation scores, saved or not, wall time under `timing`). These logs are the evidence; the table repeats them.

| Target | Output file | Generations run | Wall time (s, 12 threads) | Validation win score baseline → best (points diff) | Saved |
|---|---|---|---|---|---|
| `mlp` | `mlp-v21-policy.json` | 20 / 28 | 450 | 0.167 (-36.96) → 0.458 (-18.42) | yes |
| `mlp2` | `mlp2-v21-policy.json` | 24 / 28 | 494 | 0.417 (-7.21) → 0.625 (+13.04) | yes |
| `mlp3` | `mlp3-v21-policy.json` | 28 / 28 | 557 | 0.542 (+2.67) → 0.625 (+16.75) | yes |
| `mlp4` | `mlp4-v21-policy.json` | 12 / 28 | 238 | 0.625 (+14.79) → 0.625 (+14.79) | no: gate not passed, no file, `mlp4-21` is an error |
| `mlp5` | `mlp5-v21-policy.json` | 16 / 28 | 315 | 0.500 (+5.58) → 0.542 (+6.67) | yes |
| `armor` | `armor-policy.json` | 28 / 28 | 558 | 0.500 (+5.62) → 0.583 (+11.54) | yes |
| `aerial` | `aerial-policy.json` | 16 / 28 | 434 | 0.667 (+27.21) → 0.708 (+26.17) | yes |

Run on 2026-12-13 with the command above (population 10 and 28 generations instead of 12 and 40, cut evenly to keep the set under about 90 minutes). Gains are 1 to 7 wins in 24 games (`mlp5`, `aerial`: one game; `armor`, `mlp3`: two); gains of one or two games are within the noise of 24 games. Baselines differ by target because the starting weights and the opponent pool differ.

A validation win score is measured on 24 games against the opponent pool above and is in-distribution for G and I; it is not an evaluation result. Experiment N (unseen configuration) is the held-out check and was not run here.
