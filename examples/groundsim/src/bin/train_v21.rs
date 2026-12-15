//! GroundSim 2.1 retraining of the native agents on mixed compositions, boards and line-ups
//! (round 2: robust to a larger board and line-up).
//!
//! One evolution-strategies loop (antithetic pairs, Adam step, warm start) over a flat weight
//! vector, for one `--target`: the networks `mlp`..`mlp5` (saved as `*-v21` files, the old files
//! are never touched) or the kind-specific `armor` / `aerial` agents. Every game draws its board
//! (`TRAIN_BOARDS`, 60x43 for half the games) and line-up from its seed. Training seeds start at
//! 60000; the validation gate plays seeds 70000-70011 mirrored on every board slot (96 games).
//! Warm start from the current round-1 file; a file is written only if a checkpoint is strictly
//! better than both the original weights (old network file / reference kind weights) and the
//! round-1 file on the validation games. The round-1 file and log are first moved to
//! `data/hybrid/training/*-round1.json`. A JSON training log is always written under
//! `data/hybrid/training/`. Results do not depend on `--threads`.
//!
//! ```text
//! cargo run --release -p groundsim --bin train_v21 -- --target mlp5 [--threads 12] [--gens 40]
//!     [--pop-pairs 6] [--seeds-per-gen 4] [--sigma S] [--lr L] [--timing]
//! ```

use digitalrust_simulation::{Event, Lifecycle, Publisher};
use digitalrust_simulation_hybrid::ExperimentConfig;
use groundsim::{
    doctrine::{Doctrine, TeamBehaviour},
    experiment::{
        BoardSize, GroundExperimentExt, board_duration, build_experiment_with,
        load_experiment_arms, trained_team_behaviour, v21_file_stem,
    },
    hybrid::HybridGroundBehaviour,
    kind_agents::{AerialPolicy, ArmorPolicy},
    mlp::{MlpPolicy, MlpV2Policy, MlpV3Policy},
    result::{ScoringRule, decided_early, match_result},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, sync::Mutex, time::Instant};

const TRAIN_SEED_START: u64 = 60_000;
const VALIDATION_SEEDS: std::ops::RangeInclusive<u64> = 70_000..=70_011;
const fn board(width: i64, height: i64) -> BoardSize {
    BoardSize { width, height }
}
/// Board slots; the owner's target 60x43 fills half of them (training draws and validation).
const TRAIN_BOARDS: [BoardSize; 4] = [board(50, 25), board(50, 35), board(60, 43), board(60, 43)];
const TARGET_BOARD: BoardSize = board(60, 43);
/// The board the experiment files' 80-tick limit was set for.
const BASE_BOARD: BoardSize = board(50, 25);
/// Symmetric line-ups per side: (GroundUnit, ArmoredUnit, AerialUnit), plus 2 logistics and 2
/// medical units each.
const LINEUPS: [(usize, usize, usize); 3] = [(8, 1, 1), (10, 1, 1), (10, 2, 1)];

struct NoopPub;
impl Publisher for NoopPub {
    fn publish(&mut self, _event: &Event) -> Result<(), String> {
        Ok(())
    }
}

struct Rng(u64);
impl Rng {
    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
    }
    fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().max(1e-12);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Mlp,
    Mlp2,
    Mlp3,
    Mlp4,
    Mlp5,
    Armor,
    Aerial,
}

