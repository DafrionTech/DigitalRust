//! DUK-11 and DUK-13: the reference screenshots, captured headless by the client binary and
//! compared with the committed ones in `evidence/visual/`. Same input gives the same bytes on one
//! machine; another rasterizer (lavapipe against a GPU, PHASE0.md) may differ in a few
//! antialiased pixels, so a capture passes if at most `TOLERANCE` of its RGBA bytes differ.
//! `DUK_BLESS=1 cargo test --test visual` writes the captures in place of the committed ones.
//! Needs a Vulkan device (lavapipe is enough).

#[cfg(feature = "map")]
#[path = "common/tiny_pack.rs"]
mod tiny_pack;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Share of RGBA bytes that may differ. Phase 0 measured 89 of 4.66 M (0.002 %) between lavapipe
/// and an Intel GPU on flat fills; Dafrion's gradients and blurred shadows measure up to 0.038 %
/// between lavapipe and a GPU, so this allows 0.1 %. A byte off by one level is rounding between
/// rasterizers, not a difference: the component pages have up to 0.42 % of those and nothing larger.
const TOLERANCE: f64 = 0.001;

const STATES: [(&str, &str); 7] = [
    ("empty", "empty"),
    ("loading", "loading"),
    ("populated-list", ""),
    ("populated-movie", "movie"),
    ("error", "failure"),
    ("forbidden", "reader-delete"),
    ("stale", "out-of-reach"),
];

/// Every reference state in one dark and one light theme; the movie page in the other looks;
/// dense and narrow layouts; the loading state under energy saving; the aggregation widget; the
/// model diagram. Gallery widgets are in [`GALLERIES`].
fn set() -> Vec<(String, Vec<&'static str>)> {
    let mut set = Vec::new();
    for (look, args) in [("dafrion-dark", ["--duk-theme", "dafrion", "--appearance", "dark"]), ("enterprise-light", ["--duk-theme", "enterprise", "--appearance", "light"])] {
        for (state, scene) in STATES {
            let mut a = args.to_vec();
            if !scene.is_empty() {
                a.extend(["--scene", scene]);
            }
            set.push((format!("{look}-{state}"), a));
        }
    }
    for (look, theme, appearance) in [("dafrion-light", "dafrion", "light"), ("r3akt-light", "r3akt", "light"), ("aurora-dark", "aurora", "dark")] {
        set.push((format!("{look}-populated-movie"), vec!["--duk-theme", theme, "--appearance", appearance, "--scene", "movie"]));
    }
    set.push(("dafrion-dark-dense-populated-list".into(), vec!["--dense"]));
    set.push(("enterprise-light-narrow-populated-list".into(), vec!["--duk-theme", "enterprise", "--size", "420x760"]));
    set.push(("enterprise-light-narrow-populated-movie".into(), vec!["--duk-theme", "enterprise", "--size", "420x760", "--scene", "movie"]));
    set.push(("dafrion-dark-energy-saving-loading".into(), vec!["--energy-saving", "--scene", "loading"]));
    // The owner's rule: the aggregation widgets' Select and New…, and the create form New… opens.
    for scene in ["aggregation", "aggregation-new"] {
        set.push((format!("dafrion-dark-{scene}"), vec!["--scene", scene]));
    }
    // ADR-034 and ADR-035: Undo after a delete, and the command palette.
    set.push(("dafrion-dark-undo".into(), vec!["--scene", "undo"]));
    set.push(("enterprise-light-palette".into(), vec!["--duk-theme", "enterprise", "--appearance", "light", "--scene", "palette"]));
    // Phase 6: the model diagram, fitted, zoomed, a node selected, an edge selected (light).
    for scene in ["diagram", "diagram-zoomed", "diagram-node"] {
        set.push((format!("dafrion-dark-{scene}"), vec!["--scene", scene]));
    }
    set.push(("enterprise-light-diagram-edge".into(), vec!["--duk-theme", "enterprise", "--appearance", "light", "--scene", "diagram-edge"]));
    // The Settings standard function: its page, and Yara chosen on it (painted without a restart).
    set.push(("dafrion-dark-settings".into(), vec!["--scene", "settings"]));
    set.push(("yara-dark-settings".into(), vec!["--scene", "settings-yara"]));
    // ADR-037: the Settings page's Maps section, over an empty data folder and over `kept_maps`.
    #[cfg(feature = "map")]
    for (look, appearance) in [("dafrion-dark", "dark"), ("dafrion-light", "light")] {
        for (state, scene) in [("maps-empty", "settings"), ("maps", "settings"), ("maps-copying", "maps-copying"), ("maps-remove", "maps-remove"), ("maps-replace", "maps-replace")] {
            set.push((format!("{look}-{state}"), vec!["--appearance", appearance, "--scene", scene, "--energy-saving", "--size", "1000x1240"]));
        }
    }
    set
}

