//! Service-First Co-Evolution Trainer for **Log V4** (`log-v4-policy.json`) and
//! **Med V4** (`med-v4-policy.json`).
//!
//! Unlike combat fighters (V4/V5), support agents are NOT rewarded for passive survival.
//! Instead, each individual `LogisticsUnit` and `MedicalUnit` is evaluated on how many
//! friendly units it serves, total resupply/healing delivered, and team battle outcome —
//! with an explicit penalty for surviving a lost battle with unused cargo or medkits.
//!
//! Trains 12 distinct `Log` genomes and 12 distinct `Med` genomes across all 6 scenarios
//! (A-F) with **MLP V5 vs MLP V5** fighters for 200 generations in parallel.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use digitalrust_simulation::{Event, Publisher};
use digitalrust_simulation_hybrid::{ExperimentConfig, HybridCoordinator, SimlinAdapter};
use digitalrust_simulation_krabmaga::Krabmaga;
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::{
        GroundHybridBridge, HybridGroundBehaviour, HybridGroundRules, LogV4Policy, MedV4Policy,
        SupportPolicy, apply_seeded_strategies, groundsim_non_negative_stocks,
        load_groundsim_bindings, load_groundsim_hybrid_metamodel, load_groundsim_hybrid_scenario,
        load_groundsim_xmile,
    },
    mlp::MlpV3Policy,
};

const POP_SIZE: usize = 12;
const LOG_SLOTS: [&str; 4] = ["red-log-1", "red-log-2", "blue-log-1", "blue-log-2"];
const MED_SLOTS: [&str; 4] = ["red-med-1", "red-med-2", "blue-med-1", "blue-med-2"];

#[derive(Clone)]
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().clamp(1e-12, 1.0 - 1e-12);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

#[derive(Default)]
struct PerUnitTracker {
    log_targets: BTreeMap<String, BTreeSet<String>>,
    log_deliveries: BTreeMap<String, u64>,
    log_amount: BTreeMap<String, u64>,
    log_reloads: BTreeMap<String, u64>,
    med_targets: BTreeMap<String, BTreeSet<String>>,
    med_heals: BTreeMap<String, u64>,
    med_hp_restored: BTreeMap<String, u64>,
}

#[derive(Clone, Default)]
struct TrackingPub(Arc<Mutex<PerUnitTracker>>);

