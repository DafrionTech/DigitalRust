# DigitalRust: certification sheet for step 7, "Replace a component"

**Date:** 28 November 2026.
**Reviewed commit:** `0fff8db` (`origin/main`).
**Framework:** DigitalRust, for Aphrodites 3.0.

This sheet is made by DigitalRust, not by Aphrodites. Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its format and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §13: rules 7.1 to 7.5 and reviewer checks 1 to 5. Check 2 runs the T3 scenario of `Aphrodites_3_Reference_Customer_Inquiry.md` §6.

The reviewer changed no code.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 7 | Every row is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` (cargo 1.88.0) | Exit 0. 37 test suites, 181 passed, 0 failed, 0 ignored |

The step 7 tests passed:

- `crates/digitalrust-axum/tests/replace_component.rs`: all 7 tests;
- `crates/digitalrust-conformance/tests/components.rs::an_operator_replaces_a_component_while_the_others_serve`.

## Two ways to replace

DigitalRust has two ways to replace a component. The rules apply to both.

- **The twin orders it.** An L3 package goes to the change engine (`crates/digitalrust-runtime/src/change.rs:132`). The engine calls `crates/digitalrust-runtime/src/replacement.rs`. The host finds the new build through `crates/digitalrust-host/src/installation.rs`.
- **An operator does it at the framework.** The operator calls `ComponentManager::replace` (`crates/digitalrust-runtime/src/components.rs:203`). The test `components.rs::an_operator_replaces_a_component_while_the_others_serve` names this "rule 7.1 at the framework". This way makes none of the checks of the twin's way.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 7.1 Replaced while the others serve; an operator can do it at the framework, and the twin can order it | shown | Twin: `crates/digitalrust-axum/tests/replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http`, over `POST /components/customer-inquiry/changes`. Operator: `crates/digitalrust-conformance/tests/components.rs::an_operator_replaces_a_component_while_the_others_serve`. Policy Inquiry answers after the swap, and the old build still answers a caller that holds it. The swap is one entry written under a lock (`crates/digitalrust-runtime/src/components.rs:213-221`) | "Keep serving" is shown only before and after the swap. No test sends requests during it. The twin test has only one component in its manager. The operator's way is a Rust call. It has no HTTP route and no command |
| 7.2 Keeps stored data, settings, rule contents and revision; on failure the previous version is active with all of these; no way back means refused before anything changes | **fails** | Twin's way, shown: the new build starts over the old store and live settings; the revision stays 4 (`replace_component.rs::a_changed_setting_survives_a_replacement_with_its_revision`). A failed start leaves 1.0.1 active with setting 30 (`replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http`, step 5). A build that changes the layout is refused and never started (`replace_component.rs::a_replacement_that_does_not_fit_is_refused`, `crates/digitalrust-runtime/src/replacement.rs:136`). Operator's way, fails: `crates/digitalrust-runtime/src/components.rs:203-229` takes any component. It has no way-back check, and it keeps no data, settings, rules or revision by itself. The operator test builds a new store and seeds it again (`components.rs` test, line 311) | Fails for the operator's way, which 7.1 requires. After an operator replacement, the meter keeps the old identity (`components.rs:201`), so lifecycle reports name the old build. Two more limits, for the twin's way. "No way back" is the `keeps_layout` flag that the host states when it registers a build (`crates/digitalrust-host/src/installation.rs:45-60`). Nothing checks the flag. A start that panics, instead of returning an error, is not caught (`replacement.rs:148`). Then no `failed` report is made. No test covers it |
| 7.3 The order is a change package: new component by reference and digest, the manifest in effect and the one brought, expects and brings versions, revision left as it is | shown | `crates/digitalrust-codecs/src/package.rs:263-272` reads `content.package.reference`, `digest` and `brings_binding`. `binding` is checked against the manifest in effect (`replacement.rs:92`). `expects` is the version in effect (`replacement.rs:95`). The L3 outcome keeps the revision in effect (`change.rs:140`). Tests: `replace_component.rs::the_pinned_l3_example_is_authentic_and_its_artifact_unresolvable`, and in `a_replacement_that_does_not_fit_is_refused`, a package that expects `0.9.0` is refused | The pinned example's reference `example://…` cannot be resolved. DigitalRust takes only `artifact:<file name>` (`installation.rs:76-83`) |
| 7.4 Before activation: the one named, same component identifier, the promised version, a valid binding; otherwise refused | shown | Digest: `replacement.rs:115` and `installation.rs:86-89`, test `replace_component.rs::a_new_component_that_does_not_match_its_digest_is_refused`. Identifier, version and the manifest brought: `replacement.rs:118-132`, test `replace_component.rs::a_replacement_that_does_not_fit_is_refused`. Binding: `replacement.rs:133` | "Valid binding" means the manifest reader kept the binding (`crates/digitalrust-codecs/src/manifest.rs:52-53`). No test sends a new build with no valid binding. This rule names "the package", so it applies to the twin's way. The operator's way checks none of it: the operator test installs made-up digests `sha256:1` and `sha256:2` |
| 7.5 Code in a running component changes in no other way | shown | No dynamic loading anywhere (no `libloading`, `dlopen`, `wasmtime` or `Command::new` in `crates`). Rule content (step 6) is data: conditions and assignments over declared values (`crates/digitalrust-runtime/src/rule_change.rs:1-17`). The only code swaps are `ComponentManager::replace` (`components.rs:203`) and `remove` then `install_with` (`components.rs:277`, `:167`). Both replace a whole component | Both are replacements, so 7.5 holds by its words. Their gaps are counted under 7.2. Builds are linked into the host. A replacement can start only code the host was built with (`installation.rs:8`) |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. A version that fails to start: the previous version is active and its data is unchanged | **not checked** | `replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http`, step 5 (lines 342-377). The change is `failed`, 1.0.1 stays active, its build digest stays, and the setting stays 30 | The data part is not shown. The test checks only HTTP 200 for `inquire_customer`. `not_found` also answers 200 (`crates/digitalrust-axum/src/lib.rs:394`, `crates/digitalrust-conformance/src/customer_inquiry.rs:135`). The code makes it likely: the failed start never touches the store |
| 2. The T3 scenario of the customer-inquiry reference | **not checked** | Same test. Step 1 (L1 to 30, revision 3 → 4): lines 291-303. Step 2 (1.0.1 active; lifecycle `build`, `binding`, revision 4): lines 305-329. Step 4 (`Retry-After: 30`): lines 335-340. Step 5 (`failed`, old build active): lines 342-377 | Step 3 is not shown. It expects `found`, and the test checks only HTTP 200 (line 333). The manifests are lowered to level C (lines 35-42), because the framework states level C (`components.rs:25`). The published manifest needs T3 and would be refused (`components.rs:409`) |
| 3. A new component that does not match its digest is refused | shown | `replace_component.rs::a_new_component_that_does_not_match_its_digest_is_refused` | Version and binding stay as they were |
| 4. Replace one of two instances; each reports its own build | shown | `replace_component.rs::replacing_one_of_two_instances_leaves_the_other_its_build` | The two instances are in different deployments (`lab-1`, `lab-2`), each with its own manager and store |
| 5. Change a setting, then replace: the setting keeps its value, the revision is the same | shown | `replace_component.rs::a_changed_setting_survives_a_replacement_with_its_revision` | The next L1 package is checked against the new manifest's digest, from the same revision |

