# DUK Phases 1 "Show", 2 "Work", 3 "Navigate", 4 "Stay current", 5 "Visual certification" and 6 "Advanced visualization" on Rune: evidence

Date: 2026-11-28. Host: Linux x86_64, rustc 1.99.1, Intel Arc (Meteor Lake). Rune and rune-kit at
`c8424ac797a2a7097a3530607c9ecadef37deec6` with the same eight patched forks as the Phase 0 spike.
Server: the Filmology dispatcher on a `MemoryStore`, installed as component `filmology` of a
`ComponentManager` in process (`src/transport.rs`), so every call passes the server's access filter.
Show and the screenshots use the step 1 data of the Filmology client reference (section 6), loaded
through the server's own create operations; the Work scenario starts from an empty store.
This is evidence, not a conformance claim.

Reproduce: `cargo test` (56 tests: 36 in the client, 6 in `dionysus-theme`, 13 in `dionysus-visualization`, 1 screenshot regression; `evidence/tests.txt`; the runtime's own in `crates/digitalrust-client-runtime/tests/filmology.rs`) and `bash evidence.sh` (all screenshots and
trees, headless). AT-SPI: `dbus-run-session -- bash ../dionysus-rune-spike/a11y_probe.sh <wrapper>`, where
the wrapper runs `target/debug/dionysus-ui-rune --scene movie` (or `--scene refused-field`).
Modes: `cargo run` (in process, every operation allowed), `cargo run -- --http` (the app serves the
component with `digitalrust-axum` on a free 127.0.0.1 port and calls it with `digitalrust-client-http`),
`-- --as Reader` or `-- --as Editor` (the server grants reference section 6's permissions; the client
calls as that person, with a bearer token the server maps to that person over HTTP). Screenshots are in process: the
headless capture runs on virtual time, which an HTTP answer on a real socket does not follow.

Since Work, the Show screenshots also show the Edit and Delete actions and the Add button (every
operation is allowed in process), and Back is disabled on the first view.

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
| DUK-05 Delayed and faulted server, distinct outcomes, UI not blocked | **Shown** for delay, store failure and prepared refusals | As 1.b–1.e. Lost answers (`Unreachable`): see Stay current, 4.c and 4.d. |
| DUK-09 Theme | **Shown** (Phase 5, below) | At Show: Dafrion only, surface #111827, accent #A78BFA. The accent is on the primary action (*Director*, `movie.png`): rune-kit paints its Contrast button in the foreground colour, which is why Phase 0's Save showed no accent; the theme now sets that token to the accent with surface-coloured ink. Test `primary_actions_carry_the_accent`. Switching: see Visual certification. |
| DUK-10 Keyboard | **Shown** | 1.f. |
| DUK-10 Screen reader exposure | **Partly shown** | AccessKit tree in `tree-list.json`, `tree-movie.json` (the `accessibility` section). Real AT-SPI tree of the movie page, read over a private a11y bus as Orca would (`atspi-tree-movie.txt`): heading "Film One", button "Director", entries named per value, one panel per role. The probe prints only focusable/focused states, so the read-only state is checked in AccessKit, not over AT-SPI. |
| DUK-10 Real screen-reader check | **Not checked: needs a person** | Orca, NVDA/Narrator, VoiceOver and TalkBack with a person listening. |
| DUK-11 Screenshots of each reference state | **Shown for Show's and Work's states, dark only** | Work: `work-*.png`. Show: `list.png`, `movie.png`, `director.png`, `empty-list.png`, `pending-list.png`, `pending.png`, `pending-answered.png`, `not-found.png`, `failure.png`, `not-allowed.png`, `unknown-operation.png`. Light, dense and narrow: see Visual certification. No design review. |
| DUK-13 Headless scripted interaction, stable capture | **Shown** | `--scene`, `--snap`, `--tree`, `--script` with no display. Two captures of `movie.png` on this machine are byte-identical. Regression check with a tolerance: see Visual certification. |

## Work checks of the Filmology client reference (section 6)

Scenario steps 1 to 20 run in order as one test, `work_scenario_as_editor`, on an empty store, through
the same calls the views make (`State::gesture`, `submit`, `pick`, `picked`, `relate`, `delete`,
`confirm_delete`), and assert on the server's answers and on the AccessKit names a screen reader gets.
"Editor" here is the person on a server with no permission configured, which the server itself reports
as allowing every operation (see "Permissions" below).

| Check | Result | Evidence |
|---|---|---|
| Step 1 Add date 1927 | **Shown** | The create form of `create_date`; the date opens, Back skips the sent form, the date list shows 1927. |
| Step 2 Year 927 | **Shown** | DateClient refuses it: `restriction` on `year`, "Checked before sending; nothing was sent", no request queued, the input keeps 927 (`work-refused-early.png`). With `early_checks` off the server refuses it with the same `check` and `field`, next to the year, and the input still holds 927. |
| Step 3 Add Director One | **Shown** | |
| Step 4 Add Film One | **Shown** | Create form with values, `primaryPoster.fileName`, and pickers for `releaseDate` and `director` (`work-create-movie.png`). M1 opens with color "black and white" from the server's rule and poster "film-one.png". |
| Step 5 Film X, then delete | **Shown** | Film X opens with a default poster, release date and director; *Change releaseDate* and *Change director* offer to complete them. The Edit Form offers `primaryPoster.fileName`, an input of the generated `update_movie` (the server's `crud` now takes the owned child's writable values); one `update_movie` sets it on the same poster (test `work_scenario_as_editor`, step 5; server test `update_changes_the_poster_a_movie_owns`). The input starts empty and names the current file in its description, because the answer carries no child values (`shortcut:` in `app.rs`). The delete dialog says "Its primaryPoster … is deleted with it"; afterwards Film X reads as not found and the default date and director stay in their lists. |
| Step 6 Attach Actor One | **Shown** | *Attach to cast* opens a picker of actors; one `add_cast` request; M1's cast shows Actor One, A1's `appearsIn` shows Film One. From A1's end, *Detach Film One* is one `remove_cast` and *Attach to appearsIn* a picker of movies and one `add_cast` (test `work_scenario_as_editor`, step 6). |
| Step 7 Date 1984, Film Two | **Shown** | M2 opens with color "color". |
| Step 8 Open P1 | **Shown** | `movies`: Film One, Film Two. |
| Step 9 Delete P1 | **Shown, with a caveat** | Refused: `multiplicity` on `director`, shown as "Invalid input" with the server's message; P1 still has M1 and M2. Caveat: the server's message names a movie by its raw identifier (rule 1.7); the client shows it as sent. |
| Step 10 Premiere date D1 | **Shown** | *Change premiereDate* sends `list_date` for the picker, then exactly one `set_premiere_date`; M2 is read again; D1 shows Released: Film One and Premiered: Film Two in two widgets. |
| Step 11 Release date D1 | **Shown** | One `update_movie` with `releaseDate`; M2's colour stays "color"; D1 Released: Film One, Film Two. |
| Step 12 Detach M1's poster | **Shown** | No detach or change on `primaryPoster`; the cast offers *Detach Actor One*. |
| Step 13 Delete M1 | **Shown** | `work-delete-confirm.png`: "Its primaryPoster film-one.png is deleted with it: the movie owns it by composition", *Delete Film One* / *Keep*. Afterwards the list shows only Film Two; D1 and P1 read as found; A1 has no movie. |
| Step 14 M1 from its old address | **Shown** | "Not found", no failure. |
| Step 15 M2's directorName | **Shown** | "Director One". |
| Step 16 Edit directorName | **Shown** | Read-only on the object page and in the Edit Form (`directorName`, "value reference, read-only"). |
| Step 17 *Director* in M2 | **Shown** | Through `read_movie_director` to P1. |
| Step 18 M2 runtime 30 | **Shown** | One `update_movie`; the form gives way to M2 read again: runtime 30, description "short film", alias "Film Two (short)" (`work-saved.png`). |
| Step 19 Add The Longest Film Name | **Shown** | M3 opens with empty description and alias. |
| Step 20 M3 runtime 30 | **Shown** | Refused: `restriction` on `alias`, "`alias` breaks MaxChars(20)", next to `alias` and in the ValidationSummary (`work-refused-field.png`, `tree-work-refused-field.json`: the alias input has state `invalid` and the message in its description; `atspi-tree-work-refused-field.txt`). The form keeps runtime 30, description and alias stay empty. **Written down:** the runtime was not stored; read again, the server shows runtime 0. |
| 2.a Reader opens every view | **Shown** | Test `reader_is_offered_no_change_and_the_server_refuses_a_delete`: every list and all six entities, no Add, Edit, Delete, Change, Attach, Detach or Clear anywhere (`work-reader.png`). Over HTTP too (test `over_http_off_the_ui_thread`: delete is forbidden from the start, so not offered). |
| 2.b Reader deletes M2 by hand | **Shown** | The server's access filter refuses it; "Not allowed" (`work-reader-not-allowed.png`); M2 is unchanged; the client records the operation as forbidden. Over HTTP the server answers 403 and the client shows the same. |

Reviewer checks of Dionysus step 2:

| Check | Result | Evidence |
|---|---|---|
| 1 The scenario as the person allowed everything | **Shown** | As above, on a server with no permission configured. As "Editor" on a server that grants Editor every operation by name, see 2.1 below. |
| 2 Reader opens every view | **Shown** | 2.a. |
| 3 A forbidden change sent by hand | **Shown** | 2.b, in process and over HTTP. |
| 4 Year 927, early check on and off | **Shown** | Step 2. |
| 5 A refused movie form keeps every field | **Shown** | Test `a_refused_movie_form_keeps_every_typed_field`: name, country, plot and alias typed, the server refuses alias; each input still holds what was typed. |

Rules of Dionysus step 2:

