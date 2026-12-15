//! GroundSim 2.0 hybrid System Dynamics + Agent-Based Simulation bridge, support-unit behaviours,
//! and resource-conserving rules (ADR-029).
//!
//! Individual unit inventories (`Entity.resources`) and `shield` remain authoritative in ABM;
//! shared organization stocks remain authoritative in Simlin.

use crate::{
    GroundRules, hex_center, hex_distance, hex_neighbors, load_ground_metamodel, manhattan, number,
    text,
};
use digitalrust_simulation::{
    Action, Behaviour, Entity, Event, Goal, Observation, Publisher, Rules, Scenario, World,
};
use digitalrust_simulation_hybrid::{
    AbmSignal, BindingSet, ExperimentConfig, ExperimentReport, ExperimentSummary,
    HybridCoordinator, HybridDomainBridge, SimlinAdapter, StockReservationLedger,
};
use digitalrust_simulation_krabmaga::Krabmaga;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Maximum individual shield for health restoration caps.
pub const MAX_UNIT_SHIELD: i64 = 8;

/// Trainable strategic policy for `LogisticsUnit` and `MedicalUnit` (16 parameters, saved to
/// `examples/groundsim/data/support-policy.json`). Replaces brittle ping-pong evasion with
/// threat-aware detour routing, partner target deconfliction, and learned urgency weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupportPolicy {
    // Logistics target selection weights
    pub log_ammo_urgency: f64,
    pub log_fuel_urgency: f64,
    pub log_food_urgency: f64,
    pub log_medic_resupply_bonus: f64,
    pub log_distance_penalty: f64,
    pub log_target_threat_penalty: f64,
    pub log_partner_overlap_penalty: f64,
    pub log_depot_reload_threshold: f64,
    // Logistics & Medic detour movement weights
    pub move_goal_weight: f64,
    pub move_threat_avoid_weight: f64,
    pub move_threat_radius: f64,
    pub move_ally_cover_weight: f64,
    // Medic triage & vanguard positioning weights
    pub med_wound_urgency: f64,
    pub med_distance_penalty: f64,
    pub med_partner_overlap_penalty: f64,
    pub med_vanguard_trail: f64,
}

impl Default for SupportPolicy {
    fn default() -> Self {
        Self {
            log_ammo_urgency: 14.0,
            log_fuel_urgency: 12.0,
            log_food_urgency: 6.0,
            log_medic_resupply_bonus: 18.0,
            log_distance_penalty: 1.4,
            log_target_threat_penalty: 8.0,
            log_partner_overlap_penalty: 28.0,
            log_depot_reload_threshold: 20.0,
            move_goal_weight: 5.0,
            move_threat_avoid_weight: 10.0,
            move_threat_radius: 5.0,
            move_ally_cover_weight: 1.5,
            med_wound_urgency: 16.0,
            med_distance_penalty: 1.5,
            med_partner_overlap_penalty: 30.0,
            med_vanguard_trail: 2.0,
        }
    }
}

impl SupportPolicy {
    pub const PARAM_COUNT: usize = 16;

    pub fn load_default() -> Self {
        serde_json::from_str(include_str!("../data/support-policy.json")).unwrap_or_default()
    }
}

/// Dedicated trainable agent for `LogisticsUnit` (**Log V4**, 12 parameters, saved to
/// `examples/groundsim/data/log-v4-policy.json`). Optimized for maximum units served and
/// deliveries rather than passive survival.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogV4Policy {
    pub ammo_urgency: f64,
    pub fuel_urgency: f64,
    pub food_urgency: f64,
    pub medic_resupply_bonus: f64,
    pub distance_penalty: f64,
    pub target_threat_penalty: f64,
    pub partner_overlap_penalty: f64,
    pub depot_reload_threshold: f64,
    pub move_goal_weight: f64,
    pub move_threat_avoid_weight: f64,
    pub move_threat_radius: f64,
    pub move_ally_cover_weight: f64,
}

impl Default for LogV4Policy {
    fn default() -> Self {
        let s = SupportPolicy::default();
        Self {
            ammo_urgency: s.log_ammo_urgency,
            fuel_urgency: s.log_fuel_urgency,
            food_urgency: s.log_food_urgency,
            medic_resupply_bonus: s.log_medic_resupply_bonus,
            distance_penalty: s.log_distance_penalty,
            target_threat_penalty: s.log_target_threat_penalty,
            partner_overlap_penalty: s.log_partner_overlap_penalty,
            depot_reload_threshold: s.log_depot_reload_threshold,
            move_goal_weight: s.move_goal_weight,
            move_threat_avoid_weight: s.move_threat_avoid_weight,
            move_threat_radius: s.move_threat_radius,
            move_ally_cover_weight: s.move_ally_cover_weight,
        }
    }
}

impl LogV4Policy {
    pub const PARAM_COUNT: usize = 12;

    pub fn load_default() -> Self {
        serde_json::from_str(include_str!("../data/log-v4-policy.json")).unwrap_or_default()
    }

    pub fn to_flat(&self) -> Vec<f64> {
        vec![
            self.ammo_urgency,
            self.fuel_urgency,
            self.food_urgency,
            self.medic_resupply_bonus,
            self.distance_penalty,
            self.target_threat_penalty,
            self.partner_overlap_penalty,
            self.depot_reload_threshold,
            self.move_goal_weight,
            self.move_threat_avoid_weight,
            self.move_threat_radius,
            self.move_ally_cover_weight,
        ]
    }

    pub fn from_flat(v: &[f64]) -> Result<Self, String> {
        if v.len() != Self::PARAM_COUNT {
            return Err(format!(
                "expected {} LogV4Policy params, got {}",
                Self::PARAM_COUNT,
                v.len()
            ));
        }
        Ok(Self {
            ammo_urgency: v[0].clamp(0.5, 45.0),
            fuel_urgency: v[1].clamp(0.5, 45.0),
            food_urgency: v[2].clamp(0.5, 35.0),
            medic_resupply_bonus: v[3].clamp(0.0, 60.0),
            distance_penalty: v[4].clamp(0.1, 10.0),
            target_threat_penalty: v[5].clamp(0.0, 25.0),
            partner_overlap_penalty: v[6].clamp(0.0, 90.0),
            depot_reload_threshold: v[7].clamp(6.0, 60.0),
            move_goal_weight: v[8].clamp(0.5, 30.0),
            move_threat_avoid_weight: v[9].clamp(0.0, 30.0),
            move_threat_radius: v[10].clamp(1.5, 7.0),
            move_ally_cover_weight: v[11].clamp(0.0, 10.0),
        })
    }

    pub fn to_support_policy(&self) -> SupportPolicy {
        SupportPolicy {
            log_ammo_urgency: self.ammo_urgency,
            log_fuel_urgency: self.fuel_urgency,
            log_food_urgency: self.food_urgency,
            log_medic_resupply_bonus: self.medic_resupply_bonus,
            log_distance_penalty: self.distance_penalty,
            log_target_threat_penalty: self.target_threat_penalty,
            log_partner_overlap_penalty: self.partner_overlap_penalty,
            log_depot_reload_threshold: self.depot_reload_threshold,
            move_goal_weight: self.move_goal_weight,
            move_threat_avoid_weight: self.move_threat_avoid_weight,
            move_threat_radius: self.move_threat_radius,
            move_ally_cover_weight: self.move_ally_cover_weight,
            ..SupportPolicy::default()
        }
    }
}

/// Dedicated trainable agent for `MedicalUnit` (**Med V4**, 8 parameters, saved to
/// `examples/groundsim/data/med-v4-policy.json`). Optimized for maximum wounded units healed
/// and total HP restored, willing to sacrifice itself under fire to save allies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MedV4Policy {
    pub wound_urgency: f64,
    pub distance_penalty: f64,
    pub partner_overlap_penalty: f64,
    pub vanguard_trail: f64,
    pub move_goal_weight: f64,
    pub move_threat_avoid_weight: f64,
    pub move_threat_radius: f64,
    pub move_ally_cover_weight: f64,
}

impl Default for MedV4Policy {
    fn default() -> Self {
        let s = SupportPolicy::default();
        Self {
            wound_urgency: s.med_wound_urgency,
            distance_penalty: s.med_distance_penalty,
            partner_overlap_penalty: s.med_partner_overlap_penalty,
            vanguard_trail: s.med_vanguard_trail,
            move_goal_weight: s.move_goal_weight,
            move_threat_avoid_weight: 4.0,
            move_threat_radius: 3.0,
            move_ally_cover_weight: s.move_ally_cover_weight,
        }
    }
}

impl MedV4Policy {
    pub const PARAM_COUNT: usize = 8;

    pub fn load_default() -> Self {
        serde_json::from_str(include_str!("../data/med-v4-policy.json")).unwrap_or_default()
    }

    pub fn to_flat(&self) -> Vec<f64> {
        vec![
            self.wound_urgency,
            self.distance_penalty,
            self.partner_overlap_penalty,
            self.vanguard_trail,
            self.move_goal_weight,
            self.move_threat_avoid_weight,
            self.move_threat_radius,
            self.move_ally_cover_weight,
        ]
    }

    pub fn from_flat(v: &[f64]) -> Result<Self, String> {
        if v.len() != Self::PARAM_COUNT {
            return Err(format!(
                "expected {} MedV4Policy params, got {}",
                Self::PARAM_COUNT,
                v.len()
            ));
        }
        Ok(Self {
            wound_urgency: v[0].clamp(1.0, 50.0),
            distance_penalty: v[1].clamp(0.1, 10.0),
            partner_overlap_penalty: v[2].clamp(0.0, 90.0),
            vanguard_trail: v[3].clamp(0.5, 6.0),
            move_goal_weight: v[4].clamp(0.5, 30.0),
            move_threat_avoid_weight: v[5].clamp(0.0, 20.0),
            move_threat_radius: v[6].clamp(1.0, 6.0),
            move_ally_cover_weight: v[7].clamp(0.0, 10.0),
        })
    }

    pub fn to_support_policy(&self) -> SupportPolicy {
        SupportPolicy {
            med_wound_urgency: self.wound_urgency,
            med_distance_penalty: self.distance_penalty,
            med_partner_overlap_penalty: self.partner_overlap_penalty,
            med_vanguard_trail: self.vanguard_trail,
            move_goal_weight: self.move_goal_weight,
            move_threat_avoid_weight: self.move_threat_avoid_weight,
            move_threat_radius: self.move_threat_radius,
            move_ally_cover_weight: self.move_ally_cover_weight,
            ..SupportPolicy::default()
        }
    }
}

impl SupportPolicy {
    pub fn to_flat(&self) -> Vec<f64> {
        vec![
            self.log_ammo_urgency,
            self.log_fuel_urgency,
            self.log_food_urgency,
            self.log_medic_resupply_bonus,
            self.log_distance_penalty,
            self.log_target_threat_penalty,
            self.log_partner_overlap_penalty,
            self.log_depot_reload_threshold,
            self.move_goal_weight,
            self.move_threat_avoid_weight,
            self.move_threat_radius,
            self.move_ally_cover_weight,
            self.med_wound_urgency,
            self.med_distance_penalty,
            self.med_partner_overlap_penalty,
            self.med_vanguard_trail,
        ]
    }

    pub fn from_flat(v: &[f64]) -> Result<Self, String> {
        if v.len() != Self::PARAM_COUNT {
            return Err(format!(
                "expected {} SupportPolicy params, got {}",
                Self::PARAM_COUNT,
                v.len()
            ));
        }
        Ok(Self {
            log_ammo_urgency: v[0].clamp(0.5, 40.0),
            log_fuel_urgency: v[1].clamp(0.5, 40.0),
            log_food_urgency: v[2].clamp(0.5, 30.0),
            log_medic_resupply_bonus: v[3].clamp(0.0, 50.0),
            log_distance_penalty: v[4].clamp(0.1, 10.0),
            log_target_threat_penalty: v[5].clamp(0.0, 30.0),
            log_partner_overlap_penalty: v[6].clamp(0.0, 80.0),
            log_depot_reload_threshold: v[7].clamp(8.0, 60.0),
            move_goal_weight: v[8].clamp(0.5, 25.0),
            move_threat_avoid_weight: v[9].clamp(0.0, 35.0),
            move_threat_radius: v[10].clamp(2.0, 9.0),
            move_ally_cover_weight: v[11].clamp(0.0, 10.0),
            med_wound_urgency: v[12].clamp(1.0, 45.0),
            med_distance_penalty: v[13].clamp(0.1, 10.0),
            med_partner_overlap_penalty: v[14].clamp(0.0, 80.0),
            med_vanguard_trail: v[15].clamp(1.0, 6.0),
        })
    }
}

/// Seeded operational strategy assigned to an organization at scenario start so battles
/// exhibit genuine strategic diversity (flanking, pincer, breakthrough, balanced) while
/// remaining 100% deterministic for any given seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationalStrategy {
    BalancedFront,
    NorthHammer,
    SouthHammer,
    DoubleEnvelopment,
    CenterSpearhead,
    RearAmbush,
    SupportHunter,
}

impl OperationalStrategy {
    pub const ALL: [Self; 7] = [
        Self::BalancedFront,
        Self::NorthHammer,
        Self::SouthHammer,
        Self::DoubleEnvelopment,
        Self::CenterSpearhead,
        Self::RearAmbush,
        Self::SupportHunter,
    ];

    pub fn from_seed(seed: u64, team_salt: u64) -> Self {
        let mut x =
            seed.wrapping_mul(0x9e3779b97f4a7c15) ^ team_salt.wrapping_mul(0xbf58476d1ce4e5b9);
        x ^= x >> 30;
        x = x.wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        Self::ALL[(x as usize) % Self::ALL.len()]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BalancedFront => "Balanced Front",
            Self::NorthHammer => "North Hammer",
            Self::SouthHammer => "South Hammer",
            Self::DoubleEnvelopment => "Double Envelopment",
            Self::CenterSpearhead => "Center Spearhead",
            Self::RearAmbush => "Rear Ambush",
            Self::SupportHunter => "Support Hunter",
        }
    }

    /// Assign each unit index (1..=10) a target sector zone id matching this operational plan.
    fn target_zone_for_unit(self, unit_num: usize) -> &'static str {
        match self {
            Self::BalancedFront => match unit_num {
                1..=3 => "zone-north",
                4..=7 => "zone-center",
                _ => "zone-south",
            },
            Self::NorthHammer => match unit_num {
                1..=7 => "zone-north",
                8..=9 => "zone-center",
                _ => "zone-south",
            },
            Self::SouthHammer => match unit_num {
                1 => "zone-north",
                2..=3 => "zone-center",
                _ => "zone-south",
            },
            Self::DoubleEnvelopment => match unit_num {
                1..=5 => "zone-north",
                _ => "zone-south",
            },
            Self::CenterSpearhead => match unit_num {
                1 => "zone-north",
                2..=9 => "zone-center",
                _ => "zone-south",
            },
            Self::RearAmbush => match unit_num {
                1..=2 => "zone-north",
                3..=4 => "zone-south",
                _ => "zone-center",
            },
            Self::SupportHunter => match unit_num {
                1..=3 => "zone-north",
                4..=6 => "zone-center",
                _ => "zone-south",
            },
        }
    }

    /// Return tactical role tag for unit 1..=10 under this strategy:
    /// `"flank_north"`, `"flank_south"`, `"hunter"`, `"reserve"`, or `"front"`.
    pub fn unit_role(self, unit_num: usize) -> &'static str {
        match self {
            Self::RearAmbush => match unit_num {
                1..=2 => "flank_north",
                9..=10 => "flank_south",
                5..=6 => "reserve",
                _ => "front",
            },
            Self::SupportHunter => match unit_num {
                1..=2 | 9..=10 => "hunter",
                5..=6 => "reserve",
                _ => "front",
            },
            Self::DoubleEnvelopment => match unit_num {
                1..=2 => "flank_north",
                9..=10 => "flank_south",
                _ => "front",
            },
            Self::NorthHammer | Self::SouthHammer => match unit_num {
                5..=6 => "reserve",
                _ => "front",
            },
            _ => "front",
        }
    }
}

