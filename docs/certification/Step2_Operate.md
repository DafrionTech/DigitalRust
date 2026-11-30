# DigitalRust: certification sheet for step 2, "Operate"

**Made by DigitalRust.** Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). It has none for step 2. This sheet follows the step 1 sheet's format and verdict rules. Its rows come from `Aphrodites_3_Specification.md` §8: rules 2.1 to 2.14 and reviewer checks 1 to 8.

- **Date:** 28 November 2026
- **Reviewed commit:** `0fff8db` (branch `cert/step2-3`, cut from `origin/main`)
- **Framework:** DigitalRust, which states level C (`crates/digitalrust-runtime/src/components.rs:25`)
- **Reviewer role:** read and run only. No code was changed.
- **Updated:** on branch `fix/step2-network`, which adds calls and events between processes over HTTP. Rows 2.5, 2.9, 2.10 and check 5 below are re-judged on that branch; the other rows are as reviewed.
- **Reviewed again:** 29 November 2026, independently (`review-pr30.md`, PR #41). It found 2.10 only partly met: nothing resent unacknowledged events except the test, and the AsyncAPI description was not served. PR #42 (branch `fix/step2-10-step5-4`) closes both; row 2.10 below is re-judged on that branch.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 2 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` | 185 passed, 0 failed, 0 ignored (on `fix/step2-network`) |
| `cargo test --workspace` on `fix/step2-10-step5-4` at `a655beb` (rustc 1.99.1) | 198 passed, 0 failed, 0 ignored |
| `cargo test --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets` on `fix/step2-10-step5-4` | 11 passed, 0 failed, 0 ignored |
| `cargo test --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets` | 11 passed, 0 failed, 0 ignored |

Also run, as part of these:
- **Scenario:** the seven steps of `Aphrodites_3_Reference_Policy_Inquiry.md`, revision 1, over HTTP: `crates/digitalrust-axum/tests/policy_inquiry.rs::policy_inquiry_steps_1_to_7_over_http`. All seven pass.
- **Reviewer checks 1 to 8** of §8, as listed below.
- **Look:** the reviewer read the runtime, the HTTP adapter and the reference components. The `shortcut:` notes that matter are listed at the end.

## Policy-inquiry scenario

| Step | Result | Evidence | Note |
|---|---|---|---|
| 1 Inquire `0000000301` | shown | `crates/digitalrust-axum/tests/policy_inquiry.rs::policy_inquiry_steps_1_to_7_over_http` | 200, holder `0000000042`, Ada Lovelace |
| 2 Look into the policy store | shown | same test | Stored values are only `policyNumber`, `issueDate`, `expiryDate`, `holder.component`, `holder.id` |
| 3 Change the name at the owner | shown | same test | Changed in the owner's store as a test device, as the reference allows. The new name shows |
| 4 Owner removed | shown | same test | 503, `holder_unavailable` |
| 5 Unknown policy, owner removed | shown | same test | Outcome `not_found`. The HTTP status is 200, not the 404 the reference proposes. The reference lists those statuses as an assumption (§6), so this is noted, not failed |
| 6 Owner installed again | shown | same test | 200, with the changed name |
| 7 Policy component removed | shown | same test | Customer `0000000042` still found. The policy route answers 404 `unknown_operation` |

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 2.1 Reachable only through public operations; one owner of the data | shown | `crates/digitalrust-conformance/tests/components.rs::only_public_operations_are_reachable`; `crates/digitalrust-axum/tests/policy_inquiry.rs::policy_inquiry_steps_1_to_7_over_http` (step 3); `crates/digitalrust-runtime/src/components.rs:338` | An internal method and an unlisted operation are refused as unknown. Each component has its own store. Rules are not operations, so nothing can address them. In process, nothing stops host code from passing one component's store to another; the framework itself offers no such path |
| 2.2 One manifest; invalid component part or excess needs refused | shown | `crates/digitalrust-conformance/tests/components.rs::an_invalid_component_part_is_refused_and_leaves_no_routes`; `crates/digitalrust-axum/tests/policy_inquiry.rs::a_manifest_without_a_version_is_refused_and_has_no_routes`; `crates/digitalrust-codecs/src/manifest.rs::tests::refuses_an_invalid_component_part` | Refused: no version, no id, level T1, specification 3.1, an operation the component lacks, unknown fields, a bad level. Nothing is registered |
| 2.3 Install and remove while others serve; list with version and state | shown | `crates/digitalrust-axum/tests/policy_inquiry.rs::components_come_and_go_while_the_others_serve`; `crates/digitalrust-axum/src/lib.rs:228` | A request held in flight finishes across three install and remove cycles. `GET /components` lists version and state. The only state is `serving`, because a removed component is no longer listed |
| 2.4 Flow follows action keys, to a public operation of another component | shown | `crates/digitalrust-conformance/tests/components.rs::an_action_key_leads_to_a_public_operation_of_another_component`; `crates/digitalrust-runtime/src/dispatcher.rs:352` | The key is chosen by action and controller. Another action finds no key. A key to a non-public name reaches nothing. Policy Inquiry reaches its holder through the key `INQUIRE_HOLDER` |
| 2.5 A key can stand for a physical service endpoint; the flow goes over the network | shown | `crates/digitalrust-axum/tests/between_machines.rs::a_decorated_key_reaches_a_component_in_another_process`; `crates/digitalrust-host/src/remote.rs` (`HttpNetwork`); `crates/digitalrust-codecs/src/json.rs::tests::every_answer_reads_back_as_its_ending` | Policy Inquiry's key `INQUIRE_HOLDER`, decorated `http`, reaches Customer Inquiry served by a second process (the test binary run again) over a real TCP socket. The answer is read back as its ending. Once that process is killed the flow answers `holder_unavailable`, never "not found". Limits: plain HTTP with no TLS or caller credential; a `Retry-After` from the far side is not carried back; a 404 from the far side counts as unreachable, so a key to a non-public name there fails as unavailable rather than as a failure |
| 2.6 Publish and subscribe by type; publisher does not know subscribers | shown | `crates/digitalrust-conformance/tests/dispatcher_events.rs::only_committed_events_reach_subscribers_and_the_outbox`; `crates/digitalrust-runtime/src/events.rs::tests::a_failing_subscriber_is_warned_about_and_others_still_receive` | A method stages an event with `Work::publish`; the bus delivers by type. A subscriber of another type receives nothing |
| 2.7 Delivered only if the request's changes were stored | shown | `crates/digitalrust-conformance/tests/dispatcher_events.rs::only_committed_events_reach_subscribers_and_the_outbox`; `crates/digitalrust-runtime/src/events.rs::tests::an_event_of_a_failed_request_reaches_no_subscriber`; `adapters/seaorm-sqlite/tests/events.rs::an_event_of_a_failed_request_reaches_no_subscriber` | Shown for a refused request, a busy store, and an injected SQLite write fault on the data table and on the outbox table |
| 2.8 A failing subscriber fails nobody else; the framework warns | shown | `crates/digitalrust-runtime/src/events.rs::tests::a_failing_subscriber_is_warned_about_and_others_still_receive` | Both an error and a panic are warned about. The third subscriber still receives |
| 2.9 An event can travel to another machine; receiver learns five things | shown | `crates/digitalrust-axum/tests/between_machines.rs::events_reach_another_process_once_each_and_repeats_survive_its_restart`; `crates/digitalrust-host/src/remote.rs` (`CloudEventsHttp`); `crates/digitalrust-axum/src/lib.rs` (`events`) | Events committed by a dispatcher request go from the outbox, through `relay`, as CloudEvents JSON over HTTP to `POST /events` in a second process. Its subscriber's copy equals the sent event in identifier, source, type, time and data. Event identifiers are now UUIDv7 (`crates/digitalrust-core/src/id.rs`). Shown between two processes on one machine, over TCP; not run on two hosts |
| 2.10 At least once, any order, repeats recognisable; acknowledgement means delivered; machine-readable description | shown | `crates/digitalrust-axum/tests/between_machines.rs::events_reach_another_process_once_each_and_repeats_survive_its_restart`; `crates/digitalrust-runtime/src/events.rs::tests::events_cross_machines_once_each_despite_faults`; `adapters/seaorm-sqlite/tests/events.rs::outbox_rows_survive_a_restart_and_are_relayed_once`; `crates/digitalrust-codecs/src/events.rs::tests::asyncapi_describes_each_declared_type`; `crates/digitalrust-axum/tests/between_machines.rs::the_event_description_is_served`; `crates/digitalrust-host/src/remote.rs::tests::a_key_written_after_a_torn_line_is_still_recognised` | Over HTTP, with a dropped send, a duplicate and a lost acknowledgement: every event arrives once, the dropped one after later ones, and both repeats are recognised by (source, identifier). The receiver answers 200 only after its subscribers ran and the event was recorded, so the acknowledgement means delivered. Its record of seen events is a synced file (`SeenFile`); after the receiver process is killed and started again, a resent event is still recognised as a repeat. The outbox survives a restart (SQLite). Redelivery is the host's relay loop, `digitalrust_host::remote::relay_every`, which resends every unacknowledged event on a timer; the test runs it and only waits. `GET /asyncapi.json` (`digitalrust_axum::event_description`) serves the AsyncAPI description: each event type as a whole CloudEvent, the envelope the receiver requires and its data, sent by `POST /events`. A crash between the subscribers and the record re-applies that one event (at least once); a torn last line in `SeenFile` is ended on open. Limits: no shipped host sends events between machines yet, so none spawns `relay_every`; `SeenFile` has no lock between processes |
| 2.11 Setting has name, type, default; wrong type refused at start | shown | `crates/digitalrust-runtime/src/configuration.rs::tests::a_wrong_type_refuses_start_and_the_listing_hides_the_secret`; `crates/digitalrust-runtime/src/configuration.rs::tests::a_misspelt_setting_refuses_start`; `crates/digitalrust-runtime/src/configuration.rs:89` | Every value and default is parsed when the registry loads. A registry exists only after a successful load, so a component cannot read an unchecked value. No test starts a whole component with a wrong value; the refusal is shown at the load step |
| 2.12 A secret never appears in logs, answers or reports | shown | `crates/digitalrust-runtime/src/configuration.rs::tests::a_secret_is_absent_from_every_formatted_output` | The listing, `Display`, `Debug` and errors hide it. No HTTP answer or report carries settings at all. No reference component declares a secret, so this is shown on test declarations only |
| 2.13 Access filter asked before the method; open and said to be so when unconfigured | shown | `crates/digitalrust-runtime/src/iam.rs::tests::open_until_a_permission_is_granted_then_only_its_holder_may_call`; `crates/digitalrust-axum/tests/policy_inquiry.rs::access_is_open_until_a_permission_is_granted`; `crates/digitalrust-runtime/src/components.rs:327` | Two limits, both judged within the rule's words. (a) The HTTP caller header is trusted as sent (`crates/digitalrust-axum/src/lib.rs:384`). The rule leaves who holds a permission to the deployment, so it is met; but see rule 3.5 on the step 3 sheet. (b) Calls between components run as an anonymous caller (`components.rs:364`). The filter is still asked and still refuses, but a restricted owner cannot let one component in without letting every anonymous caller in. No test restricts a flow between components |
| 2.14 Cross-component relationship stores owner and identifier only; unreachable owner is a failure | shown | `crates/digitalrust-conformance/tests/components.rs::a_policy_stores_only_who_owns_its_holder_and_which_one_it_is`; `crates/digitalrust-axum/tests/policy_inquiry.rs::policy_inquiry_steps_1_to_7_over_http` (steps 2, 4, 5) | Both a removed owner and a busy owner give `holder_unavailable`, never "not found". Limits: the model does not know the two values form a relationship, so its multiplicity (1.4) is not checked by the model (`components.rs:432`). A holder its owner no longer has fails the request (open decision 11). Attaching and detaching are not built; the reference does not cover them |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1 Install and remove a second component; the first never stops | shown | `crates/digitalrust-axum/tests/policy_inquiry.rs::components_come_and_go_while_the_others_serve` | Requests in flight in either component finish |
| 2 A manifest with no version is refused | shown | `crates/digitalrust-axum/tests/policy_inquiry.rs::a_manifest_without_a_version_is_refused_and_has_no_routes` | Refused by the reader and by the manager. No route appears |
| 3 A key from one component to another's public operation; another action, another key or none | shown | `crates/digitalrust-conformance/tests/components.rs::an_action_key_leads_to_a_public_operation_of_another_component` | |
| 4 An event inside a failing request reaches no subscriber | shown | `crates/digitalrust-conformance/tests/dispatcher_events.rs::only_committed_events_reach_subscribers_and_the_outbox`; `adapters/seaorm-sqlite/tests/events.rs::an_event_of_a_failed_request_reaches_no_subscriber` | |
| 5 Event from one machine to a subscriber on another; a repeat is recognised | shown | `crates/digitalrust-axum/tests/between_machines.rs::events_reach_another_process_once_each_and_repeats_survive_its_restart` | Two processes over TCP on one host. Repeats are recognised before and after the receiver restarts. A run on two physical hosts needs only another address; it was not done |
| 6 Unconfigured: allowed and listed unrestricted. Granted to one caller, another is refused and the method did not run | shown | `crates/digitalrust-runtime/src/iam.rs::tests::open_until_a_permission_is_granted_then_only_its_holder_may_call`; `crates/digitalrust-axum/tests/policy_inquiry.rs::access_is_open_until_a_permission_is_granted` | The unit test counts method runs. The HTTP test shows 403 `not_allowed` and the listing. In the manager, the filter answers before `serve` (`components.rs:327`) |
| 7 Wrong type refuses start; listing hides the secret | shown | `crates/digitalrust-runtime/src/configuration.rs::tests::a_wrong_type_refuses_start_and_the_listing_hides_the_secret` | Shown at the settings load, see 2.11 |
| 8 Policy-inquiry scenario: owner and identifier stored, changes seen, removed owner is a failure | shown | `crates/digitalrust-axum/tests/policy_inquiry.rs::policy_inquiry_steps_1_to_7_over_http`; `crates/digitalrust-conformance/tests/components.rs::a_policy_stores_only_who_owns_its_holder_and_which_one_it_is` | |

## Shortcuts that affect conformance

- `crates/digitalrust-host/src/remote.rs`: calls and events between machines are plain HTTP, with no TLS and no caller credential; serve them only on a trusted network (2.5, 2.9).
- `crates/digitalrust-runtime/src/events.rs`: the in-process `Bus::receive` keeps seen events in memory; a receiver that must survive a restart uses `SeenFile` (2.10).
- `crates/digitalrust-host/src/files.rs` (`sync_parent`): a directory is synced on Unix only, so on Windows a power loss can lose a newly created `SeenFile` (2.10).
- `crates/digitalrust-runtime/src/components.rs:364`: flows between components run as an anonymous caller (2.13).
- `crates/digitalrust-axum/src/lib.rs:384`: the caller header is trusted as sent; serve only behind an authenticating proxy (2.13, and 3.5 on the step 3 sheet).
- `crates/digitalrust-runtime/src/iam.rs:29`: identities and grants are configured in code.
- `crates/digitalrust-runtime/src/components.rs:432`: no multiplicity check on a cross-component reference (2.14).
- `crates/digitalrust-conformance/src/policy_inquiry.rs:97`: a holder its owner no longer has fails the request (open decision 11).
- `crates/digitalrust-runtime/src/configuration.rs:88`: settings come only from pairs given in code.
- `crates/digitalrust-runtime/src/components.rs:402`: only specification 3.0 is accepted, by exact text.

## Verdict

**Compliant with step 2** on branch `fix/step2-10-step5-4` (PR #42). Every rule and reviewer check is shown, with the limits noted in their rows. On `main` before PR #42, 2.10 is only partly met (`review-pr30.md`).

| Row | Before | Now | Evidence |
|---|---|---|---|
| 2.5 | fails | shown | `crates/digitalrust-axum/tests/between_machines.rs::a_decorated_key_reaches_a_component_in_another_process` |
| 2.9 | fails | shown | `crates/digitalrust-axum/tests/between_machines.rs::events_reach_another_process_once_each_and_repeats_survive_its_restart` |
| 2.10 | not checked | shown | same test, including the receiver restart, with redelivery by `relay_every`; `the_event_description_is_served` |
| Check 5 | fails | shown | same test; two processes on one host |
