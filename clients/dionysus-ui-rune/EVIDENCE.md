# DUK Phase 1 "Show" on Rune: evidence

Date: 2026-11-28. Host: Linux x86_64, rustc 1.99.1, Intel Arc (Meteor Lake). Rune and rune-kit at
`c8424ac797a2a7097a3530607c9ecadef37deec6` with the same eight patched forks as the Phase 0 spike.
Server: the Filmology dispatcher on a `MemoryStore`, in process (`src/transport.rs`), loaded with the
step 1 data of the Filmology client reference (section 6) through the server's own create operations.
This is evidence, not a conformance claim.

Reproduce: `cargo test` (8 tests, `evidence/tests.txt`) and `bash evidence.sh` (all screenshots and
trees, headless). AT-SPI: `dbus-run-session -- bash ../dionysus-rune-spike/a11y_probe.sh <wrapper>`, where
the wrapper runs `target/debug/dionysus-ui-rune --scene movie`.

## Show checks of the Filmology client reference (section 6)

| Check | Result | Evidence |
|---|---|---|
| 1.a Browse M1 and follow its release date, director and cast | **Shown, with a caveat** | `movie.png`: M1 with color "black and white" (set by the server's rule) and poster "film-one.png", every inherited value (`name`, `description`, `created`, `creator`, `lastEditor`, `modified`). Test `following_m1s_relationships_shows_what_the_server_holds`: D1 shows `released` = Film One and `premiered` = Film Two in two panels, P1 shows Film One and Film Two (`director.png`), A1 shows Film One. Caveat: the check says "as Reader"; Step 1 has no people or permissions, so it runs with every operation allowed. |
| 1.b Slow server; open M2 | **Shown** | `pending.png` (0.5 s into a 2 s answer): the request is shown in flight on M2's view; `pending-answered.png` (2.5 s): M2 as answered. Test `a_slow_answer_leaves_the_client_usable`: while the answer is awaited the person goes to the date list and back. Caveat: the delay is simulated at the transport (answers held for N seconds of app time); the in-process call itself runs on the UI thread and takes microseconds. |
| 1.c Store stopped; open the movie list | **Shown** | `failure.png`: "Failure", red, with no table and no "no movies" text. Test `each_ending_looks_distinct` asserts a failure shows neither the empty-list text nor any movie. Compare `empty-list.png` ("No movies on the server.", a real empty answer). |
| 1.d A movie that does not exist | **Shown** | `not-found.png`: "Not found / The server has no such movie.", no fields, not a failure. |
| 1.e Prepared "not allowed" and "unknown operation" | **Shown** | `not-allowed.png`, `unknown-operation.png`, each titled as what it is. Prepared at the transport (`InProcess::prepare`), not produced by the server: Step 1 has no access filter. |
| 1.f Movie detail with the keyboard alone | **Shown** | Test `every_movie_widget_is_reached_by_tab_and_named`: Tab reaches all 13 value fields, the value reference, the *Director* action and each related entity, and every stop has a name. `keyboard.json` walks list → Film One (Arrow Down, Return) → *Director* (Space) → Director One → Back (Return) with keys only; end state `keyboard-end.png` (focus ring on Back), tree `tree-keyboard-end.json`. Same walk as test `keyboard_walks_list_movie_director_and_back`. |

## Rules of Dionysus step 1 and the DUK items asked for

| Item | Result | Evidence |
|---|---|---|
| 1.1 List and detail views without hand-written code per type | **Shown, partly** | Views come from `client-core::view::views` for Movie, Date, Director and Actor; one generic List Report and one generic Object Page render them. Abstract types and Poster get none. Hand-written still: the type table in `app.rs` (client, server controller, read and find names), because no generator exists yet. |
| 1.2 Read-only values and value references never editable | **Shown** | Test `read_only_values_cannot_be_edited`: typing into `created`, `directorName` and `name` changes nothing, and every value entry is read-only in the AccessKit tree. |
| 1.3 Each role its own widget under its role name | **Shown** | `movie.png`: `primaryPoster`, `releaseDate`, `premiereDate`, `director`, `cast` as five panels, each with kind, far type and multiplicity; the two roles to Date are two panels. |
| 1.4 Ways a request ends kept apart | **Shown** | Test `each_ending_looks_distinct`: empty, failure, not allowed, unknown operation, not found and pending each show their own words and none of the others'. Colours: pending blue, not found grey, refusal amber, failure red, so colour is not the only cue. Invalid input is rendered but not exercised (Show sends no input). |
| 1.5 Asynchronous; UI stays usable | **Shown** (simulated delay, see 1.b) | `pending-list.png`, `pending.png`, status bar counts requests in flight. |
| 1.6 Only what the server's answers contain | **Shown** | Empty server values show the placeholder "empty", never an invented value; a failure shows no data. |
| 1.7 Labels, not raw identifiers | **Shown** | No identifier is shown or used as an accessible name (table rows carry it only as the internal element key in the `--tree` dumps): lists and panels use `name`, `year` or `fileName`. The label value is chosen in the client (`transport::LABELS`) because the model declares none. |
| DUK-04 Views emit typed gestures to their one controller; no renderer handles in contracts | **Shown** | Every handler calls `State::gesture(view.controller, Gesture)`, which raises on that controller and dispatches the action. Test `views_emit_gestures_only`: `render.rs` never dispatches, completes or touches the transport; `app.rs` and `client-core` do not name Rune. |
| DUK-05 Delayed and faulted server, distinct outcomes, UI not blocked | **Shown** for delay, store failure and prepared refusals | As 1.b–1.e. Lost answers (`Unreachable`) are Step 4 and not shown. |
| DUK-09 Theme | **Shown for Dafrion only** | `render::dafrion()`: surface #111827, accent #A78BFA. The accent is on the primary action (*Director*, `movie.png`): rune-kit paints its Contrast button in the foreground colour, which is why Phase 0's Save showed no accent; the theme now sets that token to the accent with surface-coloured ink. Test `primary_actions_carry_the_accent`. No second theme, no switching (not in Show). |
| DUK-10 Keyboard | **Shown** | 1.f. |
| DUK-10 Screen reader exposure | **Partly shown** | AccessKit tree in `tree-list.json`, `tree-movie.json` (the `accessibility` section). Real AT-SPI tree of the movie page, read over a private a11y bus as Orca would (`atspi-tree-movie.txt`): heading "Film One", button "Director", entries named per value, one panel per role. The probe prints only focusable/focused states, so the read-only state is checked in AccessKit, not over AT-SPI. |
| DUK-10 Real screen-reader check | **Not checked: needs a person** | Orca, NVDA/Narrator, VoiceOver and TalkBack with a person listening. |
| DUK-11 Screenshots of each reference state | **Shown for Show's states, dark only** | `list.png`, `movie.png`, `director.png`, `empty-list.png`, `pending-list.png`, `pending.png`, `pending-answered.png`, `not-found.png`, `failure.png`, `not-allowed.png`, `unknown-operation.png`. No design review, no light theme, no dense or narrow layout. |
| DUK-13 Headless scripted interaction, stable capture | **Shown** | `--scene`, `--snap`, `--tree`, `--script` with no display. Two captures of `movie.png` on this machine are byte-identical. Cross-GPU tolerance is still open (PHASE0.md). |

## Not checked, and why

- A real screen reader with a person (condition 1 of Phase 0 still open).
- "As Reader" in 1.a and the forbidden-operation checks: Aphrodites step 1 has no access filter; that is Step 2 (Work).
- Real network delay and lost answers: no HTTP transport yet; the delay is simulated in the client's request queue.
- Windows, Android, macOS: Linux only.
- Light theme, reduced motion, dense and narrow layouts, design review (Phase 5).

## Known limits in this client (marked `shortcut:` in the code)

- No public `find_*` on the server (reference addition S1): the in-process transport lists the store itself.
- `Record` has no related identifiers or labels: the in-process transport packs them into `@role` values, read by `transport::related`.
- No permission answer (S3): reads and finds are recorded as allowed by hand.
- Answers are run to completion on the UI thread when due; an HTTP transport needs a worker that wakes Rune.
- Back is always offered: the runtime cannot say whether there is somewhere to go back to.
