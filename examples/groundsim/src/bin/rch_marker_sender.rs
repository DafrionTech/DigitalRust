//! Exercise-only Fabric sender using the shared RCH marker codec and Fabric SDK.
//!
//! Supervisor protocol: one JSON object per stdout line (`ready`, `checked`, `preview`,
//! `progress`, `stale`, `stopped`, `failed`; see docs/simulation/README.md). Stderr is
//! human diagnostics only and is not a protocol.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use digitalrust_simulation_fabric::{Observer, validate_run_id};
use groundsim::{
    geography::{GeoGrid, Grid, HexGrid},
    rch::{
        Control, Maintenance, MappingScope, MarkerMapping, MarkerMessage, MarkerProjection,
        ObserverJournal, Outbox, SenderOptions, SystemClock, Transport, is_hex32, run_maintenance,
        run_sender,
    },
};
use lxmf_sdk::{
    Client, DeliveryState, LxmfSdk, LxmfSdkIdentity, MessageId, SdkConfig, SdkError, SendRequest,
    StartRequest, ZmqPipelineBackendClient, ZmqPipelineBackendConfig, ZmqRecoveryDecision,
};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
    sync::mpsc,
    thread,
    time::Instant,
};

const USAGE: &str = "usage: rch_marker_sender [--pace-ms MS] [--broker-scope ID] [--hex odd-r:WxH --mapping FILE [--reuse-mapping]] [--preview|--check] [--drain-timeout-ms MS] [--progress-ms MS] [--stdin-control] JOURNAL RUN_ID LAT LON CELL_METRES ZMQ_ENDPOINT SOURCE RCH_DESTINATION (omit RUN_ID with --broker-scope)
   or: rch_marker_sender (--clear|--recreate) --mapping FILE [--pace-ms MS] [--progress-ms MS] [--stdin-control] ZMQ_ENDPOINT SOURCE RCH_DESTINATION";

fn status(line: Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            status(json!({"status": "failed", "error": error}));
            ExitCode::FAILURE
        }
    }
}

/// Short scrubbed error kind (category and machine code only, never the message or payload).
fn kind(error: &SdkError) -> String {
    let code: String = error
        .machine_code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    format!("{:?} {code}", error.category)
}

/// Timeout, transport or busy: the daemon may or may not have queued the request.
fn outcome_unknown(error: &SdkError) -> bool {
    matches!(
        ZmqRecoveryDecision::for_error(error, false),
        ZmqRecoveryDecision::ReconcileOperation | ZmqRecoveryDecision::StorageBackpressure
    )
}

struct Sdk {
    client: Client<ZmqPipelineBackendClient>,
    source: String,
    destination: String,
}
impl Transport for Sdk {
    fn send(&mut self, message: &MarkerMessage, attempt: u32) -> Result<Option<String>, String> {
        let payload = json!({"content":"SIMULATED GroundSim marker", "fields":{"_lxmf_fields_msgpack_b64":STANDARD.encode(&message.fields)}});
        // Per-attempt key: the daemon ignores it, and the SDK's in-process cache would answer a
        // resend under a stable key with the earlier (possibly failed) message ID.
        let request = SendRequest::new(self.source.clone(), self.destination.clone(), payload)
            .with_correlation_id(message.command_id.clone())
            .with_idempotency_key(format!("{}-a{attempt}", message.command_id))
            .with_delivery_method("direct")
            .with_ttl_ms(60_000)
            .with_try_propagation_on_fail(false);
        match self.client.send(request) {
            Ok(id) => {
                eprintln!("queued marker {} as message {}", message.marker_id, id.0);
                Ok(Some(id.0))
            }
            Err(e) if outcome_unknown(&e) => {
                eprintln!(
                    "marker {} send attempt {attempt} outcome unknown ({}); will resend",
                    message.marker_id,
                    kind(&e)
                );
                Ok(None)
            }
            Err(e) => Err(format!(
                "Fabric daemon rejected a marker send ({})",
                kind(&e)
            )),
        }
    }
    fn poll(&mut self, handle: &str) -> Result<Option<bool>, String> {
        let status = match self.client.status(MessageId(handle.to_owned())) {
            Ok(status) => status,
            // Still pending; the outbox receipt timeout bounds the wait.
            Err(e) if outcome_unknown(&e) => None,
            Err(e) => return Err(format!("Fabric daemon status query failed ({})", kind(&e))),
        };
        Ok(status
            .filter(|s| s.terminal)
            .map(|s| s.state == DeliveryState::Delivered))
    }
}

