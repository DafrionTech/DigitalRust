# GroundSim reference application

The [R3AKT Experiment Manager](../../experiments/README.md) runs the hybrid GroundSim through a versioned template library and preserves the existing live simulation views. The guide covers saved definitions, batches, comparisons and deterministic replay.


GroundSim is a synthetic game, not a tactical simulator. Two groups of five units move and interact on a synthetic 10 × 10 grid. Units select their highest-priority unblocked active goal and move toward its configured zone; group goals depend on their subordinate unit goals. Goals stop the run when all are resolved, or at the scenario's 300-tick limit (one second per tick by default). Domain behavior and rules are in this application; JSON files hold the external metamodel and initial scenario.

From the repository root:

```sh
cargo run -p groundsim -- --journal /tmp/groundsim.sqlite
cargo run -p groundsim -- --daf --journal /tmp/daf-simulation.sqlite
cargo run -p groundsim -- --fast --journal /tmp/groundsim-fast.sqlite
cargo run -p groundsim -- --console-only
```

The console emits JSON events. Type `pause`, `resume`, or `stop` followed by Enter. A unique run ID and exercise scope are generated automatically. Use `--run-id ID` to specify one (ASCII letters, digits, dot, underscore and hyphen only); use a fresh ID for each run. `--model FILE` and `--scenario FILE` load alternate JSON. `--daf` selects the independent DAF-inspired example's behavior and rules; `--fast` runs without wall-clock delays. Use `--tick-ms MS` to override wall-clock milliseconds per tick, `--time-scale FACTOR` to speed up (`> 1.0`) or slow down (`< 1.0`) wall-clock pacing, and `--move-delay-ms MS` to pause after each unit move or destruction event (e.g., `--move-delay-ms 1000` for 1 second per unit move). `--console-only` publishes to the console without opening a Fabric journal, so it cannot be combined with `--journal` or `--run-id`. If a Fabric publication fails, the app reports the affected sequence and error on stderr when available, then keeps the simulation running in console-only mode. Closing the console output does not stop the simulation. Events from that point are not delivered to Fabric and are not retried.

The journal is a local Fabric broker, not a network service. The runtime does not require a visualization client. See [the architecture and qualification report](../../docs/simulation/README.md) for limitations and the RCH migration plan.

To observe a run from another process through the local broker, start a named run and then launch the observer with the same journal and ID:

```sh
cargo run -p groundsim -- --daf --journal /tmp/daf-observer.sqlite --run-id demonstration
cargo run -p groundsim --bin observe -- /tmp/daf-observer.sqlite demonstration
```

The observer reads from the earliest event still retained, prints events and exits after `simulation.stopped`. Acknowledged events may already have been pruned, so a later observer cannot necessarily reconstruct the initial state. Each invocation creates a durable consumer ID; disconnected consumers can pin the journal and eventually exhaust its capacity. This is a diagnostic observer: it acknowledges a batch before printing, so console output is not a durable processing guarantee.

## Geographic exercise prototype

`geoposition` is an independent local Fabric journal observer. It interprets a supplied latitude and longitude as the southwest corner of cell (0, 0), projects cell centres to geographic coordinates and writes synthetic `simulation.geographic_position` records to stdout. The spherical local projection is limited to 10 km from the origin; its cells are approximately square on the ground. It is a display aid, not a terrain or navigation model. Start the observer before the simulation and wait for its readiness message, then start a fresh run in another terminal:

```sh
cargo run -p groundsim --features rch-live --bin geoposition -- /tmp/groundsim-geo.sqlite geo-run 43.967594 -66.090628 100
cargo run -p groundsim -- --journal /tmp/groundsim-geo.sqlite --run-id geo-run
```

Use a new journal and run ID for each exercise. The observer fails if it encounters a sequence gap, rather than presenting a partial reconstruction as complete. The underlying broker observer acknowledges each fetched batch before printing, so this prototype is not a durable delivery guarantee. Its output is a local projection only: it does not send to RCH, use a destination hash, or establish remote Fabric delivery. RCH's current durable inbox does not recognize this event type; do not inject it into that inbox. An exercise-isolated RCH integration, transport, authorization and real-peer verification are still required.

Each unit has game values `radar` and `weapon_range` (Euclidean distances in cells), `shield`, `effectiveness` (0–100 percent), and `damage`. At the beginning of every round each active unit rolls an initiative from 1 to 100; turns run from highest to lowest, with unit ID breaking ties. Rolls are seeded and reproducible. A unit may shoot one visible opposing unit within both its radar and weapon range; a hit subtracts damage from its shield. A unit at zero shield is destroyed and cannot act, including later in the same round. The example defaults are radar 5 cells, weapon range 2 cells, shield 3, effectiveness 60%, and damage 1; edit the scenario JSON to change them. A cell is 100 metres in the example map projection.

On destruction the exercise emits a synthetic `MECP/<severity>/X03` report at the original game location (`MECP/0/X03` Mayday for red units, `MECP/2/X03` Safety for blue units, and `MECP/3/X03` Routine for other teams) and moves the existing RCH marker 500 km southwest from the exercise origin. X03's RCH meaning is “Gunfire / explosions heard”. RCH receives the report as a located mission log entry using the shared RCH command encoder. A reported delivery receipt is not proof that RCH accepted or displayed it; the destruction and event path has not yet been tested against the live RCH.

## RCH marker sender (experimental)

