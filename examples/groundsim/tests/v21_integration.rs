//! GroundSim 2.1 integration tests: full matches on the mixed-piece scenario through the MCP
//! game interface, which is also the path the headless benchmark drives.

use groundsim::llm_double::commander_orders;
use groundsim::mcp::GroundSimMcpServer;
use groundsim::observation::{self, ObservationMode};
use groundsim::result::{ScoringRule, match_result};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn start(args: Value) -> GroundSimMcpServer {
    let mut server = GroundSimMcpServer::new();
    server.enable_event_journal();
    server.call_tool("start_session", &args).unwrap();
    server
}

fn digest(server: &mut GroundSimMcpServer) -> String {
    let events: Vec<String> = server
        .take_event_journal()
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect();
    format!("{}|{}", events.len(), events.join("\n"))
}

fn play(server: &mut GroundSimMcpServer, doubles: &[&str]) -> Value {
    loop {
        for faction in doubles {
            let view = server
                .call_tool("get_faction_view", &json!({"faction": faction}))
                .unwrap();
            let orders = commander_orders(&view);
            server
                .call_tool(
                    "command_faction",
                    &json!({"faction": faction, "orders": orders}),
                )
                .unwrap();
        }
        let step = server
            .call_tool("step_simulation", &json!({"ticks": 1}))
            .unwrap();
        if !step["match_result"].is_null() {
            return step["match_result"].clone();
        }
    }
}

#[test]
fn mixed_piece_match_is_deterministic_conserves_stock_and_exercises_both_new_kinds() {
    let run =
        |seed: u64| {
            let mut server = start(json!({"experiment": "i", "seed": seed, "duration_ticks": 40}));
            let result = play(&mut server, &[]);
            let summary = server.experiment_summary().unwrap();
            assert_eq!(summary.conservation_violations, 0);
            let events = server.take_event_journal();
            let world = server.world().unwrap();
            let actor_kind = |id: &Option<String>| {
                id.as_ref()
                    .map(|id| world.entities[id].kind.as_str())
                    .unwrap_or("")
            };
            let moved = |kind: &str| {
                events
                    .iter()
                    .any(|e| e.event_type == "entity.position" && actor_kind(&e.entity_id) == kind)
            };
            assert!(
                moved("ArmoredUnit") && moved("AerialUnit"),
                "both new kinds act under the native players"
            );
            assert!(
                !events.iter().any(|e| e.event_type == "action.rejected"
                    && actor_kind(&e.entity_id) == "AerialUnit"),
                "the scripted aerial player never proposes an illegal action"
            );
            assert!(summary.final_abm_metrics.contains_key("red_alive_armored"));
            let journal: Vec<String> = events
                .iter()
                .map(|e| serde_json::to_string(e).unwrap())
                .collect();
            (result, journal)
        };
    let (first, journal) = run(1000);
    assert_eq!((first.clone(), journal), run(1000), "same seed, same match");
    assert_ne!(first, run(1001).0);
    assert_eq!(first["scoring"], "authoritative");
    assert_eq!(first["observation"], "shared");
}

#[test]
fn mcp_views_and_native_agents_get_the_same_picture_and_nothing_hidden() {
    for mode in ["local", "shared", "perfect", "delayed:2"] {
        let mut server = start(json!({"experiment": "i", "seed": 7, "observation_mode": mode}));
        server
            .call_tool("step_simulation", &json!({"ticks": 12}))
            .unwrap();
        let world = server.world().unwrap().clone();
        let entities: Vec<_> = world.entities.values().cloned().collect();
        let parsed = ObservationMode::parse(mode).unwrap();
        for faction in ["red", "blue"] {
            let view = server
                .call_tool("get_faction_view", &json!({"faction": faction}))
                .unwrap();
            let shown: Vec<Value> = view["spotted_enemies"].as_array().unwrap().clone();
            let expected = observation::picture(&entities, faction, None, parsed, world.tick);
            assert_eq!(
                json!(shown),
                json!(expected),
                "{mode}/{faction}: faction view is the contract's picture"
            );
            assert_eq!(view["observation_mode"], mode);
            // Per-piece view equals what the native agent of that piece is given.
            let unit_id = format!("{faction}-1");
            let unit = server
                .call_tool("get_unit_state", &json!({"unit_id": unit_id}))
                .unwrap();
            let native = observation::picture(
                &entities,
                faction,
                Some(&world.entities[&unit_id]),
                parsed,
                world.tick,
            );
            let ids = |v: &Value| {
                v.as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s["id"].as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                ids(&unit["visible_enemies"]),
                native.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
                "{mode}/{unit_id}"
            );
            // Hidden state: nothing about an unseen hostile piece appears anywhere in the view.
            if mode != "perfect" {
                let seen: BTreeSet<&str> = expected.iter().map(|s| s.id.as_str()).collect();
                let text = view.to_string();
                for hostile in entities
                    .iter()
                    .filter(|e| groundsim::kinds::alive(e) && e.properties["team"] != faction)
                {
                    assert!(
                        seen.contains(hostile.id.as_str())
                            || !text.contains(&format!("\"{}\"", hostile.id)),
                        "{mode}/{faction} leaks {}",
                        hostile.id
                    );
                }
            }
        }
    }
    // Legacy sessions keep the pre-2.1 view shape (no age/current fields on sightings).
    let mut server = start(json!({"experiment": "a", "seed": 7}));
    server
        .call_tool("step_simulation", &json!({"ticks": 12}))
        .unwrap();
    let view = server
        .call_tool("get_faction_view", &json!({"faction": "red"}))
        .unwrap();
    assert!(
        view["spotted_enemies"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s.get("age").is_none())
    );
    // ...and carry none of the 2.1 keys.
    let unit = server
        .call_tool("get_unit_state", &json!({"unit_id": "red-1"}))
        .unwrap();
    assert!(view.get("observation_mode").is_none() && unit.get("observation_mode").is_none());
    assert!(unit.get("piece").is_none());
    assert!(
        view["friendly_units"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u.get("piece").is_none())
    );
}

