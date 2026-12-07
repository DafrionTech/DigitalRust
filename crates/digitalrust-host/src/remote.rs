//! Calls and events between machines over HTTP (Aphrodites 2.5, 2.9, 2.10). Needs a Tokio runtime.
//!
//! - [`HttpNetwork`] carries a decorated action key's call to another process's component routes
//!   (`POST /components/{component}/operations/{name}`, digitalrust-axum) and reads the answer back
//!   as its ending. Connect it with
//!   [`ComponentManager::connect`](digitalrust_runtime::components::ComponentManager::connect).
//! - [`CloudEventsHttp`] carries outbox events to another process's `POST /events`
//!   (`digitalrust_axum::events`) as structured CloudEvents JSON; a 2xx answer is the acknowledgement.
//!   A 4xx other than 401, 403, 408 and 429 is final: warned and acknowledged. Both take an
//!   optional bearer token (`with_token`) for a receiver behind `digitalrust_axum::Callers`.
//! - [`relay_every`] resends the outbox on a timer until each event is acknowledged: a host that
//!   sends events to other machines runs it beside its server, which makes delivery at least once.
//! - [`SeenFile`] is the receiver's record of events it applied, kept in a file so that a repeat
//!   after a restart is still recognised, within the newest [`SEEN_WINDOW`] events.

use crate::twin::exchange;
use digitalrust_codecs::events::{CLOUDEVENTS_MEDIA_TYPE, to_cloudevent};
use digitalrust_codecs::json::{decode_ending, encode_input};
use digitalrust_runtime::events::{self, Bus, Event, SEEN_WINDOW};
use digitalrust_runtime::network::{self, Answer, Call, Unreachable};
use digitalrust_runtime::persistence::Outbox;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Request, StatusCode, header};
use serde_json::json;
use std::collections::{HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);

// shortcut: plain HTTP, so the bearer token travels in clear; add rustls before calls or events leave a trusted network.
async fn post(
    authority: &str,
    token: Option<&str>,
    path: String,
    media_type: &str,
    body: Vec<u8>,
) -> Option<(StatusCode, Bytes)> {
    let mut request = Request::post(path)
        .header(header::HOST, authority)
        .header(header::CONTENT_TYPE, media_type);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = request.body(Full::new(Bytes::from(body))).ok()?;
    #[cfg(feature = "telemetry")]
    let request = {
        use opentelemetry::global;
        use opentelemetry_http::HeaderInjector;
        use tracing_opentelemetry::OpenTelemetrySpanExt;

        let mut request = request;
        let context = tracing::Span::current().context();
        global::get_text_map_propagator(|p| {
            p.inject_context(&context, &mut HeaderInjector(request.headers_mut()));
        });
        request
    };
    tokio::time::timeout(TIMEOUT, exchange(authority, request))
        .await
        .ok()
        .flatten()
}

/// The components served by another process at `authority` (`host:port`).
pub struct HttpNetwork {
    authority: String,
    token: Option<String>,
}

impl HttpNetwork {
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
            token: None,
        }
    }

    /// Sends `Authorization: Bearer <token>` with every call.
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }
}

impl network::Network for HttpNetwork {
    /// Unreachable when no answer came, when admission turned the call away (503 without a body),
    /// or when the far side has no such component (404 without a body), as an absent component is
    /// in process. A 404 with an ending, such as the refusal of an unknown operation, is that ending.
    fn call(&self, call: Call) -> Answer<'_> {
        Box::pin(async move {
            let path = format!(
                "/components/{}/operations/{}",
                call.component, call.operation
            );
            let body = encode_input(&call.input);
            let token = self.token.as_deref();
            let (_, body) = post(&self.authority, token, path, "application/json", body)
                .await
                .ok_or(Unreachable)?;
            decode_ending(&body).ok_or(Unreachable)
        })
    }
}

type Warn = Box<dyn Fn(&str) + Send + Sync>;

/// The event receiver of another process at `authority` (`host:port`).
pub struct CloudEventsHttp {
    authority: String,
    token: Option<String>,
    warn: Option<Warn>,
}

impl CloudEventsHttp {
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
            token: None,
            warn: None,
        }
    }

    /// Sends `Authorization: Bearer <token>` with every event.
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// Sends a line for every event the receiver refused for good, or refused for its token, to
    /// `sink` instead of standard error.
    pub fn on_warning(mut self, sink: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.warn = Some(Box::new(sink));
        self
    }
}

