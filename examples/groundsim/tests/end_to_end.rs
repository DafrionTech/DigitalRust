use digitalrust_simulation::{
    Behaviour, Engine, Event, Lifecycle, Metamodel, Publisher, Rules, Scenario, Simulation,
};
use digitalrust_simulation_krabmaga::Krabmaga;
use groundsim::{DafBehaviour, DafRules, GroundBehaviour, GroundRules};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<Event>>>);
impl Publisher for Capture {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        self.0.lock().unwrap().push(event.clone());
        Ok(())
    }
}
fn fixture(prefix: &str) -> (Metamodel, Scenario) {
    let dir = format!("{}/data/{prefix}", env!("CARGO_MANIFEST_DIR"));
    (
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}-metamodel.json")).unwrap())
            .unwrap(),
        serde_json::from_str(&std::fs::read_to_string(format!("{dir}-scenario.json")).unwrap())
            .unwrap(),
    )
}
fn execute<E: Engine, B: Behaviour, R: Rules>(mut sim: Simulation<E, B, R, Capture>) {
    sim.start().unwrap();
    while sim.lifecycle == Lifecycle::Running {
        sim.tick().unwrap();
    }
}
fn ground(seed: u64) -> Vec<Event> {
    let (model, mut scenario) = fixture("ground");
    scenario.seed = seed;
    scenario.duration_ticks = 30;
    assert_eq!(model.autonomous(&scenario).len(), 10);
    let output = Capture::default();
    let reader = output.clone();
    execute(
        Simulation::new(
            &model,
            scenario.clone(),
            Krabmaga::new(model.autonomous(&scenario)),
            GroundBehaviour,
            GroundRules,
            output,
        )
        .unwrap(),
    );
    reader.0.lock().unwrap().clone()
}
#[test]
fn ground_agents_move_interact_and_are_seed_reproducible() {
    let events = ground(42);
    assert_eq!(events, ground(42));
    assert_ne!(events, ground(43));
    assert!(
        events
            .iter()
            .any(|e| e.event_type == "agent.beliefs" && e.payload["zones"]["zone"]["x"] == 5)
    );
    assert!(
        events
            .iter()
            .any(|e| e.event_type == "action.proposed" && e.payload["capability"] == "move")
    );
    assert!(events.iter().any(|e| e.event_type == "action.completed"));
    assert!(events.iter().any(|e| e.event_type == "entity.position"));
    assert!(events.iter().any(|e| e.event_type == "interaction.play"));
    assert!(
        events
            .iter()
            .any(|e| e.event_type == "metric.updated" && e.payload["unit"] == "points")
    );
    assert!(
        events
            .iter()
            .any(|e| e.event_type == "goal.progress" && e.payload["status"] == "achieved")
    );
    assert!(events.iter().all(|e| e.synthetic_exercise));
    assert!(
        events
            .windows(2)
            .all(|w| w[1].sequence == w[0].sequence + 1)
    );
}
#[test]
fn second_domain_runs_without_ground_rules() {
    let (model, scenario) = fixture("daf");
    let output = Capture::default();
    let reader = output.clone();
    execute(
        Simulation::new(
            &model,
            scenario.clone(),
            Krabmaga::new(model.autonomous(&scenario)),
            DafBehaviour,
            DafRules,
            output,
        )
        .unwrap(),
    );
    let events = reader.0.lock().unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event_type == "goal.progress" && e.payload["status"] == "achieved")
    );
}
#[test]
fn lifecycle_blocks_paused_ticks_and_resume_advances() {
    let (model, scenario) = fixture("daf");
    let mut sim = Simulation::new(
        &model,
        scenario.clone(),
        Krabmaga::new(model.autonomous(&scenario)),
        DafBehaviour,
        DafRules,
        Capture::default(),
    )
    .unwrap();
    sim.start().unwrap();
    sim.pause().unwrap();
    assert!(sim.tick().is_err());
    assert_eq!(sim.world.tick, 0);
    sim.resume().unwrap();
    sim.tick().unwrap();
    assert_eq!(sim.world.tick, 1);
    sim.stop().unwrap();
    assert!(sim.tick().is_err());
}
#[test]
fn invalid_scenarios_are_rejected() {
    let (model, mut scenario) = fixture("ground");
    scenario.entities[0].kind = "missing".into();
    assert!(model.validate(&scenario).is_err());
    let (model, mut scenario) = fixture("ground");
    scenario.entities[0].id = scenario.entities[1].id.clone();
    assert!(model.validate(&scenario).is_err());
}

