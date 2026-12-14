//! Integration tests for the GroundSim 2.0 MCP Server (single-unit external LLM control).
use groundsim::hex_dirs;
use groundsim::mcp::GroundSimMcpServer;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn call_tool_ok(srv: &mut GroundSimMcpServer, id: i64, name: &str, args: Value) -> Value {
    let resp = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
        .expect("tools/call must return a response");
    assert_eq!(
        resp["result"]["isError"], false,
        "tool {name} failed: {resp}"
    );
    let text = resp["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    serde_json::from_str(text).expect("valid JSON tool payload")
}

#[test]
fn mcp_server_manages_single_units_on_hex_grid_and_enforces_rules() {
    let mut srv = GroundSimMcpServer::new();

    // 1. Handshake & discovery.
    let init = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {}
        }))
        .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "groundsim-mcp");
    assert!(
        srv.handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .is_none()
    );
    let tools = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .unwrap();
    let tool_list = tools["result"]["tools"].as_array().unwrap();
    assert!(tool_list.len() >= 8);

    // 2. Start session claiming single GroundUnit "red-1" and LogisticsUnit "red-log-1".
    let started = call_tool_ok(
        &mut srv,
        3,
        "start_session",
        json!({
            "experiment": "a",
            "seed": 42,
            "duration_ticks": 30,
            "controlled_units": ["red-1", "red-log-1"]
        }),
    );
    assert_eq!(started["map"]["topology"], "odd-r-hex");

    // 3. Inspect red-1 state and verify all 6 hex move directions are provided.
    let st0 = call_tool_ok(&mut srv, 4, "get_unit_state", json!({ "unit_id": "red-1" }));
    assert_eq!(st0["llm_controlled"], true);
    let hex_moves = st0["hex_moves"].as_array().unwrap();
    assert_eq!(hex_moves.len(), 6);
    let (x0, y0) = (st0["x"].as_i64().unwrap(), st0["y"].as_i64().unwrap());

    // Pick the first passable hex direction for red-1 (preferring NE or E).
    let chosen = hex_moves
        .iter()
        .find(|m| m["passable"] == true && m["direction"] == "NE")
        .or_else(|| hex_moves.iter().find(|m| m["passable"] == true))
        .expect("at least one passable hex neighbor");
    let chosen_dir = chosen["direction"].as_str().unwrap().to_owned();
    let exp_x = chosen["x"].as_i64().unwrap();
    let exp_y = chosen["y"].as_i64().unwrap();

    // 4. Command red-1 to move in that hex direction and step 1 tick.
    call_tool_ok(
        &mut srv,
        5,
        "command_unit",
        json!({ "unit_id": "red-1", "action": "move", "direction": chosen_dir }),
    );
    let step1 = call_tool_ok(&mut srv, 6, "step_simulation", json!({ "ticks": 1 }));
    assert_eq!(step1["ticks_advanced"], 1);
    let st1 = call_tool_ok(&mut srv, 7, "get_unit_state", json!({ "unit_id": "red-1" }));
    assert_eq!(st1["x"].as_i64().unwrap(), exp_x);
    assert_eq!(st1["y"].as_i64().unwrap(), exp_y);
    assert_ne!((x0, y0), (exp_x, exp_y));

    // 5. Issue an illegal move (non-adjacent 2-hex jump) and verify rules reject it.
    let _ = hex_dirs(exp_y);
    call_tool_ok(
        &mut srv,
        8,
        "command_unit",
        json!({ "unit_id": "red-1", "action": "move", "dx": 2, "dy": 0 }),
    );
    let step2 = call_tool_ok(&mut srv, 9, "step_simulation", json!({ "ticks": 1 }));
    let evs = step2["controlled_unit_events"].as_array().unwrap();
    assert!(
        evs.iter()
            .any(|e| e["entity_id"] == "red-1" && e["event_type"] == "action.rejected"),
        "illegal move must be rejected by simulation rules: {evs:?}"
    );

    // 6. Release red-1 back to autonomous AI control.
    let rel = call_tool_ok(&mut srv, 10, "release_unit", json!({ "unit_id": "red-1" }));
    assert_eq!(rel["llm_controlled"], false);
}

