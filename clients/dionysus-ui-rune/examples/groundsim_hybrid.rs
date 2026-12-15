//! R3AKT Experiment Manager — GroundSim Hybrid SD/ABM Control & Visualization Console (ADR-014, ADR-029).
//!
//! Integrates all GroundSim 2.1 functions in one native Rune application:
//!   - Experiment template library and Designer
//!   - Live simulation lifecycle controls (Start/Restart, Pause/Resume, Stop, Real-time vs Fast)
//!   - Live Human Exercise Director interventions (Supply Disruption, Service Disruption,
//!     Replenishment Rate boosts, Observation Information Delay)
//!   - Live views and Help:
//!       1. Tactical Map (scenario grid + unit roster with shields & individual inventories)
//!       2. Time Series (`dionysus_visualization::charts::line_chart`)
//!       3. Stocks & Backlogs (`dionysus_visualization::charts::bar`)
//!       4. Stock & Flow Diagram (`dionysus_visualization::flow::flow`)
//!       5. Causal Loop Diagram R1/B1/B2 (`dionysus_visualization::flow::flow`)
//!   - CSV/JSON & Dionysus SVG export
//!
//! Usage (from DigitalRust repo root):
//!   cargo run --manifest-path clients/dionysus-ui-rune/Cargo.toml --example groundsim_hybrid
//!   cargo run --manifest-path clients/dionysus-ui-rune/Cargo.toml --example groundsim_hybrid -- --csv /tmp/groundsim-e.csv --svg-dir /tmp/groundsim-svgs

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{self, ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::architecture::{Figure, Notation};
use dionysus_visualization::charts::{Chart, Series, bar, line_chart};
use dionysus_visualization::flow::{Arrow, Flow, Step, StepKind, flow};
use rune::{
    AppSpec, Color, Cx, Drag, El, KeyEvent, LineCap, Phase, ScrollSpec, Shape, TextStyle, Tx,
    canvas, canvas_with, col, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    mpsc::{self, Receiver},
};
use std::thread;

const SIZE: (f32, f32) = (960.0, 520.0);

mod experiment_manager;
use experiment_manager::{Manager, View as ManagerView};
mod rch_map;
use rch_map::RchMap;

const AI_DOCTRINES: [(&str, &str); 11] = [
    ("MLP v5", "mlp5"),
    ("MLP v4", "mlp4"),
    ("MLP v3", "mlp3"),
    ("MLP v2", "mlp2"),
    ("MLP v1", "mlp"),
    ("Utility", "utility"),
    ("BT", "bt"),
    ("GOAP", "goap"),
    // GroundSim 2.1: retrained network, and with the tank and drone policies ("+K").
    ("MLP v5·21", "mlp5-21"),
    ("MLP v5·21+K", "mlp5-21+kinds"),
    ("Utility+K", "utility+kinds"),
];

const TABS: [&str; 6] = [
    "Tactical map",
    "Time series",
    "Stocks and backlogs",
    "Stock and flow",
    "Causal loops",
    "Help",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirectorTarget {
    Red,
    Blue,
    Both,
}

impl DirectorTarget {
    fn next(self) -> Self {
        match self {
            Self::Red => Self::Blue,
            Self::Blue => Self::Both,
            Self::Both => Self::Red,
        }
    }
    fn short(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Blue => "Blue",
            Self::Both => "Both",
        }
    }
    fn side_mark(self) -> Option<bool> {
        match self {
            Self::Red => Some(true),
            Self::Blue => Some(false),
            Self::Both => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FogMode {
    Omniscient,
    RedView,
    BlueView,
}

impl FogMode {
    fn next(self) -> Self {
        match self {
            Self::Omniscient => Self::RedView,
            Self::RedView => Self::BlueView,
            Self::BlueView => Self::Omniscient,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Omniscient => "Fog of war: Omniscient",
            Self::RedView => "Fog of war: Red view",
            Self::BlueView => "Fog of war: Blue view",
        }
    }
}

#[derive(Clone, Debug)]
struct EntitySnap {
    id: String,
    kind: String,
    team: String,
    x: i64,
    y: i64,
    shield: i64,
    destroyed: bool,
    ammo: i64,
    fuel: i64,
    food: i64,
    med: i64,
    bearing: i64,
    radar: i64,
    /// Sent by the director for 2.1 kinds only; 0 = not sent (legacy kinds use fixed scales).
    max_shield: i64,
    ammo_cap: i64,
    fuel_cap: i64,
}

#[derive(Clone, Debug)]
struct ScenarioResult {
    winner: String,
    red_score: String,
    blue_score: String,
    red_alive: String,
    blue_alive: String,
    ticks: String,
    red_svc: String,
    blue_svc: String,
    violations: String,
    interventions: String,
    shortages: String,
    recoveries: String,
}

#[derive(Clone, Debug)]
struct HybridDataset {
    title: String,
    ticks: Vec<String>,
    columns: BTreeMap<String, Vec<f64>>,
    entities: Vec<EntitySnap>,
    interventions_log: Vec<String>,
    interventions_total: usize,
    current_tick: u64,
    sd_time: f64,
    info_delay: u64,
    sim_state: String,
    grid_w: i64,
    grid_h: i64,
    red_strat: String,
    blue_strat: String,
    result: Option<ScenarioResult>,
}

impl HybridDataset {
    fn empty(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ticks: Vec::new(),
            columns: BTreeMap::new(),
            entities: Vec::new(),
            interventions_log: Vec::new(),
            interventions_total: 0,
            current_tick: 0,
            sd_time: 0.0,
            info_delay: 0,
            sim_state: "ready".into(),
            grid_w: 60,
            grid_h: 43,
            red_strat: "Balanced Front".into(),
            blue_strat: "Balanced Front".into(),
            result: None,
        }
    }

    fn from_csv(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("cannot read CSV {}: {e}", path.display()))?;
        let mut lines = raw.lines();
        let header = lines.next().ok_or_else(|| "empty CSV file".to_string())?;
        let cols: Vec<&str> = header.split(',').collect();
        let mut ds = Self::empty(
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("GroundSim 2.0"),
        );
        ds.sim_state = "loaded-csv".into();

        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() != cols.len() {
                continue;
            }
            let tick_str = parts[0].trim().to_owned();
            let tick_num: u64 = tick_str.parse().unwrap_or(0);
            ds.current_tick = tick_num;
            ds.sd_time = parts
                .get(2)
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0.0);
            ds.ticks.push(format!("t{tick_str}"));
            let interv_cnt: usize = parts
                .get(3)
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            if interv_cnt > 0 {
                ds.interventions_total += interv_cnt;
                ds.interventions_log
                    .push(format!("t{tick_num}: {interv_cnt} intervention(s)"));
            }
            for (idx, col_name) in cols.iter().enumerate().skip(4) {
                let val = parts[idx].trim().parse::<f64>().unwrap_or(0.0);
                ds.columns
                    .entry((*col_name).to_owned())
                    .or_default()
                    .push(val);
            }
        }
        Ok(ds)
    }

    fn last_val(&self, key: &str) -> f64 {
        self.columns
            .get(key)
            .and_then(|v| v.last().copied())
            .unwrap_or(0.0)
    }

    fn sampled_indices(&self) -> Vec<usize> {
        let n = self.ticks.len();
        if n <= 12 {
            return (0..n).collect();
        }
        let step = (n - 1) as f64 / 11.0;
        let mut idx: Vec<usize> = (0..12)
            .map(|i| ((i as f64) * step).round() as usize)
            .collect();
        idx.dedup();
        idx
    }

    fn timeseries_figure(&self) -> Figure {
        let idx = self.sampled_indices();
        let categories: Vec<String> = if idx.is_empty() {
            vec!["t0".into()]
        } else {
            idx.iter().map(|&i| self.ticks[i].clone()).collect()
        };
        let mut series = Vec::new();
        for (key, label, focal) in [
            ("sd.red_ammo", "Red Ammo", true),
            ("sd.blue_ammo", "Blue Ammo", false),
            ("sd.red_fuel", "Red Fuel", false),
            ("sd.blue_fuel", "Blue Fuel", false),
            ("sd.red_food", "Red Food", false),
            ("sd.blue_food", "Blue Food", false),
            ("sd.red_medical_supplies", "Red Medical", false),
            ("sd.blue_medical_supplies", "Blue Medical", false),
        ] {
            if let Some(vals) = self.columns.get(key)
                && !idx.is_empty()
            {
                series.push(Series {
                    name: label.into(),
                    values: idx
                        .iter()
                        .map(|&i| vals.get(i).copied().unwrap_or(0.0))
                        .collect(),
                    focal,
                });
            }
        }
        if series.is_empty() {
            series.push(Series {
                name: "Waiting for ticks".into(),
                values: vec![0.0; categories.len()],
                focal: true,
            });
        }
        line_chart(&Chart {
            title: format!("{} · Resource Stocks Over Time", self.title),
            unit: "credits".into(),
            categories,
            series,
            focal: None,
            elements: Vec::new(),
        })
        .expect("valid time-series line chart")
    }

    fn inventory_backlog_figure(&self) -> Figure {
        let categories = vec![
            "Ammo".into(),
            "Fuel".into(),
            "Food".into(),
            "Medical".into(),
            "Supply Q".into(),
            "Med Q".into(),
        ];
        let red_vals = vec![
            self.last_val("sd.red_ammo"),
            self.last_val("sd.red_fuel"),
            self.last_val("sd.red_food"),
            self.last_val("sd.red_medical_supplies"),
            self.last_val("sd.red_pending_supply_requests"),
            self.last_val("sd.red_pending_medical_requests"),
        ];
        let blue_vals = vec![
            self.last_val("sd.blue_ammo"),
            self.last_val("sd.blue_fuel"),
            self.last_val("sd.blue_food"),
            self.last_val("sd.blue_medical_supplies"),
            self.last_val("sd.blue_pending_supply_requests"),
            self.last_val("sd.blue_pending_medical_requests"),
        ];
        bar(&Chart {
            title: format!("{} · Current Stocks & Service Backlogs", self.title),
            unit: "units".into(),
            categories,
            series: vec![
                Series {
                    name: "Red Org".into(),
                    values: red_vals,
                    focal: true,
                },
                Series {
                    name: "Blue Org".into(),
                    values: blue_vals,
                    focal: false,
                },
            ],
            focal: Some(4),
            elements: Vec::new(),
        })
        .expect("valid inventory/backlog bar chart")
    }
}

fn stock_and_flow_figure() -> Figure {
    let f = Flow {
        title: "GroundSim 2.0 · Stock-and-Flow Structure (per Organization)".into(),
        lanes: vec![
            ("sd".into(), "System Dynamics (Simlin)".into()),
            ("abm".into(), "Agent-Based Simulation (DigitalRust)".into()),
        ],
        steps: vec![
            Step {
                id: "ext".into(),
                label: "External Replenishment".into(),
                kind: StepKind::Entity,
                lane: "sd".into(),
                note: "Budget & Disruptions".into(),
                focal: false,
            },
            Step {
                id: "stocks".into(),
                label: "Ammo / Fuel / Food / Med".into(),
                kind: StepKind::Store,
                lane: "sd".into(),
                note: "Authoritative SD Stocks".into(),
                focal: true,
            },
            Step {
                id: "backlogs".into(),
                label: "Pending Supply & Med".into(),
                kind: StepKind::Store,
                lane: "sd".into(),
                note: "Service Demand Backlogs".into(),
                focal: false,
            },
            Step {
                id: "svc".into(),
                label: "Service Availability".into(),
                kind: StepKind::Process,
                lane: "sd".into(),
                note: "R1 Reinforcing Hub".into(),
                focal: false,
            },
            Step {
                id: "units".into(),
                label: "Ground / Logistics / Med Units".into(),
                kind: StepKind::Process,
                lane: "abm".into(),
                note: "Individual Inventories & Shield".into(),
                focal: false,
            },
        ],
        arrows: vec![
            Arrow {
                id: "a1".into(),
                from: "ext".into(),
                to: "stocks".into(),
                label: "inflow".into(),
                dashed: false,
                focal: false,
            },
            Arrow {
                id: "a2".into(),
                from: "stocks".into(),
                to: "svc".into(),
                label: "availability".into(),
                dashed: true,
                focal: true,
            },
            Arrow {
                id: "a3".into(),
                from: "svc".into(),
                to: "units".into(),
                label: "capacity".into(),
                dashed: false,
                focal: false,
            },
            Arrow {
                id: "a4".into(),
                from: "units".into(),
                to: "stocks".into(),
                label: "validated withdrawals".into(),
                dashed: false,
                focal: true,
            },
            Arrow {
                id: "a5".into(),
                from: "units".into(),
                to: "backlogs".into(),
                label: "requests / completions".into(),
                dashed: false,
                focal: false,
            },
            Arrow {
                id: "a6".into(),
                from: "units".into(),
                to: "svc".into(),
                label: "ABM wellbeing".into(),
                dashed: true,
                focal: false,
            },
        ],
    };
    flow(Notation::DataFlow, &f).expect("valid stock-and-flow figure")
}

fn causal_loop_figure() -> Figure {
    let f = Flow {
        title: "GroundSim 2.0 · Causal Loop Diagram (R1, B1, B2)".into(),
        lanes: Vec::new(),
        steps: vec![
            Step {
                id: "res".into(),
                label: "Resource Availability".into(),
                kind: StepKind::State,
                lane: String::new(),
                note: "B2 + R1".into(),
                focal: true,
            },
            Step {
                id: "svc".into(),
                label: "Service Availability".into(),
                kind: StepKind::Process,
                lane: String::new(),
                note: "R1".into(),
                focal: true,
            },
            Step {
                id: "well".into(),
                label: "Participant Wellbeing".into(),
                kind: StepKind::State,
                lane: String::new(),
                note: "ABM Shield".into(),
                focal: false,
            },
            Step {
                id: "q".into(),
                label: "Service Backlogs".into(),
                kind: StepKind::Data,
                lane: String::new(),
                note: "B1".into(),
                focal: false,
            },
            Step {
                id: "act".into(),
                label: "Agent Activity".into(),
                kind: StepKind::Action,
                lane: String::new(),
                note: "B2".into(),
                focal: false,
            },
        ],
        arrows: vec![
            Arrow {
                id: "r1a".into(),
                from: "res".into(),
                to: "svc".into(),
                label: "+ (R1)".into(),
                dashed: false,
                focal: true,
            },
            Arrow {
                id: "r1b".into(),
                from: "svc".into(),
                to: "well".into(),
                label: "+ (R1)".into(),
                dashed: false,
                focal: true,
            },
            Arrow {
                id: "r1c".into(),
                from: "well".into(),
                to: "svc".into(),
                label: "+ (R1)".into(),
                dashed: true,
                focal: true,
            },
            Arrow {
                id: "b1a".into(),
                from: "svc".into(),
                to: "q".into(),
                label: "- resolution (B1)".into(),
                dashed: false,
                focal: false,
            },
            Arrow {
                id: "b2a".into(),
                from: "res".into(),
                to: "act".into(),
                label: "+ enables (B2)".into(),
                dashed: false,
                focal: false,
            },
            Arrow {
                id: "b2b".into(),
                from: "act".into(),
                to: "res".into(),
                label: "- consumes (B2)".into(),
                dashed: false,
                focal: false,
            },
        ],
    };
    flow(Notation::Flowchart, &f).expect("valid causal loop figure")
}

enum StreamMsg {
    Line(String),
    Stderr(String),
    Closed,
}

struct LiveSession {
    child: Child,
    /// `None` once closed: end of input asks the child to finish on its own.
    stdin: Option<ChildStdin>,
    rx: Receiver<StreamMsg>,
}

impl LiveSession {
    fn spawn(mut command: Command) -> std::io::Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let (tx, rx) = mpsc::channel();
        let errors = tx.clone();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() && errors.send(StreamMsg::Stderr(line)).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(StreamMsg::Line(line)).is_err() {
                    return;
                }
            }
            let _ = reader.join();
            let _ = tx.send(StreamMsg::Closed);
        });
        Ok(Self {
            child,
            stdin: Some(stdin),
            rx,
        })
    }

    fn send(&mut self, cmd: &str) {
        if let Some(stdin) = &mut self.stdin {
            let _ = writeln!(stdin, "{cmd}");
            let _ = stdin.flush();
        }
    }

    fn close_stdin(&mut self) {
        self.stdin = None;
    }
}

