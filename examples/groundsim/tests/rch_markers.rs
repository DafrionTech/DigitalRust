//! RCH marker projection and delivery against real hybrid journals (offline: fake transport,
//! no daemon, no hub). Before the fix the first unsupported event was an `entity.position` of a
//! non-`GroundUnit` piece ("movement before initial unit").
use digitalrust_simulation::{Event, Lifecycle, Publisher};
use digitalrust_simulation_fabric::{Fabric, Observer};
use groundsim::{
    doctrine::TeamBehaviour,
    experiment::{build_experiment_with, load_experiment},
    experiment_manager::{self as manager, Providers, prepare_profile},
    geography::{GeoGrid, Grid, HexGrid},
    hybrid::GroundHybridCoordinator,
    kinds,
    rch::{
        Clock, Control, Maintenance, MappingScope, MarkerMapping, MarkerMessage, MarkerProjection,
        MarkerState, MessageKind, Outbox, SenderOptions, Transport, run_maintenance, run_sender,
    },
};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex},
};

const SOURCE: &str = "11223344556677889900aabbccddeeff";
const HUB: &str = "ffeeddccbbaa00998877665544332211";

#[derive(Clone, Copy, Debug)]
enum Case {
    /// Legacy experiment A, legacy square projection and full legacy behaviour.
    Legacy,
    /// experiments/templates/experiment_a_baseline.json with the SimManager 2.1 preset.
    Template21,
    /// Experiment I (symmetric mixed roster).
    ExperimentI,
}

fn coordinator<P: Publisher>(
    case: Case,
    publisher: P,
) -> GroundHybridCoordinator<TeamBehaviour, P> {
    let providers = Providers {
        red: "mlp3".into(),
        blue: "mlp2".into(),
    };
    match case {
        Case::Template21 => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let run = prepare_profile(
                &root,
                &root.join("experiments/templates/experiment_a_baseline.json"),
                &Default::default(),
                true,
            )
            .unwrap();
            manager::coordinator(&run, &providers, publisher, false).unwrap()
        }
        Case::Legacy | Case::ExperimentI => {
            let name = if matches!(case, Case::Legacy) {
                "a"
            } else {
                "i"
            };
            let (config, ext) = load_experiment(name).unwrap();
            build_experiment_with(config, &ext, providers.behaviour().unwrap(), publisher).unwrap()
        }
    }
}

fn grid<P: Publisher>(case: Case, coord: &GroundHybridCoordinator<TeamBehaviour, P>) -> Grid {
    if matches!(case, Case::Legacy) {
        return Grid::Square(GeoGrid::new(43.967594, -66.090628, 100.0).unwrap());
    }
    let env = coord
        .simulation
        .world
        .entities
        .values()
        .find(|e| e.kind == "Environment")
        .unwrap();
    let size = |k: &str| env.properties[k].as_i64().unwrap();
    Grid::Hex(HexGrid::new(43.967594, -66.090628, 100.0, size("width"), size("height")).unwrap())
}

/// Decoded hub view of one delivered message.
#[derive(Debug, Clone)]
struct Arrival {
    at: u64,
    marker: String,
    command: String,
    lat: f64,
    lon: f64,
    sim_ms: u64,
}
fn decode(m: &MarkerMessage, at: u64) -> Option<Arrival> {
    if matches!(m.kind, MessageKind::Log | MessageKind::Delete) {
        return None;
    }
    let fields = r3akt_map_core::msgpack::to_json(&m.fields).unwrap();
    let cmds = fields["9"].as_array().unwrap();
    let located = cmds
        .iter()
        .find(|c| c["args"]["lat"].is_number())
        .expect("marker command with a position");
    Some(Arrival {
        at,
        marker: m.marker_id.clone(),
        command: cmds[0]["command_type"].as_str().unwrap().to_owned(),
        lat: located["args"]["lat"].as_f64().unwrap(),
        lon: located["args"]["lon"].as_f64().unwrap(),
        sim_ms: m.sim_time_ms,
    })
}

/// Last position per marker as the hub would hold it after applying arrivals in order.
fn hub_state(arrivals: &[Arrival]) -> BTreeMap<String, (f64, f64)> {
    let mut sorted = arrivals.to_vec();
    sorted.sort_by_key(|a| a.at);
    let mut state = BTreeMap::new();
    for a in sorted {
        state.insert(a.marker, (a.lat, a.lon));
    }
    state
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

/// Behaviour of one simulated transport attempt.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fate {
    Deliver,
    /// Definitive failure receipt; the hub never got it.
    Fail,
    /// The hub got it but the receipt never comes back (forces a duplicate on retry).
    LoseReceipt,
    /// Neither hub nor receipt.
    Drop,
    /// The send call times out (outcome unknown, no handle) but the hub got it.
    TimeoutDelivered,
    /// The send call times out and the hub never got it.
    TimeoutLost,
    /// The daemon rejects the request (invalid or unauthorized): fatal.
    Reject,
}

type Plan = Box<dyn FnMut(&MarkerMessage, u32) -> (Fate, u64)>;

