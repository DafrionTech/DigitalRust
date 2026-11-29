# DigitalRust: certification sheet for Aphrodites 3.0 step 5, "Change a setting"

**Made by DigitalRust, not by Aphrodites.** Aphrodites publishes an official sheet for step 1 only (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its structure and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §11: rules 5.1 to 5.7 and reviewer checks 1 to 5.

- **Date:** 2026-11-28
- **Reviewed commit:** `0fff8db` (origin/main)
- **Reviewer:** a reviewer agent. No code was changed.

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
| `python3 -I crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/check_examples.py` | 18 checks, all `ok`, including the four known answers |

The tests that carry this sheet:

- `crates/digitalrust-conformance/tests/change.rs`: 12 passed. The change engine on the pinned packages, and the T2 scenario at engine level.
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
| 5.4 Whole or not at all, at most once; a restart setting takes effect at the next start and is pending until then | **fails** | `change.rs::a_setting_that_needs_a_restart_is_pending`; `change.rs::the_same_package_twice_is_applied_once`; `crates/digitalrust-runtime/src/configuration.rs:257-264`; `change.rs:62-69`, `change.rs:146-152`; `change.rs:74` | While the process runs this holds: one write replaces revision and settings together, a repeat answers its first outcome, and a restart setting is held as `Pending` with nothing changed. But nothing makes a pending change take effect at the next start. The engine hands a `Pending` to "the host" (`change.rs:62-63`); no code in the workspace reads it, writes it to a settings source, or starts at its revision. At most once also holds only in memory: the record of done packages is lost on restart (`change.rs:74`), and the revision is not stored, so a host that starts again at its configured revision would take the same package again. |
| 5.5 Reports applied, pending, refused or failed, with a reason; lifecycle names the revision; one revision; delivery is not proof | shown | `change.rs::t2_scenario` (applied report matches `evidence-change.json`; lifecycle names revision 1, 2, 3); `change.rs::a_package_altered_after_approval_is_refused` (refused, with reason, in wire form); `change.rs::a_setting_that_needs_a_restart_is_pending`; `crates/digitalrust-axum/tests/replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http` (failed); `change.rs:99-102` (one engine, so one revision, per component) | The settings and the rules share one `LiveSettings` revision (`configuration.rs:225-236`). A `failed` L1 step cannot happen once values are type-checked; `failed` is shown for L3. Bytes that are not a package get 400 and no change report (`crates/digitalrust-axum/src/lib.rs:144-147`); they name no change, so this reviewer does not count it against the rule. No change report was delivered to a host. |
| 5.6 A component that cannot reach the twin keeps working on its last approved state | not checked | `crates/digitalrust-runtime/src/change.rs:10-12` (the engine never reaches the twin host) | Shown while the process runs, by structure: the engine and `LiveSettings` use no network. No test runs with the twin unreachable after a change. After a restart, the approved values and revision are gone: `LiveSettings` is in memory and starts from what the host configures. The rule does not mention restarts, so this reviewer does not call it a failure. |
| 5.7 Nothing a component does changes the approved model; a difference is reported, never written back | shown | `change.rs:10-12`; `change.rs:121-161` (the engine writes only `LiveSettings`); `change.rs::t2_scenario` step 5 (a stale package is refused with the difference as reason) | Shown by reading: no code path from the engine or the change route writes to the twin or to a manifest. |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. Run the T2 scenario of the customer-inquiry reference | shown | `crates/digitalrust-axum/tests/change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http`; `crates/digitalrust-conformance/tests/change.rs::t2_scenario` | All seven steps pass over HTTP: revision 1; applied 1 to 2; `Retry-After: 30`; the repeat answers `applied` and revision 2 stays; a stale package is refused; back to 5 at revision 3; `Retry-After: 5`. With the example HMAC, and packages sealed in the test, not sent by a twin. The change report gives the revision after the step, not "from 1"; that is the schema's form. |
| 2. Alter one field of an approved package. Refused | shown | `change.rs::a_package_altered_after_approval_is_refused` | Refused because the package digest no longer fits the approval. Nothing changed. |
| 3. Alter the approver's name. Refused | shown | `change.rs::a_package_with_an_altered_approver_is_refused` | Refused because the example proof no longer fits. A real signature would be checked the same way, but none was tested. |
| 4. A setting the manifest does not list. Refused | shown | `change.rs::a_setting_the_manifest_does_not_list_is_refused` | |
| 5. The same package twice. Applied once | shown | `change.rs::the_same_package_twice_is_applied_once`; `change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http` (step 4) | Within one process run (see 5.4). |

## Shortcuts that affect this step

Found by searching `shortcut:` in the change, package and digest code.

| Where | Limit | Effect on step 5 |
|---|---|---|
| `crates/digitalrust-codecs/src/package.rs:135` | The verifier is an HMAC with a shared key, not the twin host's signature | Rules 5.2 and 5.3 not checked |
| `crates/digitalrust-codecs/src/digest.rs:113` | The proof reproduces only the examples' proof | Same |
| `crates/digitalrust-runtime/src/change.rs:74` | Done packages are held in memory; a restart forgets them | Rule 5.4, at most once, holds only within a run |
| `crates/digitalrust-runtime/src/replacement.rs:13` | Packages are checked against the original manifest's `control` | Matters after a step 7 replacement, not for step 5 alone |
| `crates/digitalrust-axum/src/lib.rs:384` | The caller header is trusted as sent | Not used by the change route; a package is trusted only through its proof |

Not a `shortcut:` comment, but it matters: `LiveSettings` and its revision are in memory only, and no code consumes a `Pending` change.

## Verdict

**Not compliant with step 5. Failing rule: 5.4.**

| Row | Result | Why | What would close it |
|---|---|---|---|
| Rule 5.4 | fails | A setting that needs a restart never takes effect: no code applies a `Pending` change at the next start. At most once is lost on restart. | Store the revision, the approved settings, the done packages and any pending change. At start, apply the pending change and start at its `brings` revision, then report `applied`. Test it with a restart. |
| Rule 5.1 | not checked | It binds the twin; the package names no proposer | Run with a twin that approves, and show that a proposer cannot approve its own change. A component can show no more than it does now. |
| Rule 5.2 | not checked | The proof is the example HMAC, not the twin host's signature | Settle open decision 1, implement that signature as the verifier, and repeat the T2 run and checks 2 and 3 with packages the twin host signed. |
| Rule 5.3 | not checked | Check 1 is shown only with a public example key | Same as 5.2. |
| Rule 5.6 | not checked | Shown only within a run; the approved state is not kept across a restart | Run a change, make the twin unreachable, restart, and show that the last approved values and revision are in effect. This closes with the storage that 5.4 needs. |
