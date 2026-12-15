//! GroundSim's local adapter for the reusable Experiment Manager.

use crate::{
    doctrine::{Doctrine, TeamBehaviour, parse_agent},
    experiment::{trained_team_behaviour, v21_policy_json, with_kind_agents},
    hybrid::{GroundHybridCoordinator, build_groundsim_loaded},
};
use digitalrust_simulation::{Event, Lifecycle, Publisher};
use digitalrust_simulation_hybrid::{
    ExperimentReport, HumanIntervention, InterventionCommand,
    analysis::ExperimentResult,
    runs::{
        DecisionProvider, ExperimentRun, RUN_SCHEMA, RunControl, RunManifest, RunOutput,
        RunProgress, RuntimeIdentity, SIMLIN_REVISION, sha256,
    },
    templates::{Artifacts, ExperimentDefinition, ExperimentTemplate, Parameters},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const DOMAIN: &str = "groundsim";
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn new_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{sequence}", timestamp.as_nanos(), std::process::id())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Providers {
    pub red: String,
    pub blue: String,
}

impl Providers {
    pub fn behaviour(&self) -> Result<crate::hybrid::HybridGroundBehaviour<TeamBehaviour>, String> {
        let (red, r) = parse_agent(&self.red)?;
        let (blue, b) = parse_agent(&self.blue)?;
        Ok(with_kind_agents(
            crate::hybrid::HybridGroundBehaviour::new(trained_team_behaviour(red, blue)?),
            r,
            b,
        ))
    }

    pub fn runtime(&self) -> Result<RuntimeIdentity, String> {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let digest = sha256(&fs::read(executable).map_err(|error| error.to_string())?);
        let mut decision_providers: Vec<DecisionProvider> =
            [("red", &self.red), ("blue", &self.blue)]
                .into_iter()
                .map(|(side, name)| {
                    let (doctrine, kinds) = parse_agent(name)?;
                    let weight_bytes: Option<&[u8]> = match doctrine {
                        Doctrine::Mlp => Some(include_bytes!("../data/mlp-policy.json")),
                        Doctrine::Mlp2 => Some(include_bytes!("../data/mlp2-policy.json")),
                        Doctrine::Mlp3 => Some(include_bytes!("../data/mlp3-policy.json")),
                        Doctrine::Mlp4 => Some(include_bytes!("../data/mlp4-policy.json")),
                        Doctrine::Mlp5 => Some(include_bytes!("../data/mlp5-policy.json")),
                        _ => v21_policy_json(doctrine).map(str::as_bytes),
                    };
                    Ok(DecisionProvider {
                        id: format!(
                            "groundsim.{side}.{}{}",
                            doctrine.as_str(),
                            if kinds { "+kinds" } else { "" }
                        ),
                        version: env!("CARGO_PKG_VERSION").into(),
                        weight_sha256: weight_bytes.map(sha256),
                    })
                })
                .chain([
                    Ok(DecisionProvider {
                        id: "groundsim.log-v4".into(),
                        version: env!("CARGO_PKG_VERSION").into(),
                        weight_sha256: Some(sha256(include_bytes!("../data/log-v4-policy.json"))),
                    }),
                    Ok(DecisionProvider {
                        id: "groundsim.med-v4".into(),
                        version: env!("CARGO_PKG_VERSION").into(),
                        weight_sha256: Some(sha256(include_bytes!("../data/med-v4-policy.json"))),
                    }),
                ])
                .collect::<Result<_, String>>()?;
        if parse_agent(&self.red)?.1 || parse_agent(&self.blue)?.1 {
            let sources = crate::experiment::kind_agent_weights();
            for (kind, bytes) in [
                (
                    "armor",
                    include_bytes!("../data/armor-policy.json").as_slice(),
                ),
                (
                    "aerial",
                    include_bytes!("../data/aerial-policy.json").as_slice(),
                ),
            ] {
                decision_providers.push(DecisionProvider {
                    id: format!(
                        "groundsim.{kind}.{}",
                        sources[kind].as_str().unwrap_or("unknown")
                    ),
                    version: env!("CARGO_PKG_VERSION").into(),
                    weight_sha256: (sources[kind] == "trained").then(|| sha256(bytes)),
                });
            }
        }
        let revision = env!("DIGITALRUST_SOURCE_REVISION");
        if revision.starts_with("unavailable") {
            return Err("DigitalRust build source revision is unavailable".into());
        }
        Ok(RuntimeIdentity {
            digitalrust_revision: revision.into(),
            executable_sha256: digest,
            simlin_revision: SIMLIN_REVISION.into(),
            decision_providers,
        })
    }
}