/// Fake transport on a virtual clock: per-attempt fate and delay, recording hub arrivals.
struct Fake {
    clock: Rc<Cell<u64>>,
    plan: Plan,
    pending: BTreeMap<String, (u64, Fate)>,
    hub: Rc<RefCell<Vec<Arrival>>>,
    sends: u64,
    /// Every send call: (marker ID, command ID, kind, attempt).
    log: Vec<(String, String, groundsim::rch::MessageKind, u32)>,
}
impl Fake {
    fn new(clock: Rc<Cell<u64>>, plan: Plan) -> Self {
        Self {
            clock,
            plan,
            pending: BTreeMap::new(),
            hub: Rc::default(),
            sends: 0,
            log: Vec::new(),
        }
    }
}
impl Transport for Fake {
    fn send(&mut self, m: &MarkerMessage, attempt: u32) -> Result<Option<String>, String> {
        let (fate, delay) = (self.plan)(m, attempt);
        self.log
            .push((m.marker_id.clone(), m.command_id.clone(), m.kind, attempt));
        if fate == Fate::Reject {
            return Err(
                "Fabric daemon rejected a marker send (Validation SDK_VALIDATION_INVALID_ARGUMENT)"
                    .into(),
            );
        }
        let ready = self.clock.get() + delay;
        if matches!(
            fate,
            Fate::Deliver | Fate::LoseReceipt | Fate::TimeoutDelivered
        ) {
            self.hub.borrow_mut().extend(decode(m, ready));
        }
        if matches!(fate, Fate::TimeoutDelivered | Fate::TimeoutLost) {
            return Ok(None);
        }
        self.sends += 1;
        let handle = format!("h{}", self.sends);
        self.pending.insert(handle.clone(), (ready, fate));
        Ok(Some(handle))
    }
    fn poll(&mut self, handle: &str) -> Result<Option<bool>, String> {
        let (ready, fate) = self.pending[handle];
        Ok(match fate {
            _ if self.clock.get() < ready => None,
            Fate::Deliver => Some(true),
            Fate::Fail => Some(false),
            _ => None,
        })
    }
}

struct VirtualClock(Rc<Cell<u64>>);
impl Clock for VirtualClock {
    fn now_ms(&mut self) -> u64 {
        self.0.get()
    }
    fn sleep_ms(&mut self, ms: u64) {
        self.0.set(self.0.get() + ms);
    }
}

