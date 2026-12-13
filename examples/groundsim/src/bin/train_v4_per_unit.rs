//! Per-Unit Evolutionary Survival Trainer — derives `MLP V5` (`mlp5-policy.json`) from `MLP V4`.
//!
//! Every single `GroundUnit` (`red-1..red-10`, `blue-1..blue-10`) is assigned its OWN
//! dedicated neural network genome (20 distinct agents per battle), and each support unit
//! (`red-log-1..2`, `blue-log-1..2`, `red-med-1..2`, `blue-med-1..2`) gets its own
//! dedicated `SupportPolicy` instance.
//!
//! Across multi-generation tournaments over diverse experiments (Baseline, Scarcity,
//! Disruption, Delayed Services) and shuffled unit slots/teams, each individual unit's
//! survival rate, remaining HP, and battle outcome are tracked. The highest-surviving
//! battle-tested agents breed the next generation, and the top survivor is validated
//! head-to-head against V4, V3, and V2 and saved as `examples/groundsim/data/mlp5-policy.json`.

use std::collections::BTreeMap;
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
        GroundHybridBridge, HybridGroundBehaviour, HybridGroundRules, SupportPolicy,
        apply_seeded_strategies, build_groundsim_hybrid, groundsim_non_negative_stocks,
        load_groundsim_bindings, load_groundsim_hybrid_metamodel, load_groundsim_hybrid_scenario,
        load_groundsim_xmile,
    },
    mlp::{MlpV2Policy, MlpV3Policy},
};

#[derive(Clone, Default)]
struct NoopPub;
impl Publisher for NoopPub {
    fn publish(&mut self, _event: &Event) -> Result<(), String> {
        Ok(())
    }
}

const POP_SIZE: usize = 20;
const UNIT_SLOTS: [&str; POP_SIZE] = [
    "red-1", "red-2", "red-3", "red-4", "red-5", "red-6", "red-7", "red-8", "red-9", "red-10",
    "blue-1", "blue-2", "blue-3", "blue-4", "blue-5", "blue-6", "blue-7", "blue-8", "blue-9",
    "blue-10",
];
const SUPPORT_SLOTS: [&str; 8] = [
    "red-log-1",
    "red-log-2",
    "blue-log-1",
    "blue-log-2",
    "red-med-1",
    "red-med-2",
    "blue-med-1",
    "blue-med-2",
];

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

#[derive(Clone, Copy, Default)]
struct AgentStats {
    battles: u64,
    survived: u64,
    combat_survived: u64,
    hp_sum: f64,
    unit_score_sum: f64,
    wins: u64,
    draws: u64,
    score_diff_sum: f64,
}

impl AgentStats {
    fn add(&mut self, other: Self) {
        self.battles += other.battles;
        self.survived += other.survived;
        self.combat_survived += other.combat_survived;
        self.hp_sum += other.hp_sum;
        self.unit_score_sum += other.unit_score_sum;
        self.wins += other.wins;
        self.draws += other.draws;
        self.score_diff_sum += other.score_diff_sum;
    }

    fn survival_rate(&self) -> f64 {
        if self.battles == 0 {
            0.0
        } else {
            self.survived as f64 / self.battles as f64
        }
    }

    fn win_rate(&self) -> f64 {
        if self.battles == 0 {
            0.0
        } else {
            self.wins as f64 / self.battles as f64
        }
    }

    fn avg_hp(&self) -> f64 {
        if self.battles == 0 {
            0.0
        } else {
            self.hp_sum / self.battles as f64
        }
    }

    /// Anti-pacifism survival fitness: rewards winning + surviving AFTER actually engaging in combat
    /// (`unit_score > 0`), while explicitly penalizing passive draws/stalemates.
    fn fitness(&self) -> f64 {
        if self.battles == 0 {
            return -1e9;
        }
        let n = self.battles as f64;
        let combat_surv = self.combat_survived as f64 / n;
        let hp = self.hp_sum / (n * 8.0);
        let win = self.wins as f64 / n;
        let draw = self.draws as f64 / n;
        let unit_sc = (self.unit_score_sum / n).clamp(0.0, 25.0);
        let sdiff = (self.score_diff_sum / n).clamp(-40.0, 40.0);
        120.0 * win + 75.0 * combat_surv + 20.0 * hp + 2.5 * unit_sc + 0.5 * sdiff - 40.0 * draw
    }
}

