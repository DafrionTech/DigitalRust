//! Filmology on SQLite over HTTP.
//!
//! `cargo run --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_http [DB_URL] [ADDR]`
//! then `curl -H 'content-type: application/json' -d '{"year":1927}' http://127.0.0.1:8080/operations/create_date`.

use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{filmology::MODEL, filmology_app};
use digitalrust_seaorm_sqlite::{GraphStore, SqliteStore};
use std::sync::Arc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let url = args
        .next()
        .unwrap_or_else(|| "sqlite://filmology.db?mode=rwc".into());
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:8080".into());

    let store = GraphStore::new(SqliteStore::connect(&url).await?, &MODEL);
    store.bootstrap().await?;
    let dispatcher = Arc::new(filmology_app::dispatcher(store));
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    let app: axum::Router = digitalrust_axum::router(dispatcher, codecs, 64);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("Filmology on http://{addr}, description at /openapi.json");
    axum::serve(listener, app).await?;
    Ok(())
}