/// Journal with broker semantics (same batch until acknowledged, at most 128 events) whose
/// events become visible when the director would have produced them.
struct FakeJournal {
    events: Vec<Event>,
    produced_ms: Vec<u64>,
    clock: Rc<Cell<u64>>,
    acked: usize,
    fetched: usize,
    max_batch: usize,
}
impl FakeJournal {
    fn new(recorded: &Recorded, period_ms: u64, clock: Rc<Cell<u64>>) -> Self {
        Self {
            produced_ms: recorded
                .events
                .iter()
                .map(|e| e.simulation_time_ms / recorded.tick_ms * period_ms)
                .collect(),
            events: recorded.events.clone(),
            clock,
            acked: 0,
            fetched: 0,
            max_batch: 128,
        }
    }
}
impl groundsim::rch::Journal for FakeJournal {
    fn fetch(&mut self) -> Result<Vec<Event>, String> {
        let now = self.clock.get();
        let end = (self.acked..self.events.len())
            .take(self.max_batch)
            .take_while(|&i| self.produced_ms[i] <= now)
            .last()
            .map_or(self.acked, |i| i + 1);
        self.fetched = end;
        Ok(self.events[self.acked..end].to_vec())
    }
    fn ack(&mut self) -> Result<(), String> {
        self.acked = self.fetched;
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Event>>>);
impl Publisher for Recorder {
    fn publish(&mut self, event: &Event) -> Result<(), String> {
        self.0.lock().unwrap().push(event.clone());
        Ok(())
    }
}

struct Recorded {
    events: Vec<Event>,
    tick_ms: u64,
    grid: Grid,
    /// Final cell of every alive unit.
    alive_cells: BTreeMap<String, (i64, i64)>,
    units: usize,
}

fn record(case: Case) -> Recorded {
    let recorder = Recorder::default();
    let mut coord = coordinator(case, recorder.clone());
    let grid = grid(case, &coord);
    coord.start().unwrap();
    while coord.simulation.world.tick < coord.config.duration_ticks
        && coord.lifecycle() != Lifecycle::Stopped
    {
        coord.step().unwrap();
    }
    if coord.lifecycle() != Lifecycle::Stopped {
        coord.simulation.stop().unwrap();
    }
    let world = &coord.simulation.world;
    let cell = |e: &digitalrust_simulation::Entity| {
        (
            e.properties["x"].as_i64().unwrap(),
            e.properties["y"].as_i64().unwrap(),
        )
    };
    Recorded {
        events: recorder.0.lock().unwrap().clone(),
        tick_ms: coord.config.tick_ms,
        grid,
        alive_cells: world
            .entities
            .values()
            .filter(|e| kinds::alive(e))
            .map(|e| (e.id.clone(), cell(e)))
            .collect(),
        units: world
            .entities
            .values()
            .filter(|e| kinds::is_unit_kind(&e.kind) || e.kind == "SupplyDepot")
            .count(),
    }
}

fn projection(grid: Grid, legacy: bool) -> MarkerProjection {
    MarkerProjection::new(grid, SOURCE.into(), !legacy).unwrap()
}

fn options() -> SenderOptions {
    SenderOptions {
        drain_timeout_ms: 30_000,
        progress_ms: 1_000,
        poll_ms: 10,
    }
}

/// Marker ID per entity from the projection's own view (positions are keyed by entity).
fn entity_markers(p: &MarkerProjection) -> BTreeMap<String, String> {
    p.mapping()
        .map(|m| {
            m.entries()
                .iter()
                .map(|(k, v)| (k.clone(), v.marker.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn assert_hub_matches_world(rec: &Recorded, hub: &[Arrival], p: &MarkerProjection) {
    let ids = entity_markers(p);
    let state = hub_state(hub);
    assert_eq!(
        ids.len(),
        rec.units,
        "one marker per unit and depot in the roster"
    );
    for (entity, (x, y)) in &rec.alive_cells {
        let expected = rec.grid.cell_center(*x, *y).unwrap();
        assert!(
            close(state[&ids[entity]], expected),
            "{entity} final position"
        );
    }
}

/// Per marker: the first arrival is the creation and sim time never goes backwards.
fn assert_per_marker_order(hub: &[Arrival]) {
    let mut sorted = hub.to_vec();
    sorted.sort_by_key(|a| a.at);
    let mut last: BTreeMap<&str, u64> = BTreeMap::new();
    for a in &sorted {
        match last.get(a.marker.as_str()) {
            None => assert!(
                a.command == "mission.marker.create" || a.command == "mission.marker.patch",
                "first message for {} is {}",
                a.marker,
                a.command
            ),
            Some(prev) => assert!(a.sim_ms >= *prev, "marker {} went back in time", a.marker),
        }
        last.insert(&a.marker, a.sim_ms);
    }
}

#[test]
fn mixed_roster_markers_follow_the_authoritative_world_each_tick() {
    for case in [Case::Legacy, Case::Template21, Case::ExperimentI] {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("exercise.sqlite");
        // Subscribed before the simulation starts, as the supervisor arms it.
        let mut observer = Observer::open(&journal, "rch-test", "rch-test").unwrap();
        let fabric = Fabric::open(&journal, "rch-test".into(), false).unwrap();
        let mut coord = coordinator(case, fabric);
        let grid = grid(case, &coord);
        let legacy = matches!(case, Case::Legacy);
        let mut p = projection(grid, legacy);
        let mapping = MarkerMapping::open(
            dir.path().join("markers.json"),
            MappingScope {
                exercise: "rch-test".into(),
                hub: HUB.into(),
                source: SOURCE.into(),
            },
            false,
        )
        .unwrap();
        p.use_mapping(mapping);
        let clock = Rc::new(Cell::new(0));
        let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 0)));
        let mut outbox = Outbox::new(0);
        let mut expected = 1;
        coord.start().unwrap();
        let units = coord
            .simulation
            .world
            .entities
            .values()
            .filter(|e| kinds::is_unit_kind(&e.kind) || e.kind == "SupplyDepot")
            .count();
        let mut ticks = 0;
        loop {
            // Drain every committed event of this tick (a fetch returns at most 128).
            let mut batch = Vec::new();
            loop {
                let more = observer.fetch().unwrap();
                if more.is_empty() {
                    break;
                }
                batch.extend(more);
            }
            for e in &batch {
                assert_eq!(e.sequence, expected);
                expected += 1;
                for m in p.apply(e).unwrap_or_else(|err| panic!("{case:?}: {err}")) {
                    outbox.push(m, 0);
                }
            }
            for m in p.flush().unwrap() {
                outbox.push(m, 0);
            }
            while !outbox.is_empty() {
                outbox
                    .pump(&mut transport, clock.get(), &mut |d, m| p.track(d, m))
                    .unwrap();
            }
            // Same tick: every alive piece's marker sits on the centre of its world cell.
            let ids = entity_markers(&p);
            assert_eq!(ids.len(), units, "{case:?}: roster");
            let hub = hub_state(&transport.hub.borrow());
            for e in coord.simulation.world.entities.values() {
                if kinds::alive(e) {
                    let cell = grid
                        .cell_center(
                            e.properties["x"].as_i64().unwrap(),
                            e.properties["y"].as_i64().unwrap(),
                        )
                        .unwrap();
                    assert!(
                        close(hub[&ids[&e.id]], cell),
                        "{case:?} tick {}: {} off its cell",
                        coord.simulation.world.tick,
                        e.id
                    );
                }
            }
            if coord.lifecycle() == Lifecycle::Stopped
                || coord.simulation.world.tick >= coord.config.duration_ticks
            {
                break;
            }
            coord.step().unwrap();
            ticks += 1;
        }
        let kinds_seen: std::collections::BTreeSet<_> = coord
            .simulation
            .world
            .entities
            .values()
            .filter(|e| kinds::is_unit_kind(&e.kind))
            .map(|e| e.kind.clone())
            .collect();
        eprintln!("{case:?}: {units} unit and depot markers, kinds {kinds_seen:?}, {ticks} ticks");
        assert!(kinds_seen.len() >= 3, "{case:?}: mixed roster");
        assert!(ticks > 0);
        assert!(
            p.mapping()
                .unwrap()
                .entries()
                .values()
                .all(|e| e.state == MarkerState::Confirmed)
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    rec: &Recorded,
    period_ms: u64,
    p: &mut MarkerProjection,
    outbox: &mut Outbox,
    transport: &mut Fake,
    clock: &Rc<Cell<u64>>,
    control: &mut dyn FnMut() -> Control,
    progress: &mut Vec<Value>,
) -> (Result<Value, String>, FakeJournal) {
    let mut journal = FakeJournal::new(rec, period_ms, clock.clone());
    let result = run_sender(
        &mut journal,
        p,
        outbox,
        transport,
        &mut VirtualClock(clock.clone()),
        options(),
        control,
        &mut |line| progress.push(line),
    );
    (result, journal)
}

fn mapped(dir: &Path, grid: Grid, reuse: bool) -> Result<MarkerProjection, String> {
    let mut p = projection(grid, false);
    p.use_mapping(MarkerMapping::open(
        dir.join("markers.json"),
        MappingScope {
            exercise: "rch-test".into(),
            hub: HUB.into(),
            source: SOURCE.into(),
        },
        reuse,
    )?);
    Ok(p)
}

#[test]
fn delayed_dropped_duplicated_and_reordered_receipts_keep_per_marker_order() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    outbox.receipt_timeout_ms = 500;
    outbox.retry_delay_ms = 50;
    let mut n = 0u64;
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(move |_, attempt| {
            n += 1;
            // Varying delays reorder receipts across markers; some attempts fail, lose their
            // receipt (duplicate at the hub after retry) or vanish; the last attempt delivers.
            let delay = 20 + (n * 37) % 300;
            let fate = match (attempt, n % 7) {
                (3, _) => Fate::Deliver,
                (_, 1) => Fate::Fail,
                (_, 2) => Fate::LoseReceipt,
                (_, 3) => Fate::Drop,
                _ => Fate::Deliver,
            };
            (fate, delay)
        }),
    );
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(stopped["reason"], "terminal");
    assert_eq!(stopped["unsent"], 0);
    assert_eq!(journal.acked, rec.events.len());
    let hub = transport.hub.borrow();
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);
    let creates = hub
        .iter()
        .filter(|a| a.command == "mission.marker.create")
        .count();
    assert!(
        creates > rec.units,
        "lost receipts produced duplicate creates at the hub"
    );
    let distinct: std::collections::BTreeSet<_> = hub.iter().map(|a| a.marker.clone()).collect();
    assert_eq!(
        distinct.len(),
        rec.units,
        "retries never mint new marker IDs"
    );
    assert!(outbox.stats.retries > 0);
}

#[test]
fn failed_create_is_retried_before_the_same_markers_move() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(|m, attempt| {
            let first_create = m.kind == groundsim::rch::MessageKind::Create && attempt == 1;
            (
                if first_create {
                    Fate::Fail
                } else {
                    Fate::Deliver
                },
                5,
            )
        }),
    );
    let mut lines = Vec::new();
    let (result, _) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert_eq!(result.unwrap()["unsent"], 0);
    let hub = transport.hub.borrow();
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);
}

