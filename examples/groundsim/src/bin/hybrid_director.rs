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
use digitalrust_simulation_hybrid::{HumanIntervention, InterventionCommand, SystemDynamicsEngine};
use groundsim::{
    doctrine::parse_agent,
    experiment::{
        BoardSize, apply_board_duration, build_experiment_with, experiment_json, load_experiment,
        trained_team_behaviour, with_kind_agents,
    },
    hybrid::{HybridGroundBehaviour, OperationalStrategy},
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
    Fabric(Box<Fabric>),
    Silent,
}

impl Publisher for Output {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        match self {
            Self::Fabric(f) => f.publish(event),
            Self::Silent => Ok(()),
        }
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
    let mut experiment = String::from("a");
    let mut scenario_override: Option<String> = None;
    let mut board_override: Option<BoardSize> = None;
    let mut lineup_override: Option<[usize; 3]> = None;
    let mut csv_out: Option<PathBuf> = None;
    let mut json_out: Option<PathBuf> = None;
    let mut broker_path: Option<PathBuf> = None;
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
            "--config" | "--experiment" => {
                i += 1;
                experiment = args
                    .get(i)
                    .ok_or(
                        "--config/--experiment requires a .json path or an experiment name (a-o)",
                    )?
                    .clone();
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
    if let Some(s) = seed_override {
        config.seed = s;
    }

    let output = if let Some(path) = broker_path {
        Output::Fabric(Box::new(Fabric::open(path, config.id.clone(), false)?))
    } else {
        Output::Silent
    };

    // Same agent names as bench_hybrid and MCP: a doctrine, optionally with `+kinds`.
    let (red_ai, red_kinds) = parse_agent(&red_ai_name)?;
    let (blue_ai, blue_kinds) = parse_agent(&blue_ai_name)?;
    let behaviour = with_kind_agents(
        HybridGroundBehaviour::new(trained_team_behaviour(red_ai, blue_ai)?),
        red_kinds,
        blue_kinds,
    );
    let red_strat_label = OperationalStrategy::from_seed(config.seed, 1).label();
    let blue_strat_label = OperationalStrategy::from_seed(config.seed, 2).label();
    let mut coord = build_experiment_with(config, &ext, behaviour, output)?;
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
                    break;
                }
            }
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

    while coord.simulation.world.tick < coord.config.duration_ticks {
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
                    parse_director_command(&line, coord.simulation.world.tick + 1, live_seq)
                {
                    live_seq += 1;
                    coord.enqueue_intervention(interv);
                }
            }
        }
        if coord.lifecycle() == Lifecycle::Stopped {
            break;
        }
        if coord.lifecycle() == Lifecycle::Paused {
            // Still call step() to process any queued Resume/Stop commands while sleeping lightly.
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
            if now < next_deadline {
                thread::sleep(next_deadline - now);
            }
            next_deadline = Instant::now() + tick_interval;
        }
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

    Ok(())
}
