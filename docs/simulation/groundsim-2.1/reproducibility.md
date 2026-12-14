# Reproducibility

Run from the repository root with the toolchain pinned in `rust-toolchain.toml`. The runner prints a one-line summary per arm and, with `--output`, writes the full result.

## Runner

```text
bench_hybrid --experiment <a..o | file.json> [options]
  --arm <name>              one arm (default: every arm)
  --scenario <name|file>    hybrid | armor | armor-n | scenario file
  --seeds <N>               number of seeds (default 10)
  --seed-start <S>          first seed (default: the experiment's seed)
  --mirror                  also play every seed with the sides exchanged
  --red-agent / --blue-agent <agent>   doctrine (incl. mlp-21..mlp5-21), optional +kinds, or llm-double
  --observation-mode <m>    legacy | local | shared | perfect | delayed:N | red=M,blue=M
  --duration-ticks <N>
  --scoring <rule>          authoritative (default) | legacy-bench | legacy-mcp | legacy-director
  --threads <N>             default: available cores, at most 8
  --output <file.json>
```

Flags override the experiment file for every arm. Unknown flags, unknown experiments and unknown agents are errors. Without `--experiment` the pre-2.1 benchmark runs. The runner defaults to `authoritative` scoring for every experiment, A–F included.

## Commands

Validation stage (development seeds), per experiment in the order I, J, G, H, K, L, M:

```sh
cargo run --release -p groundsim --bin bench_hybrid -- \
  --experiment i --seeds 10 --seed-start 1000 --mirror --output results/i-validation.json
```

Primary evaluation, G–M:

```sh
cargo run --release -p groundsim --bin bench_hybrid -- \
  --experiment i --seeds 200 --seed-start 40000 --mirror --output results/i-evaluation.json
```

Primary evaluation, N (held-out seeds):

```sh
cargo run --release -p groundsim --bin bench_hybrid -- \
  --experiment n --seeds 200 --seed-start 50000 --mirror --output results/n-evaluation.json
```

Experiment O (held-out 70×51 board), development seeds:

```sh
cargo run --release -p groundsim --bin bench_hybrid -- \
  --experiment o --seeds 10 --seed-start 1000 --mirror --output results/o-validation.json
```

