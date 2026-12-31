//! HTTP mode: with `--http` this app serves the Filmology component over HTTP on a local port,
//! with `digitalrust-axum`; with `--server` it calls an already running server. Either way it
//! calls through `digitalrust-client-http` on a worker thread. The UI thread only queues calls
//! and takes answers; the worker wakes the window when one arrives. The worker also holds the
//! server's stream of changes (ADR-035) and hands over what it tells.

use crate::app::May;
use crate::description::AppDescription;
use crate::transport::{InProcess, pack, without_entity_if_list};
use digitalrust_client_core::transport::{Answer, Call, OperationRef, Outcome, Record, Transport, Unreachable};
use digitalrust_core::operation::FieldType;
use digitalrust_client_http::{DiagramCallError, Http, NotTold, Update};
use digitalrust_view::{DiagramStateRead, DiagramStateUpdateRequest, DiagramStateUpdateResult, DiagramStore};
use digitalrust_client_runtime::RequestId;
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::sync::mpsc as queue;

/// Called from the worker thread when an answer is ready (the renderer's waker).
pub type Wake = Arc<dyn Fn() + Send + Sync>;
type Answered = (RequestId, Result<Outcome, Unreachable>);

/// A saved diagram's view state to read, or to replace (ADR-023).
#[derive(Clone, Debug)]
pub enum DiagramJob {
    Read(String),
    Update(DiagramStateUpdateRequest),
}

/// The server's answer to a [`DiagramJob`].
#[derive(Clone, Debug, PartialEq)]
pub enum DiagramAnswer {
    Read(Result<DiagramStateRead, DiagramCallError>),
    Updated(Result<DiagramStateUpdateResult, DiagramCallError>),
}

/// What the server told of its own accord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// Its stream of changes is open.
    Live,
    /// The stream is broken; another is tried.
    Broken,
    May(May),
    Changed { source: String, event: String, id: String, entity_type: String },
}

/// The longest wait before another stream is tried.
const RETRY: Duration = Duration::from_secs(30);

/// How many clients the server this app starts tells of changes: this one, and a few more windows.
const STREAMS: usize = 8;

/// What the server says this caller may do.
async fn may(http: &Http, component: &str) -> May {
    match http.permissions().await {
        Ok(told) => May::Only(told.operations),
        Err(NotTold::NotAllowed) => May::Only(Default::default()),
        // Older than ADR-035: only whether any permission is configured (Aphrodites 2.13).
        Err(NotTold::Unsupported) if http.unrestricted(component).await == Ok(true) => May::Everything,
        Err(NotTold::Unsupported | NotTold::Unreachable) => May::Unknown,
    }
}

