//! Translate GroundSim positions to the shared RCH/REM marker wire format and deliver them in order.
//!
//! [`MarkerProjection`] turns committed journal events into marker messages; [`Outbox`] delivers
//! them per marker in order through a [`Transport`]; [`run_sender`] drives both from a [`Journal`]
//! and acknowledges a journal batch only after every message derived from it was delivered.
use crate::{geography::Grid, kinds, unit_display_name};
use digitalrust_simulation::{Entity, Event};
use digitalrust_simulation_fabric::{FetchedBatch, Observer};
use r3akt_map_core::{
    MarkerDraft, MarkerRecord, Position, marker_wire, time::iso8601_from_unix_ms,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// First message for a marker: `mission.marker.create`, or rename+position for a reused ID.
    Create,
    Move,
    /// Legacy square mode only: exercise log entry.
    Log,
    /// `--clear`: `mission.marker.delete` of a mapped marker.
    Delete,
}

#[derive(Debug, Clone)]
pub struct MarkerMessage {
    pub fields: Vec<u8>,
    pub command_id: String,
    pub marker_id: String,
    pub entity: String,
    pub kind: MessageKind,
    pub sequence: u64,
    pub sim_time_ms: u64,
    /// A lifecycle boundary position (legacy removal relocation) is never coalesced away.
    pub boundary: bool,
    /// The marker as this message leaves it (creates and moves), kept in the mapping on delivery.
    pub record: Option<StoredMarker>,
}

/// The `mission.marker.create` arguments of a marker at its last transport-delivered position,
/// so a cleared marker can be recreated with the same ID where it was.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredMarker {
    pub name: String,
    pub marker_type: String,
    pub symbol: String,
    pub category: String,
    pub lat: f64,
    pub lon: f64,
    pub notes: Option<String>,
}
impl From<&MarkerRecord> for StoredMarker {
    fn from(r: &MarkerRecord) -> Self {
        Self {
            name: r.name.clone(),
            marker_type: r.marker_type.clone(),
            symbol: r.symbol.clone(),
            category: r.category.clone(),
            lat: r.lat,
            lon: r.lon,
            notes: r.notes.clone(),
        }
    }
}

/// Creation state of a marker ID in the private mapping file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerState {
    /// Minted and persisted; the create was never handed to the transport (or definitively failed).
    Planned,
    /// Handed to the transport without a definitive result: the hub may or may not have it.
    Sent,
    /// The transport reported delivery of the create.
    Confirmed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MappingEntry {
    pub marker: String,
    pub state: MarkerState,
    /// Absent in mappings written before `--clear`/`--recreate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<StoredMarker>,
}

/// One-shot maintenance of the markers listed in a mapping (never any other marker).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maintenance {
    /// `mission.marker.delete` for every `sent` or `confirmed` entry; delivered → `planned`.
    Clear,
    /// `mission.marker.create` with the same ID and stored marker for every `planned` entry;
    /// delivered → `confirmed`.
    Recreate,
}

/// What a mapping belongs to. A mapping is reused only when all of this matches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MappingScope {
    pub exercise: String,
    pub hub: String,
    pub source: String,
}

#[derive(Serialize, Deserialize)]
struct MappingFile {
    version: u32,
    scope: MappingScope,
    /// The roster: every unit and depot that has a marker, keyed by entity ID.
    markers: BTreeMap<String, MappingEntry>,
}

/// Private, persisted entity→marker mapping so a retry or restart never mints new random IDs.
pub struct MarkerMapping {
    path: PathBuf,
    scope: MappingScope,
    markers: BTreeMap<String, MappingEntry>,
    reused: bool,
}
impl MarkerMapping {
    /// `reuse = false` refuses an existing file; `reuse = true` (explicit reset) requires a
    /// compatible file and fails closed when any create has an unknown outcome.
    pub fn open(path: PathBuf, scope: MappingScope, reuse: bool) -> Result<Self, String> {
        let existing = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read marker mapping: {e}")),
        };
        let markers = match (existing, reuse) {
            (None, false) => BTreeMap::new(),
            (None, true) => return Err("no marker mapping to reuse".into()),
            (Some(_), false) => {
                return Err(
                    "a marker mapping already exists; reuse it explicitly or choose a new file"
                        .into(),
                );
            }
            (Some(bytes), true) => {
                let file = parse(&bytes)?;
                if file.scope != scope {
                    return Err("marker mapping belongs to another exercise, hub or sender".into());
                }
                let unknown = file
                    .markers
                    .values()
                    .filter(|m| m.state == MarkerState::Sent)
                    .count();
                if unknown > 0 {
                    return Err(format!(
                        "{unknown} marker creation(s) have an unknown outcome; inspect the hub before recovery"
                    ));
                }
                file.markers
            }
        };
        let mapping = Self {
            path,
            scope,
            markers,
            reused: reuse,
        };
        mapping.save()?;
        Ok(mapping)
    }
    /// Open an existing mapping for `--clear` or `--recreate`. Hub and sender must match; `sent`
    /// entries are allowed (clear deletes them). Never creates a file.
    pub fn load(path: PathBuf, hub: &str, source: &str) -> Result<Self, String> {
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read marker mapping: {e}"))?;
        let file = parse(&bytes)?;
        if file.scope.hub != hub || file.scope.source != source {
            return Err("marker mapping belongs to another hub or sender".into());
        }
        Ok(Self {
            path,
            scope: file.scope,
            markers: file.markers,
            reused: true,
        })
    }
    pub fn entries(&self) -> &BTreeMap<String, MappingEntry> {
        &self.markers
    }
    /// One message per eligible mapped marker, and the entities skipped for lack of a stored
    /// marker (a delete without one could never be recreated).
    pub fn maintenance(
        &self,
        mode: Maintenance,
    ) -> Result<(Vec<MarkerMessage>, Vec<String>), String> {
        let now = MarkerProjection::now_ms()?;
        let ts = iso8601_from_unix_ms(now);
        let source = &self.scope.source;
        let (mut out, mut skipped) = (Vec::new(), Vec::new());
        for (entity, entry) in &self.markers {
            let eligible = match mode {
                Maintenance::Clear => entry.state != MarkerState::Planned,
                Maintenance::Recreate => entry.state == MarkerState::Planned,
            };
            if !eligible {
                continue;
            }
            let Some(stored) = &entry.record else {
                skipped.push(entity.clone());
                continue;
            };
            let record = MarkerRecord::create_with_id(
                MarkerDraft {
                    marker_type: stored.marker_type.clone(),
                    symbol: stored.symbol.clone(),
                    name: stored.name.clone(),
                    category: stored.category.clone(),
                    position: Position::new(stored.lat, stored.lon).map_err(|e| e.to_string())?,
                    notes: stored.notes.clone(),
                    origin_rch: String::new(),
                },
                entry.marker.clone(),
                entry.marker.clone(),
                now,
            );
            let command_id = format!("groundsim-{}", Uuid::new_v4().simple());
            let (event, kind, command) = match mode {
                Maintenance::Clear => (
                    "mission.marker.deleted",
                    MessageKind::Delete,
                    json!({
                        "command_id": command_id,
                        "command_type": "mission.marker.delete",
                        "timestamp": ts,
                        "source": {"rns_identity": source},
                        "args": {"object_destination_hash": entry.marker}
                    }),
                ),
                Maintenance::Recreate => (
                    "mission.marker.created",
                    MessageKind::Create,
                    create_command(&command_id, &ts, source, &record),
                ),
            };
            out.push(MarkerMessage {
                fields: marker_wire::encode_fields(
                    event,
                    &record,
                    source,
                    Some(&json!([command])),
                )?,
                command_id,
                marker_id: entry.marker.clone(),
                entity: entity.clone(),
                kind,
                sequence: out.len() as u64 + 1,
                sim_time_ms: 0,
                boundary: true,
                record: None,
            });
        }
        Ok((out, skipped))
    }
    fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&MappingFile {
            version: 1,
            scope: self.scope.clone(),
            markers: self.markers.clone(),
        })
        .map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options
            .open(&tmp)
            .map_err(|e| format!("cannot write marker mapping: {e}"))?;
        std::io::Write::write_all(&mut file, &bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| std::fs::rename(&tmp, &self.path))
            .map_err(|e| format!("cannot write marker mapping: {e}"))
    }
    pub fn set(&mut self, entity: &str, state: MarkerState) -> Result<(), String> {
        match self.markers.get_mut(entity) {
            Some(entry) if entry.state != state => {
                entry.state = state;
                self.save()
            }
            _ => Ok(()),
        }
    }
}

