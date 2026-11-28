//! An in-process [`Transport`]: the Filmology dispatcher on a [`MemoryStore`], installed as the
//! component `filmology` of a [`ComponentManager`] in this process, so every call passes the
//! server's access filter as the caller it names. The default for evidence runs; it maps the
//! server's endings onto the client's outcomes the way a wire adapter would. `crate::http` serves
//! the same component over HTTP.

use digitalrust_client_core::transport::{Answer, Call, Invalid, Outcome, Record, Refused, Transport, Unreachable};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app::dispatcher;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Level, Manifest, Needs};
use digitalrust_core::operation::{Ending, FieldType, Input, Output, View};
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::iam::{AccessFilter, Caller};
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// The component Filmology is installed as.
pub const COMPONENT: &str = "filmology";

/// `list_<type>` operations and the type each lists.
// shortcut: the server has no public list yet; the transport lists the store itself, past the access
// filter. Once the generated `list_<snake type>` operations land, drop the `LISTS` branch of `answer`.
pub const LISTS: [(&str, &str); 4] = [
    ("list_movie", "Movie"),
    ("list_date", "Date"),
    ("list_director", "Director"),
    ("list_actor", "Actor"),
];

/// The two people of reference section 6.
pub const EDITOR: &str = "Editor";
pub const READER: &str = "Reader";

pub struct InProcess {
    server: Arc<Dispatcher<MemoryStore>>,
    pub manager: Arc<ComponentManager>,
    /// Who the in-process calls come from.
    caller: Mutex<Caller>,
    /// Answers the next call with this instead of asking the server (reference check 1.e).
    prepared: Mutex<Option<Outcome>>,
}

impl InProcess {
    pub fn empty() -> Self {
        let server = Arc::new(dispatcher(MemoryStore::new(&MODEL)));
        let manifest = Manifest {
            id: COMPONENT.into(),
            name: "Filmology".into(),
            version: "1".into(),
            needs: Needs { specification: "3.0".into(), level: Level::C },
            operations: server.operations().map(|o| o.name.clone()).collect(),
        };
        let manager = Arc::new(ComponentManager::default());
        manager.install(manifest, server.clone()).expect("Filmology installs");
        Self { server, manager, caller: Mutex::new(Caller::Anonymous), prepared: Mutex::new(None) }
    }

    /// Reference section 6: Editor may perform every public operation, Reader only the reads.
    /// From then on the component is restricted, and the client is told nothing more (see `App`).
    pub fn restrict(&self) {
        let mut access = AccessFilter::new();
        for op in self.server.operations() {
            access = access.grant(Caller::named(EDITOR), COMPONENT, op.name.clone());
            if op.name.starts_with("read_") {
                access = access.grant(Caller::named(READER), COMPONENT, op.name.clone());
            }
        }
        self.manager.set_access(access);
    }

    pub fn call_as(&self, caller: &str) {
        *self.caller.lock().unwrap_or_else(|e| e.into_inner()) = Caller::named(caller);
    }

    /// The server's own word that no permission is configured, so every operation is allowed.
    pub fn unrestricted(&self) -> bool {
        self.manager.list().iter().any(|l| l.manifest.id == COMPONENT && l.unrestricted)
    }

    /// The server's public operations, as their descriptors give them.
    pub fn operations(&self) -> Vec<digitalrust_core::operation::Operation> {
        self.server.operations().cloned().collect()
    }

    /// `record` with each related entity's label packed in, read from this server's store.
    // shortcut: the HTTP answer carries no labels; they come from the store of the server this app
    // started. Against another server they would be missing; drop once `Record` carries labels.
    pub fn labelled(&self, record: Record) -> Record {
        let view = View { id: record.id.clone(), entity_type: "", values: record.values.clone(), related: record.related.clone() };
        let packed = block_on(self.server.store().transaction(|g| Ok(self::record(g, view))));
        packed.map(|r| Record { entity_type: record.entity_type.clone(), ..r }).unwrap_or(record)
    }

    /// The step 1 data of the Filmology client reference (section 6), loaded through the server's
    /// own operations so its rules run (M1's colour comes from a rule).
    pub fn seeded() -> Self {
        let t = Self::empty();
        let d1 = t.create("create_date", &[("year", Value::Int(1927))]);
        let d2 = t.create("create_date", &[("year", Value::Int(1984))]);
        let p1 = t.create("create_director", &[("name", Value::text("Director One"))]);
        let a1 = t.create("create_actor", &[("name", Value::text("Actor One"))]);
        let m1 = t.create(
            "create_movie",
            &[
                ("name", Value::text("Film One")),
                ("primaryPoster.fileName", Value::text("film-one.png")),
                ("releaseDate", id(&d1)),
                ("director", id(&p1)),
            ],
        );
        t.create(
            "create_movie",
            &[
                ("name", Value::text("Film Two")),
                ("color", Value::text("color")),
                ("releaseDate", id(&d2)),
                ("premiereDate", id(&d1)),
                ("director", id(&p1)),
            ],
        );
        let cast = Input::from([("movie".into(), id(&m1)), ("actor".into(), id(&a1))]);
        assert!(matches!(block_on(t.server.dispatch("add_cast", cast)), Ending::Result(_)));
        t
    }

    pub fn create(&self, operation: &str, input: &[(&str, Value)]) -> Id {
        let input: BTreeMap<_, _> = input.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect();
        match block_on(self.server.dispatch(operation, input)) {
            Ending::Result(Output::Id(id)) => id,
            other => panic!("seeding {operation}: {other:?}"),
        }
    }

