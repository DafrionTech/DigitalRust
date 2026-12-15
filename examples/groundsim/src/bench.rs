//! GroundSim 2.1 headless experiment runner: one mirrored, seeded game at a time through the same
//! MCP game interface external players use, plus the per-game scorecard and the statistics.
//!
//! Records are plain JSON. Everything that depends on the machine (wall-clock time, latency)
//! lives under a `timing` key so two runs of the same manifest are otherwise byte-identical.

use crate::experiment::{GroundExperimentExt, fielded_cost, held_resources};
use crate::llm_double::commander_orders;
use crate::mcp::GroundSimMcpServer;
use crate::observation::{self, ObservationMode};
use crate::result::ScoringRule;
use crate::{kinds, text};
use digitalrust_simulation::{Entity, Event};
use digitalrust_simulation_hybrid::ExperimentConfig;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// Name of the deterministic LLM-interface test double (see `llm_double`).
pub const LLM_DOUBLE: &str = "llm-double";

/// One game to play. "Side A" is the experiment's `red_agent` setup; a mirrored game gives that
/// setup (agent, observation mode, composition) the blue pieces instead.
#[derive(Clone, Debug)]
pub struct GameSpec {
    pub experiment: String,
    pub arm: String,
    pub config: ExperimentConfig,
    pub ext: GroundExperimentExt,
    pub seed: u64,
    pub mirrored: bool,
}

fn bump(map: &mut Map<String, Value>, key: &str, by: i64) {
    let cur = map.get(key).and_then(Value::as_i64).unwrap_or(0);
    map.insert(key.to_owned(), json!(cur + by));
}

fn sub<'a>(map: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    map.entry(key.to_owned())
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .expect("object")
}

/// Shannon entropy in bits of a count distribution (0 for a single action kind).
pub fn entropy_bits(counts: impl Iterator<Item = i64>) -> f64 {
    let counts: Vec<f64> = counts.filter(|c| *c > 0).map(|c| c as f64).collect();
    let total: f64 = counts.iter().sum();
    counts
        .iter()
        .map(|c| -(c / total) * (c / total).log2())
        .sum()
}

