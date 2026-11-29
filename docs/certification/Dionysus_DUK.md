# Dionysus client certification: DUK on Rune

- **Date:** 2026-11-28.
- **Reviewed commit:** `0fff8db317f3179bd55a57b42ef27852049be05c` (origin/main, "Merge pull request #28 from FreeTAKTeam/feat/step6-7").
- **Scope:** the Dionysus UI Kit (DUK) and its Rune client `clients/dionysus-ui-rune`, with the client crates `crates/digitalrust-client-{core,runtime,http}`.
- **Rules used:** DUK specification §1, §5, §9 and §10 (`docs/Dionysus_UI_Kit_Specification.md`); Dionysus 1.0 revision 2 and its Filmology client reference, revision 2.
- **Reviewer:** a reviewer only. No code was changed.

**Update, branch `fix/duk` (from `2d16950`).** Rows DUK-01, DUK-07, Dionysus 2.6, scenario step 5 and the R3AKT field border were fixed and are marked "Shown (fix/duk)" below with their tests. Commands rerun on the branch: `cargo test --workspace` (183 passed, 0 failed), `cargo clippy --workspace --all-targets -- -D warnings`, and in `clients/dionysus-ui-rune` `cargo test` (57 passed, 0 failed, `reference_screenshots_are_stable` included, two screenshots re-captured: `r3akt-light-populated-movie.png`, `dafrion-dark-aggregation.png`) and `cargo clippy --all-targets -- -D warnings`. The other rows are as reviewed.

This sheet is evidence. It is not a conformance claim. `EVIDENCE.md` was used as a lead. The tests it names were checked to exist, and they pass.

## The verdict rules

