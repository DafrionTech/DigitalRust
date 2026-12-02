//! Calls and events between machines over HTTP (Aphrodites 2.5, 2.9, 2.10). Needs a Tokio runtime.
//!
//! - [`HttpNetwork`] carries a decorated action key's call to another process's component routes
//!   (`POST /components/{component}/operations/{name}`, digitalrust-axum) and reads the answer back
//!   as its ending. Connect it with
//!   [`ComponentManager::connect`](digitalrust_runtime::components::ComponentManager::connect).
//! - [`CloudEventsHttp`] carries outbox events to another process's `POST /events`
//!   (`digitalrust_axum::events`) as structured CloudEvents JSON; a 2xx answer is the acknowledgement.
//! - [`relay_every`] resends the outbox on a timer until each event is acknowledged: a host that
//!   sends events to other machines runs it beside its server, which makes delivery at least once.
//! - [`SeenFile`] is the receiver's record of events it applied, kept in a file so that a repeat
//!   after a restart is still recognised.

use crate::twin::exchange;
use digitalrust_codecs::events::{CLOUDEVENTS_MEDIA_TYPE, to_cloudevent};
use digitalrust_codecs::json::{decode_ending, encode_input};
use digitalrust_runtime::events::{self, Bus, Event};
use digitalrust_runtime::network::{self, Answer, Call, Unreachable};
use digitalrust_runtime::persistence::Outbox;
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Request, StatusCode, header};
use serde_json::json;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);

// shortcut: plain HTTP, no TLS and no caller credential; add rustls and a token before calls or events leave a trusted network.
async fn post(
    authority: &str,
    path: String,
    media_type: &str,
    body: Vec<u8>,
) -> Option<(StatusCode, Bytes)> {
    let request = Request::post(path)
        .header(header::HOST, authority)
        .header(header::CONTENT_TYPE, media_type)
        .body(Full::new(Bytes::from(body)))
        .ok()?;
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
}

impl HttpNetwork {
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
        }
    }
}

impl network::Network for HttpNetwork {
    /// Unreachable when no answer came, when admission turned the call away (503 without a body),
    /// or when the far side has no such component (404), as an absent component is in process.
    fn call(&self, call: Call) -> Answer<'_> {
        Box::pin(async move {
            let path = format!(
                "/components/{}/operations/{}",
                call.component, call.operation
            );
            let body = encode_input(&call.input);
            let (status, body) = post(&self.authority, path, "application/json", body)
                .await
                .ok_or(Unreachable)?;
            if status == StatusCode::NOT_FOUND {
                return Err(Unreachable);
            }
            decode_ending(&body).ok_or(Unreachable)
        })
    }
}

/// The event receiver of another process at `authority` (`host:port`).
pub struct CloudEventsHttp {
    authority: String,
}

impl CloudEventsHttp {
    pub fn new(authority: impl Into<String>) -> Self {
        Self {
            authority: authority.into(),
        }
    }
}

impl events::Network for CloudEventsHttp {
    /// True on a 2xx answer, which the receiver gives once it applied the event or knew it (2.10).
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send {
        let body = to_cloudevent(event).into_bytes();
        async move {
            let path = "/events".to_owned();
            let answer = post(&self.authority, path, CLOUDEVENTS_MEDIA_TYPE, body).await;
            answer.is_some_and(|(status, _)| status.is_success())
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

/// The (source, ID) of every event this receiver applied, one JSON line each, appended and synced.
pub struct SeenFile {
    inner: Mutex<(File, HashSet<String>)>,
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
        let seen = text.lines().map(str::to_owned).collect();
        Ok(Self {
            inner: Mutex::new((file, seen)),
        })
    }

    /// Publishes an event from another machine on `bus` once per (source, ID): false for a repeat.
    /// The record is written after the subscribers ran, so a crash in between applies it again
    /// (at least once) rather than never. An error means not recorded; the sender should resend.
    pub fn receive(&self, bus: &Bus, event: &Event) -> io::Result<bool> {
        let key = json!([event.source, event.id.as_str()]).to_string();
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (file, seen) = &mut *inner;
        if seen.contains(&key) {
            return Ok(false);
        }
        bus.publish(event);
        writeln!(file, "{key}")?;
        file.sync_data()?;
        seen.insert(key);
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
}
