#[path = "../examples/filmology_dates/mapping.rs"]
mod mapping;

use digitalrust_runtime::persistence::StorageFailure;
use digitalrust_seaorm_sqlite::{SqliteStore, StoreError};
use sea_orm::{ConnectionTrait, EntityTrait};

#[tokio::test]
async fn persists_each_date_role_and_preserves_absence() -> Result<(), StoreError> {
    let store = SqliteStore::connect("sqlite::memory:").await?;
    store
        .transaction(|tx| {
            Box::pin(async move {
                mapping::create_schema(tx).await?;
                mapping::insert_date(tx, "r", 1932).await?;
                mapping::insert_date(tx, "p", 1931).await?;
                mapping::insert_movie(tx, "both", "r", Some("p")).await?;
                mapping::insert_movie(tx, "release-only", "r", None).await?;
                Ok(())
            })
        })
        .await?;
    store
        .transaction(|tx| {
            Box::pin(async move {
                assert_eq!(
                    mapping::movie_dates(tx, "both").await?,
                    Some(("r".into(), Some("p".into())))
                );
                assert_eq!(
                    mapping::movie_dates(tx, "release-only").await?,
                    Some(("r".into(), None))
                );
                assert_eq!(mapping::movie_dates(tx, "unknown").await?, None);
                Ok(())
            })
        })
        .await
}

#[tokio::test]
async fn failed_foreign_key_rolls_back_the_entire_request() -> Result<(), StoreError> {
    let store = SqliteStore::connect("sqlite::memory:").await?;
    store
        .transaction(|tx| Box::pin(mapping::create_schema(tx)))
        .await?;
    let result = store
        .transaction(|tx| {
            Box::pin(async move {
                mapping::insert_date(tx, "staged", 1932).await?;
                mapping::insert_movie(tx, "bad", "staged", Some("missing")).await
            })
        })
        .await;
    assert_eq!(result.unwrap_err().kind(), StorageFailure::Failed);
    store
        .transaction(|tx| {
            Box::pin(async move {
                assert!(
                    mapping::date::Entity::find_by_id("staged")
                        .one(tx)
                        .await?
                        .is_none()
                );
                assert!(mapping::movie_dates(tx, "bad").await?.is_none());
                Ok(())
            })
        })
        .await
}

#[tokio::test]
async fn a_competing_writer_is_busy_and_committed_rows_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.path().join("film.db").display());
    let first = SqliteStore::connect(&url).await.unwrap();
    let second = SqliteStore::connect(&url).await.unwrap();
    first
        .transaction(|tx| Box::pin(mapping::create_schema(tx)))
        .await
        .unwrap();
    first
        .transaction(|tx| {
            Box::pin(async move {
                mapping::insert_date(tx, "release", 1932).await?;
                mapping::insert_movie(tx, "committed", "release", None).await?;
                let other = second
                    .transaction(|writer| {
                        Box::pin(async move {
                            writer.execute_unprepared("PRAGMA busy_timeout = 0").await?;
                            mapping::insert_date(writer, "blocked", 1931).await
                        })
                    })
                    .await;
                assert_eq!(other.unwrap_err().kind(), StorageFailure::Busy);
                Ok(())
            })
        })
        .await
        .unwrap();
    drop(first);
    let reopened = SqliteStore::connect(&url).await.unwrap();
    reopened
        .transaction(|tx| {
            Box::pin(async move {
                assert_eq!(
                    mapping::movie_dates(tx, "committed").await?,
                    Some(("release".into(), None))
                );
                assert!(
                    mapping::date::Entity::find_by_id("blocked")
                        .one(tx)
                        .await?
                        .is_none()
                );
                Ok(())
            })
        })
        .await
        .unwrap();
}