impl Target {
    fn parse(raw: &str) -> Result<Self, String> {
        Ok(match raw {
            "mlp" => Self::Mlp,
            "mlp2" => Self::Mlp2,
            "mlp3" => Self::Mlp3,
            "mlp4" => Self::Mlp4,
            "mlp5" => Self::Mlp5,
            "armor" => Self::Armor,
            "aerial" => Self::Aerial,
            other => {
                return Err(format!(
                    "unknown --target '{other}' (mlp, mlp2, mlp3, mlp4, mlp5, armor, aerial)"
                ));
            }
        })
    }
    /// (old doctrine = frozen opponent, new doctrine = trained slot) for the networks.
    fn doctrines(self) -> (Doctrine, Doctrine) {
        match self {
            Self::Mlp => (Doctrine::Mlp, Doctrine::Mlp21),
            Self::Mlp2 => (Doctrine::Mlp2, Doctrine::Mlp2V21),
            Self::Mlp3 => (Doctrine::Mlp3, Doctrine::Mlp3V21),
            Self::Mlp4 => (Doctrine::Mlp4, Doctrine::Mlp4V21),
            Self::Mlp5 | Self::Armor | Self::Aerial => (Doctrine::Mlp5, Doctrine::Mlp5V21),
        }
    }
    fn output(self) -> PathBuf {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
        match self {
            Self::Armor => data.join("armor-policy.json"),
            Self::Aerial => data.join("aerial-policy.json"),
            _ => data.join(format!("{}-policy.json", v21_file_stem(self.doctrines().1))),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Mlp => "mlp",
            Self::Mlp2 => "mlp2",
            Self::Mlp3 => "mlp3",
            Self::Mlp4 => "mlp4",
            Self::Mlp5 => "mlp5",
            Self::Armor => "armor",
            Self::Aerial => "aerial",
        }
    }
}

/// Everything fixed for a run: the frozen policies and the compositions.
struct Setup {
    target: Target,
    base: TeamBehaviour,
    /// Doctrine the trained side and the frozen opponent use for ground units in armor/aerial runs.
    frozen_doctrine: Doctrine,
    armor_partner: ArmorPolicy,
    aerial_partner: AerialPolicy,
    compositions: Vec<(String, ExperimentConfig, GroundExperimentExt)>,
}

#[derive(Clone, Copy)]
struct Job {
    seed: u64,
    mirrored: bool,
    board: BoardSize,
    /// Index into `Setup::compositions`.
    lineup: usize,
    /// Opponent pool: 0 = frozen old self, 1 = utility.
    opponent: usize,
}

fn splitmix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Training games: board, line-up and opponent drawn from the seed, both assignments played.
fn training_jobs(seeds: std::ops::Range<u64>, lineups: usize) -> Vec<Job> {
    seeds
        .flat_map(|seed| {
            let h = splitmix(seed);
            let job = Job {
                seed,
                mirrored: false,
                board: TRAIN_BOARDS[((h / lineups as u64) % 4) as usize],
                lineup: (h % lineups as u64) as usize,
                opponent: ((h / (4 * lineups as u64)) % 2) as usize,
            };
            [
                job,
                Job {
                    mirrored: true,
                    ..job
                },
            ]
        })
        .collect()
}

/// Validation games: every validation seed on every board slot (half of them 60x43), the
/// symmetric line-ups and both opponents rotated over the slots, mirrored: 12 x 4 x 2 = 96.
fn validation_jobs() -> Vec<Job> {
    VALIDATION_SEEDS
        .flat_map(|seed| {
            TRAIN_BOARDS
                .iter()
                .enumerate()
                .flat_map(move |(k, &board)| {
                    let job = Job {
                        seed,
                        mirrored: false,
                        board,
                        lineup: ((seed as usize) + k) % LINEUPS.len(),
                        opponent: ((seed as usize) + k) % 2,
                    };
                    [
                        job,
                        Job {
                            mirrored: true,
                            ..job
                        },
                    ]
                })
        })
        .collect()
}

