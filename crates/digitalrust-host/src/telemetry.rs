//! Technical telemetry to the deployer's OTLP/HTTP collector (Aphrodites 4.7).

use opentelemetry::{global, trace::TracerProvider};
use opentelemetry_otlp::{MetricExporter, Protocol, SpanExporter, WithExportConfig};
use opentelemetry_sdk::{
    Resource,
    metrics::SdkMeterProvider,
    propagation::TraceContextPropagator,
    trace::{Sampler, SdkTracerProvider},
};
use std::{error::Error, io};
use tracing_subscriber::{Layer, filter::filter_fn, layer::SubscriberExt, util::SubscriberInitExt};

/// Keep the SDK pipelines for the life of the server and shut them down after it drains.
pub struct Telemetry {
    traces: SdkTracerProvider,
    metrics: SdkMeterProvider,
}

impl Telemetry {
    /// Installs tracing once per process. The SDK reads standard OTLP endpoint, timeout and
    /// header environment variables. Call before creating the async runtime or on a blocking
    /// worker. The sample ratio applies to traces without a parent. A host can continue serving
    /// with telemetry disabled if installation fails.
    pub fn install(
        service: &'static str,
        sample_ratio: f64,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        if service.is_empty() || !(0.0..=1.0).contains(&sample_ratio) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "telemetry needs a service name and a sample ratio from 0 to 1",
            )
            .into());
        }

        let span_exporter = SpanExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .build()?;
        let metric_exporter = MetricExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .build()?;
        let resource = Resource::builder_empty().with_service_name(service).build();
        let traces = SdkTracerProvider::builder()
            .with_resource(resource.clone())
            .with_sampler(Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(
                sample_ratio,
            ))))
            .with_batch_exporter(span_exporter)
            .build();
        let metrics = SdkMeterProvider::builder()
            .with_resource(resource)
            .with_periodic_exporter(metric_exporter)
            .build();
        tracing_subscriber::registry()
            .with(
                tracing_opentelemetry::layer()
                    .with_tracer(traces.tracer("digitalrust"))
                    .with_filter(filter_fn(|metadata| {
                        metadata.target() == "digitalrust.telemetry"
                    })),
            )
            .with(
                tracing_opentelemetry::MetricsLayer::new(metrics.clone()).with_filter(filter_fn(
                    |metadata| metadata.target() == "digitalrust.metrics",
                )),
            )
            .try_init()?;
        global::set_text_map_propagator(TraceContextPropagator::new());
        Ok(Self { traces, metrics })
    }

    /// Flushes and shuts down both exporters. Call outside the async request path.
    pub fn shutdown(self) -> Result<(), Box<dyn Error + Send + Sync>> {
        let traces = self.traces.shutdown();
        let metrics = self.metrics.shutdown();
        traces?;
        metrics?;
        Ok(())
    }
}
