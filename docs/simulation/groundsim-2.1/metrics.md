# Metrics

Source: `src/bench.rs`. Each completed game produces one record; `summarize` aggregates an arm. A game whose simulation errors or panics is recorded under `failed` with its seed and error and is excluded from every statistic. Everything machine-dependent is under `timing`.

## Game record

| Field | Definition |
|---|---|
| `experiment`, `arm`, `seed`, `mirrored`, `side_a`, `status` | Identity of the game; `status` is `completed` |
| `agents`, `observation`, `scoring`, `scenario` | Settings as played (after mirroring) |
| `information_delay` | `true` when either side is in a `delayed` mode |
| `composition` | Fielded unit pieces per side and kind at start |
| `point_cost` | `fielded_cost` per side: sum of `point_costs` over every fielded piece with a listed kind ([experimental-design.md](experimental-design.md#point-costs)) |
| `result` | Full `MatchResult` ([game-rules.md](game-rules.md#match-result)): winner, reason, tick, and per side `total_points`, `objective_points`, `interaction_points`, `eligible_survivors`, `ground_alive`, `ground_unit_score`, `survivors_by_kind` |
| `a_outcome`, `a_minus_b_points` | Side A win/loss/draw and total-points difference |
| `metrics.{red,blue}` | Per-side scorecard (below) |
| `sd` | `conservation_violations`, `shortage_ticks`, `final_stocks` from the hybrid coordinator |
| `event_count` | Events in the full journal |

## Per-side scorecard

Counted from the event journal; an event is attributed to the team of the entity it names.

| Field | Category | Definition |
|---|---|---|
| `piece_ticks` | behaviour | `unit.initiative` events of unit pieces: alive piece-rounds |
| `decisions` | behaviour | `action.proposed` events plus rejections for an invalid capability or actor |
| `idle_piece_ticks` | behaviour | `piece_ticks − decisions`, floored at 0 |
| `proposed.{capability}`, `completed.{capability}`, `completed_total` | behaviour | Proposed and completed actions by capability |
| `action_entropy_bits` | behaviour | Shannon entropy of the completed-action distribution |
| `repeated_actions`, `repeated_action_rate` | behaviour | Proposals with the same capability as that piece's previous proposal; rate = / `decisions` |
| `invalid_actions` | behaviour | Rejections with reason `capability or actor invalid` |
| `rejected_actions`, `rejection_reasons.{reason}` | behaviour | Other rejections, and all rejections by reason text |
| `shots`, `hits`, `hit_rate`, `damage_dealt`, `kills` | outcome | `interaction.shot` events (depot shots included in shots, hits and damage); a kill is a hit leaving a unit piece at shield 0 (depots excluded) |
| `shots_into_armor_or_evasion` | outcome | `hybrid.defence_applied` events |
| `zone_ticks` | outcome | `zone.controlled` events (one per zone per tick held) |
| `consumed.{resource}` | resources | Sum of `hybrid.resource_consumed` amounts |
| `depot_loaded.{resource}` | resources | Sum of `hybrid.depot_loaded` amounts |
| `transferred.{resource}`, `transfers` | resources | `hybrid.resource_transferred` amounts and count |
| `supply_requests`, `medical_services` | resources | `hybrid.supply_requested`, `hybrid.medical_completed` events |
| `resource_shortage_rejections` | resources | Rejections whose reason mentions `insufficient`, `no carried` or `no shared stock` |
| `unused_resources.{resource}` | resources | Resources held by alive pieces at the end |
| `information.observation_mode` | information | Side's mode label |
| `information.availability` | information | Σ sightings / Σ (alive hostile pieces × live friendly pieces), over ticks: mean per-piece share of alive hostiles known (null if none) |
| `information.sightings` | information | Σ per tick and per live friendly piece of unit-piece sightings in that piece's picture |
| `information.unique_pieces_observed` | information | Distinct hostile pieces ever in any friendly piece's picture (union) |
| `information.newly_observed_events` | information | Pieces entering the union of the pieces' pictures compared with the previous tick |
| `information.sightings_with_more_than_one_spotter` | information | Per-piece sightings with two or more spotters |
| `information.stale_sightings`, `information.mean_sighting_age_ticks` | information | Remembered per-piece sightings, and mean age over all per-piece sightings |

Information metrics are sampled once per tick from `picture(viewer = piece)` for every live friendly piece (`bench::sample_information`), so `local` and `delayed` count what each piece knew; for `shared` and `perfect` every piece knows the side picture; `legacy` is measured as `shared`.

## Arm summary

`completed_games`, `failed_games`, `independent_seeds`, `mirrored_assignments`, `side_a` (wins, losses, draws and percentages), `strict_win_rate_wilson_95` (wins / games, draws counted as non-wins, games treated as independent; the interval for `win_score` is `paired_by_seed.win_score_bootstrap_95`), `paired_by_seed` (win-score and points-difference means, bootstrap intervals, standard deviations across seeds), `points_diff` (mean, median, standard deviation over games), `balance_screen`, `side_assignment`, `termination_reasons`, `mean_ticks`, `conservation_violations` (sum), `mean_metrics` (side A and side B means of every numeric scorecard leaf except `rejection_reasons`), `conditional_metric_games` (per side, the number of games each conditional rate was averaged over). Definitions of the statistics: [experimental-design.md](experimental-design.md#statistics).

`mean_metrics` divides each count's sum by the number of completed games (a count absent from a game is 0). The conditional rates `hit_rate`, `repeated_action_rate`, `information.availability` and `information.mean_sighting_age_ticks` are undefined in a game without shots, decisions, hostile pieces or sightings; their mean is over the games that have them, and that number is reported in `conditional_metric_games`.

## Computational efficiency (`timing`)

| Field | Definition |
|---|---|
| `wall_ms`, `ticks_per_second`, `decisions_per_second` | Wall-clock time of the game and derived rates (both sides' decisions) |
| `llm_double_mean_decision_micros`, `llm_double_orders` | Time per `commander_orders` call and orders issued (null / 0 without a double) |

The result document also has a top-level `timing` with total wall seconds and thread count.

## Not available

| Metric | Category | Reason |
|---|---|---|
| Information utilization | information | No event links a decision to the sighting it used |
| Per-piece information in `local` mode | information | Only the side-level picture is sampled |
| Native agent inference time | efficiency | Native agents are not timed individually |
| Tokens, external inference cost, LLM latency | efficiency | No language model is called |
| Memory use | efficiency | Not measured |
| Learning curves, sample efficiency | learning | 2.1 trains nothing; networks are the existing trained files |
| Generalization gap as a field | generalization | Not computed by the runner; obtained by comparing N `layout_only` with I `mlp4_vs_utility` |
| Resources lost with destroyed pieces | resources | `unused_resources` counts alive pieces only |
| Ratios such as damage per ammo | resources | Not computed; derivable offline from `damage_dealt` and `consumed.ammo` |
| Coordination measures (e.g. focus fire, formation) | behaviour | Not defined |