fn parse(bytes: &[u8]) -> Result<MappingFile, String> {
    let file: MappingFile =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid marker mapping: {e}"))?;
    if file.version != 1 {
        return Err("unsupported marker mapping version".into());
    }
    Ok(file)
}

fn create_command(command_id: &str, ts: &str, source: &str, record: &MarkerRecord) -> Value {
    json!({
        "command_id": command_id,
        "command_type": "mission.marker.create",
        "timestamp": ts,
        "source": {"rns_identity": source},
        "args": {
            "object_destination_hash": record.object_destination_hash,
            "marker_type": record.marker_type,
            "symbol": record.symbol,
            "name": record.name,
            "category": record.category,
            "lat": record.lat,
            "lon": record.lon,
            "notes": record.notes
        }
    })
}

pub struct MarkerProjection {
    grid: Grid,
    source: String,
    markers_only: bool,
    markers: BTreeMap<String, MarkerRecord>,
    /// Mirror of each unit for the shared lifecycle predicates.
    units: BTreeMap<String, Entity>,
    stale: BTreeSet<String>,
    /// Created entities without a marker (groups, zones, environment, sides).
    ignored: BTreeSet<String>,
    sides: BTreeMap<String, String>,
    /// Unit creations held until the creation burst ends so sides resolve in any order.
    deferred: Vec<Event>,
    existing: Option<BTreeMap<String, String>>,
    mapping: Option<MarkerMapping>,
    notices: Vec<Value>,
    frozen_moves: u64,
}
impl MarkerProjection {
    /// `markers_only` limits output to marker creation and movement: no exercise log entries and
    /// no removal relocation; inactive units are frozen at their last position and reported stale.
    pub fn new(grid: Grid, source: String, markers_only: bool) -> Result<Self, String> {
        if !is_hex32(&source) {
            return Err("source must be a 32-hex LXMF delivery destination".into());
        }
        Ok(Self {
            grid,
            source: source.to_ascii_lowercase(),
            markers_only,
            markers: BTreeMap::new(),
            units: BTreeMap::new(),
            stale: BTreeSet::new(),
            ignored: BTreeSet::new(),
            sides: BTreeMap::new(),
            deferred: Vec::new(),
            existing: None,
            mapping: None,
            notices: Vec::new(),
            frozen_moves: 0,
        })
    }
    /// Legacy `GROUNDSIM_MARKERS_FILE`: markers that already exist on the hub.
    pub fn reuse_existing(&mut self, existing: BTreeMap<String, String>) -> Result<(), String> {
        let unique: BTreeSet<_> = existing.values().collect();
        if existing.is_empty()
            || unique.len() != existing.len()
            || existing.values().any(|id| !is_hex32(id))
        {
            return Err("existing marker IDs must be distinct 32-character hex strings".into());
        }
        self.existing = Some(existing);
        Ok(())
    }
    pub fn use_mapping(&mut self, mapping: MarkerMapping) {
        self.mapping = Some(mapping);
    }
    pub fn mapping(&self) -> Option<&MarkerMapping> {
        self.mapping.as_ref()
    }
    /// Stale-marker warnings raised since the last call, as status lines.
    pub fn take_notices(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.notices)
    }
    pub fn stale_count(&self) -> usize {
        self.stale.len()
    }
    pub fn frozen_moves(&self) -> u64 {
        self.frozen_moves
    }
    /// The last projected position of every marker, keyed by entity ID.
    pub fn positions(&self) -> BTreeMap<String, (f64, f64)> {
        self.markers
            .iter()
            .map(|(id, r)| (id.clone(), (r.lat, r.lon)))
            .collect()
    }
    /// Record transport progress in the private mapping: the create state, and the marker as
    /// last delivered (one write per delivered create or move).
    pub fn track(&mut self, delivery: Delivery, message: &MarkerMessage) -> Result<(), String> {
        let Some(mapping) = &mut self.mapping else {
            return Ok(());
        };
        let Some(entry) = mapping.markers.get_mut(&message.entity) else {
            return Ok(());
        };
        let mut changed = false;
        // A confirmed marker stays confirmed; reuse sends a patch, never a second create.
        if message.kind == MessageKind::Create && entry.state != MarkerState::Confirmed {
            let state = match delivery {
                Delivery::Sending => MarkerState::Sent,
                Delivery::Delivered => MarkerState::Confirmed,
                Delivery::Failed => MarkerState::Planned,
            };
            changed = entry.state != state;
            entry.state = state;
        }
        if delivery == Delivery::Delivered
            && message.record.is_some()
            && entry.record != message.record
        {
            entry.record.clone_from(&message.record);
            changed = true;
        }
        if changed { mapping.save() } else { Ok(()) }
    }

    pub fn apply(&mut self, event: &Event) -> Result<Vec<MarkerMessage>, String> {
        if !event.synthetic_exercise {
            return Err("refusing non-synthetic event".into());
        }
        let mut out = if event.event_type == "entity.created" {
            Vec::new()
        } else {
            self.flush()?
        };
        let Some(id) = &event.entity_id else {
            return Ok(out);
        };
        let kind = event.payload["kind"].as_str().unwrap_or_default();
        match event.event_type.as_str() {
            "entity.created" if kinds::is_unit_kind(kind) || kind == "SupplyDepot" => {
                if self.markers.contains_key(id)
                    || self
                        .deferred
                        .iter()
                        .any(|e| e.entity_id.as_ref() == Some(id))
                {
                    return Err(format!("duplicate initial unit {id}"));
                }
                self.deferred.push(event.clone());
            }
            "entity.created" => {
                if kind == "ForceSide"
                    && let Some(h) = event.payload["properties"]["hostility"].as_str()
                {
                    self.sides.insert(id.clone(), h.to_owned());
                }
                self.ignored.insert(id.clone());
            }
            "entity.position" if self.markers.contains_key(id) => {
                if self.markers_only && self.stale.contains(id) {
                    self.frozen_moves += 1;
                } else {
                    let (lat, lon) = self.cell(&event.payload)?;
                    out.push(self.move_to(id, lat, lon, event, false)?);
                }
            }
            "entity.position" if self.ignored.contains(id) => {}
            "entity.position" => {
                return Err(format!(
                    "movement before initial unit {id} at sequence {}",
                    event.sequence
                ));
            }
            "entity.state" | "entity.destroyed" if self.units.contains_key(id) => {
                let destroyed = event.event_type == "entity.destroyed";
                let unit = self.units.get_mut(id).expect("checked");
                if destroyed {
                    unit.properties.insert("destroyed".into(), json!(true));
                } else if let Some(changes) = event.payload.as_object() {
                    for (k, v) in changes {
                        unit.properties.insert(k.clone(), v.clone());
                    }
                }
                // A depot is static and not a unit kind: it only goes stale when destroyed.
                let alive = if unit.kind == "SupplyDepot" {
                    unit.properties.get("destroyed").and_then(Value::as_bool) != Some(true)
                } else {
                    kinds::alive(unit)
                };
                if !alive && self.stale.insert(id.clone()) {
                    self.notices.push(json!({
                        "status": "stale",
                        "entity": id,
                        "marker": self.markers[id].object_destination_hash,
                        "reason": if destroyed { "destroyed" } else { "inactive" },
                        "sim_time_ms": event.simulation_time_ms,
                    }));
                }
                if destroyed && !self.markers_only {
                    let (lat, lon) = match self.grid {
                        Grid::Square(g) => g.removal_position()?,
                        Grid::Hex(_) => {
                            return Err("removal relocation needs the square grid".into());
                        }
                    };
                    out.push(self.move_to(id, lat, lon, event, true)?);
                }
            }
            "exercise.mecp" if !self.markers_only => out.push(self.log(id, event)?),
            _ => {}
        }
        Ok(out)
    }

    /// Emit held unit creations. Called by [`Self::apply`] when the creation burst ends (first
    /// non-`entity.created` event, including the terminal one) and by the sender when a drain is
    /// requested; a side that never appeared is rejected.
    pub fn flush(&mut self) -> Result<Vec<MarkerMessage>, String> {
        let deferred = std::mem::take(&mut self.deferred);
        let mut out = Vec::with_capacity(deferred.len());
        for event in &deferred {
            out.push(self.create(event)?);
        }
        if !deferred.is_empty()
            && let Some(mapping) = &self.mapping
            && mapping.reused
            && let Some(missing) = mapping
                .markers
                .keys()
                .find(|id| !self.markers.contains_key(*id))
        {
            return Err(format!(
                "reused marker mapping lists {missing}, which this run did not create"
            ));
        }
        Ok(out)
    }

    fn now_ms() -> Result<i64, String> {
        i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_millis(),
        )
        .map_err(|e| e.to_string())
    }

    /// Returns the marker ID and whether the hub already has the marker.
    fn marker_id(&mut self, id: &str) -> Result<(String, bool), String> {
        if let Some(mapping) = &mut self.mapping {
            if let Some(entry) = mapping.markers.get(id) {
                return Ok((entry.marker.clone(), entry.state == MarkerState::Confirmed));
            }
            if mapping.reused {
                return Err(format!("unit {id} is not in the reused marker mapping"));
            }
            let marker = Uuid::new_v4().simple().to_string();
            mapping.markers.insert(
                id.to_owned(),
                MappingEntry {
                    marker: marker.clone(),
                    state: MarkerState::Planned,
                    record: None,
                },
            );
            mapping.save()?;
            return Ok((marker, false));
        }
        match &self.existing {
            Some(ids) => Ok((
                ids.get(id)
                    .ok_or("unit missing from existing marker IDs")?
                    .to_ascii_lowercase(),
                true,
            )),
            None => Ok((Uuid::new_v4().simple().to_string(), false)),
        }
    }

    fn create(&mut self, event: &Event) -> Result<MarkerMessage, String> {
        let entity: Entity = serde_json::from_value(event.payload.clone())
            .map_err(|e| format!("invalid unit creation: {e}"))?;
        let id = entity.id.clone();
        let p = &event.payload["properties"];
        let (lat, lon) = self.cell(p)?;
        let position = Position::new(lat, lon).map_err(|e| e.to_string())?;
        let hostility = match entity.relationships.get("side").and_then(|s| s.first()) {
            Some(side) if self.sides.contains_key(side) => Some(self.sides[side].as_str()),
            Some(side) if self.ignored.contains(side) => None,
            Some(side) => return Err(format!("unit {id} references unknown side {side}")),
            None => None,
        };
        let side = match hostility {
            Some("FR" | "AFR") => "friendly",
            Some("HO" | "AHO") => "hostile",
            Some("NEUTRL") => "neutral",
            Some("UNK" | "PENDNG" | "SUSPCT") => "unknown",
            _ => match p["team"].as_str() {
                Some("blue") => "friendly",
                Some("red") => "hostile",
                _ => return Err(format!("unknown side or team for unit {id}")),
            },
        };
        // RCH has no affiliation field yet: these kinds take their catalog type and the side
        // is carried by the display name only (r3akt-map-core symbols.rs).
        let (symbol, category) = match entity.kind.as_str() {
            "AerialUnit" => ("drone", "mobility"),
            "LogisticsUnit" => ("vehicle", "mobility"),
            "MedicalUnit" => ("medic", "medical"),
            "SupplyDepot" => ("infrastructure", "infrastructure"),
            _ => (side, "nato"),
        };
        let (object, exists) = self.marker_id(&id)?;
        let record = MarkerRecord::create_with_id(
            MarkerDraft {
                marker_type: symbol.into(),
                symbol: symbol.into(),
                name: unit_display_name(&id),
                category: category.into(),
                position,
                notes: Some("Synthetic GroundSim exercise".into()),
                origin_rch: String::new(),
            },
            object.clone(),
            object,
            Self::now_ms()?,
        );
        let command_id = format!("groundsim-{}", Uuid::new_v4().simple());
        let ts = iso8601_from_unix_ms(record.updated_ts_ms);
        let (kind, cmds) = if !exists {
            let cmd = create_command(&command_id, &ts, &self.source, &record);
            ("mission.marker.created", json!([cmd]))
        } else {
            let rename_cmd = json!({
                "command_id": format!("groundsim-{}", Uuid::new_v4().simple()),
                "command_type": "mission.marker.patch",
                "timestamp": ts,
                "source": {"rns_identity": self.source},
                "args": {
                    "object_destination_hash": record.object_destination_hash,
                    "name": record.name
                }
            });
            (
                "mission.marker.updated",
                json!([rename_cmd, self.patch(&command_id, &record)]),
            )
        };
        let fields = marker_wire::encode_fields(kind, &record, &self.source, Some(&cmds))?;
        let message = MarkerMessage {
            fields,
            command_id,
            marker_id: record.object_destination_hash.clone(),
            entity: id.clone(),
            kind: MessageKind::Create,
            sequence: event.sequence,
            sim_time_ms: event.simulation_time_ms,
            boundary: true,
            record: Some((&record).into()),
        };
        self.markers.insert(id.clone(), record);
        self.units.insert(id, entity);
        Ok(message)
    }

    fn cell(&self, p: &Value) -> Result<(f64, f64), String> {
        let x = p["x"].as_i64().ok_or("missing x")?;
        let y = p["y"].as_i64().ok_or("missing y")?;
        self.grid
            .cell_center(x, y)
            .map_err(|e| format!("cell ({x},{y}): {e}"))
    }

    fn patch(&self, command_id: &str, record: &MarkerRecord) -> Value {
        json!({
            "command_id": command_id,
            "command_type": "mission.marker.position.patch",
            "timestamp": iso8601_from_unix_ms(record.updated_ts_ms),
            "source": {"rns_identity": self.source},
            "args": {
                "object_destination_hash": record.object_destination_hash,
                "lat": record.lat,
                "lon": record.lon
            }
        })
    }

    fn move_to(
        &mut self,
        id: &str,
        lat: f64,
        lon: f64,
        event: &Event,
        boundary: bool,
    ) -> Result<MarkerMessage, String> {
        let previous = self.markers[id].updated_ts_ms;
        let mut record = self.markers[id].clone();
        record.move_to(
            Position::new(lat, lon).map_err(|e| e.to_string())?,
            Self::now_ms()?,
        );
        // Ensure monotonic timestamps when two events arrive in one millisecond.
        if record.updated_ts_ms <= previous {
            record.updated_ts_ms = previous.saturating_add(1);
        }
        let command_id = format!("groundsim-{}", Uuid::new_v4().simple());
        let cmds = json!([self.patch(&command_id, &record)]);
        let fields = marker_wire::encode_fields(
            "mission.marker.position.updated",
            &record,
            &self.source,
            Some(&cmds),
        )?;
        let message = MarkerMessage {
            fields,
            command_id,
            marker_id: record.object_destination_hash.clone(),
            entity: id.to_owned(),
            kind: MessageKind::Move,
            sequence: event.sequence,
            sim_time_ms: event.simulation_time_ms,
            boundary,
            record: Some((&record).into()),
        };
        self.markers.insert(id.to_owned(), record);
        Ok(message)
    }

    fn log(&self, id: &str, event: &Event) -> Result<MarkerMessage, String> {
        let x = event.payload["x"].as_i64().ok_or("missing event x")?;
        let y = event.payload["y"].as_i64().ok_or("missing event y")?;
        let (lat, lon) = self.grid.cell_center(x, y)?;
        let command_id = format!("groundsim-{}", Uuid::new_v4().simple());
        let command = r3akt_profile_rch::MissionCommandEnvelope {
            command_id: command_id.clone(),
            source: r3akt_profile_rch::RchSource::new(&self.source),
            timestamp: iso8601_from_unix_ms(Self::now_ms()?),
            command_type: "mission.registry.log_entry.upsert".into(),
            args: json!({"content":event.payload["content"],"latitude":lat,"longitude":lon}),
            correlation_id: None,
            topics: Vec::new(),
        };
        let fields = r3akt_profile_rch::encode_commands(&[command]).map_err(|e| e.to_string())?;
        Ok(MarkerMessage {
            fields,
            command_id,
            marker_id: id.to_owned(),
            entity: id.to_owned(),
            kind: MessageKind::Log,
            sequence: event.sequence,
            sim_time_ms: event.simulation_time_ms,
            boundary: true,
            record: None,
        })
    }
}

