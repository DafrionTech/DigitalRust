//! Filmology on SQLite over HTTP.
//!
//! `cargo run --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_http [database=URL] [address=HOST:PORT]`
//! then `curl -H 'content-type: application/json' -d '{"year":1927}' http://127.0.0.1:8080/operations/create_date`.
//!
//! The defaults are `database=sqlite://filmology.db?mode=rwc` and `address=127.0.0.1:8080`. A
//! setting that does not work stops the start with a message naming it. Ctrl-C or SIGTERM stops
//! taking connections and lets requests in flight finish, so no unit of work is cut off.

mod start;

use digitalrust_host::serving::shutdown_signal;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Before start, so a signal during bootstrap stops the host once it serves, not mid-bootstrap.
    let shutdown = shutdown_signal()?;
    let (listener, app) = start::start(std::env::args().skip(1)).await?;
    println!(
        "Filmology on http://{}, description at /openapi.json",
        listener.local_addr()?
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}
