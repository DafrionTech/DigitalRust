mod mapping;

use digitalrust_seaorm_sqlite::{SqliteStore, StoreError};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), StoreError> {
    let store = SqliteStore::connect("sqlite::memory:").await?;
    store
        .transaction(|tx| {
            Box::pin(async move {
                mapping::create_schema(tx).await?;
                mapping::insert_date(tx, "release", 1932).await?;
                mapping::insert_movie(tx, "movie-1", "release", None).await?;
                Ok(())
            })
        })
        .await?;
    let roles = store
        .transaction(|tx| Box::pin(mapping::movie_dates(tx, "movie-1")))
        .await?;
    println!("{roles:?}");
    Ok(())
}