#[test]
fn groundsim_mcp_binary_speaks_stdio_jsonrpc() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_groundsim_mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn groundsim_mcp");
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}})
        )
        .unwrap();
        writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":2,"method":"ping"})).unwrap();
    }
    let output = child.wait_with_output().expect("wait groundsim_mcp");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "groundsim-mcp");
    assert_eq!(lines[1]["id"], 2);
}

#[test]
fn mcp_server_supports_two_factions_with_fog_of_war_and_isolation() {
    let mut srv = GroundSimMcpServer::new();

    // Start session with BOTH factions under external LLM control.
    let started = call_tool_ok(
        &mut srv,
        1,
        "start_session",
        json!({
            "experiment": "a",
            "seed": 42,
            "duration_ticks": 30,
            "controlled_factions": ["red", "blue"]
        }),
    );
    assert_eq!(started["controlled_units"].as_array().unwrap().len(), 28);

    // Red's fog-of-war view sees only Red's 14 units, only Red's SD stocks, and 0 enemies at tick 0.
    let red_view = call_tool_ok(&mut srv, 2, "get_faction_view", json!({ "faction": "red" }));
    assert_eq!(red_view["faction"], "red");
    assert_eq!(red_view["friendly_units"].as_array().unwrap().len(), 14);
    assert!(
        red_view["spotted_enemies"].as_array().unwrap().is_empty(),
        "fog of war must hide out-of-radar Blue units at tick 0"
    );
    let red_stocks = red_view["sd_stocks"].as_object().unwrap();
    assert!(red_stocks.keys().all(|k| k.starts_with("red_")));

    // Blue's fog-of-war view sees only Blue's 14 units and only Blue's SD stocks.
    let blue_view = call_tool_ok(
        &mut srv,
        3,
        "get_faction_view",
        json!({ "faction": "blue" }),
    );
    assert_eq!(blue_view["faction"], "blue");
    assert_eq!(blue_view["friendly_units"].as_array().unwrap().len(), 14);
    assert!(
        blue_view["sd_stocks"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| k.starts_with("blue_"))
    );

    // Faction isolation: Red cannot command a Blue unit.
    let bad_resp = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "command_faction",
                "arguments": {
                    "faction": "red",
                    "orders": [{ "unit_id": "blue-1", "action": "move", "direction": "W" }]
                }
            }
        }))
        .unwrap();
    assert_eq!(bad_resp["result"]["isError"], true);
    assert!(
        bad_resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("cannot command unit")
    );

    // Both factions submit simultaneous orders and step 1 tick.
    call_tool_ok(
        &mut srv,
        5,
        "command_faction",
        json!({
            "faction": "red",
            "orders": [{ "unit_id": "red-1", "action": "move", "direction": "E" }]
        }),
    );
    call_tool_ok(
        &mut srv,
        6,
        "command_faction",
        json!({
            "faction": "blue",
            "orders": [{ "unit_id": "blue-1", "action": "move", "direction": "W" }]
        }),
    );
    let stepped = call_tool_ok(&mut srv, 7, "step_simulation", json!({ "ticks": 1 }));
    assert_eq!(stepped["ticks_advanced"], 1);
    assert!(
        stepped["red_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["entity_id"] == "red-1" && e["event_type"] == "action.completed")
    );
    assert!(
        stepped["blue_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["entity_id"] == "blue-1" && e["event_type"] == "action.completed")
    );

    // Release Blue back to autonomous AI.
    let rel = call_tool_ok(&mut srv, 8, "release_faction", json!({ "faction": "blue" }));
    assert_eq!(rel["llm_controlled"], false);
    assert_eq!(rel["released_units"].as_array().unwrap().len(), 14);
}

#[test]
fn mcp_server_serves_commander_skill_via_initialize_resource_prompt_and_tool() {
    let mut srv = GroundSimMcpServer::new();

    // 1. initialize returns capabilities for tools/resources/prompts + onboarding instructions.
    let init = srv
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }))
        .unwrap();
    assert!(init["result"]["capabilities"]["resources"].is_object());
    assert!(init["result"]["capabilities"]["prompts"].is_object());
    assert!(
        init["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("groundsim://skills/commander")
    );

    // 2. resources/list & resources/read return the full SKILL.md markdown.
    let rlist = srv
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }))
        .unwrap();
    assert_eq!(
        rlist["result"]["resources"][0]["uri"],
        "groundsim://skills/commander"
    );
    let rread = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/read",
            "params": { "uri": "groundsim://skills/commander" }
        }))
        .unwrap();
    let md = rread["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(md.contains("name: groundsim-commander"));
    assert!(md.contains("odd-r pointy-top hex grid"));

    // 3. prompts/list & prompts/get return the skill with faction assignment.
    let plist = srv
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 4, "method": "prompts/list" }))
        .unwrap();
    assert_eq!(plist["result"]["prompts"][0]["name"], "play_groundsim");
    let pget = srv
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "prompts/get",
            "params": { "name": "play_groundsim", "arguments": { "faction": "red" } }
        }))
        .unwrap();
    let prompt_text = pget["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(prompt_text.contains("GroundSim 2.0"));
    assert!(prompt_text.contains("command faction **red**"));

    // 4. get_game_skill tool returns the same skill dynamically for tool-only MCP clients.
    let tool_skill = call_tool_ok(&mut srv, 6, "get_game_skill", json!({}));
    assert_eq!(tool_skill["name"], "groundsim-commander");
    assert!(
        tool_skill["markdown"]
            .as_str()
            .unwrap()
            .contains("GroundSim 2.0")
    );
}