/// Command IDs sent per (marker, kind=create), across all attempts.
fn create_commands(t: &Fake) -> BTreeMap<String, std::collections::BTreeSet<String>> {
    let mut out: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
    for (marker, command, kind, _) in &t.log {
        if *kind == groundsim::rch::MessageKind::Create {
            out.entry(marker.clone())
                .or_default()
                .insert(command.clone());
        }
    }
    out
}

#[test]
fn send_timeout_that_was_delivered_is_resolved_without_a_new_marker() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut n = 0u64;
    // Every third first attempt times out at the daemon but reached the hub (live run, move 5).
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(move |_, attempt| {
            n += 1;
            let fate = if attempt == 1 && n.is_multiple_of(3) {
                Fate::TimeoutDelivered
            } else {
                Fate::Deliver
            };
            (fate, 5)
        }),
    );
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(stopped["reason"], "terminal");
    assert_eq!(stopped["unsent"], 0);
    assert_eq!(journal.acked, rec.events.len());
    assert!(outbox.stats.retries > 0);
    let creates = create_commands(&transport);
    assert_eq!(creates.len(), rec.units, "no create under a new marker ID");
    assert!(
        creates.values().all(|c| c.len() == 1),
        "resends reuse the command ID"
    );
    let hub = transport.hub.borrow();
    let distinct: std::collections::BTreeSet<_> = hub.iter().map(|a| a.marker.clone()).collect();
    assert_eq!(distinct.len(), rec.units);
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);
    let entries = p.mapping().unwrap().entries();
    assert!(entries.values().all(|e| e.state == MarkerState::Confirmed));
}

#[test]
fn send_timeout_that_was_lost_is_resent_with_the_same_command_id() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(|_, attempt| {
            (
                if attempt == 1 {
                    Fate::TimeoutLost
                } else {
                    Fate::Deliver
                },
                5,
            )
        }),
    );
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert_eq!(result.unwrap()["unsent"], 0);
    assert_eq!(journal.acked, rec.events.len());
    // Each message: attempt 1 (lost) then attempt 2 with the same command ID.
    let mut attempts: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for (_, command, _, attempt) in &transport.log {
        attempts.entry(command).or_default().push(*attempt);
    }
    assert!(attempts.values().all(|a| a == &[1, 2]), "{attempts:?}");
    let hub = transport.hub.borrow();
    let created = hub
        .iter()
        .filter(|a| a.command == "mission.marker.create")
        .count();
    assert_eq!(created, rec.units, "lost sends produce no duplicate");
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);
}

