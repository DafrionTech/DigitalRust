# ADR-022: Described read-only lookup client

- **Date:** 2026-12-02
- **Decision status:** Proposed; owner review pending
- **Implementation status:** Partial
- **Related:** ADR-001, ADR-014, ADR-019

## Problem and options

A generated inquiry needs one input and a read-only result, with distinct
not-found, temporary-unavailability and failure states. The existing described
client assumes CRUD operations and starts on a list. Treating the inquiry as
CRUD would invent operations and misclassify the read as a change. A separate
generated UI would duplicate renderer and transport code.

## Proposal

Add a described Rune lookup floorplan to the existing Dionysus application
shell supplied by the generated skeleton. The existing Settings standard
function, application theme and model navigation remain available. Synthetic
preview entries may be supplied with names and keys; filtering is local and
selecting an entry runs the lookup. Manual key entry remains available. It
calls an existing component operation, shows the described result fields, and
offers an explicit retry after temporary unavailability. It adds no business
rules, new dependencies, or wire format. Retain the existing client contracts
for calls and outcomes where they carry the required information; the lookup
adapter retains the named unavailable ending and Retry-After header, which the
existing generic HTTP adapter currently discards. This is an additional
floorplan, not a change to the CRUD client's behavior. No mutation is exposed.

## Acceptance

Test successful records, not found, refusal, contention and retry metadata,
failure, malformed responses, and transport loss. Demonstrate the generated
caller against its actual service separately. No certification is implied.

## Implementation evidence and limits

`LookupDescription` and `run_lookup` supply a Rune floorplan within the existing
shell without CRUD navigation. The HTTP lookup adapter preserves the server's named unavailable
ending and the numeric Retry-After header. Retrying is an explicit person action;
the displayed delay is advisory. An edited input invalidates the prior result,
and a response for an earlier input is discarded. No new dependency is added.

Focused local tests exercise real HTTP found, not found, refused, unavailable
with Retry-After and failure responses, malformed responses, and shell navigation,
locally filtered samples, one-click HTTP lookup and rendered result fields. The initial paired Customer Inquiry generation is now implemented in [Dafrion 0717be0](https://github.com/FreeTAKTeam/Dafrion/commit/0717be064d2b2dc29d65c5c59337a50f6286644a), using the lookup runtime at [DigitalRust 3e005e3](https://github.com/FreeTAKTeam/DigitalRust/commit/3e005e39f6413947b0a216bcd236192bbd056f28). The owner reports the initial generation complete (2026-12-02). The cartridges emit the persistent server and native lookup client from the same input package; the CLI regression checks repeatable output and receipts, matching input digest and preservation of custom files. See the [generation milestone in the register](README.md#generation-milestone--2026-12-02) for the pinned evidence and remaining gates.

The CRM package is unapproved and the generated service is unbound. A pinned end-to-end execution log, differential acceptance against FastAPI and physical desktop interaction remain to be recorded. Decision status remains Proposed; implementation remains Partial for this acceptance scope. This is not certification.
