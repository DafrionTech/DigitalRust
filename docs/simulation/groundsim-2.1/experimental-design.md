# Experimental design

Experiments G–O are JSON files in `examples/groundsim/data/hybrid/experiments/`. Each holds a generic `ExperimentConfig`, the 2.1 fields, a `research` block (question, variable, confounds, seed sets) and `arms`. An arm's fields replace the top-level fields for that arm. Common settings for G–N: 80 ticks, SD inputs as experiment A, no disruptions or interventions, `scoring: authoritative`, `observation: shared` unless an arm overrides it, `scenario: armor` (N: `armor-n`). LogisticsUnit and MedicalUnit are not listed in any composition, so each side keeps 2 of each.

## Side A and mirroring

Side A is the setup named `red_agent` (with red's observation mode and composition). In the unmirrored game side A plays red; in the mirrored game the agents, observation modes and compositions are swapped and side A plays blue. Outcomes are reported for side A.

## Experiments

Compositions are GroundUnit / ArmoredUnit / AerialUnit per side.

| Exp. | Question | Variable | Arms (side A vs side B) | Confounds |
|---|---|---|---|---|
| G | How does heterogeneous composition affect gameplay? | Composition at equal provisional cost | `control`: 8/0/0 vs 8/0/0, utility both. `armor_vs_ground`: 5/1/0 vs 8/0/0 | ArmoredUnit runs on GroundUnit-tuned doctrines and networks; ArmoredUnit cannot be healed; composition recalled by the owner as "1 armored + 5 ground", opponent size chosen by cost matching; removing pieces also changes deployment (below) |
| H | What is the measurable value of additional information? | AerialUnits on side A | `control`: 8/0/0 vs 8/0/0. `aerial_added`: 8/0/2 vs 8/0/0. `cost_adjusted`: 7/0/1 vs 8/0/0 | `aerial_added` has unequal starting cost; `cost_adjusted` has one shooter fewer |
| I | How does agent quality affect results under equivalent conditions? | Side A agent against a fixed utility opponent | 8/1/1 both sides. `control`: utility vs utility. `mlp4_vs_utility`. `bt_vs_utility` | ArmoredUnit out of distribution; AerialUnits always scripted |
| J | What is the value of information sharing? | Observation mode | 8/1/0 both, utility both. `control_shared`: shared vs shared. `shared_vs_local`: shared vs local | Aircraft removed because their sightings are shared in `local` mode too; ArmoredUnit out of distribution |
| K | How much performance is lost under uncertainty? | Observation mode | 8/1/1 both, utility both. `control_shared`. `perfect_vs_shared` | ArmoredUnit out of distribution; agents do not exploit perfect information, so the gain is a lower bound |
| L | Which decision architecture performs better? | Control architecture | 8/1/1 both. `control`: utility vs utility. `commander_vs_per_piece`: `llm-double` commander vs utility per piece | Architecture and algorithm change together; the commander is the much weaker test double; no language model is called |
| M | How do agent families compare? | Agent family | 8/0/0 both (neural policies stay in their trained piece kind). Arms: bt, mlp4, mlp5 and `llm-double` each vs utility; `llm-double` vs mlp4 | `llm-double` is a deterministic test double, not a language model |
| N | How well do agents generalize? | Board layout; in the second arm also information delay | `armor-n` layout, 8/1/1 both, mlp4 vs utility. `layout_only`: shared. `layout_and_delay`: `delayed:3` both | ArmoredUnit out of distribution; `layout_and_delay` changes two variables, compare it with `layout_only`; compare `layout_only` with I `mlp4_vs_utility` for the generalization gap; no tuning on these seeds or this layout |
| O | Do the retrained agents keep their advantage on a deeper, wider board with a larger line-up than any they were trained on? | Side A agent on a held-out 70×51 board | `armor` scenario stretched to 70×51 (`board`), 10/2/1 both sides (the largest line-up the scenario supports), 130 ticks. `control`: utility vs utility. `mlp5_21_vs_mlp5`. `mlp5_21_vs_utility`. `mlp5_21_kinds_vs_mlp5_21`. `utility_kinds_vs_utility` | Board size held out from training (round 2 trained on 50×25, 50×35, 60×43); the line-up 10/2/1 is a training line-up; the layout is a proportional stretch, not a designed scenario; old-network inputs still depend on absolute ticks and board size; drones without `+kinds` are scripted |

### Board size (`board`)

An experiment or arm may set `board: {"width": W, "height": H}` (absent = the scenario's own board, unchanged; G–N do not set it). `experiment::scale_board` then stretches the scenario after the composition is applied: every piece, zone and depot position is scaled per axis, x and y independently, each half of an axis from its own edge so red/blue mirror pairs stay mirrored (blue x = W − 1 − red x, same y) and zones spread over the extra rows; the `Environment` size is updated and the metamodel's position bounds are raised to fit. Boards may only grow, and the call fails if two positions would coincide. The time limit becomes `board_duration`: the file's limit × (W + H) / (scenario W + H), rounded up (80 ticks on 50×25; 110 on 60×43; 130 on 70×51), because contact distance grows with the board.

### Experiment O and the 60×43 development check

O is the held-out check of round-2 training ([agents-and-training.md](agents-and-training.md)): 70×51 is larger than every training board in both directions. Its file declares development (1000–1009) and evaluation (40000–40199) seed sets; only the development set was played here. A separate development check of `mlp5-21+kinds` against `mlp5` and against `utility` on 60×43 (the owner's target board, a training board) with 10/2/1 was run with an experiment file in the scratch area; its numbers are in agents-and-training.md and are in-distribution in board size.

The files list these confounds; two further ones follow from the code:

- **Deployment.** `apply_composition` keeps the lowest-numbered pieces of each kind. A side fielding 5 GroundUnits keeps `red-1`..`red-5`, which all start in the northern half of the board. Composition arms therefore also change the starting layout, not only the count.
- **Experiment L.** The test double is much weaker than `utility`, so L confounds "centralized" with "weak player". The same applies to the `llm-double` arms of M.

## Point costs

`point_costs` in every G–N file: GroundUnit 1.0, LogisticsUnit 1.0, MedicalUnit 1.0, ArmoredUnit 3.0, AerialUnit 0.75. They are reporting values only and do not affect play. The 3.0 and 0.75 values are provisional; the legacy-kind value 1.0 is assumed. Owner sign-off pending.

The research notes state costs with support pieces excluded (G: 8 vs 8; H: 9.5 vs 8 and 7.75 vs 8). The runner's `point_cost` field (`fielded_cost`) sums every listed kind, including the 2 LogisticsUnits and 2 MedicalUnits each side keeps, so it reports 4.0 more per side (G: 12 vs 12; H: 13.5 vs 12 and 11.75 vs 12). Differences between sides are the same.

## Seed sets

| Set | Seeds | Use |
|---|---|---|
| development | 1000–1009 (10) | validation stage; the default `--seed-start` for G–M and O |
| exploration | 20000–20049 (50) | declared in G–M files; use not determined |
| evaluation | 40000–40199 (200) | primary evaluation of G–M and O |
| held_out (N only) | 50000–50199 (200) | primary evaluation of N; also N's default `--seed-start` |

Stages: validation with 10 seeds × 2 mirrored games per arm, then primary evaluation with 200 seeds × 2 mirrored = 400 games per comparison. Run order: I, J, G, H, K, L, M, N. N's file declares no development set, so a validation run of N without `--seed-start` would use held-out seeds; how N was validated is not determined.

## Statistics

Computed by `bench::summarize` per arm over completed games ([metrics.md](metrics.md)).

| Statistic | Definition |
|---|---|
| Win score | win 1, draw 0.5, loss 0, for side A |
| Primary interval | Seed-level paired bootstrap: the two mirrored games of a seed are averaged into one observation; 2000 resamples of seeds with a fixed generator; 2.5th and 97.5th percentiles. Reported for win score and A − B points |
| Wilson interval | `strict_win_rate_wilson_95`: 95 % score interval on wins / games; treats games as independent and draws as non-wins, so it is secondary to the paired interval |
| Side assignment | red/blue/draw counts and side A's win score as red and as blue, to expose colour effects |
| Balance screen | Side A win score in 0.45–0.55 flags an intended equal-strength comparison as screened. A screening criterion only, not proof of fairness |

No correction for multiple comparisons is applied. Pre-registered decision thresholds beyond the balance screen are not defined in the files.