#[test]
fn daemon_rejection_fails_closed_and_exhausted_timeouts_fail_clearly() {
    let rec = record(Case::ExperimentI);
    for (fate, expected) in [
        (Fate::Reject, "rejected a marker send"),
        (Fate::TimeoutLost, "failed delivery after 3 attempts"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let clock = Rc::new(Cell::new(0));
        let mut p = mapped(dir.path(), rec.grid, false).unwrap();
        let mut outbox = Outbox::new(0);
        let mut transport = Fake::new(clock.clone(), Box::new(move |_, _| (fate, 5)));
        let mut lines = Vec::new();
        let (result, journal) = run(
            &rec,
            450,
            &mut p,
            &mut outbox,
            &mut transport,
            &clock,
            &mut || Control::Run,
            &mut lines,
        );
        let err = result.unwrap_err();
        assert!(err.contains(expected), "{err}");
        assert_eq!(journal.acked, 0, "nothing acknowledged");
        assert!(transport.hub.borrow().is_empty());
        drop(p);
        // An unknown create outcome (sent, never confirmed) refuses silent reuse.
        let reuse = mapped(dir.path(), rec.grid, true).err().unwrap();
        assert!(reuse.contains("unknown outcome"), "{reuse}");
    }
}

#[test]
fn restart_after_partial_batch_reuses_ids_only_on_explicit_compatible_reset() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    outbox.max_in_flight = 1;
    outbox.retry_delay_ms = 0;
    // The fifth create always fails definitively: the run fails closed mid-batch.
    let mut creates = 0;
    let mut doomed = String::new();
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(move |m, _| {
            if m.kind == groundsim::rch::MessageKind::Create && doomed.is_empty() {
                creates += 1;
                if creates == 5 {
                    doomed = m.marker_id.clone();
                }
            }
            (
                if m.marker_id == doomed {
                    Fate::Fail
                } else {
                    Fate::Deliver
                },
                5,
            )
        }),
    );
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert!(
        result
            .unwrap_err()
            .contains("failed delivery after 3 attempts")
    );
    assert_eq!(journal.acked, 0, "the partial batch is not acknowledged");
    let first: BTreeMap<_, _> = p.mapping().unwrap().entries().clone();
    let confirmed = first
        .values()
        .filter(|e| e.state == MarkerState::Confirmed)
        .count();
    assert_eq!(confirmed, 4);
    assert!(first.values().all(|e| e.state != MarkerState::Sent));
    drop(p);

    // No silent reuse, no reuse across hubs.
    assert!(
        mapped(dir.path(), rec.grid, false)
            .err()
            .unwrap()
            .contains("already exists")
    );
    let other_hub = MarkerMapping::open(
        dir.path().join("markers.json"),
        MappingScope {
            exercise: "rch-test".into(),
            hub: SOURCE.into(),
            source: SOURCE.into(),
        },
        true,
    );
    assert!(other_hub.err().unwrap().contains("another exercise"));

    // Explicit reset: same IDs; confirmed markers get a patch, the rest a create.
    let mut p = mapped(dir.path(), rec.grid, true).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let (result, _) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert_eq!(result.unwrap()["reason"], "terminal");
    let second = p.mapping().unwrap().entries();
    assert_eq!(
        first
            .iter()
            .map(|(k, v)| (k, &v.marker))
            .collect::<Vec<_>>(),
        second
            .iter()
            .map(|(k, v)| (k, &v.marker))
            .collect::<Vec<_>>()
    );
    let hub = transport.hub.borrow();
    let patched = hub
        .iter()
        .filter(|a| a.command == "mission.marker.patch")
        .count();
    let created = hub
        .iter()
        .filter(|a| a.command == "mission.marker.create")
        .count();
    assert_eq!((patched, created), (4, rec.units - 4));
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);
}

#[test]
fn ambiguous_create_outcome_fails_closed_on_recovery() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::LoseReceipt, 5)));
    let mut calls = 0;
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || {
            calls += 1;
            if calls > 20 {
                Control::Cancel
            } else {
                Control::Run
            }
        },
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(stopped["reason"], "cancelled");
    assert!(stopped["unsent"].as_u64().unwrap() > 0);
    assert_eq!(journal.acked, 0);
    drop(p);
    let err = mapped(dir.path(), rec.grid, true).err().unwrap();
    assert!(err.contains("unknown outcome"), "{err}");
}

#[test]
fn missing_stop_drains_on_request_or_reports_unsent_on_timeout() {
    let mut rec = record(Case::ExperimentI);
    let stop = rec
        .events
        .iter()
        .position(|e| e.event_type == "simulation.stopped")
        .unwrap();
    rec.events.truncate(stop);
    // Without a terminal event the supervisor's stop request drains and exits.
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let end = rec.events.last().unwrap().simulation_time_ms / rec.tick_ms * 450 + 1_000;
    let c = clock.clone();
    let mut lines = Vec::new();
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || {
            if c.get() > end {
                Control::Drain
            } else {
                Control::Run
            }
        },
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(stopped["reason"], "drained");
    assert_eq!(stopped["unsent"], 0);
    assert_eq!(journal.acked, rec.events.len());
    assert!(lines.iter().any(|l| l["status"] == "progress"));

    // Receipts that never come back: the bounded drain reports what was not sent.
    let dir = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Drop, 5)));
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Drain,
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(
        stopped["reason"], "drained",
        "nothing fetched after the request"
    );
    assert_eq!(journal.acked, 0);
    let mut p = projection(rec.grid, false);
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Drop, 5)));
    let mut calls = 0;
    let (result, journal) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || {
            calls += 1;
            if calls > 3 {
                Control::Drain
            } else {
                Control::Run
            }
        },
        &mut lines,
    );
    let stopped = result.unwrap();
    assert_eq!(stopped["reason"], "drain_timeout");
    assert!(stopped["unsent"].as_u64().unwrap() > 0);
    assert_eq!(journal.acked, 0, "uncovered events are never acknowledged");
}

