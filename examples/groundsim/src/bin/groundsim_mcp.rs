//! GroundSim 2.0 MCP Server (stdio JSON-RPC 2.0 + shared multi-client TCP arena mode).
//!
//! Three modes:
//! 1. **Standalone stdio** (default):
//!    `groundsim_mcp`
//! 2. **Shared Arena Host** (one live match for two external LLMs):
//!    `groundsim_mcp --serve 127.0.0.1:7878 [--experiment e] [--seed 42] [--duration-ticks 160] [--auto-start]`
//!    Type `start` in the host terminal once both Red and Blue LLMs report READY.
//! 3. **Faction MCP Proxy** (register this in Sonnet as `--faction red` and Terra as `--faction blue`):
//!    `groundsim_mcp --connect 127.0.0.1:7878 --faction red`
//!    `groundsim_mcp --connect 127.0.0.1:7878 --faction blue`

use groundsim::mcp::{GroundSimMcpServer, SharedArena};
use serde_json::{Value, json};
use std::env;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn run_stdio_standalone() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut server = GroundSimMcpServer::new();

    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => server.handle_jsonrpc(&req),
            Err(err) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {err}") }
            })),
        };
        if let Some(resp) = response
            && let Ok(serialized) = serde_json::to_string(&resp)
        {
            let _ = writeln!(out, "{serialized}");
            let _ = out.flush();
        }
    }
}

fn run_arena_server(
    addr: &str,
    experiment: String,
    seed: u64,
    duration_ticks: u64,
    auto_start: bool,
    turn_timeout_secs: u64,
) {
    let listener = TcpListener::bind(addr)
        .unwrap_or_else(|e| panic!("failed to bind GroundSim MCP arena on {addr}: {e}"));
    let arena = SharedArena::new();

    if auto_start {
        match arena.start_dual_match(&experiment, seed, duration_ticks) {
            Ok(_) => eprintln!(
                "[arena] Match auto-started (exp={experiment}, seed={seed}, duration={duration_ticks})"
            ),
            Err(e) => eprintln!("[arena] Failed to auto-start match: {e}"),
        }
    } else {
        eprintln!(
            "[arena] Listening on {addr} (exp={experiment}, seed={seed}, duration={duration_ticks})."
        );
        eprintln!(
            "[arena] Connect Red (`--faction red`) and Blue (`--faction blue`), then type `start` and press Enter."
        );
    }

    // Operator stdin loop: type `start` to begin/restart the dual-LLM match, `status` to inspect.
    let arena_stdin = arena.clone();
    let exp_clone = experiment.clone();
    thread::spawn(move || {
        let stdin = io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else {
                break;
            };
            match line.trim().to_ascii_lowercase().as_str() {
                "start" | "go" | "restart" => {
                    match arena_stdin.start_dual_match(&exp_clone, seed, duration_ticks) {
                        Ok(v) => eprintln!("[arena] Match started: {v}"),
                        Err(e) => eprintln!("[arena] Start error: {e}"),
                    }
                }
                "status" => {
                    if let Some(resp) = arena_stdin.handle_request(
                        &json!({"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":"get_battlefield_summary","arguments":{}}}),
                        Duration::from_secs(5),
                    ) {
                        eprintln!("[arena] Status: {}", resp["result"]["content"][0]["text"]);
                    }
                }
                "" => {}
                other => eprintln!("[arena] Unknown command '{other}'. Use: start | status"),
            }
        }
    });

    let turn_timeout = Duration::from_secs(turn_timeout_secs);
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let peer = stream
            .peer_addr()
            .map(|a| a.to_string())
            .unwrap_or_else(|_| "unknown".into());
        eprintln!("[arena] Client connected from {peer}");
        let arena_conn = arena.clone();
        thread::spawn(move || {
            let Ok(write_stream) = stream.try_clone() else {
                return;
            };
            let reader = BufReader::new(stream);
            let mut writer = BufWriter::new(write_stream);
            for line in reader.lines() {
                let Ok(line) = line else {
                    break;
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let response = match serde_json::from_str::<Value>(trimmed) {
                    Ok(req) => arena_conn.handle_request(&req, turn_timeout),
                    Err(err) => Some(json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": { "code": -32700, "message": format!("Parse error: {err}") }
                    })),
                };
                if let Some(resp) = response
                    && let Ok(serialized) = serde_json::to_string(&resp)
                    && (writeln!(writer, "{serialized}").is_err() || writer.flush().is_err())
                {
                    break;
                }
            }
            eprintln!("[arena] Client disconnected ({peer})");
        });
    }
}