#[derive(Clone, Copy, Default)]
struct MatchupStats {
    games: u64,
    wins: u64,
    losses: u64,
    draws: u64,
    cand_alive_sum: u64,
    opp_alive_sum: u64,
    cand_score_sum: i64,
    opp_score_sum: i64,
}

impl MatchupStats {
    fn add(&mut self, o: Self) {
        self.games += o.games;
        self.wins += o.wins;
        self.losses += o.losses;
        self.draws += o.draws;
        self.cand_alive_sum += o.cand_alive_sum;
        self.opp_alive_sum += o.opp_alive_sum;
        self.cand_score_sum += o.cand_score_sum;
        self.opp_score_sum += o.opp_score_sum;
    }

    fn win_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f64 / self.games as f64
        }
    }

    fn survival_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.cand_alive_sum as f64 / (self.games as f64 * 10.0)
        }
    }
}

fn load_experiments(filter: &str) -> Result<Vec<ExperimentConfig>, String> {
    let all: [(&str, &str); 6] = [
        (
            "a",
            include_str!("../../data/hybrid/experiments/experiment_a_baseline.json"),
        ),
        (
            "b",
            include_str!("../../data/hybrid/experiments/experiment_b_scarcity.json"),
        ),
        (
            "c",
            include_str!("../../data/hybrid/experiments/experiment_c_disruption.json"),
        ),
        (
            "d",
            include_str!("../../data/hybrid/experiments/experiment_d_delayed_services.json"),
        ),
        (
            "e",
            include_str!("../../data/hybrid/experiments/experiment_e_human_intervention.json"),
        ),
        (
            "f",
            include_str!("../../data/hybrid/experiments/experiment_f_incomplete_info.json"),
        ),
    ];
    let wanted: Vec<String> = filter
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = Vec::new();
    for (key, raw) in all {
        if wanted.iter().any(|w| w == key) {
            out.push(serde_json::from_str::<ExperimentConfig>(raw).map_err(|e| e.to_string())?);
        }
    }
    if out.is_empty() {
        return Err(format!(
            "no valid scenarios matched '{filter}' (expected comma-separated a..f)"
        ));
    }
    Ok(out)
}

