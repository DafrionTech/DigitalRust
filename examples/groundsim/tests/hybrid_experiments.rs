//! Automated verification tests for GroundSim 2.0 hybrid SD/ABM simulation (ADR-029):
//! - Independent feedback loop validation (R1, B1, B2)
//! - Shared replenishment budget scaling
//! - Resource conservation and non-negativity
//! - Determinism and replayability
//! - All six experimental scenarios (A-F)
//! - Fabric synthetic event isolation
//! - Compatibility with existing neural/doctrine AI decision providers

use digitalrust_simulation::{Event, Publisher};
use digitalrust_simulation_fabric::{Fabric, Observer};
use digitalrust_simulation_hybrid::{ExperimentConfig, SimlinAdapter, SystemDynamicsEngine};
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::{
        build_groundsim_hybrid, load_groundsim_bindings, load_groundsim_xmile,
        run_groundsim_experiment,
    },
    mlp::MlpPolicy,
};
use std::{cell::RefCell, collections::BTreeMap};

struct Sink(Vec<Event>);
impl Publisher for Sink {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        self.0.push(event.clone());
        Ok(())
    }
}

fn load_exp(raw: &str) -> ExperimentConfig {
    serde_json::from_str(raw).expect("valid experiment JSON")
}

#[test]
fn groundsim_accounts_for_sd_stock_held_inventory_replenishment_and_consumption() {
    struct AccountingPublisher<'a>(&'a RefCell<Vec<Event>>);
    impl Publisher for AccountingPublisher<'_> {
        fn publish(&mut self, event: &Event) -> Result<(), String> {
            if matches!(
                event.event_type.as_str(),
                "hybrid.resource_consumed" | "hybrid.medical_completed" | "hybrid.depot_loaded"
            ) {
                self.0.borrow_mut().push(event.clone());
            }
            Ok(())
        }
    }

    let mut config = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_a_baseline.json"
    ));
    let organizations = ["red", "blue"];
    let resources = [
        ("ammo", "ammo", "ammo", 120.0),
        ("fuel", "fuel", "fuel", 250.0),
        ("food", "food", "food", 120.0),
        ("medical_supplies", "medical", "medical_supplies", 80.0),
    ];
    for team in organizations {
        for (stock, _, _, capacity) in resources {
            config
                .initial_inputs
                .insert(format!("{team}_max_{stock}"), capacity);
        }
    }
    let events = RefCell::new(Vec::new());
    let mut coordinator = build_groundsim_hybrid(
        config,
        TeamBehaviour::new(Doctrine::Utility, Doctrine::Utility),
        AccountingPublisher(&events),
    )
    .unwrap();
    // Match the existing load-at-depot fixture and force an opening withdrawal.
    let truck = coordinator
        .simulation
        .world
        .entities
        .get_mut("red-log-1")
        .unwrap();
    truck.properties.insert("x".into(), 2.into());
    truck.properties.insert("y".into(), 12.into());
    truck.resources.insert("ammo".into(), 0);
    truck.resources.insert("fuel".into(), 0);
    truck.resources.insert("food".into(), 0);
    coordinator.start().unwrap();

    let balance = |world: &digitalrust_simulation::World,
                   sd: &SimlinAdapter,
                   team: &str,
                   stock: &str,
                   resource: &str| {
        let held: i64 = world
            .entities
            .values()
            .filter(|entity| entity.properties.get("team").and_then(|v| v.as_str()) == Some(team))
            .filter_map(|entity| entity.resources.get(resource))
            .sum();
        sd.read(&format!("{team}_{stock}")).unwrap() + held as f64
    };

    let mut opening = BTreeMap::new();
    for team in organizations {
        for (stock, _, inventory, _) in resources {
            opening.insert(
                (team, inventory),
                balance(
                    &coordinator.simulation.world,
                    &coordinator.sd,
                    team,
                    stock,
                    inventory,
                ),
            );
        }
    }
    let mut spent = BTreeMap::<(String, String), f64>::new();
    let mut imported = BTreeMap::<(&str, &str), f64>::new();
    let mut withdrawals = 0;
    for tick in 1..=coordinator.config.duration_ticks {
        for team in organizations {
            for (stock, rate, inventory, capacity) in resources {
                // A has constant requested inflows and no budget or supply disruption.
                // The stock capacity bounds actual imports at the opening boundary.
                let stock = coordinator.sd.read(&format!("{team}_{stock}")).unwrap();
                let rate =
                    coordinator.config.initial_inputs[&format!("{team}_{rate}_replenish_rate")];
                *imported.entry((team, inventory)).or_default() +=
                    rate.min((capacity - stock).max(0.0));
            }
        }
        coordinator.step().unwrap();
        for event in events.borrow_mut().drain(..) {
            let team = event.payload["team"].as_str().unwrap();
            let (resource, amount) = match event.event_type.as_str() {
                "hybrid.medical_completed" => (
                    "medical_supplies",
                    event.payload["medical_used"].as_f64().unwrap(),
                ),
                "hybrid.resource_consumed" => (
                    event.payload["resource"].as_str().unwrap(),
                    event.payload["amount"].as_f64().unwrap(),
                ),
                "hybrid.depot_loaded" => {
                    withdrawals += 1;
                    continue;
                }
                _ => unreachable!(),
            };
            *spent
                .entry((team.to_owned(), resource.to_owned()))
                .or_default() += amount;
        }
        for team in organizations {
            for (stock, _, inventory, _) in resources {
                let consumed = spent
                    .get(&(team.to_owned(), inventory.to_owned()))
                    .copied()
                    .unwrap_or_default();
                let held_and_stock = balance(
                    &coordinator.simulation.world,
                    &coordinator.sd,
                    team,
                    stock,
                    inventory,
                );
                assert!(
                    (opening[&(team, inventory)] + imported[&(team, inventory)]
                        - held_and_stock
                        - consumed)
                        .abs()
                        <= 1e-6,
                    "{team} {inventory} at tick {tick}: opening {}, imported {}, closing {held_and_stock}, spent {consumed}",
                    opening[&(team, inventory)],
                    imported[&(team, inventory)]
                );
            }
        }
    }
    assert!(
        withdrawals > 0,
        "fixture should exercise SD-to-ABM transfers"
    );
    assert!(spent.values().any(|amount| *amount > 0.0));
}

