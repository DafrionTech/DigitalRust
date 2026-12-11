//! Exercise-only Fabric sender using the shared RCH marker codec and Fabric SDK.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use digitalrust_simulation_fabric::Observer;
use groundsim::{geography::GeoGrid, rch::MarkerProjection};
use lxmf_sdk::{
    Client, DeliveryState, LxmfSdk, LxmfSdkIdentity, SdkConfig, SendRequest, StartRequest,
    ZmqPipelineBackendClient, ZmqPipelineBackendConfig,
};
use serde_json::json;
use std::{
    env, thread,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 8 {
        return Err("usage: rch_marker_sender JOURNAL RUN_ID LAT LON CELL_METRES ZMQ_ENDPOINT SOURCE RCH_DESTINATION".into());
    }
    let destination = &args[7];
    if destination.len() != 32 || !destination.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("RCH destination must be 32 hex characters".into());
    }
    let mut projection = MarkerProjection::new(
        GeoGrid::new(args[2].parse()?, args[3].parse()?, args[4].parse()?)?,
        args[6].clone(),
    )?;
    if let Ok(path) = env::var("GROUNDSIM_MARKERS_FILE") {
        let ids = serde_json::from_slice(&std::fs::read(path)?)?;
        projection.reuse_existing(ids)?;
    }
    let client = Client::new(ZmqPipelineBackendClient::new(
        ZmqPipelineBackendConfig::local(&args[5]),
    )?);
    client.start(
        StartRequest::new(SdkConfig::desktop_local_default()).with_requested_capabilities([
            "sdk.capability.identity_multi",
            "sdk.capability.identity_import_export",
        ]),
    )?;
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
    if identity.delivery_destination.as_deref() != Some(args[6].as_str()) {
        return Err("the identity file does not match SOURCE".into());
    }
    let mut observer = Observer::open(&args[0], &args[1], &format!("rch-{}", std::process::id()))?;
    eprintln!("RCH marker sender ready; a queued message does not prove RCH accepted it");
    let mut expected = 1;
    loop {
        for event in observer.fetch()? {
            if event.sequence != expected {
                return Err(format!(
                    "journal gap: expected {expected}, received {}",
                    event.sequence
                )
                .into());
            }
            expected += 1;
            let stopped = event.event_type == "simulation.stopped";
            if let Some(message) = projection.apply(&event)? {
                let payload = json!({"content":"SIMULATED GroundSim marker", "fields":{"_lxmf_fields_msgpack_b64":STANDARD.encode(&message.fields)}});
                let request = SendRequest::new(args[6].clone(), destination.clone(), payload)
                    .with_correlation_id(message.command_id.clone())
                    .with_idempotency_key(message.command_id)
                    .with_delivery_method("direct")
                    .with_ttl_ms(60_000)
                    .with_try_propagation_on_fail(false);
                let message_id = client.send(request)?;
                eprintln!(
                    "queued marker {} as message {}",
                    message.marker_id, message_id.0
                );
                let deadline = Instant::now() + Duration::from_secs(30);
                loop {
                    if let Some(status) = client.status(message_id.clone())?
                        && status.terminal
                    {
                        if status.state != DeliveryState::Delivered {
                            return Err(format!(
                                "marker transport failed: {:?} {:?}",
                                status.state, status.reason_code
                            )
                            .into());
                        }
                        break;
                    }
                    if Instant::now() >= deadline {
                        return Err(
                            "marker delivery receipt timed out; RCH acceptance is unknown".into(),
                        );
                    }
                    thread::sleep(Duration::from_millis(200));
                }
            }
            if stopped {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}