#[test]
fn external_bounds_reject_initial_values() {
    let (model, mut scenario) = fixture("ground");
    scenario
        .entities
        .iter_mut()
        .find(|e| e.kind == "GroundUnit")
        .unwrap()
        .properties
        .insert("x".into(), serde_json::json!(10));
    assert!(
        model
            .validate(&scenario)
            .unwrap_err()
            .contains("constraint violated")
    );
}

#[test]
fn rejected_rule_cannot_leave_a_partial_transition() {
    use digitalrust_simulation::{Action, Entity, Goal, Observation, World};
    struct BadBehaviour;
    impl Behaviour for BadBehaviour {
        fn propose(&self, agent: &Entity, _: &Observation, _: &[Goal], _: u64) -> Option<Action> {
            Some(Action {
                actor: agent.id.clone(),
                capability: "move".into(),
                payload: serde_json::Value::Null,
            })
        }
    }
    struct BadRule;
    impl Rules for BadRule {
        fn apply(
            &mut self,
            world: &mut World,
            action: Action,
        ) -> Result<Vec<(String, Option<String>, serde_json::Value)>, String> {
            assert_eq!(
                world.entities[&action.actor].intention.as_ref(),
                Some(&action)
            );
            world
                .entities
                .get_mut(&action.actor)
                .unwrap()
                .properties
                .insert("x".into(), serde_json::json!(50));
            Ok(vec![])
        }
        fn evaluate_goals(
            &mut self,
            _: &mut World,
        ) -> Vec<(String, Option<String>, serde_json::Value)> {
            vec![]
        }
    }
    let (model, scenario) = fixture("ground");
    let before = scenario
        .entities
        .iter()
        .find(|e| e.id == "red-0")
        .unwrap()
        .clone();
    let output = Capture::default();
    let reader = output.clone();
    let mut sim = Simulation::new(
        &model,
        scenario,
        Krabmaga::new(vec!["red-0".into()]),
        BadBehaviour,
        BadRule,
        output,
    )
    .unwrap();
    sim.start().unwrap();
    sim.tick().unwrap();
    assert_eq!(sim.world.entities["red-0"], before);
    assert!(
        reader
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.event_type == "action.rejected")
    );
}

#[test]
fn unit_continues_when_another_goal_is_active() {
    use digitalrust_simulation::{GoalStatus, Observation};
    let (model, mut scenario) = fixture("ground");
    let unit = scenario
        .entities
        .iter()
        .find(|e| e.id == "red-0")
        .unwrap()
        .clone();
    let mut finished = scenario
        .goals
        .iter()
        .find(|g| g.owner == unit.id)
        .unwrap()
        .clone();
    finished.id = "finished-goal".into();
    finished.status = GoalStatus::Achieved;
    scenario.goals.push(finished);
    model.validate(&scenario).unwrap();
    let observation = Observation {
        entities: scenario.entities,
        tick: 1,
        co_located: vec![],
    };
    let mut unit = unit;
    unit.beliefs = GroundBehaviour.observe(&unit, &observation);
    let proposal = GroundBehaviour.propose(&unit, &observation, &scenario.goals, scenario.seed);
    assert_eq!(proposal.unwrap().capability, "move");
}

#[test]
fn extreme_move_proposals_are_rejected_without_overflow() {
    use digitalrust_simulation::{Action, World};
    let (_, scenario) = fixture("ground");
    let mut world = World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 0,
    };
    let action = Action {
        actor: "red-0".into(),
        capability: "move".into(),
        payload: serde_json::json!({"dx": i64::MIN, "dy": 0}),
    };
    assert!(GroundRules.apply(&mut world, action).is_err());
}

#[test]
fn invalid_goal_evaluation_restores_the_world() {
    use digitalrust_simulation::{Action, Entity, Goal, Observation, World};
    struct NoAction;
    impl Behaviour for NoAction {
        fn propose(&self, _: &Entity, _: &Observation, _: &[Goal], _: u64) -> Option<Action> {
            None
        }
    }
    struct InvalidEvaluation;
    impl Rules for InvalidEvaluation {
        fn apply(
            &mut self,
            _: &mut World,
            _: Action,
        ) -> Result<Vec<(String, Option<String>, serde_json::Value)>, String> {
            unreachable!()
        }
        fn evaluate_goals(
            &mut self,
            world: &mut World,
        ) -> Vec<(String, Option<String>, serde_json::Value)> {
            world
                .entities
                .get_mut("red-0")
                .unwrap()
                .properties
                .insert("x".into(), serde_json::json!(50));
            vec![]
        }
    }
    let (model, scenario) = fixture("ground");
    let mut sim = Simulation::new(
        &model,
        scenario.clone(),
        Krabmaga::new(model.autonomous(&scenario)),
        NoAction,
        InvalidEvaluation,
        Capture::default(),
    )
    .unwrap();
    sim.start().unwrap();
    assert!(sim.tick().unwrap_err().contains("goal evaluation violated"));
    assert_eq!(sim.world.entities["red-0"].properties["x"], 1);
}

