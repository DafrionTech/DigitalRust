//! Reference-domain behaviour and rules; none of these types are used by the simulation library.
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

pub struct GroundBehaviour;
impl Behaviour for GroundBehaviour {
    fn observe(&self, agent: &Entity, observation: &Observation) -> BTreeMap<String, Value> {
        let mut beliefs = agent.beliefs.clone();
        if let Some(zone) = observation.entities.iter().find(|e| e.kind == "GameZone") {
            beliefs.insert("zone_x".into(), json!(number(zone, "x")));
            beliefs.insert("zone_y".into(), json!(number(zone, "y")));
        }
        let opponent = observation.entities.iter().any(|e| {
            observation.co_located.contains(&e.id)
                && e.kind == "GroundUnit"
                && text(e, "team") != text(agent, "team")
        });
        beliefs.insert("opponent_present".into(), json!(opponent));
        beliefs
    }
    fn propose(
        &self,
        agent: &Entity,
        observation: &Observation,
        goals: &[Goal],
        seed: u64,
    ) -> Option<Action> {
        if goals.iter().any(|g| g.owner == agent.id)
            && !goals
                .iter()
                .any(|g| g.owner == agent.id && g.status == GoalStatus::Active)
        {
            return None;
        }
        let (x, y, zx, zy) = (
            number(agent, "x"),
            number(agent, "y"),
            agent.beliefs.get("zone_x")?.as_i64()?,
            agent.beliefs.get("zone_y")?.as_i64()?,
        );
        let (capability, payload) = if (x, y) == (zx, zy) {
            if !agent.beliefs.get("opponent_present")?.as_bool()? {
                return None;
            }
            ("play", json!({}))
        } else {
            let x_first = seed
                .wrapping_add(observation.tick)
                .wrapping_add(agent.id.bytes().map(u64::from).sum::<u64>())
                .is_multiple_of(2);
            let (dx, dy) = if x != zx && (x_first || y == zy) {
                ((zx - x).signum(), 0)
            } else {
                (0, (zy - y).signum())
            };
            ("move", json!({"dx":dx,"dy":dy}))
        };
        Some(Action {
            actor: agent.id.clone(),
            capability: capability.into(),
            payload,
        })
    }
}
pub struct GroundRules;
impl Rules for GroundRules {
    fn apply(&mut self, world: &mut World, action: Action) -> Result<Changes, String> {
        let actor = world.entities.get(&action.actor).ok_or("unknown actor")?;
        if actor.kind != "GroundUnit" {
            return Err("only units play".into());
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
            "play" => {
                let zone = world
                    .entities
                    .values()
                    .find(|e| e.kind == "GameZone")
                    .ok_or("no zone")?;
                if (number(actor, "x"), number(actor, "y"))
                    != (number(zone, "x"), number(zone, "y"))
                {
                    return Err("outside game zone".into());
                }
                let opponent = world.entities.values().any(|e| {
                    e.kind == "GroundUnit"
                        && text(e, "team") != text(actor, "team")
                        && (number(e, "x"), number(e, "y"))
                            == (number(actor, "x"), number(actor, "y"))
                });
                if !opponent {
                    return Err("no opposing unit in zone".into());
                }
                let group = actor
                    .relationships
                    .get("group")
                    .and_then(|g| g.first())
                    .cloned()
                    .ok_or("missing group")?;
                let unit_score = number(actor, "score") + 1;
                let group_score = world
                    .entities
                    .get(&group)
                    .map(|g| number(g, "score") + 1)
                    .ok_or("unknown group")?;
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
                Ok(vec![(
                    "interaction.play".into(),
                    Some(action.actor),
                    json!({"group":group,"unit_score":unit_score,"group_score":group_score}),
                )])
            }
            _ => Err("unknown action".into()),
        }
    }
    fn evaluate_goals(&mut self, world: &mut World) -> Changes {
        evaluate(world, "score")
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
        if progress >= target && goal.dependencies.iter().all(|d| achieved.contains(d)) {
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
