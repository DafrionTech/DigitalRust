//! GroundSim 2.1 experiment configuration: the GroundSim-side settings of experiments G–N.
//!
//! An experiment file is still a generic `ExperimentConfig` (which ignores fields it does not
//! know); the same JSON is parsed a second time into `GroundExperimentExt` for the game-specific
//! settings. Experiments A–F carry none of these fields and resolve to the pre-2.1 defaults.

use crate::doctrine::{Doctrine, TeamBehaviour};
use crate::hybrid::{
    GroundHybridBridge, GroundHybridCoordinator, HybridGroundBehaviour, HybridGroundRules,
    apply_seeded_strategies, groundsim_non_negative_stocks, load_groundsim_bindings,
    load_groundsim_hybrid_metamodel, load_groundsim_hybrid_scenario, load_groundsim_xmile,
};
use crate::kind_agents::{AerialPolicy, ArmorPolicy};
use crate::observation::ObservationPolicy;
use crate::result::ScoringRule;
use crate::text;
use digitalrust_simulation::{Behaviour, Entity, Metamodel, Publisher, Scenario};
use digitalrust_simulation_hybrid::{ExperimentConfig, HybridCoordinator, SimlinAdapter};
use digitalrust_simulation_krabmaga::Krabmaga;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Game-specific experiment settings, read from the same JSON as `ExperimentConfig`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GroundExperimentExt {
    /// `hybrid` (pre-2.1 default), `armor`, `armor-n`, or a scenario file path.
    #[serde(default)]
    pub scenario: Option<String>,
    #[serde(default)]
    pub observation: ObservationPolicy,
    #[serde(default)]
    pub scoring: Option<ScoringRule>,
    /// Agent names understood by the benchmark (`Doctrine` names or `llm-double`).
    #[serde(default)]
    pub red_agent: Option<String>,
    #[serde(default)]
    pub blue_agent: Option<String>,
    /// Per side, kind -> number of pieces to field (lowest-numbered ids are kept).
    /// A kind that is not listed keeps every piece the scenario defines.
    #[serde(default)]
    pub composition: BTreeMap<String, BTreeMap<String, usize>>,
    /// Reporting-only cost per kind, used to state whether two compositions are matched.
    #[serde(default)]
    pub point_costs: BTreeMap<String, f64>,
    /// Research question, the variable under test and known confounds (free-form, reported as is).
    #[serde(default)]
    pub research: Value,
    /// Board size to play on; the scenario layout is scaled to it (`scale_board`) and the time
    /// limit grows with it (`board_duration`). Absent = the scenario's own board, unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardSize>,
}

/// Board size in hexes (`{"width": 60, "height": 43}`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSize {
    pub width: i64,
    pub height: i64,
}

/// Embedded experiment JSON by short name (`a`..`o`, plus the pre-2.1 aliases), or a file path.
pub fn experiment_json(name: &str) -> Result<Cow<'static, str>, String> {
    macro_rules! exp {
        ($file:literal) => {
            Ok(Cow::Borrowed(include_str!(concat!(
                "../data/hybrid/experiments/",
                $file
            ))))
        };
    }
    match name.to_ascii_lowercase().as_str() {
        "a" | "baseline" | "exp_a" => exp!("experiment_a_baseline.json"),
        "b" | "scarcity" | "exp_b" => exp!("experiment_b_scarcity.json"),
        "c" | "disruption" | "exp_c" => exp!("experiment_c_disruption.json"),
        "d" | "delayed" | "delayed_services" | "exp_d" => {
            exp!("experiment_d_delayed_services.json")
        }
        "e" | "human" | "intervention" | "exp_e" => exp!("experiment_e_human_intervention.json"),
        "f" | "incomplete" | "incomplete_info" | "exp_f" => {
            exp!("experiment_f_incomplete_info.json")
        }
        "g" => exp!("experiment_g_mixed_composition.json"),
        "h" => exp!("experiment_h_information_pieces.json"),
        "i" => exp!("experiment_i_symmetric_mixed.json"),
        "j" => exp!("experiment_j_shared_vs_local.json"),
        "k" => exp!("experiment_k_perfect_vs_partial.json"),
        "l" => exp!("experiment_l_centralized_vs_decentralized.json"),
        "m" => exp!("experiment_m_agent_families.json"),
        "n" => exp!("experiment_n_unseen_configuration.json"),
        "o" => exp!("experiment_o_larger_board.json"),
        _ if name.ends_with(".json") => std::fs::read_to_string(name)
            .map(Cow::Owned)
            .map_err(|e| format!("cannot read experiment file '{name}': {e}")),
        other => Err(format!(
            "unknown experiment '{other}'; expected one of a, b, c, d, e, f, g, h, i, j, k, l, m, n, o or a .json path"
        )),
    }
}