The `rch_marker_sender` consumes the exercise Fabric journal and uses RCH's shared `r3akt-map-core::marker_wire` codec and Fabric's `lxmf-sdk` to send `mission.marker.create` and `mission.marker.position.patch` messages. Each blue unit is a friendly marker and each red unit is hostile; names and notes identify them as simulated. The source is the sending Fabric node's LXMF delivery destination, not the RCH destination. The identity file must contain that sender's private identity; the sender imports it into its local SDK session and checks the resulting delivery hash. Keep the file private. The sender must have `mission.content.write` on the RCH; team-scoped relaying is not implemented. Use a dedicated exercise RCH, since ordinary RCH markers persist and are not isolated by their labels.

Start an authorized local Fabric daemon connected to the RCH over Reticulum and expose its ZeroMQ SDK endpoint on loopback. Then, before the simulation starts, run:

```sh
GROUNDSIM_IDENTITY_FILE=/path/to/sender.identity cargo run -p groundsim --features rch-live --bin rch_marker_sender -- --pace-ms 1000 /tmp/groundsim-rch.sqlite fresh-run 43.967594 -66.090628 100 tcp://127.0.0.1:19100 SENDER_DELIVERY_HASH RCH_DELIVERY_HASH
cargo run -p groundsim -- --move-delay-ms 1000 --journal /tmp/groundsim-rch.sqlite --run-id fresh-run
```

Wait for the sender's ready message before starting GroundSim. Sender and exercise journal use new run identifiers. The sender waits for an LXMF delivery receipt before advancing, but receipt is not RCH application acceptance; authorization, remote processing, reconnect and long-running behavior need separate verification. This reference observer acknowledges journal batches before downstream delivery. On failure it stops; it cannot recover a partially processed batch. Marker identities are scoped to the running sender and it does not delete markers on exit. There is no reconnect or historical replay. Only use on an exercise hub.

To reuse existing exercise markers, set `GROUNDSIM_MARKERS_FILE` to a JSON object mapping every unit ID to its existing RCH marker hash, such as `{"blue-0":"0123456789abcdef0123456789abcdef"}`. On initial unit events the sender issues position patches, resetting those markers, then uses the same hashes for moves. Supply a complete, verified mapping for the exercise; missing or duplicate IDs cause an error.

## MCP Server (External LLM Single-Unit Control)

`groundsim_mcp` exposes GroundSim 2.0 over stdio JSON-RPC 2.0 (Model Context Protocol `2024-11-05`) so an external LLM can claim and command individual units (`GroundUnit`, `LogisticsUnit`, or `MedicalUnit`) while the remaining units run autonomous AI and Simlin System Dynamics stocks. Every LLM command flows through `Simulation::tick` and `HybridGroundRules::apply` validation.

Run directly:

```sh
cargo run --release -p groundsim --bin groundsim_mcp
```

Tools exposed: `get_game_skill` (loads the embedded `skills/groundsim-commander/SKILL.md` playbook dynamically; also exposed as MCP resource `groundsim://skills/commander`, prompt `play_groundsim`, and referenced in `initialize.instructions`), `start_session` (supports `controlled_units` or `controlled_factions: ["red", "blue"]`), `list_units`, `get_unit_state` (including all 6 odd-r hex moves `E|SE|SW|W|NW|NE` and visible enemies/aspect), `get_faction_view` (strict fog-of-war view per faction with own units, own SD stocks, and radar-spotted enemies only), `claim_unit`, `release_unit`, `claim_faction`, `release_faction`, `command_unit`, `command_faction` (batch orders with faction ownership enforcement), `step_simulation` (returns per-faction `red_events` and `blue_events`), and `get_battlefield_summary`.

### GroundSim 2.1 pieces and session options

All values are fictional game parameters. Experiments g–n (scenarios `armor` and `armor-n`) add two pieces; [the 2.1 rules](../../docs/simulation/groundsim-2.1/game-rules.md) and `data/hybrid/ground-armor-layer.json` are authoritative.

- `ArmoredUnit`: shield 14, armor 1, radar 6, weapon range 4, damage 4, at most 4 ammo and 40 fuel, no food. It moves 1 hex every 2 ticks for 2 fuel and cannot be healed. MCP orders apply on the tick after the view, so order a move when `(view tick + 1) % 2 == 0`.
- `AerialUnit`: information only (no attack, transfer or healing). Shield 2, evasion 25, radar 20, 12 fuel, no food. It moves 1–5 hexes per order for 1 fuel, given as absolute `x`/`y` on `command_unit` or `command_faction` orders. It does not occupy a cell, does not count for zones or for keeping a match running, and shares its sightings.

`start_session` also accepts `scenario` (`hybrid`, `armor`, `armor-n`), `observation_mode` (`legacy`, `local`, `shared`, `perfect`, `delayed:N`, or per side `red=shared,blue=local`), `composition` (per side, kind → piece count) and `scoring` (`authoritative`, `legacy-mcp`, `legacy-bench`, `legacy-director`). Faction views and unit states report `observation_mode`, and each unit carries a `piece` object with its declared 2.1 rules (`null` for pre-2.1 kinds).

`red_ai` and `blue_ai` (and `bench_hybrid --red-agent/--blue-agent`) also accept the retrained networks `mlp-21`..`mlp5-21` whose files exist, and the suffix `+kinds` (for example `mlp5-21+kinds`) for kind-specific ArmoredUnit and AerialUnit agents; see [agents and training](../../docs/simulation/groundsim-2.1/agents-and-training.md).

`hybrid_director` (the SimManager spectator's backend) takes `--experiment <a..n>` or `--config <file.json>`, and `--scenario <name>`. For 2.1 pieces its `ENTITIES` records end with max shield, ammo capacity and fuel capacity.
