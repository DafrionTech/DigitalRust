//! GroundSim 2.0 MCP Server (stdio JSON-RPC 2.0) for external LLM control of individual units.
//!
//! Usage (e.g. from an MCP client like Claude Desktop, Antigravity, or Gemini CLI):
//! ```sh
//! cargo run --release -p groundsim --bin groundsim_mcp
//! ```

use groundsim::mcp::GroundSimMcpServer;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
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
                "error": {
                    "code": -32700,
                    "message": format!("Parse error: {err}")
                }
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
