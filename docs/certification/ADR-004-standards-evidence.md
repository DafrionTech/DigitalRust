# Digital Thread standards implementation evidence

The standards were exercised on Linux with Rust 1.99.1 and the OpenTelemetry Collector 0.166.0.
This evidence covers the framework paths. The generated application binding, real twin admission,
and production signature policy are tracked separately in [ADR-004](../adr/ADR-004-digital-thread.md).

The default workspace suite passed 205 tests. The all-features run passed 206 tests. The separately
run collector test passed against the running collector and again after it stopped. The isolated
SeaORM and both isolated Rune suites, formatting and all-features Clippy also passed. Rust 1.85 checked the portable core,
codecs and host with both SDKs enabled. Rust 1.88 checked the telemetry-enabled HTTP adapter.

| Standard | Evidence |
|---|---|
| OpenTelemetry/OTLP | An Axum Filmology operation returned HTTP 200 and the collector recorded the incoming W3C trace and parent IDs, the HTTP, dispatcher, storage and rule spans, one operation count and one latency sample. An HTTP peer received the active trace and span IDs. The synthetic customer value, bearer credential and application log marker were absent. The operation continued to return 200 with the collector stopped. |
| CloudEvents/AsyncAPI | The dispatcher declaration produced the served AsyncAPI operation and matched the emitted CloudEvent. Missing and type-mismatched declarations rolled the request back before it wrote data or an outbox row. The existing between-process check exercised retries and deduplication after receiver restart with the declared publication. |
| OpenFeature | The official SDK resolved Customer Inquiry's typed setting at revision 1. A package without proof left it at 5. The example verified L1 package made the same SDK client read 30 at revision 2. Unknown keys, secrets and restart-only settings were hidden. The verifier and persistence in this test are the reference fixtures. |

## Reproduce

```sh
cargo test --locked -p digitalrust-axum --test between_machines
cargo test --locked -p digitalrust-host --features openfeature --test openfeature
cargo test --locked --workspace --all-features
```

For the collector test, use an OTLP/HTTP receiver with a detailed debug exporter on both the
traces and metrics pipelines. Run the collector on loopback and use its actual HTTP endpoint.

```yaml
receivers:
  otlp:
    protocols:
      http:
        endpoint: 0.0.0.0:4318
exporters:
  debug:
    verbosity: detailed
service:
  pipelines:
    traces: { receivers: [otlp], exporters: [debug] }
    metrics: { receivers: [otlp], exporters: [debug] }
```

```sh
OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318 \
  cargo test --locked -p digitalrust-axum --features telemetry \
  --test otel_collector -- --ignored --nocapture
```

Check collector output for service `digitalrust-collector-proof`, trace
`210487def98b7c6503210456789abcde`, HTTP parent `01fc678def054321` and metrics
`digitalrust.operations` and `digitalrust.operation.duration_ms`. Check that it omits the
synthetic private values in the test. Repeat against the stopped collector with
`DIGITALRUST_TEST_COLLECTOR_UNAVAILABLE=1` and `OTEL_EXPORTER_OTLP_TIMEOUT=1000` to check the
business response during exporter failure.