pub fn is_hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The delivery path: the Fabric SDK client in the sender binary, a fake in tests.
pub trait Transport {
    /// Hand a message to the transport; returns a handle for [`Self::poll`], or `None` when the
    /// outcome is unknown (timeout or broken connection: it may have been sent). `Err` is fatal.
    fn send(&mut self, message: &MarkerMessage, attempt: u32) -> Result<Option<String>, String>;
    /// `Some(true)` delivered, `Some(false)` definitively failed, `None` still pending.
    fn poll(&mut self, handle: &str) -> Result<Option<bool>, String>;
}

/// Transport progress of one message, reported to the caller (the mapping follows creates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Sending,
    Delivered,
    Failed,
}

struct Slot {
    message: MarkerMessage,
    enqueued_ms: u64,
    attempt: u32,
    in_flight: Option<(String, u64)>,
    retry_at: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct OutboxStats {
    pub queued: u64,
    pub transport_delivered: u64,
    pub coalesced: u64,
    pub retries: u64,
    pub last_delivered_sim_time_ms: Option<u64>,
}

/// Per-marker ordered delivery: one message in flight per marker (create before patch, order kept
/// across retries), bounded concurrency across markers, and coalescing of superseded unsent
/// positions of the same marker. Creates, logs and boundary positions are never coalesced.
pub struct Outbox {
    queues: BTreeMap<String, VecDeque<Slot>>,
    pub max_in_flight: usize,
    pub max_attempts: u32,
    pub receipt_timeout_ms: u64,
    pub retry_delay_ms: u64,
    pub pace_ms: u64,
    last_send_ms: Option<u64>,
    pub stats: OutboxStats,
}
impl Outbox {
    pub fn new(pace_ms: u64) -> Self {
        Self {
            queues: BTreeMap::new(),
            max_in_flight: 4,
            max_attempts: 3,
            receipt_timeout_ms: 30_000,
            retry_delay_ms: 1_000,
            pace_ms,
            last_send_ms: None,
            stats: OutboxStats::default(),
        }
    }
    pub fn pending(&self) -> usize {
        self.queues.values().map(VecDeque::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.queues.is_empty()
    }
    pub fn oldest_pending_ms(&self, now_ms: u64) -> u64 {
        self.queues
            .values()
            .flatten()
            .map(|s| now_ms.saturating_sub(s.enqueued_ms))
            .max()
            .unwrap_or(0)
    }
    pub fn push(&mut self, message: MarkerMessage, now_ms: u64) {
        self.stats.queued += 1;
        let queue = self.queues.entry(message.marker_id.clone()).or_default();
        if message.kind == MessageKind::Move
            && !message.boundary
            && let Some(tail) = queue.back_mut()
            && tail.in_flight.is_none()
            && tail.message.kind == MessageKind::Move
            && !tail.message.boundary
        {
            // Superseded unsent position of the same piece; the slot keeps its original age.
            tail.message = message;
            tail.attempt = 0;
            self.stats.coalesced += 1;
            return;
        }
        queue.push_back(Slot {
            message,
            enqueued_ms: now_ms,
            attempt: 0,
            in_flight: None,
            retry_at: 0,
        });
    }

    /// Collect receipts, schedule retries and send ready heads. Fails closed after
    /// `max_attempts` for one message or on a fatal transport error.
    pub fn pump(
        &mut self,
        transport: &mut dyn Transport,
        now_ms: u64,
        on: &mut dyn FnMut(Delivery, &MarkerMessage) -> Result<(), String>,
    ) -> Result<(), String> {
        for queue in self.queues.values_mut() {
            let Some(head) = queue.front_mut() else {
                continue;
            };
            let Some((handle, sent_at)) = head.in_flight.clone() else {
                continue;
            };
            let outcome = match transport.poll(&handle)? {
                Some(ok) => Some(ok),
                None if now_ms.saturating_sub(sent_at) >= self.receipt_timeout_ms => None,
                None => continue,
            };
            if outcome == Some(true) {
                let done = queue.pop_front().expect("head");
                self.stats.transport_delivered += 1;
                self.stats.last_delivered_sim_time_ms = self
                    .stats
                    .last_delivered_sim_time_ms
                    .max(Some(done.message.sim_time_ms));
                on(Delivery::Delivered, &done.message)?;
                continue;
            }
            head.in_flight = None;
            if outcome == Some(false) {
                // A definitive failure means the hub did not get it; a timeout stays ambiguous.
                on(Delivery::Failed, &head.message)?;
            }
            schedule_retry(head, self.max_attempts, now_ms + self.retry_delay_ms)?;
        }
        self.queues.retain(|_, q| !q.is_empty());
        let in_flight = self
            .queues
            .values()
            .filter(|q| q.front().is_some_and(|s| s.in_flight.is_some()))
            .count();
        let mut ready: Vec<(u64, String)> = self
            .queues
            .iter()
            .filter_map(|(k, q)| q.front().map(|s| (s, k)))
            .filter(|(s, _)| s.in_flight.is_none() && s.retry_at <= now_ms)
            .map(|(s, k)| (s.message.sequence, k.clone()))
            .collect();
        ready.sort();
        let free = self.max_in_flight.saturating_sub(in_flight);
        for (_, key) in ready.into_iter().take(free) {
            if self
                .last_send_ms
                .is_some_and(|t| now_ms.saturating_sub(t) < self.pace_ms)
            {
                break;
            }
            let head = self
                .queues
                .get_mut(&key)
                .and_then(VecDeque::front_mut)
                .expect("ready head");
            head.attempt += 1;
            if head.attempt > 1 {
                self.stats.retries += 1;
            }
            on(Delivery::Sending, &head.message)?;
            match transport.send(&head.message, head.attempt)? {
                Some(handle) => head.in_flight = Some((handle, now_ms)),
                // Unknown outcome with nothing to poll: resolved like a receipt timeout.
                None => schedule_retry(head, self.max_attempts, now_ms + self.retry_delay_ms)?,
            }
            self.last_send_ms = Some(now_ms);
        }
        Ok(())
    }
}

/// Resend the same message (same marker and command ID) later, or fail closed when exhausted.
fn schedule_retry(head: &mut Slot, max_attempts: u32, retry_at: u64) -> Result<(), String> {
    if head.attempt >= max_attempts {
        return Err(format!(
            "marker {} failed delivery after {} attempts; batch left unacknowledged",
            head.message.marker_id, head.attempt
        ));
    }
    head.retry_at = retry_at;
    Ok(())
}

/// A journal of committed simulation events read with explicit acknowledgement.
pub trait Journal {
    /// Fetch the next unacknowledged batch (the same batch again until it is acknowledged).
    fn fetch(&mut self) -> Result<Vec<Event>, String>;
    /// Acknowledge the last fetched batch.
    fn ack(&mut self) -> Result<(), String>;
}

/// The Fabric journal observer as a [`Journal`].
pub struct ObserverJournal {
    observer: Observer,
    batch: Option<FetchedBatch>,
}
impl ObserverJournal {
    pub fn new(observer: Observer) -> Self {
        Self {
            observer,
            batch: None,
        }
    }
}
impl Journal for ObserverJournal {
    fn fetch(&mut self) -> Result<Vec<Event>, String> {
        let mut batch = self.observer.fetch_unacked()?;
        let events = std::mem::take(&mut batch.events);
        self.batch = Some(batch);
        Ok(events)
    }
    fn ack(&mut self) -> Result<(), String> {
        match self.batch.take() {
            Some(batch) => self.observer.ack(batch),
            None => Ok(()),
        }
    }
}

pub trait Clock {
    fn now_ms(&mut self) -> u64;
    fn sleep_ms(&mut self, ms: u64);
}
pub struct SystemClock(pub Instant);
impl Clock for SystemClock {
    fn now_ms(&mut self) -> u64 {
        u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Supervisor request polled by the sender loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Run,
    /// Stop sharing: fetch nothing new, drain what is queued (bounded), then exit.
    Drain,
    /// Exit now and report what was not sent.
    Cancel,
}

#[derive(Debug, Clone, Copy)]
pub struct SenderOptions {
    pub drain_timeout_ms: u64,
    pub progress_ms: u64,
    pub poll_ms: u64,
}

/// Drive the journal through the projection and outbox until the terminal sequence is drained,
/// a drain request completes or times out, or the supervisor cancels. Returns the final
/// `{"status":"stopped",...}` line; other status lines go to `status`.
#[allow(clippy::too_many_arguments)]
pub fn run_sender(
    journal: &mut dyn Journal,
    projection: &mut MarkerProjection,
    outbox: &mut Outbox,
    transport: &mut dyn Transport,
    clock: &mut dyn Clock,
    options: SenderOptions,
    control: &mut dyn FnMut() -> Control,
    status: &mut dyn FnMut(Value),
) -> Result<Value, String> {
    let mut expected = 1u64;
    let mut unacked = false;
    let mut terminal = false;
    let mut drain_deadline: Option<u64> = None;
    let mut next_progress = 0u64;
    let stopped = |reason: &str, outbox: &Outbox, last: u64| {
        json!({
            "status": "stopped",
            "reason": reason,
            "unsent": outbox.pending(),
            "last_sequence": last,
            "transport_delivered": outbox.stats.transport_delivered,
            "last_delivered_sim_time_ms": outbox.stats.last_delivered_sim_time_ms,
        })
    };
    loop {
        let now = clock.now_ms();
        match control() {
            Control::Cancel => return Ok(stopped("cancelled", outbox, expected - 1)),
            Control::Drain if drain_deadline.is_none() => {
                drain_deadline = Some(now + options.drain_timeout_ms);
                // Nothing more will be fetched, so the creation burst is over.
                for message in projection.flush()? {
                    outbox.push(message, now);
                }
            }
            _ => {}
        }
        if outbox.is_empty() {
            if unacked {
                journal.ack()?;
            }
            if terminal {
                return Ok(stopped("terminal", outbox, expected - 1));
            }
            if drain_deadline.is_some() {
                return Ok(stopped("drained", outbox, expected - 1));
            }
            let events = journal.fetch()?;
            if events.is_empty() {
                clock.sleep_ms(options.poll_ms);
            }
            for event in &events {
                if event.sequence != expected {
                    return Err(format!(
                        "journal gap: expected sequence {expected}, received {}",
                        event.sequence
                    ));
                }
                expected += 1;
                if event.event_type == "simulation.stopped" {
                    terminal = true;
                    drain_deadline = Some(now + options.drain_timeout_ms);
                }
                for message in projection.apply(event)? {
                    outbox.push(message, now);
                }
            }
            // No flush here: a batch boundary can split the creation burst before the sides
            // arrive. `apply` flushes on the first event after the burst.
            for notice in projection.take_notices() {
                status(notice);
            }
            unacked = !events.is_empty();
        }
        outbox.pump(transport, now, &mut |delivery, message| {
            projection.track(delivery, message)
        })?;
        if now >= next_progress {
            next_progress = now + options.progress_ms;
            status(json!({
                "status": "progress",
                "pending": outbox.pending(),
                "queued": outbox.stats.queued,
                "transport_delivered": outbox.stats.transport_delivered,
                "coalesced": outbox.stats.coalesced,
                "retries": outbox.stats.retries,
                "last_sequence": expected - 1,
                "last_delivered_sim_time_ms": outbox.stats.last_delivered_sim_time_ms,
                "oldest_pending_ms": outbox.oldest_pending_ms(now),
                "stale": projection.stale_count(),
            }));
        }
        if let Some(deadline) = drain_deadline
            && now >= deadline
            && !outbox.is_empty()
        {
            return Ok(stopped("drain_timeout", outbox, expected - 1));
        }
        if !outbox.is_empty() {
            clock.sleep_ms(options.poll_ms);
        }
    }
}

/// Run a one-shot `--clear` or `--recreate` over the mapping's own markers through the outbox
/// (same pacing, ordering and retry rules as a run). A stop or cancel request ends it at once
/// and reports what was not sent. Returns the final `{"status":"stopped",...}` line.
#[allow(clippy::too_many_arguments)]
pub fn run_maintenance(
    mapping: &mut MarkerMapping,
    mode: Maintenance,
    outbox: &mut Outbox,
    transport: &mut dyn Transport,
    clock: &mut dyn Clock,
    options: SenderOptions,
    control: &mut dyn FnMut() -> Control,
    status: &mut dyn FnMut(Value),
) -> Result<Value, String> {
    let name = match mode {
        Maintenance::Clear => "clear",
        Maintenance::Recreate => "recreate",
    };
    let (messages, skipped) = mapping.maintenance(mode)?;
    let now = clock.now_ms();
    for message in messages {
        outbox.push(message, now);
    }
    status(
        json!({"status": "ready", "mode": name, "markers": outbox.pending(), "skipped": skipped}),
    );
    let mut next_progress = 0u64;
    let reason = loop {
        let now = clock.now_ms();
        if outbox.is_empty() {
            break "done";
        }
        if control() != Control::Run {
            break "cancelled";
        }
        outbox.pump(transport, now, &mut |delivery, message| {
            let state = match (mode, delivery) {
                (Maintenance::Clear, Delivery::Delivered) => MarkerState::Planned,
                (Maintenance::Recreate, Delivery::Sending) => MarkerState::Sent,
                (Maintenance::Recreate, Delivery::Delivered) => MarkerState::Confirmed,
                (Maintenance::Recreate, Delivery::Failed) => MarkerState::Planned,
                _ => return Ok(()),
            };
            mapping.set(&message.entity, state)
        })?;
        if now >= next_progress {
            next_progress = now + options.progress_ms;
            status(json!({
                "status": "progress",
                "mode": name,
                "pending": outbox.pending(),
                "transport_delivered": outbox.stats.transport_delivered,
                "retries": outbox.stats.retries,
                "oldest_pending_ms": outbox.oldest_pending_ms(now),
            }));
        }
        if !outbox.is_empty() {
            clock.sleep_ms(options.poll_ms);
        }
    };
    Ok(json!({
        "status": "stopped",
        "mode": name,
        "reason": reason,
        "unsent": outbox.pending(),
        "transport_delivered": outbox.stats.transport_delivered,
        "skipped": skipped.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geography::GeoGrid;
    const SOURCE: &str = "11223344556677889900aabbccddeeff";
    fn square() -> Grid {
        Grid::Square(GeoGrid::new(43.967594, -66.090628, 100.0).unwrap())
    }
    fn event(seq: u64, id: &str, kind: &str, payload: Value) -> Event {
        Event {
            simulation_id: "sim".into(),
            entity_id: Some(id.into()),
            event_type: kind.into(),
            simulation_time_ms: 0,
            sequence: seq,
            synthetic_exercise: true,
            payload,
        }
    }
    fn unit(id: &str, kind: &str, relationships: Value) -> Value {
        json!({"id":id,"kind":kind,"properties":{"team":"blue","x":1,"y":2},"relationships":relationships})
    }
    fn wire(m: &MarkerMessage) -> Value {
        r3akt_map_core::msgpack::to_json(&m.fields).unwrap()
    }

    #[test]
    fn destruction_moves_same_marker_500km_and_emits_a_located_x03_command() {
        let grid = GeoGrid::new(43.967594, -66.090628, 100.0).unwrap();
        let mut projection =
            MarkerProjection::new(Grid::Square(grid), SOURCE.into(), false).unwrap();
        let created = event(
            1,
            "blue-0",
            "entity.created",
            unit("blue-0", "GroundUnit", json!({})),
        );
        assert!(projection.apply(&created).unwrap().is_empty());
        let original = projection.flush().unwrap().remove(0).marker_id;
        let created_ts = projection.markers["blue-0"].updated_ts_ms;
        let destroyed = event(2, "blue-0", "entity.destroyed", json!({"x":1,"y":2}));
        let moved = projection.apply(&destroyed).unwrap().remove(0);
        assert!(moved.boundary && projection.markers["blue-0"].updated_ts_ms > created_ts);
        let command = wire(&moved);
        assert_eq!(moved.marker_id, original);
        assert_eq!(
            command["9"][0]["command_type"],
            "mission.marker.position.patch"
        );
        let pos = command["9"][0]["args"].clone();
        let origin = Position::new(43.967594, -66.090628).unwrap();
        let removed =
            Position::new(pos["lat"].as_f64().unwrap(), pos["lon"].as_f64().unwrap()).unwrap();
        let (distance, _) = r3akt_map_core::sensor_geometry::distance_and_bearing(origin, removed);
        assert!((distance - 500_000.0).abs() < 0.1);
        let mecp = event(
            3,
            "blue-0",
            "exercise.mecp",
            json!({"x":1,"y":2,"content":"MECP/3/X03 SIMULATED unit destroyed"}),
        );
        let report = projection.apply(&mecp).unwrap().remove(0);
        let commands = r3akt_profile_rch::decode_commands(&report.fields).unwrap();
        assert_eq!(
            commands[0].command_type,
            "mission.registry.log_entry.upsert"
        );
        assert_eq!(
            commands[0].args["content"],
            "MECP/3/X03 SIMULATED unit destroyed"
        );
        let (lat, lon) = grid.cell_center(1, 2).unwrap();
        assert_eq!(commands[0].args["latitude"], lat);
        assert_eq!(commands[0].args["longitude"], lon);
    }

    #[test]
    fn markers_only_freezes_inactive_units_and_sends_no_logs_or_relocation() {
        let mut p = MarkerProjection::new(square(), SOURCE.into(), true).unwrap();
        let created = event(1, "b", "entity.created", unit("b", "AerialUnit", json!({})));
        p.apply(&created).unwrap();
        assert_eq!(p.flush().unwrap().len(), 1);
        let state = event(2, "b", "entity.state", json!({"operational_status":"NOP"}));
        assert!(p.apply(&state).unwrap().is_empty());
        let notice = p.take_notices();
        assert_eq!(notice[0]["status"], "stale");
        assert_eq!(notice[0]["reason"], "inactive");
        let before = p.positions()["b"];
        let moved = event(3, "b", "entity.position", json!({"x":5,"y":5}));
        assert!(p.apply(&moved).unwrap().is_empty());
        assert_eq!(p.positions()["b"], before);
        assert_eq!(p.frozen_moves(), 1);
        let destroyed = event(4, "b", "entity.destroyed", json!({}));
        assert!(p.apply(&destroyed).unwrap().is_empty());
        let log = event(5, "b", "exercise.mecp", json!({"x":1,"y":2}));
        assert!(p.apply(&log).unwrap().is_empty());
        assert!(p.take_notices().is_empty(), "stale is reported once");
    }

    #[test]
    fn all_five_unit_kinds_and_depots_get_markers_and_other_entities_do_not() {
        let mut p = MarkerProjection::new(square(), SOURCE.into(), true).unwrap();
        let mut seq = 0;
        let mut next = || {
            seq += 1;
            seq
        };
        for kind in kinds::UNIT_KINDS {
            let e = event(next(), kind, "entity.created", unit(kind, kind, json!({})));
            p.apply(&e).unwrap();
        }
        for (id, kind) in [
            ("red", "Group"),
            ("zone", "GameZone"),
            ("map", "Environment"),
        ] {
            let payload = json!({"id":id,"kind":kind,"properties":{"x":1,"y":1}});
            p.apply(&event(next(), id, "entity.created", payload))
                .unwrap();
        }
        let e = event(
            next(),
            "depot",
            "entity.created",
            unit("depot", "SupplyDepot", json!({})),
        );
        p.apply(&e).unwrap();
        let created = p.flush().unwrap();
        assert_eq!(created.len(), 6);
        let ids: BTreeSet<_> = created.iter().map(|m| m.marker_id.clone()).collect();
        assert_eq!(ids.len(), 6);
        for (entity, symbol, category) in [
            ("GroundUnit", "friendly", "nato"),
            ("ArmoredUnit", "friendly", "nato"),
            ("AerialUnit", "drone", "mobility"),
            ("LogisticsUnit", "vehicle", "mobility"),
            ("MedicalUnit", "medic", "medical"),
            ("depot", "infrastructure", "infrastructure"),
        ] {
            let m = created.iter().find(|m| m.entity == entity).unwrap();
            let args = &wire(m)["9"][0]["args"];
            assert_eq!(
                (args["marker_type"].as_str(), args["symbol"].as_str()),
                (Some(symbol), Some(symbol)),
                "{entity}"
            );
            assert_eq!(args["category"], category, "{entity}");
        }
        // A depot stock change keeps it live; its destruction freezes it once (markers only).
        let stock = event(next(), "depot", "entity.state", json!({"fuel": 3}));
        assert!(p.apply(&stock).unwrap().is_empty());
        assert!(p.take_notices().is_empty());
        let depot = event(next(), "depot", "entity.destroyed", json!({}));
        assert!(p.apply(&depot).unwrap().is_empty());
        assert_eq!(p.take_notices()[0]["reason"], "destroyed");
        // An unknown piece's movement is rejected visibly.
        let medic = event(
            next(),
            "MedicalUnit",
            "entity.position",
            json!({"x":2,"y":2}),
        );
        let moved = p.apply(&medic).unwrap();
        let medic_marker = &created.iter().find(|m| m.entity == "MedicalUnit").unwrap();
        assert_eq!(moved[0].marker_id, medic_marker.marker_id);
        let ghost = event(next(), "ghost", "entity.position", json!({"x":2,"y":2}));
        let err = p.apply(&ghost).unwrap_err();
        assert!(err.contains("movement before initial unit ghost"));
        let mut bad = event(
            next(),
            "MedicalUnit",
            "entity.position",
            json!({"x":3,"y":2}),
        );
        bad.synthetic_exercise = false;
        assert!(p.apply(&bad).is_err());
    }

    #[test]
    fn side_hostility_resolves_whatever_the_creation_order() {
        for side_first in [true, false] {
            let mut p = MarkerProjection::new(square(), SOURCE.into(), true).unwrap();
            let side = event(
                1,
                "side-n",
                "entity.created",
                json!({"id":"side-n","kind":"ForceSide","properties":{"hostility":"NEUTRL"}}),
            );
            let mut payload = unit("obs-0", "GroundUnit", json!({"side":["side-n"]}));
            payload["properties"]["team"] = json!("other");
            let u = event(2, "obs-0", "entity.created", payload);
            let order = if side_first { [&side, &u] } else { [&u, &side] };
            for e in order {
                assert!(p.apply(e).unwrap().is_empty());
            }
            let created = p.flush().unwrap();
            assert_eq!(wire(&created[0])["9"][0]["args"]["symbol"], "neutral");
        }
        let mut p = MarkerProjection::new(square(), SOURCE.into(), true).unwrap();
        let orphan = unit("u", "GroundUnit", json!({"side":["nowhere"]}));
        p.apply(&event(1, "u", "entity.created", orphan)).unwrap();
        assert!(p.flush().unwrap_err().contains("unknown side"));
    }

    #[test]
    fn reuses_existing_marker_for_initial_position() {
        let mut p = MarkerProjection::new(square(), SOURCE.into(), false).unwrap();
        p.reuse_existing(BTreeMap::from([(
            "blue-0".into(),
            "3965f7dbc69b4069adb55c69051f9455".into(),
        )]))
        .unwrap();
        let created = event(
            1,
            "blue-0",
            "entity.created",
            unit("blue-0", "GroundUnit", json!({})),
        );
        p.apply(&created).unwrap();
        let result = p.flush().unwrap().remove(0);
        let fields = wire(&result);
        assert_eq!(result.marker_id, "3965f7dbc69b4069adb55c69051f9455");
        assert_eq!(fields["9"][0]["command_type"], "mission.marker.patch");
        assert_eq!(fields["9"][0]["args"]["name"], "SIMBlue0");
        assert_eq!(
            fields["9"][1]["command_type"],
            "mission.marker.position.patch"
        );
        assert_eq!(
            fields["9"][1]["args"]["object_destination_hash"],
            result.marker_id
        );
    }

    #[test]
    fn uses_shared_marker_codec_and_keeps_the_marker_id_for_moves() {
        let mut p = MarkerProjection::new(square(), SOURCE.into(), false).unwrap();
        let created = event(
            1,
            "blue-0",
            "entity.created",
            unit("blue-0", "GroundUnit", json!({})),
        );
        p.apply(&created).unwrap();
        let out = p
            .apply(&event(2, "blue-0", "entity.position", json!({"x":2,"y":2})))
            .unwrap();
        let (created, moved) = (&out[0], &out[1]);
        let fields = wire(created);
        assert_eq!(fields["9"][0]["command_type"], "mission.marker.create");
        assert_eq!(fields["9"][0]["args"]["symbol"], "friendly");
        assert_eq!(
            fields["9"][0]["args"]["object_destination_hash"],
            created.marker_id
        );
        assert!(fields.get("3").is_some() && fields.get("13").is_some());
        let fields = wire(moved);
        assert_eq!(
            fields["9"][0]["command_type"],
            "mission.marker.position.patch"
        );
        assert_eq!(
            fields["9"][0]["args"]["object_destination_hash"],
            created.marker_id
        );
        assert_eq!(moved.marker_id, created.marker_id);
    }
}
