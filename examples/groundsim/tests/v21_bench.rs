//! GroundSim 2.1 experiment framework tests: the `bench_hybrid --experiment` runner, its
//! reproducibility, mirrored assignments, failure reporting and the statistics it reports.

use groundsim::bench::{bootstrap_mean_95, entropy_bits, strip_timing, summarize, wilson_95};
use serde_json::{Value, json};
use std::process::Command;

fn bench(args: &[&str]) -> (bool, String, Option<Value>) {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("result.json");
    let run = Command::new(env!("CARGO_BIN_EXE_bench_hybrid"))
        .args(args)
        .arg("--output")
        .arg(&out)
        .output()
        .unwrap();
    let report = std::fs::read_to_string(&out)
        .ok()
        .map(|t| serde_json::from_str(&t).unwrap());
    (
        run.status.success(),
        String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr),
        report,
    )
}

#[test]
fn runner_is_reproducible_mirrored_and_independent_of_thread_count() {
    let args = [
        "--experiment",
        "j",
        "--seeds",
        "2",
        "--seed-start",
        "77",
        "--mirror",
        "--duration-ticks",
        "25",
    ];
    let (ok, stdout, report) = bench(&[&args[..], &["--threads", "1"]].concat());
    assert!(ok, "{stdout}");
    let mut first = report.unwrap();
    let mut second = bench(&[&args[..], &["--threads", "4"]].concat()).2.unwrap();
    strip_timing(&mut first);
    strip_timing(&mut second);
    // The thread count is not recorded (only under `timing`); nothing else may differ.
    assert!(
        !first["manifest"]["command"]
            .as_str()
            .unwrap()
            .contains("--threads")
    );
    assert_eq!(first, second, "same manifest, same document");

    assert_eq!(first["schema"], "groundsim-2.1-experiment-result/1");
    let arms = first["arms"].as_array().unwrap();
    assert_eq!(
        arms.iter()
            .map(|a| a["arm"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["control_shared", "shared_vs_local"]
    );
    let arm = &arms[1];
    let games = arm["games"].as_array().unwrap();
    assert_eq!(games.len(), 4, "2 seeds x 2 mirrored assignments");
    assert_eq!(arm["summary"]["completed_games"], 4);
    assert_eq!(arm["summary"]["failed_games"], 0);
    assert_eq!(arm["summary"]["independent_seeds"], 2);
    assert_eq!(arm["summary"]["conservation_violations"], 0);
    for (g, (seed, mirrored)) in
        games
            .iter()
            .zip([(77, false), (77, true), (78, false), (78, true)])
    {
        assert_eq!(
            (
                g["seed"].as_u64().unwrap(),
                g["mirrored"].as_bool().unwrap()
            ),
            (seed, mirrored)
        );
        // Side A (shared information) holds red normally and blue when mirrored; the policy follows it.
        assert_eq!(g["side_a"], if mirrored { "blue" } else { "red" });
        assert_eq!(
            g["observation"],
            if mirrored {
                "red=local,blue=shared"
            } else {
                "red=shared,blue=local"
            }
        );
        assert_eq!(
            g["metrics"][g["side_a"].as_str().unwrap()]["information"]["observation_mode"],
            "shared"
        );
        assert_eq!(g["scoring"], "authoritative");
        assert_eq!(g["status"], "completed");
        let outcome = match g["result"]["winner"].as_str().unwrap() {
            "draw" => "draw",
            w if w == g["side_a"] => "win",
            _ => "loss",
        };
        assert_eq!(g["a_outcome"], outcome);
        assert_eq!(
            g["timing"],
            Value::Null,
            "timing is stripped for comparison"
        );
    }
    assert_ne!(
        games[0]["result"], games[2]["result"],
        "different seeds are different games"
    );
    assert!(arm["summary"]["paired_by_seed"]["points_diff_bootstrap_95"].is_array());
}

#[test]
fn failed_games_are_reported_and_never_counted() {
    // An experiment whose composition cannot be fielded: every game fails to start.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.json");
    let mut exp: Value = serde_json::from_str(include_str!(
        "../data/hybrid/experiments/experiment_i_symmetric_mixed.json"
    ))
    .unwrap();
    exp["arms"] = json!([{ "name": "broken", "composition": { "red": { "ArmoredUnit": 9 } } }, { "name": "fine" }]);
    std::fs::write(&path, exp.to_string()).unwrap();
    let (ok, stdout, report) = bench(&[
        "--experiment",
        path.to_str().unwrap(),
        "--seeds",
        "1",
        "--duration-ticks",
        "5",
    ]);
    assert!(ok, "{stdout}");
    assert!(stdout.contains("FAILED seed"), "{stdout}");
    let report = report.unwrap();
    let broken = &report["arms"][0];
    assert_eq!(broken["summary"]["completed_games"], 0);
    assert_eq!(broken["summary"]["failed_games"], 1);
    assert_eq!(broken["games"], json!([]));
    assert!(
        broken["failed"][0]["error"]
            .as_str()
            .unwrap()
            .contains("composition asks for 9")
    );
    assert_eq!(report["arms"][1]["summary"]["completed_games"], 1);

    // Bad invocations fail loudly instead of running something else.
    assert!(!bench(&["--experiment", "zz"]).0);
    assert!(!bench(&["--experiment", "i", "--red-agent", "nonsense"]).0);
    assert!(!bench(&["--experiment", "i", "--sedes", "3"]).0);
}

#[test]
fn statistics_match_hand_computed_values() {
    let (lo, hi) = wilson_95(50.0, 100.0);
    assert!(
        (lo - 0.4038).abs() < 1e-3 && (hi - 0.5962).abs() < 1e-3,
        "{lo} {hi}"
    );
    assert_eq!(wilson_95(0.0, 0.0), (0.0, 1.0));
    assert!((entropy_bits([5, 5].into_iter()) - 1.0).abs() < 1e-12);
    assert_eq!(entropy_bits([7].into_iter()), 0.0);
    let sample = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let (lo, hi) = bootstrap_mean_95(&sample);
    assert_eq!(
        (lo, hi),
        bootstrap_mean_95(&sample),
        "bootstrap is deterministic"
    );
    assert!(lo < 4.5 && 4.5 < hi && lo > 2.5 && hi < 6.5, "{lo} {hi}");
    assert_eq!(bootstrap_mean_95(&[3.0; 5]), (3.0, 3.0));

    // Two seeds, mirrored. Seed 1: A wins both games. Seed 2: A wins as red, loses as blue.
    let game = |seed: u64, mirrored: bool, outcome: &str, diff: i64| {
        let side_a = if mirrored { "blue" } else { "red" };
        let winner = match outcome {
            "win" => side_a,
            "loss" => {
                if mirrored {
                    "red"
                } else {
                    "blue"
                }
            }
            _ => "draw",
        };
        json!({ "seed": seed, "mirrored": mirrored, "side_a": side_a, "a_outcome": outcome, "a_minus_b_points": diff,
                "result": { "winner": winner, "reason": "time_limit", "tick": 80 },
                "sd": { "conservation_violations": 0 },
                "metrics": { "red": { "shots": 10 }, "blue": { "shots": 20 } } })
    };
    let games = [
        game(1, false, "win", 10),
        game(1, true, "win", 6),
        game(2, false, "win", 4),
        game(2, true, "loss", -8),
    ];
    let s = summarize(&games, 3);
    assert_eq!(
        (
            s["completed_games"].as_u64(),
            s["failed_games"].as_u64(),
            s["independent_seeds"].as_u64()
        ),
        (Some(4), Some(3), Some(2))
    );
    assert_eq!(
        s["side_a"],
        json!({ "wins": 3, "losses": 1, "draws": 0, "win_pct": 75.0, "loss_pct": 25.0, "draw_pct": 0.0 })
    );
    assert_eq!(s["points_diff"]["mean"], 3.0);
    assert_eq!(s["points_diff"]["median"], 5.0);
    // Paired by seed: seed 1 -> (1.0, +8), seed 2 -> (0.5, -2).
    assert_eq!(s["paired_by_seed"]["win_score_mean"], 0.75);
    assert_eq!(s["paired_by_seed"]["points_diff_mean"], 3.0);
    // Side effect: red won 3 of 4 although A only "really" leads on seed 1.
    assert_eq!(s["side_assignment"]["red_wins"], 3);
    assert_eq!(s["side_assignment"]["a_as_blue"]["a_win_score"], 0.5);
    // Metrics follow side A across mirrored games: (10 + 20 + 10 + 20) / 4.
    assert_eq!(s["mean_metrics"]["side_a"]["shots"], 15.0);
    assert_eq!(s["balance_screen"]["within_45_55"], false);
}

#[test]
fn local_information_counts_what_each_piece_knew() {
    use groundsim::bench::sample_information;
    use groundsim::observation::ObservationMode;
    let mut entities = groundsim::experiment::load_scenario("armor")
        .unwrap()
        .entities;
    // red-1 sees blue-1 and red-2 sees blue-3; every other red piece is blind.
    for e in entities.iter_mut() {
        let at = match e.id.as_str() {
            "red-1" => Some((10, 0)),
            "blue-1" => Some((14, 0)),
            "red-2" => Some((2, 12)),
            "blue-3" => Some((8, 12)),
            _ => None,
        };
        if let Some((x, y)) = at {
            e.properties.insert("x".into(), json!(x));
            e.properties.insert("y".into(), json!(y));
        } else if e.properties.get("team") == Some(&json!("red")) {
            e.properties.insert("radar".into(), json!(0));
        } else if e.properties.get("team") == Some(&json!("blue")) && e.properties.contains_key("x")
        {
            e.properties.insert("x".into(), json!(45));
        }
    }
    let pieces = entities
        .iter()
        .filter(|e| groundsim::kinds::alive(e) && e.properties["team"] == "red")
        .count() as u64;
    let local = sample_information(&entities, "red", ObservationMode::Local, 4);
    let shared = sample_information(&entities, "red", ObservationMode::Shared, 4);
    assert_eq!(
        shared.seen,
        2 * pieces,
        "every piece knows both sightings when shared"
    );
    assert_eq!(local.seen, 2, "each spotter knows only its own sighting");
    assert_eq!(
        local.ids, shared.ids,
        "the union of what pieces knew is the same"
    );
    assert_eq!(local.alive_hostile, shared.alive_hostile);
}

#[test]
fn conditional_rates_are_averaged_over_the_games_that_have_them() {
    let game = |seed: u64, metrics: Value| {
        json!({ "seed": seed, "mirrored": false, "side_a": "red", "a_outcome": "draw", "a_minus_b_points": 0,
                "result": { "winner": "draw", "reason": "time_limit", "tick": 80 }, "sd": { "conservation_violations": 0 },
                "metrics": { "red": metrics, "blue": {} } })
    };
    let s = summarize(
        &[
            game(1, json!({ "shots": 4, "hits": 2, "hit_rate": 0.5 })),
            game(2, json!({})),
        ],
        0,
    );
    assert_eq!(
        s["mean_metrics"]["side_a"]["hit_rate"], 0.5,
        "a game without shots has no hit rate"
    );
    assert_eq!(
        s["mean_metrics"]["side_a"]["shots"], 2.0,
        "counts absent from a game are zero"
    );
    assert_eq!(s["conditional_metric_games"]["side_a"]["hit_rate"], 1);
    assert_eq!(s["conditional_metric_games"]["side_b"]["hit_rate"], 0);
    assert!(s["strict_win_rate_wilson_95"].is_array() && s.get("win_rate_wilson_95").is_none());
}
