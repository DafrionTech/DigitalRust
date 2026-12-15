//! Deterministic local test double for an LLM player.
//!
//! It plays through exactly the interface a language-model player uses: it reads the JSON of the
//! MCP `get_faction_view` tool and answers with `command_faction` orders. It calls no model and
//! no network. Results obtained with it say nothing about any real language model; they validate
//! the LLM player interface and serve as the centralized-commander arm of experiment L.

use crate::hex_distance;
use serde_json::{Value, json};

fn int(v: &Value, key: &str) -> i64 {
    v[key].as_i64().unwrap_or(0)
}

fn pos(v: &Value) -> (i64, i64) {
    (int(v, "x"), int(v, "y"))
}

fn euclid_sq(a: (i64, i64), b: (i64, i64)) -> i64 {
    (a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)
}

/// The passable neighbouring hex that gets `unit` closest to `goal`, as a move order.
fn step(unit: &Value, goal: (i64, i64)) -> Option<Value> {
    let here = hex_distance(int(unit, "x"), int(unit, "y"), goal.0, goal.1);
    unit["hex_moves"]
        .as_array()?
        .iter()
        .filter(|m| m["passable"].as_bool() == Some(true))
        .map(|m| (hex_distance(int(m, "x"), int(m, "y"), goal.0, goal.1), m))
        .filter(|(d, _)| *d < here)
        .min_by_key(|(d, m)| (*d, m["direction"].as_str().unwrap_or("").to_owned()))
        .map(|(_, m)| json!({ "unit_id": unit["id"], "action": "move", "direction": m["direction"] }))
}

