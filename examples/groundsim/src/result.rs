//! GroundSim 2.1 authoritative match result: one calculation for the headless benchmark, the MCP
//! interface, the director/SimManager stream and the tests.
//!
//! Before 2.1 each consumer scored on its own. Those rules are kept here as `Legacy*` variants so
//! existing entry points report exactly what they did; new experiments use `Authoritative`.

use crate::{kinds, number, text};
use digitalrust_simulation::World;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScoringRule {
    /// Elimination = no piece left that can score (same condition that stops the engine);
    /// otherwise group points (objective + interaction), then eligible survivors, then draw.
    #[default]
    Authoritative,
    /// `bench_hybrid` before 2.1: most GroundUnits alive, then summed GroundUnit interaction score
    /// (objective points ignored).
    LegacyBench,
    /// MCP before 2.1: a side with no GroundUnit alive loses at once; otherwise group points.
    LegacyMcp,
    /// `hybrid_director` before 2.1: group points, then GroundUnits alive; never elimination.
    LegacyDirector,
}

impl ScoringRule {
    pub fn parse(raw: &str) -> Result<Self, String> {
        serde_json::from_value(Value::String(raw.to_ascii_lowercase())).map_err(|_| {
            format!("unknown scoring rule '{raw}' (expected authoritative, legacy-bench, legacy-mcp or legacy-director)")
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SideResult {
    /// Group score: objective-zone points plus interaction points.
    pub total_points: i64,
    pub objective_points: i64,
    pub interaction_points: i64,
    /// Alive pieces that count for objectives and match continuation (`kinds::scores`).
    pub eligible_survivors: usize,
    pub ground_alive: usize,
    /// Sum of per-piece interaction score over GroundUnits (the pre-2.1 benchmark tie-break).
    pub ground_unit_score: i64,
    pub survivors_by_kind: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchResult {
    /// `red`, `blue` or `draw`.
    pub winner: String,
    /// `red_eliminated`, `blue_eliminated`, `mutual_elimination`, `time_limit` or `stopped`.
    pub reason: String,
    pub tick: u64,
    pub duration_ticks: u64,
    pub scoring: ScoringRule,
    pub red: SideResult,
    pub blue: SideResult,
}

fn side(world: &World, team: &str) -> SideResult {
    let mut out = SideResult::default();
    if let Some(group) = world
        .entities
        .values()
        .find(|e| e.kind == "Group" && text(e, "team") == team)
    {
        out.total_points = number(group, "score");
        out.objective_points = group
            .beliefs
            .get("zone_score")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        out.interaction_points = out.total_points - out.objective_points;
    }
    for e in world.entities.values().filter(|e| text(e, "team") == team) {
        if e.kind == "GroundUnit" {
            out.ground_unit_score += number(e, "score");
        }
        // Shield check mirrors the pre-2.1 MCP/benchmark liveness test.
        if kinds::alive(e) && number(e, "shield") > 0 {
            *out.survivors_by_kind.entry(e.kind.clone()).or_default() += 1;
            out.eligible_survivors += usize::from(kinds::scores(e));
            out.ground_alive += usize::from(e.kind == "GroundUnit");
        }
    }
    out
}

fn eliminated(s: &SideResult, rule: ScoringRule) -> bool {
    match rule {
        ScoringRule::Authoritative => s.eligible_survivors == 0,
        ScoringRule::LegacyMcp => s.ground_alive == 0,
        ScoringRule::LegacyBench | ScoringRule::LegacyDirector => false,
    }
}

/// Whether the match is decided before the time limit under `rule`.
pub fn decided_early(world: &World, rule: ScoringRule) -> bool {
    world.tick > 0
        && (eliminated(&side(world, "red"), rule) || eliminated(&side(world, "blue"), rule))
}

fn by(a: i64, b: i64) -> Option<&'static str> {
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => Some("red"),
        std::cmp::Ordering::Less => Some("blue"),
        std::cmp::Ordering::Equal => None,
    }
}

/// The result of the match as it stands in `world`. Call it once the simulation has stopped.
pub fn match_result(world: &World, duration_ticks: u64, rule: ScoringRule) -> MatchResult {
    let (red, blue) = (side(world, "red"), side(world, "blue"));
    let (red_out, blue_out) = (eliminated(&red, rule), eliminated(&blue, rule));
    let timed = if world.tick >= duration_ticks {
        "time_limit"
    } else {
        "stopped"
    };
    let (winner, reason) = match (red_out, blue_out) {
        (true, true) => ("draw", "mutual_elimination"),
        (false, true) => ("red", "blue_eliminated"),
        (true, false) => ("blue", "red_eliminated"),
        (false, false) => {
            let (ra, ba) = (red.ground_alive as i64, blue.ground_alive as i64);
            let winner = match rule {
                ScoringRule::Authoritative => {
                    by(red.total_points, blue.total_points).or_else(|| {
                        by(
                            red.eligible_survivors as i64,
                            blue.eligible_survivors as i64,
                        )
                    })
                }
                ScoringRule::LegacyMcp => by(red.total_points, blue.total_points),
                ScoringRule::LegacyDirector => {
                    by(red.total_points, blue.total_points).or_else(|| by(ra, ba))
                }
                ScoringRule::LegacyBench => {
                    by(ra, ba).or_else(|| by(red.ground_unit_score, blue.ground_unit_score))
                }
            };
            // The pre-2.1 MCP result always said "time_limit" here.
            (
                winner.unwrap_or("draw"),
                if rule == ScoringRule::LegacyMcp {
                    "time_limit"
                } else {
                    timed
                },
            )
        }
    };
    MatchResult {
        winner: winner.into(),
        reason: reason.into(),
        tick: world.tick,
        duration_ticks,
        scoring: rule,
        red,
        blue,
    }
}