/// Parse both halves of an experiment file.
pub fn load_experiment(name: &str) -> Result<(ExperimentConfig, GroundExperimentExt), String> {
    let raw = experiment_json(name)?;
    let mut config =
        serde_json::from_str(&raw).map_err(|e| format!("invalid experiment config: {e}"))?;
    let ext = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid GroundSim experiment settings: {e}"))?;
    apply_board_duration(&mut config, &ext)?;
    Ok((config, ext))
}

/// Every arm of an experiment: each entry of the file's `arms` array is a JSON object whose fields
/// replace the experiment's top-level fields. A file without arms yields one arm named `default`.
pub fn load_experiment_arms(
    name: &str,
) -> Result<Vec<(String, ExperimentConfig, GroundExperimentExt)>, String> {
    let raw: Value = serde_json::from_str(&experiment_json(name)?)
        .map_err(|e| format!("invalid experiment JSON: {e}"))?;
    let arms = raw
        .get("arms")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let parse = |label: &str, doc: Value| -> Result<_, String> {
        let mut config =
            serde_json::from_value(doc.clone()).map_err(|e| format!("arm '{label}': {e}"))?;
        let ext = serde_json::from_value(doc).map_err(|e| format!("arm '{label}': {e}"))?;
        apply_board_duration(&mut config, &ext)?;
        Ok((label.to_owned(), config, ext))
    };
    if arms.is_empty() {
        return Ok(vec![parse("default", raw)?]);
    }
    arms.iter()
        .map(|arm| {
            let mut doc = raw.clone();
            for (key, value) in arm.as_object().ok_or("experiment arm must be an object")? {
                doc[key] = value.clone();
            }
            parse(
                arm["name"].as_str().ok_or("experiment arm needs a name")?,
                doc,
            )
        })
        .collect()
}

/// Load a scenario by name (`hybrid`, `armor`, `armor-n`) or from a file path.
pub fn load_scenario(name: &str) -> Result<Scenario, String> {
    let raw: Cow<'static, str> = match name {
        "hybrid" => return load_groundsim_hybrid_scenario(),
        "armor" => Cow::Borrowed(include_str!(
            "../data/hybrid/ground-hybrid-armor-scenario.json"
        )),
        "armor-n" => Cow::Borrowed(include_str!(
            "../data/hybrid/ground-hybrid-armor-scenario-n.json"
        )),
        path => Cow::Owned(
            std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read scenario '{path}': {e}"))?,
        ),
    };
    serde_json::from_str(&raw).map_err(|e| format!("invalid scenario '{name}': {e}"))
}

/// The hybrid metamodel, with the 2.1 piece layer composed in only when the scenario fields a
/// 2.1 kind. Scenarios without them validate against exactly the pre-2.1 metamodel.
pub fn load_metamodel_for(scenario: &Scenario) -> Result<Metamodel, String> {
    let base = load_groundsim_hybrid_metamodel()?;
    let mut model = if !scenario
        .entities
        .iter()
        .any(|e| matches!(e.kind.as_str(), "ArmoredUnit" | "AerialUnit"))
    {
        base
    } else {
        let layer: Metamodel =
            serde_json::from_str(include_str!("../data/hybrid/ground-armor-layer.json"))
                .map_err(|e| format!("invalid GroundSim 2.1 piece layer: {e}"))?;
        Metamodel::compose(&[&base, &layer])?
    };
    fit_board_bounds(&mut model, scenario);
    Ok(model)
}

