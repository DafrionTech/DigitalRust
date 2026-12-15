# Experimental results

GroundSim is a fictional computer game; every number below is a game result for fictional game parameters. These results are screening evidence for the game only: no certification, no real-world claim.

## Method

- Seeds: 200 independent seeds per arm, each played twice with the sides exchanged (mirrored), so 400 games per arm. Evaluation seeds 40000–40199 for G–M and O; held-out seeds 50000–50199 for N. All games are local deterministic agents (`manifest.external_inference`: `none (local deterministic agents only)`).
- Statistics: win score = side A wins + 0.5 × draws over games; its 95 % interval and the points-difference interval (side A minus side B) are seed-level paired bootstrap intervals (`summary.paired_by_seed`, 2000 resamples). The strict-win Wilson interval treats the 400 games as independent and is shown for reference only.
- Reading: an arm whose win-score interval excludes 0.500 is reported as a difference; one inside the 45–55 % band, or whose interval includes 0.500, is a screening result, not evidence of balance or of no effect. No correction for multiple comparisons is applied.

Side A is red in the unmirrored game. G–N play the armor scenarios (50×25, 80 ticks; N uses the `armor-n` layout); O plays the armor scenario stretched to 70×51 (130 ticks) with 10 GroundUnit + 2 ArmoredUnit + 1 AerialUnit per side.

## Run record and evidence files

| Run | Scope | Models | Result files | Wall time (12 threads) |
|---|---|---|---|---|
| Round 1 | every arm of I, J, G, H, K, L, M, N | round-1 `*-21` and kind-agent files | `results/eval-{i,j,g,h,k,l,m,n}.json` | I 941 s, J 227 s, G 401 s, H 478 s, K 336 s, L 302 s, M 571 s, N 462 s |
| Round 2 | only arms that use `*-21` or `+kinds` agents, plus every arm of O | round-2 files (current `examples/groundsim/data/`) | `results/round2/eval-<exp>-<arm>.json` | 66–418 s per arm |

