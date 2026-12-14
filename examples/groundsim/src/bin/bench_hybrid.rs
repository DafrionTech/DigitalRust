//! 100-game mirrored hybrid benchmark comparing Team V4 (per-unit V4 + Log V4 + Med V4)
//! against Team V3 (V3 + legacy SupportPolicy) across all 6 scenarios (A-F).
//!
//! GroundSim 2.1: with `--experiment` it becomes the configurable experiment runner instead
//! (see `experiment_main` and `docs/simulation/groundsim-2.1/reproducibility.md`). Without that
//! flag the pre-2.1 benchmark above runs unchanged.

use std::collections::{BTreeMap, BTreeSet};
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

#[derive(Default)]
struct Tracker {
    log_targets: BTreeMap<String, BTreeSet<String>>,
    log_deliv: BTreeMap<String, u64>,
    med_targets: BTreeMap<String, BTreeSet<String>>,
    med_heals: BTreeMap<String, u64>,
    med_hp: BTreeMap<String, u64>,
}

#[derive(Clone, Default)]
struct TrackPub(Arc<Mutex<Tracker>>);
impl Publisher for TrackPub {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        let Some(actor) = event.entity_id.as_ref() else {
            return Ok(());
        };
        let mut t = self.0.lock().unwrap();
        match event.event_type.as_str() {
            "hybrid.resource_transferred" => {
                *t.log_deliv.entry(actor.clone()).or_insert(0) += 1;
                if let Some(target) = event.payload.get("target").and_then(|v| v.as_str()) {
                    t.log_targets
                        .entry(actor.clone())
                        .or_default()
                        .insert(target.to_owned());
                }
            }
            "hybrid.medical_completed" => {
                *t.med_heals.entry(actor.clone()).or_insert(0) += 1;
                let hp = event
                    .payload
                    .get("medical_used")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                *t.med_hp.entry(actor.clone()).or_insert(0) += hp;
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
struct BenchStats {
    games: u64,
    v4_wins: u64,
    v3_wins: u64,
    draws: u64,
    v4_alive: u64,
    v3_alive: u64,
    v4_score: i64,
    v3_score: i64,
    v4_log_deliv: u64,
    v3_log_deliv: u64,
    v4_log_uniq: u64,
    v3_log_uniq: u64,
    v4_med_heals: u64,
    v3_med_heals: u64,
    v4_med_hp: u64,
    v3_med_hp: u64,
}

impl BenchStats {
    fn add(&mut self, o: Self) {
        self.games += o.games;
        self.v4_wins += o.v4_wins;
        self.v3_wins += o.v3_wins;
        self.draws += o.draws;
        self.v4_alive += o.v4_alive;
        self.v3_alive += o.v3_alive;
        self.v4_score += o.v4_score;
        self.v3_score += o.v3_score;
        self.v4_log_deliv += o.v4_log_deliv;
        self.v3_log_deliv += o.v3_log_deliv;
        self.v4_log_uniq += o.v4_log_uniq;
        self.v3_log_uniq += o.v3_log_uniq;
        self.v4_med_heals += o.v4_med_heals;
        self.v3_med_heals += o.v3_med_heals;
        self.v4_med_hp += o.v4_med_hp;
        self.v3_med_hp += o.v3_med_hp;
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--experiment" || a == "--help") {
        return experiment_main(&args).map_err(Into::into);
    }
    let failed_games = std::sync::atomic::AtomicU64::new(0);
    let cfgs: [(&str, ExperimentConfig); 6] = [
        (
            "A (Baseline)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_a_baseline.json"
            ))?,
        ),
        (
            "B (Scarcity)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_b_scarcity.json"
            ))?,
        ),
        (
            "C (Disruption)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_c_disruption.json"
            ))?,
        ),
        (
            "D (Delayed Svc)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_d_delayed_services.json"
            ))?,
        ),
        (
            "E (Intervention)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_e_human_intervention.json"
            ))?,
        ),
        (
            "F (Delayed Info)",
            serde_json::from_str(include_str!(
                "../../data/hybrid/experiments/experiment_f_incomplete_info.json"
            ))?,
        ),
    ];

    let use_v5 = std::env::args().any(|a| a == "--v5" || a == "v5");
    let fighter_label = if use_v5 { "V5" } else { "V4" };
    let v4: Arc<MlpV3Policy> = if use_v5 {
        Arc::new(serde_json::from_str(include_str!(
            "../../data/mlp5-policy.json"
        ))?)
    } else {
        Arc::new(serde_json::from_str(include_str!(
            "../../data/mlp4-policy.json"
        ))?)
    };
    let v3: Arc<MlpV3Policy> = Arc::new(serde_json::from_str(include_str!(
        "../../data/mlp3-policy.json"
    ))?);
    let log_v4 = LogV4Policy::load_default().to_support_policy();
    let med_v4 = MedV4Policy::load_default().to_support_policy();
    let legacy_sup = SupportPolicy::load_default();

    // 50 distinct seeds x 2 mirrored sides = 100 games across scenarios A-F
    let mut jobs: Vec<(usize, u64, bool)> = Vec::with_capacity(100);
    for s in 0..50u64 {
        let scen_idx = (s as usize) % cfgs.len();
        let seed = 9000 + s;
        jobs.push((scen_idx, seed, true));
        jobs.push((scen_idx, seed, false));
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let start = Instant::now();
    let job_idx = Arc::new(Mutex::new(0usize));
    let per_scen = Arc::new(Mutex::new([BenchStats::default(); 6]));

    std::thread::scope(|s| {
        for _ in 0..threads.min(jobs.len()) {
            let job_idx = job_idx.clone();
            let per_scen = per_scen.clone();
            let jobs = &jobs;
            let cfgs = &cfgs;
            let v4 = v4.clone();
            let v3 = v3.clone();
            let log_v4 = &log_v4;
            let med_v4 = &med_v4;
            let legacy_sup = &legacy_sup;
            let failed_games = &failed_games;
            s.spawn(move || {
                let mut local = [BenchStats::default(); 6];
                loop {
                    let k = {
                        let mut idx = job_idx.lock().unwrap();
                        if *idx >= jobs.len() {
                            break;
                        }
                        let cur = *idx;
                        *idx += 1;
                        cur
                    };
                    let (si, seed, v4_is_red) = jobs[k];
                    let mut cfg = cfgs[si].1.clone();
                    cfg.seed = seed;
                    cfg.duration_ticks = 80;

                    let model = load_groundsim_hybrid_metamodel().expect("metamodel");
                    let mut scenario = load_groundsim_hybrid_scenario().expect("scenario");
                    scenario.id = cfg.id.clone();
                    scenario.seed = seed;
                    scenario.tick_ms = cfg.tick_ms;
                    scenario.duration_ticks = cfg.duration_ticks;
                    apply_seeded_strategies(&mut scenario);

                    // Assign individual per-unit V4 neural agents on V4 side, V3 on V3 side.
                    let mut unit_mlps = BTreeMap::new();
                    let mut unit_sup = BTreeMap::new();
                    let (v4_prefix, v3_prefix) = if v4_is_red {
                        ("red", "blue")
                    } else {
                        ("blue", "red")
                    };
                    for i in 1..=10 {
                        unit_mlps.insert(format!("{v4_prefix}-{i}"), v4.clone());
                    }
                    for i in 1..=2 {
                        unit_sup.insert(format!("{v4_prefix}-log-{i}"), log_v4.clone());
                        unit_sup.insert(format!("{v4_prefix}-med-{i}"), med_v4.clone());
                        unit_sup.insert(format!("{v3_prefix}-log-{i}"), legacy_sup.clone());
                        unit_sup.insert(format!("{v3_prefix}-med-{i}"), legacy_sup.clone());
                    }

                    let engine = Krabmaga::new(model.autonomous(&scenario));
                    let inner = TeamBehaviour::new(Doctrine::Mlp3, Doctrine::Mlp3)
                        .with_mlp3_policy(v3.clone())
                        .with_unit_mlp_policies(unit_mlps);
                    let behaviour =
                        HybridGroundBehaviour::new(inner).with_unit_support_policies(unit_sup);
                    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile()).expect("xmile");
                    let bindings = load_groundsim_bindings().expect("bindings");
                    let tracker = TrackPub::default();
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
                    if coord.run_accelerated().is_err() {
                        // A failed simulation is not a game: report it, never score it.
                        failed_games.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        continue;
                    }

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

                    let t = tracker.0.lock().unwrap();
                    let team_sup = |prefix: &str| -> (u64, u64, u64, u64) {
                        let mut lu = BTreeSet::new();
                        let mut ld = 0u64;
                        let mut mh = 0u64;
                        let mut mhp = 0u64;
                        for i in 1..=2 {
                            let lid = format!("{prefix}-log-{i}");
                            if let Some(s) = t.log_targets.get(&lid) {
                                lu.extend(s.iter().cloned());
                            }
                            ld += t.log_deliv.get(&lid).copied().unwrap_or(0);
                            let mid = format!("{prefix}-med-{i}");
                            mh += t.med_heals.get(&mid).copied().unwrap_or(0);
                            mhp += t.med_hp.get(&mid).copied().unwrap_or(0);
                        }
                        (lu.len() as u64, ld, mh, mhp)
                    };
                    let (r_lu, r_ld, r_mh, r_mhp) = team_sup("red");
                    let (b_lu, b_ld, b_mh, b_mhp) = team_sup("blue");

                    let (v4a, v3a, v4s, v3s, v4lu, v3lu, v4ld, v3ld, v4mh, v3mh, v4mhp, v3mhp) =
                        if v4_is_red {
                            (
                                r_alive, b_alive, r_sc, b_sc, r_lu, b_lu, r_ld, b_ld, r_mh, b_mh,
                                r_mhp, b_mhp,
                            )
                        } else {
                            (
                                b_alive, r_alive, b_sc, r_sc, b_lu, r_lu, b_ld, r_ld, b_mh, r_mh,
                                b_mhp, r_mhp,
                            )
                        };

                    let st = &mut local[si];
                    st.games += 1;
                    st.v4_alive += v4a;
                    st.v3_alive += v3a;
                    st.v4_score += v4s;
                    st.v3_score += v3s;
                    st.v4_log_uniq += v4lu;
                    st.v3_log_uniq += v3lu;
                    st.v4_log_deliv += v4ld;
                    st.v3_log_deliv += v3ld;
                    st.v4_med_heals += v4mh;
                    st.v3_med_heals += v3mh;
                    st.v4_med_hp += v4mhp;
                    st.v3_med_hp += v3mhp;
                    if v4a > v3a || (v4a == v3a && v4s > v3s) {
                        st.v4_wins += 1;
                    } else if v3a > v4a || (v4a == v3a && v3s > v4s) {
                        st.v3_wins += 1;
                    } else {
                        st.draws += 1;
                    }
                }
                let mut g = per_scen.lock().unwrap();
                for i in 0..6 {
                    g[i].add(local[i]);
                }
            });
        }
    });

    let stats = *per_scen.lock().unwrap();
    let mut tot = BenchStats::default();
    println!(
        "=== 100-Game Mirrored Benchmark: (Per-Unit {fighter_label} + Log V4 + Med V4) vs (V3 + Legacy Support) ===\n\
         Duration: 80 ticks/game | Threads: {threads} | Elapsed: {:.1}s\n",
        start.elapsed().as_secs_f64()
    );
    for (i, (name, _)) in cfgs.iter().enumerate() {
        let s = stats[i];
        tot.add(s);
        let n = s.games.max(1) as f64;
        println!(
            "  {name:<17} ({:2}g): {fighter_label} {:2}W - {:2}L - {:2}D ({:5.1}%) | Surv {:.1}% vs {:.1}% | Score {:4}/{:4}",
            s.games,
            s.v4_wins,
            s.v3_wins,
            s.draws,
            (s.v4_wins as f64 / n) * 100.0,
            (s.v4_alive as f64 / (n * 10.0)) * 100.0,
            (s.v3_alive as f64 / (n * 10.0)) * 100.0,
            s.v4_score,
            s.v3_score,
        );
    }
    let n = tot.games.max(1) as f64;
    println!("\n--- OVERALL (100 mirrored games across A-F) ---");
    println!(
        "  Record:          {fighter_label} {}W - {}L - {}D  ({fighter_label} Win Rate: {:.1}%)",
        tot.v4_wins,
        tot.v3_wins,
        tot.draws,
        (tot.v4_wins as f64 / n) * 100.0
    );
    println!(
        "  Unit Survival:   {fighter_label} {:.1}%  vs  V3 {:.1}%",
        (tot.v4_alive as f64 / (n * 10.0)) * 100.0,
        (tot.v3_alive as f64 / (n * 10.0)) * 100.0
    );
    println!(
        "  Combat Score:    {fighter_label} {}  vs  V3 {}  (avg {:.1} vs {:.1}/game)",
        tot.v4_score,
        tot.v3_score,
        tot.v4_score as f64 / n,
        tot.v3_score as f64 / n
    );
    println!(
        "  Log V4 vs Base:  {:.1} vs {:.1} deliveries/game | {:.2} vs {:.2} unique units served/game",
        tot.v4_log_deliv as f64 / n,
        tot.v3_log_deliv as f64 / n,
        tot.v4_log_uniq as f64 / n,
        tot.v3_log_uniq as f64 / n
    );
    println!(
        "  Med V4 vs Base:  {:.1} vs {:.1} heals/game | {:.1} vs {:.1} HP restored/game",
        tot.v4_med_heals as f64 / n,
        tot.v3_med_heals as f64 / n,
        tot.v4_med_hp as f64 / n,
        tot.v3_med_hp as f64 / n
    );
    let failed = failed_games.load(std::sync::atomic::Ordering::Relaxed);
    if failed > 0 {
        println!("  FAILED: {failed} simulations failed and are excluded from every figure above");
    }
    Ok(())
}