/// Compute 6-direction hex compass bearing in degrees (30=NE, 90=E, 150=SE, 210=SW, 270=W, 330=NW).
pub fn bearing_from_hex_step(ax: i64, ay: i64, nx: i64, ny: i64, fallback: i64) -> i64 {
    if ax == nx && ay == ny {
        return fallback;
    }
    let (x1, y1) = hex_center(ax, ay);
    let (x2, y2) = hex_center(nx, ny);
    let deg = (x2 - x1).atan2(-(y2 - y1)).to_degrees().rem_euclid(360.0);
    let sector = ((deg / 60.0).floor() as i64).rem_euclid(6);
    sector * 60 + 30
}

/// Compute cardinal bearing in degrees (0=N, 90=E, 180=S, 270=W) from a delta.
pub fn bearing_from_delta(dx: i64, dy: i64, fallback: i64) -> i64 {
    if dx == 0 && dy == 0 {
        return fallback;
    }
    if dx.abs() >= dy.abs() {
        if dx > 0 { 90 } else { 270 }
    } else if dy < 0 {
        0
    } else {
        180
    }
}

/// Default initial bearing for a team (Red faces East 90°, Blue faces West 270°).
pub fn default_bearing(team: &str) -> i64 {
    if team == "red" { 90 } else { 270 }
}

/// Tactical attack aspect based on target's `bearing` vs vector from target -> attacker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackAspect {
    Front,
    Flank,
    Rear,
}

impl AttackAspect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Flank => "flank",
            Self::Rear => "rear",
        }
    }
    /// Extra damage awarded when striking from the flank (+1) or rear (+2).
    pub fn bonus_damage(self) -> i64 {
        match self {
            Self::Front => 0,
            Self::Flank => 1,
            Self::Rear => 2,
        }
    }
    /// Extra hit probability (%) awarded when striking from the flank (+10%) or rear (+25%).
    pub fn bonus_effectiveness(self) -> i64 {
        match self {
            Self::Front => 0,
            Self::Flank => 10,
            Self::Rear => 25,
        }
    }
}

/// Determine whether an attacker at `(ax, ay)` strikes a target at `(tx, ty)` facing `target_bearing`
/// from the Front, Flank, or Rear.
pub fn compute_attack_aspect(
    ax: i64,
    ay: i64,
    tx: i64,
    ty: i64,
    target_bearing: i64,
) -> AttackAspect {
    let vx = (ax - tx) as f64;
    let vy = (ay - ty) as f64;
    let len = vx.hypot(vy);
    if len < 1e-9 {
        return AttackAspect::Front;
    }
    // Bearing unit vector: 0=N(0,-1), 90=E(1,0), 180=S(0,1), 270=W(-1,0).
    let rad = (target_bearing as f64).to_radians();
    let fx = rad.sin();
    let fy = -rad.cos();
    let dot = ((vx * fx + vy * fy) / len).clamp(-1.0, 1.0);
    let angle_deg = dot.acos().to_degrees();
    if angle_deg >= 135.0 {
        AttackAspect::Rear
    } else if angle_deg >= 60.0 {
        AttackAspect::Flank
    } else {
        AttackAspect::Front
    }
}

/// Apply seeded operational strategies, tactical roles, and initial bearings to Red and Blue units.
pub fn apply_seeded_strategies(
    scenario: &mut Scenario,
) -> (OperationalStrategy, OperationalStrategy) {
    let red_strat = OperationalStrategy::from_seed(scenario.seed, 1);
    let blue_strat = OperationalStrategy::from_seed(scenario.seed, 2);
    for entity in &mut scenario.entities {
        if kinds::is_unit_kind(&entity.kind) {
            let team = text(entity, "team").to_owned();
            entity
                .properties
                .entry("bearing".into())
                .or_insert_with(|| json!(default_bearing(&team)));
            if entity.kind == "GroundUnit" {
                let role = if let Some(n) = entity
                    .id
                    .strip_prefix("red-")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    red_strat.unit_role(n)
                } else if let Some(n) = entity
                    .id
                    .strip_prefix("blue-")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    blue_strat.unit_role(n)
                } else {
                    "front"
                };
                entity.beliefs.insert("tactical_role".into(), json!(role));
            }
        }
    }
    for goal in &mut scenario.goals {
        if let Some(num_str) = goal.owner.strip_prefix("red-")
            && let Ok(num) = num_str.parse::<usize>()
        {
            goal.target = json!({ "zone": red_strat.target_zone_for_unit(num) });
        } else if let Some(num_str) = goal.owner.strip_prefix("blue-")
            && let Ok(num) = num_str.parse::<usize>()
        {
            goal.target = json!({ "zone": blue_strat.target_zone_for_unit(num) });
        }
    }
    (red_strat, blue_strat)
}

/// Load the embedded GroundSim 2.0 XMILE resource model.
pub fn load_groundsim_xmile() -> &'static str {
    include_str!("../data/hybrid/groundsim-resources.xmile")
}

/// Load the embedded external variable-binding definitions.
pub fn load_groundsim_bindings() -> Result<BindingSet, String> {
    serde_json::from_str(include_str!("../data/hybrid/groundsim-bindings.json"))
        .map_err(|e| format!("invalid GroundSim hybrid bindings: {e}"))
}

/// Load the 3-layer GroundSim metamodel widened to the 60x43 hybrid tactical grid (x: 0..=59, y: 0..=42).
pub fn load_groundsim_hybrid_metamodel() -> Result<digitalrust_simulation::Metamodel, String> {
    let mut model = load_ground_metamodel()?;
    widen_hybrid_metamodel(&mut model);
    Ok(model)
}

fn widen_hybrid_metamodel(model: &mut digitalrust_simulation::Metamodel) {
    for kind in [
        "GroundUnit",
        "MedicalUnit",
        "LogisticsUnit",
        "SupplyDepot",
        "GameZone",
    ] {
        if let Some(ty) = model.types.get_mut(kind) {
            if let Some(bounds) = ty.constraints.get_mut("x") {
                bounds.maximum = Some(59);
            }
            if let Some(bounds) = ty.constraints.get_mut("y") {
                bounds.maximum = Some(42);
            }
        }
    }
}

/// Load the GroundSim 2.0 hybrid scenario (GroundUnit + LogisticsUnit + MedicalUnit).
pub fn load_groundsim_hybrid_scenario() -> Result<Scenario, String> {
    serde_json::from_str(include_str!("../data/hybrid/ground-hybrid-scenario.json"))
        .map_err(|e| format!("invalid GroundSim hybrid scenario: {e}"))
}

/// Standard list of non-negative stocks checked every synchronization cycle.
pub fn groundsim_non_negative_stocks() -> Vec<String> {
    vec![
        "red_ammo".into(),
        "red_fuel".into(),
        "red_food".into(),
        "red_medical_supplies".into(),
        "red_pending_supply_requests".into(),
        "red_pending_medical_requests".into(),
        "blue_ammo".into(),
        "blue_fuel".into(),
        "blue_food".into(),
        "blue_medical_supplies".into(),
        "blue_pending_supply_requests".into(),
        "blue_pending_medical_requests".into(),
    ]
}

use crate::kind_agents::{self, AerialPolicy, ArmorPolicy};
use crate::kinds::{self, alive as is_unit_alive};
use crate::observation::{self, ObservationMode, ObservationPolicy};

fn cell_occupied_by_alive(entities: &[Entity], x: i64, y: i64, ignore_id: &str) -> bool {
    entities.iter().any(|e| {
        e.id != ignore_id && kinds::occupies(e) && number(e, "x") == x && number(e, "y") == y
    })
}

#[allow(clippy::too_many_arguments)]
fn step_toward(
    ax: i64,
    ay: i64,
    tx: i64,
    ty: i64,
    width: i64,
    height: i64,
    entities: &[Entity],
    self_id: &str,
) -> Option<(i64, i64)> {
    if ax == tx && ay == ty {
        return None;
    }
    let mut candidates: Vec<(i64, i64)> = hex_neighbors(ax, ay).into_iter().collect();
    candidates.sort_by_key(|&(nx, ny)| {
        (
            hex_distance(nx, ny, tx, ty),
            (nx - tx).abs() + (ny - ty).abs(),
        )
    });
    candidates.into_iter().find(|&(nx, ny)| {
        nx >= 0
            && ny >= 0
            && nx < width
            && ny < height
            && !cell_occupied_by_alive(entities, nx, ny, self_id)
    })
}

/// Choose the highest-scoring unoccupied neighbor cell for a support unit, smoothly routing
/// AROUND hostile combatants instead of oscillating 1-step-forward / 1-step-back!
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SupportRiskProfile {
    /// Logistics trucks stay conservative: wide threat radius, strong fire avoidance, prefer safe flanks.
    LogisticsConservative,
    /// Medics on active rescue: brave under fire, willing to push into enemy weapon range to save a wounded unit.
    MedicCombatRescue,
    /// Medics repositioning or reloading when not actively healing: moderate caution.
    MedicTransit,
}

#[allow(clippy::too_many_arguments)]
fn smart_support_step(
    ax: i64,
    ay: i64,
    tx: i64,
    ty: i64,
    service_range: i64,
    width: i64,
    height: i64,
    team: &str,
    entities: &[Entity],
    self_id: &str,
    pol: &SupportPolicy,
    risk: SupportRiskProfile,
) -> Option<(i64, i64)> {
    let cur_dist = manhattan(ax, ay, tx, ty) as f64;
    let (threat_weight_mult, eff_threat_radius, range_bonus_mult, escape_dist) = match risk {
        SupportRiskProfile::LogisticsConservative => {
            (1.15, pol.move_threat_radius.max(1.0), 2.8, 3i64)
        }
        SupportRiskProfile::MedicCombatRescue => (0.2, pol.move_threat_radius.max(1.0), 4.5, 1i64),
        SupportRiskProfile::MedicTransit => (0.6, pol.move_threat_radius.max(1.0), 2.8, 2i64),
    };
    // Recover current bearing so we penalize 180-degree hex ping-pong.
    let cur_bearing = entities
        .iter()
        .find(|e| e.id == self_id)
        .and_then(|e| e.properties.get("bearing"))
        .and_then(Value::as_i64);

    // Check immediate danger at current cell so we allow reversing when an enemy is right on top of us.
    let min_hostile_now = entities
        .iter()
        .filter(|e| kinds::combatant(e) && is_unit_alive(e) && text(e, "team") != team)
        .map(|e| manhattan(ax, ay, number(e, "x"), number(e, "y")))
        .min()
        .unwrap_or(99);

    let mut best: Option<(f64, (i64, i64))> = None;

    for (nx, ny) in hex_neighbors(ax, ay) {
        if nx < 0
            || ny < 0
            || nx >= width
            || ny >= height
            || cell_occupied_by_alive(entities, nx, ny, self_id)
        {
            continue;
        }
        let next_dist_i = manhattan(nx, ny, tx, ty);
        let next_dist = next_dist_i as f64;
        let progress = (cur_dist - next_dist) * pol.move_goal_weight;

        // Strong completion bonus when this step brings the unit inside service_range of its target!
        let range_bonus = if service_range > 0 && next_dist_i <= service_range {
            pol.move_goal_weight * range_bonus_mult
        } else {
            0.0
        };

        // Role-differentiated threat repulsion field:
        // - LogisticsConservative: strong repulsion across full enemy weapon range (5.5+ cells).
        // - MedicCombatRescue: minimal repulsion (0.2x, radius 2.5) so medics push under fire to heal.
        let mut threat_pen = 0.0;
        for e in entities {
            if kinds::combatant(e) && is_unit_alive(e) && text(e, "team") != team {
                let d = manhattan(nx, ny, number(e, "x"), number(e, "y")) as f64;
                if d <= eff_threat_radius {
                    let scale = if d <= 2.0 { 1.0 } else { 0.55 };
                    threat_pen += (eff_threat_radius + 1.0 - d)
                        * pol.move_threat_avoid_weight
                        * threat_weight_mult
                        * scale;
                }
            }
        }

        // Anti-oscillation hysteresis: discourage immediate 180-degree reversal
        // unless escaping an enemy inside this role's danger threshold.
        let reverse_pen = if min_hostile_now > escape_dist
            && cur_bearing.is_some_and(|cb| {
                let step_b = bearing_from_hex_step(ax, ay, nx, ny, cb);
                (step_b - cb).rem_euclid(360) == 180
            }) {
            pol.move_goal_weight * 2.5
        } else {
            0.0
        };

        // Mild preference for staying near friendly combat cover.
        let near_allies = entities
            .iter()
            .filter(|e| {
                e.kind == "GroundUnit"
                    && is_unit_alive(e)
                    && text(e, "team") == team
                    && manhattan(nx, ny, number(e, "x"), number(e, "y")) <= 5
            })
            .count()
            .min(3) as f64;
        let cover_bonus = near_allies * pol.move_ally_cover_weight;

        let score = progress + range_bonus - threat_pen - reverse_pen + cover_bonus;
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, (nx, ny)));
        }
    }
    best.map(|(_, pos)| pos)
}

