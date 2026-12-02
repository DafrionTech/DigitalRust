# ADR-004: Digital Thread standards in DigitalRust

## Status

Adopted on December 2, 2026. The maintainer requested and approved the dependencies and
interfaces below so the three standards can be implemented before generated application binding.
DigitalRust #48 tracks implementation and evidence.

## Decision

| Capability | Implementation | Alternatives |
|---|---|---|
| Technical observability | Use the official Rust `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1 family, with `tracing` 0.1, `tracing-subscriber` 0.3 and `tracing-opentelemetry` 0.34.0. Export traces and technical metrics over OTLP/HTTP protobuf from an opt-in host feature. Use tracing spans in feature-enabled runtime and HTTP adapters for propagation and instrumentation. | OTLP/gRPC through Tonic adds a second transport for this slice. A bespoke exporter would duplicate SDK batching and propagation. |
| Business events and evidence | Reuse the existing CloudEvents 1.0 codecs, transactional outbox and HTTP relay. A typed event declaration on the dispatcher feeds both publish validation and the existing AsyncAPI route. Preserve the existing envelope and behavior of callers without declarations. | Extending the wire manifest would require a separate schema change. A second list for AsyncAPI can drift from what publishes. |
| Governed feature evaluation | Use the official Rust `open-feature` 0.3.0 SDK in an opt-in host feature. Implement a read-only provider over a coherent snapshot of the existing `LiveSettings` and revision, with an explicit allowlist of eligible settings. Approvals, atomic application and revision changes stay with `ChangeEngine`. | A flag server would introduce a second state and availability dependency. Direct setting reads remain suitable for settings outside the feature allowlist. |

The portable core keeps its existing dependencies. Collector configuration is deployment-owned.
Telemetry uses operation and result metadata and omits payloads, business values, credentials and
any attributes derived from arbitrary headers. Propagate W3C trace context through supported HTTP
paths. Only declared measures and lifecycle or change reports enter the business evidence channel.
OpenFeature evaluation is local. Exclude secrets, settings requiring a restart, and undeclared
keys from the provider. The Rust SDK currently supports evaluation details and does not implement
provider events. The 0.3.0 SDK requires its default features to compile, including upstream logging
and test utilities. The host uses its evaluation API without enabling hooks that log flag context.

## Evidence required

- Export an operation trace and technical metrics to a real OpenTelemetry Collector. Verify that
  exporter failure stays outside the operation result and the collector receives no test secret or
  business value.
- Publish a declared CloudEvent after commit, describe it from the same declaration over AsyncAPI,
  and verify stable identity through retry. An undeclared or incompatible event must not enter the
  outbox of a component that opts into declarations.
- Evaluate a typed flag through the OpenFeature SDK, apply an allowed change through the existing
  ChangeEngine, and observe the new value and revision. Refused changes must leave evaluation on
  the prior state.

The [standards evidence sheet](../certification/ADR-004-standards-evidence.md) records the
framework checks and the collector configuration.

Generated DAF declarations, real twin admission and production change proof remain tracked by
[#31](https://github.com/FreeTAKTeam/DigitalRust/issues/31),
[#32](https://github.com/FreeTAKTeam/DigitalRust/issues/32),
[#33](https://github.com/FreeTAKTeam/DigitalRust/issues/33) and
[#48](https://github.com/FreeTAKTeam/DigitalRust/issues/48).
