# Observation model

Source: `src/observation.rs`. One function, `picture(entities, team, viewer, mode, tick)`, answers which hostile pieces a player knows about. It returns `Sighting`s sorted by id. Hostile pieces are alive hostile unit kinds and intact hostile supply depots.

## Detection

A friendly spotter detects a hostile piece when the piece is within the spotter's `radar`, using `crate::within`: Euclidean distance on offset coordinates, the same test the shoot rule uses, so a piece can shoot what it sees. Only alive friendly pieces spot. Pieces without `radar` (logistics, medical) spot nothing.

## Modes

| Mode | Per piece (`viewer` = piece: native agents, MCP unit state, runner metrics) | Side level (`viewer` = none: MCP faction view) |
|---|---|---|
| `legacy` | pre-2.1 code runs; `picture` is not used by native agents; the runner measures it as `shared` | pre-2.1 MCP view (whole-side radar) |
| `local` | own radar plus every friendly piece with `shares_sightings: true` | union of all friendly radars (same as `shared`) |
| `shared` | union of all alive friendly radars | same |
| `perfect` | every alive hostile piece and intact depot (experimental control) | same |
| `delayed:N` | own radar now, plus the side's shared picture from the newest snapshot at least N ticks old | the snapshot only, since no own radar applies |

Modes are nested for a piece: `local` ⊆ `shared` ⊆ `perfect` (tested in `v21_rules.rs`). `AerialUnit` declares `shares_sightings`, so its sightings reach every friendly piece even in `local` mode; experiment J removes aircraft for that reason.

`ObservationPolicy` holds one mode per side. Text form: `shared`, or `red=shared,blue=local`. A mirrored game swaps the two modes. `legacy` is not a research mode: comparable experiments put both sides in a non-legacy mode.

## Sighting

| Field | Meaning |
|---|---|
| `id`, `kind` | Hostile piece |
| `x`, `y`, `shield` | As observed; for a remembered sighting, as they were `age` ticks ago |
| `seen_tick`, `age` | Tick of observation and its age now |
| `current` | `false` for a remembered (delayed) sighting |
| `spotted_by` | Friendly piece ids that see it now (empty under `perfect` when no radar covers it) |

## Delayed mode

`HybridGroundRules::begin_round` calls `record_history`: for each side in a `delayed` mode it appends that tick's side-level shared picture to the `sighting_history` belief of the `Environment` entity, keeping only as many rows as the longest delay needs. `picture` reads the newest row with `tick + N <= now`. A piece destroyed after the snapshot is still reported, because the player cannot know.

This is separate from the hybrid coordinator's `information_delay_ticks` (experiment F), which delays SD values, not sightings.

## Restricting the world

`restrict(observation, viewer, mode)` returns the observation a native agent is given. Each currently seen hostile piece is rebuilt from its sighting: id, kind, team, side relationship, position and shield as seen, plus its static `weapon_range`; no destroyed flag, status, resources, beliefs or intention. Remembered (non-current) sightings are not placed in the world, so they can never be a visible enemy or a shoot target; the agent receives them as last-seen positions (`last_seen`, `shared_enemies` with their `seen_tick`), the counterpart of `current: false` over MCP. Friendly and neutral entities are kept, except that the `Environment` loses its `sighting_history` belief. The doctrine code is unchanged; it simply cannot read what was removed.