#[test]
fn xmile_model_compiles_and_validates_all_external_bindings() {
    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).expect("compile GroundSim XMILE");
    let bindings = load_groundsim_bindings().expect("parse bindings");
    bindings
        .validate(&sd.variable_names())
        .expect("all binding variables exist in XMILE");
}

#[test]
fn feedback_loop_r1_demonstrates_both_healthy_and_degraded_service_availability() {
    // Healthy regime: high initial resources and high participant wellbeing -> high service availability.
    let mut healthy = SimlinAdapter::from_xmile(load_groundsim_xmile()).unwrap();
    healthy
        .apply_initial_inputs(&BTreeMap::from([
            ("red_init_ammo".into(), 110.0),
            ("red_init_fuel".into(), 230.0),
            ("red_init_food".into(), 110.0),
            ("red_init_medical_supplies".into(), 75.0),
            ("red_abm_wellbeing".into(), 1.0),
        ]))
        .unwrap();
    healthy.advance_to(1.0).unwrap();
    let healthy_svc = healthy.read("red_service_availability").unwrap();

    // Deteriorating regime: depleted stocks and low wellbeing -> collapsed service availability.
    let mut degraded = SimlinAdapter::from_xmile(load_groundsim_xmile()).unwrap();
    degraded
        .apply_initial_inputs(&BTreeMap::from([
            ("red_init_ammo".into(), 2.0),
            ("red_init_fuel".into(), 2.0),
            ("red_init_food".into(), 2.0),
            ("red_init_medical_supplies".into(), 2.0),
            ("red_ammo_replenish_rate".into(), 0.0),
            ("red_fuel_replenish_rate".into(), 0.0),
            ("red_food_replenish_rate".into(), 0.0),
            ("red_medical_replenish_rate".into(), 0.0),
            ("red_abm_wellbeing".into(), 0.1),
        ]))
        .unwrap();
    degraded.advance_to(1.0).unwrap();
    let degraded_svc = degraded.read("red_service_availability").unwrap();

    assert!(
        healthy_svc > 0.85,
        "healthy regime should sustain high service availability, got {healthy_svc}"
    );
    assert!(
        degraded_svc < 0.25,
        "depleted regime should severely degrade service availability, got {degraded_svc}"
    );
}