/// Live failure: the sender, started before the director, fetched part of the creation burst
/// (unit creates precede the ForceSide entities) and flushed at the batch boundary: "unit blue-1
/// references unknown side side-blue". Three-event batches split the burst many times.
#[test]
fn creation_burst_split_across_fetches_waits_for_the_sides() {
    let mut rec = record(Case::Template21);
    let created: Vec<(u64, String)> = rec
        .events
        .iter()
        .filter(|e| e.event_type == "entity.created")
        .map(|e| (e.sequence, e.payload["kind"].as_str().unwrap().to_owned()))
        .collect();
    let first_side = created.iter().position(|(_, k)| k == "ForceSide").unwrap();
    let units_before_sides = created[..first_side]
        .iter()
        .filter(|(_, k)| kinds::is_unit_kind(k))
        .count();
    assert!(
        units_before_sides > 3,
        "units are created before their sides"
    );
    let send = |rec: &Recorded, p: &mut MarkerProjection, transport: &mut Fake| {
        let clock = transport.clock.clone();
        let mut journal = FakeJournal::new(rec, 450, clock.clone());
        journal.max_batch = 3;
        run_sender(
            &mut journal,
            p,
            &mut Outbox::new(0),
            transport,
            &mut VirtualClock(clock),
            options(),
            &mut || Control::Run,
            &mut |_| {},
        )
    };
    let dir = tempfile::tempdir().unwrap();
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut transport = Fake::new(Rc::default(), Box::new(|_, _| (Fate::Deliver, 5)));
    let stopped = send(&rec, &mut p, &mut transport).unwrap();
    assert_eq!(stopped["reason"], "terminal");
    assert_eq!(stopped["unsent"], 0);
    let hub = transport.hub.borrow();
    assert_per_marker_order(&hub);
    assert_hub_matches_world(&rec, &hub, &p);

    // Once the burst is over a genuinely unknown side still fails closed.
    let side = created[first_side].0;
    let event = rec.events.iter_mut().find(|e| e.sequence == side).unwrap();
    event.entity_id = Some("side-elsewhere".into());
    event.payload["id"] = "side-elsewhere".into();
    let mut p = projection(rec.grid, false);
    let mut transport = Fake::new(Rc::default(), Box::new(|_, _| (Fate::Deliver, 5)));
    let err = send(&rec, &mut p, &mut transport).unwrap_err();
    assert!(err.contains("unknown side"), "{err}");
}

#[test]
fn journal_gap_is_rejected() {
    let mut rec = record(Case::ExperimentI);
    rec.events.remove(40);
    let clock = Rc::new(Cell::new(0));
    let mut p = projection(rec.grid, false);
    let mut outbox = Outbox::new(0);
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let mut lines = Vec::new();
    let (result, _) = run(
        &rec,
        450,
        &mut p,
        &mut outbox,
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert!(result.unwrap_err().contains("journal gap"));
}

/// Backlog and pending age with a fake transport (receipt latency per message, four in flight).
/// Reported, not asserted against a target: no live transport was measured.
#[test]
fn backlog_and_pending_age_at_450_and_60_ms_ticks() {
    let rec = record(Case::ExperimentI);
    let last_produced =
        |period: u64| rec.events.last().unwrap().simulation_time_ms / rec.tick_ms * period;
    for latency in [50, 250] {
        for period in [450, 60] {
            let clock = Rc::new(Cell::new(0));
            let mut p = projection(rec.grid, false);
            let mut outbox = Outbox::new(0);
            let mut transport = Fake::new(
                clock.clone(),
                Box::new(move |_, _| (Fate::Deliver, latency)),
            );
            let mut lines = Vec::new();
            let (result, journal) = run(
                &rec,
                period,
                &mut p,
                &mut outbox,
                &mut transport,
                &clock,
                &mut || Control::Run,
                &mut lines,
            );
            let stopped = result.unwrap();
            assert_eq!(stopped["unsent"], 0);
            let produced: BTreeMap<u64, u64> = rec
                .events
                .iter()
                .zip(&journal.produced_ms)
                .map(|(e, t)| (e.simulation_time_ms, *t))
                .collect();
            let hub = transport.hub.borrow();
            let lags: Vec<u64> = hub
                .iter()
                .map(|a| a.at.saturating_sub(produced[&a.sim_ms]))
                .collect();
            let max_lag = lags.iter().max().copied().unwrap_or(0);
            let mean_lag = lags.iter().sum::<u64>() / lags.len().max(1) as u64;
            let max_pending = lines
                .iter()
                .filter_map(|l| l["pending"].as_u64())
                .max()
                .unwrap_or(0);
            let max_age = lines
                .iter()
                .filter_map(|l| l["oldest_pending_ms"].as_u64())
                .max()
                .unwrap_or(0);
            eprintln!(
                "BACKLOG latency={latency}ms tick={period}ms: events={} delivered={} coalesced={} max_pending={max_pending} max_oldest_pending_ms={max_age} lag_mean_ms={mean_lag} lag_max_ms={max_lag} drain_after_last_event_ms={}",
                rec.events.len(),
                outbox.stats.transport_delivered,
                outbox.stats.coalesced,
                clock.get().saturating_sub(last_produced(period)),
            );
        }
    }
}

#[test]
fn sender_preview_reports_the_footprint_and_rejects_invalid_boards_as_json() {
    let sender = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_rch_marker_sender"))
            .args(args)
            .output()
            .unwrap();
        let line: Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code(), line)
    };
    let common = ["tcp://127.0.0.1:1", SOURCE, HUB];
    let mut ok = vec![
        "--preview",
        "--hex",
        "odd-r:60x43",
        "--broker-scope",
        "run-1",
    ];
    ok.extend(["j.sqlite", "43.96", "-66.09", "100"]);
    ok.extend(common);
    let (code, line) = sender(&ok);
    assert_eq!(code, Some(0));
    assert_eq!(line["status"], "preview");
    assert_eq!(line["corners"].as_array().unwrap().len(), 5);
    let mut too_big = vec!["--preview", "--hex", "odd-r:60x43", "j.sqlite", "run-1"];
    too_big.extend(["43.96", "-66.09", "1000"]);
    too_big.extend(common);
    let (code, line) = sender(&too_big);
    assert_eq!(code, Some(1));
    assert_eq!(line["status"], "failed");
    let mut bad_scope = vec![
        "--preview",
        "--hex",
        "odd-r:60x43",
        "--broker-scope",
        "bad:scope",
    ];
    bad_scope.extend(["j.sqlite", "43.96", "-66.09", "100"]);
    bad_scope.extend(common);
    assert_eq!(sender(&bad_scope).1["status"], "failed");
}

