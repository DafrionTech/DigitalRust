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

Experiment O (held-out 70×51 board), development seeds only — the only O run made here:

```sh
cargo run --release -p groundsim --bin bench_hybrid -- \
  --experiment o --seeds 10 --seed-start 1000 --mirror --output results/o-validation.json
```

Its primary evaluation would use `--seeds 200 --seed-start 40000 --mirror`; it was not run here. A board size can also be set in any experiment file with `"board": {"width": 60, "height": 43}` (top level or per arm); the time limit then follows `board_duration` ([experimental-design.md](experimental-design.md#board-size-board)).

Round-2 retraining, networks before kind agents (the kind agents freeze the then-current `mlp5-21`):

```sh
cargo build --release -p groundsim --bin train_v21
for t in mlp mlp2 mlp3 mlp4 mlp5 armor aerial; do
  ./target/release/train_v21 --target $t --threads 12 --pop-pairs 5 --gens 28
done
```

The spectator's director accepts the same agent names, `+kinds` and boards, for example `hybrid_director --experiment o --red-ai mlp5-21+kinds --blue-ai mlp5 --seed 7 --stream`.

Always pass `--seed-start`: the default is the file's `seed`, which is 1000 for G–M and the held-out 50000 for N. The `results/` path is an example; where result files are kept is not determined.

Tests:

```sh
cargo test -p groundsim --test legacy_baseline
cargo test -p groundsim --test v21_rules
cargo test -p groundsim --test v21_integration
cargo test -p groundsim --test v21_bench
cargo test -p groundsim --test v21_agents
```

`legacy_baseline` digests experiments A–F through `data/hybrid/ground-hybrid-scenario.json`; it fails whenever that file changes (see [limitations.md](limitations.md#experiments)).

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