pub fn prepare(root: &Path, path: &Path, values: &Parameters) -> Result<ExperimentRun, String> {
    prepare_profile(root, path, values, false)
}

pub fn prepare_profile(
    root: &Path,
    path: &Path,
    values: &Parameters,
    simmanager: bool,
) -> Result<ExperimentRun, String> {
    let mut template = ExperimentTemplate::from_json(&read(path)?)?;
    if simmanager {
        let refs = &mut template.model_references;
        if refs.scenario != "examples/groundsim/data/hybrid/ground-hybrid-scenario.json" {
            return Err("SimManager 2.1 requires the standard hybrid scenario".into());
        }
        refs.scenario = "examples/groundsim/data/hybrid/simmanager-21.json".into();
        refs.metamodel_layers
            .push("examples/groundsim/data/hybrid/ground-armor-layer.json".into());
        template.id.push_str("-simmanager21");
        template.name.push_str(" · SimManager 2.1");
    }
    if template.domain != DOMAIN {
        return Err(format!(
            "GroundSim cannot execute domain '{}'",
            template.domain
        ));
    }
    let artifacts = Arc::new(template.read_artifacts(root)?);
    let definition = template.instantiate(&artifacts, values)?;
    Ok(ExperimentRun {
        definition,
        artifacts,
        replay: None,
    })
}

pub struct Silent;

impl Publisher for Silent {
    fn publish(&mut self, _: &Event) -> Result<(), String> {
        Ok(())
    }
}

pub fn settings(run: &ExperimentRun) -> Result<crate::experiment::GroundExperimentExt, String> {
    decode(
        run.artifacts
            .get("base_config")
            .ok_or("missing base configuration")?,
    )
}

pub fn coordinator<P: Publisher>(
    run: &ExperimentRun,
    providers: &Providers,
    publisher: P,
    accelerated: bool,
) -> Result<GroundHybridCoordinator<TeamBehaviour, P>, String> {
    if run.definition.template.domain != DOMAIN {
        return Err("incompatible GroundSim adapter".into());
    }
    let models = run.definition.load_models(&run.artifacts)?;
    if accelerated
        && (run.definition.config.sync_interval_ticks != 1
            || models
                .bindings
                .bindings
                .iter()
                .any(|binding| binding.sync_every_ticks != 1))
    {
        return Err(
            "batch admission requires one-tick coordinator and binding intervals (ADR-029)".into(),
        );
    }
    let mut config = run.definition.config.clone();
    if !config.monitored_variables.is_empty() {
        for measurement in &run.definition.template.measurements {
            if let digitalrust_simulation_hybrid::templates::MeasurementSource::Sd { key } =
                &measurement.source
                && !config.monitored_variables.contains(key)
            {
                config.monitored_variables.push(key.clone());
            }
        }
    }
    let mut coordinator = build_groundsim_loaded(
        config,
        models,
        providers.behaviour()?,
        settings(run)?.observation,
        publisher,
    )?;
    coordinator.set_observation_availability(run.definition.observations_available);
    if let Some(records) = &run.replay {
        coordinator.load_intervention_replay(records)?;
    }
    Ok(coordinator)
}

