//! Opt-in R3AKT map sharing for operator-started live runs (ADR-027 proposed amendment; Rune
//! viewer ADR-014/020). Rune only supervises the optional `rch_marker_sender` child process and
//! reads its JSON status lines; it has no Fabric SDK dependency. Off by default.

use super::{LiveSession, Page, Skin, StreamMsg};
use rune::{El, TextEdit, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, TextInput};
use serde_json::Value;
use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const SENDER: &str = "rch_marker_sender";
const READY_TIMEOUT: Duration = Duration::from_secs(20);
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Default wall time per game tick while sharing (operator-set in the Map dialog, 10–600 s): a
/// real movement normally takes about one minute, and the Fabric hub must not be flooded. The
/// same value bounds the sender's drain and is the Behind threshold (one tick of backlog).
pub const DEFAULT_MOVE_MS: u64 = 60_000;
/// Default minimum gap between two sender messages (operator-set, 0.5–30 s), so a full move of
/// every unit (or the initial creates) spreads over most of a tick instead of a burst.
pub const DEFAULT_GAP_MS: u64 = 1_500;
/// Markers in one move of the 2.1 roster (32 pieces and 2 depots).
const ROSTER_MARKERS: u64 = 34;
/// Margin after the sender's `--drain-timeout-ms` before it is killed.
const DRAIN_MARGIN_MS: u64 = 5_000;
const CANCEL_GRACE: Duration = Duration::from_secs(3);
const EVIDENCE: &str = "Transport-delivered means the local Fabric daemon reported delivery. It does not confirm that the hub accepted a marker or that the map shows it.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Off,
    Connecting,
    Ready,
    Sharing,
    Behind,
    Failed,
    Stopped,
}

/// What the sender last reported; built only from its stdout JSON lines, never from stderr.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub state: State,
    pub pending: u64,
    pub delivered: u64,
    pub last_ms: Option<u64>,
    pub stale: u64,
    pub unsent: Option<u64>,
    /// First director event not published after the director disabled its broker output.
    pub gap: Option<u64>,
    pub draining: bool,
    pub note: String,
}

fn clip(s: &str) -> String {
    s.chars().take(200).collect()
}

impl Status {
    fn live(&self) -> bool {
        matches!(self.state, State::Ready | State::Sharing | State::Behind)
    }

    /// Apply one sender stdout line; anything that is not a status object is ignored.
    /// An oldest unsent marker older than `behind_ms` (one move) shows the session as Behind.
    pub fn apply(&mut self, line: &str, behind_ms: u64) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        match v["status"].as_str() {
            Some("ready") if self.state == State::Connecting => self.state = State::Ready,
            Some("progress") => {
                self.pending = n("pending");
                self.delivered = n("transport_delivered");
                self.last_ms = v["last_delivered_sim_time_ms"].as_u64().or(self.last_ms);
                self.stale = n("stale");
                if self.live() {
                    self.state = if n("oldest_pending_ms") > behind_ms {
                        State::Behind
                    } else if self.delivered > 0 || self.pending > 0 {
                        State::Sharing
                    } else {
                        State::Ready
                    };
                }
            }
            Some("stopped") => {
                self.state = State::Stopped;
                self.pending = 0;
                self.draining = false;
                self.unsent = Some(n("unsent"));
                self.delivered = n("transport_delivered");
                self.last_ms = v["last_delivered_sim_time_ms"].as_u64().or(self.last_ms);
                self.note = format!("stopped ({})", v["reason"].as_str().unwrap_or("unknown"));
            }
            Some("failed") => {
                self.state = State::Failed;
                self.draining = false;
                self.note = clip(v["error"].as_str().unwrap_or("the sender failed"));
            }
            _ => {}
        }
    }

    /// The director disabled its broker output (`BROKER|` line): later moves are not shared.
    /// A recorded gap, not a failure: the game and the sender keep running.
    pub fn broker_gap(&mut self, json: &str) {
        let v: Value = serde_json::from_str(json).unwrap_or_default();
        self.gap = Some(v["first_unpublished_sequence"].as_u64().unwrap_or(0));
    }

    pub fn fail(&mut self, note: &str) {
        self.state = State::Failed;
        self.draining = false;
        self.note = note.into();
    }

    /// The sender process ended; without a final status line that is a failure.
    pub fn exited(&mut self) {
        if !matches!(self.state, State::Stopped | State::Failed) {
            self.fail("the sender exited without a final status");
        }
    }

    pub fn summary(&self, tick_ms: u64) -> String {
        let word = format!("{:?}", self.state);
        match self.state {
            State::Off | State::Connecting => format!("Map: {word}"),
            State::Failed => format!("Map: Failed · {}", self.note),
            _ => {
                let mut s = format!("Map: {word} · {} pending", self.pending);
                if let Some(ms) = self.last_ms {
                    s += &format!(" · tick {} transport-delivered", ms / tick_ms.max(1));
                }
                if self.stale > 0 {
                    s += &format!(" · {} stale", self.stale);
                }
                if self.draining {
                    s += " · draining";
                }
                if let Some(unsent) = self.unsent {
                    s += &format!(" · {unsent} unsent");
                }
                if let Some(seq) = self.gap {
                    s += &format!(" · gap from event {seq}");
                }
                s
            }
        }
    }
}

/// A validated exercise profile. The identity is a file path reference handed to the sender in
/// its environment; its contents are never read here, and the path is never shown or logged.
#[derive(Clone, Debug)]
pub struct Profile {
    lat: f64,
    lon: f64,
    spacing: f64,
    endpoint: String,
    source: String,
    destination: String,
    identity: PathBuf,
    timing: Timing,
}

/// Sharing pace in milliseconds: wall time per move and minimum gap between hub messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub move_ms: u64,
    pub gap_ms: u64,
}

