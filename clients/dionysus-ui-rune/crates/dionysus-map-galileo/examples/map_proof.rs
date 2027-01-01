//! ADR-037's proof: a pack drawn by Galileo in a Rune window, with Rune's text and marks over it.
//!
//! `cargo run --release -p dionysus-map-galileo --example map_proof -- PACK.pmtiles [--measure]`
//!
//! Drag pans, the wheel zooms, L switches Dafrion between dark and light. `--measure` pans and zooms
//! over Halifax with 200 marks, prints the frame times and quits. `RUNE_GPU_LOG=1` names the GPU and
//! `WGPU_ADAPTER_NAME` picks one.

#![forbid(unsafe_code)]

use std::f64::consts::TAU;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dionysus_map_galileo::{MAP_SLOT, MapCompositor};
use dionysus_map_pack::Pack;
use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_visualization::map::{Camera, Place};
use dionysus_visualization::pt;
use rune::color::hex;
use rune::{
    AppSpec, Cx, Drag, El, FrameEncoded, FrameOutcome, Key, KeyEvent, Phase, TextStyle, Tx,
    WheelEvent, effect, el, row, text,
};

const HALIFAX: (f64, f64) = (44.65, -63.57);
const LEVELS: [f64; 4] = [8.0, 12.0, 14.0, 16.0];
const MARKS: (u32, u32) = (20, 10);
/// Seconds at rest before each level's run, in which its first tiles come, and seconds in motion.
const REST: f64 = 2.0;
const RUN: f64 = 8.0;

/// The level being measured, or `LEVELS.len()` while none is.
static MEASURING: AtomicUsize = AtomicUsize::new(LEVELS.len());
/// Each frame drawn while measuring: its level, its start, and the milliseconds to build and encode it.
static FRAMES: Mutex<Vec<(usize, Instant, f64)>> = Mutex::new(Vec::new());

struct Ui {
    packs: Vec<Arc<Pack>>,
    camera: Option<Camera>,
    grab: Option<Camera>,
    look: Look,
    marks: Vec<Place>,
    /// With `--measure`: when it began, by the window's clock, and the level it is at.
    measure: bool,
    began: Option<f64>,
    step: Option<usize>,
}

fn pack() -> Pack {
    let Some(path) = rune::extra_args().iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: map_proof PACK.pmtiles [--measure]");
        std::process::exit(2);
    };
    Pack::open(Path::new(path)).unwrap_or_else(|e| {
        eprintln!("{path}: {e:?}");
        std::process::exit(1);
    })
}

fn init() -> Ui {
    Ui {
        packs: vec![Arc::new(pack())],
        camera: None,
        grab: None,
        look: Look::new(ThemeId::Dafrion, Appearance::Dark),
        marks: Vec::new(),
        measure: rune::extra_args().iter().any(|a| a == "--measure"),
        began: None,
        step: None,
    }
}

impl Ui {
    /// Over Halifax at `level`, with the marks spread over what shows.
    fn start(&mut self, size: (f32, f32), level: f64) {
        let camera = Camera::new(
            size,
            Place::new(HALIFAX.0, HALIFAX.1).expect("a place"),
            level,
        );
        let (across, down) = MARKS;
        self.marks = (0..across * down)
            .map(|i| {
                camera.to_place(pt(
                    ((i % across) as f32 + 0.5) * size.0 / across as f32,
                    ((i / across) as f32 + 0.5) * size.1 / down as f32,
                ))
            })
            .collect();
        self.camera = Some(camera);
    }
}

fn poll(s: &mut Ui, now: f64, tx: &mut Tx) -> bool {
    let (true, Some(size)) = (s.measure, s.camera.map(|c| c.size())) else {
        return false;
    };
    tx.wake_after(Duration::ZERO);
    let t = now - *s.began.get_or_insert(now);
    let step = (t / (REST + RUN)) as usize;
    let Some(&level) = LEVELS.get(step) else {
        s.measure = false;
        report();
        tx.quit();
        return false;
    };
    if s.step != Some(step) {
        s.step = Some(step);
        s.start(size, level);
    }
    let moving = t % (REST + RUN) - REST;
    MEASURING.store(if moving > 0.0 { step } else { LEVELS.len() }, Relaxed);
    if moving > 0.0 {
        // Round Halifax in a figure of eight, a window wide, twice in and out by a level.
        let (turn, middle) = (TAU * moving / RUN, pt(size.0 / 2.0, size.1 / 2.0));
        let mut c = Camera::new(
            size,
            Place::new(HALIFAX.0, HALIFAX.1).expect("a place"),
            level,
        );
        c.pan_by(
            size.0 * 0.5 * turn.sin() as f32,
            size.1 * 0.5 * (2.0 * turn).sin() as f32,
        );
        c.zoom_by(0.5 * (2.0 * turn).sin(), middle);
        s.camera = Some(c);
    }
    true
}

