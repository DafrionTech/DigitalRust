//! Layout, rendering, hit-testing and memory of generated diagrams at three sizes (#158).
//!
//! `cargo bench … --bench diagrams` measures and prints. After `--`, `--save` also writes the
//! timing baseline and the results in BENCHMARKS.md, and `--compare` fails when a result is
//! slower or larger than the baseline allows. Without `--bench`, as `cargo test` runs it, it
//! checks only what is the same on every machine ([`SHAPES`]). BENCHMARKS.md explains the rest.

use std::error::Error;
use std::hint::black_box;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use dionysus_visualization::architecture::{Figure, Notation, svg};
use dionysus_visualization::flow::{Arrow, Flow, Step, StepKind, flow};
use dionysus_visualization::{EdgeLabel, Graph, Item, Layout, class, fixtures, hit, labels, layout, pt};
use serde_json::{Value, json};

/// Size, nodes of the graph, steps of the flowchart. 2,000 nodes is the most `layout` accepts;
/// 12 steps is the flowchart notation's own budget.
const SIZES: [(&str, usize, usize); 3] = [("small", 100, 12), ("medium", 1000, 60), ("large", 2000, 250)];
const SEED: u64 = 7;
/// Hit points on each axis of an even grid over the diagram.
const GRID: usize = 64;

const ROUNDS: usize = 5;
/// Per function and round.
const WARM_UP: Duration = Duration::from_millis(100);
const ROUND: Duration = Duration::from_millis(400);
const MIN_SAMPLES: usize = 5;
/// A sample repeats a fast call until it lasts about this long, well above the clock's own cost.
const SAMPLE: Duration = Duration::from_millis(1);
/// Child processes per memory result.
const CHILDREN: usize = 5;
const MIB: usize = 1024 * 1024;

/// How much worse than the baseline is still accepted.
const TIME_TOLERANCE: f64 = 0.25;
const MEMORY_TOLERANCE: f64 = 0.10;
/// When the middle one of all time changes is past this, the machine changed rather than one function.
const MACHINE_SHIFT: f64 = 0.10;

const BASELINE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/benches/baseline.json");
const DOCUMENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../BENCHMARKS.md");

/// What each diagram is, whatever the machine. A change here is a change of the layout or the
/// drawing: explain it, correct the line, and take a new baseline.
const SHAPES: [&str; 6] = [
    "100 nodes, 150 edges, 150 labels, 2652 × 1762, SVG 69340 bytes, hits 522 on nodes, 606 on edges",
    "1000 nodes, 1500 edges, 1500 labels, 30732 × 2386, SVG 684246 bytes, hits 412 on nodes, 1014 on edges",
    "2000 nodes, 3000 edges, 3000 labels, 67092 × 2230, SVG 1375454 bytes, hits 368 on nodes, 1217 on edges",
    "12 steps, 12 arrows, 12 blocks, 12 wires, 146 × 1062, SVG 7111 bytes",
    "60 steps, 75 arrows, 60 blocks, 75 wires, 326 × 5886, SVG 39312 bytes",
    "250 steps, 322 arrows, 250 blocks, 322 wires, 896 × 24886, SVG 166495 bytes",
];

/// A graph with all a renderer needs to paint it.
#[derive(Clone)]
struct Drawn {
    graph: Graph,
    layout: Layout,
    labels: Vec<EdgeLabel>,
}

impl Drawn {
    fn new(graph: Graph) -> Drawn {
        let layout = layout(&graph);
        let labels = labels(&graph, &layout);
        Drawn { graph, layout, labels }
    }

    fn svg(&self) -> String {
        class::svg(&self.graph, &self.layout, &self.labels)
    }

    /// How many of the grid's points hit a node, and how many an edge.
    fn hits(&self) -> (usize, usize) {
        let b = self.layout.bounds;
        let at = |i: usize| (i as f32 + 0.5) / GRID as f32;
        let (mut nodes, mut edges) = (0, 0);
        for i in 0..GRID * GRID {
            match hit(&self.layout, black_box(pt(b.x + b.w * at(i % GRID), b.y + b.h * at(i / GRID))), 6.0) {
                Some(Item::Node(_)) => nodes += 1,
                Some(Item::Edge(_)) => edges += 1,
                None => {}
            }
        }
        (nodes, edges)
    }
}