| Rule | Result | Evidence |
|---|---|---|
| 2.1 Every allowed operation can be performed | **Shown** | Every Filmology operation is reachable: create, update and delete for the four types (forms and Delete), `add_cast`, `remove_cast`, `set_premiere_date`, `clear_premiere_date`, and `update_movie`'s three roles (relationship widgets), `read_movie_director` (*Director*). On a server that restricts the component the client asks what this person may do (ADR-035): test `permissions_are_known_before_a_call_and_follow_the_server`. |
| 2.2 Forbidden not offered; "not allowed" shown | **Shown** | PermissionGuard: an action shows only when its operation is known to be allowed; unknown fails closed. 2.a, 2.b. |
| 2.3 One request per change | **Shown** | `sent_once` in the scenario: Save is one `update_movie`, Select one `set_premiere_date`, Delete one `delete_movie`; a picker's list is a read. |
| 2.4 Early checks, the server decides | **Shown** | Step 2; `alias` and `year` restrictions and whole-number types come from the model through `EntityController::raise`. Turning the early check off is a switch for this check only (`State::early_checks`). |
| 2.5 The entity as the server has it | **Shown** | After every successful change the view is read again: steps 4, 7, 10, 11, 18. |
| 2.6 Relationship widgets by kind and multiplicity | **Partly shown** | Aggregation: select and New… from either end (owner's rule, next row), clear only on the optional premiere date. Association: attach and detach from either end, `cast` and an actor's `appearsIn`, both through `add_cast` and `remove_cast` (client-core test `the_actors_appears_in_offers_what_the_movies_cast_offers`; scenario step 6). Composition: no detach, no remove; its writable values change through the parent's update (step 5). |
| Owner's rule: an aggregation offers a selection of all possible choices and a new element | **Shown** | Movie's `releaseDate`, `premiereDate` and `director` offer *Select* (every candidate from `list_date` / `list_director`, by label; a failed list shows a failure, never an empty one) and *New…* on the Edit Form and the create form (`visual/dafrion-dark-aggregation.png`), and on the object page. *New director…* opens the director's create form (`visual/dafrion-dark-aggregation-new.png`); its one `create_director` selects the new director in the movie's draft and returns to the movie's form, draft intact; the movie's save stays one `update_movie`. From a date's `released`/`premiered` and a director's `movies`: *Select movie* (one `update_movie` on the chosen movie) and *New movie…* (the movie's create form with that date or director set). Tests `a_new_director_from_the_movie_form_is_selected_and_saved_with_the_movie`, `cancelling_a_new_director_keeps_the_movie_draft`, `a_refused_new_director_keeps_both_drafts`, `a_new_movie_from_a_directors_page_has_that_director`, `selecting_a_movie_from_a_directors_page_is_one_update`, `a_failed_candidate_list_is_shown_as_a_failure`. |
| 2.7 A refused change keeps the form and names the check | **Shown** | Steps 2 and 20, reviewer check 5. |
| 2.8 A cascading delete says so | **Shown** | Steps 5 and 13. The warning comes from the view descriptor: every composition role where the entity is the parent. Where the delete can be undone (ADR-035) nothing is asked, and the toast says what went with it: `work-undo.png`, test `a_delete_that_can_be_undone_asks_nothing_and_comes_back_whole`. |
| DUK-10 Keyboard-only edit | **Shown** | Test `keyboard_only_edit` and `keyboard-edit.json` (headless script): 9 × Tab to the movie table, Arrow Down twice, Return opens Film Two; 2 × Tab, Return on *Edit*; 6 × Tab to `runtime`, type 30, Return saves. End state `work-keyboard-edit-end.png` and `tree-work-keyboard-edit-end.json`: runtime 30, alias "Film Two (short)". |
| DUK-10 Accessibility tree of a form | **Shown** | `tree-work-form.json` (create form), `tree-work-refused-field.json` (Edit Form with a refusal), and the AT-SPI tree of the same form over a private a11y bus (`atspi-tree-work-refused-field.txt`): heading, the ValidationSummary's three labels, each input an `entry` named by its value, its kind and the refusal next to it. |
| DUK-10 Real screen-reader check | **Not checked: needs a person** | |
| Work over HTTP, off the UI thread | **Shown by test** | Test `over_http_off_the_ui_thread`: the app serves the component on a local port; a gesture returns with the request pending; the answer arrives on the worker thread, which calls the waker; a server refusal carries `check` and `field` over the wire; Reader's delete is answered 403 and shown as not allowed. |

## Navigate checks (Dionysus step 3)

Action keys are one map, `app::keys()`, by (client controller, action), for client-to-client and
client-to-server alike. Which view a key opens follows the Filmology reference provisionally: the key's
method names the view (`list`, `show`, `edit`, as `ViewKind::List`, `Detail`, `Edit`). That is Dionysus
open decision 2 and is not settled here.

| Check | Result | Evidence |
|---|---|---|
| Scenario 17 / reviewer check 1: *Director* in M2 | **Shown** | Test `navigation_follows_action_keys_and_back_always_works`: MovieClient's `show_director` is keyed to MovieController's `read_movie_director`; on its answer the key's `then` (DirectorClient, `show`) opens P1. `navigate-director.png`, `tree-navigate-director.json` (Director One with Film One and Film Two, Back enabled). Also step 17 of `work_scenario_as_editor` and the keyboard walk `keyboard_walks_list_movie_director_and_back`. |
| 3.a / reviewer check 2: remove the key | **Shown, with a caveat** | Test `removing_the_director_key_keeps_the_movie_view`: *Director* is still offered, choosing it sends nothing and the movie view stays on M2 with no failure, not-found or unknown-operation text (`navigate-no-key.png`). Caveat: no generator exists, so "remove it from the model and generate again" is removing it from `keys()` (`main::without_director_key`). |
| Reviewer check 3: no business rule in client controllers | **Shown** | Test `client_controllers_hold_no_business_rule`: `app.rs`, `render.rs`, client-core's `controller.rs` and the runtime name neither rule, its condition (1930, runtime 1 to 39) nor what it sets. A text search, not a proof. |

Rules of Dionysus step 3:

| Rule | Result | Evidence |
|---|---|---|
| 3.1 One governing client controller per view | **Shown** | Every `ViewDescriptor` names its `controller` (DUK-04 above); each of the four controllers governs list, show and edit. |
| 3.2 A gesture raises an action on that controller | **Shown** | DUK-04 above. |
| 3.3 Keys decide; no key stays | **Shown** | Within one controller (`list`, `open_*` to `show`, `edit`, `add`), between controllers (`open_*` from any controller, `show_director`), to the server (`load`, `read`, `save`, `create`, `delete`, relationship offers), each in the navigation test or the Work scenario; no key: 3.a. |
| 3.4 Flow and early checks only | **Shown** | Reviewer check 3. |
| 3.5 Back always works | **Shown** | Same test: on the first view Back is disabled and does nothing; Back from the form, the director and the movie each return one step; Back pressed while `read_movie_director` is in flight leaves the person where they went, and the late answer does not take them to the director. A saved form gives way to its entity, so Back skips it (Work). |

## Stay current checks (Dionysus step 4)

The server tells what changed (ADR-035). In process each `State` watches the component
(`InProcess::signals`); over HTTP a stream carries the same (`http.rs`). Without a stream, on an older
server or a broken line, the client reads the view again every 5 s (`POLL`) while nothing it waits
for is in flight.

Out of reach: `InProcess::cut(true)` makes the transport answer `Unreachable`, as a lost connection does.

| Check | Result | Evidence |
|---|---|---|
| 4.a Two clients on M2; one sets runtime 95 | **Shown by test, in process and over HTTP** | Test `two_clients_stay_current_by_events_taken_once`: two clients share one server; client a saves runtime 95; client b, without any gesture, is told that M2 changed, reads M2 from the server and shows 95. Then runtime 30: b shows runtime, description "short film" and alias "Film Two (short)" equal to the server's own copy (Dionysus reviewer check 1). Over HTTP: test `over_http_off_the_ui_thread` changes M2 behind the client's back; the server tells and it shows 95, with no poll due. `without_the_stream_the_client_looks_by_itself` ends the stream and polls. No screenshot: one window per process. |
| 4.b The same event twice | **Shown** | Same test: b holds its reads; the event leads to one `read_movie`; delivering the same event twice more adds none; once read, a further repeat sends nothing. Repeats are known by (source, ID) (`Client::event`). |
| 4.c List loaded, network cut | **Shown, simulated cut** | `stale-list.png`, `tree-stale-list.json`: the list stays, under "Earlier data, received at HH:MM:SS UTC" and "The server is out of reach since …"; the status bar says so too. Test `out_of_reach_marks_the_list_as_earlier_and_stays_usable`: the client goes to Dates (says "Out of reach … Nothing was received for this view", not "No dates"), back, and opens M1, shown as earlier; with the network back, reading the list again clears the mark. The client learns of the cut only from its next request (here: choosing Movies); there is no heartbeat. |
| 4.d Change M2, answer dropped | **Shown, simulated** | `lost-change.png`: the form stays with runtime 95, "Waiting for the server's answer … not known to be done, and it is not sent again", Save disabled. Test `a_change_with_a_lost_answer_stays_waiting`: `update_movie` stays pending (`lost`), is never sent again when the network is back, and the server still holds runtime 0. Here the call never reached the server; a server that did the change and lost only the answer gives the client the same `Unreachable`, so it shows the same. |

Rules of Dionysus step 4 and DUK-08:

| Rule | Result | Evidence |
|---|---|---|
| 4.1 Subscribe to what it shows; a repeat acted on once | **Shown** | Every type of every application is told of. The view is read again when an entity it shows changed, by its own values or as a label: `a_view_is_read_again_for_what_it_shows_only`. Many changes lead to one read: `a_burst_of_changes_is_read_once_after_the_read_on_its_way`. Not followed: an open picker's list, and the sidebar's counts of other types. |
| 4.2 Read again from the owner, not the event's data | **Shown** | The event's data is used only for the entity's identifier and type; values come from `read_movie` (4.a). |
| 4.3 Out of reach: say so, earlier data with its time, stay usable | **Shown** (4.c) | Earlier data is never shown as current: a snapshot keeps its `earlier` mark until it is read again. |
| 4.4 Done only when answered; waiting otherwise | **Shown** (4.d) | A lost read is given up (`Client::abandon`), its view shows earlier data; a lost change is never given up or retried. |
| DUK-08 Late or out-of-order answer never overwrites newer data | **Shown by test** | `an_out_of_order_answer_never_overwrites_newer_data` (Rune client: two reads of M2, the newer answered after a change with runtime 95, the older with runtime 0 arriving last; 95 stays) and the runtime's `a_late_answer_to_an_older_request_overwrites_nothing` (entities, lists and endings; a late failure does not replace a newer result). Both fail with the guard removed. "Newer" is the order this client sent its requests in (`shortcut:`), not a server version. |
| DUK §6 Cache scoped by server and identity | **By construction, not tested** | One `Client` per `State`, and each `State` has one server and one caller; changing either builds a new `State` (`--as`, `--http`). |
| DUK §6 Never retry automatically | **Shown** | 4.d. The HTTP poll only reads. |

## Visual certification (DUK Phase 5)

Date: 2026-11-28, same host and Rune revision as above. Every screenshot is the client's own views,
captured headless on the Intel GPU; nothing is mocked for the camera.

What was built:

- **`dionysus-theme`** (`crates/dionysus-theme`, no dependency, no renderer): the semantic palette
  (surface, foreground, muted text, accent, ink on accent, border, focus, selection, success,
  warning, failure, pending, stale), geometry (radius, border width, focus ring width and offset),
  density, motion preferences and motion lengths, the contrast floors each theme promises, and the
  WCAG 2.x luminance and contrast arithmetic. Themes: Dafrion dark and light, R3AKT light,
  Enterprise Light light, Aurora dark (R3AKT is light only for glare, §5; Enterprise Light is light
  by name; Aurora is a dark showcase). In this client's own workspace, so the main workspace never
  sees Rune.
- **The mapping onto rune-kit's `Kit`** (`render::kit`, the Rune side). `Kit::from_palette_focus`
  takes surface, foreground, accent and the focus colour; then:

  | DUK token | rune-kit token |
  |---|---|
  | accent | `c.bg_contrast` (the primary button), `c.bg_accent` |
  | on accent | `c.text_contrast`, `c.icon_contrast` |
  | muted | `c.text_weak`, `c.text_muted`, `c.text_faint` (a text input's placeholder; the kit floors these at 4.5:1 on the surface only, not on its tinted layers; Dafrion light, Enterprise and R3AKT failed there) |
  | border | `c.border_base` (a text input's edge is its elevation ring in this colour; R3AKT's ring is 2 pt), `c.border_weak`, `c.border_strong`, `c.border_muted`, `c.std_border` |
  | success, warning, failure, pending | `c.success.fg`, `c.warning.fg`, `c.danger.fg`, `c.info.fg` |
  | stale | no kit slot: `Skin::stale`, used by StaleDataIndicator |
  | focus, focus width and offset | `c.border_focus`; `metrics.field` focus 2 pt, 2 pt outside (the kit's field default is 1 pt inside) |
  | radius | `radius.md`, `radius.sm`, `metrics.field.radius` |
  | motion control and overlay | `motion.control`, `motion.overlay`, `motion.disclosure` (`Spring::NONE` at 0) |
  | density | the renderer's own gaps and paddings (`Skin::s`), halved when dense |
  | selection, typography, elevation, glow, icon sizes | **not mapped**: the kit derives selection from the accent; type, shadows and icons stay the kit's |

- **Run-time look** in `Ui::look` (not in `State`), set by `--duk-theme`, `--appearance`, `--dense`,
  `--reduced-motion`, `--energy-saving`; the system's reduced-motion preference also counts.
- **`dionysus-gallery`** (`cargo run --bin dionysus-gallery`): the client with a bar that steps
  through the 20 named states (`SCENES`, the list first) and switches theme, density, reduced motion
  and energy saving while it runs. A binary of this package, not a separate crate: the showcase is
  the renderer's own views, and Rune handlers are typed on this app's state.
- **Reference screenshots** in `evidence/visual/` (21 PNGs, 2.6 MB), captured and compared by
  `tests/visual.rs`. `DUK_BLESS=1 cargo test --test visual` (or `bash evidence.sh`) rewrites them.
  `DIONYSUS_CLOCK` fixes the clock, because earlier data shows the time it was received.
- **Narrow layout fixes** found by the narrow captures: the shell's navigation wraps, list columns
  share the width instead of 170 pt each, and the Object Page puts the relationships under the
  properties when there is no room beside them.

Contrast, from the theme's tokens (`cargo test -p dionysus-theme -- --nocapture`), WCAG 2.x ratio
and the floor it must meet; R3AKT's floors are 7:1 for text and 4.5:1 for borders (§5):

| Look | text | muted text | ink on accent | accent vs surface | border | focus | status text (lowest) | text on selection |
|---|---|---|---|---|---|---|---|---|
| Dafrion dark | 16.1 | 7.0 | 6.5 | 6.5 | 4.7 | 9.8 | 6.4 | 10.4 |
| Dafrion light | 17.0 | 7.2 | 7.1 | 6.8 | 4.6 | 6.4 | 5.2 | 14.9 |
| R3AKT light | 16.7 | 11.0 | 8.3 | 7.7 | 6.9 | 9.3 | 8.0 | 9.5 |
| Enterprise Light | 14.3 | 6.8 | 6.0 | 5.4 | 4.3 | 7.8 | 5.8 | 12.5 |
| Aurora dark | 16.0 | 8.5 | 10.8 | 10.8 | 4.5 | 10.4 | 6.8 | 10.5 |

As painted (test `every_look_meets_its_contrast_floors_as_painted`): the kit's tokens after the
mapping, every text colour (strong, base, weak, muted, faint, the four statuses and stale) on the surface
and on both raised layers it sits on, ink on the primary button, control edges and the focus ring.
The lowest of each:

| Look | lowest text | lowest control edge or focus ring |
|---|---|---|
| Dafrion dark | 5.27 (failure on layer 2) | 3.88 (control edge on layer 2) |
| Dafrion light | 4.58 (success on layer 2) | 4.04 (control edge on layer 2) |
| R3AKT light | 7.09 (warning on layer 2) | 6.05 (control edge on layer 2) |
| Enterprise Light | 5.07 (failure on layer 2) | 3.74 (control edge on layer 2) |
| Aurora dark | 5.68 (failure on layer 2) | 3.72 (control edge on layer 2) |

| Item | Result | Evidence |
|---|---|---|
| DUK-09 Theme switching without controller or semantics changes | **Shown** | Test `switching_theme_changes_no_controller_or_semantics`: with M2's read in flight, the look is switched through all five looks and dense; after each, the view descriptor, the location, the requests in flight and every element's path, role, name and focusability are the same as before, and the answer still arrives. Same code path: `render.rs` never names a theme (`ThemeId`), and `app.rs` (the controllers' side) never sees the look; themes differ only in the tokens `render::kit` reads. At run time: the gallery's Theme button. |
| DUK-11 Screenshot gallery for every reference state | **Shown; review not done** | `evidence/visual/`: empty, loading, populated (list and movie), error, forbidden, stale in Dafrion dark and Enterprise Light light (`<look>-<state>.png`); the movie page in Dafrion light, R3AKT and Aurora; dense (`dafrion-dark-dense-populated-list.png`); narrow at 420 pt (`enterprise-light-narrow-populated-*.png`); loading under energy saving (no spinner). Forbidden is the server refusing Reader's delete (`reader-delete`), error is the store failing (`failure`), stale is the network cut with earlier data (`out-of-reach`). The Phase 1–4 screenshots in `evidence/` are regenerated in the new Dafrion tokens. Only these combinations are committed; the gallery shows the rest. |
| DUK-11 Design review evidence | **Not checked: needs a design review** | Typography, alignment, visual hierarchy and motion need a person (§5: screenshot tests cannot certify aesthetic quality). |
| DUK-13 Stable screenshot regression | **Shown** | `tests/visual.rs` (part of `cargo test`) captures all 21 with the client binary and compares them with the committed PNGs: identical bytes pass; otherwise at most 0.02 % of RGBA bytes may differ (ten times the 0.002 % Phase 0 measured between lavapipe and this GPU). On this machine all 21 are byte-identical run to run. It caught a real instability on its first run: the stale panel showed the wall-clock time (fixed with `DIONYSUS_CLOCK`). Not run on lavapipe or another GPU here, so the tolerance is from Phase 0's measurement, not a new one. |
| §5 Tokens and five themes, surface and accent | **Shown** | `dionysus-theme`: Dafrion #0D1D2B / #67E8F9 (Dafrion desktop's product theme), R3AKT #F5F7F2 / #24591A, Enterprise Light #F0F3F8 / #355CC9, Aurora #0A1523 / #4ED9E3, each accent on the primary action (test `primary_actions_carry_the_accent`). Yara (§5's fifth row) #06142F / #64BEFF is built from REM's Night ops tokens (`yara_is_rem_night_ops`, `yara_is_selectable_and_painted_from_its_tokens`); its screenshots are not captured. |
| §5 Text contrast ≥ 4.5:1, control borders ≥ 3:1 | **Shown** (tables above) | Tests `every_theme_meets_its_contrast_floors` (tokens) and `every_look_meets_its_contrast_floors_as_painted` (the kit after mapping). Placeholder text ("empty" on a value the server left empty) is the kit's `text_faint` (3:1 by default), mapped to muted and held to the text floor. |
| §5 R3AKT: text ≥ 7:1, borders ≥ 4.5:1, tint #92CB79 only behind text | **Shown, one gap** | Same tests, with R3AKT's floors; test `r3akt_is_light_with_2pt_borders_and_its_tint_only_behind_text`. R3AKT's text fields have a 2 pt edge: the kit draws a field's edge as its input elevation ring, and `render::kit` sets that ring's spread to the theme's border width (`Elevation::with_input`) when it is above 1 pt; the 1 pt themes keep the kit's hairline. Test `r3akt_fields_have_a_2pt_edge`; `visual/r3akt-light-populated-movie.png`. Buttons keep the kit's ring: §5 asks it of fields. |
| §5 Focus independent of colour | **Shown** | Every rune-kit focus indicator is a 2 pt ring offset outside the control (buttons, switches, checkboxes; text fields now mapped to 2 pt outside), a change of shape; the focused element is also flagged `focused` to assistive technology (`tree-keyboard-end.json`). Ring contrast ≥ 3:1 on every surface (tables). Test `focus_is_shape_not_only_colour` checks the tokens; `keyboard-end.png` shows the ring on Back. Not measured in pixels. |
| §5 Status not by colour alone | **Shown** (since Show) | Each ending has its own words (test `each_ending_looks_distinct`); stale says "Earlier data, received at …". |
| §5 Reduced motion and energy saving | **Shown** | Test `reduced_motion_and_energy_saving_remove_continuous_animation`: under either, no spinner (pending is said in words and marked busy); `Cx::reduced_motion` makes Rune's travel jump; the kit's control and overlay springs shorten to 0.1 s (reduced) or none (energy saving), test `reduced_motion_and_energy_saving_shorten_or_remove_animation`. `dafrion-dark-energy-saving-loading.png` against `dafrion-dark-loading.png`. Energy saving removes animation only; it does not change polling (5 s over HTTP) or frame pacing. |
| §5 Animation never delays information | **Shown** | Test `animation_never_delays_an_answer_or_implies_success`: under each motion preference the answer is in the tree in the frame it is delivered. No data enters with an animation; the only animation is the spinner and the kit's hover and press. |
| §5 Animation never implies unconfirmed success | **Shown** | Same test: a change whose answer was lost says "not known to be done" and nothing says saved; a save is shown only as the server's answer (Work 2.5). |
| §5 Light and dark, dense and narrow | **Shown** | As DUK-11. Narrow at 420 pt was broken before this phase (navigation and the name column cut off) and is fixed. Dense halves spacing only; control sizes stay. |
| §5 Typeface, weight, size, line height; elevation; gradients, glow; icon sizes | **Not checked** | Not mapped: the kit's own type ramp, shadows and icons in every theme. Aurora has no glow. |
| §5 Motion recordings reviewed | **Not checked: needs a design review** | No recording made. |

Not checked in Phase 5: design review of the gallery and the screenshots (a person); Yara; fonts per theme; capture on lavapipe or a second GPU; the
system reduced-motion preference read live on a desktop (only the flag and the `Cx` override are
exercised); high-contrast system themes (`Kit::forced`); performance under energy saving (DUK-12).

## Advanced visualization (DUK Phase 6): the model diagram

Date: 2026-11-28, same host and Rune revision as above. One diagram editor, read-only, proven on
Filmology's own model descriptors (`digitalrust_conformance::filmology::MODEL`: 9 entity types, 5
relationships). No BPMN, maps or charts.

What was built:

- **`dionysus-visualization`** (`crates/dionysus-visualization`, depends only on `digitalrust-core`;
  no renderer): `Graph::from_model` (entity types as nodes; 6 inheritance and 5 relationship edges
  with kind, roles and UML multiplicity), ports (where an edge leaves its node), a deterministic
  layered layout (supertypes above subtypes, composition parents above parts, aggregations and
  associations unranked; barycentre ordering; parallel edges spread apart), edge-label placement
  that avoids nodes and earlier labels, hit-testing (nodes over edges, edges within a screen-constant
  tolerance), selection, a `Viewport` (zoom about a point between 25 % and 300 %, pan that always
  keeps 48 points of the diagram in view, fit, reveal), edge heads, and the inspector's property
  view model. 13 unit tests.
- **The diagram view** (`src/diagram.rs`): drawn with Rune's `Shape` (lines and heads) under
  absolutely placed elements (nodes, edge labels, role and multiplicity labels), in the look's
  tokens. Composition: filled diamond at the parent; aggregation: hollow diamond; inheritance:
  hollow triangle at the supertype; association: a thinner plain line. Every edge's label also says
  its kind. Its location is `ModelDiagram` / `ViewKind::Diagram`, reached by the shell's *Model*
  button; Back works as for every view.
- **One controller** (`app::DiagramController`, `DIAGRAM`): the view's commands are gestures on it,
  routed by action key. Its keys are `show` (the diagram) and one `list_<type>` per entity type with
  views, leading to that type's List Report: the inspector's *Open the movies list* (and dates,
  directors, actors). No key leads to a server operation, so the diagram cannot change the model.
  Zoom, pan, selection and list-or-drawing are the view's own state in `Ui::diagram`, not the
  controller's, and send nothing.
- **Client-core change**: `ViewKind::Diagram` (`crates/digitalrust-client-core/src/view.rs`), so the
  runtime's navigation and Back cover a handwritten view. Nothing in the main workspace matches on
  `ViewKind` exhaustively.
- **Header**: the shell gained the *Model* button, so every Phase 1–5 screenshot and reference
  screenshot was regenerated (`bash evidence.sh`, `DUK_BLESS=1`).

| Check | Result | Evidence |
|---|---|---|
| Nodes are entity types, built from the server's `Model` | **Shown** | Test `the_diagram_shows_filmologys_model_as_named_focusable_elements`: one focusable node per type in `MODEL.types`, named "Movie, concrete" (and "selected" when it is); `filmology_becomes_nine_nodes_six_inheritance_and_five_relationship_edges`. |
| Inheritance shown | **Shown** | Six "X extends Y" edges with hollow triangles at the supertype; abstract types say "abstract" (`visual/dafrion-dark-diagram.png`). |
| Edges labelled with kind, roles and multiplicity; composition, aggregation, association drawn distinctly | **Shown** | R4 is named "R4 aggregation: Director director 1, Movie movies 0..*"; labels "director 1" and "movies 0..*" beside the ends. Distinct heads and widths as above, plus the word on every label, so the kind is never by shape alone either. Test `every_edge_is_labelled_and_names_cover_no_node_or_other_name`. |
| Zoom and pan, mouse | **Shown** | Test `the_mouse_selects_pans_and_zooms`: a drag on the background pans by its travel; the wheel zooms about the pointer and stops at 300 %. Pan and zoom limits: `panning_never_loses_the_diagram`, `zoom_keeps_the_anchor_and_stays_within_limits`. `visual/dafrion-dark-diagram-zoomed.png` (131 %). |
| Zoom and pan, keyboard | **Shown** | Arrow keys pan by 40 pt, + and − zoom by 1.25, 0 fits; also *Zoom in*, *Zoom out*, *Fit* buttons. Test `keyboard_drives_the_diagram_and_its_command`. |
| Select nodes and edges, mouse | **Shown** | Same mouse test: a press on Movie selects it, on R1's line selects R1, on empty space clears. `selection_follows_presses_at_any_zoom`. |
| Select nodes and edges, keyboard; focus visible, not by colour alone | **Shown** | Tab reaches every node (reading order) and edge label; Return or Space selects; Escape clears. Focus is the theme's 2 pt ring outside the element (`evidence/keyboard-diagram-end.png`, on R4). Selection is a 3 pt border (nodes) or 3.5 pt line and 2.5 pt label border with bold words (edges), plus "selected" in the node's text and in every selected element's accessible name. |
| Property inspector | **Shown** | Node: entity type, kind, extends chain, own values with type and restrictions, inherited values, value references, roles. Edge: relationship, kind, both ends with role and multiplicity, and *Select* buttons for its ends. `visual/dafrion-dark-diagram-node.png`, `visual/enterprise-light-diagram-edge.png`, `evidence/diagram-edge.png`. `the_property_view_model_shows_own_and_inherited_values`. |
| Model-driven command through the view's one controller (DUK-04) | **Shown** | *Open the movies list* raises `Choose { action: "list_movie" }` on `ModelDiagram`; the key leads to MovieClient's List Report, which loads Film One; Back returns to the diagram (keyboard test). Test `the_diagram_has_one_controller_and_changes_nothing`: every `ModelDiagram` key is a client view; `diagram.rs` reaches the app only through `s.app.gesture(DIAGRAM, …)` and never the client, server or transport; selecting sends nothing; `dionysus-visualization`'s manifest names no renderer. |
| Read-only | **Shown** | No key from the diagram reaches a server operation (same test); no edit affordance exists. |
| Renderer-native drawing within the themes | **Shown** | Colours are the kit tokens mapped from `dionysus-theme` (`render::kit`); dark and light references above. |
| Accessible structure: named, focusable nodes and edges | **Shown** | AccessKit tree (`evidence/tree-diagram-edge.json`) and over AT-SPI (`evidence/atspi-tree-diagram.txt`, the Phase 0 probe on Xvfb): a panel "Filmology model diagram: 9 entity types, 11 edges" holding 9 node buttons and 11 edge buttons, each named in words. Found on the way: `El::role_description` made every such element answer AT-SPI with "Unknown method GetRoleName", so the diagram does not use it. |
| List alternative | **Shown** | *Show as list*: every type and edge as a named button, same selection and inspector (`evidence/diagram-list.png`, `tree-diagram-list.json`, test `the_list_alternative_names_every_node_and_edge`). |
| Keyboard script (DUK-13) | **Shown** | `evidence/keyboard-diagram.json`: from the movie list, 6 Tab to *Model*, Return; 15 Tab to Movie, Return; + +; Up; 15 Tab to R4, Space. End state `keyboard-diagram-end.png`, `tree-keyboard-diagram-end.json`. |
| Screenshot regression (DUK-13) | **Shown** | Four entries added to `tests/visual.rs` (25 in all): `dafrion-dark-diagram`, `-diagram-zoomed`, `-diagram-node`, `enterprise-light-diagram-edge`; byte-identical run to run here. |
| DUK-12 60 FPS, frame-time distribution, startup, RSS, binary size | **Shown headless, with caveats; windowed not measured** | Table below. |
| Real screen reader on the diagram | **Not checked** | Needs a person with Orca or NVDA. |
| Reuse of existing Dafrion or R3AKT diagram algorithms (§8) | **Not checked** | Their interfaces were not reviewed; the algorithms here are new and small. |

DUK-12, the diagram. Workload: `--scene diagram`, then 7.5 s of scripted input at 60 Hz on the
drawing, so nearly every frame changes: 2 s of notched-wheel zoom in and out about the pointer,
2 s of trackpad pans, then a press and arrow-key pans with + and − zooms (generated script, 273
events). Named resolution: 1000 × 760 pt at device scale 2 (2000 × 1520 px), Intel Arc (Meteor
Lake) over Vulkan, Linux x86_64. Release build with `--features rune/tooling` (Rune's headless
tooling in a release binary; no other change), headless on the GPU, virtual 60 fps clock, three runs:

| Measure | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Frames | 452 | 452 | 452 |
| UI-thread CPU per frame, p50 | 0.31 ms | 0.40 ms | 0.34 ms |
| p95 | 3.26 ms | 3.42 ms | 2.91 ms |
| p99 | 5.19 ms | 6.25 ms | 4.10 ms |
| max (the first frame) | 18.3 ms | 18.6 ms | 17.8 ms |
| Frames over 16.67 ms after the first | 0 of 451 | 0 of 451 | 0 of 451 |
| Peak RSS | 185 MiB | 184 MiB | 184 MiB |

Startup, three bare starts on the diagram (process start to the PNG written, one frame): wall
0.29 to 0.30 s; Rune reports GPU init 125 to 139 ms and first frame 17.7 to 18.7 ms; peak RSS
165 MiB. Binary: release `dionysus-ui-rune` 39.2 MB (37.4 MiB) without `rune/tooling`, the way it
ships (stripping removes nothing further). Release build of the client from cold: 2 min 32 s, peak
RSS 2.9 GiB. For comparison, the debug build on the same workload: p50 4.3 ms, p95 40.2 ms, p99
46.3 ms, 35 of 451 frames over budget (zoom frames re-shape every label at the new size).

Caveats: these are CPU times per frame on the UI thread (view, layout, text, paint, submit), not
present-to-present intervals, and GPU time is not included; Phase 0's windowed interval figure is
the other measure. The windowed measure was attempted (`--window-script` on Wayland and on X11 here)
and failed: in this session the window never drew a frame and printed nothing (Vulkan
initialised; cause not found), so frame intervals on a real display, Raspberry
Pi and Android are **not measured**. The same headless run under energy saving was not made.

Not checked in Phase 6: windowed frame intervals and the display's vsync; a real screen reader on
the diagram; Dafrion or R3AKT algorithm reuse; layouts of models larger than Filmology (no dummy
nodes for long edges, `shortcut:` in `layout`); a resizable diagram (fixed 600 × 480 pt viewport,
`shortcut:` in `diagram.rs`); narrow windows (the inspector wraps under the drawing, not
screenshotted); touch pinch (only `on_wheel` is handled); a design review of the diagram.

## Graph engine gallery (DigitalRust #58)

Date: 2026-11-30, same host and Rune revision as above.

- **One graph renderer** (`src/graph_view.rs`): edges and heads in one `Shape` (a `Link` draws an
  open arrow at its `to` end), node elements, end labels, edge pills, zoom badge and focus ring,
  laid out in `select::tab_order`. The Filmology diagram (`src/diagram.rs`) and the gallery both
  draw through it; each keeps its own state, keys, wheel and background drag. All 27 reference
  screenshots stayed byte-identical (`cargo test --test visual`: "same bytes" for each).
- **The gallery** (`src/bin/dionysus-graph-gallery.rs`), generic fixtures only: Small model
  read-only and editable, Stress 100, Stress 1,000 (seed 7). Ctrl or Shift multi-select, Alt+arrows
  along edges, Escape clears. Editable: a node drag is a presentation move (`Moves`), logged once;
  Connect, Delete and Rename are proposals. An in-memory host answers on *Let the host answer*:
  it refuses a link that closes a cycle ("a cycle is not allowed here"), judges staleness by the
  view's own `refresh` rule, otherwise publishes a new revision; *Simulate a change by someone
  else* renames a node so a waiting proposal goes stale. Selection and moves follow ids across
  snapshots. 7 tests in the binary.
- **Screenshots** (`evidence/graph-gallery/`, headless, `bash evidence.sh`): `small-readonly`,
  `small-editable-events` (one move, one accepted, one refused, one waiting), `small-editable-stale`,
  `stress-100`, `stress-1000`.
- **Frame timing** in a real window: `target/release/dionysus-graph-gallery --bench stress-100`
  (or `stress-1000`) pans every frame for 300 frames, times them with Rune's `on_frame_encoded`
  (first 30 dropped) and reads peak RSS (`VmHWM`). Release build, Linux, Intel Arc (MTL), 60 Hz,
  two runs each:

| Fixture | Build + encode p50 / p95 | Frame interval p50 / p95 | Peak RSS |
|---|---|---|---|
| Stress 100 | 2.38 / 3.45 ms; 2.49 / 3.51 ms | 16.67 / 16.98 ms; 16.67 / 17.00 ms | 59.4 MB; 59.5 MB |
| Stress 1,000 | 26.44 / 29.18 ms; 26.80 / 30.00 ms | 38.89 / 49.47 ms; 39.56 / 51.07 ms | 114.8 MB; 114.1 MB |

Stress 1,000 misses the 60 Hz budget (about 20 to 25 frames a second while panning): every node
and label is an element each frame, on screen or not. Not checked: GPU time, input latency, a
debug build's numbers (several times slower), a screen reader on the gallery, rubber-band selection.

### Closing check of #58, 2026-12-31

Each scope item and acceptance criterion read against the code, and the gaps filled. Paths are
under `crates/dionysus-visualization/src` unless they start with `src` or `tests`.

| Scope item | Where | Test |
|---|---|---|
| Typed snapshots, stable node and edge ids | `lib.rs` `Graph`, `Node`, `Edge`; `edit.rs` `Snapshot`, `ItemId` | `refresh_follows_ids_and_marks_touching_proposals_stale` |
| Ports | `lib.rs` `Rect::port`, `line`; named by their edge's id, as no port has an id of its own | `ports_lie_on_the_node_edges_and_parallel_edges_are_apart` |
| Grouping | `galaxy.rs` clusters; `architecture.rs` nested groups. A plain `Graph` has none | the tests of those modules |
| Layout strategies | `lib.rs` `layout`, `galaxy.rs` `Galaxy`, `impact.rs` `project`, `architecture.rs` `figure`: one function each, no strategy trait | `stress_layout_is_deterministic_and_timed` and each module's own |
| Hit-testing, selection, multi-selection | `lib.rs` `hit`; `select.rs` | `hit_testing_finds_nodes_then_edges_then_nothing`, `press_replaces_toggles_and_adds`, `rubber_band_takes_whole_nodes_and_edges_even_reversed` |
| Host-controlled commands and events; presentation apart from meaning | `edit.rs` `Moves`, `Proposal`, `HostAnswer`, `EditEvent` | `a_move_changes_the_layout_and_proposes_nothing`, `answers_update_state_and_log` |
| Pan, zoom, fit, keyboard | `lib.rs` `Viewport`; `select.rs` `tab_order`, `along`; keys in the gallery | `zoom_keeps_the_anchor_and_stays_within_limits`, `panning_never_loses_the_diagram`, `the_mouse_and_keys_drive_the_drawing` |
| Semantic zoom | `galaxy.rs` names; `src/graph_view.rs` `ROWS_FROM_ZOOM` hides a class box's rows | `names_follow_the_zoom_and_search_ignores_case`; the class box rule has no test |
| Edge routing, labels | `lib.rs` `route`, `labels`: straight lines side by side; bent lines in the canvas and the impact view | `every_edge_is_labelled_and_names_cover_no_node_or_other_name` |
| Drag, connect | `src/graph_view.rs` `drag_node`, `connect` (two selected nodes, not a drag from a port) | `the_mouse_and_keys_drive_the_drawing`, `the_host_refuses_a_cycle_and_accepts_otherwise` |
| Undo and redo hooks | **Added:** `GraphEditor::undo_move`, `redo_move`, Ctrl+Z and Ctrl+Shift+Z, for moves. Changes of meaning are undone as inverse proposals in the class and architecture editors (`History`), without redo; a plain graph has no inverse of a delete | `moves_are_undone_and_redone_in_the_view_only`, `undo_skips_a_node_that_is_gone` |
| Layout persistence | `edit.rs` `pins`, `load_pins`; `src/graph_view.rs` `view_state` | `model_diagram_pins_round_trip_through_a_view_state` |
| Incremental updates | `src/graph_view.rs` `adopt`: selection, moves and camera stay by id, the rest is laid out again. GalaxyView also keeps every star's place | `an_external_change_keeps_selection_and_moves_by_id_and_marks_stale` |
| Theme tokens; custom node and edge looks | `Skin`. **Added:** `graph_view::drawing_with` and `Custom`; scene `small-custom` | `custom_drawing_keeps_names_places_and_selection` |
| Layout seeds, SVG export | the layered layout is deterministic and takes no seed, the generated fixtures do; `class.rs` `svg` writes any `Graph` | `svg_export_is_deterministic_and_complete` |
| Dafrion's algorithms assessed, nothing linked | The reuse runs the other way. Dafrion Studio (commit `69bab3f6`) builds its Galaxy on `dionysus_visualization::galaxy` and its Impact on `impact_view`, and ADR-023 merged the two layered layouts into `digitalrust-view` | `shared_layout_crosses_no_more_than_the_layouts_it_replaced` |

| Acceptance criterion | Result |
|---|---|
| Gallery with read-only and editable graphs, generic fixtures | **Shown**: `small-readonly`, `small-editable-events`, `small-editable-stale` |
| Tests: stable layout, selection, hit-testing, edit events, denied and stale host updates | **Shown**: the tests above; denied `the_host_refuses_a_cycle_and_accepts_otherwise`, stale `a_proposal_goes_stale_after_someone_else_changes_its_node` |
| Tests: deterministic serialization | **Shown**: canonical text of graph and layout (`stress_is_deterministic_per_seed`); **added** `a_saved_layout_and_its_drawing_are_the_same_bytes_every_time` (view state JSON and SVG, whatever order the moves were made in, and after reading back) |
| Windowed frame times, startup, memory; limits; visual regression | **Recorded** below. **Added** to `tests/visual.rs`: `graph-small-readonly`, `graph-small-editable-events`, `graph-small-custom`, `graph-stress-100`, `graph-stress-1000`. On lavapipe and on the Intel GPU no byte of any of the five differs by more than one level |
| No WebView, JavaScript runtime, Dafrion or DAF; no replicated authority; DUK tests kept | **Shown**: `cargo tree` of both crates names none; the host alone changes the model |

**Windowed figures at commit `4fb5600`.** Dell Precision 3591, Intel Core Ultra 7 165H (22 threads),
Intel Arc Graphics (Meteor Lake-P), 30 GiB RAM, Ubuntu 26.04.1, Linux 7.0.0-56, Mesa 26.2.4, GNOME
Shell 50.1 on Wayland, 1920 × 1080 at 60 Hz and scale 1, power profile "balanced". Release build,
window 1120 × 800, `--bench` as above, three runs each, no compiler running, load average 4 to 7:

| Fixture | Startup | Build + encode p50 / p95 | Frame interval p50 / p95 | Peak RSS |
|---|---|---|---|---|
| Stress 100 | 62; 48; 51 ms | 3.78 / 6.39; 3.67 / 4.41; 3.85 / 6.24 ms | 16.67 / 16.83; 16.67 / 16.77; 16.67 / 17.00 ms | 64.7 MB in each |
| Stress 1,000 | 214; 210; 208 ms | 40.69 / 45.40; 40.36 / 45.36; 40.61 / 45.43 ms | 54.41 / 70.52; 54.59 / 71.53; 54.13 / 72.81 ms | 128.5; 129.1; 128.5 MB |

Startup is from the start of `main` to the first frame encoded: window, GPU, layout and first
frame, but not the program loader or the wait for the display.

**Limits.** 100 nodes hold 60 Hz. 1,000 nodes do not: about 18 frames a second while panning.
That is slower than on 2026-11-30 (p50 39 ms then, 54 ms now). This change is not the cause: the
gallery built from `main` at `438af68` measured 38.72 / 43.82 ms and 50.86 / 70.47 ms, beside
38.53 / 43.19 and 51.41 / 70.19 ms, and 38.25 / 43.03 and 52.06 / 70.72 ms, for this one in the same
session. A first run of the `main` build printed no report before it ended or met its 90 s limit,
and is left out. What slowed it between the two dates was not looked for.
Every node and label is an element each frame, on screen or not; drawing only what is in view is the
way out (`shortcut:` in `graph_view::drawing`). Not measured: GPU time, input latency, other
hardware, other systems.

**Checks**: `cargo test --locked --all-targets` 666 passed, none failed; `cargo clippy --locked
--all-targets -- -D warnings` clean.

## Class diagram editor (DigitalRust #59)

Date: 2026-11-30, same host and Rune revision as above.

- **Contracts, renderer-independent** (`crates/dionysus-visualization/src/class.rs`): a
  `ClassModel` of classes (attributes, operations with parameters and return types, visibility,
  abstract) and relations (inheritance, association, aggregation, composition; role, multiplicity
  and navigability at each end; a constraint). It becomes a `Graph` of UML class boxes
  (`ClassBox`, compartments placed by `class_rows`), so the one graph engine lays it out, hit-tests
  it and selects in it. Members are written and read in UML notation (`parse_member`); long or
  dotted parameter lists are elided as `(…)`. Every semantic change is a typed `ClassEdit` sent as a
  `Proposal::Class`; `ClassModel::apply` checks UML well-formedness only (names, unique names,
  multiplicities, no inheritance cycle). `ClassModel::inverse` gives undo as another proposal
  (`History`); `to_text`/`from_text` is the canonical form (a file is checked line by line and
  re-applied); `svg` exports a drawing. `MemoryHost` is a reference host for the gallery and tests,
  not part of the widget. Staleness now also compares a node's class box and an edge's kind and
  ends, so a waiting edit to a class goes stale when anyone else changes that class first.
- **The Rune widget** (`src/class_editor.rs`), reusable by any host state through
  `HasClassEditor`: draws through `graph_view` (class boxes with «abstract», dividers and rows;
  rows hidden below 40 % zoom), keeps presentation apart (drag or Shift+arrows move and pin a
  class, the handle or Ctrl+Shift+arrows resize it, Collapse, Auto layout keeping pins, Export SVG,
  pins/sizes/collapse as text), and proposes semantic edits: double-press a name or press a row
  to edit it in place (text it cannot read is shown under the field, "Not sent: …", and nothing is
  sent; an emptied row is removed), Add class, Add attribute or operation (Insert, Shift+Insert),
  Make abstract, relate two selected classes by any kind the host's `Palette` allows, a
  relation's name, constraint, ends and navigability, Delete, Undo (Ctrl+Z). With no palette it is
  read-only.
- **Filmology** (`src/diagram.rs`): the model diagram is now this editor, read-only. Classes carry
  their own values as attributes and, as operations, the operations the server describes about
  them; the inspector keeps the server's property view model plus the operations. The model is
  the component's, so no semantic edit is offered. The keyboard walk-through needed one more Tab
  each way (Auto layout and Export SVG are new tool buttons). The four diagram reference
  screenshots were re-blessed (`DUK_BLESS=1 cargo test --test visual`); the other 23 are unchanged.
- **The gallery** (`src/bin/dionysus-class-gallery.rs`): the generic order-management model (ten
  classes, every relation kind, a one-way association, a constraint) and a 100-class model, edited
  through the widget. The host's own rules: types must be in its palette or name a class, and a
  class is the part of at most one composition. *Save and reopen* writes the host's model and the
  pins as text and opens both again from that text. 7 tests in the binary, including mouse and
  keys through Rune (select, pin by dragging, edit a row in place, Return proposes, move, resize).
- **Screenshots** (`evidence/class-gallery/`, headless, `bash evidence.sh`): `order`,
  `order-events` (a pin, one accepted, two refused by the host, one waiting, a collapsed class, a
  relation selected), `order-inline-error`, `order-stale`, `order-overview` (names only),
  `order-reopened`, `stress-100`.
- **Tests**: 34 in `dionysus-visualization` (9 new for classes: notation, graph, apply and undo
  back to identical text, refusals, text round trip and bad files, host answers and staleness,
  Filmology with operations, SVG, 100-class layout), 37 in the client, 7 in each gallery binary;
  `cargo clippy --all-targets -- -D warnings` clean.

- **Frame timing** in a real window: `target/release/dionysus-class-gallery --bench` pans the
  100-class model, zoomed in so every row is drawn, for 300 frames (first 30 dropped). Release
  build, Linux, Intel Arc (MTL), 60 Hz, two runs:

| Fixture | Build + encode p50 / p95 | Frame interval p50 / p95 | Peak RSS |
|---|---|---|---|
| 100 classes | 5.30 / 6.83 ms; 5.46 / 8.04 ms | 16.66 / 16.93 ms; 16.67 / 16.97 ms | 68.5 MB; 69.0 MB |

Not checked: a screen reader on the editor, a reopen that also restores waiting proposals (they
are dropped on close), member-level staleness (an edit to one attribute goes stale when another
member of the same class changed first), drag-to-connect (relations are made from two selected
classes), SVG export of the collapsed or semantic-zoom view (the export always shows what the
layout holds, rows included unless collapsed).

## UML class diagram (DigitalRust #98)

Date: 2026-12-01, same host and Rune revision as above. Conventions follow diagram-design
`type-uml-class.md` (MIT, Cathryn Lavery); no artwork copied.

- **Vocabulary** (`dionysus-visualization`): two new `EdgeKind`s, `Realization` (interface to
  implementer: dashed 5,4, hollow triangle at the interface; ranks like inheritance) and
  `Dependency` (user to used: dashed 4,3, open arrow at the used class; ranks like a link, so the
  user sits above). `Class::is_interface` draws «interface» above the name. `ClassModel::apply`
  refuses a realization from a non-interface, onto an interface, or twice, and an inheritance or
  realization changing kind. The text form writes `interface`, `realization` and `dependency`
  (still version 1: older files read unchanged). `dashes` cuts a dashed line for any renderer.
- **Legend and budget**: `LEGEND` lists all six relations in words; the Rune editor draws each as
  a sample under every class diagram, and `svg` writes it under the drawing. `over_budget` notes
  more than 7 classes, 8 relations or 5 rows in a compartment; the editor and the SVG show the
  notes instead of hiding anything. Filmology's model (9 classes, 11 relations, Movie with 6
  attributes and 6 operations) now shows four notes.
- **Shared layout fixes** found by the geometry test: neighbours in one row joined by an edge now
  sit far enough apart for that edge's labels (was a fixed 48 pt), and end labels sit clear of the
  name pill on the line (was 10 pt off the line, overlapping the pill on horizontal edges). The
  four Filmology diagram reference screenshots were re-blessed for this and for the legend.
- **Gallery**: fixture *UML class, read-only* (`class::checkout`): seven classes, one abstract,
  one interface, one relation of each of the six kinds. Scenes `uml` (Dafrion dark, the interface
  selected) and `uml-light` (Enterprise Light) in `evidence/class-gallery/`.
- **Tests**: `realization_and_dependency_are_checked_drawn_and_read_back` and
  `the_checkout_diagram_has_no_overlap_at_full_zoom` (no two classes, no label and class, no two
  labels intersect; every row fits its box; within budget) in `dionysus-visualization` (53 pass),
  `the_uml_scene_is_read_only_within_budget_and_names_every_kind` in the gallery (8 pass); client
  suite and visual regression pass; `cargo clippy --all-targets -- -D warnings` clean.

Not checked: orthogonal elbow routing and bridges (edges stay straight), member overflow as a "…"
row (the editor needs every row, so the budget note asks instead), an accent for the focal class,
omitting an empty compartment (an empty one stays a row high so rows can be added), «interface»
together with "selected" crowds the name compartment when selected, a screen reader pass.

## Structure and architecture diagrams (DigitalRust #63 read-only, #81–#88)

Date: 2026-12-01, same host and Rune revision as above. Conventions follow diagram-design
(`type-architecture`, `type-it-state`, `type-high-level`, `type-deployment`, `type-nested`,
`type-layers`, `type-architecture-delta`, `type-medallion`; MIT, Cathryn Lavery); no artwork copied.

- **One renderer-independent module** (`crates/dionysus-visualization/src/architecture.rs`): a
  host gives a `Landscape` of scopes (zones, phases, tiers, layers, nested levels), components
  (tag, note, versioned artifacts, replicas, pain point, external, focal) and links (label,
  dashed, focal), by stable id. `Landscape::check` refuses outside data that does not hold
  together (empty or repeated ids, unknown scopes, parents or link ends, a scope inside itself).
  `figure(notation, landscape)` lays it out for one of eight notations and `delta(before,
  after)` compares two; both return a `Figure`: a display list of blocks, wires and text runs
  with its legend and over-budget notes. Rune and `svg` only paint it.
- **Layouts**: architecture (zones and unzoned components ordered by flow, one column per rank
  inside a zone), IT current state (phase zones as columns, cross-cutting bars under them),
  high level (a phase banner, a dashed external sources zone, the cluster around the in-house
  phases, cross-cutting bars), deployment (dashed zones, typed nodes with replica badges and
  versioned artifact chips), nested (recursive containment, the sibling axis alternating by
  depth), layer stack (equal bands with tag, name and note, and the direction arrow), medallion
  (tier cards with tool, format and writer, promotions between them) and architecture delta
  (Before · Changes · After from one union layout, so an unmoved component sits at the same
  place in both panels and a moved one has a slot in each of its zones). Wires are orthogonal:
  a Z into the next column, a bracket within a column, otherwise over the top in their own lane;
  several wires on one side of a box fan out.
- **Delta ledger** (`ledger`): ADDED, REMOVED, CHANGED (name, tag, note, artifacts or replicas;
  a link's label or dash), MOVED (another zone) and REWIRED (other ends), each with a symbol on
  its object and a dashed outline when removed: never colour alone. Too wide to fit, a delta
  opens at 80 % with a visible hint to pan, rather than shrinking its labels.
- **Budgets** as notes, never by dropping objects: architecture 3 zones and 8 components,
  current state 4 zones, 5 components a zone and 3 bars, high level 6 phases and 3 connections
  out of a node, deployment 3 zones, 6 nodes, 9 artifacts and 8 paths, nested 6 levels, layer
  stack 6 layers, medallion 6 tiers, delta 8 components, 10 relationships and 8 ledger entries;
  accents 2 (1 in a nested or layer stack). What a notation does not draw (links in a nested,
  components in a layer stack or medallion) is said in a note.
- **Rune** (`src/architecture_view.rs`): ArchitectureCanvas, read-only. Every block is a
  focusable button named for assistive technology (its tag, note, replicas, artifacts, pain
  point, external, focal and delta status in words); every labelled wire is a focusable pill;
  *Show as list* names every element and connection, unlabelled wires included. Arrows pan,
  + and − zoom, 0 fits, Escape clears, the wheel zooms; *Export SVG*; the legend and notes under
  the drawing. No motion, so reduced motion holds trivially.
- **Gallery** (`src/bin/dionysus-architecture-gallery.rs`): one generic fixture per notation
  (web shop, statistics office, analytics stack, production, blast radius, application stack,
  order flow v1 → v2, survey data tiers); 16 scenes, each notation in Dafrion dark and
  Enterprise Light, in `evidence/architecture/`.
- **Tests**: 5 in the module: the geometry test over all eight figures (no two nodes, bands or
  ledger lines overlap; every text run inside its block and no wider than its room; chips inside
  their nodes; no label over a node or another label; no wire through a node; within budget; a
  legend), determinism and SVG names, containment and flow order, the delta's ledger and stable
  positions, refused snapshots and budget notes. 2 in the gallery through Rune (every scene,
  a press selects and names, keys, the list names everything). 57 pass in
  `dionysus-visualization`, the client suite and visual regression pass;
  `cargo clippy --all-targets -- -D warnings` clean.

Deviation, for the maintainer: #87 names ImpactView as the delta's host. It is drawn on the
architecture canvas here, because ImpactView's `compare` merges both snapshots into one graph and
has no moved or rewired, which the delta's vocabulary requires; ImpactView is unchanged.

Not checked: the editing half of #63 (create, connect, snap, alignment, pinned auto-layout,
occurrences, undo), bridges where wires cross, a top or bottom entry for mostly vertical wires,
chevron shapes (the banner is a row of bands), icons, per-component colour overrides, the
architecture containment variant's administrative bands (a nested scope in a columns notation
is ignored there), a screen reader pass, and frame timing for large figures.

## ArchitectureCanvas creation (DigitalRust #63)

Date: 2026-12-01, same host and Rune revision as above.

- **Metamodel and offers** (`crates/dionysus-visualization/src/canvas.rs`): the host gives a
  `Metamodel` of element kinds (scope or component, the scope kinds each may be created in, a
  tag) and link kinds (the element kinds each may start and end at, dashed or not). Scopes,
  components and links carry a `kind`. `toolbox` places each element kind for the selection (in
  it, in its scope, at the top level, else in the first scope that allows it) or says why it
  cannot go anywhere; `quicklinks` lists, from a selected element, every valid link to a new
  element (only where one may be placed) or to an existing one not already joined by that link
  kind. Nothing invalid is offered.
- **Proposals, not mutations**: a choice is a `CanvasEdit` (`Create`, `CreateLinked`, `Connect`)
  sent as `Proposal::Canvas` with fresh ids. `Metamodel::check` refuses unknown kinds, a wrong
  place, a component as a parent, wrong link ends, a self-link and taken ids, each with a
  reason; `CanvasHost` (reference only) applies the metamodel and its own rule and publishes a
  revision, or says stale for an older one.
- **Automatic layout on every creation**: `ArchitectureView::adopt` lays the whole figure out
  again from the host's new landscape, fits it in view and selects the element just created.
  Layout keeps the mental map: a component no link touches no longer sets its zone's place in
  the flow and joins its zone's last column, and zones are ordered by the mean rank of their
  linked members, so one new element cannot swing a zone ahead of the others.
- **Rune**: a toolbox beside the canvas (each kind enabled only where it may go, with "in
  Services" or "Not here: …" in words), a `+` quicklink handle on the selected element (Insert
  opens it, Escape closes it) with a menu of valid links ("SQL → new Store", "← calls from new
  Service", "SQL → Search index"). `HasArchitectureView::proposed` lets a host answer at once.
- **Gallery**: *Create (editable)*, the web shop with its metamodel; scenes `create`,
  `create-quicklink`, `create-after` (three creations, laid out again each time, over budget by
  one and saying so) and `create-light`, in `evidence/architecture/`.
- **Tests**: 3 in `canvas` (toolbox per context, quicklinks per element, host accepts, goes
  stale and refuses with reasons), 1 in `architecture` (after each of five creations the figure
  passes the geometry test, the new element is drawn, unlinked creations keep the zone order),
  1 in the gallery through Rune (press a service, open its quicklink, pick "SQL → new Store":
  accepted, laid out again, the store drawn in the data zone and selected; the toolbox adds a
  service; with no service zone the tool is disabled and creates nothing). 61 pass in
  `dionysus-visualization`; client suite and visual regression pass; clippy clean.

Not checked: renaming, deleting, moving or resizing created elements, drag-to-connect, snapping,
alignment, pinned elements surviving auto layout, occurrences apart from model identity, undo,
creation in the nested, layer stack and medallion notations through the gallery (the API allows
it; only the architecture fixture has a metamodel), and a screen reader pass.

## ArchitectureCanvas editing by id (DigitalRust #63)

Date: 2026-12-02, same host and Rune revision as above. Reference: Dafrion's rule that every
element and relationship in a diagram keeps a stable id and that selecting it opens the original
for inspection and editing (`Dafrion/diagramPlan.md`).

- **Edits by stable id** (`crates/dionysus-visualization/src/canvas.rs`): `CanvasEdit::Set`
  (an element's name, tag or note, a link's label: `Field`), `CanvasEdit::Move` (an element
  into another scope or the top level) and `CanvasEdit::Delete` (a link; a component with its
  links; a scope only when empty). `Metamodel::check` refuses an empty name, an unchanged value,
  a link's tag or note, an unknown id, a place the metamodel does not allow, a scope into itself
  or its own scopes, and a scope that still holds elements, each with a reason; `title` names the
  edit in words ("Delete Order service and its 2 links"). `value` and `place_of` read an element.
- **Rune** (`src/architecture_view.rs`): an inspector beside the canvas names the selection's
  id and kind and edits its name, tag and note (a link: its label); Return in a field or *Apply*
  proposes what changed, one proposal per field; *Move to …* lists only the places the metamodel
  allows; *Delete* and the Delete key delete. Dragging an element and letting go over another
  scope moves it there (drawn under the pointer while dragged; the host refuses a wrong scope with
  its reason and nothing changes). Dragging the background pans every ArchitectureCanvas, and a
  click on empty space clears the selection. A read-only canvas names the selection's id in its
  status line. Every edit is a `Proposal::Canvas` the host answers; the figure is laid out again
  from the published revision and the selection follows the id.
- **Undo** (`canvas::inverse`, `canvas::History`): the inverse of each edit is kept while it
  waits and becomes undoable once the host accepts it. *Undo* or Ctrl+Z (⌘Z) proposes it,
  titled "Undo: …", and the host may refuse it like any other edit. A creation's inverse is a
  delete, a set or move's puts the old value or place back, and a delete's is
  `CanvasEdit::Restore`, which puts the element and its links back at the indices they had, so
  the layout is the same as before. An undo is not itself undoable, so undoing again steps
  further back; there is no redo.
- **Inspector fields survive a revision**: fields the person edited and has not sent yet keep
  their text when the host publishes a new revision, so *Apply* with several fields edited sends
  each of them (tested through Rune). *Move to …* leaves out a scope's own scopes.
- **One example per notation**: `models::example` lays out each notation's fixture; the
  architecture gallery and the showcase both draw from it.
- **Gallery**: scene `edit` (Orders service renamed, the inspector showing its id) in
  `evidence/architecture/edit.png`. The six model-diagram reference screenshots were re-captured
  for the hint line's new wording ("Drag or arrows pan"); nothing else in them changed.
- **Tests**: 2 in `canvas` (each edit accepted with its title, the landscape changed by id, every
  refusal with its reason, refusals change nothing; undoing seven accepted edits newest first puts
  the landscape back exactly, a refused edit is not undoable, an id taken again is not restored);
  3 in the gallery through Rune (typing a new
  name and Return renames; dragging a service onto the data zone is refused with the reason, onto
  a new service zone moves it; the Delete key deletes a link; the inspector's Delete removes an
  element and its links; dragging the background pans the delta and a click clears; *Undo* and
  Ctrl+Z restore a deleted service with its links and select it, move a service back and undo a
  rename and a creation, then the button is disabled). 71 pass in
  `dionysus-visualization`; client suite and visual regression pass; clippy clean.

Not checked: redo, free positioning (pins) inside a scope, drag-to-connect, editing facts,
artifacts, replicas or the external and focal flags, editing in notations other than the
architecture fixture (only it has a metamodel; the other diagrams stay read-only and show ids),
an answer that arrives later (with a host that answers later, *Apply* on several fields sends
them at one revision and all but the first go stale), and a screen reader pass.

## Graph, UML and ER editing by id (showcase)

Date: 2026-12-02, same host and Rune revision as above.

- **Shared graph host**: the graph gallery's in-memory host moved unchanged into
  `dionysus-visualization` as `edit::GraphHost` with `edit::apply` (rename, connect, delete;
  links stay acyclic; stale by revision and touched items). The gallery uses it from there, so
  the rules live once; its renamed-node size uses the crate's `node_size`, which ends the
  gallery's `shortcut:` copy of it.
- **One graph editor** (`src/graph_view.rs`, `GraphEditor`): the editing state an owning view
  keeps over a host's graph (shown snapshot, presentation moves, selection, waiting proposals, the
  name field) and its actions (select, rename, connect, delete, node drag). The graph gallery and
  the showcase both use it, so edits behave one way; a drag cancelled with Escape puts the node
  back where it was before that drag, an earlier move included.
- **Showcase graph page** (`examples/showcase.rs`): editable through `GraphEditor` and `GraphHost`. An inspector
  beside the canvas names the selection's stable id and kind; Return in the name field or
  *Rename* renames, *Connect* links the first two selected nodes, *Delete* deletes; the host
  answers at once and the selection follows the ids. Dragging a node moves it in this view only
  (logged, never sent), and dragging the background pans.
- **UML and ER pages**: editable, with a host palette each (UML: six value types and all six
  relation kinds; ER: UUID, String, Integer, Date and Decimal, association and composition); the
  class engine's well-formedness still applies. The class editor's inspector now names the
  selection's stable id (`class-id`), in every class editor; the `class-er` reference screenshot
  was re-captured for that line, nothing else in it changed.
- **Tests**: 3 in the showcase (the graph renamed, connected, an edge deleted and a cycle refused
  with the host's reason, all by id; the graph and class inspectors name the id through Rune;
  UML and ER accept an edit and the host's model changes); 1 in the graph gallery through Rune (a
  drag cancelled with Escape keeps the earlier move). The graph gallery's 8 tests pass on the
  shared editor and host; client suite and visual regression pass; clippy clean.

Not checked: undo on the graph page (moves can be undone since 2026-12-31, but this page has no
button or key for it; the class pages have the editor's own undo), adding nodes
to the graph (the host has no create), graph editing in a real window, and a screen reader pass.

## Models and dependencies (DigitalRust #97, #99–#104)

Date: 2026-12-01, same host and Rune revision as above. Conventions follow diagram-design
(`type-er`, `type-db-schema`, `type-dependency`, `type-requirement-traceability`,
`type-dp-integration`, `type-dp-security-matrix`, `type-sbgn`; MIT, Cathryn Lavery); no artwork
copied. Hosts, as the maintainer chose: share code and record the deviations below.

- **One class model, three views** (#97, #98, #99). `ClassModel` gains what ER and a physical
  schema need, in UML's own terms: attribute modifiers `{id}` and `{unique}` (with `{readOnly}`),
  SQL-sized types (`numeric(12,2)`, `varchar(80)`), a class's `package` (its SQL schema), and a
  relation's `keys` (the referenced and the referencing attribute; its constraint is the delete
  action). Keys are validated (an attribute of each end, only on associations, aggregations and
  compositions); an attribute a key uses cannot be removed; the text form writes the new fields
  only when present, so version-1 files read and write unchanged.
- **ER on the class diagram editor** (#97, `ClassModel::graph_as(ClassStyle::Er, …)`,
  `ClassEditor::with_style`): the same classes and relations at the same indices (selection,
  staleness and edits carry over), drawn as entity boxes tagged ENTITY with one field list
  ("# " primary key, "→ " foreign key), every relationship a plain named line with cardinality
  at each end (1, N, 0..1, 1..*) and ranked one side above many, the aggregate root (the class
  owning the most compositions) tagged and in the accent. ER legend in Rune and SVG.
- **Database schema** (#99, `models::schema`) from a `ClassModel`: tables in columns by
  foreign-key depth, typed columns at a fixed 24-point row height with PK, FK, UQ and NN chips
  and "null" for a nullable column, `+ N more columns` past eight, a TABLE-tagged header band,
  each foreign key from the referencing row to the referenced row in a lane of its own,
  labelled with its delete action (said in a warning tone when not stated), same-row ends fanned
  12 points apart; the first CASCADE key and the header it cascades into are the accent; a
  schema other than `public` is a dashed frame.
- **Dependency graph** (#100, `models::dependency`) from ImpactView's `Graph`: rank rows by
  depth, a fan-in badge on every node (the highest bold), external packages dashed, leaves
  lighter, one back edge from a depth-first walk marked CYCLE (dashed, accent, around the left
  of the stack), rank-skipping edges down a gap free in every row they pass. Cycles are counted
  with ImpactView's strongly connected components (`impact::components`, now crate-visible). A
  tree is called out as one.
- **Requirement traceability** (#101, `models::trace`, a `Trace` of rows): source,
  requirement, satisfied by, verified by, one row each; a missing link is a dashed cell that
  says "No linked element" or "No verification", never invented; one focal gap in the accent.
- **Security matrix** (#103, `models::matrix`, a `Matrix`): role banners, component labels with
  hints, one cell per pair saying its permission; full access filled strongest, read and write
  plain, read only lighter, no access dashed; one focal cell with a second line.
- **Data platform integration** (#102, `Notation::Integration` on a `Landscape`): sources left,
  the platform zone (bars and rows) in the middle, consumers right, cross-cutting bars under it;
  every wire carries its protocol, side ports fan 20 points apart so labels stay clear.
- **SBGN** (#104, `Notation::Sbgn` on a `Landscape`): species and 32-point process squares in
  their compartment, left to right; consumption and production with a filled arrow, reversible
  with two heads, modulation with an open circle (`Head` on `Wire`, drawn by Rune and SVG); a
  species–species or process–process arc is refused.
- **Display list additions**: notations `Integration`, `Sbgn`, `Schema`, `Dependency`,
  `Trace`, `Matrix`; `Wire::head`; swatches `StrongBox`, `WeakBox`, `CircleLine`; a node's
  depth is its fill level. Budgets as notes: schema 5 tables, 6 keys, 8 rows; dependency 9
  nodes, 14 edges, 4 ranks, 1 cycle; trace 6 rows, 1 focal; matrix 6 roles, 14 components, 1
  focal; integration 6 sources and 6 consumers; SBGN 7 species, 6 processes, 1 compartment, 16
  arcs.
- **Gallery**: scenes `er`, `er-light` (class gallery) and `schema`, `dependency`, `trace`,
  `matrix`, `integration`, `sbgn` with `-light` (architecture gallery), in
  `evidence/class-gallery/` and `evidence/architecture/`; seven new screenshot references in
  `evidence/visual/` (`class-er`, `models-*`).
- **Tests**: 2 in `class` (ER keeps indices, keys, cardinality, one root, geometry, ER legend,
  key validation and removal refused; SQL types, packages and modifiers read back), 6 in
  `models` (every figure passes the shared geometry test, is within budget, deterministic and
  names every node in SVG, at most two accents; schema rows and fan-out; the cycle, fan-in and
  downward edges; trace gaps and duplicate ids; the matrix grid and refusals; integration
  containment and SBGN heads and bipartite refusal), 1 in the class gallery through Rune. 69
  pass in `dionysus-visualization`, the client suites and visual regression pass (existing
  references unchanged), `cargo clippy --all-targets -- -D warnings` clean.

Deviations, for the maintainer: #99 names ClassDiagramEditor, and its tables come from the class
model, but it is drawn on ArchitectureCanvas's display list, because the class engine draws
straight port-to-port lines and a schema needs column-to-column orthogonal ones. #100 and #101
name ImpactView; they are drawn on the canvas (the dependency graph reuses ImpactView's graph and
cycle detection; the trace is a table ImpactView has no form for). #103 names MatrixView (#78),
which does not exist; the matrix is drawn on the canvas, a first slice of it, not the widget.

Not checked: bridges where wires cross (the schema and SBGN fixtures each have crossings),
index compartments on tables, icons on integration nodes, per-component colour overrides, SBGN
source/sink glyphs beyond a dashed ∅ box, the arc-diagram variant of the dependency graph,
editing any of these through the canvas, a screen reader pass, and frame timing for large figures.

## Stock and flow diagram (no tracker issue)

- **Notation** `Notation::StockFlow` (key `stock-flow`, group "Models and dependencies") on a
  `Landscape`, laid out by `models::stock_flow`: stocks (kind `stock`) are boxes, flows (kind
  `flow`) 28-point bowtie valves with their name underneath, clouds (kind `cloud`) dashed
  circles marked ∅, auxiliaries (kind `auxiliary`) ellipses. Links of kind `flow` (solid arrow)
  must join a valve and a stock or cloud; links of kind `influence` (dashed arrow) run from a
  stock, flow or auxiliary to a flow or auxiliary; anything else is refused with a message.
  Columns are ranked by material flow only; an influence against it runs over the top; a
  component with no material flow sits one column left of what it influences, or right of its
  source if it influences nothing; material that returns does not rank its elements (#237). Budgets as notes:
  8 stocks, 12 flows, 1 sector, 24 links. Legend says each shape and line in words.
- **Not in the #74 tracker**: `Notation::issue` returns 0 for it; the catalogue example says
  "added after the tracker". Its saved diagram type is `stock_flow` by the existing key rule; no
  Dafrion Core type is mapped (EuroCom gap `UNINTEGRATED`).
- **Fixtures**: `models::town_population` (population and workforce, two auxiliaries) and a
  linked-model fixture, so the gallery, the showcase, the catalogue and every `Notation::ALL`
  test cover it. Scenes `stock-flow` and `stock-flow-light` in the architecture gallery and
  `evidence.sh`. The 42 existing architecture-gallery references in `evidence/visual/` were
  replaced because the picker row gained a button; every difference was checked to lie in that
  row only. No new visual reference for the diagram itself.
- **Tests**: `a_stock_and_flow_diagram_keeps_its_grammar` (shared geometry check, shapes and
  names, ranks unchanged without influences, the backwards influence over the top, legend
  words, four refusals). `cargo test --locked --all-targets` in this workspace passes,
  `cargo clippy --locked --all-targets -- -D warnings` is clean.

## Impact view (DigitalRust #62)

Date: 2026-11-30, same host and Rune revision as above.

- **Contracts, renderer-independent** (`crates/dionysus-visualization/src/impact.rs`): a `Query`
  (focus id, inbound / outbound / both, depth, edge types to follow, a node limit each way) and
  `traverse`, which follows it breadth first and gives, per node, the hops on the shortest path
  and the number of shortest paths on each side (parallel edges count as separate paths), the
  links cut off by the depth or the limit, whether the limit truncated anything, and which
  followed edges lie on a cycle (strongly connected components, so a cycle through an edge type
  that is filtered out is not one). `paths_to` gives every edge on a shortest path between the
  focus and a node, for highlighting. Impact itself is the host's: an `Assessment` per node id
  (direct, indirect, not affected, unknown; severity; evidence), and a node the host said nothing
  about reads "impact unknown". `compare` puts a baseline and a proposed snapshot into one graph
  by stable id and marks each node and edge added, removed or changed "in proposed"; no wording
  says a change causes anything (tested). `project` turns a traversal into a `Graph` and a column
  `Layout` the shared renderer draws: the focus in the middle, inbound hops in columns to the
  left, outbound to the right; a node reached both ways is drawn on its nearer side and its
  inspector lists both.
- **Dafrion reuse**: Dafrion's Impact view is a one-hop star (the selected element in the
  centre, its direct neighbours on an ellipse). The columns keep that reading, focus in the
  middle and direction by side, and extend it to any depth. Nothing is linked from Dafrion.
- **Shared engine changes**: the edge routing that spreads parallel edges is now one function
  (`route`) used by the layered layout and the columns. A link edge's accessible title read
  "B extends A" (inheritance wording); it now reads "A calls B", and its pill shows its type
  alone ("calls", not "calls link"). The graph gallery's five evidence screenshots were
  regenerated for that; the 27 reference screenshots are byte-identical.
- **The gallery** (`src/bin/dionysus-impact-gallery.rs`): twelve services with two cycles,
  duplicate paths (Order API reads and writes Orders DB) and several routes to Orders DB and
  Config, plus a proposed snapshot (Fraud check added, Reporting's queue link removed). The
  in-memory host has an assessment only for a change to Orders DB. Picking a node (pointer,
  Tab and Return, or the shown-nodes list) highlights its shortest paths and fills the
  inspector; F makes it the focus, Backspace goes back, [ and ] change the depth. The pick
  follows its id across a refresh and is dropped when its node is no longer shown.
- **Screenshots** (`evidence/impact-gallery/`, headless, `bash evidence.sh`): `db-inbound`,
  `web-outbound`, `api-both`, `calls-only`, `truncated`, `compare`, `unknown`. Three of them are
  also reference screenshots in `tests/visual.rs` (`impact-db-inbound`, `impact-api-both`,
  `impact-compare`).
- **Tests**: 9 in `dionysus-visualization` (both directions and depth on the fixture, paths and
  cycles, the type filter breaking a cycle, truncation, path highlighting, the host's word and
  silence, comparison without causal wording, deterministic non-overlapping columns), 4 in the
  gallery binary (every scene, the pick across refreshes, depth and filter limits, mouse and
  keys through Rune); `cargo clippy --all-targets -- -D warnings` clean.

Not checked: a screen reader on the gallery; real-window frame timing (the issue does not ask
for it; the shared renderer's 100/1,000-node figures above apply to what it draws); edges
between nodes of one column, or that skip a column, are straight lines and may cross a node;
a self-loop is drawn as no line (it is still listed and marked as a cycle); the node limit is
per side, so Both may show twice the limit.

## SemanticCompass (DigitalRust #60)

Date: 2026-12-31, same Rune revision as above, headless, on a developer machine.

- **Engine, renderer-independent** (`crates/dionysus-visualization/src/compass.rs`): the host gives a
  snapshot and its groups. A `Group` has a side, a heading, a depth, a tone and rules (relationship
  name, way, role of the node at the other end). `Compass` holds the focus, back and forward, the
  relationship filter, expanded groups, pins and the selection, and lays the result out as a `Graph`
  and `Layout`. It never changes the snapshot. Select, recentre, open, inspect, edit and connect reach
  the host as `CompassEvent`s; edit and connect are off until the host switches them on, and connect
  is an `edit::Proposal` made against the revision shown.
- **Widget** (`src/compass_view.rs`) and **gallery** (`src/bin/dionysus-compass-gallery.rs`): an
  invented shelf of 41 papers, people, topics, data sets and a journal, with an in-memory host.
  `bash evidence.sh` captures its scenes into `evidence/compass-gallery/`.

| Check | Result | Evidence |
|---|---|---|
| Same placement whatever the order of the snapshot; no overlap; each group on its side | **Shown** | Tests `placement_does_not_depend_on_the_order_of_the_snapshot`, `groups_stand_on_their_side_and_nothing_overlaps` |
| Recentring, back and forward | **Shown** | `history.png`; tests `recentring_and_history`, `a_new_snapshot_keeps_the_place_by_id` |
| Filter by relationship under two classifications, by relationship and by role | **Shown** | `relationship.png`, `role.png`, `filtered-light.png`; test `the_filter_works_under_each_classification` |
| A group of 24 shows 6, expands and folds; a pinned node stays in sight | **Shown** | `relationship.png`, `expanded-light.png`; test `a_large_group_overflows_expands_and_keeps_its_pins_in_sight` |
| Navigation makes no proposal and changes no data | **Shown** | Test `moving_about_writes_nothing` |
| Connect and edit only where the host allows them; the host answers | **Shown** | `connected.png`; test `connect_and_edit_are_the_host_s_to_allow_and_to_answer` |
| Keyboard alone: select, recentre, back, forward, pin, open, inspect, edit, expand | **Shown** | Tests `the_keyboard_alone_selects_recentres_goes_back_and_expands`, `arrows_reach_every_node`, headless |
| A new focus glides to the middle, and lands at once under reduced motion | **Shown** | Test `a_new_focus_glides_to_the_middle_but_not_under_reduced_motion`, headless |
| Screenshot regression reference | **Shown** | `tests/visual.rs`, four scenes in the light theme |
| A real screen reader, frame times in a window, groups of more than 27, a product host | **Not checked** | |

Limits: lines are straight, so in a group of several rows a line to a far node passes behind a nearer
one, and two nodes in the focus's own column share a line; selecting one lights its own. Inside a
group two hops deep, a relationship's name may cover part of a node (`connected.png`). While nodes
glide, their lines are already at the end. A node that several groups take stands in the first. What
lies behind a neighbour that is not shown is not counted. A relationship of a node with itself is not
drawn. An expanded group is not paged: below 60 % zoom the drawing stops shrinking and runs off the
edge, where arrows, Tab and panning reach it.

## Many to many by convention (ADR-019)

- A relationship to-many at both ends, not a composition, is attached and detached through the
  server's `link_<near>_<role>` and `unlink_<near>_<role>` (Dafrion's DigitalRust cartridge
  generates them); `AppDescription::crud` adds their descriptors and the offers from both ends.
  `digitalrust-client-core` offers attach and detach on such an aggregation (an association had them).
- The Edit Form of an existing entity shows those panels too (each Attach or Detach is one request,
  at once); the picker of Attach… leaves out the entities already attached.
- Tests: `a_crud_description_links_many_to_many_from_both_ends`,
  `many_to_many_is_attached_and_detached_over_http` (`described_tests.rs`),
  `a_many_to_many_aggregation_attaches_and_detaches` (`digitalrust-client-core`).
- `dafrion-dark-aggregation.png` re-blessed (`DUK_BLESS=1 cargo test --test visual`): the Filmology
  Edit Form now shows the Cast panel under Director; the other 36 captures are byte-identical.
- Not done: the design's MultiSelect with chips; Save does not batch attach and detach.

## Permissions: what this client does

ADR-035 gives the answer that Dionysus leaves open (DUK §10, open decision 3). The client asks at the
start, when its stream opens, and when the server says that it changed; what the answer does not name is
forbidden. From a server without that route it uses only what the server already says:

- `unrestricted` in the component listing (`GET /components`): every operation counts as allowed.
- Each answer to a call: "not allowed" records that operation as forbidden; any other ending that
  the access filter let through (a result, not found, invalid input) records it as allowed.
- Everything else stays unknown, which hides the action.

## Not checked, and why

- A real screen reader with a person (condition 1 of Phase 0 still open).
- Screenshots over HTTP: headless capture runs on virtual time; HTTP is shown by test.
- Windows, Android, macOS: Linux only.
- Design review of the screenshots and the gallery (Phase 5, below).
- Navigate after regenerating from a model: no generator exists (3.a removes the key by hand).
- Two clients in two processes, or on two machines: two windows in one process share a server over HTTP by test.
- A real network cut over HTTP: the cut is simulated at the in-process transport; screenshots of Stay current are in process.
- Keyboard and screen-reader pass over the earlier-data and waiting panels (they are polite live regions; not checked with Orca).

## DUK-01 dependency audit of this client

`../dionysus-rune-spike/audit.sh ../dionysus-ui-rune` writes `evidence/audit/` for this client
(the Phase 0 audit covered the spike only). Unique crates: Linux x86_64 343, Linux aarch64 343,
Windows msvc 256, Android aarch64 270 (`summary.md`; axum, tokio and hyper included, all MIT).

- **Native code compiled.** `cc` is a build dependency of `blake3`, `psm`, `stacker` and
  `wayland-backend`, and of `android-activity` on Android. What each compiles on Linux x86_64,
  checked in `target/debug/build`: `blake3` nothing, since this client turns on its `pure`
  feature (`Cargo.toml`); before that it assembled SSE2, SSE4.1, AVX2 and AVX-512 objects.
  `psm` (through `stacker`, through `rune-taffy`) assembles `x86_64.o` into `libpsm_s.a`: its
  stack-switching code is assembly on every target and has no Rust form, so it stays, as a listed
  exception. `stacker` compiles C on Windows only; `wayland-backend` only with its `log`
  feature, which is off. None of these is a rendering engine, a WebView or a script runtime.
- **Linked.** The binary links libc, libm and the loader only (`ldd`); it opens the system's
  Vulkan, fontconfig, xkbcommon, Wayland and X11 libraries at run time (OS APIs, §1 exceptions).
- **Licenses.** Permissive except MPL-2.0 `spellbook` (Rune's `hunspell` feature; file-level
  copyleft, compatible with EPL-2.0) and this repository's EPL-2.0 crates.
- **Name scan.** Only `tiny-skia`, Rune's pure-Rust port, matches.

## GalaxyView (DigitalRust #61)

Date: 2026-11-30, same host and Rune revision as above. ADR-014 (Rune primary; renderer-independent
contracts): the layout is in `dionysus-visualization` (`src/galaxy.rs`, no renderer), the Rune
drawing in `src/galaxy_view.rs`. No new dependency.

- **Layout** (`galaxy::Galaxy`): the host names each node's cluster; each cluster is a sunflower
  (Vogel's spiral, golden angle) with its busiest stars innermost, and clusters spiral out from the
  first one until their rims clear every earlier rim by 48 points. Placement is keyed by stable id,
  so the same snapshot lands the same way in any node order (test), and it is incremental: a star
  keeps its slot while it lives, new stars take the next slots, removed ones leave a gap. A cluster's
  rim is sized for the next power of two of its slots, so it pushes later clusters only when it
  doubles. 1,000 nodes in 12 clusters: update and frame in 1.4 ms (release, `large_frames_are_timed`).
- **Exploration**: collapse and expand (a collapsed cluster is one disc; edges to it merge into one
  line with a count), hide and show (a filter; colours stay with the cluster), semantic zoom (no
  names below 45 %, each cluster's hub from 45 %, every star from 120 %), search by name or id
  (case-insensitive), focus (selecting expands the star's cluster and reveals it), hit-testing.
  Star size follows link count, or a weight the host gives; colour follows the cluster, drawn from
  the look's tokens, and every cluster is named on screen and in its stars' names.
- **Keyboard and assistive technology**: each cluster label is a button (collapse or expand), each
  star a button named "Star 4, Cluster C, selected, found"; Tab walks a cluster from its hub
  outward. Arrows pan, + and − zoom, 0 fits, Escape clears. Nothing animates, so Reduce Motion has
  nothing to shorten.
- **The gallery** (`src/bin/dionysus-galaxy-gallery.rs`): clustered fixtures (60 stars in 5
  clusters, 100, 1,000; seed 7), Search, Selection, Clusters and an Events card that hears every
  selection and navigation event (the "other widget"). *Simulate a host refresh* adds three stars
  and removes one: the selection (by id) and every staying star hold still (test). 6 tests in the
  engine, 3 in the binary (one through Rune's runtime: pointer selects, a collapsed disc expands,
  60 star elements, Escape clears).
- **Screenshots** (`evidence/galaxy/`, headless, `bash evidence.sh`): `galaxy-small`,
  `galaxy-explore` (one cluster collapsed, one hidden, "Star 4" found), `galaxy-zoomed`,
  `galaxy-refresh` (two refreshes, selection kept), `galaxy-100`, `galaxy-1000`.
- **Frame timing** in a real window, as for the graph gallery (`--bench galaxy-100` or
  `galaxy-1000`, the latter zoomed to 2× its fit so it can pan). Release build, Linux, Intel Arc
  (MTL), 60 Hz, two runs each:

| Fixture | Build + encode p50 / p95 | Frame interval p50 / p95 | Peak RSS |
|---|---|---|---|
| Galaxy 100 | 4.38 / 5.00 ms; 2.74 / 4.69 ms | 16.67 / 17.03 ms; 16.67 / 16.95 ms | 55.0 MB; 55.1 MB |
| Galaxy 1,000 | 7.81 / 10.60 ms; 7.76 / 11.02 ms | 16.70 / 24.92 ms; 16.71 / 23.19 ms | 72.9 MB; 72.4 MB |

1,000 stars hold 60 Hz at the median, with occasional missed frames (p95 about 25 ms): stars are
one `Shape` and empty elements, unlike the graph renderer's boxes of text. Scaling limits: every
star is still an element each frame, and cluster centres are found by an O(clusters²) search, fine
for tens of clusters, not for thousands. Not checked: GPU time, input latency, a screen reader on
the gallery, the reference-screenshot regression (`tests/visual.rs` does not cover this gallery
yet), and any real host (YARA's mesh view is the first intended one).

## Standard functions: Settings (ADR-021, proposed)

Every client run from a description, and the Filmology client, has a Settings entry at the foot of
the sidebar. It opens the Settings page in the shell (breadcrumb Back / Settings): the theme among
`dionysus_theme::THEMES` as radio buttons with a miniature of each, light or dark where the theme
has both, comfortable or dense. A choice applies to the whole window at once and is written
atomically to `<config>/dionysus/<component>/settings.toml` (`--config-dir`, else
`$XDG_CONFIG_HOME`, `~/.config`, `%APPDATA%`); flags win for their run and are not written back; an
unreadable file means the defaults and a notice on the page. Tests: `settings::tests` (format,
location, precedence, function off), `the_settings_page_offers_every_theme_of_the_theme_crate`,
`a_chosen_theme_applies_at_once_and_survives_a_restart` (painted fills of the window, restart,
flag, corrupt file), `settings_are_reached_and_chosen_by_keyboard`,
`the_shell_keeps_its_standard_functions_whatever_the_model`. Reference screenshots
`visual/dafrion-dark-settings.png` and `visual/yara-dark-settings.png` (Yara chosen on the page);
the 27 shell screenshots were re-blessed for the new entry, the 10 gallery ones are byte-identical.
`tests/visual.rs` and `evidence.sh` run the client with an empty `--config-dir`, so a saved
setting of the person running them changes no capture. Not checked: a screen reader on the page;
the `evidence/keyboard*.json` scripts, already out of step with the ADR-020 shell, were not
updated.

## Crate map and function deep view (DigitalRust #177, #178)

`cargo run --example crate_map -- [MAP.json]` draws a crate-map JSON (`digitalrust.crate-map/1`)
offline; without a path it loads the hand-written fixture `examples/crate_map/fixture.json` (six
crates on three layers). `bash evidence.sh` captures it headless.

| Check | Result | Evidence |
|---|---|---|
| Layers as bands, groups as panels, a card per crate with logical name, crate name, binaries and how many crates use it | **Shown** | `evidence/crate-map/crate.png`; test `layers_are_bands_groups_panels_and_crates_cards` |
| Header totals: crates, internal dependencies, binaries | **Shown** | "6 crates · 8 internal dependencies · 2 binaries" on both screenshots; tests `selecting_a_crate_gives_its_dependencies_and_dependents`, `selecting_a_crate_emphasises_both_ways_and_clearing_it_removes_the_emphasis` |
| Selecting a crate shows what it uses and what uses it in two colours, with a side panel of its purpose and both lists | **Shown** | `crate.png` (Dafrion dark), `crate-light.png` (Enterprise Light): Agent runtime selected (accent), Core model in the warning (amber) tone, Agent server and Studio in the success (green) tone; the legend and each card's accessible name say it in words. Test `selecting_a_crate_gives_its_dependencies_and_dependents` on the fixture |
| SVG export | **Shown** | `evidence/crate-map/crate-map.svg` (`crate_map --svg`, the same `ArchitectureView::svg` the Export SVG button writes) |
| #178: with function deep view off, the view is #177's component map | **Shown** | Test `deep_view_off_is_the_component_map`: the figure equals the one drawn without functions for every selection, and its SVG equals `crate-map.svg` byte for byte |
| #178: with deep view on, components list their functions; a selected function shows its dependencies and dependents across components, each with its component, and its source paths | **Shown** | `deep.png`, `deep-light.png`: Agent runs selected, Identifiers and Events (Core model) in the amber tone, Agent run API (Agent server) and Views (Studio) in the green tone; the panel lists the source path and file and both lists naming each component. Tests `deep_view_lists_functions_in_their_components`, `selecting_a_function_gives_its_neighbours_across_components` |
| #178: turning deep view off keeps the selected component (the owner of a selected function) | **Shown** | Test `deep_view_off_keeps_the_owning_component_selected` |
| #178: a cross-cutting capability visible in each of its components | **Shown** | The fixture's agent runs: Agent runs, Agent run approval, Agent run records and Agent run API in four crates (`deep.png`; test `deep_view_lists_functions_in_their_components`) |
| Crates and functions carry their DAF stereotype in text and as an ADR-024 decorator, each switchable | **Shown** | All eight crate-map screenshots («APPLICATION COMPONENT» / «APPLICATION FUNCTION», DAF 7 icons, both in the legend; Stereotypes and Decorators switches in the header); tests `crates_and_functions_carry_their_daf_stereotype_and_both_can_be_hidden`, `a_wider_canvas_lays_the_map_out_again_and_switches_keep_their_settings` |
| The map fills its canvas instead of running down it | **Shown** | `digitalrust-deep.png`: functions two to a row inside their cards, the map fitted across the canvas at 29 % (was a narrow column at 25 %); tests `a_wider_canvas_spreads_each_layer_across`, `deep_view_fills_a_wide_canvas_with_functions_side_by_side` |
| The generated DigitalRust map | **Not checked** | The generator (#176, #178) is built separately; the example takes its path once `docs/crate-map.json` exists |

## MatrixView (DigitalRust #78)

`cargo run --example matrix` shows the one widget in three configurations from the Dionysus
gallery design: a security matrix (roles by data zone, named levels), a heatmap (service load by
day, numbers on 0 to 10) and a dependency structure matrix (eight components against themselves,
providers first, with one cycle of three). `bash evidence.sh` captures it headless.

| Check | Result | Evidence |
|---|---|---|
| The host gives rows, columns or one set, relationship, scale and cells with evidence; bad cells refused | **Shown** | Test `levels_say_their_words_and_bad_cells_are_refused` |
| Named levels and numbers say their value in words in every cell, never colour alone; a legend lists what is used | **Shown** | `evidence/matrix/security.png`, `heatmap.png` and `-light`; every cell's accessible name holds row, column and value |
| Text on the strongest shades readable in both themes | **Shown** | `heatmap.png`, `heatmap-light.png`: the cell text takes the strong text or the page colour, whichever contrasts more with its fill (`Tone::OnFill`) |
| One set: diagonal, marks against the order, each cycle outlined; row totals | **Shown** | `dependencies.png`, `dependencies-light.png`; test `a_dependency_matrix_marks_the_diagonal_the_order_and_its_cycle` |
| Selection: row and column headers in the accent, the cell read in a side panel with its evidence | **Shown** | All screenshots; test `the_panel_reads_a_dependency_against_the_order` |
| Keyboard: with a cell selected the arrows move cell by cell, Home to the row's first; without one they pan | **Shown** | Test `arrows_move_cell_by_cell_only_with_a_cell_selected` (state level, not a real window) |
| Transpose without asking the host; the selection survives | **Shown** | `transposed.png`, `transposed-light.png`; test `transpose_swaps_positions_and_keeps_cell_ids_and_selection` |
| No overlapping or clipped labels at 100 % zoom | **Shown** | Test `every_example_lays_out_without_overlap_and_names_every_cell` (estimated text widths, both orientations) |
| Deterministic layout | **Shown** | Test `the_same_snapshot_gives_the_same_figure` |
| SVG export | **Shown** | `evidence/matrix/dependencies.svg` (`matrix --svg`, the same `ArchitectureView::svg` the Export SVG button writes) |
| Sticky row and column headers | **Not done** | Headers pan with the matrix |
| Host grouping of rows and columns | **Not done** | The host's order is kept; no group bands |
| Real-window performance on a large matrix | **Measured** | Frame timing below: 30 × 30 (the 900-cell budget) holds 60 Hz; 60 × 60 and 100 × 100 do not |
| Screenshot regression reference | **Not done** | |
| Security matrix (#103) and heatmap (#126) catalogue figures drawn by MatrixView | **Not done** | They keep their own figures |

**Frame timing** in a real window: `target/release/examples/matrix --bench pan-N` pans a generated
N × N dependency matrix (each component uses the three before it, every tenth closes a cycle of
five) to and fro at 100 % zoom; `--bench step-N` moves the selected cell every frame, so the
figure is laid out again each frame. 300 frames, the first 30 left out. Release build, Linux,
Intel Arc (Meteor Lake), 60 Hz display, 2026-12-05; two runs where two are given:

| Matrix | Build + encode p50 / p95 | Frame interval p50 / p95 | Peak RSS |
|---|---|---|---|
| 30 × 30, pan | 5.36 / 8.74 ms; 6.78 / 16.40 ms | 16.67 / 18.08 ms; 16.71 / 26.70 ms | 127.1 MB; 69.9 MB |
| 30 × 30, step | 5.15 / 7.39 ms | 16.66 / 17.09 ms | 69.8 MB |
| 60 × 60, pan | 23.52 / 28.67 ms; 34.68 / 58.20 ms | 26.74 / 33.76 ms; 37.81 / 61.31 ms | 103.7 MB; 103.9 MB |
| 60 × 60, step | 21.68 / 28.36 ms; 54.87 / 61.56 ms | 25.66 / 31.24 ms; 57.68 / 64.64 ms | 99.6 MB; 100.1 MB |
| 100 × 100, pan | 77.53 / 87.75 ms; 95.10 / 161.52 ms | 81.26 / 94.35 ms; 99.32 / 165.89 ms | 179.4 MB; 180.0 MB |
| 100 × 100, step | 71.87 / 81.21 ms | 74.48 / 83.58 ms | 173.3 MB |

Within the 900-cell budget the matrix holds 60 Hz. Past it, frame cost grows with the number of
cells, panning as much as stepping: every cell is a focusable element with its text, built each
frame whether on screen or not (`architecture_view::drawing`), so 3,600 cells run at about 26 to
39 fps and 10,000 at about 10 to 13. The second runs were slower on the same machine; the spread
is load, not the code. The first measurement found laying out quadratic in the cells (each cell
found every cycle again and searched the cell list), so stepping on 60 × 60 did not finish 300
frames in four minutes; the figure now finds cycles once and looks cells up by position. Not done:
drawing only the cells on screen, which would change the canvas's tab order and accessibility tree
for every figure.

## Components after affectUI (ADR-033)

`cargo run --bin dionysus-components-gallery` shows every item with its states in every theme;
`COMPONENTS.md` maps the items and says what differs from the original. `bash evidence.sh` captures
each in Yara dark and Enterprise light. Sample content is invented.

| Check | Result | Evidence |
|---|---|---|
| Each of the 75 items shows its states in a dark and a light theme | **Shown** | `evidence/components/*.png` |
| Each works by pointer and by keyboard, with what it asks handed to the host | **Shown** | Tests at the foot of each file in `src/components/`, headless |
| Timed states (a running call, a copied mark, a folding answer) follow the host's clock | **Shown** | Same tests, on virtual time |
| Text on soft coloured grounds keeps the theme's contrast floor in every theme | **Shown** | Contrast test in `src/components/mod.rs` |
| Reduced motion lands travels at once; loops stop under energy saving | **Shown** | `evidence/visual/component-*-light.png` are taken with loops held still |
| Screenshot regression reference | **Shown** | `tests/visual.rs`, one per item |
| A real screen reader, a design review, touch, use in a product | **Not checked** | |

## Immediate feedback (ADR-034)

Gallery pages `toast`, `command-palette` and `button`; `--open undo|toasts|palette|search` starts with
one open.

| Check | Result | Evidence |
|---|---|---|
| A deleted item goes at once; Undo within 5 seconds brings it back with its files | **Shown** | `toast.rs` tests, on virtual time; `evidence/components/toast*.png` |
| Every control of the client's scenes and of the gallery changes colour within a tenth of a second of a press, under reduced motion | **Shown** | `every_control_changes_colour_while_it_is_pressed` in `src/tests.rs` and in the gallery |
| A second press on Save sends nothing; a spinner after a second; it works again after a failure | **Shown** | `a_form_is_sent_once_and_its_button_says_it_is_busy`; `button.rs` tests |
| A whole task by keyboard: open, find, run | **Shown** | `two_keys_three_letters_and_return_do_it_from_anywhere` |
| What is not allowed or not known is neither listed nor reached by its keys | **Shown** | `what_is_not_allowed_or_not_known_is_nowhere` |
| 5,000 commands answer a letter within 0.1 seconds | **Shown** in an optimised build; the test of a debug build allows 0.3 | `five_thousand_commands_answer_in_a_tenth_of_a_second` |
| Tree rows and the elements of a drawn diagram answer while held | **Not met** | They change when the press ends |
| The rows of the palette answer while held | **Not met** | rune-kit's popup list lights the row under the pointer and has no way to show the press |
| Deletes of the client itself with undo; the palette in the client | **Shown** | `src/tests/told.rs`, `removed_and_deleted_entities_come_back_over_http`; `work-undo.png`, `palette.png` (ADR-035) |
| A real screen reader, touch, macOS and Windows, use in a product | **Not checked** | |

## The rest of the catalogue (ADR-038)

Gallery pages `accordion`, `tabs`, `search-field`, `filter-bar`, `multi-select`, `date-time-picker`,
`rich-text`, `virtual-list`, `entity-card`, `entity-tree` and `dock-area`; `--open sites|float` starts with
a list open or a panel floating.

| Check | Result | Evidence |
|---|---|---|
| Each shows its states in a dark and a light theme | **Shown** | `evidence/components/*.png` |
| Each works by pointer and by keyboard; a panel is moved, floated and closed without a drag | **Shown** | Tests at the foot of each file in `src/components/`, headless |
| Formatted text goes to a server and comes back the same; text without formatting is stored as typed | **Shown** | `rich_text_keeps_its_formatting`, over HTTP; `rich_text.rs` tests |
| A link of any other kind than http, https, mailto and tel does not open | **Shown** | `rich_text.rs` tests |
| A saved arrangement that is broken is put right | **Shown** | `a_broken_layout_is_put_right` |
| The List Report with 10,000 entities builds the rows in sight and reaches the last one | **Shown** | `a_list_report_of_ten_thousand_builds_the_rows_in_sight` |
| Time for it, debug build, headless, cloud machine | **Measured** | 0.4 s from the answer to the settled page, 13 ms for a change, 7 ms for a frame |
| A list of 100,000 rows costs no more than one of 1,000, with a `version` | **Measured** | 30 frames in 0.31 s against 0.32 s, debug build; without a `version` 1.30 s. Test `with_a_version_only_rows_in_sight_are_asked_for_their_id` |
| A server's list in pages | **Not possible yet** | `list_*` answers with everything |
| A hint chooses a switch, a decimal or a date with a time in a generated form; the server gets and gives text or a whole number (ADR-019) | **Shown** | `hints_choose_a_switch_a_decimal_and_a_date_with_a_time`, over HTTP; `a_value_its_hint_does_not_fit_is_kept_and_said` |
| A real screen reader, touch, a design review, use in a product | **Not checked** | |

## Situational Awareness (ADR-036)

`cargo run --bin dionysus-situation-gallery` shows an invented exercise on an invented island; its
bar cuts the link, lets time pass and changes the theme. ⌘K, or Ctrl K, finds Settings, the same page
as in every client. `bash evidence.sh` captures its scenes.

| Check | Result | Evidence |
|---|---|---|
| Calls for help stand first and no layer switch, search or group hides one | **Shown** | `exercise.png`, `layers.png`; test `no_switch_or_search_hides_a_call_for_help` |
| Earlier data is marked with its time and never shown as current (rule 4.3) | **Shown** | `out-of-reach.png`, `silent.png`; test `an_earlier_picture_is_never_shown_as_the_present_one` |
| Waiting, empty and "nothing matches" read differently | **Shown** | `waiting.png`, `empty.png`; test `nothing_received_yet_is_not_an_empty_picture` |
| Only what is known to be allowed is offered | **Shown** | Test `a_picked_report_shows_its_age_and_only_what_is_allowed` |
| Works with no base map and no network | **Shown** | `grid.png` |
| Marks, switches and lists by keyboard; controls of at least 44 points | **Shown** | Tests in `src/map_view.rs` and `src/situation_view/tests.rs`, headless |
| A narrow window | **Shown** | `exercise-narrow.png`, `out-of-reach-narrow.png` |
| 400 people more than fit are grouped, none lost | **Shown** | `crowd.png`; test `two_thousand_items_are_grouped_without_losing_one` |
| Screenshot regression reference | **Shown** | `tests/visual.rs`, six scenes |
| Time to build and lay out a frame while the map zooms, without drawing | **Measured** | Median 2 ms for the exercise, 10 ms with 400 more people, 28 ms with 2,000; release build, headless, cloud machine, 120 frames each |
| The Settings page opens over the map, and the map is as it was after Back | **Shown** | Test `the_settings_page_opens_over_the_map_and_gives_it_back` in the gallery, headless |
| Live data, frame times in a window, touch, a real screen reader, a design review | **Not checked** | |

## The offline map (ADR-037)

`cargo run --release --features map --bin dionysus-situation-gallery -- PACK.pmtiles` shows the same
exercise over a map pack; without one it takes those in its data folder, which its Settings page adds
and removes. `bash evidence.sh PACK.pmtiles` captures the pictures of a real map, `situation/map-*.png`,
which need a pack with Halifax in it; those committed are of Nova Scotia, Protomaps build 20270101,
basemap 4.15.2. The pictures in `visual/` need none: their packs are made by the test and hold no tile.

| Check | Result | Evidence |
|---|---|---|
| A real map under the exercise, dark and light | **Shown** | `situation/map-halifax.png`, `map-halifax-light.png`; on a phone `map-phone.png`, `map-phone-light.png` |
| Far out, with the land cover's credit | **Shown** | `situation/map-far-out.png`, `map-far-out-light.png`, `map-phone-far-out.png`, `map-phone-far-out-light.png` |
| Close in, at the closest level | **Shown** | `situation/map-close-in.png`, `map-close-in-light.png` (script `map-close-in.json`) |
| The credit leads to its page | **Shown** | `situation/map-credit.png`, `map-phone-credit-light.png` (script `map-credit.json`); test `the_credit_stays_whole_on_a_phone_and_leads_to_its_page` |
| No map on this device, and no map here, are said | **Shown** | `visual/situation-map-no-map.png`, `situation-map-outside.png`; tests `a_place_without_a_map_is_said_to_have_none`, `no_map_here_is_judged_at_the_middle_of_the_window` |
| A file that cannot be used is named with its reason, and the others go on | **Shown** | `situation/map-refused.png`, `visual/situation-map-refused.png`; in a narrow window one line that opens the reason, `situation-map-outside-narrow.png`, `situation-map-refused-opened-narrow.png` |
| What the map fits in view starts clear of its notices | **Shown** | The same pictures; test `what_the_map_shows_starts_clear_of_its_notices` |
| Marks, calls and the grid never wait for a map | **Shown** | `visual/situation-map-exercise.png`, `situation-map-exercise-r3akt.png`, `situation-map-mayday-r3akt.png`, `situation-map-out-of-reach.png`, `situation-map-drone.png`, `situation-map-empty.png` |
| The Settings page lists, adds, replaces and removes packs | **Shown** | `visual/dafrion-dark-maps.png`, `dafrion-dark-maps-empty.png`, `dafrion-dark-maps-copying.png`, `dafrion-dark-maps-replace.png`, `dafrion-dark-maps-remove.png` and the same five of `dafrion-light`; tests in `src/described_tests.rs` and `src/map_packs.rs` |
| What is done there shows on the gallery's map without a restart | **Shown** | Test `what_the_settings_page_does_to_the_packs_shows_on_the_map` |
| Screenshot regression reference | **Shown** | `cargo test --features map --test visual` |
| Windows, macOS, Android, a real screen reader, touch | **Not checked** | |

## System dynamics study (DigitalRust #237, ADR-039)

`cargo run --example diagram_catalogue`, group "System dynamics", or
`cargo run --bin dionysus-architecture-gallery -- --scene study-light`. All data is synthetic or
invented: the licensing fixture carries the issue's stated figures and values read off its drawings,
the reservoir is made up.

| Check | Result | Evidence |
|---|---|---|
| The issue's numbers at months 12, 24 and 42 for all three scenarios; peaks fixed while the cursor moves | **Shown** | `study/tests.rs`, through the public API |
| A KPI shows its model part, and an element of the model its KPIs, by the same ids | **Shown** | `study/tests.rs`; `keys_move_the_time_and_selections_go_both_ways` in `src/study_view.rs`; `study-selected-light.png` |
| Each of the 16 concepts draws at widths 360, 420, 640 and 940 without overlap or cut text | **Shown** | `study/tests.rs`; `evidence/visual/study-*.png`; `evidence/study/*.svg` |
| A hypothesis says so in the figure, in the SVG and in its title; an unsupported conclusion reads "not established" | **Shown** | `study/tests.rs`; `zoom_stays_narrow_reflows_and_every_view_exports` |
| Each of the 16 cards, the four sheets and the comparison looks like its drawing from #237 | **Shown, by eye** | Each capture was put beside its drawing on 2027-01-01 by the coding agent that drew it, not by a designer: `evidence/visual/study-*.png`. The remaining differences are below |
| Missing values read "unknown" and are never drawn as 0 | **Shown** | `study/tests.rs`; `study-unknowns-light.png` |
| Keyboard: Tab and Return select, `[` and `]` step the time, arrows on the slider, `+` zooms, Escape clears | **Shown** | Tests in `src/study_view.rs`, headless |
| A narrow window: plots shrink, the model becomes an indented list | **Shown** | `study-light-narrow.png`; `evidence/study/*-narrow.svg` |
| High-resolution PNG with title, scenarios, time and units | **Shown** | `evidence/study/comparison-3x.png`, Rune's headless capture at three times the size. What each mark means, the evidence of each value, the peaks and the deadline test are text under the canvas and in the SVG's `<desc>`, so not in the PNG |
| A selected element is marked on the canvas and in the exported SVG | **Shown** | `a_selected_element_is_marked_on_a_card`; `keys_move_the_time_and_selections_go_both_ways`; `study-selected-light.png` |
| A second domain on the same components | **Shown** | `study-reservoir-light.png` |
| Screenshot regression reference | **Shown** | `tests/visual.rs`, 24 captures |
| A real study, a host or server that sends one, a PNG button in the app, the cards in a dark theme (not looked at), a real screen reader, touch, a design review | **Not checked** | |

- Lapse and cash are known for the 18-post scenario only; for the others they are unknown. The cash
  line is read off a drawing to about €5k.
- The issue gives no levels over time for the licensing stocks, so none is shown; the reservoir shows
  levels, all assumptions. Nothing is animated.
- Differences from the drawings that remain. In Rune the words are set in Inter, not Arial, and run a few
  per cent wider. The comparison opens at month 12, its drawing stands at month 24. The ends of short
  key lines are round, in the drawing square. In concept 09 the arrow on the recovery line follows the
  line, in the drawing it lies slightly off it. The comparison's other KPIs, the reservoir and the whole
  model have no drawing: their model part is the crate's own stock and flow notation in the same inks.
- In the reservoir's comparison the delay mark covers a short piece of the dashed line it stands on.
- A narrow comparison leaves out the last time label when it would be less than a full step from the one
  before.

## Known limits in this client (marked `shortcut:` in the code)

- GalaxyView: every star of the frame it is given is an element (`galaxy_view.rs`); a host with a large graph passes `Frame::visible`; a cluster's slots are never reused, so heavy churn grows its rim (`galaxy.rs`).
- Lists use the server's generated `list_<type>` operations through the access filter, in process and in HTTP mode. Reader is granted the `read_*` and `list_*` operations.
- `Record` has no labels for related entities: the in-process transport packs them into `@role` values; in HTTP mode they come from the store of the server this app started, so against another server they would be missing.
- The type table, the relationship-offer table and the entity-input names for HTTP are written by hand; the generator emits them (DUK §7).
- The caller is named in a header the server trusts as sent.
- After a save, focus goes to the window's header, not to the saved entity.
- The stale-overwrite guard orders answers by when this client sent the requests, not by a server version.
- Times are shown as UTC hours, minutes and seconds, without date or locale.
- Stock and flow diagram: an influence against the flow runs over the top, which is clear only when its ends are the top item of their columns (`models.rs`).
- The last 1,024 event IDs are known again. A lost change stays waiting for the life of the client: that is rule 4.4, but nothing yet lets the person dismiss it.