/// Per-side scorecard from the full event journal of one game.
fn scorecard(
    events: &[Event],
    entities: &BTreeMap<String, Entity>,
) -> BTreeMap<&'static str, Map<String, Value>> {
    let mut sides: BTreeMap<&'static str, Map<String, Value>> = BTreeMap::new();
    let mut last_capability: BTreeMap<&str, String> = BTreeMap::new();
    for ev in events {
        let Some(id) = ev.entity_id.as_deref() else {
            continue;
        };
        let Some(entity) = entities.get(id) else {
            continue;
        };
        let team = match text(entity, "team") {
            "red" => "red",
            "blue" => "blue",
            _ => continue,
        };
        let m = sides.entry(team).or_default();
        let amount = ev.payload["amount"].as_i64().unwrap_or(0);
        let resource = ev.payload["resource"].as_str().unwrap_or("unknown");
        match ev.event_type.as_str() {
            "unit.initiative" if kinds::is_unit_kind(&entity.kind) => bump(m, "piece_ticks", 1),
            "action.proposed" => {
                let capability = ev.payload["capability"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned();
                bump(sub(m, "proposed"), &capability, 1);
                bump(m, "decisions", 1);
                if last_capability.get(id) == Some(&capability) {
                    bump(m, "repeated_actions", 1);
                }
                last_capability.insert(id, capability);
            }
            "action.completed" => {
                bump(
                    sub(m, "completed"),
                    ev.payload["capability"].as_str().unwrap_or("unknown"),
                    1,
                );
                bump(m, "completed_total", 1);
            }
            "action.rejected" => {
                let reason = ev.payload["reason"].as_str().unwrap_or("unknown");
                if reason == "capability or actor invalid" {
                    bump(m, "invalid_actions", 1);
                    bump(m, "decisions", 1);
                } else {
                    bump(m, "rejected_actions", 1);
                    if reason.contains("insufficient")
                        || reason.contains("no carried")
                        || reason.contains("no shared stock")
                    {
                        bump(m, "resource_shortage_rejections", 1);
                    }
                }
                bump(sub(m, "rejection_reasons"), reason, 1);
            }
            "interaction.shot" => {
                bump(m, "shots", 1);
                if ev.payload["hit"] == true {
                    bump(m, "hits", 1);
                    bump(
                        m,
                        "damage_dealt",
                        ev.payload["damage"].as_i64().unwrap_or(0),
                    );
                    // A depot hit to shield 0 also reads as shield 0; only pieces count as kills.
                    let target = ev.payload["target"].as_str().and_then(|t| entities.get(t));
                    if ev.payload["shield"] == 0
                        && target.is_some_and(|t| kinds::is_unit_kind(&t.kind))
                    {
                        bump(m, "kills", 1);
                    }
                }
            }
            "hybrid.defence_applied" => bump(m, "shots_into_armor_or_evasion", 1),
            "hybrid.resource_consumed" => bump(sub(m, "consumed"), resource, amount),
            "hybrid.depot_loaded" => bump(sub(m, "depot_loaded"), resource, amount),
            "hybrid.resource_transferred" => {
                bump(sub(m, "transferred"), resource, amount);
                bump(m, "transfers", 1);
            }
            "hybrid.supply_requested" => bump(m, "supply_requests", 1),
            "hybrid.medical_completed" => bump(m, "medical_services", 1),
            "zone.controlled" => bump(m, "zone_ticks", 1),
            _ => {}
        }
    }
    for m in sides.values_mut() {
        let get = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_i64).unwrap_or(0);
        let (decisions, ticks, shots) =
            (get(m, "decisions"), get(m, "piece_ticks"), get(m, "shots"));
        m.insert("idle_piece_ticks".into(), json!((ticks - decisions).max(0)));
        let completed: Vec<i64> = m
            .get("completed")
            .and_then(Value::as_object)
            .map(|c| c.values().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        m.insert(
            "action_entropy_bits".into(),
            json!(entropy_bits(completed.into_iter())),
        );
        if decisions > 0 {
            m.insert(
                "repeated_action_rate".into(),
                json!(get(m, "repeated_actions") as f64 / decisions as f64),
            );
        }
        if shots > 0 {
            m.insert(
                "hit_rate".into(),
                json!(get(m, "hits") as f64 / shots as f64),
            );
        }
    }
    sides
}

/// One tick of a side's information, summed over its live pieces: what each piece knew under
/// `mode` (a side-level picture would make `local` equal `shared`). `alive_hostile` is the number
/// of alive hostile pieces times the number of live pieces, so `seen / alive_hostile` is the mean
/// per-piece availability; `ids` is the union of hostile unit pieces known to any piece.
#[derive(Debug, Default, PartialEq)]
pub struct InfoSample {
    pub seen: u64,
    pub stale: u64,
    pub age: u64,
    pub relayed: u64,
    pub alive_hostile: u64,
    pub ids: BTreeSet<String>,
}

pub fn sample_information(
    entities: &[Entity],
    team: &str,
    mode: ObservationMode,
    tick: u64,
) -> InfoSample {
    let hostile = entities
        .iter()
        .filter(|e| kinds::alive(e) && text(e, "team") != team)
        .count() as u64;
    let mut out = InfoSample::default();
    for piece in entities
        .iter()
        .filter(|e| kinds::alive(e) && text(e, "team") == team)
    {
        // Legacy has no picture of its own; `picture` measures it as the shared picture.
        let now: Vec<observation::Sighting> =
            observation::picture(entities, team, Some(piece), mode, tick)
                .into_iter()
                .filter(|s| kinds::is_unit_kind(&s.kind))
                .collect();
        out.alive_hostile += hostile;
        out.seen += now.len() as u64;
        out.stale += now.iter().filter(|s| !s.current).count() as u64;
        out.age += now.iter().map(|s| s.age).sum::<u64>();
        out.relayed += now.iter().filter(|s| s.spotted_by.len() > 1).count() as u64;
        out.ids.extend(now.into_iter().map(|s| s.id));
    }
    out
}

