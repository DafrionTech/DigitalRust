#![cfg(feature = "telemetry")]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{filmology::MODEL, filmology_app};
use digitalrust_host::telemetry::Telemetry;
use digitalrust_runtime::persistence::MemoryStore;
use std::sync::Arc;
use tower::ServiceExt;

/// Start a real OTLP/HTTP receiver and configure its endpoint before running this test.
#[test]
#[ignore = "needs a deployer-configured OpenTelemetry Collector"]
fn exports_http_context_and_operations_to_a_collector() {
    let telemetry = Telemetry::install("digitalrust-collector-proof", 1.0).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let dispatcher = Arc::new(filmology_app::dispatcher(MemoryStore::new(&MODEL)).rules(
            |_, _| {
                tracing::info!(customer = "never-export-this-application-log");
                Ok(())
            },
        ));
        let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
        let router: axum::Router = digitalrust_axum::router(dispatcher, codecs, 1);
        let request = Request::post("/operations/create_director")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer never-export-this-credential")
            .header(
                "traceparent",
                "00-210487def98b7c6503210456789abcde-01fc678def054321-01",
            )
            .body(Body::from(
                r#"{"name":"Never export this customer value","surname":"Label"}"#,
            ))
            .unwrap();
        assert_eq!(
            router.oneshot(request).await.unwrap().status(),
            StatusCode::OK
        );
    });
    let outcome = telemetry.shutdown();
    if std::env::var_os("DIGITALRUST_TEST_COLLECTOR_UNAVAILABLE").is_none() {
        outcome.expect("OTLP shutdown");
    }
}