/// Hybrid behaviour wrapper preserving any existing GroundUnit decision provider (`GroundBehaviour`,
/// `TeamBehaviour`, `MlpPolicy`, `MlpV2Policy`, `MlpV3Policy`) while adding trainable
/// `SupportPolicy`-driven `LogisticsUnit` and `MedicalUnit` support roles.
pub struct HybridGroundBehaviour<B> {
    inner: B,
    red_support: SupportPolicy,
    blue_support: SupportPolicy,
    default_log_support: Option<SupportPolicy>,
    default_med_support: Option<SupportPolicy>,
    /// Optional per-unit dedicated support-agent overrides keyed by `entity.id`.
    unit_support_policies: BTreeMap<String, SupportPolicy>,
    /// GroundSim 2.1 observation policy; the default (`Legacy`) leaves every pre-2.1 path untouched.
    observation: ObservationPolicy,
    /// GroundSim 2.1 kind-specific agents per side (`+kinds`); `None` keeps the existing paths.
    red_armor: Option<ArmorPolicy>,
    blue_armor: Option<ArmorPolicy>,
    red_aerial: Option<AerialPolicy>,
    blue_aerial: Option<AerialPolicy>,
}

impl<B> HybridGroundBehaviour<B> {
    /// Opt in to a GroundSim 2.1 observation policy for the native agents.
    pub fn with_observation(mut self, policy: ObservationPolicy) -> Self {
        self.observation = policy;
        self
    }

    pub fn new(inner: B) -> Self {
        let pol = SupportPolicy::load_default();
        let log_v4 = LogV4Policy::load_default().to_support_policy();
        let med_v4 = MedV4Policy::load_default().to_support_policy();
        Self {
            inner,
            red_support: pol.clone(),
            blue_support: pol,
            default_log_support: Some(log_v4),
            default_med_support: Some(med_v4),
            unit_support_policies: BTreeMap::new(),
            observation: ObservationPolicy::default(),
            red_armor: None,
            blue_armor: None,
            red_aerial: None,
            blue_aerial: None,
        }
    }

    /// Opt in to the kind-specific `ArmoredUnit` agent per side (`None` = existing path).
    pub fn with_armor_policies(
        mut self,
        red: Option<ArmorPolicy>,
        blue: Option<ArmorPolicy>,
    ) -> Self {
        self.red_armor = red;
        self.blue_armor = blue;
        self
    }

    /// Opt in to the kind-specific `AerialUnit` agent per side (`None` = scripted player).
    pub fn with_aerial_policies(
        mut self,
        red: Option<AerialPolicy>,
        blue: Option<AerialPolicy>,
    ) -> Self {
        self.red_aerial = red;
        self.blue_aerial = blue;
        self
    }

    fn aerial_for(&self, team: &str) -> Option<&AerialPolicy> {
        if team == "blue" {
            self.blue_aerial.as_ref()
        } else {
            self.red_aerial.as_ref()
        }
    }

    fn armor_for(&self, team: &str) -> Option<&ArmorPolicy> {
        if team == "blue" {
            self.blue_armor.as_ref()
        } else {
            self.red_armor.as_ref()
        }
    }

    pub fn with_support_policies(mut self, red: SupportPolicy, blue: SupportPolicy) -> Self {
        self.red_support = red;
        self.blue_support = blue;
        self.default_log_support = None;
        self.default_med_support = None;
        self.unit_support_policies.clear();
        self
    }

    pub fn with_unit_support_policies(mut self, policies: BTreeMap<String, SupportPolicy>) -> Self {
        self.unit_support_policies = policies;
        self
    }

    fn support_policy(&self, agent: &Entity, team: &str) -> &SupportPolicy {
        if let Some(p) = self.unit_support_policies.get(&agent.id) {
            return p;
        }
        if agent.kind == "LogisticsUnit"
            && let Some(p) = &self.default_log_support
        {
            return p;
        }
        if agent.kind == "MedicalUnit"
            && let Some(p) = &self.default_med_support
        {
            return p;
        }
        if team == "red" {
            &self.red_support
        } else {
            &self.blue_support
        }
    }
}

impl<B: Behaviour> Behaviour for HybridGroundBehaviour<B> {
    fn can_act(&self, agent: &Entity) -> bool {
        if kinds::combatant(agent) {
            self.inner.can_act(agent)
        } else {
            is_unit_alive(agent)
        }
    }

    fn order(&self, agents: Vec<String>, world: &World) -> Vec<String> {
        let mut ordered = self.inner.order(agents, world);
        ordered.sort_by(|a, b| {
            let ia = world.entities.get(a).map_or(0, |e| number(e, "initiative"));
            let ib = world.entities.get(b).map_or(0, |e| number(e, "initiative"));
            ib.cmp(&ia).then_with(|| a.cmp(b))
        });
        ordered
    }

    fn uses_co_located(&self) -> bool {
        self.inner.uses_co_located()
    }

    fn observe(&self, agent: &Entity, observation: &Observation) -> BTreeMap<String, Value> {
        let mode = self.observation.for_team(text(agent, "team"));
        if agent.kind == "AerialUnit" && self.aerial_for(text(agent, "team")).is_some() {
            if mode == ObservationMode::Legacy {
                return kind_agents::aerial_remember(agent, observation);
            }
            return kind_agents::aerial_remember(
                agent,
                &observation::restrict(observation, agent, mode).0,
            );
        }
        if !kinds::combatant(agent) {
            return agent.beliefs.clone();
        }
        if mode == ObservationMode::Legacy {
            return self.inner.observe(agent, observation);
        }
        // 2.1 contract: the agent only ever sees the restricted world, and contacts beyond its
        // own radar reach it through `shared_enemies` exactly as relayed contacts always did.
        let (restricted, seen) = observation::restrict(observation, agent, mode);
        let mut beliefs = self.inner.observe(agent, &restricted);
        let own: Vec<String> = beliefs
            .get("visible_enemies")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["id"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let shared: Vec<&observation::Sighting> = seen
            .iter()
            .filter(|s| kinds::is_unit_kind(&s.kind) && !own.contains(&s.id))
            .collect();
        if let Some(Value::Object(last_seen)) = beliefs.get_mut("last_seen") {
            for s in &shared {
                last_seen.insert(
                    s.id.clone(),
                    json!({"x":s.x,"y":s.y,"shield":s.shield,"tick":s.seen_tick}),
                );
            }
        }
        if !shared.is_empty()
            && matches!(
                beliefs.get("posture").and_then(Value::as_str),
                Some("investigate" | "advance")
            )
        {
            beliefs.insert("posture".into(), json!("intercept"));
        }
        beliefs.insert(
            "shared_enemies".into(),
            shared
                .iter()
                .map(|s| json!({"id":s.id,"x":s.x,"y":s.y,"shield":s.shield}))
                .collect(),
        );
        beliefs.insert("observation_mode".into(), json!(mode.label()));
        beliefs
    }

    fn propose(
        &self,
        agent: &Entity,
        observation: &Observation,
        goals: &[Goal],
        seed: u64,
    ) -> Option<Action> {
        let mode = self.observation.for_team(text(agent, "team"));
        let restricted;
        let observation = if mode == ObservationMode::Legacy {
            observation
        } else {
            restricted = observation::restrict(observation, agent, mode).0;
            &restricted
        };
        if agent.kind == "AerialUnit" {
            if let Some(pol) = self.aerial_for(text(agent, "team")) {
                return kind_agents::aerial_propose(pol, agent, observation);
            }
            return propose_aerial(agent, observation);
        }
        if agent.kind == "ArmoredUnit"
            && let Some(pol) = self.armor_for(text(agent, "team"))
        {
            return kind_agents::armor_propose(pol, agent, observation, goals);
        }
        let action = self.propose_legacy(agent, observation, goals, seed)?;
        if agent.kind == "ArmoredUnit" && action.capability == "move" {
            // Hold on off-cadence ticks instead of proposing a move the rules would reject.
            let interval = number(agent, "move_interval_ticks").max(1) as u64;
            if !observation.tick.is_multiple_of(interval) {
                return None;
            }
            if agent.resources.get("fuel").copied().unwrap_or(0) < number(agent, "fuel_per_hex") {
                return Some(Action {
                    actor: agent.id.clone(),
                    capability: "request_supply".into(),
                    payload: json!({ "team": text(agent, "team"), "resource": "fuel" }),
                });
            }
        }
        Some(action)
    }
}

/// Scripted reference player for the information-only `AerialUnit` (deterministic, no rolls):
/// refuel at the depot when low, keep outside the reach of known hostile shooters, otherwise
/// patrol the objective zones in id order.
pub fn propose_aerial(agent: &Entity, observation: &Observation) -> Option<Action> {
    let team = text(agent, "team");
    let (ax, ay) = (number(agent, "x"), number(agent, "y"));
    let reach = number(agent, "max_move_hexes").max(1);
    let fuel = agent.resources.get("fuel").copied().unwrap_or(0);
    let (width, height) = observation
        .entities
        .iter()
        .find(|e| e.kind == "Environment")
        .map(|e| (number(e, "width"), number(e, "height")))
        .unwrap_or((60, 43));
    let depot = observation.entities.iter().find(|e| {
        e.kind == "SupplyDepot"
            && text(e, "team") == team
            && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
    });
    let fly = |tx: i64, ty: i64| -> Option<Action> {
        // Best cell within reach: closest to the goal, ties broken by coordinates.
        let mut best: Option<(i64, i64, i64)> = None;
        for y in (ay - reach).max(0)..=(ay + reach).min(height - 1) {
            for x in (ax - reach).max(0)..=(ax + reach).min(width - 1) {
                let d = hex_distance(ax, ay, x, y);
                if d == 0 || d > reach {
                    continue;
                }
                let key = (hex_distance(x, y, tx, ty), x, y);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
        let (_, x, y) = best?;
        (hex_distance(x, y, tx, ty) < hex_distance(ax, ay, tx, ty)).then(|| Action {
            actor: agent.id.clone(),
            capability: "move".into(),
            payload: json!({ "x": x, "y": y }),
        })
    };
    if let Some(depot) = depot {
        let (dx, dy) = (number(depot, "x"), number(depot, "y"));
        let dist = hex_distance(ax, ay, dx, dy);
        let capacity = kinds::capacity(agent, "fuel").unwrap_or(0);
        if dist <= 2 && fuel < capacity {
            return Some(Action {
                actor: agent.id.clone(),
                capability: "load_from_depot".into(),
                payload: json!({ "depot": depot.id, "team": team }),
            });
        }
        // Turn back while the remaining orders can still cover the trip home.
        if fuel * reach <= dist + reach {
            return if fuel > 0 { fly(dx, dy) } else { None };
        }
    }
    if fuel <= 0 {
        return None;
    }
    // Step away from the nearest known hostile shooter that could reach this cell.
    let threat = observation
        .entities
        .iter()
        .filter(|e| kinds::combatant(e) && is_unit_alive(e) && text(e, "team") != team)
        .map(|e| (hex_distance(ax, ay, number(e, "x"), number(e, "y")), e))
        .filter(|(d, e)| *d <= number(e, "weapon_range") + 1)
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    if let Some((_, e)) = threat {
        let (ex, ey) = (number(e, "x"), number(e, "y"));
        return fly(
            (2 * ax - ex).clamp(0, width - 1),
            (2 * ay - ey).clamp(0, height - 1),
        );
    }
    let mut zones: Vec<&Entity> = observation
        .entities
        .iter()
        .filter(|e| e.kind == "GameZone")
        .collect();
    zones.sort_by(|a, b| a.id.cmp(&b.id));
    if zones.is_empty() {
        return None;
    }
    // One zone per 6 ticks, offset by the piece id so two aircraft cover different zones.
    let offset = agent.id.bytes().map(usize::from).sum::<usize>();
    let zone = zones[(observation.tick as usize / 6 + offset) % zones.len()];
    fly(number(zone, "x"), number(zone, "y"))
}

impl<B: Behaviour> HybridGroundBehaviour<B> {
    fn propose_legacy(
        &self,
        agent: &Entity,
        observation: &Observation,
        goals: &[Goal],
        seed: u64,
    ) -> Option<Action> {
        let (width, height) = observation
            .entities
            .iter()
            .find(|e| e.kind == "Environment")
            .map(|e| (number(e, "width"), number(e, "height")))
            .unwrap_or((60, 43));

        match agent.kind.as_str() {
            "GroundUnit" | "ArmoredUnit" => {
                let ammo = agent.resources.get("ammo").copied().unwrap_or(0);
                let fuel = agent.resources.get("fuel").copied().unwrap_or(0);
                let shield = number(agent, "shield");

                // Request medical care when wounded, gated on a live friendly medic and a 3-tick
                // cooldown so wounded units can still shoot or retreat instead of locking up.
                let team = text(agent, "team");
                let has_medic = observation.entities.iter().any(|e| {
                    e.kind == "MedicalUnit" && is_unit_alive(e) && text(e, "team") == team
                });
                if shield <= 2
                    && has_medic
                    && observation.tick.is_multiple_of(3)
                    && agent.capabilities.iter().any(|c| c == "request_medical")
                {
                    return Some(Action {
                        actor: agent.id.clone(),
                        capability: "request_medical".into(),
                        payload: json!({ "team": team }),
                    });
                }
                // Request resupply or head to the depot when out of ammo (or when out of fuel with
                // no immediate shot available). Units with fuel == 0 and ammo > 0 can still shoot!
                if ammo == 0 {
                    let (ax, ay) = (number(agent, "x"), number(agent, "y"));
                    let has_logistics = observation.entities.iter().any(|e| {
                        e.kind == "LogisticsUnit" && is_unit_alive(e) && text(e, "team") == team
                    });
                    if let Some(depot) = observation.entities.iter().find(|e| {
                        e.kind == "SupplyDepot"
                            && text(e, "team") == team
                            && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
                    }) {
                        let (dx_pos, dy_pos) = (number(depot, "x"), number(depot, "y"));
                        let dist = manhattan(ax, ay, dx_pos, dy_pos);
                        if dist <= 2 {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "load_from_depot".into(),
                                payload: json!({ "depot": depot.id, "team": team }),
                            });
                        }
                        if (!has_logistics || dist <= 8)
                            && fuel > 0
                            && let Some((nx, ny)) = step_toward(
                                ax,
                                ay,
                                dx_pos,
                                dy_pos,
                                width,
                                height,
                                &observation.entities,
                                &agent.id,
                            )
                        {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "move".into(),
                                payload: json!({ "dx": nx - ax, "dy": ny - ay }),
                            });
                        }
                    }
                    if agent.capabilities.iter().any(|c| c == "request_supply") {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "request_supply".into(),
                            payload: json!({ "team": team }),
                        });
                    }
                }

                let proposed = self.inner.propose(agent, observation, goals, seed);

                // Fog-of-War aware tactical role execution:
                // - "reserve": holds behind the front until tick >= 14 or an enemy enters radar range.
                // - "flank_north" / "flank_south": swings wide along top/bottom edge into enemy rear
                //   to strike enemy units from behind (rear-attack bonus) and raid support units.
                // - "hunter": prioritizes any spotted hostile LogisticsUnit / MedicalUnit in radar range.
                let team = text(agent, "team");
                let (ax, ay) = (number(agent, "x"), number(agent, "y"));
                let radar = number(agent, "radar").max(1);
                let w_range = number(agent, "weapon_range").max(1);
                let role = agent
                    .beliefs
                    .get("tactical_role")
                    .and_then(Value::as_str)
                    .unwrap_or("front");