#[test]
fn feedback_loop_b1_accumulates_backlog_under_service_delay_and_drains_when_served() {
    let mut fast = SimlinAdapter::from_xmile(load_groundsim_xmile()).unwrap();
    fast.apply_initial_inputs(&BTreeMap::from([("red_supply_service_delay".into(), 1.0)]))
        .unwrap();
    let mut slow = SimlinAdapter::from_xmile(load_groundsim_xmile()).unwrap();
    slow.apply_initial_inputs(&BTreeMap::from([("red_supply_service_delay".into(), 6.0)]))
        .unwrap();

    for t in 1..=6 {
        fast.write_input("red_abm_new_supply_requests", 2.0)
            .unwrap();
        fast.write_input("red_abm_completed_supply_services", 2.0)
            .unwrap();
        fast.advance_to(t as f64).unwrap();

        slow.write_input("red_abm_new_supply_requests", 2.0)
            .unwrap();
        slow.write_input("red_abm_completed_supply_services", 2.0)
            .unwrap();
        slow.advance_to(t as f64).unwrap();
    }

    let fast_backlog = fast.read("red_pending_supply_requests").unwrap();
    let slow_backlog = slow.read("red_pending_supply_requests").unwrap();
    assert!(
        slow_backlog > fast_backlog + 2.0,
        "delayed service ({slow_backlog}) must accumulate larger backlog than fast service ({fast_backlog})"
    );
}

#[test]
fn feedback_loop_b2_shared_budget_scales_replenishment_and_tracks_cumulative_consumption() {
    let mut sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).unwrap();
    sd.apply_initial_inputs(&BTreeMap::from([
        ("red_init_ammo".into(), 20.0),
        ("red_ammo_replenish_rate".into(), 4.0),
        ("red_fuel_replenish_rate".into(), 4.0),
        ("red_food_replenish_rate".into(), 4.0),
        ("red_medical_replenish_rate".into(), 4.0),
        ("red_shared_budget_enabled".into(), 1.0),
        ("red_shared_replenishment_budget".into(), 8.0), // 50% scale
    ]))
    .unwrap();
    sd.write_input("red_abm_ammo_withdrawal", 5.0).unwrap();
    sd.advance_to(1.0).unwrap();

    // 20 + (4 * 0.5) - 5 = 17, cumulative consumed = 5.
    assert!((sd.read("red_ammo").unwrap() - 17.0).abs() < 1e-6);
    assert!((sd.read("red_cumulative_ammo_consumed").unwrap() - 5.0).abs() < 1e-6);
    assert!((sd.read("red_budget_scale").unwrap() - 0.5).abs() < 1e-6);
}

