# DigitalRust: certification sheet for step 3, "Identify"

**Made by DigitalRust.** Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). It has none for step 3. This sheet follows the step 1 sheet's format and verdict rules. Its rows come from `Aphrodites_3_Specification.md` §9: rules 3.1 to 3.6 and reviewer checks 1 to 3. The target is from `docs/DigitalRust_Implementation_Specification.md` §5, row 3.

**Re-reviewed 29 November 2026 at `234fc14`, independent of the fixes.** The reviewer did not write the code for 3.2 or 3.5 and judged every row again from the rule text and the code. No earlier verdict was taken over. The tests were run on branch `review/step3`, cut from `origin/main` at `ee7188f`. Between `234fc14` and `ee7188f` no file this step depends on changed, except `crates/digitalrust-axum/src/lib.rs`, which only gained `event_description` (step 2).

- **First review:** 28 November 2026, commit `0fff8db` (branch `cert/step2-3`). Rows 3.2 and 3.5 were then changed on branch `fix/step3-identity` and judged "shown" by the agent that wrote the fix.
- **Framework:** DigitalRust, which states level C (`crates/digitalrust-runtime/src/components.rs:25`)
- **Reviewer role:** read and run only. No code was changed. The reviewer broke the code on purpose for a while to see whether the tests notice. Every such change was reverted (see "Experiments").

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 3 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` at `ee7188f` | 234 passed, 0 failed, 0 ignored. Every test this sheet cites is in that run and passes |
| `cargo test -p xtask` | 2 passed |

The manifest used is the worked example `Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json`, set to level C with `control` left out, as §9 asks. The reviewer read the manifest reader (`crates/digitalrust-codecs/src/manifest.rs`), the component manager and access filter (`crates/digitalrust-runtime/src/components.rs`, `iam.rs`), the host assembly (`crates/digitalrust-host/src/assembly.rs`), `xtask/`, the HTTP adapter (`crates/digitalrust-axum/src/lib.rs`) and the HTTP client (`crates/digitalrust-client-http`).

## Experiments

Each change was made, the tests named were run, and the change was reverted with `git checkout`.

| Change | Tests run | Noticed? |
|---|---|---|
| `assembly::build_digest` returns the digest of a fixed text instead of the running executable | `digitalrust-host` lib tests | **No.** `states_the_manifest_digest_and_the_build_digest` writes whatever `build_digest()` returns into the binding and passes the same value back, so it checks only the form `sha256:` + 64 characters |
| `assembly::install` no longer compares the binding's `build_digest` with `build` | `xtask` tests | Yes: `the_build_step_writes_the_digest_of_the_built_file` fails on the tampered file |
| The access filter lets `Caller::Anonymous` through on a restricted component | workspace, then `--no-fail-fast` on axum, client-http, conformance, host | Only `digitalrust-runtime` `iam::tests::open_until_a_permission_is_granted_then_only_its_holder_may_call`. No HTTP test sends a request with no credential to a restricted component |
| A temporary probe of `Callers::caller` | — | `Callers::default().with("", "root")` and `Authorization: Bearer ` (empty token) gives `root`. `.with("t","alice").with("t","bob")` and token `t` gives `bob`. `bearer t` (lower case) is refused |

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 3.1 The binding names twin, metamodel and version, model revision, model element; it does not repeat the model | shown | `crates/digitalrust-codecs/src/manifest.rs::tests::reads_the_valid_examples_and_their_binding`; `crates/digitalrust-codecs/src/manifest.rs::tests::an_invalid_binding_leaves_the_component_unbound`; `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is` | The reader allows only the schema's binding fields (`crates/digitalrust-codecs/src/manifest.rs:70-85`), so a binding that adds `operations` or controllers is invalid. The model revision is kept as one text |
| 3.2 The generator writes the binding; the build adds the build digest; nothing about one deployment is in the manifest | **not checked** (was "shown") | Build half: `xtask/tests/bind.rs::the_build_step_writes_the_digest_of_the_built_file`; `xtask/tests/bind.rs::a_manifest_without_a_binding_is_not_bound` | **Build half shown.** `cargo xtask bind <manifest.json> <built-file>` (`xtask/src/main.rs:33-45`) writes the SHA-256 of the built file into `binding.build_digest`; the test checks the written value against the file. What it digests is the host executable, so every component linked into one executable gets the same digest, and a change to any of them changes it. Shared libraries and data files beside the executable are not covered. The step is not part of `cargo build` and nothing in CI or the README runs it: a host must run it by hand after each build. **Last sentence shown:** the reader allows no deployment field; the deployment is the `deployment` setting. **Generator half not checked:** the rule says the generator writes the binding (G6). The repository has no generator; the bindings in use are the pinned, hand-written examples. The previous text called the row "shown" while saying this half was not judged, which the verdict rules do not allow. The install check against the running build is not part of 3.2; see 3.3 for why it is a problem, and 3.4 for what its test misses |
| 3.3 Missing or invalid binding: runs unbound, says so, reports nothing, never guesses | **fails** (was "shown") | `crates/digitalrust-host/src/assembly.rs:31-36`; `xtask/tests/bind.rs::the_build_step_writes_the_digest_of_the_built_file` (last assertion); for the parts that hold: `crates/digitalrust-axum/tests/identify.rs::without_a_model_revision_it_runs_unbound`; `crates/digitalrust-conformance/tests/identify.rs::an_unbound_component_serves_and_warns`; `crates/digitalrust-conformance/tests/report.rs::an_unbound_component_reports_nothing` | The rule ends "This is a warning, not a refusal". `assembly::install`, the install the host is told to use for real digests, refuses the component (`NotInstalled::Invalid`) when the binding's `build_digest` is not the running build, and the test asserts that refusal. A binding that names another build is not a valid binding for the running build, so by the rule the component should run unbound with a warning. The reader is inconsistent too: a `build_digest` of the wrong form makes the binding invalid and the component runs unbound (`manifest.rs:196`), while a well-formed one that does not match is refused. The parts that hold: a missing model revision or any other invalid binding gives `bound: false`, `binding: null`, one warning, and no meter. To close: install unbound with a warning on a mismatch, or have the owner rule that a mismatched build digest is outside 3.3 |
| 3.4 An instance states component, version, build digest, manifest digest, deployment and instance | shown | `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is`; `crates/digitalrust-host/src/assembly.rs::tests::states_the_manifest_digest_and_the_build_digest` | `GET /components/{id}/identity` gives all six. The manifest digest is over the RFC 8785 form and the test shows it follows the content. The build digest is whatever the host passes to `assembly::install`; `assembly::build_digest()` (`assembly.rs:14-16`) digests `current_exe()`, which is correct by reading, but no test notices if it digests something else (experiment 1). No shipped host or example calls `assembly::install`. Limits: `ComponentManager::install` and `install_with` state any digests given, empty ones for `install` (`components.rs:155`); the deployment is empty unless the `deployment` setting is given |
| 3.5 Identifiers are opaque; holding one grants no right | shown | `crates/digitalrust-axum/tests/identify.rs::identifiers_come_back_unchanged`; `crates/digitalrust-axum/src/lib.rs::tests::the_caller_comes_from_its_credential`; `crates/digitalrust-axum/tests/policy_inquiry.rs::access_is_open_until_a_permission_is_granted`; `crates/digitalrust-client-http/tests/filmology.rs::the_caller_is_proven_and_a_forbidden_call_is_not_allowed`; `crates/digitalrust-runtime/src/iam.rs::tests::open_until_a_permission_is_granted_then_only_its_holder_may_call` | **Opaque:** leading zeros, spaces, `#`, `%` and non-ASCII come back exactly. **No right from an identifier:** on the component route a caller is only what a configured bearer token proves (`lib.rs:455-472`). A bare name in `x-digitalrust-caller`, a permitted caller's name sent as a token, another scheme, or an unknown token gives 403; a host that adds no `Callers` refuses every token. No credential calls as `Anonymous`, which holds no grant, so the access filter refuses it on a restricted component (`iam.rs:60-71`); this is shown only by the `iam` unit test, not over HTTP (experiment 3). Component and instance identifiers in paths grant nothing: a change still needs a signed package (step 5). **Comparison:** the server keeps SHA-256 digests of the tokens and compares every entry with an OR of XORs, without stopping early. That is constant time in practice, not by guarantee (no `subtle` or `black_box`), and what is compared is a digest of the token, so a timing leak would not reveal the token. **Defects that do not break the rule:** `Callers::with` accepts an empty token, which `Bearer ` then matches, and a duplicate token, where the last caller wins silently (`lib.rs:448-450`, `471`); `Bearer` is matched case-sensitively (`lib.rs:462`), so a correct `bearer` credential is refused. Limits: static tokens, not OIDC; over plain HTTP the token needs TLS or a trusted network; the single-dispatcher `router` (`lib.rs:82`) and `POST /events` (`lib.rs:398`) have no caller check at all, which grants no right by identifier but is open to everyone |
| 3.6 A measure has a binding key; so does a changeable rule; a setting is known by its name | shown | `crates/digitalrust-codecs/src/manifest.rs::tests::reads_the_valid_examples_and_their_binding`; `crates/digitalrust-codecs/src/manifest.rs::tests::an_invalid_binding_leaves_the_component_unbound`; `crates/digitalrust-codecs/src/manifest.rs::tests::reads_control`; `crates/digitalrust-runtime/src/components.rs:123` | Four measures with keys are read. A key that does not match `^[a-z][a-z0-9_.-]*$` makes the binding invalid (`manifest.rs:209`). Rule keys are read from `control.rules`, which this step leaves out; they matter at step 6. Settings are declared and looked up by name |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1 Start with a manifest and ask what it is; the manifest gives model and revision | shown | `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is` | The digests in this test are given by hand. Real digests come from `assembly::install`, whose build digest test is weak (3.4) |
| 2 Two instances of one build: same component, build and manifest; different instance | shown | `crates/digitalrust-conformance/tests/identify.rs::two_instances_of_one_build_differ_only_in_instance` | Both instances run in one process and the build digest is given by hand, so "one build" holds by construction. Instance identifiers use process start time in nanoseconds plus a counter (`crates/digitalrust-core/src/id.rs:17`), not a UUID |
| 3 Remove the model revision: runs, shows unbound, reports nothing | shown | `crates/digitalrust-axum/tests/identify.rs::without_a_model_revision_it_runs_unbound`; `crates/digitalrust-conformance/tests/report.rs::an_unbound_component_reports_nothing` | |