/// Run a single 50x25 hybrid battle where EVERY unit has its own dedicated neural agent.
fn run_per_unit_battle(
    base_cfg: &ExperimentConfig,
    seed: u64,
    pop: &[Arc<MlpV3Policy>],
    slot_to_genome: &[usize; POP_SIZE],
    support_pols: &[SupportPolicy; 8],
) -> [AgentStats; POP_SIZE] {
    let mut cfg = base_cfg.clone();
    cfg.seed = seed;
    cfg.duration_ticks = 60;

    let model = load_groundsim_hybrid_metamodel().expect("metamodel");
    let mut scenario = load_groundsim_hybrid_scenario().expect("scenario");
    scenario.id = cfg.id.clone();
    scenario.seed = seed;
    scenario.tick_ms = cfg.tick_ms;
    scenario.duration_ticks = cfg.duration_ticks;
    apply_seeded_strategies(&mut scenario);

    let mut unit_map = BTreeMap::new();
    for (slot_idx, unit_id) in UNIT_SLOTS.iter().enumerate() {
        unit_map.insert((*unit_id).to_owned(), pop[slot_to_genome[slot_idx]].clone());
    }
    let mut sup_map = BTreeMap::new();
    for (i, sup_id) in SUPPORT_SLOTS.iter().enumerate() {
        sup_map.insert((*sup_id).to_owned(), support_pols[i].clone());
    }

    let engine = Krabmaga::new(model.autonomous(&scenario));
    let inner = TeamBehaviour::new(Doctrine::Mlp3, Doctrine::Mlp3).with_unit_mlp_policies(unit_map);
    let behaviour = HybridGroundBehaviour::new(inner).with_unit_support_policies(sup_map);
    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).expect("xmile");
    let bindings = load_groundsim_bindings().expect("bindings");
    let mut coord = HybridCoordinator::new(
        &model,
        scenario,
        engine,
        behaviour,
        HybridGroundRules::new(),
        NoopPub,
        sd,
        bindings,
        cfg,
        GroundHybridBridge,
        groundsim_non_negative_stocks(),
    )
    .expect("coordinator");
    let _ = coord.run_accelerated();

    let world = &coord.simulation.world;
    let mut red_score = 0i64;
    let mut blue_score = 0i64;
    let mut red_alive = 0i64;
    let mut blue_alive = 0i64;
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
                red_score += sc;
                if alive {
                    red_alive += 1;
                }
            } else if team == "blue" {
                blue_score += sc;
                if alive {
                    blue_alive += 1;
                }
            }
        }
    }

    let red_won = red_alive > blue_alive || (red_alive == blue_alive && red_score > blue_score);
    let blue_won = blue_alive > red_alive || (blue_alive == red_alive && blue_score > red_score);

    let mut out = [AgentStats::default(); POP_SIZE];
    for (slot_idx, unit_id) in UNIT_SLOTS.iter().enumerate() {
        let g = slot_to_genome[slot_idx];
        let is_red = unit_id.starts_with("red-");
        let (alive, sh, u_score) = world
            .entities
            .get(*unit_id)
            .map(|e| {
                let dead = e.properties.get("destroyed").and_then(|v| v.as_bool()) == Some(true);
                let sh = e
                    .properties
                    .get("shield")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let sc = e
                    .properties
                    .get("score")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                (!dead && sh > 0, sh, sc)
            })
            .unwrap_or((false, 0, 0));

        let (won, draw, sdiff) = if is_red {
            (
                red_won,
                !red_won && !blue_won,
                (red_score - blue_score) as f64,
            )
        } else {
            (
                blue_won,
                !red_won && !blue_won,
                (blue_score - red_score) as f64,
            )
        };

        let st = &mut out[g];
        st.battles += 1;
        if alive {
            st.survived += 1;
            if u_score > 0 {
                st.combat_survived += 1;
            }
        }
        st.hp_sum += sh.max(0) as f64;
        st.unit_score_sum += u_score.max(0) as f64;
        if won {
            st.wins += 1;
        } else if draw {
            st.draws += 1;
        }
        st.score_diff_sum += sdiff;
    }
    out
}