impl Publisher for TrackingPub {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        let Some(actor) = event.entity_id.as_ref() else {
            return Ok(());
        };
        let mut t = self.0.lock().unwrap();
        match event.event_type.as_str() {
            "hybrid.resource_transferred" => {
                *t.log_deliveries.entry(actor.clone()).or_insert(0) += 1;
                let amt = event
                    .payload
                    .get("amount")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                *t.log_amount.entry(actor.clone()).or_insert(0) += amt;
                if let Some(target) = event.payload.get("target").and_then(|v| v.as_str()) {
                    t.log_targets
                        .entry(actor.clone())
                        .or_default()
                        .insert(target.to_owned());
                }
            }
            "hybrid.depot_loaded" => {
                *t.log_reloads.entry(actor.clone()).or_insert(0) += 1;
            }
            "hybrid.medical_completed" => {
                *t.med_heals.entry(actor.clone()).or_insert(0) += 1;
                let hp = event
                    .payload
                    .get("medical_used")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                *t.med_hp_restored.entry(actor.clone()).or_insert(0) += hp;
                if let Some(target) = event.payload.get("target").and_then(|v| v.as_str()) {
                    t.med_targets
                        .entry(actor.clone())
                        .or_default()
                        .insert(target.to_owned());
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct LogStats {
    battles: u64,
    unique_served_sum: u64,
    deliveries_sum: u64,
    amount_sum: u64,
    reloads_sum: u64,
    wins: u64,
    wasted_in_loss_sum: f64,
}

impl LogStats {
    fn add(&mut self, o: Self) {
        self.battles += o.battles;
        self.unique_served_sum += o.unique_served_sum;
        self.deliveries_sum += o.deliveries_sum;
        self.amount_sum += o.amount_sum;
        self.reloads_sum += o.reloads_sum;
        self.wins += o.wins;
        self.wasted_in_loss_sum += o.wasted_in_loss_sum;
    }

    fn avg_unique(&self) -> f64 {
        self.unique_served_sum as f64 / self.battles.max(1) as f64
    }

    fn avg_deliveries(&self) -> f64 {
        self.deliveries_sum as f64 / self.battles.max(1) as f64
    }

    fn win_rate(&self) -> f64 {
        self.wins as f64 / self.battles.max(1) as f64
    }

    /// Service-first Logistics fitness: ZERO survival bonus; heavily rewards serving many
    /// unique allies, high delivery throughput, depot reload cycles, and team victory —
    /// while penalizing surviving a lost battle with unused cargo.
    fn fitness(&self) -> f64 {
        if self.battles == 0 {
            return -1e9;
        }
        let n = self.battles as f64;
        let uniq = self.unique_served_sum as f64 / n;
        let deliv = self.deliveries_sum as f64 / n;
        let amt = self.amount_sum as f64 / n;
        let reloads = self.reloads_sum as f64 / n;
        let win = self.wins as f64 / n;
        let waste = self.wasted_in_loss_sum / n;
        18.0 * uniq + 4.5 * deliv + 0.35 * amt + 6.0 * reloads + 45.0 * win - 0.30 * waste
    }
}

#[derive(Clone, Copy, Default)]
struct MedStats {
    battles: u64,
    unique_healed_sum: u64,
    heals_sum: u64,
    hp_restored_sum: u64,
    wins: u64,
    wasted_in_loss_sum: f64,
}

impl MedStats {
    fn add(&mut self, o: Self) {
        self.battles += o.battles;
        self.unique_healed_sum += o.unique_healed_sum;
        self.heals_sum += o.heals_sum;
        self.hp_restored_sum += o.hp_restored_sum;
        self.wins += o.wins;
        self.wasted_in_loss_sum += o.wasted_in_loss_sum;
    }

    fn avg_unique(&self) -> f64 {
        self.unique_healed_sum as f64 / self.battles.max(1) as f64
    }

    fn avg_heals(&self) -> f64 {
        self.heals_sum as f64 / self.battles.max(1) as f64
    }

    fn avg_hp(&self) -> f64 {
        self.hp_restored_sum as f64 / self.battles.max(1) as f64
    }

    fn win_rate(&self) -> f64 {
        self.wins as f64 / self.battles.max(1) as f64
    }

    /// Service-first Medical fitness: ZERO survival bonus; heavily rewards healing many
    /// unique allies, total HP restored, and team victory — while penalizing surviving
    /// a lost battle with unused medical supplies.
    fn fitness(&self) -> f64 {
        if self.battles == 0 {
            return -1e9;
        }
        let n = self.battles as f64;
        let uniq = self.unique_healed_sum as f64 / n;
        let heals = self.heals_sum as f64 / n;
        let hp = self.hp_restored_sum as f64 / n;
        let win = self.wins as f64 / n;
        let waste = self.wasted_in_loss_sum / n;
        22.0 * uniq + 8.0 * heals + 5.0 * hp + 45.0 * win - 4.0 * waste
    }
}

#[derive(Clone, Copy, Default)]
struct ValStats {
    games: u64,
    wins: u64,
    losses: u64,
    draws: u64,
    cand_log_uniq: u64,
    opp_log_uniq: u64,
    cand_log_deliv: u64,
    opp_log_deliv: u64,
    cand_med_uniq: u64,
    opp_med_uniq: u64,
    cand_med_hp: u64,
    opp_med_hp: u64,
}

impl ValStats {
    fn add(&mut self, o: Self) {
        self.games += o.games;
        self.wins += o.wins;
        self.losses += o.losses;
        self.draws += o.draws;
        self.cand_log_uniq += o.cand_log_uniq;
        self.opp_log_uniq += o.opp_log_uniq;
        self.cand_log_deliv += o.cand_log_deliv;
        self.opp_log_deliv += o.opp_log_deliv;
        self.cand_med_uniq += o.cand_med_uniq;
        self.opp_med_uniq += o.opp_med_uniq;
        self.cand_med_hp += o.cand_med_hp;
        self.opp_med_hp += o.opp_med_hp;
    }

    fn score(&self) -> f64 {
        if self.games == 0 {
            return -1e9;
        }
        let n = self.games as f64;
        let win_r = self.wins as f64 / n;
        let log_u = self.cand_log_uniq as f64 / n;
        let log_d = self.cand_log_deliv as f64 / n;
        let med_u = self.cand_med_uniq as f64 / n;
        let med_hp = self.cand_med_hp as f64 / n;
        90.0 * win_r + 12.0 * log_u + 2.5 * log_d + 14.0 * med_u + 3.0 * med_hp
    }
}

fn load_all_experiments() -> Result<Vec<ExperimentConfig>, String> {
    let raw = [
        include_str!("../../data/hybrid/experiments/experiment_a_baseline.json"),
        include_str!("../../data/hybrid/experiments/experiment_b_scarcity.json"),
        include_str!("../../data/hybrid/experiments/experiment_c_disruption.json"),
        include_str!("../../data/hybrid/experiments/experiment_d_delayed_services.json"),
        include_str!("../../data/hybrid/experiments/experiment_e_human_intervention.json"),
        include_str!("../../data/hybrid/experiments/experiment_f_incomplete_info.json"),
    ];
    raw.iter()
        .map(|s| serde_json::from_str::<ExperimentConfig>(s).map_err(|e| e.to_string()))
        .collect()
}

fn run_support_battle(
    base_cfg: &ExperimentConfig,
    seed: u64,
    v5: &Arc<MlpV3Policy>,
    log_pop: &[SupportPolicy],
    med_pop: &[SupportPolicy],
    log_assign: &[usize; 4],
    med_assign: &[usize; 4],
) -> ([LogStats; POP_SIZE], [MedStats; POP_SIZE]) {
    let mut cfg = base_cfg.clone();
    cfg.seed = seed;
    cfg.duration_ticks = 80;

    let model = load_groundsim_hybrid_metamodel().expect("metamodel");
    let mut scenario = load_groundsim_hybrid_scenario().expect("scenario");
    scenario.id = cfg.id.clone();
    scenario.seed = seed;
    scenario.tick_ms = cfg.tick_ms;
    scenario.duration_ticks = cfg.duration_ticks;
    apply_seeded_strategies(&mut scenario);

    let mut unit_sup = BTreeMap::new();
    for (i, id) in LOG_SLOTS.iter().enumerate() {
        unit_sup.insert((*id).to_owned(), log_pop[log_assign[i]].clone());
    }
    for (i, id) in MED_SLOTS.iter().enumerate() {
        unit_sup.insert((*id).to_owned(), med_pop[med_assign[i]].clone());
    }

    let engine = Krabmaga::new(model.autonomous(&scenario));
    let inner = TeamBehaviour::new(Doctrine::Mlp5, Doctrine::Mlp5).with_mlp5_policy(v5.clone());
    let behaviour = HybridGroundBehaviour::new(inner).with_unit_support_policies(unit_sup);
    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).expect("xmile");
    let bindings = load_groundsim_bindings().expect("bindings");
    let tracker = TrackingPub::default();
    let mut coord = HybridCoordinator::new(
        &model,
        scenario,
        engine,
        behaviour,
        HybridGroundRules::new(),
        tracker.clone(),
        sd,
        bindings,
        cfg,
        GroundHybridBridge,
        groundsim_non_negative_stocks(),
    )
    .expect("coordinator");
    let _ = coord.run_accelerated();

    let world = &coord.simulation.world;
    let mut r_alive = 0i64;
    let mut b_alive = 0i64;
    let mut r_sc = 0i64;
    let mut b_sc = 0i64;
    for e in world.entities.values() {
        if e.kind == "GroundUnit" {
            let team = e
                .properties
                .get("team")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sc = e
                .properties
                .get("score")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let alive = e.properties.get("destroyed").and_then(|v| v.as_bool()) != Some(true)
                && e.properties
                    .get("shield")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    > 0;
            if team == "red" {
                r_sc += sc;
                if alive {
                    r_alive += 1;
                }
            } else if team == "blue" {
                b_sc += sc;
                if alive {
                    b_alive += 1;
                }
            }
        }
    }
    let red_won = r_alive > b_alive || (r_alive == b_alive && r_sc > b_sc);
    let blue_won = b_alive > r_alive || (r_alive == b_alive && b_sc > r_sc);

    let t = tracker.0.lock().unwrap();
    let mut log_out = [LogStats::default(); POP_SIZE];
    for (i, id) in LOG_SLOTS.iter().enumerate() {
        let g = log_assign[i];
        let is_red = id.starts_with("red-");
        let won = if is_red { red_won } else { blue_won };
        let lost = if is_red { blue_won } else { red_won };
        let st = &mut log_out[g];
        st.battles += 1;
        if won {
            st.wins += 1;
        }
        st.unique_served_sum += t.log_targets.get(*id).map_or(0, |s| s.len() as u64);
        st.deliveries_sum += t.log_deliveries.get(*id).copied().unwrap_or(0);
        st.amount_sum += t.log_amount.get(*id).copied().unwrap_or(0);
        st.reloads_sum += t.log_reloads.get(*id).copied().unwrap_or(0);
        if lost
            && let Some(e) = world.entities.get(*id)
            && e.properties.get("destroyed").and_then(|v| v.as_bool()) != Some(true)
        {
            let unused: i64 = e.resources.values().sum();
            st.wasted_in_loss_sum += unused.max(0) as f64;
        }
    }

    let mut med_out = [MedStats::default(); POP_SIZE];
    for (i, id) in MED_SLOTS.iter().enumerate() {
        let g = med_assign[i];
        let is_red = id.starts_with("red-");
        let won = if is_red { red_won } else { blue_won };
        let lost = if is_red { blue_won } else { red_won };
        let st = &mut med_out[g];
        st.battles += 1;
        if won {
            st.wins += 1;
        }
        st.unique_healed_sum += t.med_targets.get(*id).map_or(0, |s| s.len() as u64);
        st.heals_sum += t.med_heals.get(*id).copied().unwrap_or(0);
        st.hp_restored_sum += t.med_hp_restored.get(*id).copied().unwrap_or(0);
        if lost
            && let Some(e) = world.entities.get(*id)
            && e.properties.get("destroyed").and_then(|v| v.as_bool()) != Some(true)
        {
            let unused = e.resources.get("medical_supplies").copied().unwrap_or(0);
            st.wasted_in_loss_sum += unused.max(0) as f64;
        }
    }
    (log_out, med_out)
}

#[allow(clippy::too_many_arguments)]
fn eval_vs_baseline(
    cfgs: &[ExperimentConfig],
    seeds: &[u64],
    v5: &Arc<MlpV3Policy>,
    cand_log: &SupportPolicy,
    cand_med: &SupportPolicy,
    base_log: &SupportPolicy,
    base_med: &SupportPolicy,
    threads: usize,
) -> ValStats {
    let mut jobs = Vec::new();
    for (i, &seed) in seeds.iter().enumerate() {
        let cfg = &cfgs[i % cfgs.len()];
        jobs.push((cfg, seed, true));
        jobs.push((cfg, seed, false));
    }
    let idx = Arc::new(Mutex::new(0usize));
    let total = Arc::new(Mutex::new(ValStats::default()));
    std::thread::scope(|s| {
        for _ in 0..threads.min(jobs.len().max(1)) {
            let idx = idx.clone();
            let total = total.clone();
            let jobs = &jobs;
            let v5 = v5.clone();
            s.spawn(move || {
                let mut local = ValStats::default();
                loop {
                    let j = {
                        let mut g = idx.lock().unwrap();
                        if *g >= jobs.len() {
                            break;
                        }
                        let cur = *g;
                        *g += 1;
                        cur
                    };
                    let (base_cfg, seed, cand_is_red) = jobs[j];
                    let mut cfg = base_cfg.clone();
                    cfg.seed = seed;
                    cfg.duration_ticks = 80;

                    let model = load_groundsim_hybrid_metamodel().expect("metamodel");
                    let mut scenario = load_groundsim_hybrid_scenario().expect("scenario");
                    scenario.id = cfg.id.clone();
                    scenario.seed = seed;
                    scenario.tick_ms = cfg.tick_ms;
                    scenario.duration_ticks = cfg.duration_ticks;
                    apply_seeded_strategies(&mut scenario);

                    let mut unit_sup = BTreeMap::new();
                    let (r_log, b_log) = if cand_is_red {
                        (cand_log, base_log)
                    } else {
                        (base_log, cand_log)
                    };
                    let (r_med, b_med) = if cand_is_red {
                        (cand_med, base_med)
                    } else {
                        (base_med, cand_med)
                    };
                    for id in ["red-log-1", "red-log-2"] {
                        unit_sup.insert(id.to_owned(), r_log.clone());
                    }
                    for id in ["blue-log-1", "blue-log-2"] {
                        unit_sup.insert(id.to_owned(), b_log.clone());
                    }
                    for id in ["red-med-1", "red-med-2"] {
                        unit_sup.insert(id.to_owned(), r_med.clone());
                    }
                    for id in ["blue-med-1", "blue-med-2"] {
                        unit_sup.insert(id.to_owned(), b_med.clone());
                    }

                    let engine = Krabmaga::new(model.autonomous(&scenario));
                    let inner = TeamBehaviour::new(Doctrine::Mlp5, Doctrine::Mlp5)
                        .with_mlp5_policy(v5.clone());
                    let behaviour =
                        HybridGroundBehaviour::new(inner).with_unit_support_policies(unit_sup);
                    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).expect("xmile");
                    let bindings = load_groundsim_bindings().expect("bindings");
                    let tracker = TrackingPub::default();
                    let mut coord = HybridCoordinator::new(
                        &model,
                        scenario,
                        engine,
                        behaviour,
                        HybridGroundRules::new(),
                        tracker.clone(),
                        sd,
                        bindings,
                        cfg,
                        GroundHybridBridge,
                        groundsim_non_negative_stocks(),
                    )
                    .expect("coord");
                    let _ = coord.run_accelerated();

                    let mut r_alive = 0i64;
                    let mut b_alive = 0i64;
                    let mut r_sc = 0i64;
                    let mut b_sc = 0i64;
                    for e in coord.simulation.world.entities.values() {
                        if e.kind == "GroundUnit" {
                            let team = e
                                .properties
                                .get("team")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let sc = e
                                .properties
                                .get("score")
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                            let alive = e.properties.get("destroyed").and_then(|v| v.as_bool())
                                != Some(true)
                                && e.properties
                                    .get("shield")
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(0)
                                    > 0;
                            if team == "red" {
                                r_sc += sc;
                                if alive {
                                    r_alive += 1;
                                }
                            } else if team == "blue" {
                                b_sc += sc;
                                if alive {
                                    b_alive += 1;
                                }
                            }
                        }
                    }
                    let t = tracker.0.lock().unwrap();
                    let team_log = |ids: [&str; 2]| -> (u64, u64) {
                        let mut uniq = BTreeSet::new();
                        let mut deliv = 0u64;
                        for id in ids {
                            if let Some(s) = t.log_targets.get(id) {
                                uniq.extend(s.iter().cloned());
                            }
                            deliv += t.log_deliveries.get(id).copied().unwrap_or(0);
                        }
                        (uniq.len() as u64, deliv)
                    };
                    let team_med = |ids: [&str; 2]| -> (u64, u64) {
                        let mut uniq = BTreeSet::new();
                        let mut hp = 0u64;
                        for id in ids {
                            if let Some(s) = t.med_targets.get(id) {
                                uniq.extend(s.iter().cloned());
                            }
                            hp += t.med_hp_restored.get(id).copied().unwrap_or(0);
                        }
                        (uniq.len() as u64, hp)
                    };
                    let (rlu, rld) = team_log(["red-log-1", "red-log-2"]);
                    let (blu, bld) = team_log(["blue-log-1", "blue-log-2"]);
                    let (rmu, rmh) = team_med(["red-med-1", "red-med-2"]);
                    let (bmu, bmh) = team_med(["blue-med-1", "blue-med-2"]);

                    let (ca, oa, cs, os, clu, olu, cld, old, cmu, omu, cmh, omh) = if cand_is_red {
                        (
                            r_alive, b_alive, r_sc, b_sc, rlu, blu, rld, bld, rmu, bmu, rmh, bmh,
                        )
                    } else {
                        (
                            b_alive, r_alive, b_sc, r_sc, blu, rlu, bld, rld, bmu, rmu, bmh, rmh,
                        )
                    };
                    local.games += 1;
                    local.cand_log_uniq += clu;
                    local.opp_log_uniq += olu;
                    local.cand_log_deliv += cld;
                    local.opp_log_deliv += old;
                    local.cand_med_uniq += cmu;
                    local.opp_med_uniq += omu;
                    local.cand_med_hp += cmh;
                    local.opp_med_hp += omh;
                    if ca > oa || (ca == oa && cs > os) {
                        local.wins += 1;
                    } else if oa > ca || (ca == oa && os > cs) {
                        local.losses += 1;
                    } else {
                        local.draws += 1;
                    }
                }
                total.lock().unwrap().add(local);
            });
        }
    });
    *total.lock().unwrap()
}

fn mutate_vec(base: &[f64], rel_sigma: f64, rng: &mut Rng) -> Vec<f64> {
    base.iter()
        .map(|&x| {
            let scale = x.abs().max(1.0) * rel_sigma;
            x + rng.normal() * scale
        })
        .collect()
}

fn cross_mutate_vec(a: &[f64], b: &[f64], rel_sigma: f64, rng: &mut Rng) -> Vec<f64> {
    a.iter()
        .zip(b.iter())
        .map(|(&xa, &xb)| {
            let pick = if rng.next_u64() & 1 == 0 { xa } else { xb };
            let scale = pick.abs().max(1.0) * rel_sigma;
            pick + rng.normal() * scale
        })
        .collect()
}

fn option(name: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == name {
            return args.next();
        }
    }
    None
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let gens: usize = option("--gens").and_then(|s| s.parse().ok()).unwrap_or(200);
    let battles_per_gen: usize = option("--battles")
        .and_then(|s| s.parse().ok())
        .unwrap_or(18);
    let val_every: usize = option("--val-every")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let threads: usize = option("--threads")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        });
    let log_out = option("--log-out").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/log-v4-policy.json")
    });
    let med_out = option("--med-out").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/med-v4-policy.json")
    });

    let v5: Arc<MlpV3Policy> = Arc::new(serde_json::from_str(include_str!(
        "../../data/mlp5-policy.json"
    ))?);
    let cfgs = load_all_experiments()?;
    let base_log = LogV4Policy::load_default();
    let base_med = MedV4Policy::load_default();
    let base_log_sup = base_log.to_support_policy();
    let base_med_sup = base_med.to_support_policy();

    let mut rng = Rng::new(20_260_606);
    let mut log_genomes: Vec<Vec<f64>> = Vec::with_capacity(POP_SIZE);
    let mut med_genomes: Vec<Vec<f64>> = Vec::with_capacity(POP_SIZE);
    log_genomes.push(base_log.to_flat());
    med_genomes.push(base_med.to_flat());
    for i in 1..POP_SIZE {
        let s = if i <= 5 { 0.12 } else { 0.25 };
        log_genomes.push(mutate_vec(&base_log.to_flat(), s, &mut rng));
        med_genomes.push(mutate_vec(&base_med.to_flat(), s, &mut rng));
    }

    let val_seeds: Vec<u64> = (700..709).collect(); // 9 seeds x 2 mirrored = 18 games across A-F
    let start = Instant::now();
    println!(
        "=== GroundSim 2.0 Service-First Support Co-Evolution -> Log V4 & Med V4 ===\n\
         Scenarios: A-F | Fighters: MLP V5 vs MLP V5 | Pop: {POP_SIZE} Log + {POP_SIZE} Med | Gens: {gens} | Battles/gen: {battles_per_gen} | Threads: {threads}\n"
    );

    let base_val = eval_vs_baseline(
        &cfgs,
        &val_seeds,
        &v5,
        &base_log_sup,
        &base_med_sup,
        &base_log_sup,
        &base_med_sup,
        threads,
    );
    let mut best_log_flat = base_log.to_flat();
    let mut best_med_flat = base_med.to_flat();
    let mut best_val_score = base_val.score();
    println!(
        "Baseline (Log/Med vs Baseline, {} games): W={} L={} D={} | Log uniq={:.2} deliv={:.1} | Med uniq={:.2} hp={:.1} | score={:.1}\n",
        base_val.games,
        base_val.wins,
        base_val.losses,
        base_val.draws,
        base_val.cand_log_uniq as f64 / base_val.games as f64,
        base_val.cand_log_deliv as f64 / base_val.games as f64,
        base_val.cand_med_uniq as f64 / base_val.games as f64,
        base_val.cand_med_hp as f64 / base_val.games as f64,
        best_val_score,
    );

    for g in 1..=gens {
        let log_pols: Vec<SupportPolicy> = log_genomes
            .iter()
            .map(|w| LogV4Policy::from_flat(w).expect("log").to_support_policy())
            .collect();
        let med_pols: Vec<SupportPolicy> = med_genomes
            .iter()
            .map(|w| MedV4Policy::from_flat(w).expect("med").to_support_policy())
            .collect();

        // Schedule battles so every Log & Med genome gets balanced slots across Red/Blue and A-F.
        let mut schedule: Vec<(usize, u64, [usize; 4], [usize; 4])> =
            Vec::with_capacity(battles_per_gen);
        let mut log_order: Vec<usize> = (0..POP_SIZE).collect();
        let mut med_order: Vec<usize> = (0..POP_SIZE).collect();
        for b in 0..battles_per_gen {
            if b % 3 == 0 {
                rng.shuffle(&mut log_order);
                rng.shuffle(&mut med_order);
            }
            let off = (b % 3) * 4;
            let la = [
                log_order[off],
                log_order[off + 1],
                log_order[off + 2],
                log_order[off + 3],
            ];
            let ma = [
                med_order[off],
                med_order[off + 1],
                med_order[off + 2],
                med_order[off + 3],
            ];
            let cfg_idx = (g * battles_per_gen + b) % cfgs.len();
            let seed = 3000 + (g as u64) * 100 + (b as u64);
            schedule.push((cfg_idx, seed, la, ma));
        }

        let job_idx = Arc::new(Mutex::new(0usize));
        let gen_log = Arc::new(Mutex::new([LogStats::default(); POP_SIZE]));
        let gen_med = Arc::new(Mutex::new([MedStats::default(); POP_SIZE]));
        std::thread::scope(|s| {
            for _ in 0..threads.min(battles_per_gen.max(1)) {
                let job_idx = job_idx.clone();
                let gen_log = gen_log.clone();
                let gen_med = gen_med.clone();
                let schedule = &schedule;
                let cfgs = &cfgs;
                let v5 = v5.clone();
                let log_pols = &log_pols;
                let med_pols = &med_pols;
                s.spawn(move || {
                    let mut ll = [LogStats::default(); POP_SIZE];
                    let mut lm = [MedStats::default(); POP_SIZE];
                    loop {
                        let k = {
                            let mut idx = job_idx.lock().unwrap();
                            if *idx >= schedule.len() {
                                break;
                            }
                            let cur = *idx;
                            *idx += 1;
                            cur
                        };
                        let (ci, seed, ref la, ref ma) = schedule[k];
                        let (rl, rm) =
                            run_support_battle(&cfgs[ci], seed, &v5, log_pols, med_pols, la, ma);
                        for i in 0..POP_SIZE {
                            ll[i].add(rl[i]);
                            lm[i].add(rm[i]);
                        }
                    }
                    let mut gl = gen_log.lock().unwrap();
                    let mut gm = gen_med.lock().unwrap();
                    for i in 0..POP_SIZE {
                        gl[i].add(ll[i]);
                        gm[i].add(lm[i]);
                    }
                });
            }
        });

        let lstats = *gen_log.lock().unwrap();
        let mstats = *gen_med.lock().unwrap();
        let mut lrank: Vec<(usize, f64)> =
            (0..POP_SIZE).map(|i| (i, lstats[i].fitness())).collect();
        let mut mrank: Vec<(usize, f64)> =
            (0..POP_SIZE).map(|i| (i, mstats[i].fitness())).collect();
        lrank.sort_by(|a, b| b.1.total_cmp(&a.1));
        mrank.sort_by(|a, b| b.1.total_cmp(&a.1));

        let lt = lrank[0].0;
        let mt = mrank[0].0;
        if g == 1 || g % 10 == 0 || g % val_every == 0 || g == gens {
            println!(
                "Gen {g:03}/{gens:03} | Log #{lt:02}: uniq={:.2} deliv={:.1} win={:.0}% fit={:.1} | Med #{mt:02}: uniq={:.2} heals={:.1} hp={:.1} win={:.0}% fit={:.1} ({:.1}s)",
                lstats[lt].avg_unique(),
                lstats[lt].avg_deliveries(),
                lstats[lt].win_rate() * 100.0,
                lrank[0].1,
                mstats[mt].avg_unique(),
                mstats[mt].avg_heals(),
                mstats[mt].avg_hp(),
                mstats[mt].win_rate() * 100.0,
                mrank[0].1,
                start.elapsed().as_secs_f64()
            );
        }

        if g % val_every == 0 || g == gens {
            let cand_log_pol = LogV4Policy::from_flat(&log_genomes[lt])?;
            let cand_med_pol = MedV4Policy::from_flat(&med_genomes[mt])?;
            let v = eval_vs_baseline(
                &cfgs,
                &val_seeds,
                &v5,
                &cand_log_pol.to_support_policy(),
                &cand_med_pol.to_support_policy(),
                &base_log_sup,
                &base_med_sup,
                threads,
            );
            let vs = v.score();
            let marker = if vs > best_val_score {
                best_val_score = vs;
                best_log_flat = log_genomes[lt].clone();
                best_med_flat = med_genomes[mt].clone();
                let _ = fs::write(&log_out, serde_json::to_string_pretty(&cand_log_pol)?);
                let _ = fs::write(&med_out, serde_json::to_string_pretty(&cand_med_pol)?);
                " *NEW BEST SAVED*"
            } else {
                ""
            };
            println!(
                "   -> Val vs Baseline ({}g): W={} L={} D={} | Log uniq {:.2}/{:.2} deliv {:.1}/{:.1} | Med uniq {:.2}/{:.2} hp {:.1}/{:.1} | score={:.1}{marker}",
                v.games,
                v.wins,
                v.losses,
                v.draws,
                v.cand_log_uniq as f64 / v.games as f64,
                v.opp_log_uniq as f64 / v.games as f64,
                v.cand_log_deliv as f64 / v.games as f64,
                v.opp_log_deliv as f64 / v.games as f64,
                v.cand_med_uniq as f64 / v.games as f64,
                v.opp_med_uniq as f64 / v.games as f64,
                v.cand_med_hp as f64 / v.games as f64,
                v.opp_med_hp as f64 / v.games as f64,
                vs,
            );
        }

        // Cyclic cosine mutation schedule across 200 generations
        let phase = ((g % 50) as f64 / 50.0) * std::f64::consts::TAU;
        let cool = 1.0 - 0.50 * (g as f64 / gens.max(1) as f64);
        let sigma = (0.04 + 0.14 * (0.5 * (1.0 + phase.cos()))) * cool;

        let mut next_log = Vec::with_capacity(POP_SIZE);
        for &(idx, _) in lrank.iter().take(3) {
            next_log.push(log_genomes[idx].clone());
        }
        next_log.push(best_log_flat.clone());
        while next_log.len() < POP_SIZE {
            let p1 = lrank[(rng.next_u64() as usize) % 5].0;
            let p2 = lrank[(rng.next_u64() as usize) % 5].0;
            next_log.push(cross_mutate_vec(
                &log_genomes[p1],
                &log_genomes[p2],
                sigma,
                &mut rng,
            ));
        }
        log_genomes = next_log;

        let mut next_med = Vec::with_capacity(POP_SIZE);
        for &(idx, _) in mrank.iter().take(3) {
            next_med.push(med_genomes[idx].clone());
        }
        next_med.push(best_med_flat.clone());
        while next_med.len() < POP_SIZE {
            let p1 = mrank[(rng.next_u64() as usize) % 5].0;
            let p2 = mrank[(rng.next_u64() as usize) % 5].0;
            next_med.push(cross_mutate_vec(
                &med_genomes[p1],
                &med_genomes[p2],
                sigma,
                &mut rng,
            ));
        }
        med_genomes = next_med;
    }

    let final_log = LogV4Policy::from_flat(&best_log_flat)?;
    let final_med = MedV4Policy::from_flat(&best_med_flat)?;
    let final_seeds: Vec<u64> = (800..812).collect(); // 24 mirrored unseen games across A-F
    let fv = eval_vs_baseline(
        &cfgs,
        &final_seeds,
        &v5,
        &final_log.to_support_policy(),
        &final_med.to_support_policy(),
        &base_log_sup,
        &base_med_sup,
        threads,
    );

    println!("\n=== FINAL LOG V4 & MED V4 VALIDATION (24 unseen mirrored games across A-F) ===");
    println!(
        "  Record: W={} L={} D={} ({:.1}%)",
        fv.wins,
        fv.losses,
        fv.draws,
        (fv.wins as f64 / fv.games as f64) * 100.0,
    );
    println!(
        "  Log V4 vs Base: unique units served/game {:.2} vs {:.2} | deliveries/game {:.1} vs {:.1}",
        fv.cand_log_uniq as f64 / fv.games as f64,
        fv.opp_log_uniq as f64 / fv.games as f64,
        fv.cand_log_deliv as f64 / fv.games as f64,
        fv.opp_log_deliv as f64 / fv.games as f64,
    );
    println!(
        "  Med V4 vs Base: unique units healed/game {:.2} vs {:.2} | HP restored/game {:.1} vs {:.1}",
        fv.cand_med_uniq as f64 / fv.games as f64,
        fv.opp_med_uniq as f64 / fv.games as f64,
        fv.cand_med_hp as f64 / fv.games as f64,
        fv.opp_med_hp as f64 / fv.games as f64,
    );

    fs::write(&log_out, serde_json::to_string_pretty(&final_log)?)?;
    fs::write(&med_out, serde_json::to_string_pretty(&final_med)?)?;
    println!(
        "\nSaved Log V4 -> {} and Med V4 -> {}",
        log_out.display(),
        med_out.display()
    );
    Ok(())
}