impl Drop for LiveSession {
    /// Close stdin, give the child a moment to exit on its own, then kill and reap it.
    fn drop(&mut self) {
        self.close_stdin();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while std::time::Instant::now() < end {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A workspace binary built next to this example: example binaries live in
/// target/<profile>/examples/<name>; workspace binaries one level up in target/<profile>/<name>.
fn sibling_binary(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [Some(dir.join(name)), dir.parent().map(|p| p.join(name))]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
}

fn find_repo_root() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("target/debug/hybrid_director").is_file()
        || cwd.join("examples/groundsim/data/hybrid").is_dir()
    {
        return cwd;
    }
    if let Some(parent) = cwd.parent().and_then(Path::parent)
        && parent.join("examples/groundsim/data/hybrid").is_dir()
    {
        return parent.to_path_buf();
    }
    cwd
}

struct Page {
    repo_root: PathBuf,
    manager: Manager,
    tab: usize,
    duration_ticks: u64,
    seed: u64,
    red_ai_idx: usize,
    blue_ai_idx: usize,
    active_red_ai_idx: usize,
    active_blue_ai_idx: usize,
    fog_mode: FogMode,
    fast_mode: bool,
    director_target: DirectorTarget,
    red_supply_cut: bool,
    blue_supply_cut: bool,
    red_service_cut: bool,
    blue_service_cut: bool,
    red_food_rate: f64,
    blue_food_rate: f64,
    red_fuel_rate: f64,
    blue_fuel_rate: f64,
    status_banner: String,
    /// The scenario result pop-up is showing (it opens when a result arrives).
    result_open: bool,
    /// The tactical map's key (legend) is showing; hidden by default to give the map room.
    key_open: bool,
    /// Floating Red force roster panel is expanded over the left side of the map.
    red_force_open: bool,
    /// Floating Blue force roster panel is expanded over the right side of the map.
    blue_force_open: bool,
    /// The entity id whose card was pressed: highlighted on the map, kept across updates.
    selected_unit: Option<String>,
    dataset: HybridDataset,
    arch: ArchitectureView,
    arch_size: Arc<Mutex<(f32, f32)>>,
    theme: Option<Appearance>,
    session: Option<LiveSession>,
    /// Optional R3AKT map sharing (off by default) and the director waiting for its `ready`.
    map: RchMap,
    pending_start: Option<Command>,
}

impl Page {
    fn figure_for(dataset: &HybridDataset, tab: usize) -> Figure {
        match tab {
            1 => dataset.timeseries_figure(),
            2 => dataset.inventory_backlog_figure(),
            3 => stock_and_flow_figure(),
            _ => causal_loop_figure(),
        }
    }

    fn new(dataset: HybridDataset) -> Self {
        let repo_root = find_repo_root();
        let arch = ArchitectureView::new(Self::figure_for(&dataset, 1), SIZE);
        // Next to this app, else the main workspace's target (the Rune workspace builds apart).
        let sender = sibling_binary(rch_map::SENDER).or_else(|| {
            ["target/release", "target/debug"]
                .map(|dir| repo_root.join(dir).join(rch_map::SENDER))
                .into_iter()
                .find(|p| p.is_file())
        });
        Self {
            manager: Manager::new(&repo_root),
            repo_root,
            tab: 0, // Default to Tactical Map
            duration_ticks: 160,
            seed: 42,
            red_ai_idx: 0,  // MLP v5
            blue_ai_idx: 1, // MLP v4
            active_red_ai_idx: 0,
            active_blue_ai_idx: 1,
            fog_mode: FogMode::Omniscient,
            fast_mode: false,
            director_target: DirectorTarget::Red,
            red_supply_cut: false,
            blue_supply_cut: false,
            red_service_cut: false,
            blue_service_cut: false,
            red_food_rate: 4.0,
            blue_food_rate: 4.0,
            red_fuel_rate: 5.0,
            blue_fuel_rate: 5.0,
            status_banner: "Select an experiment and click Start to run live.".into(),
            result_open: false,
            key_open: false,
            red_force_open: false,
            blue_force_open: false,
            selected_unit: None,
            dataset,
            arch,
            arch_size: Arc::new(Mutex::new((1520.0, 760.0))),
            theme: None,
            session: None,
            map: RchMap::new(sender),
            pending_start: None,
        }
    }

    /// The Dafrion look for the chosen theme, or for the OS when following the system.
    fn look(&self, system_dark: bool) -> Look {
        let sys = if system_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        Look::new(ThemeId::Dafrion, self.theme.unwrap_or(sys))
    }

    /// System, then light, then dark, then back to the system.
    fn cycle_theme(&mut self) {
        self.theme = match self.theme {
            None => Some(Appearance::Light),
            Some(Appearance::Light) => Some(Appearance::Dark),
            Some(_) => None,
        };
    }

    fn fit_arch_to_page(&mut self, w: f32, h: f32) {
        let w = w.max(320.0);
        let h = h.max(240.0);
        self.arch.size = (w, h);
        let b = self.arch.figure.bounds;
        let zoom = ((w - 48.0) / b.w.max(1.0))
            .min((h - 48.0) / b.h.max(1.0))
            .clamp(0.4, 3.0);
        self.arch.view.size = (w, h);
        self.arch.view.zoom = zoom;
        self.arch.view.pan = dionysus_visualization::Point {
            x: (w - b.w * zoom) * 0.5 - b.x * zoom,
            y: (h - b.h * zoom) * 0.5 - b.y * zoom,
        };
    }

    fn refresh_chart(&mut self) {
        if matches!(self.tab, 3 | 4) {
            let (w, h) = *self.arch_size.lock().unwrap();
            self.arch = ArchitectureView::new(Self::figure_for(&self.dataset, self.tab), (w, h));
            self.fit_arch_to_page(w, h);
        }
    }

    fn select_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.refresh_chart();
    }

    fn resolve_mcp_binary(&self) -> Option<PathBuf> {
        for rel in ["target/release/groundsim_mcp", "target/debug/groundsim_mcp"] {
            let p = self.repo_root.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    fn connect_arena(&mut self, addr: &str) {
        self.session = None;
        self.dataset = HybridDataset::empty(&format!("Live MCP Arena ({addr})"));
        self.dataset.sim_state = "running".into();
        self.result_open = false;
        self.red_supply_cut = false;
        self.blue_supply_cut = false;
        self.red_service_cut = false;
        self.blue_service_cut = false;

        let mut cmd = if let Some(bin_path) = self.resolve_mcp_binary() {
            Command::new(bin_path)
        } else {
            let mut c = Command::new("cargo");
            c.current_dir(&self.repo_root).args([
                "run",
                "-q",
                "-p",
                "groundsim",
                "--bin",
                "groundsim_mcp",
                "--",
            ]);
            c
        };
        cmd.arg("--watch")
            .arg(addr)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        match cmd.spawn() {
            Ok(mut child) => {
                let stdin = child.stdin.take().expect("piped stdin");
                let stdout = child.stdout.take().expect("piped stdout");
                let stderr = child.stderr.take().expect("piped stderr");
                let (tx, rx) = mpsc::channel();
                let tx_err = tx.clone();
                thread::spawn(move || {
                    let reader = BufReader::new(stderr);
                    for line in reader.lines().map_while(Result::ok) {
                        if !line.trim().is_empty() && tx_err.send(StreamMsg::Stderr(line)).is_err()
                        {
                            break;
                        }
                    }
                });
                thread::spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if tx.send(StreamMsg::Line(line)).is_err() {
                            break;
                        }
                    }
                    let _ = tx.send(StreamMsg::Closed);
                });
                self.session = Some(LiveSession {
                    child,
                    stdin: Some(stdin),
                    rx,
                });
                self.status_banner =
                    format!("Spectating live MCP Arena at {addr} (Sonnet vs Terra)");
            }
            Err(e) => {
                self.status_banner = format!("Failed to attach arena watcher: {e}");
                self.dataset.sim_state = "error".into();
            }
        }
    }

    fn resolve_director_binary(&self) -> Option<PathBuf> {
        sibling_binary("hybrid_director")
    }

    fn director_command(&self) -> Command {
        let mut command = if let Some(bin_path) = self.resolve_director_binary() {
            Command::new(bin_path)
        } else {
            let mut command = Command::new("cargo");
            command.args([
                "run",
                "-q",
                "-p",
                "groundsim",
                "--bin",
                "hybrid_director",
                "--",
            ]);
            command
        };
        command
            .current_dir(&self.repo_root)
            .arg("--red-ai")
            .arg(AI_DOCTRINES[self.red_ai_idx].1)
            .arg("--blue-ai")
            .arg(AI_DOCTRINES[self.blue_ai_idx].1);
        command
    }

    /// Play, Restart, Run again and Designer → Start live all start here; sharing when armed.
    fn start_experiment(&mut self) {
        self.start_run(self.map.armed);
    }

    fn start_run(&mut self, share: bool) {
        if self.session.is_some() {
            self.send_cmd(
                "stop",
                "Stopping the current run. Start again after its receipt is saved.",
            );
            return;
        }
        if self.pending_start.is_some() {
            self.status_banner = "Map sharing is connecting; press Stop to cancel.".into();
            return;
        }
        self.map.arm_error = None;
        if !share && !self.map.active() {
            // An offline run: the chip no longer reports an earlier arm failure.
            self.map.status = rch_map::Status::default();
        }
        let (name, config) = match self.manager.live_config() {
            Ok(label) => label,
            Err(error) => {
                self.status_banner = error;
                return;
            }
        };
        let mut command = self.director_command();
        if let Err(error) = self.manager.arguments(&mut command) {
            self.status_banner = error;
            return;
        }
        command.args(["--interactive", "--stream", "--realtime"]);
        if !share {
            // Shared runs get `--tick-ms` from `rch_map::director_args`.
            command.args(["--tick-ms", if self.fast_mode { "60" } else { "450" }]);
        }
        self.duration_ticks = config.duration_ticks;
        self.seed = config.seed;
        self.dataset = HybridDataset::empty(&name);
        self.dataset.sim_state = "starting".into();
        self.active_red_ai_idx = self.red_ai_idx;
        self.active_blue_ai_idx = self.blue_ai_idx;
        self.result_open = false;
        self.red_supply_cut = false;
        self.blue_supply_cut = false;
        self.red_service_cut = false;
        self.blue_service_cut = false;
        self.red_food_rate = config
            .initial_inputs
            .get("red_food_replenish_rate")
            .copied()
            .unwrap_or(0.7);
        self.blue_food_rate = config
            .initial_inputs
            .get("blue_food_replenish_rate")
            .copied()
            .unwrap_or(0.7);
        self.red_fuel_rate = config
            .initial_inputs
            .get("red_fuel_replenish_rate")
            .copied()
            .unwrap_or(1.5);
        self.blue_fuel_rate = config
            .initial_inputs
            .get("blue_fuel_replenish_rate")
            .copied()
            .unwrap_or(1.5);

        self.status_banner = format!("Starting {name}");
        self.manager.view = ManagerView::Live;
        if share {
            // Sender first; the director starts when the sender reports `ready` (see `poll`).
            match self
                .manager
                .board()
                .and_then(|board| self.map.launch(board, config.tick_ms))
            {
                Ok(broker) => {
                    command.args(broker);
                    self.pending_start = Some(command);
                    self.status_banner =
                        "Connecting map sharing; the game starts when the sender is ready.".into();
                }
                Err(error) => {
                    self.map.arm_error = Some(error);
                    self.dataset.sim_state = "stopped".into();
                }
            }
            return;
        }
        self.launch_director(command);
    }

    fn launch_director(&mut self, command: Command) {
        match LiveSession::spawn(command) {
            Ok(session) => self.session = Some(session),
            Err(error) => {
                self.status_banner = format!("Failed to launch hybrid_director: {error}");
                self.dataset.sim_state = "error".into();
                self.map.director_ended();
            }
        }
    }

    fn send_cmd(&mut self, cmd: &str, label: &str) {
        if let Some(sess) = &mut self.session {
            sess.send(cmd);
            self.status_banner = format!("Director sent: {label}");
        } else {
            self.status_banner =
                "Start a simulation first to send Exercise Director commands.".into();
        }
    }

    fn export_svgs(&mut self) {
        let dir = Path::new("/tmp/r3akt-simmanager-svgs");
        if let Err(e) = fs::create_dir_all(dir) {
            self.status_banner = format!("SVG export error: {e}");
            return;
        }
        for (tab_idx, slug) in [
            (1, "timeseries"),
            (2, "stocks_backlogs"),
            (3, "stock_and_flow"),
            (4, "causal_loops"),
        ] {
            let av = ArchitectureView::new(Self::figure_for(&self.dataset, tab_idx), SIZE);
            let _ = fs::write(dir.join(format!("{slug}.svg")), av.svg());
        }
        self.status_banner = "Exported 4 Dionysus SVGs to /tmp/r3akt-simmanager-svgs/".into();
    }

