use axum::{extract::Request, middleware::Next, response::Response};
use opentelemetry::global;
use opentelemetry_http::HeaderExtractor;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt;

pub(crate) async fn trace_request(request: Request, next: Next) -> Response {
    let parent =
        global::get_text_map_propagator(|p| p.extract(&HeaderExtractor(request.headers())));
    let span = tracing::info_span!(
        target: "digitalrust.telemetry",
        "digitalrust.http",
        otel.kind = "server",
        http.response.status_code = tracing::field::Empty,
    );
    let _ = span.set_parent(parent);
    async move {
        let response = next.run(request).await;
        tracing::Span::current().record(
            "http.response.status_code",
            u64::from(response.status().as_u16()),
        );
        response
    }
    .instrument(span)
    .await
}
