//! HTTP mode (`--http`): this app serves the Filmology component over HTTP on a local port, with
//! `digitalrust-axum`, and calls it through `digitalrust-client-http` on a worker thread. The UI
//! thread only queues calls and takes answers; the worker wakes the window when one arrives.

use crate::transport::{COMPONENT, InProcess, without_entity_if_list};
use digitalrust_client_core::transport::{Answer, Call, Outcome, Transport, Unreachable};
use digitalrust_client_http::Http;
use digitalrust_client_runtime::RequestId;
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use std::sync::{Arc, Mutex, mpsc};
use tokio::sync::mpsc as queue;

/// Called from the worker thread when an answer is ready (the renderer's waker).
pub type Wake = Arc<dyn Fn() + Send + Sync>;
type Answered = (RequestId, Result<Outcome, Unreachable>);

pub struct Remote {
    calls: queue::UnboundedSender<(RequestId, Call)>,
    answers: mpsc::Receiver<Answered>,
    wake: Arc<Mutex<Option<Wake>>>,
    pub address: String,
    /// The server's listing of the component: no permission configured (Aphrodites 2.13).
    pub unrestricted: Result<bool, Unreachable>,
}

/// The HTTP transport, with what the server cannot answer yet taken from the local store.
struct Over {
    http: Http,
    local: Arc<InProcess>,
}

impl Transport for Over {
    async fn call(&self, call: Call) -> Result<Outcome, Unreachable> {
        match self.http.call(without_entity_if_list(call)).await? {
            Outcome::Found(Answer::One(r)) => Ok(Outcome::Found(Answer::One(self.local.labelled(r)))),
            Outcome::Found(Answer::Many(rs)) => {
                Ok(Outcome::Found(Answer::Many(rs.into_iter().map(|r| self.local.labelled(r)).collect())))
            }
            other => Ok(other),
        }
    }
}

impl Remote {
    /// Serves `server` on 127.0.0.1 and starts the worker calling it as `caller`.
    pub fn start(server: Arc<InProcess>, caller: &str) -> Self {
        let (calls, mut inbox) = queue::unbounded_channel::<(RequestId, Call)>();
        let (answered, answers) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let wake: Arc<Mutex<Option<Wake>>> = Arc::default();
        let waker = wake.clone();
        let caller = caller.to_owned();
        std::thread::Builder::new()
            .name("filmology-http".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a Tokio runtime");
                rt.block_on(async move {
                    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
                    // A fresh token per run proves the caller to the server (Aphrodites 3.5).
                    let token = {
                        use std::hash::{BuildHasher, RandomState};
                        format!("{:016x}{:016x}", RandomState::new().hash_one(0), RandomState::new().hash_one(1))
                    };
                    let callers = digitalrust_axum::Callers::default().with(&token, &caller);
                    let router: axum::Router =
                        digitalrust_axum::components(server.manager.clone(), codecs, 64).layer(axum::Extension(callers));
                    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a local port");
                    let address = listener.local_addr().expect("a bound port").to_string();
                    tokio::spawn(async move { axum::serve(listener, router).await });
                    let mut http = Http::new(address.clone()).component(COMPONENT).token(token);
                    for method in ["read_movie_director", "add_cast", "remove_cast", "set_premiere_date", "clear_premiere_date"] {
                        http = http.entity_field(method, "movie");
                    }
                    let unrestricted = http.unrestricted(COMPONENT).await;
                    ready.send((address, unrestricted)).ok();
                    let over = Arc::new(Over { http, local: server });
                    while let Some((id, call)) = inbox.recv().await {
                        let (over, answered, waker) = (over.clone(), answered.clone(), waker.clone());
                        tokio::spawn(async move {
                            let answer = over.call(call).await;
                            if answered.send((id, answer)).is_ok()
                                && let Some(wake) = waker.lock().unwrap_or_else(|e| e.into_inner()).clone()
                            {
                                wake();
                            }
                        });
                    }
                });
            })
            .expect("the HTTP worker thread starts");
        let (address, unrestricted) = started.recv().expect("the HTTP worker reports its port");
        Remote { calls, answers, wake, address, unrestricted }
    }

    /// Queues a call; nothing waits for its answer.
    pub fn send(&self, id: RequestId, call: Call) {
        // A stopped worker leaves the request pending, as a lost answer does.
        self.calls.send((id, call)).ok();
    }

    /// The answers that arrived since the last look.
    pub fn answers(&self) -> Vec<Answered> {
        self.answers.try_iter().collect()
    }

    pub fn set_wake(&self, wake: Wake) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake);
    }
}
