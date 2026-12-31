//! Filmology on SQLite through the generic graph store: scenario, durability, faults and rollback.

use digitalrust_conformance::{filmology::MODEL, scenario};
use digitalrust_core::concept::Value;
use digitalrust_core::graph::Related;
use digitalrust_runtime::persistence::{StorageFailure, Store, WorkError};
use digitalrust_seaorm_sqlite::{GraphStore, SqliteStore};
use sea_orm::ConnectionTrait;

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

    /// Runs SQL on a separate connection, as a fault injector would.
    async fn sql(&self, sql: &str) {
        let other = SqliteStore::connect(&self.url).await.unwrap();
        let tx = other.begin().await.unwrap();
        tx.execute_unprepared(sql).await.unwrap();
        tx.commit().await.unwrap();
    }
}

#[tokio::test]
async fn scenario_on_sqlite_survives_reopen() {
    let (db, store) = Db::new().await;
    let (d1, _, p1, a1, m2) = scenario::filmology(&store).await;
    scenario::missing_director_stores_nothing(&store).await;
    scenario::find_by_related_value(&store, &m2).await;
    drop(store);

    let reopened = db.open().await;
    let (name, released, cast) = reopened
        .transaction(|g| {
            Ok((
                g.value(&m2, "directorName")?,
                g.related(&d1, "released")?,
                g.related(&a1, "appearsIn")?,
            ))
        })
        .await
        .unwrap();
    assert_eq!(name, Some(Value::text("Director One")));
    assert_eq!(released, vec![m2.clone()]);
    assert!(cast.is_empty());
    let movies = reopened
        .transaction(|g| Ok(g.related(&p1, "movies")?))
        .await;
    assert_eq!(movies, Ok(vec![m2]));
}

#[tokio::test]
async fn each_role_has_its_own_column() {
    let (_db, store) = Db::new().await;
    let movie = store
        .schema()
        .into_iter()
        .find(|s| s.starts_with("CREATE TABLE IF NOT EXISTS \"movie\""))
        .unwrap();
    assert!(movie.contains("\"release_date_id\" TEXT NOT NULL REFERENCES \"date\""));
    assert!(movie.contains("\"premiere_date_id\" TEXT REFERENCES \"date\""));
    assert!(movie.contains("\"director_id\" TEXT NOT NULL REFERENCES \"director\""));
    assert!(store.schema().iter().any(|s| s.contains("\"movie_cast\"")));
}

/// Reviewer check 3: a store that fails is a failure, never "not found"; its data is still there afterwards.
#[tokio::test]
async fn an_unavailable_store_is_a_failure_not_absence() {
    let (db, store) = Db::new().await;
    let date = store
        .transaction(|g| Ok(g.create("Date", [], vec![])?))
        .await
        .unwrap();
    db.sql("ALTER TABLE \"date\" RENAME TO \"date_away\"").await;
    let read = store.transaction(|g| Ok(g.read(&date).cloned())).await;
    assert_eq!(read, Err(WorkError::Storage(StorageFailure::Failed)));
    db.sql("ALTER TABLE \"date_away\" RENAME TO \"date\"").await;
    let read = store.transaction(|g| Ok(g.read(&date).is_some())).await;
    assert_eq!(read, Ok(true));
}

/// Rule 1.9 at the store: a fault while writing the poster rolls back the movie with it.
#[tokio::test]
async fn a_write_fault_keeps_neither_movie_nor_poster() {
    let (db, store) = Db::new().await;
    db.sql(
        "CREATE TRIGGER fault BEFORE INSERT ON \"poster\" BEGIN SELECT RAISE(ABORT, 'injected'); END",
    )
    .await;
    let created = store
        .transaction(|g| {
            Ok(g.create(
                "Movie",
                [("name", Value::text("Doomed"))],
                vec![(
                    "primaryPoster",
                    Related::New(vec![("fileName", Value::text("doomed.png"))]),
                )],
            )?)
        })
        .await;
    assert_eq!(created, Err(WorkError::Storage(StorageFailure::Failed)));
    db.sql("DROP TRIGGER fault").await;
    let left = store
        .transaction(|g| Ok(g.entities().count()))
        .await
        .unwrap();
    assert_eq!(
        left, 0,
        "no movie, poster, default date or default director"
    );
}