                // Visible hostile entities within this unit's radar (Fog of War).
                let spotted_hostiles: Vec<&Entity> = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        is_unit_alive(e) && text(e, "team") != team && {
                            let dx = number(e, "x") - ax;
                            let dy = number(e, "y") - ay;
                            dx * dx + dy * dy <= radar * radar
                        }
                    })
                    .collect();

                let spotted_supports: Vec<&Entity> = spotted_hostiles
                    .iter()
                    .copied()
                    .filter(|e| matches!(e.kind.as_str(), "LogisticsUnit" | "MedicalUnit"))
                    .collect();

                let spotted_depot: Option<&Entity> = observation.entities.iter().find(|e| {
                    e.kind == "SupplyDepot"
                        && text(e, "team") != team
                        && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
                        && {
                            let dx = number(e, "x") - ax;
                            let dy = number(e, "y") - ay;
                            dx * dx + dy * dy <= radar * radar
                        }
                });

                // 1. Reserve role: hold back until tick 14 unless an enemy is spotted on radar.
                if role == "reserve" && observation.tick < 14 && spotted_hostiles.is_empty() {
                    return None;
                }

                // 2. Support Hunter / Flanker: prioritize hostile SupplyDepot or support units
                //    spotted within Fog-of-War radar!
                if matches!(role, "hunter" | "flank_north" | "flank_south")
                    && (!spotted_supports.is_empty() || spotted_depot.is_some())
                {
                    let target_opt = spotted_supports
                        .iter()
                        .copied()
                        .min_by_key(|e| {
                            (
                                manhattan(ax, ay, number(e, "x"), number(e, "y")),
                                e.id.clone(),
                            )
                        })
                        .or(spotted_depot);
                    if let Some(target) = target_opt {
                        let (tx, ty) = (number(target, "x"), number(target, "y"));
                        let dx = ax - tx;
                        let dy = ay - ty;
                        if ammo > 0 && dx * dx + dy * dy <= w_range * w_range {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "shoot".into(),
                                payload: json!({ "target": target.id }),
                            });
                        }
                        if fuel > 0
                            && let Some((nx, ny)) = step_toward(
                                ax,
                                ay,
                                tx,
                                ty,
                                width,
                                height,
                                &observation.entities,
                                &agent.id,
                            )
                        {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "move".into(),
                                payload: json!({ "dx": nx - ax, "dy": ny - ay }),
                            });
                        }
                    }
                }

                // 3. Deep Flank / Rear Ambush maneuver: sweep along top (y=1) or bottom (y=height-2)
                //    into the enemy rear (x=width-6 for Red, x=5 for Blue) before cutting inward!
                if matches!(role, "flank_north" | "flank_south")
                    && spotted_hostiles.is_empty()
                    && fuel > 0
                {
                    let edge_y = if role == "flank_north" { 1 } else { height - 2 };
                    let deep_x = if team == "red" { width - 6 } else { 5 };
                    let reached_deep = if team == "red" {
                        ax >= deep_x - 2
                    } else {
                        ax <= deep_x + 2
                    };
                    let (wx, wy) = if !reached_deep {
                        // First reach the flank corridor, then advance deep behind enemy lines.
                        if (ay - edge_y).abs() > 2 {
                            (ax, edge_y)
                        } else {
                            (deep_x, edge_y)
                        }
                    } else {
                        // Turn inward toward the enemy rear center to strike from behind!
                        (deep_x, height / 2)
                    };
                    if let Some((nx, ny)) = step_toward(
                        ax,
                        ay,
                        wx,
                        wy,
                        width,
                        height,
                        &observation.entities,
                        &agent.id,
                    ) {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "dx": nx - ax, "dy": ny - ay }),
                        });
                    }
                }

                // 4. Support Hunter sweep: when no enemies are on radar, push toward enemy rear
                //    lanes where logistics and medics operate.
                if role == "hunter" && spotted_hostiles.is_empty() && fuel > 0 {
                    let rear_x = if team == "red" { width - 9 } else { 8 };
                    let lane_y = if ay < height / 2 { 5 } else { height - 6 };
                    if let Some((nx, ny)) = step_toward(
                        ax,
                        ay,
                        rear_x,
                        lane_y,
                        width,
                        height,
                        &observation.entities,
                        &agent.id,
                    ) {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "dx": nx - ax, "dy": ny - ay }),
                        });
                    }
                }

                // 5. Endgame sweep & pincer surround: once all hostile combat GroundUnits are
                // eliminated, coordinate surviving GroundUnits to flank, cut off, and destroy
                // remaining hostile LogisticsUnit / MedicalUnit entities instead of idling at zones.
                let enemy_combatants_left = observation
                    .entities
                    .iter()
                    .any(|e| kinds::combatant(e) && is_unit_alive(e) && text(e, "team") != team);
                if !enemy_combatants_left {
                    let (ax, ay) = (number(agent, "x"), number(agent, "y"));
                    let w_range = number(agent, "weapon_range").max(1);
                    let mut enemy_supports: Vec<&Entity> = observation
                        .entities
                        .iter()
                        .filter(|e| {
                            matches!(e.kind.as_str(), "LogisticsUnit" | "MedicalUnit")
                                && is_unit_alive(e)
                                && text(e, "team") != team
                        })
                        .collect();
                    enemy_supports.sort_by_key(|e| {
                        (
                            manhattan(ax, ay, number(e, "x"), number(e, "y")),
                            e.id.clone(),
                        )
                    });

                    if let Some(target) = enemy_supports.first() {
                        let (tx, ty) = (number(target, "x"), number(target, "y"));
                        let dx = ax - tx;
                        let dy = ay - ty;
                        if ammo > 0 && dx * dx + dy * dy <= w_range * w_range {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "shoot".into(),
                                payload: json!({ "target": target.id }),
                            });
                        }
                        if fuel > 0 {
                            // Assign each friendly GroundUnit a distinct pincer/cut-off slot
                            // around the fleeing support unit (ahead, north flank, south flank, direct).
                            let mut friendly_ids: Vec<&str> = observation
                                .entities
                                .iter()
                                .filter(|e| {
                                    e.kind == "GroundUnit"
                                        && is_unit_alive(e)
                                        && text(e, "team") == team
                                })
                                .map(|e| e.id.as_str())
                                .collect();
                            friendly_ids.sort_unstable();
                            let slot = friendly_ids
                                .iter()
                                .position(|&id| id == agent.id.as_str())
                                .unwrap_or(0)
                                % 4;
                            // Escape direction is away from the center toward the enemy's back edge.
                            let escape_dx = if team == "red" { 2 } else { -2 };
                            let (goal_x, goal_y) = match slot {
                                0 => ((tx + escape_dx).clamp(0, width - 1), ty),
                                1 => (tx, (ty - 2).clamp(0, height - 1)),
                                2 => (tx, (ty + 2).clamp(0, height - 1)),
                                _ => (tx, ty),
                            };
                            let (dest_x, dest_y) = if manhattan(ax, ay, goal_x, goal_y) <= 1 {
                                (tx, ty)
                            } else {
                                (goal_x, goal_y)
                            };
                            if let Some((nx, ny)) = step_toward(
                                ax,
                                ay,
                                dest_x,
                                dest_y,
                                width,
                                height,
                                &observation.entities,
                                &agent.id,
                            ) {
                                return Some(Action {
                                    actor: agent.id.clone(),
                                    capability: "move".into(),
                                    payload: json!({ "dx": nx - ax, "dy": ny - ay }),
                                });
                            }
                        }
                    }
                }

                let proposed = proposed?;
                match proposed.capability.as_str() {
                    "move" if fuel <= 0 => Some(Action {
                        actor: agent.id.clone(),
                        capability: "request_supply".into(),
                        payload: json!({ "team": text(agent, "team"), "resource": "fuel" }),
                    }),
                    "shoot" if ammo <= 0 => Some(Action {
                        actor: agent.id.clone(),
                        capability: "request_supply".into(),
                        payload: json!({ "team": text(agent, "team"), "resource": "ammo" }),
                    }),
                    _ => Some(proposed),
                }
            }
            "LogisticsUnit" => {
                let team = text(agent, "team");
                let pol = self.support_policy(agent, team);
                let (ax, ay) = (number(agent, "x"), number(agent, "y"));
                let range = number(agent, "service_range").max(1);
                let cap = number(agent, "transfer_capacity").max(1);
                let cargo_ammo = agent.resources.get("ammo").copied().unwrap_or(0);
                let cargo_fuel = agent.resources.get("fuel").copied().unwrap_or(0);
                let cargo_food = agent.resources.get("food").copied().unwrap_or(0);
                let cargo_med = agent
                    .resources
                    .get("medical_supplies")
                    .copied()
                    .unwrap_or(0);
                let total_cargo = cargo_ammo + cargo_fuel + cargo_food + cargo_med;

                // Phase 1: If total cargo is low OR a critically needed resource (fuel/ammo/food/med)
                // is depleted while friendly units need it, route back to the friendly SupplyDepot
                // (provided the Depot actually has stock available in Simlin).
                let fuel_starved = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "GroundUnit"
                            && is_unit_alive(e)
                            && text(e, "team") == team
                            && e.resources.get("fuel").copied().unwrap_or(0) <= 3
                    })
                    .count();
                let ammo_starved = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "GroundUnit"
                            && is_unit_alive(e)
                            && text(e, "team") == team
                            && e.resources.get("ammo").copied().unwrap_or(0) <= 1
                    })
                    .count();
                let food_starved = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "GroundUnit"
                            && is_unit_alive(e)
                            && text(e, "team") == team
                            && e.resources.get("food").copied().unwrap_or(0) <= 1
                    })
                    .count();
                let med_starved = observation.entities.iter().any(|e| {
                    e.kind == "MedicalUnit"
                        && is_unit_alive(e)
                        && text(e, "team") == team
                        && e.resources.get("medical_supplies").copied().unwrap_or(0) <= 2
                });
                let sd_fuel = agent
                    .beliefs
                    .get(&format!("{team}_fuel"))
                    .and_then(Value::as_f64)
                    .unwrap_or(100.0);
                let sd_ammo = agent
                    .beliefs
                    .get(&format!("{team}_ammo"))
                    .and_then(Value::as_f64)
                    .unwrap_or(100.0);
                let sd_food = agent
                    .beliefs
                    .get(&format!("{team}_food"))
                    .and_then(Value::as_f64)
                    .unwrap_or(100.0);
                let sd_med = agent
                    .beliefs
                    .get(&format!("{team}_medical_supplies"))
                    .and_then(Value::as_f64)
                    .unwrap_or(50.0);
                let sd_svc_avail = agent
                    .beliefs
                    .get(&format!("{team}_service_availability"))
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0);
                let can_load_any = sd_svc_avail > 0.01
                    && ((cargo_ammo < 30 && sd_ammo >= 1.0)
                        || (cargo_fuel < 100 && sd_fuel >= 1.0)
                        || (cargo_food < 40 && sd_food >= 1.0)
                        || (cargo_med < 16 && sd_med >= 1.0));

                let has_combat_cargo = cargo_ammo >= 3 || cargo_fuel >= 10 || cargo_food >= 4;
                let depot_opt = observation.entities.iter().find(|e| {
                    e.kind == "SupplyDepot"
                        && text(e, "team") == team
                        && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
                });
                // Staggered convoy shuttle (learned from live matches): never send BOTH trucks
                // back to the SupplyDepot at once while this truck still carries usable cargo.
                let partner_already_shuttling = depot_opt.is_some_and(|depot| {
                    let (dx_pos, dy_pos) = (number(depot, "x"), number(depot, "y"));
                    let my_depot_dist = manhattan(ax, ay, dx_pos, dy_pos);
                    observation.entities.iter().any(|e| {
                        if e.kind != "LogisticsUnit"
                            || e.id == agent.id
                            || !is_unit_alive(e)
                            || text(e, "team") != team
                        {
                            return false;
                        }
                        let p_dist = manhattan(number(e, "x"), number(e, "y"), dx_pos, dy_pos);
                        let p_food = e.resources.get("food").copied().unwrap_or(0);
                        let p_cargo = e.resources.get("ammo").copied().unwrap_or(0)
                            + e.resources.get("fuel").copied().unwrap_or(0)
                            + p_food
                            + e.resources.get("medical_supplies").copied().unwrap_or(0);
                        let partner_reloading =
                            (p_cargo as f64) <= pol.log_depot_reload_threshold || p_food < 4;
                        partner_reloading
                            && p_dist <= my_depot_dist
                            && (p_cargo < total_cargo
                                || (p_cargo == total_cargo && e.id < agent.id))
                    })
                });
                let wants_depot_reload = can_load_any
                    && ((total_cargo as f64) <= pol.log_depot_reload_threshold
                        || (cargo_fuel < 10 && fuel_starved >= 2 && sd_fuel >= 10.0)
                        || (cargo_ammo < 3 && ammo_starved >= 2 && sd_ammo >= 3.0)
                        || (cargo_food < 4 && food_starved >= 3 && sd_food >= 12.0)
                        || (!has_combat_cargo && cargo_med == 0 && med_starved && sd_med >= 4.0)
                        || !has_combat_cargo);
                let needs_depot_reload =
                    wants_depot_reload && (!has_combat_cargo || !partner_already_shuttling);

                if needs_depot_reload && let Some(depot) = depot_opt {
                    let (dx_pos, dy_pos) = (number(depot, "x"), number(depot, "y"));
                    if manhattan(ax, ay, dx_pos, dy_pos) <= 2 {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "load_from_depot".into(),
                            payload: json!({ "depot": depot.id, "team": team }),
                        });
                    }
                    if let Some((nx, ny)) = smart_support_step(
                        ax,
                        ay,
                        dx_pos,
                        dy_pos,
                        2,
                        width,
                        height,
                        team,
                        &observation.entities,
                        &agent.id,
                        pol,
                        SupportRiskProfile::LogisticsConservative,
                    ) {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "x": nx, "y": ny }),
                        });
                    }
                }

                // Partner deconfliction: find other alive friendly LogisticsUnits so trucks split
                // across sectors instead of both chasing the exact same unit!
                let partner_positions: Vec<(i64, i64)> = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "LogisticsUnit"
                            && e.id != agent.id
                            && is_unit_alive(e)
                            && text(e, "team") == team
                    })
                    .map(|e| (number(e, "x"), number(e, "y")))
                    .collect();

                // Score all friendly GroundUnits and MedicalUnits using the trainable SupportPolicy.
                let best_target = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind.as_str(),
                            "GroundUnit" | "MedicalUnit" | "ArmoredUnit"
                        ) && is_unit_alive(e)
                            && text(e, "team") == team
                    })
                    .filter_map(|e| {
                        let (ex, ey) = (number(e, "x"), number(e, "y"));
                        let dist = manhattan(ax, ay, ex, ey) as f64;
                        let (urgency, res_name, avail) = if e.kind == "MedicalUnit" {
                            let m = e.resources.get("medical_supplies").copied().unwrap_or(0);
                            if m > 4 || cargo_med <= 0 {
                                return None;
                            }
                            (
                                (5 - m) as f64 * pol.log_medic_resupply_bonus,
                                "medical_supplies",
                                cargo_med,
                            )
                        } else {
                            let ua = e.resources.get("ammo").copied().unwrap_or(0);
                            let uf = e.resources.get("fuel").copied().unwrap_or(0);
                            let ufd = e.resources.get("food").copied().unwrap_or(0);
                            let mut opts = [
                                (
                                    if cargo_ammo > 0 {
                                        (3 - ua).max(0) as f64 * pol.log_ammo_urgency
                                            + if ua == 0 { pol.log_ammo_urgency } else { 0.0 }
                                    } else {
                                        -1.0
                                    },
                                    "ammo",
                                    cargo_ammo,
                                ),
                                (
                                    if cargo_fuel > 0 {
                                        (10 - uf).max(0) as f64 * (pol.log_fuel_urgency * 0.35)
                                            + if uf <= 2 { pol.log_fuel_urgency } else { 0.0 }
                                    } else {
                                        -1.0
                                    },
                                    "fuel",
                                    cargo_fuel,
                                ),
                                (
                                    if cargo_food > 0 && e.kind != "ArmoredUnit" {
                                        (4 - ufd).max(0) as f64 * pol.log_food_urgency
                                            + if ufd == 0 { pol.log_food_urgency } else { 0.0 }
                                    } else {
                                        -1.0
                                    },
                                    "food",
                                    cargo_food,
                                ),
                            ];
                            opts.sort_by(|a, b| b.0.total_cmp(&a.0));
                            if opts[0].0 <= 0.0 {
                                return None;
                            }
                            opts[0]
                        };

                        // Threat near target (Logistics is conservative: checks full weapon range 5)
                        let near_threats = observation
                            .entities
                            .iter()
                            .filter(|h| {
                                kinds::combatant(h)
                                    && is_unit_alive(h)
                                    && text(h, "team") != team
                                    && manhattan(ex, ey, number(h, "x"), number(h, "y")) <= 5
                            })
                            .count() as f64;

                        // Partner overlap: penalize targets that a partner LogisticsUnit is already much closer to.
                        let partner_closer = partner_positions.iter().any(|&(px, py)| {
                            let pd = manhattan(px, py, ex, ey) as f64;
                            pd + 2.0 < dist
                        });
                        let overlap_pen = if partner_closer {
                            pol.log_partner_overlap_penalty
                        } else {
                            0.0
                        };

                        // Immediate in-range delivery: only stop to deliver immediately when the
                        // in-range unit has meaningful urgency (don't waste ticks topping up a
                        // healthy unit at 9/10 fuel while starving allies wait nearby).
                        let in_range_now = manhattan(ax, ay, ex, ey) <= range;
                        let urgent_need = if e.kind == "MedicalUnit" {
                            e.resources.get("medical_supplies").copied().unwrap_or(0) <= 4
                        } else {
                            e.resources.get("ammo").copied().unwrap_or(0) < 3
                                || e.resources.get("fuel").copied().unwrap_or(0) <= 7
                                || e.resources.get("food").copied().unwrap_or(0) < 4
                        };
                        let score = if in_range_now && urgent_need {
                            1000.0 + urgency - dist * 0.5
                        } else {
                            urgency
                                - dist * pol.log_distance_penalty
                                - near_threats * pol.log_target_threat_penalty
                                - overlap_pen
                        };
                        Some((score, e, res_name, avail))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));

                if let Some((_, target, resource, avail)) = best_target {
                    let (tx, ty) = (number(target, "x"), number(target, "y"));
                    if manhattan(ax, ay, tx, ty) <= range {
                        if kinds::combatant(target) {
                            // Combined convoy resupply pack: top up ammo + fuel + food in one stop!
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "transfer_supply".into(),
                                payload: json!({
                                    "target": target.id,
                                    "team": team,
                                    "resource": "pack",
                                    "amount": cap,
                                }),
                            });
                        }
                        let unit_load = match resource {
                            "ammo" => 3,
                            "fuel" => 10,
                            "food" => 4,
                            "medical_supplies" => 8,
                            _ => (cap / 10).max(3),
                        };
                        let amount = unit_load.min(avail);
                        if amount > 0 {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "transfer_supply".into(),
                                payload: json!({
                                    "target": target.id,
                                    "team": team,
                                    "resource": resource,
                                    "amount": amount,
                                }),
                            });
                        }
                    } else if let Some((nx, ny)) = smart_support_step(
                        ax,
                        ay,
                        tx,
                        ty,
                        range,
                        width,
                        height,
                        team,
                        &observation.entities,
                        &agent.id,
                        pol,
                        SupportRiskProfile::LogisticsConservative,
                    ) {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "x": nx, "y": ny }),
                        });
                    }
                }
                // Phase 3: Forward convoy escort — advance with the vanguard from Turn 1 so
                // convoys stay 4 hexes behind the front line instead of idling at spawn.
                let mut friendlies: Vec<(i64, i64)> = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "GroundUnit" && is_unit_alive(e) && text(e, "team") == team
                    })
                    .map(|e| (number(e, "x"), number(e, "y")))
                    .collect();
                if !friendlies.is_empty() && has_combat_cargo {
                    if team == "red" {
                        friendlies.sort_by_key(|(x, _)| -*x);
                    } else {
                        friendlies.sort_by_key(|(x, _)| *x);
                    }
                    let vanguard = &friendlies[..friendlies.len().min(4)];
                    let front_x =
                        vanguard.iter().map(|(x, _)| *x).sum::<i64>() / vanguard.len() as i64;
                    let front_y =
                        vanguard.iter().map(|(_, y)| *y).sum::<i64>() / vanguard.len() as i64;
                    let stage_x = if team == "red" {
                        (front_x - 6).clamp(2, width - 3)
                    } else {
                        (front_x + 6).clamp(2, width - 3)
                    };
                    let lane_offset = if agent.id.ends_with("-1") { -4 } else { 4 };
                    let stage_y = (front_y + lane_offset).clamp(2, height - 3);
                    if manhattan(ax, ay, stage_x, stage_y) > 2
                        && let Some((nx, ny)) = smart_support_step(
                            ax,
                            ay,
                            stage_x,
                            stage_y,
                            2,
                            width,
                            height,
                            team,
                            &observation.entities,
                            &agent.id,
                            pol,
                            SupportRiskProfile::LogisticsConservative,
                        )
                    {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "x": nx, "y": ny }),
                        });
                    }
                }
                None
            }
            "MedicalUnit" => {
                let team = text(agent, "team");
                let pol = self.support_policy(agent, team);
                let (ax, ay) = (number(agent, "x"), number(agent, "y"));
                let range = number(agent, "service_range").max(1);
                let med_cargo = agent
                    .resources
                    .get("medical_supplies")
                    .copied()
                    .unwrap_or(0);

                // Phase 1: Medics rely on LogisticsUnits for medical_supplies resupply.
                // When medkit is empty (0), actively rendezvous with the nearest friendly LogisticsUnit
                // carrying medical_supplies (or drive to SupplyDepot if no LogisticsUnit has any).
                if med_cargo <= 1 {
                    let best_log_with_med = observation
                        .entities
                        .iter()
                        .filter(|e| {
                            e.kind == "LogisticsUnit"
                                && is_unit_alive(e)
                                && text(e, "team") == team
                                && e.resources.get("medical_supplies").copied().unwrap_or(0) > 0
                        })
                        .min_by_key(|e| manhattan(ax, ay, number(e, "x"), number(e, "y")));

                    if med_cargo == 0 {
                        if let Some(truck) = best_log_with_med {
                            let (lx, ly) = (number(truck, "x"), number(truck, "y"));
                            let log_range = number(truck, "service_range").max(1);
                            if manhattan(ax, ay, lx, ly) > log_range
                                && let Some((nx, ny)) = smart_support_step(
                                    ax,
                                    ay,
                                    lx,
                                    ly,
                                    log_range,
                                    width,
                                    height,
                                    team,
                                    &observation.entities,
                                    &agent.id,
                                    pol,
                                    SupportRiskProfile::MedicTransit,
                                )
                            {
                                return Some(Action {
                                    actor: agent.id.clone(),
                                    capability: "move".into(),
                                    payload: json!({ "x": nx, "y": ny }),
                                });
                            }
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "request_supply".into(),
                                payload: json!({ "team": team, "resource": "medical_supplies" }),
                            });
                        } else if agent
                            .beliefs
                            .get(&format!("{team}_medical_supplies"))
                            .and_then(Value::as_f64)
                            .unwrap_or(50.0)
                            >= 1.0
                            && agent
                                .beliefs
                                .get(&format!("{team}_service_availability"))
                                .and_then(Value::as_f64)
                                .unwrap_or(1.0)
                                > 0.01
                            && let Some(depot) = observation.entities.iter().find(|e| {
                                e.kind == "SupplyDepot"
                                    && text(e, "team") == team
                                    && e.properties.get("destroyed").and_then(Value::as_bool)
                                        != Some(true)
                            })
                        {
                            let (dx_pos, dy_pos) = (number(depot, "x"), number(depot, "y"));
                            if manhattan(ax, ay, dx_pos, dy_pos) <= 2 {
                                return Some(Action {
                                    actor: agent.id.clone(),
                                    capability: "load_from_depot".into(),
                                    payload: json!({ "depot": depot.id, "team": team }),
                                });
                            }
                            if let Some((nx, ny)) = smart_support_step(
                                ax,
                                ay,
                                dx_pos,
                                dy_pos,
                                2,
                                width,
                                height,
                                team,
                                &observation.entities,
                                &agent.id,
                                pol,
                                SupportRiskProfile::MedicTransit,
                            ) {
                                return Some(Action {
                                    actor: agent.id.clone(),
                                    capability: "move".into(),
                                    payload: json!({ "x": nx, "y": ny }),
                                });
                            }
                        }
                    } else if best_log_with_med.is_none()
                        && agent
                            .beliefs
                            .get(&format!("{team}_medical_supplies"))
                            .and_then(Value::as_f64)
                            .unwrap_or(50.0)
                            >= 1.0
                        && agent
                            .beliefs
                            .get(&format!("{team}_service_availability"))
                            .and_then(Value::as_f64)
                            .unwrap_or(1.0)
                            > 0.01
                        && let Some(depot) = observation.entities.iter().find(|e| {
                            e.kind == "SupplyDepot"
                                && text(e, "team") == team
                                && e.properties.get("destroyed").and_then(Value::as_bool)
                                    != Some(true)
                        })
                    {
                        let (dx_pos, dy_pos) = (number(depot, "x"), number(depot, "y"));
                        if manhattan(ax, ay, dx_pos, dy_pos) <= 2 {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "load_from_depot".into(),
                                payload: json!({ "depot": depot.id, "team": team }),
                            });
                        }
                        if let Some((nx, ny)) = smart_support_step(
                            ax,
                            ay,
                            dx_pos,
                            dy_pos,
                            2,
                            width,
                            height,
                            team,
                            &observation.entities,
                            &agent.id,
                            pol,
                            SupportRiskProfile::MedicTransit,
                        ) {
                            return Some(Action {
                                actor: agent.id.clone(),
                                capability: "move".into(),
                                payload: json!({ "x": nx, "y": ny }),
                            });
                        }
                    }
                }

                // Partner deconfliction for Medics so the two medics cover different wounded units.
                let partner_meds: Vec<(i64, i64)> = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "MedicalUnit"
                            && e.id != agent.id
                            && is_unit_alive(e)
                            && text(e, "team") == team
                    })
                    .map(|e| (number(e, "x"), number(e, "y")))
                    .collect();

                // Phase 2: Triage the highest-priority wounded friendly unit (GroundUnit, LogisticsUnit,
                // or partner MedicalUnit).
                if med_cargo > 0
                    && let Some((_, wounded)) = observation
                        .entities
                        .iter()
                        .filter(|e| {
                            e.id != agent.id
                                && matches!(
                                    e.kind.as_str(),
                                    "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
                                )
                                && is_unit_alive(e)
                                && text(e, "team") == team
                                && {
                                    let max_sh = if e.kind == "GroundUnit" {
                                        MAX_UNIT_SHIELD
                                    } else {
                                        5
                                    };
                                    number(e, "shield") < max_sh
                                }
                        })
                        .map(|e| {
                            let (ex, ey) = (number(e, "x"), number(e, "y"));
                            let dist = manhattan(ax, ay, ex, ey) as f64;
                            let max_sh = if e.kind == "GroundUnit" {
                                MAX_UNIT_SHIELD
                            } else {
                                5
                            };
                            let cur_sh = number(e, "shield");
                            let missing = (max_sh - cur_sh) as f64;
                            // Prioritize stabilizing MOPS (shield 1) / near-death (shield 2) units
                            // before topping up lightly damaged units.
                            let critical_bonus = if cur_sh <= 1 {
                                4.0
                            } else if cur_sh == 2 {
                                2.0
                            } else {
                                0.0
                            };
                            let role_mult = if e.kind == "GroundUnit" { 1.0 } else { 0.85 };
                            let partner_closer = partner_meds
                                .iter()
                                .any(|&(px, py)| (manhattan(px, py, ex, ey) as f64) + 2.0 < dist);
                            let in_range_now = manhattan(ax, ay, ex, ey) <= range;
                            let score = if in_range_now {
                                1000.0
                                    + (missing + critical_bonus) * pol.med_wound_urgency * role_mult
                                    - dist * 0.5
                            } else {
                                (missing + critical_bonus) * pol.med_wound_urgency * role_mult
                                    - dist * pol.med_distance_penalty
                                    - if partner_closer {
                                        pol.med_partner_overlap_penalty
                                    } else {
                                        0.0
                                    }
                            };
                            (score, e)
                        })
                        .max_by(|a, b| a.0.total_cmp(&b.0))
                {
                    let (tx, ty) = (number(wounded, "x"), number(wounded, "y"));
                    if manhattan(ax, ay, tx, ty) <= range {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "restore_health".into(),
                            payload: json!({ "target": wounded.id, "team": team }),
                        });
                    } else if let Some((nx, ny)) = smart_support_step(
                        ax,
                        ay,
                        tx,
                        ty,
                        range,
                        width,
                        height,
                        team,
                        &observation.entities,
                        &agent.id,
                        pol,
                        SupportRiskProfile::MedicCombatRescue,
                    ) {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "x": nx, "y": ny }),
                        });
                    }
                }

                // Phase 3: Forward triage positioning — split north/south behind the vanguard!
                let mut friendlies: Vec<(i64, i64)> = observation
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == "GroundUnit" && is_unit_alive(e) && text(e, "team") == team
                    })
                    .map(|e| (number(e, "x"), number(e, "y")))
                    .collect();
                if !friendlies.is_empty() {
                    if team == "red" {
                        friendlies.sort_by_key(|(x, _)| -*x);
                    } else {
                        friendlies.sort_by_key(|(x, _)| *x);
                    }
                    let vanguard = &friendlies[..friendlies.len().min(4)];
                    let front_x =
                        vanguard.iter().map(|(x, _)| *x).sum::<i64>() / vanguard.len() as i64;
                    let front_y =
                        vanguard.iter().map(|(_, y)| *y).sum::<i64>() / vanguard.len() as i64;
                    let trail = pol.med_vanguard_trail.round() as i64;
                    let trail_x = if team == "red" {
                        (front_x - trail).max(0)
                    } else {
                        (front_x + trail).min(width - 1)
                    };
                    // Offset med-1 north and med-2 south by 2 cells to cover both wings cleanly.
                    let wing_y = if agent.id.ends_with("-1") {
                        (front_y - 2).max(1)
                    } else {
                        (front_y + 2).min(height - 2)
                    };
                    if manhattan(ax, ay, trail_x, wing_y) > 1
                        && let Some((nx, ny)) = smart_support_step(
                            ax,
                            ay,
                            trail_x,
                            wing_y,
                            1,
                            width,
                            height,
                            team,
                            &observation.entities,
                            &agent.id,
                            pol,
                            SupportRiskProfile::MedicTransit,
                        )
                    {
                        return Some(Action {
                            actor: agent.id.clone(),
                            capability: "move".into(),
                            payload: json!({ "x": nx, "y": ny }),
                        });
                    }
                }
                None
            }
            _ => None,
        }
    }
}

