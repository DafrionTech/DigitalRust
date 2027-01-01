# DigitalRust: certification sheet for Aphrodites 3.0 step 4, "Report"

**Made by DigitalRust, not by Aphrodites.** Aphrodites publishes an official sheet for step 1 only (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its structure and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §10: rules 4.1 to 4.7, "What the existing twin host does today", and reviewer checks 1 to 4.

- **Date:** 2026-11-28
- **Reviewed commit:** `0fff8db` (origin/main)
- **Reviewer:** a reviewer agent. No code was changed.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 4 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` (rustc 1.99.1) | Exit 0. 211 tests passed, 0 failed, 0 ignored, over 44 test binaries and doc-test runs |
| `python3 -I crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/check_examples.py` | 18 checks, all `ok`, including the four known answers |

The tests that carry this sheet:

- `crates/digitalrust-host/tests/twin_host.rs`: 4 passed. The T1 scenario end to end, against a mock twin host.
- `crates/digitalrust-conformance/tests/report.rs`: 9 passed.

Sources read: the specification §10 and §5 of the open decisions, the customer-inquiry reference §3 and §4, the schemas' README and `evidence.schema.json`, and row 4 of §5 of `docs/DigitalRust_Implementation_Specification.md`.

## Scope

- **The twin host is a mock.** Every test that delivers a report uses the mock in `twin_host.rs`. Its routes, `POST /events` and `GET /admissions/{admission_id}`, were proposed by DigitalRust (`crates/digitalrust-host/src/twin.rs:7-9`). Aphrodites gives no routes. Nothing was run against the existing twin host.
- **The T1 run sends `binding` and `instance`.** The end-to-end test uses `evidence::encode`, and the mock is not strict, so it accepts them. The existing twin host refuses them. `evidence::encode_compatible` leaves them out, but it is only tested on its own (`report.rs::the_existing_twin_host_gets_no_binding_and_no_instance`).
- **Only measures reach the mock.** The mock records measures only, as the existing host does. Lifecycle reports and corrections are made and encoded, but never delivered.
- **Nothing drives the meter in production.** No code in `digitalrust-host` or `digitalrust-axum` closes periods or calls `relay` on a timer. The tests do it by hand. `crates/digitalrust-host/src/telemetry.rs` is one comment line.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 4.1 A report is an event; measures and lifecycle reports; outcomes are counted, not reported one by one | shown | `crates/digitalrust-conformance/tests/report.rs::four_outcomes_in_one_period_give_four_counts_of_one`; `report.rs::lifecycle_reports_give_the_state_of_the_instance`; `crates/digitalrust-runtime/src/reporting.rs:128-141` (each execution counted under one outcome); `crates/digitalrust-conformance/src/customer_inquiry.rs:129-140` | A report is a core `Event` staged in the outbox. Its ID is derived, so a repeat is recognised (`reporting.rs:386-395`); the mock dedupes by source and ID (`twin_host.rs::reports_wait_while_the_host_is_unreachable_and_arrive_once_after`). Lifecycle reports were never delivered to a host. |
| 4.2 A report names the manifest digest and the instance; a measure names its binding key; no model identifier | shown | `report.rs::four_outcomes_in_one_period_give_four_counts_of_one` (binding is the manifest digest); `report.rs::a_report_carries_no_customer_data_and_no_model_identifier`; `report.rs::an_evidence_event_outside_the_schema_is_refused` (an `element` field is refused) | The component's part is shown. That the twin host must hold the manifest first is the host's part, and how it gets there is open decision 5; not tested. Against the existing host, `binding` and `instance` must be left out, so this rule cannot hold there today. The specification says so itself. |
| 4.3 No business value; of the settings only `source`, `origin`, `deployment` | shown | `report.rs::a_report_carries_no_customer_data_and_no_model_identifier` (wire form of four measures and a lifecycle report, searched for every seed customer's number and names); `reporting.rs:46-50`, `reporting.rs:368-379` | A lifecycle `reason` is free text from the caller. Only a doc comment keeps business values out of it (`reporting.rs:260`). |
| 4.4 An operation does not wait for the twin host; undelivered reports are kept and sent later, with a warning | shown | `crates/digitalrust-host/tests/twin_host.rs::reports_wait_while_the_host_is_unreachable_and_arrive_once_after`; `twin_host.rs::customer_inquiry_t1_counts_reach_the_twin_host` (check 3 part); `report.rs::four_outcomes_in_one_period_give_four_counts_of_one` (step 7 with a dropped message); `crates/digitalrust-host/src/twin.rs:127-131`, `twin.rs:141-184` | Shown against a mock that answers 503 and against a closed port. "At once" is shown by structure, not timed: the meter only counts, and `relay` runs outside the request. The only outbox is `MemoryStore` (`crates/digitalrust-runtime/src/persistence.rs:171`), so kept reports are lost if the process stops. |
| 4.5 Taken in is not recorded; the framework reads the receipt back | shown | `twin_host.rs::relayed_reports_are_recorded_and_their_receipts_say_so`; `twin_host.rs::a_rejected_report_is_admitted_but_not_recorded`; `twin.rs:94-125` | Shown against the mock, with its DigitalRust-proposed read-back route. The map from report to admission is in memory (`twin.rs:61`), so a receipt cannot be read after a restart. |
| 4.6 A report is never changed; a correction is a new report naming the original's receipt | shown | `report.rs::a_correction_names_the_original_receipt`; `reporting.rs:328-366` | Shown for a measure and a lifecycle report, in memory and in wire form. No correction was sent to a host. The correction of a lifecycle report is an assumption of the specification. |
| 4.7 A technical figure is not a measure unless declared; traces go to the deployer's collector, not to the twin | not checked | `report.rs::a_key_not_in_the_manifest_sends_nothing` (a `response_time_ms` key sends nothing); `reporting.rs:25` (`shortcut: traces and technical metrics to the deployer's collector (4.7) are not built`); `crates/digitalrust-host/src/telemetry.rs:1` | The first sentence is shown. Traces are not built, so nothing can show where they go. No trace reaches the twin, because none exists. If the owner reads the second sentence only as a ban on traces in the twin, this row is shown. |

## What the existing twin host does today

These facts are the existing host's. The table records what DigitalRust does against each, and how it was shown.

| Topic | DigitalRust | Shown against |
|---|---|---|
| Sending: one structured CloudEvents JSON event per request | `twin.rs:141-150`; `evidence::encode` | mock |
| Who may send: a credential per source | Not built: `twin.rs:69` (`shortcut: no per-source credential, which the existing twin host requires`) | nothing |
| Taken in: an admission identifier | `twin.rs:155-165` | mock |
| Recorded: `processed`, `rejected`, `failed`, `uncertain` | `twin.rs:117-122` | mock |
| Corrected: a new measure that names the earlier one | `reporting.rs:328-366` | not delivered |
| What it accepts: a decimal measure, no unknown field | `evidence::encode_compatible` (`crates/digitalrust-codecs/src/evidence.rs:69`) | unit test only, not in the T1 run |
| What it cannot do yet: digest, instance, lifecycle, manifest, change | DigitalRust makes digest, instance and lifecycle reports anyway, per the schema | not applicable |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. Run the T1 scenario. The twin holds a count of 1 for each of the four outcomes | not checked | `twin_host.rs::customer_inquiry_t1_counts_reach_the_twin_host`; `report.rs::four_outcomes_in_one_period_give_four_counts_of_one` | Passes against the mock: four inquiries through the component manager, four counts of 1, each receipt read back as `processed`. Not run against a twin: the routes are DigitalRust's, the per-source credential is missing, and the run sends `binding` and `instance`, which the existing host refuses. |
| 2. Read any report. No customer data, no model identifier | shown | `report.rs::a_report_carries_no_customer_data_and_no_model_identifier` | Four measures and a lifecycle report, in wire form. |
| 3. Twin unreachable: the answer comes at once; afterwards one count for that period | shown | `twin_host.rs::customer_inquiry_t1_counts_reach_the_twin_host` (from "Check 3"); `twin_host.rs::reports_wait_while_the_host_is_unreachable_and_arrive_once_after` | The count is recorded once after the host returns, and a second relay sends nothing. Unreachable was a 503 and a closed port. "At once" is not timed (see 4.4). |
| 4. A measure whose binding key is not in the manifest. Nothing is sent | shown | `report.rs::a_key_not_in_the_manifest_sends_nothing`; `reporting.rs:208-221` | A defect warning is given. |

## Shortcuts that affect this step

Found by searching `shortcut:` in the reporting, delivery and evidence code.

| Where | Limit | Effect on step 4 |
|---|---|---|
| `crates/digitalrust-runtime/src/reporting.rs:25` | Traces and technical metrics to a collector are not built | Rule 4.7 not checked |
| `crates/digitalrust-host/src/twin.rs:69` | No per-source credential | Cannot send to the existing twin host |
| `crates/digitalrust-host/src/twin.rs:68` | No TLS | Reports only on a trusted network |
| `crates/digitalrust-host/src/twin.rs:61` | Admissions kept in memory | Receipts (4.5) lost on restart |
| `crates/digitalrust-host/src/twin.rs:187` | One connection per request | Throughput only |
| `crates/digitalrust-codecs/src/evidence.rs:119` | `decode` does not check field patterns | A receiver of untrusted reports would take malformed digests or decimals |
| `crates/digitalrust-runtime/src/events.rs:100` | Only `MemoryNetwork`; no mesh adapter | Reports over a mesh (open decision 10) not possible |

Not a `shortcut:` comment, but it matters: `MemoryStore` is the only `Outbox` (`persistence.rs:171`), so kept reports do not survive a restart.

## Verdict

**Not certified.** No row fails. Two rows were not checked.

| Row | Why | What would close it |
|---|---|---|
| Rule 4.7 | Traces are not built (`reporting.rs:25`, `telemetry.rs`) | Build the telemetry component that sends traces to a collector the deployer configures, and test that none reach the twin host. Or get the owner's reading that the rule only forbids traces in the twin. |
| Reviewer check 1 | Run only against a mock with DigitalRust-proposed routes | Run `customer_inquiry_t1_counts_reach_the_twin_host` against the existing twin host, with its real routes, a per-source credential, `encode_compatible`, and the four indicators and a connector set up in the twin (reference §3). Read the four receipts back as `processed`. |

Not needed for the verdict, but worth doing: deliver a lifecycle report and a correction to a host, and give the outbox a store that survives a restart.

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** Traces to a collector are now built (`digitalrust-host::telemetry`, optional), so the evidence on 4.7 is out of date. The collector test is ignored by default and was not run in this audit, so 4.7 stays not checked. Reviewer check 1 still needs the real twin host ([#32](https://github.com/DafrionTech/DigitalRust/issues/32)). `GraphStore` is an outbox that survives a restart (`adapters/seaorm-sqlite/tests/events.rs`). See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
