//! Reference-domain behaviour and rules; none of these types are used by the simulation library.
pub mod geography;
pub mod rch;

use digitalrust_simulation::{
    Action, Behaviour, Entity, Goal, GoalStatus, Observation, Rules, World,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Changes = Vec<(String, Option<String>, Value)>;
fn number(entity: &Entity, key: &str) -> i64 {
    entity
        .properties
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or_default()
}
fn text<'a>(entity: &'a Entity, key: &str) -> &'a str {
    entity
        .properties
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

// Stable seeded rolls make a game replay reproducible; 1..=100 is the die range.
fn roll(seed: u64, tick: u64, id: &str, stream: u64) -> i64 {
    let mut n = seed ^ tick.wrapping_mul(0x9e3779b97f4a7c15) ^ stream;
    for byte in id.bytes() {
        n = (n ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    n ^= n >> 30;
    n = n.wrapping_mul(0xbf58476d1ce4e5b9);
    n ^= n >> 27;
    n = n.wrapping_mul(0x94d049bb133111eb);
    n ^= n >> 31;
    (n % 100 + 1) as i64
}
fn alive(e: &Entity) -> bool {
    e.kind == "GroundUnit" && e.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
}
fn within(a: &Entity, b: &Entity, range: i64) -> bool {
    let dx = i128::from(number(a, "x")) - i128::from(number(b, "x"));
    let dy = i128::from(number(a, "y")) - i128::from(number(b, "y"));
    let r = i128::from(range.max(0));
    dx * dx + dy * dy <= r * r
}
pub struct GroundBehaviour;
impl Behaviour for GroundBehaviour {
    fn can_act(&self, agent: &Entity) -> bool {
        alive(agent)
    }
    fn order(&self, mut agents: Vec<String>, world: &World) -> Vec<String> {
        agents.sort_by(|a, b| {
            number(&world.entities[b], "initiative")
                .cmp(&number(&world.entities[a], "initiative"))
                .then_with(|| a.cmp(b))
        });
        agents
    }
    fn observe(&self, agent: &Entity, observation: &Observation) -> BTreeMap<String, Value> {
        let mut beliefs = agent.beliefs.clone();
        let zones: serde_json::Map<String, Value> = observation
            .entities
            .iter()
            .filter(|e| e.kind == "GameZone")
            .map(|e| (e.id.clone(), json!({"x":number(e,"x"),"y":number(e,"y")})))
            .collect();
        beliefs.insert("zones".into(), Value::Object(zones));
        let visible: Vec<String> = observation
            .entities
            .iter()
            .filter(|e| {
                alive(e)
                    && text(e, "team") != text(agent, "team")
                    && within(agent, e, number(agent, "radar"))
            })
            .map(|e| e.id.clone())
            .collect();
        beliefs.insert("visible_enemies".into(), json!(visible));
        beliefs
    }
    fn propose(
        &self,
        agent: &Entity,
        observation: &Observation,
        goals: &[Goal],
        seed: u64,
    ) -> Option<Action> {
        let goal = goals
            .iter()
            .filter(|g| {
                g.owner == agent.id
                    && g.status == GoalStatus::Active
                    && g.dependencies.iter().all(|id| {
                        goals
                            .iter()
                            .any(|dep| dep.id == *id && dep.status == GoalStatus::Achieved)
                    })
            })
            .max_by(|a, b| a.priority.cmp(&b.priority).then_with(|| b.id.cmp(&a.id)))?;
        if let Some(target) = observation.entities.iter().find(|e| {
            alive(e)
                && text(e, "team") != text(agent, "team")
                && within(agent, e, number(agent, "radar"))
                && within(agent, e, number(agent, "weapon_range"))
        }) {
            return Some(Action {
                actor: agent.id.clone(),
                capability: "shoot".into(),
                payload: json!({"target":target.id}),
            });
        }
        let zone_id = goal.target.get("zone")?.as_str()?;
        let zone = agent.beliefs.get("zones")?.get(zone_id)?;
        let (x, y, zx, zy) = (
            number(agent, "x"),
            number(agent, "y"),
            zone.get("x")?.as_i64()?,
            zone.get("y")?.as_i64()?,
        );
        if (x, y) == (zx, zy) {
            return None;
        }
        let x_first = seed
            .wrapping_add(observation.tick)
            .wrapping_add(agent.id.bytes().map(u64::from).sum::<u64>())
            .is_multiple_of(2);
        let (dx, dy) = if x != zx && (x_first || y == zy) {
            (i64::from(zx > x) - i64::from(zx < x), 0)
        } else {
            (0, i64::from(zy > y) - i64::from(zy < y))
        };
        Some(Action {
            actor: agent.id.clone(),
            capability: "move".into(),
            payload: json!({"dx":dx,"dy":dy}),
        })
    }
}
pub struct GroundRules;
impl Rules for GroundRules {
    fn begin_round(&mut self, world: &mut World, seed: u64) -> Changes {
        let mut events = Vec::new();
        for e in world.entities.values_mut().filter(|e| alive(e)) {
            let initiative = roll(seed, world.tick, &e.id, 1);
            let hit_roll = roll(seed, world.tick, &e.id, 2);
            e.properties.insert("initiative".into(), json!(initiative));
            e.properties.insert("hit_roll".into(), json!(hit_roll));
            events.push((
                "unit.initiative".into(),
                Some(e.id.clone()),
                json!({"initiative":initiative}),
            ));
        }
        events
    }
    fn apply(&mut self, world: &mut World, action: Action) -> Result<Changes, String> {
        let actor = world.entities.get(&action.actor).ok_or("unknown actor")?;
        if !alive(actor) {
            return Err("unit is destroyed or invalid".into());
        }
        match action.capability.as_str() {
            "move" => {
                let dx = action
                    .payload
                    .get("dx")
                    .and_then(Value::as_i64)
                    .ok_or("missing dx")?;
                let dy = action
                    .payload
                    .get("dy")
                    .and_then(Value::as_i64)
                    .ok_or("missing dy")?;
                if !matches!((dx, dy), (1, 0) | (-1, 0) | (0, 1) | (0, -1)) {
                    return Err("move must be one cell".into());
                }
                let (x, y) = (number(actor, "x") + dx, number(actor, "y") + dy);
                let map = world
                    .entities
                    .values()
                    .find(|e| e.kind == "Environment")
                    .ok_or("no map")?;
                if x < 0 || y < 0 || x >= number(map, "width") || y >= number(map, "height") {
                    return Err("outside map".into());
                }
                let actor = world
                    .entities
                    .get_mut(&action.actor)
                    .ok_or("unknown actor")?;
                actor.properties.insert("x".into(), json!(x));
                actor.properties.insert("y".into(), json!(y));
                Ok(vec![(
                    "entity.position".into(),
                    Some(action.actor),
                    json!({"x":x,"y":y}),
                )])
            }
            "shoot" => {
                let target_id = action
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .ok_or("missing target")?
                    .to_owned();
                let target = world.entities.get(&target_id).ok_or("unknown target")?;
                if !alive(target) || text(actor, "team") == text(target, "team") {
                    return Err("target is not an active opponent".into());
                }
                if !within(actor, target, number(actor, "radar"))
                    || !within(actor, target, number(actor, "weapon_range"))
                {
                    return Err("target outside radar or weapon range".into());
                }
                let hit = number(actor, "hit_roll") <= number(actor, "effectiveness");
                let damage = if hit { number(actor, "damage") } else { 0 };
                let group = actor
                    .relationships
                    .get("group")
                    .and_then(|ids| ids.first())
                    .cloned()
                    .ok_or("missing group")?;
                let unit_score = number(actor, "score") + i64::from(hit);
                let group_score =
                    number(world.entities.get(&group).ok_or("unknown group")?, "score")
                        + i64::from(hit);
                let shield = (number(target, "shield") - damage).max(0);
                let (x, y) = (number(target, "x"), number(target, "y"));
                let mut changes = vec![(
                    "interaction.shot".into(),
                    Some(action.actor.clone()),
                    json!({"target":target_id,"hit":hit,"damage":damage,"shield":shield}),
                )];
                if hit {
                    world
                        .entities
                        .get_mut(&action.actor)
                        .ok_or("unknown actor")?
                        .properties
                        .insert("score".into(), json!(unit_score));
                    world
                        .entities
                        .get_mut(&group)
                        .ok_or("unknown group")?
                        .properties
                        .insert("score".into(), json!(group_score));
                    changes.push((
                        "metric.updated".into(),
                        Some(group.clone()),
                        json!({"name":format!("{group}.score"),"value":group_score,"unit":"points"}),
                    ));
                    let target = world.entities.get_mut(&target_id).ok_or("unknown target")?;
                    target.properties.insert("shield".into(), json!(shield));
                    target
                        .properties
                        .insert("destroyed".into(), json!(shield == 0));
                    changes.push((
                        "entity.state".into(),
                        Some(target_id.clone()),
                        json!({"shield":shield,"destroyed":shield==0}),
                    ));
                    if shield == 0 {
                        changes.push((
                            "entity.destroyed".into(),
                            Some(target_id.clone()),
                            json!({"x":x,"y":y}),
                        ));
                        changes.push((
                            "exercise.mecp".into(),
                            Some(target_id),
                            json!({"x":x,"y":y,"content":"MECP/3/X03 SIMULATED unit destroyed"}),
                        ));
                    }
                }
                Ok(changes)
            }
            _ => Err("unknown action".into()),
        }
    }
    fn evaluate_goals(&mut self, world: &mut World) -> Changes {
        let destroyed: Vec<String> = world
            .entities
            .values()
            .filter(|e| e.kind == "GroundUnit" && !alive(e))
            .map(|e| e.id.clone())
            .collect();
        let mut changes = Vec::new();
        let teams: std::collections::BTreeSet<String> = world
            .entities
            .values()
            .filter(|e| alive(e))
            .map(|e| text(e, "team").to_owned())
            .collect();
        for goal in &mut world.goals {
            if goal.status == GoalStatus::Active && destroyed.contains(&goal.owner) {
                goal.status = GoalStatus::Failed;
                changes.push((
                    "goal.progress".into(),
                    Some(goal.owner.clone()),
                    json!({"goal":goal.id,"progress":goal.progress,"status":goal.status}),
                ));
            }
            if goal.status == GoalStatus::Active && teams.len() <= 1 {
                let owner_team = world.entities.get(&goal.owner).map(|e| text(e, "team"));
                goal.status = if owner_team.is_some_and(|team| teams.contains(team)) {
                    GoalStatus::Achieved
                } else {
                    GoalStatus::Failed
                };
                changes.push((
                    "goal.progress".into(),
                    Some(goal.owner.clone()),
                    json!({"goal":goal.id,"progress":goal.progress,"status":goal.status}),
                ));
            }
        }
        changes.extend(evaluate(world, "score"));
        changes
    }
}
pub struct DafBehaviour;
impl Behaviour for DafBehaviour {
    fn propose(&self, agent: &Entity, _: &Observation, goals: &[Goal], _: u64) -> Option<Action> {
        goals
            .iter()
            .any(|g| g.owner == agent.id && g.status == GoalStatus::Active)
            .then(|| Action {
                actor: agent.id.clone(),
                capability: "work".into(),
                payload: Value::Null,
            })
    }
}
pub struct DafRules;
impl Rules for DafRules {
    fn apply(&mut self, world: &mut World, action: Action) -> Result<Changes, String> {
        if action.capability != "work" {
            return Err("unknown action".into());
        }
        let actor = world
            .entities
            .get_mut(&action.actor)
            .ok_or("unknown actor")?;
        if actor.kind != "dActor" {
            return Err("only actors can work".into());
        }
        let work = number(actor, "work") + 1;
        actor.properties.insert("work".into(), json!(work));
        Ok(vec![(
            "entity.state".into(),
            Some(action.actor),
            json!({"work":work}),
        )])
    }
    fn evaluate_goals(&mut self, world: &mut World) -> Changes {
        evaluate(world, "work")
    }
}
fn evaluate(world: &mut World, property: &str) -> Changes {
    let mut changes = Vec::new();
    let achieved: Vec<String> = world
        .goals
        .iter()
        .filter(|g| g.status == GoalStatus::Achieved)
        .map(|g| g.id.clone())
        .collect();
    for goal in &mut world.goals {
        if goal.status != GoalStatus::Active {
            continue;
        }
        let progress = world
            .entities
            .get(&goal.owner)
            .map(|e| number(e, property).max(0) as u64)
            .unwrap_or(0);
        let target = goal
            .success
            .get("score_at_least")
            .and_then(Value::as_u64)
            .unwrap_or(u64::MAX);
        let old = goal.progress;
        goal.progress = progress;
        if progress >= target
            && goal
                .dependencies
                .iter()
                .chain(&goal.subgoals)
                .all(|d| achieved.contains(d))
        {
            goal.status = GoalStatus::Achieved;
        } else if goal.deadline.is_some_and(|d| world.tick >= d) {
            goal.status = GoalStatus::Failed;
        }
        if goal.progress != old || goal.status != GoalStatus::Active {
            changes.push((
                "goal.progress".into(),
                Some(goal.owner.clone()),
                json!({"goal":goal.id,"progress":goal.progress,"status":goal.status}),
            ));
        }
    }
    changes
}
