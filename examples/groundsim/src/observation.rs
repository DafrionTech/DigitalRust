//! GroundSim 2.1 common observation contract: one function, `picture`, answers "which hostile
//! pieces does this player know about" for native agents and for MCP players alike.
//!
//! `Legacy` is not a research mode: it means "run the pre-2.1 code untouched" (own radar plus
//! one-hop relay for native ground units, whole-side radar for MCP faction views). Comparable
//! experiments must put both sides in a non-legacy mode. Detection uses the same Euclidean
//! offset-coordinate test as the shoot rule (`crate::within`), so a piece can shoot what it sees.

use crate::{kinds, number, text, within};
use digitalrust_simulation::{Entity, Observation};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Environment belief holding the per-team snapshots that `Delayed` reads.
pub const HISTORY_BELIEF: &str = "sighting_history";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObservationMode {
    /// Pre-2.1 behaviour, untouched.
    #[default]
    Legacy,
    /// The piece's own radar, plus friendly pieces declared `shares_sightings`.
    Local,
    /// Union of every alive friendly piece's radar.
    Shared,
    /// Every alive hostile piece and intact hostile depot (experimental control).
    Perfect,
    /// Own radar now, plus the side's shared picture as it was `n` ticks ago.
    Delayed(u64),
}

impl ObservationMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "legacy" => Ok(Self::Legacy),
            "local" => Ok(Self::Local),
            "shared" => Ok(Self::Shared),
            "perfect" => Ok(Self::Perfect),
            other => other
                .strip_prefix("delayed:")
                .and_then(|n| n.parse().ok())
                .map(Self::Delayed)
                .ok_or_else(|| {
                    format!("unknown observation mode '{raw}' (expected legacy, local, shared, perfect or delayed:N)")
                }),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Legacy => "legacy".into(),
            Self::Local => "local".into(),
            Self::Shared => "shared".into(),
            Self::Perfect => "perfect".into(),
            Self::Delayed(n) => format!("delayed:{n}"),
        }
    }
}

/// Observation mode per side. Text form: `shared`, or `red=shared,blue=local`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ObservationPolicy {
    pub red: ObservationMode,
    pub blue: ObservationMode,
}

impl ObservationPolicy {
    pub fn parse(raw: &str) -> Result<Self, String> {
        if !raw.contains('=') {
            let mode = ObservationMode::parse(raw)?;
            return Ok(Self {
                red: mode,
                blue: mode,
            });
        }
        let mut policy = Self::default();
        for part in raw.split(',') {
            let (side, mode) = part
                .split_once('=')
                .ok_or_else(|| format!("bad observation policy '{raw}'"))?;
            match side.trim() {
                "red" => policy.red = ObservationMode::parse(mode)?,
                "blue" => policy.blue = ObservationMode::parse(mode)?,
                other => return Err(format!("unknown side '{other}' in observation policy")),
            }
        }
        Ok(policy)
    }
    pub fn for_team(&self, team: &str) -> ObservationMode {
        if team == "blue" { self.blue } else { self.red }
    }
    pub fn is_legacy(&self) -> bool {
        *self == Self::default()
    }
    fn max_delay(&self) -> Option<u64> {
        [self.red, self.blue]
            .into_iter()
            .filter_map(|m| {
                if let ObservationMode::Delayed(n) = m {
                    Some(n)
                } else {
                    None
                }
            })
            .max()
    }
    /// Same policy with the sides exchanged (mirrored benchmark games).
    pub fn swapped(&self) -> Self {
        Self {
            red: self.blue,
            blue: self.red,
        }
    }
}
impl TryFrom<String> for ObservationPolicy {
    type Error = String;
    fn try_from(raw: String) -> Result<Self, String> {
        Self::parse(&raw)
    }
}
impl From<ObservationPolicy> for String {
    fn from(p: ObservationPolicy) -> String {
        if p.red == p.blue {
            p.red.label()
        } else {
            format!("red={},blue={}", p.red.label(), p.blue.label())
        }
    }
}

/// One known hostile piece. `current == false` means a remembered (delayed) sighting whose
/// position and shield are `age` ticks old.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sighting {
    pub id: String,
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub shield: i64,
    pub seen_tick: u64,
    pub age: u64,
    pub current: bool,
    pub spotted_by: Vec<String>,
}

fn is_hostile_piece(e: &Entity, team: &str) -> bool {
    let other = text(e, "team");
    if other.is_empty() || other == team {
        return false;
    }
    kinds::alive(e)
        || (e.kind == "SupplyDepot"
            && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true))
}