impl Setup {
    fn behaviour(
        &self,
        theta: &[f64],
        job: Job,
    ) -> Result<HybridGroundBehaviour<TeamBehaviour>, String> {
        let mut tb = self.base.clone();
        let (old, new) = self.target.doctrines();
        let opponent = if job.opponent == 1 {
            Doctrine::Utility
        } else {
            old
        };
        let f32s = || theta.iter().map(|&x| x as f32).collect::<Vec<f32>>();
        let mut armor = None;
        let mut aerial = None;
        let (trained, other) = match self.target {
            Target::Mlp => {
                tb.mlp_v21_policy = Arc::new(MlpPolicy::from_flat(&f32s())?);
                (new, opponent)
            }
            Target::Mlp2 => {
                tb.mlp2_v21_policy = Arc::new(MlpV2Policy::from_flat(&f32s())?);
                (new, opponent)
            }
            Target::Mlp3 => {
                tb.mlp3_v21_policy = Arc::new(MlpV3Policy::from_flat(&f32s())?);
                (new, opponent)
            }
            Target::Mlp4 => {
                tb.mlp4_v21_policy = Arc::new(MlpV3Policy::from_flat(&f32s())?);
                (new, opponent)
            }
            Target::Mlp5 => {
                tb.mlp5_v21_policy = Arc::new(MlpV3Policy::from_flat(&f32s())?);
                (new, opponent)
            }
            Target::Armor | Target::Aerial => {
                if self.target == Target::Armor {
                    armor = Some(ArmorPolicy::from_flat(theta)?);
                    aerial = Some(self.aerial_partner.clone());
                } else {
                    armor = Some(self.armor_partner.clone());
                    aerial = Some(AerialPolicy::from_flat(theta)?);
                }
                let frozen = self.frozen_doctrine;
                (
                    frozen,
                    if job.opponent == 1 {
                        Doctrine::Utility
                    } else {
                        frozen
                    },
                )
            }
        };
        // Side A (the trained side) is red, or blue in the mirrored game.
        let (red, blue) = if job.mirrored {
            (other, trained)
        } else {
            (trained, other)
        };
        tb.red = red;
        tb.blue = blue;
        let hybrid = HybridGroundBehaviour::new(tb);
        Ok(if job.mirrored {
            hybrid
                .with_armor_policies(None, armor)
                .with_aerial_policies(None, aerial)
        } else {
            hybrid
                .with_armor_policies(armor, None)
                .with_aerial_policies(aerial, None)
        })
    }

    /// (side-A win score 1 / 0.5 / 0, side-A points minus side-B points)
    fn play(&self, theta: &[f64], job: Job) -> Result<(f64, f64), String> {
        let (_, config, ext) = &self.compositions[job.lineup];
        let mut config = config.clone();
        let mut ext = ext.clone();
        config.seed = job.seed;
        config.duration_ticks = board_duration(config.duration_ticks, BASE_BOARD, job.board);
        ext.board = (job.board != BASE_BOARD).then_some(job.board);
        if job.mirrored {
            ext.observation = ext.observation.swapped();
            let (red, blue) = (
                ext.composition.remove("red"),
                ext.composition.remove("blue"),
            );
            ext.composition.extend(red.map(|c| ("blue".to_owned(), c)));
            ext.composition.extend(blue.map(|c| ("red".to_owned(), c)));
        }
        let duration = config.duration_ticks;
        let mut coord = build_experiment_with(config, &ext, self.behaviour(theta, job)?, NoopPub)?;
        coord.start()?;
        let mut ticks = 0;
        while coord.lifecycle() != Lifecycle::Stopped {
            coord.step()?;
            ticks += 1;
            if decided_early(&coord.simulation.world, ScoringRule::Authoritative) {
                let _ = coord.simulation.stop();
                break;
            }
            if ticks > duration + 2 {
                return Err(format!("seed {} did not terminate", job.seed));
            }
        }
        let r = match_result(
            &coord.simulation.world,
            duration,
            ScoringRule::Authoritative,
        );
        let side_a = if job.mirrored { "blue" } else { "red" };
        let (a, b) = if job.mirrored {
            (&r.blue, &r.red)
        } else {
            (&r.red, &r.blue)
        };
        let outcome = match r.winner.as_str() {
            "draw" => 0.5,
            w if w == side_a => 1.0,
            _ => 0.0,
        };
        Ok((outcome, (a.total_points - b.total_points) as f64))
    }
}

/// (side-A win score, side-A minus side-B points) of one game.
type GameResult = Result<(f64, f64), String>;