## Shortcuts that affect conformance

- `crates/digitalrust-host/src/assembly.rs:31`: a binding that names another build is refused, not run unbound (3.3 fails).
- `xtask/`: the build digest is written by a step run by hand after `cargo build`, over the host executable only (3.2).
- `crates/digitalrust-axum/src/lib.rs` (`Callers`): static bearer tokens, not OIDC; empty and duplicate tokens accepted (3.5, no effect on the result).
- `crates/digitalrust-runtime/src/components.rs:154`: `install` without digests states empty digests (3.4).
- `crates/digitalrust-core/src/id.rs:17`: instance identifiers are not UUIDs (3.4, check 2).
- `crates/digitalrust-core/src/manifest.rs:108`: `control` is read beside the binding, not inside it. No effect at this step, which leaves `control` out.
- `crates/digitalrust-codecs/src/digest.rs:113`: the examples' proof is reproduced, not a real signature. No effect at this step.

## Verdict

**Not compliant with step 3: rule 3.3 fails.** A component whose binding names a build other than the running one is refused instead of running unbound with a warning. Rule 3.2 is not checked for its generator half (G6), so with 3.3 fixed the verdict would be "Not certified" until the generator gate is reviewed. Rules 3.1, 3.4, 3.5 and 3.6 and all three reviewer checks are shown.

| Row | Previous text | This review |
|---|---|---|
| 3.2 | shown | not checked: the build half is shown, the generator half (G6) is not, and a row with an unjudged half cannot be "shown" |
| 3.3 | shown | fails: `assembly::install` refuses a mismatched `build_digest`, where the rule asks for a warning, not a refusal |
| 3.4 | shown | shown, but its build digest test does not notice a `build_digest()` that digests the wrong file |
| 3.5 | shown | shown, with the defects named in its note and the anonymous case shown only by the `iam` unit test |

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** Rule 3.3 still fails: `assembly::install` refuses a mismatched build. The generator half of 3.2 waits for [#31](https://github.com/DafrionTech/DigitalRust/issues/31). The defects noted on 3.4 (the test compares the digest with itself) and 3.5 (empty and duplicate tokens accepted) are still there. See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