const USAGE: &str = "\
bench_hybrid --experiment <a..n | file.json> [options]   GroundSim 2.1 experiment runner
  --arm <name>              run one arm of the experiment (default: every arm)
  --scenario <name|file>    hybrid | armor | armor-n | scenario file (default: from the experiment)
  --seeds <N>               number of seeds (default: 10)
  --seed-start <S>          first seed (default: the experiment's seed)
  --mirror                  also play every seed with the sides exchanged
  --red-agent <agent>       side A agent: a doctrine (fsm bt utility goap bdi rl mlp mlp2 mlp3 mlp4 mlp5,
                            retrained mlp-21 mlp2-21 mlp3-21 mlp4-21 mlp5-21) or llm-double;
                            append +kinds for the kind-specific tank and drone agents
  --blue-agent <agent>      side B agent
  --observation-mode <m>    legacy | local | shared | perfect | delayed:N | red=M,blue=M
  --duration-ticks <N>      time limit in ticks
  --scoring <rule>          authoritative (default) | legacy-bench | legacy-mcp | legacy-director
  --threads <N>             worker threads (default: available cores, at most 8)
  --output <file.json>      write the machine-readable result
Without --experiment the pre-2.1 100-game V4/V5-vs-V3 benchmark runs (optional --v5).";

/// GroundSim 2.1 configurable experiment runner. Flags override the experiment file for every arm.
fn experiment_main(args: &[String]) -> Result<(), String> {
    use groundsim::bench::{GameSpec, run_game, summarize};
    use serde_json::{Value, json};

    if args.iter().any(|a| a == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    const FLAGS: [&str; 12] = [
        "--experiment",
        "--arm",
        "--scenario",
        "--seeds",
        "--seed-start",
        "--red-agent",
        "--blue-agent",
        "--observation-mode",
        "--duration-ticks",
        "--scoring",
        "--threads",
        "--output",
    ];
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mirror" => i += 1,
            flag if FLAGS.contains(&flag) && i + 1 < args.len() => i += 2,
            other => return Err(format!("unknown or incomplete argument '{other}'\n{USAGE}")),
        }
    }
    let option = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let number = |flag: &str| -> Result<Option<u64>, String> {
        option(flag)
            .map(|v| {
                v.parse()
                    .map_err(|_| format!("{flag} needs a non-negative integer, got '{v}'"))
            })
            .transpose()
    };
    let experiment = option("--experiment").ok_or("--experiment is required")?;
    let mirror = args.iter().any(|a| a == "--mirror");
    let seeds = number("--seeds")?.unwrap_or(10);
    let threads = number("--threads")?.map_or_else(
        || {
            std::thread::available_parallelism()
                .map_or(4, |n| n.get())
                .min(8)
        },
        |n| (n as usize).max(1),
    );
    for flag in ["--red-agent", "--blue-agent"] {
        if let Some(agent) = option(flag)
            && agent != groundsim::bench::LLM_DOUBLE
        {
            groundsim::doctrine::parse_agent(&agent)?;
        }
    }

    let mut arms = groundsim::experiment::load_experiment_arms(&experiment)?;
    if let Some(only) = option("--arm") {
        arms.retain(|(name, _, _)| *name == only);
        if arms.is_empty() {
            return Err(format!("experiment '{experiment}' has no arm '{only}'"));
        }
    }
    let mut jobs = Vec::new();
    let mut manifest_arms = Vec::new();
    let mut uses_kinds = false;
    for (arm, mut config, mut ext) in arms {
        if let Some(v) = option("--scenario") {
            ext.scenario = Some(v);
        }
        if let Some(v) = option("--red-agent") {
            ext.red_agent = Some(v);
        }
        if let Some(v) = option("--blue-agent") {
            ext.blue_agent = Some(v);
        }
        if let Some(v) = option("--observation-mode") {
            ext.observation = groundsim::observation::ObservationPolicy::parse(&v)?;
        }
        if let Some(v) = option("--scoring") {
            ext.scoring = Some(groundsim::result::ScoringRule::parse(&v)?);
        }
        if let Some(v) = number("--duration-ticks")? {
            config.duration_ticks = v;
        }
        let seed_start = number("--seed-start")?.unwrap_or(config.seed);
        // Fail fast on an unknown agent or a retrained network whose file was not produced.
        for agent in [&ext.red_agent, &ext.blue_agent].into_iter().flatten() {
            if agent != groundsim::bench::LLM_DOUBLE {
                let (d, kinds) = groundsim::doctrine::parse_agent(agent)?;
                groundsim::experiment::trained_team_behaviour(d, d)?;
                uses_kinds |= kinds;
            }
        }
        manifest_arms.push(json!({
            "arm": arm, "experiment_id": config.id, "seed_start": seed_start, "seeds": seeds, "mirror": mirror,
            "duration_ticks": config.duration_ticks, "settings": ext,
        }));
        for seed in seed_start..seed_start + seeds {
            for mirrored in if mirror {
                vec![false, true]
            } else {
                vec![false]
            } {
                jobs.push(GameSpec {
                    experiment: experiment.clone(),
                    arm: arm.clone(),
                    config: config.clone(),
                    ext: ext.clone(),
                    seed,
                    mirrored,
                });
            }
        }
    }

    let start = Instant::now();
    let next = Mutex::new(0usize);
    let done: Mutex<Vec<(usize, Result<Value, String>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.min(jobs.len()) {
            scope.spawn(|| {
                loop {
                    let k = {
                        let mut idx = next.lock().unwrap();
                        if *idx >= jobs.len() {
                            break;
                        }
                        *idx += 1;
                        *idx - 1
                    };
                    // A panicking game is a failed game, not a crashed tournament.
                    let outcome = std::panic::catch_unwind(|| run_game(&jobs[k]))
                        .unwrap_or_else(|_| Err("simulation panicked".into()));
                    done.lock().unwrap().push((k, outcome));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(k, _)| *k);

    let mut report_arms = Vec::new();
    let mut failed_total = 0;
    println!(
        "=== GroundSim 2.1 experiment '{experiment}': {} games, {threads} threads, {:.1}s ===",
        jobs.len(),
        start.elapsed().as_secs_f64()
    );
    for arm in &manifest_arms {
        let name = arm["arm"].as_str().unwrap_or_default();
        let (mut games, mut failed) = (Vec::new(), Vec::new());
        for (k, outcome) in done.iter().filter(|(k, _)| jobs[*k].arm == name) {
            match outcome {
                Ok(game) => games.push(game.clone()),
                Err(error) => failed.push(json!({ "arm": name, "seed": jobs[*k].seed, "mirrored": jobs[*k].mirrored, "status": "failed", "error": error })),
            }
        }
        let summary = summarize(&games, failed.len());
        failed_total += failed.len();
        let s = &summary["side_a"];
        let p = &summary["paired_by_seed"];
        let agents = &arm["settings"];
        println!(
            "  {name:<32} A={} B={} obs={} | {}g {}f | A {}W-{}L-{}D | win score (draw=0.5) {:.3} seed bootstrap [{:.3}, {:.3}] | points diff {:+.2} [{:+.2}, {:+.2}] | red/blue/draw {}/{}/{}",
            agents["red_agent"].as_str().unwrap_or("utility"),
            agents["blue_agent"].as_str().unwrap_or("utility"),
            agents["observation"].as_str().unwrap_or("legacy"),
            summary["completed_games"],
            summary["failed_games"],
            s["wins"],
            s["losses"],
            s["draws"],
            p["win_score_mean"].as_f64().unwrap_or(f64::NAN),
            p["win_score_bootstrap_95"][0].as_f64().unwrap_or(f64::NAN),
            p["win_score_bootstrap_95"][1].as_f64().unwrap_or(f64::NAN),
            p["points_diff_mean"].as_f64().unwrap_or(f64::NAN),
            p["points_diff_bootstrap_95"][0]
                .as_f64()
                .unwrap_or(f64::NAN),
            p["points_diff_bootstrap_95"][1]
                .as_f64()
                .unwrap_or(f64::NAN),
            summary["side_assignment"]["red_wins"],
            summary["side_assignment"]["blue_wins"],
            summary["side_assignment"]["draws"],
        );
        for f in &failed {
            println!(
                "    FAILED seed {} mirrored {}: {}",
                f["seed"], f["mirrored"], f["error"]
            );
        }
        report_arms.push(json!({ "arm": name, "manifest": arm, "summary": summary, "failed": failed, "games": games }));
    }
    if failed_total > 0 {
        println!(
            "  {failed_total} failed games are listed above and excluded from every statistic"
        );
    }
    const SKIP: [&str; 2] = ["--output", "--threads"];
    let report = json!({
        "schema": "groundsim-2.1-experiment-result/1",
        "manifest": {
            "experiment": experiment,
            // The output path and thread count are left out so the same manifest always produces
            // the same document.
            "command": args
                .iter()
                .enumerate()
                .filter(|(i, a)| !SKIP.contains(&a.as_str()) && (*i == 0 || !SKIP.contains(&args[i - 1].as_str())))
                .map(|(_, a)| a.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            "groundsim_version": env!("CARGO_PKG_VERSION"),
            "external_inference": "none (local deterministic agents only)",
            // Which tank/drone weights the `+kinds` agents played with (reference or trained).
            "kind_agent_weights": if uses_kinds {
                groundsim::experiment::kind_agent_weights()
            } else {
                Value::Null
            },
            "arms": manifest_arms,
        },
        "arms": report_arms,
        "timing": { "wall_seconds": start.elapsed().as_secs_f64(), "threads": threads },
    });
    if let Some(path) = option("--output") {
        if let Some(dir) = std::path::Path::new(&path)
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
        {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(&path, text + "\n").map_err(|e| format!("cannot write {path}: {e}"))?;
        println!("  wrote {path}");
    }
    Ok(())
}