fn run_stdio_proxy(addr: &str, faction: Option<String>) {
    let stream = TcpStream::connect(addr).unwrap_or_else(|e| {
        panic!("failed to connect to GroundSim MCP arena at {addr}: {e} (start host with `groundsim_mcp --serve {addr}`)")
    });
    let mut tcp_writer = BufWriter::new(stream.try_clone().expect("clone tcp stream"));
    let mut tcp_reader = BufReader::new(stream);

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                let _ = writeln!(out, "{err_resp}");
                let _ = out.flush();
                continue;
            }
        };
        let is_notification = req.get("id").is_none()
            && req
                .get("method")
                .and_then(Value::as_str)
                .is_some_and(|m| m.starts_with("notifications/"));

        if let Some(ref f) = faction
            && let Some(obj) = req.as_object_mut()
        {
            obj.insert("_client_faction".into(), json!(f));
        }

        if let Ok(serialized) = serde_json::to_string(&req)
            && (writeln!(tcp_writer, "{serialized}").is_err() || tcp_writer.flush().is_err())
        {
            break;
        }
        if is_notification {
            continue;
        }

        let mut resp_line = String::new();
        match tcp_reader.read_line(&mut resp_line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let _ = write!(out, "{resp_line}");
                let _ = out.flush();
            }
        }
    }
}