#[test]
fn unit_state_step_events_and_result_detail_leak_no_unseen_hostile() {
    for mode in ["local", "shared", "delayed:2"] {
        let mut server = start(
            json!({"experiment": "i", "seed": 11, "duration_ticks": 30, "observation_mode": mode, "controlled_factions": ["red", "blue"]}),
        );
        let parsed = ObservationMode::parse(mode).unwrap();
        let mut known: [BTreeSet<String>; 2] = Default::default();
        let mut finished = Value::Null;
        while finished.is_null() {
            let world = server.world().unwrap().clone();
            let entities: Vec<_> = world.entities.values().cloned().collect();
            for (k, faction) in ["red", "blue"].into_iter().enumerate() {
                known[k].extend(
                    observation::picture(&entities, faction, None, parsed, world.tick)
                        .into_iter()
                        .map(|s| s.id),
                );
                for unit in entities
                    .iter()
                    .filter(|e| groundsim::kinds::alive(e) && e.properties["team"] == faction)
                {
                    let state = server
                        .call_tool("get_unit_state", &json!({"unit_id": unit.id}))
                        .unwrap()
                        .to_string();
                    let own: BTreeSet<String> =
                        observation::picture(&entities, faction, Some(unit), parsed, world.tick)
                            .into_iter()
                            .map(|s| s.id)
                            .collect();
                    for hostile in entities.iter().filter(|e| {
                        groundsim::kinds::is_unit_kind(&e.kind) && e.properties["team"] != faction
                    }) {
                        assert!(
                            own.contains(&hostile.id)
                                || !state.contains(&format!("\"{}\"", hostile.id)),
                            "{mode}/{}: unit state leaks {}",
                            unit.id,
                            hostile.id
                        );
                    }
                }
                let view = server
                    .call_tool("get_faction_view", &json!({"faction": faction}))
                    .unwrap();
                let orders = commander_orders(&view);
                server
                    .call_tool(
                        "command_faction",
                        &json!({"faction": faction, "orders": orders}),
                    )
                    .unwrap();
            }
            let step = server
                .call_tool("step_simulation", &json!({"ticks": 1}))
                .unwrap();
            let world = server.world().unwrap();
            let entities: Vec<_> = world.entities.values().cloned().collect();
            for (k, faction) in ["red", "blue"].into_iter().enumerate() {
                known[k].extend(
                    observation::picture(&entities, faction, None, parsed, world.tick)
                        .into_iter()
                        .map(|s| s.id),
                );
                // `agent.beliefs` events are formed mid-step after earlier pieces moved, so no
                // before/after picture bounds them; the native-path test in v21_rules covers them.
                let events: Vec<&Value> = step[format!("{faction}_events")]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["event_type"] != "agent.beliefs")
                    .collect();
                let events = json!(events).to_string();
                let detail = step["match_result"]["detail"].to_string();
                for hostile in world.entities.values().filter(|e| {
                    groundsim::kinds::is_unit_kind(&e.kind) && e.properties["team"] != faction
                }) {
                    let quoted = format!("\"{}\"", hostile.id);
                    assert!(
                        known[k].contains(&hostile.id) || !events.contains(&quoted),
                        "{mode}/{faction}: step events leak {}: {events}",
                        hostile.id
                    );
                    assert!(
                        !detail.contains(&quoted),
                        "{mode}: match_result.detail names {}",
                        hostile.id
                    );
                }
            }
            finished = step["match_result"].clone();
        }
        assert!(
            !finished["detail"].is_null(),
            "{mode}: 2.1 sessions report the full result"
        );
    }
}

