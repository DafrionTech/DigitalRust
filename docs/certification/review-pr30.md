# Independent review of PR #30, "Close the code gaps the certification sheets found"

- **Date:** 29 November 2026
- **Reviewed commit:** `234fc14` (`origin/main`, the merge of PR #30)
- **Reviewer role:** read and run only. No code and no certification sheet was changed.
- **Question:** the agents that wrote PR #30 also re-judged the sheets it touched. This review checks each row the PR claims to close against the rule text (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Specification.md`, `docs/Dionysus_UI_Kit_Specification.md`) and the code, not against the sheets' evidence column.

## What was run

| Command | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` | 194 passed, 0 failed, 0 ignored |
| `cargo test` in `clients/dionysus-ui-rune` | 57 passed, 0 failed (`reference_screenshots_are_stable` included) |
| `cargo tree --offline -i cc -e normal,build` and `-e features -i blake3`, four targets, in `clients/dionysus-ui-rune` | See DUK-01 |

Every test the sheets name exists and passes. Where a verdict below differs from a sheet, the reason is in the code, not a failing test.

## Summary

| Sheet | Row | Sheet says | This review |
|---|---|---|---|
| Step 2 | 2.5 | shown | **holds**, with one mapping bug (B1) |
| Step 2 | 2.9 | shown | **holds** (two processes, one host) |
| Step 2 | 2.10 | shown | **partly**: at-least-once needs a relay loop no host runs; AsyncAPI is produced but not served |
| Step 2 | Check 5 | shown | **holds** (two processes, one host) |
| Step 3 | 3.2 | shown | **holds** for the build half; generator half (G6) not judged, as the sheet says. Introduces a conflict with 3.3 (B4) |
| Step 3 | 3.5 | shown | **holds** on the component route; the events route takes any source (B5) |
| Step 5 | 5.4 | shown | **partly**: a rule change (L2) is in effect before it is kept |
| Step 5 | 5.6 | shown | **holds** for revision, settings and rules; the running version after an L3 is not kept |
| Step 7 | 7.2 | shown | **holds** on both replacement paths; the PR's "no replacement skips these checks" is overstated |
| Step 7 | Check 1 | shown | **holds** |
| Step 7 | Check 2 | shown | **holds at level C**, as the sheet records |
| DUK | DUK-01 | shown (Linux x86_64) | **partly**: `psm` assembly is not one of §1's permitted exceptions; MIT/Apache notices not checked |
| DUK | DUK-07 | shown | **holds** |
| DUK | Dionysus 2.6 | shown | **holds** |
| DUK | Scenario step 5 | shown | **holds**; the new create-through-update branch is untested |
| DUK | R3AKT 2 px field border (DUK-11 part) | holds | **partly**: a focused or invalid Select drops to a 1 pt edge |

**Partly** is not a verdict of its own. Under the sheets' rules (`README.md`) such a row **fails**: part of it is shown, part is not, and the rest of this review says which.

**Effect on the verdicts.** Step 2 and Step 5 are not compliant as the sheets now stand: 2.10 and 5.4 are partly met. Step 3 and Step 7 hold row by row. Step 3 carries the 3.2/3.3 conflict in B4, which the owner should settle before 0.1.0. The DUK verdict stays "Not compliant". DUK-01 should go back to an owner decision on `psm`.

## Step 2, "Operate" (§8)

### 2.5 A key can stand for a physical service endpoint; the flow goes over the network: holds

- A decorated call goes to the network connected under that decorator (`crates/digitalrust-runtime/src/components.rs:351-360`).
- `HttpNetwork` posts it to `/components/{c}/operations/{op}` and reads the answer with `decode_ending` (`crates/digitalrust-host/src/remote.rs:65-80`, `crates/digitalrust-codecs/src/json.rs:99-127`).
- The test runs a real second OS process (the test binary started again) over TCP on 127.0.0.1. It checks found, `not_found`, and `holder_unavailable` once the peer is killed (`crates/digitalrust-axum/tests/between_machines.rs:120-152`).
- Limits:
  - Only the test sets the decorator (`between_machines.rs:128-131`). The reference key has `decorator: ""` (`crates/digitalrust-conformance/src/policy_inquiry.rs:58`).
  - B1: every remote 404 becomes "unreachable".

### 2.9 An event can travel to another machine; the receiver learns five things: holds

- `from_cloudevent` requires id, source, type and time, and reads data (`crates/digitalrust-codecs/src/events.rs:39-77`).
- The test compares whole `Event` values against the events that were sent (`between_machines.rs:254`, `PartialEq` over all five fields in `crates/digitalrust-core/src/event.rs:10-19`). A codec that dropped a field would fail it.
- Limit: two processes on one host, not two hosts. This review accepts that.

### 2.10 At least once, any order, repeats recognisable, acknowledgement means delivered, machine-readable description: partly

What holds:

- **Any order** is tested: the dropped first event arrives last (`between_machines.rs:252`).
- **Repeats are recognised** by `[source, id]` (`remote.rs:131`), before and after the receiver restarts (`between_machines.rs:255-271`).
- **The acknowledgement** is sent only after the subscribers ran and the seen record was fsynced (`remote.rs:137-141`, `crates/digitalrust-axum/src/lib.rs:395-405`). That is stronger than the rule asks.

What is missing:

- **At least once needs redelivery, and nothing redelivers.** `relay` (`crates/digitalrust-runtime/src/events.rs:109-118`) marks a row sent only after an acknowledgement. But only tests call it (`between_machines.rs:247`, `:268`; `crates/digitalrust-host/tests/twin_host.rs`). The "retry" in the test is the test calling `relay` three times. A framework that ships no relay loop leaves at-least-once to every integrator.
- **The machine-readable description is not served.** `asyncapi()` (`crates/digitalrust-codecs/src/events.rs:80`) has no caller outside its unit test (`:262`). It describes `data` only, not the CloudEvents envelope or the `POST /events` binding.
- **`SeenFile` durability** (`remote.rs:115-142`) has three gaps:
  - The parent directory is not fsynced after the file is created.
  - A crash between a key and its newline glues the next key onto it.
  - There is no lock between processes.

  The first two re-apply an event, which at-least-once allows. They are listed because the sheet says the record "survives a restart".

To close: run `relay` on a loop in the host or in the axum adapter (or document it as the integrator's duty and judge the rule on that). Serve the AsyncAPI document beside `/openapi.json`.

### Check 5 Event from one machine to a subscriber on another; a repeat is recognised: holds

`between_machines.rs:254-271`: same five fields, the repeat recognised, and still recognised after the receiver restarts. Two processes on loopback.

## Step 3, "Identify" (§9)

### 3.2 The generator writes the binding; the build adds the build digest; nothing about one deployment is in the manifest: holds (build half)

- `cargo xtask bind` digests the built file and writes `binding.build_digest` (`xtask/src/main.rs:38-42`).
- The host digests its running executable with the same function (`crates/digitalrust-host/src/assembly.rs:15`, `crates/digitalrust-codecs/src/digest.rs:121-125`). Both give `sha256:` plus lower-case hex. The reader checks the pattern (`crates/digitalrust-codecs/src/manifest.rs:125`).
- The manifest stays a separate file, so the digest does not depend on itself (`xtask/src/main.rs:3-4`).
- The generator half (G6) waits for the generator gate. The sheet says so, and that is fair.
- Weak points that do not fail the rule:
  - `xtask/tests/bind.rs:59` passes the digest by hand; it never launches the bound binary.
  - A `strip`, signing step or re-link after `bind` breaks the match, and nothing documents this.
- Enforcement is not part of 3.2, but it is where the PR's new refusal sits. See B4.

### 3.5 Identifiers are opaque; holding one grants no right: holds on the component route

- Any request with `x-digitalrust-caller` is refused, whatever its case (`crates/digitalrust-axum/src/lib.rs:436`).
- Without a `Callers` layer, the token list is empty (`:323`):
  - a bare name gets 403;
  - no credential is anonymous;
  - any bearer token gets 403.

  So the original failure is closed even on a server that forgot the layer.
- The token check compares fixed-length SHA-256 digests over every entry, with no early return (`:444-451`).
- Tests: `crates/digitalrust-axum/tests/policy_inquiry.rs:356-364`, `crates/digitalrust-client-http/tests/filmology.rs:387-394`.
- Limit: `POST /events` takes any sender, and `source` is whatever it writes (B5). There, naming a source's identifier is enough to publish as that source. The step 2 sheet already says to serve that route on a trusted network only. It should be named on this row too.

## Step 5, "Change a setting" (§11)

### 5.4 Whole or not at all, at most once; a restart setting takes effect at the next start and is pending until then: partly

What holds:

- **L1 (settings).** The next state is built on a copy, kept (`crates/digitalrust-runtime/src/change.rs:278`), and only then put in effect (`:287-288`). A failed save gives `failed` with nothing changed (test `crates/digitalrust-conformance/tests/change.rs:428`). After a crash between the save and the effect, `restore` (`change.rs:176-189`) puts the kept state in effect, so at most once holds.
- **Pending.** A pending change is kept before `live.replace` (`change.rs:190-207`). Until the next start, packages are checked against the pending change (`:359`).

What fails:

- **L2 (rule content) takes effect before it is kept.** `allowed` calls `rule_change::apply`, which writes the rule and revision into the live state (`crates/digitalrust-runtime/src/rule_change.rs:101-102`). The save at `change.rs:278` comes after that.
  - If the save fails, the state is put back and the change is reported `failed` (`change.rs:279-283`). But requests that ran in between were served under the new rule. So the change took effect partly, not "not at all".
  - A crash in that window leaves no record, and the same package is applied again at the next start.
- **No engine restart is shown over the file store.** The restarts in the tests run over `MemoryChangeStore` (`tests/change.rs:365`, `:404`; `tests/rule_change.rs:195`). `ChangeFile` is tested only by reading back what it wrote (`crates/digitalrust-host/src/files.rs`).
- **`ChangeFile` can forget a write on power loss.** It fsyncs the temporary file and renames it, but does not fsync the directory (`files.rs:35-44`). After a power loss the old state can come back, and an applied L1 is then applied and reported again.
- No shipped host builds a `ChangeEngine`. The sheet says so.

To close:

- Make `rule_change::apply` return the candidate rules without writing them, and write them with the settings after the save.
- Fsync the directory in `ChangeFile`.
- Add one engine restart over `ChangeFile`.

### 5.6 A component that cannot reach the twin keeps working on its last approved state: holds

- The change engine, replacement and rule change use no network (`change.rs`, `replacement.rs`, `rule_change.rs`).
- Revision, settings and rule contents are put back at start (`change.rs:176-189`, `rule_change.rs:54-67`). Test: `tests/change.rs::a_package_resent_after_a_restart_answers_its_first_outcome`.
- Limit: `Kept` (`change.rs:78-89`) does not record which version an L3 replacement left running. After a restart the host starts its configured build, which may be the old one. A resent L3 package then answers `applied` from `done`. This belongs to the host's assembly more than to 5.6, but "last approved state" does not cover the version today.

## Step 7, "Replace a component" (§13)

### 7.2 Keeps stored data, settings, rule contents and revision; on failure the previous version is active; no way back means refused first: holds

- `replace_by_operator` (`change.rs:299-308`) and L3 packages share `replacement::swap`. That path makes the way-back check (`crates/digitalrust-runtime/src/replacement.rs:149`) before the start (`:161`).
- On any failure, `ComponentManager::replace` is never reached, so the old build and everything listed stay as they were. A panicking start unwinds before the swap too, so the old build stays active.
- `ComponentManager::replace` is `pub(crate)` (`crates/digitalrust-runtime/src/components.rs`).
- Limits:
  - **The PR's claim is overstated.** `remove` and `install_with` are still `pub` (`components.rs:277`, `:167`). An operator can remove a component and install another, skipping the way-back check and the meter rebind. That is "remove, then install" (step 2), not a replacement, so 7.2 holds by its words. The PR text and the sheet should not say that no replacement can skip the checks.
  - **A panic in `start` is not caught** (`replacement.rs:161`). No `failed` outcome or report is made. In axum the request is dropped (`crates/digitalrust-axum/src/lib.rs:153`).
  - **A failed save after an L3 is held in memory only** (`change.rs:285`). Across a restart, see 5.6.
  - No test carries rule contents across a replacement: customer-inquiry has no rules.
  - No test runs the operator's way with a failing start.

### Check 1 A version that fails to start; the previous one is active, its data unchanged: holds

`crates/digitalrust-axum/tests/replace_component.rs:357-391`:

- `failed` with "did not start";
- lifecycle and version stay 1.0.1;
- `found` asserts the body (outcome `ok`, `0000000042`, `Lovelace`);
- the setting stays 30.

### Check 2 The T3 scenario: holds at level C

Every step of `Aphrodites_3_Reference_Customer_Inquiry.md` §6 is asserted (`replace_component.rs:291-377`). Two body fields are asserted only indirectly:

- step 1's `applied` is checked through the reports list (`:395`);
- step 4 checks 503 and `Retry-After: 30`, but not the `contention` outcome in the body.

The manifests are lowered to level C (`replace_component.rs:40`), because the framework states level C. The sheet records this.

## Dionysus UI Kit

### DUK-01 Rust-native audit, exception list, licenses, pinned builds: partly

What holds:

- **Every native build is on the exception list.** On all four targets, `cc` is a build dependency of exactly the crates the list names:
  - Linux (x86_64 and aarch64): blake3, psm, stacker, wayland-backend;
  - Windows: blake3, psm, stacker;
  - Android: android-activity, blake3.

  No `*-sys`, ring, zstd, freetype, harfbuzz, cmake or bindgen is in any tree.
- **The C each exception could compile is switched off.** `wayland-backend` compiles C only with `log`, which is off. `android-activity` compiles C++ only with `game-activity`, and only `native-activity` is on. `stacker` compiles C on Windows only.
- **blake3 `pure` is in effect** for the normal and the build-dependency copy (`clients/dionysus-ui-rune/Cargo.toml:49-57`).
- The Rune revision and the toolchain are pinned.

What is missing:

- **`psm` assembles its stack switcher, and that is not a permitted exception.** §1 (`docs/Dionysus_UI_Kit_Specification.md:9`) permits only OS APIs, GPU drivers and shader languages. The project grants this one to itself, so the owner must accept it in writing or remove it. It comes through `stacker`, from `rune-taffy`.
- **Licenses are counted, not checked.** §1 (`:11`) asks to check MIT/Apache notices. There is no notices file.
- **Native code is found only through a `cc` build dependency** (`clients/dionysus-rune-spike/audit.py:26`). Prebuilt objects are missed, such as the Windows import library in `windows_x86_64_msvc`. That one is an OS API, so acceptable, but it is not listed.
- **Other targets are resolved, not built.** Windows, Android and aarch64 are resolved only; macOS is not audited at all, though Rune pulls `metal-backend` and `accesskit_macos`. The sheet limits its claim to Linux x86_64.

### DUK-07 and Dionysus 2.6 Relationship operations from either end: hold

- The new `ActorClient` rows have `near: Some("actor")` (`clients/dionysus-ui-rune/src/app.rs:139-140`). So `relate` (`app.rs:631-632`) calls `add_cast` and `remove_cast` on the chosen movie, with this actor. That matches `crates/digitalrust-conformance/src/filmology_app.rs:43-55`.
- Tests: `crates/digitalrust-client-core/src/view.rs` (`the_actors_appears_in_offers_what_the_movies_cast_offers`); the Rune `work_scenario_as_editor` step 6 (`src/tests.rs:353-359`), run in the Rune suite above.
- R5 is many-to-many, so no multiplicity limit applies.
- Small gap: nothing shows that attach leaves out movies already attached.

### Scenario step 5 The default poster: holds

- The generated `update_<type>` adds `role.value` fields only for the writable values of an owned to-one child (`crates/digitalrust-runtime/src/dispatcher.rs:144-152`, `:230-256`).
- `Model::set` still refuses read-only values and checks types. Identifiers are not values.
- Test: `crates/digitalrust-conformance/tests/filmology_dispatcher.rs::update_changes_the_poster_a_movie_owns`; the Rune scenario step 5.
- Issues in the new code:
  - An absent owned child is **created** by an update (`dispatcher.rs:250-254`). That is a new create-through-update path with no test. Filmology never reaches it, because R1 is exactly one.
  - A non-navigable owned role is offered in the schema but refused when used (`:244`).
  - The poster field starts empty (`clients/dionysus-ui-rune/src/app.rs:514-525`, a `shortcut:`). Text typed and then cleared is sent as `""`.

### R3AKT 2 px field border (DUK-11 part): partly

- 2 pt is a logical unit, equal to 2 CSS px at any scale. The ring is widened when the theme border is over 1 pt (`clients/dionysus-ui-rune/src/render.rs:156-159`).
- Rune-kit draws that ring only for a text input at rest and a closed Select at rest. A focused or invalid Select draws `outline(1.0, …)` instead (rune-kit `crates/rune-kit/src/overlays/select.rs:459-461` at `c8424ac`). So every relationship and date picker drops to a 1 pt edge when it has focus or is invalid.
- The test `r3akt_fields_have_a_2pt_edge` (`src/tests.rs:1229-1238`) checks the token value, not a rendered edge.

## Bugs and regressions in the PR #30 diff

| # | Where | What | Scenario |
|---|---|---|---|
| B1 | `crates/digitalrust-host/src/remote.rs:75-77` | Every remote 404 becomes `Unreachable` before the body is read. The server answers an unknown operation with 404 and a JSON body (`crates/digitalrust-axum/src/lib.rs:460`) | The peer runs a version without that operation. In process this is a refusal; remotely it is `holder_unavailable`, and callers retry something that will never succeed. The mapping is meant for an absent component (`remote.rs:63-64`), but the server answers that the same way: `offers(component, name)` is false for both, so both get 404 with the same body (`lib.rs:326`). The client cannot tell them apart, so decoding the body first would turn an absent component into a refusal. Fix: have the server answer an absent component differently from an unknown operation (another status, or a body that says which), then map only the absent component to unreachable |
| B2 | `crates/digitalrust-runtime/src/rule_change.rs:101-102` with `change.rs:278` | L2 is in effect before it is kept | See 5.4 |
| B3 | `crates/digitalrust-host/src/files.rs:35-44`; `remote.rs:115-142` | `ChangeFile` and `SeenFile` do not fsync the directory. A `SeenFile` key and its newline can be torn | A change or event applied twice after a power loss |
| B4 | `crates/digitalrust-host/src/assembly.rs:31-36` | `install` refuses a manifest whose binding names another build. Rule 3.3 says a missing or invalid binding "still runs… a warning, not a refusal" | A build re-linked or stripped after `bind` will not start, where 3.3 asks it to run unbound. Owner's call: either a mismatched digest counts as an invalid binding (run unbound, warn), or the sheet argues why refusing is right. Also, only tests call `assembly::install`. The replacement path takes its build digest from the artifact (`crates/digitalrust-host/src/installation.rs:86`) and never compares `binding.build_digest` |
| B5 | `crates/digitalrust-axum/src/lib.rs:394-406` | `POST /events` has no authentication, and the sender chooses `source` | Anyone who can reach the port publishes events as any component. Documented as trusted-network only (`remote.rs:31`) |
| B6 | `remote.rs:132-139`; `change.rs:234`, `:300` | Subscribers, fsync and a candidate's start run under a std `Mutex` on a Tokio worker | Workers stall for the length of a start. A subscriber or start closure that calls back into the same `SeenFile` or engine deadlocks |
| B7 | `crates/digitalrust-host/src/remote.rs` (`HttpNetwork`) | Remote calls send no credential, so they run as anonymous on the peer | Once the peer grants any permission on the target, every cross-process flow is `not_allowed`. Pairs with 3.5's token: nothing lets one host present a token to another |
| B8 | `crates/digitalrust-axum/src/lib.rs:442` | `strip_prefix("Bearer ")` is case-sensitive and allows exactly one space | `Authorization: bearer …` gets 403; RFC 6750 schemes are case-insensitive. Not a security hole |
| B9 | `crates/digitalrust-host/src/files.rs:61` | A report that fails to serialise is kept as `null` | The next start cannot load the file and refuses to start |
| B10 | `change.rs:177` | Kept settings always override the configured ones | An operator's later configuration edit to a twin-changed setting is silently ignored. This may be intended, since the twin owns the value, but it is not documented |

Checked and found sound:

- UUIDv7 in `crates/digitalrust-core/src/id.rs`. The version and variant bits are right, and IDs are monotonic within a process through `max(ms<<12, last+1)`. The creation-order part is in the merge commit `2d89d11` itself, not in either parent.
- The constant-time token check.
- `Callers` and `Http` do not print tokens in `Debug`.
- `Model::set` still guards the new poster update.

## Not checked

- No run on two physical hosts.
- No crash or power-loss injection: the durability findings come from reading the code.
- The screenshots were not looked at by eye.
- Whether Poster rules and events fire on a child update.
- Rune-kit's text input in focus. Only the Select's focus and invalid paths were read.

## Second look at `438af68`, 31 December 2026

An AI agent checked on main whether each fix is still present and tested. This is not an independent human certification. The tests named here ran in the suites of the [release evidence checklist](Release_evidence_checklist.md).

| Fix | Present | Test |
|---|---|---|
| 2.5 calls to another process | yes | `between_machines.rs::a_decorated_key_reaches_a_component_in_another_process` |
| 2.9, 2.10 events to another process, UUIDv7 | yes | `between_machines.rs::events_reach_another_process_once_each_and_repeats_survive_its_restart` |
| 3.2 `cargo xtask bind` | yes, build half only | `xtask/tests/bind.rs` |
| 3.5 callers by token | yes | `policy_inquiry.rs::access_is_open_until_a_permission_is_granted` |
| 5.4, 5.6 change engine and store | yes, `ChangeFile` reworked since | `change.rs`, `change_setting.rs` |
| 7.2 no unchecked replacement | yes | `components.rs::an_operator_replaces_a_component_while_the_others_serve` |
| Client: attach and detach from the actor | yes | `work_scenario_as_editor` |
| Client: poster changed through the update | yes | `filmology_dispatcher.rs::update_changes_the_poster_a_movie_owns` |
| Client: R3AKT 2 pt field edge | yes | `r3akt_fields_have_a_2pt_edge` |

| Bug | State at `438af68` |
|---|---|
| B1 remote 404 | An ending in a 404 is now kept. The other half is open: the server still answers an absent component like an unknown operation, so that case is no longer "unreachable" |
| B2 rule in effect before it is kept | Fixed: `rule_change.rs::a_rule_change_that_cannot_be_kept_was_never_in_effect` |
| B3 directory sync, torn lines | Fixed on Unix |
| B4 mismatched build refused | Open, owner decision |
| B5 events without authentication | Partly: checked when the host adds `Callers` |
| B6 blocking work on Tokio workers | HTTP handlers now run it on the blocking pool |
| B7 no credential on remote calls | Fixed: optional `with_token`. The token travels in clear, without TLS |
| B8 `Bearer` is case-sensitive | Open |
| B9 a report that fails to serialise is kept as `null` | Open |
| B10 kept settings override configuration | Unchanged |