fn maintain(
    path: &Path,
    mode: Maintenance,
    transport: &mut Fake,
    clock: &Rc<Cell<u64>>,
) -> (Result<Value, String>, Vec<Value>) {
    let mut mapping = MarkerMapping::load(path.to_owned(), HUB, SOURCE).unwrap();
    let mut lines = Vec::new();
    let mut outbox = Outbox::new(1_500);
    let result = run_maintenance(
        &mut mapping,
        mode,
        &mut outbox,
        transport,
        &mut VirtualClock(clock.clone()),
        options(),
        &mut || Control::Run,
        &mut |line| lines.push(line),
    );
    (result, lines)
}

fn states(path: &Path) -> BTreeMap<String, MarkerState> {
    let mapping = MarkerMapping::load(path.to_owned(), HUB, SOURCE).unwrap();
    mapping
        .entries()
        .iter()
        .map(|(k, v)| (k.clone(), v.state))
        .collect()
}

#[test]
fn clear_and_recreate_touch_only_mapped_markers_and_keep_ids_and_last_positions() {
    let rec = record(Case::ExperimentI);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("markers.json");
    let clock = Rc::new(Cell::new(0));
    let mut p = mapped(dir.path(), rec.grid, false).unwrap();
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let mut lines = Vec::new();
    let (result, _) = run(
        &rec,
        450,
        &mut p,
        &mut Outbox::new(0),
        &mut transport,
        &clock,
        &mut || Control::Run,
        &mut lines,
    );
    assert_eq!(result.unwrap()["reason"], "terminal");
    // The mapping keeps each marker's last delivered position (what the hub holds).
    let hub = hub_state(&transport.hub.borrow());
    let first = p.mapping().unwrap().entries().clone();
    drop(p);
    for entry in first.values() {
        let r = entry.record.as_ref().expect("stored marker");
        assert!(close(hub[&entry.marker], (r.lat, r.lon)));
    }
    // One marker was already cleared: it is neither deleted again nor touched by clear.
    let kept = first.keys().next().unwrap().clone();
    MarkerMapping::load(path.clone(), HUB, SOURCE)
        .unwrap()
        .set(&kept, MarkerState::Planned)
        .unwrap();

    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let (result, lines) = maintain(&path, Maintenance::Clear, &mut transport, &clock);
    let stopped = result.unwrap();
    assert_eq!(
        (stopped["reason"].as_str(), stopped["unsent"].as_u64()),
        (Some("done"), Some(0))
    );
    assert_eq!(lines[0]["markers"], first.len() - 1);
    let deleted: std::collections::BTreeSet<_> =
        transport.log.iter().map(|(id, ..)| id.clone()).collect();
    let expected: std::collections::BTreeSet<_> = first
        .iter()
        .filter(|(k, _)| **k != kept)
        .map(|(_, v)| v.marker.clone())
        .collect();
    assert_eq!(
        deleted, expected,
        "one delete per mapped marker, nothing else"
    );
    assert_eq!(transport.log.len(), first.len() - 1);
    assert!(transport.hub.borrow().is_empty(), "no create or move");
    assert!(states(&path).values().all(|s| *s == MarkerState::Planned));

    // Recreate: same IDs, stored marker and position, every entry confirmed again.
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
    let (result, _) = maintain(&path, Maintenance::Recreate, &mut transport, &clock);
    assert_eq!(result.unwrap()["unsent"], 0);
    let arrivals = transport.hub.borrow();
    assert_eq!(arrivals.len(), first.len());
    for a in arrivals.iter() {
        assert_eq!(a.command, "mission.marker.create");
        let entry = first.values().find(|e| e.marker == a.marker).unwrap();
        let r = entry.record.as_ref().unwrap();
        assert!(close((a.lat, a.lon), (r.lat, r.lon)));
    }
    drop(arrivals);
    assert!(states(&path).values().all(|s| *s == MarkerState::Confirmed));
    let (result, _) = maintain(&path, Maintenance::Recreate, &mut transport, &clock);
    assert_eq!(
        result.unwrap()["transport_delivered"],
        0,
        "nothing left to recreate"
    );
}