/// GroundSim's committed event counters extend the recorder report with domain measurements.
#[derive(Clone, Default)]
pub struct ResourceObservations(Arc<Mutex<BTreeMap<u64, BTreeMap<String, f64>>>>);

pub struct RunPublisher<P> {
    publisher: P,
    observations: Option<ResourceObservations>,
}

impl<P> RunPublisher<P> {
    pub fn new(publisher: P, observations: Option<ResourceObservations>) -> Self {
        Self {
            publisher,
            observations,
        }
    }
}

impl<P: Publisher> Publisher for RunPublisher<P> {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        self.publisher.publish(event)?;
        let Some(observations) = &self.observations else {
            return Ok(());
        };
        let Some(team) = event.payload["team"].as_str() else {
            return Ok(());
        };
        let (key, amount) = match event.event_type.as_str() {
            "hybrid.resource_consumed" => {
                let Some(resource) = event.payload["resource"].as_str() else {
                    return Ok(());
                };
                (
                    format!("{team}_{resource}_used"),
                    event.payload["amount"].as_f64(),
                )
            }
            "hybrid.medical_completed" => (
                format!("{team}_medical_supplies_used"),
                event.payload["medical_used"].as_f64(),
            ),
            "hybrid.resource_transferred" => (
                format!("{team}_services_completed"),
                event.payload["completed_services"].as_f64(),
            ),
            _ => return Ok(()),
        };
        if let Some(amount) = amount {
            *observations
                .0
                .lock()
                .unwrap()
                .entry(event.simulation_time_ms)
                .or_default()
                .entry(key)
                .or_default() += amount;
        }
        Ok(())
    }
}

impl ResourceObservations {
    fn extend_report(&self, report: &mut ExperimentReport) {
        let mut totals = BTreeMap::new();
        for team in ["red", "blue"] {
            for key in [
                "ammo_used",
                "fuel_used",
                "food_used",
                "medical_supplies_used",
                "services_completed",
            ] {
                totals.insert(format!("{team}_{key}"), 0.0);
            }
        }
        let observations = self.0.lock().unwrap();
        for row in &mut report.series {
            if let Some(changes) = observations.get(&row.simulation_time_ms) {
                for (key, amount) in changes {
                    *totals.entry(key.clone()).or_default() += amount;
                }
            }
            row.abm_metrics.extend(totals.clone());
        }
        report.summary.final_abm_metrics.extend(totals);
    }
}

pub fn run_accelerated(
    run: &ExperimentRun,
    providers: &Providers,
    control: &RunControl,
) -> RunOutput {
    let observations = ResourceObservations::default();
    let publisher = RunPublisher::new(Silent, Some(observations.clone()));
    let mut coordinator = coordinator(run, providers, publisher, true)?;
    coordinator.start()?;
    let limit = run
        .replay
        .as_ref()
        .and_then(|records| records.last())
        .map_or(
            coordinator.config.duration_ticks.saturating_mul(2),
            |last| last.tick.saturating_add(coordinator.config.duration_ticks),
        );
    for _ in 0..limit {
        if !control.checkpoint(coordinator.simulation.world.tick) {
            return Ok(None);
        }
        if coordinator.simulation.world.tick == coordinator.config.duration_ticks
            || coordinator.lifecycle() == Lifecycle::Stopped
        {
            break;
        }
        coordinator.step()?;
    }
    let tick = coordinator.simulation.world.tick;
    if !control.checkpoint(tick) {
        return Ok(None);
    }
    if coordinator.lifecycle() != Lifecycle::Stopped {
        if tick < coordinator.config.duration_ticks {
            return Err("simulation remained paused past its operator-step budget".into());
        }
        coordinator.simulation.stop()?;
    }
    Ok(Some(report(&coordinator, Some(&observations))))
}

