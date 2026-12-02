# Aphrodites 3.0: reference application "Customer inquiry", revision 1

**Status:** revision 1, approved by the owner on 24 November 2026 as the reference for the digital thread. Changed since then, to follow the specification: in section 5 an undo is a second change; in section 6 a failed replacement is reported as `failed`, the setting is changed first, and the revision survives a replacement; the binding in section 3 lists no elements, operation or outcomes; section 4 expects counts in place of one report per inquiry.

**Implementation status (2 December 2026):** the first generated persistent DigitalRust service and native Dionysus lookup client are implemented. The three Digital Thread standards in ADR-004 have framework-level implementation evidence. The generated application is still an unapproved, unbound preview; T1–T3 acceptance against a real Dafrion twin remains open. This status update does not change the owner-approved functional reference or its acceptance scenarios.

**Source:** the customer inquiry of GenApp, IBM's sample insurance application, as rebuilt in the Dafrion modernization demonstration. The reference is based on its [generation model](https://github.com/FreeTAKTeam/Dafrion/blob/0717be064d2b2dc29d65c5c59337a50f6286644a/demo/crm-modernization/generation/customer-inquiry.json) and [portable input package](https://github.com/FreeTAKTeam/Dafrion/blob/0717be064d2b2dc29d65c5c59337a50f6286644a/demo/crm-modernization/input-package/input.json).

## 1. What it is for

Customer inquiry is the reference for the digital thread, levels T1 to T3. It is small on purpose: one operation with four outcomes.

## 2. The application

| Item | Value |
|---|---|
| Service | EuroCom Customer Inquiry, version 1.0.0 |
| Operation | `inquire_customer`: read one customer by customer number |
| Stored type | Customer, in one table keyed by customer number |
| Seed data | Three customers: `0000000042`, `0000000107` and `0000000203` |

The four outcomes, with the answers the demonstration gives on the network:

| Outcome | When | Answer |
|---|---|---|
| `found` | The customer exists | 200, code 00 |
| `not_found` | No customer has that number | 404, code 01 |
| `contention` | The customer records are busy | 503, code 01 |
| `storage_error` | The customer records cannot be read | 500, code 90 |

## 3. Binding

| Manifest entry | Value |
|---|---|
| Measures | One per outcome: its count in a period, bound to its own measurement indicator, in the unit "inquiry" |
| Changeable setting, for level T2 | `retry_after_seconds`, a whole number, default 5: what the `contention` answer tells the caller to wait, in its HTTP `Retry-After` header |
| Rules | None |

The setting is implemented in the handwritten DigitalRust reference and the generated preview has a local retry interval defaulting to 5. The OpenFeature reference test confirms that the typed setting is evaluated from the effective revision: a package without proof preserves 5 at revision 1; an example verified L1 package advances the value to 30 at revision 2. The generated preview does not yet bind that setting to governed live changes. A read-only provider evaluates eligible settings; ChangeEngine remains the authority for applying approved changes.

The worked manifest in `Aphrodites_3_Schemas/` declares one count measure for each of the four outcomes. Its binding does not list the operation or the outcomes themselves. Outcomes are reported as counts only: no report is sent for a single inquiry. The last recorded twin-host limitation is that it accepts measures but refuses the report fields `binding` and `instance`. Recheck admission against the current host and resolve any schema incompatibility before T1; do not silently discard required evidence. The twin needs four actual DAF measurement indicators and an authorized connector. A generated binding must identify the correct twin, component and model/build identity and map each declared count to its indicator. The generated preview currently has no binding. Raw technical telemetry is not a substitute for these counts.

## 4. Scenario for level T1

Run in order. Each run is one request. Steps 1 to 4 fall in one reporting period, and step 7 in a later one.

| Step | Request and condition | Expected answer | Expected evidence |
|---|---|---|---|
| 1 | Inquire `0000000042` | `found` | The count of `found` is 1 |
| 2 | Inquire `0000000999`, which does not exist | `not_found` | The count of `not_found` is 1 |
| 3 | Inquire `0000000042` while another writer holds a lock that prevents the read | `contention` | The count of `contention` is 1 |
| 4 | Inquire `0000000042` while the store cannot be opened | `storage_error` | The count of `storage_error` is 1 |
| 5 | End the period, and read each report's receipt from the twin host | | Four measures are recorded, each once, each with the value 1 |
| 6 | Inspect every report | | None contains a customer's name, number or any other stored value |
| 7 | Make the twin host unreachable; inquire `0000000042`; make it reachable again and end the period | `found`, without delay | The count of `found` for the later period is recorded once after the host returns |

## 5. Scenario for level T2

| Step | Change and condition | Expected |
|---|---|---|
| 1 | Report state | Revision 1 |
| 2 | A valid class L1 package sets `retry_after_seconds` to 30, from revision 1 to revision 2 | Evidence reports `applied`, from 1 to 2 |
| 3 | Repeat step 3 of section 4 | `contention`; the answer's `Retry-After` header says 30 |
| 4 | The same package arrives again | Answered with the first outcome; revision 2 stays |
| 5 | A package that expects revision 1 arrives | Refused; revision 2 stays |
| 6 | A second valid package sets `retry_after_seconds` back to 5, from revision 2 to revision 3 | Evidence reports `applied`; revision 3 is in effect |
| 7 | Repeat step 3 of section 4 | `contention`; the `Retry-After` header says 5 again |