fn value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} needs a value"))
}
fn millis(raw: &str, flag: &str) -> Result<u64, String> {
    raw.parse()
        .map_err(|_| format!("{flag} must be a non-negative integer"))
}

/// Start the SDK against the local daemon and import the identity, which must match `source`.
fn connect(endpoint: &str, source: &str) -> Result<Client<ZmqPipelineBackendClient>, String> {
    let mut config = ZmqPipelineBackendConfig::local(endpoint);
    // The 5 s SDK default was exceeded by a slow but successful live send.
    config.request_timeout = std::time::Duration::from_secs(15);
    let client = Client::new(
        ZmqPipelineBackendClient::new(config)
            .map_err(|_| "cannot configure the local Fabric daemon connection")?,
    );
    client
        .start(
            StartRequest::new(SdkConfig::desktop_local_default()).with_requested_capabilities([
                "sdk.capability.identity_multi",
                "sdk.capability.identity_import_export",
            ]),
        )
        .map_err(|_| "local Fabric daemon is not reachable")?;
    let identity_file = env::var("GROUNDSIM_IDENTITY_FILE").map_err(
        |_| "GROUNDSIM_IDENTITY_FILE must point to the registered Fabric private identity",
    )?;
    let key = std::fs::read(identity_file).map_err(|_| "cannot read Fabric identity file")?;
    let identity = client
        .identity_import(lxmf_sdk::domain::IdentityImportRequest {
            bundle_base64: STANDARD.encode(key),
            passphrase: None,
            display_name: Some("GroundSim Exercise".into()),
            capabilities: Vec::new(),
            metadata: Default::default(),
            extensions: Default::default(),
        })
        .map_err(|_| "Fabric identity import failed")?;
    if identity
        .delivery_destination
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
        != Some(source)
    {
        return Err("the identity file does not match SOURCE".into());
    }
    Ok(client)
}

/// Supervisor requests: with `--stdin-control`, a `stop` line drains and EOF cancels.
fn controls(stdin_control: bool) -> impl FnMut() -> Control {
    let (tx, rx) = mpsc::channel();
    if stdin_control {
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                match line.as_deref().map(str::trim) {
                    Ok("stop") => {
                        if tx.send(Control::Drain).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let _ = tx.send(Control::Cancel);
        });
    }
    let mut requested = Control::Run;
    move || {
        while let Ok(next) = rx.try_recv() {
            if requested != Control::Cancel {
                requested = next;
            }
        }
        requested
    }
}

/// Emit the final line: exit 0 when everything was sent, 3 when something was not.
fn finish(stopped: Value) -> ExitCode {
    let clean = stopped["unsent"] == 0 && stopped["reason"] != "cancelled";
    status(stopped);
    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    }
}