impl Timing {
    /// Shown in place of the speed control while sharing.
    pub fn note(&self) -> String {
        format!("Map sharing: 1 move per {} s", secs(self.move_ms))
    }

    /// The whole roster's paced updates do not fit in one move, so markers fall behind.
    pub fn lags(&self) -> bool {
        ROSTER_MARKERS * self.gap_ms > self.move_ms
    }
}

fn secs(ms: u64) -> String {
    (ms as f64 / 1000.0).to_string()
}

fn is_hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Sender arguments shared by preview, check and run: hex board, private mapping and the run's
/// broker scope. No key material and no identity path.
pub fn sender_args(
    p: &Profile,
    board: (i64, i64),
    scope: &str,
    journal: &Path,
    mapping: &Path,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--hex".into(),
        format!("odd-r:{}x{}", board.0, board.1).into(),
        "--mapping".into(),
        mapping.into(),
        "--broker-scope".into(),
        scope.into(),
        journal.into(),
    ];
    for s in [
        p.lat.to_string(),
        p.lon.to_string(),
        p.spacing.to_string(),
        p.endpoint.clone(),
        p.source.clone(),
        p.destination.clone(),
    ] {
        args.push(s.into());
    }
    args
}

/// Sender arguments for `--clear` or `--recreate` of the markers in one run's mapping, paced by
/// the dialog's message gap. No key material and no identity path.
pub fn maintenance_args(p: &Profile, mapping: &Path, clear: bool) -> Vec<OsString> {
    vec![
        if clear { "--clear" } else { "--recreate" }.into(),
        "--mapping".into(),
        mapping.into(),
        "--pace-ms".into(),
        p.timing.gap_ms.to_string().into(),
        p.endpoint.clone().into(),
        p.source.clone().into(),
        p.destination.clone().into(),
    ]
}

/// Director arguments for one shared run: the same journal and scope as the sender, and one
/// tick per operator-set move time.
pub fn director_args(journal: &Path, scope: &str, t: Timing) -> Vec<OsString> {
    vec![
        "--broker".into(),
        journal.into(),
        "--broker-scope".into(),
        scope.into(),
        "--tick-ms".into(),
        t.move_ms.to_string().into(),
    ]
}

/// Sender run flags: stop on request, paced sends and a drain bounded to one tick.
pub fn run_flags(t: Timing) -> Vec<OsString> {
    vec![
        "--stdin-control".into(),
        "--pace-ms".into(),
        t.gap_ms.to_string().into(),
        "--drain-timeout-ms".into(),
        t.move_ms.to_string().into(),
    ]
}

/// A fresh scope per run, never `config.id`: a second run of the same template gets its own.
pub fn new_scope() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("simmanager-{nanos}-{}", std::process::id())
}

/// A new private (0700) folder for one run's journal and marker mapping.
pub fn private_dir(base: &Path, scope: &str) -> std::io::Result<PathBuf> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(base)?;
    let dir = base.join(scope);
    // Not recursive: fails if it already exists, so a journal or mapping is never reused.
    builder.recursive(false).create(&dir)?;
    Ok(dir)
}

fn runtime_base() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("r3akt-map")
}

/// What a preview or check line means for the operator.
pub fn describe(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["status"].as_str()? {
        "preview" => {
            let corners: Vec<String> = v["corners"]
                .as_array()?
                .iter()
                .map(|c| {
                    format!(
                        "({},{}) {:.6}, {:.6}",
                        c["cell"][0],
                        c["cell"][1],
                        c["lat"].as_f64().unwrap_or(f64::NAN),
                        c["lon"].as_f64().unwrap_or(f64::NAN)
                    )
                })
                .collect();
            Some(format!("Board corners: {}", corners.join(" · ")))
        }
        "checked" => Some(
            "Connection OK: the local daemon is reachable and the identity matches the source. No marker was written."
                .into(),
        ),
        "stopped" => Some(format!(
            "{}: {} marker(s) transport-delivered, {} unsent, {} skipped without a stored position ({}).",
            if v["mode"] == "clear" { "Clear" } else { "Recreate" },
            v["transport_delivered"],
            v["unsent"],
            v["skipped"],
            v["reason"].as_str().unwrap_or("unknown"),
        )),
        "failed" => Some(format!(
            "Failed: {}",
            clip(v["error"].as_str().unwrap_or("unknown error"))
        )),
        _ => None,
    }
}

/// Run a one-shot sender mode off the UI thread; the child is always reaped.
fn one_shot(mut cmd: Command, timeout: Duration) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                let _ = tx.send(format!("Cannot start {SENDER}: {e}"));
                return;
            }
        };
        let stdout = child.stdout.take().expect("piped stdout");
        let (ltx, lrx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if ltx.send(line).is_err() {
                    break;
                }
            }
        });
        let deadline = Instant::now() + timeout;
        let answer = loop {
            match lrx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    if let Some(text) = describe(&line) {
                        break text;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    break format!("No answer within {} s.", timeout.as_secs());
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break "The sender exited without a status line.".into();
                }
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        let _ = tx.send(answer);
    });
    rx
}

pub enum Event {
    None,
    /// The sender reported `ready`: start the director.
    Ready,
    /// The sender failed before `ready`: offer Retry or Run offline.
    ArmFailed(String),
}

