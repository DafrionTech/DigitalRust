//! Multi-threaded fine-tuning trainer for `MlpV3Policy` directly inside the GroundSim 2.0
//! 50x25 10v10 hybrid SD/ABM arena against `MlpV2Policy`.
//!
//! Warm-starts from `examples/groundsim/data/mlp3-policy.json`, evaluates candidates using
//! mirrored Red/Blue hybrid runs (with Simlin resource dynamics, LogisticsUnit & MedicalUnit),
//! and saves the improved policy if it outperforms the baseline on held-out seeds.

use digitalrust_simulation::{Event, Publisher};
use digitalrust_simulation_hybrid::ExperimentConfig;
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::run_groundsim_experiment,
    mlp::{MlpV2Policy, MlpV3Policy, V3_PARAM_COUNT},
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
struct MatchStats {
    wins: u64,
    losses: u64,
    draws: u64,
    score_diff: f64,
    surv_diff: f64,
    fitness: f64,
}

impl MatchStats {
    fn add(&mut self, other: Self) {
        self.wins += other.wins;
        self.losses += other.losses;
        self.draws += other.draws;
        self.score_diff += other.score_diff;
        self.surv_diff += other.surv_diff;
        self.fitness += other.fitness;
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

fn eval_one_game(
    base_cfg: &ExperimentConfig,
    seed: u64,
    v3_as_red: bool,
    v3: &Arc<MlpV3Policy>,
    v2: &Arc<MlpV2Policy>,
) -> MatchStats {
    let mut cfg = base_cfg.clone();
    cfg.seed = seed;
    cfg.duration_ticks = 90;

    let behaviour = if v3_as_red {
        TeamBehaviour::new(Doctrine::Mlp3, Doctrine::Mlp2)
            .with_mlp3_policy(Arc::clone(v3))
            .with_mlp2_policy(Arc::clone(v2))
    } else {
        TeamBehaviour::new(Doctrine::Mlp2, Doctrine::Mlp3)
            .with_mlp3_policy(Arc::clone(v3))
            .with_mlp2_policy(Arc::clone(v2))
    };

    let Ok((summary, _, _)) = run_groundsim_experiment(cfg, behaviour, NoopPub) else {
        return MatchStats::default();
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

    let (my_s, opp_s, my_a, opp_a, my_svc, opp_svc) = if v3_as_red {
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

    let score_diff = my_s - opp_s;
    let surv_diff = my_a - opp_a;
    let fitness = outcome_bonus + score_diff * 1.5 + surv_diff * 18.0 + (my_svc - opp_svc) * 20.0;

    MatchStats {
        wins: w,
        losses: l,
        draws: d,
        score_diff,
        surv_diff,
        fitness,
    }
}

fn eval_seeds_parallel(
    configs: &[ExperimentConfig],
    seeds: &[u64],
    v3: &Arc<MlpV3Policy>,
    v2: &Arc<MlpV2Policy>,
    threads: usize,
) -> MatchStats {
    let mut jobs = Vec::new();
    for &seed in seeds {
        for (ci, _) in configs.iter().enumerate() {
            jobs.push((jobs.len(), ci, seed, true));
            jobs.push((jobs.len(), ci, seed, false));
        }
    }
    let n_jobs = jobs.len();
    let queue = Arc::new(Mutex::new(jobs));
    let results = Arc::new(Mutex::new(vec![MatchStats::default(); n_jobs]));

    thread::scope(|s| {
        for _ in 0..threads {
            let q = Arc::clone(&queue);
            let res = Arc::clone(&results);
            s.spawn(move || {
                loop {
                    let job = {
                        let mut guard = q.lock().unwrap();
                        guard.pop()
                    };
                    let Some((ji, ci, seed, v3_as_red)) = job else {
                        break;
                    };
                    let st = eval_one_game(&configs[ci], seed, v3_as_red, v3, v2);
                    res.lock().unwrap()[ji] = st;
                }
            });
        }
    });

    let mut total = MatchStats::default();
    for st in results.lock().unwrap().iter().copied() {
        total.add(st);
    }
    total
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let option = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    let generations: usize = option("--gens").and_then(|s| s.parse().ok()).unwrap_or(28);
    let pop_pairs: usize = option("--pop-pairs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let sigma: f64 = option("--sigma")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.08);
    let lr: f64 = option("--lr").and_then(|s| s.parse().ok()).unwrap_or(0.04);
    let out_path = option("--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/mlp3-policy.json"));

    let threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);

    let v2: Arc<MlpV2Policy> = Arc::new(serde_json::from_str(include_str!(
        "../../data/mlp2-policy.json"
    ))?);
    let baseline_v3: MlpV3Policy =
        serde_json::from_str(include_str!("../../data/mlp3-policy.json"))?;

    let exp_a: ExperimentConfig = serde_json::from_str(include_str!(
        "../../data/hybrid/experiments/experiment_a_baseline.json"
    ))?;
    let exp_b: ExperimentConfig = serde_json::from_str(include_str!(
        "../../data/hybrid/experiments/experiment_b_scarcity.json"
    ))?;
    let train_cfgs = vec![exp_a.clone(), exp_b.clone()];
    let val_cfgs = vec![exp_a, exp_b];
    let val_seeds: Vec<u64> = (1001..=1006).collect(); // 24 mirrored hybrid games

    let start = Instant::now();
    println!(
        "=== Hybrid 50x25 10v10 MLP-v3 Fine-Tuning (gens={generations}, pop={}, sigma={sigma}, lr={lr}, threads={threads}) ===",
        pop_pairs * 2
    );

    let base_arc = Arc::new(baseline_v3.clone());
    let base_val = eval_seeds_parallel(&val_cfgs, &val_seeds, &base_arc, &v2, threads);
    println!(
        "Baseline MLP-v3 vs MLP-v2 (24 held-out hybrid games): W={} L={} D={} ({:.1}% win, avg score diff {:+.1}, avg surv diff {:+.2})",
        base_val.wins,
        base_val.losses,
        base_val.draws,
        base_val.win_rate(),
        base_val.score_diff / base_val.games() as f64,
        base_val.surv_diff / base_val.games() as f64,
    );

    let mut theta: Vec<f64> = baseline_v3.to_flat().into_iter().map(f64::from).collect();
    assert_eq!(theta.len(), V3_PARAM_COUNT);

    let mut best_theta = theta.clone();
    let mut best_val = base_val;

    let mut rng = Rng::new(20261212);
    // Adam state for stable NES updates
    let mut m = vec![0.0f64; V3_PARAM_COUNT];
    let mut v = vec![0.0f64; V3_PARAM_COUNT];
    let (beta1, beta2, eps_adam) = (0.9, 0.999, 1e-8);

    for g_idx in 1..=generations {
        let cur_sigma = sigma * (1.0 - 0.55 * (g_idx as f64 / generations as f64));
        let gen_seeds = [42 + (g_idx as u64) * 13, 100 + (g_idx as u64) * 17];

        // Antithetic perturbations
        let mut noises: Vec<Vec<f64>> = Vec::with_capacity(pop_pairs * 2);
        let mut candidates: Vec<Arc<MlpV3Policy>> = Vec::with_capacity(pop_pairs * 2);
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
            candidates.push(Arc::new(MlpV3Policy::from_flat(&plus)?));
            candidates.push(Arc::new(MlpV3Policy::from_flat(&minus)?));
            let neg_eps: Vec<f64> = eps.iter().map(|&e| -e).collect();
            noises.push(eps);
            noises.push(neg_eps);
        }

        // Evaluate all candidates in parallel
        let cand_jobs: Vec<usize> = (0..candidates.len()).collect();
        let queue = Arc::new(Mutex::new(cand_jobs));
        let results = Arc::new(Mutex::new(vec![MatchStats::default(); candidates.len()]));

        thread::scope(|s| {
            for _ in 0..threads {
                let q = Arc::clone(&queue);
                let res = Arc::clone(&results);
                let cands = &candidates;
                let cfgs = &train_cfgs;
                let v2_ref = &v2;
                s.spawn(move || {
                    loop {
                        let idx = { q.lock().unwrap().pop() };
                        let Some(idx) = idx else { break };
                        let mut st = MatchStats::default();
                        for &seed in &gen_seeds {
                            // Antithetic pairs (+eps, -eps) share the same experiment config.
                            let ci = (seed as usize + idx / 2) % cfgs.len();
                            st.add(eval_one_game(&cfgs[ci], seed, true, &cands[idx], v2_ref));
                            st.add(eval_one_game(&cfgs[ci], seed, false, &cands[idx], v2_ref));
                        }
                        res.lock().unwrap()[idx] = st;
                    }
                });
            }
        });

        let pop_stats = results.lock().unwrap().clone();
        let fits: Vec<f64> = pop_stats.iter().map(|s| s.fitness).collect();
        let mean_fit = fits.iter().sum::<f64>() / fits.len() as f64;
        let var = fits.iter().map(|f| (f - mean_fit).powi(2)).sum::<f64>() / fits.len() as f64;
        let std_fit = var.sqrt().max(1e-6);

        // NES gradient estimate + Adam step
        let mut grad = vec![0.0f64; V3_PARAM_COUNT];
        for (i, &f) in fits.iter().enumerate() {
            let norm_f = (f - mean_fit) / std_fit;
            for (g, &e) in grad.iter_mut().zip(&noises[i]) {
                *g += norm_f * e;
            }
        }
        let scale = 1.0 / (fits.len() as f64 * cur_sigma);
        let t_f = g_idx as f64;
        for j in 0..V3_PARAM_COUNT {
            let g = grad[j] * scale;
            m[j] = beta1 * m[j] + (1.0 - beta1) * g;
            v[j] = beta2 * v[j] + (1.0 - beta2) * g * g;
            let m_hat = m[j] / (1.0 - beta1.powf(t_f));
            let v_hat = v[j] / (1.0 - beta2.powf(t_f));
            theta[j] += lr * m_hat / (v_hat.sqrt() + eps_adam);
        }

        let pop_wins: u64 = pop_stats.iter().map(|s| s.wins).sum();
        let pop_games: u64 = pop_stats.iter().map(|s| s.games()).sum();
        println!(
            "Gen {:02}/{:02} ({:.1}s) | pop win {:.1}% | mean fit {:+.1}",
            g_idx,
            generations,
            start.elapsed().as_secs_f64(),
            100.0 * pop_wins as f64 / pop_games.max(1) as f64,
            mean_fit
        );

        // Validate every 4 generations and on the final generation
        if g_idx % 4 == 0 || g_idx == generations {
            let cur_params: Vec<f32> = theta.iter().map(|&x| x as f32).collect();
            let cur_pol = Arc::new(MlpV3Policy::from_flat(&cur_params)?);
            let val = eval_seeds_parallel(&val_cfgs, &val_seeds, &cur_pol, &v2, threads);
            println!(
                "  [VAL gen {:02}] vs MLP-v2 (24 games): W={} L={} D={} ({:.1}% win, score {:+.1}, surv {:+.2})",
                g_idx,
                val.wins,
                val.losses,
                val.draws,
                val.win_rate(),
                val.score_diff / val.games() as f64,
                val.surv_diff / val.games() as f64,
            );
            if val.fitness > best_val.fitness {
                best_val = val;
                best_theta = theta.clone();
                println!(
                    "  *** New best MLP-v3 checkpoint! ({:.1}% win rate) ***",
                    val.win_rate()
                );
            }
            if val.win_rate() >= 75.0 && g_idx >= 12 {
                println!(
                    "  *** Strong victory threshold (>=75% win rate) reached! Stopping early. ***"
                );
                break;
            }
        }
    }

    if best_val.fitness > base_val.fitness {
        let best_params: Vec<f32> = best_theta.iter().map(|&x| x as f32).collect();
        let best_policy = MlpV3Policy::from_flat(&best_params)?;
        let json = serde_json::to_string_pretty(&best_policy)?;
        fs::write(&out_path, json)?;
        println!(
            "\nSaved improved MLP-v3 to {} — Held-out 24-game win rate vs MLP-v2: {:.1}% -> {:.1}% (W={} L={} D={})",
            out_path.display(),
            base_val.win_rate(),
            best_val.win_rate(),
            best_val.wins,
            best_val.losses,
            best_val.draws,
        );
    } else {
        println!(
            "\nNo checkpoint beat baseline ({:.1}%); keeping existing {}.",
            base_val.win_rate(),
            out_path.display()
        );
    }

    Ok(())
}