/// Play every (candidate, job) pair on `threads` workers; results come back in input order.
fn play_all(
    setup: &Setup,
    thetas: &[Vec<f64>],
    jobs: &[Job],
    threads: usize,
) -> Result<Vec<Vec<(f64, f64)>>, String> {
    let work: Vec<(usize, usize)> = (0..thetas.len())
        .flat_map(|c| (0..jobs.len()).map(move |j| (c, j)))
        .collect();
    let next = Mutex::new(0usize);
    let out: Mutex<Vec<Option<GameResult>>> = Mutex::new(vec![None; work.len()]);
    std::thread::scope(|s| {
        for _ in 0..threads.min(work.len()) {
            s.spawn(|| {
                loop {
                    let k = {
                        let mut i = next.lock().unwrap();
                        if *i >= work.len() {
                            break;
                        }
                        *i += 1;
                        *i - 1
                    };
                    let (c, j) = work[k];
                    let r = setup.play(&thetas[c], jobs[j]);
                    out.lock().unwrap()[k] = Some(r);
                }
            });
        }
    });
    let flat: Vec<(f64, f64)> = out
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|r| r.expect("every job ran"))
        .collect::<Result<_, _>>()?;
    Ok(flat.chunks(jobs.len()).map(<[_]>::to_vec).collect())
}

#[derive(Clone, Copy, Default)]
struct Validation {
    win_score: f64,
    points_diff: f64,
    wins: usize,
    losses: usize,
    draws: usize,
}

/// Score of `games`; with `only`, of the games played on that board.
fn validation(games: &[(f64, f64)], jobs: &[Job], only: Option<BoardSize>) -> Validation {
    let games: Vec<(f64, f64)> = games
        .iter()
        .zip(jobs)
        .filter(|(_, j)| only.is_none_or(|b| j.board == b))
        .map(|(g, _)| *g)
        .collect();
    let n = games.len().max(1) as f64;
    Validation {
        win_score: games.iter().map(|g| g.0).sum::<f64>() / n,
        points_diff: games.iter().map(|g| g.1).sum::<f64>() / n,
        wins: games.iter().filter(|g| g.0 == 1.0).count(),
        losses: games.iter().filter(|g| g.0 == 0.0).count(),
        draws: games.iter().filter(|g| g.0 == 0.5).count(),
    }
}

fn val_json(v: &Validation) -> Value {
    json!({ "win_score": v.win_score, "points_diff_mean": v.points_diff, "wins": v.wins, "losses": v.losses, "draws": v.draws, "games": v.wins + v.losses + v.draws })
}

/// Overall and 60x43-only scores of one set of validation games.
fn val_both(games: &[(f64, f64)], jobs: &[Job]) -> (Validation, Validation) {
    (
        validation(games, jobs, None),
        validation(games, jobs, Some(TARGET_BOARD)),
    )
}

fn val_line(label: &str, (all, target): &(Validation, Validation)) -> String {
    format!(
        "{label}: win score {:.3} ({}W-{}L-{}D of {}) points diff {:+.2} | 60x43 only {:.3} ({}W-{}L-{}D of {})",
        all.win_score,
        all.wins,
        all.losses,
        all.draws,
        all.wins + all.losses + all.draws,
        all.points_diff,
        target.win_score,
        target.wins,
        target.losses,
        target.draws,
        target.wins + target.losses + target.draws
    )
}