pub struct RchMap {
    /// `rch_marker_sender`, present only in an `rch-live` build.
    pub binary: Option<PathBuf>,
    pub open: bool,
    pub armed: bool,
    pub lat: TextEdit,
    pub lon: TextEdit,
    pub spacing: TextEdit,
    pub destination: TextEdit,
    pub source: TextEdit,
    pub endpoint: TextEdit,
    pub identity: TextEdit,
    pub move_secs: TextEdit,
    pub gap_secs: TextEdit,
    pub status: Status,
    pub scope: String,
    pub dir: Option<PathBuf>,
    pub probe_text: String,
    pub arm_error: Option<String>,
    /// Clear asked for; waiting for the operator's confirmation.
    pub confirm_clear: bool,
    board: (i64, i64),
    tick_ms: u64,
    /// The pace of the running session, fixed at launch.
    timing: Timing,
    session: Option<LiveSession>,
    deadline: Option<Instant>,
    probe: Option<Receiver<String>>,
}

impl RchMap {
    /// In-memory settings (the app has no settings store); the origin is the exercise example.
    pub fn new(binary: Option<PathBuf>) -> Self {
        let identity = std::env::var("GROUNDSIM_IDENTITY_FILE").unwrap_or_default();
        Self {
            binary,
            open: false,
            armed: false,
            lat: TextEdit::new("43.967594"),
            lon: TextEdit::new("-66.090628"),
            spacing: TextEdit::new("100"),
            destination: TextEdit::default(),
            source: TextEdit::default(),
            endpoint: TextEdit::new("tcp://127.0.0.1:19100"),
            identity: TextEdit::new(identity),
            move_secs: TextEdit::new(secs(DEFAULT_MOVE_MS)),
            gap_secs: TextEdit::new(secs(DEFAULT_GAP_MS)),
            status: Status::default(),
            scope: String::new(),
            dir: None,
            probe_text: String::new(),
            arm_error: None,
            confirm_clear: false,
            board: (0, 0),
            tick_ms: 1,
            timing: Timing {
                move_ms: DEFAULT_MOVE_MS,
                gap_ms: DEFAULT_GAP_MS,
            },
            session: None,
            deadline: None,
            probe: None,
        }
    }