pub(crate) fn fit_board_bounds(model: &mut Metamodel, scenario: &Scenario) {
    // Position bounds are written for the stock boards; raise them (never lower) to fit a scaled
    // board (`scale_board`). On the scenario's own board this changes nothing.
    if let Some(b) = scenario_board(scenario) {
        for ty in model.types.values_mut() {
            for (axis, size) in [("x", b.width), ("y", b.height)] {
                if let Some(max) = ty
                    .constraints
                    .get_mut(axis)
                    .and_then(|c| c.maximum.as_mut())
                {
                    *max = (*max).max(size - 1);
                }
            }
        }
    }
}

fn ordinal(id: &str) -> u64 {
    id.rsplit('-')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(u64::MAX)
}

/// Field only the requested number of pieces per side and kind, removing the rest together with
/// their goals and every relationship that points at them.
pub fn apply_composition(
    scenario: &mut Scenario,
    composition: &BTreeMap<String, BTreeMap<String, usize>>,
) -> Result<(), String> {
    let mut removed: Vec<String> = Vec::new();
    for (team, kinds) in composition {
        for (kind, count) in kinds {
            let mut ids: Vec<&Entity> = scenario
                .entities
                .iter()
                .filter(|e| &e.kind == kind && text(e, "team") == team)
                .collect();
            if ids.len() < *count {
                return Err(format!(
                    "scenario has {} {kind} for {team}, composition asks for {count}",
                    ids.len()
                ));
            }
            ids.sort_by_key(|e| (ordinal(&e.id), e.id.clone()));
            removed.extend(ids[*count..].iter().map(|e| e.id.clone()));
        }
    }
    scenario.entities.retain(|e| !removed.contains(&e.id));
    let dropped_goals: Vec<String> = scenario
        .goals
        .iter()
        .filter(|g| removed.contains(&g.owner))
        .map(|g| g.id.clone())
        .collect();
    scenario.goals.retain(|g| !removed.contains(&g.owner));
    for g in &mut scenario.goals {
        g.subgoals.retain(|id| !dropped_goals.contains(id));
        g.dependencies.retain(|id| !dropped_goals.contains(id));
    }
    for e in &mut scenario.entities {
        for targets in e.relationships.values_mut() {
            targets.retain(|id| !removed.contains(id));
        }
    }
    Ok(())
}

/// Board size stored in the scenario's `Environment` entity.
pub fn scenario_board(scenario: &Scenario) -> Option<BoardSize> {
    scenario
        .entities
        .iter()
        .find(|e| e.kind == "Environment")
        .map(|e| BoardSize {
            width: crate::number(e, "width"),
            height: crate::number(e, "height"),
        })
}

/// Time limit on a scaled board: the file's limit times the growth of `width + height` (the
/// board's Manhattan diameter, i.e. how far pieces must travel to make contact), rounded up.
pub fn board_duration(base_ticks: u64, from: BoardSize, to: BoardSize) -> u64 {
    let (a, b) = (
        (from.width + from.height).max(1) as u64,
        (to.width + to.height).max(1) as u64,
    );
    (base_ticks * b).div_ceil(a)
}

/// With `board` set, replace the file's time limit by `board_duration` of it.
pub fn apply_board_duration(
    config: &mut ExperimentConfig,
    ext: &GroundExperimentExt,
) -> Result<(), String> {
    if let Some(to) = ext.board {
        let scenario = load_scenario(ext.scenario.as_deref().unwrap_or("hybrid"))?;
        let from = scenario_board(&scenario).ok_or("scenario has no Environment board size")?;
        config.duration_ticks = board_duration(config.duration_ticks, from, to);
    }
    Ok(())
}

/// One coordinate scaled from a board side of `old` cells to `new` cells. The two halves are
/// scaled from their own edge, so a mirrored pair (`v`, `old-1-v`) stays mirrored on the new side.
fn scale_axis(v: i64, old: i64, new: i64) -> i64 {
    let (o, n) = ((old - 1).max(1) as f64, (new - 1) as f64);
    if 2 * v < old {
        (v as f64 * n / o).round() as i64
    } else {
        new - 1 - ((old - 1 - v) as f64 * n / o).round() as i64
    }
}