    fn drain_stream(&mut self) -> bool {
        let mut updated = false;
        let mut closed = false;
        if let Some(sess) = &mut self.session {
            while let Ok(msg) = sess.rx.try_recv() {
                match msg {
                    StreamMsg::Closed => {
                        closed = true;
                        break;
                    }
                    StreamMsg::Stderr(err_line) => {
                        updated = true;
                        let truncated: String = err_line.chars().take(180).collect();
                        self.status_banner = format!("hybrid_director: {truncated}");
                    }
                    StreamMsg::Line(line) => {
                        updated = true;
                        if line == "DONE" {
                            self.dataset.sim_state = "completed".into();
                            self.status_banner = format!("Completed {}", self.dataset.title);
                        } else if line.starts_with("ARCHIVE|") {
                            self.manager.track_archive();
                        } else if let Some(rest) = line.strip_prefix("BROKER|") {
                            self.map.status.broker_gap(rest);
                        } else if let Some(rest) = line.strip_prefix("RESULT|") {
                            let mut map: BTreeMap<&str, &str> = BTreeMap::new();
                            for part in rest.split('|') {
                                if let Some((k, v)) = part.split_once('=') {
                                    map.insert(k, v);
                                }
                            }
                            self.result_open = true;
                            self.dataset.result = Some(ScenarioResult {
                                winner: (*map.get("winner").unwrap_or(&"COMPLETE")).to_owned(),
                                red_score: (*map.get("red_score").unwrap_or(&"0")).to_owned(),
                                blue_score: (*map.get("blue_score").unwrap_or(&"0")).to_owned(),
                                red_alive: (*map.get("red_alive").unwrap_or(&"0")).to_owned(),
                                blue_alive: (*map.get("blue_alive").unwrap_or(&"0")).to_owned(),
                                ticks: (*map.get("ticks").unwrap_or(&"0")).to_owned(),
                                red_svc: (*map.get("red_svc").unwrap_or(&"0")).to_owned(),
                                blue_svc: (*map.get("blue_svc").unwrap_or(&"0")).to_owned(),
                                violations: (*map.get("violations").unwrap_or(&"0")).to_owned(),
                                interventions: (*map.get("interventions").unwrap_or(&"0"))
                                    .to_owned(),
                                shortages: (*map.get("shortages").unwrap_or(&"None")).to_owned(),
                                recoveries: (*map.get("recoveries").unwrap_or(&"N/A")).to_owned(),
                            });
                        } else if let Some(rest) = line.strip_prefix("TICK|") {
                            let mut tick_num = self.dataset.current_tick;
                            let mut is_new_tick = false;
                            for part in rest.split('|') {
                                if let Some((k, v)) = part.split_once('=') {
                                    match k {
                                        "tick" => {
                                            if let Ok(t) = v.parse::<u64>() {
                                                is_new_tick = self.dataset.ticks.is_empty()
                                                    || t > self.dataset.current_tick;
                                                tick_num = t;
                                                self.dataset.current_tick = t;
                                            }
                                        }
                                        "sd_time" => {
                                            if let Ok(f) = v.parse::<f64>() {
                                                self.dataset.sd_time = f;
                                            }
                                        }
                                        "info_delay" => {
                                            if let Ok(d) = v.parse::<u64>() {
                                                self.dataset.info_delay = d;
                                            }
                                        }
                                        "grid_w" => {
                                            if let Ok(w) = v.parse::<i64>() {
                                                self.dataset.grid_w = w.clamp(5, 80);
                                            }
                                        }
                                        "grid_h" => {
                                            if let Ok(h) = v.parse::<i64>() {
                                                self.dataset.grid_h = h.clamp(5, 80);
                                            }
                                        }
                                        "red_strat" => self.dataset.red_strat = v.to_owned(),
                                        "blue_strat" => self.dataset.blue_strat = v.to_owned(),
                                        "state" => self.dataset.sim_state = v.to_owned(),
                                        "interventions" => {
                                            if let Ok(c) = v.parse::<usize>() {
                                                self.dataset.interventions_total = c;
                                            }
                                        }
                                        "last_int" => {
                                            self.dataset
                                                .interventions_log
                                                .push(format!("t{tick_num}: {v}"));
                                            if self.dataset.interventions_log.len() > 8 {
                                                self.dataset.interventions_log.remove(0);
                                            }
                                        }
                                        col_key
                                            if col_key.starts_with("sd.")
                                                || col_key.starts_with("abm.") =>
                                        {
                                            if let Ok(val) = v.parse::<f64>() {
                                                let entry = self
                                                    .dataset
                                                    .columns
                                                    .entry(col_key.to_owned())
                                                    .or_default();
                                                if is_new_tick {
                                                    entry.push(val);
                                                } else if let Some(last) = entry.last_mut() {
                                                    *last = val;
                                                } else {
                                                    entry.push(val);
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            if is_new_tick {
                                self.dataset.ticks.push(format!("t{tick_num}"));
                            }
                            if rest.contains("grid_w=") {
                                self.map
                                    .check_board(self.dataset.grid_w, self.dataset.grid_h);
                            }
                        } else if let Some(rest) = line.strip_prefix("ENTITIES|") {
                            let mut entities = Vec::new();
                            for item in rest.split('|') {
                                let f: Vec<&str> = item.split(',').collect();
                                if f.len() >= 10 {
                                    let team = f[2].to_owned();
                                    let def_b = if team == "red" { 90 } else { 270 };
                                    entities.push(EntitySnap {
                                        id: f[0].to_owned(),
                                        kind: f[1].to_owned(),
                                        team,
                                        x: f[3].parse().unwrap_or(0),
                                        y: f[4].parse().unwrap_or(0),
                                        shield: f[5].parse().unwrap_or(0),
                                        destroyed: f[6] == "1",
                                        ammo: f[7].parse().unwrap_or(0),
                                        fuel: f[8].parse().unwrap_or(0),
                                        food: f[9].parse().unwrap_or(0),
                                        bearing: f
                                            .get(10)
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(def_b),
                                        radar: f.get(11).and_then(|s| s.parse().ok()).unwrap_or(5),
                                        med: f.get(12).and_then(|s| s.parse().ok()).unwrap_or(0),
                                        max_shield: f
                                            .get(13)
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0),
                                        ammo_cap: f
                                            .get(14)
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0),
                                        fuel_cap: f
                                            .get(15)
                                            .and_then(|s| s.parse().ok())
                                            .unwrap_or(0),
                                    });
                                }
                            }
                            self.dataset.entities = entities;
                        }
                    }
                }
            }
        }
        if closed {
            self.session = None;
            // Game over, stopped or crashed: the sender drains what is queued, bounded.
            self.map.director_ended();
            match self.dataset.sim_state.as_str() {
                "running" => self.dataset.sim_state = "completed".into(),
                "stopping" => self.dataset.sim_state = "stopped".into(),
                "starting" => {
                    self.dataset.sim_state = "error".into();
                    if self.status_banner.starts_with("Running ") {
                        self.status_banner = "hybrid_director exited before starting.".into();
                    }
                }
                _ => {}
            }
        }
        if updated && self.tab >= 1 {
            self.refresh_chart();
        }
        updated
    }
}

impl HasArchitectureView for Page {
    fn arch(&self) -> &ArchitectureView {
        &self.arch
    }
    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.arch
    }
    fn canvas_key(&mut self, ev: &KeyEvent) -> bool {
        self.arch.key(ev)
    }
}

fn poll(p: &mut Page, now: f64, tx: &mut Tx) -> bool {
    let mut changed = p.drain_stream() | p.manager.poll();
    let (map_changed, event) = p.map.poll();
    changed |= map_changed;
    match event {
        rch_map::Event::Ready => match p.pending_start.take() {
            Some(command) => {
                p.status_banner = "Map sharing ready; starting the game.".into();
                p.launch_director(command);
            }
            None => p.map.stop(),
        },
        rch_map::Event::ArmFailed(error) => {
            p.pending_start = None;
            p.map.arm_error = Some(error);
            p.dataset.sim_state = "stopped".into();
        }
        rch_map::Event::None => {}
    }
    if p.pending_start.is_some() && !p.map.active() {
        // Sharing was cancelled before the sender was ready: nothing was started.
        p.pending_start = None;
        p.dataset.sim_state = "stopped".into();
        p.status_banner = "Map sharing cancelled; the game was not started.".into();
        changed = true;
    }
    if matches!(p.tab, 3 | 4) {
        let (w, h) = *p.arch_size.lock().unwrap();
        if w > 100.0
            && h > 100.0
            && ((w - p.arch.size.0).abs() > 2.0 || (h - p.arch.size.1).abs() > 2.0)
        {
            p.fit_arch_to_page(w, h);
            changed = true;
        }
    }
    if p.session.is_some() || p.manager.job.is_some() || p.map.busy() || matches!(p.tab, 3 | 4) {
        tx.wake_at(now + 0.12);
    }
    changed
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NatoKind {
    GroundUnit,
    MedicalUnit,
    Logistics,
    Facility,
    Armored,
    Aerial,
}

impl NatoKind {
    fn from_entity_kind(kind: &str) -> Option<Self> {
        match kind {
            "GroundUnit" => Some(Self::GroundUnit),
            "MedicalUnit" => Some(Self::MedicalUnit),
            "LogisticsUnit" => Some(Self::Logistics),
            "SupplyDepot" => Some(Self::Facility),
            "ArmoredUnit" => Some(Self::Armored),
            "AerialUnit" => Some(Self::Aerial),
            _ => None,
        }
    }
}

/// Draw a NATO APP-6D / MIL-STD-2525D unit or installation symbol onto `shape`.
///
/// - **Friendly (Blue):** Rectangle frame in NATO blue; **Hostile (Red):** 45° diamond in NATO red.
/// - **Ground Unit (Infantry):** Crossed saltire (`X`).
/// - **Medical Unit:** Full-frame orthogonal Medical Cross (`+`).
/// - **Logistics Unit (Supply):** Horizontal supply bar across the lower third.
/// - **Facility (Supply Depot / Installation):** Solid installation rectangle centered on top of
///   the frame + horizontal supply bar inside.
/// - **Armored Unit:** Armour track oval.
/// - **Aerial Unit:** Wing chevron with a fuselage line (information-only piece).
/// - **Direction of Movement (Field Q):** Stem from bottom-center of frame angled along `bearing`
///   (degrees clockwise from North) with an arrowhead.
#[allow(clippy::too_many_arguments)]
fn draw_nato_symbol(
    mut shape: Shape,
    cx: f32,
    cy: f32,
    size: f32,
    hostile: bool,
    kind: NatoKind,
    bearing: Option<i64>,
    destroyed: bool,
    is_light: bool,
) -> Shape {
    let (fill_col, ink_col) = if destroyed {
        if is_light {
            (
                Color::p3a(0.76, 0.78, 0.82, 0.72),
                Color::p3a(0.32, 0.34, 0.38, 0.90),
            )
        } else {
            (
                Color::p3a(0.28, 0.30, 0.34, 0.70),
                Color::p3a(0.68, 0.70, 0.74, 0.85),
            )
        }
    } else if hostile {
        (
            Color::p3a(0.95, 0.42, 0.42, 0.96),
            Color::p3a(0.22, 0.03, 0.03, 1.0),
        )
    } else {
        (
            Color::p3a(0.45, 0.82, 0.98, 0.96),
            Color::p3a(0.04, 0.14, 0.24, 1.0),
        )
    };

    let stroke_w = (size * 0.095).clamp(1.0, 1.8);
    let hw = size * 0.56;
    let hh = size * 0.38;
    let d = size * 0.52;

    // 1. Affiliation Frame (Friendly Rectangle / Hostile Diamond).
    let frame: Vec<[f32; 2]> = if hostile {
        vec![[cx, cy - d], [cx + d, cy], [cx, cy + d], [cx - d, cy]]
    } else {
        vec![
            [cx - hw, cy - hh],
            [cx + hw, cy - hh],
            [cx + hw, cy + hh],
            [cx - hw, cy + hh],
        ]
    };
    shape = shape.fill(frame.clone(), fill_col);
    for i in 0..4 {
        shape = shape.line(
            frame[i],
            frame[(i + 1) % 4],
            stroke_w,
            LineCap::Round,
            ink_col,
        );
    }

    // 2. Installation Indicator (solid bar centered on top of frame for SupplyDepot / Facility).
    if kind == NatoKind::Facility {
        let top_y = if hostile { cy - d } else { cy - hh };
        let bw = size * 0.40;
        let bh = (size * 0.18).max(2.0);
        let inst = vec![
            [cx - bw * 0.5, top_y - bh],
            [cx + bw * 0.5, top_y - bh],
            [cx + bw * 0.5, top_y],
            [cx - bw * 0.5, top_y],
        ];
        shape = shape.fill(inst, ink_col);
    }

    // 3. Main Functional Icon inside the frame.
    let icon_w = (stroke_w * 0.95).max(1.0);
    match kind {
        NatoKind::GroundUnit => {
            // Infantry crossed saltire (X).
            if hostile {
                let m = d * 0.5;
                shape = shape
                    .line(
                        [cx - m, cy - m],
                        [cx + m, cy + m],
                        icon_w,
                        LineCap::Butt,
                        ink_col,
                    )
                    .line(
                        [cx + m, cy - m],
                        [cx - m, cy + m],
                        icon_w,
                        LineCap::Butt,
                        ink_col,
                    );
            } else {
                shape = shape
                    .line(
                        [cx - hw, cy - hh],
                        [cx + hw, cy + hh],
                        icon_w,
                        LineCap::Butt,
                        ink_col,
                    )
                    .line(
                        [cx + hw, cy - hh],
                        [cx - hw, cy + hh],
                        icon_w,
                        LineCap::Butt,
                        ink_col,
                    );
            }
        }
        NatoKind::MedicalUnit => {
            // Health Service Support full-frame orthogonal Medical Cross (+).
            let rx = if hostile { d * 0.85 } else { hw };
            let ry = if hostile { d * 0.85 } else { hh };
            shape = shape
                .line(
                    [cx - rx, cy],
                    [cx + rx, cy],
                    icon_w * 1.15,
                    LineCap::Butt,
                    ink_col,
                )
                .line(
                    [cx, cy - ry],
                    [cx, cy + ry],
                    icon_w * 1.15,
                    LineCap::Butt,
                    ink_col,
                );
        }
        NatoKind::Logistics | NatoKind::Facility => {
            // Supply horizontal bar across lower third of frame.
            if hostile {
                let y_bar = cy + d * 0.34;
                let span = d - d * 0.34;
                shape = shape.line(
                    [cx - span, y_bar],
                    [cx + span, y_bar],
                    icon_w * 1.1,
                    LineCap::Butt,
                    ink_col,
                );
            } else {
                let y_bar = cy + hh * 0.34;
                shape = shape.line(
                    [cx - hw, y_bar],
                    [cx + hw, y_bar],
                    icon_w * 1.1,
                    LineCap::Butt,
                    ink_col,
                );
            }
        }
        NatoKind::Armored => {
            // Armour track: an oval drawn as a 16-segment polyline.
            let (rx, ry) = if hostile {
                (d * 0.55, d * 0.30)
            } else {
                (hw * 0.70, hh * 0.55)
            };
            let pt = |i: usize| {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                [cx + rx * a.cos(), cy + ry * a.sin()]
            };
            for i in 0..16 {
                shape = shape.line(pt(i), pt(i + 1), icon_w, LineCap::Round, ink_col);
            }
        }
        NatoKind::Aerial => {
            // Wing chevron (^) over a short fuselage line.
            let m = if hostile { d * 0.5 } else { hh * 0.8 };
            shape = shape
                .line(
                    [cx - m, cy + m * 0.4],
                    [cx, cy - m * 0.4],
                    icon_w,
                    LineCap::Round,
                    ink_col,
                )
                .line(
                    [cx, cy - m * 0.4],
                    [cx + m, cy + m * 0.4],
                    icon_w,
                    LineCap::Round,
                    ink_col,
                )
                .line(
                    [cx, cy - m * 0.8],
                    [cx, cy + m * 0.8],
                    icon_w,
                    LineCap::Round,
                    ink_col,
                );
        }
    }

    // 4. Direction of Movement Indicator (Field Q) for live mobile units.
    // (Destroyed units are shown in grey without a movement arrow.)
    if !destroyed
        && kind != NatoKind::Facility
        && let Some(deg) = bearing
    {
        let arrow_col = if is_light {
            Color::p3a(0.08, 0.10, 0.14, 0.92)
        } else {
            Color::p3a(0.96, 0.97, 0.99, 0.92)
        };
        let bottom_y = if hostile { cy + d } else { cy + hh };
        let stem_y = bottom_y + size * 0.24;
        let rad = (deg as f32).to_radians();
        let ux = rad.sin();
        let uy = -rad.cos();
        let len = size * 0.62;
        let tip = [cx + ux * len, stem_y + uy * len];
        let head = (size * 0.24).max(2.5);
        let back_x = tip[0] - ux * head;
        let back_y = tip[1] - uy * head;
        let perp_x = -uy * (head * 0.55);
        let perp_y = ux * (head * 0.55);
        shape = shape
            .line(
                [cx, bottom_y],
                [cx, stem_y],
                stroke_w,
                LineCap::Round,
                arrow_col,
            )
            .line([cx, stem_y], tip, stroke_w, LineCap::Round, arrow_col)
            .line(
                tip,
                [back_x + perp_x, back_y + perp_y],
                stroke_w,
                LineCap::Round,
                arrow_col,
            )
            .line(
                tip,
                [back_x - perp_x, back_y - perp_y],
                stroke_w,
                LineCap::Round,
                arrow_col,
            );
    }

    shape
}

fn nato_swatch(
    hostile: bool,
    kind: NatoKind,
    bearing: Option<i64>,
    destroyed: bool,
    is_light: bool,
) -> El {
    let shape = draw_nato_symbol(
        Shape::new(),
        14.0,
        12.0,
        14.0,
        hostile,
        kind,
        bearing,
        destroyed,
        is_light,
    );
    canvas(shape).size(28.0, 26.0).a11y_hidden()
}

fn cell_visible_to(entities: &[EntitySnap], x: i64, y: i64, viewer_team: &str) -> bool {
    entities.iter().any(|e| {
        !e.destroyed && e.team == viewer_team && e.radar > 0 && {
            let dx = e.x - x;
            let dy = e.y - y;
            dx * dx + dy * dy <= e.radar * e.radar
        }
    })
}

// Command and bar icons: SVG path data on a 24-point grid, stroked 2 wide (the approved mock-up's).
const I_START: &str = "M7 4v16l13-8Z";
const I_RERUN: &str = "M21 12a9 9 0 1 1-3-6.7L21 8M21 3v5h-5";
const I_PAUSE: &str = "M9 5v14M15 5v14";
const I_STOP: &str = "M7 6h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1Z";
const I_SHORTER: &str = "m11 19-7-7 7-7M20 19l-7-7 7-7";
const I_LONGER: &str = "m13 5 7 7-7 7M4 5l7 7-7 7";
const I_SPEED: &str = "m12 14 4-4M5.2 18a9 9 0 1 1 13.6 0";
const I_SUPPLY: &str = "m21 8-9-5-9 5v8l9 5 9-5ZM3 8l9 5 9-5M12 13v8";
const I_SERVICE: &str = "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z";
const I_DELAY: &str = "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0ZM12 7v5l3 2";
const I_AI: &str = "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2ZM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4";
const I_FOG: &str =
    "M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12ZM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0Z";
const I_SEED: &str = "M4 9h16M4 15h16M10 3 8 21M16 3l-2 18";
const I_EXPORT: &str = "M12 3v12M7 10l5 5 5-5M5 21h14";
const I_KEY: &str = "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01";
const I_SHIELD: &str = "M12 3 5 6v6c0 4.5 3 7.5 7 9 4-1.5 7-4.5 7-9V6Z";
const I_THEME_AUTO: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18ZM12 3v18";
const I_THEME_SUN: &str = "M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8ZM12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41";
const I_THEME_MOON: &str = "M21 12.79A9 9 0 1 1 11.21 3a7 7 0 0 0 9.79 9.79Z";

/// The four resources (ammo, fuel, food, med): name, icon and bar colour, the same on unit cards,
/// the depot stocks and the key.
const RES: [(&str, &str, [f32; 3]); 4] = [
    (
        "Ammo",
        "M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM12 2v5M12 17v5M2 12h5M17 12h5",
        [0.95, 0.64, 0.16],
    ),
    (
        "Fuel",
        "M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11Z",
        [0.20, 0.68, 0.95],
    ),
    (
        "Food",
        "M6 3v6a2 2 0 0 0 4 0V3M8 11v10M17 3c-2 1.5-3 4-3 7h3v11",
        [0.32, 0.78, 0.44],
    ),
    ("Med", "M9 4h6v5h5v6h-5v5H9v-5H4V9h5Z", [0.92, 0.28, 0.62]),
];

fn rgb([r, g, b]: [f32; 3]) -> Color {
    Color::p3a(r, g, b, 1.0)
}

/// `d` drawn `side` points square in `colour`; decorative, so out of the accessibility tree.
fn icon(d: &str, side: f32, colour: Color) -> El {
    // Stroke widths stay in points under a view box: scale the grid's 2 with the icon.
    canvas(Shape::new().view_box(24.0, 24.0).stroke_svg(
        d,
        2.0 * side / 24.0,
        LineCap::Round,
        colour,
    ))
    .size(side, side)
    .a11y_hidden()
}

/// The side's marker, as on the map: a red square or a blue dot.
fn side_mark(red: bool) -> El {
    let m = col().size(9.0, 9.0);
    if red {
        m.radius(2.0).fill(Color::p3a(0.78, 0.20, 0.20, 0.95))
    } else {
        m.radius(4.5).fill(Color::p3a(0.16, 0.40, 0.82, 0.95))
    }
}

fn panel(k: &Skin) -> El {
    col()
        .gap(k.s(8.0))
        .padding(k.s(12.0))
        .radius(6.0)
        .fill(k.surface)
        .border(1.0, k.c.border_base)
}

/// A compact 36-point command: `name` is its tooltip and accessible label; it shows the icon `d`
/// (none when empty), the side marker `mark` and `value`. `on` is the quiet selected style.
fn command(
    name: String,
    d: &'static str,
    mark: Option<bool>,
    value: String,
    on: bool,
    k: &Skin,
) -> Button {
    let link = k.link;
    Button::new(name.clone())
        .help(name)
        .variant(if on {
            ButtonVariant::Neutral
        } else {
            ButtonVariant::Outline
        })
        .control_size(ControlSize::ExtraLarge)
        .label_with(move |font, ink| {
            let ink = if on { link } else { ink };
            row()
                .gap(6.0)
                .center_y()
                .children((!d.is_empty()).then(|| icon(d, 18.0, ink)))
                .children(mark.map(side_mark))
                .children((!value.is_empty()).then(|| text(value).font(font).color(ink)))
        })
}

/// A bar that fills the width its row leaves it, `ratio` of it filled.
fn progress_bar(ratio: f32, height: f32, fill: Color, track: Color) -> El {
    let clamped = ratio.clamp(0.0, 1.0);
    row()
        .w(0.0)
        .grow(1.0)
        .h(height)
        .radius(height * 0.5)
        .fill(track)
        .child(
            col()
                .w_frac(clamped)
                .min_w(if clamped > 0.0 { 2.0 } else { 0.0 })
                .h(height)
                .radius(height * 0.5)
                .fill(fill),
        )
}

fn unit_card(e: &EntitySnap, selected: bool, k: &Skin) -> El {
    let is_red = e.team == "red";
    let badge_bg = if e.destroyed {
        Color::p3a(0.32, 0.32, 0.34, 0.9)
    } else if is_red {
        match e.kind.as_str() {
            "LogisticsUnit" => Color::p3a(0.84, 0.44, 0.14, 0.95),
            "MedicalUnit" => Color::p3a(0.84, 0.24, 0.52, 0.95),
            "ArmoredUnit" => Color::p3a(0.52, 0.10, 0.12, 0.95),
            "AerialUnit" => Color::p3a(0.70, 0.36, 0.62, 0.95),
            _ => Color::p3a(0.78, 0.20, 0.20, 0.95),
        }
    } else {
        match e.kind.as_str() {
            "LogisticsUnit" => Color::p3a(0.12, 0.60, 0.64, 0.95),
            "MedicalUnit" => Color::p3a(0.26, 0.58, 0.92, 0.95),
            "ArmoredUnit" => Color::p3a(0.08, 0.20, 0.52, 0.95),
            "AerialUnit" => Color::p3a(0.36, 0.44, 0.80, 0.95),
            _ => Color::p3a(0.16, 0.40, 0.82, 0.95),
        }
    };

    let shield_max = if e.max_shield > 0 {
        e.max_shield
    } else if e.kind == "SupplyDepot" {
        14
    } else {
        8
    };
    let shield_ratio = if e.destroyed {
        0.0
    } else {
        (e.shield as f32 / shield_max as f32).clamp(0.0, 1.0)
    };
    let shield_color = if shield_ratio > 0.6 {
        Color::p3a(0.22, 0.74, 0.38, 1.0)
    } else if shield_ratio > 0.3 {
        Color::p3a(0.92, 0.68, 0.18, 1.0)
    } else {
        Color::p3a(0.86, 0.24, 0.24, 1.0)
    };
    let critical = !e.destroyed && shield_ratio <= 0.3;
    let track = k.c.layer_02;

    let label =
        e.id.replace("red-", "R")
            .replace("blue-", "B")
            .replace("log-", "L")
            .replace("med-", "M")
            .replace("armor-", "A")
            .replace("air-", "F")
            .replace("depot", "DEP");

    let badge = col()
        .size(44.0, 20.0)
        .radius(4.0)
        .fill(badge_bg)
        .center()
        .child(
            text(label.clone())
                .font(k.ty.small_medium)
                .color(Color::WHITE),
        );

    // (resource index, value, capacity) per bar.
    let (a_max, f_max, fd_max) = match e.kind.as_str() {
        "LogisticsUnit" => (30, 100, 40),
        _ => (3, 10, 4),
    };
    let ammo = (0, e.ammo, a_max);
    let fuel = (1, e.fuel, f_max);
    let food = (2, e.food, fd_max);
    // 2.1 kinds: one bar per resource the director says the piece can carry (aircraft: fuel only).
    let declared: Vec<(usize, i64, i64)> = [(0, e.ammo, e.ammo_cap), (1, e.fuel, e.fuel_cap)]
        .into_iter()
        .filter(|(_, _, cap)| *cap > 0)
        .collect();
    let resources = match e.kind.as_str() {
        _ if !declared.is_empty() => declared,
        "SupplyDepot" => vec![],
        "MedicalUnit" => vec![(3, e.med, 8)],
        "LogisticsUnit" => vec![ammo, fuel, food, (3, e.med, 16)],
        _ => vec![ammo, fuel, food],
    };
    // A bar with its value as text at its right, e.g. "2/3".
    let bar = |name: &str, d: &str, ratio: f32, colour: Color, value: String| {
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .help(format!("{name} {value}"))
            .child(icon(d, 13.0, k.c.text_weak))
            .child(progress_bar(ratio, 8.0, colour, track))
            .child(
                col()
                    .w(38.0)
                    .child(text(value).font(k.ty.small).color(k.c.text_weak)),
            )
    };
    let (word, word_colour) = if e.destroyed {
        ("Destroyed", k.c.text_weak)
    } else if critical {
        ("Critical", k.c.danger.fg)
    } else {
        ("", k.c.text_weak)
    };

    // Sized by its force panel's grid: half the width, an eighth of the height.
    col()
        .gap(3.0)
        .padding(6.0)
        .radius(6.0)
        .fill(if e.destroyed {
            Color::TRANSPARENT
        } else {
            k.c.layer_01
        })
        .border(
            if selected { 2.0 } else { 1.0 },
            if selected {
                k.accent
            } else if critical {
                k.c.danger.border
            } else {
                k.c.border_base
            },
        )
        // Pressing selects the unit on the map; pressing the selected card clears it.
        .role("button")
        .label(format!(
            "Select {label} on the map{}",
            if selected { ", selected" } else { "" }
        ))
        .focusable(true)
        .focus_selected(selected)
        .on_press({
            let id = e.id.clone();
            move |s: &mut Page| {
                s.selected_unit = if s.selected_unit.as_ref() == Some(&id) {
                    None
                } else {
                    Some(id.clone())
                };
            }
        })
        .press_on_return()
        .child(
            row()
                .w_full()
                .center_y()
                .child(badge)
                .child(col().grow(1.0))
                .child(text(word).font(k.ty.small_medium).color(word_colour)),
        )
        .child(bar(
            "Shield",
            I_SHIELD,
            shield_ratio,
            shield_color,
            format!("{}/{shield_max}", e.shield),
        ))
        .children(resources.into_iter().map(|(i, v, max)| {
            let (name, d, c) = RES[i];
            let ratio = (v as f32 / max as f32).clamp(0.0, 1.0);
            bar(name, d, ratio, rgb(c), format!("{v}/{max}"))
        }))
}

fn tactical_map_view(p: &Page, k: &Skin, is_light: bool) -> El {
    let zone_fill = if is_light {
        Color::p3a(0.92, 0.72, 0.18, 0.48)
    } else {
        Color::p3a(0.88, 0.68, 0.16, 0.42)
    };
    let fog_fill = if is_light {
        Color::p3a(0.78, 0.81, 0.86, 0.92)
    } else {
        Color::p3a(0.08, 0.09, 0.12, 0.96)
    };
    let selected_stroke = if is_light {
        Color::p3a(0.08, 0.10, 0.14, 0.95)
    } else {
        Color::WHITE
    };

    let viewer_team = match p.fog_mode {
        FogMode::Omniscient => None,
        FogMode::RedView => Some("red"),
        FogMode::BlueView => Some("blue"),
    };

    let w = p.dataset.grid_w;
    let h = p.dataset.grid_h;
    let pad = 6.0f32;
    let hex_border = if is_light {
        k.c.border_base.alpha(0.55)
    } else {
        k.c.border_base.alpha(0.35)
    };
    let cell_bg = k.c.layer_01;
    let crosshair_bg = k.accent.alpha(0.14);
    let zone_diamond_col = if is_light {
        Color::p3a(0.62, 0.42, 0.04, 0.90)
    } else {
        Color::p3a(0.98, 0.84, 0.36, 0.95)
    };

    // Snapshot data for the dynamic full-width stretched hex canvas.
    let entities_for_draw = p.dataset.entities.clone();
    let selected_for_draw = p.selected_unit.clone();
    let viewer_team_owned = viewer_team.map(str::to_owned);

    let hex_board = canvas_with(move |[avail_w, avail_h], _scale| {
        let mut hex_shape = Shape::new();
        if avail_w < 20.0 || avail_h < 20.0 || w <= 0 || h <= 0 {
            return hex_shape;
        }
        // Keep the 60×43 board unchanged; stretch horizontally across the full available width
        // while fitting all rows cleanly inside the available vertical space.
        let hex_w = ((avail_w - 2.0 * pad) / (w as f32 + 0.5)).max(4.0);
        let hex_rx = hex_w * 0.5;
        let hex_ry = ((avail_h - 2.0 * pad) / (2.0 + 1.5 * h.saturating_sub(1) as f32)).max(4.0);
        let row_dy = 1.5 * hex_ry;
        let rx_draw = (hex_rx - 0.55).max(2.0);
        let ry_draw = (hex_ry - 0.55).max(2.0);

        let vt = viewer_team_owned.as_deref();
        let picked_entity = selected_for_draw
            .as_ref()
            .and_then(|id| entities_for_draw.iter().find(|e| &e.id == id))
            .filter(|e| {
                vt.is_none_or(|t| e.team == t || cell_visible_to(&entities_for_draw, e.x, e.y, t))
            });
        let picked = picked_entity.map(|e| (e.x, e.y));

        let hex_polygon = |cx: f32, cy: f32, rx: f32, ry: f32| -> Vec<[f32; 2]> {
            vec![
                [cx, cy - ry],
                [cx + rx, cy - ry * 0.5],
                [cx + rx, cy + ry * 0.5],
                [cx, cy + ry],
                [cx - rx, cy + ry * 0.5],
                [cx - rx, cy - ry * 0.5],
            ]
        };

        let mut picked_outline: Option<Vec<[f32; 2]>> = None;
        let mut zone_centers: Vec<(f32, f32)> = Vec::new();
        let mut nato_draws: Vec<(f32, f32, bool, NatoKind, Option<i64>, bool)> = Vec::new();

        for y in 0..h {
            for x in 0..w {
                let in_sight = vt.is_none_or(|t| cell_visible_to(&entities_for_draw, x, y, t));

                let occupant = picked_entity
                    .filter(|e| e.x == x && e.y == y)
                    .or_else(|| {
                        entities_for_draw.iter().find(|e| {
                            e.x == x
                                && e.y == y
                                && e.kind != "GameZone"
                                && !e.destroyed
                                && (in_sight || vt.is_some_and(|t| e.team == t))
                        })
                    })
                    .or_else(|| {
                        entities_for_draw.iter().find(|e| {
                            e.x == x
                                && e.y == y
                                && e.kind != "GameZone"
                                && (in_sight || vt.is_some_and(|t| e.team == t))
                        })
                    })
                    .or_else(|| {
                        entities_for_draw
                            .iter()
                            .find(|e| e.x == x && e.y == y && e.kind == "GameZone")
                    });

                let cx = pad + hex_w * (x as f32 + if y % 2 != 0 { 1.0 } else { 0.5 });
                let cy = pad + hex_ry + (y as f32) * row_dy;

                let mut bg = if in_sight {
                    if picked.is_some_and(|(px, py)| px == x || py == y) {
                        crosshair_bg
                    } else {
                        cell_bg
                    }
                } else {
                    fog_fill
                };

                if let Some(e) = occupant {
                    if e.kind == "GameZone" {
                        bg = if in_sight { zone_fill } else { fog_fill };
                        if in_sight {
                            zone_centers.push((cx, cy));
                        }
                    } else if let Some(nato_kind) = NatoKind::from_entity_kind(&e.kind) {
                        let hostile = e.team == "red";
                        let bearing =
                            (!e.destroyed && nato_kind != NatoKind::Facility).then_some(e.bearing);
                        nato_draws.push((cx, cy, hostile, nato_kind, bearing, e.destroyed));
                    }
                }

                let verts = hex_polygon(cx, cy, rx_draw, ry_draw);
                hex_shape = hex_shape.fill(verts.clone(), bg);
                for i in 0..6 {
                    hex_shape = hex_shape.line(
                        verts[i],
                        verts[(i + 1) % 6],
                        0.75,
                        LineCap::Round,
                        hex_border,
                    );
                }

                if picked == Some((x, y)) {
                    picked_outline = Some(hex_polygon(cx, cy, rx_draw + 0.6, ry_draw + 0.6));
                }
            }
        }

        // Subtle crisp objective marker on visible GameZone cells.
        let zr = (hex_ry * 0.34).clamp(3.0, 6.0);
        for (zx, zy) in zone_centers {
            hex_shape = hex_shape.fill(
                vec![[zx, zy - zr], [zx + zr, zy], [zx, zy + zr], [zx - zr, zy]],
                zone_diamond_col,
            );
        }

        if let Some(hi) = picked_outline {
            for i in 0..6 {
                hex_shape =
                    hex_shape.line(hi[i], hi[(i + 1) % 6], 2.2, LineCap::Round, selected_stroke);
            }
        }

        // Keep NATO symbols crisp and undistorted even when hexes stretch horizontally.
        let sym_size = (hex_ry.min(hex_rx * 1.15) * 1.24).max(11.0);
        for (cx, cy, hostile, kind, bearing, destroyed) in nato_draws {
            hex_shape = draw_nato_symbol(
                hex_shape, cx, cy, sym_size, hostile, kind, bearing, destroyed, is_light,
            );
        }
        hex_shape
    })
    .absolute(0.0, 0.0)
    .w_full()
    .h_full()
    .on_drag(move |s: &mut Page, g: &mut Drag, _: &mut Tx| {
        if g.phase != Phase::Up || g.cancelled() || g.dx.abs() >= 6.0 || g.dy.abs() >= 6.0 {
            return;
        }
        let gw = s.dataset.grid_w;
        let gh = s.dataset.grid_h;
        if g.w < 20.0 || g.h < 20.0 || gw <= 0 || gh <= 0 {
            return;
        }
        let hex_w = ((g.w - 2.0 * pad) / (gw as f32 + 0.5)).max(4.0);
        let hex_rx = hex_w * 0.5;
        let hex_ry = ((g.h - 2.0 * pad) / (2.0 + 1.5 * gh.saturating_sub(1) as f32)).max(4.0);
        let row_dy = 1.5 * hex_ry;
        let max_d2 = (hex_rx.max(hex_ry) * 1.25).powi(2);

        let vt = match s.fog_mode {
            FogMode::Omniscient => None,
            FogMode::RedView => Some("red"),
            FogMode::BlueView => Some("blue"),
        };

        let mut best: Option<(bool, f32, String, String, String)> = None;
        for e in &s.dataset.entities {
            if e.kind == "GameZone" {
                continue;
            }
            let visible =
                vt.is_none_or(|t| e.team == t || cell_visible_to(&s.dataset.entities, e.x, e.y, t));
            if !visible {
                continue;
            }
            let cx = pad + hex_w * (e.x as f32 + if e.y % 2 != 0 { 1.0 } else { 0.5 });
            let cy = pad + hex_ry + (e.y as f32) * row_dy;
            let dx = g.x - cx;
            let dy = g.y - cy;
            let d2 = dx * dx + dy * dy;
            if d2 <= max_d2 {
                let alive = !e.destroyed;
                let better = match &best {
                    None => true,
                    Some((b_alive, b_d2, ..)) => {
                        (alive && !b_alive) || (alive == *b_alive && d2 < *b_d2)
                    }
                };
                if better {
                    best = Some((alive, d2, e.id.clone(), e.team.clone(), e.kind.clone()));
                }
            }
        }

        if let Some((_, _, id, team, kind)) = best {
            s.selected_unit = Some(id.clone());
            if team == "red" {
                s.red_force_open = true;
            } else if team == "blue" {
                s.blue_force_open = true;
            }
            s.status_banner = format!("Selected {id} ({kind})");
        } else {
            s.selected_unit = None;
        }
    });

    let d = &p.dataset;
    let team_counts = |team: &str, other: &str| -> (usize, usize) {
        let mut total = 0usize;
        let mut alive = 0usize;
        for e in &d.entities {
            if e.kind != "GameZone"
                && e.team == team
                && (viewer_team != Some(other) || cell_visible_to(&d.entities, e.x, e.y, other))
            {
                total += 1;
                if !e.destroyed {
                    alive += 1;
                }
            }
        }
        (alive, total)
    };
    let (red_alive_cnt, red_total_cnt) = team_counts("red", "blue");
    let (blue_alive_cnt, blue_total_cnt) = team_counts("blue", "red");

    // A side's depot stocks on one line: icon and value per resource.
    let stocks_line = |side: &str| {
        row()
            .w_full()
            .flex_wrap()
            .gap(k.s(10.0))
            .center_y()
            .children(RES.iter().map(|(name, icon_d, c)| {
                let key = if *name == "Med" {
                    "medical_supplies".to_owned()
                } else {
                    name.to_lowercase()
                };
                let v = d.last_val(&format!("sd.{side}_{key}"));
                row()
                    .gap(4.0)
                    .center_y()
                    .help(format!("Depot {name}: {v:.0}"))
                    .child(icon(icon_d, 13.0, rgb(*c)))
                    .child(
                        text(format!("{v:.0}"))
                            .font(k.ty.small)
                            .color(k.c.text_strong),
                    )
            }))
    };

    let floating_force = |team: &str, other: &str, title: &str| {
        let is_red = team == "red";
        let shown: Vec<&EntitySnap> = d
            .entities
            .iter()
            .filter(|e| {
                e.kind != "GameZone"
                    && e.team == team
                    && (viewer_team != Some(other) || cell_visible_to(&d.entities, e.x, e.y, other))
            })
            .collect();
        let alive = shown.iter().filter(|e| !e.destroyed).count();
        col()
            .w(292.0)
            .h_full()
            .gap(k.s(8.0))
            .padding(k.s(10.0))
            .radius(8.0)
            .fill(k.surface.alpha(0.95))
            .border(1.0, k.c.border_base)
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .center_y()
                    .child(side_mark(is_red))
                    .child(k.overline(
                        &format!("{title} force · {alive} of {} alive", shown.len()),
                        k.c.text_weak,
                    ))
                    .child(col().grow(1.0))
                    .child(
                        Button::new("Hide")
                            .variant(ButtonVariant::Ghost)
                            .control_size(ControlSize::Small)
                            .on_press(move |s: &mut Page| {
                                if is_red {
                                    s.red_force_open = false;
                                } else {
                                    s.blue_force_open = false;
                                }
                            })
                            .build(k),
                    ),
            )
            .child(stocks_line(team))
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .gap(6.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .children(shown.chunks(2).map(|line| {
                        row()
                            .w_full()
                            .gap(6.0)
                            .items_stretch()
                            .children(line.iter().map(|e| {
                                unit_card(e, p.selected_unit.as_ref() == Some(&e.id), k)
                                    .w(0.0)
                                    .grow(1.0)
                            }))
                            .children((line.len()..2).map(|_| col().w(0.0).grow(1.0)))
                    })),
            )
    };

    let key_row = |mark: El, words: &str| {
        row()
            .gap(8.0)
            .center_y()
            .child(mark)
            .child(text(words.to_owned()).font(k.ty.small).color(k.c.text_weak))
    };
    let swatch = |d: &str, c: Color| {
        row()
            .gap(6.0)
            .center_y()
            .child(icon(d, 13.0, k.c.text_weak))
            .child(col().size(14.0, 6.0).radius(3.0).fill(c))
    };
    let cell = |bg: Color, fg: Color, tag: &str| {
        col()
            .size(18.0, 18.0)
            .radius(2.0)
            .fill(bg)
            .center()
            .child(text(tag.to_owned()).font(k.ty.small).color(fg))
    };
    let nato_pair = |kind: NatoKind, bearing: Option<i64>| {
        row()
            .gap(2.0)
            .center_y()
            .child(nato_swatch(false, kind, bearing, false, is_light))
            .child(nato_swatch(true, kind, bearing, false, is_light))
    };
    let bars_key = col()
        .w(296.0)
        .grow(1.0)
        .gap(8.0)
        .child(key_row(
            swatch(I_SHIELD, Color::p3a(0.22, 0.74, 0.38, 1.0)),
            "Shield: green, then amber, then red as it drops",
        ))
        .children(
            RES.iter()
                .map(|(name, d, c)| key_row(swatch(d, rgb(*c)), name)),
        )
        .child(
            text(
                "Bars are full at the unit's capacity. A red border marks a shield at 30% or less.",
            )
            .font(k.ty.small)
            .color(k.c.text_weak),
        );
    let map_key = col()
        .w(296.0)
        .grow(1.0)
        .gap(6.0)
        .child(key_row(
            nato_pair(NatoKind::GroundUnit, Some(90)),
            "Ground unit (Infantry X) + Field Q movement arrow",
        ))
        .child(key_row(
            nato_pair(NatoKind::MedicalUnit, None),
            "Medical unit (Health Service Support +)",
        ))
        .child(key_row(
            nato_pair(NatoKind::Logistics, None),
            "Logistics unit (Supply horizontal bar)",
        ))
        .child(key_row(
            nato_pair(NatoKind::Armored, Some(90)),
            "Armored unit (track oval)",
        ))
        .child(key_row(
            nato_pair(NatoKind::Aerial, Some(90)),
            "Aerial unit (wing chevron; information only, flies over cells)",
        ))
        .child(key_row(
            nato_pair(NatoKind::Facility, None),
            "Supply Facility / Depot (Installation top bar + Supply)",
        ))
        .child(key_row(
            nato_swatch(false, NatoKind::GroundUnit, None, true, is_light),
            "Destroyed unit",
        ))
        .child(key_row(
            cell(zone_fill, k.c.text_strong, "Z"),
            "Objective zone",
        ))
        .child(key_row(
            cell(fog_fill, k.c.text_weak, ""),
            "Out of sight (fog of war). Rear attacks deal +2 damage.",
        ));

    let force_toggle = |is_red: bool, open: bool, alive: usize, total: usize| {
        let label = format!(
            "{} force {alive}/{total}",
            if is_red { "Red" } else { "Blue" }
        );
        Button::new(label.clone())
            .variant(if open {
                ButtonVariant::Contrast
            } else {
                ButtonVariant::Outline
            })
            .control_size(ControlSize::Small)
            .label_with(move |font, ink| {
                row()
                    .gap(5.0)
                    .center_y()
                    .child(side_mark(is_red))
                    .child(text(label.clone()).font(font).color(ink))
            })
            .on_press(move |s: &mut Page| {
                if is_red {
                    s.red_force_open = !s.red_force_open;
                } else {
                    s.blue_force_open = !s.blue_force_open;
                }
            })
            .build(k)
    };

    let key_label = if p.key_open { "Hide key" } else { "Show key" };
    let floating_overlays = row()
        .w_full()
        .h_full()
        .padding(10.0)
        .items_start()
        .children(
            p.red_force_open
                .then(|| floating_force("red", "blue", "Red")),
        )
        .child(col().grow(1.0))
        .children(
            p.blue_force_open
                .then(|| floating_force("blue", "red", "Blue")),
        );

    col()
        .w_full()
        .h_full()
        .radius(6.0)
        .fill(k.surface)
        .border(1.0, k.c.border_base)
        .child(
            row()
                .w_full()
                .gap(k.s(10.0))
                .center_y()
                .px(14.0)
                .py(6.0)
                .fill(k.c.layer_02)
                .child(
                    text(format!("Hex Battlefield · {w} × {h}"))
                        .font(k.ty.body_medium)
                        .color(k.c.text_strong),
                )
                .child(
                    text("Click any unit on the map to inspect")
                        .font(k.ty.small)
                        .color(k.c.text_weak),
                )
                .child(col().grow(1.0))
                .child(force_toggle(
                    true,
                    p.red_force_open,
                    red_alive_cnt,
                    red_total_cnt,
                ))
                .child(force_toggle(
                    false,
                    p.blue_force_open,
                    blue_alive_cnt,
                    blue_total_cnt,
                ))
                .child(
                    command(key_label.into(), I_KEY, None, String::new(), p.key_open, k)
                        .control_size(ControlSize::Small)
                        .on_press(|s: &mut Page| s.key_open = !s.key_open)
                        .build(k)
                        .px(5.0),
                ),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(hex_board)
                .child(floating_overlays),
        )
        .children(p.key_open.then(|| {
            row()
                .w_full()
                .gap(k.s(24.0))
                .items_start()
                .padding(k.s(12.0))
                .fill(k.c.layer_02)
                .child(bars_key)
                .child(map_key)
        }))
}

fn timeseries_view(p: &Page, k: &Skin) -> El {
    let ds = &p.dataset;
    let red_col = Color::p3a(0.86, 0.22, 0.22, 1.0);
    let red_area = Color::p3a(0.86, 0.22, 0.22, 0.10);
    let blue_col = Color::p3a(0.16, 0.48, 0.90, 1.0);
    let blue_area = Color::p3a(0.16, 0.48, 0.90, 0.10);
    let grid_col = k.c.border_muted;
    let axis_col = k.c.border_base;

    let chart_card = |title: &str, icon_d: &str, red_key: &str, blue_key: &str| {
        let red_vals: Vec<f64> = ds.columns.get(red_key).cloned().unwrap_or_default();
        let blue_vals: Vec<f64> = ds.columns.get(blue_key).cloned().unwrap_or_default();
        let red_now = red_vals.last().copied().unwrap_or(0.0);
        let blue_now = blue_vals.last().copied().unwrap_or(0.0);
        let max_v = red_vals
            .iter()
            .chain(blue_vals.iter())
            .copied()
            .fold(1.0_f64, f64::max);
        // Round Y-axis ceiling to a clean tick multiple.
        let nice_max = if max_v <= 10.0 {
            10.0
        } else if max_v <= 50.0 {
            (max_v / 10.0).ceil() * 10.0
        } else {
            (max_v / 25.0).ceil() * 25.0
        };
        let first_tick = ds.ticks.first().cloned().unwrap_or_else(|| "t0".into());
        let mid_tick = if ds.ticks.len() >= 3 {
            ds.ticks[ds.ticks.len() / 2].clone()
        } else {
            String::new()
        };
        let last_tick = ds.ticks.last().cloned().unwrap_or_else(|| "t0".into());

        let plot = canvas_with(move |[w, h], _scale| {
            let mut sh = Shape::new();
            if w < 12.0 || h < 12.0 {
                return sh;
            }
            let pad_l = 8.0;
            let pad_r = 10.0;
            let pad_t = 10.0;
            let pad_b = 10.0;
            let pw = (w - pad_l - pad_r).max(1.0);
            let ph = (h - pad_t - pad_b).max(1.0);

            // Horizontal gridlines at 0%, 25%, 50%, 75%, 100%.
            for step in 0..=4 {
                let frac = step as f32 / 4.0;
                let y = pad_t + ph * (1.0 - frac);
                let col = if step == 0 { axis_col } else { grid_col };
                sh = sh.line([pad_l, y], [pad_l + pw, y], 1.0, LineCap::Butt, col);
            }
            // Left Y-axis line.
            sh = sh.line(
                [pad_l, pad_t],
                [pad_l, pad_t + ph],
                1.0,
                LineCap::Butt,
                axis_col,
            );

            let n = red_vals.len().max(blue_vals.len());
            if n == 0 {
                return sh;
            }

            let draw_series = |mut s: Shape, vals: &[f64], line_c: Color, fill_c: Color| -> Shape {
                if vals.is_empty() {
                    return s;
                }
                let denom = (n.saturating_sub(1)).max(1) as f32;
                let mut pts: Vec<[f32; 2]> = Vec::with_capacity(vals.len());
                for (i, &v) in vals.iter().enumerate() {
                    let x = pad_l + (i as f32 / denom) * pw;
                    let norm = (v / nice_max).clamp(0.0, 1.0) as f32;
                    let y = pad_t + ph * (1.0 - norm);
                    pts.push([x, y]);
                }
                // Subtle translucent fill under the curve (trapezoids per segment).
                let base_y = pad_t + ph;
                for seg in pts.windows(2) {
                    s = s.fill(
                        vec![seg[0], seg[1], [seg[1][0], base_y], [seg[0][0], base_y]],
                        fill_c,
                    );
                }
                for seg in pts.windows(2) {
                    s = s.line(seg[0], seg[1], 2.5, LineCap::Round, line_c);
                }
                // Endpoint dot marker.
                if let Some(&[ex, ey]) = pts.last() {
                    let r = 4.0;
                    s = s.fill(
                        vec![[ex, ey - r], [ex + r, ey], [ex, ey + r], [ex - r, ey]],
                        line_c,
                    );
                }
                s
            };

            sh = draw_series(sh, &blue_vals, blue_col, blue_area);
            sh = draw_series(sh, &red_vals, red_col, red_area);
            sh
        })
        .w_full()
        .grow(1.0)
        .min_h(0.0);

        let y_axis = col()
            .h_full()
            .w(38.0)
            .justify_between()
            .py(6.0)
            .child(
                text(format!("{nice_max:.0}"))
                    .font(k.ty.mono)
                    .color(k.c.text_weak),
            )
            .child(
                text(format!("{:.0}", nice_max * 0.5))
                    .font(k.ty.mono)
                    .color(k.c.text_weak),
            )
            .child(text("0").font(k.ty.mono).color(k.c.text_weak));

        let x_axis = row()
            .w_full()
            .pl(42.0)
            .pr(8.0)
            .justify_between()
            .child(text(first_tick).font(k.ty.mono).color(k.c.text_weak))
            .child(text(mid_tick).font(k.ty.mono).color(k.c.text_weak))
            .child(text(last_tick).font(k.ty.mono).color(k.c.text_weak));

        panel(k)
            .grow(1.0)
            .shrink()
            .h_full()
            .min_w(0.0)
            .min_h(0.0)
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(icon(icon_d, 15.0, k.c.text_weak))
                    .child(
                        text(title.to_owned())
                            .font(TextStyle::new(14.0, 600.0))
                            .color(k.c.text_strong),
                    )
                    .child(col().grow(1.0))
                    .child(side_mark(true))
                    .child(
                        text(format!("Red {red_now:.1}"))
                            .font(k.ty.mono)
                            .color(red_col),
                    )
                    .child(col().w(8.0))
                    .child(side_mark(false))
                    .child(
                        text(format!("Blue {blue_now:.1}"))
                            .font(k.ty.mono)
                            .color(blue_col),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .gap(4.0)
                    .child(y_axis)
                    .child(plot),
            )
            .child(x_axis)
    };

    col()
        .w_full()
        .h_full()
        .gap(k.s(10.0))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    text(format!(
                        "{} · Resource Stocks Over Time (Red vs Blue)",
                        ds.title
                    ))
                    .font(TextStyle::new(14.0, 600.0))
                    .color(k.c.text_strong),
                )
                .child(col().grow(1.0))
                .child(col().size(18.0, 3.0).radius(1.5).fill(red_col))
                .child(text("Red faction").font(k.ty.small_medium).color(red_col))
                .child(col().w(8.0))
                .child(col().size(18.0, 3.0).radius(1.5).fill(blue_col))
                .child(text("Blue faction").font(k.ty.small_medium).color(blue_col)),
        )
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(k.s(10.0))
                .child(chart_card("Ammo", RES[0].1, "sd.red_ammo", "sd.blue_ammo"))
                .child(chart_card("Fuel", RES[1].1, "sd.red_fuel", "sd.blue_fuel")),
        )
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(k.s(10.0))
                .child(chart_card("Food", RES[2].1, "sd.red_food", "sd.blue_food"))
                .child(chart_card(
                    "Medical Supplies",
                    RES[3].1,
                    "sd.red_medical_supplies",
                    "sd.blue_medical_supplies",
                )),
        )
}

