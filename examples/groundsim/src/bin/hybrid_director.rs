//! GroundSim 2.0 Exercise Director CLI & live simulation host for R3AKT SimManager.
//!
//! Runs any experiment configuration (A-N, `--experiment <name>` or `--config <file.json>`) with
//! live human interventions over stdin,
//! optional Fabric publication, CSV/JSON export, and optional `--stream` live telemetry for Rune.
//!
//! Supported stdin commands while running:
//!   pause
//!   resume
//!   stop
//!   set <variable> <value>
//!   disrupt <variable> <0|1>
//!   delay <ticks>
//!   status

use digitalrust_simulation::{Event, Lifecycle, Publisher, World};
use digitalrust_simulation_fabric::Fabric;
use digitalrust_simulation_hybrid::{
    HumanIntervention, InterventionCommand, SystemDynamicsEngine,
    runs::{
        ExecutionMode, ExecutionState, ExperimentBatch, ResourceLimits, RunProgress, prepare_runs,
        sha256, validate_batch,
    },
    templates::Parameters,
};
use groundsim::{
    experiment::{
        BoardSize, apply_board_duration, build_experiment_with, experiment_json, load_experiment,
    },
    experiment_manager::{
        self as manager, FileRunStore, Providers, ResourceObservations, RunPublisher, decode,
        encode, load_definition, new_id, prepare_profile, read, save_definition,
    },
    hybrid::OperationalStrategy,
    kinds,
    result::match_result,
};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

enum Output {
    Fabric(Box<Fabric>, bool),
    Silent,
}

impl Publisher for Output {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        let Self::Fabric(fabric, stream) = self else {
            return Ok(());
        };
        if let Err(error) = fabric.publish(event) {
            // The broker is an optional output: disable it, record the gap, keep the game running.
            let gap = serde_json::json!({
                "status": "disabled",
                "error": error,
                "first_unpublished_sequence": event.sequence,
            });
            eprintln!("warning: broker output disabled: {gap}");
            if *stream {
                println!("BROKER|{gap}");
            }
            *self = Self::Silent;
        }
        Ok(())
    }
}

fn parse_director_command(line: &str, tick: u64, seq: usize) -> Option<HumanIntervention> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let cmd = match parts.as_slice() {
        ["pause"] => InterventionCommand::Pause,
        ["resume"] => InterventionCommand::Resume,
        ["stop"] => InterventionCommand::Stop,
        ["set", var, val] => InterventionCommand::SetInput {
            variable: (*var).to_owned(),
            value: val.parse().ok()?,
        },
        ["disrupt", var, flag] => {
            let active = *flag == "1" || *flag == "true" || *flag == "on";
            InterventionCommand::SetDisruption {
                variable: (*var).to_owned(),
                active,
                override_value: 1.0,
                restore_value: 0.0,
            }
        }
        ["delay", ticks] => InterventionCommand::SetInformationDelay {
            ticks: ticks.parse().ok()?,
        },
        _ => return None,
    };
    Some(HumanIntervention {
        id: format!("live-dir-{seq}"),
        tick,
        actor: "exercise-director".into(),
        command: cmd,
        note: Some(line.trim().to_owned()),
    })
}