    /// Every following request fails in the store, until `None` (reference check 1.c).
    pub fn fail_with(&self, failure: Option<StorageFailure>) {
        self.server.store().fail_with(failure);
    }

    pub fn prepare(&self, outcome: Outcome) {
        *self.prepared.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
    }

    async fn answer(&self, call: Call) -> Outcome {
        let method = call.operation.method;
        if let Some((_, ty)) = LISTS.iter().find(|(f, _)| *f == method) {
            let listed = self
                .server
                .store()
                .transaction(|g| {
                    let ids: Vec<Id> = g.entities().filter(|e| g.model().is_a(e.entity_type(), ty)).map(|e| e.id().clone()).collect();
                    Ok(ids.iter().filter_map(|id| View::of(g, id)).map(|v| record(g, v)).collect::<Vec<_>>())
                })
                .await;
            return listed.map_or(Outcome::Failed, |records| Outcome::Found(Answer::Many(records)));
        }
        let Some(op) = self.server.operations().find(|o| o.name == method) else {
            return Outcome::Refused(Refused::UnknownOperation);
        };
        // shortcut: Call carries one entity and no input name for it; it goes to the operation's
        // first identifier input (`id`, or `movie` for the movie's relationship operations).
        let mut input = call.input;
        if let (Some(entity), Some(field)) = (call.entity, op.input.iter().find(|f| f.ty == FieldType::Id)) {
            input.insert(field.name.clone(), Value::text(entity.as_str()));
        }
        let caller = self.caller.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match self.manager.call_as(&caller, COMPONENT, method, input).await {
            Ending::Result(Output::Entity(Some(view))) => {
                // shortcut: labels of related entities are read in a second unit of work, not atomically.
                let labelled = self.server.store().transaction(|g| Ok(record(g, view))).await;
                labelled.map_or(Outcome::Failed, |r| Outcome::Found(Answer::One(r)))
            }
            Ending::Result(Output::Entity(None)) => Outcome::NotFound,
            Ending::Result(Output::Nothing) => Outcome::Found(Answer::Done),
            Ending::Result(Output::Id(id)) => Outcome::Found(Answer::Id(id)),
            Ending::Refused(digitalrust_core::operation::Refused::InvalidInput(invalid)) => {
                Outcome::Refused(Refused::InvalidInput(Invalid { check: invalid.check.to_owned(), field: invalid.field, message: invalid.message }))
            }
            Ending::Refused(digitalrust_core::operation::Refused::NotAllowed) => Outcome::Refused(Refused::NotAllowed),
            Ending::Refused(digitalrust_core::operation::Refused::UnknownOperation(_)) => Outcome::Refused(Refused::UnknownOperation),
            Ending::Failure | Ending::Unavailable(_) => Outcome::Failed,
        }
    }
}

impl Transport for InProcess {
    async fn call(&self, call: Call) -> Result<Outcome, Unreachable> {
        let prepared = self.prepared.lock().unwrap_or_else(|e| e.into_inner()).take();
        Ok(match prepared {
            Some(outcome) => outcome,
            None => self.answer(call).await,
        })
    }
}

fn id(id: &Id) -> Value {
    Value::text(id.as_str())
}

/// Key prefix of a packed relationship role in [`Record::values`].
const ROLE: &str = "@";

/// The server's view as a client record, each readable role packed with its related labels.
// shortcut: Record carries related identifiers but no labels; the labels ride in `@role` values.
// Drop this once Record carries labels.
fn record(g: &Graph, view: View) -> Record {
    let mut values = view.values;
    for (role, ids) in &view.related {
        let packed: Vec<String> = ids
            .iter()
            .map(|id| {
                let fields: Fields = g.read(id).map(|e| g.model().values(e.entity_type()).filter_map(|d| Some((d.name.to_owned(), e.get(d.name)?.clone()))).collect()).unwrap_or_default();
                format!("{}\t{}", id.as_str(), label(&fields).unwrap_or_default())
            })
            .collect();
        values.insert(format!("{ROLE}{role}"), Value::Text(packed.join("\n")));
    }
    Record { id: view.id, entity_type: view.entity_type.to_owned(), values, related: view.related }
}

/// The entities related to `record` under `role`, with their labels. None: the answer had no such role.
pub fn related(record: &Record, role: &str) -> Option<Vec<(Id, String)>> {
    let Some(Value::Text(packed)) = record.values.get(&format!("{ROLE}{role}")) else {
        return None;
    };
    Some(packed.lines().filter_map(|l| l.split_once('\t')).map(|(id, label)| (Id::from_text(id), if label.is_empty() { "unnamed".to_owned() } else { label.to_owned() })).collect())
}

/// The value an entity is known by (Dionysus 1.7). Which one is the model's to say.
// shortcut: Filmology declares no label; name, year or file name stand in. Read it from the model once DAF gives one.
pub const LABELS: [&str; 3] = ["name", "year", "fileName"];

pub fn label(values: &Fields) -> Option<String> {
    LABELS.iter().find_map(|n| values.get(*n)).map(show)
}

pub fn show(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        Value::Int(i) => i.to_string(),
        Value::Bool(b) => b.to_string(),
    }
}

/// Runs a ready future to its end on this thread.
// shortcut: the in-process server answers at once, so this never spins; the HTTP transport needs a
// real executor (a worker thread waking Rune) instead.
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}