fn stocks_backlogs_view(p: &Page, k: &Skin) -> El {
    let ds = &p.dataset;
    let red_col = Color::p3a(0.86, 0.22, 0.22, 0.95);
    let blue_col = Color::p3a(0.16, 0.48, 0.90, 0.95);

    let items: [(&str, &str, f64, f64); 6] = [
        (
            "Ammo",
            RES[0].1,
            ds.last_val("sd.red_ammo"),
            ds.last_val("sd.blue_ammo"),
        ),
        (
            "Fuel",
            RES[1].1,
            ds.last_val("sd.red_fuel"),
            ds.last_val("sd.blue_fuel"),
        ),
        (
            "Food",
            RES[2].1,
            ds.last_val("sd.red_food"),
            ds.last_val("sd.blue_food"),
        ),
        (
            "Medical",
            RES[3].1,
            ds.last_val("sd.red_medical_supplies"),
            ds.last_val("sd.blue_medical_supplies"),
        ),
        (
            "Supply Backlog",
            I_SUPPLY,
            ds.last_val("sd.red_pending_supply_requests"),
            ds.last_val("sd.blue_pending_supply_requests"),
        ),
        (
            "Medical Backlog",
            I_SERVICE,
            ds.last_val("sd.red_pending_medical_requests"),
            ds.last_val("sd.blue_pending_medical_requests"),
        ),
    ];

    let raw_max = items
        .iter()
        .flat_map(|&(_, _, r, b)| [r, b])
        .fold(1.0_f64, f64::max);
    let nice_max = if raw_max <= 10.0 {
        10.0
    } else if raw_max <= 50.0 {
        (raw_max / 10.0).ceil() * 10.0
    } else {
        (raw_max / 25.0).ceil() * 25.0
    };

    let grid_bg = canvas_with({
        let grid_c = k.c.border_muted;
        let axis_c = k.c.border_base;
        move |[w, h], _| {
            let mut sh = Shape::new();
            for step in 0..=4 {
                let y = h * (1.0 - step as f32 / 4.0);
                let col = if step == 0 { axis_c } else { grid_c };
                sh = sh.line([0.0, y], [w, y], 1.0, LineCap::Butt, col);
            }
            sh
        }
    })
    .w_full()
    .h_full()
    .absolute(0.0, 0.0);

    let y_axis = col()
        .h_full()
        .w(46.0)
        .justify_between()
        .pb(46.0)
        .child(
            text(format!("{nice_max:.0}"))
                .font(k.ty.mono)
                .color(k.c.text_weak),
        )
        .child(
            text(format!("{:.0}", nice_max * 0.75))
                .font(k.ty.mono)
                .color(k.c.text_weak),
        )
        .child(
            text(format!("{:.0}", nice_max * 0.5))
                .font(k.ty.mono)
                .color(k.c.text_weak),
        )
        .child(
            text(format!("{:.0}", nice_max * 0.25))
                .font(k.ty.mono)
                .color(k.c.text_weak),
        )
        .child(text("0").font(k.ty.mono).color(k.c.text_weak));

    let bar_column = |val: f64, color: Color| {
        let frac = (val / nice_max).clamp(0.0, 1.0) as f32;
        let bar_h_frac = if val > 0.0 { frac.max(0.02) } else { 0.0 };
        col()
            .grow(1.0)
            .h_full()
            .items_center()
            .justify_end()
            .gap(4.0)
            .child(
                text(format!("{val:.0}"))
                    .font(TextStyle::new(12.0, 600.0))
                    .color(color),
            )
            .child(
                col()
                    .w_full()
                    .max_w(64.0)
                    .h_frac(bar_h_frac)
                    .radius(5.0)
                    .fill(color),
            )
    };

    let categories = row()
        .w_full()
        .h_full()
        .gap(k.s(18.0))
        .px(k.s(12.0))
        .children(items.into_iter().map(|(label, icon_d, r_val, b_val)| {
            col()
                .grow(1.0)
                .h_full()
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .gap(8.0)
                        .items_end()
                        .justify_center()
                        .child(bar_column(r_val, red_col))
                        .child(bar_column(b_val, blue_col)),
                )
                .child(
                    col()
                        .w_full()
                        .h(38.0)
                        .items_center()
                        .justify_center()
                        .gap(2.0)
                        .child(
                            row()
                                .gap(5.0)
                                .center_y()
                                .child(icon(icon_d, 14.0, k.c.text_weak))
                                .child(
                                    text(label.to_owned())
                                        .font(k.ty.small_medium)
                                        .color(k.c.text_strong),
                                ),
                        )
                        .child(
                            row()
                                .gap(6.0)
                                .center_y()
                                .child(text(format!("{r_val:.0}")).font(k.ty.mono).color(red_col))
                                .child(text("/").font(k.ty.small).color(k.c.text_weak))
                                .child(text(format!("{b_val:.0}")).font(k.ty.mono).color(blue_col)),
                        ),
                )
        }));

    panel(k)
        .w_full()
        .h_full()
        .gap(k.s(12.0))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    text(format!(
                        "{} · Current Stocks & Service Backlogs (Red vs Blue)",
                        ds.title
                    ))
                    .font(TextStyle::new(15.0, 600.0))
                    .color(k.c.text_strong),
                )
                .child(col().grow(1.0))
                .child(col().size(14.0, 14.0).radius(3.0).fill(red_col))
                .child(text("Red Org").font(k.ty.small_medium).color(red_col))
                .child(col().w(10.0))
                .child(col().size(14.0, 14.0).radius(3.0).fill(blue_col))
                .child(text("Blue Org").font(k.ty.small_medium).color(blue_col)),
        )
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(8.0)
                .child(y_axis)
                .child(
                    col().grow(1.0).h_full().min_h(0.0).child(
                        col()
                            .w_full()
                            .grow(1.0)
                            .min_h(0.0)
                            .child(grid_bg)
                            .child(categories),
                    ),
                ),
        )
}