#[test]
fn shared_arena_synchronizes_two_concurrent_faction_clients_with_fog_of_war() {
    use groundsim::mcp::SharedArena;
    use std::thread;
    use std::time::Duration;

    let arena = SharedArena::new();
    arena.start_dual_match("a", 42, 30).unwrap();

    // Red cannot peek at Blue's view or global summary when scoped to `_client_faction: "red"`.
    let peek_err = arena
        .handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "_client_faction": "red",
                "method": "tools/call",
                "params": { "name": "get_faction_view", "arguments": { "faction": "blue" } }
            }),
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(peek_err["result"]["isError"], true);

    let summary_err = arena
        .handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "_client_faction": "red",
                "method": "tools/call",
                "params": { "name": "get_battlefield_summary", "arguments": {} }
            }),
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(summary_err["result"]["isError"], true);

    // Spawn two concurrent threads: Red (Sonnet) and Blue (Terra) submitting orders & committing turn.
    let arena_red = arena.clone();
    let red_handle = thread::spawn(move || {
        let cmd = arena_red
            .handle_request(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 10,
                    "_client_faction": "red",
                    "method": "tools/call",
                    "params": {
                        "name": "command_faction",
                        "arguments": {
                            "orders": [{ "unit_id": "red-1", "action": "move", "direction": "E" }]
                        }
                    }
                }),
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(cmd["result"]["isError"], false);

        let commit = arena_red
            .handle_request(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 11,
                    "_client_faction": "red",
                    "method": "tools/call",
                    "params": { "name": "commit_turn", "arguments": {} }
                }),
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(commit["result"]["isError"], false);
        serde_json::from_str::<Value>(commit["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    });

    let arena_blue = arena.clone();
    let blue_handle = thread::spawn(move || {
        // Small delay so Red enters the Condvar wait barrier first.
        thread::sleep(Duration::from_millis(40));
        let cmd = arena_blue
            .handle_request(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 20,
                    "_client_faction": "blue",
                    "method": "tools/call",
                    "params": {
                        "name": "command_faction",
                        "arguments": {
                            "orders": [{ "unit_id": "blue-1", "action": "move", "direction": "W" }]
                        }
                    }
                }),
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(cmd["result"]["isError"], false);

        let commit = arena_blue
            .handle_request(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 21,
                    "_client_faction": "blue",
                    "method": "tools/call",
                    "params": { "name": "commit_turn", "arguments": {} }
                }),
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(commit["result"]["isError"], false);
        serde_json::from_str::<Value>(commit["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    });

    let red_res = red_handle.join().unwrap();
    let blue_res = blue_handle.join().unwrap();
    assert_eq!(red_res["status"], "tick_advanced");
    assert_eq!(red_res["tick"], 1);
    assert_eq!(blue_res["status"], "tick_advanced");
    assert_eq!(blue_res["tick"], 1);
    assert_eq!(red_res["faction_view"]["faction"], "red");
    assert_eq!(blue_res["faction_view"]["faction"], "blue");
    assert!(
        red_res["faction_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["entity_id"] == "red-1" && e["event_type"] == "action.completed")
    );
    assert!(
        blue_res["faction_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["entity_id"] == "blue-1" && e["event_type"] == "action.completed")
    );
}

#[test]
fn shared_arena_reports_match_result_and_service_range_on_finish() {
    use groundsim::mcp::SharedArena;
    use std::thread;
    use std::time::Duration;

    let arena = SharedArena::new();
    arena
        .start_dual_match("e", 42, 2)
        .expect("start 2-tick dual match");

    // Verify `service_range` is exposed on LogisticsUnit in faction view and `zones` in summary.
    let red_view_resp = arena
        .handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "_client_faction": "red",
                "method": "tools/call",
                "params": { "name": "get_faction_view", "arguments": {} }
            }),
            Duration::from_secs(5),
        )
        .unwrap();
    let red_view: Value = serde_json::from_str(
        red_view_resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(red_view["match_result"].is_null());
    let log_unit = red_view["friendly_units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["kind"] == "LogisticsUnit")
        .expect("red logistics unit");
    assert!(log_unit["service_range"].as_i64().unwrap_or(0) >= 1);

    let summary_resp = arena
        .handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "get_battlefield_summary", "arguments": {} }
            }),
            Duration::from_secs(5),
        )
        .unwrap();
    let summary: Value = serde_json::from_str(
        summary_resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert!(!summary["zones"].as_array().unwrap().is_empty());

    // Advance 2 ticks via synchronized commit_turn until the match ends.
    let mut last_red = Value::Null;
    let mut last_blue = Value::Null;
    for turn in 0..2 {
        let a_r = arena.clone();
        let a_b = arena.clone();
        let hr = thread::spawn(move || {
            let r = a_r
                .handle_request(
                    &json!({
                        "jsonrpc": "2.0",
                        "id": 100 + turn,
                        "_client_faction": "red",
                        "method": "tools/call",
                        "params": { "name": "commit_turn", "arguments": {} }
                    }),
                    Duration::from_secs(5),
                )
                .unwrap();
            serde_json::from_str::<Value>(r["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        });
        let hb = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            let r = a_b
                .handle_request(
                    &json!({
                        "jsonrpc": "2.0",
                        "id": 200 + turn,
                        "_client_faction": "blue",
                        "method": "tools/call",
                        "params": { "name": "commit_turn", "arguments": {} }
                    }),
                    Duration::from_secs(5),
                )
                .unwrap();
            serde_json::from_str::<Value>(r["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap()
        });
        last_red = hr.join().unwrap();
        last_blue = hb.join().unwrap();
    }

    assert_eq!(last_red["status"], "match_finished");
    assert_eq!(last_blue["status"], "match_finished");
    assert_eq!(last_red["match_result"]["reason"], "time_limit");
    assert_eq!(last_blue["match_result"]["reason"], "time_limit");
    assert!(last_red["match_result"]["winner"].is_string());
    assert!(last_blue["match_result"]["red_score"].is_i64());
    assert!(last_blue["match_result"]["blue_score"].is_i64());

    // Calling commit_turn after match end returns match_finished immediately (never hangs).
    let post_resp = arena
        .handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 300,
                "_client_faction": "blue",
                "method": "tools/call",
                "params": { "name": "commit_turn", "arguments": {} }
            }),
            Duration::from_secs(2),
        )
        .unwrap();
    let post_val: Value =
        serde_json::from_str(post_resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(post_val["status"], "match_finished");
    assert!(post_val["match_result"].is_object());
}
