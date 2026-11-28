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
