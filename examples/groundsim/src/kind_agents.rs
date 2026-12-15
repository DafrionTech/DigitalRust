//! GroundSim 2.1 kind-specific native agents for `ArmoredUnit` (tank) and `AerialUnit` (drone).
//!
//! Each agent is a small linear scorer over candidate actions, in the style of `SupportPolicy`:
//! `Default` weights are the hand-written reference player, a trained JSON file is the learned
//! player. Both read only the agent's own observation (the restricted world of
//! `observation::restrict` in non-legacy modes, plus the piece's own beliefs), never the world.
//! They are used only when a side opts in (`+kinds` agent suffix); see
//! `docs/simulation/groundsim-2.1/agents-and-training.md`.

use crate::{dist_sq, hex_distance, hex_neighbors, kinds, manhattan, number, text};
use digitalrust_simulation::{Action, Entity, Goal, Observation};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Which weights a `+kinds` side plays with (reported in benchmark manifests).
pub const REFERENCE: &str = "reference";
pub const TRAINED: &str = "trained";

/// Learned scorer for the `ArmoredUnit` (14 weights, `data/armor-policy.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArmorPolicy {
    pub shoot_bias: f64,
    pub kill_bonus: f64,
    pub target_frailty: f64,
    pub ammo_reserve: f64,
    pub move_bias: f64,
    pub zone_progress: f64,
    pub threat_exposure: f64,
    pub armor_confidence: f64,
    pub ally_cover: f64,
    pub engage_progress: f64,
    pub depot_progress: f64,
    pub fuel_reserve: f64,
    pub hold_bias: f64,
    pub resupply_urgency: f64,
}

impl Default for ArmorPolicy {
    fn default() -> Self {
        Self {
            shoot_bias: 10.0,
            kill_bonus: 8.0,
            target_frailty: 4.0,
            ammo_reserve: 2.0,
            move_bias: 0.0,
            zone_progress: 3.0,
            threat_exposure: 4.0,
            armor_confidence: 1.0,
            ally_cover: 0.5,
            engage_progress: 2.0,
            depot_progress: 6.0,
            fuel_reserve: 1.0,
            hold_bias: 0.5,
            resupply_urgency: 3.0,
        }
    }
}

impl ArmorPolicy {
    pub const PARAM_COUNT: usize = 14;

    /// The trained weights, when `data/armor-policy.json` was produced by `train_v21`.
    pub fn trained() -> Option<Self> {
        serde_json::from_str(include_str!("../data/armor-policy.json")).ok()
    }

    /// Weights for a `+kinds` side: trained if available, else the reference player.
    pub fn for_agent() -> (Self, &'static str) {
        Self::trained().map_or((Self::default(), REFERENCE), |p| (p, TRAINED))
    }

    pub fn to_flat(&self) -> Vec<f64> {
        vec![
            self.shoot_bias,
            self.kill_bonus,
            self.target_frailty,
            self.ammo_reserve,
            self.move_bias,
            self.zone_progress,
            self.threat_exposure,
            self.armor_confidence,
            self.ally_cover,
            self.engage_progress,
            self.depot_progress,
            self.fuel_reserve,
            self.hold_bias,
            self.resupply_urgency,
        ]
    }

    pub fn from_flat(v: &[f64]) -> Result<Self, String> {
        if v.len() != Self::PARAM_COUNT {
            return Err(format!(
                "expected {} ArmorPolicy params, got {}",
                Self::PARAM_COUNT,
                v.len()
            ));
        }
        let c = |i: usize| v[i].clamp(-60.0, 60.0);
        Ok(Self {
            shoot_bias: c(0),
            kill_bonus: c(1),
            target_frailty: c(2),
            ammo_reserve: c(3),
            move_bias: c(4),
            zone_progress: c(5),
            threat_exposure: c(6),
            armor_confidence: c(7),
            ally_cover: c(8),
            engage_progress: c(9),
            depot_progress: c(10),
            fuel_reserve: c(11),
            hold_bias: c(12),
            resupply_urgency: c(13),
        })
    }
}

/// Learned scorer for the `AerialUnit` (8 weights, `data/aerial-policy.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AerialPolicy {
    pub threat_margin: f64,
    pub stale_pursuit: f64,
    pub contact_coverage: f64,
    pub zone_staleness: f64,
    pub fuel_margin: f64,
    pub drone_spacing: f64,
    pub ally_support: f64,
    pub hold_bias: f64,
}