    /// The pace from the dialog: move time 10–600 s, message gap 0.5–30 s.
    pub fn timing_input(&self) -> Result<Timing, String> {
        let ms = |e: &TextEdit, range: std::ops::RangeInclusive<f64>, err: &str| {
            e.text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| range.contains(v))
                .map(|v| (v * 1000.0).round() as u64)
                .ok_or_else(|| err.to_owned())
        };
        Ok(Timing {
            move_ms: ms(
                &self.move_secs,
                10.0..=600.0,
                "Seconds per move must be a number from 10 to 600.",
            )?,
            gap_ms: ms(
                &self.gap_secs,
                0.5..=30.0,
                "Seconds between hub messages must be a number from 0.5 to 30.",
            )?,
        })
    }

    /// The pace a sharing run uses: the running session's, else the dialog's (default if invalid).
    pub fn timing(&self) -> Timing {
        if self.active() {
            self.timing
        } else {
            self.timing_input().unwrap_or(self.timing)
        }
    }

    pub fn profile(&self, need_identity: bool) -> Result<Profile, String> {
        let number = |e: &TextEdit, what: &str| {
            e.text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("Enter a number for {what}."))
        };
        let (lat, lon, spacing) = (
            number(&self.lat, "origin latitude")?,
            number(&self.lon, "origin longitude")?,
            number(&self.spacing, "hex spacing")?,
        );
        if !(-80.0..=80.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || spacing <= 0.0 {
            return Err(
                "Origin must be within ±80° latitude and ±180° longitude; spacing above 0 m."
                    .into(),
            );
        }
        let (source, destination) = (
            self.source.text.trim().to_ascii_lowercase(),
            self.destination.text.trim().to_ascii_lowercase(),
        );
        if !is_hex32(&source) || !is_hex32(&destination) {
            return Err("Source and destination must be 32-character hex hashes.".into());
        }
        let endpoint = self.endpoint.text.trim().to_owned();
        if endpoint.is_empty() || endpoint.contains(char::is_whitespace) {
            return Err(
                "Enter the local daemon endpoint, for example tcp://127.0.0.1:19100.".into(),
            );
        }
        let timing = self.timing_input()?;
        let identity = PathBuf::from(self.identity.text.trim());
        if need_identity && !identity.is_file() {
            return Err("The sender identity reference does not name a readable file.".into());
        }
        Ok(Profile {
            lat,
            lon,
            spacing,
            endpoint,
            source,
            destination,
            identity,
            timing,
        })
    }

    fn command(&self, binary: &Path, profile: &Profile, args: Vec<OsString>) -> Command {
        let mut cmd = Command::new(binary);
        cmd.args(args)
            .env("GROUNDSIM_IDENTITY_FILE", &profile.identity)
            // Never reuse markers from an inherited environment.
            .env_remove("GROUNDSIM_MARKERS_FILE");
        cmd
    }

    pub fn active(&self) -> bool {
        self.session.is_some()
    }

    pub fn busy(&self) -> bool {
        self.session.is_some() || self.probe.is_some()
    }

    /// Arm validates the profile; the sender starts only with the next live run.
    pub fn arm(&mut self) {
        match self.profile(true) {
            Ok(_) => {
                self.armed = true;
                self.probe_text = "Armed: the next live run shares piece positions.".into();
            }
            Err(e) => self.probe_text = e,
        }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
        if self.session.is_none() {
            self.status = Status::default();
        }
        self.probe_text = "Off: live runs stay offline.".into();
    }

    /// `--preview` (footprint, no daemon) or `--check` (daemon and identity, no markers).
    pub fn probe(&mut self, check: bool, board: Result<(i64, i64), String>) {
        let Some(binary) = self.binary.clone() else {
            return;
        };
        let started = board.and_then(|board| {
            let profile = self.profile(check)?;
            // Neither mode opens the journal or creates the mapping; the paths only fill the slots.
            let unused = std::env::temp_dir().join("r3akt-map-probe-unused");
            let mut args = vec![if check { "--check" } else { "--preview" }.into()];
            args.extend(sender_args(
                &profile,
                board,
                "probe",
                &unused,
                &unused.join("mapping.json"),
            ));
            Ok(self.command(&binary, &profile, args))
        });
        match started {
            Ok(cmd) => {
                self.probe_text = if check {
                    "Testing the connection…"
                } else {
                    "Computing the board footprint…"
                }
                .into();
                self.probe = Some(one_shot(cmd, PROBE_TIMEOUT));
            }
            Err(e) => self.probe_text = e,
        }
    }

    /// The last run's private mapping, if it exists (kept for this app session only).
    pub fn last_mapping(&self) -> Option<PathBuf> {
        self.dir
            .as_ref()
            .map(|d| d.join("mapping.json"))
            .filter(|p| p.is_file())
    }

    /// `--clear` (delete the last run's markers from the hub) or `--recreate` (same IDs, last
    /// positions), only for markers in the last run's mapping and never while sharing.
    pub fn maintain(&mut self, clear: bool) {
        self.confirm_clear = false;
        let (Some(binary), Some(mapping)) = (self.binary.clone(), self.last_mapping()) else {
            return;
        };
        if self.armed || self.busy() {
            return;
        }
        match self.profile(true) {
            Ok(profile) => {
                // shortcut: sized for the 2.1 roster (34 markers); a larger mapping may need longer.
                let timeout =
                    Duration::from_millis(2 * ROSTER_MARKERS * profile.timing.gap_ms + 120_000);
                let args = maintenance_args(&profile, &mapping, clear);
                self.probe_text = if clear {
                    "Clearing this run's markers from the hub…"
                } else {
                    "Recreating this run's markers…"
                }
                .into();
                self.probe = Some(one_shot(self.command(&binary, &profile, args), timeout));
            }
            Err(e) => self.probe_text = e,
        }
    }

    /// Start the sender for one run; returns the director's broker arguments.
    pub fn launch(&mut self, board: (i64, i64), tick_ms: u64) -> Result<Vec<OsString>, String> {
        if self.session.is_some() {
            return Err("Map sharing from the previous run is still draining. Wait, or press Stop sharing again to cancel it.".into());
        }
        let binary = self
            .binary
            .clone()
            .ok_or(format!("{SENDER} is not built next to this app."))?;
        let profile = self.profile(true)?;
        let scope = new_scope();
        let dir = private_dir(&runtime_base(), &scope)
            .map_err(|e| format!("Cannot create the private run folder: {e}"))?;
        let journal = dir.join("journal.sqlite");
        let mut args = run_flags(profile.timing);
        args.extend(sender_args(
            &profile,
            board,
            &scope,
            &journal,
            &dir.join("mapping.json"),
        ));
        let session = LiveSession::spawn(self.command(&binary, &profile, args))
            .map_err(|e| format!("Cannot start {SENDER}: {e}"))?;
        self.session = Some(session);
        self.status = Status {
            state: State::Connecting,
            ..Status::default()
        };
        self.deadline = Some(Instant::now() + READY_TIMEOUT);
        self.board = board;
        self.tick_ms = tick_ms;
        self.timing = profile.timing;
        self.dir = Some(dir);
        let args = director_args(&journal, &scope, profile.timing);
        self.scope = scope;
        Ok(args)
    }

    /// Stop sharing: first press drains queued markers, a second press cancels. The game goes on.
    pub fn stop(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        if self.status.state == State::Connecting {
            self.abort("cancelled before the sender was ready");
        } else if !self.status.draining {
            session.send("stop");
            self.status.draining = true;
            self.deadline =
                Some(Instant::now() + Duration::from_millis(self.timing.move_ms + DRAIN_MARGIN_MS));
        } else {
            session.close_stdin();
            self.deadline = Some(Instant::now() + CANCEL_GRACE);
        }
    }

    /// Reap the sender now (closing stdin first) and record why.
    pub fn abort(&mut self, note: &str) {
        self.session = None;
        self.deadline = None;
        self.status.fail(note);
        self.status.state = State::Stopped;
    }

    /// The director exited (game over, stopped or crashed): drain what is queued, bounded.
    pub fn director_ended(&mut self) {
        if self.session.is_some() && !self.status.draining {
            self.stop();
        }
    }

    /// Cross-check the armed board against the director's first report; a mismatch would
    /// misplace every marker, so sharing is cancelled.
    pub fn check_board(&mut self, w: i64, h: i64) {
        if self.status.live() && (w, h) != self.board {
            let note = format!(
                "board {w}x{h} differs from the armed {}x{}; sharing cancelled",
                self.board.0, self.board.1
            );
            if let Some(session) = &mut self.session {
                session.close_stdin();
            }
            self.deadline = Some(Instant::now() + CANCEL_GRACE);
            self.status.fail(&note);
        }
    }

    pub fn summary(&self) -> String {
        self.status.summary(self.tick_ms)
    }

    pub fn poll(&mut self) -> (bool, Event) {
        let mut changed = false;
        if let Some(rx) = &self.probe
            && let Ok(text) = rx.try_recv()
        {
            self.probe_text = text;
            self.probe = None;
            changed = true;
        }
        let Some(session) = &mut self.session else {
            return (changed, Event::None);
        };
        let connecting = self.status.state == State::Connecting;
        let behind_ms = self.timing.move_ms;
        let mut closed = false;
        while let Ok(msg) = session.rx.try_recv() {
            changed = true;
            match msg {
                StreamMsg::Line(line) => self.status.apply(&line, behind_ms),
                // Diagnostics only: never parsed, never shown (no raw SDK logs in the UI).
                StreamMsg::Stderr(_) => {}
                StreamMsg::Closed => closed = true,
            }
        }
        if self.deadline.is_some_and(|d| Instant::now() >= d) {
            if self.status.state == State::Connecting {
                self.status
                    .fail("no ready status within 20 s; the sender was stopped");
            } else if !matches!(self.status.state, State::Failed) {
                self.status
                    .fail("draining timed out; the sender was stopped");
            }
            closed = true;
        }
        if self.status.state == State::Ready && connecting {
            self.deadline = None;
        }
        if closed {
            changed = true;
            self.session = None; // LiveSession::drop closes stdin, waits briefly, then kill+wait.
            self.deadline = None;
            self.status.exited();
        }
        let event = match (connecting, self.status.state) {
            (true, State::Ready | State::Sharing | State::Behind) => Event::Ready,
            (true, State::Failed | State::Stopped) => {
                if self.session.is_some() {
                    self.session = None;
                }
                Event::ArmFailed(self.status.note.clone())
            }
            _ => Event::None,
        };
        (changed, event)
    }
}

