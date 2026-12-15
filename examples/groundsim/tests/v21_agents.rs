//! GroundSim 2.1 kind-specific agents and retrained-network names.

use digitalrust_simulation::{Behaviour, Entity, Observation, World};
use groundsim::doctrine::{Doctrine, parse_agent};
use groundsim::experiment::{load_scenario, trained_team_behaviour, v21_policy_json};
use groundsim::hybrid::{HybridGroundBehaviour, propose_aerial};
use groundsim::kind_agents::{AerialPolicy, ArmorPolicy, aerial_propose, armor_propose};
use groundsim::mcp::GroundSimMcpServer;
use groundsim::mlp::{
    MlpPolicy, MlpV2Policy, MlpV3Policy, PARAM_COUNT, V2_PARAM_COUNT, V3_PARAM_COUNT,
};
use groundsim::{GroundBehaviour, hex_distance};
use serde_json::json;

const V21: [Doctrine; 5] = [
    Doctrine::Mlp21,
    Doctrine::Mlp2V21,
    Doctrine::Mlp3V21,
    Doctrine::Mlp4V21,
    Doctrine::Mlp5V21,
];

fn world() -> World {
    let s = load_scenario("armor").unwrap();
    World {
        entities: s.entities.into_iter().map(|e| (e.id.clone(), e)).collect(),
        goals: s.goals,
        tick: 0,
    }
}

fn place(w: &mut World, id: &str, x: i64, y: i64) {
    let e = w.entities.get_mut(id).unwrap();
    e.properties.insert("x".into(), json!(x));
    e.properties.insert("y".into(), json!(y));
}

fn obs(w: &World, tick: u64) -> Observation {
    Observation {
        entities: w.entities.values().cloned().collect(),
        tick,
        co_located: vec![],
    }
}

fn xy(e: &Entity) -> (i64, i64) {
    (
        e.properties["x"].as_i64().unwrap(),
        e.properties["y"].as_i64().unwrap(),
    )
}

#[test]
fn agent_names_parse_and_old_names_are_unchanged() {
    for (name, d) in [
        ("fsm", Doctrine::Fsm),
        ("bt", Doctrine::BehaviourTree),
        ("utility", Doctrine::Utility),
        ("goap", Doctrine::Goap),
        ("bdi", Doctrine::Bdi),
        ("rl", Doctrine::Rl),
        ("mlp", Doctrine::Mlp),
        ("mlp2", Doctrine::Mlp2),
        ("mlp3", Doctrine::Mlp3),
        ("mlp4", Doctrine::Mlp4),
        ("mlp5", Doctrine::Mlp5),
    ] {
        assert_eq!(Doctrine::parse(name), Ok(d));
        assert_eq!(d.as_str(), name);
        assert_eq!(parse_agent(name), Ok((d, false)));
        assert!(!d.is_v21());
    }
    assert_eq!(Doctrine::ALL.len(), 6);
    for d in V21 {
        assert_eq!(Doctrine::parse(d.as_str()), Ok(d));
        assert!(d.is_v21());
    }
    assert_eq!(parse_agent("mlp5-21+kinds"), Ok((Doctrine::Mlp5V21, true)));
    assert_eq!(parse_agent("utility+kinds"), Ok((Doctrine::Utility, true)));
    assert!(parse_agent("nonsense+kinds").is_err());
}

#[test]
fn retrained_files_load_with_the_old_dimensions_and_missing_ones_fail_clearly() {
    for d in V21 {
        match v21_policy_json(d) {
            Some(raw) => {
                let len = match d {
                    Doctrine::Mlp21 => serde_json::from_str::<MlpPolicy>(raw)
                        .unwrap()
                        .to_flat()
                        .len(),
                    Doctrine::Mlp2V21 => serde_json::from_str::<MlpV2Policy>(raw)
                        .unwrap()
                        .to_flat()
                        .len(),
                    _ => serde_json::from_str::<MlpV3Policy>(raw)
                        .unwrap()
                        .to_flat()
                        .len(),
                };
                let expected = match d {
                    Doctrine::Mlp21 => PARAM_COUNT,
                    Doctrine::Mlp2V21 => V2_PARAM_COUNT,
                    _ => V3_PARAM_COUNT,
                };
                assert_eq!(len, expected, "{}", d.as_str());
                trained_team_behaviour(d, Doctrine::Utility).unwrap();
            }
            None => {
                let err = trained_team_behaviour(d, Doctrine::Utility).unwrap_err();
                assert!(err.contains("not available"), "{err}");
            }
        }
    }
    // A kind-agent file that exists must be the embedded, parseable trained player.
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    assert_eq!(
        ArmorPolicy::trained().is_some(),
        data.join("armor-policy.json").exists()
    );
    assert_eq!(
        AerialPolicy::trained().is_some(),
        data.join("aerial-policy.json").exists()
    );
    if let Some(p) = ArmorPolicy::trained() {
        assert_eq!(p.to_flat().len(), ArmorPolicy::PARAM_COUNT);
    }
    if let Some(p) = AerialPolicy::trained() {
        assert_eq!(p.to_flat().len(), AerialPolicy::PARAM_COUNT);
    }
}