/// Holds the server's stream open and hands over what it says, until the window is gone.
async fn listen(http: Http, component: &'static str, tell: impl Fn(Told) -> bool) {
    let mut wait = Duration::from_secs(1);
    loop {
        if let Ok(mut stream) = http.updates().await {
            wait = Duration::from_secs(1);
            // The permissions may have changed before it was open.
            if !tell(Told::May(may(&http, component).await)) || !tell(Told::Live) {
                return;
            }
            while let Some(update) = stream.next().await {
                let told = match update {
                    Update::Changed { source, event, id, entity_type, .. } => Told::Changed { source, event, id, entity_type },
                    Update::Permissions => Told::May(may(&http, component).await),
                };
                if !tell(told) {
                    return;
                }
            }
            if !tell(Told::Broken) {
                return;
            }
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(RETRY);
    }
}

pub struct Remote {
    calls: queue::UnboundedSender<(RequestId, Call)>,
    answers: mpsc::Receiver<Answered>,
    diagram_jobs: queue::UnboundedSender<DiagramJob>,
    diagram_answers: mpsc::Receiver<DiagramAnswer>,
    wake: Arc<Mutex<Option<Wake>>>,
    pub address: String,
    /// What the server said at the start that this caller may do.
    pub may: May,
    told: mpsc::Receiver<Told>,
}

/// The HTTP transport, with what the server cannot answer yet: related entities' labels, from
/// the local store when this app serves it, else read from the server.
struct Over {
    http: Http,
    local: Option<Arc<InProcess>>,
    desc: &'static AppDescription,
}

impl Over {
    async fn labelled(&self, record: Record) -> Record {
        if let Some(local) = &self.local {
            return local.labelled(record);
        }
        // shortcut: one read per related entity, sequentially; drop once Record carries labels.
        // A label that cannot be read shows as "unnamed"; the relationship itself still shows.
        let mut values = record.values.clone();
        for (role, ids) in &record.related {
            let far = self.desc.model.side(&record.entity_type, role).ok().and_then(|s| self.desc.kind_of_type(s.far.entity_type));
            let mut labelled = Vec::new();
            for id in ids {
                let label = match far {
                    Some(k) => {
                        let read = Call { operation: OperationRef { controller: k.server, method: k.read }, entity: Some(id.clone()), input: Default::default() };
                        match self.http.call(read).await {
                            Ok(Outcome::Found(Answer::One(r))) => self.desc.label(&r),
                            _ => None,
                        }
                    }
                    None => None,
                };
                labelled.push((id.clone(), label.unwrap_or_default()));
            }
            pack(&mut values, role, &labelled);
        }
        Record { values, ..record }
    }
}

impl Transport for Over {
    async fn call(&self, call: Call) -> Result<Outcome, Unreachable> {
        match self.http.call(without_entity_if_list(call)).await? {
            Outcome::Found(Answer::One(r)) => Ok(Outcome::Found(Answer::One(self.labelled(r).await))),
            Outcome::Found(Answer::Many(rs)) => {
                let mut labelled = Vec::with_capacity(rs.len());
                for r in rs {
                    labelled.push(self.labelled(r).await);
                }
                Ok(Outcome::Found(Answer::Many(labelled)))
            }
            other => Ok(other),
        }
    }
}

/// Which server the worker calls.
enum Server {
    /// This app's own, served on 127.0.0.1 and called as the named caller, its diagrams saved in
    /// the store.
    Serve(Arc<InProcess>, String, Arc<dyn DiagramStore>),
    /// One already running at `host:port`, called anonymously.
    Connect(String),
}

impl Remote {
    /// Serves `server`, and diagrams saved in `diagrams`, on 127.0.0.1 and starts the worker
    /// calling it as `caller`.
    pub fn serve(desc: &'static AppDescription, server: Arc<InProcess>, caller: &str, diagrams: Arc<dyn DiagramStore>) -> Self {
        Self::start(desc, Server::Serve(server, caller.to_owned(), diagrams))
    }

    /// Starts the worker calling the server already running at `authority` (`host:port`).
    pub fn connect(desc: &'static AppDescription, authority: &str) -> Self {
        Self::start(desc, Server::Connect(authority.to_owned()))
    }

    fn start(desc: &'static AppDescription, server: Server) -> Self {
        let (calls, mut inbox) = queue::unbounded_channel::<(RequestId, Call)>();
        let (answered, answers) = mpsc::channel();
        let (diagram_jobs, mut diagram_inbox) = queue::unbounded_channel::<DiagramJob>();
        let (diagram_answered, diagram_answers) = mpsc::channel();
        let (tell, told) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let wake: Arc<Mutex<Option<Wake>>> = Arc::default();
        let waker = wake.clone();
        std::thread::Builder::new()
            .name("dionysus-http".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a Tokio runtime");
                rt.block_on(async move {
                    let (address, token, local) = match server {
                        Server::Serve(server, caller, diagrams) => {
                            let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
                            // A fresh token per run proves the caller to the server (Aphrodites 3.5).
                            let token = {
                                use std::hash::{BuildHasher, RandomState};
                                format!("{:016x}{:016x}", RandomState::new().hash_one(0), RandomState::new().hash_one(1))
                            };
                            let callers = digitalrust_axum::Callers::default().with(&token, &caller);
                            // The diagrams this app saves: every named caller may read and change them.
                            let router: axum::Router = digitalrust_axum::components(server.manager.clone(), codecs, 64)
                                .merge(digitalrust_axum::updates(server.manager.clone(), STREAMS))
                                .merge(digitalrust_axum::diagrams(diagrams, digitalrust_axum::named_callers()))
                                .layer(axum::Extension(callers));
                            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a local port");
                            let address = listener.local_addr().expect("a bound port").to_string();
                            tokio::spawn(async move { axum::serve(listener, router).await });
                            (address, Some(token), Some(server))
                        }
                        Server::Connect(address) => (address, None, None),
                    };
                    let mut http = Http::new(address.clone()).component(desc.component);
                    let mut diagram_http = Http::new(address.clone());
                    if let Some(token) = token {
                        http = http.token(token.clone());
                        diagram_http = diagram_http.token(token);
                    }
                    // Diagram jobs run one after another, in order, beside the component calls.
                    let diagram_waker = waker.clone();
                    tokio::spawn(async move {
                        while let Some(job) = diagram_inbox.recv().await {
                            let answer = match job {
                                DiagramJob::Read(iri) => DiagramAnswer::Read(diagram_http.read_diagram_state(&iri).await),
                                DiagramJob::Update(request) => DiagramAnswer::Updated(diagram_http.update_diagram_state(&request).await),
                            };
                            if diagram_answered.send(answer).is_ok()
                                && let Some(wake) = diagram_waker.lock().unwrap_or_else(|e| e.into_inner()).clone()
                            {
                                wake();
                            }
                        }
                    });
                    for (method, field) in entity_fields(desc) {
                        http = http.entity_field(method, field);
                    }
                    ready.send((address, may(&http, desc.component).await)).ok();
                    let told_waker = waker.clone();
                    tokio::spawn(listen(http.clone(), desc.component, move |told| {
                        let taken = tell.send(told).is_ok();
                        if let Some(wake) = told_waker.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                            wake();
                        }
                        taken
                    }));
                    let over = Arc::new(Over { http, local, desc });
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
        let (address, may) = started.recv().expect("the HTTP worker reports its port");
        Remote { calls, answers, diagram_jobs, diagram_answers, wake, address, may, told }
    }

    /// Queues a call; nothing waits for its answer.
    pub fn send(&self, id: RequestId, call: Call) {
        // A stopped worker leaves the request pending, as a lost answer does.
        self.calls.send((id, call)).ok();
    }

    /// Queues a diagram job; its answer comes from [`Remote::diagram_answers`].
    pub fn send_diagram(&self, job: DiagramJob) {
        self.diagram_jobs.send(job).ok();
    }

    /// The diagram answers that arrived since the last look.
    pub fn diagram_answers(&self) -> Vec<DiagramAnswer> {
        self.diagram_answers.try_iter().collect()
    }

    /// What the server told since the last look.
    pub fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }

    /// The answers that arrived since the last look.
    pub fn answers(&self) -> Vec<Answered> {
        self.answers.try_iter().collect()
    }

    pub fn set_wake(&self, wake: Wake) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake);
    }
}

/// The input each operation takes the call's entity as, where it is not `id`: its first
/// identifier input, as the in-process transport does (`movie` for the movie's relationship
/// operations).
pub(crate) fn entity_fields(desc: &'static AppDescription) -> Vec<(&'static str, &'static str)> {
    desc.operations
        .iter()
        .filter_map(|op| op.input.iter().find(|f| f.ty == FieldType::Id).filter(|f| f.name != "id").map(|f| (op.name.as_str(), f.name.as_str())))
        .collect()
}