/// Hybrid rules wrapper delegating standard combat/movement/zone scoring to `GroundRules`
/// while enforcing individual resource consumption, support transfers, and conservation.
pub struct HybridGroundRules {
    inner: GroundRules,
    round_ledger: StockReservationLedger,
    observation: ObservationPolicy,
}

impl Default for HybridGroundRules {
    fn default() -> Self {
        Self::new()
    }
}

impl HybridGroundRules {
    pub fn new() -> Self {
        Self {
            inner: GroundRules,
            round_ledger: StockReservationLedger::default(),
            observation: ObservationPolicy::default(),
        }
    }

    /// Record the per-tick sighting history that `ObservationMode::Delayed` players read.
    pub fn with_observation(mut self, policy: ObservationPolicy) -> Self {
        self.observation = policy;
        self
    }

    fn sd_stock_key(team: &str, resource: &str) -> String {
        match resource {
            "medical" | "medical_supplies" => format!("{team}_medical_supplies"),
            other => format!("{team}_{other}"),
        }
    }
}

impl HybridGroundRules {
    fn next_u64(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn authoritative_service_availability(world: &World, team: &str) -> f64 {
        world
            .entities
            .values()
            .find(|e| e.kind == "Environment")
            .and_then(|env| env.beliefs.get(&format!("{team}_service_availability")))
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
    }
}

impl Rules for HybridGroundRules {
    fn begin_round(
        &mut self,
        world: &mut World,
        seed: u64,
    ) -> Vec<(String, Option<String>, Value)> {
        let mut events = Vec::new();

        // Roll strictly unique 1..=100 initiative values for EVERY alive unit via deterministic
        // Fisher-Yates shuffle (O(N), guaranteed unique for N <= 100, never loops or falls back
        // to alphabetical tie-breaking).
        let alive_ids: Vec<String> = world
            .entities
            .values()
            .filter(|e| is_unit_alive(e))
            .map(|e| e.id.clone())
            .collect();
        let mut rng_state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ world.tick.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mut pool: Vec<i64> = (1..=100).collect();
        for i in (1..pool.len()).rev() {
            let j = (Self::next_u64(&mut rng_state) as usize) % (i + 1);
            pool.swap(i, j);
        }

        for (idx, id) in alive_ids.into_iter().enumerate() {
            let init = pool[idx % pool.len()];
            if let Some(e) = world.entities.get_mut(&id) {
                e.properties.insert("initiative".into(), json!(init));
            }
            events.push((
                "unit.initiative".into(),
                Some(id),
                json!({ "initiative": init }),
            ));
        }

        // Initialize per-round stock reservation ledger from SD values exposed on Environment.
        let mut snap = BTreeMap::new();
        if let Some(env) = world.entities.values().find(|e| e.kind == "Environment") {
            for (k, v) in &env.beliefs {
                if let Some(f) = v.as_f64() {
                    snap.insert(k.clone(), f);
                }
            }
        }
        self.round_ledger.reset_from_snapshot(&snap);
        observation::record_history(world, &self.observation);

        // Recurring sustenance consumption (Food) every 3 ticks per alive GroundUnit.
        if world.tick.is_multiple_of(3) {
            let unit_ids: Vec<String> = world
                .entities
                .values()
                .filter(|e| e.kind == "GroundUnit" && is_unit_alive(e))
                .map(|e| e.id.clone())
                .collect();

            for id in unit_ids {
                if let Some(unit) = world.entities.get_mut(&id) {
                    let team = text(unit, "team").to_owned();
                    let food = unit.resources.get("food").copied().unwrap_or(0);
                    if food > 0 {
                        unit.resources.insert("food".into(), food - 1);
                        events.push((
                            "hybrid.resource_consumed".into(),
                            Some(id),
                            json!({ "team": team, "resource": "food", "amount": 1 }),
                        ));
                    } else {
                        // Sustenance shortage degrades wellbeing (shield down to min 1) and raises demand.
                        let shield = number(unit, "shield");
                        if shield > 1 {
                            let new_shield = shield - 1;
                            unit.properties.insert("shield".into(), json!(new_shield));
                            if new_shield == 1 {
                                unit.properties
                                    .insert("operational_status".into(), json!("MOPS"));
                                events.push((
                                    "entity.state".into(),
                                    Some(id.clone()),
                                    json!({ "operational_status": "MOPS", "shield": new_shield }),
                                ));
                            }
                        }
                        events.push((
                            "hybrid.supply_requested".into(),
                            Some(id),
                            json!({ "team": team, "resource": "food", "count": 1 }),
                        ));
                    }
                }
            }
        }
        events
    }

