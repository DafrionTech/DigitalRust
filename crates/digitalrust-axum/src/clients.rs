//! What a server tells the clients of an installed component (ADR-035): what the caller may do,
//! and what changes while it is connected.

use crate::Callers;
use axum::Router;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event as Message, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use digitalrust_codecs::events::to_cloudevent;
use digitalrust_core::concept::Fields;
use digitalrust_core::event::Event;
use digitalrust_runtime::components::{ComponentManager, Permissions};
use digitalrust_runtime::iam::Caller;
use digitalrust_runtime::watch::{ENTITY_CHANGED, PERMISSIONS_CHANGED, Signal};
use futures_core::Stream;
use serde_json::json;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

/// How often a stream says that it is alive when nothing changes.
pub const HEARTBEAT: Duration = Duration::from_secs(15);

/// How many changes wait for one client. One that falls further behind is disconnected, and reads
/// its view again when it connects.
const BACKLOG: usize = 256;

/// `GET /components/{component}/permissions`: what the caller its credential proves may do now, by
/// the filter that decides each call: `{"component","unrestricted","operations":[names]}`. 403 with
/// no body for a credential that proves nobody, 404 with no body when it is not installed.
pub(crate) async fn permissions(
    State(manager): State<Arc<ComponentManager>>,
    Path(component): Path<String>,
    callers: Option<Extension<Callers>>,
    headers: HeaderMap,
) -> Response {
    let Some(caller) = callers.unwrap_or_default().caller(&headers) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let Some(p) = manager.permissions(&caller, &component) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = json!({
        "component": component,
        "unrestricted": p.unrestricted,
        "operations": p.operations,
    });
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

#[derive(Clone)]
struct Streams {
    manager: Arc<ComponentManager>,
    free: Arc<Semaphore>,
}

/// Live updates for the clients of every component `manager` has installed (ADR-035), held open
/// for at most `max_streams` clients at once:
///
/// - `GET /components/{component}/events`: a `text/event-stream`. Each message is one CloudEvent as
///   JSON, with its type as `event` and its identifier as `id`: `entity_changed` with the `id`,
///   `type` and `change` of an entity the caller may read, or `permissions_changed`. Nothing is
///   replayed: a client reads its view again each time it connects. 403 when the caller may
///   perform no operation, 404 when the component is not installed, 503 when all streams are taken
///   or the server is shutting down, each with no body.
/// - `GET /components/{component}/asyncapi.json`: its AsyncAPI description.
///
/// A stream ends when the component is removed or replaced. At shutdown the host calls
/// [`ComponentManager::end_watches`], or the open streams hold the shutdown up:
///
/// ```text
/// axum::serve(listener, app).with_graceful_shutdown(async move {
///     signal.await;
///     manager.end_watches();
/// })
/// ```
pub fn updates<H>(manager: Arc<ComponentManager>, max_streams: usize) -> Router<H>
where
    H: Clone + Send + Sync + 'static,
{
    let router = Router::new()
        .route("/components/{component}/events", get(events))
        .route("/components/{component}/asyncapi.json", get(described))
        .with_state(Streams {
            manager,
            free: Arc::new(Semaphore::new(max_streams)),
        });
    #[cfg(feature = "telemetry")]
    let router = router.layer(axum::middleware::from_fn(crate::telemetry::trace_request));
    router
}

async fn described(State(s): State<Streams>, Path(component): Path<String>) -> Response {
    if s.manager.identity(&component).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let document = digitalrust_codecs::events::asyncapi_stream(
        &component,
        env!("CARGO_PKG_VERSION"),
        &format!("/components/{component}/events"),
        &[ENTITY_CHANGED, PERMISSIONS_CHANGED],
    );
    ([(header::CONTENT_TYPE, "application/json")], document).into_response()
}

async fn events(
    State(s): State<Streams>,
    Path(component): Path<String>,
    callers: Option<Extension<Callers>>,
    headers: HeaderMap,
) -> Response {
    let Some(caller) = callers.unwrap_or_default().caller(&headers) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let Ok(permit) = s.free.try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    // Watching starts before the permissions are read, so that no change of them is missed.
    let (tell, told) = mpsc::channel(BACKLOG);
    let watching = s.manager.watch(
        &component,
        Box::new(move |signal: &Signal| tell.try_send(signal.clone()).is_ok()),
    );
    let Some(permissions) = s.manager.permissions(&caller, &component) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if permissions.operations.is_empty() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !watching {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let updates = Updates {
        told,
        manager: s.manager,
        component,
        caller,
        permissions,
        _permit: permit,
    };
    Sse::new(updates)
        .keep_alive(KeepAlive::new().interval(HEARTBEAT))
        .into_response()
}

/// One client's stream: the signals of its component that its caller may learn.
struct Updates {
    told: mpsc::Receiver<Signal>,
    manager: Arc<ComponentManager>,
    component: String,
    caller: Caller,
    permissions: Permissions,
    /// Its place among the streams, given back when the connection ends.
    _permit: OwnedSemaphorePermit,
}

impl Stream for Updates {
    type Item = Result<Message, Infallible>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            let event = match ready!(this.told.poll_recv(cx)) {
                None => return Poll::Ready(None),
                Some(Signal::Changed(change)) if this.permissions.sees(&change) => {
                    change.event(&this.component)
                }
                Some(Signal::Changed(_)) => continue,
                Some(Signal::Permissions) => {
                    match this.manager.permissions(&this.caller, &this.component) {
                        Some(now) => this.permissions = now,
                        None => return Poll::Ready(None),
                    }
                    let source = this.component.as_str();
                    Event::new(source, PERMISSIONS_CHANGED.name, Fields::new())
                }
            };
            let message = Message::default()
                .id(event.id.as_str())
                .event(&event.ty)
                .data(to_cloudevent(&event));
            return Poll::Ready(Some(Ok(message)));
        }
    }
}