Paths are relative to this folder. Schema `groundsim-2.1-experiment-result/1`; 0 failed games and 0 conservation violations in every arm. The files were written on 2026-12-13 (file modification time); the git revision and working-tree state were not recorded in them. The result files are git-ignored (about 99 MB for round 1 and 47 MB for round 2); to regenerate them, build `bench_hybrid` in release mode and run the two scripts in [reproducibility.md](reproducibility.md#evaluation-scripts) with the matching model files in `examples/groundsim/data/` (round 1: the `*-round1.json` files under `data/hybrid/training/` in place of the current ones).

In round 2, `mlp2-21` and the drone agent (`aerial`) did not pass the gate and kept their round-1 weights, so H `utility_kinds_vs_utility` (drones only, no tank) used the same models in both rounds and its two files give identical summaries. `mlp4-21` exists only from round 2 and no evaluated arm uses it.

## Per-arm results

Win score and points difference are side A's. "–" in the model-round column: the arm uses no trained 2.1 file and was played once (round 1), except O (round 2 only).

### I

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 184 / 216 / 0 |
| `mlp4_vs_utility` | `mlp4` vs `utility` | – | 400 / 0 | 193-206-1 | 0.484 [0.443, 0.525] | −7.00 [−12.45, −1.66] | [0.434, 0.531] | 199 / 200 / 1 |
| `bt_vs_utility` | `bt` vs `utility` | – | 400 / 0 | 175-225-0 | 0.438 [0.403, 0.475] | −10.54 [−15.64, −5.47] | [0.390, 0.486] | 171 / 229 / 0 |
| `mlp5_21_vs_mlp5` | `mlp5-21` vs `mlp5` | round 1 | 400 / 0 | 223-177-0 | 0.557 [0.512, 0.603] | +6.88 [+1.55, +12.01] | [0.509, 0.605] | 205 / 195 / 0 |
| `mlp5_21_vs_mlp5` | `mlp5-21` vs `mlp5` | round 2 | 400 / 0 | 234-166-0 | 0.585 [0.542, 0.630] | +13.03 [+7.50, +18.81] | [0.536, 0.632] | 196 / 204 / 0 |
| `mlp5_21_vs_utility` | `mlp5-21` vs `utility` | round 1 | 400 / 0 | 242-158-0 | 0.605 [0.562, 0.645] | +15.60 [+10.03, +20.70] | [0.556, 0.652] | 180 / 220 / 0 |
| `mlp5_21_vs_utility` | `mlp5-21` vs `utility` | round 2 | 400 / 0 | 245-155-0 | 0.613 [0.568, 0.655] | +19.28 [+14.25, +24.34] | [0.564, 0.659] | 157 / 243 / 0 |
| `mlp5_21_kinds_vs_mlp5_21` | `mlp5-21+kinds` vs `mlp5-21` | round 1 | 400 / 0 | 224-175-1 | 0.561 [0.520, 0.603] | +12.68 [+7.41, +18.24] | [0.511, 0.608] | 204 / 195 / 1 |
| `mlp5_21_kinds_vs_mlp5_21` | `mlp5-21+kinds` vs `mlp5-21` | round 2 | 400 / 0 | 224-176-0 | 0.560 [0.517, 0.603] | +9.06 [+3.12, +14.88] | [0.511, 0.608] | 198 / 202 / 0 |

### J

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control_shared` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 190 / 210 / 0 |
| `shared_vs_local` | `utility` vs `utility` (red=shared,blue=local) | – | 400 / 0 | 191-208-1 | 0.479 [0.435, 0.524] | −5.00 [−10.30, +0.48] | [0.429, 0.526] | 177 / 222 / 1 |

### G

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 198 / 202 / 0 |
| `armor_vs_ground` | `utility` vs `utility` | – | 400 / 0 | 210-190-0 | 0.525 [0.485, 0.562] | +1.00 [−4.66, +6.27] | [0.476, 0.573] | 176 / 224 / 0 |
| `mlp5_21_vs_mlp5` | `mlp5-21` vs `mlp5` | round 1 | 400 / 0 | 203-197-0 | 0.507 [0.468, 0.550] | +5.85 [+0.28, +11.34] | [0.459, 0.556] | 211 / 189 / 0 |
| `mlp5_21_vs_mlp5` | `mlp5-21` vs `mlp5` | round 2 | 400 / 0 | 145-255-0 | 0.362 [0.318, 0.405] | −18.66 [−25.39, −11.90] | [0.317, 0.411] | 183 / 217 / 0 |
| `mlp5_21_vs_utility` | `mlp5-21` vs `utility` | round 1 | 400 / 0 | 222-178-0 | 0.555 [0.512, 0.598] | +3.16 [−2.87, +9.09] | [0.506, 0.603] | 204 / 196 / 0 |
| `mlp5_21_vs_utility` | `mlp5-21` vs `utility` | round 2 | 400 / 0 | 173-227-0 | 0.432 [0.385, 0.475] | −11.70 [−17.77, −5.28] | [0.385, 0.481] | 161 / 239 / 0 |
| `mlp5_21_kinds_vs_mlp5_21` | `mlp5-21+kinds` vs `mlp5-21` | round 1 | 400 / 0 | 233-167-0 | 0.583 [0.540, 0.625] | +14.31 [+8.03, +20.66] | [0.534, 0.630] | 201 / 199 / 0 |
| `mlp5_21_kinds_vs_mlp5_21` | `mlp5-21+kinds` vs `mlp5-21` | round 2 | 400 / 0 | 169-231-0 | 0.422 [0.375, 0.468] | −15.31 [−21.91, −8.46] | [0.375, 0.471] | 191 / 209 / 0 |

### H

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 198 / 202 / 0 |
| `aerial_added` | `utility` vs `utility` | – | 400 / 0 | 231-169-0 | 0.578 [0.540, 0.615] | +5.42 [−0.56, +11.49] | [0.529, 0.625] | 181 / 219 / 0 |
| `cost_adjusted` | `utility` vs `utility` | – | 400 / 0 | 171-229-0 | 0.427 [0.388, 0.472] | −12.60 [−18.86, −5.72] | [0.380, 0.476] | 157 / 243 / 0 |
| `utility_kinds_vs_utility` | `utility+kinds` vs `utility` | round 1 | 400 / 0 | 189-211-0 | 0.472 [0.432, 0.512] | −4.17 [−10.08, +1.51] | [0.424, 0.521] | 167 / 233 / 0 |
| `utility_kinds_vs_utility` | `utility+kinds` vs `utility` | round 2 | 400 / 0 | 189-211-0 | 0.472 [0.432, 0.512] | −4.17 [−10.08, +1.51] | [0.424, 0.521] | 167 / 233 / 0 |

### K

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control_shared` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 184 / 216 / 0 |
| `perfect_vs_shared` | `utility` vs `utility` (red=perfect,blue=shared) | – | 400 / 0 | 211-189-0 | 0.527 [0.487, 0.568] | +3.92 [−1.03, +8.71] | [0.479, 0.576] | 177 / 223 / 0 |

### L

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 184 / 216 / 0 |
| `commander_vs_per_piece` | `llm-double` vs `utility` | – | 400 / 0 | 13-387-0 | 0.033 [0.018, 0.050] | −58.01 [−60.94, −55.03] | [0.019, 0.055] | 207 / 193 / 0 |

### M

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `scripted_bt_vs_scripted_utility` | `bt` vs `utility` | – | 400 / 0 | 201-199-0 | 0.502 [0.460, 0.542] | −2.85 [−8.68, +3.03] | [0.454, 0.551] | 185 / 215 / 0 |
| `neural_mlp4_vs_scripted_utility` | `mlp4` vs `utility` | – | 400 / 0 | 225-175-0 | 0.562 [0.517, 0.608] | +8.89 [+2.08, +15.62] | [0.514, 0.610] | 191 / 209 / 0 |
| `neural_mlp5_vs_scripted_utility` | `mlp5` vs `utility` | – | 400 / 0 | 202-198-0 | 0.505 [0.463, 0.542] | −2.54 [−8.74, +3.23] | [0.456, 0.554] | 190 / 210 / 0 |
| `llm_double_vs_scripted_utility` | `llm-double` vs `utility` | – | 400 / 0 | 21-379-0 | 0.052 [0.033, 0.075] | −60.55 [−63.58, −57.53] | [0.035, 0.079] | 215 / 185 / 0 |
| `llm_double_vs_neural_mlp4` | `llm-double` vs `mlp4` | – | 400 / 0 | 14-386-0 | 0.035 [0.018, 0.052] | −61.12 [−64.08, −58.24] | [0.021, 0.058] | 212 / 188 / 0 |
| `neural_mlp5_21_vs_scripted_utility` | `mlp5-21` vs `utility` | round 1 | 400 / 0 | 202-198-0 | 0.505 [0.460, 0.545] | +0.63 [−6.06, +7.47] | [0.456, 0.554] | 196 / 204 / 0 |
| `neural_mlp5_21_vs_scripted_utility` | `mlp5-21` vs `utility` | round 2 | 400 / 0 | 215-185-0 | 0.537 [0.492, 0.583] | +9.14 [+1.82, +16.45] | [0.489, 0.586] | 191 / 209 / 0 |

### N

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `layout_only` | `mlp4` vs `utility` | – | 400 / 0 | 206-194-0 | 0.515 [0.472, 0.557] | +2.62 [−2.35, +7.33] | [0.466, 0.564] | 132 / 268 / 0 |
| `layout_and_delay` | `mlp4` vs `utility` (delayed:3) | – | 400 / 0 | 232-168-0 | 0.580 [0.542, 0.618] | +13.77 [+9.05, +19.12] | [0.531, 0.627] | 80 / 320 / 0 |
| `mlp5_21_kinds_vs_mlp5` | `mlp5-21+kinds` vs `mlp5` | round 1 | 400 / 0 | 222-178-0 | 0.555 [0.507, 0.600] | +8.78 [+3.05, +14.49] | [0.506, 0.603] | 170 / 230 / 0 |
| `mlp5_21_kinds_vs_mlp5` | `mlp5-21+kinds` vs `mlp5` | round 2 | 400 / 0 | 231-169-0 | 0.578 [0.532, 0.623] | +16.74 [+11.56, +22.03] | [0.529, 0.625] | 173 / 227 / 0 |

### O

| Arm | Side A vs side B | Model round | Games / failed | A W-L-D | Win score [paired bootstrap 95 %] | Points diff [paired bootstrap 95 %] | Strict-win Wilson 95 % | Red / blue / draw wins |
|---|---|---|---|---|---|---|---|---|
| `control` | `utility` vs `utility` | – | 400 / 0 | 200-200-0 | 0.500 [0.500, 0.500] | +0.00 [+0.00, +0.00] | [0.451, 0.549] | 168 / 232 / 0 |
| `mlp5_21_kinds_vs_mlp5_21` | `mlp5-21+kinds` vs `mlp5-21` | round 2 | 400 / 0 | 267-132-1 | 0.669 [0.626, 0.714] | +33.85 [+27.16, +40.59] | [0.620, 0.712] | 164 / 235 / 1 |
| `mlp5_21_vs_mlp5` | `mlp5-21` vs `mlp5` | round 2 | 400 / 0 | 276-122-2 | 0.693 [0.652, 0.734] | +32.39 [+26.78, +38.41] | [0.643, 0.733] | 181 / 217 / 2 |
| `mlp5_21_vs_utility` | `mlp5-21` vs `utility` | round 2 | 400 / 0 | 322-78-0 | 0.805 [0.765, 0.843] | +52.52 [+47.29, +58.05] | [0.763, 0.841] | 176 / 224 / 0 |
| `utility_kinds_vs_utility` | `utility+kinds` vs `utility` | round 2 | 400 / 0 | 265-134-1 | 0.664 [0.623, 0.704] | +26.79 [+20.82, +32.76] | [0.615, 0.707] | 156 / 243 / 1 |

## Scorecard metrics that help explain outcomes

Mean per game, side A / side B (`summary.mean_metrics`). Information availability: mean share of alive hostile pieces a live friendly piece knows of.

| Experiment / arm | Round | Kills A / B | Zone ticks A / B | Information availability A / B |
|---|---|---|---|---|
| J `shared_vs_local` (A shared, B local) | – | 8.17 / 8.04 | 40.46 / 44.35 | 0.57 / 0.26 |
| K `perfect_vs_shared` (A perfect) | – | 8.45 / 8.52 | 40.86 / 36.09 | 1.00 / 0.70 |
| H `aerial_added` (A has 2 drones) | – | 6.92 / 7.46 | 44.98 / 38.64 | 0.76 / 0.56 |
| G `armor_vs_ground` (A 5 ground + 1 tank) | – | 8.18 / 4.70 | 35.28 / 42.80 | 0.55 / 0.55 |
| G `mlp5_21_vs_mlp5` | 1 | 8.19 / 5.22 | 40.55 / 39.46 | 0.58 / 0.58 |
| G `mlp5_21_vs_mlp5` | 2 | 7.07 / 6.27 | 36.66 / 46.39 | 0.58 / 0.59 |
| I `mlp5_21_vs_utility` | 2 | 8.86 / 8.94 | 58.53 / 37.15 | 0.73 / 0.71 |
| O `mlp5_21_vs_utility` | 2 | 6.31 / 6.96 | 71.08 / 15.59 | 0.38 / 0.36 |
| L `commander_vs_per_piece` (A test double) | – | 5.39 / 11.70 | 19.67 / 48.51 | 0.80 / 0.72 |

Sharing roughly doubles what a piece knows in J (0.57 vs 0.26) and perfect observation raises it to 1.00 in K, yet neither arm's win score differs from 0.500 at this sample size. The trained networks' wins in I and O come with more zone ticks at similar kills; in G round 2 `mlp5-21` holds fewer zone ticks than `mlp5` (36.66 vs 46.39), where round 1 held slightly more (40.55 vs 39.46). These are associations, not causes.

## Findings the intervals support

- **Round 2 is worse than round 1 on G.** All three trained-agent arms of G fall below 0.500 with round-2 models and their intervals do not overlap the round-1 intervals: `mlp5-21` vs `mlp5` 0.507 → 0.362, vs `utility` 0.555 → 0.432, `+kinds` vs without 0.583 → 0.422 (see [G regression](#g-regression)).
- I (50×25, 8 ground + 1 tank + 1 drone per side): `mlp5-21` beats `mlp5` (round 1 0.557, round 2 0.585) and `utility` (0.605, 0.613); `+kinds` beats the same network without kind agents (0.561, 0.560). `bt` loses to `utility` (0.438).
- O (held-out 70×51, round 2 only): `mlp5-21` vs `mlp5` 0.693, vs `utility` 0.805, `mlp5-21+kinds` vs `mlp5-21` 0.669, `utility+kinds` vs `utility` 0.664. All intervals lie above 0.600.
- N (held-out layout and seeds): `mlp5-21+kinds` beats `mlp5` in both rounds (0.555, 0.578); old `mlp4` beats `utility` under `delayed:3` observation (0.580).
- M: old `mlp4` beats `utility` (0.562); `mlp5-21` vs `utility` is above 0.500 in neither round (round 1 0.505, round 2 0.537, interval [0.492, 0.583]).
- H: two drones added to one side win (0.578); swapping one ground unit for one drone (`cost_adjusted`) loses (0.427).
- L and M: the LLM test double loses heavily to `utility` (L 0.033, M 0.052) and to `mlp4` (0.035). It is a local deterministic script, not an LLM.

## Findings the intervals do not support

- Any round-2 improvement over round 1 on I, M or N: round-2 values are higher but the round-1 and round-2 intervals overlap. A paired comparison across rounds on the same seeds was not computed.
- A composition effect in G `armor_vs_ground` (0.525 [0.485, 0.562]), although side A kills more (8.18 vs 4.70).
- A value of sharing in J (`shared_vs_local` 0.479 [0.435, 0.524]) or of perfect information in K (`perfect_vs_shared` 0.527 [0.487, 0.568]).
- A gain from kind agents for drones alone: H `utility_kinds_vs_utility` 0.472 [0.432, 0.512].
- A generalization gap in N: `layout_only` (old `mlp4` vs `utility`, 0.515 [0.472, 0.557]) against I `mlp4_vs_utility` (0.484 [0.443, 0.525]); the intervals overlap. In I, `mlp4` has a negative points difference (−7.00 [−12.45, −1.66]) with a win score that includes 0.500.
- G round 1 `mlp5-21` vs `mlp5`: win score 0.507 includes 0.500 although the points difference (+5.85 [+0.28, +11.34]) excludes 0.
- `scripted_bt_vs_scripted_utility` (0.502) and `neural_mlp5_vs_scripted_utility` (0.505) in M: no difference shown.
- Whether the O results hold for other line-ups or boards larger than 70×51: not run.

## Side effects: red/blue split

Mirroring cancels a side advantage in the win score but not in the per-side figures. Blue wins more often than red in 36 of the 44 arm runs. Large deviations (side A's win score as red / as blue):

| Arm | Red / blue / draw wins | A as red | A as blue |
|---|---|---|---|
| N `layout_only` | 132 / 268 / 0 | 0.345 | 0.685 |
| N `layout_and_delay` | 80 / 320 / 0 | 0.280 | 0.880 |
| O `control` (utility vs utility) | 168 / 232 / 0 | 0.420 | 0.580 |
| O `utility_kinds_vs_utility` | 156 / 243 / 1 | 0.555 | 0.772 |
| I `mlp5_21_vs_utility`, round 2 | 157 / 243 / 0 | 0.505 | 0.720 |
| H `cost_adjusted` | 157 / 243 / 0 | 0.320 | 0.535 |
| I `control` (utility vs utility) | 184 / 216 / 0 | 0.460 | 0.540 |

The `armor-n` layout of N favours blue strongly, and more so under `delayed:3`. A win score near 0.5 with such a split averages two different situations.

## G regression

Round-2 models lose all three trained-agent comparisons in G (5 GroundUnit + 1 ArmoredUnit against 8 GroundUnit, no drone, 50×25), where round-1 models won two of them. The same models win in I, N and O. **Likely explanation, not proven:** `train_v21` round 2 (`src/bin/train_v21.rs`, `LINEUPS` and the composition list in `main`) trains non-drone targets on four compositions, the three symmetric line-ups 8/1/1, 10/1/1 and 10/2/1 (all with a drone) and G `armor_vs_ground`, and draws the board per game from 50×25, 50×35, 60×43, 60×43. G's composition on G's 50×25 board is therefore a small share of round-2 training, where round 1 trained only on 50×25 with G `armor_vs_ground` and I `control`. The round-2 validation gate (96 games) plays only the three symmetric line-ups, so the gate never measured G. No ablation was run to test this. Until it is, round-2 `*-21` models should not be used for asymmetric, drone-free line-ups such as G without re-checking; round-1 files are kept as `data/hybrid/training/*-round1.json`.

## Open points

- N: old `mlp4` vs `utility` is 0.515 with shared observation and 0.580 under `delayed:3`, with a stronger blue advantage under delay. The cause is not known.
- G regression cause (above): not tested.
- The armor scenarios' blue advantage in utility-vs-utility controls (I, O) and the N layout is not explained.
- H `cost_adjusted` vs `aerial_added`: whether the loss comes from the drone swap or from the composition-removal rule (lowest ids kept, which changes the layout) is not separated ([limitations.md](limitations.md)).

## Not run

- Real LLM players: no LLM was run and no paid inference was used. Running them needs the owner's permission for credits.
- Experiment O with round-1 models: O was only run with round-2 models.
- A paired cross-round comparison, an ablation of the G regression, and the validation stage on development seeds for all arms (only O and a 60×43 check were run on 10 development seeds, [agents-and-training.md](agents-and-training.md)).
