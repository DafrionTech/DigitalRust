//! `--bench` for the graph galleries: frame timing in a real window, then one line on stdout.

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use rune::{FrameEncoded, FrameOutcome};

/// Frames recorded before the report.
pub const FRAMES: usize = 300;
/// (frame start, build + encode ms) of each drawn frame.
static DRAWN: Mutex<Vec<(Instant, f64)>> = Mutex::new(Vec::new());

/// When `main` began, if it said so.
static START: OnceLock<Instant> = OnceLock::new();

/// Called first in `main`, so the report can say how long the first frame took to appear.
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Frames recorded so far.
pub fn drawn() -> usize {
    DRAWN.lock().map_or(0, |f| f.len())
}

pub fn record(f: &FrameEncoded) {
    let (Some(start), Some(build), Some(encode)) = (f.started(), f.update_ms(), f.encode_ms()) else { return };
    if f.outcome() != FrameOutcome::Drawn {
        return;
    }
    let Ok(mut frames) = DRAWN.lock() else { return };
    frames.push((start, build + encode));
    if frames.len() == FRAMES {
        report(&frames);
    }
}

fn percentile(mut v: Vec<f64>, p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(f64::NAN)
}

/// Peak resident memory, from the kernel's own count.
fn peak_rss() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmHWM:")).map_or_else(|| "unknown".into(), |v| v.trim().to_owned())
}

fn report(frames: &[(Instant, f64)]) {
    // The first frames build the tree and upload glyphs; steady panning is what is measured.
    let steady = &frames[frames.len().min(30)..];
    let cost: Vec<f64> = steady.iter().map(|f| f.1).collect();
    let gaps: Vec<f64> = steady.windows(2).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
    // Window, GPU and first frame up to its encoding; not the loader before `main`, nor the present.
    if let (Some(start), Some((began, cost))) = (START.get(), frames.first()) {
        println!("bench: main to first frame encoded {:.0} ms", (*began - *start).as_secs_f64() * 1000.0 + cost);
    }
    println!(
        "bench: {} frames; build+encode ms p50 {:.2} p95 {:.2}; frame interval ms p50 {:.2} p95 {:.2}; peak RSS {}",
        steady.len(),
        percentile(cost.clone(), 0.5),
        percentile(cost, 0.95),
        percentile(gaps.clone(), 0.5),
        percentile(gaps, 0.95),
        peak_rss()
    );
}