## Scope notes

- **In process, not supervised.** The implementation spec's first design is a supervised process with an external store, writes paused during cutover, and a journalled activation (§5, row 7). What is built is a build linked into the host, started in its process (`replacement.rs:14`, `installation.rs:8`). Aphrodites 7.1 to 7.5 do not ask for a process. So this does not fail a rule. But a new build that crashes after activation takes the whole host down, the old build with it. Nothing journals the activation.
- **When the replacement ends.** 7.2 says "if it fails at any point". DigitalRust's replacement ends at activation. A build that starts and then fails on its first requests is not rolled back.
- **The old manifest's control.** After a replacement, the engine still checks packages against the `control` of the old manifest (`replacement.rs:13`). If 1.0.1 allowed other settings than 1.0.0, step 5 check 5 would use the wrong list. In the tests both lists are the same.
- **Assembly.** Only tests wire `ChangeEngine::replacing` and `Installation`. No host in `crates/digitalrust-host` does it yet.

## Shortcuts that affect conformance

Found by searching `shortcut:` in the modules step 7 uses.

| Where | Shortcut | Effect on step 7 |
|---|---|---|
| `crates/digitalrust-runtime/src/replacement.rs:14` | A build is code linked into the host, started in its process | No process isolation, no journalled activation. See scope notes |
| `crates/digitalrust-host/src/installation.rs:8` | An artifact names registered code, not an executable | Only builds the host was compiled with can be started |
| `crates/digitalrust-runtime/src/replacement.rs:13` | The engine keeps the old manifest's `control` | Step 5 check 5 after a replacement uses the old list |
| `crates/digitalrust-runtime/src/components.rs:202` | Writes are not paused during cutover | Old and new builds share one store. The store serialises them |
| `crates/digitalrust-runtime/src/components.rs:154` | `install` states empty digests | An installed build with no digests cannot be checked against a package |
| `crates/digitalrust-codecs/src/package.rs:135` | The proof is an HMAC with a shared example key | Same stand-in proof as step 5 (open decision 1) |
| `crates/digitalrust-runtime/src/change.rs:74` | Seen packages are kept in memory | After a restart, a resent L3 package is stopped by `expects` alone |

## Verdict

**Not compliant with step 7**, at commit `0fff8db`. Rule **7.2** fails.

| Row | Result | Why | What would close it |
|---|---|---|---|
| 7.2 | fails | The operator's way (`ComponentManager::replace`, `components.rs:203`) has no way-back check and does not keep data, settings, rules and revision by itself. Its meter keeps the old identity | Give the operator the twin's path: the same checks, the same start over the old store and live settings, and the same fallback, for example a call that takes a build reference and digest without a twin approval. Or make `ComponentManager::replace` private to the replacement module. Test it on the same store |
| Check 1 | not checked | The data part rests on HTTP 200, which `not_found` also answers | Assert that the answer body holds customer `0000000042` after the failed start |
| Check 2 | not checked | Step 3 (`found`) rests on HTTP 200 | Assert the body in step 3. Raise the framework's level, or record that the scenario runs at level C |

Rules 7.1, 7.3, 7.4 and 7.5, and checks 3, 4 and 5, are shown.

These would make the evidence stronger. None is needed for the verdict:

- a new build with no valid binding (7.4);
- requests to another component during the swap (7.1);
- a start that panics, reported as `failed` (7.2).