const CLIENT: &str = env!("CARGO_BIN_EXE_dionysus-ui-rune");

/// Reusable widgets shown in their own gallery binaries: (file name, binary, scene).
const GALLERIES: [(&str, &str, &str); 55] = [
    // DigitalRust #58: the graph engine, read-only, edited, with a host's own node
    // and edge looks, and generated with 100 and 1,000 nodes.
    ("graph-small-readonly", env!("CARGO_BIN_EXE_dionysus-graph-gallery"), "small-readonly"),
    ("graph-small-editable-events", env!("CARGO_BIN_EXE_dionysus-graph-gallery"), "small-editable-events"),
    ("graph-small-custom", env!("CARGO_BIN_EXE_dionysus-graph-gallery"), "small-custom"),
    ("graph-stress-100", env!("CARGO_BIN_EXE_dionysus-graph-gallery"), "stress-100"),
    ("graph-stress-1000", env!("CARGO_BIN_EXE_dionysus-graph-gallery"), "stress-1000"),
    // DigitalRust #62: ImpactView, a path picked inbound; cycles both ways; baseline against proposed.
    ("impact-db-inbound", env!("CARGO_BIN_EXE_dionysus-impact-gallery"), "db-inbound"),
    ("impact-api-both", env!("CARGO_BIN_EXE_dionysus-impact-gallery"), "api-both"),
    ("impact-compare", env!("CARGO_BIN_EXE_dionysus-impact-gallery"), "compare"),
    // DigitalRust #60: SemanticCompass, two classifications, a filter, and a large group expanded.
    ("compass-relationship-light", env!("CARGO_BIN_EXE_dionysus-compass-gallery"), "relationship-light"),
    ("compass-role-light", env!("CARGO_BIN_EXE_dionysus-compass-gallery"), "role-light"),
    ("compass-filtered-light", env!("CARGO_BIN_EXE_dionysus-compass-gallery"), "filtered-light"),
    ("compass-expanded-light", env!("CARGO_BIN_EXE_dionysus-compass-gallery"), "expanded-light"),
    // DigitalRust #97, #99–#104: models and dependencies, one reference each. Wire-heavy figures
    // in the light theme: on dark, lavapipe and a GPU antialias line edges past the tolerance.
    ("class-er", env!("CARGO_BIN_EXE_dionysus-class-gallery"), "er"),
    ("models-schema-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "schema-light"),
    ("models-dependency-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "dependency-light"),
    ("models-trace", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "trace"),
    ("models-matrix-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "matrix-light"),
    ("models-integration", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "integration"),
    ("models-sbgn-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "sbgn-light"),
    // DigitalRust #74: the rest of the catalogue, one reference per notation, in the light theme
    // for the same antialiasing reason.
    ("catalogue-flowchart-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "flowchart-light"),
    ("catalogue-swimlane-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "swimlane-light"),
    ("catalogue-process-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "process-light"),
    ("catalogue-data-flow-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "data-flow-light"),
    ("catalogue-sequence-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "sequence-light"),
    ("catalogue-state-machine-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "state-machine-light"),
    ("catalogue-service-blueprint-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "service-blueprint-light"),
    ("catalogue-event-model-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "event-model-light"),
    ("catalogue-tree-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "tree-light"),
    ("catalogue-org-chart-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "org-chart-light"),
    ("catalogue-pyramid-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "pyramid-light"),
    ("catalogue-venn-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "venn-light"),
    ("catalogue-treemap-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "treemap-light"),
    ("catalogue-fishbone-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "fishbone-light"),
    ("catalogue-loop-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "loop-light"),
    ("catalogue-timeline-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "timeline-light"),
    ("catalogue-gantt-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "gantt-light"),
    ("catalogue-schedule-network-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "schedule-network-light"),
    ("catalogue-kanban-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "kanban-light"),
    ("catalogue-story-map-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "story-map-light"),
    ("catalogue-steps-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "steps-light"),
    ("catalogue-git-graph-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "git-graph-light"),
    ("catalogue-user-journey-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "user-journey-light"),
    ("catalogue-bar-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "bar-light"),
    ("catalogue-line-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "line-light"),
    ("catalogue-scatter-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "scatter-light"),
    ("catalogue-radar-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "radar-light"),
    ("catalogue-polar-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "polar-light"),
    ("catalogue-waterfall-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "waterfall-light"),
    ("catalogue-heatmap-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "heatmap-light"),
    ("catalogue-sankey-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "sankey-light"),
    ("catalogue-unit-grid-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "unit-grid-light"),
    ("catalogue-quadrant-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "quadrant-light"),
    ("catalogue-wardley-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "wardley-light"),
    ("catalogue-exploded-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "exploded-light"),
    ("catalogue-plan-light", env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), "plan-light"),
];

/// The components in `COMPONENTS.md`, one page of states each, in the light theme for the same
/// antialiasing reason, with loops held still.
const COMPONENTS: [&str; 88] = [
    "accordion",
    "agent-team",
    "avatar",
    "badge",
    "breadcrumb",
    "button",
    "card",
    "change-summary",
    "checkbox",
    "code-block",
    "color-picker",
    "command-palette",
    "comment-thread",
    "context-menu",
    "cover-flow",
    "date-picker",
    "date-time-picker",
    "decision-inbox",
    "dialog",
    "dock-area",
    "dropdown-menu",
    "email-draft",
    "empty-calendar",
    "empty-state",
    "enrichment-orbit",
    "entity-card",
    "entity-tree",
    "filter-bar",
    "filter-menu",
    "form-field",
    "frost-cloud",
    "ghosted-chat",
    "glow-cloud",
    "grid-background",
    "hover-card",
    "icon-button",
    "integration-beam",
    "integration-grid",
    "kbd",
    "layer-stack",
    "lead-sourcing",
    "logo-cluster",
    "logo-marquee",
    "message-actions",
    "model-orbit",
    "model-wheel",
    "multi-select",
    "notification-stack",
    "number-input",
    "number-ticker",
    "otp-input",
    "pagination",
    "popover",
    "profile-menu",
    "progress-tracker",
    "rating",
    "reaction-bar",
    "region-dach",
    "resizable",
    "rich-text",
    "scroll-area",
    "search-field",
    "segmented-control",
    "select",
    "separator",
    "shimmer-loader",
    "side-folder",
    "skeleton",
    "smart-recommendation",
    "spinner",
    "switch",
    "tab-overload",
    "tabs",
    "tag-input",
    "team-invite",
    "testimonial-wall",
    "text-area",
    "text-field",
    "text-reveal",
    "thinking-loader",
    "time-picker",
    "tips-panel",
    "toast",
    "toggle-group",
    "tool-call-card",
    "tooltip",
    "tree-view",
    "virtual-list",
];

/// The system dynamics study view (#237): scenes of the architecture gallery and the window that
/// shows the whole figure, in the light theme for the same antialiasing reason.
const STUDIES: [(&str, &str); 24] = [
    ("study-light", "1180x1500"),
    ("study-light", "420x1900"),
    ("study-selected-light", "1180x1500"),
    ("study-feedback-light", "1180x1200"),
    ("study-emergence-light", "1180x1200"),
    ("study-self-organisation-light", "1180x1200"),
    ("study-levers-light", "1180x1200"),
    ("study-non-linearity-light", "1180x1200"),
    ("study-stability-light", "1180x1200"),
    ("study-adaptation-light", "1180x1200"),
    ("study-path-light", "1180x1200"),
    ("study-tipping-light", "1180x1200"),
    ("study-change-light", "1180x1200"),
    ("study-open-system-light", "1180x1200"),
    ("study-spread-light", "1180x1200"),
    ("study-unknowns-light", "1180x1200"),
    ("study-control-light", "1180x1200"),
    ("study-nested-light", "1180x1200"),
    ("study-scales-light", "1180x1200"),
    ("study-structure-sheet-light", "1180x1400"),
    ("study-dynamics-sheet-light", "1180x1400"),
    ("study-decisions-sheet-light", "1180x1400"),
    ("study-evidence-sheet-light", "1180x1400"),
    ("study-reservoir-light", "1180x1500"),
];

/// The Situational Awareness template (ADR-036), its clock held at the exercise's moment.
const SITUATIONS: [&str; 6] = ["exercise", "exercise-r3akt", "mayday-r3akt", "out-of-reach", "drone", "empty"];

/// With the `map` feature (ADR-037): the same scenes on the neutral ground, and what the map says
/// without a pack, outside of one and of a refused one. The packs hold no tile: what Galileo draws of a
/// real one is in `evidence/situation/map-*.png`.
#[cfg(feature = "map")]
fn situations(packs: &Path) -> Vec<(String, &'static str, Vec<String>)> {
    let pack = |name: &str, schema: &str| tiny_pack::write(packs, name, [-66.5, 43.3, -59.6, 47.1], schema).to_string_lossy().into_owned();
    let (good, old) = (pack("nova-scotia", "4.15.2"), pack("old-harbour", "3.7.0"));
    let scene = |name: String, scene: &str, more: &[&str]| (name, env!("CARGO_BIN_EXE_dionysus-situation-gallery"), ["--scene", scene, "--bare", "--still"].iter().chain(more).map(|a| a.to_string()).collect());
    let mut all: Vec<_> = SITUATIONS.iter().map(|s| scene(format!("situation-map-{s}"), s, &[])).collect();
    all.push(scene("situation-map-no-map".into(), "no-map", &[]));
    all.push(scene("situation-map-outside".into(), "outside", &[&good]));
    all.push(scene("situation-map-refused".into(), "outside", &[&good, &old]));
    all.push(scene("situation-map-outside-narrow".into(), "outside", &[&good, &old, "--size", "375x812"]));
    // The refused pack's one line, pressed.
    let press = packs.join("press.json");
    std::fs::write(&press, r#"[{"t": 0.2, "key": "map-wrong-trigger"}]"#).expect("write the script");
    all.push(scene("situation-map-refused-opened-narrow".into(), "outside", &[&good, &old, "--size", "375x812", "--script", &press.to_string_lossy(), "--at", "1"]));
    all
}

#[cfg(not(feature = "map"))]
fn situations(_: &Path) -> Vec<(String, &'static str, Vec<String>)> {
    SITUATIONS.iter().map(|&scene| (format!("situation-{scene}"), env!("CARGO_BIN_EXE_dionysus-situation-gallery"), ["--scene", scene, "--bare", "--still"].map(String::from).into())).collect()
}

/// The packs in the data folder the captures of the Maps section see: one good, one refused.
#[cfg(feature = "map")]
fn kept_maps(data: &Path) {
    let maps = data.join("dionysus/filmology/maps");
    for (name, schema) in [("nova-scotia", "4.15.2"), ("old-harbour", "3.7.0")] {
        tiny_pack::write(&maps, name, [-66.5, 43.3, -59.6, 47.1], schema);
    }
}

fn capture(exe: &str, args: &[&str], data: &Path, out: &Path) {
    // An empty configuration directory of its own: no saved setting of the person running the
    // tests changes a capture, and no capture writes into theirs.
    let config = std::env::temp_dir().join(format!("duk-visual-config-{}", std::process::id()));
    let status = Command::new(exe)
        .args(args)
        .arg("--config-dir")
        .arg(&config)
        .args(["--settle", "--snap"])
        .arg(out)
        // Nor are their map packs read.
        .env("XDG_DATA_HOME", data)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        // 2026-11-28 12:00:00 UTC, so earlier data shows the same time in every run.
        .env("DIONYSUS_CLOCK", "1795867200")
        .stdout(std::process::Stdio::null())
        .status()
        .expect("run the client");
    assert!(status.success(), "capture {args:?} failed (no Vulkan device?)");
}

fn rgba(path: &Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut buf = vec![0; reader.output_buffer_size().expect("fits in memory")];
    let info = reader.next_frame(&mut buf).expect("a frame");
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

/// What to report when `new` differs from `old` by more than [`TOLERANCE`].
fn compare(name: &str, old: &Path, new: &Path) -> Option<String> {
    if std::fs::read(new).ok() == std::fs::read(old).ok() {
        println!("{name}: same bytes");
        return None;
    }
    let ((w0, h0, a), (w1, h1, b)) = (rgba(old), rgba(new));
    assert_eq!((w0, h0), (w1, h1), "{name}: size changed");
    let differing = a.iter().zip(&b).filter(|(x, y)| x.abs_diff(**y) > 1).count();
    let share = differing as f64 / a.len() as f64;
    println!("{name}: {differing} of {} bytes differ ({:.4} %)", a.len(), share * 100.0);
    (share > TOLERANCE).then(|| format!("{name}: {:.4} % of bytes differ (new capture: {})", share * 100.0, new.display()))
}

#[test]
fn reference_screenshots_are_stable() {
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence/visual");
    let bless = std::env::var_os("DUK_BLESS").is_some();
    let fresh: PathBuf = std::env::temp_dir().join(format!("duk-visual-{}", std::process::id()));
    std::fs::create_dir_all(if bless { &committed } else { &fresh }).unwrap();
    let galleries = GALLERIES.iter().map(|&(name, exe, scene)| (name.to_owned(), exe, vec!["--scene", scene]));
    let packs = std::env::temp_dir().join(format!("duk-visual-packs-{}", std::process::id()));
    let situations = situations(&packs);
    let (data, no_data) = (packs.join("data"), packs.join("no-data"));
    #[cfg(feature = "map")]
    kept_maps(&data);
    let situations = situations.iter().map(|(name, exe, args)| (name.clone(), *exe, args.iter().map(String::as_str).collect()));
    let studies = STUDIES.iter().map(|&(scene, size)| (format!("{scene}{}", if size.starts_with("420x") { "-narrow" } else { "" }), env!("CARGO_BIN_EXE_dionysus-architecture-gallery"), vec!["--scene", scene, "--size", size, "--at", "1"]));
    let components = COMPONENTS.iter().map(|&item| {
        let mut args = vec!["--item", item, "--look", "enterprise", "--light", "--still", "--size", "640x900"];
        // These two are nothing until they are open.
        match item {
            "command-palette" => args.extend(["--open", "palette"]),
            "toast" => args.extend(["--open", "toasts"]),
            _ => {}
        }
        (format!("component-{item}-light"), env!("CARGO_BIN_EXE_dionysus-components-gallery"), args)
    });
    let all: Vec<(String, &str, Vec<&str>)> = set().into_iter().map(|(name, args)| (name, CLIENT, args)).chain(galleries).chain(situations).chain(studies).chain(components).collect();
    // Each capture is a process of its own, so as many run at once as there are processors.
    let (next, report) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            s.spawn(|| {
                while let Some((name, exe, args)) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let file = format!("{name}.png");
                    let old = committed.join(&file);
                    let data = if name.contains("-maps") && !name.ends_with("-empty") { &data } else { &no_data };
                    if bless {
                        capture(exe, args, data, &old);
                        continue;
                    }
                    let new = fresh.join(&file);
                    capture(exe, args, data, &new);
                    if let Some(changed) = compare(name, &old, &new) {
                        report.lock().unwrap().push(changed);
                    }
                }
            });
        }
    });
    let report = report.into_inner().unwrap();
    let _ = std::fs::remove_dir_all(&packs);
    assert!(report.is_empty(), "screenshots changed beyond tolerance; rerun with DUK_BLESS=1 if intended:\n{}", report.join("\n"));
    let _ = std::fs::remove_dir_all(&fresh);
}