    fn apply(
        &mut self,
        world: &mut World,
        action: Action,
        seed: u64,
    ) -> Result<Vec<(String, Option<String>, Value)>, String> {
        let actor = world
            .entities
            .get(&action.actor)
            .ok_or_else(|| format!("unknown actor {}", action.actor))?
            .clone();
        if !is_unit_alive(&actor) {
            return Err("unit is destroyed or invalid".into());
        }

        match (actor.kind.as_str(), action.capability.as_str()) {
            ("GroundUnit" | "ArmoredUnit", "move") => {
                let fuel = actor.resources.get("fuel").copied().unwrap_or(0);
                // GroundUnit: 1 fuel, every tick. ArmoredUnit: declared cost and cadence.
                let (cost, interval) = if actor.kind == "ArmoredUnit" {
                    (
                        number(&actor, "fuel_per_hex").max(0),
                        number(&actor, "move_interval_ticks").max(1),
                    )
                } else {
                    (1, 1)
                };
                if !world.tick.is_multiple_of(interval as u64) {
                    return Err(format!("ArmoredUnit moves 1 hex every {interval} ticks"));
                }
                if fuel < cost {
                    return Err("insufficient fuel for movement".into());
                }
                let dx = action
                    .payload
                    .get("dx")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let dy = action
                    .payload
                    .get("dy")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let ox = number(&actor, "x");
                let oy = number(&actor, "y");
                let nx = ox + dx;
                let ny = oy + dy;
                if world.entities.values().any(|e| {
                    e.id != actor.id
                        && kinds::occupies(e)
                        && number(e, "x") == nx
                        && number(e, "y") == ny
                }) {
                    return Err(format!(
                        "cell ({nx}, {ny}) is already occupied by another unit"
                    ));
                }
                let team = text(&actor, "team").to_owned();
                let mut events = self.inner.apply(world, action.clone(), seed)?;
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    u.resources.insert("fuel".into(), fuel - cost);
                    let cur_b = u
                        .properties
                        .get("bearing")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| default_bearing(&team));
                    u.properties.insert(
                        "bearing".into(),
                        json!(bearing_from_hex_step(ox, oy, nx, ny, cur_b)),
                    );
                }
                events.push((
                    "hybrid.resource_consumed".into(),
                    Some(action.actor),
                    json!({ "team": team, "resource": "fuel", "amount": cost }),
                ));
                Ok(events)
            }
            ("AerialUnit", "move") => {
                let nx = action
                    .payload
                    .get("x")
                    .and_then(Value::as_i64)
                    .ok_or("missing move x")?;
                let ny = action
                    .payload
                    .get("y")
                    .and_then(Value::as_i64)
                    .ok_or("missing move y")?;
                let (ox, oy) = (number(&actor, "x"), number(&actor, "y"));
                let reach = number(&actor, "max_move_hexes").max(1);
                let dist = hex_distance(ox, oy, nx, ny);
                if dist < 1 || dist > reach {
                    return Err(format!("AerialUnit moves 1 to {reach} hexes per order"));
                }
                if let Some(env) = world.entities.values().find(|e| e.kind == "Environment")
                    && (nx < 0
                        || ny < 0
                        || nx >= number(env, "width")
                        || ny >= number(env, "height"))
                {
                    return Err("outside map".into());
                }
                let fuel = actor.resources.get("fuel").copied().unwrap_or(0);
                let cost = number(&actor, "fuel_per_move").max(0);
                if fuel < cost {
                    return Err("insufficient fuel for movement".into());
                }
                let team = text(&actor, "team").to_owned();
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    u.resources.insert("fuel".into(), fuel - cost);
                    u.properties.insert("x".into(), json!(nx));
                    u.properties.insert("y".into(), json!(ny));
                    u.properties.insert(
                        "bearing".into(),
                        json!(bearing_from_delta(nx - ox, ny - oy, default_bearing(&team))),
                    );
                }
                Ok(vec![
                    (
                        "entity.position".into(),
                        Some(action.actor.clone()),
                        json!({ "x": nx, "y": ny }),
                    ),
                    (
                        "hybrid.resource_consumed".into(),
                        Some(action.actor),
                        json!({ "team": team, "resource": "fuel", "amount": cost }),
                    ),
                ])
            }
            ("GroundUnit" | "ArmoredUnit", "shoot") => {
                let ammo = actor.resources.get("ammo").copied().unwrap_or(0);
                if ammo < 1 {
                    return Err("insufficient ammo for action".into());
                }
                let team = text(&actor, "team").to_owned();
                let target_id = action
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();

                // Compute bearing & rear/flank attack aspect BEFORE executing the shot.
                let (ax, ay) = (number(&actor, "x"), number(&actor, "y"));
                let (tx, ty, target_bearing, aspect) =
                    if let Some(target) = world.entities.get(&target_id) {
                        let tx = number(target, "x");
                        let ty = number(target, "y");
                        let t_team = text(target, "team");
                        let tb = target
                            .properties
                            .get("bearing")
                            .and_then(Value::as_i64)
                            .unwrap_or_else(|| default_bearing(t_team));
                        (tx, ty, tb, compute_attack_aspect(ax, ay, tx, ty, tb))
                    } else {
                        (ax, ay, 0, AttackAspect::Front)
                    };

                // Turn attacker to face target.
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    let cur_b = u
                        .properties
                        .get("bearing")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| default_bearing(&team));
                    u.properties.insert(
                        "bearing".into(),
                        json!(bearing_from_delta(tx - ax, ty - ay, cur_b)),
                    );
                }

                // If targeting a hostile SupplyDepot, resolve facility raid directly.
                if let Some(depot) = world.entities.get(&target_id).cloned()
                    && depot.kind == "SupplyDepot"
                {
                    if text(&depot, "team") == team
                        || depot.properties.get("destroyed").and_then(Value::as_bool) == Some(true)
                    {
                        return Err("cannot shoot friendly or destroyed depot".into());
                    }
                    let w_range = number(&actor, "weapon_range").max(1);
                    let dx = ax - tx;
                    let dy = ay - ty;
                    if dx * dx + dy * dy > w_range * w_range {
                        return Err("depot outside weapon range".into());
                    }
                    let dmg = number(&actor, "damage").max(1);
                    let new_shield = (number(&depot, "shield") - dmg).max(0);
                    if let Some(u) = world.entities.get_mut(&action.actor) {
                        u.resources.insert("ammo".into(), ammo - 1);
                    }
                    if let Some(d) = world.entities.get_mut(&target_id) {
                        d.properties.insert("shield".into(), json!(new_shield));
                        if new_shield == 0 {
                            d.properties.insert("destroyed".into(), json!(true));
                            d.properties
                                .insert("operational_status".into(), json!("NOP"));
                        }
                    }
                    let mut events = vec![
                        (
                            "interaction.shot".into(),
                            Some(action.actor.clone()),
                            json!({ "target": target_id, "hit": true, "damage": dmg, "shield": new_shield }),
                        ),
                        (
                            "hybrid.resource_consumed".into(),
                            Some(action.actor),
                            json!({ "team": team, "resource": "ammo", "amount": 1 }),
                        ),
                    ];
                    if new_shield == 0 {
                        events.push((
                            "entity.destroyed".into(),
                            Some(target_id),
                            json!({ "x": tx, "y": ty, "kind": "SupplyDepot" }),
                        ));
                    }
                    return Ok(events);
                }

                // Apply Rear (+2 dmg, +25% hit) and Flank (+1 dmg, +10% hit) tactical bonuses
                // directly inside `self.inner.apply` so hit rolls, damage, kill points, MOPS/NOP
                // state, and MECP events are computed in one unified resolution!
                let bonus_dmg = aspect.bonus_damage();
                let bonus_eff = aspect.bonus_effectiveness();
                let orig_eff = number(&actor, "effectiveness");
                let orig_dmg = number(&actor, "damage");
                // GroundSim 2.1 defensive properties (absent = 0 = no effect, no extra roll):
                // evasion lowers the hit chance, armor lowers damage after the aspect bonus (floor 1).
                let (armor, evasion) = world.entities.get(&target_id).map_or((0, 0), |t| {
                    (
                        number(t, "armor").clamp(0, 10),
                        number(t, "evasion").clamp(0, 90),
                    )
                });
                let adjusted = bonus_dmg > 0 || bonus_eff > 0 || armor > 0 || evasion > 0;
                if adjusted && let Some(u) = world.entities.get_mut(&action.actor) {
                    let dmg = orig_dmg + bonus_dmg;
                    u.properties.insert(
                        "effectiveness".into(),
                        json!(((orig_eff + bonus_eff).min(100) - evasion).max(0)),
                    );
                    u.properties.insert(
                        "damage".into(),
                        json!(if armor > 0 { (dmg - armor).max(1) } else { dmg }),
                    );
                }

                let inner_res = self.inner.apply(world, action.clone(), seed);
                if adjusted && let Some(u) = world.entities.get_mut(&action.actor) {
                    u.properties.insert("effectiveness".into(), json!(orig_eff));
                    u.properties.insert("damage".into(), json!(orig_dmg));
                }
                let mut events = inner_res?;
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    u.resources.insert("ammo".into(), ammo - 1);
                }

                let was_hit = events.iter().any(|(k, _, p)| {
                    k == "interaction.shot" && p.get("hit").and_then(Value::as_bool) == Some(true)
                });
                if armor > 0 || evasion > 0 {
                    events.push((
                        "hybrid.defence_applied".into(),
                        Some(action.actor.clone()),
                        json!({ "target": target_id, "armor": armor, "evasion": evasion, "hit": was_hit }),
                    ));
                }
                if bonus_dmg > 0 && was_hit {
                    events.push((
                        "hybrid.tactical_bonus".into(),
                        Some(action.actor.clone()),
                        json!({
                            "target": target_id,
                            "aspect": aspect.as_str(),
                            "target_bearing": target_bearing,
                            "bonus_damage": bonus_dmg,
                            "bonus_effectiveness": bonus_eff,
                        }),
                    ));
                }

                events.push((
                    "hybrid.resource_consumed".into(),
                    Some(action.actor),
                    json!({ "team": team, "resource": "ammo", "amount": 1 }),
                ));
                Ok(events)
            }
            ("GroundUnit" | "MedicalUnit" | "ArmoredUnit", "request_supply") => {
                let team = text(&actor, "team").to_owned();
                Ok(vec![(
                    "hybrid.supply_requested".into(),
                    Some(action.actor),
                    json!({ "team": team, "count": 1 }),
                )])
            }
            ("GroundUnit" | "ArmoredUnit" | "AerialUnit", "load_from_depot") => {
                let depot_id = action
                    .payload
                    .get("depot")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing depot id".to_string())?
                    .to_owned();
                let team = text(&actor, "team").to_owned();
                let depot = world
                    .entities
                    .get(&depot_id)
                    .ok_or_else(|| format!("unknown depot {depot_id}"))?;
                if depot.kind != "SupplyDepot"
                    || text(depot, "team") != team
                    || depot.properties.get("destroyed").and_then(Value::as_bool) == Some(true)
                {
                    return Err("friendly SupplyDepot is destroyed or unavailable".into());
                }
                if manhattan(
                    number(&actor, "x"),
                    number(&actor, "y"),
                    number(depot, "x"),
                    number(depot, "y"),
                ) > 2
                {
                    return Err(format!(
                        "{} must be at the SupplyDepot to replenish",
                        actor.kind
                    ));
                }
                let svc_avail = Self::authoritative_service_availability(world, &team);
                if svc_avail <= 0.01 {
                    return Err("depot logistics service unavailable".into());
                }
                let mut loaded_events = Vec::new();
                // 2.1 kinds load only what they declare a capacity for; GroundUnit keeps 6/16/6.
                let caps = ["ammo", "fuel", "food"]
                    .into_iter()
                    .zip([6i64, 16, 6])
                    .filter_map(|(res, legacy)| {
                        if kinds::uses_declared_capacity(&actor) {
                            kinds::capacity(&actor, res).map(|cap| (res, cap))
                        } else {
                            Some((res, legacy))
                        }
                    });
                for (res, target_cap) in caps {
                    let cur = actor.resources.get(res).copied().unwrap_or(0);
                    let need = (target_cap - cur).max(0);
                    if need > 0 {
                        let stock_key = Self::sd_stock_key(&team, res);
                        let granted =
                            self.round_ledger.reserve(&stock_key, need as f64).floor() as i64;
                        if granted > 0 {
                            if let Some(u) = world.entities.get_mut(&action.actor) {
                                *u.resources.entry(res.to_owned()).or_insert(0) += granted;
                            }
                            loaded_events.push((
                                "hybrid.depot_loaded".into(),
                                Some(action.actor.clone()),
                                json!({
                                    "team": team,
                                    "depot": depot_id,
                                    "resource": res,
                                    "amount": granted,
                                }),
                            ));
                        }
                    }
                }
                if loaded_events.is_empty() {
                    return Err("no shared stock available at SupplyDepot".into());
                }
                Ok(loaded_events)
            }
            ("GroundUnit", "request_medical") => {
                let team = text(&actor, "team").to_owned();
                Ok(vec![(
                    "hybrid.medical_requested".into(),
                    Some(action.actor),
                    json!({ "team": team, "count": 1 }),
                )])
            }
            ("LogisticsUnit" | "MedicalUnit", "move") => {
                let nx = action
                    .payload
                    .get("x")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "missing move x".to_string())?;
                let ny = action
                    .payload
                    .get("y")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| "missing move y".to_string())?;
                if hex_distance(number(&actor, "x"), number(&actor, "y"), nx, ny) != 1 {
                    return Err("support unit moves 1 adjacent hex per tick".into());
                }
                if let Some(env) = world.entities.values().find(|e| e.kind == "Environment")
                    && (nx < 0
                        || ny < 0
                        || nx >= number(env, "width")
                        || ny >= number(env, "height"))
                {
                    return Err("outside map".into());
                }
                if world.entities.values().any(|e| {
                    e.id != actor.id
                        && kinds::occupies(e)
                        && number(e, "x") == nx
                        && number(e, "y") == ny
                }) {
                    return Err(format!(
                        "cell ({nx}, {ny}) is already occupied by another unit"
                    ));
                }
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    let ox = number(u, "x");
                    let oy = number(u, "y");
                    let team = text(u, "team").to_owned();
                    let cur_b = u
                        .properties
                        .get("bearing")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| default_bearing(&team));
                    u.properties.insert("x".into(), json!(nx));
                    u.properties.insert("y".into(), json!(ny));
                    u.properties.insert(
                        "bearing".into(),
                        json!(bearing_from_hex_step(ox, oy, nx, ny, cur_b)),
                    );
                }
                Ok(vec![(
                    "entity.position".into(),
                    Some(action.actor),
                    json!({ "x": nx, "y": ny }),
                )])
            }
            ("LogisticsUnit", "load_from_depot") => {
                let depot_id = action
                    .payload
                    .get("depot")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing depot id".to_string())?
                    .to_owned();
                let team = text(&actor, "team").to_owned();
                let depot = world
                    .entities
                    .get(&depot_id)
                    .ok_or_else(|| format!("unknown depot {depot_id}"))?;
                if depot.kind != "SupplyDepot"
                    || text(depot, "team") != team
                    || depot.properties.get("destroyed").and_then(Value::as_bool) == Some(true)
                {
                    return Err("friendly SupplyDepot is destroyed or unavailable".into());
                }
                if manhattan(
                    number(&actor, "x"),
                    number(&actor, "y"),
                    number(depot, "x"),
                    number(depot, "y"),
                ) > 2
                {
                    return Err("LogisticsUnit must be at the SupplyDepot to reload".into());
                }
                let svc_avail = Self::authoritative_service_availability(world, &team);
                if svc_avail <= 0.01 {
                    return Err("depot logistics service unavailable".into());
                }
                // Full 10-unit convoy capacity: 30 ammo, 100 fuel, 40 food, 16 medical_supplies.
                let mut loaded_events = Vec::new();
                for (res, sd_res, target_cap) in [
                    ("ammo", "ammo", 30i64),
                    ("fuel", "fuel", 100i64),
                    ("food", "food", 40i64),
                    ("medical_supplies", "medical", 16i64),
                ] {
                    let cur = actor.resources.get(res).copied().unwrap_or(0);
                    let need = (target_cap - cur).max(0);
                    if need > 0 {
                        let req = ((need as f64) * svc_avail.max(0.25)).floor().max(1.0);
                        let stock_key = Self::sd_stock_key(&team, res);
                        let granted = self.round_ledger.reserve(&stock_key, req).floor() as i64;
                        if granted > 0 {
                            if let Some(u) = world.entities.get_mut(&action.actor) {
                                *u.resources.entry(res.to_owned()).or_insert(0) += granted;
                            }
                            loaded_events.push((
                                "hybrid.depot_loaded".into(),
                                Some(action.actor.clone()),
                                json!({
                                    "team": team,
                                    "depot": depot_id,
                                    "resource": sd_res,
                                    "amount": granted,
                                }),
                            ));
                        }
                    }
                }
                if loaded_events.is_empty() {
                    return Err("no shared stock available at SupplyDepot".into());
                }
                Ok(loaded_events)
            }
            ("MedicalUnit", "load_from_depot") => {
                let depot_id = action
                    .payload
                    .get("depot")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing depot id".to_string())?
                    .to_owned();
                let team = text(&actor, "team").to_owned();
                let depot = world
                    .entities
                    .get(&depot_id)
                    .ok_or_else(|| format!("unknown depot {depot_id}"))?;
                if depot.kind != "SupplyDepot"
                    || text(depot, "team") != team
                    || depot.properties.get("destroyed").and_then(Value::as_bool) == Some(true)
                {
                    return Err("friendly SupplyDepot is destroyed or unavailable".into());
                }
                if manhattan(
                    number(&actor, "x"),
                    number(&actor, "y"),
                    number(depot, "x"),
                    number(depot, "y"),
                ) > 2
                {
                    return Err("MedicalUnit must be at the SupplyDepot to reload".into());
                }
                let svc_avail = Self::authoritative_service_availability(world, &team);
                if svc_avail <= 0.01 {
                    return Err("depot medical service unavailable".into());
                }
                let cur = actor
                    .resources
                    .get("medical_supplies")
                    .copied()
                    .unwrap_or(0);
                let need = (10 - cur).max(0);
                let stock_key = Self::sd_stock_key(&team, "medical_supplies");
                let granted = self.round_ledger.reserve(&stock_key, need as f64).floor() as i64;
                if granted <= 0 {
                    return Err("insufficient medical_supplies at SupplyDepot".into());
                }
                if let Some(u) = world.entities.get_mut(&action.actor) {
                    *u.resources.entry("medical_supplies".into()).or_insert(0) += granted;
                }
                Ok(vec![(
                    "hybrid.depot_loaded".into(),
                    Some(action.actor),
                    json!({
                        "team": team,
                        "depot": depot_id,
                        "resource": "medical",
                        "amount": granted,
                    }),
                )])
            }
            ("LogisticsUnit", "transfer_supply") => {
                let target_id = action
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing transfer target".to_string())?
                    .to_owned();
                let resource = action
                    .payload
                    .get("resource")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing resource kind".to_string())?
                    .to_owned();
                let team = text(&actor, "team").to_owned();
                let service_range = number(&actor, "service_range").max(1);
                {
                    let target = world
                        .entities
                        .get(&target_id)
                        .ok_or_else(|| format!("unknown target {target_id}"))?;
                    if !is_unit_alive(target) || text(target, "team") != team {
                        return Err("transfer_supply target must be a live friendly unit".into());
                    }
                    if manhattan(
                        number(&actor, "x"),
                        number(&actor, "y"),
                        number(target, "x"),
                        number(target, "y"),
                    ) > service_range
                    {
                        return Err("transfer_supply target outside service_range".into());
                    }
                }

                if resource == "pack" {
                    // Combined convoy resupply pack: top up ammo (to 3), fuel (to 10), food (to 4)
                    // in a single stop, strictly conserving every unit from truck cargo to recipient.
                    let (cur_a, cur_f, cur_fd) = {
                        let r = world
                            .entities
                            .get(&target_id)
                            .ok_or_else(|| format!("unknown target {target_id}"))?;
                        (
                            r.resources.get("ammo").copied().unwrap_or(0),
                            r.resources.get("fuel").copied().unwrap_or(0),
                            r.resources.get("food").copied().unwrap_or(0),
                        )
                    };
                    let mut events = Vec::new();
                    let declared = world
                        .entities
                        .get(&target_id)
                        .filter(|t| kinds::uses_declared_capacity(t))
                        .cloned();
                    for (res, cur_val, cap_val) in [
                        ("ammo", cur_a, 3i64),
                        ("fuel", cur_f, 10i64),
                        ("food", cur_fd, 4i64),
                    ] {
                        // 2.1 kinds are topped up to their declared capacity and take nothing else.
                        let cap_val = declared
                            .as_ref()
                            .map_or(cap_val, |t| kinds::capacity(t, res).unwrap_or(0));
                        let need = (cap_val - cur_val).max(0);
                        let carried = world
                            .entities
                            .get(&action.actor)
                            .and_then(|t| t.resources.get(res).copied())
                            .unwrap_or(0);
                        let granted = need.min(carried);
                        if granted > 0 {
                            if let Some(truck) = world.entities.get_mut(&action.actor) {
                                truck.resources.insert(res.to_owned(), carried - granted);
                            }
                            if let Some(recipient) = world.entities.get_mut(&target_id) {
                                *recipient.resources.entry(res.to_owned()).or_insert(0) += granted;
                            }
                            let completed_services = if events.is_empty() { 1 } else { 0 };
                            events.push((
                                "hybrid.resource_transferred".into(),
                                Some(action.actor.clone()),
                                json!({
                                    "team": team,
                                    "target": target_id,
                                    "resource": res,
                                    "amount": granted,
                                    "completed_services": completed_services,
                                }),
                            ));
                        }
                    }
                    if events.is_empty() {
                        return Err(
                            "LogisticsUnit has no needed cargo for target — return to SupplyDepot"
                                .into(),
                        );
                    }
                    return Ok(events);
                }

                let requested = action
                    .payload
                    .get("amount")
                    .and_then(Value::as_i64)
                    .unwrap_or(1)
                    .max(1);
                let carried = actor.resources.get(&resource).copied().unwrap_or(0);
                let mut granted = requested.min(carried);
                // 2.1 kinds only receive resources they declare a capacity for, up to that capacity.
                // Legacy kinds keep the pre-2.1 behaviour (no compatibility check, no cap).
                if let Some(t) = world
                    .entities
                    .get(&target_id)
                    .filter(|t| kinds::uses_declared_capacity(t))
                {
                    let Some(cap) = kinds::capacity(t, &resource) else {
                        return Err(format!("{} cannot receive {resource}", t.kind));
                    };
                    let room = (cap - t.resources.get(&resource).copied().unwrap_or(0)).max(0);
                    if room == 0 {
                        return Err(format!("target is already at {resource} capacity"));
                    }
                    granted = granted.min(room);
                }
                if granted <= 0 {
                    return Err(format!(
                        "LogisticsUnit has no carried {resource} — return to SupplyDepot"
                    ));
                }

                // Exact ABM-to-ABM physical conservation: -granted from truck, +granted to target.
                if let Some(truck) = world.entities.get_mut(&action.actor) {
                    truck.resources.insert(resource.clone(), carried - granted);
                }
                let recipient = world
                    .entities
                    .get_mut(&target_id)
                    .ok_or_else(|| format!("unknown target {target_id}"))?;
                *recipient.resources.entry(resource.clone()).or_insert(0) += granted;

                Ok(vec![(
                    "hybrid.resource_transferred".into(),
                    Some(action.actor),
                    json!({
                        "team": team,
                        "target": target_id,
                        "resource": resource,
                        "amount": granted,
                        "completed_services": 1,
                    }),
                )])
            }
            ("MedicalUnit", "restore_health") => {
                let target_id = action
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "missing medical target".to_string())?
                    .to_owned();
                let team = text(&actor, "team").to_owned();
                let service_range = number(&actor, "service_range").max(1);
                let carried_med = actor
                    .resources
                    .get("medical_supplies")
                    .copied()
                    .unwrap_or(0);
                let restore = number(&actor, "restore_amount").max(1);
                let (cur_shield, max_shield) = {
                    let r = world
                        .entities
                        .get(&target_id)
                        .ok_or_else(|| format!("unknown target {target_id}"))?;
                    if !is_unit_alive(r) || text(r, "team") != team {
                        return Err("restore_health target must be a live friendly unit".into());
                    }
                    if !matches!(
                        r.kind.as_str(),
                        "GroundUnit" | "LogisticsUnit" | "MedicalUnit"
                    ) {
                        return Err("restore_health target must be a unit".into());
                    }
                    if manhattan(
                        number(&actor, "x"),
                        number(&actor, "y"),
                        number(r, "x"),
                        number(r, "y"),
                    ) > service_range
                    {
                        return Err("restore_health target outside service_range".into());
                    }
                    let max_sh = if r.kind == "GroundUnit" {
                        MAX_UNIT_SHIELD
                    } else {
                        5
                    };
                    (number(r, "shield"), max_sh)
                };
                let missing = (max_shield - cur_shield).max(0);
                let used = restore.min(carried_med).min(missing);
                if used <= 0 {
                    return Err("MedicalUnit medkit empty or target already at full health".into());
                }

                if let Some(medic) = world.entities.get_mut(&action.actor) {
                    medic
                        .resources
                        .insert("medical_supplies".into(), carried_med - used);
                }
                let mut events = Vec::new();
                let new_shield = {
                    let recipient = world
                        .entities
                        .get_mut(&target_id)
                        .ok_or_else(|| format!("unknown target {target_id}"))?;
                    let ns = (cur_shield + used).min(max_shield);
                    recipient.properties.insert("shield".into(), json!(ns));
                    if ns >= 2
                        && recipient
                            .properties
                            .get("operational_status")
                            .and_then(Value::as_str)
                            != Some("OPR")
                    {
                        recipient
                            .properties
                            .insert("operational_status".into(), json!("OPR"));
                        events.push((
                            "entity.state".into(),
                            Some(target_id.clone()),
                            json!({ "operational_status": "OPR", "shield": ns }),
                        ));
                    }
                    ns
                };

                events.push((
                    "hybrid.medical_completed".into(),
                    Some(action.actor),
                    json!({
                        "team": team,
                        "target": target_id,
                        "medical_used": used,
                        "restored_to": new_shield,
                        "completed_services": 1,
                    }),
                ));
                Ok(events)
            }
            // The information-only piece has no other action; never fall through to the shared
            // interaction pipeline.
            ("AerialUnit", other) => Err(format!("AerialUnit cannot {other}")),
            _ => self.inner.apply(world, action, seed),
        }
    }

    fn evaluate_goals(&mut self, world: &mut World) -> Vec<(String, Option<String>, Value)> {
        self.inner.evaluate_goals(world)
    }
}

