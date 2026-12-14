# Experimental results

> **Results pending.** The primary evaluation (200 seeds × 2 mirrored games per comparison) has not been run or has not been recorded. This page fixes the structure; no number below is a result.

## Run record

To be filled per experiment, in run order I, J, G, H, K, L, M, N.

| Exp. | Revision | Command | Result file | Seeds | Games completed / failed | Wall time, threads | Date |
|---|---|---|---|---|---|---|---|
| I | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| J | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| G | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| H | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| K | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| L | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| M | pending | pending | pending | 40000–40199 × 2 | pending | pending | pending |
| N | pending | pending | pending | 50000–50199 × 2 | pending | pending | pending |

## Per-arm table

One table per experiment, one row per arm, values from the result file's `summary` ([metrics.md](metrics.md)):

| Arm | Side A vs B | Completed / failed | Side A W-L-D | Win score (paired 95 % CI) | Points diff (paired 95 % CI) | Red / blue / draw | Balance screen | Conservation violations |
|---|---|---|---|---|---|---|---|---|
| pending | | | | | | | | |

Each experiment section also records: the confounds from [experimental-design.md](experimental-design.md) that apply, the information and resource metrics that bear on the question, and any failed games with their errors.

## Comparisons

| Comparison | Arms | Status |
|---|---|---|
| G composition effect | `armor_vs_ground` vs `control` | pending |
| H information value | `aerial_added`, `cost_adjusted` vs `control` | pending |
| I agent quality | `mlp4_vs_utility`, `bt_vs_utility` vs `control` | pending |
| J sharing value | `shared_vs_local` vs `control_shared` | pending |
| K uncertainty cost | `perfect_vs_shared` vs `control_shared` | pending |
| L architecture | `commander_vs_per_piece` vs `control` (confounded, see design) | pending |
| M families | five arms | pending |
| N generalization gap | N `layout_only` vs I `mlp4_vs_utility`; N `layout_and_delay` vs `layout_only` | pending |

## Validation stage

Results of the validation stage (10 seeds × 2 mirrored, seeds from 1000) are not recorded here.
