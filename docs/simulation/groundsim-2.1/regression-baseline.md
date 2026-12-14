# Regression baseline

Test: `examples/groundsim/tests/legacy_baseline.rs`. Fixture: `examples/groundsim/tests/fixtures/legacy_baseline.json`.

## What was captured

Before any 2.1 rule change, at revision `b580ea0`, the test captured 13 runs:

| Runs | Setup |
|---|---|
| 12 hybrid | Experiments A–F × two pairings: `bt` vs `utility`, and `mlp3` vs `mlp4` with the trained `mlp3-policy.json` and `mlp4-policy.json`. Each experiment uses its own file seed (A 42, B 43, C 44, D 45, E 43, F 47) and 40 ticks, through `build_groundsim_hybrid` and `run_accelerated` |
| 1 ground | Non-hybrid `ground-scenario.json`, seed 42, 30 ticks |

Per run it stores FNV-1a 64-bit digests of the full event stream (each event serialised as JSON), of the final world entities and, for hybrid runs, of the SD/ABM CSV; plus event count, ticks, GroundUnit score and alive count per team, conservation violations, final SD values and final ABM metrics.

## Status

The test passed unchanged after every later edit of this change. That is evidence that A–F and the ground scenario produce identical event streams, worlds and CSVs to `b580ea0` on the machine where it ran, with the toolchain pinned in `rust-toolchain.toml` (1.99.1). It is not certification.

## Scope limits

Not covered by the baseline:

- MCP sessions (`groundsim_mcp`), including A–F sessions, whose neural doctrines now load trained files ([limitations.md](limitations.md)).
- The pre-2.1 `bench_hybrid` benchmark output. It now excludes failed simulations, which it previously scored.
- `hybrid_director` and the Rune viewer.
- Doctrines other than `bt`, `utility`, `mlp3`, `mlp4`.
- Platforms other than the one where the fixture was blessed; cross-platform equality of the digests is not determined.

## Regenerating

Only when a legacy behaviour change is intended and approved:

```sh
GROUNDSIM_BLESS=1 cargo test -p groundsim --test legacy_baseline
```

This overwrites the fixture. Record the reason and the approving owner in the PR.