/// Stretch the scenario to a `width` x `height` board: every piece, zone and depot position is
/// scaled per axis (x and y independently), and the `Environment` size is updated. The board may
/// only grow. Red/blue mirror pairs stay mirrored; fails if two positions would coincide.
pub fn scale_board(scenario: &mut Scenario, width: i64, height: i64) -> Result<(), String> {
    let from = scenario_board(scenario).ok_or("scenario has no Environment board size")?;
    if width < from.width || height < from.height {
        return Err(format!(
            "board {width}x{height} is smaller than the scenario's {}x{}; only larger boards are supported",
            from.width, from.height
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for e in &mut scenario.entities {
        if e.kind == "Environment" {
            e.properties.insert("width".into(), width.into());
            e.properties.insert("height".into(), height.into());
            e.properties
                .insert("name".into(), format!("Grid{width}x{height}").into());
            continue;
        }
        let (Some(x), Some(y)) = (
            e.properties.get("x").and_then(Value::as_i64),
            e.properties.get("y").and_then(Value::as_i64),
        ) else {
            continue;
        };
        let (nx, ny) = (
            scale_axis(x, from.width, width),
            scale_axis(y, from.height, height),
        );
        if !seen.insert((nx, ny)) {
            return Err(format!(
                "board {width}x{height}: '{}' would share cell ({nx}, {ny})",
                e.id
            ));
        }
        e.properties.insert("x".into(), nx.into());
        e.properties.insert("y".into(), ny.into());
    }
    Ok(())
}

/// Total reporting cost of the pieces `team` fields (kinds without a listed cost count as 0).
pub fn fielded_cost<'a>(
    entities: impl Iterator<Item = &'a Entity>,
    team: &str,
    costs: &BTreeMap<String, f64>,
) -> f64 {
    entities
        .filter(|e| text(e, "team") == team)
        .filter_map(|e| costs.get(&e.kind))
        .sum()
}

/// `TeamBehaviour` with every trained policy file loaded (the plain constructor uses untrained
/// seeded networks for the neural doctrines).
pub fn trained_team_behaviour(red: Doctrine, blue: Doctrine) -> Result<TeamBehaviour, String> {
    fn load<T: serde::de::DeserializeOwned>(raw: &str) -> Result<Arc<T>, String> {
        serde_json::from_str(raw)
            .map(Arc::new)
            .map_err(|e| format!("invalid policy file: {e}"))
    }
    let mut behaviour = TeamBehaviour::new(red, blue)
        .with_mlp_policy(load(include_str!("../data/mlp-policy.json"))?)
        .with_mlp2_policy(load(include_str!("../data/mlp2-policy.json"))?)
        .with_mlp3_policy(load(include_str!("../data/mlp3-policy.json"))?)
        .with_mlp4_policy(load(include_str!("../data/mlp4-policy.json"))?)
        .with_mlp5_policy(load(include_str!("../data/mlp5-policy.json"))?);
    for d in [red, blue].into_iter().filter(|d| d.is_v21()) {
        let raw = v21_policy_json(d).ok_or_else(|| {
            format!(
                "agent '{}' is not available: data/{}-policy.json was not produced (its training run did not pass the validation gate)",
                d.as_str(),
                v21_file_stem(d)
            )
        })?;
        match d {
            Doctrine::Mlp21 => behaviour.mlp_v21_policy = load(raw)?,
            Doctrine::Mlp2V21 => behaviour.mlp2_v21_policy = load(raw)?,
            Doctrine::Mlp3V21 => behaviour.mlp3_v21_policy = load(raw)?,
            Doctrine::Mlp4V21 => behaviour.mlp4_v21_policy = load(raw)?,
            _ => behaviour.mlp5_v21_policy = load(raw)?,
        }
    }
    Ok(behaviour)
}

/// File stem of a GroundSim 2.1 retrained network (`mlp5-21` -> `mlp5-v21`).
pub fn v21_file_stem(d: Doctrine) -> String {
    d.as_str().replace("-21", "-v21")
}

/// Embedded weights of a retrained network, `None` when its training run did not pass the gate
/// (no file was produced). Add an entry here when `train_v21` saves a new file.
pub fn v21_policy_json(d: Doctrine) -> Option<&'static str> {
    match d {
        Doctrine::Mlp21 => Some(include_str!("../data/mlp-v21-policy.json")),
        Doctrine::Mlp2V21 => Some(include_str!("../data/mlp2-v21-policy.json")),
        Doctrine::Mlp3V21 => Some(include_str!("../data/mlp3-v21-policy.json")),
        // mlp4: produced by round 2 (round 1 did not pass its gate).
        Doctrine::Mlp4V21 => Some(include_str!("../data/mlp4-v21-policy.json")),
        Doctrine::Mlp5V21 => Some(include_str!("../data/mlp5-v21-policy.json")),
        _ => None,
    }
}

/// Which weights the kind-specific agents play with (`reference` or `trained`), per kind.
pub fn kind_agent_weights() -> Value {
    serde_json::json!({ "armor": ArmorPolicy::for_agent().1, "aerial": AerialPolicy::for_agent().1 })
}

/// Turn on the kind-specific agents for the sides that asked for them (`+kinds`).
pub fn with_kind_agents<B>(
    behaviour: HybridGroundBehaviour<B>,
    red_kinds: bool,
    blue_kinds: bool,
) -> HybridGroundBehaviour<B> {
    let armor = |on: bool| on.then(|| ArmorPolicy::for_agent().0);
    let aerial = |on: bool| on.then(|| AerialPolicy::for_agent().0);
    behaviour
        .with_armor_policies(armor(red_kinds), armor(blue_kinds))
        .with_aerial_policies(aerial(red_kinds), aerial(blue_kinds))
}

/// Scenario and metamodel for an experiment, ready for a coordinator.
pub fn prepare_scenario(
    config: &ExperimentConfig,
    ext: &GroundExperimentExt,
) -> Result<(Metamodel, Scenario), String> {
    let mut scenario = load_scenario(ext.scenario.as_deref().unwrap_or("hybrid"))?;
    apply_composition(&mut scenario, &ext.composition)?;
    if let Some(b) = ext.board {
        scale_board(&mut scenario, b.width, b.height)?;
    }
    scenario.id = config.id.clone();
    scenario.seed = config.seed;
    scenario.tick_ms = config.tick_ms;
    scenario.duration_ticks = config.duration_ticks;
    let _ = apply_seeded_strategies(&mut scenario);
    let model = load_metamodel_for(&scenario)?;
    Ok((model, scenario))
}

/// Build a coordinator for any experiment A–N. With default `ext` this is the same wiring as
/// `hybrid::build_groundsim_hybrid`.
pub fn build_experiment<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    ext: &GroundExperimentExt,
    base_behaviour: B,
    publisher: P,
) -> Result<GroundHybridCoordinator<B, P>, String> {
    build_experiment_with(
        config,
        ext,
        HybridGroundBehaviour::new(base_behaviour),
        publisher,
    )
}