/// `n` steps in a chain; every fifth is a decision whose "no" skips the next two steps, and
/// every other decision also sends work back four steps.
fn flowchart(n: usize) -> Flow {
    let id = |i: usize| format!("s-{i:04}");
    let decision = |i: usize| i % 5 == 4 && i + 3 < n;
    let steps = (0..n)
        .map(|i| {
            let kind = match i {
                0 => StepKind::Start,
                _ if i == n - 1 => StepKind::End,
                _ if decision(i) => StepKind::Decision,
                _ => StepKind::Action,
            };
            Step { id: id(i), label: format!("Step {}", i + 1), kind, ..Step::default() }
        })
        .collect();
    let mut arrows = Vec::new();
    let mut join = |from: usize, to: usize, label: &str| arrows.push(Arrow { id: format!("a-{:04}", arrows.len()), from: id(from), to: id(to), label: label.into(), ..Arrow::default() });
    for i in 0..n - 1 {
        join(i, i + 1, if decision(i) { "yes" } else { "" });
        if decision(i) {
            join(i, i + 3, "no");
            if i % 10 == 9 {
                join(i, i - 4, "again");
            }
        }
    }
    Flow { title: format!("{n} steps"), steps, arrows, ..Flow::default() }
}

fn figure(f: &Flow) -> Figure {
    flow(Notation::Flowchart, f).expect("the generated flowchart is valid")
}

fn shapes() -> Vec<String> {
    let mut out = Vec::new();
    for (_, nodes, _) in SIZES {
        let d = Drawn::new(fixtures::stress(nodes, SEED));
        let (b, (n, e)) = (d.layout.bounds, d.hits());
        out.push(format!("{} nodes, {} edges, {} labels, {:.0} × {:.0}, SVG {} bytes, hits {n} on nodes, {e} on edges", d.graph.nodes.len(), d.graph.edges.len(), d.labels.len(), b.w, b.h, d.svg().len()));
    }
    for (_, _, steps) in SIZES {
        let f = flowchart(steps);
        let g = figure(&f);
        out.push(format!("{} steps, {} arrows, {} blocks, {} wires, {:.0} × {:.0}, SVG {} bytes", f.steps.len(), f.arrows.len(), g.blocks.len(), g.wires.len(), g.bounds.w, g.bounds.h, svg(&g).len()));
    }
    out
}

/// One line of the results. `typical` is the median; `high` the 95th percentile of a time, the
/// largest of a memory size; `low` the least. Nanoseconds or bytes.
struct Row {
    name: &'static str,
    size: &'static str,
    typical: f64,
    high: f64,
    low: f64,
    samples: usize,
}

impl Row {
    fn new(name: &'static str, size: &'static str, mut v: Vec<f64>) -> Row {
        v.sort_by(f64::total_cmp);
        let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
        Row { name, size, typical: at(0.5), high: at(0.95), low: v[0], samples: v.len() }
    }

    fn memory(&self) -> bool {
        self.name.starts_with("memory")
    }

    /// A value of this row, in the unit people read.
    fn show(&self, v: f64) -> String {
        let units = if self.memory() { [(1024.0 * 1024.0, "MiB"), (1024.0, "KiB")] } else { [(1e6, "ms"), (1e3, "µs")] };
        match units.into_iter().find(|(u, _)| v >= *u) {
            Some((u, word)) => format!("{:.*} {word}", if v / u < 100.0 { 2 } else { 0 }, v / u),
            None => format!("{v:.0} {}", if self.memory() { "B" } else { "ns" }),
        }
    }
}

const HEAD: &str = "| Measure | Size | Median | p95 | Fastest or least | Samples |\n|---|---|---:|---:|---:|---:|\n";

impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "| {} | {} | {} | {} | {} | {} |", self.name, self.size, self.show(self.typical), self.show(self.high), self.show(self.low), self.samples)
    }
}

/// A function to time, and its samples so far in nanoseconds per call.
struct Timed<'a> {
    name: &'static str,
    size: &'static str,
    call: Box<dyn FnMut() + 'a>,
    samples: Vec<f64>,
}

