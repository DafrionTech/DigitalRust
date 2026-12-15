//! GroundSim 2.1 lifecycle predicates: the one place that says what each game-piece kind is.
//!
//! Every predicate returns the pre-2.1 answer for `GroundUnit`, `LogisticsUnit` and `MedicalUnit`;
//! the 2.1 kinds (`ArmoredUnit`, `AerialUnit`) only exist in opt-in scenarios. The semantics table
//! is in `docs/simulation/groundsim-2.1/game-rules.md`.

use digitalrust_simulation::Entity;
use serde_json::Value;

/// Kinds that are game pieces (can be alive, commanded and targeted).
pub const UNIT_KINDS: [&str; 5] = [
    "GroundUnit",
    "LogisticsUnit",
    "MedicalUnit",
    "ArmoredUnit",
    "AerialUnit",
];

pub fn is_unit_kind(kind: &str) -> bool {
    UNIT_KINDS.contains(&kind)
}

fn int(e: &Entity, key: &str) -> Option<i64> {
    e.properties.get(key).and_then(Value::as_i64)
}

/// Alive: may act, be commanded and be targeted.
pub fn alive(e: &Entity) -> bool {
    is_unit_kind(&e.kind)
        && !matches!(
            e.properties
                .get("operational_status")
                .and_then(Value::as_str),
            Some("NOP" | "TNOPS")
        )
        && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
}

/// Occupies its board cell (blocks and is blocked). An `AerialUnit` flies over the board.
pub fn occupies(e: &Entity) -> bool {
    alive(e) && e.kind != "AerialUnit"
}

/// Counts for objective-zone control and for keeping a match running. An information-only
/// `AerialUnit` does neither, so it can never hold a match open on its own.
pub fn scores(e: &Entity) -> bool {
    alive(e) && e.kind != "AerialUnit"
}

/// Has an attack capability by kind (threat counts, goal failure, endgame).
pub fn combatant(e: &Entity) -> bool {
    matches!(e.kind.as_str(), "GroundUnit" | "ArmoredUnit")
}

/// Shield ceiling used by wellbeing aggregation and medical restoration.
pub fn max_shield(e: &Entity) -> i64 {
    int(e, "max_shield").unwrap_or(if e.kind == "GroundUnit" { 8 } else { 5 })
}

/// Carrying capacity of a 2.1 kind for `resource`, declared as a `{resource}_capacity`
/// descriptor in the scenario. `None` means the piece cannot receive that resource.
/// Legacy kinds keep their pre-2.1 per-path caps in `HybridGroundRules` and are not listed here.
pub fn capacity(e: &Entity, resource: &str) -> Option<i64> {
    int(e, &format!("{resource}_capacity")).filter(|c| *c > 0)
}

/// Whether a 2.1 kind takes its resource caps from `capacity` instead of the legacy tables.
pub fn uses_declared_capacity(e: &Entity) -> bool {
    matches!(e.kind.as_str(), "ArmoredUnit" | "AerialUnit")
}