#[test]
fn all_six_experiments_run_deterministically_and_satisfy_systemic_invariants() {
    let exp_a = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_a_baseline.json"
    ));
    let exp_b = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_b_scarcity.json"
    ));
    let exp_c = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_c_disruption.json"
    ));
    let exp_d = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_d_delayed_services.json"
    ));
    let exp_e = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_e_human_intervention.json"
    ));
    let exp_f = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_f_incomplete_info.json"
    ));

    let run = |cfg: ExperimentConfig| {
        run_groundsim_experiment(
            cfg,
            TeamBehaviour::new(Doctrine::BehaviourTree, Doctrine::Utility),
            Sink(Vec::new()),
        )
        .expect("experiment runs cleanly")
    };

    let (sum_a, _rep_a, csv_a) = run(exp_a.clone());
    let (sum_a2, _rep_a2, csv_a2) = run(exp_a);
    assert_eq!(sum_a, sum_a2, "Experiment A must be deterministic");
    assert_eq!(csv_a, csv_a2);
    assert_eq!(sum_a.conservation_violations, 0);

    let (sum_b, _rep_b, _csv_b) = run(exp_b);
    assert_eq!(sum_b.conservation_violations, 0);
    assert!(
        sum_b.final_sd_values["red_food"] < sum_a.final_sd_values["red_food"],
        "Experiment B scarcity should result in lower final food stock than Baseline"
    );

    let (sum_c, rep_c, _csv_c) = run(exp_c);
    assert_eq!(sum_c.conservation_violations, 0);
    let min_svc_c = rep_c
        .series
        .iter()
        .filter_map(|r| r.sd_values.get("red_service_availability").copied())
        .fold(f64::INFINITY, f64::min);
    assert!(
        min_svc_c < 0.05,
        "Experiment C disruption must drive service availability near zero during outage"
    );
    assert!(
        sum_c.final_sd_values["red_service_availability"] > 0.4,
        "Experiment C service availability must recover after disruption ends"
    );

    let (sum_d, _rep_d, _csv_d) = run(exp_d);
    assert_eq!(sum_d.conservation_violations, 0);

    let (sum_e, rep_e, _csv_e) = run(exp_e.clone());
    let (sum_e2, _rep_e2, _csv_e2) = run(exp_e);
    assert_eq!(
        sum_e, sum_e2,
        "Experiment E with scripted interventions must be reproducible"
    );
    assert_eq!(sum_e.total_interventions, 3);
    assert_eq!(rep_e.interventions.len(), 3);
    assert!(
        sum_e.final_sd_values["red_food"] > sum_b.final_sd_values["red_food"],
        "Director intervention in Experiment E should improve food stock over unassisted scarcity B"
    );

    let (sum_f, _rep_f, _csv_f) = run(exp_f);
    assert_eq!(sum_f.conservation_violations, 0);
}

#[test]
fn experiment_f_information_delay_lags_behind_authoritative_sd_state() {
    let exp_f = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_f_incomplete_info.json"
    ));
    let mut coord = build_groundsim_hybrid(
        exp_f,
        TeamBehaviour::new(Doctrine::BehaviourTree, Doctrine::Utility),
        Sink(Vec::new()),
    )
    .unwrap();
    coord.start().unwrap();
    let mut live_fuel_history = Vec::new();
    let mut observed_lag = false;
    for tick in 1..=20 {
        coord.step().unwrap();
        let env = coord
            .simulation
            .world
            .entities
            .values()
            .find(|e| e.kind == "Environment")
            .unwrap();
        let live_fuel = env
            .beliefs
            .get("red_fuel")
            .and_then(|v| v.as_f64())
            .unwrap();
        let delayed_fuel = env
            .beliefs
            .get("delayed_red_fuel")
            .and_then(|v| v.as_f64())
            .unwrap();
        // Support units must observe the delayed SD value, not the instantaneous value.
        let log_fuel = coord.simulation.world.entities["red-log-1"]
            .beliefs
            .get("red_fuel")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!(
            (log_fuel - delayed_fuel).abs() < 1e-6,
            "tick {tick}: LogisticsUnit must observe delayed_red_fuel ({delayed_fuel}), got {log_fuel}"
        );
        live_fuel_history.push(live_fuel);
        if live_fuel_history.len() > 6 {
            let expected_delayed = live_fuel_history[live_fuel_history.len() - 7];
            assert!(
                (delayed_fuel - expected_delayed).abs() < 1e-6,
                "tick {tick}: delayed_red_fuel ({delayed_fuel}) should match live value 6 ticks earlier ({expected_delayed})"
            );
            if (live_fuel - delayed_fuel).abs() > 1e-6 {
                observed_lag = true;
            }
        }
    }
    assert!(
        observed_lag,
        "expected delayed SD state to differ from live SD state"
    );
    assert_eq!(coord.current_info_delay(), 6);
}