/// A row that breaks the model is reported as a failed store, not loaded.
#[tokio::test]
async fn an_invalid_stored_value_fails_the_request() {
    let (db, store) = Db::new().await;
    db.sql("INSERT INTO \"date\" (\"id\", \"year\") VALUES ('bad', 927)")
        .await;
    let read = store.transaction(|g| Ok(g.entities().count())).await;
    assert_eq!(read, Err(WorkError::Storage(StorageFailure::Failed)));
}

/// An entity type with no values and no to-one parent has a table of ids only.
#[tokio::test]
async fn a_bare_entity_type_is_stored_and_read_back() {
    use digitalrust_core::entity::{EntityType, Model};
    static BARE: Model = Model {
        types: &[EntityType {
            name: "Tag",
            extends: None,
            is_abstract: false,
            values: &[],
            value_references: &[],
        }],
        relationships: &[],
    };
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.path().join("bare.db").display());
    let store = GraphStore::new(SqliteStore::connect(&url).await.unwrap(), &BARE);
    store.bootstrap().await.unwrap();
    let tag = store
        .transaction(|g| Ok(g.create("Tag", [], vec![])?))
        .await
        .unwrap();
    let read = store.transaction(|g| Ok(g.read(&tag).is_some())).await;
    assert_eq!(read, Ok(true));
}

/// Two requests that read and then write at the same time on a file database both succeed: the
/// second waits for the first instead of failing as busy. SeaORM gives a SQLite pool one
/// connection unless told otherwise; with more, the second writer's lock upgrade fails at once.
#[test]
fn concurrent_writers_on_a_file_database_both_commit() {
    use std::sync::{Condvar, Mutex};
    use std::time::Duration;
    let runtime = || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    };
    let (_db, store) = runtime().block_on(Db::new());
    // Each request waits, after reading, until the other has read too (or a while has passed).
    let loaded = (Mutex::new(0), Condvar::new());
    let meet = || {
        let (count, ready) = &loaded;
        *count.lock().unwrap() += 1;
        ready.notify_all();
        let guard = count.lock().unwrap();
        let _ = ready.wait_timeout_while(guard, Duration::from_millis(200), |n| *n < 2);
    };
    let results: Vec<_> = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    runtime().block_on(store.transaction(|g| {
                        meet();
                        Ok(g.create("Date", [], vec![])?)
                    }))
                })
            })
            .collect();
        writers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    assert!(results.iter().all(Result::is_ok), "{results:?}");
}

/// ADR-035: what was deleted is kept in a table of its own, across a restart.
#[tokio::test]
async fn a_delete_is_undone_after_a_reopen_and_erased_in_time() {
    use digitalrust_core::clock::now_ms;
    let (db, store) = Db::new().await;
    let (_, _, p1, a1, m2) = scenario::filmology(&store).await;
    store
        .transaction(|g| Ok(g.attach(&m2, "cast", &a1)?))
        .await
        .unwrap();
    let whole = |g: &mut digitalrust_core::graph::Graph| {
        let mut entities: Vec<_> = g.entities().cloned().collect();
        entities.sort_by_key(|e| e.id().clone());
        Ok((entities, g.links().cloned().collect::<Vec<_>>()))
    };
    let before = store.transaction(whole).await.unwrap();
    store
        .transaction(|g| Ok(g.set_aside(&m2, now_ms())?))
        .await
        .unwrap();
    drop(store);

    let store = db.open().await;
    let gone = store
        .transaction(|g| Ok((g.read(&m2).is_none(), g.related(&p1, "movies")?.len())))
        .await;
    assert_eq!(gone, Ok((true, 0)));
    store.transaction(|g| Ok(g.bring_back(&m2)?)).await.unwrap();
    assert_eq!(store.transaction(whole).await.unwrap(), before);

    store
        .transaction(|g| Ok(g.set_aside(&m2, 1)?))
        .await
        .unwrap();
    // What no longer fits the model is not offered, and is still erased.
    db.sql("UPDATE digitalrust_deleted SET content = '{\"entities\": [{\"type\": \"Gone\"}]}'")
        .await;
    let refused = store.transaction(|g| Ok(g.bring_back(&m2)?)).await;
    assert!(matches!(refused, Err(WorkError::Refused(_))), "{refused:?}");
    let erased = store.transaction(|g| Ok(g.erase_deleted(2))).await.unwrap();
    assert_eq!(erased.len(), 1);
    assert_eq!(store.transaction(|g| Ok(g.deleted().count())).await, Ok(0));
}
