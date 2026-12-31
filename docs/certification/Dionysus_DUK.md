# Dionysus client certification: DUK on Rune

- **Re-reviewed 29 November 2026 at `234fc14`, independent of the fixes.** Every row was judged again from the rule text and the code; no verdict of the earlier sheet was carried over. The branch was cut from `origin/main` (`ee7188f`). Between `234fc14` and `ee7188f` no file this sheet relies on changed: the client crates, `clients/`, `crates/digitalrust-runtime/src/dispatcher.rs` and the Filmology conformance code are the same.
- **First review:** 28 November 2026 at `0fff8db` ("Merge pull request #28"). The rows DUK-01, DUK-07, Dionysus 2.6, scenario step 5 and the R3AKT field border were then changed by branch `fix/duk` (commit `25a225c`, merged in `234fc14`), and re-judged by the agent that wrote that code. This re-review checks those rows in particular.
- **Scope:** the Dionysus UI Kit (DUK) and its Rune client `clients/dionysus-ui-rune`, with the client crates `crates/digitalrust-client-{core,runtime,http}` and the generated `update_<type>` of `Controller::crud`.
- **Rules used:** DUK specification §1, §3, §5, §9 and §10 (`docs/Dionysus_UI_Kit_Specification.md`); Dionysus 1.0 revision 2 and its Filmology client reference, revision 2; the pinned Aphrodites Filmology reference (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Reference_Filmology.md`).
- **Reviewer:** a reviewer only. No code was changed. Code was changed briefly to test the tests (see "Tests tested"); every change was reverted.

This sheet is evidence. It is not a conformance claim. `EVIDENCE.md` was used as a lead only.

## The verdict rules

The same rules as the Aphrodites step 1 sheet (`crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`):

| Verdict | When |
|---|---|
| Compliant | Every row is shown |
| Not compliant | At least one row fails. The verdict names the rows |
| Not certified | No row fails, and at least one row was not checked |

A row that is only partly shown fails (`docs/certification/README.md`).

## Commands run

| Command | Where | Result |
|---|---|---|
| `cargo test --workspace` | repo root | Pass. 202 passed, 0 failed (41 test and doc-test binaries). Includes `update_changes_the_poster_a_movie_owns` and client-core's `the_actors_appears_in_offers_what_the_movies_cast_offers` |
| `cargo test` | `clients/dionysus-ui-rune`, from a clean target | Pass. 57 passed, 0 failed: client 37, `dionysus-theme` 6, `dionysus-visualization` 13, `tests/visual.rs` 1. `reference_screenshots_are_stable`, `work_scenario_as_editor` and `r3akt_fields_have_a_2pt_edge` included |
| `find target/debug/build -name '*.o' -o -name '*.a' …` | `clients/dionysus-ui-rune`, after the clean build | Only `psm-*/out/…-x86_64.o` and `libpsm_s.a`. No blake3 object. blake3's build script still runs the C compiler once, as a flag probe (`out/flag_check`), and links nothing from it. `stacker` and `wayland-backend` produce nothing |
| `cargo tree --offline -i cc -e normal,build --target <t>` | same, four targets | `cc` is a build dependency of: Linux x86_64 and aarch64 blake3, psm, stacker, wayland-backend; Windows blake3, psm, stacker; Android android-activity, blake3. Matches `evidence/audit/summary.md` |
| `cargo tree --offline -e features -i blake3` / `-i wayland-backend` / `-i yeslogic-fontconfig-sys` | same, Linux x86_64 | blake3 has `pure`. wayland-backend has `client_system` and `dlopen`, not `log`. fontconfig-sys has `dlopen`. `pkg-config` is in the tree only as wayland-sys's build dependency, unused with `dlopen`. No `cmake` or `bindgen` |
| `ldd target/debug/dionysus-ui-rune` | same | libc, libm and the loader only |
| `bash audit.sh ../dionysus-ui-rune` | `clients/dionysus-rune-spike` | Reproduces the committed `evidence/audit/`: `summary.md` unchanged; the crate and tree files differ only in the worktree path. Output reverted afterwards |
| Breaking the code (four experiments) | see "Tests tested" | Each reverted with `git checkout` |
| `cargo clean` | `clients/dionysus-ui-rune` | Removed 6344 files, 7.6 GiB |

The two re-captured screenshots, `evidence/visual/r3akt-light-populated-movie.png` and `evidence/visual/dafrion-dark-aggregation.png`, were looked at by eye and their pixels read (see DUK-11 and scenario step 5).

Not run: `bash evidence.sh` (it rewrites the committed screenshots), the AT-SPI probe, release builds, the windowed frame measure, a capture on another GPU.

## Tests tested

Each fix was undone for a moment to see whether its test notices.

| Experiment | Test that notices | Test that does not |
|---|---|---|
| Remove the two `ActorClient` rows from `ROLE_ACTIONS` (`clients/dionysus-ui-rune/src/app.rs:139-140`) | `work_scenario_as_editor` fails at `src/tests.rs:354` | client-core `the_actors_appears_in_offers_what_the_movies_cast_offers`. It checks the view descriptor, which `fix/duk` did not change (the commit added only that test to `view.rs`): the descriptor offered attach and detach before the fix too. It is not evidence for the fix |
| Remove the owned child's fields from the generated `update_` (`crates/digitalrust-runtime/src/dispatcher.rs:144`) | `update_changes_the_poster_a_movie_owns` (`filmology_dispatcher.rs:251`) and `work_scenario_as_editor` (`src/tests.rs:333`) | — |
| Keep the Edit Form from offering `primaryPoster.fileName` (`src/app.rs:517`) | Only `reference_screenshots_are_stable`: `dafrion-dark-aggregation` differs by 0.11 %, against a 0.02 % tolerance | `work_scenario_as_editor` passes. Its `type_in` (`src/tests.rs:213`) writes the draft through `Ui::type_text`, so it never checks that the form shows the field. The offer itself is guarded by a screenshot alone, where the field is half cut off at the bottom edge |
| Turn off the R3AKT ring widening (`src/render.rs:156`) | `r3akt_fields_have_a_2pt_edge` and `reference_screenshots_are_stable` (`r3akt-light-populated-movie` differs by 1.68 %) | `r3akt_is_light_with_2pt_borders_and_its_tint_only_behind_text` (it checks tokens only) |

## The DUK certification matrix (§9)

| ID | Result | Evidence |
|---|---|---|
| DUK-01 Rust-native audit, exception list, licenses, pinned builds | **Fails** until the owner accepts `psm`, or it is removed. The audit itself is now accurate for Linux x86_64 | What holds, checked by me: the client has its own audit (`audit.sh ../dionysus-ui-rune` → `clients/dionysus-ui-rune/evidence/audit/`), and it reproduces. Every crate with a `cc` build dependency is on the exception list (`EVIDENCE.md`, "DUK-01 dependency audit of this client"), on all four targets. After a clean build no blake3 object exists (`pure` is on for both blake3 copies, `Cargo.toml`); stacker and wayland-backend compile nothing on Linux. The binary links libc and libm only. Licenses: every one of the 343 Linux crates has a license expression; permissive except MPL-2.0 `spellbook` and the repository's EPL-2.0. Pins: Rune `c8424ac7` and its eight forks (`Cargo.toml`), toolchain 1.99.1 (`rust-toolchain.toml` at the repository root). `PHASE0.md` now carries the correction of its "no `cc`" claim. What fails: `psm` assembles `x86_64.o` and links it into the client (through `stacker`, from `rune-taffy`). §1 permits only "OS APIs, GPU drivers and shader languages" as exceptions; the exception list grants `psm` to itself. That needs the owner's written acceptance (or `stacker` out of `rune-taffy` upstream). Also not done: §1's "check MIT/Apache notices" (licenses are counted, no notices file exists); native code is found only through a `cc` build dependency (`audit.py:26`), so a prebuilt object would be missed; Windows, Android and aarch64 are resolved, not built; macOS is not audited |
| DUK-02 No WebView, JS runtime or non-Rust rendering engine | **Shown** for Linux x86_64 | `summary.md` name scan: only `tiny-skia`, a pure-Rust port. No webview, wry, webkit, gtk, glib, cairo, v8, deno, quickjs, mlua or luau crate on any target. `psm` is a stack switcher, not a rendering engine (DUK-01). Other targets are resolved only |
| DUK-03 Identical generation, G7 digest, overrides preserved | **Not checked** | No generator exists. No model digest in the client. The client runs from an application description (ADR-019, proposed); Filmology's, with its type table and relationship offers, is written by hand (`src/filmology.rs`) |
| DUK-04 No renderer dependency in controllers; one controller per view | **Shown** | `digitalrust-client-core` and `-runtime` depend only on `digitalrust-core`. Test `views_emit_gestures_only` passes. Every `ViewDescriptor` names one `controller`. Caveat: `app.rs` shares a crate with the Rune renderer; that it never names Rune is a text scan |
| DUK-05 Delayed or faulted server, distinct outcomes, UI not blocked | **Shown** | Tests `a_slow_answer_leaves_the_client_usable`, `each_ending_looks_distinct`, `over_http_off_the_ui_thread`. Screenshots `pending.png`, `failure.png`, `not-found.png`, `not-allowed.png`, `unknown-operation.png`. Caveat: the delay is simulated at the transport |
| DUK-06 Filmology Editor and Reader; every allowed operation reachable; server rejects forbidden | **Fails** | Reader and the server's refusal are shown (`reader_is_offered_no_change_and_the_server_refuses_a_delete`). Editor on a server that restricts the component is offered no change until a call of it was allowed (`EVIDENCE.md`, "Permissions"): the server does not say which operations a caller may perform. The Work scenario ran on an unrestricted server, not as an Editor with granted permissions |
| DUK-07 Inheritance, role identity, multiplicity, relationship operations | **Shown** | Inheritance, roles and multiplicity: `following_m1s_relationships_shows_what_the_server_holds`, `movie.png`. Relationship operations from both ends: the actor's `appearsIn` now has `ActorClient` rows (`src/app.rs:139-140`, `near: Some("actor")`), so `relate` (`src/app.rs:628-636`) sends one `add_cast` or `remove_cast` on the chosen movie with this actor, the inputs `movie` and `actor` of `crates/digitalrust-conformance/src/filmology_app.rs:44,51`. Test: `work_scenario_as_editor` step 6 (detach and re-attach Film One from Actor One); removing the rows fails it. The client-core test cited before does not test this (see "Tests tested"). Not shown: that the attach picker leaves out movies already attached |
| DUK-08 Duplicate events, rereads, stale timestamps, pending mutation | **Shown** in process | Tests `two_clients_stay_current_by_events_taken_once`, `out_of_reach_marks_the_list_as_earlier_and_stays_usable`, `a_change_with_a_lost_answer_stays_waiting`, `an_out_of_order_answer_never_overwrites_newer_data`, runtime `a_late_answer_to_an_older_request_overwrites_nothing`. Caveat: the events come from a test device in `src/transport.rs`, not from Filmology. Over HTTP there are no events (step 4) |
| DUK-09 Theme switching, no controller or semantics change | **Shown** | Test `switching_theme_changes_no_controller_or_semantics` |
| DUK-10 Keyboard and actual screen reader | **Not checked** | Keyboard is shown: `every_movie_widget_is_reached_by_tab_and_named`, `keyboard_walks_list_movie_director_and_back`, `keyboard_only_edit`. The AT-SPI tree is read by a probe (`evidence/atspi-tree-*.txt`). No person has run Orca, NVDA, Narrator, VoiceOver or TalkBack |
| DUK-11 Reviewed screenshot gallery for every reference state; design review | **Fails**: Yara's reference states do not exist. The R3AKT field border now holds. The design review is not done | The gallery: 27 PNGs in `evidence/visual/`, 25 compared by `tests/visual.rs`. §5 names Yara as a theme and says "its reference screenshots cover dark states only"; Yara is built as a theme (`ThemeId::Yara`, tokens checked by `yara_is_rem_night_ops`), but its reference states are not captured. Typeface, elevation, glow and icon tokens are not mapped. No design review and no motion recording. **R3AKT border, checked independently:** `render::kit` (`src/render.rs:154-159`) spreads the kit's input ring to the theme's 2 pt border when it is above 1 pt. In `r3akt-light-populated-movie.png` a field's edge is 4 device pixels at scale 2, that is 2 pt; Enterprise Light's is 1 device pixel. Its colour (74, 90, 68) on the surface is above the 4.5:1 floor (as painted 6.05:1, `every_look_meets_its_contrast_floors_as_painted`). A focused or invalid text input draws the 2 pt focus or danger outline instead (rune-kit `controls/text_input/mod.rs:40-44`, `metrics.field.focus_width` = 2). The earlier remark that a focused or invalid rune-kit Select drops to 1 pt does not apply to the Filmology client: it uses no rune-kit `Select`; its pickers are buttons, which keep the kit's 1 pt button ring. A described application's `choice` hint (ADR-019) does draw a rune-kit `Select`; its border under R3AKT is not checked. §5 asks 2 px of field borders, not of buttons |
| DUK-12 60 FPS at named resolution, hardware, workload; frame times, startup, RSS, size | **Not checked** | Only headless numbers: UI-thread CPU per frame on a virtual clock (`EVIDENCE.md`, Phase 6). Not a present-to-present interval. The windowed measure failed to draw a frame. Raspberry Pi and Android not measured |
| DUK-13 Headless scripted interaction, stable screenshot regression | **Shown** on one GPU | `reference_screenshots_are_stable` passes and catches real changes (0.11 % and 1.68 % in the experiments). `--script`, `--snap`, `--tree` run with no display. Caveat: only the Intel Arc GPU; the 0.02 % tolerance comes from the Phase 0 lavapipe measurement |
| DUK-14 Same controllers and descriptors on Rune and GPUI | **Not checked** | GPUI is not built (Phase 7) |
| DUK-15 Handwritten custom view survives regeneration | **Not checked** | No generator exists. The diagram view is handwritten, but nothing regenerates around it |

## Dionysus steps

DUK §9: step 1 uses Aphrodites step 1; step 2 needs access (Aphrodites step 2); step 3 needs Aphrodites step 1; step 4 needs Aphrodites step 2 events.

| Step | Result | Evidence |
|---|---|---|
| 1 Show | **Shown** | Filmology checks 1.a to 1.f: `following_m1s_relationships_shows_what_the_server_holds`, `a_slow_answer_leaves_the_client_usable`, `each_ending_looks_distinct`, `every_movie_widget_is_reached_by_tab_and_named`, `read_only_values_cannot_be_edited`; screenshots in DUK-05. Rules 1.1 to 1.8, with caveats: 1.1 views come from descriptors but Filmology's description (its type table) is by hand; 1.e answers are prepared at the transport; 1.8's labels are exposed (AT-SPI tree), a real screen reader is DUK-10 |
| 2 Work | **Fails**, on rule 2.1 only | Scenario 1 to 20 (`work_scenario_as_editor`), checks 2.a and 2.b, reviewer checks 1 to 5: shown. **Rule 2.1 fails** for Editor on a restricted server (DUK-06). **Rule 2.6 holds:** composition offers no detach (step 12); aggregations offer *Select* among every candidate and *New…* from either end; the association offers attach and detach from either end (DUK-07); clear only on the optional premiere date. **Scenario step 5 holds, with caveats:** the generated `update_<type>` takes `role.value` for the writable values of an owned to-one child and changes that child in place (`crates/digitalrust-runtime/src/dispatcher.rs:144-152`, `:230-256`); `Model::set` still refuses read-only values. Tests: `update_changes_the_poster_a_movie_owns`, `work_scenario_as_editor` step 5. Caveats: the poster is completed on the Edit Form, not from the poster's own widget on the object page; the field starts empty and names the current file only in its description (`shortcut:`, `src/app.rs:514-516`), and text typed then cleared is sent as `""`, which blanks the file name; that the form offers the field is guarded only by a screenshot ("Tests tested"). See also the code notes below |
| 3 Navigate | **Not checked** | Rules 3.1 to 3.5 are shown: `navigation_follows_action_keys_and_back_always_works`, `client_controllers_hold_no_business_rule` (a text scan). Check 3.a asks to remove the key from the model and generate again. No generator exists, so the key was removed from `keys()` by hand (`removing_the_director_key_keeps_the_movie_view`). The regeneration is not checked |
| 4 Stay current | **Fails** | Checks 4.a to 4.d are shown in process (DUK-08). Rule 4.1 fails over the real interface: no client event wire over HTTP; the HTTP client polls every 5 s (`shortcut:` in `src/app.rs`). Only movies publish an event, from a test device in the client's transport, not the server. A change to a director or a date reaches no client. The network cut is simulated in process |

### The owner's aggregation rule, and Movie–Actor (R5)

The rule: in an aggregation, from either end, a selection among all possible choices plus the creation of a new element.

- **Aggregations, shown.** Filmology has three: R2 (`releaseDate`/`released`), R3 (`premiereDate`/`premiered`), R4 (`director`/`movies`). The view descriptor gives every aggregation end *Select* and *New…* (`crates/digitalrust-client-core/src/view.rs:183-193`). From the movie's end: *Select*/*Change* lists every candidate through `list_date` or `list_director`, and *New date…* / *New director…* opens that type's create form and selects the result (`dafrion-dark-aggregation.png`, `r3akt-light-populated-movie.png`). From a date's or director's end: *Select movie* (one `update_movie` on the chosen movie) and *New movie…*. Tests: `a_new_director_from_the_movie_form_is_selected_and_saved_with_the_movie`, `cancelling_a_new_director_keeps_the_movie_draft`, `a_refused_new_director_keeps_both_drafts`, `a_new_movie_from_a_directors_page_has_that_director`, `selecting_a_movie_from_a_directors_page_is_one_update`, `a_failed_candidate_list_is_shown_as_a_failure`. The date ends use the same code path as the director ends; they have no test of their own.
- **R5 is an association, so the rule does not reach it.** The pinned Filmology reference says so twice: §4 lists R5 as "Association … Movie, any number, role `appearsIn` … Actor, any number, role `cast`", and change 2 of §2 replaced the source model's "CompositionActor" by "a plain association" on purpose. The code model agrees (`crates/digitalrust-conformance/src/filmology.rs:121-126`). Dionysus rule 2.6 asks an association for *attach* and *detach* of existing entities only, and DUK §3's AssociationWidget the same. So offering no *New…* on `cast` or `appearsIn` is right.
- **For the owner:** the reason the fixing agent gave, that the server refuses creating through an association (`Refusal::NotCreatable`, `crates/digitalrust-core/src/graph.rs:258-262`), is not the reason. That refusal is about one `create` request; a client could still offer *New actor…* as a create followed by an `add_cast`, as *New director…* does. If you want *New…* on associations too, that is a change to Dionysus 2.6, not a defect here.

### Code notes (no row fails on them)

- `crates/digitalrust-runtime/src/dispatcher.rs:244`: the generated `update_` reads the owned child with `Graph::related`, which refuses a non-navigable role (`crates/digitalrust-core/src/graph.rs:165-168`), while the schema (`:144-152`) offers that role's fields. A model with a non-navigable composition would get an operation that advertises inputs it then refuses. Filmology's R1 is navigable both ways.
- `crates/digitalrust-runtime/src/dispatcher.rs:250-254`: an absent optional owned child is created by an update. Filmology never reaches it (R1 is exactly one), and no test covers it.
- `clients/dionysus-ui-rune/src/app.rs:514-525` with `submit` (`:598-606`): a typed-then-cleared `primaryPoster.fileName` is sent as `""`.

## Phase 0 conditions

`clients/dionysus-rune-spike/PHASE0.md` lists five.

| # | Condition | State |
|---|---|---|
| 1 | A person runs Orca (Linux) and NVDA or Narrator (Windows) on the gallery before Phase 1 ends | **Open.** No person has run a screen reader. Phases 1 to 6 went ahead anyway |
| 2 | Build and run the gallery on Windows and Android before claiming those targets | **Open.** Only `cargo tree` was resolved for them. No claim is made for them |
| 3 | Decide the Return-key policy | **Met.** DUK buttons set `.press_on_return()`: 21 places in `src/render.rs`, 6 in `src/diagram.rs` |
| 4 | File an upstream issue for the read-only entry not being `focusable` in AT-SPI | **Not shown.** No issue link is in the repository |
| 5 | Keep Rune in a separate workspace | **Met.** The root workspace is `crates/*` only; `clients/dionysus-ui-rune` has its own workspace and `Cargo.lock` |

## Verdict

**Not compliant.**

These rows fail: DUK-01 (`psm` is outside §1's exceptions until the owner accepts it; notices not checked), DUK-06, DUK-11 (Yara's reference states missing), step 2 Work (rule 2.1), step 4 Stay current.

These rows were not checked: DUK-03, DUK-10, DUK-12, DUK-14, DUK-15, step 3 Navigate.

Shown: DUK-02 (Linux x86_64), DUK-04, DUK-05, DUK-07, DUK-08 (in process), DUK-09, DUK-13 (one GPU), step 1 Show. Within step 2: rule 2.6 and scenario step 5 (with the caveats above).

Changed from the sheet at `234fc14`: DUK-01 from shown to fails; DUK-11 from not checked to fails; DUK-07, 2.6 and scenario step 5 confirmed, with the test gaps and caveats named above.

### What would close each row

Needs a decision:

| Row | What closes it |
|---|---|
| DUK-01 | The owner accepts `psm`'s assembly as an exception in writing, or `stacker` leaves `rune-taffy`. Then a notices file for the MIT/Apache crates |

Needs code:

| Row | What closes it |
|---|---|
| DUK-06, step 2 (rule 2.1) | The server answers which operations a caller may perform (Aphrodites 2.13; its shape is open decision 3). The client reads that answer. Then run the scenario as Editor on a server that grants Editor every operation |
| DUK-11 (Yara, tokens) | Capture Yara's dark reference states. Map typeface, elevation, glow and icon sizes |
| Step 4 (rule 4.1) | A client event wire over HTTP (Aphrodites step 2 events). Filmology itself publishes `movie_changed`, not a test device |
| DUK-03, DUK-15, step 3 (check 3.a) | A client generator with G7 digest; generate twice and compare; regenerate after removing the key; regenerate around a handwritten view |
| DUK-14 | Build the GPUI renderer on the same controllers and descriptors (Phase 7) |
| Test gaps (no row) | `work_scenario_as_editor` should assert that the Edit Form offers `primaryPoster.fileName`; a test for the optional owned child created by update |

Needs a person or a device:

| Row | What closes it |
|---|---|
| DUK-10 | A person runs Orca, NVDA or Narrator, VoiceOver and TalkBack on the certified views, including the earlier-data and waiting panels |
| DUK-11 | A design review of the gallery, the screenshots and motion recordings |
| DUK-12 | Windowed frame intervals at a named resolution and workload on real displays; Raspberry Pi and Android |
| Phase 0 condition 2 | Build and run on Windows and Android |
| DUK-13 (caveat) | Capture on lavapipe or a second GPU to confirm the tolerance |

## DUK-6: advanced visualization and the diagram editor (issue #12)

- **Recorded 31 December 2026 against `438af68`** (`origin/main`). No code was changed for this section; the dependency audit in `clients/dionysus-ui-rune/evidence/audit/` was refreshed. It covers DUK phase 6 (specification §8), not the matrix row DUK-06 above, and does not change the verdict of the sheet above.
- **Not an independent review.** The agent that closed out issue #12 wrote this section, from the code and its own test run. It is evidence, not a certification.
- **Implemented** says where the code is. **Verified** says what a run on this commit showed: *pass*, *fail*, or *unchecked*. Paths are under `clients/dionysus-ui-rune/`; `vis/` is `crates/dionysus-visualization/src/`.

### Issue #12, clause by clause

| Clause | Implemented | Proven by | Verified |
|---|---|---|---|
| Renderer-independent models | `vis/lib.rs:515` `Graph`, `:555` `Graph::from_model` (from the DAF model descriptors); `vis/class.rs`; `vis/edit.rs:23` `Snapshot` | `filmology_becomes_nine_nodes_six_inheritance_and_five_relationship_edges`, `the_order_model_becomes_class_boxes_and_uml_edges`; the crate's dependency tree | Pass |
| Layout | `vis/lib.rs:702` `layout`, over the shared `digitalrust-view` layout (ADR-023) | `layout_is_deterministic_and_survives_a_cycle`, `layers_put_supertypes_and_composition_parents_above`, `shared_layout_crosses_no_more_than_the_layouts_it_replaced` | Pass |
| Hit-testing | `vis/lib.rs:802` `hit`; `vis/select.rs:77` `rubber_band` | `hit_testing_finds_nodes_then_edges_then_nothing`, `selection_follows_presses_at_any_zoom` | Pass |
| Commands | `vis/edit.rs:130` `Proposal`, `:298` `Proposals`; `vis/class.rs:254` `ClassEdit`; `vis/canvas.rs` `CanvasEdit` | `answers_update_state_and_log`, `edits_apply_with_uml_rules_and_undo_restores_the_text`, `ill_formed_edits_are_refused_and_change_nothing` | Pass |
| DAF diagram editor: zoom and pan | `vis/lib.rs:962` `Viewport`; `src/class_editor.rs:678` keys, `:733` wheel, `:745` drag | `the_mouse_selects_pans_and_zooms`, `keyboard_drives_the_diagram_and_its_command`, `panning_never_loses_the_diagram` | Pass |
| Select nodes and edges | `vis/select.rs:19` `MultiSelection`; `src/class_editor.rs:270` | The same two UI tests; `the_diagram_shows_filmologys_model_as_named_focusable_elements`, `the_list_alternative_names_every_node_and_edge` | Pass |
| Property inspector | `src/diagram.rs:89` `inspector`; rows from `vis/lib.rs:670` | `the_property_view_model_shows_own_and_inherited_values`; the UI tests read the inspector | Pass |
| Model-driven actions | `src/diagram.rs:104-115` through `src/app.rs:48` `DiagramController`, routed by action key | `keyboard_drives_the_diagram_and_its_command` opens the movies list and comes back | Pass |
| Evaluate reuse of Dafrion/R3AKT graph, map, chart and impact logic | Written below | Read from source | Done; a reading, not a test |
| Custom views outside generated files | The views are handwritten library modules. The only generated source in the client is the icon data `vis/daf_icons.rs` | Search for generated markers | Pass by inspection. That a custom view survives regeneration (DUK-15) is **unchecked** here: this repository has no generator |
| No new specialized renderer without a dependency audit | None added: every view draws on the pinned Rune. `evidence/audit/` | `audit.sh`, re-run | Pass for a name scan of four targets; only Linux x86_64 is built |

### Specification §8 and the matrix rows it touches

| Rule | Evidence | Verified |
|---|---|---|
| Shared algorithms and renderer-independent data | `dionysus-visualization` has no renderer in its dependency tree | Pass |
| First prove a DAF diagram editor | The four editor clauses above, on Filmology's model. That diagram is read-only for the model by design; moves, sizes and collapse are saved as view state | Pass |
| Reuse after checking interfaces | Evaluation below | Done |
| Handwritten views obey controller rules (DUK-04) | The model diagram: `the_diagram_has_one_controller_and_changes_nothing`. **The linked diagram editor does not:** `src/flow_editor.rs:382` calls the server itself, with no controller, and over HTTP blocks the UI thread (`shortcut:` at `:95`). Only two examples use it | Model diagram: Pass. Linked editor: **fail** |
| Server authority | Edits are proposals; the host answers. In process: `the_host_answers_every_model_change`. Over HTTP: `a_diagram_links_to_the_model_and_the_host_answers_changes` (a stale writer, an unknown element and a viewer are refused). In the editor: `model_edits_wait_for_the_host`, `a_stale_save_reopens_instead_of_overwriting` | Pass |
| No WebView, JS runtime or non-Rust renderer (DUK-02) | Name scan of the dependency tree: only `tiny-skia`, a Rust port. No WebView or script engine in the sources | Pass for a name scan of four targets; only Linux x86_64 is built |
| Keyboard (DUK-10, first half) | `keyboard_drives_the_diagram_and_its_command` | Pass |
| Screen reader (DUK-10, second half) | Names and roles are exposed. No person has used one on the diagram | **Unchecked** |
| 60 FPS (DUK-12) | Not measured in this run. Older gallery figures and their limits are in `EVIDENCE.md`; frame times belong to issue #58 | **Unchecked** |
| Screenshot regression (DUK-13) | `reference_screenshots_are_stable`, four diagram references included | Pass on this machine only |
| Other §8 names | BPMN ProcessCanvas and SimulationPlayer do not exist here. The issue asks only for the diagram editor first | Not in scope |

### Reuse of Dafrion and R3AKT logic: the evaluation

This replaces the "Not checked" on reuse in `EVIDENCE.md`, "Advanced visualization (DUK Phase 6)". Read at Dafrion `69bab3f` and Reticulum Community Hub `86120f4`; neither was built or run.

| Logic | What exists | Decision, and why |
|---|---|---|
| Graph layout and diagram state | Dafrion's `dafrion-view` | **Reused.** Moved here as `digitalrust-view`; one layout for both products, and Dafrion depends on it (ADR-023) |
| Impact | Dafrion's `dafrion-query` follows incoming relationships over its own semantic state | **Not taken; joined at the data.** It needs Dafrion's store. `vis/impact.rs` explores a graph and leaves what is affected to the host. Dafrion Studio already feeds Core's answer into it |
| Charts | Dafrion's server draws charts from its semantic state into its own scene type | **Not taken.** Input and output are both Dafrion types, so it is not a renderer-independent library. `vis/charts.rs` takes plain typed data |
| Map | The hub's base map is MapLibre in a web page. Its `r3akt-map-core` holds markers, symbols, zones and sensor geometry, with wire and storage code | **Symbol ids shared, code not.** A web map breaks DUK §1. The crate has no camera or projection, which is what MapCanvas needed, and would be a new dependency (ADR-036) |

Two reasons hold for all of them: Dafrion depends on DigitalRust, so the reverse would be a cycle; and Dafrion is proprietary while these crates are EPL-2.0, so moving code needs the owner's decision, as `dafrion-view` had. `R3AKT` and `R3AKTClient` were only searched for graph, chart and map libraries; none was found.

### Revisions

| What | Revision |
|---|---|
| DigitalRust | `438af68` |
| Toolchain | Rust 1.99.1 |
| `rune`, `rune-kit` | 0.0.1, git `c8424ac797a2a7097a3530607c9ecadef37deec6` |
| Patched forks, same revision | `winit` 0.30.13, `sctk-adwaita` 0.10.1, `parley_engine` 0.12.0, `wgpu-hal` 30.0.1, `naga` 30.0.1, `accesskit_atspi_common` 0.21.1, `accesskit_windows` 0.35.2, `accesskit_macos` 0.27.2 |
| From crates.io | `wgpu` 30.0.2, `accesskit` 0.25.2, `tiny-skia` 0.11.4, `parley` 0.12.0, `serde` 1.0.229, `serde_json` 1.0.154 |
| This repository | `dionysus-visualization` 0.2.0, `digitalrust-core` and `digitalrust-view` 0.1.0 |

### Commands run

| Command | Where | Result |
|---|---|---|
| `cargo test --locked --all-targets --no-fail-fast` | `clients/dionysus-ui-rune` | Exit 0. 662 passed, 0 failed, 0 ignored; `dionysus-visualization`'s own unit tests: 175 |
| `cargo test --locked -p digitalrust-view -p digitalrust-client-http --no-fail-fast` | repository root | Exit 0, 0 failed. Holds the two server-side tests named above |
| `cargo clippy --locked --all-targets -- -D warnings` | `clients/dionysus-ui-rune` | Exit 0 |
| `cargo tree --offline --locked -p dionysus-visualization -e normal,build` | same | Only `digitalrust-core`, `digitalrust-view`, `serde`, `serde_json` and what they need |
| `CARGO_NET_OFFLINE=true bash ../dionysus-rune-spike/audit.sh ../dionysus-ui-rune` | same | Exit 0. The committed audit was out of date and is replaced: Linux 343 → 348 crates, Windows 256 → 263, Android 270 → 276. New on Linux: `digitalrust-view`, `oxiri`, `regex`, `regex-automata`, `regex-syntax`; on Windows also `rfd` and `serde_derive`. No new `cc` build dependency and no new engine name |

Each ran with `CARGO_BUILD_JOBS=4`. Not run: the rest of the main workspace's tests, `evidence.sh`, any windowed measurement, and the "break the code" experiments of the sheet above.

### Known gaps

- The linked diagram editor bypasses controllers and blocks the UI thread over HTTP, as said above. Move its calls to a worker, as `src/diagram_saving.rs` does, before an application uses it.
- The class editor's model edits have only an in-memory host (`vis/class.rs:1018`). No server operation accepts a `ClassEdit`.
- The model diagram's drawing is a fixed 600 × 480 points (`src/diagram.rs:24`), and only Filmology gets the server's property rows (`:43`).
- Linked catalogue diagrams have no undo. A long edge may pass under a node (`vis/lib.rs:700`).
- Not done: an independent review, a design review, a screen-reader run, and builds on Windows, Android or a second GPU. DUK-01's open `psm` exception applies to this view too.