/// The status chip, shown in the live header even with every panel closed; opens the control.
pub fn chip(p: &Page, k: &Skin) -> El {
    let tone = match p.map.status.state {
        State::Ready | State::Sharing => Some(k.c.success),
        State::Connecting => Some(k.c.info),
        State::Behind => Some(k.c.warning),
        State::Failed => Some(k.c.danger),
        State::Off | State::Stopped => None,
    };
    let dot = tone.map_or(k.c.text_weak, |t| t.fg);
    let summary = if p.map.armed && p.map.status.state == State::Off {
        "Map: Armed".into()
    } else {
        p.map.summary()
    };
    let help = format!("R3AKT map sharing. {summary}. {EVIDENCE}");
    // Keep the header on one line; the tooltip and the control carry the full text.
    let label = if summary.chars().count() > 48 {
        summary.chars().take(47).collect::<String>() + "…"
    } else {
        summary.clone()
    };
    Button::new(summary)
        .help(help)
        .variant(ButtonVariant::Outline)
        .label_with(move |font, ink| {
            row()
                .gap(6.0)
                .center_y()
                .child(col().size(8.0, 8.0).radius(4.0).fill(dot))
                .child(text(label.clone()).font(font).color(ink))
        })
        .on_press(|s: &mut Page| s.map.open = true)
        .build(k)
        .key("rch-map-chip")
}

/// A labelled text field; `key` lets scripted runs target it.
fn field(
    key: &str,
    label: &str,
    value: &TextEdit,
    project: impl Fn(&mut Page) -> &mut TextEdit + 'static,
    k: &Skin,
) -> El {
    col()
        .gap(4.0)
        .child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_strong),
        )
        .child(
            TextInput::new(value)
                .label(label)
                .on_edit(project)
                .build(k)
                .w_full()
                .key(key.to_owned()),
        )
}

fn note(message: impl Into<String>, k: &Skin) -> El {
    text(message.into())
        .font(k.ty.small)
        .color(k.c.text_weak)
        .wrap()
        .w_full()
}