/// Domain bridge connecting GroundSim ABM state/events to the generic `HybridCoordinator`.
#[derive(Default)]
pub struct GroundHybridBridge;

impl HybridDomainBridge for GroundHybridBridge {
    fn expose_sd_state(
        &mut self,
        world: &mut World,
        sd_state: &BTreeMap<String, f64>,
        delayed_sd_state: &BTreeMap<String, f64>,
    ) {
        // Authoritative SD stock levels are exposed on Environment (for rules ledger).
        // Support units observe `delayed_sd_state` so information latency (Experiment F)
        // genuinely affects ABM logistics and medical decisions.
        for entity in world.entities.values_mut() {
            if entity.kind == "Environment" {
                for (k, &v) in sd_state {
                    entity.beliefs.insert(k.clone(), json!(v));
                    if !delayed_sd_state.contains_key(k) {
                        entity.beliefs.remove(&format!("delayed_{k}"));
                    }
                }
                for (k, &v) in delayed_sd_state {
                    entity.beliefs.insert(format!("delayed_{k}"), json!(v));
                }
            } else if matches!(entity.kind.as_str(), "LogisticsUnit" | "MedicalUnit") {
                for key in sd_state
                    .keys()
                    .filter(|key| !delayed_sd_state.contains_key(*key))
                {
                    entity.beliefs.remove(key);
                }
                for (k, &v) in delayed_sd_state {
                    entity.beliefs.insert(k.clone(), json!(v));
                }
            }
        }
    }

