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