/// Reference weights plus extreme ones that would want to move and shoot at any cost.
fn armor_policies() -> Vec<ArmorPolicy> {
    let eager = ArmorPolicy {
        move_bias: 60.0,
        shoot_bias: 60.0,
        hold_bias: -60.0,
        ..ArmorPolicy::default()
    };
    vec![
        ArmorPolicy::default(),
        eager,
        ArmorPolicy::trained().unwrap_or_default(),
    ]
}

#[test]
fn tank_never_moves_off_cadence_and_never_shoots_without_ammo() {
    let mut w = world();
    place(&mut w, "red-armor-1", 20, 12);
    place(&mut w, "blue-1", 22, 12);
    let tank = w.entities["red-armor-1"].clone();
    for pol in armor_policies() {
        for tick in [1, 3, 5] {
            let a = armor_propose(&pol, &tank, &obs(&w, tick), &w.goals);
            assert!(
                !a.as_ref().is_some_and(|a| a.capability == "move"),
                "off-cadence tick {tick}: {a:?}"
            );
        }
        let a = armor_propose(&pol, &tank, &obs(&w, 2), &w.goals);
        assert!(
            a.is_some(),
            "an eager or reference tank acts on a cadence tick with a target in range"
        );
        let mut empty = tank.clone();
        empty.resources.insert("ammo".into(), 0);
        for tick in [1, 2] {
            let a = armor_propose(&pol, &empty, &obs(&w, tick), &w.goals);
            assert!(
                !a.as_ref().is_some_and(|a| a.capability == "shoot"),
                "0 ammo: {a:?}"
            );
        }
    }
}

fn aerial_policies() -> Vec<AerialPolicy> {
    let reckless = AerialPolicy {
        threat_margin: -60.0,
        stale_pursuit: 60.0,
        ..AerialPolicy::default()
    };
    vec![
        AerialPolicy::default(),
        reckless,
        AerialPolicy::trained().unwrap_or_default(),
    ]
}

#[test]
fn drone_never_shoots_stays_within_reach_and_goes_home_when_fuel_is_short() {
    let mut w = world();
    place(&mut w, "blue-1", 30, 12);
    let depot = xy(&w.entities["red-depot"]);
    for pol in aerial_policies() {
        for (x, y, fuel) in [(10, 6, 12), (24, 12, 9), (35, 20, 12), (2, 12, 4)] {
            place(&mut w, "red-air-1", x, y);
            let mut drone = w.entities["red-air-1"].clone();
            drone.resources.insert("fuel".into(), fuel);
            let reach = drone.properties["max_move_hexes"].as_i64().unwrap();
            for tick in 0..6 {
                let Some(a) = aerial_propose(&pol, &drone, &obs(&w, tick)) else {
                    continue;
                };
                assert_ne!(a.capability, "shoot");
                if a.capability == "move" {
                    let d = hex_distance(
                        x,
                        y,
                        a.payload["x"].as_i64().unwrap(),
                        a.payload["y"].as_i64().unwrap(),
                    );
                    assert!((1..=reach).contains(&d), "move of {d} hexes");
                }
            }
        }
        // Far from home with 3 orders of fuel left: every proposal closes on the depot.
        place(&mut w, "red-air-1", 16, 12);
        let mut drone = w.entities["red-air-1"].clone();
        drone.resources.insert("fuel".into(), 3);
        let a = aerial_propose(&pol, &drone, &obs(&w, 4)).expect("heads home");
        assert_eq!(a.capability, "move");
        let to = (
            a.payload["x"].as_i64().unwrap(),
            a.payload["y"].as_i64().unwrap(),
        );
        assert!(
            hex_distance(to.0, to.1, depot.0, depot.1) < hex_distance(16, 12, depot.0, depot.1)
        );
    }
}

#[test]
fn without_opt_in_drone_proposals_are_the_scripted_players() {
    let mut w = world();
    place(&mut w, "blue-2", 14, 8);
    let behaviour = HybridGroundBehaviour::new(GroundBehaviour);
    for (x, y, fuel) in [(6, 6, 12), (12, 8, 12), (30, 15, 5), (3, 12, 6)] {
        place(&mut w, "red-air-1", x, y);
        let mut drone = w.entities["red-air-1"].clone();
        drone.resources.insert("fuel".into(), fuel);
        for tick in 0..8 {
            let o = obs(&w, tick);
            assert_eq!(
                behaviour.propose(&drone, &o, &w.goals, 1),
                propose_aerial(&drone, &o)
            );
        }
    }
}