fn timed<'a, T>(name: &'static str, size: &'static str, mut f: impl FnMut() -> T + 'a) -> Timed<'a> {
    Timed { name, size, call: Box::new(move || drop(black_box(f()))), samples: Vec::new() }
}

impl Timed<'_> {
    /// One round: a warm-up, then samples for [`ROUND`].
    fn round(&mut self) {
        let (start, mut calls) = (Instant::now(), 0u32);
        while start.elapsed() < WARM_UP {
            (self.call)();
            calls += 1;
        }
        let repeat = (SAMPLE.as_secs_f64() / (start.elapsed() / calls).as_secs_f64()).ceil() as u32;
        let (start, before) = (Instant::now(), self.samples.len());
        while start.elapsed() < ROUND || self.samples.len() < before + MIN_SAMPLES {
            let t = Instant::now();
            for _ in 0..repeat {
                (self.call)();
            }
            self.samples.push(t.elapsed().as_nanos() as f64 / f64::from(repeat));
        }
    }
}

fn measure() -> Result<Vec<Row>, Box<dyn Error>> {
    let diagrams = SIZES.map(|(size, nodes, steps)| {
        let f = flowchart(steps);
        let g = figure(&f);
        (size, Drawn::new(fixtures::stress(nodes, SEED)), f, g)
    });
    let mut all = Vec::new();
    for (size, d, f, g) in &diagrams {
        all.push(timed("layout: graph", size, move || layout(black_box(&d.graph))));
        all.push(timed("render: graph labels", size, move || labels(black_box(&d.graph), &d.layout)));
        all.push(timed("render: graph SVG", size, move || black_box(d).svg()));
        all.push(timed("hit: graph, 4,096 points", size, move || black_box(d).hits()));
        all.push(timed("layout and figure: flowchart", size, move || figure(black_box(f))));
        all.push(timed("render: flowchart SVG", size, move || svg(black_box(g))));
    }
    // In rounds, so that some seconds of other work on the machine spoil a part of every
    // function's samples instead of all of one's.
    for i in 1..=ROUNDS {
        eprintln!("round {i} of {ROUNDS}");
        all.iter_mut().for_each(Timed::round);
    }
    let mut rows: Vec<Row> = all.into_iter().map(|t| Row::new(t.name, t.size, t.samples)).collect();
    if resident("VmRSS").is_err() {
        eprintln!("memory is not measured: that needs Linux's /proc/self/status");
        return Ok(rows);
    }
    for (size, ..) in SIZES {
        for (family, names) in [("graph", ["memory held: graph", "memory peak: graph"]), ("flowchart", ["memory held: flowchart", "memory peak: flowchart"])] {
            let runs = (0..CHILDREN).map(|_| memory(family, size)).collect::<Result<Vec<_>, _>>()?;
            rows.extend(names.into_iter().enumerate().map(|(k, name)| Row::new(name, size, runs.iter().map(|r| r[k]).collect())));
        }
    }
    Ok(rows)
}

// ---- Memory: the kernel's count for a process that builds one diagram ----

/// A line of `/proc/self/status` in bytes: `VmRSS`, resident now, or `VmHWM`, the most ever.
fn resident(line: &str) -> Result<usize, Box<dyn Error>> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let kib = status.lines().find_map(|l| l.strip_prefix(line)?.strip_prefix(':')?.strip_suffix("kB"));
    Ok(kib.ok_or("the kernel gives no resident size")?.trim().parse::<usize>()? * 1024)
}

/// In the child: bytes one diagram holds, and the most the process ever had while building it.
fn weigh<T: Clone>(diagram: T) -> Result<(usize, usize), Box<dyn Error>> {
    let peak = resident("VmHWM")?;
    // One diagram is a few pages, so weigh many copies. The first ones fill the space that
    // building the diagram freed; the rest make the process grow by what they hold.
    let mut copies = Vec::with_capacity(1 << 16);
    let mut grow = |by: usize| -> Result<(usize, usize), Box<dyn Error>> {
        let (from, had) = (resident("VmRSS")?, copies.len());
        while resident("VmRSS")? < from + by {
            copies.push(diagram.clone());
        }
        Ok((resident("VmRSS")? - from, copies.len() - had))
    };
    grow(8 * MIB)?;
    let (grown, n) = grow(48 * MIB)?;
    black_box(&copies);
    Ok((grown / n, peak))
}

