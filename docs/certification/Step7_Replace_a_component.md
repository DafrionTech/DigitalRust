# DigitalRust: certification sheet for step 7, "Replace a component"

**Re-reviewed 29 November 2026 at `234fc14`, independent of the fixes.**
**Framework:** DigitalRust, for Aphrodites 3.0.

This sheet is made by DigitalRust, not by Aphrodites. Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its format and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §13: rules 7.1 to 7.5 and reviewer checks 1 to 5. Check 2 runs the T3 scenario of `Aphrodites_3_Reference_Customer_Inquiry.md` §6.

**History.** The first review (28 November 2026, at `0fff8db`) found 7.2 failing. The agent that fixed 7.2 and checks 1 and 2 on `fix/step5-7` then judged those rows "shown" itself. This re-review was made by a reviewer who did not write the fixes. Every row was judged again from the rule text and the code. No verdict of the earlier texts was taken over.

**Commit.** The review branch was cut from `origin/main`, which on 29 November 2026 was at `ee7188f`, a descendant of `234fc14`. Between the two, none of the step 7 sources changed: `replacement.rs`, `components.rs`, `reporting.rs`, `configuration.rs`, `installation.rs`, `customer_inquiry.rs` and the three test files are identical. `change.rs` changed only in its L1 and L2 paths. Its L3 branch passes the same revision as before. The tests were run at `ee7188f`.

