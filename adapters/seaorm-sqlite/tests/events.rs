//! Events on SQLite: the outbox commits with the request, and survives a restart (Aphrodites 2.7, 2.9).

use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_runtime::events::{self, Bus, Event, MemoryNetwork, relay};
use digitalrust_runtime::persistence::{Outbox, StorageFailure, Store, WorkError};
use digitalrust_seaorm_sqlite::{GraphStore, SqliteStore};
use sea_orm::ConnectionTrait;
use std::sync::{Arc, Mutex};

struct Db {
    _dir: tempfile::TempDir,
    url: String,
}

impl Db {
    async fn new() -> (Self, GraphStore) {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}?mode=rwc", dir.path().join("film.db").display());
        let db = Self { _dir: dir, url };
        let store = db.open().await;
        store.bootstrap().await.unwrap();
        (db, store)
    }

    async fn open(&self) -> GraphStore {
        GraphStore::new(SqliteStore::connect(&self.url).await.unwrap(), &MODEL)
    }

    async fn sql(&self, sql: &str) {
        let other = SqliteStore::connect(&self.url).await.unwrap();
        let tx = other.begin().await.unwrap();
        tx.execute_unprepared(sql).await.unwrap();
        tx.commit().await.unwrap();
    }
}

fn dated(year: i64) -> Event {
    let data = Fields::from([("year".to_owned(), Value::Int(year))]);
    Event::new("machine-a/filmology", "date.created", data)
}

fn recording_bus() -> (Bus, Arc<Mutex<Vec<Event>>>) {
    let bus = Bus::new(|w| panic!("unexpected warning: {w}"));
    let got = Arc::new(Mutex::new(Vec::new()));
    let sink = got.clone();
    bus.subscribe("date.created", move |e| {
        sink.lock().unwrap().push(e.clone());
        Ok(())
    });
    (bus, got)
}

/// Reviewer check 4 on SQLite: neither a refused request nor a failed write publishes or keeps its event,
/// and a failed outbox write keeps none of the request's changes.
#[tokio::test]
async fn an_event_of_a_failed_request_reaches_no_subscriber() {
    let (db, store) = Db::new().await;
    let (bus, got) = recording_bus();
    let refused = events::transaction(&store, &bus, |g, staged| {
        staged.push(dated(1));
        Ok(g.create("NoSuchType", [], vec![])?)
    })
    .await;
    assert!(matches!(refused, Err(WorkError::Refused(_))));

    for table in ["date", "digitalrust_outbox"] {
        db.sql(&format!(
            "CREATE TRIGGER fault BEFORE INSERT ON \"{table}\" BEGIN SELECT RAISE(ABORT, 'injected'); END"
        ))
        .await;
        let failed = events::transaction(&store, &bus, |g, staged| {
            staged.push(dated(2002));
            Ok(g.create("Date", [("year", Value::Int(2002))], vec![])?)
        })
        .await;
        assert_eq!(failed, Err(WorkError::Storage(StorageFailure::Failed)));
        db.sql("DROP TRIGGER fault").await;
    }

    assert!(got.lock().unwrap().is_empty());
    assert!(store.pending().await.unwrap().is_empty());
    let dates = store.transaction(|g| Ok(g.entities().count())).await;
    assert_eq!(dates, Ok(0));
}

#[tokio::test]
async fn outbox_rows_survive_a_restart_and_are_relayed_once() {
    let (db, store) = Db::new().await;
    let (bus, got) = recording_bus();
    let event = dated(1999);
    let staged = event.clone();
    events::transaction(&store, &bus, |g, events| {
        events.push(staged);
        Ok(g.create("Date", [("year", Value::Int(1999))], vec![])?)
    })
    .await
    .unwrap();
    assert_eq!(*got.lock().unwrap(), vec![event.clone()]);
    drop(store);

    let restarted = db.open().await;
    assert_eq!(restarted.pending().await.unwrap(), vec![event.clone()]);
    let network = MemoryNetwork::default();
    assert_eq!(relay(&restarted, &network).await, Ok(1));
    assert_eq!(network.take(), vec![event]);
    assert_eq!(relay(&restarted, &network).await, Ok(0));
    assert!(db.open().await.pending().await.unwrap().is_empty());
}
