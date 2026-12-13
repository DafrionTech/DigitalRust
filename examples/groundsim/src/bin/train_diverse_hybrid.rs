//! Multi-strategy diversity co-trainer for BOTH `MlpV3Policy` and `MlpV2Policy` on the
//! GroundSim 2.0 50x25 10v10 no-stacking hybrid SD/ABM arena.
//!
//! Each generation samples seeds spanning all 5 `OperationalStrategy` playbooks
//! (Balanced Front, North Hammer, South Hammer, Double Envelopment, Center Spearhead)
//! across Baseline, Scarcity, and Disruption experiments against a diverse opponent pool
//! (MLP v2/v3, Utility, BehaviourTree).
//!
//! Alternating rounds refine MLP-v3 and MLP-v2 against the updated pool and save improved
//! weights to `examples/groundsim/data/mlp3-policy.json` and `mlp2-policy.json`.

use digitalrust_simulation::{Event, Publisher};
use digitalrust_simulation_hybrid::ExperimentConfig;
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::{OperationalStrategy, run_groundsim_experiment},
    mlp::{MlpV2Policy, MlpV3Policy, V2_PARAM_COUNT, V3_PARAM_COUNT},
};
use std::{
    env, fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

struct NoopPub;
impl Publisher for NoopPub {
    fn publish(&mut self, _event: &Event) -> Result<(), String> {
        Ok(())
    }
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e3779b97f4a7c15)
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
        (self.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
    }
    fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().max(1e-12);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Stats {
    wins: u64,
    losses: u64,
    draws: u64,
    score_diff: f64,
    surv_diff: f64,
    fitness: f64,
}

impl Stats {
    fn add(&mut self, o: Self) {
        self.wins += o.wins;
        self.losses += o.losses;
        self.draws += o.draws;
        self.score_diff += o.score_diff;
        self.surv_diff += o.surv_diff;
        self.fitness += o.fitness;
    }
    fn games(&self) -> u64 {
        self.wins + self.losses + self.draws
    }
    fn win_rate(&self) -> f64 {
        if self.games() == 0 {
            0.0
        } else {
            100.0 * self.wins as f64 / self.games() as f64
        }
    }
}

fn eval_game(
    base_cfg: &ExperimentConfig,
    seed: u64,
    my_doc: Doctrine,
    opp_doc: Doctrine,
    as_red: bool,
    v2: &Arc<MlpV2Policy>,
    v3: &Arc<MlpV3Policy>,
) -> Stats {
    let mut cfg = base_cfg.clone();
    cfg.seed = seed;
    cfg.duration_ticks = 95;

    let (red_d, blue_d) = if as_red {
        (my_doc, opp_doc)
    } else {
        (opp_doc, my_doc)
    };
    let behaviour = TeamBehaviour::new(red_d, blue_d)
        .with_mlp2_policy(Arc::clone(v2))
        .with_mlp3_policy(Arc::clone(v3));

    let Ok((summary, _, _)) = run_groundsim_experiment(cfg, behaviour, NoopPub) else {
        return Stats::default();
    };

    let r_score = summary
        .final_abm_metrics
        .get("red_score")
        .copied()
        .unwrap_or(0.0);
    let b_score = summary
        .final_abm_metrics
        .get("blue_score")
        .copied()
        .unwrap_or(0.0);
    let r_alive = summary
        .final_abm_metrics
        .get("red_alive_units")
        .copied()
        .unwrap_or(0.0);
    let b_alive = summary
        .final_abm_metrics
        .get("blue_alive_units")
        .copied()
        .unwrap_or(0.0);
    let r_svc = summary
        .final_sd_values
        .get("red_service_availability")
        .copied()
        .unwrap_or(0.0);
    let b_svc = summary
        .final_sd_values
        .get("blue_service_availability")
        .copied()
        .unwrap_or(0.0);

    let (my_s, opp_s, my_a, opp_a, my_svc, opp_svc) = if as_red {
        (r_score, b_score, r_alive, b_alive, r_svc, b_svc)
    } else {
        (b_score, r_score, b_alive, r_alive, b_svc, r_svc)
    };

    let (w, l, d, outcome_bonus) = if my_s > opp_s || (my_s == opp_s && my_a > opp_a) {
        (1, 0, 0, 100.0)
    } else if opp_s > my_s || (my_s == opp_s && opp_a > my_a) {
        (0, 1, 0, -100.0)
    } else {
        (0, 0, 1, -20.0)
    };

    // Encourage decisive wins across diverse strategies + strong survival & logistics resilience
    let score_diff = my_s - opp_s;
    let surv_diff = my_a - opp_a;
    let fitness = outcome_bonus + score_diff * 1.4 + surv_diff * 16.0 + (my_svc - opp_svc) * 25.0;

    Stats {
        wins: w,
        losses: l,
        draws: d,
        score_diff,
        surv_diff,
        fitness,
    }
}

/// Pick 10 seeds guaranteed to cover all 5 operational strategies for both sides.
fn diverse_seed_suite(base: u64, count: usize) -> Vec<u64> {
    let mut seeds = Vec::with_capacity(count);
    let mut s = base;
    // First ensure each of the 5 strategies appears at least once for Red.
    for target in OperationalStrategy::ALL {
        while OperationalStrategy::from_seed(s, 1) != target {
            s += 1;
        }
        seeds.push(s);
        s += 1;
    }
    while seeds.len() < count {
        seeds.push(s);
        s += 1;
    }
    seeds
}

fn eval_suite_parallel(
    cfgs: &[ExperimentConfig],
    seeds: &[u64],
    my_doc: Doctrine,
    opponents: &[Doctrine],
    v2: &Arc<MlpV2Policy>,
    v3: &Arc<MlpV3Policy>,
    threads: usize,
) -> Stats {
    let mut jobs = Vec::new();
    for (si, &seed) in seeds.iter().enumerate() {
        let ci = si % cfgs.len();
        let opp = opponents[si % opponents.len()];
        jobs.push((jobs.len(), ci, seed, opp, true));
        jobs.push((jobs.len(), ci, seed, opp, false));
    }
    let n_jobs = jobs.len();
    let queue = Arc::new(Mutex::new(jobs));
    let results = Arc::new(Mutex::new(vec![Stats::default(); n_jobs]));
    thread::scope(|s| {
        for _ in 0..threads {
            let q = Arc::clone(&queue);
            let res = Arc::clone(&results);
            s.spawn(move || {
                loop {
                    let job = { q.lock().unwrap().pop() };
                    let Some((ji, ci, seed, opp, as_red)) = job else {
                        break;
                    };
                    let st = eval_game(&cfgs[ci], seed, my_doc, opp, as_red, v2, v3);
                    res.lock().unwrap()[ji] = st;
                }
            });
        }
    });
    let mut total = Stats::default();
    for st in results.lock().unwrap().iter().copied() {
        total.add(st);
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn train_v3_stage(
    cfgs: &[ExperimentConfig],
    val_seeds: &[u64],
    init_v3: &MlpV3Policy,
    v2: &Arc<MlpV2Policy>,
    gens: usize,
    pop_pairs: usize,
    threads: usize,
    rng: &mut Rng,
) -> Result<(MlpV3Policy, Stats, Stats), Box<dyn std::error::Error>> {
    let opponents = [Doctrine::Mlp2, Doctrine::Utility, Doctrine::BehaviourTree];
    let base_arc = Arc::new(init_v3.clone());
    let base_val = eval_suite_parallel(
        cfgs,
        val_seeds,
        Doctrine::Mlp3,
        &opponents,
        v2,
        &base_arc,
        threads,
    );
    println!(
        "[MLP-v3] Baseline diverse 20-game suite: W={} L={} D={} ({:.1}% win, score {:+.1})",
        base_val.wins,
        base_val.losses,
        base_val.draws,
        base_val.win_rate(),
        base_val.score_diff / base_val.games() as f64,
    );

    let mut theta: Vec<f64> = init_v3.to_flat().into_iter().map(f64::from).collect();
    let mut best_theta = theta.clone();
    let mut best_val = base_val;

    let mut m = vec![0.0f64; V3_PARAM_COUNT];
    let mut v = vec![0.0f64; V3_PARAM_COUNT];
    let (sigma, lr) = (0.075, 0.035);
    let start = Instant::now();

    for g_idx in 1..=gens {
        let cur_sigma = sigma * (1.0 - 0.5 * (g_idx as f64 / gens as f64));
        let gen_seeds = diverse_seed_suite(500 + (g_idx as u64) * 29, 5);

        let mut noises = Vec::with_capacity(pop_pairs * 2);
        let mut cands = Vec::with_capacity(pop_pairs * 2);
        for _ in 0..pop_pairs {
            let eps: Vec<f64> = (0..V3_PARAM_COUNT).map(|_| rng.normal()).collect();
            let plus: Vec<f32> = theta
                .iter()
                .zip(&eps)
                .map(|(&w, &e)| (w + cur_sigma * e) as f32)
                .collect();
            let minus: Vec<f32> = theta
                .iter()
                .zip(&eps)
                .map(|(&w, &e)| (w - cur_sigma * e) as f32)
                .collect();
            cands.push(Arc::new(MlpV3Policy::from_flat(&plus)?));
            cands.push(Arc::new(MlpV3Policy::from_flat(&minus)?));
            noises.push(eps.clone());
            noises.push(eps.into_iter().map(|e| -e).collect());
        }

        let jobs: Vec<usize> = (0..cands.len()).collect();
        let q = Arc::new(Mutex::new(jobs));
        let res = Arc::new(Mutex::new(vec![Stats::default(); cands.len()]));
        thread::scope(|s| {
            for _ in 0..threads {
                let q = Arc::clone(&q);
                let res = Arc::clone(&res);
                let cands = &cands;
                let seeds_ref = &gen_seeds;
                s.spawn(move || {
                    loop {
                        let idx = { q.lock().unwrap().pop() };
                        let Some(idx) = idx else { break };
                        let mut st = Stats::default();
                        for (si, &seed) in seeds_ref.iter().enumerate() {
                            let ci = (si + idx) % cfgs.len();
                            let opp = opponents[(si + idx) % opponents.len()];
                            st.add(eval_game(
                                &cfgs[ci],
                                seed,
                                Doctrine::Mlp3,
                                opp,
                                si % 2 == 0,
                                v2,
                                &cands[idx],
                            ));
                        }
                        res.lock().unwrap()[idx] = st;
                    }
                });
            }
        });

        let pop_stats = res.lock().unwrap().clone();
        let fits: Vec<f64> = pop_stats.iter().map(|s| s.fitness).collect();
        let mean_f = fits.iter().sum::<f64>() / fits.len() as f64;
        let std_f = (fits.iter().map(|f| (f - mean_f).powi(2)).sum::<f64>() / fits.len() as f64)
            .sqrt()
            .max(1e-6);

        let mut grad = vec![0.0f64; V3_PARAM_COUNT];
        for (i, &f) in fits.iter().enumerate() {
            let nf = (f - mean_f) / std_f;
            for (g, &e) in grad.iter_mut().zip(&noises[i]) {
                *g += nf * e;
            }
        }
        let scale = 1.0 / (fits.len() as f64 * cur_sigma);
        let t_f = g_idx as f64;
        for j in 0..V3_PARAM_COUNT {
            let g = grad[j] * scale;
            m[j] = 0.9 * m[j] + 0.1 * g;
            v[j] = 0.999 * v[j] + 0.001 * g * g;
            let mh = m[j] / (1.0 - 0.9f64.powf(t_f));
            let vh = v[j] / (1.0 - 0.999f64.powf(t_f));
            theta[j] += lr * mh / (vh.sqrt() + 1e-8);
        }

        if g_idx % 4 == 0 || g_idx == gens {
            let p: Vec<f32> = theta.iter().map(|&x| x as f32).collect();
            let pol = Arc::new(MlpV3Policy::from_flat(&p)?);
            let val = eval_suite_parallel(
                cfgs,
                val_seeds,
                Doctrine::Mlp3,
                &opponents,
                v2,
                &pol,
                threads,
            );
            println!(
                "  [MLP-v3 Gen {:02}/{:02} {:.1}s] diverse val: W={} L={} ({:.1}% win, score {:+.1})",
                g_idx,
                gens,
                start.elapsed().as_secs_f64(),
                val.wins,
                val.losses,
                val.win_rate(),
                val.score_diff / val.games() as f64
            );
            if val.fitness > best_val.fitness {
                best_val = val;
                best_theta = theta.clone();
            }
        }
    }

    let best_p: Vec<f32> = best_theta.iter().map(|&x| x as f32).collect();
    Ok((MlpV3Policy::from_flat(&best_p)?, base_val, best_val))
}

#[allow(clippy::too_many_arguments)]
fn train_v2_stage(
    cfgs: &[ExperimentConfig],
    val_seeds: &[u64],
    init_v2: &MlpV2Policy,
    v3: &Arc<MlpV3Policy>,
    gens: usize,
    pop_pairs: usize,
    threads: usize,
    rng: &mut Rng,
) -> Result<(MlpV2Policy, Stats, Stats), Box<dyn std::error::Error>> {
    let opponents = [Doctrine::Mlp3, Doctrine::Utility, Doctrine::BehaviourTree];
    let base_arc = Arc::new(init_v2.clone());
    let base_val = eval_suite_parallel(
        cfgs,
        val_seeds,
        Doctrine::Mlp2,
        &opponents,
        &base_arc,
        v3,
        threads,
    );
    println!(
        "[MLP-v2] Baseline diverse 20-game suite: W={} L={} D={} ({:.1}% win, score {:+.1})",
        base_val.wins,
        base_val.losses,
        base_val.draws,
        base_val.win_rate(),
        base_val.score_diff / base_val.games() as f64,
    );

    let mut theta: Vec<f64> = init_v2.to_flat().into_iter().map(f64::from).collect();
    let mut best_theta = theta.clone();
    let mut best_val = base_val;

    let mut m = vec![0.0f64; V2_PARAM_COUNT];
    let mut v = vec![0.0f64; V2_PARAM_COUNT];
    let (sigma, lr) = (0.075, 0.035);
    let start = Instant::now();

    for g_idx in 1..=gens {
        let cur_sigma = sigma * (1.0 - 0.5 * (g_idx as f64 / gens as f64));
        let gen_seeds = diverse_seed_suite(900 + (g_idx as u64) * 31, 5);

        let mut noises = Vec::with_capacity(pop_pairs * 2);
        let mut cands = Vec::with_capacity(pop_pairs * 2);
        for _ in 0..pop_pairs {
            let eps: Vec<f64> = (0..V2_PARAM_COUNT).map(|_| rng.normal()).collect();
            let plus: Vec<f32> = theta
                .iter()
                .zip(&eps)
                .map(|(&w, &e)| (w + cur_sigma * e) as f32)
                .collect();
            let minus: Vec<f32> = theta
                .iter()
                .zip(&eps)
                .map(|(&w, &e)| (w - cur_sigma * e) as f32)
                .collect();
            cands.push(Arc::new(MlpV2Policy::from_flat(&plus)?));
            cands.push(Arc::new(MlpV2Policy::from_flat(&minus)?));
            noises.push(eps.clone());
            noises.push(eps.into_iter().map(|e| -e).collect());
        }

        let jobs: Vec<usize> = (0..cands.len()).collect();
        let q = Arc::new(Mutex::new(jobs));
        let res = Arc::new(Mutex::new(vec![Stats::default(); cands.len()]));
        thread::scope(|s| {
            for _ in 0..threads {
                let q = Arc::clone(&q);
                let res = Arc::clone(&res);
                let cands = &cands;
                let seeds_ref = &gen_seeds;
                s.spawn(move || {
                    loop {
                        let idx = { q.lock().unwrap().pop() };
                        let Some(idx) = idx else { break };
                        let mut st = Stats::default();
                        for (si, &seed) in seeds_ref.iter().enumerate() {
                            let ci = (si + idx) % cfgs.len();
                            let opp = opponents[(si + idx) % opponents.len()];
                            st.add(eval_game(
                                &cfgs[ci],
                                seed,
                                Doctrine::Mlp2,
                                opp,
                                si % 2 == 0,
                                &cands[idx],
                                v3,
                            ));
                        }
                        res.lock().unwrap()[idx] = st;
                    }
                });
            }
        });

        let pop_stats = res.lock().unwrap().clone();
        let fits: Vec<f64> = pop_stats.iter().map(|s| s.fitness).collect();
        let mean_f = fits.iter().sum::<f64>() / fits.len() as f64;
        let std_f = (fits.iter().map(|f| (f - mean_f).powi(2)).sum::<f64>() / fits.len() as f64)
            .sqrt()
            .max(1e-6);

        let mut grad = vec![0.0f64; V2_PARAM_COUNT];
        for (i, &f) in fits.iter().enumerate() {
            let nf = (f - mean_f) / std_f;
            for (g, &e) in grad.iter_mut().zip(&noises[i]) {
                *g += nf * e;
            }
        }
        let scale = 1.0 / (fits.len() as f64 * cur_sigma);
        let t_f = g_idx as f64;
        for j in 0..V2_PARAM_COUNT {
            let g = grad[j] * scale;
            m[j] = 0.9 * m[j] + 0.1 * g;
            v[j] = 0.999 * v[j] + 0.001 * g * g;
            let mh = m[j] / (1.0 - 0.9f64.powf(t_f));
            let vh = v[j] / (1.0 - 0.999f64.powf(t_f));
            theta[j] += lr * mh / (vh.sqrt() + 1e-8);
        }

        if g_idx % 4 == 0 || g_idx == gens {
            let p: Vec<f32> = theta.iter().map(|&x| x as f32).collect();
            let pol = Arc::new(MlpV2Policy::from_flat(&p)?);
            let val = eval_suite_parallel(
                cfgs,
                val_seeds,
                Doctrine::Mlp2,
                &opponents,
                &pol,
                v3,
                threads,
            );
            println!(
                "  [MLP-v2 Gen {:02}/{:02} {:.1}s] diverse val: W={} L={} ({:.1}% win, score {:+.1})",
                g_idx,
                gens,
                start.elapsed().as_secs_f64(),
                val.wins,
                val.losses,
                val.win_rate(),
                val.score_diff / val.games() as f64
            );
            if val.fitness > best_val.fitness {
                best_val = val;
                best_theta = theta.clone();
            }
        }
    }

    let best_p: Vec<f32> = best_theta.iter().map(|&x| x as f32).collect();
    Ok((MlpV2Policy::from_flat(&best_p)?, base_val, best_val))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let option = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let gens: usize = option("--gens").and_then(|s| s.parse().ok()).unwrap_or(12);
    let pop_pairs: usize = option("--pop-pairs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);

    let threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);

    let exp_a: ExperimentConfig = serde_json::from_str(include_str!(
        "../../data/hybrid/experiments/experiment_a_baseline.json"
    ))?;
    let exp_b: ExperimentConfig = serde_json::from_str(include_str!(
        "../../data/hybrid/experiments/experiment_b_scarcity.json"
    ))?;
    let exp_c: ExperimentConfig = serde_json::from_str(include_str!(
        "../../data/hybrid/experiments/experiment_c_disruption.json"
    ))?;
    let cfgs = vec![exp_a, exp_b, exp_c];
    let val_seeds = diverse_seed_suite(3000, 10); // 20 mirrored games spanning all 5 strategies

    let init_v3: MlpV3Policy = serde_json::from_str(include_str!("../../data/mlp3-policy.json"))?;
    let init_v2: MlpV2Policy = serde_json::from_str(include_str!("../../data/mlp2-policy.json"))?;
    let mut rng = Rng::new(20261212);

    println!(
        "=== Multi-Strategy Diversity Co-Training (5 strategies x 3 regimes x 3 opponents, threads={threads}) ==="
    );

    let v2_arc = Arc::new(init_v2.clone());
    let (best_v3, v3_before, v3_after) = train_v3_stage(
        &cfgs, &val_seeds, &init_v3, &v2_arc, gens, pop_pairs, threads, &mut rng,
    )?;
    if v3_after.fitness > v3_before.fitness {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/mlp3-policy.json");
        fs::write(&path, serde_json::to_string_pretty(&best_v3)?)?;
        println!(
            "Saved diverse MLP-v3: {:.1}% -> {:.1}% win rate across 5 strategies",
            v3_before.win_rate(),
            v3_after.win_rate()
        );
    }

    let v3_arc = Arc::new(best_v3);
    let (best_v2, v2_before, v2_after) = train_v2_stage(
        &cfgs, &val_seeds, &init_v2, &v3_arc, gens, pop_pairs, threads, &mut rng,
    )?;
    if v2_after.fitness > v2_before.fitness {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/mlp2-policy.json");
        fs::write(&path, serde_json::to_string_pretty(&best_v2)?)?;
        println!(
            "Saved diverse MLP-v2: {:.1}% -> {:.1}% win rate across 5 strategies",
            v2_before.win_rate(),
            v2_after.win_rate()
        );
    }

    // Final head-to-head across 20 diverse multi-strategy games
    let h2h = eval_suite_parallel(
        &cfgs,
        &val_seeds,
        Doctrine::Mlp3,
        &[Doctrine::Mlp2],
        &Arc::new(best_v2),
        &v3_arc,
        threads,
    );
    println!(
        "\n=== Final Diverse Head-to-Head (MLP-v3 vs MLP-v2, 20 mirrored games across all 5 strategies) ==="
    );
    println!(
        "MLP-v3: W={} L={} D={} ({:.1}% win, avg score diff {:+.1})",
        h2h.wins,
        h2h.losses,
        h2h.draws,
        h2h.win_rate(),
        h2h.score_diff / h2h.games() as f64
    );

    Ok(())
}
