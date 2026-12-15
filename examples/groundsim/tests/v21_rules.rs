//! GroundSim 2.1 rule tests: the two new game pieces, their lifecycle semantics, resource
//! accounting, the observation contract and the authoritative match result.
//! Rules are exercised directly on a `World` so every case states its own preconditions.

use digitalrust_simulation::{Action, Entity, Rules, World};
use groundsim::experiment::{load_experiment, load_metamodel_for, load_scenario, prepare_scenario};
use groundsim::hybrid::HybridGroundRules;
use groundsim::observation::{self, ObservationMode, ObservationPolicy};
use groundsim::result::{ScoringRule, decided_early, match_result};
use groundsim::{GroundRules, kinds};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn world() -> World {
    let scenario = load_scenario("armor").unwrap();
    World {
        entities: scenario
            .entities
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect(),
        goals: scenario.goals,
        tick: 0,
    }
}

fn place(w: &mut World, id: &str, x: i64, y: i64) {
    let e = w.entities.get_mut(id).unwrap();
    e.properties.insert("x".into(), json!(x));
    e.properties.insert("y".into(), json!(y));
}

fn get(w: &World, id: &str) -> Entity {
    w.entities[id].clone()
}

fn res(w: &World, id: &str, r: &str) -> i64 {
    w.entities[id].resources.get(r).copied().unwrap_or(0)
}

fn prop(w: &World, id: &str, key: &str) -> i64 {
    w.entities[id].properties[key].as_i64().unwrap()
}

fn act(
    rules: &mut HybridGroundRules,
    w: &mut World,
    actor: &str,
    capability: &str,
    payload: Value,
) -> Result<Vec<(String, Option<String>, Value)>, String> {
    rules.apply(
        w,
        Action {
            actor: actor.into(),
            capability: capability.into(),
            payload,
        },
        7,
    )
}

/// Rules with a round ledger holding plenty of red stock, as `begin_round` would set up.
fn stocked_rules(w: &mut World) -> HybridGroundRules {
    let env = w.entities.get_mut("env").unwrap();
    for stock in ["red_ammo", "red_fuel", "red_food", "red_medical_supplies"] {
        env.beliefs.insert(stock.into(), json!(500.0));
    }
    let mut rules = HybridGroundRules::new();
    rules.begin_round(w, 7);
    rules
}

