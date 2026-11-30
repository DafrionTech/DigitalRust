# DigitalRust: certification sheet for Aphrodites 3.0 step 5, "Change a setting"

**Made by DigitalRust, not by Aphrodites.** Aphrodites publishes an official sheet for step 1 only (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its structure and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §11: rules 5.1 to 5.7 and reviewer checks 1 to 5.

- **Date:** 2026-11-28
- **Reviewed commit:** `0fff8db` (origin/main)
- **Reviewer:** a reviewer agent. No code was changed.
- **Updated:** on branch `fix/step5-7`, from `2d16950`, by the agent that closed rule 5.4. Rows 5.4, 5.6 and check 5 and the verdict were updated with the new evidence; the other rows are the reviewer's.
- **Reviewed again:** 29 November 2026, independently (`review-pr30.md`, PR #41). It found 5.4 only partly met: a rule change (L2) was in effect before it was kept, `ChangeFile` did not sync its directory, and no engine restart ran over the file store. PR #42 (branch `fix/step2-10-step5-4`) closes all three; row 5.4 below is re-judged on that branch. 5.6 holds. The limit the review notes, that the version an L3 left running is not kept, is a step 7 limit and is listed under 7.2.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 5 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` (rustc 1.99.1) | Exit 0. 211 tests passed, 0 failed, 0 ignored, over 44 test binaries and doc-test runs |
| `cargo test --workspace` on `fix/step5-7` (rustc 1.99.1) | Exit 0. 186 passed, 0 failed, over 37 test binaries and doc-test runs |
| `cargo test --workspace` on `fix/step2-10-step5-4` at `a655beb` (rustc 1.99.1) | Exit 0. 198 passed, 0 failed, 0 ignored |
| `python3 -I crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/check_examples.py` | 18 checks, all `ok`, including the four known answers |

The tests that carry this sheet:

- `crates/digitalrust-conformance/tests/change.rs`: 15 passed. The change engine on the pinned packages, the T2 scenario at engine level, and restarts over a kept state.
- `crates/digitalrust-conformance/tests/rule_change.rs::a_changed_rule_is_in_effect_after_a_restart`: rule content and revision kept across a restart.
- `crates/digitalrust-host/src/files.rs::tests::a_kept_state_reads_back_as_saved`: the file-backed store `ChangeFile` reads back exactly what it saved, reports included.
- `crates/digitalrust-axum/tests/change_setting.rs`: 4 passed. The T2 scenario over HTTP.
- `crates/digitalrust-codecs` unit tests: 22 passed, among them `src/digest.rs::tests::known_answers` and `src/package.rs::tests::reads_the_l1_example_with_its_known_digests`.

Sources read: the specification §11 and §15 (open decision 1), the customer-inquiry reference §3 and §5, the schemas' README, `change-package.schema.json` and `evidence.schema.json`, and row 5 of §5 of `docs/DigitalRust_Implementation_Specification.md`.

## Scope

- **The proof is the example HMAC.** Every package checked carries the schemas' made-up proof, `example-hmac-sha256`, with the public key `aphrodites-example-key` (`crates/digitalrust-codecs/src/package.rs:134-138`). It is not a twin-host signature. Which signature, and how a component trusts the twin host's key, is open decision 1. Anyone who reads the README can make this proof.
- **No twin sends a package.** Packages come from the pinned examples, or are sealed in the test with `example_seal`. No twin host can send a change today.
- **Nothing in the shipped hosts builds a change engine.** `ChangeEngine::new` and `LiveSettings::new` are called only in tests. The HTTP route and its handler are in `digitalrust-axum`, wired in `change_setting.rs`.
- **Change reports are not delivered.** In the HTTP test they go to a list (`change_setting.rs:208-214`). The existing twin host takes only measures.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 5.1 A change is approved in the twin before it is sent; who proposes does not approve | not checked | `change.rs::a_package_without_approval_is_refused`; `crates/digitalrust-runtime/src/change.rs:170-190` | This rule binds the twin, not the component. A component can show only that it refuses a package with no approval, or whose approval does not fit its proof. That is shown. The package has no proposer field (`change-package.schema.json`), so no component can check that proposer and approver differ. Closing this row needs a twin. |
| 5.2 One package: component, manifest, expects, brings, settings, valid until, approval with digest, and the twin host's signature on the content | not checked | `crates/digitalrust-codecs/src/package.rs:22-107`; `package.rs::tests::reads_the_l1_example_with_its_known_digests`; `package.rs::tests::reads_every_example_and_refuses_what_is_not_a_package`; `digest.rs::tests::known_answers`; `digest.rs::tests::rfc8785_example` | Every field is read, and the package and approval digests match the known answers (RFC 8785, SHA-256). The proof is not a twin-host signature: it is the example HMAC (`package.rs:135`, `digest.rs:113`). So the last sentence of the rule is not met by what was tested. The class is read and checked (`change.rs::other_targets_and_classes_are_refused`). |
| 5.3 Five checks before applying; any fails or cannot be made, refused and nothing changes | not checked | `change.rs:170-190` (checks 1, 2), `change.rs:194-256` (checks 3 to 5); tests in `change.rs`: `a_package_with_an_altered_approver_is_refused`, `a_package_altered_after_approval_is_refused`, `other_targets_and_classes_are_refused`, `a_package_expecting_an_earlier_revision_is_refused`, `an_expired_package_is_refused`, `a_setting_the_manifest_does_not_list_is_refused`, `a_wrong_typed_value_is_refused_with_nothing_changed` | Checks 2 to 5 are shown, each with nothing changed. Check 1, "the proof shows that the content is the twin host's", is shown only for the example HMAC, whose key is public. It shows a proof can be checked, not that the content is the twin host's. The verifier is a parameter (`change.rs:27-28`), so a signature can be plugged in later. A proof of another kind than the manifest names is refused (`change.rs:177-182`). |
| 5.4 Whole or not at all, at most once; a restart setting takes effect at the next start and is pending until then | shown on Unix | `change.rs::a_setting_that_needs_a_restart_is_pending`; `change.rs::a_pending_change_takes_effect_at_the_next_start`; `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`; `change.rs::the_same_package_twice_is_applied_once`; `change.rs::a_change_that_cannot_be_kept_fails_with_nothing_changed`; `rule_change.rs::a_changed_rule_is_in_effect_after_a_restart`; `files.rs::tests::a_kept_state_reads_back_as_saved`; `rule_change.rs::a_rule_change_that_cannot_be_kept_was_never_in_effect`; `crates/digitalrust-axum/tests/change_setting.rs::an_applied_change_is_in_effect_after_a_restart_over_the_change_file`; `crates/digitalrust-runtime/src/change.rs` (`Kept`, `ChangeStore`, `ChangeEngine::new`, `restore`) | The engine keeps its state in a `ChangeStore` given at construction: the revision, the settings and rule contents the twin changed, the pending change, and every outcome. `ChangeEngine::new` puts it back in effect, then applies a pending change: settings written, revision moved to `brings`, the change kept as `applied`, and its `applied` report answered by `ChangeEngine::started` for the host to stage. A package resent after a restart answers its first outcome, report included, and moves nothing. A change is kept before it takes effect, rule changes included: `rule_change::candidate` only checks the new content, and the engine puts rules, settings and revision in effect together after the save. If the store cannot keep it, it is `failed`, and no request ran under it. `MemoryChangeStore` is in runtime; `digitalrust_host::files::ChangeFile` keeps it in a JSON file, replaced by rename and with its directory synced (not on Windows). Once the rename is done the save counts as made, even if the directory sync then fails, so a change a restart will read is never reported `failed`. An engine restart runs over `ChangeFile` as well as over `MemoryChangeStore`. Limit: on Windows, or when the directory sync fails, a power loss can bring the old kept state back, and an applied change is then applied a second time, so "at most once" holds only on Unix with the sync done. No shipped host wires an engine yet (see Scope). |
| 5.5 Reports applied, pending, refused or failed, with a reason; lifecycle names the revision; one revision; delivery is not proof | shown | `change.rs::t2_scenario` (applied report matches `evidence-change.json`; lifecycle names revision 1, 2, 3); `change.rs::a_package_altered_after_approval_is_refused` (refused, with reason, in wire form); `change.rs::a_setting_that_needs_a_restart_is_pending`; `crates/digitalrust-axum/tests/replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http` (failed); `change.rs:99-102` (one engine, so one revision, per component) | The settings and the rules share one `LiveSettings` revision (`configuration.rs:225-236`). A `failed` L1 step cannot happen once values are type-checked; `failed` is shown for L3. Bytes that are not a package get 400 and no change report (`crates/digitalrust-axum/src/lib.rs:144-147`); they name no change, so this reviewer does not count it against the rule. No change report was delivered to a host. |
| 5.6 A component that cannot reach the twin keeps working on its last approved state | shown | `crates/digitalrust-runtime/src/change.rs` module docs (the engine never reaches the twin host); `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome` | The engine and `LiveSettings` use no network, so no twin is reachable in any test. After a change and a restart, the component starts at the last approved revision and values (revision 3, `retry_after_seconds` 7), although it is configured at revision 1. Settings and rules hold across a restart; for the version an L3 replacement left running, see the limit under 7.2 on the step 7 sheet. |
| 5.7 Nothing a component does changes the approved model; a difference is reported, never written back | shown | `change.rs:10-12`; `change.rs:121-161` (the engine writes only `LiveSettings`); `change.rs::t2_scenario` step 5 (a stale package is refused with the difference as reason) | Shown by reading: no code path from the engine or the change route writes to the twin or to a manifest. |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. Run the T2 scenario of the customer-inquiry reference | shown | `crates/digitalrust-axum/tests/change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http`; `crates/digitalrust-conformance/tests/change.rs::t2_scenario` | All seven steps pass over HTTP: revision 1; applied 1 to 2; `Retry-After: 30`; the repeat answers `applied` and revision 2 stays; a stale package is refused; back to 5 at revision 3; `Retry-After: 5`. With the example HMAC, and packages sealed in the test, not sent by a twin. The change report gives the revision after the step, not "from 1"; that is the schema's form. |
| 2. Alter one field of an approved package. Refused | shown | `change.rs::a_package_altered_after_approval_is_refused` | Refused because the package digest no longer fits the approval. Nothing changed. |
| 3. Alter the approver's name. Refused | shown | `change.rs::a_package_with_an_altered_approver_is_refused` | Refused because the example proof no longer fits. A real signature would be checked the same way, but none was tested. |
| 4. A setting the manifest does not list. Refused | shown | `change.rs::a_setting_the_manifest_does_not_list_is_refused` | |
| 5. The same package twice. Applied once | shown | `change.rs::the_same_package_twice_is_applied_once`; `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`; `change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http` (step 4) | Within a run and across a restart (see 5.4). |

## Shortcuts that affect this step

Found by searching `shortcut:` in the change, package and digest code.

| Where | Limit | Effect on step 5 |
|---|---|---|
| `crates/digitalrust-codecs/src/package.rs:135` | The verifier is an HMAC with a shared key, not the twin host's signature | Rules 5.2 and 5.3 not checked |
| `crates/digitalrust-codecs/src/digest.rs:113` | The proof reproduces only the examples' proof | Same |
| `crates/digitalrust-runtime/src/change.rs`, in `apply` | A refusal or a replacement the store could not keep is remembered in memory only | After a restart such a resent package is checked again; `expects` stops it. Applied and pending changes are never in effect unkept |
| `crates/digitalrust-host/src/files.rs`, in `ChangeFile::save` | A failed directory sync after the rename is dropped, not reported | The save stands, which 5.4 needs; the operator is not told that a power loss could still bring the old state back |
| `crates/digitalrust-host/src/files.rs`, `sync_parent` | Directories are synced on Unix only | On Windows a power loss can bring the old kept state back, and an applied change can then be applied again (5.4) |
| `crates/digitalrust-runtime/src/replacement.rs:13` | Packages are checked against the original manifest's `control` | Matters after a step 7 replacement, not for step 5 alone |
| `crates/digitalrust-axum/src/lib.rs:384` | The caller header is trusted as sent | Not used by the change route; a package is trusted only through its proof |

Not a `shortcut:` comment, but it matters: `ChangeFile` writes the twin's setting values in plain JSON, so a secret setting the twin may change is on disk in clear.

## Verdict

**Not certified for step 5.** No rule fails. Rules 5.1, 5.2 and 5.3 are not checked; they wait for a twin and open decision 1.

| Row | Result | Why | What would close it |
|---|---|---|---|
| Rule 5.1 | not checked | It binds the twin; the package names no proposer | Run with a twin that approves, and show that a proposer cannot approve its own change. A component can show no more than it does now. |
| Rule 5.2 | not checked | The proof is the example HMAC, not the twin host's signature | Settle open decision 1, implement that signature as the verifier, and repeat the T2 run and checks 2 and 3 with packages the twin host signed. |
| Rule 5.3 | not checked | Check 1 is shown only with a public example key | Same as 5.2. |