#[allow(clippy::too_many_arguments)]
fn emit_stream_tick(
    tick: u64,
    sd_time: f64,
    info_delay: u64,
    lifecycle: &Lifecycle,
    sd_values: &std::collections::BTreeMap<String, f64>,
    abm_metrics: &std::collections::BTreeMap<String, f64>,
    world: &World,
    interventions_total: usize,
    last_intervention: Option<&str>,
    red_strategy: &str,
    blue_strategy: &str,
) {
    let mut out = io::stdout().lock();
    let state_str = match lifecycle {
        Lifecycle::Ready => "ready",
        Lifecycle::Running => "running",
        Lifecycle::Paused => "paused",
        Lifecycle::Stopped => "stopped",
    };

    let (grid_w, grid_h) = world
        .entities
        .values()
        .find(|e| e.kind == "Environment")
        .map(|e| {
            (
                e.properties
                    .get("width")
                    .and_then(Value::as_i64)
                    .unwrap_or(50),
                e.properties
                    .get("height")
                    .and_then(Value::as_i64)
                    .unwrap_or(25),
            )
        })
        .unwrap_or((60, 43));

    // Frame 1: scalar SD & ABM metrics
    let _ = write!(
        out,
        "TICK|tick={tick}|sd_time={sd_time:.2}|info_delay={info_delay}|state={state_str}|interventions={interventions_total}|grid_w={grid_w}|grid_h={grid_h}|red_strat={red_strategy}|blue_strat={blue_strategy}"
    );
    for (k, v) in sd_values {
        let _ = write!(out, "|sd.{k}={v:.3}");
    }
    for (k, v) in abm_metrics {
        let _ = write!(out, "|abm.{k}={v:.3}");
    }
    if let Some(note) = last_intervention {
        let clean = note.replace(['|', '\n', '\r'], " ");
        let _ = write!(out, "|last_int={clean}");
    }
    let _ = writeln!(out);

    // Frame 2: spatial entities (game pieces, SupplyDepot, GameZone)
    let _ = write!(out, "ENTITIES");
    for e in world.entities.values() {
        if kinds::is_unit_kind(&e.kind) || matches!(e.kind.as_str(), "SupplyDepot" | "GameZone") {
            let x = e.properties.get("x").and_then(Value::as_i64).unwrap_or(0);
            let y = e.properties.get("y").and_then(Value::as_i64).unwrap_or(0);
            let team = e
                .properties
                .get("team")
                .and_then(Value::as_str)
                .unwrap_or("neutral");
            let shield = e
                .properties
                .get("shield")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let destroyed = e
                .properties
                .get("destroyed")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ammo = e.resources.get("ammo").copied().unwrap_or(0);
            let fuel = e.resources.get("fuel").copied().unwrap_or(0);
            let food = e.resources.get("food").copied().unwrap_or(0);
            let med = e.resources.get("medical_supplies").copied().unwrap_or(0);
            let bearing = e
                .properties
                .get("bearing")
                .and_then(Value::as_i64)
                .unwrap_or(if team == "red" { 90 } else { 270 });
            let radar = e
                .properties
                .get("radar")
                .and_then(Value::as_i64)
                .unwrap_or(if e.kind == "GameZone" { 0 } else { 5 });
            let _ = write!(
                out,
                "|{},{},{},{},{},{},{},{},{},{},{},{},{}",
                e.id,
                e.kind,
                team,
                x,
                y,
                shield,
                destroyed as u8,
                ammo,
                fuel,
                food,
                bearing,
                radar,
                med
            );
            // 2.1 kinds append max shield and declared capacities (0 = cannot carry); legacy lines are unchanged.
            if kinds::uses_declared_capacity(e) {
                let cap = |r: &str| kinds::capacity(e, r).unwrap_or(0);
                let _ = write!(
                    out,
                    ",{},{},{}",
                    kinds::max_shield(e),
                    cap("ammo"),
                    cap("fuel")
                );
            }
        }
    }
    let _ = writeln!(out);
    let _ = out.flush();
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let mut simmanager = false;
    let mut template_path = None;
    let mut definition_path = None;
    let mut save_definition_path = None;
    let mut reproduce_path = None;
    let mut mode: Option<ExecutionMode> = None;
    let mut compare_paths = Vec::new();
    let mut library_root = env::current_dir().map_err(|error| error.to_string())?;
    let mut run_store = FileRunStore(PathBuf::from("experiments/local"));
    let mut values = Parameters::new();
    let mut limits = ResourceLimits::default();
    let mut validate_only = false;
    let mut preview = false;
    let mut export_schedule = None;
    let mut import_schedule = None;
    let mut experiment = None;
    let mut scenario_override: Option<String> = None;
    let mut board_override: Option<BoardSize> = None;
    let mut lineup_override: Option<[usize; 3]> = None;
    let mut csv_out: Option<PathBuf> = None;
    let mut json_out: Option<PathBuf> = None;
    let mut broker_path: Option<PathBuf> = None;
    let mut broker_scope: Option<String> = None;
    let mut realtime = false;
    let mut interactive = false;
    let mut stream = false;
    let mut tick_ms_override: Option<u64> = None;
    let mut duration_override: Option<u64> = None;
    let mut seed_override: Option<u64> = None;
    let mut red_ai_name = String::from("mlp3");
    let mut blue_ai_name = String::from("mlp2");

    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--template"
            | "--definition"
            | "--save-definition"
            | "--reproduce"
            | "--library-root"
            | "--run-store"
            | "--batch"
            | "--compare-definition"
            | "--parameters"
            | "--workers"
            | "--max-runs"
            | "--max-total-ticks"
            | "--export-schedule"
            | "--schedule" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| format!("{flag} requires a value"))?;
                match flag {
                    "--template" => template_path = Some(PathBuf::from(value)),
                    "--definition" => definition_path = Some(PathBuf::from(value)),
                    "--save-definition" => save_definition_path = Some(PathBuf::from(value)),
                    "--reproduce" => reproduce_path = Some(PathBuf::from(value)),
                    "--library-root" => library_root = PathBuf::from(value),
                    "--run-store" => run_store = FileRunStore(PathBuf::from(value)),
                    "--batch" => mode = Some(decode(value.as_bytes())?),
                    "--compare-definition" => compare_paths.push(PathBuf::from(value)),
                    "--parameters" => values = decode(value.as_bytes())?,
                    "--workers" => {
                        limits.max_workers = value.parse().map_err(|_| "invalid worker count")?
                    }
                    "--max-runs" => {
                        limits.max_runs = value.parse().map_err(|_| "invalid max runs")?
                    }
                    "--max-total-ticks" => {
                        limits.max_total_ticks =
                            value.parse().map_err(|_| "invalid max total ticks")?
                    }
                    "--export-schedule" => export_schedule = Some(PathBuf::from(value)),
                    "--schedule" => import_schedule = Some(PathBuf::from(value)),
                    _ => unreachable!(),
                }
            }
            "--simmanager-21" => simmanager = true,
            "--validate-template" => validate_only = true,
            "--batch-preview" => preview = true,
            "--config" | "--experiment" => {
                i += 1;
                experiment = Some(args
                    .get(i)
                    .ok_or(
                        "--config/--experiment requires a .json path or an experiment name (a-o)",
                    )?
                    .clone());
            }
            "--scenario" => {
                i += 1;
                scenario_override = Some(
                    args.get(i)
                        .ok_or("--scenario requires hybrid, armor, armor-n or a file path")?
                        .clone(),
                );
            }
            "--board" => {
                i += 1;
                let (w, h) = args
                    .get(i)
                    .and_then(|v| v.split_once('x'))
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or("--board requires WIDTHxHEIGHT, for example 60x43")?;
                board_override = Some(BoardSize {
                    width: w,
                    height: h,
                });
            }
            "--lineup" => {
                i += 1;
                let n: Vec<usize> = args
                    .get(i)
                    .map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect())
                    .unwrap_or_default();
                if n.len() != 3 {
                    return Err(
                        "--lineup requires GROUND,TANKS,DRONES per side, for example 10,1,1".into(),
                    );
                }
                lineup_override = Some([n[0], n[1], n[2]]);
            }
            "--csv" => {
                i += 1;
                csv_out = Some(PathBuf::from(
                    args.get(i).ok_or("--csv requires a file path")?,
                ));
            }
            "--json" => {
                i += 1;
                json_out = Some(PathBuf::from(
                    args.get(i).ok_or("--json requires a file path")?,
                ));
            }
            "--broker" => {
                i += 1;
                broker_path = Some(PathBuf::from(
                    args.get(i).ok_or("--broker requires a file path")?,
                ));
            }
            "--broker-scope" => {
                i += 1;
                let scope = args
                    .get(i)
                    .ok_or("--broker-scope requires an exercise run id")?;
                digitalrust_simulation_fabric::validate_run_id(scope)?;
                broker_scope = Some(scope.clone());
            }
            "--tick-ms" => {
                i += 1;
                let v = args.get(i).ok_or("--tick-ms requires an integer")?;
                tick_ms_override = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("invalid --tick-ms value '{v}'"))?,
                );
            }
            "--duration-ticks" => {
                i += 1;
                let v = args.get(i).ok_or("--duration-ticks requires an integer")?;
                duration_override = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("invalid --duration-ticks value '{v}'"))?,
                );
            }
            "--seed" => {
                i += 1;
                let v = args.get(i).ok_or("--seed requires an integer")?;
                seed_override = Some(
                    v.parse::<u64>()
                        .map_err(|_| format!("invalid --seed value '{v}'"))?,
                );
            }
            "--red-ai" => {
                i += 1;
                red_ai_name = args
                    .get(i)
                    .ok_or("--red-ai requires a doctrine name")?
                    .clone();
            }
            "--blue-ai" => {
                i += 1;
                blue_ai_name = args
                    .get(i)
                    .ok_or("--blue-ai requires a doctrine name")?
                    .clone();
            }
            "--realtime" => realtime = true,
            "--interactive" => interactive = true,
            "--stream" => stream = true,
            other => return Err(format!("unknown argument '{other}'")),
        }
        i += 1;
    }

    let mut providers = Providers {
        red: red_ai_name,
        blue: blue_ai_name,
    };
    let selected_count = [
        experiment.as_ref().map(PathBuf::from).as_ref(),
        template_path.as_ref(),
        definition_path.as_ref(),
        reproduce_path.as_ref(),
    ]
    .into_iter()
    .flatten()
    .count();
    if selected_count > 1 {
        return Err("choose one of --config, --template, --definition or --reproduce".into());
    }
    if (simmanager || !values.is_empty()) && template_path.is_none() {
        return Err("parameter overrides require a template".into());
    }
    let mut prior = None;
    let mut run = if let Some(path) = &template_path {
        Some(prepare_profile(&library_root, path, &values, simmanager)?)
    } else if let Some(path) = &definition_path {
        Some(load_definition(path)?)
    } else if let Some(path) = &reproduce_path {
        let (run, archived) = run_store.replay(path)?;
        providers = archived.providers.clone();
        prior = Some(archived);
        Some(run)
    } else {
        None
    };
    if run.is_some() && (duration_override.is_some() || seed_override.is_some()) {
        return Err("provide seed and duration through the template parameters".into());
    }
    if let Some(path) = &import_schedule {
        let run = run
            .as_mut()
            .ok_or("a schedule requires a template or saved definition")?;
        if prior.is_some() {
            return Err("cannot replace the schedule of a reproduced run".into());
        }
        let schedule: Vec<HumanIntervention> = decode(&read(path)?)?;
        manager::validate_schedule(&run.definition, &schedule)?;
        run.definition.config.scheduled_interventions = schedule;
    }
    if let Some(path) = save_definition_path {
        let run = run
            .as_ref()
            .ok_or("saving requires an experiment template or definition")?;
        manager::coordinator(run, &providers, manager::Silent, false)?;
        save_definition(&path, run)?;
    }
    if validate_only {
        let run = run
            .as_ref()
            .ok_or("validation requires an experiment template or definition")?;
        manager::coordinator(run, &providers, manager::Silent, false)?;
        println!(
            "{}",
            serde_json::to_string(&run.definition).map_err(|error| error.to_string())?
        );
        return Ok(());
    }

    if let Some(mode) = mode {
        if prior.is_some()
            || interactive
            || broker_path.is_some()
            || broker_scope.is_some()
            || realtime
            || export_schedule.is_some()
        {
            return Err("batch execution uses its own local accelerated session".into());
        }
        let base = run
            .take()
            .ok_or("batch execution requires --template or --definition")?;
        let mut plans = if matches!(mode, ExecutionMode::Comparative) {
            vec![base]
        } else if definition_path.is_some() {
            match &mode {
                ExecutionMode::Single => vec![base],
                ExecutionMode::Repeated { seeds } => {
                    let distinct: std::collections::BTreeSet<_> = seeds.iter().collect();
                    if seeds.is_empty()
                        || seeds.len() > limits.max_runs
                        || distinct.len() != seeds.len()
                    {
                        return Err(
                            "repeat seeds must be distinct, non-empty and within the run limit"
                                .into(),
                        );
                    }
                    seeds
                        .iter()
                        .map(|seed| {
                            let mut next = base.clone();
                            next.definition.config.seed = *seed;
                            next
                        })
                        .collect()
                }
                ExecutionMode::Sweep { .. } => {
                    return Err("sweep from a template so all bindings can be resolved".into());
                }
                ExecutionMode::Comparative => unreachable!(),
            }
        } else {
            prepare_runs(
                &base.definition.template,
                base.artifacts,
                &values,
                &mode,
                limits,
            )?
        };
        if let Some(path) = &import_schedule {
            let schedule: Vec<HumanIntervention> = decode(&read(path)?)?;
            for plan in &mut plans {
                manager::validate_schedule(&plan.definition, &schedule)?;
                plan.definition
                    .config
                    .scheduled_interventions
                    .clone_from(&schedule);
            }
        }
        let comparative = matches!(mode, ExecutionMode::Comparative);
        if comparative {
            for path in &compare_paths {
                plans.push(load_definition(path)?);
            }
            if plans.len() < 2 {
                return Err("comparison requires two or more definitions".into());
            }
        }
        if preview {
            let ticks = validate_batch(&plans, comparative, limits)?;
            println!(
                "{}",
                serde_json::json!({ "runs": plans.len(), "ticks": ticks })
            );
            return Ok(());
        }
        let runtime = providers.runtime()?;
        run_store.preserve_runner(&runtime)?;
        let id = new_id();
        let progress_store = run_store.clone();
        let batch_providers = providers.clone();
        let batch = ExperimentBatch::start(
            id,
            plans,
            comparative,
            limits,
            move |plan, control| manager::run_accelerated(plan, &batch_providers, control),
            move |id, plan, progress, output| {
                let path =
                    progress_store.persist(id, plan, progress, output, &providers, &runtime)?;
                println!("ARCHIVE|{}", path.display());
                Ok(())
            },
        )?;
        let (actions, commands) = mpsc::channel();
        thread::spawn(move || {
            for command in io::stdin().lock().lines().map_while(Result::ok) {
                if actions.send(command).is_err() {
                    break;
                }
            }
        });
        loop {
            let mut terminal = true;
            for control in &batch.runs {
                let current = control.progress();
                terminal &= current.elapsed_ms.is_some();
                println!(
                    "RUN|{}",
                    serde_json::to_string(&current).map_err(|error| error.to_string())?
                );
            }
            if terminal {
                break;
            }
            if let Ok(command) = commands.recv_timeout(Duration::from_millis(150)) {
                let (action, target) = command.split_once(' ').unwrap_or((&command, "all"));
                for control in batch
                    .runs
                    .iter()
                    .filter(|control| target == "all" || control.progress().id == target)
                {
                    match action {
                        "pause" => control.pause(),
                        "resume" => control.resume(),
                        "cancel" => control.cancel(),
                        _ => {}
                    }
                }
            } else {
                // When stdin is closed the disconnected channel returns immediately.
                thread::sleep(Duration::from_millis(100));
            }
        }
        let status = batch.wait();
        return if status.iter().any(|run| run.state == ExecutionState::Failed) {
            Err("batch completed with failed runs".into())
        } else {
            Ok(())
        };
    }

    let (config, ext) = if let Some(run) = &run {
        if scenario_override.is_some() || board_override.is_some() || lineup_override.is_some() {
            return Err("managed runs require scenario settings in the template".into());
        }
        (run.definition.config.clone(), manager::settings(run)?)
    } else {
        let experiment = experiment.unwrap_or_else(|| "a".to_owned());
        let (mut config, mut ext) = load_experiment(&experiment)?;
        if scenario_override.is_some() {
            ext.scenario = scenario_override;
        }
        if board_override.is_some() {
            ext.board = board_override;
            if duration_override.is_none() {
                // Same rule as an experiment file's `board`: scale the file's own time limit.
                config.duration_ticks = serde_json::from_str::<
                    digitalrust_simulation_hybrid::ExperimentConfig,
                >(&experiment_json(&experiment)?)
                .map_err(|e| format!("invalid experiment config: {e}"))?
                .duration_ticks;
                apply_board_duration(&mut config, &ext)?;
            }
        }
        if let Some(n) = lineup_override {
            let side: std::collections::BTreeMap<String, usize> =
                ["GroundUnit", "ArmoredUnit", "AerialUnit"]
                    .iter()
                    .zip(n)
                    .map(|(k, n)| (k.to_string(), n))
                    .collect();
            ext.composition = [("red", side.clone()), ("blue", side)]
                .into_iter()
                .map(|(t, s)| (t.to_string(), s))
                .collect();
        }
        if let Some(d) = duration_override {
            config.duration_ticks = d.clamp(1, 1000);
        }
        if let Some(seed) = seed_override {
            config.seed = seed;
        }
        (config, ext)
    };
    if broker_scope.is_some() && broker_path.is_none() {
        return Err("--broker-scope requires --broker".into());
    }
    let output = if let Some(path) = broker_path {
        let scope = broker_scope.unwrap_or_else(|| config.id.clone());
        Output::Fabric(Box::new(Fabric::open(path, scope, false)?), stream)
    } else {
        Output::Silent
    };
    let observations = run.as_ref().map(|_| ResourceObservations::default());
    let output = RunPublisher::new(output, observations.clone());
    let started = Instant::now();
    let identity = run.as_ref().map(|_| providers.runtime()).transpose()?;
    if let Some(runtime) = &identity {
        run_store.preserve_runner(runtime)?;
    }
    let id = new_id();
    let mut progress = RunProgress {
        id: format!("{id}-1"),
        state: ExecutionState::Running,
        tick: 0,
        total_ticks: config.duration_ticks,
        error: None,
        elapsed_ms: None,
    };
    let result = (|| -> Result<_, String> {
        let red_strat_label = OperationalStrategy::from_seed(config.seed, 1).label();
        let blue_strat_label = OperationalStrategy::from_seed(config.seed, 2).label();
        let mut coord = if let Some(run) = &run {
            manager::coordinator(run, &providers, output, false)?
        } else {
            build_experiment_with(config, &ext, providers.behaviour()?, output)?
        };
        coord.start()?;

        if stream && let Some(first) = coord.recorder.rows().last() {
            emit_stream_tick(
                first.tick,
                first.sd_time,
                coord.current_info_delay(),
                &coord.lifecycle(),
                &first.sd_values,
                &first.abm_metrics,
                &coord.simulation.world,
                0,
                None,
                red_strat_label,
                blue_strat_label,
            );
        }

        let rx = if interactive {
            let (tx, rx) = mpsc::channel::<String>();
            thread::spawn(move || {
                for line in io::stdin().lock().lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        return;
                    }
                }
                let _ = tx.send("stop".into());
            });
            Some(rx)
        } else {
            None
        };

        let interval_ms = tick_ms_override.unwrap_or(coord.config.tick_ms);
        let tick_interval = Duration::from_millis(interval_ms);
        let mut next_deadline = Instant::now() + tick_interval;
        let mut live_seq = 0usize;
        let mut prev_int_count = 0usize;

        let mut operator_steps = 0u64;
        // A queued pause or stop: step now instead of waiting out a long realtime tick.
        let mut lifecycle_queued = false;
        let replay_limit = prior
            .as_ref()
            .and_then(|prior| prior.manifest.interventions.last())
            .map(|record| record.tick.saturating_add(coord.config.duration_ticks));
        while coord.simulation.world.tick < coord.config.duration_ticks {
            operator_steps += 1;
            if replay_limit.is_some_and(|limit| operator_steps > limit)
                || (replay_limit.is_none()
                    && !interactive
                    && operator_steps > coord.config.duration_ticks.saturating_mul(2))
            {
                return Err("simulation did not advance within its replay step budget".into());
            }
            if let Some(rx) = &rx {
                while let Ok(line) = rx.try_recv() {
                    if line.trim() == "status" {
                        let snap = coord.sd.snapshot(&coord.config.monitored_variables)?;
                        let _ = writeln!(
                            io::stdout().lock(),
                            "tick={} sd_time={:.1} info_delay={} stocks={}",
                            coord.simulation.world.tick,
                            coord.sd.current_time(),
                            coord.current_info_delay(),
                            serde_json::to_string(&snap).unwrap_or_default()
                        );
                    } else if let Some(interv) =
                        parse_director_command(&line, coord.next_director_tick(), live_seq)
                    {
                        live_seq += 1;
                        if run.as_ref().is_some_and(|run| {
                            !manager::permitted_live_intervention(&run.definition, &interv)
                        }) {
                            coord.enqueue_declined_intervention(
                                interv,
                                "intervention is outside the template's permitted inputs".into(),
                            );
                        } else if prior.is_none() {
                            lifecycle_queued |= matches!(
                                interv.command,
                                InterventionCommand::Pause | InterventionCommand::Stop
                            );
                            coord.enqueue_intervention(interv);
                        }
                    }
                }
            }
            if coord.lifecycle() == Lifecycle::Stopped {
                break;
            }
            if coord.lifecycle() == Lifecycle::Paused {
                // Still call step() to process any queued Resume/Stop commands while sleeping lightly.
                lifecycle_queued = false;
                coord.step()?;
                if stream && let Some(last) = coord.recorder.rows().last() {
                    emit_stream_tick(
                        last.tick,
                        last.sd_time,
                        coord.current_info_delay(),
                        &coord.lifecycle(),
                        &last.sd_values,
                        &last.abm_metrics,
                        &coord.simulation.world,
                        coord.recorder.interventions().len(),
                        None,
                        red_strat_label,
                        blue_strat_label,
                    );
                }
                thread::sleep(Duration::from_millis(80));
                next_deadline = Instant::now() + tick_interval;
                continue;
            }
            if realtime {
                let now = Instant::now();
                if now < next_deadline && !lifecycle_queued {
                    // Wait in slices so commands are read during a long tick (e.g. 60 s).
                    thread::sleep((next_deadline - now).min(Duration::from_millis(100)));
                    operator_steps -= 1; // waiting is not a step
                    continue;
                }
                next_deadline = Instant::now() + tick_interval;
            }
            lifecycle_queued = false;
            coord.step()?;

            if stream && let Some(last) = coord.recorder.rows().last() {
                let total_ints = coord.recorder.interventions().len();
                let last_int = if total_ints > prev_int_count {
                    prev_int_count = total_ints;
                    coord
                        .recorder
                        .interventions()
                        .last()
                        .and_then(|i| i.note.as_deref())
                } else {
                    None
                };
                emit_stream_tick(
                    last.tick,
                    last.sd_time,
                    coord.current_info_delay(),
                    &coord.lifecycle(),
                    &last.sd_values,
                    &last.abm_metrics,
                    &coord.simulation.world,
                    total_ints,
                    last_int,
                    red_strat_label,
                    blue_strat_label,
                );
            }
        }

        if coord.lifecycle() != Lifecycle::Stopped {
            coord.simulation.stop()?;
        }

        if let Some(path) = csv_out {
            fs::write(&path, coord.recorder.to_csv())
                .map_err(|e| format!("failed to write CSV {}: {e}", path.display()))?;
        }
        if let Some(path) = json_out {
            let json = coord.recorder.to_json_pretty(
                &coord.config.id,
                coord.config.seed,
                &coord.config.shortage_thresholds,
            )?;
            fs::write(&path, json)
                .map_err(|e| format!("failed to write JSON {}: {e}", path.display()))?;
        }

        let report = manager::report(&coord, observations.as_ref());
        if let Some(prior) = &prior
            && Some(sha256(&encode(&report)?)) != prior.manifest.report_sha256
        {
            return Err("reproduction observations diverged from the recorded result".into());
        }
        if let Some(path) = &export_schedule {
            let accepted: Vec<_> = report
                .interventions
                .iter()
                .filter(|record| record.accepted)
                .map(|record| HumanIntervention {
                    id: record.id.clone(),
                    tick: record.tick,
                    actor: record.actor.clone(),
                    command: record.command.clone(),
                    note: record.note.clone(),
                })
                .collect();
            manager::publish(path, &encode(&accepted)?)?;
        }
        let summary = coord.summary();
        if stream {
            let red_score = summary
                .final_abm_metrics
                .get("red_score")
                .copied()
                .unwrap_or(0.0);
            let blue_score = summary
                .final_abm_metrics
                .get("blue_score")
                .copied()
                .unwrap_or(0.0);
            let red_alive = summary
                .final_abm_metrics
                .get("red_alive_units")
                .copied()
                .unwrap_or(0.0);
            let blue_alive = summary
                .final_abm_metrics
                .get("blue_alive_units")
                .copied()
                .unwrap_or(0.0);
            let red_svc = summary
                .final_sd_values
                .get("red_service_availability")
                .copied()
                .unwrap_or(0.0)
                * 100.0;
            let blue_svc = summary
                .final_sd_values
                .get("blue_service_availability")
                .copied()
                .unwrap_or(0.0)
                * 100.0;
            // Experiments that name a scoring rule (2.1) use the shared result; legacy runs keep the old rule.
            let scored = ext.scoring.map(|rule| {
                let r = match_result(&coord.simulation.world, coord.config.duration_ticks, rule);
                match r.winner.as_str() {
                    "red" => "RED WINS",
                    "blue" => "BLUE WINS",
                    _ => "DRAW",
                }
            });
            let winner = if let Some(w) = scored {
                w
            } else if red_score > blue_score {
                "RED WINS"
            } else if blue_score > red_score {
                "BLUE WINS"
            } else if red_alive > blue_alive {
                "RED WINS (SURVIVORS)"
            } else if blue_alive > red_alive {
                "BLUE WINS (SURVIVORS)"
            } else {
                "DRAW"
            };
            let shortages: Vec<String> = summary
                .shortage_ticks
                .iter()
                .filter(|(_, c)| **c > 0)
                .map(|(k, c)| format!("{k}:{c}t"))
                .collect();
            let shortage_str = if shortages.is_empty() {
                "None".to_owned()
            } else {
                shortages.join(", ")
            };
            let recoveries: Vec<String> = summary
                .recovery_ticks
                .iter()
                .filter_map(|(k, r)| r.map(|t| format!("{k}:{t}t")))
                .collect();
            let recovery_str = if recoveries.is_empty() {
                "N/A".to_owned()
            } else {
                recoveries.join(", ")
            };
            let _ = writeln!(
                io::stdout().lock(),
                "RESULT|winner={winner}|red_score={red_score:.0}|blue_score={blue_score:.0}|red_alive={red_alive:.0}|blue_alive={blue_alive:.0}|ticks={}|red_svc={red_svc:.0}|blue_svc={blue_svc:.0}|violations={}|interventions={}|shortages={shortage_str}|recoveries={recovery_str}",
                summary.total_ticks,
                summary.conservation_violations,
                summary.total_interventions
            );
            let _ = writeln!(io::stdout().lock(), "DONE");
            let _ = io::stdout().lock().flush();
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?
            );
        }

        Ok(report)
    })();
    progress.elapsed_ms = Some(started.elapsed().as_millis().min(u64::MAX as u128) as u64);
    match &result {
        Ok(report) => {
            progress.tick = report.summary.total_ticks;
            progress.state = ExecutionState::Completed;
        }
        Err(error) => {
            progress.state = ExecutionState::Failed;
            progress.error = Some(error.clone());
        }
    }
    if let (Some(run), Some(runtime)) = (&run, &identity) {
        let path = run_store.persist(
            &id,
            run,
            &progress,
            result.clone().map(Some),
            &providers,
            runtime,
        )?;
        println!("ARCHIVE|{}", path.display());
    }
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broker_failure_disables_only_the_broker_output() {
        let dir = tempfile::tempdir().unwrap();
        let fabric = Fabric::open(dir.path().join("j.sqlite"), "scope-1".into(), false).unwrap();
        let mut output = Output::Fabric(Box::new(fabric), false);
        let mut event = Event {
            simulation_id: "sim".into(),
            entity_id: None,
            event_type: "simulation.tick".into(),
            simulation_time_ms: 0,
            sequence: 1,
            synthetic_exercise: true,
            payload: Value::Null,
        };
        output.publish(&event).unwrap();
        assert!(matches!(output, Output::Fabric(..)));
        // The adapter rejects this event; the run must continue without the broker.
        event.synthetic_exercise = false;
        event.sequence = 2;
        output.publish(&event).unwrap();
        assert!(matches!(output, Output::Silent));
        event.sequence = 3;
        output.publish(&event).unwrap();
    }
}