fn record(f: &FrameEncoded) {
    let step = MEASURING.load(Relaxed);
    if let (true, FrameOutcome::Drawn, Some(at), Some(build), Some(encode)) = (
        step < LEVELS.len(),
        f.outcome(),
        f.started(),
        f.update_ms(),
        f.encode_ms(),
    ) {
        FRAMES
            .lock()
            .expect("one thread")
            .push((step, at, build + encode));
    }
}

/// The value a share `p` of the way up the sorted `v`.
fn percentile(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0) * p).round() as usize)
        .copied()
        .unwrap_or(f64::NAN)
}

fn report() {
    let frames = FRAMES.lock().expect("one thread");
    for (i, level) in LEVELS.iter().enumerate() {
        let of: Vec<_> = frames.iter().filter(|f| f.0 == i).collect();
        // Wayland asks a covered window for no frames, and nothing says so.
        if (of.len() as f64) < RUN * 20.0 {
            println!(
                "level {level}: only {} frames in {RUN} s, not measured: keep the window uncovered",
                of.len()
            );
            continue;
        }
        let mut gaps: Vec<f64> = of
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).as_secs_f64() * 1000.0)
            .collect();
        let mut cost: Vec<f64> = of.iter().map(|f| f.2).collect();
        println!(
            "level {level}: {} frames; frame interval ms median {:.2} p95 {:.2} worst {:.2}; build+encode ms median {:.2} p95 {:.2} worst {:.2}",
            of.len(),
            percentile(&mut gaps, 0.5),
            percentile(&mut gaps, 0.95),
            percentile(&mut gaps, 1.0),
            percentile(&mut cost, 0.5),
            percentile(&mut cost, 0.95),
            percentile(&mut cost, 1.0),
        );
    }
}

fn view(s: &Ui, _: &mut Cx<Ui>) -> El {
    let p = s.look.palette();
    let [ink, chip, accent, ground] =
        [p.foreground, p.surface, p.accent, p.ground].map(|c| hex(c).expect("a theme colour"));
    let marks = s
        .camera
        .iter()
        .flat_map(|c| {
            s.marks
                .iter()
                .map(|m| c.to_screen(*m))
                .filter(|at| c.shows(*at, 8.0))
        })
        .enumerate();
    let marks = marks.map(|(i, at)| {
        el().key(format!("mark-{i}"))
            .absolute(at.x - 5.0, at.y - 5.0)
            .size(10.0, 10.0)
            .radius(5.0)
            .fill(accent)
            .border(1.5, ground)
    });
    let at = s.camera.map_or(String::new(), |c| {
        format!("level {:.2} · {}", c.level(), c.centre().words())
    });
    let label = |words: String| {
        row()
            .padding(8.0)
            .radius(6.0)
            .fill(chip)
            .child(text(words).font(TextStyle::new(13.0, 500.0)).color(ink))
    };
    effect(MAP_SLOT)
        .key("map")
        .w_full()
        .h_full()
        .clip_soft(0.0)
        .on_layout(|s: &mut Ui, [_, _, w, h]| match &mut s.camera {
            Some(c) => c.resize((w, h)),
            None => s.start((w, h), 12.0),
        })
        .on_drag(|s: &mut Ui, g: &mut Drag, _: &mut Tx| match g.phase {
            Phase::Down => s.grab = s.camera,
            Phase::Move => {
                if let Some(mut c) = s.grab {
                    c.pan_by(g.dx, g.dy);
                    s.camera = Some(c);
                }
            }
            Phase::Up => s.grab = None,
        })
        .on_wheel(|s: &mut Ui, e: WheelEvent, _: &mut Tx| {
            if let Some(c) = &mut s.camera {
                if e.precise || e.touch {
                    c.pan_by(e.dx, e.dy)
                } else {
                    c.zoom_by(f64::from(e.dy) / 140.0, pt(e.x, e.y))
                }
            }
            true
        })
        .children(marks)
        .child(label(at).absolute(16.0, 16.0))
        .child(
            label(format!(
                "{} · © OpenStreetMap contributors, Protomaps",
                s.look.name()
            ))
            .absolute(16.0, 56.0),
        )
}

fn key(s: &mut Ui, e: &KeyEvent, _: &mut Tx) -> bool {
    let switch = matches!(&e.key, Key::Text(t) if t.eq_ignore_ascii_case("l"));
    if switch {
        light(s, s.look.appearance == Appearance::Dark);
    }
    switch
}

fn light(s: &mut Ui, on: bool) {
    s.look = Look::new(
        ThemeId::Dafrion,
        if on {
            Appearance::Light
        } else {
            Appearance::Dark
        },
    );
}

fn main() {
    let app = rune::App::new(AppSpec {
        poll: Some(poll),
        on_key: Some(key),
        scenes: &[("dark", |s| light(s, false)), ("light", |s| light(s, true))],
        ..AppSpec::new("Map proof", (1280.0, 800.0), init, view)
    });
    let window = app.handle();
    let map = MapCompositor::new(
        |s: &Ui| &s.packs,
        |s: &Ui| s.camera.map(|c| (c, s.look)),
        move || window.update(|_, _| ()),
    )
    .expect("threads to read tiles on");
    app.compositor(map).on_frame_encoded(record).run();
}