/// The control dialog and the arm-failure choice (Retry, Run offline).
pub fn dialogs(p: &Page, k: &Skin, layer: &mut Vec<El>) {
    let m = &p.map;
    let available = m.binary.is_some();
    let maintainable = available && !m.armed && !m.busy() && m.last_mapping().is_some();
    let mut body = col().w_full().gap(10.0).padding(20.0).child(note(
        "One-way sharing of synthetic piece positions to an exercise R3AKT map through the local Fabric daemon. Off by default; arena, batch, sweeps, comparison, reproduction and replay stay offline.",
        k,
    ));
    if !available {
        body = body.child(note(
            format!("{SENDER} is not built next to this app, so live runs stay offline. Build it with: cargo build --locked -p groundsim --features rch-live --bin {SENDER} --bin hybrid_director"),
            k,
        ));
    }
    body = body.child(note(
        format!("Pace: a shared run plays one game tick per 'Seconds per move' (default {} s, 10–600) and the sender waits at least 'Seconds between hub messages' (default {} s, 0.5–30) between messages, so the hub is not flooded. A Stop drains for at most one move; a backlog older than one move shows Behind. Offline runs keep their speed.", secs(DEFAULT_MOVE_MS), secs(DEFAULT_GAP_MS)),
        k,
    ));
    body = body
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(field("rch-map-lat", "Origin latitude (cell 0,0)", &m.lat, |p| &mut p.map.lat, k).w(0.0).grow(1.0))
                .child(field("rch-map-lon", "Origin longitude", &m.lon, |p| &mut p.map.lon, k).w(0.0).grow(1.0))
                .child(field("rch-map-spacing", "Hex spacing (m)", &m.spacing, |p| &mut p.map.spacing, k).w(0.0).grow(1.0)),
        )
        .child(field(
            "rch-map-destination",
            "Destination hub hash (32 hex)",
            &m.destination,
            |p| &mut p.map.destination,
            k,
        ))
        .child(field(
            "rch-map-source",
            "Source hash (32 hex)",
            &m.source,
            |p| &mut p.map.source,
            k,
        ))
        .child(field(
            "rch-map-endpoint",
            "Local daemon endpoint",
            &m.endpoint,
            |p| &mut p.map.endpoint,
            k,
        ))
        .child(field(
            "rch-map-identity",
            "Sender identity reference (file path; passed to the sender, never read or shown elsewhere)",
            &m.identity,
            |p| &mut p.map.identity,
            k,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(field("rch-map-move-secs", "Seconds per move (10–600)", &m.move_secs, |p| &mut p.map.move_secs, k).w(0.0).grow(1.0))
                .child(field("rch-map-gap-secs", "Seconds between hub messages (0.5–30)", &m.gap_secs, |p| &mut p.map.gap_secs, k).w(0.0).grow(1.0)),
        )
        .children(
            m.timing_input()
                .is_ok_and(|t| t.lags())
                .then(|| note("One move's updates take longer than a move; markers will lag.", k)),
        )
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("Preview grid")
                        .disabled(!available || m.probe.is_some())
                        .on_press(|p: &mut Page| {
                            let board = p.manager.board();
                            p.map.probe(false, board);
                        })
                        .build(k)
                        .key("rch-map-preview"),
                )
                .child(
                    Button::new("Test connection")
                        .disabled(!available || m.probe.is_some())
                        .on_press(|p: &mut Page| {
                            let board = p.manager.board();
                            p.map.probe(true, board);
                        })
                        .build(k)
                        .key("rch-map-check"),
                )
                .child(if m.armed {
                    Button::new("Turn off")
                        .on_press(|p: &mut Page| p.map.disarm())
                        .build(k)
                        .key("rch-map-off")
                } else {
                    Button::new("Arm")
                        .variant(ButtonVariant::Contrast)
                        .disabled(!available)
                        .on_press(|p: &mut Page| p.map.arm())
                        .build(k)
                        .key("rch-map-arm")
                })
                .child(
                    Button::new(if m.status.draining {
                        "Cancel sharing"
                    } else {
                        "Stop sharing"
                    })
                    .disabled(!m.active())
                    .on_press(|p: &mut Page| p.map.stop())
                    .build(k)
                        .key("rch-map-stop"),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("Clear map markers")
                        .help("Delete the last run's markers (and only those) from the hub; they can be recreated.")
                        .disabled(!maintainable)
                        .on_press(|p: &mut Page| p.map.confirm_clear = true)
                        .build(k)
                        .key("rch-map-clear"),
                )
                .child(
                    Button::new("Recreate markers")
                        .help("Recreate the last run's cleared markers with the same IDs at their last positions.")
                        .disabled(!maintainable)
                        .on_press(|p: &mut Page| p.map.maintain(false))
                        .build(k)
                        .key("rch-map-recreate"),
                ),
        )
        .children((!m.probe_text.is_empty()).then(|| note(m.probe_text.clone(), k)))
        .child(note(
            if m.scope.is_empty() {
                m.summary()
            } else {
                format!("{} · scope {}", m.summary(), m.scope)
            },
            k,
        ))
        .child(note(EVIDENCE, k));
    Dialog::new("rch-map", "R3AKT map")
        .open(m.open)
        .fit()
        .width(640.0)
        .on_close(|s: &mut Page| s.map.open = false)
        .child(body)
        .build(k, layer);

    Dialog::new("rch-map-clear-confirm", "Clear map markers?")
        .description("Sends a delete to the hub for every marker the last run created. Markers of anyone else are never touched. Recreate markers puts them back with the same IDs at their last positions.")
        .open(m.confirm_clear)
        .fit()
        .width(520.0)
        .on_close(|s: &mut Page| s.map.confirm_clear = false)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .padding(20.0)
                .child(col().grow(1.0))
                .child(
                    Button::new("Cancel")
                        .on_press(|p: &mut Page| p.map.confirm_clear = false)
                        .build(k)
                        .key("rch-map-clear-cancel"),
                )
                .child(
                    Button::new("Delete markers")
                        .variant(ButtonVariant::Danger)
                        .on_press(|p: &mut Page| p.map.maintain(true))
                        .build(k)
                        .key("rch-map-clear-confirm"),
                ),
        )
        .build(k, layer);

    let error = m.arm_error.clone().unwrap_or_default();
    Dialog::new("rch-map-failed", "Map sharing could not start")
        .description(error)
        .open(m.arm_error.is_some())
        .fit()
        .width(520.0)
        .on_close(|s: &mut Page| s.map.arm_error = None)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .padding(20.0)
                .child(col().grow(1.0))
                .child(
                    Button::new("Run offline")
                        .on_press(|p: &mut Page| {
                            p.map.arm_error = None;
                            p.start_run(false);
                        })
                        .build(k)
                        .key("rch-map-offline"),
                )
                .child(
                    Button::new("Retry")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|p: &mut Page| {
                            p.map.arm_error = None;
                            p.start_run(true);
                        })
                        .build(k)
                        .key("rch-map-retry"),
                ),
        )
        .build(k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(identity: PathBuf) -> RchMap {
        let mut m = RchMap::new(None);
        m.source = TextEdit::new("a".repeat(32));
        m.destination = TextEdit::new("B".repeat(32));
        m.identity = TextEdit::new(identity.to_string_lossy().into_owned());
        m
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}-{}", new_scope()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn clear_and_recreate_use_the_last_mapping_and_dialog_settings_only() {
        let dir = scratch("rch-maint");
        let identity = dir.join("id");
        fs::write(&identity, b"k").unwrap();
        let mut m = profile(identity.clone());
        m.gap_secs = TextEdit::new("2");
        let p = m.profile(true).unwrap();
        let mapping = dir.join("mapping.json");
        let args: Vec<String> = maintenance_args(&p, &mapping, true)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        let tail = [
            "--pace-ms".into(),
            "2000".into(),
            "tcp://127.0.0.1:19100".into(),
            "a".repeat(32),
            "b".repeat(32),
        ];
        assert_eq!(
            args[..3],
            ["--clear", "--mapping", mapping.to_str().unwrap()]
        );
        assert_eq!(args[3..], tail);
        assert_eq!(maintenance_args(&p, &mapping, false)[0], "--recreate");
        assert!(!args.iter().any(|a| *a == identity.to_string_lossy()));
        // Disabled until the last run's mapping exists.
        assert!(m.last_mapping().is_none());
        m.dir = Some(dir.clone());
        assert!(m.last_mapping().is_none());
        fs::write(&mapping, b"{}").unwrap();
        assert_eq!(m.last_mapping(), Some(mapping));
        let done = describe(r#"{"status":"stopped","mode":"clear","reason":"done","unsent":0,"transport_delivered":33,"skipped":1}"#).unwrap();
        assert!(done.starts_with("Clear: 33 marker(s) transport-delivered, 0 unsent, 1 skipped"));
        assert!(describe(r#"{"status":"ready","mode":"clear","markers":3}"#).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_status_lines_and_ignores_prose() {
        let mut s = Status {
            state: State::Connecting,
            ..Status::default()
        };
        s.apply("RCH marker sender ready", DEFAULT_MOVE_MS);
        s.apply("{not json", DEFAULT_MOVE_MS);
        assert_eq!(s.state, State::Connecting);
        s.apply(
            r#"{"status":"ready","scope":"x","grid":"hex-odd-r","markers_only":true}"#,
            DEFAULT_MOVE_MS,
        );
        assert_eq!(s.state, State::Ready);
        s.apply(r#"{"status":"progress","pending":3,"queued":5,"transport_delivered":7,"coalesced":0,"retries":0,"last_sequence":9,"last_delivered_sim_time_ms":4500,"oldest_pending_ms":200,"stale":1}"#, DEFAULT_MOVE_MS);
        assert_eq!(
            (s.state, s.pending, s.delivered, s.stale),
            (State::Sharing, 3, 7, 1)
        );
        assert_eq!(
            s.summary(450),
            "Map: Sharing · 3 pending · tick 10 transport-delivered · 1 stale"
        );
        assert!(!s.summary(450).contains("on map") && !s.summary(450).contains("confirmed"));
    }

    #[test]
    fn behind_failed_gap_and_unsent_transitions() {
        let mut s = Status {
            state: State::Ready,
            ..Status::default()
        };
        s.apply(r#"{"status":"progress","pending":40,"transport_delivered":2,"last_delivered_sim_time_ms":null,"oldest_pending_ms":90000,"stale":0}"#, DEFAULT_MOVE_MS);
        assert_eq!(s.state, State::Behind);
        s.apply(r#"{"status":"progress","pending":1,"transport_delivered":50,"last_delivered_sim_time_ms":900,"oldest_pending_ms":10,"stale":0}"#, DEFAULT_MOVE_MS);
        assert_eq!(s.state, State::Sharing);
        // A director broker failure is a recorded gap, not an error.
        s.broker_gap(
            r#"{"status":"disabled","error":"disk full","first_unpublished_sequence":812}"#,
        );
        assert_eq!((s.state, s.gap), (State::Sharing, Some(812)));
        assert!(s.summary(60).ends_with("gap from event 812"));
        s.apply(r#"{"status":"stopped","reason":"drain_timeout","unsent":4,"last_sequence":811,"transport_delivered":60,"last_delivered_sim_time_ms":1200}"#, DEFAULT_MOVE_MS);
        assert_eq!((s.state, s.unsent, s.pending), (State::Stopped, Some(4), 0));
        assert!(s.summary(60).contains("4 unsent"));
        // A later exit does not hide the clean stop.
        s.exited();
        assert_eq!(s.state, State::Stopped);

        let mut f = Status {
            state: State::Connecting,
            ..Status::default()
        };
        f.apply(
            r#"{"status":"failed","error":"local Fabric daemon is not reachable"}"#,
            DEFAULT_MOVE_MS,
        );
        assert_eq!(f.state, State::Failed);
        assert_eq!(
            f.summary(1),
            "Map: Failed · local Fabric daemon is not reachable"
        );
        let mut g = Status {
            state: State::Sharing,
            ..Status::default()
        };
        g.exited();
        assert_eq!(g.state, State::Failed);
    }

    #[test]
    fn arguments_carry_scope_and_fresh_paths_but_no_secrets() {
        let dir = scratch("rch-args");
        let identity = dir.join("secret.identity");
        fs::write(&identity, b"PRIVATE-KEY-BYTES").unwrap();
        let m = profile(identity.clone());
        let p = m.profile(true).unwrap();
        let (a, b) = (new_scope(), new_scope());
        assert_ne!(a, b);
        assert!(
            a.len() <= 100
                && a.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        );
        let run_a = private_dir(&dir.join("base"), &a).unwrap();
        let run_b = private_dir(&dir.join("base"), &b).unwrap();
        assert_ne!(run_a, run_b);
        assert!(
            private_dir(&dir.join("base"), &a).is_err(),
            "a run folder is never reused"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&run_a).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        let journal = run_a.join("journal.sqlite");
        let args = sender_args(&p, (60, 43), &a, &journal, &run_a.join("mapping.json"));
        let joined: Vec<String> = args
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let pos = joined.iter().position(|s| s == "--broker-scope").unwrap();
        assert_eq!(joined[pos + 1], a);
        assert!(joined.contains(&"odd-r:60x43".to_owned()));
        assert!(
            joined.contains(&"b".repeat(32)),
            "hashes are normalised to lowercase"
        );
        assert!(
            joined
                .iter()
                .all(|s| !s.contains("secret") && !s.contains("PRIVATE"))
        );
        let director: Vec<String> = director_args(&journal, &a, p.timing)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(director[0], "--broker");
        assert_eq!(director[1], journal.to_string_lossy());
        assert_eq!(
            director[2..],
            [
                "--broker-scope".to_owned(),
                a,
                "--tick-ms".to_owned(),
                "60000".to_owned()
            ]
        );
        // An armed run paces the sender and bounds its drain to one 60 s tick.
        let flags: Vec<String> = run_flags(p.timing)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            flags,
            [
                "--stdin-control",
                "--pace-ms",
                "1500",
                "--drain-timeout-ms",
                "60000"
            ]
        );
        // The identity reaches the child only through its environment.
        let cmd = m.command(Path::new("/bin/true"), &p, args);
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "GROUNDSIM_IDENTITY_FILE" && v == Some(identity.as_os_str()))
        );
        assert!(m.profile(true).is_ok());
        let mut bad = profile(dir.join("missing"));
        assert!(bad.profile(true).is_err() && bad.profile(false).is_ok());
        bad.source = TextEdit::new("not-hex");
        assert!(bad.profile(false).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pace_is_validated_and_reaches_the_flags() {
        let mut m = profile(PathBuf::new());
        let defaults = m.timing_input().unwrap();
        assert_eq!((defaults.move_ms, defaults.gap_ms), (60_000, 1_500));
        assert_eq!(defaults.note(), "Map sharing: 1 move per 60 s");
        assert!(!defaults.lags());
        for (mv, gap) in [
            ("9", "1.5"),
            ("601", "1.5"),
            ("abc", "1.5"),
            ("60", "0.4"),
            ("60", "31"),
            ("60", "NaN"),
            ("60", ""),
        ] {
            m.move_secs = TextEdit::new(mv);
            m.gap_secs = TextEdit::new(gap);
            assert!(m.profile(false).is_err(), "{mv} / {gap} must be rejected");
            m.arm();
            assert!(!m.armed, "{mv} / {gap} must not arm");
        }
        m.move_secs = TextEdit::new("30");
        m.gap_secs = TextEdit::new("2");
        let t = m.profile(false).unwrap().timing;
        assert!(t.lags(), "34 × 2 s does not fit in a 30 s move");
        let flags: Vec<String> = run_flags(t)
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            flags,
            [
                "--stdin-control",
                "--pace-ms",
                "2000",
                "--drain-timeout-ms",
                "30000"
            ]
        );
        let director = director_args(Path::new("j"), "s", t);
        assert_eq!(director[4..], ["--tick-ms", "30000"]);
        // A 45 s backlog is Behind at a 30 s move but not at the default.
        let line = r#"{"status":"progress","pending":1,"transport_delivered":1,"oldest_pending_ms":45000}"#;
        let mut s = Status {
            state: State::Sharing,
            ..Status::default()
        };
        s.apply(line, DEFAULT_MOVE_MS);
        assert_eq!(s.state, State::Sharing);
        s.apply(line, t.move_ms);
        assert_eq!(s.state, State::Behind);
    }

    #[cfg(target_os = "linux")]
    fn fake_sender(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake_sender.sh");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(target_os = "linux")]
    fn poll_until(m: &mut RchMap, done: impl Fn(&RchMap, &Event) -> bool) -> Event {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let (_, event) = m.poll();
            if done(m, &event) {
                return event;
            }
            assert!(Instant::now() < end, "timed out: {:?}", m.status);
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn supervises_a_fake_sender_through_ready_drain_and_unsent() {
        let dir = scratch("rch-fake");
        let identity = dir.join("id");
        fs::write(&identity, b"x").unwrap();
        let mut m = profile(identity);
        m.binary = Some(fake_sender(
            &dir,
            r#"echo 'diagnostic prose on stdout'
echo '{"status":"ready","scope":"s","grid":"hex-odd-r","markers_only":true}'
echo '{"status":"progress","pending":2,"transport_delivered":5,"last_delivered_sim_time_ms":900,"oldest_pending_ms":100,"stale":0}'
read line
echo '{"status":"stopped","reason":"drained","unsent":2,"last_sequence":9,"transport_delivered":5,"last_delivered_sim_time_ms":900}'
exit 3"#,
        ));
        let args = m.launch((60, 43), 450).unwrap();
        assert_eq!(args[0], "--broker");
        assert!(matches!(
            poll_until(&mut m, |_, e| matches!(e, Event::Ready)),
            Event::Ready
        ));
        poll_until(&mut m, |m, _| m.status.state == State::Sharing);
        m.stop();
        assert!(m.status.draining);
        poll_until(&mut m, |m, _| !m.active());
        assert_eq!((m.status.state, m.status.unsent), (State::Stopped, Some(2)));
        assert_eq!(
            m.summary(),
            "Map: Stopped · 0 pending · tick 2 transport-delivered · 2 unsent"
        );
        fs::remove_dir_all(m.dir.take().unwrap()).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn arm_failure_is_reported_and_a_stuck_child_is_reaped_on_drop() {
        let dir = scratch("rch-stuck");
        let identity = dir.join("id");
        fs::write(&identity, b"x").unwrap();
        let mut m = profile(identity.clone());
        m.binary = Some(fake_sender(
            &dir,
            r#"echo '{"status":"failed","error":"local Fabric daemon is not reachable"}'
exit 1"#,
        ));
        m.launch((60, 43), 450).unwrap();
        let event = poll_until(&mut m, |_, e| matches!(e, Event::ArmFailed(_)));
        assert!(matches!(event, Event::ArmFailed(e) if e.contains("not reachable")));
        assert!(!m.active());
        fs::remove_dir_all(m.dir.take().unwrap()).unwrap();

        // Ignores SIGTERM and stdin EOF: dropping the session must still kill and reap it.
        let mut m = profile(identity);
        m.binary = Some(fake_sender(
            &dir,
            r#"trap '' TERM
echo '{"status":"ready","scope":"s","grid":"hex-odd-r","markers_only":true}'
while :; do sleep 0.05; done"#,
        ));
        m.launch((60, 43), 450).unwrap();
        poll_until(&mut m, |_, e| matches!(e, Event::Ready));
        let pid = m.session.as_ref().unwrap().child.id();
        assert!(Path::new(&format!("/proc/{pid}")).exists());
        let run_dir = m.dir.take().unwrap();
        drop(m);
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "the sender was killed and reaped"
        );
        fs::remove_dir_all(run_dir).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