impl Default for AerialPolicy {
    fn default() -> Self {
        Self {
            threat_margin: 4.0,
            stale_pursuit: 1.5,
            contact_coverage: 1.0,
            zone_staleness: 1.0,
            fuel_margin: 0.5,
            drone_spacing: 0.3,
            ally_support: 0.5,
            hold_bias: 0.0,
        }
    }
}

impl AerialPolicy {
    pub const PARAM_COUNT: usize = 8;

    /// The trained weights, when `data/aerial-policy.json` was produced by `train_v21`.
    pub fn trained() -> Option<Self> {
        serde_json::from_str(include_str!("../data/aerial-policy.json")).ok()
    }

    /// Weights for a `+kinds` side: trained if available, else the reference player.
    pub fn for_agent() -> (Self, &'static str) {
        Self::trained().map_or((Self::default(), REFERENCE), |p| (p, TRAINED))
    }

    pub fn to_flat(&self) -> Vec<f64> {
        vec![
            self.threat_margin,
            self.stale_pursuit,
            self.contact_coverage,
            self.zone_staleness,
            self.fuel_margin,
            self.drone_spacing,
            self.ally_support,
            self.hold_bias,
        ]
    }

    pub fn from_flat(v: &[f64]) -> Result<Self, String> {
        if v.len() != Self::PARAM_COUNT {
            return Err(format!(
                "expected {} AerialPolicy params, got {}",
                Self::PARAM_COUNT,
                v.len()
            ));
        }
        let c = |i: usize| v[i].clamp(-60.0, 60.0);
        Ok(Self {
            threat_margin: c(0),
            stale_pursuit: c(1),
            contact_coverage: c(2),
            zone_staleness: c(3),
            fuel_margin: c(4),
            drone_spacing: c(5),
            ally_support: c(6),
            hold_bias: c(7),
        })
    }
}

fn board(observation: &Observation) -> (i64, i64) {
    observation
        .entities
        .iter()
        .find(|e| e.kind == "Environment")
        .map_or((50, 25), |e| (number(e, "width"), number(e, "height")))
}

fn pos(e: &Entity) -> (i64, i64) {
    (number(e, "x"), number(e, "y"))
}

fn friendly_depot<'a>(observation: &'a Observation, team: &str) -> Option<&'a Entity> {
    observation.entities.iter().find(|e| {
        e.kind == "SupplyDepot"
            && text(e, "team") == team
            && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
    })
}

/// Hostile pieces present in the observation (in non-legacy modes: current sightings only).
fn hostiles<'a>(observation: &'a Observation, team: &str) -> impl Iterator<Item = &'a Entity> {
    observation
        .entities
        .iter()
        .filter(move |e| kinds::alive(e) && !text(e, "team").is_empty() && text(e, "team") != team)
}

fn in_euclid_range(a: (i64, i64), b: (i64, i64), range: i64) -> bool {
    let r = i128::from(range.max(0));
    dist_sq(a.0, a.1, b.0, b.1) <= r * r
}

fn act(agent: &Entity, capability: &str, payload: Value) -> Option<Action> {
    Some(Action {
        actor: agent.id.clone(),
        capability: capability.into(),
        payload,
    })
}

/// Remembered hostile positions from the piece's own beliefs: `{id: {x, y, ...}}`.
fn remembered(agent: &Entity) -> Vec<(String, (i64, i64))> {
    agent
        .beliefs
        .get("last_seen")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(id, v)| Some((id.clone(), (v["x"].as_i64()?, v["y"].as_i64()?))))
                .collect()
        })
        .unwrap_or_default()
}

