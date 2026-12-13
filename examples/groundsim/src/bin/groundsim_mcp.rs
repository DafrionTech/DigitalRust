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
    } else if let Some(addr) = option("--connect") {
        let faction = option("--faction");
        run_stdio_proxy(&addr, faction);
    } else {
        run_stdio_standalone();
    }
}