impl events::Network for CloudEventsHttp {
    /// True on a 2xx answer, which the receiver gives once it applied the event or knew it (2.10).
    /// Also true, with a warning, on a 4xx other than 401, 403, 408 and 429: a resend cannot
    /// change it, so the event leaves the outbox instead of being resent forever. A 401 or 403 is
    /// a missing or wrong token, which the host can fix, so it is warned and the event stays.
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send {
        let body = to_cloudevent(event).into_bytes();
        let (id, source) = (event.id.clone(), event.source.clone());
        async move {
            let path = "/events".to_owned();
            let token = self.token.as_deref();
            let answer = post(&self.authority, token, path, CLOUDEVENTS_MEDIA_TYPE, body).await;
            let Some((status, _)) = answer else {
                return false;
            };
            let warn = |message: String| match &self.warn {
                Some(warn) => warn(&message),
                None => eprintln!("warning: {message}"),
            };
            if [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&status) {
                warn(format!(
                    "event {id} from {source} waits: the receiver answered {status}"
                ));
                return false;
            }
            let retry = [StatusCode::REQUEST_TIMEOUT, StatusCode::TOO_MANY_REQUESTS];
            if status.is_client_error() && !retry.contains(&status) {
                warn(format!(
                    "event {id} from {source} refused for good with {status}"
                ));
                return true;
            }
            status.is_success()
        }
    }
}

/// Relays `store`'s outbox to `network` now and every `period` after, for as long as it is polled
/// (2.10): an event without acknowledgement is sent again at the next tick, so each arrives at
/// least once. A storage failure is passed to `warn` and tried again at the next tick.
pub async fn relay_every(
    store: &impl Outbox,
    network: &impl events::Network,
    period: Duration,
    warn: impl Fn(&str),
) {
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        if let Err(e) = events::relay(store, network).await {
            warn(&format!("the outbox could not be relayed: {e:?}"));
        }
    }
}

/// The (source, ID) of the newest [`SEEN_WINDOW`] events this receiver applied, one JSON line
/// each, appended and synced. A repeat older than that is applied again.
// shortcut: the file is compacted to the window only when opened, so it grows by a line per event between restarts; compact on a timer too if hosts run that long.
pub struct SeenFile {
    inner: Mutex<(File, HashSet<String>, VecDeque<String>)>,
}

impl SeenFile {
    /// Opens or creates the record at `path`, reading what an earlier run saw.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(path.as_ref())?;
        crate::files::sync_parent(path.as_ref())?;
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        // A crash in a write can leave a key without its newline: end it, so the next key is not
        // glued to it. That event is then applied again, which at least once allows.
        if !text.is_empty() && !text.ends_with('\n') {
            writeln!(file)?;
            file.sync_data()?;
        }
        let mut order: VecDeque<String> = text.lines().map(str::to_owned).collect();
        if order.len() > SEEN_WINDOW {
            order.drain(..order.len() - SEEN_WINDOW);
            let mut next = path.as_ref().to_owned().into_os_string();
            next.push(".next");
            let mut compacted = File::create(&next)?;
            for key in &order {
                writeln!(compacted, "{key}")?;
            }
            compacted.sync_all()?;
            std::fs::rename(&next, path.as_ref())?;
            crate::files::sync_parent(path.as_ref())?;
            file = OpenOptions::new().append(true).open(path.as_ref())?;
        }
        let seen = order.iter().cloned().collect();
        Ok(Self {
            inner: Mutex::new((file, seen, order)),
        })
    }

    /// Publishes an event from another machine on `bus` once per (source, ID): false for a repeat.
    /// The record is written after the subscribers ran, so a crash in between applies it again
    /// (at least once) rather than never. An error means not recorded; the sender should resend.
    pub fn receive(&self, bus: &Bus, event: &Event) -> io::Result<bool> {
        let key = json!([event.source, event.id.as_str()]).to_string();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (file, seen, order) = &mut *inner;
        if seen.contains(&key) {
            return Ok(false);
        }
        bus.publish(event);
        writeln!(file, "{key}")?;
        file.sync_data()?;
        seen.insert(key.clone());
        order.push_back(key);
        if order.len() > SEEN_WINDOW {
            if let Some(old) = order.pop_front() {
                seen.remove(&old);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_written_after_a_torn_line_is_still_recognised() {
        let path =
            std::env::temp_dir().join(format!("digitalrust-torn-{}.jsonl", std::process::id()));
        std::fs::write(&path, "[\"urn:a\",\"1\"]\n[\"urn:a\",\"2").unwrap();
        let bus = Bus::new(|_| {});
        let event = Event::new("urn:a", "date.created", Default::default());
        assert!(
            SeenFile::open(&path)
                .unwrap()
                .receive(&bus, &event)
                .unwrap()
        );
        let again = SeenFile::open(&path).unwrap();
        assert!(
            !again.receive(&bus, &event).unwrap(),
            "recognised after a restart"
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_record_is_compacted_to_the_window_when_opened() {
        let path =
            std::env::temp_dir().join(format!("digitalrust-window-{}.jsonl", std::process::id()));
        let keys: String = (0..=SEEN_WINDOW)
            .map(|n| format!("[\"urn:a\",\"{n}\"]\n"))
            .collect();
        std::fs::write(&path, keys).unwrap();
        let seen = SeenFile::open(&path).unwrap();
        let lines = std::fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(
            lines, SEEN_WINDOW,
            "the oldest key is dropped from the file"
        );
        assert_eq!(seen.inner.lock().unwrap().1.len(), SEEN_WINDOW);
        std::fs::remove_file(path).unwrap();
    }
}