#[test]
fn hybrid_publishes_synthetic_events_to_isolated_fabric_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hybrid-broker.sqlite");
    let fabric = Fabric::open(&path, "hybrid-exp-e".into(), false).unwrap();
    let mut observer = Observer::open(&path, "hybrid-exp-e", "director-viewer").unwrap();

    let mut cfg = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_e_human_intervention.json"
    ));
    cfg.duration_ticks = 16;

    let (summary, _report, _csv) = run_groundsim_experiment(
        cfg,
        TeamBehaviour::new(Doctrine::BehaviourTree, Doctrine::Utility),
        fabric,
    )
    .unwrap();
    assert_eq!(summary.total_interventions, 3);

    let mut all_events = Vec::new();
    loop {
        let batch = observer.fetch().unwrap();
        if batch.is_empty() {
            break;
        }
        all_events.extend(batch);
    }
    assert!(all_events.iter().all(|e| e.synthetic_exercise));
    assert!(
        all_events
            .iter()
            .any(|e| e.event_type == "hybrid.sd_snapshot")
    );
    assert!(
        all_events
            .iter()
            .any(|e| e.event_type == "hybrid.intervention")
    );
}

#[test]
fn existing_neural_mlp_policy_runs_unmodified_under_hybrid_coordinator() {
    let mlp: MlpPolicy =
        serde_json::from_str(include_str!("../data/mlp-policy.json")).expect("load MLP v1");
    let mut cfg = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_a_baseline.json"
    ));
    cfg.duration_ticks = 12;

    let behaviour = TeamBehaviour::new(Doctrine::Mlp, Doctrine::Utility)
        .with_mlp_policy(std::sync::Arc::new(mlp));
    let (summary, _report, _csv) =
        run_groundsim_experiment(cfg, behaviour, Sink(Vec::new())).unwrap();
    assert_eq!(summary.conservation_violations, 0);
    assert_eq!(summary.total_ticks, 12);
}

#[test]
fn support_units_can_be_targeted_and_destroyed_by_hostile_ground_units() {
    use digitalrust_simulation::{Action, Rules};
    use groundsim::hybrid::{HybridGroundRules, load_groundsim_hybrid_scenario};
    use serde_json::json;

    let scenario = load_groundsim_hybrid_scenario().unwrap();
    let mut world = digitalrust_simulation::World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 1,
    };

    // Place red-1 adjacent to blue-log-1 with 100% effectiveness and lethal damage.
    let (bx, by) = {
        let bl = &world.entities["blue-log-1"];
        (
            bl.properties["x"].as_i64().unwrap(),
            bl.properties["y"].as_i64().unwrap(),
        )
    };
    {
        let r1 = world.entities.get_mut("red-1").unwrap();
        r1.properties.insert("x".into(), json!(bx - 1));
        r1.properties.insert("y".into(), json!(by));
        r1.properties.insert("effectiveness".into(), json!(100));
        r1.properties.insert("damage".into(), json!(10));
    }

    let mut rules = HybridGroundRules::new();
    let events = rules
        .apply(
            &mut world,
            Action {
                actor: "red-1".into(),
                capability: "shoot".into(),
                payload: json!({ "target": "blue-log-1" }),
            },
            42,
        )
        .expect("GroundUnit must be able to shoot hostile LogisticsUnit");

    assert!(events.iter().any(|(k, _, _)| k == "entity.destroyed"));
    assert_eq!(
        world.entities["blue-log-1"].properties["destroyed"],
        json!(true)
    );
    assert_eq!(
        world.entities["blue-log-1"].properties["operational_status"],
        json!("NOP")
    );
}