/// One order per friendly piece that should act this tick (pieces left out hold position).
pub fn commander_orders(view: &Value) -> Vec<Value> {
    let empty = Vec::new();
    let tick = view["tick"].as_u64().unwrap_or(0);
    let units: Vec<&Value> = view["friendly_units"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|u| u["alive"].as_bool() == Some(true))
        .collect();
    // Only current sightings of pieces are targets; remembered ones are places to go and look.
    let sightings: Vec<&Value> = view["spotted_enemies"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|s| s["kind"] != "SupplyDepot")
        .collect();
    let zones: Vec<(i64, i64)> = view["objective_zones"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .map(pos)
        .collect();
    let depot = (!view["friendly_depot"].is_null() && view["friendly_depot"]["destroyed"] != true)
        .then(|| pos(&view["friendly_depot"]));
    let res = |u: &Value, r: &str| u["resources"][r].as_i64().unwrap_or(0);
    let needy = |u: &Value| {
        matches!(u["kind"].as_str(), Some("GroundUnit" | "ArmoredUnit"))
            && (res(u, "ammo") == 0
                || res(u, "fuel") <= 2
                || (u["kind"] == "GroundUnit" && res(u, "food") == 0))
    };

    let mut orders = Vec::new();
    for (index, unit) in units.iter().enumerate() {
        let here = pos(unit);
        let id = &unit["id"];
        let near_depot = depot.is_some_and(|d| hex_distance(here.0, here.1, d.0, d.1) <= 2);
        let order = match unit["kind"].as_str().unwrap_or("") {
            "GroundUnit" | "ArmoredUnit" => {
                let range = int(unit, "weapon_range");
                // Focus fire: every shooter prefers the weakest target it can reach.
                let target = sightings
                    .iter()
                    .filter(|s| s["current"] != false && euclid_sq(here, pos(s)) <= range * range)
                    .min_by_key(|s| (int(s, "shield"), s["id"].as_str().unwrap_or("").to_owned()));
                let interval = unit["piece"]["move_interval_ticks"]
                    .as_u64()
                    .unwrap_or(1)
                    .max(1);
                if let (Some(t), true) = (target, res(unit, "ammo") > 0) {
                    Some(json!({ "unit_id": id, "action": "shoot", "target": t["id"] }))
                } else if res(unit, "ammo") == 0 && near_depot {
                    Some(json!({ "unit_id": id, "action": "load_from_depot" }))
                } else if !(tick + 1).is_multiple_of(interval) || res(unit, "fuel") == 0 {
                    // Orders are applied on the tick after the one shown in the view.
                    None
                } else if res(unit, "ammo") == 0 {
                    // Out of ammo: fall back to the nearest truck, or the depot, instead of advancing.
                    let supply = units
                        .iter()
                        .filter(|u| u["kind"] == "LogisticsUnit" && res(u, "ammo") > 0)
                        .map(|u| pos(u))
                        .min_by_key(|p| (hex_distance(here.0, here.1, p.0, p.1), *p))
                        .or(depot);
                    supply
                        .filter(|g| hex_distance(here.0, here.1, g.0, g.1) > 1)
                        .and_then(|g| step(unit, g))
                } else {
                    let goal = sightings
                        .iter()
                        .map(|s| pos(s))
                        .min_by_key(|p| (hex_distance(here.0, here.1, p.0, p.1), *p))
                        .or_else(|| (!zones.is_empty()).then(|| zones[index % zones.len()]));
                    goal.filter(|g| hex_distance(here.0, here.1, g.0, g.1) > 1)
                        .and_then(|g| step(unit, g))
                }
            }
            "AerialUnit" => {
                let fuel = res(unit, "fuel");
                if fuel < int(&unit["piece"], "fuel_capacity") && near_depot {
                    Some(json!({ "unit_id": id, "action": "load_from_depot" }))
                } else if fuel == 0 || zones.is_empty() {
                    None
                } else {
                    // Patrol the zones; fly home on the last few orders of fuel.
                    let goal = match depot {
                        Some(d) if fuel <= 3 => d,
                        _ => zones[(tick as usize / 6 + index) % zones.len()],
                    };
                    // |dx| + |dy| <= 5 never exceeds 5 hexes on the offset grid.
                    let (dx, dy) = (
                        (goal.0 - here.0).clamp(-3, 3),
                        (goal.1 - here.1).clamp(-2, 2),
                    );
                    ((dx, dy) != (0, 0))
                        .then(|| json!({ "unit_id": id, "action": "move", "x": here.0 + dx, "y": here.1 + dy }))
                }
            }
            "LogisticsUnit" => {
                let cargo = res(unit, "ammo") + res(unit, "fuel") + res(unit, "food");
                let customer = units.iter().filter(|u| needy(u)).min_by_key(|u| {
                    (
                        hex_distance(here.0, here.1, int(u, "x"), int(u, "y")),
                        u["id"].as_str().unwrap_or("").to_owned(),
                    )
                });
                match (cargo, customer, depot) {
                    (0, _, Some(_)) if near_depot => {
                        Some(json!({ "unit_id": id, "action": "load_from_depot" }))
                    }
                    (0, _, Some(d)) => step(unit, d),
                    (_, Some(c), _)
                        if hex_distance(here.0, here.1, int(c, "x"), int(c, "y"))
                            <= int(unit, "service_range") =>
                    {
                        Some(
                            json!({ "unit_id": id, "action": "transfer_supply", "target": c["id"], "resource": "pack" }),
                        )
                    }
                    (_, Some(c), _) => step(unit, pos(c)),
                    // Nobody needs anything yet: stay within reach of the nearest shooter.
                    _ => units
                        .iter()
                        .filter(|u| {
                            matches!(u["kind"].as_str(), Some("GroundUnit" | "ArmoredUnit"))
                        })
                        .map(|u| pos(u))
                        .min_by_key(|p| (hex_distance(here.0, here.1, p.0, p.1), *p))
                        .filter(|p| {
                            hex_distance(here.0, here.1, p.0, p.1) > int(unit, "service_range")
                        })
                        .and_then(|p| step(unit, p)),
                }
            }
            "MedicalUnit" => {
                let patient = units
                    .iter()
                    .filter(|u| u["kind"] == "GroundUnit" && int(u, "shield") < 8)
                    .min_by_key(|u| (int(u, "shield"), u["id"].as_str().unwrap_or("").to_owned()));
                match patient {
                    Some(p) if res(unit, "medical_supplies") == 0 => {
                        let _ = p;
                        if near_depot {
                            Some(json!({ "unit_id": id, "action": "load_from_depot" }))
                        } else {
                            depot.and_then(|d| step(unit, d))
                        }
                    }
                    Some(p)
                        if hex_distance(here.0, here.1, int(p, "x"), int(p, "y"))
                            <= int(unit, "service_range") =>
                    {
                        Some(
                            json!({ "unit_id": id, "action": "restore_health", "target": p["id"] }),
                        )
                    }
                    Some(p) => step(unit, pos(p)),
                    None => None,
                }
            }
            _ => None,
        };
        orders.extend(order);
    }
    orders
}