/// Evaluate a candidate V4 policy head-to-head against V3 or V2 over mirrored games.
#[allow(clippy::too_many_arguments)]
fn eval_head_to_head(
    cfgs: &[ExperimentConfig],
    seeds: &[u64],
    cand: &Arc<MlpV3Policy>,
    opp_doc: Doctrine,
    v4: &Arc<MlpV3Policy>,
    v3: &Arc<MlpV3Policy>,
    v2: &Arc<MlpV2Policy>,
    threads: usize,
) -> MatchupStats {
    let mut jobs = Vec::new();
    for (i, &seed) in seeds.iter().enumerate() {
        let cfg = &cfgs[i % cfgs.len()];
        jobs.push((cfg, seed, true));
        jobs.push((cfg, seed, false));
    }
    let idx = Arc::new(Mutex::new(0usize));
    let total = Arc::new(Mutex::new(MatchupStats::default()));
    std::thread::scope(|s| {
        for _ in 0..threads.min(jobs.len().max(1)) {
            let idx = idx.clone();
            let total = total.clone();
            let jobs = &jobs;
            let cand = cand.clone();
            let v4 = v4.clone();
            let v3 = v3.clone();
            let v2 = v2.clone();
            s.spawn(move || {
                let mut local = MatchupStats::default();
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
                    cfg.duration_ticks = 60;

                    let (red_d, blue_d) = if cand_is_red {
                        (Doctrine::Mlp5, opp_doc)
                    } else {
                        (opp_doc, Doctrine::Mlp5)
                    };
                    let inner = TeamBehaviour::new(red_d, blue_d)
                        .with_mlp2_policy(v2.clone())
                        .with_mlp3_policy(v3.clone())
                        .with_mlp4_policy(v4.clone())
                        .with_mlp5_policy(cand.clone());
                    let mut coord = build_groundsim_hybrid(cfg, inner, NoopPub).expect("coord");
                    let _ = coord.run_accelerated();

                    let mut r_alive = 0u64;
                    let mut b_alive = 0u64;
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
                    let (ca, oa, cs, os) = if cand_is_red {
                        (r_alive, b_alive, r_sc, b_sc)
                    } else {
                        (b_alive, r_alive, b_sc, r_sc)
                    };
                    local.games += 1;
                    local.cand_alive_sum += ca;
                    local.opp_alive_sum += oa;
                    local.cand_score_sum += cs;
                    local.opp_score_sum += os;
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

fn mutate_genome(base: &[f32], sigma: f32, rng: &mut Rng) -> Vec<f32> {
    base.iter()
        .map(|&w| w + (rng.normal() as f32) * sigma)
        .collect()
}

fn crossover_and_mutate(a: &[f32], b: &[f32], sigma: f32, rng: &mut Rng) -> Vec<f32> {
    a.iter()
        .zip(b.iter())
        .map(|(&wa, &wb)| {
            let pick = if rng.next_u64() & 1 == 0 { wa } else { wb };
            pick + (rng.normal() as f32) * sigma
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
    let gens: usize = option("--gens").and_then(|s| s.parse().ok()).unwrap_or(14);
    let battles_per_gen: usize = option("--battles")
        .and_then(|s| s.parse().ok())
        .unwrap_or(16);
    let val_every: usize = option("--val-every")
        .and_then(|s| s.parse().ok())
        .unwrap_or(if gens >= 100 { 25 } else { 2 });
    let threads: usize = option("--threads")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        });
    let out_path = option("--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/mlp5-policy.json"));
    let warm_start_path = option("--warm-start");
    let scenarios_arg = option("--scenarios").unwrap_or_else(|| "a,b,c,d".into());

    let v4_base: MlpV3Policy = serde_json::from_str(include_str!("../../data/mlp4-policy.json"))?;
    let v3_base: MlpV3Policy = serde_json::from_str(include_str!("../../data/mlp3-policy.json"))?;
    let v2_base: MlpV2Policy = serde_json::from_str(include_str!("../../data/mlp2-policy.json"))?;
    let seed_policy: MlpV3Policy = if let Some(ref p) = warm_start_path {
        serde_json::from_str(&fs::read_to_string(p)?)?
    } else {
        v4_base.clone()
    };
    let v4_arc = Arc::new(v4_base.clone());
    let v3_arc = Arc::new(v3_base.clone());
    let v2_arc = Arc::new(v2_base);
    let cfgs = load_experiments(&scenarios_arg)?;
    let base_support = SupportPolicy::load_default();
    let support_pols: [SupportPolicy; 8] = std::array::from_fn(|_| base_support.clone());

    let mut rng = Rng::new(20_260_505);
    let base_flat = seed_policy.to_flat();
    let mut genomes: Vec<Vec<f32>> = Vec::with_capacity(POP_SIZE);
    genomes.push(base_flat.clone()); // Slot 0 = warm-start anchor
    genomes.push(v3_base.to_flat()); // Slot 1 = V3 diversity anchor
    for i in 2..POP_SIZE {
        let sigma = if i <= 8 { 0.04 } else { 0.09 };
        genomes.push(mutate_genome(&base_flat, sigma, &mut rng));
    }

    let val_seeds: Vec<u64> = (500..508).collect(); // 8 seeds x 2 mirrored = 16 games each
    let start = Instant::now();
    println!(
        "=== GroundSim 2.0 Per-Unit Survival Evolutionary Trainer -> {} ===\n\
         Scenarios: [{scenarios_arg}] | Population: {POP_SIZE} distinct per-unit neural agents | Gens: {gens} | Battles/gen: {battles_per_gen} | Val every: {val_every} | Threads: {threads}\n",
        out_path.display()
    );

    let seed_arc = Arc::new(seed_policy);
    let base_v4 = eval_head_to_head(
        &cfgs,
        &val_seeds,
        &seed_arc,
        Doctrine::Mlp4,
        &v4_arc,
        &v3_arc,
        &v2_arc,
        threads,
    );
    let base_v3 = eval_head_to_head(
        &cfgs,
        &val_seeds,
        &seed_arc,
        Doctrine::Mlp3,
        &v4_arc,
        &v3_arc,
        &v2_arc,
        threads,
    );
    let base_surv = 0.5 * (base_v4.survival_rate() + base_v3.survival_rate());
    let base_win = 0.5 * (base_v4.win_rate() + base_v3.win_rate());
    let base_draw = 0.5
        * ((base_v4.draws as f64 / base_v4.games.max(1) as f64)
            + (base_v3.draws as f64 / base_v3.games.max(1) as f64));
    let mut best_overall_flat = base_flat.clone();
    let mut best_overall_val_score = 140.0 * base_win + 60.0 * base_surv - 45.0 * base_draw;
    println!(
        "Baseline warm-start vs V4: W={} L={} D={} ({:.1}%, surv {:.1}%/{:.1}%) | vs V3: W={} L={} D={} ({:.1}%, surv {:.1}%/{:.1}%) | val_score={:.1}\n",
        base_v4.wins,
        base_v4.losses,
        base_v4.draws,
        base_v4.win_rate() * 100.0,
        base_v4.survival_rate() * 100.0,
        (base_v4.opp_alive_sum as f64 / (base_v4.games as f64 * 10.0)) * 100.0,
        base_v3.wins,
        base_v3.losses,
        base_v3.draws,
        base_v3.win_rate() * 100.0,
        base_v3.survival_rate() * 100.0,
        (base_v3.opp_alive_sum as f64 / (base_v3.games as f64 * 10.0)) * 100.0,
        best_overall_val_score,
    );

    for g in 1..=gens {
        let pop_arcs: Vec<Arc<MlpV3Policy>> = genomes
            .iter()
            .map(|w| Arc::new(MlpV3Policy::from_flat(w).expect("valid genome")))
            .collect();

        // Build battle schedule with shuffled unit-slot assignments so every agent is tested
        // across Red/Blue, offensive/defensive roles, and all 4 experiment conditions.
        let mut schedule: Vec<(usize, u64, [usize; POP_SIZE])> =
            Vec::with_capacity(battles_per_gen);
        for b in 0..battles_per_gen {
            let mut perm: [usize; POP_SIZE] = std::array::from_fn(|i| i);
            rng.shuffle(&mut perm);
            let cfg_idx = (g * battles_per_gen + b) % cfgs.len();
            let seed = 1000 + (g as u64) * 100 + (b as u64);
            schedule.push((cfg_idx, seed, perm));
        }

        let job_idx = Arc::new(Mutex::new(0usize));
        let gen_stats = Arc::new(Mutex::new([AgentStats::default(); POP_SIZE]));
        std::thread::scope(|s| {
            for _ in 0..threads.min(battles_per_gen.max(1)) {
                let job_idx = job_idx.clone();
                let gen_stats = gen_stats.clone();
                let schedule = &schedule;
                let cfgs = &cfgs;
                let pop_arcs = &pop_arcs;
                let support_pols = &support_pols;
                s.spawn(move || {
                    let mut local = [AgentStats::default(); POP_SIZE];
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
                        let (cfg_idx, seed, ref perm) = schedule[k];
                        let res =
                            run_per_unit_battle(&cfgs[cfg_idx], seed, pop_arcs, perm, support_pols);
                        for i in 0..POP_SIZE {
                            local[i].add(res[i]);
                        }
                    }
                    let mut guard = gen_stats.lock().unwrap();
                    for i in 0..POP_SIZE {
                        guard[i].add(local[i]);
                    }
                });
            }
        });

        let stats = *gen_stats.lock().unwrap();
        let mut ranked: Vec<(usize, f64)> =
            (0..POP_SIZE).map(|i| (i, stats[i].fitness())).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

        let top_idx = ranked[0].0;
        let top_st = stats[top_idx];
        let avg_surv: f64 =
            stats.iter().map(AgentStats::survival_rate).sum::<f64>() / POP_SIZE as f64;
        if g == 1 || g % 10 == 0 || g % val_every == 0 || g == gens {
            println!(
                "Gen {g:04}/{gens:04} | Top survivor #{top_idx:02}: surv={:.1}% hp={:.2}/8 win={:.1}% fit={:.1} | Pop avg surv={:.1}% ({:.1}s)",
                top_st.survival_rate() * 100.0,
                top_st.avg_hp(),
                top_st.win_rate() * 100.0,
                ranked[0].1,
                avg_surv * 100.0,
                start.elapsed().as_secs_f64()
            );
        }

        // Validate top survivor periodically against BOTH V4 and V3, saving live checkpoints.
        if g % val_every == 0 || g == gens {
            let cand_arc = Arc::new(MlpV3Policy::from_flat(&genomes[top_idx])?);
            let vs_v4 = eval_head_to_head(
                &cfgs,
                &val_seeds,
                &cand_arc,
                Doctrine::Mlp4,
                &v4_arc,
                &v3_arc,
                &v2_arc,
                threads,
            );
            let vs_v3 = eval_head_to_head(
                &cfgs,
                &val_seeds,
                &cand_arc,
                Doctrine::Mlp3,
                &v4_arc,
                &v3_arc,
                &v2_arc,
                threads,
            );
            let combined_surv = 0.5 * (vs_v4.survival_rate() + vs_v3.survival_rate());
            let combined_win = 0.5 * (vs_v4.win_rate() + vs_v3.win_rate());
            let combined_draw = 0.5
                * ((vs_v4.draws as f64 / vs_v4.games.max(1) as f64)
                    + (vs_v3.draws as f64 / vs_v3.games.max(1) as f64));
            let val_score = 140.0 * combined_win + 60.0 * combined_surv - 45.0 * combined_draw;
            let marker = if val_score > best_overall_val_score {
                best_overall_val_score = val_score;
                best_overall_flat = genomes[top_idx].clone();
                if let Some(parent) = out_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Ok(pol) = MlpV3Policy::from_flat(&best_overall_flat)
                    && let Ok(json_str) = serde_json::to_string_pretty(&pol)
                {
                    let _ = fs::write(&out_path, json_str);
                }
                " *NEW BEST SAVED*"
            } else {
                ""
            };
            println!(
                "   -> Held-out vs V4: W={} L={} D={} ({:.1}%, surv {:.1}%/{:.1}%) | vs V3: W={} L={} D={} ({:.1}%, surv {:.1}%/{:.1}%){marker}",
                vs_v4.wins,
                vs_v4.losses,
                vs_v4.draws,
                vs_v4.win_rate() * 100.0,
                vs_v4.survival_rate() * 100.0,
                (vs_v4.opp_alive_sum as f64 / (vs_v4.games as f64 * 10.0)) * 100.0,
                vs_v3.wins,
                vs_v3.losses,
                vs_v3.draws,
                vs_v3.win_rate() * 100.0,
                vs_v3.survival_rate() * 100.0,
                (vs_v3.opp_alive_sum as f64 / (vs_v3.games as f64 * 10.0)) * 100.0,
            );
        }

        // Cyclic cosine mutation schedule so 1000-gen runs alternate exploration & fine-tuning
        // instead of freezing after gen 50.
        let cycle_phase = ((g % 100) as f64 / 100.0) * std::f64::consts::TAU;
        let global_cool = 1.0 - 0.55 * (g as f64 / gens.max(1) as f64);
        let sigma_base = ((0.014 + 0.046 * (0.5 * (1.0 + cycle_phase.cos()))) * global_cool) as f32;
        let mut next_gen: Vec<Vec<f32>> = Vec::with_capacity(POP_SIZE);
        for &(elite_idx, _) in ranked.iter().take(4) {
            next_gen.push(genomes[elite_idx].clone());
        }
        // Keep best overall validated survivor in slot 4 to prevent regressions.
        next_gen.push(best_overall_flat.clone());
        while next_gen.len() < POP_SIZE {
            let p1 = ranked[(rng.next_u64() as usize) % 6].0;
            let p2 = ranked[(rng.next_u64() as usize) % 6].0;
            let sigma = if next_gen.len() < 14 {
                sigma_base
            } else {
                sigma_base * 1.9
            };
            next_gen.push(crossover_and_mutate(
                &genomes[p1],
                &genomes[p2],
                sigma,
                &mut rng,
            ));
        }
        genomes = next_gen;
    }

    let final_v5 = MlpV3Policy::from_flat(&best_overall_flat)?;
    let final_v5_arc = Arc::new(final_v5.clone());
    let final_seeds: Vec<u64> = (600..610).collect(); // 20 mirrored games each
    let vs_v4 = eval_head_to_head(
        &cfgs,
        &final_seeds,
        &final_v5_arc,
        Doctrine::Mlp4,
        &v4_arc,
        &v3_arc,
        &v2_arc,
        threads,
    );
    let vs_v3 = eval_head_to_head(
        &cfgs,
        &final_seeds,
        &final_v5_arc,
        Doctrine::Mlp3,
        &v4_arc,
        &v3_arc,
        &v2_arc,
        threads,
    );
    let vs_v2 = eval_head_to_head(
        &cfgs,
        &final_seeds,
        &final_v5_arc,
        Doctrine::Mlp2,
        &v4_arc,
        &v3_arc,
        &v2_arc,
        threads,
    );

    println!("\n=== FINAL CHAMPIONSHIP VALIDATION (20 mirrored 50x25 hybrid games each) ===");
    println!(
        "  V5 vs V4: W={} L={} D={} ({:.1}%) | V5 surv={:.1}% vs V4 surv={:.1}% | score {}/{}",
        vs_v4.wins,
        vs_v4.losses,
        vs_v4.draws,
        vs_v4.win_rate() * 100.0,
        vs_v4.survival_rate() * 100.0,
        (vs_v4.opp_alive_sum as f64 / (vs_v4.games as f64 * 10.0)) * 100.0,
        vs_v4.cand_score_sum,
        vs_v4.opp_score_sum,
    );
    println!(
        "  V5 vs V3: W={} L={} D={} ({:.1}%) | V5 surv={:.1}% vs V3 surv={:.1}% | score {}/{}",
        vs_v3.wins,
        vs_v3.losses,
        vs_v3.draws,
        vs_v3.win_rate() * 100.0,
        vs_v3.survival_rate() * 100.0,
        (vs_v3.opp_alive_sum as f64 / (vs_v3.games as f64 * 10.0)) * 100.0,
        vs_v3.cand_score_sum,
        vs_v3.opp_score_sum,
    );
    println!(
        "  V5 vs V2: W={} L={} D={} ({:.1}%) | V5 surv={:.1}% vs V2 surv={:.1}% | score {}/{}",
        vs_v2.wins,
        vs_v2.losses,
        vs_v2.draws,
        vs_v2.win_rate() * 100.0,
        vs_v2.survival_rate() * 100.0,
        (vs_v2.opp_alive_sum as f64 / (vs_v2.games as f64 * 10.0)) * 100.0,
        vs_v2.cand_score_sum,
        vs_v2.opp_score_sum,
    );

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&out_path, serde_json::to_string_pretty(&final_v5)?)?;
    println!("\nSaved final survivor policy to {}", out_path.display());
    Ok(())
}
