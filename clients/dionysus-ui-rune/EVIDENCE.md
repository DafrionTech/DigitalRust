# DUK Phases 1 "Show", 2 "Work", 3 "Navigate" and 4 "Stay current" on Rune: evidence

Date: 2026-11-28. Host: Linux x86_64, rustc 1.99.1, Intel Arc (Meteor Lake). Rune and rune-kit at
`c8424ac797a2a7097a3530607c9ecadef37deec6` with the same eight patched forks as the Phase 0 spike.
Server: the Filmology dispatcher on a `MemoryStore`, installed as component `filmology` of a
`ComponentManager` in process (`src/transport.rs`), so every call passes the server's access filter.
Show and the screenshots use the step 1 data of the Filmology client reference (section 6), loaded
through the server's own create operations; the Work scenario starts from an empty store.
This is evidence, not a conformance claim.

Reproduce: `cargo test` (20 tests, `evidence/tests.txt`; the runtime's own in `crates/digitalrust-client-runtime/tests/filmology.rs`) and `bash evidence.sh` (all screenshots and
trees, headless). AT-SPI: `dbus-run-session -- bash ../dionysus-rune-spike/a11y_probe.sh <wrapper>`, where
the wrapper runs `target/debug/dionysus-ui-rune --scene movie` (or `--scene refused-field`).
Modes: `cargo run` (in process, every operation allowed), `cargo run -- --http` (the app serves the
component with `digitalrust-axum` on a free 127.0.0.1 port and calls it with `digitalrust-client-http`),
`-- --as Reader` or `-- --as Editor` (the server grants reference section 6's permissions; the client
calls as that person, in the `x-digitalrust-caller` header over HTTP). Screenshots are in process: the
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
| DUK-09 Theme | **Shown for Dafrion only** | `render::dafrion()`: surface #111827, accent #A78BFA. The accent is on the primary action (*Director*, `movie.png`): rune-kit paints its Contrast button in the foreground colour, which is why Phase 0's Save showed no accent; the theme now sets that token to the accent with surface-coloured ink. Test `primary_actions_carry_the_accent`. No second theme, no switching (not in Show). |
| DUK-10 Keyboard | **Shown** | 1.f. |
| DUK-10 Screen reader exposure | **Partly shown** | AccessKit tree in `tree-list.json`, `tree-movie.json` (the `accessibility` section). Real AT-SPI tree of the movie page, read over a private a11y bus as Orca would (`atspi-tree-movie.txt`): heading "Film One", button "Director", entries named per value, one panel per role. The probe prints only focusable/focused states, so the read-only state is checked in AccessKit, not over AT-SPI. |
| DUK-10 Real screen-reader check | **Not checked: needs a person** | Orca, NVDA/Narrator, VoiceOver and TalkBack with a person listening. |
| DUK-11 Screenshots of each reference state | **Shown for Show's and Work's states, dark only** | Work: `work-*.png`. Show: `list.png`, `movie.png`, `director.png`, `empty-list.png`, `pending-list.png`, `pending.png`, `pending-answered.png`, `not-found.png`, `failure.png`, `not-allowed.png`, `unknown-operation.png`. No design review, no light theme, no dense or narrow layout. |
| DUK-13 Headless scripted interaction, stable capture | **Shown** | `--scene`, `--snap`, `--tree`, `--script` with no display. Two captures of `movie.png` on this machine are byte-identical. Cross-GPU tolerance is still open (PHASE0.md). |

## Work checks of the Filmology client reference (section 6)

Scenario steps 1 to 20 run in order as one test, `work_scenario_as_editor`, on an empty store, through
the same calls the views make (`State::gesture`, `submit`, `pick`, `picked`, `relate`, `ask_delete`,
`confirm_delete`), and assert on the server's answers and on the AccessKit names a screen reader gets.
"Editor" here is the person on a server with no permission configured, which the server itself reports
as allowing every operation (see "Permissions" below).