/// Runs this program again to build one diagram: [held, peak] in bytes.
fn memory(family: &str, size: &str) -> Result<[f64; 2], Box<dyn Error>> {
    let out = Command::new(std::env::current_exe()?).args(["--memory", family, size]).output()?;
    let text = String::from_utf8(out.stdout)?;
    let mut v = text.split_whitespace().map(str::parse::<f64>);
    match (v.next(), v.next()) {
        (Some(held), Some(peak)) if out.status.success() => Ok([held?, peak?]),
        _ => Err(format!("memory of {family} {size}: {}", String::from_utf8_lossy(&out.stderr)).into()),
    }
}

fn memory_child(family: &str, size: &str) -> Result<(), Box<dyn Error>> {
    let (_, nodes, steps) = SIZES.into_iter().find(|s| s.0 == size).ok_or("no such size")?;
    let (held, peak) = if family == "graph" { weigh(Drawn::new(fixtures::stress(nodes, SEED)))? } else { weigh(figure(&flowchart(steps)))? };
    println!("{held} {peak}");
    Ok(())
}

// ---- The baseline and the document ----

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).current_dir(env!("CARGO_MANIFEST_DIR")).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_owned())
}

/// The value after `key` in a file of `key: value` or `key=value` lines.
fn field(path: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| Some(l.strip_prefix(key)?.trim_matches(|c: char| c.is_whitespace() || ":=\"".contains(c)).to_owned()))
}

fn host() -> Vec<(&'static str, String)> {
    let unknown = || "unknown".to_owned();
    // The files that decide the numbers; the results themselves may be uncommitted.
    let clean = output("git", &["diff", "--quiet", "HEAD", "--", "src", "benches/diagrams.rs", "Cargo.toml", "../../Cargo.lock", "../../../../crates"]).is_some();
    let commit = output("git", &["rev-parse", "HEAD"]).unwrap_or_else(unknown);
    vec![
        ("Date", output("date", &["-u", "+%Y-%m-%d %H:%M UTC"]).unwrap_or_else(unknown)),
        ("Commit", if clean { commit } else { format!("{commit}, with uncommitted changes") }),
        ("CPU", field("/proc/cpuinfo", "model name").unwrap_or_else(unknown)),
        ("Cores", std::thread::available_parallelism().map_or_else(|_| unknown(), |n| n.to_string())),
        ("Memory", field("/proc/meminfo", "MemTotal").and_then(|m| m.strip_suffix(" kB")?.parse::<f64>().ok()).map_or_else(unknown, |kib| format!("{:.1} GiB", kib / 1024.0 / 1024.0))),
        ("System", format!("{}, Linux {}", field("/etc/os-release", "PRETTY_NAME").unwrap_or_else(unknown), output("uname", &["-r"]).unwrap_or_else(unknown))),
        ("Compiler", output("rustc", &["--version"]).unwrap_or_else(unknown)),
        ("Profile", if cfg!(debug_assertions) { "with debug assertions: not comparable" } else { "bench (optimized as release)" }.to_owned()),
        ("Load at the start", std::fs::read_to_string("/proc/loadavg").map_or_else(|_| unknown(), |l| l.split(' ').take(3).collect::<Vec<_>>().join(" "))),
    ]
}