#[test]
fn delete_uses_the_shared_codec_and_retries_with_the_same_command_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("markers.json");
    let marker = "3965f7dbc69b4069adb55c69051f9455";
    std::fs::write(
        &path,
        serde_json::json!({"version": 1,
            "scope": {"exercise": "run-3", "hub": HUB, "source": SOURCE},
            "markers": {"blue-0": {"marker": marker, "state": "confirmed",
                "record": {"name": "SIMBlue0", "marker_type": "friendly", "symbol": "friendly",
                    "category": "nato", "lat": 43.97, "lon": -66.09,
                    "notes": "Synthetic GroundSim exercise"}}}})
        .to_string(),
    )
    .unwrap();
    let clock = Rc::new(Cell::new(0));
    let fields = Rc::new(RefCell::new(Vec::new()));
    let seen = fields.clone();
    let mut transport = Fake::new(
        clock.clone(),
        Box::new(move |m, attempt| {
            seen.borrow_mut().push(m.fields.clone());
            let fate = if attempt == 1 {
                Fate::TimeoutLost
            } else {
                Fate::Deliver
            };
            (fate, 5)
        }),
    );
    let (result, _) = maintain(&path, Maintenance::Clear, &mut transport, &clock);
    assert_eq!(result.unwrap()["unsent"], 0);
    let attempts: Vec<_> = transport.log.iter().map(|(.., a)| *a).collect();
    assert_eq!(attempts, [1, 2]);
    assert_eq!(transport.log[0].1, transport.log[1].1, "same command ID");
    let wire = r3akt_map_core::msgpack::to_json(&fields.borrow()[1]).unwrap();
    assert_eq!(wire["9"][0]["command_type"], "mission.marker.delete");
    assert_eq!(wire["9"][0]["args"]["object_destination_hash"], marker);
    assert_eq!(wire["13"]["event_type"], "mission.marker.deleted");
    assert!(wire.get("3").is_none(), "no standard stream for a delete");
    assert_eq!(states(&path)["blue-0"], MarkerState::Planned);

    // A daemon rejection fails closed and leaves the entry as it was.
    let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Reject, 5)));
    let (result, _) = maintain(&path, Maintenance::Recreate, &mut transport, &clock);
    assert!(result.unwrap_err().contains("rejected"));
    assert_eq!(
        states(&path)["blue-0"],
        MarkerState::Sent,
        "outcome unknown"
    );
}

#[test]
fn mapping_without_records_loads_skips_and_refuses_another_scope() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("markers.json");
    let old = serde_json::json!({"version": 1,
        "scope": {"exercise": "run-3", "hub": HUB, "source": SOURCE},
        "markers": {"blue-0": {"marker": "3965f7dbc69b4069adb55c69051f9455", "state": "confirmed"},
                    "red-0": {"marker": "4965f7dbc69b4069adb55c69051f9455", "state": "planned"}}});
    std::fs::write(&path, old.to_string()).unwrap();
    let scope = MappingScope {
        exercise: "run-3".into(),
        hub: HUB.into(),
        source: SOURCE.into(),
    };
    assert!(MarkerMapping::open(path.clone(), scope, true).is_ok());
    let clock = Rc::new(Cell::new(0));
    for mode in [Maintenance::Clear, Maintenance::Recreate] {
        let mut transport = Fake::new(clock.clone(), Box::new(|_, _| (Fate::Deliver, 5)));
        let (result, lines) = maintain(&path, mode, &mut transport, &clock);
        assert_eq!(result.unwrap()["skipped"], 1);
        assert_eq!(lines[0]["markers"], 0);
        assert!(transport.log.is_empty());
    }
    for (hub, source) in [(SOURCE, SOURCE), (HUB, HUB)] {
        let err = MarkerMapping::load(path.clone(), hub, source)
            .err()
            .unwrap();
        assert!(err.contains("another hub or sender"), "{err}");
    }
    // The sender refuses a mismatched mapping before touching the daemon.
    let sender = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_rch_marker_sender"))
            .args(args)
            .output()
            .unwrap();
        let line: Value = serde_json::from_slice(&out.stdout).unwrap();
        (
            out.status.code(),
            line["error"].as_str().unwrap().to_owned(),
        )
    };
    let file = path.to_str().unwrap();
    let (code, err) = sender(&[
        "--clear",
        "--mapping",
        file,
        "tcp://127.0.0.1:1",
        HUB,
        SOURCE,
    ]);
    assert_eq!(code, Some(1));
    assert!(err.contains("another hub or sender"), "{err}");
    let (_, err) = sender(&["--recreate", "tcp://127.0.0.1:1", SOURCE, HUB]);
    assert!(err.contains("need --mapping"), "{err}");
    let (_, err) = sender(&["--clear", "--recreate", "--mapping", file, "e", SOURCE, HUB]);
    assert!(err.starts_with("usage"), "{err}");
}