/// `build_experiment` with an already configured hybrid behaviour (kind agents, trainers).
pub fn build_experiment_with<B: Behaviour, P: Publisher>(
    config: ExperimentConfig,
    ext: &GroundExperimentExt,
    behaviour: HybridGroundBehaviour<B>,
    publisher: P,
) -> Result<GroundHybridCoordinator<B, P>, String> {
    let (model, scenario) = prepare_scenario(&config, ext)?;
    let engine = Krabmaga::new(model.autonomous(&scenario));
    HybridCoordinator::new(
        &model,
        scenario,
        engine,
        behaviour.with_observation(ext.observation),
        HybridGroundRules::new().with_observation(ext.observation),
        publisher,
        SimlinAdapter::from_xmile(load_groundsim_xmile())?,
        load_groundsim_bindings()?,
        config,
        GroundHybridBridge,
        groundsim_non_negative_stocks(),
    )
}

/// Resources held by `team`'s pieces, per resource (conservation checks and the scorecard).
pub fn held_resources<'a>(
    entities: impl Iterator<Item = &'a Entity>,
    team: &str,
) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for e in entities.filter(|e| text(e, "team") == team) {
        for (res, amount) in &e.resources {
            *out.entry(res.clone()).or_insert(0) += amount;
        }
    }
    out
}
