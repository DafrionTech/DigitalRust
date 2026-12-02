#![cfg(feature = "telemetry")]

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{filmology::MODEL, filmology_app};
use digitalrust_core::operation::{Ending, Output};
use digitalrust_host::{remote::HttpNetwork, telemetry::Telemetry};
use digitalrust_runtime::network::{Call, Network};
use digitalrust_runtime::persistence::MemoryStore;
use opentelemetry::trace::TraceContextExt;
use std::sync::Arc;
use tower::ServiceExt;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt;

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
        check_peer_propagation().await;
    });
    let outcome = telemetry.shutdown();
    if std::env::var_os("DIGITALRUST_TEST_COLLECTOR_UNAVAILABLE").is_none() {
        outcome.expect("OTLP shutdown");
    }
}

async fn check_peer_propagation() {
    let span = tracing::info_span!(target: "digitalrust.telemetry", "digitalrust.peer");
    let context = span.context();
    let active = context.span();
    let trace = active.span_context();
    assert!(trace.is_valid());
    let expected = format!("00-{}-{}-01", trace.trace_id(), trace.span_id());
    let handler = move |headers: HeaderMap| async move {
        assert_eq!(headers["traceparent"].to_str().unwrap(), expected);
        r#"{"ending":"result","outcome":"ok","value":null}"#
    };
    let peer = axum::Router::new().route(
        "/components/peer/operations/check",
        axum::routing::post(handler),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let network = HttpNetwork::new(listener.local_addr().unwrap().to_string());
    let server = tokio::spawn(async move { axum::serve(listener, peer).await });
    let result = network
        .call(Call {
            decorator: "http".into(),
            component: "peer".into(),
            operation: "check".into(),
            input: Default::default(),
        })
        .instrument(span)
        .await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    assert_eq!(result.unwrap(), Ending::Result(Output::Nothing));
}
