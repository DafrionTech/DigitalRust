---
name: groundsim-commander
description: Tactical playbook and rules reference for an LLM commanding one or more units (or an entire faction) in GroundSim 2.0 via the groundsim-mcp server.
---

# GroundSim 2.0 — LLM Commander Playbook

You are commanding tactical forces in **GroundSim 2.0**, a deterministic hybrid **Agent-Based + System Dynamics (Simlin)** military simulation on a **50 × 25 odd-r pointy-top hexagonal grid**.

## 1. Victory & Scoring
- **Combat points:** Damaging and destroying hostile units earns team score (`+3` kill bonus on destruction).
- **Objective control (`GameZone`):** Holding strict numerical majority of alive units within hex distance `2` of an objective zone earns `+1` point/tick (capped relative to opposing combat value).
- **Elimination:** Destroying all opposing `GroundUnit`s wins immediately.
- **Sustainment:** You cannot fight without `ammo`, `fuel`, `food`, and `medical_supplies`. Shared faction stocks live in Simlin System Dynamics and replenish at your `SupplyDepot`.

## 2. Hexagonal Map & 6-Direction Movement
- Coordinates are integer `(x, y)` on an **odd-r pointy-top hex grid** (`0 <= x < 50`, `0 <= y < 25`).
- Every mobile unit can move **1 adjacent hex per tick** in **6 directions**:
  - `E` (East, 90°), `SE` (South-East, 150°), `SW` (South-West, 210°), `W` (West, 270°), `NW` (North-West, 330°), `NE` (North-East, 30°).
- **Always use `direction`** (`"E" | "SE" | "SW" | "W" | "NW" | "NE"`) in `command_unit` / `command_faction` and check `hex_moves[].passable` from `get_faction_view` or `get_unit_state`. No two alive units can occupy the same hex.

## 3. Unit Types & Capabilities
| Kind | Max Shield | Role | Key Actions |
|---|---|---|---|
| `GroundUnit` | 8 | Combat infantry (NATO `X`) | `move` (costs 1 fuel), `shoot` (costs 1 ammo), `load_from_depot`, `request_supply`, `request_medical`, `hold` |
| `LogisticsUnit` | 5 | Supply convoy (NATO horizontal bar) | `move`, `load_from_depot` (within hex dist 2 of depot), `transfer_supply` (`resource: "pack"` tops up ammo/fuel/food in one stop, or single resource like `"medical_supplies"` to a medic) |
| `MedicalUnit` | 5 | Field medic (NATO `+`) | `move`, `load_from_depot`, `restore_health` (heals adjacent/in-range friendly unit and restores `MOPS` → `OPR`), `request_supply` |
| `SupplyDepot` | Static | Faction logistics facility (NATO installation top-bar + supply) | Static; if destroyed, your faction can no longer reload from shared Simlin stocks! |

## 4. Combat & Tactical Bonuses
- A `GroundUnit` can `shoot` any hostile unit or `SupplyDepot` within both its `radar` and `weapon_range`.
- **Attack Aspect (based on target's `bearing`):**
  - **Front:** Base damage & hit probability.
  - **Flank:** **+1 bonus damage, +10% hit probability**.
  - **Rear:** **+2 bonus damage, +25% hit probability**.
- **Operational Status:** Shield `>= 2` = `OPR`, Shield `1` = `MOPS` (degraded), Shield `0` = `NOP` (destroyed; cannot act).
- **Starvation:** Every 3 ticks, each alive `GroundUnit` consumes `1 food`. At `0 food`, shield degrades by 1 (down to 1 / `MOPS`).

## 5. Turn Loop (Single-Unit or Dual-Faction)
1. **Start (once):** Call `start_session` with `controlled_factions: ["red", "blue"]` (for two LLMs) or `controlled_units: ["red-1"]` (for single-unit control).
2. **Observe (each tick):**
   - For faction control: call `get_faction_view { "faction": "red" }` (or `"blue"`). This enforces **strict fog of war** — you see only your own units, own SD stocks, and enemies spotted inside friendly radar range.
   - For single-unit control: call `get_unit_state { "unit_id": "red-1" }`.
3. **Command (each tick):**
   - Batch faction orders: `command_faction { "faction": "red", "orders": [ { "unit_id": "red-1", "action": "move", "direction": "E" }, ... ] }`.
   - Single unit order: `command_unit { "unit_id": "red-1", "action": "shoot", "target": "blue-3" }`.
   - Units with no queued order hold position.
4. **Advance:** Call `step_simulation { "ticks": 1 }`. Inspect `red_events` / `blue_events` (including any `action.rejected` reasons) and repeat.

## 6. Tactical Best Practices
- **Focus fire:** Concentrate shots on the lowest-shield enemy in range to remove enemy firepower quickly.
- **Exploit Flank/Rear angles:** Check `attack_aspect` in `get_unit_state` and maneuver around enemy bearings for `+2` rear damage.
- **Keep convoys & medics alive:** Keep `LogisticsUnit`s behind the front line, reload at `SupplyDepot` before cargo runs dry, and use `resource: "pack"` to resupply ammo + fuel + food in a single action.
- **Watch `service_availability`:** When `service_availability` drops (e.g., during disruptions in Experiments C/D/E), depot reloads slow down or halt—conserve ammo and fuel until service recovers.
- **Protect your `SupplyDepot`:** Never leave your depot unguarded against enemy flankers or hunters.