| Check | Result | Evidence |
|---|---|---|
| Step 1 Add date 1927 | **Shown** | The create form of `create_date`; the date opens, Back skips the sent form, the date list shows 1927. |
| Step 2 Year 927 | **Shown** | DateClient refuses it: `restriction` on `year`, "Checked before sending; nothing was sent", no request queued, the input keeps 927 (`work-refused-early.png`). With `early_checks` off the server refuses it with the same `check` and `field`, next to the year, and the input still holds 927. |
| Step 3 Add Director One | **Shown** | |
| Step 4 Add Film One | **Shown** | Create form with values, `primaryPoster.fileName`, and pickers for `releaseDate` and `director` (`work-create-movie.png`). M1 opens with color "black and white" from the server's rule and poster "film-one.png". |
| Step 5 Film X, then delete | **Shown, with a gap** | Film X opens with a default poster, release date and director; *Change releaseDate* and *Change director* offer to complete them. The poster's file name cannot be completed: no public operation changes a poster (gap below). The delete dialog says "Its primaryPoster … is deleted with it"; afterwards Film X reads as not found and the default date and director stay in their lists. |
| Step 6 Attach Actor One | **Shown** | *Attach to cast* opens a picker of actors; one `add_cast` request; M1's cast shows Actor One, A1's `appearsIn` shows Film One. |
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
| 2.a Reader opens every view | **Shown** | Test `reader_is_offered_no_change_and_the_server_refuses_a_delete`: every list and all six entities, no Add, Edit, Delete, Change, Attach, Detach or Clear anywhere (`work-reader.png`). Over HTTP too (test `over_http_off_the_ui_thread`: delete's permission is unknown, so not offered). |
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
| 2.1 Every allowed operation can be performed | **Partly shown; fails on a restricted server** | Every Filmology operation is reachable: create, update and delete for the four types (forms and Delete), `add_cast`, `remove_cast`, `set_premiere_date`, `clear_premiere_date`, and `update_movie`'s three roles (relationship widgets), `read_movie_director` (*Director*). On a server that restricts the component, the server gives no list of allowed operations (open decision 3), so an operation is offered only after a call of it was allowed: Editor is offered no change until then. |
| 2.2 Forbidden not offered; "not allowed" shown | **Shown** | PermissionGuard: an action shows only when its operation is known to be allowed; unknown fails closed. 2.a, 2.b. |
| 2.3 One request per change | **Shown** | `sent_once` in the scenario: Save is one `update_movie`, Select one `set_premiere_date`, Delete one `delete_movie`; a picker's list is a read. |
| 2.4 Early checks, the server decides | **Shown** | Step 2; `alias` and `year` restrictions and whole-number types come from the model through `EntityController::raise`. Turning the early check off is a switch for this check only (`State::early_checks`). |
| 2.5 The entity as the server has it | **Shown** | After every successful change the view is read again: steps 4, 7, 10, 11, 18. |
| 2.6 Relationship widgets by kind and multiplicity | **Partly shown** | Aggregation: select (release date, premiere date, director), clear only on the optional premiere date. Association: attach and detach cast. Composition: no detach, no remove. Not offered: *add* a child from the parent end (a movie from a date's `released`), the far ends' attach and select (an actor's `appearsIn`), and completing the default poster: no public operation does these from that end (gap). |
| 2.7 A refused change keeps the form and names the check | **Shown** | Steps 2 and 20, reviewer check 5. |
| 2.8 A cascading delete says so | **Shown** | Steps 5 and 13. The warning comes from the view descriptor: every composition role where the entity is the parent. |
| DUK-10 Keyboard-only edit | **Shown** | Test `keyboard_only_edit` and `keyboard-edit.json` (headless script): 6 × Tab to the movie table, Arrow Down twice, Return opens Film Two; 2 × Tab, Return on *Edit*; 6 × Tab to `runtime`, type 30, Return saves. End state `work-keyboard-edit-end.png` and `tree-work-keyboard-edit-end.json`: runtime 30, alias "Film Two (short)". |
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

Events, in process: the server's `runtime::events::Bus` (`InProcess::bus`). Filmology's methods
publish no event, and the server crates are not this client's, so a **test device** in this client's
in-process setup (`InProcess::publish_change`, `src/transport.rs`) publishes `movie_changed` with the
movie's `id` on that bus after every committed MovieController change made through the transport.
Each `State` subscribes to it. Over HTTP there is no client event wire; the client polls instead
(`shortcut:` in `app.rs`, `POLL` = 5 s): it reads the view on screen again when nothing it waits for is
in flight.

Out of reach: `InProcess::cut(true)` makes the transport answer `Unreachable`, as a lost connection does.

| Check | Result | Evidence |
|---|---|---|
| 4.a Two clients on M2; one sets runtime 95 | **Shown in process, by test; over HTTP by poll** | Test `two_clients_stay_current_by_events_taken_once`: two clients share one server; client a saves runtime 95; client b, without any gesture, takes `movie_changed`, reads M2 from the server and shows 95. Then runtime 30: b shows runtime, description "short film" and alias "Film Two (short)" equal to the server's own copy (Dionysus reviewer check 1). Over HTTP: test `over_http_off_the_ui_thread` changes M2 behind the client's back; it shows 95 after the poll. No screenshot: one window per process. |
| 4.b The same event twice | **Shown** | Same test: b holds its reads; the event leads to one `read_movie`; delivering the same event twice more adds none; once read, a further repeat sends nothing. Repeats are known by (source, ID) (`Client::event`). |
| 4.c List loaded, network cut | **Shown, simulated cut** | `stale-list.png`, `tree-stale-list.json`: the list stays, under "Earlier data, received at HH:MM:SS UTC" and "The server is out of reach since …"; the status bar says so too. Test `out_of_reach_marks_the_list_as_earlier_and_stays_usable`: the client goes to Dates (says "Out of reach … Nothing was received for this view", not "No dates"), back, and opens M1, shown as earlier; with the network back, reading the list again clears the mark. The client learns of the cut only from its next request (here: choosing Movies); there is no heartbeat. |
| 4.d Change M2, answer dropped | **Shown, simulated** | `lost-change.png`: the form stays with runtime 95, "Waiting for the server's answer … not known to be done, and it is not sent again", Save disabled. Test `a_change_with_a_lost_answer_stays_waiting`: `update_movie` stays pending (`lost`), is never sent again when the network is back, and the server still holds runtime 0. Here the call never reached the server; a server that did the change and lost only the answer gives the client the same `Unreachable`, so it shows the same. |

Rules of Dionysus step 4 and DUK-08:

| Rule | Result | Evidence |
|---|---|---|
| 4.1 Subscribe to what it shows; a repeat acted on once | **Partly shown** | In process: subscribed to `movie_changed`; acted on when the movie list or that movie is on screen (another view reads on arrival anyway). Only movies publish: a change to a director (`directorName`) or a date reaches no client. Over HTTP: no subscription exists (gap). |
| 4.2 Read again from the owner, not the event's data | **Shown** | The event's data is used only for the movie's identifier; values come from `read_movie` (4.a). |
| 4.3 Out of reach: say so, earlier data with its time, stay usable | **Shown** (4.c) | Earlier data is never shown as current: a snapshot keeps its `earlier` mark until it is read again. |
| 4.4 Done only when answered; waiting otherwise | **Shown** (4.d) | A lost read is given up (`Client::abandon`), its view shows earlier data; a lost change is never given up or retried. |
| DUK-08 Late or out-of-order answer never overwrites newer data | **Shown by test** | `an_out_of_order_answer_never_overwrites_newer_data` (Rune client: two reads of M2, the newer answered after a change with runtime 95, the older with runtime 0 arriving last; 95 stays) and the runtime's `a_late_answer_to_an_older_request_overwrites_nothing` (entities, lists and endings; a late failure does not replace a newer result). Both fail with the guard removed. "Newer" is the order this client sent its requests in (`shortcut:`), not a server version. |
| DUK §6 Cache scoped by server and identity | **By construction, not tested** | One `Client` per `State`, and each `State` has one server and one caller; changing either builds a new `State` (`--as`, `--http`). |
| DUK §6 Never retry automatically | **Shown** | 4.d. The HTTP poll only reads. |

## Permissions: what this client does

The Dionysus permission answer is an open decision (DUK §10, Dionysus open decision 3), so the client
invents no shape. It uses only what the server already says:

- `unrestricted` in the component listing (`GET /components`, or `ComponentManager::list` in process):
  when no permission of the component is configured, every operation counts as allowed.
- Each answer to a call: "not allowed" records that operation as forbidden; any other ending that
  the access filter let through (a result, not found, invalid input) records it as allowed.
- Everything else stays unknown, which hides the action.

## Not checked, and why

- A real screen reader with a person (condition 1 of Phase 0 still open).
- Editor on a server that restricts the component: no change is offered until the permission answer exists (2.1 above).
- Screenshots over HTTP: headless capture runs on virtual time; HTTP is shown by test.
- Windows, Android, macOS: Linux only.
- Light theme, reduced motion, dense and narrow layouts, design review (Phase 5).
- Navigate after regenerating from a model: no generator exists (3.a removes the key by hand).
- Two clients in two processes, or over HTTP with events: no client event wire exists. Over HTTP only the poll is shown.
- A real network cut over HTTP: the cut is simulated at the in-process transport; screenshots of Stay current are in process.
- Keyboard and screen-reader pass over the earlier-data and waiting panels (they are polite live regions; not checked with Orca).

## Known limits in this client (marked `shortcut:` in the code)

- Lists use the server's generated `list_<type>` operations through the access filter, in process and in HTTP mode. Reader is granted the `read_*` and `list_*` operations.
- `Record` has no labels for related entities: the in-process transport packs them into `@role` values; in HTTP mode they come from the store of the server this app started, so against another server they would be missing.
- The type table, the relationship-offer table and the entity-input names for HTTP are written by hand; the generator emits them (DUK §7).
- The caller is named in a header the server trusts as sent.
- After a save, focus goes to the window's header, not to the saved entity.
- `movie_changed` is published by a test device in `transport.rs`, not by Filmology.
- Over HTTP the view on screen is polled every 5 s instead of taking events.
- The stale-overwrite guard orders answers by when this client sent the requests, not by a server version.
- Times are shown as UTC hours, minutes and seconds, without date or locale.
- Seen event IDs are kept for the life of the client (runtime `shortcut:`). A lost change also stays waiting for the life of the client: that is rule 4.4, but nothing yet lets the person dismiss it.
