# DigitalRust: certification sheet for Aphrodites 3.0 step 5, "Change a setting"

**Made by DigitalRust, not by Aphrodites.** Aphrodites publishes an official sheet for step 1 only (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its structure and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §11: rules 5.1 to 5.7 and reviewer checks 1 to 5.

- **Re-reviewed 29 November 2026 at `ee7188f`, independent of the fixes.** `ee7188f` is origin/main on that day. The brief named `234fc14` (PR #30's merge), but that commit predates PR #42, whose fixes to 5.4 this review had to judge, so the review was made at the commit that contains them. Every row was judged again from the rule text and the code; no verdict of the earlier versions was taken over. No code was changed.
- **History:** first reviewed on 2026-11-28 at `0fff8db`; rows 5.4, 5.6 and check 5 then re-judged by the agent that wrote their fixes (`fix/step5-7`, then PR #42 after the review in `review-pr30.md`). This re-review replaces those judgements.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 5 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

All at `ee7188f`, rustc 1.99.1.

| Command | Result |
|---|---|
| `cargo test --workspace` | Exit 0. 225 passed, 0 failed, 0 ignored, over 53 test binaries and doc-test runs |
| `cargo test -p digitalrust-conformance --test change` | 15 passed |
| `cargo test -p digitalrust-conformance --test rule_change` | 5 passed |
| `cargo test -p digitalrust-axum --test change_setting` | 5 passed |
| `cargo test -p digitalrust-host --lib` | 7 passed, among them `files::tests::a_kept_state_reads_back_as_saved` |
| `cargo test -p digitalrust-codecs --lib` | 23 passed, among them `package::tests::reads_the_l1_example_with_its_known_digests` and `digest::tests::known_answers` |
| `python3 -I crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/check_examples.py` | All checks `ok`, including the four known answers |

### Does a test notice when the feature is broken?

Each experiment was made on the working tree, run, and reverted with `git checkout`; none is committed.

| Broken on purpose | Tests that noticed |
|---|---|
| `ChangeFile::save` writes the file in place (`std::fs::write`), with no temporary file, no file sync and no rename | **None.** All host and HTTP tests pass. The file store's atomicity is shown by reading only |
| `ChangeFile` writes no outcomes (`done` always empty) | `files::tests::a_kept_state_reads_back_as_saved`; `change_setting.rs::an_applied_change_is_in_effect_after_a_restart_over_the_change_file` |
| `ChangeEngine::restore` does not save after applying a pending change (`change.rs:208`) | `change.rs::a_pending_change_takes_effect_at_the_next_start` (the third start finds it pending again) |

Sources read: the specification §11 and §15 (open decision 1), the customer-inquiry reference §5, `crates/digitalrust-runtime/src/change.rs`, `configuration.rs`, `rule_change.rs`, `replacement.rs`, `crates/digitalrust-host/src/files.rs`, `crates/digitalrust-codecs/src/package.rs`, `crates/digitalrust-axum/src/lib.rs` (the change handler), and the tests named below.

## Scope

- **The proof is the example HMAC.** Every package checked carries the schemas' made-up proof, `example-hmac-sha256`, under the public key `aphrodites-example-key` (`crates/digitalrust-codecs/src/package.rs:17-19`, verifier at `package.rs:134-138`). It is not a twin-host signature. Which signature, and how a component trusts the twin host's key, is open decision 1. Anyone who reads the schemas' README can make this proof.
- **No twin sends a package.** Packages come from the pinned examples, or are sealed in the test with `example_seal`.
- **Nothing in the shipped hosts builds a change engine or a change file.** `ChangeEngine::new`, `LiveSettings::new` and `ChangeFile::new` are called only in tests. The HTTP change route and `change_handler` are in `digitalrust-axum` (`src/lib.rs:142-171`), wired only in `tests/change_setting.rs`.
- **Change reports are not delivered.** In the HTTP test they go to a list (`change_setting.rs:249-255`). The existing twin host takes only measures.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 5.1 A change is approved in the twin before it is sent; who proposes does not approve | not checked | `change.rs::a_package_without_approval_is_refused`; `crates/digitalrust-runtime/src/change.rs:321-342` (`authentic`) | Agreed with the earlier text. The rule binds the twin. A component can show only that it refuses a package with no approval, or whose approval its proof does not fit, and that is shown. The package has no proposer field (`change-package.schema.json`), so no component can check that proposer and approver differ. Closing the row needs a twin that approves. |
| 5.2 One package: component, manifest, expects, brings, settings, valid until, approval with digest, and the twin host's signature on the content | not checked | `crates/digitalrust-codecs/src/package.rs:22-107` (`read`); `package.rs::tests::reads_the_l1_example_with_its_known_digests`; `package.rs::tests::reads_every_example_and_refuses_what_is_not_a_package`; `digest.rs::tests::known_answers`; `digest.rs::tests::rfc8785_example`; `check_examples.py` | Agreed. Every field is read, unknown fields are refused, and the package and approval digests match the known answers (RFC 8785, SHA-256). The last part of the rule, the twin host's signature, is not met by anything tested: the only proof is the example HMAC (`package.rs:135`, `digest.rs:113`). It is not "fails", because the kind of signature is open decision 1, which §15 says is decided when a test reaches it, and no twin host can sign today. |
| 5.3 Five checks before applying; any fails or cannot be made, refused and nothing changes | not checked | `change.rs:321-342` (checks 1, 2), `change.rs:346-409` (checks 3 to 5 and value types); tests in `crates/digitalrust-conformance/tests/change.rs`: `a_package_with_an_altered_approver_is_refused`, `a_package_altered_after_approval_is_refused`, `a_package_without_approval_is_refused`, `other_targets_and_classes_are_refused`, `a_package_expecting_an_earlier_revision_is_refused`, `an_expired_package_is_refused`, `a_setting_the_manifest_does_not_list_is_refused`, `a_wrong_typed_value_is_refused_with_nothing_changed` | Agreed. Checks 2 to 5 are shown, each with revision and value unchanged (`Lab::unchanged`). Check 1, "the proof shows that the content is the twin host's", is shown only for the example HMAC, whose key is public: it shows that a proof is checked, not that the content is the twin host's. The verifier is a parameter (`change.rs:32-33`), so a signature can be plugged in later. A proof of another kind than the manifest names is refused (`change.rs:329-334`). A forged package does not take a real change ID (`change.rs::a_forged_package_cannot_take_the_change_id_of_a_real_one`). |
| 5.4 Whole or not at all, at most once; a restart setting takes effect at the next start and is pending until then | shown on Unix | Whole: `change.rs::a_setting_that_needs_a_restart_is_pending`; `change.rs::a_change_that_cannot_be_kept_fails_with_nothing_changed`; `rule_change.rs::a_rule_change_that_cannot_be_kept_was_never_in_effect`. At most once: `change.rs::the_same_package_twice_is_applied_once`; `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`; `change_setting.rs::an_applied_change_is_in_effect_after_a_restart_over_the_change_file`. Next start: `change.rs::a_pending_change_takes_effect_at_the_next_start`. File store: `files.rs::tests::a_kept_state_reads_back_as_saved`. Code: `change.rs:231-297` (`apply`), `change.rs:178-215` (`restore`), `crates/digitalrust-host/src/files.rs:35-66` | Shown, with weaker evidence than the earlier text claimed. **Whole:** in `apply` the new state is saved first (`change.rs:280`) and only then put in effect, revision, settings and rules under one write lock (`change.rs:288-294`); a failed save answers `failed` with the old state. A pending change keeps its live setting waiting with the restart one. That no request runs under an unsaved change is tested for an L2 only (the test store records the live state during the save); for an L1 it follows from the same code path, by reading. **Crash between save and effect:** the effect at a start is derived only from the kept state (`restore`), so a process that dies after the save comes back with the change in effect; one that dies before it comes back with the old state. The restart tests are exactly that situation (state saved, engine dropped, new engine over the same store). No test kills a process. What is lost in that window is the change report: it is never staged, and only a resend of the package brings it back (see 5.5). **At most once:** outcomes are kept by change ID and checked under the same lock as the save (`change.rs:238-241`), so a resend, before or after a restart, answers the first outcome and moves nothing. **Restart tests and persistence:** three restart tests use `MemoryChangeStore`, which outlives an engine but not a process; one (`an_applied_change_is_in_effect_after_a_restart_over_the_change_file`) restarts over `ChangeFile` on disk, for an applied change only. A pending change over `ChangeFile` is shown only by composing the memory-store pending test with the file round trip, which includes a pending change. **File atomicity:** `ChangeFile::save` writes `<file>.next`, syncs it, renames it over the old file and syncs the directory (Unix only). On a POSIX file system that is atomic and durable, by reading. No test can tell: an in-place, unsynced write passes every test (see the experiments above). A failed directory sync after the rename is dropped (`files.rs:44-47`), and Windows never syncs the directory (`files.rs:52-66`); in both cases a power loss can bring the old state back, after which a resent package would be applied again. **Restart setting:** the pending value is put in `LiveSettings` by `ChangeEngine::new`; a host must read restart settings from there after building the engine. No host does yet (see Scope). |
| 5.5 Reports applied, pending, refused or failed, with a reason; lifecycle names the revision; one revision; delivery is not proof | shown | `change.rs::t2_scenario` (applied report matches `evidence-change.json`; lifecycle names revision 1, 2, 3); `change.rs::a_package_altered_after_approval_is_refused` (refused with reason, in wire form); `change.rs::a_setting_that_needs_a_restart_is_pending`; `change.rs::a_change_that_cannot_be_kept_fails_with_nothing_changed` (failed with reason); `crates/digitalrust-axum/tests/replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http` (failed for L3); `change.rs:154-157`, `170-173` (one engine, so one revision, per component) | Agreed, with two notes. The earlier text said an L1 `failed` cannot happen; it can, when the change cannot be kept, and that is tested. Settings and rules share one `LiveSettings` revision (`configuration.rs:225-236`). Bytes that are not a package answer 400 with no report (`crates/digitalrust-axum/src/lib.rs:152-155`); they name no change, so this reviewer does not count them against the rule. A package that fails `ChangeEngine::authentic` answers 422 refused with no report either (`change_handler`, proposed 2026-12-07, owner approval pending): a forged package is not the twin host's change, so it gets no report in its name. Limit: a report exists only in the answer to `apply` or `started`. If the process dies after the save and before the host stages it, it is not made again at the next start; the lifecycle report then names the new revision, and a resent package answers the kept outcome. No change report was delivered to a host. |
| 5.6 A component that cannot reach the twin keeps working on its last approved state | shown | `change.rs:14-16` (module docs) and the engine's code, which uses no network; `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`; `rule_change.rs::a_changed_rule_is_in_effect_after_a_restart` | Agreed for what step 5 changes. No twin is reachable in any test. After changes and a restart, the component starts at the last approved revision and values (revision 3, `retry_after_seconds` 7), although it is configured at revision 1, and a changed rule is in effect again. Limit, for step 7: the engine does not keep which version an L3 replacement left running, so after a restart the host starts its configured build while a resent L3 package answers `applied` from its first outcome. |
| 5.7 Nothing a component does changes the approved model; a difference is reported, never written back | shown | `change.rs:14-16`; `change.rs:288-294` (the engine writes only `LiveSettings`); `change.rs::t2_scenario` step 5 (a stale package is refused with the difference as reason) | Agreed. Shown by reading: no code path from the engine, `ChangeFile` or the change route writes to the twin or to a manifest. |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. Run the T2 scenario of the customer-inquiry reference | shown | `crates/digitalrust-axum/tests/change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http`; `crates/digitalrust-conformance/tests/change.rs::t2_scenario` | Agreed. All seven steps of reference §5 pass over HTTP: revision 1; applied 1 to 2; `Retry-After: 30`; the repeat answers `applied` and revision 2 stays; a stale package is refused and revision 2 stays; back to 5 at revision 3; `Retry-After: 5`. With the example HMAC, and packages sealed in the test, not sent by a twin. The change report gives the revision after the step, not "from 1"; that is the evidence schema's form. |
| 2. Alter one field of an approved package. Refused | shown | `change.rs::a_package_altered_after_approval_is_refused` | Agreed. Refused because the package digest no longer fits the approval; nothing changed. |
| 3. Alter the approver's name. Refused | shown | `change.rs::a_package_with_an_altered_approver_is_refused` | Agreed. Refused because the example proof no longer fits. A real signature would be checked the same way, but none was tested. |
| 4. A setting the manifest does not list. Refused | shown | `change.rs::a_setting_the_manifest_does_not_list_is_refused` | Agreed. |
| 5. The same package twice. Applied once | shown | `change.rs::the_same_package_twice_is_applied_once`; `change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`; `change_setting.rs::customer_inquiry_t2_changes_the_retry_after_over_http` (step 4); `change_setting.rs::an_applied_change_is_in_effect_after_a_restart_over_the_change_file` | Shown within a run and across a restart, over memory and over the file store. The cross-restart guarantee holds only as far as the store is durable (see 5.4: Unix, directory sync succeeded). |

## Shortcuts that affect this step

Found by searching `shortcut:` in the change, package, digest, replacement and file code.

| Where | Limit | Effect on step 5 |
|---|---|---|
| `crates/digitalrust-codecs/src/package.rs:135` | The verifier is an HMAC with a shared key, not the twin host's signature | Rules 5.2 and 5.3 not checked |
| `crates/digitalrust-codecs/src/digest.rs:113` | The proof reproduces only the examples' proof | Same |
| `crates/digitalrust-runtime/src/change.rs:286` | A refusal or a replacement the store could not keep is remembered in memory only | After a restart such a resent package is checked again; `expects` stops it. Applied and pending changes are never in effect unkept |
| `crates/digitalrust-host/src/files.rs:46` | A failed directory sync after the rename is dropped, not reported | The save stands; the operator is not told that a power loss could still bring the old state back (5.4) |
| `crates/digitalrust-host/src/files.rs:53` | Directories are synced on Unix only | On Windows a power loss can bring the old kept state back, and an applied change can then be applied again (5.4) |
| `crates/digitalrust-codecs/src/package.rs:173` | Rule content is leaked to fit `'static` declarations | A few hundred bytes per authentic L2 change; not a step 5 rule |
| `crates/digitalrust-runtime/src/replacement.rs:13` | Packages are checked against the original manifest's `control` | Matters after a step 7 replacement, not for step 5 alone |

The earlier sheet listed a shortcut at `crates/digitalrust-axum/src/lib.rs:384`, "the caller header is trusted as sent". It no longer exists: a request carrying `x-digitalrust-caller` is now refused (`lib.rs:437-438`).

Not `shortcut:` comments, but they matter:
- `ChangeFile` writes the twin's setting values in plain JSON, so a secret setting the twin may change is on disk in clear.
- The doc of `Pending` (`crates/digitalrust-runtime/src/change.rs:67-68`) still says the host writes the pending values to its settings source and starts at `brings`. Since PR #42 `ChangeEngine::new` applies them itself; the doc is stale.

## Verdict

**Not certified for step 5.** No row fails. Rules 5.1, 5.2 and 5.3 are not checked; they wait for a twin and open decision 1. Rule 5.4 is shown, but its crash safety rests on reading `ChangeFile`, not on a test, and holds only on Unix with a successful directory sync.

| Row | Result | Why | What would close it |
|---|---|---|---|
| Rule 5.1 | not checked | It binds the twin; the package names no proposer | Run with a twin that approves, and show that a proposer cannot approve its own change. A component can show no more than it does now. |
| Rule 5.2 | not checked | The proof is the example HMAC, not the twin host's signature | Settle open decision 1, implement that signature as the verifier, and repeat the T2 run and checks 2 and 3 with packages the twin host signed. |
| Rule 5.3 | not checked | Check 1 is shown only with a public example key | Same as 5.2. |

Not needed for the verdict, but would make 5.4 stronger: a test that fails a `ChangeFile` save part way (for example a read-only directory, or a `.next` file left by a crash) and shows the old state still loads; a restart test over `ChangeFile` with a pending change; and a host that builds the engine over `ChangeFile` and reads its restart settings after it.

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** The evidence on 5.4 describes an older `ChangeFile`. It now appends one synced line per change, ignores a torn last line, and still reads the old format (`files.rs::a_torn_last_line_is_ignored_and_cut_by_the_next_append`, `change_setting.rs::a_change_file_in_the_old_format_still_loads`). Rules 5.1 to 5.3 still wait for the twin host's signature ([#33](https://github.com/DafrionTech/DigitalRust/issues/33)). See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