The same rules as the Aphrodites step 1 sheet (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`):

| Verdict | When |
|---|---|
| Compliant | Every row is shown |
| Not compliant | At least one row fails. The verdict names the rows |
| Not certified | No row fails, and at least one row was not checked |

## Commands run

| Command | Where | Result |
|---|---|---|
| `cargo test --workspace` | repo root | Pass. 181 tests, 0 failed, in 28 test binaries. The client crates: `digitalrust-client-core` 5, `digitalrust-client-http` 1 + 5 (`tests/filmology.rs`), `digitalrust-client-runtime` 11 (`tests/filmology.rs`) |
| `cargo test` | `clients/dionysus-ui-rune` | Pass. 56 tests, 0 failed: client 36, `dionysus-theme` 6, `dionysus-visualization` 13, `tests/visual.rs` 1 (`reference_screenshots_are_stable`). Build and run 1 min 39 s on a warm cargo cache. This matches `evidence/tests.txt` |
| `cargo clean` | `clients/dionysus-ui-rune` | Removed 5060 files, 7.1 GiB |
| `cargo tree --offline -i cc -e normal,build --target x86_64-unknown-linux-gnu` | `clients/dionysus-ui-rune` | `cc` is a build dependency of `blake3`, `psm`/`stacker` and `wayland-backend` (see DUK-01) |
| `find target/debug/build` for `.o` and `.a` files | `clients/dionysus-ui-rune`, before `cargo clean` | `blake3` built four assembly objects (SSE2, SSE4.1, AVX2, AVX-512). `psm` built `x86_64.o` and `libpsm_s.a` |
| Name scan of `Cargo.lock` for webview, wry, webkit, gtk, glib, cairo, v8, deno, quickjs, mlua, luau, rune-luau, skia | `clients/dionysus-ui-rune` | No match. `js-sys` and `wasm-bindgen` are in the lock, but not in the Linux x86_64 tree |
| Check that the 28 tests `EVIDENCE.md` cites exist | client, theme, visualization, runtime tests | All 28 found |

Not run: `bash evidence.sh` (it rewrites the committed screenshots), the AT-SPI probe, release builds, the windowed frame measure.

## The DUK certification matrix (§9)

| ID | Result | Evidence |
|---|---|---|
| DUK-01 Rust-native audit, exception list, licenses, pinned builds | **Shown (fix/duk)** for Linux x86_64. The client now has its own audit: `clients/dionysus-rune-spike/audit.sh ../dionysus-ui-rune` writes `clients/dionysus-ui-rune/evidence/audit/` (crates, trees, licenses, build scripts, and a new line naming every build script with a `cc` build dependency). `blake3`'s `pure` feature is on (`clients/dionysus-ui-rune/Cargo.toml`): after a clean build `target/debug/build` holds no blake3 object. The exception list (`EVIDENCE.md`, "DUK-01 dependency audit of this client"): `psm` assembles its stack switcher (through `stacker`, through `rune-taffy`); `stacker` compiles C on Windows only; `wayland-backend` only with its `log` feature, which is off; `android-activity` on Android. Licenses: permissive, plus MPL-2.0 `spellbook` and the repository's EPL-2.0. `PHASE0.md` carries a correction. Windows and Android are resolved, not built. Before the fix: **Fails** | The pins are in place: Rune `c8424ac7`, eight forks, rustc 1.99.1 (`Cargo.toml`, `PHASE0.md`). But the audit is wrong. `PHASE0.md` says "No `cc` crate anywhere: no C or C++ is compiled". Its own `evidence/audit/crates-x86_64-unknown-linux-gnu.txt` lists `cc 1.12.0`. On this build `blake3` and `psm` assemble native objects with the system C toolchain. They are not the rendering engine, but the exception list does not name them. The audit also covers the Phase 0 spike, not this client: the client adds axum, tokio and hyper, and its licenses were not audited |
| DUK-02 No WebView, JS runtime or non-Rust rendering engine | **Shown** for Linux x86_64 | My name scan of the client's `Cargo.lock` finds none. `tiny-skia` is a pure-Rust port (`PHASE0.md`). Windows and Android trees are resolved only, never built |
| DUK-03 Identical generation, G7 digest, overrides preserved | **Not checked** | No generator exists. No model digest is recorded anywhere in the client (no match for "digest"). The type table and the relationship offers are written by hand (`shortcut:` in `src/app.rs`, `ROLE_ACTIONS`) |
| DUK-04 No renderer dependency in controllers; one controller per view | **Shown** | `digitalrust-client-core` and `-runtime` depend only on `digitalrust-core` (their `Cargo.toml`). Test `views_emit_gestures_only` passes. Every `ViewDescriptor` names one `controller`. Caveat: `app.rs` lives in the same crate as the Rune renderer; the check that it never names Rune is a text scan |
| DUK-05 Delayed or faulted server, distinct outcomes, UI not blocked | **Shown** | Tests `a_slow_answer_leaves_the_client_usable`, `each_ending_looks_distinct`, `over_http_off_the_ui_thread`. Screenshots `pending.png`, `failure.png`, `not-found.png`, `not-allowed.png`, `unknown-operation.png`. Caveat: the delay is simulated at the transport |
| DUK-06 Filmology Editor and Reader; every allowed operation reachable; server rejects forbidden | **Fails** | Reader and the server's refusal are shown (test `reader_is_offered_no_change_and_the_server_refuses_a_delete`). But Editor on a server that restricts the component is offered no change until a call of it was allowed (`EVIDENCE.md`, rule 2.1). The scenario ran on an unrestricted server, not as an Editor with granted permissions. Also, `add_cast` and `remove_cast` were not offered from the actor's end (see DUK-07; fixed on `fix/duk`, the Editor part remains, out of scope: it needs a server answer Dionysus has not specified) |
| DUK-07 Inheritance, role identity, multiplicity, relationship operations | **Shown (fix/duk)**. `ROLE_ACTIONS` has `ActorClient` rows for `appearsIn`: attach is `add_cast`, detach `remove_cast`, each one request on the chosen movie. Tests: client-core `the_actors_appears_in_offers_what_the_movies_cast_offers`; Rune `work_scenario_as_editor` step 6 (detach and re-attach Film One from Actor One). Before the fix: **Fails** | Inheritance, roles and multiplicity are shown (test `following_m1s_relationships_shows_what_the_server_holds`, `movie.png`). Relationship operations fail from one end: an actor's `appearsIn` offers no attach or detach. `add_cast(movie, actor)` and `remove_cast(movie, actor)` (`crates/digitalrust-conformance/src/filmology_app.rs`) serve that end too, but `ROLE_ACTIONS` in `src/app.rs` has no `ActorClient` row. `EVIDENCE.md` says "no public operation does these from that end"; that is not so |
| DUK-08 Duplicate events, rereads, stale timestamps, pending mutation | **Shown** in process | Tests `two_clients_stay_current_by_events_taken_once`, `out_of_reach_marks_the_list_as_earlier_and_stays_usable`, `a_change_with_a_lost_answer_stays_waiting`, `an_out_of_order_answer_never_overwrites_newer_data`, runtime `a_late_answer_to_an_older_request_overwrites_nothing`. Caveat: the events come from a test device in `src/transport.rs`, not from Filmology. Over HTTP there are no events (see step 4) |
| DUK-09 Theme switching, no controller or semantics change | **Shown** | Test `switching_theme_changes_no_controller_or_semantics` |
| DUK-10 Keyboard and actual screen reader | **Not checked** | Keyboard is shown: tests `every_movie_widget_is_reached_by_tab_and_named`, `keyboard_walks_list_movie_director_and_back`, `keyboard_only_edit`. The AT-SPI tree is read by a probe (`evidence/atspi-tree-*.txt`). No person has run Orca, NVDA, Narrator, VoiceOver or TalkBack |
| DUK-11 Reviewed screenshot gallery; design review | **Not checked (fix/duk)**: the R3AKT border now holds, the rest needs a person and Yara. `render::kit` sets the kit's input elevation ring (`Elevation::with_input`) to the theme's border width when it is above 1 pt, so R3AKT fields have a 2 pt edge and the 1 pt themes are unchanged; test `r3akt_fields_have_a_2pt_edge`, screenshot `r3akt-light-populated-movie.png`. Before the fix: **Fails** | The gallery exists: 27 PNGs in `evidence/visual/`; `EVIDENCE.md` says 25 of them are compared by `tests/visual.rs`. No design review was done. A §5 rule fails: R3AKT asks for 2 px field borders; rune-kit draws a text input's edge as a 1 pt ring, so R3AKT fields have a 1 pt edge (`EVIDENCE.md`, `r3akt-light-populated-movie.png`). Yara (§5) is not built. Fonts, elevation, glow and icon sizes are not mapped. No motion recording exists |
| DUK-12 60 FPS at named resolution, hardware, workload; frame times, startup, RSS, size | **Not checked** | Only headless numbers: UI-thread CPU per frame on a virtual clock (`EVIDENCE.md`, Phase 6). That is not a present-to-present frame interval. The windowed measure failed to draw a frame. Raspberry Pi and Android are not measured |
| DUK-13 Headless scripted interaction, stable screenshot regression | **Shown** on one GPU | `reference_screenshots_are_stable` passes. `--script`, `--snap`, `--tree` run with no display. Caveat: only the Intel Arc GPU; the tolerance comes from the Phase 0 lavapipe measurement |
| DUK-14 Same controllers and descriptors on Rune and GPUI | **Not checked** | GPUI is not built (Phase 7) |
| DUK-15 Handwritten custom view survives regeneration | **Not checked** | No generator exists. The diagram view is handwritten, but nothing regenerates around it |

## Dionysus steps

DUK §9: step 1 uses Aphrodites step 1; step 2 needs access (Aphrodites step 2); step 3 needs Aphrodites step 1; step 4 needs Aphrodites step 2 events.

| Step | Result | Evidence |
|---|---|---|
| 1 Show | **Shown** | Filmology checks 1.a to 1.f: tests `following_m1s_relationships_shows_what_the_server_holds`, `a_slow_answer_leaves_the_client_usable`, `each_ending_looks_distinct`, `every_movie_widget_is_reached_by_tab_and_named`, `read_only_values_cannot_be_edited`; screenshots listed in DUK-05. Rules 1.1 to 1.8 are shown, with caveats: 1.1 views come from descriptors but the type table is by hand; 1.e answers are prepared at the transport. Rule 1.8's screen-reader labels are exposed (AT-SPI tree); a real screen reader is DUK-10 |
| 2 Work | **Fails** (rule 2.1 only, after fix/duk) | Scenario 1 to 20 in `work_scenario_as_editor`, checks 2.a and 2.b, reviewer checks 1 to 5: shown. Rule 2.1 fails for Editor on a restricted server (DUK-06). Rule 2.6 fails in two places: the actor's `appearsIn` offers no attach or detach (DUK-07); the default poster of scenario step 5 cannot be completed, because no public operation changes a poster (`crud` in `crates/digitalrust-runtime/src/dispatcher.rs` leaves compositions out of `update_`). **fix/duk:** both 2.6 places are fixed. The actor's `appearsIn` offers attach and detach (DUK-07). Scenario step 5: the generated `update_<type>` now takes `role.value` for the writable values of an owned to-one child and changes that child in place (`Controller::crud`, `crates/digitalrust-runtime/src/dispatcher.rs`; conformance test `update_changes_the_poster_a_movie_owns`); the Edit Form offers `primaryPoster.fileName` and one `update_movie` completes Film X's default poster (Rune `work_scenario_as_editor`, step 5). The Movie–Actor relationship (R5) is an association in the Filmology model, so it offers attach and detach, not *New…*: the server refuses creating an entity through an association (`Refusal::NotCreatable`). The owner's aggregation rule (select among all candidates, plus create new, from either end) is shown: tests `a_new_director_from_the_movie_form_is_selected_and_saved_with_the_movie`, `a_new_movie_from_a_directors_page_has_that_director`, `selecting_a_movie_from_a_directors_page_is_one_update`, `a_failed_candidate_list_is_shown_as_a_failure` |
| 3 Navigate | **Not checked** | Rules 3.1 to 3.5 are shown: tests `navigation_follows_action_keys_and_back_always_works`, `client_controllers_hold_no_business_rule` (a text scan). Check 3.a asks to remove the key from the model and generate again. No generator exists, so the key was removed from `keys()` by hand (test `removing_the_director_key_keeps_the_movie_view`). The regeneration part is not checked |
| 4 Stay current | **Fails** | Checks 4.a to 4.d are shown in process (DUK-08). Rule 4.1 fails over the real interface: there is no client event wire over HTTP. The HTTP client polls every 5 s (`shortcut:` in `src/app.rs`). Only movies publish an event, and the publisher is a test device in the client's transport, not the server. A change to a director or a date reaches no client. The network cut is simulated in process |

## Phase 0 conditions

The task named four conditions. `clients/dionysus-rune-spike/PHASE0.md` lists five. All five are here.

| # | Condition | State |
|---|---|---|
| 1 | A person runs Orca (Linux) and NVDA or Narrator (Windows) on the gallery before Phase 1 ends | **Open.** No person has run a screen reader. Phases 1 to 6 went ahead anyway |
| 2 | Build and run the gallery on Windows and Android before claiming those targets | **Open.** Only `cargo tree` was resolved for them. Nothing was built. No claim is made for them, so this condition is not broken |
| 3 | Decide the Return-key policy | **Met.** DUK buttons set `.press_on_return()` (27 places in `src/render.rs`) |
| 4 | File an upstream issue for the read-only entry not being `focusable` in AT-SPI | **Not shown.** No issue link is in the repository |
| 5 | Keep Rune in a separate workspace | **Met.** The root workspace is `crates/*` only; `clients/dionysus-ui-rune` has its own workspace and `Cargo.lock` |

## Verdict

**Not compliant.**

These rows fail: DUK-06, step 2 Work (rule 2.1), step 4 Stay current. (DUK-01, DUK-07 and DUK-11's border failed at review; fixed on `fix/duk`.)

These rows were not checked: DUK-03, DUK-10, DUK-11, DUK-12, DUK-14, DUK-15, step 3 Navigate.

Shown: DUK-01 (Linux x86_64), DUK-02 (Linux x86_64), DUK-04, DUK-07, DUK-05, DUK-08 (in process), DUK-09, DUK-13 (one GPU), step 1 Show.

### What would close each row

Needs code:

| Row | What closes it |
|---|---|
| DUK-06, step 2 (rule 2.1) | The server answers which operations a caller may perform (Aphrodites 2.13; its shape is open decision 3). The client reads that answer. Then run the scenario as Editor on a server that grants Editor every operation |
| DUK-11 (other §5 items) | Build Yara. Map typeface, elevation, glow and icon sizes |
| Step 4 (rule 4.1) | A client event wire over HTTP (Aphrodites step 2 events). Filmology itself publishes `movie_changed`, not a test device |
| DUK-03, DUK-15, step 3 (check 3.a) | A client generator with G7 digest; generate twice and compare; regenerate after removing the key; regenerate around a handwritten view |
| DUK-14 | Build the GPUI renderer on the same controllers and descriptors (Phase 7) |

Needs a person or a device:

| Row | What closes it |
|---|---|
| DUK-10 | A person runs Orca, NVDA or Narrator, VoiceOver and TalkBack on the certified views, including the earlier-data and waiting panels |
| DUK-11 | A design review of the gallery, the screenshots and motion recordings |
| DUK-12 | Windowed frame intervals at a named resolution and workload on real displays; Raspberry Pi and Android |
| Phase 0 condition 2 | Build and run on Windows and Android |
| DUK-13 (caveat) | Capture on lavapipe or a second GPU to confirm the tolerance |
