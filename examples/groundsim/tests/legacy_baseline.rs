//! GroundSim 2.1 regression baseline: experiments A–F (and the non-hybrid ground scenario) must
//! keep the exact outputs captured at b580ea0, before any 2.1 rule was added.
//!
//! The fixture holds digests of the full event stream, the final world and the SD/ABM CSV, so a
//! change in RNG consumption, scoring or stock accounting fails here even when every other test
//! passes. Regenerate deliberately with `GROUNDSIM_BLESS=1 cargo test -p groundsim --test legacy_baseline`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use digitalrust_simulation::{Event, Lifecycle, Publisher, Scenario, Simulation};
use digitalrust_simulation_hybrid::ExperimentConfig;
use digitalrust_simulation_krabmaga::Krabmaga;
use groundsim::{
    GroundBehaviour, GroundRules,
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::build_groundsim_hybrid,
    mlp::MlpV3Policy,
};
use serde_json::{Value, json};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/legacy_baseline.json"
);

fn fnv(hash: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *hash ^= u64::from(*b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

const FNV_SEED: u64 = 0xcbf2_9ce4_8422_2325;

#[derive(Clone)]
struct Digest(Arc<Mutex<(u64, u64)>>);
impl Publisher for Digest {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        fnv(
            &mut state.0,
            serde_json::to_string(event).unwrap().as_bytes(),
        );
        state.1 += 1;
        Ok(())
    }
}

fn hex(hash: u64) -> String {
    format!("{hash:016x}")
}

fn world_record(entities: &BTreeMap<String, digitalrust_simulation::Entity>) -> Value {
    let mut world = FNV_SEED;
    fnv(
        &mut world,
        serde_json::to_string(entities).unwrap().as_bytes(),
    );
    let mut teams: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for e in entities.values().filter(|e| e.kind == "GroundUnit") {
        let team = e
            .properties
            .get("team")
            .and_then(Value::as_str)
            .unwrap_or("?");
        let entry = teams.entry(team.to_owned()).or_default();
        entry.0 += e
            .properties
            .get("score")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let alive = e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
            && e.properties
                .get("shield")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                > 0;
        entry.1 += i64::from(alive);
    }
    json!({
        "world_digest": hex(world),
        "ground_unit_score_and_alive_by_team": teams,
    })
}

fn hybrid_run(raw: &str, red: Doctrine, blue: Doctrine) -> Value {
    let cfg: ExperimentConfig = serde_json::from_str(raw).unwrap();
    let policy = |raw: &str| Arc::new(serde_json::from_str::<MlpV3Policy>(raw).unwrap());
    let behaviour = TeamBehaviour::new(red, blue)
        .with_mlp3_policy(policy(include_str!("../data/mlp3-policy.json")))
        .with_mlp4_policy(policy(include_str!("../data/mlp4-policy.json")));
    let digest = Digest(Arc::new(Mutex::new((FNV_SEED, 0))));
    let mut coord = build_groundsim_hybrid(cfg, behaviour, digest.clone()).unwrap();
    let summary = coord.run_accelerated().unwrap();
    let mut csv = FNV_SEED;
    fnv(&mut csv, coord.recorder.to_csv().as_bytes());
    let (events, count) = *digest.0.lock().unwrap();
    let mut record = world_record(&coord.simulation.world.entities);
    record["ticks"] = json!(summary.total_ticks);
    record["seed"] = json!(summary.seed);
    record["event_count"] = json!(count);
    record["event_digest"] = json!(hex(events));
    record["csv_digest"] = json!(hex(csv));
    record["conservation_violations"] = json!(summary.conservation_violations);
    record["final_sd_values"] = json!(summary.final_sd_values);
    record["final_abm_metrics"] = json!(summary.final_abm_metrics);
    record
}

fn ground_run(seed: u64) -> Value {
    let model = groundsim::load_ground_metamodel().unwrap();
    let mut scenario: Scenario =
        serde_json::from_str(include_str!("../data/ground-scenario.json")).unwrap();
    scenario.seed = seed;
    scenario.duration_ticks = 30;
    let digest = Digest(Arc::new(Mutex::new((FNV_SEED, 0))));
    let engine = Krabmaga::new(model.autonomous(&scenario));
    let mut sim = Simulation::new(
        &model,
        scenario,
        engine,
        GroundBehaviour,
        GroundRules,
        digest.clone(),
    )
    .unwrap();
    sim.start().unwrap();
    while sim.lifecycle == Lifecycle::Running {
        sim.tick().unwrap();
    }
    let (events, count) = *digest.0.lock().unwrap();
    let mut record = world_record(&sim.world.entities);
    record["ticks"] = json!(sim.world.tick);
    record["event_count"] = json!(count);
    record["event_digest"] = json!(hex(events));
    record
}

fn capture() -> BTreeMap<String, Value> {
    let experiments = [
        (
            "a",
            include_str!("../data/hybrid/experiments/experiment_a_baseline.json"),
        ),
        (
            "b",
            include_str!("../data/hybrid/experiments/experiment_b_scarcity.json"),
        ),
        (
            "c",
            include_str!("../data/hybrid/experiments/experiment_c_disruption.json"),
        ),
        (
            "d",
            include_str!("../data/hybrid/experiments/experiment_d_delayed_services.json"),
        ),
        (
            "e",
            include_str!("../data/hybrid/experiments/experiment_e_human_intervention.json"),
        ),
        (
            "f",
            include_str!("../data/hybrid/experiments/experiment_f_incomplete_info.json"),
        ),
    ];
    let pairings = [
        (Doctrine::BehaviourTree, Doctrine::Utility),
        (Doctrine::Mlp3, Doctrine::Mlp4),
    ];
    let mut out = BTreeMap::new();
    for (id, raw) in experiments {
        for (red, blue) in pairings {
            out.insert(
                format!("hybrid-{id}-{}-vs-{}", red.as_str(), blue.as_str()),
                hybrid_run(raw, red, blue),
            );
        }
    }
    out.insert("ground-seed-42".to_owned(), ground_run(42));
    out
}

#[test]
fn legacy_scenarios_match_the_recorded_baseline() {
    let actual = capture();
    if std::env::var_os("GROUNDSIM_BLESS").is_some() {
        std::fs::create_dir_all(std::path::Path::new(FIXTURE).parent().unwrap()).unwrap();
        std::fs::write(
            FIXTURE,
            serde_json::to_string_pretty(&actual).unwrap() + "\n",
        )
        .unwrap();
        return;
    }
    let expected: BTreeMap<String, Value> =
        serde_json::from_str(&std::fs::read_to_string(FIXTURE).expect("baseline fixture")).unwrap();
    assert_eq!(
        expected.keys().collect::<Vec<_>>(),
        actual.keys().collect::<Vec<_>>(),
        "baseline run set changed"
    );
    for (key, want) in &expected {
        // Round-trip so f64 values compare as they are stored in the fixture.
        let got: Value =
            serde_json::from_str(&serde_json::to_string(&actual[key]).unwrap()).unwrap();
        assert_eq!(
            want, &got,
            "legacy run {key} diverged from the b580ea0 baseline"
        );
    }
}