/// `ArmoredUnit` decision: depot reload is a coded rule; otherwise the best-scoring of shoot
/// (each visible hostile in radar and weapon range, ammo > 0), move (6 neighbours, cadence ticks
/// with fuel only), hold and request_supply. Holding is returned as `None`.
pub fn armor_propose(
    pol: &ArmorPolicy,
    agent: &Entity,
    observation: &Observation,
    goals: &[Goal],
) -> Option<Action> {
    let team = text(agent, "team");
    let here = pos(agent);
    let (width, height) = board(observation);
    let res = |r: &str| agent.resources.get(r).copied().unwrap_or(0);
    let (ammo, fuel) = (res("ammo"), res("fuel"));
    let ammo_cap = kinds::capacity(agent, "ammo").unwrap_or(ammo.max(1));
    let fuel_cap = kinds::capacity(agent, "fuel").unwrap_or(fuel.max(1));
    let ammo_frac = ammo as f64 / ammo_cap.max(1) as f64;
    let fuel_frac = fuel as f64 / fuel_cap.max(1) as f64;
    let fuel_per_hex = number(agent, "fuel_per_hex").max(0);
    let interval = number(agent, "move_interval_ticks").max(1) as u64;
    let shield = number(agent, "shield");
    let vulnerability = 1.0 - shield as f64 / kinds::max_shield(agent).max(1) as f64;
    let armor = number(agent, "armor").max(0) as f64;
    let depot = friendly_depot(observation, team);

    if let Some(d) = depot
        && manhattan(here.0, here.1, number(d, "x"), number(d, "y")) <= 2
        && (ammo < ammo_cap || fuel < fuel_cap)
    {
        return act(
            agent,
            "load_from_depot",
            json!({ "depot": d.id, "team": team }),
        );
    }

    let enemies: Vec<&Entity> = hostiles(observation, team)
        .filter(|e| kinds::is_unit_kind(&e.kind))
        .collect();
    let shooters: Vec<&Entity> = enemies
        .iter()
        .copied()
        .filter(|e| kinds::combatant(e))
        .collect();
    let threats_at = |c: (i64, i64)| {
        shooters
            .iter()
            .filter(|e| in_euclid_range(c, pos(e), number(e, "weapon_range")))
            .count() as f64
    };
    let allies_at = |c: (i64, i64)| {
        observation
            .entities
            .iter()
            .filter(|e| {
                e.id != agent.id
                    && kinds::combatant(e)
                    && kinds::alive(e)
                    && text(e, "team") == team
            })
            .filter(|e| hex_distance(c.0, c.1, number(e, "x"), number(e, "y")) <= 2)
            .count()
            .min(3) as f64
    };
    // Objective: the piece's own goal zone, else the nearest zone.
    let zone_id = goals
        .iter()
        .find(|g| g.owner == agent.id)
        .and_then(|g| g.target.get("zone").and_then(Value::as_str));
    let zones: Vec<&Entity> = observation
        .entities
        .iter()
        .filter(|e| e.kind == "GameZone")
        .collect();
    let zone = zone_id
        .and_then(|id| zones.iter().find(|z| z.id == id))
        .or_else(|| {
            zones.iter().min_by_key(|z| {
                (
                    hex_distance(here.0, here.1, number(z, "x"), number(z, "y")),
                    z.id.clone(),
                )
            })
        })
        .map(|z| pos(z));
    // Nearest known enemy: current sightings plus remembered positions.
    let mut known: Vec<(i64, i64)> = enemies.iter().map(|e| pos(e)).collect();
    known.extend(remembered(agent).into_iter().map(|(_, p)| p));
    let dist_to = |c: (i64, i64), t: Option<(i64, i64)>| {
        t.map_or(0.0, |t| hex_distance(c.0, c.1, t.0, t.1) as f64)
    };
    let nearest_enemy = |c: (i64, i64)| {
        known
            .iter()
            .map(|k| hex_distance(c.0, c.1, k.0, k.1))
            .min()
            .map(|d| d as f64)
    };
    let low_need = if ammo_frac <= 0.25 || fuel_frac <= 0.25 {
        (1.0 - ammo_frac).max(1.0 - fuel_frac)
    } else {
        0.0
    };
    let depot_pos = depot.map(pos);

    // Shared terms of "be at cell c" (hold or move destination).
    let position_score = |c: (i64, i64)| {
        let threats = threats_at(c);
        -pol.threat_exposure * threats * vulnerability
            + pol.armor_confidence * armor * threats
            + pol.ally_cover * allies_at(c)
    };

    let mut best: (f64, Option<Action>) = (pol.hold_bias + position_score(here), None);
    let mut consider = |score: f64, action: Option<Action>| {
        if score > best.0 {
            best = (score, action);
        }
    };

    if ammo > 0 && agent.capabilities.iter().any(|c| c == "shoot") {
        let (radar, range, damage) = (
            number(agent, "radar"),
            number(agent, "weapon_range"),
            number(agent, "damage").max(1),
        );
        for e in &enemies {
            if !in_euclid_range(here, pos(e), radar) || !in_euclid_range(here, pos(e), range) {
                continue;
            }
            let target_shield = number(e, "shield").max(1);
            let kill = f64::from(u8::from(target_shield <= damage));
            let shots_to_kill = (target_shield + damage - 1) / damage;
            let score = pol.shoot_bias
                + pol.kill_bonus * kill
                + pol.target_frailty / shots_to_kill as f64
                + pol.ammo_reserve * ammo_frac;
            consider(score, act(agent, "shoot", json!({ "target": e.id })));
        }
    }

    if observation.tick.is_multiple_of(interval)
        && fuel >= fuel_per_hex
        && agent.capabilities.iter().any(|c| c == "move")
    {
        let engage_now = nearest_enemy(here);
        for n in hex_neighbors(here.0, here.1) {
            let blocked = observation
                .entities
                .iter()
                .any(|e| e.id != agent.id && kinds::occupies(e) && pos(e) == n);
            if n.0 < 0 || n.1 < 0 || n.0 >= width || n.1 >= height || blocked {
                continue;
            }
            let engage = match (engage_now, nearest_enemy(n)) {
                (Some(a), Some(b)) => a - b,
                _ => 0.0,
            };
            let score = pol.move_bias
                + pol.fuel_reserve * fuel_frac
                + pol.zone_progress * (dist_to(here, zone) - dist_to(n, zone))
                + pol.engage_progress * engage
                + pol.depot_progress
                    * low_need
                    * (dist_to(here, depot_pos) - dist_to(n, depot_pos))
                + position_score(n);
            consider(
                score,
                act(
                    agent,
                    "move",
                    json!({ "dx": n.0 - here.0, "dy": n.1 - here.1 }),
                ),
            );
        }
    }

    if low_need > 0.0 && agent.capabilities.iter().any(|c| c == "request_supply") {
        let resource = if ammo_frac <= fuel_frac {
            "ammo"
        } else {
            "fuel"
        };
        consider(
            pol.resupply_urgency * low_need,
            act(
                agent,
                "request_supply",
                json!({ "team": team, "resource": resource }),
            ),
        );
    }
    best.1
}

