# Game rules

This page covers what 2.1 adds or changes. Unchanged GroundSim 2.0 rules (movement of support pieces, zone control, SD stocks, service availability) are in `examples/groundsim/README.md` and [ADR-029](../../adr/ADR-029-hybrid-simulation.md). All values are fictional game parameters.

## Pieces

Values from `data/hybrid/ground-hybrid-armor-scenario.json` (the `armor` scenario; `armor-n` uses the same piece values with different positions and zones). "–" means the property is not declared.

| Kind | Per side in `armor` | Shield (max) | Radar | Weapon range | Hit chance % | Damage | Armor | Evasion % | Movement per order | Fuel per order | Start resources (cap) | Capabilities |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| GroundUnit | 10 | 8 (8) | 12 | 3 | 65 | 2 | – | – | 1 hex, every tick | 1 | ammo 3, fuel 10, food 4 (legacy caps, below) | move, shoot, request_supply, request_medical, load_from_depot |
| LogisticsUnit | 2 | 5 (5) | – | – | – | – | – | – | unchanged 2.0 rule | unchanged | ammo 30, fuel 100, food 40, medical 16 | move, load_from_depot, transfer_supply |
| MedicalUnit | 2 | 5 (5) | – | – | – | – | – | – | unchanged 2.0 rule | unchanged | medical 8, fuel 40 | move, request_supply, load_from_depot, restore_health |
| ArmoredUnit | 2 | 14 (14) | 6 | 4 | 55 | 4 | 1 | 0 | 1 hex, only on ticks divisible by `move_interval_ticks` = 2 | `fuel_per_hex` = 2 | ammo 4 (4), fuel 40 (40) | move, shoot, request_supply, load_from_depot |
| AerialUnit | 2 | 2 (2) | 20 | – | – | – | – | 25 | 1 to `max_move_hexes` = 5 hexes, every tick, absolute destination | `fuel_per_move` = 1 | fuel 12 (12) | move, load_from_depot |

`AerialUnit` also declares `shares_sightings: true` ([observation-model.md](observation-model.md)). Initiative is re-rolled every round for every alive piece, so the scenario value is only a start value.

The `ground-armor-layer.json` overlay declares both kinds as `extends: MilitaryUnit` with descriptor bounds (for example armor 0–10, evasion 0–90, `move_interval_ticks` 1–20, `max_move_hexes` 1–20). Values outside the bounds fail metamodel validation.

## Rules of the new kinds

- **ArmoredUnit move:** takes `dx`/`dy` like a GroundUnit. Rejected on an off-cadence tick (no fuel spent) or with less fuel than `fuel_per_hex`. Blocked by occupied cells. The native player holds on off-cadence ticks and sends `request_supply` for fuel when it cannot pay for a move.
- **AerialUnit move:** takes an absolute `x`/`y` at hex distance 1 to `max_move_hexes`, inside the map. Ignores occupancy (it flies over the board). Costs `fuel_per_move`. Any other action (`shoot`, `transfer_supply`, ...) is rejected with `AerialUnit cannot <action>`.
- **0 fuel:** an `AerialUnit` with no fuel cannot move but stays alive, can be targeted and keeps spotting. Owner sign-off pending.
- **Resupply:** `load_from_depot` (within hex distance 2 of the own intact depot, service availability above 0.01) fills a 2.1 kind to its declared `{resource}_capacity` and loads nothing else. A logistics `pack` tops a 2.1 kind up to its capacities. A single-resource `transfer_supply` to a 2.1 kind is refused for a resource it has no capacity for, refused when full, and capped at the free room.
- **Food:** only GroundUnits eat (1 food every 3 ticks; at 0 food the shield drops, as in 2.0).
- **Healing:** `restore_health` accepts only GroundUnit, LogisticsUnit and MedicalUnit targets.
- **Scripted aerial player:** native `AerialUnit`s always use a deterministic scripted player, whatever doctrine their side runs: refuel near the depot, turn home while fuel still covers the trip, step away from a known hostile combatant within its weapon range + 1, otherwise patrol the objective zones in id order (one zone per 6 ticks, offset by piece id).

## Armor and evasion

Applied in `HybridGroundRules::apply` for every `shoot`, after the existing aspect bonus (flank +1 damage / +10 %, rear +2 / +25 %):

| Step | Rule |
|---|---|
| Inputs | Target `armor` clamped to 0–10, `evasion` clamped to 0–90; absent = 0 |
| Hit chance | `max(0, min(100, effectiveness + aspect bonus) − evasion)`; the same single hit roll as before, no extra roll |
| Damage on hit | `max(1, damage + aspect bonus − armor)` when armor > 0, otherwise `damage + aspect bonus` |
| Event | `hybrid.defence_applied {target, armor, evasion, hit}` when armor or evasion > 0 |

A target without armor and evasion is resolved exactly as in 2.0, which keeps A–F unchanged. Example: a frontal GroundUnit hit on an ArmoredUnit does 1 damage.

Shooting still requires the target within both the shooter's radar and weapon range, measured as Euclidean distance on offset coordinates, while movement, zones and service ranges use hex distance ([limitations.md](limitations.md)).

## Lifecycle

Source: `src/kinds.rs`, `HybridGroundRules`, `GroundRules`. "Alive" means a piece kind that is not `NOP`/`TNOPS` and not destroyed.

| Kind | Alive (`alive`) | Occupies cell (`occupies`) | Commandable | Counts for objectives (`scores`) | Keeps match running (`authoritative` / `legacy-mcp`) | Eats food | Receives resources | Can be healed |
|---|---|---|---|---|---|---|---|---|
| GroundUnit | yes | yes | native doctrine; MCP | yes | yes / yes | yes | ammo, fuel, food: depot to 6/16/6, pack to 3/10/4, single transfers uncapped | yes, to 8 |
| LogisticsUnit | yes | yes | native support policy; MCP | yes | yes / no | no | depot cargo and single transfers (2.0 rules, unchanged) | yes, to 5 |
| MedicalUnit | yes | yes | native support policy; MCP | yes | yes / no | no | 2.0 rules, unchanged | yes, to 5 |
| ArmoredUnit | yes | yes | native doctrine (GroundUnit code path); MCP | yes | yes / no | no | ammo ≤ 4, fuel ≤ 40 only | no |
| AerialUnit | yes | no | scripted player; MCP | no | no / no | no | fuel ≤ 12 only | no |

All five kinds can be targeted. Only GroundUnit and ArmoredUnit are combatants (`kinds::combatant`: attack capability, goal failure when destroyed). MCP liveness additionally requires shield > 0.

## Match result

`result::match_result(world, duration_ticks, rule)` is the single calculation for the runner, MCP and tests. A side is eliminated when it has no piece left that the rule requires.

| Rule | Eliminated when | Otherwise winner by | Reason when not eliminated |
|---|---|---|---|
| `authoritative` | no alive piece with `scores` (shield > 0) | group points (objective + interaction), then eligible survivors, else draw | `time_limit` or `stopped` |
| `legacy-mcp` | no GroundUnit alive | group points, else draw | always `time_limit` |
| `legacy-director` | never | group points, then GroundUnits alive | `time_limit` or `stopped` |
| `legacy-bench` | never | GroundUnits alive, then summed GroundUnit interaction score (objective points ignored) | `time_limit` or `stopped` |

`decided_early` stops an MCP session as soon as a side is eliminated under its rule. The engine's own stop condition (`GroundRules`) also uses `scores`, so a side left with only aircraft ends the match at once. A–F behaviour is unchanged because they field no aircraft.