fn save(host: &[(&str, String)], rows: &[Row]) -> Result<(), Box<dyn Error>> {
    let results: Vec<Value> = rows.iter().map(|r| json!({ "measure": r.name, "size": r.size, "unit": if r.memory() { "bytes" } else { "ns" }, "median": r.typical.round() as u64, "p95": r.high.round() as u64, "least": r.low.round() as u64, "samples": r.samples })).collect();
    let host_json: serde_json::Map<String, Value> = host.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect();
    std::fs::write(BASELINE, serde_json::to_string_pretty(&json!({ "host": host_json, "results": results }))? + "\n")?;

    const MARKS: (&str, &str) = ("<!-- results: written by --save -->\n", "<!-- end of results -->");
    let text = std::fs::read_to_string(DOCUMENT)?;
    let (before, rest) = text.split_once(MARKS.0).ok_or("BENCHMARKS.md has no results mark")?;
    let (_, after) = rest.split_once(MARKS.1).ok_or("BENCHMARKS.md has no end mark")?;
    let mut new = String::from("\n| Host | |\n|---|---|\n");
    host.iter().for_each(|(k, v)| new += &format!("| {k} | {v} |\n"));
    new += &format!("\n{HEAD}");
    rows.iter().for_each(|r| new += &format!("{r}\n"));
    std::fs::write(DOCUMENT, format!("{before}{}{new}\n{}{after}", MARKS.0, MARKS.1))?;
    println!("\nwrote {BASELINE}\nwrote {DOCUMENT}");
    Ok(())
}

/// Prints each result against the baseline and returns how many are worse than allowed. A time
/// counts only when its median and its fastest sample are both too slow: other work on the
/// machine delays some samples, a slower algorithm delays all of them.
fn compare(host: &[(&str, String)], rows: &[Row]) -> Result<usize, Box<dyn Error>> {
    let base: Value = serde_json::from_str(&std::fs::read_to_string(BASELINE)?)?;
    for (k, v) in host.iter().filter(|(k, _)| ["CPU", "Compiler", "Profile"].contains(k)) {
        if base["host"][k] != json!(v) {
            println!("\nwarning: {k} is \"{v}\", but {} in the baseline: a difference may not be the code's", base["host"][k]);
        }
    }
    println!("\n| Measure | Size | Baseline | Now | Median | Fastest or least | |\n|---|---|---:|---:|---:|---:|---|");
    let (mut worse, mut times) = (0, Vec::new());
    for r in rows {
        let old = base["results"].as_array().and_then(|a| a.iter().find(|b| b["measure"] == r.name && b["size"] == r.size));
        let (Some(median), Some(least)) = (old.and_then(|b| b["median"].as_f64()), old.and_then(|b| b["least"].as_f64())) else {
            return Err(format!("the baseline has no \"{}\", {}: take a new one with --save", r.name, r.size).into());
        };
        let allowed = 1.0 + if r.memory() { MEMORY_TOLERANCE } else { TIME_TOLERANCE };
        let change = [r.typical / median, r.low / least];
        let bad = change.iter().all(|c| *c > allowed);
        worse += usize::from(bad);
        if !r.memory() {
            times.push(change[0]);
        }
        println!("| {} | {} | {} | {} | {:+.1}% | {:+.1}% | {} |", r.name, r.size, r.show(median), r.show(r.typical), (change[0] - 1.0) * 100.0, (change[1] - 1.0) * 100.0, if bad { "REGRESSION" } else { "" });
    }
    println!("\n{worse} of {} worse than the baseline by more than {:.0}% (time) or {:.0}% (memory)", rows.len(), TIME_TOLERANCE * 100.0, MEMORY_TOLERANCE * 100.0);
    times.sort_by(f64::total_cmp);
    let shift = times[times.len() / 2] - 1.0;
    if shift.abs() > MACHINE_SHIFT {
        println!("warning: half of the times moved by {:+.0}% or more: the machine itself is probably faster or slower now. Run again when it is idle", shift * 100.0);
    }
    Ok(worse)
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, family, size] = args.as_slice()
        && mode == "--memory"
    {
        memory_child(family, size)?;
        return Ok(ExitCode::SUCCESS);
    }
    let has = |a: &str| args.iter().any(|x| x == a);
    for (now, recorded) in shapes().iter().zip(SHAPES) {
        assert_eq!(now, recorded, "a generated diagram changed: see SHAPES");
    }
    // `cargo bench` passes `--bench`; `cargo test` does not.
    if !has("--bench") {
        println!("the generated diagrams have their recorded shapes; run `cargo bench` to measure");
        return Ok(ExitCode::SUCCESS);
    }
    let host = host();
    let rows = measure()?;
    print!("{HEAD}");
    rows.iter().for_each(|r| println!("{r}"));
    let worse = if has("--compare") { compare(&host, &rows)? } else { 0 };
    if has("--save") {
        save(&host, &rows)?;
    }
    Ok(if worse == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