#[test]
fn kinds_match_runs_with_no_illegal_tank_or_drone_action() {
    let mut server = GroundSimMcpServer::new();
    server.enable_event_journal();
    let started = server
        .call_tool(
            "start_session",
            &json!({"experiment": "i", "seed": 1000, "duration_ticks": 40, "red_ai": "utility+kinds", "blue_ai": "utility"}),
        )
        .unwrap();
    assert_eq!(started["kind_agents"]["red"], true);
    assert_eq!(started["kind_agents"]["blue"], false);
    while server.result().is_none() {
        server
            .call_tool("step_simulation", &json!({"ticks": 1}))
            .unwrap();
    }
    let events = server.take_event_journal();
    let world = server.world().unwrap();
    let kind = |e: &digitalrust_simulation::Event| {
        e.entity_id
            .as_ref()
            .map(|id| world.entities[id].kind.clone())
            .unwrap_or_default()
    };
    let rejected: Vec<_> = events
        .iter()
        .filter(|e| {
            e.event_type == "action.rejected"
                && matches!(kind(e).as_str(), "ArmoredUnit" | "AerialUnit")
        })
        .map(|e| e.payload.clone())
        .collect();
    let red_moves = |k: &str| {
        events.iter().any(|e| {
            e.event_type == "entity.position"
                && kind(e) == k
                && e.entity_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("red-"))
        })
    };
    assert!(
        red_moves("ArmoredUnit") && red_moves("AerialUnit"),
        "both kind agents act"
    );
    assert!(
        !rejected.iter().any(|p| {
            let r = p["reason"].as_str().unwrap_or("");
            r.contains("every") || r.contains("insufficient ammo") || r.contains("AerialUnit")
        }),
        "{rejected:?}"
    );
}