    fn collect_abm_signals(&mut self, world: &World, events: &[Event]) -> Vec<AbmSignal> {
        let mut signals = Vec::new();
        for ev in events {
            let team = ev
                .payload
                .get("team")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if team.is_empty() {
                continue;
            }
            match ev.event_type.as_str() {
                "hybrid.depot_loaded" => {
                    let res = ev
                        .payload
                        .get("resource")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let amt = ev
                        .payload
                        .get("amount")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    if matches!(res, "ammo" | "fuel" | "food" | "medical") && amt > 0.0 {
                        signals.push(AbmSignal {
                            key: format!("{team}.{res}_withdrawal"),
                            value: amt,
                            entity_id: ev.entity_id.clone(),
                        });
                    }
                }
                "hybrid.resource_transferred" => {
                    let completed = ev
                        .payload
                        .get("completed_services")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0);
                    if completed > 0.0 {
                        signals.push(AbmSignal {
                            key: format!("{team}.completed_supply_service"),
                            value: completed,
                            entity_id: ev.entity_id.clone(),
                        });
                    }
                }
                "hybrid.medical_completed" => {
                    signals.push(AbmSignal {
                        key: format!("{team}.completed_medical_service"),
                        value: 1.0,
                        entity_id: ev.entity_id.clone(),
                    });
                }
                "hybrid.supply_requested" => {
                    let cnt = ev
                        .payload
                        .get("count")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0);
                    signals.push(AbmSignal {
                        key: format!("{team}.new_supply_request"),
                        value: cnt,
                        entity_id: ev.entity_id.clone(),
                    });
                }
                "hybrid.medical_requested" => {
                    let cnt = ev
                        .payload
                        .get("count")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0);
                    signals.push(AbmSignal {
                        key: format!("{team}.new_medical_request"),
                        value: cnt,
                        entity_id: ev.entity_id.clone(),
                    });
                }
                _ => {}
            }
        }

        // Aggregate participant wellbeing derived directly from ABM GroundUnit + SupportUnit shield state.
        for team in ["red", "blue"] {
            let mut sum_ratio = 0.0;
            let mut count = 0usize;
            for e in world.entities.values() {
                if kinds::is_unit_kind(&e.kind) && text(e, "team") == team {
                    let max_sh = kinds::max_shield(e) as f64;
                    let ratio = if is_unit_alive(e) {
                        (number(e, "shield") as f64 / max_sh).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    sum_ratio += ratio;
                    count += 1;
                }
            }
            let wellbeing = if count > 0 {
                sum_ratio / count as f64
            } else {
                0.0
            };
            signals.push(AbmSignal {
                key: format!("{team}.avg_wellbeing"),
                value: wellbeing,
                entity_id: None,
            });
        }

        signals
    }

    fn collect_abm_metrics(&self, world: &World) -> BTreeMap<String, f64> {
        let mut metrics = BTreeMap::new();
        for team in ["red", "blue"] {
            let mut ammo = 0i64;
            let mut fuel = 0i64;
            let mut food = 0i64;
            let mut alive = 0usize;
            let mut total = 0usize;
            let mut shield_sum = 0.0;
            for e in world.entities.values() {
                if e.kind == "GroundUnit" && text(e, "team") == team {
                    total += 1;
                    if is_unit_alive(e) {
                        alive += 1;
                        ammo += e.resources.get("ammo").copied().unwrap_or(0);
                        fuel += e.resources.get("fuel").copied().unwrap_or(0);
                        food += e.resources.get("food").copied().unwrap_or(0);
                        shield_sum +=
                            (number(e, "shield") as f64 / MAX_UNIT_SHIELD as f64).clamp(0.0, 1.0);
                    }
                }
            }
            let score = world
                .entities
                .values()
                .find(|e| e.kind == "Group" && text(e, "team") == team)
                .map_or(0, |g| number(g, "score"));

            metrics.insert(format!("{team}_abm_ammo"), ammo as f64);
            metrics.insert(format!("{team}_abm_fuel"), fuel as f64);
            metrics.insert(format!("{team}_abm_food"), food as f64);
            metrics.insert(format!("{team}_alive_units"), alive as f64);
            metrics.insert(
                format!("{team}_wellbeing"),
                if total > 0 {
                    shield_sum / total as f64
                } else {
                    0.0
                },
            );
            metrics.insert(format!("{team}_score"), score as f64);
            // GroundSim 2.1 kinds: reported only when fielded, so A-F time series keep their columns.
            for (kind, label) in [("ArmoredUnit", "armored"), ("AerialUnit", "aerial")] {
                let pieces: Vec<&Entity> = world
                    .entities
                    .values()
                    .filter(|e| e.kind == kind && text(e, "team") == team)
                    .collect();
                if pieces.is_empty() {
                    continue;
                }
                let live: Vec<&&Entity> = pieces.iter().filter(|e| is_unit_alive(e)).collect();
                metrics.insert(format!("{team}_alive_{label}"), live.len() as f64);
                for res in ["ammo", "fuel"] {
                    let held: i64 = live
                        .iter()
                        .map(|e| e.resources.get(res).copied().unwrap_or(0))
                        .sum();
                    metrics.insert(format!("{team}_abm_{label}_{res}"), held as f64);
                }
            }
        }
        metrics
    }
}

/// Type alias for the fully wired GroundSim 2.0 hybrid coordinator.
pub type GroundHybridCoordinator<B, P> = HybridCoordinator<
    SimlinAdapter,
    Krabmaga,
    HybridGroundBehaviour<B>,
    HybridGroundRules,
    P,
    GroundHybridBridge,
>;

/// Construct a ready-to-run GroundSim 2.0 `HybridCoordinator` with explicit per-side `SupportPolicy`.
pub fn build_groundsim_hybrid_with_support<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    base_behaviour: B,
    red_support: SupportPolicy,
    blue_support: SupportPolicy,
    publisher: P,
) -> Result<GroundHybridCoordinator<B, P>, String> {
    let model = load_groundsim_hybrid_metamodel()?;
    let mut scenario = load_groundsim_hybrid_scenario()?;
    scenario.id = config.id.clone();
    scenario.seed = config.seed;
    scenario.tick_ms = config.tick_ms;
    scenario.duration_ticks = config.duration_ticks;
    let _ = apply_seeded_strategies(&mut scenario);

    let engine = Krabmaga::new(model.autonomous(&scenario));
    let sd = SimlinAdapter::from_xmile(load_groundsim_xmile())?;
    let bindings = load_groundsim_bindings()?;

    HybridCoordinator::new(
        &model,
        scenario,
        engine,
        HybridGroundBehaviour::new(base_behaviour).with_support_policies(red_support, blue_support),
        HybridGroundRules::new(),
        publisher,
        sd,
        bindings,
        config,
        GroundHybridBridge,
        groundsim_non_negative_stocks(),
    )
}

/// Construct a ready-to-run GroundSim 2.0 `HybridCoordinator` from an external `ExperimentConfig`
/// using the dedicated **Log V4** and **Med V4** support policies on both sides.
pub fn build_groundsim_hybrid<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    base_behaviour: B,
    publisher: P,
) -> Result<GroundHybridCoordinator<B, P>, String> {
    build_groundsim_loaded(
        config,
        digitalrust_simulation_hybrid::templates::LoadedModels {
            metamodel: load_ground_metamodel()?,
            scenario: load_groundsim_hybrid_scenario()?,
            sd: SimlinAdapter::from_xmile(load_groundsim_xmile())?,
            bindings: load_groundsim_bindings()?,
        },
        HybridGroundBehaviour::new(base_behaviour),
        ObservationPolicy::default(),
        publisher,
    )
}

pub fn build_groundsim_loaded<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    models: digitalrust_simulation_hybrid::templates::LoadedModels,
    behaviour: HybridGroundBehaviour<B>,
    observation: ObservationPolicy,
    publisher: P,
) -> Result<GroundHybridCoordinator<B, P>, String> {
    let digitalrust_simulation_hybrid::templates::LoadedModels {
        mut metamodel,
        mut scenario,
        sd,
        bindings,
    } = models;
    widen_hybrid_metamodel(&mut metamodel);
    crate::experiment::fit_board_bounds(&mut metamodel, &scenario);
    scenario.id.clone_from(&config.id);
    scenario.seed = config.seed;
    scenario.tick_ms = config.tick_ms;
    scenario.duration_ticks = config.duration_ticks;
    let _ = apply_seeded_strategies(&mut scenario);

    let engine = Krabmaga::new(metamodel.autonomous(&scenario));
    HybridCoordinator::new(
        &metamodel,
        scenario,
        engine,
        behaviour.with_observation(observation),
        HybridGroundRules::new().with_observation(observation),
        publisher,
        sd,
        bindings,
        config,
        GroundHybridBridge,
        groundsim_non_negative_stocks(),
    )
}

/// Run a complete GroundSim 2.0 experiment in accelerated mode and return `(Summary, Report, CSV)`.
pub fn run_groundsim_experiment<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    base_behaviour: B,
    publisher: P,
) -> Result<(ExperimentSummary, ExperimentReport, String), String> {
    let mut coord = build_groundsim_hybrid(config, base_behaviour, publisher)?;
    let summary = coord.run_accelerated()?;
    let report = coord.report();
    let csv = coord.recorder.to_csv();
    Ok((summary, report, csv))
}