pub fn report<P: Publisher>(
    coordinator: &GroundHybridCoordinator<TeamBehaviour, P>,
    observations: Option<&ResourceObservations>,
) -> ExperimentReport {
    let mut report = coordinator.recorder.report(
        &coordinator.config.id,
        coordinator.config.seed,
        &coordinator.config.shortage_thresholds,
    );
    if let Some(observations) = observations {
        observations.extend_report(&mut report);
    }
    report
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArchivedRun {
    pub manifest: RunManifest,
    pub providers: Providers,
    pub result: Option<ExperimentResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedDefinition {
    pub definition: ExperimentDefinition,
    pub artifacts: Artifacts,
}

pub fn save_definition(path: &Path, run: &ExperimentRun) -> Result<(), String> {
    publish(
        path,
        &encode(&SavedDefinition {
            definition: run.definition.clone(),
            artifacts: (*run.artifacts).clone(),
        })?,
    )
}

pub fn load_definition(path: &Path) -> Result<ExperimentRun, String> {
    let saved: SavedDefinition = decode(&read(path)?)?;
    if digitalrust_simulation_hybrid::runs::artifact_hashes(&saved.artifacts)
        != saved.definition.artifact_hashes
    {
        return Err("saved definition artifact hashes do not match".into());
    }
    Ok(ExperimentRun {
        definition: saved.definition,
        artifacts: Arc::new(saved.artifacts),
        replay: None,
    })
}

#[derive(Clone)]
pub struct FileRunStore(pub PathBuf);

impl FileRunStore {
    /// Preserve the exact local build once. A replay never launches an executable from an
    /// imported manifest. The caller can explicitly run the preserved build.
    pub fn preserve_runner(&self, runtime: &RuntimeIdentity) -> Result<(), String> {
        let directory = self.0.join("runners");
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let target = directory.join(&runtime.executable_sha256);
        if target.exists() {
            return Ok(());
        }
        let source = std::env::current_exe().map_err(|error| error.to_string())?;
        let temporary = directory.join(format!(".{}.pending", new_id()));
        let operation = (|| -> Result<(), String> {
            fs::copy(source, &temporary).map_err(|error| error.to_string())?;
            let file = File::open(&temporary).map_err(|error| error.to_string())?;
            file.sync_all().map_err(|error| error.to_string())?;
            if sha256(&fs::read(&temporary).map_err(|error| error.to_string())?)
                != runtime.executable_sha256
            {
                return Err("director binary changed while it was archived".into());
            }
            if let Err(error) = fs::hard_link(&temporary, &target)
                && error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(error.to_string());
            }
            File::open(&directory)
                .and_then(|directory| directory.sync_all())
                .map_err(|error| error.to_string())
        })();
        let _ = fs::remove_file(temporary);
        operation
    }

    pub fn archive_path(&self, id: &str) -> PathBuf {
        self.0.join("runs").join(format!("{id}.json"))
    }

    pub fn persist(
        &self,
        batch: &str,
        run: &ExperimentRun,
        progress: &RunProgress,
        output: RunOutput,
        providers: &Providers,
        runtime: &RuntimeIdentity,
    ) -> Result<PathBuf, String> {
        for bytes in run.artifacts.values() {
            let path = self.0.join("artifacts").join(sha256(bytes));
            if path.exists() {
                if read(&path)? != *bytes {
                    return Err("existing artifact does not match its content address".into());
                }
            } else if let Err(error) = publish(&path, bytes)
                && read(&path).ok().as_ref() != Some(bytes)
            {
                return Err(error);
            }
        }
        let result = output
            .ok()
            .flatten()
            .map(|report| ExperimentResult::from_report(&run.definition, report));
        let manifest = RunManifest {
            schema_version: RUN_SCHEMA.into(),
            batch_id: batch.into(),
            run_id: progress.id.clone(),
            definition_sha256: sha256(&encode(&run.definition)?),
            definition: run.definition.clone(),
            runtime: runtime.clone(),
            interventions: result
                .as_ref()
                .map_or_else(Vec::new, |result| result.report.interventions.clone()),
            elapsed_ms: progress.elapsed_ms.unwrap_or(0),
            status: progress.state,
            report_sha256: result
                .as_ref()
                .map(|result| encode(&result.report))
                .transpose()?
                .map(|data| sha256(&data)),
            failure: progress.error.clone(),
        };
        let path = self.archive_path(&progress.id);
        publish(
            &path,
            &encode(&ArchivedRun {
                manifest,
                providers: providers.clone(),
                result,
            })?,
        )?;
        Ok(path)
    }

    pub fn replay(&self, archive: &Path) -> Result<(ExperimentRun, ArchivedRun), String> {
        let prior: ArchivedRun = decode(&read(archive)?)?;
        let mut artifacts = Artifacts::new();
        for (key, digest) in &prior.manifest.definition.artifact_hashes {
            if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("invalid artifact digest in manifest".into());
            }
            artifacts.insert(key.clone(), read(&self.0.join("artifacts").join(digest))?);
        }
        let runtime = prior.providers.runtime()?;
        prior
            .manifest
            .verify(&artifacts, &runtime)
            .map_err(|error| {
                if runtime.executable_sha256 == prior.manifest.runtime.executable_sha256 {
                    error
                } else {
                    format!(
                        "{error}. Recorded runner: {}",
                        self.0
                            .join("runners")
                            .join(&prior.manifest.runtime.executable_sha256)
                            .display()
                    )
                }
            })?;
        let result = prior
            .result
            .as_ref()
            .ok_or("original report is unavailable")?;
        if Some(sha256(&encode(&result.report)?)) != prior.manifest.report_sha256
            || result.report.interventions != prior.manifest.interventions
        {
            return Err(
                "original report or intervention history does not match the manifest".into(),
            );
        }
        let run = ExperimentRun {
            definition: prior.manifest.definition.clone(),
            artifacts: Arc::new(artifacts),
            replay: Some(prior.manifest.interventions.clone()),
        };
        Ok((run, prior))
    }
}