fn lineup(
    ground: usize,
    tanks: usize,
    drones: usize,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, usize>> {
    let side: std::collections::BTreeMap<String, usize> = [
        ("GroundUnit", ground),
        ("ArmoredUnit", tanks),
        ("AerialUnit", drones),
    ]
    .map(|(k, n)| (k.to_owned(), n))
    .into();
    [("red".to_owned(), side.clone()), ("blue".to_owned(), side)].into()
}

#[test]
fn scaled_board_is_mirror_fair_in_bounds_unique_and_fields_the_requested_lineup() {
    use groundsim::experiment::{apply_composition, scale_board, scenario_board};
    for (w, h) in [(50, 25), (50, 35), (60, 43), (70, 51)] {
        let mut s = load_scenario("armor").unwrap();
        apply_composition(&mut s, &lineup(10, 2, 1)).unwrap();
        scale_board(&mut s, w, h).unwrap();
        let b = scenario_board(&s).unwrap();
        assert_eq!((b.width, b.height), (w, h));
        let at = |id: &str| xy(s.entities.iter().find(|e| e.id == id).unwrap());
        let placed: Vec<&Entity> = s
            .entities
            .iter()
            .filter(|e| e.properties.contains_key("x"))
            .collect();
        let mut cells: Vec<(i64, i64)> = placed.iter().map(|e| xy(e)).collect();
        assert!(
            cells
                .iter()
                .all(|&(x, y)| (0..w).contains(&x) && (0..h).contains(&y)),
            "{w}x{h} in bounds"
        );
        cells.sort();
        cells.dedup();
        assert_eq!(cells.len(), placed.len(), "{w}x{h}: positions unique");
        for e in placed.iter().filter(|e| e.id.starts_with("red-")) {
            let (rx, ry) = xy(e);
            let (bx, by) = at(&e.id.replacen("red-", "blue-", 1));
            assert_eq!((bx, by), (w - 1 - rx, ry), "{w}x{h}: {} mirrored", e.id);
        }
        // Zones spread over the extra rows, mirrored top/bottom like the original.
        let (n, c, so) = (at("zone-north"), at("zone-center"), at("zone-south"));
        assert!(
            n.1 < c.1 && c.1 < so.1 && so.1 - n.1 >= (h - 1) / 2 - 1,
            "{w}x{h}: zones {n:?} {c:?} {so:?}"
        );
        assert_eq!(n.1, h - 1 - so.1);
        for team in ["red", "blue"] {
            let count = |kind: &str| {
                s.entities
                    .iter()
                    .filter(|e| e.kind == kind && e.properties["team"] == team)
                    .count()
            };
            assert_eq!(
                [
                    count("GroundUnit"),
                    count("ArmoredUnit"),
                    count("AerialUnit"),
                    count("LogisticsUnit"),
                    count("MedicalUnit")
                ],
                [10, 2, 1, 2, 2]
            );
        }
    }
    let mut s = load_scenario("armor").unwrap();
    assert!(scale_board(&mut s, 40, 25).is_err(), "boards only grow");
}

#[test]
fn absent_board_leaves_every_2_1_experiment_unchanged() {
    use groundsim::experiment::{
        BoardSize, board_duration, load_experiment_arms, prepare_scenario,
    };
    let base = BoardSize {
        width: 50,
        height: 25,
    };
    assert_eq!(board_duration(80, base, base), 80);
    assert_eq!(
        board_duration(
            80,
            base,
            BoardSize {
                width: 60,
                height: 43
            }
        ),
        110
    );
    assert_eq!(
        board_duration(
            80,
            base,
            BoardSize {
                width: 70,
                height: 51
            }
        ),
        130
    );
    for exp in ["g", "h", "i", "j", "k", "l", "m", "n"] {
        for (arm, config, ext) in load_experiment_arms(exp).unwrap() {
            assert_eq!(ext.board, None, "{exp}/{arm}");
            assert_eq!(config.duration_ticks, 80, "{exp}/{arm}");
            let (_, plain) = prepare_scenario(&config, &ext).unwrap();
            // The world as it was built before boards existed.
            let mut old = load_scenario(ext.scenario.as_deref().unwrap()).unwrap();
            groundsim::experiment::apply_composition(&mut old, &ext.composition).unwrap();
            old.id = config.id.clone();
            old.seed = config.seed;
            old.tick_ms = config.tick_ms;
            old.duration_ticks = config.duration_ticks;
            let _ = groundsim::hybrid::apply_seeded_strategies(&mut old);
            assert_eq!(
                serde_json::to_value(&plain).unwrap(),
                serde_json::to_value(&old).unwrap(),
                "{exp}/{arm}"
            );
            // Naming the scenario's own board changes nothing either.
            let mut same = ext.clone();
            same.board = Some(base);
            let (_, scaled) = prepare_scenario(&config, &same).unwrap();
            assert_eq!(
                serde_json::to_value(&scaled).unwrap(),
                serde_json::to_value(&plain).unwrap(),
                "{exp}/{arm}"
            );
        }
    }
    let (_, config, ext) = load_experiment_arms("o").unwrap().remove(0);
    assert_eq!(
        ext.board,
        Some(BoardSize {
            width: 70,
            height: 51
        })
    );
    assert_eq!(config.duration_ticks, 130);
}

#[test]
fn largest_lineup_plays_a_full_kinds_match_on_the_target_board() {
    use groundsim::experiment::{BoardSize, load_experiment_arms};
    let (_, mut config, mut ext) = load_experiment_arms("i").unwrap().remove(0);
    ext.composition = lineup(10, 2, 1);
    ext.board = Some(BoardSize {
        width: 60,
        height: 43,
    });
    config.duration_ticks = 110;
    config.seed = 1000;
    let mut server = GroundSimMcpServer::new();
    server.enable_event_journal();
    server
        .start_experiment(
            config,
            &ext,
            &json!({"red_ai": "utility+kinds", "blue_ai": "mlp5-21+kinds"}),
        )
        .unwrap();
    assert_eq!(
        server.world().unwrap().entities["env"].properties["height"],
        43
    );
    while server.result().is_none() {
        server
            .call_tool("step_simulation", &json!({"ticks": 1}))
            .unwrap();
    }
    assert_eq!(
        server.experiment_summary().unwrap().conservation_violations,
        0
    );
    let events = server.take_event_journal();
    let world = server.world().unwrap();
    let kind = |id: &Option<String>| {
        id.as_ref()
            .map(|id| world.entities[id].kind.clone())
            .unwrap_or_default()
    };
    let rejected: Vec<_> = events
        .iter()
        .filter(|e| {
            e.event_type == "action.rejected"
                && matches!(kind(&e.entity_id).as_str(), "ArmoredUnit" | "AerialUnit")
        })
        .map(|e| e.payload.clone())
        .collect();
    assert!(rejected.is_empty(), "{rejected:?}");
    for team in ["red-", "blue-"] {
        for k in ["ArmoredUnit", "AerialUnit"] {
            assert!(
                events.iter().any(|e| e.event_type == "entity.position"
                    && kind(&e.entity_id) == k
                    && e.entity_id
                        .as_deref()
                        .is_some_and(|id| id.starts_with(team))),
                "{team}{k} acts"
            );
        }
    }
}
