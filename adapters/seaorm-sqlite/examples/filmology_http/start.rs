//! Everything the Filmology host does before it serves, so a test can run it.

use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{filmology::MODEL, filmology_app};
use digitalrust_host::serving::{StartError, address, settings_from_args};
use digitalrust_runtime::configuration::{Setting, SettingType};
use digitalrust_seaorm_sqlite::{GraphStore, SqliteStore};
use std::sync::Arc;
use tokio::net::TcpListener;

pub static SETTINGS: [Setting; 2] = [
    Setting::new(
        "database",
        SettingType::Text,
        "sqlite://filmology.db?mode=rwc",
    ),
    Setting::new("address", SettingType::Text, "127.0.0.1:8080"),
];

/// Reads the settings from `name=value` arguments, opens the store and binds the address.
/// Any setting that does not work refuses the start, naming it.
pub async fn start(
    args: impl IntoIterator<Item = String>,
) -> Result<(TcpListener, axum::Router), Box<dyn std::error::Error>> {
    let settings = settings_from_args(&SETTINGS, args)?;
    let addr = address(&settings, "address")?;
    let connected = SqliteStore::connect(settings.text("database"))
        .await
        .map_err(|e| StartError::new("database", e))?;
    let store = GraphStore::new(connected, &MODEL);
    store
        .bootstrap()
        .await
        .map_err(|e| StartError::new("database", e))?;
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| StartError::new("address", e))?;
    let dispatcher = Arc::new(filmology_app::dispatcher(store));
    let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
    Ok((listener, digitalrust_axum::router(dispatcher, codecs, 64)))
}
