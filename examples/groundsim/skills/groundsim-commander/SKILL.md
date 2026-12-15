---
name: groundsim-commander
description: Tactical playbook and rules reference for an LLM commanding one or more units (or an entire faction) in GroundSim 2.0 via the groundsim-mcp server.
---

# GroundSim 2.0 — LLM Commander Playbook

You are commanding tactical forces in **GroundSim 2.0**, a deterministic hybrid **Agent-Based + System Dynamics (Simlin)** military simulation on a **60 × 43 odd-r pointy-top hexagonal grid**. It is a synthetic game: every number below is a fictional game parameter, not a real-world value.

## 1. Victory, Scoring & Match End
- **Elimination (immediate win):** Under the `legacy-mcp` rule (default for experiments a–f), destroying all opposing `GroundUnit`s **immediately ends the match**, even if enemy `LogisticsUnit`s, `MedicalUnit`s, or `SupplyDepot` are still standing. Under `authoritative` (default for g–n) a side is eliminated only when it has no alive piece other than `AerialUnit`s; otherwise the higher score wins, then more such survivors, else a draw.
- **Combat points:** Damaging and destroying hostile units earns team score (`+3` kill bonus on destruction).
- **Objective control (`GameZone` — continuous time factor):** Every turn (tick) your faction holds a strict numerical majority of alive units (`AerialUnit`s do not count) within Manhattan distance `2` of a `GameZone`, you earn **`+1` point/tick per controlled zone with no cap**. Holding multiple zones over time builds a decisive score lead on timed matches.
- **Match-end result over MCP:** When the match stops (by elimination or `duration_ticks`), `commit_turn` returns `status: "match_finished"` and both `commit_turn` and `get_faction_view` include a full `match_result` (`winner`, `reason`, `tick`, `red_score`, `blue_score`, `red_ground_alive`, `blue_ground_alive`).
- **Sustainment:** Supply decides matches more than raw firepower. Shared faction stocks live in Simlin System Dynamics and replenish at your `SupplyDepot`.

## 2. Hexagonal Map, Collisions & 6-Direction Movement
- Coordinates are integer `(x, y)` on an **odd-r pointy-top hex grid** (`0 <= x < 60`, `0 <= y < 43`).
- Every mobile unit (except `ArmoredUnit` and `AerialUnit`, see section 7) can move **1 adjacent hex per tick** in **6 directions**:
  - `E` (90°), `SE` (150°), `SW` (210°), `W` (270°), `NW` (330°), `NE` (30°).
- **Strict single-occupancy hexes:** Two alive units **cannot** enter the same hex (an `AerialUnit` flies over and neither blocks nor is blocked). A blocked move returns `action.rejected` rather than auto-rerouting — always check `hex_moves[].passable` from `get_faction_view` and stagger movement lanes so front units move before trailing units.
- **Dead units (`alive: false` / `shield == 0`):** Destroyed units ignore all orders. Always filter friendly units by `alive == true` (`shield > 0`) before counting strength or issuing commands.

## 3. Unit Types, Starting Inventories & Exact Ranges
| Kind | Max Shield | Starting Resources | Ranges | Key Actions |
|---|---|---|---|---|
| `GroundUnit` | 8 | `3 ammo`, `4 food`, `10 fuel` | `radar: 12`, `weapon_range: 3` | `move` (costs 1 fuel), `shoot` (costs 1 ammo), `load_from_depot`, `request_supply`, `request_medical`, `hold` |
| `LogisticsUnit` | 5 | `30 ammo`, `40 food`, `100 fuel`, `16 medical_supplies` | `service_range: 4`, depot reload `<= 2` | `move`, `load_from_depot`, `transfer_supply` (`resource: "pack"` or single resource `"ammo" | "fuel" | "food" | "medical_supplies"`) |
| `MedicalUnit` | 5 | `40 fuel`, `8 medical_supplies` | `service_range: 5`, depot reload `<= 2` | `move`, `load_from_depot`, `restore_health` (heals friendly unit within `service_range` and restores `MOPS` → `OPR`), `request_supply` |
| `ArmoredUnit` (2.1) | 14 | `4 ammo`, `40 fuel` (also its capacities) | `radar: 6`, `weapon_range: 4` | `move` (1 hex every 2 ticks, 2 fuel), `shoot` (damage 4), `load_from_depot`, `request_supply`, `hold` |
| `AerialUnit` (2.1) | 2 | `12 fuel` (also its capacity) | `radar: 20`, no weapon | `move` with absolute `x`/`y` (1–5 hexes, 1 fuel per order), `load_from_depot`, `hold` |
| `SupplyDepot` | Static | Draws from shared Simlin SD stocks | Reload radius `<= 2` | Static; if destroyed, your faction can no longer reload from shared Simlin stocks! |

- Always inspect each unit's exact `service_range`, `radar`, and `weapon_range` in `get_faction_view`.
- **`transfer_supply` pack vs single-resource fallback:** `resource: "pack"` tops up `ammo`, `fuel`, and `food` in one action, **but is rejected ("no needed cargo") if the truck has none of the resources the target still needs**. If a truck runs out of food (or fuel/ammo), explicitly issue single-resource transfers (`"ammo"`, `"fuel"`, `"food"`) for what it still carries, or rotate it back to the depot.

