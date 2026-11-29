//! Calls and events between machines over HTTP (Aphrodites 2.5, 2.9, 2.10). Needs a Tokio runtime.
//!
//! - [`HttpNetwork`] carries a decorated action key's call to another process's component routes
//!   (`POST /components/{component}/operations/{name}`, digitalrust-axum) and reads the answer back
//!   as its ending. Connect it with
//!   [`ComponentManager::connect`](digitalrust_runtime::components::ComponentManager::connect).
//! - [`CloudEventsHttp`] carries outbox events to another process's `POST /events`
//!   (`digitalrust_axum::events`) as structured CloudEvents JSON; a 2xx answer is the acknowledgement.
//! - [`SeenFile`] is the receiver's record of events it applied, kept in a file so that a repeat
//!   after a restart is still recognised.

use crate::twin::exchange;
use digitalrust_codecs::events::{CLOUDEVENTS_MEDIA_TYPE, to_cloudevent};
use digitalrust_codecs::json::{decode_ending, encode_input};
use digitalrust_runtime::events::{self, Bus, Event};
use digitalrust_runtime::network::{self, Answer, Call, Unreachable};
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::{Request, StatusCode, header};
use serde_json::json;
use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, BufRead, BufReader, Write};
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

/// The (source, ID) of every event this receiver applied, one JSON line each, appended and synced.
pub struct SeenFile {
    inner: Mutex<(File, HashSet<String>)>,
}

impl SeenFile {
    /// Opens or creates the record at `path`, reading what an earlier run saw.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(path)?;
        let seen = BufReader::new(&file).lines().collect::<io::Result<_>>()?;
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