pub fn validate_schedule(
    definition: &ExperimentDefinition,
    schedule: &[HumanIntervention],
) -> Result<(), String> {
    let mut unique = std::collections::BTreeSet::new();
    for intervention in schedule {
        if intervention.id.trim().is_empty()
            || intervention.actor.trim().is_empty()
            || intervention.tick == 0
            || intervention.tick > definition.config.duration_ticks.saturating_mul(2)
            || !unique.insert(&intervention.id)
            || !permitted_live_intervention(definition, intervention)
        {
            return Err(format!(
                "invalid or unpermitted intervention '{}'",
                intervention.id
            ));
        }
    }
    Ok(())
}

pub fn permitted_live_intervention(
    definition: &ExperimentDefinition,
    intervention: &HumanIntervention,
) -> bool {
    let permissions = &definition.template.permitted_interventions;
    match &intervention.command {
        InterventionCommand::Pause | InterventionCommand::Resume | InterventionCommand::Stop => {
            true
        }
        InterventionCommand::SetInformationDelay { ticks } => permissions
            .max_information_delay_ticks
            .is_some_and(|maximum| *ticks <= maximum),
        InterventionCommand::SetInput { variable, .. } => permissions.set_inputs.contains(variable),
        InterventionCommand::SetDisruption { variable, .. } => {
            permissions.disruption_inputs.contains(variable)
        }
    }
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(format!(
            "{} exceeds the experiment file limit",
            path.display()
        ));
    }
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    serde_json::from_slice(data).map_err(|error| error.to_string())
}

pub fn encode(value: &impl Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|error| error.to_string())
}

/// Publish a complete immutable file by linking a synced sibling temporary file.
pub fn publish(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("experiment file exceeds storage limit".into());
    }
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let temporary = directory.join(format!(".{}.pending", new_id()));
    let operation = (|| -> std::io::Result<()> {
        let mut file = File::create_new(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::hard_link(&temporary, path)?;
        File::open(directory)?.sync_all()
    })();
    let _ = fs::remove_file(temporary);
    operation.map_err(|error| format!("{}: {error}", path.display()))
}