fn help_view(k: &Skin, is_light: bool) -> El {
    let title_font = TextStyle::new(18.0, 600.0);
    let subtitle_font = TextStyle::new(14.0, 400.0);
    let item_title_font = TextStyle::new(15.0, 600.0);
    let body_font = TextStyle::new(14.0, 400.0);

    let section = |title: &str, subtitle: &str, items: Vec<El>| {
        panel(k)
            .w(460.0)
            .grow(1.0)
            .gap(k.s(12.0))
            .child(
                col()
                    .gap(4.0)
                    .child(
                        text(title.to_owned())
                            .font(title_font)
                            .color(k.c.text_strong),
                    )
                    .child(
                        text(subtitle.to_owned())
                            .font(subtitle_font)
                            .color(k.c.text_weak),
                    ),
            )
            .child(col().w_full().h(1.0).fill(k.c.border_muted))
            .children(items)
    };

    let bullet = |heading: &str, body: &str| {
        col()
            .w_full()
            .gap(3.0)
            .child(
                text(heading.to_owned())
                    .font(item_title_font)
                    .color(k.c.text_strong),
            )
            .child(
                text(body.to_owned())
                    .font(body_font)
                    .color(k.c.text_weak)
                    .wrap()
                    .w_full(),
            )
    };

    let cmd_item = |icon_d: &str, name: &str, desc: &str| {
        row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(
                row()
                    .size(32.0, 32.0)
                    .radius(6.0)
                    .fill(k.c.layer_02)
                    .border(1.0, k.c.border_muted)
                    .center()
                    .child(icon(icon_d, 17.0, k.c.text_strong)),
            )
            .child(
                col()
                    .grow(1.0)
                    .gap(3.0)
                    .child(
                        text(name.to_owned())
                            .font(item_title_font)
                            .color(k.c.text_strong),
                    )
                    .child(
                        text(desc.to_owned())
                            .font(body_font)
                            .color(k.c.text_weak)
                            .wrap()
                            .w_full(),
                    ),
            )
    };

    let unit_row = |kind: NatoKind, bearing: Option<i64>, name: &str, desc: &str| {
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(nato_swatch(false, kind, bearing, false, is_light))
                    .child(nato_swatch(true, kind, bearing, false, is_light)),
            )
            .child(
                col()
                    .grow(1.0)
                    .gap(3.0)
                    .child(
                        text(name.to_owned())
                            .font(item_title_font)
                            .color(k.c.text_strong),
                    )
                    .child(
                        text(desc.to_owned())
                            .font(body_font)
                            .color(k.c.text_weak)
                            .wrap()
                            .w_full(),
                    ),
            )
    };

    let rules_card = section(
        "How GroundSim 2.0 Works",
        "Synthetic hybrid Agent-Based + System Dynamics (Simlin) tactical game on a 60 × 43 hex grid",
        vec![
            bullet(
                "Victory — Elimination or Score",
                "Destroying all opposing GroundUnits wins immediately. If the match reaches the tick limit, the higher total score (Combat + Objective Zones) wins.",
            ),
            bullet(
                "Objective Zone Control (Uncapped Time Factor)",
                "Every turn your faction holds a strict numerical majority of alive units within distance 2 of a golden GameZone, you earn +1 point per controlled zone with no cap.",
            ),
            bullet(
                "Combat & Attack Aspects",
                "Each hit awards +1 point (+3 kill bonus on destruction). Flanking a unit's bearing adds +1 damage & +10% hit chance; rear attacks add +2 damage & +25% hit chance.",
            ),
            bullet(
                "Sustainment & Starvation",
                "Units spend fuel to move, ammo to shoot, and 1 food every 3 ticks. At 0 food, shield decays down to 1 (MOPS). Keep Logistics convoys and Medics moving behind the front.",
            ),
            bullet(
                "Service Availability (R1 Feedback Loop)",
                "Reflects 50% depot stock levels and 50% force shield health. Below 1% (e.g. during Service Disruption), SupplyDepots lock down and convoys cannot reload.",
            ),
        ],
    );

    let units_card = section(
        "Units & NATO APP-6D Symbology",
        "Blue rectangle = Friendly · Red diamond = Hostile · Grey = Destroyed · Arrow = Heading",
        vec![
            unit_row(
                NatoKind::GroundUnit,
                Some(90),
                "Ground Unit (Infantry · 8 Shield)",
                "Starts with 3 ammo, 4 food, 10 fuel. Radar 12, weapon range 3–5. Captures zones and fights.",
            ),
            unit_row(
                NatoKind::Logistics,
                None,
                "Logistics Unit (Supply Convoy · 5 Shield)",
                "Carries ammo, fuel, food, and medical supplies from SupplyDepot to frontline units and medics.",
            ),
            unit_row(
                NatoKind::MedicalUnit,
                None,
                "Medical Unit (Field Medic · 5 Shield)",
                "Restores shield health on damaged/starved units and brings MOPS (shield 1) units back to OPR.",
            ),
            unit_row(
                NatoKind::Facility,
                None,
                "Supply Depot (Static Facility · 14 Shield)",
                "Connects units to shared Simlin SD stocks. If destroyed, your faction can no longer reload.",
            ),
            unit_row(
                NatoKind::Armored,
                Some(90),
                "Armored Unit (2.1 Variant)",
                "Heavy armor with directional hull protection and high firepower.",
            ),
            unit_row(
                NatoKind::Aerial,
                Some(90),
                "Aerial Unit (2.1 Variant)",
                "Information-only scout that flies over hexes to lift fog of war.",
            ),
        ],
    );

    let run_cmds_card = section(
        "Header & Run Commands",
        "Control experiments, playback speed, AI doctrines, and live MCP arena spectating",
        vec![
            cmd_item(
                I_START,
                "Template Library & Start live",
                "Select a template, configure the board and parameters in Designer, then choose Start live. Stop and wait for the receipt before restarting.",
            ),
            cmd_item(
                I_PAUSE,
                "Pause / Resume & Stop",
                "Freeze the live simulation to inspect unit cards, stocks, or charts, or stop early to generate the end-of-scenario report.",
            ),
            cmd_item(
                I_SPEED,
                "Real-time vs Fast & Duration (−20 / +20)",
                "Toggle between 450 ms/tick observation pace and 60 ms/tick fast-forward (offline runs; while R3AKT map sharing is armed a tick lasts the Map dialog's seconds per move, default 60). Adjust total match duration before restarting.",
            ),
            cmd_item(
                I_AI,
                "Red & Blue AI Doctrines + Arena Mode",
                "Cycle each faction's internal AI (MLP v5–v1, Utility, BT, GOAP), or click Arena to live-spectate two external LLMs battling on 127.0.0.1:7878.",
            ),
            cmd_item(
                I_EXPORT,
                "Seed (+1) & Export SVGs",
                "Increment the deterministic RNG seed for a fresh battle, or export all four Dionysus charts/diagrams to /tmp/r3akt-simmanager-svgs/.",
            ),
            cmd_item(
                I_EXPORT,
                "R3AKT map (proposed, off by default)",
                "The Map chip opens the control: enter the exercise origin (centre of cell 0,0), hex spacing, hub and source hashes, daemon endpoint, identity file reference, seconds per move (default 60, 10–600) and seconds between hub messages (default 1.5, 0.5–30); Preview grid and Test connection write no markers. Arm, then Start: the sender starts first and the game follows once it is ready, or choose Retry or Run offline. While sharing, the game plays one move per set interval and the sender waits at least the set gap between messages, so the hub is not flooded; the dialog warns when the 34 markers of one move cannot be sent within a move. The speed control is disabled. Stop sharing drains queued markers while the game continues. Transport-delivered is not hub or map confirmation. After a run, Clear map markers (with confirmation) deletes that run's markers, and only those, from the hub, and Recreate markers puts them back with the same IDs at their last positions; both are disabled while armed or sharing. Needs an rch-live build.",
            ),
        ],
    );

    let director_cmds_card = section(
        "Exercise Director & Map Controls",
        "Inject live System Dynamics disruptions and inspect units on the battlefield",
        vec![
            cmd_item(
                I_SUPPLY,
                "Director Target (Red / Blue / Both) & Supply Interventions",
                "Click the Target button to direct live interventions at Red, Blue, or Both factions simultaneously. Cut external depot inflows (Supply Cut) or boost Food/Fuel replenishment rates (+2) to test recovery.",
            ),
            cmd_item(
                I_SERVICE,
                "Service Disruption",
                "Drop the targeted faction's Service Availability to 0%, locking down depot reloads and building up supply/medical request backlogs.",
            ),
            cmd_item(
                I_DELAY,
                "Observation Info Delay",
                "Cycle information lag (0 / 4 / 8 / 12 ticks) so agents act on delayed SD stock readings (Experiment F).",
            ),
            cmd_item(
                I_FOG,
                "Fog of War (Omniscient / Red / Blue)",
                "Switch map and roster visibility between full battlefield view and strict Red or Blue radar fog of war.",
            ),
            cmd_item(
                I_KEY,
                "Map Click, Floating Force Panels & Key",
                "Click any unit on the 60 × 43 hex map to highlight its crosshair and auto-open its floating Force panel. Toggle Red/Blue force panels or Show key from the map bar. Drag/wheel to pan & zoom Stock & Flow and Causal Loop diagrams.",
            ),
        ],
    );

    let experiments_card = section(
        "Experiments Guide (A–F & I)",
        "Each preset configures different System Dynamics constraints, disruptions, and unit compositions",
        vec![
            bullet(
                "Exp A — Baseline",
                "Balanced symmetric stocks and steady replenishment for both Red and Blue. Use as the control benchmark for combat and AI doctrine comparisons.",
            ),
            bullet(
                "Exp B — Scarcity",
                "Tight shared replenishment budget (Loop B2). Both factions must ration ammo, fuel, and food carefully as consumption outpaces inflows.",
            ),
            bullet(
                "Exp C — Disruption",
                "Triggers a mid-match Supply & Service outage on Red, dropping Service Availability near 0% before recovering. Tests resilience and backlog drainage (Loops R1 & B1).",
            ),
            bullet(
                "Exp D — Delayed Services",
                "Adds service fulfillment delays so supply and medical request queues build up before clearing, stressing convoy scheduling and triage.",
            ),
            bullet(
                "Exp E — Human Intervention",
                "Red starts with severe resource scarcity while scripted/live Exercise Director interventions boost recovery. Designed for live Director testing and asymmetric LLM battles.",
            ),
            bullet(
                "Exp F — Incomplete Info (Info Delay)",
                "Delays the Simlin stock readings reported to agents, forcing AI commanders to act on lagging logistics telemetry.",
            ),
            bullet(
                "Exp I — 2.1 Armored + Aerial (Mixed Forces)",
                "Symmetric combined-arms scenario adding heavy Armored units (directional hull protection) and Aerial scouts (overflight radar) alongside Ground, Logistics, and Medical units.",
            ),
        ],
    );

    col()
        .w_full()
        .gap(k.s(14.0))
        .padding(k.s(4.0))
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(k.s(14.0))
                .items_stretch()
                .child(rules_card)
                .child(units_card),
        )
        .child(experiments_card.w_full())
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(k.s(14.0))
                .items_stretch()
                .child(run_cmds_card)
                .child(director_cmds_card),
        )
}

fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let mut look = p.look(cx.system_dark());
    look.motion.reduced |= cx.system_reduced_motion();
    let is_light = look.appearance == Appearance::Light;
    let k = &Skin::new(look);
    if p.manager.view != ManagerView::Live {
        return rune_kit::root(experiment_manager::view(p, k), Vec::new());
    }
    let live = p.session.is_some();
    let paused = p.dataset.sim_state == "paused";
    // Armed runs (and a sharing session still running) are paced by the Map dialog's move time.
    let sharing = p.map.armed || p.map.active();
    let (theme_icon, theme_help) = match p.theme {
        None => (I_THEME_AUTO, "Theme: follows OS. Press for light"),
        Some(Appearance::Light) => (I_THEME_SUN, "Theme: light. Press for dark"),
        Some(_) => (I_THEME_MOON, "Theme: dark. Press to follow OS"),
    };

    // Header: title, tick and seed, the result pop-up's reopener and the run state.
    let state = &p.dataset.sim_state;
    let tone = match state.as_str() {
        "completed" => Some(k.c.success),
        "running" | "starting" => Some(k.c.info),
        "paused" => Some(k.c.warning),
        "error" => Some(k.c.danger),
        _ => None,
    };
    let (chip_bg, chip_fg) = tone.map_or((k.c.layer_02, k.c.text_weak), |t| (t.bg, t.fg));
    let word = state.replace('-', " ");
    let word = word.get(..1).unwrap_or_default().to_uppercase() + word.get(1..).unwrap_or_default();
    // The run state; its tooltip and accessible name carry the latest status message.
    let chip = row()
        .h(22.0)
        .px(10.0)
        .radius(11.0)
        .center_y()
        .fill(chip_bg)
        .role("status")
        .label(format!("{word}. {}", p.status_banner))
        .help(p.status_banner.clone())
        .child(text(word).font(k.ty.small_medium).color(chip_fg));

    // Commands: three groups of compact icon buttons, set in the header row.
    let sep = || col().size(1.0, 24.0).fill(k.c.border_base);
    let ai_short = |i: usize| {
        AI_DOCTRINES[i]
            .0
            .strip_prefix("MLP ")
            .unwrap_or(AI_DOCTRINES[i].0)
            .to_owned()
    };

    let (run_name, run_icon) = if live {
        ("Restart", I_RERUN)
    } else if p.dataset.result.is_some() {
        ("Run again", I_RERUN)
    } else {
        ("Start", I_START)
    };
    let run = vec![
        command(run_name.into(), run_icon, None, String::new(), false, k)
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut Page| s.start_experiment())
            .build(k)
            .px(9.0)
            .key("live-run"),
        command(
            "Watch live MCP Arena (127.0.0.1:7878)".into(),
            "",
            None,
            "Arena".into(),
            p.dataset.title.starts_with("Live MCP Arena"),
            k,
        )
        .on_press(|s: &mut Page| s.connect_arena("127.0.0.1:7878"))
        .build(k)
        .px(9.0),
        command(
            if paused { "Resume" } else { "Pause" }.into(),
            if paused { I_START } else { I_PAUSE },
            None,
            String::new(),
            false,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| {
            if s.dataset.sim_state == "paused" {
                s.send_cmd("resume", "Resume simulation");
            } else {
                s.send_cmd("pause", "Pause simulation");
            }
        })
        .build(k)
        .px(9.0),
        command("Stop".into(), I_STOP, None, String::new(), false, k)
            .disabled(!live && p.pending_start.is_none())
            .on_press(|s: &mut Page| {
                if s.pending_start.take().is_some() {
                    s.map.stop();
                    return;
                }
                s.send_cmd("stop", "Stopping simulation…");
                s.dataset.sim_state = "stopping".into();
            })
            .build(k)
            .px(9.0),
        sep(),
        command(
            "Shorten the run by 40 ticks".into(),
            I_SHORTER,
            None,
            String::new(),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.duration_ticks = s.duration_ticks.saturating_sub(40).max(1);
            s.manager.set_number("duration_ticks", s.duration_ticks);
            s.status_banner = format!(
                "Duration set to {} ticks (click Restart to apply)",
                s.duration_ticks
            );
        })
        .build(k)
        .px(9.0),
        text(format!("{}t", p.duration_ticks))
            .font(k.ty.mono)
            .color(k.c.text_strong),
        command(
            "Extend the run by 40 ticks".into(),
            I_LONGER,
            None,
            String::new(),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.duration_ticks = (s.duration_ticks + 40).min(1000);
            s.manager.set_number("duration_ticks", s.duration_ticks);
            s.status_banner = format!(
                "Duration set to {} ticks (click Restart to apply)",
                s.duration_ticks
            );
        })
        .build(k)
        .px(9.0),
        command(
            if sharing {
                p.map.timing().note()
            } else {
                format!("Speed: {}", if p.fast_mode { "Fast" } else { "Real-time" })
            },
            I_SPEED,
            None,
            if sharing {
                p.map.timing().note()
            } else if p.fast_mode {
                "Fast".into()
            } else {
                "1×".into()
            },
            false,
            k,
        )
        .disabled(sharing)
        .on_press(|s: &mut Page| {
            s.fast_mode = !s.fast_mode;
            s.status_banner = format!(
                "Speed set to {} (takes effect on next Start/Restart)",
                if s.fast_mode { "Fast" } else { "Real-Time" }
            );
        })
        .build(k)
        .px(9.0),
    ];

    let flag = |on: bool| if on { "on" } else { "off" };
    let tgt = p.director_target;
    let supply_active = match tgt {
        DirectorTarget::Red => p.red_supply_cut,
        DirectorTarget::Blue => p.blue_supply_cut,
        DirectorTarget::Both => p.red_supply_cut && p.blue_supply_cut,
    };
    let service_active = match tgt {
        DirectorTarget::Red => p.red_service_cut,
        DirectorTarget::Blue => p.blue_service_cut,
        DirectorTarget::Both => p.red_service_cut && p.blue_service_cut,
    };
    let director = vec![
        command(
            format!(
                "Director target: {} (click to cycle Red / Blue / Both)",
                tgt.short()
            ),
            "",
            tgt.side_mark(),
            tgt.short().into(),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.director_target = s.director_target.next();
            s.status_banner = format!("Director target set to {}", s.director_target.short());
        })
        .build(k)
        .px(9.0),
        command(
            format!("{} Supply cut: {}", tgt.short(), flag(supply_active)),
            I_SUPPLY,
            tgt.side_mark(),
            String::new(),
            supply_active,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| match s.director_target {
            DirectorTarget::Red => {
                s.red_supply_cut = !s.red_supply_cut;
                let f = if s.red_supply_cut { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt red_supply_disrupted {f}"),
                    &format!("Red Supply Disruption = {f}"),
                );
            }
            DirectorTarget::Blue => {
                s.blue_supply_cut = !s.blue_supply_cut;
                let f = if s.blue_supply_cut { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt blue_supply_disrupted {f}"),
                    &format!("Blue Supply Disruption = {f}"),
                );
            }
            DirectorTarget::Both => {
                let next = !(s.red_supply_cut && s.blue_supply_cut);
                s.red_supply_cut = next;
                s.blue_supply_cut = next;
                let f = if next { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt red_supply_disrupted {f}"),
                    &format!("Both Supply Disruption = {f}"),
                );
                s.send_cmd(
                    &format!("disrupt blue_supply_disrupted {f}"),
                    &format!("Both Supply Disruption = {f}"),
                );
            }
        })
        .build(k)
        .px(9.0),
        command(
            format!("{} Service cut: {}", tgt.short(), flag(service_active)),
            I_SERVICE,
            tgt.side_mark(),
            String::new(),
            service_active,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| match s.director_target {
            DirectorTarget::Red => {
                s.red_service_cut = !s.red_service_cut;
                let f = if s.red_service_cut { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt red_service_disrupted {f}"),
                    &format!("Red Service Disruption = {f}"),
                );
            }
            DirectorTarget::Blue => {
                s.blue_service_cut = !s.blue_service_cut;
                let f = if s.blue_service_cut { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt blue_service_disrupted {f}"),
                    &format!("Blue Service Disruption = {f}"),
                );
            }
            DirectorTarget::Both => {
                let next = !(s.red_service_cut && s.blue_service_cut);
                s.red_service_cut = next;
                s.blue_service_cut = next;
                let f = if next { 1 } else { 0 };
                s.send_cmd(
                    &format!("disrupt red_service_disrupted {f}"),
                    &format!("Both Service Disruption = {f}"),
                );
                s.send_cmd(
                    &format!("disrupt blue_service_disrupted {f}"),
                    &format!("Both Service Disruption = {f}"),
                );
            }
        })
        .build(k)
        .px(9.0),
        command(
            format!("{} Food + 2", tgt.short()),
            RES[2].1,
            tgt.side_mark(),
            "+2".into(),
            false,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| match s.director_target {
            DirectorTarget::Red => {
                s.red_food_rate += 2.0;
                let r = s.red_food_rate;
                s.send_cmd(
                    &format!("set red_food_replenish_rate {r}"),
                    &format!("Red Food Replenish Rate = {r}"),
                );
            }
            DirectorTarget::Blue => {
                s.blue_food_rate += 2.0;
                let r = s.blue_food_rate;
                s.send_cmd(
                    &format!("set blue_food_replenish_rate {r}"),
                    &format!("Blue Food Replenish Rate = {r}"),
                );
            }
            DirectorTarget::Both => {
                s.red_food_rate += 2.0;
                s.blue_food_rate += 2.0;
                let rr = s.red_food_rate;
                let br = s.blue_food_rate;
                s.send_cmd(
                    &format!("set red_food_replenish_rate {rr}"),
                    &format!("Both Food Replenish Rate = R:{rr} / B:{br}"),
                );
                s.send_cmd(
                    &format!("set blue_food_replenish_rate {br}"),
                    &format!("Both Food Replenish Rate = R:{rr} / B:{br}"),
                );
            }
        })
        .build(k)
        .px(9.0),
        command(
            format!("{} Fuel + 2", tgt.short()),
            RES[1].1,
            tgt.side_mark(),
            "+2".into(),
            false,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| match s.director_target {
            DirectorTarget::Red => {
                s.red_fuel_rate += 2.0;
                let r = s.red_fuel_rate;
                s.send_cmd(
                    &format!("set red_fuel_replenish_rate {r}"),
                    &format!("Red Fuel Replenish Rate = {r}"),
                );
            }
            DirectorTarget::Blue => {
                s.blue_fuel_rate += 2.0;
                let r = s.blue_fuel_rate;
                s.send_cmd(
                    &format!("set blue_fuel_replenish_rate {r}"),
                    &format!("Blue Fuel Replenish Rate = {r}"),
                );
            }
            DirectorTarget::Both => {
                s.red_fuel_rate += 2.0;
                s.blue_fuel_rate += 2.0;
                let rr = s.red_fuel_rate;
                let br = s.blue_fuel_rate;
                s.send_cmd(
                    &format!("set red_fuel_replenish_rate {rr}"),
                    &format!("Both Fuel Replenish Rate = R:{rr} / B:{br}"),
                );
                s.send_cmd(
                    &format!("set blue_fuel_replenish_rate {br}"),
                    &format!("Both Fuel Replenish Rate = R:{rr} / B:{br}"),
                );
            }
        })
        .build(k)
        .px(9.0),
        sep(),
        command(
            format!("Info delay: {} ticks", p.dataset.info_delay),
            I_DELAY,
            None,
            format!("{}t", p.dataset.info_delay),
            false,
            k,
        )
        .disabled(!live)
        .on_press(|s: &mut Page| {
            let next = match s.dataset.info_delay {
                0 => 3,
                3 => 6,
                _ => 0,
            };
            s.dataset.info_delay = next;
            s.send_cmd(
                &format!("delay {next}"),
                &format!("Information Delay = {next} ticks"),
            );
        })
        .build(k)
        .px(9.0),
        command(
            format!("Red AI: {}", AI_DOCTRINES[p.red_ai_idx].0),
            I_AI,
            Some(true),
            ai_short(p.red_ai_idx),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.red_ai_idx = (s.red_ai_idx + 1) % AI_DOCTRINES.len();
            s.status_banner = format!(
                "Red AI set to {} (click Restart to apply)",
                AI_DOCTRINES[s.red_ai_idx].0
            );
        })
        .build(k)
        .px(9.0),
        command(
            format!("Blue AI: {}", AI_DOCTRINES[p.blue_ai_idx].0),
            I_AI,
            Some(false),
            ai_short(p.blue_ai_idx),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.blue_ai_idx = (s.blue_ai_idx + 1) % AI_DOCTRINES.len();
            s.status_banner = format!(
                "Blue AI set to {} (click Restart to apply)",
                AI_DOCTRINES[s.blue_ai_idx].0
            );
        })
        .build(k)
        .px(9.0),
        command(
            p.fog_mode.label().into(),
            I_FOG,
            None,
            match p.fog_mode {
                FogMode::Omniscient => "All",
                FogMode::RedView => "Red",
                FogMode::BlueView => "Blue",
            }
            .into(),
            p.fog_mode != FogMode::Omniscient,
            k,
        )
        .on_press(|s: &mut Page| {
            s.fog_mode = s.fog_mode.next();
            s.status_banner = format!("Visibility switched to {}", s.fog_mode.label());
        })
        .build(k)
        .px(9.0),
        command(
            format!("Seed: {} (+1 and restart)", p.seed),
            I_SEED,
            None,
            p.seed.to_string(),
            false,
            k,
        )
        .on_press(|s: &mut Page| {
            s.seed = s.seed.wrapping_add(1);
            s.manager.set_number("seed", s.seed);
            s.start_experiment();
        })
        .build(k)
        .px(9.0),
        sep(),
        command(
            "Export SVGs".into(),
            I_EXPORT,
            None,
            String::new(),
            false,
            k,
        )
        .on_press(|s: &mut Page| s.export_svgs())
        .build(k)
        .px(9.0),
    ];

    // Header: title, the commands, the result pop-up's reopener, the theme and the run state.
    let divider = || row().px(k.s(6.0)).child(sep());
    let header = row()
        .w_full()
        .flex_wrap()
        .gap(4.0)
        .center_y()
        .child(
            text("R3AKT SimManager")
                .font(TextStyle::new(16.0, 600.0))
                .color(k.c.text_strong)
                .role("heading"),
        )
        .child(divider())
        .child(divider())
        .children(run)
        .child(divider())
        .children(director)
        .child(col().grow(1.0))
        .children(p.dataset.result.as_ref().map(|_| {
            Button::new("Show result")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut Page| s.result_open = true)
                .build(k)
        }))
        .child(rch_map::chip(p, k))
        .child(
            command(theme_help.into(), theme_icon, None, String::new(), false, k)
                .on_press(|s: &mut Page| s.cycle_theme())
                .build(k)
                .px(7.0),
        )
        .child(chip);

    // Scoreboard, on every tab: each side's score, AI and strategy and units alive, then time.
    let d = &p.dataset;
    let side_score = |red: bool| {
        let (team, name, ai, strat) = if red {
            ("red", "Red", p.active_red_ai_idx, &d.red_strat)
        } else {
            ("blue", "Blue", p.active_blue_ai_idx, &d.blue_strat)
        };
        let units = d
            .entities
            .iter()
            .filter(|e| e.team == team && e.kind != "GameZone");
        let total = units.clone().count();
        let alive = units.filter(|e| !e.destroyed).count();
        row()
            .gap(8.0)
            .center_y()
            .child(side_mark(red))
            .child(text(name).font(k.ty.body_medium).color(k.c.text_strong))
            .child(
                text(format!("{:.0}", d.last_val(&format!("abm.{team}_score"))))
                    .font(TextStyle::new(24.0, 700.0))
                    .color(k.c.text_strong),
            )
            .child(
                col()
                    .child(
                        text(format!("{} · {strat}", AI_DOCTRINES[ai].0))
                            .font(k.ty.small)
                            .color(k.c.text_strong),
                    )
                    .child(
                        text(format!("{alive}/{total} alive"))
                            .font(k.ty.small)
                            .color(k.c.text_weak),
                    ),
            )
    };
    let scoreboard = row()
        .gap(k.s(16.0))
        .center_y()
        .child(side_score(true))
        .child(text("vs").font(k.ty.small).color(k.c.text_weak))
        .child(side_score(false))
        .child(col().size(1.0, 32.0).fill(k.c.border_base))
        .child(
            col()
                .gap(2.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(format!("Tick {}/{}", d.current_tick, p.duration_ticks))
                                .font(k.ty.body_medium)
                                .color(k.c.text_strong),
                        )
                        .child(row().w(90.0).child(progress_bar(
                            d.current_tick as f32 / p.duration_ticks.max(1) as f32,
                            6.0,
                            k.accent,
                            k.c.layer_02,
                        ))),
                )
                .child(
                    text(format!(
                        "SD t={:.0} · Interventions {} · seed {}",
                        d.sd_time, d.interventions_total, p.seed
                    ))
                    .font(k.ty.small)
                    .color(k.c.text_weak),
                ),
        );

    // Tabs: quiet, underlined when current; the scoreboard at their right.
    let tabs = col()
        .w_full()
        .child(
            row()
                .w_full()
                .flex_wrap()
                .center_y()
                .child(
                    row()
                        .gap(k.s(20.0))
                        .role("tablist")
                        .label("R3AKT SimManager Views")
                        .children(TABS.iter().enumerate().map(|(i, label)| {
                            let current = i == p.tab;
                            col()
                                .child(
                                    Button::new(*label)
                                        .variant(if current {
                                            ButtonVariant::Ghost
                                        } else {
                                            ButtonVariant::GhostMuted
                                        })
                                        .control_size(ControlSize::ExtraLarge)
                                        .on_press(move |s: &mut Page| s.select_tab(i))
                                        .build(k)
                                        .px(4.0),
                                )
                                .child(col().w_full().h(2.0).fill(if current {
                                    k.accent
                                } else {
                                    Color::TRANSPARENT
                                }))
                        })),
                )
                .child(col().grow(1.0))
                .child(scoreboard),
        )
        .child(col().w_full().h(1.0).fill(k.c.border_base));

    let body = if p.tab == 0 {
        tactical_map_view(p, k, is_light)
            .grow(1.0)
            .shrink()
            .min_h(0.0)
    } else if p.tab == 1 {
        timeseries_view(p, k).grow(1.0).shrink().min_h(0.0)
    } else if p.tab == 2 {
        stocks_backlogs_view(p, k).grow(1.0).shrink().min_h(0.0)
    } else if p.tab == 5 {
        help_view(k, is_light)
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
    } else {
        let size_sink = p.arch_size.clone();
        let sensor = canvas_with(move |[w, h], _| {
            if w > 100.0
                && h > 100.0
                && let Ok(mut g) = size_sink.lock()
            {
                *g = (w, h);
            }
            Shape::new()
        })
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .a11y_hidden();
        col()
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .child(sensor)
            .child(architecture_view::main::<Page>(
                &p.arch,
                k,
                TABS[p.tab].to_owned(),
            ))
    };

    let content = col()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(14.0))
        .gap(k.s(12.0))
        .child(header)
        .child(experiment_manager::navigation(p, k))
        .child(tabs)
        .child(body);

    // The scenario result: a graphical modal report over everything, reopened from the header.
    let mut layer = Vec::new();
    if let Some(res) = &p.dataset.result {
        let winner = res.winner.to_lowercase();
        let winner = winner.get(..1).unwrap_or_default().to_uppercase()
            + winner.get(1..).unwrap_or_default();

        let red_bar = Color::p3a(0.84, 0.24, 0.24, 0.95);
        let blue_bar = Color::p3a(0.18, 0.48, 0.88, 0.95);
        let ok_green = Color::p3a(0.22, 0.70, 0.36, 1.0);
        let warn_amber = Color::p3a(0.90, 0.62, 0.14, 1.0);
        let danger_red = Color::p3a(0.86, 0.24, 0.24, 1.0);

        let hbar = |bar_w: f32, bar_h: f32, ratio: f32, fill: Color, value_text: String| {
            let clamped = ratio.clamp(0.0, 1.0);
            let fill_w = (bar_w * clamped).round();
            let over_fill = clamped >= 0.58;
            let crosses_mid = clamped > 0.28 && clamped < 0.58;
            let label_el = if over_fill {
                text(value_text)
                    .font(TextStyle::new(12.0, 600.0))
                    .color(Color::p3a(1.0, 1.0, 1.0, 0.98))
            } else if crosses_mid {
                row().px(6.0).py(1.0).radius(4.0).fill(k.c.layer_02).child(
                    text(value_text)
                        .font(TextStyle::new(12.0, 600.0))
                        .color(k.c.text_strong),
                )
            } else {
                text(value_text)
                    .font(TextStyle::new(12.0, 600.0))
                    .color(k.c.text_strong)
            };
            col()
                .size(bar_w, bar_h)
                .radius(5.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .children((fill_w >= 2.0).then(|| {
                    col()
                        .absolute(0.0, 0.0)
                        .size(fill_w, bar_h)
                        .radius(5.0)
                        .fill(fill)
                }))
                .child(
                    row()
                        .absolute(0.0, 0.0)
                        .size(bar_w, bar_h)
                        .center()
                        .child(label_el),
                )
        };

        let bar_row = |mark: Option<bool>,
                       res_icon: Option<&str>,
                       label: String,
                       label_w: f32,
                       bar_w: f32,
                       value_text: String,
                       ratio: f32,
                       fill: Color| {
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .children(mark.map(side_mark))
                .children(res_icon.map(|d| icon(d, 13.0, k.c.text_weak)))
                .child(
                    text(label)
                        .font(k.ty.small_medium)
                        .color(k.c.text_strong)
                        .w(label_w),
                )
                .child(hbar(bar_w, 24.0, ratio, fill, value_text))
        };

        struct ParsedMetric {
            is_red: Option<bool>,
            icon_d: Option<&'static str>,
            color: Color,
            label: String,
            ticks: Option<u64>,
            raw_val: String,
        }
        let parse_metrics = |raw: &str| -> Vec<ParsedMetric> {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("none")
                || trimmed.eq_ignore_ascii_case("n/a")
                || trimmed == "-"
                || trimmed == "—"
            {
                return Vec::new();
            }
            trimmed
                .split(',')
                .filter_map(|part| {
                    let p = part.trim();
                    if p.is_empty()
                        || p.eq_ignore_ascii_case("none")
                        || p.eq_ignore_ascii_case("n/a")
                    {
                        return None;
                    }
                    let (key, val) = p.split_once(':').unwrap_or((p, ""));
                    let key = key.trim();
                    let val = val.trim();
                    let (is_red, rest) = if let Some(r) = key.strip_prefix("red_") {
                        (Some(true), r)
                    } else if let Some(r) = key.strip_prefix("blue_") {
                        (Some(false), r)
                    } else {
                        (None, key)
                    };
                    let (label, icon_d, color) = match rest {
                        "ammo" => ("Ammo".to_owned(), Some(RES[0].1), rgb(RES[0].2)),
                        "fuel" => ("Fuel".to_owned(), Some(RES[1].1), rgb(RES[1].2)),
                        "food" => ("Food".to_owned(), Some(RES[2].1), rgb(RES[2].2)),
                        "medical_supplies" | "medical" | "med" => {
                            ("Medical".to_owned(), Some(RES[3].1), rgb(RES[3].2))
                        }
                        "service_availability" => (
                            "Service".to_owned(),
                            Some(I_SERVICE),
                            Color::p3a(0.35, 0.65, 0.90, 1.0),
                        ),
                        other => {
                            let pretty = other
                                .split('_')
                                .filter(|w| !w.is_empty())
                                .map(|w| {
                                    let mut ch = w.chars();
                                    match ch.next() {
                                        Some(c) => {
                                            c.to_uppercase().collect::<String>() + ch.as_str()
                                        }
                                        None => String::new(),
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" ");
                            (pretty, None, k.accent)
                        }
                    };
                    let ticks = val
                        .trim_end_matches(|c: char| !c.is_ascii_digit())
                        .parse::<u64>()
                        .ok();
                    Some(ParsedMetric {
                        is_red,
                        icon_d,
                        color,
                        label,
                        ticks,
                        raw_val: val.to_owned(),
                    })
                })
                .collect()
        };

        let tile = |title: &str, card_w: f32, rows: Vec<El>| {
            col()
                .w(card_w)
                .gap(8.0)
                .px(14.0)
                .py(12.0)
                .radius(8.0)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_muted)
                .child(k.overline(title, k.c.text_weak))
                .children(rows)
        };

        let parse_num = |s: &str| -> i64 { s.trim().parse::<f64>().unwrap_or(0.0).round() as i64 };
        let red_score_n = parse_num(&res.red_score).max(0);
        let blue_score_n = parse_num(&res.blue_score).max(0);
        let red_alive_n = parse_num(&res.red_alive).max(0);
        let blue_alive_n = parse_num(&res.blue_alive).max(0);
        let red_svc_n = parse_num(&res.red_svc).clamp(0, 100);
        let blue_svc_n = parse_num(&res.blue_svc).clamp(0, 100);
        let total_ticks_n = parse_num(&res.ticks).max(1);
        let violations_n = parse_num(&res.violations).max(0);

        let max_score = red_score_n.max(blue_score_n).max(1) as f32;
        let initial_count = |key: &str| {
            d.columns
                .get(key)
                .and_then(|series| series.first())
                .map(|value| *value as i64)
        };
        let alive_label = |count: i64, key: &str| {
            initial_count(key).map_or_else(
                || count.to_string(),
                |initial| format!("{count} / {initial}"),
            )
        };
        let max_alive = initial_count("abm.red_alive_units")
            .unwrap_or(red_alive_n)
            .max(initial_count("abm.blue_alive_units").unwrap_or(blue_alive_n))
            .max(1) as f32;
        let svc_color = |pct: i64| {
            if pct >= 70 {
                ok_green
            } else if pct >= 40 {
                warn_amber
            } else {
                danger_red
            }
        };

        let total_ticks_f = total_ticks_n as f32;
        let shortage_items = parse_metrics(&res.shortages);
        let shortage_rows: Vec<El> = if shortage_items.is_empty() {
            vec![
                row()
                    .gap(6.0)
                    .center_y()
                    .child(col().size(8.0, 8.0).radius(4.0).fill(ok_green))
                    .child(
                        text("No resource shortages")
                            .font(k.ty.small)
                            .color(k.c.text_strong),
                    ),
            ]
        } else {
            shortage_items
                .into_iter()
                .map(|m| {
                    let ratio = m
                        .ticks
                        .map_or(1.0, |t| (t as f32 / total_ticks_f).max(0.08));
                    let vtxt = m
                        .ticks
                        .map_or_else(|| m.raw_val.clone(), |t| format!("{t}t"));
                    bar_row(
                        m.is_red, m.icon_d, m.label, 58.0, 184.0, vtxt, ratio, m.color,
                    )
                })
                .collect()
        };

        let recovery_items = parse_metrics(&res.recoveries);
        let recovery_rows: Vec<El> = if recovery_items.is_empty() {
            vec![
                row()
                    .gap(6.0)
                    .center_y()
                    .child(col().size(8.0, 8.0).radius(4.0).fill(ok_green))
                    .child(
                        text("No recovery needed")
                            .font(k.ty.small)
                            .color(k.c.text_strong),
                    ),
            ]
        } else {
            recovery_items
                .into_iter()
                .map(|m| {
                    let unrec = m.raw_val.eq_ignore_ascii_case("unrecovered") || m.ticks.is_none();
                    let ratio = if unrec {
                        1.0
                    } else {
                        (m.ticks.unwrap_or(0) as f32 / total_ticks_f).max(0.08)
                    };
                    let fill = if unrec { danger_red } else { ok_green };
                    let vtxt = if unrec {
                        "Unrecovered".to_owned()
                    } else {
                        format!("{}t", m.ticks.unwrap_or(0))
                    };
                    bar_row(m.is_red, m.icon_d, m.label, 58.0, 184.0, vtxt, ratio, fill)
                })
                .collect()
        };

        let check_row = |dot: Color, label: &str, value: String| {
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(col().size(8.0, 8.0).radius(4.0).fill(dot))
                .child(
                    text(label.to_owned())
                        .font(k.ty.small)
                        .color(k.c.text_strong),
                )
                .child(col().grow(1.0))
                .child(text(value).font(k.ty.mono).color(k.c.text_strong))
        };

        let card_w = 314.0;
        let main_bar_w = 224.0;
        let tiles = col()
            .w_full()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(tile(
                        "Score",
                        card_w,
                        vec![
                            bar_row(
                                Some(true),
                                None,
                                "Red".into(),
                                36.0,
                                main_bar_w,
                                res.red_score.clone(),
                                red_score_n as f32 / max_score,
                                red_bar,
                            ),
                            bar_row(
                                Some(false),
                                None,
                                "Blue".into(),
                                36.0,
                                main_bar_w,
                                res.blue_score.clone(),
                                blue_score_n as f32 / max_score,
                                blue_bar,
                            ),
                        ],
                    ))
                    .child(tile(
                        "Ground units alive",
                        card_w,
                        vec![
                            bar_row(
                                Some(true),
                                None,
                                "Red".into(),
                                36.0,
                                main_bar_w,
                                alive_label(red_alive_n, "abm.red_alive_units"),
                                red_alive_n as f32 / max_alive,
                                red_bar,
                            ),
                            bar_row(
                                Some(false),
                                None,
                                "Blue".into(),
                                36.0,
                                main_bar_w,
                                alive_label(blue_alive_n, "abm.blue_alive_units"),
                                blue_alive_n as f32 / max_alive,
                                blue_bar,
                            ),
                        ],
                    )),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(tile(
                        "Service availability",
                        card_w,
                        vec![
                            bar_row(
                                Some(true),
                                None,
                                "Red".into(),
                                36.0,
                                main_bar_w,
                                format!("{red_svc_n}%"),
                                red_svc_n as f32 / 100.0,
                                svc_color(red_svc_n),
                            ),
                            bar_row(
                                Some(false),
                                None,
                                "Blue".into(),
                                36.0,
                                main_bar_w,
                                format!("{blue_svc_n}%"),
                                blue_svc_n as f32 / 100.0,
                                svc_color(blue_svc_n),
                            ),
                        ],
                    ))
                    .child(tile(
                        "Integrity checks",
                        card_w,
                        vec![
                            check_row(
                                k.accent,
                                "Director interventions",
                                res.interventions.clone(),
                            ),
                            check_row(
                                if violations_n == 0 {
                                    ok_green
                                } else {
                                    danger_red
                                },
                                "Stock check flags",
                                if violations_n == 0 {
                                    "OK (0)".into()
                                } else {
                                    format!("{violations_n} err")
                                },
                            ),
                        ],
                    )),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(tile("Shortages", card_w, shortage_rows))
                    .child(tile("Recovery time", card_w, recovery_rows)),
            );
        let actions = row()
            .w_full()
            .gap(k.s(8.0))
            .child(col().grow(1.0))
            .child(
                Button::new("Close")
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Large)
                    .on_press(|s: &mut Page| s.result_open = false)
                    .build(k),
            )
            .child(
                Button::new("Run again")
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Large)
                    .label_with(|font, ink| {
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(icon(I_RERUN, 16.0, ink))
                            .child(text("Run again").font(font).color(ink))
                    })
                    .on_press(|s: &mut Page| s.start_experiment())
                    .build(k),
            );
        Dialog::new("result", format!("Scenario complete: {winner}"))
            .description(format!(
                "{} · Red {} to Blue {} after {} ticks",
                p.dataset.title, res.red_score, res.blue_score, res.ticks
            ))
            .open(p.result_open)
            .fit()
            .width(680.0)
            .on_close(|s: &mut Page| s.result_open = false)
            .child(
                col()
                    .w_full()
                    .gap(k.s(12.0))
                    .padding(k.s(20.0))
                    .child(tiles)
                    .child(
                        text("Open Results Explorer for the archived report.")
                            .font(k.ty.small)
                            .color(k.c.text_weak)
                            .wrap()
                            .w_full(),
                    )
                    .child(actions),
            )
            .build(k, &mut layer);
    }
    rch_map::dialogs(p, k, &mut layer);
    rune_kit::root(content, layer)
}

