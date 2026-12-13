//! Model Context Protocol (MCP) JSON-RPC 2.0 server logic for single-unit LLM control of GroundSim 2.0.
//!
//! Acts purely as a channel (Aphrodites 1.20 / ADR-007): every LLM-issued unit command flows through
//! the exact same `Simulation::tick` capability checks, `HybridGroundRules::apply`, and metamodel
//! validation as autonomous AI behaviours.

use crate::doctrine::{Doctrine, TeamBehaviour};
use crate::hybrid::{
    GroundHybridBridge, HybridGroundBehaviour, HybridGroundRules, apply_seeded_strategies,
    compute_attack_aspect, default_bearing, groundsim_non_negative_stocks, load_groundsim_bindings,
    load_groundsim_hybrid_metamodel, load_groundsim_hybrid_scenario, load_groundsim_xmile,
};
use crate::{hex_dirs, hex_distance, number, text};
use digitalrust_simulation::{
    Action, Behaviour, Entity, Event, Goal, Lifecycle, Observation, Publisher, World,
};
use digitalrust_simulation_hybrid::{
    ExperimentConfig, HybridCoordinator, SimlinAdapter, SystemDynamicsEngine,
};
use digitalrust_simulation_krabmaga::Krabmaga;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Direction names matching `crate::hex_dirs(y)` order: E, SE, SW, W, NW, NE.
const HEX_DIR_NAMES: [&str; 6] = ["E", "SE", "SW", "W", "NW", "NE"];

/// URI of the embedded GroundSim Commander skill resource.
pub const COMMANDER_SKILL_URI: &str = "groundsim://skills/commander";

/// Embedded GroundSim Commander skill (`SKILL.md`) served dynamically on MCP connect.
pub const COMMANDER_SKILL_MD: &str = include_str!("../skills/groundsim-commander/SKILL.md");

#[derive(Default)]
struct OverrideState {
    /// Units currently controlled by the external LLM (rather than autonomous AI).
    controlled: BTreeSet<String>,
    /// Queued next-tick action for each controlled unit (`None` = hold position).
    queued: BTreeMap<String, Option<Action>>,
}

/// Behaviour decorator that lets an external LLM take over individual units (`GroundUnit`,
/// `LogisticsUnit`, or `MedicalUnit`) while all other units continue running autonomous AI.
pub struct UnitOverrideBehaviour<B> {
    inner: B,
    state: Arc<Mutex<OverrideState>>,
}

impl<B> UnitOverrideBehaviour<B> {
    fn new(inner: B, state: Arc<Mutex<OverrideState>>) -> Self {
        Self { inner, state }
    }
}

impl<B: Behaviour> Behaviour for UnitOverrideBehaviour<B> {
    fn can_act(&self, agent: &Entity) -> bool {
        self.inner.can_act(agent)
    }

    fn order(&self, agents: Vec<String>, world: &World) -> Vec<String> {
        self.inner.order(agents, world)
    }

    fn uses_co_located(&self) -> bool {
        self.inner.uses_co_located()
    }

    fn observe(&self, agent: &Entity, observation: &Observation) -> BTreeMap<String, Value> {
        self.inner.observe(agent, observation)
    }

    fn propose(
        &self,
        agent: &Entity,
        observation: &Observation,
        goals: &[Goal],
        seed: u64,
    ) -> Option<Action> {
        let mut guard = self.state.lock().expect("override lock poisoned");
        if guard.controlled.contains(&agent.id) {
            return guard.queued.remove(&agent.id).flatten();
        }
        drop(guard);
        self.inner.propose(agent, observation, goals, seed)
    }
}

#[derive(Clone, Default)]
struct EventBufferPublisher(Arc<Mutex<Vec<Event>>>);

impl Publisher for EventBufferPublisher {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        self.0
            .lock()
            .expect("event buffer lock poisoned")
            .push(event.clone());
        Ok(())
    }
}

type McpCoordinator = HybridCoordinator<
    SimlinAdapter,
    Krabmaga,
    UnitOverrideBehaviour<HybridGroundBehaviour<TeamBehaviour>>,
    HybridGroundRules,
    EventBufferPublisher,
    GroundHybridBridge,
>;

fn is_alive(e: &Entity) -> bool {
    matches!(
        e.kind.as_str(),
        "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
    ) && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
        && number(e, "shield") > 0
}

fn experiment_json(name: &str) -> Result<&'static str, String> {
    match name.to_ascii_lowercase().as_str() {
        "a" | "baseline" | "exp_a" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_a_baseline.json"
        )),
        "b" | "scarcity" | "exp_b" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_b_scarcity.json"
        )),
        "c" | "disruption" | "exp_c" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_c_disruption.json"
        )),
        "d" | "delayed" | "delayed_services" | "exp_d" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_d_delayed_services.json"
        )),
        "e" | "human" | "intervention" | "exp_e" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_e_human_intervention.json"
        )),
        "f" | "incomplete" | "incomplete_info" | "exp_f" => Ok(include_str!(
            "../data/hybrid/experiments/experiment_f_incomplete_info.json"
        )),
        other => Err(format!(
            "unknown experiment '{other}'; expected one of a, b, c, d, e, f"
        )),
    }
}

fn dir_name_to_delta(y: i64, dir: &str) -> Result<(i64, i64), String> {
    let idx = match dir.trim().to_ascii_uppercase().as_str() {
        "E" | "EAST" => 0,
        "SE" | "SOUTHEAST" | "SOUTH-EAST" => 1,
        "SW" | "SOUTHWEST" | "SOUTH-WEST" => 2,
        "W" | "WEST" => 3,
        "NW" | "NORTHWEST" | "NORTH-WEST" => 4,
        "NE" | "NORTHEAST" | "NORTH-EAST" => 5,
        other => {
            return Err(format!(
                "invalid hex direction '{other}'; expected E, SE, SW, W, NW, or NE"
            ));
        }
    };
    Ok(hex_dirs(y)[idx])
}

/// Stateful GroundSim 2.0 MCP server handling JSON-RPC 2.0 requests.
#[derive(Default)]
pub struct GroundSimMcpServer {
    coordinator: Option<McpCoordinator>,
    overrides: Arc<Mutex<OverrideState>>,
    events: EventBufferPublisher,
    /// Factions that have called `commit_turn` for the current tick.
    committed_factions: BTreeSet<String>,
    /// Last tick's per-faction events cached so both waiting clients receive their own events.
    last_red_events: Vec<Value>,
    last_blue_events: Vec<Value>,
}