#[test]
fn console_only_runs_without_creating_a_journal() {
    use std::{
        fs,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };
    let dir = std::env::temp_dir().join(format!(
        "digitalrust-console-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_groundsim"))
        .args(["--daf", "--fast", "--console-only"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        lines
            .iter()
            .any(|e| e["event_type"] == "simulation.stopped")
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir(&dir).unwrap();
}

#[test]
fn unit_pursues_the_highest_priority_unblocked_goal_target() {
    use digitalrust_simulation::Observation;
    let (_, mut scenario) = fixture("ground");
    scenario
        .entities
        .iter_mut()
        .find(|e| e.id == "zone")
        .unwrap()
        .properties
        .insert("y".into(), serde_json::json!(2));
    let mut second_zone = scenario
        .entities
        .iter()
        .find(|e| e.id == "zone")
        .unwrap()
        .clone();
    second_zone.id = "second-zone".into();
    second_zone
        .properties
        .insert("x".into(), serde_json::json!(0));
    second_zone
        .properties
        .insert("y".into(), serde_json::json!(2));
    scenario.entities.push(second_zone);
    let mut high = scenario
        .goals
        .iter()
        .find(|g| g.owner == "red-0")
        .unwrap()
        .clone();
    high.id = "high".into();
    high.priority = 10;
    high.target = serde_json::json!({"zone":"second-zone"});
    scenario.goals.push(high);
    let observation = Observation {
        entities: scenario.entities.clone(),
        tick: 1,
        co_located: vec![],
    };
    let mut unit = scenario
        .entities
        .iter()
        .find(|e| e.id == "red-0")
        .unwrap()
        .clone();
    unit.beliefs = GroundBehaviour.observe(&unit, &observation);
    let action = GroundBehaviour
        .propose(&unit, &observation, &scenario.goals, scenario.seed)
        .unwrap();
    assert_eq!(action.payload["dx"], -1);
    scenario
        .goals
        .iter_mut()
        .find(|g| g.id == "high")
        .unwrap()
        .dependencies
        .push("red-1-goal".into());
    let action = GroundBehaviour
        .propose(&unit, &observation, &scenario.goals, scenario.seed)
        .unwrap();
    assert_eq!(action.payload["dx"], 1);
}

#[test]
fn group_goal_waits_for_its_subordinate_goals() {
    use digitalrust_simulation::{GoalStatus, World};
    let (_, scenario) = fixture("ground");
    let mut world = World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 1,
    };
    world
        .entities
        .get_mut("red")
        .unwrap()
        .properties
        .insert("score".into(), serde_json::json!(10));
    GroundRules.evaluate_goals(&mut world);
    assert_eq!(
        world
            .goals
            .iter()
            .find(|g| g.id == "red-goal")
            .unwrap()
            .status,
        GoalStatus::Active
    );
    for goal in &mut world.goals {
        if goal.owner.starts_with("red-") {
            goal.status = GoalStatus::Achieved;
        }
    }
    GroundRules.evaluate_goals(&mut world);
    assert_eq!(
        world
            .goals
            .iter()
            .find(|g| g.id == "red-goal")
            .unwrap()
            .status,
        GoalStatus::Achieved
    );
}

#[test]
fn successful_intention_is_cleared_after_the_rule_outcome() {
    let (model, scenario) = fixture("ground");
    let mut sim = Simulation::new(
        &model,
        scenario.clone(),
        Krabmaga::new(model.autonomous(&scenario)),
        GroundBehaviour,
        GroundRules,
        Capture::default(),
    )
    .unwrap();
    sim.start().unwrap();
    sim.tick().unwrap();
    let agent = &sim.world.entities["red-0"];
    assert!(agent.intention.is_none());
    assert_eq!(agent.beliefs["zones"]["zone"]["x"], 5);
    assert_ne!(
        (
            agent.properties["x"].as_i64().unwrap(),
            agent.properties["y"].as_i64().unwrap()
        ),
        (1, 2)
    );
}