/// Drone memory, kept in the piece's own beliefs from what it observes: `last_seen`
/// (`{id: {x, y, tick}}` of hostile pieces, forgotten after 20 ticks) and `zone_seen`
/// (`{zone: tick}` when the drone was within 3 hexes of a zone).
pub fn aerial_remember(agent: &Entity, observation: &Observation) -> BTreeMap<String, Value> {
    let mut beliefs = agent.beliefs.clone();
    let team = text(agent, "team");
    let here = pos(agent);
    let tick = observation.tick;
    let mut last_seen = beliefs
        .get("last_seen")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for e in hostiles(observation, team).filter(|e| kinds::is_unit_kind(&e.kind)) {
        last_seen.insert(
            e.id.clone(),
            json!({ "x": number(e, "x"), "y": number(e, "y"), "tick": tick }),
        );
    }
    last_seen.retain(|_, v| v["tick"].as_u64().is_some_and(|t| t + 20 >= tick));
    let mut zone_seen = beliefs
        .get("zone_seen")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for z in observation.entities.iter().filter(|e| e.kind == "GameZone") {
        if hex_distance(here.0, here.1, number(z, "x"), number(z, "y")) <= 3 {
            zone_seen.insert(z.id.clone(), json!(tick));
        }
    }
    beliefs.insert("last_seen".into(), Value::Object(last_seen));
    beliefs.insert("zone_seen".into(), Value::Object(zone_seen));
    beliefs
}