fn read_json<T: serde::de::DeserializeOwned>(path: &PathBuf) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let option = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let num = |flag: &str, default: f64| -> Result<f64, String> {
        option(flag).map_or(Ok(default), |v| {
            v.parse().map_err(|_| format!("{flag}: bad number '{v}'"))
        })
    };
    let target = Target::parse(&option("--target").ok_or("--target is required")?)?;
    let threads = num(
        "--threads",
        std::thread::available_parallelism().map_or(4.0, |n| n.get().min(12) as f64),
    )? as usize;
    let generations = num("--gens", 40.0)? as usize;
    let pop_pairs = num("--pop-pairs", 6.0)? as usize;
    let seeds_per_gen = num("--seeds-per-gen", 4.0)? as u64;
    let is_kind = matches!(target, Target::Armor | Target::Aerial);
    let sigma = num("--sigma", if is_kind { 0.15 } else { 0.08 })?;
    let lr = num("--lr", if is_kind { 0.06 } else { 0.04 })?;
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");

    let mut base = trained_team_behaviour(Doctrine::Utility, Doctrine::Utility)?;
    // Armor/aerial runs freeze the retrained mlp5-21 if its gate passed, else the old mlp5.
    let frozen_doctrine = match read_json::<MlpV3Policy>(&data.join("mlp5-v21-policy.json")) {
        Some(p) if is_kind => {
            base.mlp5_v21_policy = Arc::new(p);
            Doctrine::Mlp5V21
        }
        _ => Doctrine::Mlp5,
    };
    let armor_partner = read_json(&data.join("armor-policy.json")).unwrap_or_default();
    // Round 2: the partner drone plays with the trained aerial weights when they exist.
    let aerial_partner = read_json(&data.join("aerial-policy.json")).unwrap_or_default();
    // Line-ups: experiment I's settings with each symmetric LINEUPS composition (indices 0..3,
    // also the validation line-ups); non-drone targets also train on experiment G armor_vs_ground.
    let (_, i_config, i_ext) = load_experiment_arms("i")?
        .into_iter()
        .next()
        .ok_or("experiment I has no arms")?;
    let mut compositions = Vec::new();
    for (g, t, a) in LINEUPS {
        let side: BTreeMap<String, usize> =
            [("GroundUnit", g), ("ArmoredUnit", t), ("AerialUnit", a)]
                .into_iter()
                .map(|(k, n)| (k.to_owned(), n))
                .collect();
        let mut ext = i_ext.clone();
        ext.composition = [("red".to_owned(), side.clone()), ("blue".to_owned(), side)].into();
        compositions.push((format!("{g}G+{t}T+{a}D"), i_config.clone(), ext));
    }
    if target != Target::Aerial {
        compositions.extend(
            load_experiment_arms("g")?
                .into_iter()
                .filter(|(n, _, _)| n == "armor_vs_ground")
                .map(|(n, c, e)| (format!("{} / {n}", c.id), c, e)),
        );
    }
    let setup = Setup {
        target,
        base,
        frozen_doctrine,
        armor_partner,
        aerial_partner,
        compositions,
    };

    let flat = |v: Vec<f32>| v.into_iter().map(f64::from).collect::<Vec<f64>>();
    // Original weights: the pre-2.1 network file, or the reference kind weights.
    let original_theta: Vec<f64> = match target {
        Target::Mlp => flat(setup.base.mlp_policy.to_flat()),
        Target::Mlp2 => flat(setup.base.mlp2_policy.to_flat()),
        Target::Mlp3 => flat(setup.base.mlp3_policy.to_flat()),
        Target::Mlp4 => flat(setup.base.mlp4_policy.to_flat()),
        Target::Mlp5 => flat(setup.base.mlp5_policy.to_flat()),
        Target::Armor => ArmorPolicy::default().to_flat(),
        Target::Aerial => AerialPolicy::default().to_flat(),
    };
    let out = target.output();
    // Round-1 weights: the file train_v21 saved before (absent when its gate failed: mlp4).
    let round1_theta: Option<Vec<f64>> = match target {
        Target::Mlp => read_json::<MlpPolicy>(&out).map(|p| flat(p.to_flat())),
        Target::Mlp2 => read_json::<MlpV2Policy>(&out).map(|p| flat(p.to_flat())),
        Target::Mlp3 | Target::Mlp4 | Target::Mlp5 => {
            read_json::<MlpV3Policy>(&out).map(|p| flat(p.to_flat()))
        }
        Target::Armor => read_json::<ArmorPolicy>(&out).map(|p| p.to_flat()),
        Target::Aerial => read_json::<AerialPolicy>(&out).map(|p| p.to_flat()),
    };
    let start_theta = round1_theta
        .clone()
        .unwrap_or_else(|| original_theta.clone());
    // Kind weights live on very different scales: search in units of each starting weight.
    let scale: Vec<f64> = start_theta
        .iter()
        .map(|w| if is_kind { w.abs().max(1.0) } else { 1.0 })
        .collect();
    let to_theta = |z: &[f64]| {
        z.iter()
            .zip(&scale)
            .map(|(z, s)| z * s)
            .collect::<Vec<f64>>()
    };
    let mut z: Vec<f64> = start_theta.iter().zip(&scale).map(|(w, s)| w / s).collect();
    let dim = z.len();
    let val_jobs = validation_jobs();
    let started = Instant::now();

    println!(
        "=== train_v21 round 2 --target {} | {} params | {} line-ups | boards 50x25, 50x35, 60x43 (x2) | frozen ground doctrine {} | warm start {} | threads {threads} ===",
        target.name(),
        dim,
        setup.compositions.len(),
        if is_kind {
            setup.frozen_doctrine.as_str()
        } else {
            target.doctrines().0.as_str()
        },
        if round1_theta.is_some() {
            "round-1 file"
        } else {
            "original weights"
        },
    );
    let mut first_thetas = vec![original_theta.clone()];
    first_thetas.extend(round1_theta.clone());
    let first = play_all(&setup, &first_thetas, &val_jobs, threads)?;
    let original_val = val_both(&first[0], &val_jobs);
    let round1_val = first.get(1).map(|g| val_both(g, &val_jobs));
    println!(
        "{} [{:.1}s]",
        val_line("original weights on validation", &original_val),
        started.elapsed().as_secs_f64()
    );
    if let Some(r1) = &round1_val {
        println!("{}", val_line("round-1 file on validation", r1));
    }
    if args.iter().any(|a| a == "--timing") {
        println!(
            "timing only: {:.3} s per game at {threads} threads",
            started.elapsed().as_secs_f64() / (val_jobs.len() * first_thetas.len()) as f64
        );
        return Ok(());
    }

    let mut rng = Rng(0x2100_6000 ^ (target as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let (mut m, mut v) = (vec![0.0; dim], vec![0.0; dim]);
    let (beta1, beta2, eps) = (0.9, 0.999, 1e-8);
    // A checkpoint must beat the warm start (round-1 file, else the original weights).
    let mut best = (z.clone(), round1_val.unwrap_or(original_val), 0usize);
    let mut history = Vec::new();
    let mut stale_validations = 0;
    let mut generations_run = 0;
    for g in 1..=generations {
        generations_run = g;
        let cur_sigma = sigma * (1.0 - 0.5 * g as f64 / generations as f64);
        let first = TRAIN_SEED_START + (g as u64 - 1) * seeds_per_gen;
        let jobs = training_jobs(first..first + seeds_per_gen, setup.compositions.len());
        let mut noises = Vec::with_capacity(pop_pairs * 2);
        let mut thetas = Vec::with_capacity(pop_pairs * 2);
        for _ in 0..pop_pairs {
            let e: Vec<f64> = (0..dim).map(|_| rng.normal()).collect();
            for sign in [1.0, -1.0] {
                let zc: Vec<f64> = z
                    .iter()
                    .zip(&e)
                    .map(|(w, e)| w + sign * cur_sigma * e)
                    .collect();
                thetas.push(to_theta(&zc));
                noises.push(e.iter().map(|e| sign * e).collect::<Vec<f64>>());
            }
        }
        let results = play_all(&setup, &thetas, &jobs, threads)?;
        let fits: Vec<f64> = results
            .iter()
            .map(|games| {
                games
                    .iter()
                    .map(|(o, d)| o * 100.0 + d.clamp(-60.0, 60.0) * 0.5)
                    .sum::<f64>()
            })
            .collect();
        let mean = fits.iter().sum::<f64>() / fits.len() as f64;
        let std = (fits.iter().map(|f| (f - mean).powi(2)).sum::<f64>() / fits.len() as f64)
            .sqrt()
            .max(1e-6);
        let mut grad = vec![0.0; dim];
        for (f, e) in fits.iter().zip(&noises) {
            for (gj, ej) in grad.iter_mut().zip(e) {
                *gj += (f - mean) / std * ej;
            }
        }
        let t = g as f64;
        for j in 0..dim {
            let gj = grad[j] / (fits.len() as f64 * cur_sigma);
            m[j] = beta1 * m[j] + (1.0 - beta1) * gj;
            v[j] = beta2 * v[j] + (1.0 - beta2) * gj * gj;
            z[j] +=
                lr * (m[j] / (1.0 - beta1.powf(t))) / ((v[j] / (1.0 - beta2.powf(t))).sqrt() + eps);
        }
        let pop_score = results.iter().flatten().map(|g| g.0).sum::<f64>()
            / (results.len() * jobs.len()) as f64;
        println!(
            "gen {g:02}/{generations} [{:.0}s] population win score {pop_score:.3} mean fitness {mean:+.1}",
            started.elapsed().as_secs_f64()
        );
        if g % 4 == 0 || g == generations {
            let val = val_both(
                &play_all(&setup, &[to_theta(&z)], &val_jobs, threads)?[0],
                &val_jobs,
            );
            let improved = val.0.win_score > best.1.0.win_score;
            println!(
                "  {}{}",
                val_line(&format!("validation gen {g}"), &val),
                if improved { "  <- new best" } else { "" }
            );
            history.push(json!({ "generation": g, "validation": val_json(&val.0), "validation_60x43": val_json(&val.1), "new_best": improved }));
            if improved {
                best = (z.clone(), val, g);
                stale_validations = 0;
            } else {
                stale_validations += 1;
                if stale_validations >= 3 {
                    println!("  stopping: 3 validations without improvement");
                    break;
                }
            }
        }
    }

    let saved = best.2 > 0 && best.1.0.win_score > original_val.0.win_score;
    let log_dir = data.join("hybrid/training");
    std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    let stem = out
        .file_stem()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Keep round-1 evidence once: the first round-2 run moves the round-1 file and log aside.
    let keep_round1 = |from: &PathBuf, name: String| -> Result<(), String> {
        let to = log_dir.join(name);
        if from.exists() && !to.exists() {
            std::fs::rename(from, &to)
                .map_err(|e| format!("cannot move {} to {}: {e}", from.display(), to.display()))?;
            println!("kept round-1 evidence as {}", to.display());
        }
        Ok(())
    };
    if saved {
        keep_round1(&out, format!("{stem}-round1.json"))?;
        let theta = to_theta(&best.0);
        let f32s: Vec<f32> = theta.iter().map(|&x| x as f32).collect();
        let text = match target {
            Target::Mlp => serde_json::to_string_pretty(&MlpPolicy::from_flat(&f32s)?),
            Target::Mlp2 => serde_json::to_string_pretty(&MlpV2Policy::from_flat(&f32s)?),
            Target::Mlp3 | Target::Mlp4 | Target::Mlp5 => {
                serde_json::to_string_pretty(&MlpV3Policy::from_flat(&f32s)?)
            }
            Target::Armor => serde_json::to_string_pretty(&ArmorPolicy::from_flat(&theta)?),
            Target::Aerial => serde_json::to_string_pretty(&AerialPolicy::from_flat(&theta)?),
        }
        .map_err(|e| e.to_string())?;
        std::fs::write(&out, text + "\n")
            .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
        println!(
            "saved {} (validation win score original {:.3} / round-1 {} -> {:.3}, 60x43 {:.3})",
            out.display(),
            original_val.0.win_score,
            round1_val.map_or("none".to_owned(), |r| format!("{:.3}", r.0.win_score)),
            best.1.0.win_score,
            best.1.1.win_score
        );
    } else {
        println!(
            "gate not passed (best checkpoint did not beat original {:.3} and round-1 {}); no file written",
            original_val.0.win_score,
            round1_val.map_or("none".to_owned(), |r| format!("{:.3}", r.0.win_score)),
        );
    }

    let log_path = log_dir.join(format!("{}-v21-training.json", target.name()));
    keep_round1(
        &log_path,
        format!("{}-v21-training-round1.json", target.name()),
    )?;
    let log = json!({
        "schema": "groundsim-2.1-training-log/2",
        "round": 2,
        "target": target.name(),
        // The thread count is left out: it does not change the result.
        "command": args
            .iter()
            .enumerate()
            .filter(|(i, a)| *a != "--threads" && (*i == 0 || args[i - 1] != "--threads"))
            .map(|(_, a)| a.rsplit('/').next().unwrap_or(a))
            .collect::<Vec<_>>()
            .join(" "),
        "output_file": out.file_name().map(|f| f.to_string_lossy().into_owned()),
        "saved": saved,
        "gate": "save only if a training checkpoint's validation win score (draw = 0.5) over all 96 games is strictly greater than both the original weights' and the round-1 file's on the same games",
        "starting_weights": if round1_theta.is_some() { format!("round-1 file data/{}", out.file_name().unwrap_or_default().to_string_lossy()) } else if is_kind { "Default reference weights".to_owned() } else { format!("data/{}-policy.json", target.name()) },
        "original_weights": if is_kind { "Default reference weights".to_owned() } else { format!("data/{}-policy.json", target.name()) },
        "frozen_ground_doctrine": if is_kind { setup.frozen_doctrine.as_str() } else { target.doctrines().0.as_str() },
        "partner_kind_weights": match target {
            Target::Armor => json!({ "aerial": if read_json::<AerialPolicy>(&data.join("aerial-policy.json")).is_some() { "trained" } else { "reference" } }),
            Target::Aerial => json!({ "armor": if read_json::<ArmorPolicy>(&data.join("armor-policy.json")).is_some() { "trained" } else { "reference" } }),
            _ => json!("none: tank via the ground-unit wrapper, drone via the scripted player"),
        },
        "opponent_pool": "drawn per seed: frozen old self (networks) / frozen ground doctrine without kind agents (armor, aerial), and utility",
        "boards": { "training_slots": TRAIN_BOARDS.iter().map(|b| format!("{}x{}", b.width, b.height)).collect::<Vec<_>>(), "draw": "slot = splitmix64(seed) / line-ups mod 4; 60x43 fills two of four slots", "duration_rule": "80 x (width + height) / (50 + 25), rounded up" },
        "lineups": setup.compositions.iter().map(|(name, _, _)| name.clone()).collect::<Vec<_>>(),
        "hyperparameters": { "max_generations": generations, "population": pop_pairs * 2, "seeds_per_generation": seeds_per_gen, "games_per_candidate": seeds_per_gen * 2, "sigma": sigma, "lr": lr, "validate_every": 4, "patience_validations": 3 },
        "generations_run": generations_run,
        "best_generation": best.2,
        "training_seeds": { "first": TRAIN_SEED_START, "last": TRAIN_SEED_START + generations_run as u64 * seeds_per_gen - 1, "mirrored": true },
        "validation_seeds": { "first": VALIDATION_SEEDS.start(), "last": VALIDATION_SEEDS.end(), "mirrored": true, "games": val_jobs.len(), "games_60x43": val_jobs.iter().filter(|j| j.board == TARGET_BOARD).count(), "spread": "every seed on every board slot; line-up (seed + slot) mod 3 of the symmetric line-ups; opponent (seed + slot) mod 2" },
        "validation_original": val_json(&original_val.0),
        "validation_original_60x43": val_json(&original_val.1),
        "validation_round1": round1_val.map(|r| val_json(&r.0)),
        "validation_round1_60x43": round1_val.map(|r| val_json(&r.1)),
        "validation_best": val_json(&best.1.0),
        "validation_best_60x43": val_json(&best.1.1),
        "validation_history": history,
        "timing": { "wall_seconds": started.elapsed().as_secs_f64(), "threads": threads },
    });
    std::fs::write(
        &log_path,
        serde_json::to_string_pretty(&log).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    println!(
        "wrote {} [{:.0}s total]",
        log_path.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