The reviewer changed no code. Each mutation below was made for one test run and then undone. The tree was clean afterwards.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 7 | Every row is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` (cargo 1.99.1, rustc 1.99.1), at `ee7188f` | Exit 0. 41 test suites, 202 passed, 0 failed, 0 ignored |
| `cargo test -p digitalrust-axum --test replace_component` | 7 passed |
| `cargo test -p digitalrust-axum --test policy_inquiry` | 4 passed |
| `cargo test -p digitalrust-conformance --test components` | 7 passed, among them `an_operator_replaces_a_component_while_the_others_serve` |

### Does a test notice when the code is broken?

Each line is one change to the code, run against `replace_component.rs` and the operator's test, then undone.

| Change to the code | Noticed by |
|---|---|
| The way-back check skipped (`replacement.rs:149`) | `a_replacement_that_does_not_fit_is_refused`, and the operator's test |
| The identifier check skipped (`replacement.rs:131`) | `a_replacement_that_does_not_fit_is_refused` |
| The version check skipped (`replacement.rs:137`) | `a_replacement_that_does_not_fit_is_refused`, and the operator's test |
| The check of the manifest brought skipped (`replacement.rs:143`) | `a_replacement_that_does_not_fit_is_refused` |
| The digest check skipped in `swap` only (`replacement.rs:128`) | Nothing. `installation.rs:87` refuses the same artifact first |
| The digest check skipped in `installation.rs:87` only | Nothing. `replacement.rs:128` refuses it |
| Both digest checks skipped | `a_new_component_that_does_not_match_its_digest_is_refused` |
| A failed start removes the old build | `customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http` |
| A failed start rebinds the meter to the new build | `customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http` |
| An L3 replacement moves the revision to `brings` (`change.rs:246-254`) | `customer_inquiry_t3_…`, `a_changed_setting_survives_a_replacement_with_its_revision` |
| A replacement resets `retry_after_seconds` to its default | `customer_inquiry_t3_…`, `a_changed_setting_survives_…`, and the operator's test |

The two digest checks guard each other. A test notices only when both are gone.

## Two ways to replace

DigitalRust has two ways to replace a component. Both go through `replacement::swap` (`crates/digitalrust-runtime/src/replacement.rs:115-168`).

- **The twin orders it.** An L3 package goes to `ChangeEngine::apply` (`crates/digitalrust-runtime/src/change.rs:246-254`). `replacement::replace` checks the package against the component in effect (`replacement.rs:82-109`) and calls `swap`. The host finds the new build through `crates/digitalrust-host/src/installation.rs`.
- **An operator does it at the framework.** The operator calls `ChangeEngine::replace_by_operator` (`change.rs:304-313`) with the new build's reference, digest and manifest digest, and the version it brings. It refuses while a change waits for a restart, then calls `swap`. The operator's way is a Rust call. It has no HTTP route and no command.

`swap` resolves the build, checks it (7.4), refuses a build with no way back, starts it, activates it, then rebinds the meter. `ComponentManager::replace` is `pub(crate)` (`crates/digitalrust-runtime/src/components.rs:203`). Its only caller is `replacement.rs:164`. The meter's only rebind is at `replacement.rs:166`.

**A third route skips all of this.** `ComponentManager::remove` (`components.rs:277`) and then `install_with` (`components.rs:167`) are public. Together they put another build of the same component in service with no digest check, no way-back check, and no rebind of the meter. The meter then keeps naming the removed build. This review does not count that route as a replacement. `install_with` refuses an identifier that is already installed (`components.rs:179`), so it cannot change the code of a running component. Between the two calls the component is out of service, so it is not "replaced while the others serve". The route belongs to step 2, where components come and go. The earlier claim that "no replacement skips these checks" is true only with this reading.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 7.1 Replaced while the others serve; an operator can do it at the framework, and the twin can order it | shown | Twin: `crates/digitalrust-axum/tests/replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http`, over `POST /components/customer-inquiry/changes`. Operator: `crates/digitalrust-conformance/tests/components.rs::an_operator_replaces_a_component_while_the_others_serve`. Policy Inquiry answers after the swap, and the old build still answers a caller that holds it. Look: the new build starts outside the manager's lock (`replacement.rs:161`). The swap writes one entry under the lock (`components.rs:213-221`), so the other components wait only for that write | "Keep serving" is shown only before and after the swap. No test sends requests during it. The twin's test has one component in its manager. The operator's way is a Rust call |
| 7.2 Keeps stored data, settings, rule contents and revision; on failure the previous version is active with all of these; no way back means refused before anything changes | shown | **Kept:** `swap` never writes the live settings or the revision (`replacement.rs:115-168`). The twin's L3 outcome carries the revision in effect (`change.rs:254`). Tests: `replace_component.rs::a_changed_setting_survives_a_replacement_with_its_revision` (setting 30, `revision-4`); the T3 test, step 3, answer body with customer `0000000042`; the operator's test (same customer, setting 30, `revision-4`). Resetting the setting or moving the revision is noticed (table above). **Failure:** the old entry is replaced only after the new build started (`replacement.rs:161-165`). The T3 test, step 5: `failed`, 1.0.1 active, its build digest in the lifecycle report, the customer still found, setting 30. Removing the old build or rebinding the meter on failure is noticed. **No way back:** refused before the start (`replacement.rs:149-154`). Test: `a_replacement_that_does_not_fit_is_refused` (that build's start is `unreachable!`), and in the operator's test 1.0.0 stays. Skipping the check is noticed | Five limits. (1) "No way back" means the `keeps_layout` flag that the host states when it registers a build (`installation.rs:45-60`). Nothing checks the flag against the build. (2) The new build keeps the store and the live settings only because the host's `Start` closure gives it the same ones. `Start` takes no arguments (`replacement.rs:24`), so the framework cannot make it do so. The tests wire it. No host in `crates/digitalrust-host` wires a replacement yet. (3) Rule contents: Customer Inquiry has no rule, so no test shows them. Shown by look only: rules live in the same `LiveSettings`, which `swap` does not touch. (4) A start that panics, instead of returning an error, is not caught (`replacement.rs:161`). The old build stays active, because the manager was not touched yet. But no `failed` outcome or report is made, and no test covers it. (5) The version a replacement left running is not kept: after a restart the host starts its configured build, and a resent L3 package answers `applied` from its first outcome. |
| 7.3 The order is a change package: new component by reference and digest, the manifest in effect and the one brought, expects and brings versions, revision left as it is | shown | `crates/digitalrust-codecs/src/package.rs:261-270` reads `content.package.reference`, `digest` and `brings_binding`. `binding` is checked against the manifest in effect (`replacement.rs:92`). `expects` is the version in effect (`replacement.rs:95`). `brings` is the new build's version (`replacement.rs:137`). The L3 outcome keeps the revision in effect (`change.rs:254`). Tests: `the_pinned_l3_example_is_authentic_and_its_artifact_unresolvable`; in `a_replacement_that_does_not_fit_is_refused`, a package that expects `0.9.0`, one with another version and one with another manifest are refused | The pinned example's reference `example://…` cannot be resolved. DigitalRust takes only `artifact:<file name>` (`installation.rs:76-83`) |
| 7.4 Before activation: the one named, same component identifier, the promised version, a valid binding; otherwise refused | shown | Digest: `replacement.rs:128` and `installation.rs:86-89`, test `a_new_component_that_does_not_match_its_digest_is_refused`. Identifier, version, manifest brought: `replacement.rs:131-145`, test `a_replacement_that_does_not_fit_is_refused`, which notices each check skipped. Binding: `replacement.rs:146-148`, by look | "Valid binding" means the manifest reader kept the binding (`crates/digitalrust-codecs/src/manifest.rs:51-53`). No test sends a build with no valid binding. The two digest checks guard each other: skipping one is not noticed. The rule names "the package", so it applies to the twin's way. The operator's way makes the same checks, but its test's resolver states the digest it is asked for (`components.rs` test, `build: r.digest.clone()`), so the digest check is empty there |
| 7.5 Code in a running component changes in no other way | shown | No dynamic loading: no `libloading`, `dlopen`, `wasmtime` or `wasmer` anywhere. `Command::new` appears only in two tests, which start test processes (`crates/digitalrust-axum/tests/between_machines.rs`, `crates/digitalrust-host/tests/shutdown.rs`). Rule content (step 6) is data over declared terms (`crates/digitalrust-runtime/src/rule_change.rs:1-17`). The only code swap of a running component is `ComponentManager::replace`, reached only through `swap` | `remove` then `install_with` takes a component out of service and puts one in, so it does not change a running component (see "Two ways to replace"). Builds are linked into the host, so a replacement can start only code the host was built with (`installation.rs:8`) |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. A version that fails to start: the previous version is active and its data is unchanged | shown | `replace_component.rs::customer_inquiry_t3_replaces_1_0_0_by_1_0_1_over_http`, step 5 (lines 357-399). The change is `failed` with HTTP 500. 1.0.1 stays active, its build digest stays in the lifecycle report, the setting stays 30, and helper `found` asserts outcome `ok`, `value.id` `0000000042` and `lastName` `Lovelace` | The failing build returns an error (`customer_inquiry::failing_start`). A panicking start is not covered (7.2, limit 4). "Data unchanged" is shown by one customer |
| 2. The T3 scenario of the customer-inquiry reference | shown | Same test. Step 1 (L1 to 30, revision 3 → 4): lines 307-319. Step 2 (1.0.1 active; lifecycle `build` is the artifact digest, `binding` the new manifest digest, revision 4): lines 321-345. Step 3 (`found`, by the answer body): line 348. Step 4 (HTTP 503, `Retry-After: 30`): lines 350-355. Step 5 (`failed`, old build active): lines 357-391. The reports are `applied`, `applied`, `failed`, the second of class L3: lines 393-399 | Step 4 does not read the body, but `Retry-After` is given only for the `contention` outcome (`crates/digitalrust-conformance/src/customer_inquiry.rs:207`). Recorded: the scenario runs at level C. The manifests are lowered to level C (`manifest_json`), because the framework states level C (`components.rs:25`). The published manifest needs T3 and would be refused (`components.rs:409`). `policy_inquiry.rs::components_come_and_go_while_the_others_serve` removes and installs components. It is step 2 evidence, not evidence for this check |
| 3. A new component that does not match its digest is refused | shown | `replace_component.rs::a_new_component_that_does_not_match_its_digest_is_refused`. Noticed when both digest checks are skipped | Version and binding stay as they were. Either digest check alone refuses it |
| 4. Replace one of two instances; each reports its own build | shown | `replace_component.rs::replacing_one_of_two_instances_leaves_the_other_its_build` | The two instances are in different deployments (`lab-1`, `lab-2`), each with its own manager, store, meter and engine. A manager holds one instance per identifier (`components.rs:179`), so this is the only way DigitalRust runs two. The two share only the artifact directory, so the test could hardly fail |
| 5. Change a setting, then replace: the setting keeps its value, the revision is the same | shown | `replace_component.rs::a_changed_setting_survives_a_replacement_with_its_revision` | Resetting the setting or moving the revision is noticed. The next L1 package is checked against the new manifest's digest, from the same revision |