#[test]
fn no_two_alive_units_ever_occupy_the_same_cell() {
    use std::collections::BTreeSet;
    let mut cfg = load_exp(include_str!(
        "../data/hybrid/experiments/experiment_a_baseline.json"
    ));
    cfg.duration_ticks = 30;
    let mut coord = build_groundsim_hybrid(
        cfg,
        TeamBehaviour::new(Doctrine::BehaviourTree, Doctrine::Utility),
        Sink(Vec::new()),
    )
    .unwrap();
    coord.start().unwrap();
    for tick in 1..=30 {
        coord.step().unwrap();
        let mut occupied = BTreeSet::new();
        for e in coord.simulation.world.entities.values() {
            if matches!(
                e.kind.as_str(),
                "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
            ) && e.properties.get("destroyed").and_then(|v| v.as_bool()) != Some(true)
            {
                let x = e.properties["x"].as_i64().unwrap();
                let y = e.properties["y"].as_i64().unwrap();
                assert!(
                    occupied.insert((x, y)),
                    "collision at tick {tick}: multiple alive units occupy ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn bearing_and_rear_attack_bonus_deal_extra_damage_from_behind() {
    use digitalrust_simulation::{Action, Rules};
    use groundsim::hybrid::{
        AttackAspect, HybridGroundRules, compute_attack_aspect, load_groundsim_hybrid_scenario,
    };
    use serde_json::json;

    // Target facing East (90°): attacker to the West (x-2) is Rear; North (y-2) is Flank; East (x+2) is Front.
    assert_eq!(compute_attack_aspect(8, 10, 10, 10, 90), AttackAspect::Rear);
    assert_eq!(
        compute_attack_aspect(10, 8, 10, 10, 90),
        AttackAspect::Flank
    );
    assert_eq!(
        compute_attack_aspect(12, 10, 10, 10, 90),
        AttackAspect::Front
    );

    let scenario = load_groundsim_hybrid_scenario().unwrap();
    let mut world = digitalrust_simulation::World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 1,
    };

    // Place red-1 directly behind blue-1 (which faces West 270°, so East x+2 is its rear).
    {
        let b1 = world.entities.get_mut("blue-1").unwrap();
        b1.properties.insert("x".into(), json!(20));
        b1.properties.insert("y".into(), json!(10));
        b1.properties.insert("shield".into(), json!(6));
        b1.properties.insert("bearing".into(), json!(270));
    }
    {
        let r1 = world.entities.get_mut("red-1").unwrap();
        r1.properties.insert("x".into(), json!(22));
        r1.properties.insert("y".into(), json!(10));
        r1.properties.insert("effectiveness".into(), json!(100));
        r1.properties.insert("damage".into(), json!(2));
    }

    let mut rules = HybridGroundRules::new();
    let events = rules
        .apply(
            &mut world,
            Action {
                actor: "red-1".into(),
                capability: "shoot".into(),
                payload: json!({ "target": "blue-1" }),
            },
            42,
        )
        .expect("rear attack succeeds");

    // Base damage 2 + rear bonus 2 = 4 total damage -> shield drops from 6 to 2!
    assert_eq!(world.entities["blue-1"].properties["shield"], json!(2));
    assert!(events.iter().any(|(k, _, p)| {
        k == "hybrid.tactical_bonus" && p["aspect"] == "rear" && p["bonus_damage"] == 2
    }));
}

#[test]
fn logistics_must_load_at_supply_depot_and_conserves_abm_cargo() {
    use digitalrust_simulation::{Action, Rules};
    use groundsim::hybrid::{HybridGroundRules, load_groundsim_hybrid_scenario};
    use serde_json::json;

    let scenario = load_groundsim_hybrid_scenario().unwrap();
    let mut world = digitalrust_simulation::World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 1,
    };

    // Expose Simlin stocks on Environment so round_ledger has available stock.
    {
        let env = world.entities.get_mut("env").unwrap();
        env.beliefs.insert("red_ammo".into(), json!(40.0));
        env.beliefs.insert("red_fuel".into(), json!(50.0));
        env.beliefs.insert("red_food".into(), json!(45.0));
    }

    let mut rules = HybridGroundRules::new();
    rules.begin_round(&mut world, 42);

    // 1. Far from red-depot (1,12) -> load_from_depot must fail.
    world
        .entities
        .get_mut("red-log-1")
        .unwrap()
        .properties
        .insert("x".into(), json!(20));
    let far_err = rules.apply(
        &mut world,
        Action {
            actor: "red-log-1".into(),
            capability: "load_from_depot".into(),
            payload: json!({ "depot": "red-depot", "team": "red" }),
        },
        42,
    );
    assert!(far_err.is_err(), "cannot reload far from SupplyDepot");

    // 2. Adjacent to red-depot -> load_from_depot succeeds and fills truck cargo.
    {
        let (dx, dy) = (
            world.entities["red-depot"].properties["x"]
                .as_i64()
                .unwrap(),
            world.entities["red-depot"].properties["y"]
                .as_i64()
                .unwrap(),
        );
        let truck = world.entities.get_mut("red-log-1").unwrap();
        truck.properties.insert("x".into(), json!(dx + 1));
        truck.properties.insert("y".into(), json!(dy));
        truck.resources.insert("ammo".into(), 0);
    }
    let load_events = rules
        .apply(
            &mut world,
            Action {
                actor: "red-log-1".into(),
                capability: "load_from_depot".into(),
                payload: json!({ "depot": "red-depot", "team": "red" }),
            },
            42,
        )
        .expect("reloading at SupplyDepot succeeds");
    assert!(
        load_events
            .iter()
            .any(|(k, _, _)| k == "hybrid.depot_loaded")
    );
    let truck_ammo_before = world.entities["red-log-1"].resources["ammo"];
    assert!(truck_ammo_before > 0);

    // 3. Out-of-range transfer must be rejected; in-range transfer from truck to red-1
    // conserves exact integer cargo (-amt from truck, +amt to red-1).
    let out_of_range_err = rules.apply(
        &mut world,
        Action {
            actor: "red-log-1".into(),
            capability: "transfer_supply".into(),
            payload: json!({ "target": "red-1", "team": "red", "resource": "ammo", "amount": 3 }),
        },
        42,
    );
    assert!(
        out_of_range_err.is_err(),
        "transfer_supply must reject out-of-range targets"
    );
    let (r1x, r1y) = (
        world.entities["red-1"].properties["x"].as_i64().unwrap(),
        world.entities["red-1"].properties["y"].as_i64().unwrap(),
    );
    {
        let truck = world.entities.get_mut("red-log-1").unwrap();
        truck.properties.insert("x".into(), json!(r1x + 1));
        truck.properties.insert("y".into(), json!(r1y));
    }
    let r1_ammo_before = world.entities["red-1"].resources["ammo"];
    rules
        .apply(
            &mut world,
            Action {
                actor: "red-log-1".into(),
                capability: "transfer_supply".into(),
                payload: json!({ "target": "red-1", "team": "red", "resource": "ammo", "amount": 3 }),
            },
            42,
        )
        .expect("transfer from truck cargo succeeds");
    assert_eq!(
        world.entities["red-log-1"].resources["ammo"],
        truck_ammo_before - 3
    );
    assert_eq!(
        world.entities["red-1"].resources["ammo"],
        r1_ammo_before + 3
    );

    // 4. Destroyed SupplyDepot blocks further reloads.
    world
        .entities
        .get_mut("red-depot")
        .unwrap()
        .properties
        .insert("destroyed".into(), json!(true));
    let destroyed_err = rules.apply(
        &mut world,
        Action {
            actor: "red-log-1".into(),
            capability: "load_from_depot".into(),
            payload: json!({ "depot": "red-depot", "team": "red" }),
        },
        42,
    );
    assert!(
        destroyed_err.is_err(),
        "destroyed SupplyDepot must block reloads"
    );
}

#[test]
fn logistics_resupplies_medic_and_ground_unit_can_self_replenish_at_depot() {
    use digitalrust_simulation::{Action, Rules};
    use groundsim::hybrid::{HybridGroundRules, load_groundsim_hybrid_scenario};
    use serde_json::json;

    let scenario = load_groundsim_hybrid_scenario().unwrap();
    let mut world = digitalrust_simulation::World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 1,
    };
    {
        let env = world.entities.get_mut("env").unwrap();
        env.beliefs.insert("red_ammo".into(), json!(40.0));
        env.beliefs.insert("red_fuel".into(), json!(50.0));
        env.beliefs.insert("red_food".into(), json!(45.0));
        env.beliefs
            .insert("red_medical_supplies".into(), json!(30.0));
    }

    let mut rules = HybridGroundRules::new();
    rules.begin_round(&mut world, 42);

    // 1. LogisticsUnit transfers medical_supplies from its cargo to a depleted MedicalUnit.
    world
        .entities
        .get_mut("red-med-1")
        .unwrap()
        .resources
        .insert("medical_supplies".into(), 1);
    let truck_med_before = world.entities["red-log-1"].resources["medical_supplies"];
    rules
        .apply(
            &mut world,
            Action {
                actor: "red-log-1".into(),
                capability: "transfer_supply".into(),
                payload: json!({
                    "target": "red-med-1",
                    "team": "red",
                    "resource": "medical_supplies",
                    "amount": 4,
                }),
            },
            42,
        )
        .expect("LogisticsUnit resupplies MedicalUnit with medical_supplies");
    assert_eq!(
        world.entities["red-log-1"].resources["medical_supplies"],
        truck_med_before - 4
    );
    assert_eq!(world.entities["red-med-1"].resources["medical_supplies"], 5);

    // 2. A GroundUnit can also go directly to its SupplyDepot and self-replenish if required.
    {
        let (dx, dy) = (
            world.entities["red-depot"].properties["x"]
                .as_i64()
                .unwrap(),
            world.entities["red-depot"].properties["y"]
                .as_i64()
                .unwrap(),
        );
        let r1 = world.entities.get_mut("red-1").unwrap();
        r1.properties.insert("x".into(), json!(dx + 1));
        r1.properties.insert("y".into(), json!(dy));
        r1.resources.insert("ammo".into(), 0);
    }
    let events = rules
        .apply(
            &mut world,
            Action {
                actor: "red-1".into(),
                capability: "load_from_depot".into(),
                payload: json!({ "depot": "red-depot", "team": "red" }),
            },
            42,
        )
        .expect("GroundUnit can self-replenish at SupplyDepot");
    assert!(events.iter().any(|(k, _, _)| k == "hybrid.depot_loaded"));
    assert!(world.entities["red-1"].resources["ammo"] >= 6);
}

#[test]
fn all_units_roll_strictly_unique_initiative_each_round() {
    use digitalrust_simulation::Rules;
    use groundsim::hybrid::{HybridGroundRules, load_groundsim_hybrid_scenario};
    use std::collections::BTreeSet;

    let scenario = load_groundsim_hybrid_scenario().unwrap();
    let mut world = digitalrust_simulation::World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 0,
    };

    let mut rules = HybridGroundRules::new();
    for tick in 1..=25 {
        world.tick = tick;
        let events = rules.begin_round(&mut world, 42);
        let init_events: Vec<_> = events
            .iter()
            .filter(|(k, _, _)| k == "unit.initiative")
            .collect();
        // All 28 alive units (20 GroundUnits + 4 LogisticsUnits + 4 MedicalUnits) must roll!
        assert_eq!(
            init_events.len(),
            28,
            "all 28 units must roll on tick {tick}"
        );

        let mut seen = BTreeSet::new();
        for (_, entity_id, payload) in &init_events {
            let roll = payload["initiative"].as_i64().unwrap();
            assert!((1..=100).contains(&roll), "roll {roll} out of 1..=100");
            assert!(
                seen.insert(roll),
                "duplicate initiative roll {roll} for {:?} on tick {tick}",
                entity_id
            );
        }
        // Verify support units also received dynamic 1..=100 rolls (not static 45/40).
        let rlog_init = world.entities["red-log-1"].properties["initiative"]
            .as_i64()
            .unwrap();
        let rmed_init = world.entities["red-med-1"].properties["initiative"]
            .as_i64()
            .unwrap();
        assert!((1..=100).contains(&rlog_init));
        assert!((1..=100).contains(&rmed_init));
    }
}
