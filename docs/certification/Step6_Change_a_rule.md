# DigitalRust: certification sheet for step 6, "Change a rule"

**Date:** 28 November 2026.
**Reviewed commit:** `0fff8db` (`origin/main`).
**Framework:** DigitalRust, for Aphrodites 3.0.

This sheet is made by DigitalRust, not by Aphrodites. Aphrodites publishes an official sheet only for step 1 (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`). This sheet follows its format and its verdict rules. Its rows come from `Aphrodites_3_Specification.md` §12: rules 6.1 to 6.3 and reviewer checks 1 to 4.

The reviewer changed no code.

## The verdict rules

| Verdict | When |
|---|---|
| Compliant with step 6 | Every row is shown |
| Not compliant | At least one row fails. The verdict names the rules |
| Not certified | No row fails, and at least one row was not checked |

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace` (cargo 1.88.0) | Exit 0. 37 test suites, 181 passed, 0 failed, 0 ignored |

The step 6 tests are in `crates/digitalrust-conformance/tests/rule_change.rs`. All three passed: `reviewer_checks_1_to_4`, `the_pinned_example_is_authentic_and_its_plain_text_content_is_refused` and `a_rule_the_manifest_does_not_list_is_refused`. The unit test `crates/digitalrust-codecs/src/package.rs::tests::reads_rule_content_and_refuses_what_is_not` also passed.

The test runs Filmology in memory. It sends L2 packages to the change engine directly, not over HTTP. It reads the result through the same running dispatcher.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 6.1 Rule content changes at any time, one rule at a time, with no restart and no new build | shown | `crates/digitalrust-conformance/tests/rule_change.rs::reviewer_checks_1_to_4`. The same `film` dispatcher answers before and after the change. `crates/digitalrust-codecs/src/package.rs:157-158`: an L2 package holds exactly one `rule` and its `content`. `crates/digitalrust-runtime/src/rule_change.rs:84-85`: the rule and the revision change under one lock | "At any time" has two limits. An L2 package is refused while an L1 change waits for a restart (`crates/digitalrust-runtime/src/change.rs:216`). Each applied change leaks a few hundred bytes (`crates/digitalrust-codecs/src/package.rs:173`, `:254`, `:258`). Memory grows with every change and is never freed. The rule's words are still met, because changes are approved by a person and are rare. No test sends an L2 package over HTTP. The HTTP handler is the same for every class (`crates/digitalrust-axum/src/lib.rs:272-290`) |
| 6.2 Travels and is checked like a setting change; moves the same revision; names the rule by binding key; carries no model identifiers; the manifest lists each changeable rule once, with key and model element | shown | Same engine path as L1: proof and approval (`crates/digitalrust-runtime/src/change.rs:124`), then component, manifest, expected revision, validity and class (`change.rs:194-227`), then the rule (`change.rs:229`). The rule must be in `control.rules` (`crates/digitalrust-runtime/src/rule_change.rs:64`): `rule_change.rs::a_rule_the_manifest_does_not_list_is_refused`. Replay answers the first outcome and the revision moves 1 → 2 → 3: `rule_change.rs::reviewer_checks_1_to_4`. The pinned example passes the five checks: `rule_change.rs::the_pinned_example_is_authentic_and_its_plain_text_content_is_refused`. The package names the rule by key only (`package.rs:158`). `manifest-filmology.json` lists `silent_era_color` once, with its key and element | No test alters an L2 package after approval or sends one with a stale revision. Those checks are shared code, shown under step 5. The manifest reader does not refuse a rule listed twice (`crates/digitalrust-codecs/src/manifest.rs:158-177`), and neither does the schema. The proof is the example HMAC, not the twin host's signature (shortcut below) |
| 6.3 New content stays within what the rule may read and change, or is refused; a new type, value or relationship is refused | shown | `rule_change.rs::reviewer_checks_1_to_4`, check 2: a write to `releaseDate.year`, a new value `rating`, an undeclared read of `director` and a wrong type are all refused, and the revision stays. Code: scope check (`rule_change.rs:78`) and model check (`rule_change.rs:80`, `rule_change.rs:95-150`) | The content form cannot name an entity type at all. It can only re-tune the declared rule: key, entity type, triggers, reads and may-change stay as declared |

## Reviewer checks

| Check | Result | Evidence | Note |
|---|---|---|---|
| 1. `silent_era_color` applies before 1935, not 1930. A movie created afterwards with release year 1932 gets the color | shown | `crates/digitalrust-conformance/tests/rule_change.rs::reviewer_checks_1_to_4`, lines 192-208 | A 1932 movie created before the change keeps no color |
| 2. Content that changes an entity the rule may not change is refused, and the old content stays | shown | Same test, lines 223-260 | Four kinds of bad content, each refused with its reason |
| 3. The earlier content again: the rule behaves as before | shown | Same test, lines 262-274 | The rule is equal to the declared `SILENT_ERA_COLOR` again. A 1932 movie gets no color, and a 1929 movie does |
| 4. The lifecycle report names the revision the change brought | shown | Same test, lines 210-217 and 271 | The change report also names class L2, `applied` and the revision |

## Scope notes

These points do not fail a row. A reader should know them.

- **When the rules are read.** Filmology takes `live.rules()` inside the rules hook (`crates/digitalrust-conformance/src/filmology_app.rs:112`). The hook runs inside the store transaction, after the method (`crates/digitalrust-runtime/src/dispatcher.rs:517`). So the snapshot is taken when the rules run, not when the request arrives. The dispatcher can run a method again (`dispatcher.rs:264`, and the loop at `dispatcher.rs:494`). Each run reads the rules again. So one request can evaluate two versions across runs. Only the last run is kept, and it uses one version. "Each request sees one rule version" is DigitalRust's own choice (implementation spec §5, row 6). Aphrodites leaves what happens to a request in progress out on purpose (§14). The comment at `filmology_app.rs:109-110` says "each request takes the rules once". That is true per run, not per request. No test changes a rule while a request runs.
- **Level.** The framework states level C (`crates/digitalrust-runtime/src/components.rs:25`). It refuses a component that needs a higher level (`components.rs:409`). The published Filmology manifest needs T2, so the test lowers it to C (`rule_change.rs:55-56`). The rules of step 6 work. The framework does not yet claim T2.
- **Assembly.** Only tests wire `LiveSettings::with_rules` and a change engine. No host in `crates/digitalrust-host` does it yet.
- **Content form.** Rule content is DigitalRust's own JSON (implementation spec §5, row 6). The pinned example's plain-text content is authentic and is refused as unreadable. Aphrodites allows this (§12, "Assumption").

## Shortcuts that affect conformance

Found by searching `shortcut:` in the modules step 6 uses.

| Where | Shortcut | Effect on step 6 |
|---|---|---|
| `crates/digitalrust-codecs/src/package.rs:173` | Rule content is leaked to get `'static` declarations | Memory grows with each applied L2 change. Meets 6.1 for rare, approved changes |
| `crates/digitalrust-codecs/src/package.rs:135` | The proof is an HMAC with a shared example key | 6.2 is checked "like a setting change", with the same stand-in proof. Aphrodites leaves the kind of signature open (open decision 1) |
| `crates/digitalrust-runtime/src/change.rs:74` | Seen packages are kept in memory | After a restart, a resent L2 package is stopped by `expects` alone. Still refused |
| `crates/digitalrust-runtime/src/dispatcher.rs:264` | A method with n calls runs n + 1 times | The rules are read once per run. See "When the rules are read" |
| `crates/digitalrust-runtime/src/rules.rs:107` | A read through a role takes the first entity | New content that reads through a to-many role reads only one entity. Filmology's rule reads a to-one role |

## Verdict

**Compliant with step 6**, at commit `0fff8db`. Every row is shown: rules 6.1, 6.2 and 6.3, and reviewer checks 1 to 4.

No row fails, and no row is unchecked.

These would make the evidence stronger. None is needed for the verdict:

- a test that sends an L2 package over HTTP;
- a test that alters an L2 package after approval, and one with a stale revision;
- refusing a manifest that lists a rule twice;
- making rule declarations owned, so that changes no longer leak memory.

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** The rule-change path was read again and its cited tests are present and pass. Each change still leaks a few hundred bytes. A compliant sheet here is not level T2: steps 2 to 5 are open. See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