There is no class L2 step, because this application has no rule.

## 6. Scenario for level T3

| Step | Change and condition | Expected |
|---|---|---|
| 1 | A valid class L1 package sets `retry_after_seconds` to 30, from revision 3 to revision 4 | Evidence reports `applied`; revision 4 is in effect |
| 2 | A valid class L3 package replaces version 1.0.0 by version 1.0.1, with no change to stored data | The new build is active; lifecycle evidence carries the new artifact digest in `build` and the new manifest digest in `binding`, and the revision is still 4 |
| 3 | Inquire `0000000042` | `found`: the stored customer is still there |
| 4 | Repeat step 3 of section 4 | `contention`; the `Retry-After` header still says 30 |
| 5 | A class L3 package whose new version fails to start | The old build is active; the change is reported as `failed` |

## 7. Current implementation and evidence

The functional scenarios above remain platform-neutral. The following table records the physical implementation in DigitalRust and its connection to DAF; it is not a new requirement on other Aphrodites implementations.

| Capability | Evidence as of 2 December 2026 | Connection to DAF / remaining acceptance |
|---|---|---|
| Generated service and client | Dafrion's DigitalRust and Dionysus cartridges generate a persistent read-only lookup service and native client from the same reviewed projection; the CLI regression checks common input digest, repeated output/receipt and preservation of custom files. | DAF supplies model identity and semantics through the input package. The package has no approval; the generated service runs unbound. Record pinned execution evidence for the four outcomes, full response parity, actual storage faults, restart and native client. |
| OpenTelemetry / OTLP | A real collector (0.166.0) received Filmology HTTP, dispatcher, storage and rule spans, an operation count and latency. W3C incoming and outgoing propagation, omission of private values and continued service during collector outage were checked. | Bind observed component and operation identities to the approved DAF model where permitted. Technical traces and metrics go to the deployment-owned collector, not automatically into the DAF measurement evidence channel. Repeat the relevant checks against the generated inquiry service. |
| CloudEvents / AsyncAPI | The dispatcher declaration validates event publication and produces the served AsyncAPI contract. Undeclared or incompatible publications roll back before data or outbox writes; retry/deduplication after receiver restart was checked. | Generate declarations and approved count-to-indicator mappings from DAF, then exercise authenticated delivery and real admission receipts in T1. Do not emit one business report per inquiry or expose customer values. |
| OpenFeature | The reference test resolves a typed setting through the SDK. Missing proof leaves 5 unchanged; example verified L1 advances to 30 at revision 2. Secrets, restart-only and undeclared settings are excluded. | DAF defines the eligible setting, type and intended change; the generated binding connects it to the effective runtime revision. ChangeEngine applies approved changes; OpenFeature evaluates locally. The test uses an example verifier and in-memory change store, not production approval or persistence. Complete the generated-service HTTP and real-twin revision checks in T2. |
| Governed replacement | T3 remains the reference acceptance scenario. | Approved model/package and build digests, real host lifecycle evidence, persistent data and revision preservation, and rollback on failed startup remain to be qualified. |

Evidence: [ADR-004, adopted 2 December 2026](../../../docs/adr/ADR-004-digital-thread.md); [standards evidence and reproduction commands](../../../docs/certification/ADR-004-standards-evidence.md) (205 default workspace tests and 206 all-features tests reported, plus separate collector checks); [DigitalRust merge 05b7e40](https://github.com/FreeTAKTeam/DigitalRust/commit/05b7e40899eb98fa6954d261254b53271e68d6cf); [Dafrion paired generation 0717be0](https://github.com/FreeTAKTeam/Dafrion/commit/0717be064d2b2dc29d65c5c59337a50f6286644a). The collector test uses Filmology, not the generated Customer Inquiry service. These results establish reusable runtime mechanisms, not T1–T3 certification.

## 8. Remaining end-to-end acceptance

- **T1:** generate model-derived manifest/binding and declared event schemas; confirm the four measurement indicators and authorized connector exist in the actual twin. Execute section 4 against the generated service, with real storage conditions, receipts, private-data exclusion and disconnected recovery. Verify collector isolation separately.
- **T2:** connect the generated service's effective setting to the approved change state, with production proof policy and durable revision storage. Execute every step in section 5, including actual HTTP `Retry-After`, replay, stale refusal and a second approved change. The last recorded twin-host limitation is that it cannot record the revision of a component; recheck and resolve it before claiming T2 or T3.
- **T3:** execute section 6 using actual approved replacement, artifact and manifest digests, lifecycle reports, persisted state and failed-start recovery. Reference/in-process evidence alone is insufficient.
- The existing FastAPI demonstration reports tests of all four outcomes, including real contention. Retain it as the comparison baseline; its tests and the generated DigitalRust application were not independently rerun for this documentation update.
- Reporting period duration remains deployment-defined; steps 1–4 of section 4 must share one period and step 7 must use a later period.

Track generation and model-driven binding in [#31](https://github.com/FreeTAKTeam/DigitalRust/issues/31) and [#48](https://github.com/FreeTAKTeam/DigitalRust/issues/48) (DT-05/DT-06), actual twin admission in [#32](https://github.com/FreeTAKTeam/DigitalRust/issues/32), change trust in [#33](https://github.com/FreeTAKTeam/DigitalRust/issues/33) and replacement in [#34](https://github.com/FreeTAKTeam/DigitalRust/issues/34).
