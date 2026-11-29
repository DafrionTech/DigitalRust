# DigitalRust: certification sheet for step 3, "Identify"

**Made by DigitalRust.** Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). It has none for step 3. This sheet follows the step 1 sheet's format and verdict rules. Its rows come from `Aphrodites_3_Specification.md` §9: rules 3.1 to 3.6 and reviewer checks 1 to 3. The target is from `docs/DigitalRust_Implementation_Specification.md` §5, row 3.

- **Date:** 28 November 2026
- **Reviewed commit:** `0fff8db` (branch `cert/step2-3`, cut from `origin/main`)
- **Framework:** DigitalRust, which states level C (`crates/digitalrust-runtime/src/components.rs:25`)
- **Reviewer role:** read and run only. No code was changed.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 3 | Every row of the table is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` | 181 passed, 0 failed, 0 ignored |
| `cargo test --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets` | 11 passed, 0 failed, 0 ignored |

The manifest used is the worked example `Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json`, set to level C with `control` left out, as §9 asks. The reviewer also read the manifest reader, the component manager, the host assembly and the HTTP adapter.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 3.1 The binding names twin, metamodel and version, model revision, model element; it does not repeat the model | shown | `crates/digitalrust-codecs/src/manifest.rs::tests::reads_the_valid_examples_and_their_binding`; `crates/digitalrust-codecs/src/manifest.rs::tests::an_invalid_binding_leaves_the_component_unbound`; `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is` | The reader accepts only the schema's binding fields (`crates/digitalrust-codecs/src/manifest.rs:70`). A binding that adds `operations` is treated as invalid. The model revision is kept as one text |
| 3.2 The generator writes the binding; the build adds the build digest; nothing about one deployment is in the manifest | **fails** | `crates/digitalrust-core/src/manifest.rs:59`; no generator, build script or tool in the repository | The binding's `build_digest` is only read from hand-written or example manifests. No DigitalRust build step digests the built component and writes it into the binding. The generator half is rule G6, which waits for the generator gate (implementation specification §6) and is not judged here. The last sentence is met: the reader allows no deployment field, and the deployment comes from a setting |
| 3.3 Missing or invalid binding: runs unbound, says so, reports nothing, never guesses | shown | `crates/digitalrust-axum/tests/identify.rs::without_a_model_revision_it_runs_unbound`; `crates/digitalrust-conformance/tests/identify.rs::an_unbound_component_serves_and_warns`; `crates/digitalrust-conformance/tests/report.rs::an_unbound_component_reports_nothing`; `crates/digitalrust-codecs/src/manifest.rs::tests::an_invalid_binding_leaves_the_component_unbound` | It serves, warns once, is listed `bound: false`, and its identity shows `binding: null`. A meter cannot be made for it. Policy Inquiry ships unbound on purpose (`crates/digitalrust-conformance/tests/identify.rs::policy_inquiry_is_unbound`) |
| 3.4 An instance states component, version, build digest, manifest digest, deployment and instance | shown | `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is`; `crates/digitalrust-host/src/assembly.rs::tests::states_the_manifest_digest_and_the_build_digest` | `GET /components/{id}/identity` gives all six. The host digests the running executable and the manifest's RFC 8785 form. Limit: `ComponentManager::install` states empty digests (`crates/digitalrust-runtime/src/components.rs:154`), so a host must install through `assembly::install` or `install_with`. The deployment is empty unless the `deployment` setting is given |
| 3.5 Identifiers are opaque; holding one grants no right | **fails** | `crates/digitalrust-axum/tests/identify.rs::identifiers_come_back_unchanged`; `crates/digitalrust-axum/src/lib.rs:384` | The opaque part is shown: leading zeros, spaces, `#`, `%` and non-ASCII come back exactly. The second part fails. The HTTP adapter takes the caller's name from the `x-digitalrust-caller` header as sent. Anyone who holds a permitted caller's name gets that caller's rights by sending it. The shortcut says to serve only behind an authenticating proxy, but the framework does not enforce that |
| 3.6 A measure has a binding key; so does a changeable rule; a setting is known by its name | shown | `crates/digitalrust-codecs/src/manifest.rs::tests::reads_the_valid_examples_and_their_binding`; `crates/digitalrust-codecs/src/manifest.rs::tests::an_invalid_binding_leaves_the_component_unbound`; `crates/digitalrust-codecs/src/manifest.rs::tests::reads_control`; `crates/digitalrust-runtime/src/components.rs:123` | Four measures with keys are read. A key that is not a binding key makes the binding invalid. Rule keys are read from `control.rules`, which this step leaves out; they matter at step 6. Settings are declared and looked up by name |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1 Start with a manifest and ask what it is; the manifest gives model and revision | shown | `crates/digitalrust-axum/tests/identify.rs::a_started_component_states_what_it_is` | The digests in this test are given by hand. The real digests are shown in `crates/digitalrust-host/src/assembly.rs::tests::states_the_manifest_digest_and_the_build_digest` |
| 2 Two instances of one build: same component, build and manifest; different instance | shown | `crates/digitalrust-conformance/tests/identify.rs::two_instances_of_one_build_differ_only_in_instance` | Both instances run in one process, and the build digest is given by hand, so "one build" holds by construction. The instance is fresh at each start (`components.rs:230`). Instance identifiers use process start time in nanoseconds plus a counter (`crates/digitalrust-core/src/id.rs:17`), not a UUID |
| 3 Remove the model revision: runs, shows unbound, reports nothing | shown | `crates/digitalrust-axum/tests/identify.rs::without_a_model_revision_it_runs_unbound`; `crates/digitalrust-conformance/tests/report.rs::an_unbound_component_reports_nothing` | |

## Shortcuts that affect conformance

- `crates/digitalrust-axum/src/lib.rs:384`: the caller header is trusted as sent. Causes 3.5 to fail.
- `crates/digitalrust-runtime/src/components.rs:154`: `install` without digests states empty digests (3.4).
- `crates/digitalrust-core/src/id.rs:17`: instance identifiers are not UUIDs (3.4, check 2).
- `crates/digitalrust-core/src/manifest.rs:108`: `control` is read beside the binding, not inside it. No effect at this step, which leaves `control` out.
- `crates/digitalrust-codecs/src/digest.rs:113`: the examples' proof is reproduced, not a real signature. No effect at this step.

## Verdict

**Not compliant with step 3.** Rules 3.2 and 3.5 fail. All three reviewer checks are shown.

| Row | Result | Why | What would close it |
|---|---|---|---|
| 3.2 | fails | No build step adds the build digest to the binding; it is hand-written | A build step (for example an `xtask`) that digests the built component without its manifest and writes `binding.build_digest`, with a test that checks the written value against the built artifact. The generator half closes with the generator gate (G6) |
| 3.5 | fails | Holding a caller's name grants that caller's rights over HTTP | Verify an authenticated identity (a token, or a principal set by a trusted layer the framework checks) instead of a bare header, and a test that a request naming a permitted caller without proof is refused |

If the owner rules that caller names are outside 3.5, that row becomes shown, and the verdict still stays "not compliant" because of 3.2.