## 4. Combat, Starvation & Tactical Bonuses
- A `GroundUnit` or `ArmoredUnit` can `shoot` any hostile unit or `SupplyDepot` within both its `radar` and `weapon_range`.
- **Attack Aspect (based on target's `bearing`):**
  - **Front:** Base damage & hit probability.
  - **Flank:** **+1 bonus damage, +10% hit probability**.
  - **Rear:** **+2 bonus damage, +25% hit probability**.
- **Armor and evasion (2.1):** a target's `armor` is subtracted from damage after the aspect bonus (minimum 1); its `evasion` is subtracted from the hit chance (percentage points). `ArmoredUnit`: armor 1. `AerialUnit`: evasion 25.
- **Operational Status:** Shield `>= 2` = `OPR`, Shield `1` = `MOPS` (degraded), Shield `0` = `NOP` (destroyed; cannot act).
- **Starvation (the silent killer):** Every 3 ticks, each alive `GroundUnit` (only) consumes `1 food`. Starting with `4 food` means units run dry around **tick 12–20** if unfed. At `0 food`, shield decays by `1` every cycle down to `1` (`MOPS`) — starving squads lose more shield to hunger than enemy gunfire.

## 5. Turn Loop (Shared Arena or Standalone)
1. **Observe (each tick):** Call `get_faction_view { "faction": "red" }` (or `"blue"`). Enforces **strict fog of war** (own units, own SD stocks, enemies within friendly radar `12`).
2. **Command (each tick):**
   - Batch faction orders: `command_faction { "faction": "red", "orders": [ { "unit_id": "red-1", "action": "move", "direction": "E" }, ... ] }`.
   - Single unit order: `command_unit { "unit_id": "red-1", "action": "shoot", "target": "blue-3" }`.
   - Units with no queued order hold position.
3. **Commit & Advance:**
   - **Shared Arena (two LLMs):** Call `commit_turn { "faction": "red" }` (blocks until the opponent commits, advances 1 tick, and returns `faction_events`, `faction_view`, and `match_result` when finished).
   - **Standalone:** Call `step_simulation { "ticks": 1 }`.
4. **Connection hygiene:** Register `groundsim_mcp --connect <addr> --faction <red|blue>` as a persistent MCP server (or keep one stdio process open) rather than spawning a new process per tool call.

## 6. Proven Field Doctrine (Learned from Live Matches)
1. **Escort your advance with convoys from Turn 1:** Combat units start with only `10 fuel` and `4 food`. Advancing to the center burns most fuel by tick 7–10. Move `LogisticsUnit`s forward *with* the line from the opening turn so they stay within 2–4 hexes of your vanguard.
2. **Triage resupply by urgency — never re-serve healthy units:** Always serve units with `food <= 1`, `ammo <= 1`, or `fuel <= 2` first. Topping up already-fed units wastes precious ticks right when starvation hits.
3. **Stagger convoy depot shuttles:** Never send both `LogisticsUnit`s back to `SupplyDepot` at the same time. Keep one truck forward sustaining the line while the other reloads at the depot.
4. **Deploy `MedicalUnit`s forward behind the front:** Never leave medics idle at spawn! Move them 3–5 hexes behind your vanguard so they can immediately heal starved (`MOPS`, shield 1) and combat-damaged infantry back into the fight.
5. **Resupply before committing to contact:** Entering a firefight hungry or dry on ammo compounds losses fast. Top up food and ammo before pushing into weapon range (`3`).
6. **Build a refuel relay for deep pushes:** Enemy depots lie ~30+ hexes away behind fog of war (`radar: 12`). Scout with fueled units and stage a convoy relay before attempting a depot raid.
7. **Focus fire & exploit angles:** Concentrate shots on the lowest-shield enemy in range and maneuver onto Flank (`+1`) / Rear (`+2`) aspects. Protect your own `SupplyDepot` at all times.

## 7. GroundSim 2.1 Pieces, Observation and Session Options
2.1 pieces exist only in the `armor` / `armor-n` scenarios (experiments g–n). Exact values are in each unit's `piece` object (`null` for pre-2.1 kinds); read them rather than relying on this list.
- **`ArmoredUnit`:** shield 14, armor 1, radar 6, weapon range 4, damage 4; carries at most 4 ammo and 40 fuel and no food (never starves). Moves 1 hex only on even ticks, costing 2 fuel. Orders run on the tick after the view, so order a tank move when `(view tick + 1) % move_interval_ticks == 0`; otherwise it is rejected. Medics cannot heal it.
- **`AerialUnit`:** information only — it cannot shoot, transfer or heal. Shield 2, evasion 25, radar 20. Move with `command_unit { "unit_id": "red-air-1", "action": "move", "x": 20, "y": 8 }` (1–5 hexes, 1 fuel per order, 12 fuel max; refuel with `load_from_depot` within 2 of the depot). It does not occupy a cell, does not count for zones or for keeping its side in the match, cannot be healed, and shares its sightings with its side.
- **`start_session` options:** `scenario` (`hybrid`, `armor`, `armor-n`); `observation_mode` — `legacy` (pre-2.1 views), `local` (own radar plus pieces that share sightings), `shared` (all friendly radars), `perfect` (all hostiles), `delayed:N` (own radar plus the shared picture N ticks old), or per side `red=shared,blue=local`; `composition` (per side, kind → number of pieces, e.g. `{"red": {"ArmoredUnit": 1, "AerialUnit": 0}}`); `scoring` (`authoritative`, `legacy-mcp`, `legacy-bench`, `legacy-director`).
- **View keys:** `get_faction_view` and `get_unit_state` report the active `observation_mode`; each friendly unit / unit state carries `piece`.
