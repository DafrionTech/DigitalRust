use digitalrust_simulation::{
    Behaviour, Engine, Event, Lifecycle, Metamodel, Publisher, Rules, Scenario, Simulation,
};
use digitalrust_simulation_fabric::Fabric;
use digitalrust_simulation_krabmaga::Krabmaga;
use groundsim::{DafBehaviour, DafRules, GroundBehaviour, GroundRules};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

enum Output {
    Fabric(Box<Fabric>),
    Console { active: bool },
}
impl Publisher for Output {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        if !event.synthetic_exercise {
            return Err("GroundSim accepts synthetic events only".into());
        }
        match self {
            Self::Fabric(fabric) => match fabric.publish(event) {
                Ok(()) => Ok(()),
                Err(reason) => {
                    let _ = writeln!(
                        io::stderr().lock(),
                        "Fabric publication failed at sequence {}: {reason}; continuing in console-only mode, subsequent events will not reach Fabric",
                        event.sequence
                    );
                    *self = Self::Console { active: true };
                    self.publish(event)
                }
            },
            Self::Console { active } => {
                if *active {
                    let line = serde_json::to_string(event).map_err(|e| e.to_string())?;
                    if let Err(error) = writeln!(io::stdout().lock(), "{line}") {
                        *active = false;
                        let _ = writeln!(
                            io::stderr().lock(),
                            "console output disconnected: {error}; simulation continues"
                        );
                    }
                }
                Ok(())
            }
        }
    }
}

fn run<E: Engine, B: Behaviour, R: Rules, P: Publisher>(
    mut simulation: Simulation<E, B, R, P>,
    fast: bool,
) -> Result<(), String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            match line {
                Ok(line) => {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    simulation.start()?;
    let tick = Duration::from_millis(simulation.tick_ms());
    let mut next = Instant::now() + tick;
    while simulation.lifecycle != Lifecycle::Stopped {
        while let Ok(command) = receiver.try_recv() {
            match command.trim() {
                "pause" if simulation.lifecycle == Lifecycle::Running => simulation.pause()?,
                "resume" if simulation.lifecycle == Lifecycle::Paused => {
                    simulation.resume()?;
                    next = Instant::now() + tick;
                }
                "stop" => simulation.stop()?,
                _ => {}
            }
        }
        if simulation.lifecycle == Lifecycle::Stopped {
            break;
        }
        if simulation.lifecycle == Lifecycle::Running && (fast || Instant::now() >= next) {
            simulation.tick()?;
            next = Instant::now() + tick;
        } else {
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        println!(
            "groundsim [--daf] [--fast] [--console-only] [--model FILE] [--scenario FILE] [--journal FILE] [--run-id ID]\nCommands on stdin: pause, resume, stop"
        );
        return Ok(());
    }
    let option = |name: &str| -> Result<Option<String>, String> {
        match args.iter().position(|a| a == name) {
            Some(i) => args
                .get(i + 1)
                .cloned()
                .filter(|x| !x.starts_with("--"))
                .map(Some)
                .ok_or_else(|| format!("{name} needs a value")),
            None => Ok(None),
        }
    };
    for (i, arg) in args.iter().enumerate() {
        if arg.starts_with("--")
            && ![
                "--daf",
                "--fast",
                "--console-only",
                "--model",
                "--scenario",
                "--journal",
                "--run-id",
            ]
            .contains(&arg.as_str())
        {
            return Err(format!("unknown option {arg}").into());
        }
        if !arg.starts_with("--")
            && (i == 0
                || !["--model", "--scenario", "--journal", "--run-id"]
                    .contains(&args[i - 1].as_str()))
        {
            return Err(format!("unexpected argument {arg}").into());
        }
    }
    let daf = args.iter().any(|a| a == "--daf");
    let prefix = if daf { "daf" } else { "ground" };
    let model_path = option("--model")?.unwrap_or_else(|| {
        format!(
            "{}/data/{prefix}-metamodel.json",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let scenario_path = option("--scenario")?
        .unwrap_or_else(|| format!("{}/data/{prefix}-scenario.json", env!("CARGO_MANIFEST_DIR")));
    let model: Metamodel = serde_json::from_str(&fs::read_to_string(model_path)?)?;
    let scenario: Scenario = serde_json::from_str(&fs::read_to_string(scenario_path)?)?;
    model.validate(&scenario)?;
    let engine = Krabmaga::new(model.autonomous(&scenario));
    let publisher = if args.iter().any(|a| a == "--console-only") {
        if option("--journal")?.is_some() || option("--run-id")?.is_some() {
            return Err("--console-only cannot be combined with --journal or --run-id".into());
        }
        Output::Console { active: true }
    } else {
        let id = option("--run-id")?.unwrap_or_else(|| {
            format!(
                "{}-{}-{}",
                scenario.id,
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
                std::process::id()
            )
        });
        let journal = option("--journal")?.unwrap_or_else(|| format!("{id}.sqlite"));
        Output::Fabric(Box::new(Fabric::open(journal, id, true)?))
    };
    if daf {
        run(
            Simulation::new(&model, scenario, engine, DafBehaviour, DafRules, publisher)?,
            args.iter().any(|a| a == "--fast"),
        )?;
    } else {
        run(
            Simulation::new(
                &model,
                scenario,
                engine,
                GroundBehaviour,
                GroundRules,
                publisher,
            )?,
            args.iter().any(|a| a == "--fast"),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broker_failure_reports_loss_and_keeps_publishing_to_console() {
        let dir = tempfile::tempdir().unwrap();
        let mut output = Output::Fabric(Box::new(
            Fabric::open(dir.path().join("broker.sqlite"), "test".into(), false).unwrap(),
        ));
        let mut event = Event {
            simulation_id: "sim".into(),
            entity_id: None,
            event_type: "state".into(),
            simulation_time_ms: 0,
            sequence: 1,
            synthetic_exercise: true,
            payload: serde_json::json!({"value": 1}),
        };
        output.publish(&event).unwrap();
        event.synthetic_exercise = false;
        assert!(output.publish(&event).is_err());
        assert!(matches!(output, Output::Fabric(_)));
        event.synthetic_exercise = true;
        event.payload = serde_json::json!({"value": 2});
        output.publish(&event).unwrap();
        assert!(matches!(output, Output::Console { .. }));
        event.sequence = 2;
        output.publish(&event).unwrap();
    }

    #[test]
    fn simulation_advances_after_fabric_rejects_publication() {
        let dir = tempfile::tempdir().unwrap();
        let mut fabric =
            Fabric::open(dir.path().join("broker.sqlite"), "exercise".into(), false).unwrap();
        fabric
            .publish(&Event {
                simulation_id: "other".into(),
                entity_id: None,
                event_type: "other".into(),
                simulation_time_ms: 0,
                sequence: 1,
                synthetic_exercise: true,
                payload: serde_json::Value::Null,
            })
            .unwrap();
        let model: Metamodel =
            serde_json::from_str(include_str!("../data/daf-metamodel.json")).unwrap();
        let scenario: Scenario =
            serde_json::from_str(include_str!("../data/daf-scenario.json")).unwrap();
        let engine = Krabmaga::new(model.autonomous(&scenario));
        let mut sim = Simulation::new(
            &model,
            scenario,
            engine,
            DafBehaviour,
            DafRules,
            Output::Fabric(Box::new(fabric)),
        )
        .unwrap();
        sim.start().unwrap();
        sim.tick().unwrap();
        assert_eq!(sim.world.tick, 1);
        assert_eq!(sim.world.entities["actor"].properties["work"], 1);
    }
}