fn run() -> Result<ExitCode, String> {
    let raw: Vec<String> = env::args().skip(1).collect();
    let mut args = Vec::new();
    let (mut pace_ms, mut drain_timeout_ms, mut progress_ms) = (0, 30_000, 1_000);
    let (mut scope, mut hex, mut mapping_path) = (None, None, None);
    let (mut reuse, mut preview, mut check, mut stdin_control) = (false, false, false, false);
    let mut maintenance = None;
    let mut i = 0;
    while i < raw.len() {
        let flag = raw[i].as_str();
        match flag {
            "--pace-ms" => pace_ms = millis(value(&raw, &mut i, flag)?, flag)?,
            "--drain-timeout-ms" => drain_timeout_ms = millis(value(&raw, &mut i, flag)?, flag)?,
            "--progress-ms" => progress_ms = millis(value(&raw, &mut i, flag)?, flag)?.max(1),
            "--broker-scope" => scope = Some(value(&raw, &mut i, flag)?.to_owned()),
            "--mapping" => mapping_path = Some(PathBuf::from(value(&raw, &mut i, flag)?)),
            "--hex" => {
                let board = value(&raw, &mut i, flag)?
                    .strip_prefix("odd-r:")
                    .and_then(|b| b.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse::<i64>().ok()?, h.parse::<i64>().ok()?)))
                    .ok_or("--hex needs odd-r:WIDTHxHEIGHT, for example odd-r:60x43")?;
                hex = Some(board);
            }
            "--reuse-mapping" => reuse = true,
            "--preview" => preview = true,
            "--check" => check = true,
            "--stdin-control" => stdin_control = true,
            "--clear" | "--recreate" if maintenance.is_some() => return Err(USAGE.into()),
            "--clear" => maintenance = Some(Maintenance::Clear),
            "--recreate" => maintenance = Some(Maintenance::Recreate),
            _ => args.push(raw[i].clone()),
        }
        i += 1;
    }
    if let Some(mode) = maintenance {
        // Only the mapping's own markers; no journal, grid or broker scope.
        if args.len() != 3 || preview || check || reuse || hex.is_some() || scope.is_some() {
            return Err(USAGE.into());
        }
        let path = mapping_path.ok_or("--clear and --recreate need --mapping")?;
        let source = args[1].to_ascii_lowercase();
        let destination = args[2].to_ascii_lowercase();
        if !is_hex32(&source) || !is_hex32(&destination) {
            return Err("SOURCE and RCH_DESTINATION must be 32 hex characters".into());
        }
        let mut mapping = MarkerMapping::load(path, &destination, &source)?;
        let client = connect(&args[0], &source)?;
        let stopped = run_maintenance(
            &mut mapping,
            mode,
            &mut Outbox::new(pace_ms),
            &mut Sdk {
                client,
                source,
                destination,
            },
            &mut SystemClock(Instant::now()),
            SenderOptions {
                drain_timeout_ms,
                progress_ms,
                poll_ms: 50,
            },
            &mut controls(stdin_control),
            &mut status,
        )?;
        return Ok(finish(stopped));
    }
    if args.len() != 8 - usize::from(scope.is_some()) || (preview && check) {
        return Err(USAGE.into());
    }
    let journal = args.remove(0);
    let scope = match scope {
        Some(scope) => scope,
        None => args.remove(0),
    };
    validate_run_id(&scope)?;
    let number = |s: &str, what: &str| s.parse::<f64>().map_err(|_| format!("invalid {what}"));
    let (lat, lon, cell) = (
        number(&args[0], "LAT")?,
        number(&args[1], "LON")?,
        number(&args[2], "CELL_METRES")?,
    );
    let source = args[4].to_ascii_lowercase();
    let destination = args[5].to_ascii_lowercase();
    if !is_hex32(&source) || !is_hex32(&destination) {
        return Err("SOURCE and RCH_DESTINATION must be 32 hex characters".into());
    }
    let grid = match hex {
        Some((w, h)) => Grid::Hex(HexGrid::new(lat, lon, cell, w, h)?),
        None => Grid::Square(GeoGrid::new(lat, lon, cell)?),
    };
    if preview {
        let Grid::Hex(board) = grid else {
            return Err("--preview needs --hex".into());
        };
        let corners: Vec<Value> = board
            .footprint()?
            .into_iter()
            .map(|((x, y), (lat, lon))| json!({"cell": [x, y], "lat": lat, "lon": lon}))
            .collect();
        status(json!({"status": "preview", "grid": "hex-odd-r", "corners": corners}));
        return Ok(ExitCode::SUCCESS);
    }
    if hex.is_some() && mapping_path.is_none() {
        return Err("--hex needs a private --mapping file".into());
    }
    if reuse && mapping_path.is_none() {
        return Err("--reuse-mapping needs --mapping".into());
    }
    let mut projection = MarkerProjection::new(grid, source.clone(), hex.is_some())?;
    if let Ok(path) = env::var("GROUNDSIM_MARKERS_FILE") {
        let ids = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        projection.reuse_existing(ids)?;
    }
    if !check && let Some(path) = mapping_path {
        let scope = MappingScope {
            exercise: scope.clone(),
            hub: destination.clone(),
            source: source.clone(),
        };
        projection.use_mapping(MarkerMapping::open(path, scope, reuse)?);
    }
    let client = connect(&args[3], &source)?;
    let grid_name = if hex.is_some() { "hex-odd-r" } else { "square" };
    if check {
        // Daemon reachable and identity matches; no journal opened and no marker written.
        status(json!({"status": "checked", "scope": scope, "grid": grid_name}));
        return Ok(ExitCode::SUCCESS);
    }
    let observer = Observer::open(&journal, &scope, &format!("rch-{}", std::process::id()))?;
    let mut control = controls(stdin_control);
    status(json!({
        "status": "ready",
        "scope": scope,
        "grid": grid_name,
        "markers_only": hex.is_some(),
    }));
    eprintln!("RCH marker sender ready; transport delivery does not prove RCH accepted a marker");
    let mut transport = Sdk {
        client,
        source,
        destination,
    };
    let stopped = run_sender(
        &mut ObserverJournal::new(observer),
        &mut projection,
        &mut Outbox::new(pace_ms),
        &mut transport,
        &mut SystemClock(Instant::now()),
        SenderOptions {
            drain_timeout_ms,
            progress_ms,
            poll_ms: 50,
        },
        &mut control,
        &mut status,
    )?;
    Ok(finish(stopped))
}