/// `AerialUnit` decision: never shoots. Depot reload and the trip home are coded rules (the
/// same ones as the scripted reference player); otherwise the best-scoring cell within reach
/// from which the drone can still get home, or hold (`None`).
pub fn aerial_propose(
    pol: &AerialPolicy,
    agent: &Entity,
    observation: &Observation,
) -> Option<Action> {
    let team = text(agent, "team");
    let here = pos(agent);
    let (width, height) = board(observation);
    let reach = number(agent, "max_move_hexes").max(1);
    let fuel = agent.resources.get("fuel").copied().unwrap_or(0);
    let fuel_cost = number(agent, "fuel_per_move").max(0);
    let depot = friendly_depot(observation, team).map(|d| (d.id.clone(), pos(d)));
    let mut cells: Vec<(i64, i64)> = Vec::new();
    for y in (here.1 - reach).max(0)..=(here.1 + reach).min(height - 1) {
        for x in (here.0 - reach).max(0)..=(here.0 + reach).min(width - 1) {
            let d = hex_distance(here.0, here.1, x, y);
            if (1..=reach).contains(&d) {
                cells.push((x, y));
            }
        }
    }
    let fly = |c: (i64, i64)| act(agent, "move", json!({ "x": c.0, "y": c.1 }));
    if let Some((depot_id, d)) = &depot {
        let dist = hex_distance(here.0, here.1, d.0, d.1);
        if dist <= 2 && fuel < kinds::capacity(agent, "fuel").unwrap_or(0) {
            return act(
                agent,
                "load_from_depot",
                json!({ "depot": depot_id, "team": team }),
            );
        }
        if fuel * reach <= dist + reach {
            if fuel < fuel_cost.max(1) {
                return None;
            }
            let home = cells
                .iter()
                .copied()
                .min_by_key(|c| (hex_distance(c.0, c.1, d.0, d.1), c.0, c.1))?;
            return (hex_distance(home.0, home.1, d.0, d.1) < dist)
                .then(|| fly(home))
                .flatten();
        }
    }
    if fuel < fuel_cost.max(1) {
        return None;
    }

    let shooters: Vec<(i64, i64, i64)> = hostiles(observation, team)
        .filter(|e| kinds::combatant(e))
        .map(|e| (number(e, "x"), number(e, "y"), number(e, "weapon_range")))
        .collect();
    let visible: Vec<String> = hostiles(observation, team).map(|e| e.id.clone()).collect();
    let stale: Vec<(i64, i64)> = remembered(agent)
        .into_iter()
        .filter(|(id, _)| !visible.contains(id))
        .map(|(_, p)| p)
        .collect();
    let contacts: Vec<(i64, i64)> = hostiles(observation, team)
        .filter(|e| kinds::is_unit_kind(&e.kind))
        .map(pos)
        .collect();
    let radar = number(agent, "radar");
    let tick = observation.tick as i64;
    let zone_seen = agent.beliefs.get("zone_seen").and_then(Value::as_object);
    let stalest_zone = observation
        .entities
        .iter()
        .filter(|e| e.kind == "GameZone")
        .map(|z| {
            (
                tick - zone_seen
                    .and_then(|m| m.get(&z.id))
                    .and_then(Value::as_i64)
                    .unwrap_or(-1),
                z,
            )
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.id.cmp(&a.1.id)))
        .map(|(_, z)| pos(z));
    let drones: Vec<(i64, i64)> = observation
        .entities
        .iter()
        .filter(|e| {
            e.id != agent.id && e.kind == "AerialUnit" && kinds::alive(e) && text(e, "team") == team
        })
        .map(pos)
        .collect();
    let allies: Vec<(i64, i64)> = observation
        .entities
        .iter()
        .filter(|e| kinds::combatant(e) && kinds::alive(e) && text(e, "team") == team)
        .map(pos)
        .collect();
    let centroid = (!allies.is_empty()).then(|| {
        let n = allies.len() as i64;
        (
            allies.iter().map(|a| a.0).sum::<i64>() / n,
            allies.iter().map(|a| a.1).sum::<i64>() / n,
        )
    });
    let hex = |a: (i64, i64), b: (i64, i64)| hex_distance(a.0, a.1, b.0, b.1) as f64;
    let nearest = |c: (i64, i64), set: &[(i64, i64)]| {
        set.iter().map(|p| hex(c, *p)).fold(f64::INFINITY, f64::min)
    };
    let progress =
        |c: (i64, i64), t: Option<(i64, i64)>| t.map_or(0.0, |t| hex(here, t) - hex(c, t));
    let stale_now = nearest(here, &stale);
    let score = |c: (i64, i64)| {
        let margin = shooters
            .iter()
            .map(|s| hex(c, (s.0, s.1)) - (s.2 + 1) as f64)
            .fold(3.0, f64::min)
            .clamp(-3.0, 3.0);
        let pursuit = if stale.is_empty() {
            0.0
        } else {
            stale_now - nearest(c, &stale)
        };
        let coverage = contacts
            .iter()
            .filter(|p| in_euclid_range(c, **p, radar))
            .count()
            .min(5) as f64;
        let fuel_margin = depot.as_ref().map_or(5.0, |(_, d)| {
            (((fuel - fuel_cost) * reach) as f64 - hex(c, *d)) / reach as f64
        });
        pol.threat_margin * margin
            + pol.stale_pursuit * pursuit
            + pol.contact_coverage * coverage
            + pol.zone_staleness * progress(c, stalest_zone)
            + pol.fuel_margin * fuel_margin.clamp(0.0, 5.0)
            + pol.drone_spacing * nearest(c, &drones).min(10.0)
            + pol.ally_support * progress(c, centroid)
    };
    let mut best = (pol.hold_bias + score(here), None);
    for c in cells {
        // Only cells from which the remaining fuel can still bring the drone home.
        if let Some((_, d)) = &depot
            && (fuel - fuel_cost) * reach < hex(c, *d) as i64
        {
            continue;
        }
        let s = score(c);
        if s > best.0 {
            best = (s, fly(c));
        }
    }
    best.1
}
