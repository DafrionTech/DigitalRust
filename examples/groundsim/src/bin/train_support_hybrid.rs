//! Dedicated offline trainer for `SupportPolicy` (LogisticsUnit & MedicalUnit strategy).
//!
//! Uses mirrored combat-AI matches (MLP-v3 vs MLP-v3 and MLP-v2 vs MLP-v2) across all 7
//! `OperationalStrategy` playbooks and Baseline/Scarcity/Disruption regimes so the ONLY
//! variable between the two armies is the Logistics & Medic policy!
//!
//! Optimizes:
//!   - Army win rate & score margin
//!   - Surviving combat & support units
//!   - Completed logistics resupplies (`hybrid.resource_transferred`) & heals (`hybrid.medical_completed`)
//!   - Reduced starvation (`hybrid.supply_requested`)
//!
//! Saves improved weights to `examples/groundsim/data/support-policy.json`.

use digitalrust_simulation::{Event, Publisher};
use digitalrust_simulation_hybrid::ExperimentConfig;
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    hybrid::{SupportPolicy, build_groundsim_hybrid_with_support},
    mlp::{MlpV2Policy, MlpV3Policy},
};
use std::{
    env, fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

#[derive(Default)]
struct SupportCounter {
    red_transfers: u64,
    blue_transfers: u64,
    red_heals: u64,
    blue_heals: u64,
    red_starve_reqs: u64,
    blue_starve_reqs: u64,
}

#[derive(Clone, Default)]
struct CountingPub(Arc<Mutex<SupportCounter>>);
impl Publisher for CountingPub {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        let team = event
            .payload
            .get("team")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if let Ok(mut c) = self.0.lock() {
            match (event.event_type.as_str(), team) {
                ("hybrid.resource_transferred", "red") => c.red_transfers += 1,
                ("hybrid.resource_transferred", "blue") => c.blue_transfers += 1,
                ("hybrid.medical_completed", "red") => c.red_heals += 1,
                ("hybrid.medical_completed", "blue") => c.blue_heals += 1,
                ("hybrid.supply_requested", "red") => c.red_starve_reqs += 1,
                ("hybrid.supply_requested", "blue") => c.blue_starve_reqs += 1,
                _ => {}
            }
        }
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
    transfers: u64,
    heals: u64,
    starve_reqs: u64,
    score_diff: f64,
    fitness: f64,
}

impl Stats {
    fn add(&mut self, o: Self) {
        self.wins += o.wins;
        self.losses += o.losses;
        self.draws += o.draws;
        self.transfers += o.transfers;
        self.heals += o.heals;
        self.starve_reqs += o.starve_reqs;
        self.score_diff += o.score_diff;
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

#[allow(clippy::too_many_arguments)]
fn eval_one(
    base_cfg: &ExperimentConfig,
    seed: u64,
    cand: &SupportPolicy,
    opponent: &SupportPolicy,
    cand_as_red: bool,
    mirror_doc: Doctrine,
    v2: &Arc<MlpV2Policy>,
    v3: &Arc<MlpV3Policy>,
) -> Stats {
    let mut cfg = base_cfg.clone();
    cfg.seed = seed;
    cfg.duration_ticks = 90;

    let behaviour = TeamBehaviour::new(mirror_doc, mirror_doc)
        .with_mlp2_policy(Arc::clone(v2))
        .with_mlp3_policy(Arc::clone(v3));

    let (red_pol, blue_pol) = if cand_as_red {
        (cand.clone(), opponent.clone())
    } else {
        (opponent.clone(), cand.clone())
    };

    let pub_sink = CountingPub::default();
    let Ok(mut coord) =
        build_groundsim_hybrid_with_support(cfg, behaviour, red_pol, blue_pol, pub_sink.clone())
    else {
        return Stats::default();
    };
    let Ok(summary) = coord.run_accelerated() else {
        return Stats::default();
    };

    let counts = pub_sink.0.lock().unwrap();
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

    let (my_s, opp_s, my_a, opp_a, my_tr, opp_tr, my_hl, opp_hl, my_st, opp_st) = if cand_as_red {
        (
            r_score,
            b_score,
            r_alive,
            b_alive,
            counts.red_transfers,
            counts.blue_transfers,
            counts.red_heals,
            counts.blue_heals,
            counts.red_starve_reqs,
            counts.blue_starve_reqs,
        )
    } else {
        (
            b_score,
            r_score,
            b_alive,
            r_alive,
            counts.blue_transfers,
            counts.red_transfers,
            counts.blue_heals,
            counts.red_heals,
            counts.blue_starve_reqs,
            counts.red_starve_reqs,
        )
    };

    let (w, l, d, outcome_bonus) = if my_s > opp_s || (my_s == opp_s && my_a > opp_a) {
        (1, 0, 0, 100.0)
    } else if opp_s > my_s || (my_s == opp_s && opp_a > my_a) {
        (0, 1, 0, -100.0)
    } else {
        (0, 0, 1, -15.0)
    };

    let score_diff = my_s - opp_s;
    let fitness = outcome_bonus
        + score_diff * 1.2
        + (my_a - opp_a) * 14.0
        + (my_tr as f64 - opp_tr as f64) * 6.0
        + (my_hl as f64 - opp_hl as f64) * 9.0
        - (my_st as f64 - opp_st as f64) * 1.5;

    Stats {
        wins: w,
        losses: l,
        draws: d,
        transfers: my_tr,
        heals: my_hl,
        starve_reqs: my_st,
        score_diff,
        fitness,
    }
}

fn eval_suite(
    cfgs: &[ExperimentConfig],
    seeds: &[u64],
    cand: &SupportPolicy,
    opponent: &SupportPolicy,
    v2: &Arc<MlpV2Policy>,
    v3: &Arc<MlpV3Policy>,
    threads: usize,
) -> Stats {
    let mut jobs = Vec::new();
    for (si, &seed) in seeds.iter().enumerate() {
        let ci = si % cfgs.len();
        let doc = if si % 2 == 0 {
            Doctrine::Mlp3
        } else {
            Doctrine::Mlp2
        };
        jobs.push((jobs.len(), ci, seed, true, doc));
        jobs.push((jobs.len(), ci, seed, false, doc));
    }
    let n_jobs = jobs.len();
    let q = Arc::new(Mutex::new(jobs));
    let results = Arc::new(Mutex::new(vec![Stats::default(); n_jobs]));
    thread::scope(|s| {
        for _ in 0..threads {
            let q = Arc::clone(&q);
            let res = Arc::clone(&results);
            s.spawn(move || {
                loop {
                    let job = { q.lock().unwrap().pop() };
                    let Some((ji, ci, seed, as_red, doc)) = job else {
                        break;
                    };
                    let st = eval_one(&cfgs[ci], seed, cand, opponent, as_red, doc, v2, v3);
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let option = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let gens: usize = option("--gens").and_then(|s| s.parse().ok()).unwrap_or(16);
    let pop_pairs: usize = option("--pop-pairs")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let out_path = option("--out").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/support-policy.json")
    });

    let threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);

    let v3: Arc<MlpV3Policy> = Arc::new(serde_json::from_str(include_str!(
        "../../data/mlp3-policy.json"
    ))?);
    let v2: Arc<MlpV2Policy> = Arc::new(serde_json::from_str(include_str!(
        "../../data/mlp2-policy.json"
    ))?);
    let baseline = SupportPolicy::load_default();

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
    let val_seeds: Vec<u64> = (4001..=4008).collect(); // 16 mirrored games

    let start = Instant::now();
    println!(
        "=== Logistics & Medic SupportPolicy Training (gens={gens}, pop={}, threads={threads}) ===",
        pop_pairs * 2
    );

    let base_val = eval_suite(&cfgs, &val_seeds, &baseline, &baseline, &v2, &v3, threads);
    println!(
        "Baseline SupportPolicy (16 mirrored games): W={} L={} ({:.1}%) | deliveries={} heals={} starve_reqs={}",
        base_val.wins,
        base_val.losses,
        base_val.win_rate(),
        base_val.transfers,
        base_val.heals,
        base_val.starve_reqs
    );

    let mut theta = baseline.to_flat();
    let mut best_theta = theta.clone();
    let mut best_val = base_val;

    let mut rng = Rng::new(20261214);
    let mut m = [0.0f64; SupportPolicy::PARAM_COUNT];
    let mut v = [0.0f64; SupportPolicy::PARAM_COUNT];

    // Parameter-scaled exploration noise (since some weights are ~1.5 and others ~30)
    let param_scales: Vec<f64> = theta.iter().map(|&x| (x.abs() * 0.18).max(0.35)).collect();

    for g_idx in 1..=gens {
        let decay = 1.0 - 0.5 * (g_idx as f64 / gens as f64);
        let gen_seeds = [
            50 + (g_idx as u64) * 13,
            150 + (g_idx as u64) * 17,
            250 + (g_idx as u64) * 19,
        ];

        let mut noises = Vec::with_capacity(pop_pairs * 2);
        let mut cands = Vec::with_capacity(pop_pairs * 2);
        for _ in 0..pop_pairs {
            let eps: Vec<f64> = (0..SupportPolicy::PARAM_COUNT)
                .map(|_| rng.normal())
                .collect();
            let plus: Vec<f64> = theta
                .iter()
                .enumerate()
                .map(|(j, &w)| w + decay * param_scales[j] * eps[j])
                .collect();
            let minus: Vec<f64> = theta
                .iter()
                .enumerate()
                .map(|(j, &w)| w - decay * param_scales[j] * eps[j])
                .collect();
            cands.push(SupportPolicy::from_flat(&plus)?);
            cands.push(SupportPolicy::from_flat(&minus)?);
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
                let cands_ref = &cands;
                let seeds_ref = &gen_seeds;
                let base_ref = &baseline;
                let cfgs_ref = &cfgs;
                let v2_ref = &v2;
                let v3_ref = &v3;
                s.spawn(move || {
                    loop {
                        let idx = { q.lock().unwrap().pop() };
                        let Some(idx) = idx else { break };
                        let mut st = Stats::default();
                        for (si, &seed) in seeds_ref.iter().enumerate() {
                            let ci = (si + idx) % cfgs_ref.len();
                            let doc = if (si + idx) % 2 == 0 {
                                Doctrine::Mlp3
                            } else {
                                Doctrine::Mlp2
                            };
                            st.add(eval_one(
                                &cfgs_ref[ci],
                                seed,
                                &cands_ref[idx],
                                base_ref,
                                true,
                                doc,
                                v2_ref,
                                v3_ref,
                            ));
                            st.add(eval_one(
                                &cfgs_ref[ci],
                                seed,
                                &cands_ref[idx],
                                base_ref,
                                false,
                                doc,
                                v2_ref,
                                v3_ref,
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

        let mut grad = [0.0f64; SupportPolicy::PARAM_COUNT];
        for (i, &f) in fits.iter().enumerate() {
            let nf = (f - mean_f) / std_f;
            for (g, &e) in grad.iter_mut().zip(&noises[i]) {
                *g += nf * e;
            }
        }
        let t_f = g_idx as f64;
        for j in 0..SupportPolicy::PARAM_COUNT {
            let g = grad[j] / fits.len() as f64;
            m[j] = 0.9 * m[j] + 0.1 * g;
            v[j] = 0.999 * v[j] + 0.001 * g * g;
            let mh = m[j] / (1.0 - 0.9f64.powf(t_f));
            let vh = v[j] / (1.0 - 0.999f64.powf(t_f));
            theta[j] += (0.25 * param_scales[j]) * mh / (vh.sqrt() + 1e-8);
        }

        if g_idx % 4 == 0 || g_idx == gens {
            let cur_pol = SupportPolicy::from_flat(&theta)?;
            let val = eval_suite(&cfgs, &val_seeds, &cur_pol, &baseline, &v2, &v3, threads);
            println!(
                "  [Gen {:02}/{:02} {:.1}s] vs baseline support: W={} L={} ({:.1}%) | deliveries={} heals={} starve={}",
                g_idx,
                gens,
                start.elapsed().as_secs_f64(),
                val.wins,
                val.losses,
                val.win_rate(),
                val.transfers,
                val.heals,
                val.starve_reqs
            );
            if val.fitness > best_val.fitness {
                best_val = val;
                best_theta = theta.clone();
                println!(
                    "  *** New best SupportPolicy! ({:.1}% win rate vs baseline) ***",
                    val.win_rate()
                );
            }
        }
    }

    if best_val.fitness > base_val.fitness {
        let best_pol = SupportPolicy::from_flat(&best_theta)?;
        fs::write(&out_path, serde_json::to_string_pretty(&best_pol)?)?;
        println!(
            "\nSaved trained SupportPolicy to {} — Win rate vs baseline: {:.1}% -> {:.1}% | deliveries {} -> {} | heals {} -> {}",
            out_path.display(),
            base_val.win_rate(),
            best_val.win_rate(),
            base_val.transfers,
            best_val.transfers,
            base_val.heals,
            best_val.heals,
        );
    } else {
        println!(
            "\nKept existing SupportPolicy ({:.1}%).",
            base_val.win_rate()
        );
    }

    Ok(())
}