fn current_picture(
    entities: &[Entity],
    team: &str,
    spotters: &[&Entity],
    perfect: bool,
    tick: u64,
) -> Vec<Sighting> {
    let mut out: Vec<Sighting> = entities
        .iter()
        .filter(|e| is_hostile_piece(e, team))
        .filter_map(|e| {
            let spotted_by: Vec<String> = spotters
                .iter()
                .filter(|s| within(s, e, number(s, "radar")))
                .map(|s| s.id.clone())
                .collect();
            (perfect || !spotted_by.is_empty()).then(|| Sighting {
                id: e.id.clone(),
                kind: e.kind.clone(),
                x: number(e, "x"),
                y: number(e, "y"),
                shield: number(e, "shield"),
                seen_tick: tick,
                age: 0,
                current: true,
                spotted_by,
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// The hostile pieces `team` knows about at `tick`, sorted by id.
///
/// `viewer` is the observing piece; `None` asks for the side-level picture (a commander who
/// fuses every friendly report, for whom `Local` and `Shared` are the same thing).
/// `Legacy` returns the shared picture so callers that reach here in legacy mode stay sane.
pub fn picture(
    entities: &[Entity],
    team: &str,
    viewer: Option<&Entity>,
    mode: ObservationMode,
    tick: u64,
) -> Vec<Sighting> {
    let friends: Vec<&Entity> = entities
        .iter()
        .filter(|e| kinds::alive(e) && text(e, "team") == team)
        .collect();
    let own: Vec<&Entity> = viewer.into_iter().collect();
    match mode {
        ObservationMode::Perfect => current_picture(entities, team, &friends, true, tick),
        ObservationMode::Shared | ObservationMode::Legacy => {
            current_picture(entities, team, &friends, false, tick)
        }
        ObservationMode::Local => match viewer {
            None => current_picture(entities, team, &friends, false, tick),
            Some(v) => {
                let spotters: Vec<&Entity> = friends
                    .iter()
                    .copied()
                    .filter(|f| {
                        f.id == v.id
                            || f.properties
                                .get("shares_sightings")
                                .and_then(Value::as_bool)
                                == Some(true)
                    })
                    .collect();
                current_picture(entities, team, &spotters, false, tick)
            }
        },
        ObservationMode::Delayed(n) => {
            let mut out = current_picture(entities, team, &own, false, tick);
            let snapshot = entities
                .iter()
                .find(|e| e.kind == "Environment")
                .and_then(|env| env.beliefs.get(HISTORY_BELIEF))
                .and_then(|h| h.get(team))
                .and_then(Value::as_array)
                .and_then(|rows| {
                    rows.iter()
                        .rev()
                        .find(|row| row["tick"].as_u64().is_some_and(|t| t + n <= tick))
                });
            if let Some(row) = snapshot {
                let seen_tick = row["tick"].as_u64().unwrap_or(0);
                let old: Vec<Sighting> =
                    serde_json::from_value(row["sightings"].clone()).unwrap_or_default();
                for mut s in old {
                    // A piece destroyed since the snapshot is still reported: the player cannot know.
                    if !out.iter().any(|c| c.id == s.id) {
                        s.seen_tick = seen_tick;
                        s.age = tick - seen_tick;
                        s.current = s.age == 0;
                        out.push(s);
                    }
                }
                out.sort_by(|a, b| a.id.cmp(&b.id));
            }
            out
        }
    }
}

/// Rules-side bookkeeping for `Delayed`: append this tick's shared picture per delayed team to
/// the Environment and keep only what the longest delay needs. No-op for other policies.
pub fn record_history(world: &mut digitalrust_simulation::World, policy: &ObservationPolicy) {
    let Some(keep) = policy.max_delay() else {
        return;
    };
    let entities: Vec<Entity> = world.entities.values().cloned().collect();
    let tick = world.tick;
    let Some(env) = world
        .entities
        .values_mut()
        .find(|e| e.kind == "Environment")
    else {
        return;
    };
    let mut history = env
        .beliefs
        .get(HISTORY_BELIEF)
        .cloned()
        .unwrap_or_else(|| json!({}));
    for team in ["red", "blue"] {
        if !matches!(policy.for_team(team), ObservationMode::Delayed(_)) {
            continue;
        }
        let mut rows = history[team].as_array().cloned().unwrap_or_default();
        rows.push(json!({ "tick": tick, "sightings": picture(&entities, team, None, ObservationMode::Shared, tick) }));
        let drop = rows.len().saturating_sub(keep as usize + 1);
        rows.drain(..drop);
        history[team] = Value::Array(rows);
    }
    env.beliefs.insert(HISTORY_BELIEF.into(), history);
}

/// The world as `viewer` is allowed to see it: hostile pieces outside the picture are removed,
/// and each known hostile is rebuilt from its sighting (id, kind, team, side, position and shield
/// as seen, plus its static `weapon_range`), so nothing the player cannot know (destroyed flag,
/// status, resources, beliefs, intention) leaks. Remembered (non-current) sightings are left out
/// of the entity list, so they can never be seen or shot as present; they reach the player only
/// through the returned sightings (last-seen positions), as `current:false` does over MCP.
/// Friendly and neutral entities are kept; the Environment loses the rules-side sighting history.
pub fn restrict(
    observation: &Observation,
    viewer: &Entity,
    mode: ObservationMode,
) -> (Observation, Vec<Sighting>) {
    let team = text(viewer, "team");
    let seen = picture(
        &observation.entities,
        team,
        Some(viewer),
        mode,
        observation.tick,
    );
    let entities = observation
        .entities
        .iter()
        .filter_map(|e| {
            if !is_hostile_piece(e, team)
                && !(kinds::is_unit_kind(&e.kind)
                    && !text(e, "team").is_empty()
                    && text(e, "team") != team)
            {
                let mut kept = e.clone();
                kept.beliefs.remove(HISTORY_BELIEF);
                return Some(kept);
            }
            let s = seen.iter().find(|s| s.id == e.id && s.current)?;
            let mut properties: std::collections::BTreeMap<String, Value> = [
                ("team", json!(text(e, "team"))),
                ("x", json!(s.x)),
                ("y", json!(s.y)),
                ("shield", json!(s.shield)),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
            if let Some(range) = e.properties.get("weapon_range") {
                properties.insert("weapon_range".into(), range.clone());
            }
            Some(Entity {
                id: s.id.clone(),
                kind: s.kind.clone(),
                properties,
                relationships: e
                    .relationships
                    .get("side")
                    .map(|v| ("side".to_owned(), v.clone()))
                    .into_iter()
                    .collect(),
                resources: Default::default(),
                capabilities: Vec::new(),
                beliefs: Default::default(),
                intention: None,
            })
        })
        .collect();
    (
        Observation {
            entities,
            tick: observation.tick,
            co_located: observation.co_located.clone(),
        },
        seen,
    )
}