#[test]
fn mcp_reports_the_same_result_as_the_authoritative_function_and_ends_on_elimination() {
    // Red fields nothing but one aircraft: the match must end at once, not run to the time limit.
    let lone = json!({"red": {"GroundUnit": 0, "ArmoredUnit": 0, "AerialUnit": 1, "LogisticsUnit": 0, "MedicalUnit": 0}});
    let mut server =
        start(json!({"experiment": "i", "seed": 3, "composition": lone, "duration_ticks": 60}));
    let result = play(&mut server, &[]);
    assert_eq!(
        (result["winner"].as_str(), result["reason"].as_str()),
        (Some("blue"), Some("red_eliminated"))
    );
    assert!(result["tick"].as_u64().unwrap() <= 2, "{result}");

    for (experiment, rule) in [
        ("i", ScoringRule::Authoritative),
        ("a", ScoringRule::LegacyMcp),
    ] {
        let mut server = start(json!({"experiment": experiment, "seed": 11, "duration_ticks": 30}));
        let reported = play(&mut server, &[]);
        let expected = match_result(server.world().unwrap(), 30, rule);
        assert_eq!(server.result().unwrap(), expected);
        assert_eq!(
            (
                reported["winner"].as_str().unwrap(),
                reported["reason"].as_str().unwrap()
            ),
            (expected.winner.as_str(), expected.reason.as_str())
        );
        assert_eq!(reported["red_score"], expected.red.total_points);
        // Pre-2.1 sessions keep exactly the pre-2.1 result keys.
        assert_eq!(reported.get("detail").is_some(), experiment == "i");
    }
}

#[test]
fn new_pieces_are_enumerated_claimed_and_commanded_through_mcp() {
    let mut server = start(json!({"experiment": "i", "seed": 5, "controlled_factions": ["red"]}));
    let listed = server
        .call_tool("list_units", &json!({"team": "red"}))
        .unwrap()
        .to_string();
    assert!(listed.contains("red-armor-1") && listed.contains("red-air-1"));
    let air = server
        .call_tool("get_unit_state", &json!({"unit_id": "red-air-1"}))
        .unwrap();
    assert_eq!(air["capabilities"], json!(["move", "load_from_depot"]));
    assert_eq!(air["piece"]["max_move_hexes"], 5);
    assert_eq!(air["llm_controlled"], true);
    let (x, y) = (air["x"].as_i64().unwrap(), air["y"].as_i64().unwrap());

    // A five-hex flight is applied; a shot from the aircraft is rejected by the engine.
    server
        .call_tool(
            "command_unit",
            &json!({"unit_id": "red-air-1", "action": "move", "x": x + 3, "y": y + 2}),
        )
        .unwrap();
    server.call_tool("step_simulation", &json!({})).unwrap();
    let air = server
        .call_tool("get_unit_state", &json!({"unit_id": "red-air-1"}))
        .unwrap();
    assert_eq!(
        (
            air["x"].as_i64(),
            air["y"].as_i64(),
            air["resources"]["fuel"].as_i64()
        ),
        (Some(x + 3), Some(y + 2), Some(11))
    );
    server
        .call_tool(
            "command_unit",
            &json!({"unit_id": "red-air-1", "action": "shoot", "target": "blue-1"}),
        )
        .unwrap();
    let step = server.call_tool("step_simulation", &json!({})).unwrap();
    let rejected = step["red_events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event_type"] == "action.rejected" && e["entity_id"] == "red-air-1");
    assert!(rejected, "{}", step["red_events"]);

    // The tank obeys its cadence: an order on an off tick is rejected and costs nothing.
    let tick = step["battlefield"]["tick"].as_u64().unwrap();
    let fuel = |s: &mut GroundSimMcpServer| {
        s.call_tool("get_unit_state", &json!({"unit_id": "red-armor-1"}))
            .unwrap()["resources"]["fuel"]
            .as_i64()
            .unwrap()
    };
    let mut fuels = vec![fuel(&mut server)];
    for _ in 0..2 {
        server
            .call_tool(
                "command_unit",
                &json!({"unit_id": "red-armor-1", "action": "move", "direction": "E"}),
            )
            .unwrap();
        server.call_tool("step_simulation", &json!({})).unwrap();
        fuels.push(fuel(&mut server));
    }
    let mut spent: Vec<i64> = fuels.windows(2).map(|w| w[0] - w[1]).collect();
    spent.sort_unstable();
    assert_eq!(
        spent,
        [0, 2],
        "of two consecutive orders exactly one lands (from tick {tick})"
    );
}

#[test]
fn llm_test_double_plays_a_whole_match_through_the_mcp_contract() {
    let run = || {
        let mut server = start(
            json!({"experiment": "l", "seed": 21, "duration_ticks": 40, "controlled_factions": ["red"]}),
        );
        let result = play(&mut server, &["red"]);
        let journal = digest(&mut server);
        (result, journal)
    };
    let (result, journal) = run();
    assert_eq!(
        (result.clone(), journal.clone()),
        run(),
        "the double is deterministic"
    );
    for needle in ["interaction.shot", "entity.position"] {
        assert!(
            journal.contains(needle),
            "the double never produced {needle}"
        );
    }
    // It only ever acts on what its faction view contains, so its orders are mostly valid.
    let rejected = journal.matches("\"action.rejected\"").count();
    let completed = journal.matches("\"action.completed\"").count();
    assert!(
        completed > 5 * rejected,
        "{completed} completed vs {rejected} rejected"
    );
}