fn run_arena_watcher(addr: &str) {
    let stream = TcpStream::connect(addr)
        .unwrap_or_else(|e| panic!("failed to connect to GroundSim MCP arena at {addr}: {e}"));
    let mut tcp_writer = BufWriter::new(stream.try_clone().expect("clone tcp stream"));
    let mut tcp_reader = BufReader::new(stream);
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    let mut req_id = 1u64;
    let mut rpc = |tool: &str| -> Result<Value, String> {
        let id = req_id;
        req_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": tool, "arguments": {} }
        });
        let line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        writeln!(tcp_writer, "{line}").map_err(|e| e.to_string())?;
        tcp_writer.flush().map_err(|e| e.to_string())?;
        let mut resp_line = String::new();
        let n = tcp_reader
            .read_line(&mut resp_line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("arena closed connection".into());
        }
        let resp: Value = serde_json::from_str(&resp_line).map_err(|e| e.to_string())?;
        let text = resp["result"]["content"][0]["text"]
            .as_str()
            .ok_or_else(|| "missing content text".to_string())?;
        if resp["result"]["isError"].as_bool().unwrap_or(false) {
            return Err(text.to_owned());
        }
        serde_json::from_str(text).map_err(|e| e.to_string())
    };

    let mut last_tick: Option<u64> = None;
    loop {
        let summary = match rpc("get_battlefield_summary") {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[watcher] waiting for arena session: {e}");
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        let units_payload = match rpc("list_units") {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[watcher] list_units error: {e}");
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        let tick = summary["tick"].as_u64().unwrap_or(0);
        let lifecycle = summary["lifecycle"].as_str().unwrap_or("Running");
        let finished = lifecycle.eq_ignore_ascii_case("Finished")
            || lifecycle.eq_ignore_ascii_case("Stopped")
            || lifecycle.eq_ignore_ascii_case("Completed");

        if last_tick != Some(tick) || finished {
            last_tick = Some(tick);
            let red_score = summary["red_score"].as_i64().unwrap_or(0);
            let blue_score = summary["blue_score"].as_i64().unwrap_or(0);
            let red_alive = summary["red_ground_alive"].as_i64().unwrap_or(0);
            let blue_alive = summary["blue_ground_alive"].as_i64().unwrap_or(0);
            let stocks = &summary["sd_stocks"];
            let state_word = if finished { "completed" } else { "running" };

            let mut tick_line = format!(
                "TICK|tick={tick}|sd_time={tick:.1}|grid_w=50|grid_h=25|state={state_word}|red_strat=Sonnet (Red LLM)|blue_strat=Terra (Blue LLM)|abm.red_score={red_score}|abm.blue_score={blue_score}|abm.red_ground_alive={red_alive}|abm.blue_ground_alive={blue_alive}"
            );
            if let Some(obj) = stocks.as_object() {
                for (k, v) in obj {
                    if let Some(num) = v.as_f64() {
                        tick_line.push_str(&format!("|sd.{k}={num:.2}"));
                    }
                }
            }
            if writeln!(out, "{tick_line}").is_err() {
                break;
            }

            if let Some(units) = units_payload["units"].as_array() {
                let mut ent_line = String::from("ENTITIES");
                for u in units {
                    let id = u["id"].as_str().unwrap_or("?");
                    let kind = u["kind"].as_str().unwrap_or("GroundUnit");
                    let team = u["team"].as_str().unwrap_or("neutral");
                    let x = u["x"].as_i64().unwrap_or(0);
                    let y = u["y"].as_i64().unwrap_or(0);
                    let shield = u["shield"].as_i64().unwrap_or(0);
                    let destroyed = if u["destroyed"].as_bool().unwrap_or(false) {
                        1
                    } else {
                        0
                    };
                    let res = &u["resources"];
                    let ammo = res["ammo"].as_i64().unwrap_or(0);
                    let fuel = res["fuel"].as_i64().unwrap_or(0);
                    let food = res["food"].as_i64().unwrap_or(0);
                    let med = res["medical_supplies"]
                        .as_i64()
                        .or_else(|| res["medical"].as_i64())
                        .unwrap_or(0);
                    let bearing =
                        u["bearing"]
                            .as_i64()
                            .unwrap_or(if team == "red" { 90 } else { 270 });
                    let radar = match kind {
                        "GroundUnit" => 12,
                        "LogisticsUnit" | "MedicalUnit" => 6,
                        _ => 2,
                    };
                    ent_line.push_str(&format!(
                        "|{id},{kind},{team},{x},{y},{shield},{destroyed},{ammo},{fuel},{food},{bearing},{radar},{med}"
                    ));
                }
                if let Some(zones) = summary["zones"].as_array() {
                    for z in zones {
                        let id = z["id"].as_str().unwrap_or("zone");
                        let x = z["x"].as_i64().unwrap_or(0);
                        let y = z["y"].as_i64().unwrap_or(0);
                        ent_line
                            .push_str(&format!("|{id},GameZone,neutral,{x},{y},0,0,0,0,0,0,0,0"));
                    }
                }
                if writeln!(out, "{ent_line}").is_err() {
                    break;
                }
            }

            if finished {
                let winner = summary["match_result"]["winner"]
                    .as_str()
                    .map(|w| w.to_ascii_uppercase())
                    .unwrap_or_else(|| {
                        if red_score > blue_score {
                            "RED".into()
                        } else if blue_score > red_score {
                            "BLUE".into()
                        } else {
                            "DRAW".into()
                        }
                    });
                let red_svc = (stocks["red_service_availability"].as_f64().unwrap_or(0.0) * 100.0)
                    .round() as i64;
                let blue_svc = (stocks["blue_service_availability"].as_f64().unwrap_or(0.0) * 100.0)
                    .round() as i64;
                let _ = writeln!(
                    out,
                    "RESULT|winner={winner}|red_score={red_score}|blue_score={blue_score}|red_alive={red_alive}|blue_alive={blue_alive}|ticks={tick}|red_svc={red_svc}%|blue_svc={blue_svc}%|violations=0|interventions=0|shortages=None|recoveries=N/A"
                );
                let _ = writeln!(out, "DONE");
                let _ = out.flush();
                break;
            }
            let _ = out.flush();
        }
        thread::sleep(Duration::from_millis(350));
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let option = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    if let Some(addr) = option("--serve") {
        let experiment = option("--experiment").unwrap_or_else(|| "e".into());
        let seed: u64 = option("--seed").and_then(|s| s.parse().ok()).unwrap_or(42);
        let duration_ticks: u64 = option("--duration-ticks")
            .and_then(|s| s.parse().ok())
            .unwrap_or(160);
        let turn_timeout_secs: u64 = option("--turn-timeout-secs")
            .and_then(|s| s.parse().ok())
            .unwrap_or(120);
        let auto_start = args.iter().any(|a| a == "--auto-start");
        run_arena_server(
            &addr,
            experiment,
            seed,
            duration_ticks,
            auto_start,
            turn_timeout_secs,
        );
    } else if let Some(addr) = option("--watch") {
        run_arena_watcher(&addr);
    } else if let Some(addr) = option("--connect") {
        let faction = option("--faction");
        run_stdio_proxy(&addr, faction);
    } else {
        run_stdio_standalone();
    }
}