/// Play one game. `Err` means the game is invalid and must not be counted.
pub fn run_game(spec: &GameSpec) -> Result<Value, String> {
    let started = Instant::now();
    let mut ext = spec.ext.clone();
    let mut config = spec.config.clone();
    config.seed = spec.seed;
    let agent = |a: &Option<String>| a.clone().unwrap_or_else(|| "utility".into());
    let (mut red_agent, mut blue_agent) = (agent(&ext.red_agent), agent(&ext.blue_agent));
    if spec.mirrored {
        std::mem::swap(&mut red_agent, &mut blue_agent);
        ext.observation = ext.observation.swapped();
        let (red, blue) = (
            ext.composition.remove("red"),
            ext.composition.remove("blue"),
        );
        ext.composition.extend(red.map(|c| ("blue".to_owned(), c)));
        ext.composition.extend(blue.map(|c| ("red".to_owned(), c)));
    }
    let scoring = *ext.scoring.get_or_insert(ScoringRule::Authoritative);
    let duration = config.duration_ticks;
    let doubles: Vec<&str> = [("red", &red_agent), ("blue", &blue_agent)]
        .into_iter()
        .filter(|(_, a)| *a == LLM_DOUBLE)
        .map(|(f, _)| f)
        .collect();
    // Pieces of a doubled side are all externally controlled; the doctrine named here is unused.
    let native = |a: &str| {
        if a == LLM_DOUBLE {
            "utility".to_owned()
        } else {
            a.to_owned()
        }
    };

    let mut server = GroundSimMcpServer::new();
    server.enable_event_journal();
    server.start_experiment(
        config,
        &ext,
        &json!({ "red_ai": native(&red_agent), "blue_ai": native(&blue_agent), "controlled_factions": doubles }),
    )?;
    let world = server.world().ok_or("session did not start")?;
    let cost = |team: &str| fielded_cost(world.entities.values(), team, &ext.point_costs);
    let point_cost = json!({ "red": cost("red"), "blue": cost("blue") });
    let fielded = |team: &str| {
        let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
        for e in world
            .entities
            .values()
            .filter(|e| kinds::is_unit_kind(&e.kind) && text(e, "team") == team)
        {
            *by_kind.entry(e.kind.as_str()).or_default() += 1;
        }
        by_kind
    };
    let composition = json!({ "red": fielded("red"), "blue": fielded("blue") });

    // Information metrics are sampled from the same contract the players read, once per tick.
    #[derive(Default)]
    struct Info {
        seen: u64,
        stale: u64,
        age: u64,
        alive_hostile: u64,
        ever: BTreeSet<String>,
        previous: BTreeSet<String>,
        newly: u64,
        relayed: u64,
    }
    let mut info: BTreeMap<&str, Info> = BTreeMap::new();
    let (mut double_calls, mut double_nanos, mut double_orders) = (0u64, 0u128, 0u64);
    let mut ticks = 0u64;
    let result = loop {
        let world = server.world().ok_or("session lost")?;
        let entities: Vec<Entity> = world.entities.values().cloned().collect();
        for team in ["red", "blue"] {
            let now =
                sample_information(&entities, team, ext.observation.for_team(team), world.tick);
            let side = info.entry(team).or_default();
            side.alive_hostile += now.alive_hostile;
            side.seen += now.seen;
            side.stale += now.stale;
            side.age += now.age;
            side.relayed += now.relayed;
            side.newly += now.ids.difference(&side.previous).count() as u64;
            side.ever.extend(now.ids.iter().cloned());
            side.previous = now.ids;
        }
        for faction in &doubles {
            let view = server.call_tool("get_faction_view", &json!({ "faction": faction }))?;
            let thinking = Instant::now();
            let orders = commander_orders(&view);
            double_nanos += thinking.elapsed().as_nanos();
            double_calls += 1;
            double_orders += orders.len() as u64;
            server.call_tool(
                "command_faction",
                &json!({ "faction": faction, "orders": orders }),
            )?;
        }
        server.call_tool("step_simulation", &json!({ "ticks": 1 }))?;
        ticks += 1;
        if let Some(result) = server.result() {
            break result;
        }
        if ticks > duration + 2 {
            return Err(format!("match did not terminate within {duration} ticks"));
        }
    };

    let events = server.take_event_journal();
    let world = server.world().ok_or("session lost")?;
    let summary = server.experiment_summary().ok_or("no experiment summary")?;
    let mut cards = scorecard(&events, &world.entities);
    let mut metrics = Map::new();
    for team in ["red", "blue"] {
        let mut m = cards.remove(team).unwrap_or_default();
        m.insert(
            "unused_resources".into(),
            json!(held_resources(
                world.entities.values().filter(|e| kinds::alive(e)),
                team
            )),
        );
        let side = &info[team];
        let ratio = |n: u64, d: u64| {
            if d == 0 {
                Value::Null
            } else {
                json!(n as f64 / d as f64)
            }
        };
        m.insert(
            "information".into(),
            json!({
                "observation_mode": ext.observation.for_team(team).label(),
                "availability": ratio(side.seen, side.alive_hostile),
                "sightings": side.seen,
                "unique_pieces_observed": side.ever.len(),
                "newly_observed_events": side.newly,
                "sightings_with_more_than_one_spotter": side.relayed,
                "stale_sightings": side.stale,
                "mean_sighting_age_ticks": ratio(side.age, side.seen),
                "utilization": "unavailable: no event links a decision to the sighting it used",
            }),
        );
        metrics.insert(team.to_owned(), Value::Object(m));
    }

    let side_a = if spec.mirrored { "blue" } else { "red" };
    let (a, b) = if spec.mirrored {
        (&result.blue, &result.red)
    } else {
        (&result.red, &result.blue)
    };
    let a_outcome = match result.winner.as_str() {
        "draw" => "draw",
        w if w == side_a => "win",
        _ => "loss",
    };
    let wall = started.elapsed();
    let decisions: i64 = ["red", "blue"]
        .iter()
        .filter_map(|t| metrics[*t]["decisions"].as_i64())
        .sum();
    let delay = |m: ObservationMode| matches!(m, ObservationMode::Delayed(_));
    Ok(json!({
        "experiment": spec.experiment,
        "arm": spec.arm,
        "status": "completed",
        "seed": spec.seed,
        "mirrored": spec.mirrored,
        "side_a": side_a,
        "agents": { "red": red_agent, "blue": blue_agent },
        "observation": ext.observation,
        "information_delay": delay(ext.observation.red) || delay(ext.observation.blue),
        "scoring": scoring,
        "scenario": ext.scenario.clone().unwrap_or_else(|| "hybrid".into()),
        "composition": composition,
        "point_cost": point_cost,
        "result": result,
        "a_outcome": a_outcome,
        "a_minus_b_points": a.total_points - b.total_points,
        "metrics": metrics,
        "sd": {
            "conservation_violations": summary.conservation_violations,
            "shortage_ticks": summary.shortage_ticks,
            "final_stocks": summary.final_sd_values,
        },
        "event_count": events.len(),
        "timing": {
            "wall_ms": wall.as_secs_f64() * 1000.0,
            "ticks_per_second": ticks as f64 / wall.as_secs_f64().max(1e-9),
            "decisions_per_second": decisions as f64 / wall.as_secs_f64().max(1e-9),
            "native_agent_inference": "unavailable: native agents are not timed individually",
            "llm_double_mean_decision_micros": if double_calls == 0 { Value::Null } else { json!(double_nanos as f64 / double_calls as f64 / 1000.0) },
            "llm_double_orders": double_orders,
            "tokens": "unavailable: no language model was called",
            "external_inference_cost": "unavailable: no language model was called",
        },
    }))
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        f64::NAN
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

fn median(xs: &[f64]) -> f64 {
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => f64::NAN,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

fn std_dev(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let m = mean(xs);
    (xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (xs.len() - 1) as f64).sqrt()
}

/// Wilson 95% score interval for `successes` out of `n` independent trials.
pub fn wilson_95(successes: f64, n: f64) -> (f64, f64) {
    if n == 0.0 {
        return (0.0, 1.0);
    }
    let (z, p) = (1.959_963_984_540_054_f64, successes / n);
    let denom = 1.0 + z * z / n;
    let centre = p + z * z / (2.0 * n);
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt();
    (
        ((centre - half) / denom).max(0.0),
        ((centre + half) / denom).min(1.0),
    )
}

/// 95% percentile bootstrap interval of the mean, resampling whole seeds (so the two mirrored
/// games of a seed stay together). Deterministic: fixed generator, 2000 resamples.
pub fn bootstrap_mean_95(per_seed: &[f64]) -> (f64, f64) {
    if per_seed.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    let mut state = 0x5EED_2100 ^ per_seed.len() as u64;
    let mut means: Vec<f64> = (0..2000)
        .map(|_| {
            let total: f64 = (0..per_seed.len())
                .map(|_| per_seed[(splitmix(&mut state) % per_seed.len() as u64) as usize])
                .sum();
            total / per_seed.len() as f64
        })
        .collect();
    means.sort_by(f64::total_cmp);
    (means[49], means[1949])
}

/// Rates undefined in some games (no shots, no decisions, no hostiles, no sightings).
const CONDITIONAL_METRICS: [&str; 4] = [
    "hit_rate",
    "repeated_action_rate",
    "information.availability",
    "information.mean_sighting_age_ticks",
];

fn numeric_leaves(prefix: &str, value: &Value, out: &mut BTreeMap<String, Vec<f64>>) {
    match value {
        Value::Number(n) => out.entry(prefix.to_owned()).or_default().extend(n.as_f64()),
        Value::Object(map) => {
            for (k, v) in map.iter().filter(|(k, _)| *k != "rejection_reasons") {
                numeric_leaves(
                    &if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    },
                    v,
                    out,
                );
            }
        }
        _ => {}
    }
}

/// Statistics for one arm over its completed games (failed games are passed separately and only
/// counted). Outcomes are reported for side A; a draw counts as half a win in `win_score`.
pub fn summarize(games: &[Value], failed: usize) -> Value {
    let outcome = |g: &Value| match g["a_outcome"].as_str() {
        Some("win") => 1.0,
        Some("draw") => 0.5,
        _ => 0.0,
    };
    let count = |what: &str| games.iter().filter(|g| g["a_outcome"] == what).count();
    let (wins, losses, draws) = (count("win"), count("loss"), count("draw"));
    let n = games.len();
    let diffs: Vec<f64> = games
        .iter()
        .filter_map(|g| g["a_minus_b_points"].as_f64())
        .collect();
    // Seed-level pairing: the mirrored games of a seed are averaged into one observation.
    let mut by_seed: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for g in games {
        by_seed
            .entry(g["seed"].as_u64().unwrap_or(0))
            .or_default()
            .push(g);
    }
    let seed_score: Vec<f64> = by_seed
        .values()
        .map(|gs| mean(&gs.iter().map(|g| outcome(g)).collect::<Vec<_>>()))
        .collect();
    let seed_diff: Vec<f64> = by_seed
        .values()
        .map(|gs| {
            mean(
                &gs.iter()
                    .filter_map(|g| g["a_minus_b_points"].as_f64())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let pct = |k: usize| {
        if n == 0 {
            Value::Null
        } else {
            json!(100.0 * k as f64 / n as f64)
        }
    };
    let ci = |(lo, hi): (f64, f64)| json!([lo, hi]);
    let colour = |c: &str| games.iter().filter(|g| g["result"]["winner"] == c).count();
    let assignment = |mirrored: bool| {
        let gs: Vec<f64> = games
            .iter()
            .filter(|g| g["mirrored"] == mirrored)
            .map(outcome)
            .collect();
        json!({ "games": gs.len(), "a_win_score": if gs.is_empty() { Value::Null } else { json!(mean(&gs)) } })
    };
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut a_metrics, mut b_metrics) = (BTreeMap::new(), BTreeMap::new());
    for g in games {
        *reasons
            .entry(
                g["result"]["reason"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned(),
            )
            .or_default() += 1;
        let (a, b) = if g["side_a"] == "red" {
            ("red", "blue")
        } else {
            ("blue", "red")
        };
        numeric_leaves("", &g["metrics"][a], &mut a_metrics);
        numeric_leaves("", &g["metrics"][b], &mut b_metrics);
    }
    // Counts absent from a game are zeros (divide by n); a conditional rate absent or null in a
    // game is undefined there, so its mean is over the games that have it (count reported).
    let present = |m: &BTreeMap<String, Vec<f64>>| -> BTreeMap<String, usize> {
        CONDITIONAL_METRICS
            .iter()
            .map(|k| (k.to_string(), m.get(*k).map_or(0, Vec::len)))
            .collect()
    };
    let means = |m: BTreeMap<String, Vec<f64>>| -> BTreeMap<String, f64> {
        m.into_iter()
            .map(|(k, v)| {
                let d = if CONDITIONAL_METRICS.contains(&k.as_str()) {
                    v.len()
                } else {
                    n
                };
                (k, v.iter().sum::<f64>() / d.max(1) as f64)
            })
            .collect()
    };
    let (a_present, b_present) = (present(&a_metrics), present(&b_metrics));
    let screen = if n == 0 {
        Value::Null
    } else {
        let score = mean(&games.iter().map(outcome).collect::<Vec<_>>());
        json!({
            "a_win_score": score,
            "within_45_55": (0.45..=0.55).contains(&score),
            "note": "screening value for intended equal-strength comparisons only; not evidence of balance",
        })
    };
    json!({
        "completed_games": n,
        "failed_games": failed,
        "independent_seeds": by_seed.len(),
        "mirrored_assignments": games.iter().any(|g| g["mirrored"] == true),
        "side_a": { "wins": wins, "losses": losses, "draws": draws, "win_pct": pct(wins), "loss_pct": pct(losses), "draw_pct": pct(draws) },
        "strict_win_rate_wilson_95": ci(wilson_95(wins as f64, n as f64)),
        "strict_win_rate_note": "wins / games with draws counted as non-wins (win_score counts them as 0.5); treats games as independent although mirrored games share a seed: for win_score use paired_by_seed.win_score_bootstrap_95",
        "paired_by_seed": {
            "win_score_mean": mean(&seed_score),
            "win_score_bootstrap_95": ci(bootstrap_mean_95(&seed_score)),
            "points_diff_mean": mean(&seed_diff),
            "points_diff_bootstrap_95": ci(bootstrap_mean_95(&seed_diff)),
            "points_diff_std_dev_across_seeds": std_dev(&seed_diff),
            "win_score_std_dev_across_seeds": std_dev(&seed_score),
        },
        "points_diff": { "mean": mean(&diffs), "median": median(&diffs), "std_dev": std_dev(&diffs) },
        "balance_screen": screen,
        "side_assignment": {
            "red_wins": colour("red"), "blue_wins": colour("blue"), "draws": colour("draw"),
            "a_as_red": assignment(false), "a_as_blue": assignment(true),
        },
        "termination_reasons": reasons,
        "mean_ticks": mean(&games.iter().filter_map(|g| g["result"]["tick"].as_f64()).collect::<Vec<_>>()),
        "conservation_violations": games.iter().filter_map(|g| g["sd"]["conservation_violations"].as_u64()).sum::<u64>(),
        "mean_metrics": { "side_a": means(a_metrics), "side_b": means(b_metrics) },
        "conditional_metric_games": { "side_a": a_present, "side_b": b_present },
    })
}

/// Remove every machine-dependent `timing` object, for reproducibility comparisons.
pub fn strip_timing(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("timing");
            map.values_mut().for_each(strip_timing);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_timing),
        _ => {}
    }
}