fn load_initial_dataset() -> Option<HybridDataset> {
    let args = rune::extra_args();
    if let Some(i) = args.iter().position(|a| a == "--csv")
        && let Some(path) = args.get(i + 1)
    {
        return Some(
            HybridDataset::from_csv(Path::new(path))
                .unwrap_or_else(|e| panic!("failed to load --csv {path}: {e}")),
        );
    }
    None
}

fn init() -> Page {
    let args = rune::extra_args();
    if let Some(i) = args.iter().position(|a| a == "--arena")
        && let Some(addr) = args.get(i + 1)
    {
        let mut p = Page::new(HybridDataset::empty("Live MCP Arena"));
        p.manager.view = ManagerView::Live;
        p.connect_arena(addr);
        return p;
    }
    if let Some(ds) = load_initial_dataset() {
        let mut p = Page::new(ds);
        p.manager.view = ManagerView::Live;
        p.tab = 1; // Show Time Series when opened directly on a saved CSV
        p.refresh_chart();
        p
    } else {
        Page::new(HybridDataset::empty("R3AKT SimManager"))
    }
}

fn main() {
    let args = rune::extra_args();
    if let Some(i) = args.iter().position(|a| a == "--svg-dir") {
        let dir = Path::new(args.get(i + 1).expect("--svg-dir needs a directory path"));
        fs::create_dir_all(dir).expect("create svg output dir");
        let ds = load_initial_dataset().unwrap_or_else(|| HybridDataset::empty("GroundSim 2.0"));
        for (tab_idx, slug) in [
            (1, "timeseries"),
            (2, "stocks_backlogs"),
            (3, "stock_and_flow"),
            (4, "causal_loops"),
        ] {
            let av = ArchitectureView::new(Page::figure_for(&ds, tab_idx), SIZE);
            let out = dir.join(format!("{slug}.svg"));
            fs::write(&out, av.svg()).unwrap_or_else(|e| panic!("write {}: {e}", out.display()));
        }
        return;
    }

    let spec = AppSpec {
        poll: Some(poll),
        scenes: &[
            ("library", |page| page.manager.view = ManagerView::Library),
            ("designer", |page| page.manager.view = ManagerView::Designer),
            ("monitor", |page| page.manager.view = ManagerView::Monitor),
            ("live", |page| page.manager.view = ManagerView::Live),
            ("results", |page| page.manager.view = ManagerView::Results),
            ("comparison", |page| {
                page.manager.view = ManagerView::Comparison
            }),
        ],
        ..AppSpec::new(
            "R3AKT Experiment Manager — GroundSim 2.1",
            (1560.0, 920.0),
            init,
            view,
        )
    };
    rune::App::new(spec).run();
}