#[test]
fn every_scenario_and_experiment_validates_against_its_metamodel() {
    for name in ["hybrid", "armor", "armor-n"] {
        let scenario = load_scenario(name).unwrap();
        load_metamodel_for(&scenario)
            .unwrap()
            .validate(&scenario)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    for exp in [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o",
    ] {
        for (arm, config, ext) in groundsim::experiment::load_experiment_arms(exp).unwrap() {
            let (model, scenario) = prepare_scenario(&config, &ext).unwrap();
            model
                .validate(&scenario)
                .unwrap_or_else(|e| panic!("{exp}/{arm}: {e}"));
        }
    }
    // A–F carry no 2.1 settings and resolve to the pre-2.1 defaults.
    let (_, ext) = load_experiment("f").unwrap();
    assert_eq!(ext, Default::default());
}

#[test]
fn out_of_range_defensive_properties_are_rejected_by_the_metamodel() {
    for (key, bad) in [("armor", 11), ("evasion", 91), ("armor", -1)] {
        let mut scenario = load_scenario("armor").unwrap();
        let tank = scenario
            .entities
            .iter_mut()
            .find(|e| e.id == "red-armor-1")
            .unwrap();
        tank.properties.insert(key.into(), json!(bad));
        assert!(
            load_metamodel_for(&scenario)
                .unwrap()
                .validate(&scenario)
                .is_err(),
            "{key}={bad} must be rejected"
        );
    }
    // Omitting them is valid and means 0.
    let mut scenario = load_scenario("armor").unwrap();
    let tank = scenario
        .entities
        .iter_mut()
        .find(|e| e.id == "red-armor-1")
        .unwrap();
    tank.properties.remove("armor");
    tank.properties.remove("evasion");
    load_metamodel_for(&scenario)
        .unwrap()
        .validate(&scenario)
        .unwrap();
}

#[test]
fn armor_reduces_damage_after_the_aspect_bonus_with_a_floor_of_one() {
    // red-1 (damage 2) shoots blue-armor-1 (armor 1) until a hit lands; the hit removes 1..=3
    // shield depending on aspect, never 0 and never the unarmoured amount.
    let mut hits = 0;
    for tick in 0..200 {
        let mut w = world();
        w.tick = tick;
        place(&mut w, "red-1", 20, 10);
        place(&mut w, "blue-armor-1", 22, 10);
        let events = act(
            &mut HybridGroundRules::new(),
            &mut w,
            "red-1",
            "shoot",
            json!({"target": "blue-armor-1"}),
        )
        .unwrap();
        let shot = events
            .iter()
            .find(|(k, _, _)| k == "interaction.shot")
            .unwrap();
        if shot.2["hit"] == true {
            hits += 1;
            let bonus = events
                .iter()
                .find(|(k, _, _)| k == "hybrid.tactical_bonus")
                .map_or(0, |e| e.2["bonus_damage"].as_i64().unwrap());
            assert_eq!(shot.2["damage"], json!((2 + bonus - 1).max(1)));
            assert_eq!(
                prop(&w, "blue-armor-1", "shield"),
                14 - (2 + bonus - 1).max(1)
            );
        }
        assert_eq!(res(&w, "red-1", "ammo"), 2, "a shot always costs one ammo");
        assert_eq!(
            prop(&w, "red-1", "damage"),
            2,
            "the attacker's own statistics are restored"
        );
    }
    assert!(hits > 60);
}

#[test]
fn evasion_lowers_the_hit_chance_without_drawing_a_new_roll() {
    // Same attacker, tick and seed means the same roll. A target with evasion can only turn hits
    // into misses, and with evasion 25 against effectiveness 65 it does so for about 25 in 100.
    let shoot = |tick: u64, target: &str| {
        let mut w = world();
        w.tick = tick;
        place(&mut w, "red-1", 20, 10);
        place(&mut w, target, 22, 10);
        // Same shield, facing and position for both targets, so only evasion differs.
        w.entities
            .get_mut(target)
            .unwrap()
            .properties
            .insert("bearing".into(), json!(180));
        let events = act(
            &mut HybridGroundRules::new(),
            &mut w,
            "red-1",
            "shoot",
            json!({"target": target}),
        )
        .unwrap();
        events
            .iter()
            .any(|(k, _, p)| k == "interaction.shot" && p["hit"] == true)
    };
    let (mut plain, mut evasive) = (0, 0);
    for tick in 0..1000 {
        let (p, e) = (shoot(tick, "blue-1"), shoot(tick, "blue-air-1"));
        assert!(p || !e, "evasion must never create a hit (tick {tick})");
        plain += i32::from(p);
        evasive += i32::from(e);
    }
    assert!(
        (200..=300).contains(&(plain - evasive)),
        "{plain} hits without evasion, {evasive} with"
    );
}

#[test]
fn armored_unit_moves_one_hex_every_second_tick_for_two_fuel() {
    let mut w = world();
    let mut rules = HybridGroundRules::new();
    let (x, y) = (prop(&w, "red-armor-1", "x"), prop(&w, "red-armor-1", "y"));
    w.tick = 1;
    let before = get(&w, "red-armor-1");
    let err = act(
        &mut rules,
        &mut w,
        "red-armor-1",
        "move",
        json!({"dx": 1, "dy": 0}),
    )
    .unwrap_err();
    assert!(err.contains("every 2 ticks"), "{err}");
    assert_eq!(
        get(&w, "red-armor-1"),
        before,
        "a rejected move changes nothing"
    );

    w.tick = 2;
    act(
        &mut rules,
        &mut w,
        "red-armor-1",
        "move",
        json!({"dx": 1, "dy": 0}),
    )
    .unwrap();
    assert_eq!(
        (prop(&w, "red-armor-1", "x"), prop(&w, "red-armor-1", "y")),
        (x + 1, y)
    );
    assert_eq!(res(&w, "red-armor-1", "fuel"), 38);

    // Two hexes at once, off the board, into an occupied cell and without fuel are all rejected.
    assert!(
        act(
            &mut rules,
            &mut w,
            "red-armor-1",
            "move",
            json!({"dx": 2, "dy": 0})
        )
        .is_err()
    );
    place(&mut w, "red-armor-1", 0, 10);
    assert_eq!(
        act(
            &mut rules,
            &mut w,
            "red-armor-1",
            "move",
            json!({"dx": -1, "dy": 0})
        )
        .unwrap_err(),
        "outside map"
    );
    place(&mut w, "red-1", 1, 10);
    assert!(
        act(
            &mut rules,
            &mut w,
            "red-armor-1",
            "move",
            json!({"dx": 1, "dy": 0})
        )
        .unwrap_err()
        .contains("occupied")
    );
    place(&mut w, "red-1", 30, 20);
    w.entities
        .get_mut("red-armor-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 1);
    assert_eq!(
        act(
            &mut rules,
            &mut w,
            "red-armor-1",
            "move",
            json!({"dx": 1, "dy": 0})
        )
        .unwrap_err(),
        "insufficient fuel for movement"
    );
    assert_eq!(res(&w, "red-armor-1", "fuel"), 1);
}

#[test]
fn aerial_unit_flies_up_to_five_hexes_per_order_and_cannot_attack() {
    let mut w = world();
    let mut rules = HybridGroundRules::new();
    place(&mut w, "red-air-1", 10, 10);
    let before = get(&w, "red-air-1");
    for bad in [
        json!({"x": 16, "y": 10}),
        json!({"x": 10, "y": 10}),
        json!({"x": 10, "y": 16}),
    ] {
        assert!(
            act(&mut rules, &mut w, "red-air-1", "move", bad)
                .unwrap_err()
                .contains("1 to 5 hexes")
        );
    }
    place(&mut w, "red-air-1", 1, 1);
    assert_eq!(
        act(
            &mut rules,
            &mut w,
            "red-air-1",
            "move",
            json!({"x": -1, "y": 1})
        )
        .unwrap_err(),
        "outside map"
    );
    place(&mut w, "red-air-1", 10, 10);
    assert_eq!(get(&w, "red-air-1"), before, "rejected orders cost nothing");

    // It flies over the board: an occupied destination is fine, and it does not block others.
    place(&mut w, "red-1", 15, 10);
    act(
        &mut rules,
        &mut w,
        "red-air-1",
        "move",
        json!({"x": 15, "y": 10}),
    )
    .unwrap();
    assert_eq!(
        (prop(&w, "red-air-1", "x"), res(&w, "red-air-1", "fuel")),
        (15, 11),
        "one fuel per order of any length"
    );
    place(&mut w, "red-2", 14, 10);
    act(
        &mut rules,
        &mut w,
        "red-2",
        "move",
        json!({"dx": 1, "dy": 0}),
    )
    .unwrap_err(); // red-1 still blocks
    place(&mut w, "red-1", 30, 20);
    act(
        &mut rules,
        &mut w,
        "red-2",
        "move",
        json!({"dx": 1, "dy": 0}),
    )
    .unwrap(); // the aircraft does not

    // No attack: not a declared capability (the engine rejects it) and the rules refuse it too.
    assert_eq!(
        get(&w, "red-air-1").capabilities,
        ["move", "load_from_depot"]
    );
    place(&mut w, "blue-1", 15, 11);
    assert_eq!(
        act(
            &mut rules,
            &mut w,
            "red-air-1",
            "shoot",
            json!({"target": "blue-1"})
        )
        .unwrap_err(),
        "AerialUnit cannot shoot"
    );
    w.entities
        .get_mut("red-air-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 0);
    assert_eq!(
        act(
            &mut rules,
            &mut w,
            "red-air-1",
            "move",
            json!({"x": 14, "y": 10})
        )
        .unwrap_err(),
        "insufficient fuel for movement"
    );
}

#[test]
fn new_pieces_receive_only_the_resources_they_use_and_transfers_conserve() {
    let mut w = world();
    let mut rules = stocked_rules(&mut w);
    let total = |w: &World, r: &str| -> i64 {
        w.entities
            .values()
            .map(|e| e.resources.get(r).copied().unwrap_or(0))
            .sum()
    };

    // Depot loading: capacity-bound, never food.
    for (id, ammo, fuel) in [("red-armor-1", 4, 40), ("red-air-1", 0, 12)] {
        place(&mut w, id, 2, 12);
        let e = w.entities.get_mut(id).unwrap();
        e.resources.insert("fuel".into(), 3);
        e.resources.insert("ammo".into(), 0);
        let events = act(
            &mut rules,
            &mut w,
            id,
            "load_from_depot",
            json!({"depot": "red-depot"}),
        )
        .unwrap();
        assert_eq!(
            (
                res(&w, id, "ammo"),
                res(&w, id, "fuel"),
                res(&w, id, "food")
            ),
            (ammo, fuel, 0),
            "{id}"
        );
        let loaded: i64 = events.iter().map(|e| e.2["amount"].as_i64().unwrap()).sum();
        assert_eq!(
            loaded,
            ammo + fuel - 3,
            "{id}: every unit loaded is reported as a depot withdrawal"
        );
        place(&mut w, id, 30, 2);
    }

    // Truck transfers: a piece-to-piece move of stock, so world totals never change.
    place(&mut w, "red-log-1", 10, 10);
    place(&mut w, "red-armor-1", 11, 10);
    place(&mut w, "red-air-1", 10, 11);
    let send = |rules: &mut HybridGroundRules,
                w: &mut World,
                target: &str,
                resource: &str,
                amount: i64| {
        act(
            rules,
            w,
            "red-log-1",
            "transfer_supply",
            json!({"target": target, "resource": resource, "amount": amount}),
        )
    };
    assert_eq!(
        send(&mut rules, &mut w, "red-armor-1", "food", 2).unwrap_err(),
        "ArmoredUnit cannot receive food"
    );
    assert_eq!(
        send(&mut rules, &mut w, "red-air-1", "ammo", 1).unwrap_err(),
        "AerialUnit cannot receive ammo"
    );
    assert!(
        send(&mut rules, &mut w, "red-armor-1", "fuel", 5)
            .unwrap_err()
            .contains("capacity"),
        "full tank"
    );
    w.entities
        .get_mut("red-armor-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 30);
    w.entities
        .get_mut("red-log-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 90);
    let fuel_before = total(&w, "fuel");
    send(&mut rules, &mut w, "red-armor-1", "fuel", 25).unwrap();
    assert_eq!(
        (res(&w, "red-armor-1", "fuel"), res(&w, "red-log-1", "fuel")),
        (40, 80),
        "capped at capacity"
    );
    assert_eq!(total(&w, "fuel"), fuel_before);
    w.entities
        .get_mut("red-armor-1")
        .unwrap()
        .resources
        .insert("ammo".into(), 1);
    w.entities
        .get_mut("red-log-1")
        .unwrap()
        .resources
        .insert("ammo".into(), 31);
    w.entities
        .get_mut("red-armor-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 20);
    w.entities
        .get_mut("red-log-1")
        .unwrap()
        .resources
        .insert("fuel".into(), 100);
    let before: Vec<i64> = ["ammo", "fuel", "food"]
        .iter()
        .map(|r| total(&w, r))
        .collect();
    send(&mut rules, &mut w, "red-armor-1", "pack", 30).unwrap();
    assert_eq!(
        (
            res(&w, "red-armor-1", "ammo"),
            res(&w, "red-armor-1", "fuel"),
            res(&w, "red-armor-1", "food")
        ),
        (4, 40, 0)
    );
    let after: Vec<i64> = ["ammo", "fuel", "food"]
        .iter()
        .map(|r| total(&w, r))
        .collect();
    assert_eq!(before, after, "transfers conserve every resource");

    // Medical service: not available to the new pieces.
    place(&mut w, "red-med-1", 10, 9);
    w.entities
        .get_mut("red-armor-1")
        .unwrap()
        .properties
        .insert("shield".into(), json!(5));
    assert!(
        act(
            &mut rules,
            &mut w,
            "red-med-1",
            "restore_health",
            json!({"target": "red-armor-1"})
        )
        .is_err()
    );
    assert_eq!(prop(&w, "red-armor-1", "shield"), 5);
}

#[test]
fn only_ground_units_eat_and_every_piece_gets_a_unique_initiative() {
    let mut w = world();
    let mut rules = HybridGroundRules::new();
    let events = rules.begin_round(&mut w, 3);
    let eaters: BTreeSet<&str> = events
        .iter()
        .filter(|(k, _, p)| k == "hybrid.resource_consumed" && p["resource"] == "food")
        .map(|(_, id, _)| id.as_deref().unwrap())
        .collect();
    assert_eq!(eaters.len(), 20);
    assert!(eaters.iter().all(|id| w.entities[*id].kind == "GroundUnit"));
    let initiatives: BTreeSet<i64> = w
        .entities
        .values()
        .filter(|e| kinds::alive(e))
        .map(|e| e.properties["initiative"].as_i64().unwrap())
        .collect();
    assert_eq!(
        initiatives.len(),
        36,
        "28 legacy pieces + 4 armored + 4 aerial, all distinct"
    );
}

fn destroy(w: &mut World, keep: impl Fn(&Entity) -> bool) {
    for e in w
        .entities
        .values_mut()
        .filter(|e| kinds::is_unit_kind(&e.kind))
    {
        if !keep(e) {
            e.properties.insert("destroyed".into(), json!(true));
            e.properties.insert("shield".into(), json!(0));
            e.properties
                .insert("operational_status".into(), json!("NOP"));
        }
    }
}

#[test]
fn a_lone_aerial_unit_neither_holds_a_zone_nor_keeps_the_match_running() {
    let mut w = world();
    w.tick = 5;
    // Red is reduced to one aircraft sitting on the centre zone; blue keeps one GroundUnit far away.
    destroy(&mut w, |e| e.id == "red-air-1" || e.id == "blue-1");
    place(&mut w, "red-air-1", 25, 12);
    let events = GroundRules.evaluate_goals(&mut w);
    assert!(
        !events.iter().any(|(k, _, _)| k == "zone.controlled"),
        "an aircraft never controls a zone"
    );
    assert!(
        w.goals
            .iter()
            .all(|g| g.status != digitalrust_simulation::GoalStatus::Active),
        "no contest left: the engine stops"
    );
    assert!(decided_early(&w, ScoringRule::Authoritative));
    let r = match_result(&w, 80, ScoringRule::Authoritative);
    assert_eq!(
        (r.winner.as_str(), r.reason.as_str()),
        ("blue", "red_eliminated")
    );
    assert_eq!(r.red.survivors_by_kind["AerialUnit"], 1);
    assert_eq!(r.red.eligible_survivors, 0);

    // An ArmoredUnit does count, for zones and for continuation.
    let mut w = world();
    w.tick = 5;
    destroy(&mut w, |e| e.id == "red-armor-1" || e.id == "blue-1");
    place(&mut w, "red-armor-1", 25, 12);
    let events = GroundRules.evaluate_goals(&mut w);
    assert!(
        events
            .iter()
            .any(|(k, id, _)| k == "zone.controlled" && id.as_deref() == Some("group-red"))
    );
    assert!(!decided_early(&w, ScoringRule::Authoritative));
}

#[test]
fn match_result_covers_points_survivors_draws_time_limit_and_legacy_rules() {
    let mut w = world();
    w.tick = 80;
    let score = |w: &mut World, team: &str, total: i64, zone: i64| {
        let g = w.entities.get_mut(&format!("group-{team}")).unwrap();
        g.properties.insert("score".into(), json!(total));
        g.beliefs.insert("zone_score".into(), json!(zone));
    };
    score(&mut w, "red", 30, 12);
    score(&mut w, "blue", 25, 20);
    let r = match_result(&w, 80, ScoringRule::Authoritative);
    assert_eq!(
        (r.winner.as_str(), r.reason.as_str()),
        ("red", "time_limit")
    );
    assert_eq!((r.red.objective_points, r.red.interaction_points), (12, 18));
    assert_eq!(
        r.red.eligible_survivors, 16,
        "aircraft are not eligible survivors"
    );

    // Equal points: eligible survivors decide, then it is a draw.
    score(&mut w, "blue", 30, 20);
    assert_eq!(
        match_result(&w, 80, ScoringRule::Authoritative).winner,
        "draw"
    );
    destroy(&mut w, |e| e.id != "blue-armor-2");
    assert_eq!(
        match_result(&w, 80, ScoringRule::Authoritative).winner,
        "red"
    );
    // Stopped before the limit without an elimination is reported as such.
    w.tick = 40;
    assert_eq!(
        match_result(&w, 80, ScoringRule::Authoritative).reason,
        "stopped"
    );

    // Legacy rules disagree with each other by design; each keeps its own answer.
    let mut w = world();
    w.tick = 80;
    score(&mut w, "red", 10, 0);
    score(&mut w, "blue", 50, 0);
    destroy(&mut w, |e| {
        !(e.kind == "GroundUnit" && e.properties["team"] == "blue" && e.id != "blue-1")
    });
    assert_eq!(
        match_result(&w, 80, ScoringRule::LegacyBench).winner,
        "red",
        "bench: most GroundUnits alive"
    );
    assert_eq!(
        match_result(&w, 80, ScoringRule::LegacyMcp).winner,
        "blue",
        "mcp: group points"
    );
    assert_eq!(
        match_result(&w, 80, ScoringRule::LegacyDirector).winner,
        "blue"
    );
    destroy(&mut w, |e| {
        e.kind != "GroundUnit" && e.properties["team"] == "red"
    });
    let r = match_result(&w, 80, ScoringRule::LegacyMcp);
    assert_eq!(
        (r.winner.as_str(), r.reason.as_str()),
        ("draw", "mutual_elimination")
    );
    let r = match_result(&w, 80, ScoringRule::Authoritative);
    assert_eq!(
        (r.winner.as_str(), r.reason.as_str()),
        ("red", "blue_eliminated"),
        "support pieces still score"
    );
}

fn ids(sightings: &[observation::Sighting]) -> Vec<&str> {
    sightings.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn observation_modes_are_nested_ordered_and_hide_everything_else() {
    let mut w = world();
    // red-1 sees blue-1; red-air-1 (radar cut to 8, shares sightings) sees blue-2; red-2 sees blue-3;
    // nobody sees the rest of blue.
    for (id, x, y) in [
        ("red-1", 10, 0),
        ("blue-1", 14, 0),
        ("red-air-1", 14, 22),
        ("blue-2", 20, 22),
        ("red-2", 2, 12),
        ("blue-3", 8, 12),
    ] {
        place(&mut w, id, x, y);
    }
    for e in w.entities.values_mut().filter(|e| {
        kinds::alive(e)
            && e.properties["team"] == "red"
            && !["red-1", "red-2", "red-air-1"].contains(&e.id.as_str())
    }) {
        e.properties.insert("x".into(), json!(0));
        e.properties.insert("y".into(), json!(0));
        e.properties.insert("radar".into(), json!(0));
    }
    w.entities
        .get_mut("red-air-1")
        .unwrap()
        .properties
        .insert("radar".into(), json!(8));
    let entities: Vec<Entity> = w.entities.values().cloned().collect();
    let viewer = get(&w, "red-1");
    let see =
        |mode, viewer: Option<&Entity>| observation::picture(&entities, "red", viewer, mode, 9);

    let local = see(ObservationMode::Local, Some(&viewer));
    let shared = see(ObservationMode::Shared, Some(&viewer));
    let perfect = see(ObservationMode::Perfect, Some(&viewer));
    assert_eq!(
        ids(&local),
        ["blue-1", "blue-2"],
        "own radar plus the sighting-sharing aircraft"
    );
    assert_eq!(ids(&shared), ["blue-1", "blue-2", "blue-3"]);
    assert_eq!(perfect.len(), 19, "18 hostile pieces and their depot");
    let mut sorted = ids(&perfect);
    sorted.sort_unstable();
    assert_eq!(ids(&perfect), sorted, "deterministic id order");
    assert_eq!(local[1].spotted_by, ["red-air-1"]);
    assert!(
        local
            .iter()
            .all(|s| s.current && s.age == 0 && s.seen_tick == 9)
    );
    assert_eq!(
        ids(&see(ObservationMode::Local, None)),
        ids(&shared),
        "a side-level viewer fuses every report"
    );

    // The restricted world handed to a native agent contains no hostile piece outside its picture.
    let obs = digitalrust_simulation::Observation {
        entities: entities.clone(),
        tick: 9,
        co_located: vec![],
    };
    let (restricted, _) = observation::restrict(&obs, &viewer, ObservationMode::Local);
    let hostile: Vec<&str> = restricted
        .entities
        .iter()
        .filter(|e| {
            kinds::is_unit_kind(&e.kind) && e.properties.get("team") == Some(&json!("blue"))
        })
        .map(|e| e.id.as_str())
        .collect();
    assert_eq!(hostile, ["blue-1", "blue-2"]);
    assert_eq!(
        restricted
            .entities
            .iter()
            .filter(
                |e| kinds::is_unit_kind(&e.kind) && e.properties.get("team") == Some(&json!("red"))
            )
            .count(),
        18
    );
}

#[test]
fn delayed_observation_reports_where_pieces_were_with_their_age() {
    let mut w = world();
    for e in w
        .entities
        .values_mut()
        .filter(|e| kinds::alive(e) && e.properties["team"] == "red" && e.id != "red-2")
    {
        e.properties.insert("radar".into(), json!(0));
    }
    place(&mut w, "red-1", 0, 0);
    place(&mut w, "red-2", 2, 12);
    place(&mut w, "blue-3", 8, 12);
    let policy = ObservationPolicy::parse("red=delayed:3,blue=shared").unwrap();
    let mut rules = HybridGroundRules::new().with_observation(policy);
    for tick in 0..=5 {
        w.tick = tick;
        place(&mut w, "blue-3", 8 + tick as i64, 12);
        rules.begin_round(&mut w, 1);
    }
    let entities: Vec<Entity> = w.entities.values().cloned().collect();
    let viewer = get(&w, "red-1"); // sees nothing itself
    let seen = observation::picture(
        &entities,
        "red",
        Some(&viewer),
        ObservationMode::Delayed(3),
        5,
    );
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (
            seen[0].id.as_str(),
            seen[0].x,
            seen[0].seen_tick,
            seen[0].age,
            seen[0].current
        ),
        ("blue-3", 10, 2, 3, false)
    );
    // The piece that does see it reports the current position, not the stale one.
    let spotter = get(&w, "red-2");
    let seen = observation::picture(
        &entities,
        "red",
        Some(&spotter),
        ObservationMode::Delayed(3),
        5,
    );
    assert_eq!((seen[0].x, seen[0].current), (13, true));
    // Before any snapshot is old enough there is nothing to report.
    assert!(
        observation::picture(
            &entities,
            "red",
            Some(&viewer),
            ObservationMode::Delayed(9),
            5
        )
        .is_empty()
    );
    // History is bounded by the delay and only kept for the delayed side.
    let history = &w.entities["env"].beliefs[observation::HISTORY_BELIEF];
    assert_eq!(history["red"].as_array().unwrap().len(), 4);
    assert!(history.get("blue").is_none());
    // No history at all unless a side asks for it.
    let mut plain = world();
    HybridGroundRules::new().begin_round(&mut plain, 1);
    assert!(
        !plain.entities["env"]
            .beliefs
            .contains_key(observation::HISTORY_BELIEF)
    );
}

#[test]
fn native_agents_get_sightings_not_live_hostile_state() {
    use digitalrust_simulation::{Behaviour, Observation};
    use groundsim::GroundBehaviour;
    use groundsim::hybrid::HybridGroundBehaviour;

    // red-1 (radar 6, weapon range 3) sees blue-3 and blue-4 at ticks 0..=2; then blue-3 is
    // destroyed and blue-4 leaves. Every other piece is blind or far away.
    let mut w = world();
    for e in w.entities.values_mut() {
        let team = e.properties.get("team").cloned();
        if team == Some(json!("red")) && e.id != "red-1" {
            e.properties.insert("radar".into(), json!(0));
        } else if team == Some(json!("blue")) && e.properties.contains_key("x") {
            e.properties.insert("x".into(), json!(45));
        }
    }
    w.entities
        .get_mut("red-1")
        .unwrap()
        .properties
        .insert("radar".into(), json!(6));
    place(&mut w, "red-1", 10, 12);
    let shield3 = prop(&w, "blue-3", "shield");
    let policy = ObservationPolicy::parse("red=delayed:3,blue=shared").unwrap();
    let mut rules = HybridGroundRules::new().with_observation(policy);
    for tick in 0..=5 {
        w.tick = tick;
        if tick <= 2 {
            place(&mut w, "blue-3", 13, 12);
            place(&mut w, "blue-4", 12, 12);
        } else {
            let dead = w.entities.get_mut("blue-3").unwrap();
            dead.properties.insert("destroyed".into(), json!(true));
            dead.properties
                .insert("operational_status".into(), json!("NOP"));
            dead.properties.insert("shield".into(), json!(0));
            place(&mut w, "blue-4", 40, 12);
        }
        rules.begin_round(&mut w, 1);
    }
    let obs = Observation {
        entities: w.entities.values().cloned().collect(),
        tick: 5,
        co_located: vec![],
    };
    let behaviour = HybridGroundBehaviour::new(GroundBehaviour).with_observation(policy);
    let mut agent = get(&w, "red-1");
    agent.beliefs = behaviour.observe(&agent, &obs);
    assert_eq!(
        agent.beliefs["visible_enemies"],
        json!([]),
        "remembered contacts are not present enemies"
    );
    assert_eq!(
        agent.beliefs["last_seen"]["blue-3"],
        json!({"x": 13, "y": 12, "shield": shield3, "tick": 2})
    );
    assert_eq!(
        agent.beliefs["last_seen"]["blue-4"]["x"], 12,
        "last-seen position, not where it is now"
    );

    let (restricted, seen) = observation::restrict(&obs, &agent, ObservationMode::Delayed(3));
    assert_eq!(ids(&seen), ["blue-3", "blue-4"]);
    assert!(seen.iter().all(|s| !s.current && s.age == 3));
    assert!(
        !restricted
            .entities
            .iter()
            .any(|e| e.id == "blue-3" || e.id == "blue-4"),
        "no live state of a remembered piece"
    );
    let env = restricted
        .entities
        .iter()
        .find(|e| e.kind == "Environment")
        .unwrap();
    assert!(!env.beliefs.contains_key(observation::HISTORY_BELIEF));

    let action = behaviour.propose(&agent, &obs, &w.goals, 3);
    assert!(
        !action.as_ref().is_some_and(|a| a.capability == "shoot"),
        "no shot at a non-current contact: {action:?}"
    );

    // Current sightings in local/shared carry only what was seen plus the static weapon range.
    place(&mut w, "blue-4", 12, 12);
    let obs = Observation {
        entities: w.entities.values().cloned().collect(),
        tick: 5,
        co_located: vec![],
    };
    for mode in [ObservationMode::Local, ObservationMode::Shared] {
        let (restricted, _) = observation::restrict(&obs, &agent, mode);
        let blue = restricted
            .entities
            .iter()
            .find(|e| e.id == "blue-4")
            .unwrap();
        assert!(
            blue.resources.is_empty() && blue.beliefs.is_empty() && blue.intention.is_none(),
            "{mode:?}"
        );
        let mut keys: Vec<&str> = blue.properties.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["shield", "team", "weapon_range", "x", "y"],
            "{mode:?}"
        );
    }
}
