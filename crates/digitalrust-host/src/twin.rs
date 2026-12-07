//! Delivery of reports to the twin host over HTTP (Aphrodites 4.1, 4.4, 4.5, 4.6). Needs a Tokio runtime.
//!
//! [`TwinHost`] is a [`Network`]: reports staged in the outbox reach the twin host through
//! [`relay`](digitalrust_runtime::events::relay), outside any business request (4.4). A report the
//! host does not answer, or answers with a 5xx, stays in the outbox and is sent again on the next
//! relay. A 4xx, or a 2xx without an admission identifier, is final: it is warned and leaves.
//!
//! Wire: `POST /events` with one structured CloudEvents JSON report; the host answers 2xx with
//! `{"admission_id": "..."}`. `GET /admissions/{admission_id}` answers
//! `{"status": "processed" | "rejected" | "failed" | "uncertain", "digest": "..."}`.

use digitalrust_core::id::Id;
use digitalrust_runtime::events::{Event, Network, SEEN_WINDOW};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper::{Request, StatusCode, header};
use hyper_util::rt::TokioIo;
use serde_json::Value as Json;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::net::TcpStream;

/// Turns a report into the CloudEvents JSON bytes of `evidence.schema.json`.
pub type Encoder = Arc<dyn Fn(&Event) -> Vec<u8> + Send + Sync>;

/// What the twin host says it did with an admitted report (4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Recorded.
    Processed,
    /// Not recorded.
    Rejected,
    /// Not recorded.
    Failed,
    /// Not known yet: the host cannot say, or could not be asked.
    Uncertain,
}

/// A report's receipt read back from the twin host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub status: Status,
    /// What the host's receipt gave for the report; a correction names it (4.6).
    pub digest: Option<String>,
}

impl Receipt {
    pub fn recorded(&self) -> bool {
        self.status == Status::Processed
    }
}

type Admissions = HashMap<Id, Option<String>>;

pub struct TwinHost {
    authority: String,
    encode: Encoder,
    warn: Box<dyn Fn(&str) + Send + Sync>,
    timeout: Duration,
    // Event ID to admission ID; `None` when the host refused the report at the door.
    // shortcut: in memory, so receipts of reports sent before a restart cannot be read; keep them in the store when 4.5 must survive one.
    // shortcut: only the newest `SEEN_WINDOW` reports, so an older receipt reads as never admitted; keep them in the store if receipts are read that late.
    admissions: Mutex<(Admissions, VecDeque<Id>)>,
}

impl TwinHost {
    /// A twin host at `authority` (`host:port`), over plain HTTP, waiting up to 10 seconds per request.
    /// `warn` receives a line for every report that has to wait (4.4).
    // shortcut: no TLS; add rustls (hyper-rustls) before reports leave a trusted network.
    // shortcut: no per-source credential, which the existing twin host requires; add its header when running against it.
    pub fn new(
        authority: impl Into<String>,
        encode: Encoder,
        warn: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        Self {
            authority: authority.into(),
            encode,
            warn: Box::new(warn),
            timeout: Duration::from_secs(10),
            admissions: Mutex::default(),
        }
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The admission identifier the host gave for report `id`, once admitted.
    pub fn admission(&self, id: &Id) -> Option<String> {
        lock(&self.admissions).0.get(id).cloned().flatten()
    }

    /// Reads back whether report `id` was recorded (4.5). `None` when it was never admitted.
    pub async fn receipt(&self, id: &Id) -> Option<Receipt> {
        let admission = lock(&self.admissions).0.get(id).cloned()?;
        let Some(admission) = admission else {
            return Some(Receipt {
                status: Status::Rejected,
                digest: None,
            });
        };
        let uncertain = Receipt {
            status: Status::Uncertain,
            digest: None,
        };
        let Ok(request) = Request::get(format!("/admissions/{admission}"))
            .header(header::HOST, &self.authority)
            .body(Full::new(Bytes::new()))
        else {
            return Some(uncertain);
        };
        let Some((StatusCode::OK, body)) = self.exchange(request).await else {
            return Some(uncertain);
        };
        let answer: Json = serde_json::from_slice(&body).unwrap_or_default();
        let status = match answer["status"].as_str() {
            Some("processed") => Status::Processed,
            Some("rejected") => Status::Rejected,
            Some("failed") => Status::Failed,
            _ => Status::Uncertain,
        };
        let digest = answer["digest"].as_str().map(str::to_owned);
        Some(Receipt { status, digest })
    }

    fn wait(&self, id: &Id, source: &str, why: &str) {
        (self.warn)(&format!(
            "report {id} from {source} waits in the outbox: twin host {why}"
        ));
    }

    async fn exchange(&self, request: Request<Full<Bytes>>) -> Option<(StatusCode, Bytes)> {
        tokio::time::timeout(self.timeout, exchange(&self.authority, request))
            .await
            .ok()
            .flatten()
    }
}

impl Network for TwinHost {
    /// True once the host admitted the report, or refused it in a way a resend cannot change.
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send {
        let request = Request::post("/events")
            .header(header::HOST, &self.authority)
            .header(header::CONTENT_TYPE, "application/cloudevents+json")
            .body(Full::new(Bytes::from((self.encode)(event))));
        let id = event.id.clone();
        let source = event.source.clone();
        async move {
            let answer = match request {
                Ok(request) => self.exchange(request).await,
                Err(_) => None,
            };
            let admission = match answer {
                Some((status, body)) if status.is_success() => {
                    let answer: Json = serde_json::from_slice(&body).unwrap_or_default();
                    let admission = answer["admission_id"].as_str().map(str::to_owned);
                    // Final, like a 4xx: the relay stops at the first unacknowledged report, so waiting would block every later one.
                    if admission.is_none() {
                        (self.warn)(&format!(
                            "twin host took report {id} from {source} with {status} but gave no admission identifier"
                        ));
                    }
                    admission
                }
                Some((status, _)) if status.is_client_error() => {
                    (self.warn)(&format!(
                        "twin host refused report {id} from {source} with {status}"
                    ));
                    None
                }
                Some((status, _)) => {
                    self.wait(&id, &source, &format!("answered {status}"));
                    return false;
                }
                None => {
                    self.wait(&id, &source, "unreachable");
                    return false;
                }
            };
            let mut admissions = lock(&self.admissions);
            let (by_id, order) = &mut *admissions;
            if by_id.insert(id.clone(), admission).is_none() {
                order.push_back(id);
                if order.len() > SEEN_WINDOW {
                    if let Some(old) = order.pop_front() {
                        by_id.remove(&old);
                    }
                }
            }
            true
        }
    }
}

// shortcut: one connection per request; pool them (hyper-util's client, retries off) when report rates matter.
pub(crate) async fn exchange(
    authority: &str,
    request: Request<Full<Bytes>>,
) -> Option<(StatusCode, Bytes)> {
    let stream = TcpStream::connect(authority).await.ok()?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.ok()?;
    tokio::spawn(connection);
    let response = sender.send_request(request).await.ok()?;
    let status = response.status();
    Some((
        status,
        response.into_body().collect().await.ok()?.to_bytes(),
    ))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
