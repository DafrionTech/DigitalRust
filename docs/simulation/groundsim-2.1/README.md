# GroundSim 2.1 — heterogeneous multi-agent game environment

GroundSim 2.1 is an additive, opt-in extension of GroundSim 2.0 ([ADR-029](../../adr/ADR-029-hybrid-simulation.md)) in `examples/groundsim`. It adds two game-piece kinds, one observation contract shared by native agents and MCP players, one authoritative match result, and a seeded, mirrored experiment runner for experiments G–O.

GroundSim is a synthetic, turn-based hex-board computer game for AI-agent research. Every piece, property and number in it is a fictional game-design variable. It models no physical hardware, follows no real-world specification and supports no real-world performance claim.

Status: implemented and tested locally; decisions **Proposed**, owner approval pending ([ADR register](../../adr/README.md), ADR-028 and ADR-029 amendments). Passing tests are evidence, not certification. Primary evaluation results (200 seeds × 2 mirrored games per arm) are in [experimental-results.md](experimental-results.md); they include a regression of the round-2 networks on experiment G.

## What changes, and what does not

- New piece kinds `ArmoredUnit` and `AerialUnit`, declared in a metamodel layer that is composed only when a scenario fields them.
- `ObservationMode` (`legacy`, `local`, `shared`, `perfect`, `delayed:N`) per side. The default `legacy` runs the pre-2.1 code paths.
- `ScoringRule::Authoritative` plus three `Legacy*` rules that reproduce what each pre-2.1 entry point reported.
- `bench_hybrid --experiment` runs games through the same MCP interface external players use.
- Experiments A–F, the non-hybrid ground scenario, the simulation crates and the dependency set are unchanged. A digest baseline guards this ([regression-baseline.md](regression-baseline.md)). Known behaviour changes outside 2.1 sessions are listed in [limitations.md](limitations.md).

## How to opt in

| Entry point | Opt-in |
|---|---|
| Experiment file | Use `g`..`n`, or add the 2.1 fields (`scenario`, `observation`, `scoring`, `red_agent`, `blue_agent`, `composition`, `point_costs`, `research`, `arms`) to an experiment JSON |
| Runner | `bench_hybrid --experiment <a..n or file.json>` ([reproducibility.md](reproducibility.md)) |
| MCP `start_session` | `experiment` `g`..`n`, or `scenario`, `observation_mode`, `scoring`, `composition` arguments ([agent-contract.md](agent-contract.md)) |
| Rust | `experiment::build_experiment`, or `HybridGroundBehaviour::with_observation` and `HybridGroundRules::with_observation` |
| Agents | `*-21` retrained networks and the `+kinds` suffix on runner and MCP agent names ([agents-and-training.md](agents-and-training.md)) |

## Files

| File | Content |
|---|---|
| [architecture.md](architecture.md) | Modules, data flow, opt-in mechanics, boundaries |
| [game-rules.md](game-rules.md) | Piece table, armor and evasion, lifecycle table |
| [agent-contract.md](agent-contract.md) | Native `Behaviour` and MCP player under one contract |
| [observation-model.md](observation-model.md) | Observation modes and the `picture` function |
| [experimental-design.md](experimental-design.md) | Experiments G–O, seeds, statistics |
| [metrics.md](metrics.md) | Scorecard fields and metrics not available |
| [regression-baseline.md](regression-baseline.md) | Pre-2.1 digest baseline |
| [experimental-results.md](experimental-results.md) | Evaluation results of I–O, round 1 and round 2 models |
| [agents-and-training.md](agents-and-training.md) | Kind-specific tank and drone agents, retrained `*-21` networks, trainer, seeds and gate |
| [limitations.md](limitations.md) | Known limitations and open points |
| [reproducibility.md](reproducibility.md) | Commands, seeds, machine-dependent parts |

The spectator (`hybrid_director`, Rune hybrid viewer) and `examples/groundsim/skills/groundsim-commander/SKILL.md` are being updated for the new pieces in a separate part of this change; this documentation does not describe them.

## Owner sign-off required

| Item | Current state | Where |
|---|---|---|
| Authoritative scoring rule | `Authoritative`: elimination when no piece that counts for objectives is left; otherwise group points, then eligible survivors, then draw. Default for G–N and the runner; A–F MCP sessions keep `legacy-mcp` | [game-rules.md](game-rules.md#match-result) |
| Provisional piece costs | `ArmoredUnit` 3.0, `AerialUnit` 0.75, legacy kinds 1.0; reporting only | [experimental-design.md](experimental-design.md#point-costs) |
| G and H compositions | G: 5 GroundUnit + 1 ArmoredUnit against 8 GroundUnit. H: 8 GroundUnit + 2 AerialUnit against 8 GroundUnit, plus a cost-adjusted arm | [experimental-design.md](experimental-design.md) |
| Additive MCP JSON keys | New input arguments and output keys; pre-2.1 sessions keep their result shape | [agent-contract.md](agent-contract.md#mcp-wire-changes) |
| 0-fuel aircraft rule | An `AerialUnit` at 0 fuel stays alive, cannot move and keeps spotting | [game-rules.md](game-rules.md) |
| Trained networks in MCP | MCP neural doctrines now load the trained model files; before 2.1 they used untrained seeded networks. Applies to A–F sessions too | [limitations.md](limitations.md) |
| Round-2 networks despite the G regression | Round-2 `*-21` files replaced round 1; they lose all trained-agent arms of G ([experimental-results.md](experimental-results.md#g-regression)) | [limitations.md](limitations.md) |

Done:

| Item | Decision | Where |
|---|---|---|
| Legacy scenario board | Legacy scenario resized to 60×43 and baseline re-recorded — decided by owner 2026-12-13 | [regression-baseline.md](regression-baseline.md) |
| SimManager line-up | SimManager plays all experiments with the armor line-up (`--scenario armor --board 60x43 --lineup 10,1,1`) | `clients/dionysus-ui-rune/examples/groundsim_hybrid.rs` |