impl GroundSimMcpServer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handle a single JSON-RPC 2.0 request object; returns `None` for notifications.
    pub fn handle_jsonrpc(&mut self, req: &Value) -> Option<Value> {
        let client_faction = req
            .get("_client_faction")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.handle_jsonrpc_for_faction(req, client_faction.as_deref())
    }

    /// Handle a single JSON-RPC 2.0 request with optional enforced client faction scope (`red` | `blue`).
    pub fn handle_jsonrpc_for_faction(
        &mut self,
        req: &Value,
        client_faction: Option<&str>,
    ) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications have no `id` and must not receive a JSON-RPC response.
        if id.is_none() && method.starts_with("notifications/") {
            return None;
        }
        let id = id.unwrap_or(Value::Null);

        match method {
            "initialize" => {
                let role_hint = match client_faction {
                    Some(f) => format!(
                        " You are scoped to faction `{f}` (fog of war and command isolation enforced). Call `get_faction_view`, `command_faction`, and `commit_turn` each turn."
                    ),
                    None => String::new(),
                };
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {
                            "tools": {},
                            "resources": {},
                            "prompts": {}
                        },
                        "serverInfo": {
                            "name": "groundsim-mcp",
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": format!(
                            "Connected to GroundSim 2.0 MCP Server. Before issuing commands, load the GroundSim Commander skill via resource `{COMMANDER_SKILL_URI}`, prompt `play_groundsim`, or tool `get_game_skill`.{role_hint}"
                        )
                    }
                }))
            }
            "ping" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {}
            })),
            "resources/list" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "resources": [{
                        "uri": COMMANDER_SKILL_URI,
                        "name": "groundsim-commander",
                        "description": "Tactical playbook and rules skill explaining how to play GroundSim 2.0 on the hexagonal grid.",
                        "mimeType": "text/markdown"
                    }]
                }
            })),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                if uri == COMMANDER_SKILL_URI {
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "contents": [{
                                "uri": COMMANDER_SKILL_URI,
                                "mimeType": "text/markdown",
                                "text": COMMANDER_SKILL_MD
                            }]
                        }
                    }))
                } else {
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32602,
                            "message": format!("Unknown resource URI: {uri}")
                        }
                    }))
                }
            }
            "prompts/list" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "prompts": [{
                        "name": "play_groundsim",
                        "description": "Load the GroundSim 2.0 Commander skill and tactical rules for playing as Red, Blue, or a single unit.",
                        "arguments": [{
                            "name": "faction",
                            "description": "Optional faction assignment: 'red' or 'blue'",
                            "required": false
                        }]
                    }]
                }
            })),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                if name == "play_groundsim" {
                    let faction_note = params
                        .get("arguments")
                        .and_then(|a| a.get("faction"))
                        .and_then(Value::as_str)
                        .map(|f| format!("\n\nYou are assigned to command faction **{f}**. Call `get_faction_view` with `faction: \"{f}\"` each tick and issue orders via `command_faction`."))
                        .unwrap_or_default();
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "description": "GroundSim 2.0 Commander Skill",
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("{COMMANDER_SKILL_MD}{faction_note}")
                                }
                            }]
                        }
                    }))
                } else {
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32602,
                            "message": format!("Unknown prompt: {name}")
                        }
                    }))
                }
            }
            "tools/list" => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": Self::tool_definitions()
                }
            })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let mut args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if let Some(cf) = client_faction
                    && let Err(err) = Self::enforce_client_faction(name, &mut args, cf)
                {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": err }],
                            "isError": true
                        }
                    }));
                }
                match self.call_tool(name, &args) {
                    Ok(payload) => Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload)
                                    .unwrap_or_else(|_| payload.to_string())
                            }],
                            "isError": false
                        }
                    })),
                    Err(err) => Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": err
                            }],
                            "isError": true
                        }
                    })),
                }
            }
            _ => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32601,
                    "message": format!("Method not found: {method}")
                }
            })),
        }
    }

    pub fn tool_definitions() -> Value {
        json!([
            {
                "name": "get_game_skill",
                "description": "Dynamically load the GroundSim 2.0 Commander skill (SKILL.md) explaining the hexagonal grid, 6-direction movement, unit roles, combat flank/rear bonuses, Simlin logistics, and turn loop.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "start_session",
                "description": "Start or reset a GroundSim 2.0 hybrid hexagonal-grid simulation and optionally claim one or more units for external LLM control.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "experiment": { "type": "string", "description": "Experiment preset: a, b, c, d, e, or f (default: a)" },
                        "seed": { "type": "integer", "description": "Deterministic simulation seed (optional)" },
                        "duration_ticks": { "type": "integer", "description": "Total ticks to allow (1..=1000, optional)" },
                        "red_ai": { "type": "string", "description": "AI doctrine for uncontrolled Red units (default: utility)" },
                        "blue_ai": { "type": "string", "description": "AI doctrine for uncontrolled Blue units (default: utility)" },
                        "controlled_units": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Unit IDs to place under LLM control (e.g. [\"red-1\"])"
                        },
                        "controlled_factions": {
                            "type": "array",
                            "items": { "type": "string", "enum": ["red", "blue"] },
                            "description": "Claim entire faction(s) for external LLM control (e.g. [\"red\", \"blue\"] for two LLMs playing against each other)"
                        }
                    }
                }
            },
            {
                "name": "list_units",
                "description": "List units on the hexagonal battlefield with positions, health, resources, and LLM control status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "team": { "type": "string", "enum": ["red", "blue"] },
                        "kind": { "type": "string", "enum": ["GroundUnit", "LogisticsUnit", "MedicalUnit", "SupplyDepot"] },
                        "alive_only": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "get_unit_state",
                "description": "Inspect a single unit in detail: position, bearing, shield, resources, all 6 valid hex moves (E, SE, SW, W, NW, NE), visible enemies with hex distance and attack aspect, nearby allies, depot, and team SD stocks.",
                "inputSchema": {
                    "type": "object",
                    "required": ["unit_id"],
                    "properties": {
                        "unit_id": { "type": "string", "description": "Entity ID such as red-1, red-log-1, or red-med-1" }
                    }
                }
            },
            {
                "name": "claim_unit",
                "description": "Claim a single unit for external LLM control so autonomous AI stops acting for it.",
                "inputSchema": {
                    "type": "object",
                    "required": ["unit_id"],
                    "properties": {
                        "unit_id": { "type": "string" }
                    }
                }
            },
            {
                "name": "release_unit",
                "description": "Release a unit back to autonomous AI control.",
                "inputSchema": {
                    "type": "object",
                    "required": ["unit_id"],
                    "properties": {
                        "unit_id": { "type": "string" }
                    }
                }
            },
            {
                "name": "command_unit",
                "description": "Queue an action for a single LLM-controlled unit for the next simulation tick. Automatically claims the unit if not already claimed.",
                "inputSchema": {
                    "type": "object",
                    "required": ["unit_id", "action"],
                    "properties": {
                        "unit_id": { "type": "string" },
                        "faction": { "type": "string", "enum": ["red", "blue"], "description": "Optional faction guard: rejects the command if unit_id does not belong to this faction" },
                        "action": {
                            "type": "string",
                            "enum": ["move", "shoot", "load_from_depot", "transfer_supply", "restore_health", "request_supply", "request_medical", "hold"]
                        },
                        "direction": {
                            "type": "string",
                            "enum": ["E", "SE", "SW", "W", "NW", "NE"],
                            "description": "6-direction hex step for action='move'"
                        },
                        "dx": { "type": "integer", "description": "Optional raw hex delta x for action='move'" },
                        "dy": { "type": "integer", "description": "Optional raw hex delta y for action='move'" },
                        "target": { "type": "string", "description": "Target entity ID for shoot, transfer_supply, or restore_health" },
                        "resource": { "type": "string", "description": "Resource for transfer_supply: pack, ammo, fuel, food, or medical_supplies" },
                        "amount": { "type": "integer", "description": "Amount for non-pack transfer_supply" },
                        "depot": { "type": "string", "description": "Optional depot ID for load_from_depot (auto-detected if omitted)" }
                    }
                }
            },
            {
                "name": "get_faction_view",
                "description": "Get a strict fog-of-war tactical view for one faction (red or blue): own units with 6-direction hex moves, own depot, own Simlin SD stocks, objective zones, and ONLY enemies currently spotted inside friendly radar range.",
                "inputSchema": {
                    "type": "object",
                    "required": ["faction"],
                    "properties": {
                        "faction": { "type": "string", "enum": ["red", "blue"] }
                    }
                }
            },
            {
                "name": "claim_faction",
                "description": "Claim all autonomous units (GroundUnit, LogisticsUnit, MedicalUnit) of a faction for external LLM control.",
                "inputSchema": {
                    "type": "object",
                    "required": ["faction"],
                    "properties": {
                        "faction": { "type": "string", "enum": ["red", "blue"] }
                    }
                }
            },
            {
                "name": "release_faction",
                "description": "Release all units of a faction back to autonomous AI control.",
                "inputSchema": {
                    "type": "object",
                    "required": ["faction"],
                    "properties": {
                        "faction": { "type": "string", "enum": ["red", "blue"] }
                    }
                }
            },
            {
                "name": "command_faction",
                "description": "Queue a batch of next-tick orders for one faction (red or blue). Rejects any order targeting a unit that does not belong to that faction.",
                "inputSchema": {
                    "type": "object",
                    "required": ["faction", "orders"],
                    "properties": {
                        "faction": { "type": "string", "enum": ["red", "blue"] },
                        "orders": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "required": ["unit_id", "action"],
                                "properties": {
                                    "unit_id": { "type": "string" },
                                    "action": {
                                        "type": "string",
                                        "enum": ["move", "shoot", "load_from_depot", "transfer_supply", "restore_health", "request_supply", "request_medical", "hold"]
                                    },
                                    "direction": { "type": "string", "enum": ["E", "SE", "SW", "W", "NW", "NE"] },
                                    "dx": { "type": "integer" },
                                    "dy": { "type": "integer" },
                                    "target": { "type": "string" },
                                    "resource": { "type": "string" },
                                    "amount": { "type": "integer" },
                                    "depot": { "type": "string" }
                                }
                            }
                        }
                    }
                }
            },
            {
                "name": "commit_turn",
                "description": "Signal that your faction has finished submitting orders for the current tick. In dual-LLM arena mode, waits until the opposing faction also commits, then advances the simulation by 1 tick and returns your faction's events and updated fog-of-war view.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "faction": { "type": "string", "enum": ["red", "blue"] }
                    }
                }
            },
            {
                "name": "step_simulation",
                "description": "Advance the hybrid simulation by N ticks (default 1), executing queued LLM unit commands alongside autonomous AI and System Dynamics stocks.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ticks": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Number of ticks to step (default: 1)" }
                    }
                }
            },
            {
                "name": "get_battlefield_summary",
                "description": "Get overall battlefield status: tick, lifecycle, Red/Blue scores, alive unit counts, and Simlin System Dynamics stock levels.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            }
        ])
    }

    pub fn call_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "get_game_skill" => Ok(json!({
                "name": "groundsim-commander",
                "uri": COMMANDER_SKILL_URI,
                "markdown": COMMANDER_SKILL_MD,
            })),
            "start_session" => self.tool_start_session(args),
            "list_units" => self.tool_list_units(args),
            "get_unit_state" => self.tool_get_unit_state(args),
            "claim_unit" => self.tool_claim_unit(args),
            "release_unit" => self.tool_release_unit(args),
            "claim_faction" => self.tool_claim_faction(args),
            "release_faction" => self.tool_release_faction(args),
            "get_faction_view" => self.tool_get_faction_view(args),
            "command_unit" => self.tool_command_unit(args),
            "command_faction" => self.tool_command_faction(args),
            "commit_turn" => self.tool_commit_turn(args),
            "step_simulation" => self.tool_step_simulation(args),
            "get_battlefield_summary" => self.tool_battlefield_summary(),
            other => Err(format!("unknown tool '{other}'")),
        }
    }

    fn coord(&self) -> Result<&McpCoordinator, String> {
        self.coordinator
            .as_ref()
            .ok_or_else(|| "no active session; call start_session first".to_string())
    }

    fn coord_mut(&mut self) -> Result<&mut McpCoordinator, String> {
        self.coordinator
            .as_mut()
            .ok_or_else(|| "no active session; call start_session first".to_string())
    }

    fn tool_start_session(&mut self, args: &Value) -> Result<Value, String> {
        let exp_name = args
            .get("experiment")
            .and_then(Value::as_str)
            .unwrap_or("a");
        let mut config: ExperimentConfig = serde_json::from_str(experiment_json(exp_name)?)
            .map_err(|e| format!("invalid experiment config: {e}"))?;
        if let Some(seed) = args.get("seed").and_then(Value::as_u64) {
            config.seed = seed;
        }
        if let Some(dur) = args.get("duration_ticks").and_then(Value::as_u64) {
            config.duration_ticks = dur.clamp(1, 1000);
        }
        let red_ai = Doctrine::parse(
            args.get("red_ai")
                .and_then(Value::as_str)
                .unwrap_or("utility"),
        )?;
        let blue_ai = Doctrine::parse(
            args.get("blue_ai")
                .and_then(Value::as_str)
                .unwrap_or("utility"),
        )?;

        let model = load_groundsim_hybrid_metamodel()?;
        let mut scenario = load_groundsim_hybrid_scenario()?;
        scenario.id = config.id.clone();
        scenario.seed = config.seed;
        scenario.tick_ms = config.tick_ms;
        scenario.duration_ticks = config.duration_ticks;
        let _ = apply_seeded_strategies(&mut scenario);

        let overrides = Arc::new(Mutex::new(OverrideState::default()));
        if let Some(arr) = args.get("controlled_factions").and_then(Value::as_array) {
            let mut guard = overrides.lock().expect("override lock poisoned");
            for v in arr {
                if let Some(faction) = v.as_str() {
                    if !matches!(faction, "red" | "blue") {
                        return Err(format!(
                            "invalid faction '{faction}'; expected 'red' or 'blue'"
                        ));
                    }
                    for e in &scenario.entities {
                        if matches!(
                            e.kind.as_str(),
                            "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
                        ) && text(e, "team") == faction
                        {
                            guard.controlled.insert(e.id.clone());
                        }
                    }
                }
            }
        }
        if let Some(arr) = args.get("controlled_units").and_then(Value::as_array) {
            let mut guard = overrides.lock().expect("override lock poisoned");
            for v in arr {
                if let Some(id) = v.as_str() {
                    if !scenario.entities.iter().any(|e| e.id == id) {
                        return Err(format!("unknown controlled unit '{id}'"));
                    }
                    guard.controlled.insert(id.to_owned());
                }
            }
        }

        let events = EventBufferPublisher::default();
        let engine = Krabmaga::new(model.autonomous(&scenario));
        let sd = SimlinAdapter::from_xmile(load_groundsim_xmile())?;
        let bindings = load_groundsim_bindings()?;
        let base = TeamBehaviour::new(red_ai, blue_ai);
        let behaviour =
            UnitOverrideBehaviour::new(HybridGroundBehaviour::new(base), Arc::clone(&overrides));

        let mut coord = HybridCoordinator::new(
            &model,
            scenario,
            engine,
            behaviour,
            HybridGroundRules::new(),
            events.clone(),
            sd,
            bindings,
            config,
            GroundHybridBridge,
            groundsim_non_negative_stocks(),
        )?;
        coord.start()?;
        events.0.lock().expect("event buffer lock poisoned").clear();

        let controlled: Vec<String> = overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .iter()
            .cloned()
            .collect();
        let (width, height) = coord
            .simulation
            .world
            .entities
            .values()
            .find(|e| e.kind == "Environment")
            .map(|e| (number(e, "width"), number(e, "height")))
            .unwrap_or((50, 25));

        self.coordinator = Some(coord);
        self.overrides = overrides;
        self.events = events;
        self.committed_factions.clear();
        self.last_red_events.clear();
        self.last_blue_events.clear();

        Ok(json!({
            "status": "started",
            "experiment": exp_name,
            "tick": 0,
            "map": { "topology": "odd-r-hex", "width": width, "height": height },
            "controlled_units": controlled,
        }))
    }

    fn tool_list_units(&self, args: &Value) -> Result<Value, String> {
        let coord = self.coord()?;
        let team_filter = args.get("team").and_then(Value::as_str);
        let kind_filter = args.get("kind").and_then(Value::as_str);
        let alive_only = args
            .get("alive_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let controlled = self
            .overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .clone();

        let mut units = Vec::new();
        for e in coord.simulation.world.entities.values() {
            if !matches!(
                e.kind.as_str(),
                "GroundUnit" | "LogisticsUnit" | "MedicalUnit" | "SupplyDepot"
            ) {
                continue;
            }
            if let Some(t) = team_filter
                && text(e, "team") != t
            {
                continue;
            }
            if let Some(k) = kind_filter
                && e.kind != k
            {
                continue;
            }
            let destroyed = e.properties.get("destroyed").and_then(Value::as_bool) == Some(true);
            if alive_only && destroyed {
                continue;
            }
            units.push(json!({
                "id": e.id,
                "kind": e.kind,
                "team": text(e, "team"),
                "x": number(e, "x"),
                "y": number(e, "y"),
                "bearing": e.properties.get("bearing").and_then(Value::as_i64).unwrap_or_else(|| default_bearing(text(e, "team"))),
                "shield": number(e, "shield"),
                "destroyed": destroyed,
                "resources": e.resources,
                "capabilities": e.capabilities,
                "llm_controlled": controlled.contains(&e.id),
            }));
        }
        Ok(json!({
            "tick": coord.simulation.world.tick,
            "count": units.len(),
            "units": units,
        }))
    }

    fn tool_get_unit_state(&self, args: &Value) -> Result<Value, String> {
        let coord = self.coord()?;
        let unit_id = args
            .get("unit_id")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'unit_id'")?;
        let world = &coord.simulation.world;
        let unit = world
            .entities
            .get(unit_id)
            .ok_or_else(|| format!("unknown unit '{unit_id}'"))?;
        let team = text(unit, "team");
        let (ax, ay) = (number(unit, "x"), number(unit, "y"));
        let (width, height) = world
            .entities
            .values()
            .find(|e| e.kind == "Environment")
            .map(|e| (number(e, "width"), number(e, "height")))
            .unwrap_or((50, 25));

        let hex_moves: Vec<Value> = hex_dirs(ay)
            .into_iter()
            .enumerate()
            .map(|(i, (dx, dy))| {
                let (nx, ny) = (ax + dx, ay + dy);
                let in_bounds = nx >= 0 && ny >= 0 && nx < width && ny < height;
                let occupied_by = world
                    .entities
                    .values()
                    .find(|e| {
                        e.id != unit.id
                            && is_alive(e)
                            && number(e, "x") == nx
                            && number(e, "y") == ny
                    })
                    .map(|e| e.id.clone());
                json!({
                    "direction": HEX_DIR_NAMES[i],
                    "dx": dx,
                    "dy": dy,
                    "x": nx,
                    "y": ny,
                    "passable": in_bounds && occupied_by.is_none(),
                    "occupied_by": occupied_by,
                })
            })
            .collect();

        let radar = number(unit, "radar").max(0);
        let w_range = number(unit, "weapon_range").max(0);
        let mut visible_enemies = Vec::new();
        let mut nearby_allies = Vec::new();
        let mut friendly_depot = Value::Null;

        for other in world.entities.values() {
            if other.id == unit.id {
                continue;
            }
            if other.kind == "SupplyDepot" && text(other, "team") == team {
                friendly_depot = json!({
                    "id": other.id,
                    "x": number(other, "x"),
                    "y": number(other, "y"),
                    "hex_distance": hex_distance(ax, ay, number(other, "x"), number(other, "y")),
                    "destroyed": other.properties.get("destroyed").and_then(Value::as_bool) == Some(true),
                });
                continue;
            }
            if !is_alive(other) {
                continue;
            }
            let (ox, oy) = (number(other, "x"), number(other, "y"));
            let hdist = hex_distance(ax, ay, ox, oy);
            let d2 = (ax - ox) * (ax - ox) + (ay - oy) * (ay - oy);
            if text(other, "team") != team {
                if d2 <= radar * radar {
                    let ob = other
                        .properties
                        .get("bearing")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| default_bearing(text(other, "team")));
                    let aspect = compute_attack_aspect(ax, ay, ox, oy, ob);
                    visible_enemies.push(json!({
                        "id": other.id,
                        "kind": other.kind,
                        "x": ox,
                        "y": oy,
                        "hex_distance": hdist,
                        "in_weapon_range": d2 <= w_range * w_range,
                        "shield": number(other, "shield"),
                        "attack_aspect": aspect.as_str(),
                    }));
                }
            } else if hdist <= 8 {
                nearby_allies.push(json!({
                    "id": other.id,
                    "kind": other.kind,
                    "x": ox,
                    "y": oy,
                    "hex_distance": hdist,
                    "shield": number(other, "shield"),
                    "resources": other.resources,
                }));
            }
        }

        let controlled = self
            .overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .contains(unit_id);

        Ok(json!({
            "tick": world.tick,
            "id": unit.id,
            "kind": unit.kind,
            "team": team,
            "llm_controlled": controlled,
            "alive": is_alive(unit),
            "x": ax,
            "y": ay,
            "bearing": unit.properties.get("bearing").and_then(Value::as_i64).unwrap_or_else(|| default_bearing(team)),
            "shield": number(unit, "shield"),
            "operational_status": unit.properties.get("operational_status").and_then(Value::as_str).unwrap_or("OPR"),
            "radar": radar,
            "weapon_range": w_range,
            "resources": unit.resources,
            "capabilities": unit.capabilities,
            "hex_moves": hex_moves,
            "visible_enemies": visible_enemies,
            "nearby_allies": nearby_allies,
            "friendly_depot": friendly_depot,
        }))
    }

    fn tool_claim_unit(&mut self, args: &Value) -> Result<Value, String> {
        let unit_id = args
            .get("unit_id")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'unit_id'")?;
        let coord = self.coord()?;
        if !coord.simulation.world.entities.contains_key(unit_id) {
            return Err(format!("unknown unit '{unit_id}'"));
        }
        let mut guard = self.overrides.lock().expect("override lock poisoned");
        guard.controlled.insert(unit_id.to_owned());
        Ok(json!({ "unit_id": unit_id, "llm_controlled": true }))
    }

    fn tool_release_unit(&mut self, args: &Value) -> Result<Value, String> {
        let unit_id = args
            .get("unit_id")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'unit_id'")?;
        let mut guard = self.overrides.lock().expect("override lock poisoned");
        guard.controlled.remove(unit_id);
        guard.queued.remove(unit_id);
        Ok(json!({ "unit_id": unit_id, "llm_controlled": false }))
    }

    fn tool_command_unit(&mut self, args: &Value) -> Result<Value, String> {
        let unit_id = args
            .get("unit_id")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'unit_id'")?;
        let action_name = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'action'")?;
        let coord = self.coord()?;
        let world = &coord.simulation.world;
        let unit = world
            .entities
            .get(unit_id)
            .ok_or_else(|| format!("unknown unit '{unit_id}'"))?;
        let team = text(unit, "team").to_owned();
        if let Some(expected_faction) = args.get("faction").and_then(Value::as_str) {
            if !matches!(expected_faction, "red" | "blue") {
                return Err(format!(
                    "invalid faction '{expected_faction}'; expected 'red' or 'blue'"
                ));
            }
            if team != expected_faction {
                return Err(format!(
                    "faction '{expected_faction}' cannot command unit '{unit_id}' (belongs to '{team}')"
                ));
            }
        }
        let (ax, ay) = (number(unit, "x"), number(unit, "y"));

        let queued_action = match action_name {
            "hold" => None,
            "move" => {
                let (dx, dy) = if let Some(dir) = args.get("direction").and_then(Value::as_str) {
                    dir_name_to_delta(ay, dir)?
                } else {
                    let dx = args.get("dx").and_then(Value::as_i64).ok_or(
                        "action='move' requires 'direction' (E|SE|SW|W|NW|NE) or 'dx'+'dy'",
                    )?;
                    let dy = args.get("dy").and_then(Value::as_i64).ok_or(
                        "action='move' requires 'direction' (E|SE|SW|W|NW|NE) or 'dx'+'dy'",
                    )?;
                    (dx, dy)
                };
                let payload = if unit.kind == "GroundUnit" {
                    json!({ "dx": dx, "dy": dy })
                } else {
                    json!({ "x": ax + dx, "y": ay + dy })
                };
                Some(Action {
                    actor: unit_id.to_owned(),
                    capability: "move".into(),
                    payload,
                })
            }
            "shoot" => {
                let target = args
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or("action='shoot' requires 'target'")?;
                Some(Action {
                    actor: unit_id.to_owned(),
                    capability: "shoot".into(),
                    payload: json!({ "target": target }),
                })
            }
            "load_from_depot" => {
                let depot = if let Some(d) = args.get("depot").and_then(Value::as_str) {
                    d.to_owned()
                } else {
                    world
                        .entities
                        .values()
                        .find(|e| e.kind == "SupplyDepot" && text(e, "team") == team)
                        .map(|e| e.id.clone())
                        .ok_or("no friendly SupplyDepot found")?
                };
                Some(Action {
                    actor: unit_id.to_owned(),
                    capability: "load_from_depot".into(),
                    payload: json!({ "depot": depot, "team": team }),
                })
            }
            "transfer_supply" => {
                let target = args
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or("action='transfer_supply' requires 'target'")?;
                let resource = args
                    .get("resource")
                    .and_then(Value::as_str)
                    .unwrap_or("pack");
                let amount = args.get("amount").and_then(Value::as_i64).unwrap_or(1);
                Some(Action {
                    actor: unit_id.to_owned(),
                    capability: "transfer_supply".into(),
                    payload: json!({
                        "target": target,
                        "team": team,
                        "resource": resource,
                        "amount": amount,
                    }),
                })
            }
            "restore_health" => {
                let target = args
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or("action='restore_health' requires 'target'")?;
                Some(Action {
                    actor: unit_id.to_owned(),
                    capability: "restore_health".into(),
                    payload: json!({ "target": target, "team": team }),
                })
            }
            "request_supply" => Some(Action {
                actor: unit_id.to_owned(),
                capability: "request_supply".into(),
                payload: json!({ "team": team }),
            }),
            "request_medical" => Some(Action {
                actor: unit_id.to_owned(),
                capability: "request_medical".into(),
                payload: json!({ "team": team }),
            }),
            other => return Err(format!("unsupported action '{other}'")),
        };

        let mut guard = self.overrides.lock().expect("override lock poisoned");
        guard.controlled.insert(unit_id.to_owned());
        guard
            .queued
            .insert(unit_id.to_owned(), queued_action.clone());

        Ok(json!({
            "unit_id": unit_id,
            "queued_action": queued_action,
        }))
    }

    fn parse_faction(args: &Value) -> Result<&str, String> {
        let faction = args
            .get("faction")
            .and_then(Value::as_str)
            .ok_or("missing required parameter 'faction' ('red' or 'blue')")?;
        if !matches!(faction, "red" | "blue") {
            return Err(format!(
                "invalid faction '{faction}'; expected 'red' or 'blue'"
            ));
        }
        Ok(faction)
    }

    fn tool_claim_faction(&mut self, args: &Value) -> Result<Value, String> {
        let faction = Self::parse_faction(args)?.to_owned();
        let coord = self.coord()?;
        let ids: Vec<String> = coord
            .simulation
            .world
            .entities
            .values()
            .filter(|e| {
                matches!(
                    e.kind.as_str(),
                    "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
                ) && text(e, "team") == faction
            })
            .map(|e| e.id.clone())
            .collect();
        let mut guard = self.overrides.lock().expect("override lock poisoned");
        for id in &ids {
            guard.controlled.insert(id.clone());
        }
        Ok(json!({
            "faction": faction,
            "llm_controlled": true,
            "claimed_units": ids,
        }))
    }

    fn tool_release_faction(&mut self, args: &Value) -> Result<Value, String> {
        let faction = Self::parse_faction(args)?.to_owned();
        let coord = self.coord()?;
        let ids: Vec<String> = coord
            .simulation
            .world
            .entities
            .values()
            .filter(|e| {
                matches!(
                    e.kind.as_str(),
                    "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
                ) && text(e, "team") == faction
            })
            .map(|e| e.id.clone())
            .collect();
        let mut guard = self.overrides.lock().expect("override lock poisoned");
        for id in &ids {
            guard.controlled.remove(id);
            guard.queued.remove(id);
        }
        Ok(json!({
            "faction": faction,
            "llm_controlled": false,
            "released_units": ids,
        }))
    }

    fn tool_get_faction_view(&self, args: &Value) -> Result<Value, String> {
        let faction = Self::parse_faction(args)?;
        let coord = self.coord()?;
        let world = &coord.simulation.world;
        let controlled = self
            .overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .clone();
        let (width, height) = world
            .entities
            .values()
            .find(|e| e.kind == "Environment")
            .map(|e| (number(e, "width"), number(e, "height")))
            .unwrap_or((50, 25));

        let own_group_id = format!("group-{faction}");
        let own_score = world
            .entities
            .get(&own_group_id)
            .map(|e| number(e, "score"))
            .unwrap_or(0);

        let sd_stocks = coord
            .sd
            .snapshot(&[
                format!("{faction}_ammo"),
                format!("{faction}_fuel"),
                format!("{faction}_food"),
                format!("{faction}_medical_supplies"),
                format!("{faction}_service_availability"),
            ])
            .unwrap_or_default();

        let alive_friendlies: Vec<&Entity> = world
            .entities
            .values()
            .filter(|e| is_alive(e) && text(e, "team") == faction)
            .collect();

        let mut friendly_units = Vec::new();
        let mut friendly_depot = Value::Null;
        let mut objective_zones = Vec::new();

        for e in world.entities.values() {
            if e.kind == "GameZone" {
                objective_zones.push(json!({
                    "id": e.id,
                    "x": number(e, "x"),
                    "y": number(e, "y"),
                }));
                continue;
            }
            if text(e, "team") != faction {
                continue;
            }
            if e.kind == "SupplyDepot" {
                friendly_depot = json!({
                    "id": e.id,
                    "x": number(e, "x"),
                    "y": number(e, "y"),
                    "shield": number(e, "shield"),
                    "destroyed": e.properties.get("destroyed").and_then(Value::as_bool) == Some(true),
                });
                continue;
            }
            if !matches!(
                e.kind.as_str(),
                "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
            ) {
                continue;
            }
            let (ax, ay) = (number(e, "x"), number(e, "y"));
            let hex_moves: Vec<Value> = hex_dirs(ay)
                .into_iter()
                .enumerate()
                .map(|(i, (dx, dy))| {
                    let (nx, ny) = (ax + dx, ay + dy);
                    let in_bounds = nx >= 0 && ny >= 0 && nx < width && ny < height;
                    let occupied_by = world
                        .entities
                        .values()
                        .find(|o| {
                            o.id != e.id
                                && is_alive(o)
                                && number(o, "x") == nx
                                && number(o, "y") == ny
                        })
                        .map(|o| o.id.clone());
                    json!({
                        "direction": HEX_DIR_NAMES[i],
                        "x": nx,
                        "y": ny,
                        "passable": in_bounds && occupied_by.is_none(),
                    })
                })
                .collect();

            friendly_units.push(json!({
                "id": e.id,
                "kind": e.kind,
                "alive": is_alive(e),
                "x": ax,
                "y": ay,
                "bearing": e.properties.get("bearing").and_then(Value::as_i64).unwrap_or_else(|| default_bearing(faction)),
                "shield": number(e, "shield"),
                "radar": number(e, "radar"),
                "weapon_range": number(e, "weapon_range"),
                "service_range": number(e, "service_range"),
                "resources": e.resources,
                "capabilities": e.capabilities,
                "llm_controlled": controlled.contains(&e.id),
                "hex_moves": hex_moves,
            }));
        }

        // Strict fog-of-war: only include hostile entities within radar range of at least one alive friendly unit.
        let mut spotted_enemies = Vec::new();
        for enemy in world.entities.values() {
            if !matches!(
                enemy.kind.as_str(),
                "GroundUnit" | "LogisticsUnit" | "MedicalUnit" | "SupplyDepot"
            ) || text(enemy, "team") == faction
            {
                continue;
            }
            if enemy.properties.get("destroyed").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let (ex, ey) = (number(enemy, "x"), number(enemy, "y"));
            let spotters: Vec<String> = alive_friendlies
                .iter()
                .filter(|f| {
                    let r = number(f, "radar").max(0);
                    let dx = number(f, "x") - ex;
                    let dy = number(f, "y") - ey;
                    dx * dx + dy * dy <= r * r
                })
                .map(|f| f.id.clone())
                .collect();
            if !spotters.is_empty() {
                spotted_enemies.push(json!({
                    "id": enemy.id,
                    "kind": enemy.kind,
                    "x": ex,
                    "y": ey,
                    "shield": number(enemy, "shield"),
                    "bearing": enemy.properties.get("bearing").and_then(Value::as_i64).unwrap_or_else(|| default_bearing(text(enemy, "team"))),
                    "spotted_by": spotters,
                }));
            }
        }

        Ok(json!({
            "tick": world.tick,
            "lifecycle": format!("{:?}", coord.lifecycle()),
            "faction": faction,
            "score": own_score,
            "map": { "topology": "odd-r-hex", "width": width, "height": height },
            "sd_stocks": sd_stocks,
            "friendly_depot": friendly_depot,
            "friendly_units": friendly_units,
            "spotted_enemies": spotted_enemies,
            "objective_zones": objective_zones,
            "match_result": self.match_result(),
        }))
    }

    fn tool_command_faction(&mut self, args: &Value) -> Result<Value, String> {
        let faction = Self::parse_faction(args)?.to_owned();
        let orders = args
            .get("orders")
            .and_then(Value::as_array)
            .ok_or("missing required array 'orders'")?;
        let mut accepted = Vec::new();
        for order in orders {
            let mut scoped = order.clone();
            if let Some(obj) = scoped.as_object_mut() {
                obj.insert("faction".into(), json!(faction));
            }
            accepted.push(self.tool_command_unit(&scoped)?);
        }
        Ok(json!({
            "faction": faction,
            "queued_count": accepted.len(),
            "orders": accepted,
        }))
    }

    fn tool_step_simulation(&mut self, args: &Value) -> Result<Value, String> {
        let ticks = args
            .get("ticks")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 50);

        self.events
            .0
            .lock()
            .expect("event buffer lock poisoned")
            .clear();

        let mut stepped = 0u64;
        for _ in 0..ticks {
            let coord = self.coord_mut()?;
            if coord.lifecycle() == Lifecycle::Stopped {
                break;
            }
            coord.step()?;
            stepped += 1;
            let world = &coord.simulation.world;
            if world.tick > 0 {
                let red_alive = world
                    .entities
                    .values()
                    .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "red")
                    .count();
                let blue_alive = world
                    .entities
                    .values()
                    .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "blue")
                    .count();
                if red_alive == 0 || blue_alive == 0 {
                    let _ = coord.simulation.stop();
                    break;
                }
            }
        }

        let captured: Vec<Event> =
            std::mem::take(&mut *self.events.0.lock().expect("event buffer lock poisoned"));
        let controlled: BTreeSet<String> = self
            .overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .clone();

        let mut unit_events = Vec::new();
        let mut red_events = Vec::new();
        let mut blue_events = Vec::new();
        for ev in captured {
            if let Some(id) = ev.entity_id.as_ref()
                && controlled.contains(id)
            {
                let item = json!({
                    "event_type": ev.event_type,
                    "entity_id": ev.entity_id,
                    "payload": ev.payload,
                });
                if let Some(ent) = self.coord()?.simulation.world.entities.get(id) {
                    match text(ent, "team") {
                        "red" => red_events.push(item.clone()),
                        "blue" => blue_events.push(item.clone()),
                        _ => {}
                    }
                }
                unit_events.push(item);
            }
        }

        let summary = self.tool_battlefield_summary()?;
        let mut controlled_states = Vec::new();
        for id in &controlled {
            if let Ok(st) = self.tool_get_unit_state(&json!({ "unit_id": id })) {
                controlled_states.push(st);
            }
        }

        Ok(json!({
            "ticks_advanced": stepped,
            "battlefield": summary,
            "match_result": self.match_result(),
            "controlled_unit_events": unit_events,
            "red_events": red_events,
            "blue_events": blue_events,
            "controlled_units": controlled_states,
        }))
    }

    fn is_stopped(&self) -> bool {
        self.coordinator
            .as_ref()
            .is_some_and(|c| c.lifecycle() == Lifecycle::Stopped)
    }

    fn match_result(&self) -> Option<Value> {
        let coord = self.coordinator.as_ref()?;
        if coord.lifecycle() != Lifecycle::Stopped {
            return None;
        }
        let world = &coord.simulation.world;
        let red_score = world
            .entities
            .get("group-red")
            .map(|e| number(e, "score"))
            .unwrap_or(0);
        let blue_score = world
            .entities
            .get("group-blue")
            .map(|e| number(e, "score"))
            .unwrap_or(0);
        let red_alive = world
            .entities
            .values()
            .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "red")
            .count();
        let blue_alive = world
            .entities
            .values()
            .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "blue")
            .count();
        let (winner, reason) = if red_alive == 0 && blue_alive == 0 {
            ("draw", "mutual_elimination")
        } else if blue_alive == 0 {
            ("red", "blue_eliminated")
        } else if red_alive == 0 {
            ("blue", "red_eliminated")
        } else if red_score > blue_score {
            ("red", "time_limit")
        } else if blue_score > red_score {
            ("blue", "time_limit")
        } else {
            ("draw", "time_limit")
        };
        Some(json!({
            "winner": winner,
            "reason": reason,
            "tick": world.tick,
            "red_score": red_score,
            "blue_score": blue_score,
            "red_ground_alive": red_alive,
            "blue_ground_alive": blue_alive,
        }))
    }

    fn tool_battlefield_summary(&self) -> Result<Value, String> {
        let coord = self.coord()?;
        let world = &coord.simulation.world;
        let red_score = world
            .entities
            .get("group-red")
            .map(|e| number(e, "score"))
            .unwrap_or(0);
        let blue_score = world
            .entities
            .get("group-blue")
            .map(|e| number(e, "score"))
            .unwrap_or(0);
        let red_alive = world
            .entities
            .values()
            .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "red")
            .count();
        let blue_alive = world
            .entities
            .values()
            .filter(|e| e.kind == "GroundUnit" && is_alive(e) && text(e, "team") == "blue")
            .count();
        let sd_snapshot = coord
            .sd
            .snapshot(&[
                "red_ammo".into(),
                "red_fuel".into(),
                "red_food".into(),
                "red_medical_supplies".into(),
                "red_service_availability".into(),
                "blue_ammo".into(),
                "blue_fuel".into(),
                "blue_food".into(),
                "blue_medical_supplies".into(),
                "blue_service_availability".into(),
            ])
            .unwrap_or_default();

        let zones: Vec<Value> = world
            .entities
            .values()
            .filter(|e| e.kind == "GameZone")
            .map(|e| {
                json!({
                    "id": e.id,
                    "x": number(e, "x"),
                    "y": number(e, "y"),
                })
            })
            .collect();

        Ok(json!({
            "tick": world.tick,
            "lifecycle": format!("{:?}", coord.lifecycle()),
            "red_score": red_score,
            "blue_score": blue_score,
            "red_ground_alive": red_alive,
            "blue_ground_alive": blue_alive,
            "sd_stocks": sd_snapshot,
            "zones": zones,
            "match_result": self.match_result(),
        }))
    }

    fn enforce_client_faction(
        tool_name: &str,
        args: &mut Value,
        client_faction: &str,
    ) -> Result<(), String> {
        match tool_name {
            "get_game_skill" => Ok(()),
            "get_faction_view" | "claim_faction" | "release_faction" | "command_faction"
            | "commit_turn" => {
                if let Some(req_f) = args.get("faction").and_then(Value::as_str)
                    && req_f != client_faction
                {
                    return Err(format!(
                        "client is locked to faction '{client_faction}' and cannot access '{req_f}'"
                    ));
                }
                if let Some(map) = args.as_object_mut() {
                    map.insert("faction".into(), json!(client_faction));
                }
                Ok(())
            }
            "command_unit" => {
                if let Some(map) = args.as_object_mut() {
                    map.insert("faction".into(), json!(client_faction));
                }
                Ok(())
            }
            "list_units" => {
                if let Some(req_t) = args.get("team").and_then(Value::as_str)
                    && req_t != client_faction
                {
                    return Err(format!(
                        "fog of war: faction '{client_faction}' cannot list '{req_t}' units; use get_faction_view"
                    ));
                }
                if let Some(map) = args.as_object_mut() {
                    map.insert("team".into(), json!(client_faction));
                }
                Ok(())
            }
            "get_unit_state" | "claim_unit" | "release_unit" => {
                let uid = args.get("unit_id").and_then(Value::as_str).unwrap_or("");
                if !uid.starts_with(&format!("{client_faction}-")) {
                    return Err(format!(
                        "fog of war: faction '{client_faction}' cannot access unit '{uid}'"
                    ));
                }
                Ok(())
            }
            "get_battlefield_summary" | "start_session" | "step_simulation" => Err(format!(
                "tool '{tool_name}' is reserved for the arena host; faction '{client_faction}' should use get_faction_view, command_faction, and commit_turn"
            )),
            _ => Ok(()),
        }
    }

    fn required_commit_factions(&self) -> BTreeSet<String> {
        let mut req = BTreeSet::new();
        let Ok(coord) = self.coord() else {
            return req;
        };
        let controlled = self
            .overrides
            .lock()
            .expect("override lock poisoned")
            .controlled
            .clone();
        for id in &controlled {
            if let Some(e) = coord.simulation.world.entities.get(id)
                && is_alive(e)
            {
                let team = text(e, "team");
                if matches!(team, "red" | "blue") {
                    req.insert(team.to_owned());
                }
            }
        }
        req
    }

    fn tool_commit_turn(&mut self, args: &Value) -> Result<Value, String> {
        let faction = Self::parse_faction(args)?.to_owned();
        if self.is_stopped() {
            let view = self.tool_get_faction_view(&json!({ "faction": faction }))?;
            let evs = self.last_events_for(&faction);
            return Ok(json!({
                "status": "match_finished",
                "tick": view["tick"],
                "match_result": self.match_result(),
                "faction_events": evs,
                "faction_view": view,
            }));
        }
        let current_tick = self.coord()?.simulation.world.tick;
        self.committed_factions.insert(faction.clone());

        let needed = self.required_commit_factions();
        let all_ready = needed.is_empty() || needed.is_subset(&self.committed_factions);
        if all_ready {
            self.committed_factions.clear();
            let stepped = self.tool_step_simulation(&json!({ "ticks": 1 }))?;
            self.last_red_events = stepped["red_events"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            self.last_blue_events = stepped["blue_events"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let view = self.tool_get_faction_view(&json!({ "faction": faction }))?;
            let evs = if faction == "red" {
                self.last_red_events.clone()
            } else {
                self.last_blue_events.clone()
            };
            let match_result = self.match_result();
            let status = if match_result.is_some() {
                "match_finished"
            } else {
                "tick_advanced"
            };
            Ok(json!({
                "status": status,
                "previous_tick": current_tick,
                "tick": view["tick"],
                "match_result": match_result,
                "faction_events": evs,
                "faction_view": view,
            }))
        } else {
            Ok(json!({
                "status": "waiting_for_opponent",
                "tick": current_tick,
                "committed": self.committed_factions.iter().cloned().collect::<Vec<_>>(),
            }))
        }
    }

    pub fn current_tick(&self) -> Option<u64> {
        self.coordinator.as_ref().map(|c| c.simulation.world.tick)
    }

    pub fn last_events_for(&self, faction: &str) -> Vec<Value> {
        if faction == "red" {
            self.last_red_events.clone()
        } else {
            self.last_blue_events.clone()
        }
    }
}

/// Thread-safe shared arena wrapper that coordinates two concurrent MCP clients (Red and Blue)
/// against one GroundSim 2.0 session using a `Condvar` turn barrier on `commit_turn`.
#[derive(Clone, Default)]
pub struct SharedArena {
    inner: Arc<(Mutex<GroundSimMcpServer>, Condvar)>,
}

impl SharedArena {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_dual_match(
        &self,
        experiment: &str,
        seed: u64,
        duration_ticks: u64,
    ) -> Result<Value, String> {
        let (lock, cv) = &*self.inner;
        let mut srv = lock.lock().expect("arena lock poisoned");
        let res = srv.call_tool(
            "start_session",
            &json!({
                "experiment": experiment,
                "seed": seed,
                "duration_ticks": duration_ticks,
                "controlled_factions": ["red", "blue"],
            }),
        );
        cv.notify_all();
        res
    }

    /// Handle a JSON-RPC 2.0 request from a client, blocking cleanly on `commit_turn` until
    /// both factions commit (or `turn_timeout` elapses).
    pub fn handle_request(&self, req: &Value, turn_timeout: Duration) -> Option<Value> {
        let client_faction = req
            .get("_client_faction")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let tool_name = req
            .get("params")
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");

        let (lock, cv) = &*self.inner;
        let mut srv = lock.lock().expect("arena lock poisoned");

        // Special blocking barrier path for `commit_turn` so two concurrent LLMs stay synchronized.
        if method == "tools/call" && tool_name == "commit_turn" {
            let id = req.get("id").cloned().unwrap_or(Value::Null);
            let mut args = req
                .get("params")
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            if let Some(cf) = client_faction.as_deref()
                && let Err(err) =
                    GroundSimMcpServer::enforce_client_faction("commit_turn", &mut args, cf)
            {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "content": [{ "type": "text", "text": err }], "isError": true }
                }));
            }
            let faction = match args.get("faction").and_then(Value::as_str) {
                Some(f @ ("red" | "blue")) => f.to_owned(),
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": "missing faction ('red' or 'blue')" }], "isError": true }
                    }));
                }
            };
            let start_tick = match srv.current_tick() {
                Some(t) => t,
                None => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": "no active match yet; wait for host to start the simulation" }], "isError": true }
                    }));
                }
            };

            let first = srv.tool_commit_turn(&json!({ "faction": faction }));
            match first {
                Ok(val)
                    if val["status"] == "tick_advanced" || val["status"] == "match_finished" =>
                {
                    cv.notify_all();
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
                            }],
                            "isError": false
                        }
                    }));
                }
                Ok(_) => {
                    // Wait until the opponent commits and advances `current_tick`, or match stops, or timeout.
                    let deadline = std::time::Instant::now() + turn_timeout;
                    while srv.current_tick() == Some(start_tick) && !srv.is_stopped() {
                        let now = std::time::Instant::now();
                        if now >= deadline {
                            let timeout_val = json!({
                                "status": "waiting_timeout",
                                "tick": start_tick,
                                "message": "Timed out waiting for opponent to commit turn; call commit_turn again when ready."
                            });
                            return Some(json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{
                                        "type": "text",
                                        "text": serde_json::to_string_pretty(&timeout_val).unwrap_or_else(|_| timeout_val.to_string())
                                    }],
                                    "isError": false
                                }
                            }));
                        }
                        let (guard, _) = cv
                            .wait_timeout(srv, deadline - now)
                            .expect("arena condvar poisoned");
                        srv = guard;
                    }
                    let view = srv
                        .tool_get_faction_view(&json!({ "faction": faction }))
                        .unwrap_or_else(|e| json!({ "error": e }));
                    let evs = srv.last_events_for(&faction);
                    let match_result = srv.match_result();
                    let status = if match_result.is_some() {
                        "match_finished"
                    } else {
                        "tick_advanced"
                    };
                    let payload = json!({
                        "status": status,
                        "previous_tick": start_tick,
                        "tick": view["tick"],
                        "match_result": match_result,
                        "faction_events": evs,
                        "faction_view": view,
                    });
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{
                                "type": "text",
                                "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
                            }],
                            "isError": false
                        }
                    }));
                }
                Err(err) => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": [{ "type": "text", "text": err }], "isError": true }
                    }));
                }
            }
        }

        let resp = srv.handle_jsonrpc_for_faction(req, client_faction.as_deref());
        if method == "tools/call" && matches!(tool_name, "start_session" | "step_simulation") {
            cv.notify_all();
        }
        resp
    }
}