## Scope notes

- **In process, not supervised.** The implementation spec's first design is a supervised process with an external store, writes paused during cutover, and a journalled activation (§5, row 7). What is built is a build linked into the host, started in its process (`replacement.rs:14`, `installation.rs:8`). Aphrodites 7.1 to 7.5 do not ask for a process. So this does not fail a rule. But a new build that crashes after activation takes the whole host down, the old build with it. Nothing journals the activation.
- **When the replacement ends.** 7.2 says "if it fails at any point". DigitalRust's replacement ends at activation. A build that starts and then fails on its first requests is not rolled back. Aphrodites §14 leaves a service's health out on purpose.
- **The old manifest's control.** After a replacement, the engine still checks packages against the `control` of the old manifest (`replacement.rs:13`). If 1.0.1 allowed other settings than 1.0.0, step 5 check 5 would use the wrong list. In the tests both lists are the same.
- **The operator's way leaves no record.** It makes no change report and writes nothing to the `ChangeStore`. The twin learns of it only from the lifecycle reports of the rebound meter.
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
| `crates/digitalrust-runtime/src/change.rs:286` | A refusal or a replacement the store could not keep is remembered in memory only | Only then is a resent L3 package after a restart stopped by `expects` alone |

## Verdict

**Compliant with step 7** at `234fc14`, by a review independent of the fixes. Every rule and every reviewer check is shown. The T3 scenario runs at level C, as recorded under check 2.

The re-review found no code defect that fails a rule. It found these gaps. None is needed for the verdict:

- a start that panics makes no `failed` outcome or report (`replacement.rs:161`; 7.2);
- `remove` then `install_with` puts another build in service with none of the step 7 checks, and the meter keeps naming the removed build (`components.rs:167`, `:277`; see "Two ways to replace");
- no test sends a new build with no valid binding (7.4);
- the operator's test cannot notice a broken digest check, because its resolver states the digest it is asked for (7.4);
- no test sends requests to another component during the swap (7.1);
- no test shows rule contents kept, because Customer Inquiry has no rule (7.2).

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** Replacement still runs in process, with builds linked in, and a panic at start is still not caught ([#34](https://github.com/DafrionTech/DigitalRust/issues/34)). The scenario runs with manifests lowered to level C, so it is prototype evidence for T3, not T3. See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