Its primary evaluation is in the round-2 script below. A board size can also be set in any experiment file with `"board": {"width": 60, "height": 43}` (top level or per arm); the time limit then follows `board_duration` ([experimental-design.md](experimental-design.md#board-size-board)).

Round-2 retraining, networks before kind agents (the kind agents freeze the then-current `mlp5-21`):

```sh
cargo build --release -p groundsim --bin train_v21
for t in mlp mlp2 mlp3 mlp4 mlp5 armor aerial; do
  ./target/release/train_v21 --target $t --threads 12 --pop-pairs 5 --gens 28
done
```

The spectator's director accepts the same agent names, `+kinds` and boards, for example `hybrid_director --experiment o --red-ai mlp5-21+kinds --blue-ai mlp5 --seed 7 --stream`.

## Evaluation scripts

The two scripts that produced [experimental-results.md](experimental-results.md), as run on 2026-12-13 from `target/groundsim-2.1/` (not versioned, so copied here). Build first with `cargo build --release -p groundsim --bin bench_hybrid`. Outputs go to `docs/simulation/groundsim-2.1/results/`, which is git-ignored.

Round 1 (every arm of I, J, G, H, K, L, M, N; round-1 model files — to reproduce now, copy the four round-1 policy files `data/hybrid/training/{armor-policy,mlp-v21-policy,mlp3-v21-policy,mlp5-v21-policy}-round1.json` over `examples/groundsim/data/<same name without -round1>.json` and rebuild, since the files are embedded; `mlp4-v21-policy.json` is used by no evaluated arm):

```sh
for e in i j g h k l m; do
  ./target/release/bench_hybrid --experiment $e --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/eval-$e.json || echo "RUN FAILED $e"
done
./target/release/bench_hybrid --experiment n --seeds 200 --seed-start 50000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/eval-n.json || echo "RUN FAILED n"
```

Round 2 (only the arms with trained agents, plus every arm of O; current model files):

```sh
./target/release/bench_hybrid --experiment i --arm mlp5_21_vs_mlp5 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-i-mlp5_21_vs_mlp5.json || echo 'RUN FAILED i mlp5_21_vs_mlp5'
./target/release/bench_hybrid --experiment i --arm mlp5_21_vs_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-i-mlp5_21_vs_utility.json || echo 'RUN FAILED i mlp5_21_vs_utility'
./target/release/bench_hybrid --experiment i --arm mlp5_21_kinds_vs_mlp5_21 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-i-mlp5_21_kinds_vs_mlp5_21.json || echo 'RUN FAILED i mlp5_21_kinds_vs_mlp5_21'
./target/release/bench_hybrid --experiment g --arm mlp5_21_vs_mlp5 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-g-mlp5_21_vs_mlp5.json || echo 'RUN FAILED g mlp5_21_vs_mlp5'
./target/release/bench_hybrid --experiment g --arm mlp5_21_vs_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-g-mlp5_21_vs_utility.json || echo 'RUN FAILED g mlp5_21_vs_utility'
./target/release/bench_hybrid --experiment g --arm mlp5_21_kinds_vs_mlp5_21 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-g-mlp5_21_kinds_vs_mlp5_21.json || echo 'RUN FAILED g mlp5_21_kinds_vs_mlp5_21'
./target/release/bench_hybrid --experiment h --arm utility_kinds_vs_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-h-utility_kinds_vs_utility.json || echo 'RUN FAILED h utility_kinds_vs_utility'
./target/release/bench_hybrid --experiment m --arm neural_mlp5_21_vs_scripted_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-m-neural_mlp5_21_vs_scripted_utility.json || echo 'RUN FAILED m neural_mlp5_21_vs_scripted_utility'
./target/release/bench_hybrid --experiment n --arm mlp5_21_kinds_vs_mlp5 --seeds 200 --seed-start 50000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-n-mlp5_21_kinds_vs_mlp5.json || echo 'RUN FAILED n mlp5_21_kinds_vs_mlp5'
./target/release/bench_hybrid --experiment o --arm control --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-o-control.json || echo 'RUN FAILED o control'
./target/release/bench_hybrid --experiment o --arm mlp5_21_vs_mlp5 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-o-mlp5_21_vs_mlp5.json || echo 'RUN FAILED o mlp5_21_vs_mlp5'
./target/release/bench_hybrid --experiment o --arm mlp5_21_vs_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-o-mlp5_21_vs_utility.json || echo 'RUN FAILED o mlp5_21_vs_utility'
./target/release/bench_hybrid --experiment o --arm mlp5_21_kinds_vs_mlp5_21 --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-o-mlp5_21_kinds_vs_mlp5_21.json || echo 'RUN FAILED o mlp5_21_kinds_vs_mlp5_21'
./target/release/bench_hybrid --experiment o --arm utility_kinds_vs_utility --seeds 200 --seed-start 40000 --mirror --threads 12 --output docs/simulation/groundsim-2.1/results/round2/eval-o-utility_kinds_vs_utility.json || echo 'RUN FAILED o utility_kinds_vs_utility'
```

Results do not depend on `--threads`; `timing` does.

Always pass `--seed-start`: the default is the file's `seed`, which is 1000 for G–M and the held-out 50000 for N. The `results/` path is an example; where result files are kept is not determined.

Tests:

```sh
cargo test -p groundsim --test legacy_baseline
cargo test -p groundsim --test v21_rules
cargo test -p groundsim --test v21_integration
cargo test -p groundsim --test v21_bench
cargo test -p groundsim --test v21_agents
```

`legacy_baseline` digests experiments A–F through `data/hybrid/ground-hybrid-scenario.json`; it fails whenever that file changes (re-recorded for the 60×43 legacy board in `d0b4a0b`).

## Training seeds

`train_v21` ([agents-and-training.md](agents-and-training.md)) plays training games on seeds from 60000 upward (generation `g` uses `60000 + (g − 1) × 4` to `+ 3`, each mirrored; round 2 draws each seed's board and line-up from `splitmix64(seed)`) and its validation gate on 70000–70011 mirrored (round 1: 24 games on 50×25; round 2: each seed on all four board slots, 96 games, 48 of them on 60×43). Neither range overlaps the development (1000+), exploration (20000+), evaluation (40000+) or held-out (50000+) sets, and training never plays those. Results do not depend on `--threads`; the training log records the command without it. `timing` in the log is machine-dependent.

## Determinism

| Property | State |
|---|---|
| Same manifest, same document | Tested (`v21_bench.rs`): with `timing` removed (`bench::strip_timing`) and the recorded command ignored, output is identical for 1 and 4 threads |
| Same seed, same match | Tested for full MCP matches and the test double (`v21_integration.rs`) |
| Seed use | A game's seed replaces the experiment seed; both mirrored games of a seed use the same seed. Hit and initiative rolls derive from seed, tick and piece id |
| Bootstrap | Fixed generator and 2000 resamples; same input, same interval |
| Release vs debug build | Not determined (not compared) |
| Across operating systems or CPU architectures | Not determined. CI runs on `ubuntu-latest` only |

## Machine-dependent parts

- Everything under any `timing` key: wall time, ticks and decisions per second, test-double decision time, thread count.
- `manifest.command`, which records the flags as typed (including `--threads`). The `--output` path is left out.
- Game order of completion across threads; games are re-sorted before reporting, so the document does not depend on it.

## Recording a run

`manifest.groundsim_version` is the crate version (`0.1.0`) and does not identify a revision. Record the git revision, a clean or dirty working tree, the toolchain and the exact command alongside each result file. `manifest.external_inference` is always `none (local deterministic agents only)`.
