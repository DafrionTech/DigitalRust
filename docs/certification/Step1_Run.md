# DigitalRust: Aphrodites 3.0 step 1, "Run", certification sheet

- **Date:** 2026-11-28
- **Commit reviewed:** `0fff8db` (`origin/main`, merge of PR #28)
- **Official sheet:** `crates/digitalrust-conformance/aphrodites/Aphrodites_3_Step1_Certification.md`, second version, 26 November 2026
- **Scenario:** `Aphrodites_3_Reference_Filmology.md`, revision 2
- **Rules and checks:** `Aphrodites_3_Specification.md` §7
- **DigitalRust choices:** `docs/DigitalRust_Implementation_Specification.md` §1
- **Toolchain:** cargo 1.99.1, rustc 1.99.1

This sheet was filled in by a reviewer. No code was changed.

## Commands run

| Command | Result |
|---|---|
| `cargo test --workspace` | Exit 0. 37 test suites (28 test binaries, 9 doc-test runs). 181 passed, 0 failed, 0 ignored. |
| `cargo test --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets` | Exit 0. 6 suites (2 of them examples with no tests). 11 passed, 0 failed, 0 ignored. |

The suites used as evidence:

| Suite | Passed |
|---|---|
| `crates/digitalrust-axum/tests/filmology_scenario.rs` | 2 |
| `crates/digitalrust-axum/tests/http.rs` | 8 |
| `crates/digitalrust-conformance/tests/filmology_memory.rs` | 7 |
| `crates/digitalrust-conformance/tests/filmology_dispatcher.rs` | 8 |
| `crates/digitalrust-conformance/tests/filmology_rules.rs` | 5 |
| `crates/digitalrust-runtime` unit tests (5 of them in `rules::tests`) | 14 |
| `adapters/seaorm-sqlite/tests/graph_store.rs` | 5 |
| `adapters/seaorm-sqlite/tests/filmology.rs` | 3 |
| `adapters/seaorm-sqlite/tests/events.rs` | 2 |

## How the scenario is run

- **Through the service.** `filmology_scenario.rs::filmology_steps_1_to_20_over_http` runs all 20 steps in order, over HTTP (`POST /operations/{name}`), with both rules, on the memory store.
- **At the store.** `crates/digitalrust-conformance/src/scenario.rs::filmology` runs steps 1 to 16 as one unit of work per step, with no rules. It runs on the memory store (`filmology_memory.rs::scenario_on_the_memory_store`) and on SQLite (`graph_store.rs::scenario_on_sqlite_survives_reopen`).
- Some expected results are checked only in the store run, because the service offers no operation to read them. These are: step 2 "nothing stored", step 4 the poster's file name and owner, step 5 and 13 the poster is gone, step 6 M1's cast, step 9 M1 and M2 remain, step 13 P1 remains, and step 16 P1 is unchanged. Both runs go through the same `Graph` operations, so I count them together.
- Steps 17 to 20 are not run on SQLite. The sheet does not ask for a particular store.

## Rule by rule

| Rule | Result | Evidence | Note |
|---|---|---|---|
| 1.1 Identifier | shown | `filmology_scenario.rs::filmology_steps_1_to_20_over_http` (the IDs returned at creation are used up to step 20). Also: `filmology_memory.rs::identifiers_are_stable_from_construction`. Code: `crates/digitalrust-core/src/entity.rs:249` (ID given in `construct`), `entity.rs:322` (private field, no setter), `crates/digitalrust-core/src/graph.rs:240` (stored under that ID). | The "Also" run constructs a Date that is never stored. It has an ID, and a later change keeps it. |
| 1.2 Values | shown | Steps 1 and 2: `filmology_scenario.rs::filmology_steps_1_to_20_over_http`, `scenario.rs::filmology`. Check 2: `filmology_memory.rs::abstract_types_and_read_only_values_are_refused`. Steps 15 and 16: the HTTP scenario, and `scenario.rs::filmology` (refusal `ValueReference`). | `update_*` does not offer read-only values (`crates/digitalrust-runtime/src/dispatcher.rs:136`) or value references. So over HTTP, step 16 is refused at the input check. |
| 1.3 Checks in memory | shown | Step 2: `scenario.rs::filmology` (refusal `Restriction`). `filmology_memory.rs::an_invalid_change_leaves_the_entity_unchanged`. | Look: `Graph::create` calls `Model::construct` first (`graph.rs:82`). `construct` checks every value (`entity.rs:226-247`). How many related entities an entity needs is checked in memory by `check_all` (`graph.rs:342`). All of this happens before the store writes anything. The refusal names the value and the restriction (`crates/digitalrust-core/src/validation.rs:22`). Over HTTP it also carries `check` and `field`. |
| 1.4 Relationships keep the model | shown | Steps 9, 10 and 12: `scenario.rs::filmology` and the HTTP scenario. Also: `filmology_memory.rs::a_second_primary_poster_is_refused`. | **Gap:** the "Also" run is not written exactly as the sheet says. It adds a second poster to a new movie in a bare `Graph`, not to M2 after the scenario, and not through the service. The service has no operation that creates a poster. The refusal comes from the same multiplicity check (`graph.rs:342-358`), whichever movie it is, so I judge the run covered. Navigability is checked when a role is followed (`graph.rs:165`). Filmology has no one-way relationship, so a refusal for a direction is not exercised. |
| 1.5 Three kinds of relationship | shown | Steps 4, 5, 6, 9, 12 and 13: `scenario.rs::filmology` and the HTTP scenario. Also `filmology_memory.rs::existing_entities_cannot_be_attached_as_owned_children`. | Composition: created through the movie (4), deleted with it (5, 13), cannot be detached (12) or attached (`Refusal::Composition`). Aggregation: the dates and director stay (5, 13), and a delete that would break a minimum is refused (9). Association: attached (6), cannot be created through the movie (`NotCreatable`), and stays after the delete (13). |
| 1.6 Inheritance, abstract types | shown | Steps 3 and 6 (Director and Actor take the inherited `name`). Check 2: `filmology_memory.rs::abstract_types_and_read_only_values_are_refused`. | `entity.rs:232` refuses an abstract type. |
| 1.7 Created with defaults | shown | Steps 4 and 5: `scenario.rs::filmology` (default poster, date with year 2000, and director; no premiere date) and the HTTP scenario. | Defaults are made in `graph.rs:268-275`. |
| 1.8 Storage operations | shown | Steps 1, 3, 4, 6, 8, 10, 11, 13 and 14 (HTTP scenario and store run). Find by a related value: `scenario.rs::find_by_related_value`, `filmology_scenario.rs::list_and_find_movies_over_http`. | Look: no storage code is written per type. `Controller::crud` makes create, read, list, update and delete from the model (`dispatcher.rs:80-231`). `Graph` gives create, read, find, find by a related value, update, delete, attach, detach and related for any model (`graph.rs`). The SQLite `GraphStore` maps any model's descriptors and names no Filmology type (`adapters/seaorm-sqlite/src/graph_store.rs`). The hand-written operations `add_cast`, `remove_cast`, `set_premiere_date` and `clear_premiere_date` only call these generic operations (`crates/digitalrust-conformance/src/filmology_app.rs:43-74`). |
| 1.9 Stored together or not at all | shown | Also: `scenario.rs::missing_director_stores_nothing`, run on memory (`filmology_memory.rs::scenario_on_the_memory_store`) and on SQLite (`graph_store.rs::scenario_on_sqlite_survives_reopen`). Store fault: `graph_store.rs::a_write_fault_keeps_neither_movie_nor_poster`. Rule refusal: `filmology_dispatcher.rs::a_refusing_rule_rolls_back_the_whole_request`. | **Gap:** the "Also" run is a store unit of work, not a call through the service. Over HTTP the same `create_movie` method runs the same `Graph::create` in one transaction (`dispatcher.rs:496-520`), so I judge it covered. The SQLite fault test shows that a write failing part-way keeps nothing, not even the default date and director. |
| 1.10 A failing store is not "not found" | shown | Check 3: `filmology_memory.rs::an_unavailable_store_fails_and_keeps_its_data` (Failed and Busy), `filmology_dispatcher.rs::an_unavailable_store_is_a_failure_not_not_found`, `http.rs::an_unavailable_store_is_a_failure_with_nothing_in_it`, `graph_store.rs::an_unavailable_store_is_a_failure_not_absence` (real SQLite). A list is never empty when the store fails: `filmology_scenario.rs::list_and_find_movies_over_http`. | Busy is answered as 503 `contention` (`dispatcher.rs:548-550`). Failed is answered as 500 `failure`. |
| 1.11 The store only through the operations | shown | Look. The same scenario passes on two stores: `filmology_memory.rs::scenario_on_the_memory_store` and `graph_store.rs::scenario_on_sqlite_survives_reopen`. | Look: Filmology is generic over `S: Outbox` (`filmology_app.rs:105`). Its methods touch only `w.graph`, the request's `Graph`. They hold no connection, no SQL and no SeaORM type. `Store::transaction` is the only way to the data (`crates/digitalrust-runtime/src/persistence.rs:41-48`). |
| 1.12 Operations | shown | `filmology_dispatcher.rs::every_operation_of_reference_section_5_is_public` (25 operations). | Look: a repeated operation name in the component panics at assembly (`dispatcher.rs:440-451`). A repeated method name panics in its controller (`dispatcher.rs:48-62`). Input is typed by `Field` and `FieldType`, and output by `OutputType` (`crates/digitalrust-core/src/operation.rs`). `Controller::operation` registers exactly one method under the operation's name (`dispatcher.rs:65-73`), and dispatch runs that method (`dispatcher.rs:491`). |
| 1.13 Input checked first | shown | Check 4: `filmology_dispatcher.rs::wrong_input_types_are_refused_before_the_method` (a counter shows the method did not run), `http.rs::input_of_the_wrong_type_is_refused_and_nothing_is_stored`. | `Operation::check` runs before the unit of work opens (`dispatcher.rs:487-489`). It refuses unknown, missing and wrongly typed fields (`operation.rs:67-96`). |
| 1.14 How a request ends | shown | Steps 2 and 14: `filmology_dispatcher.rs::steps_2_and_14_end_as_refused_and_not_found`, `http.rs::step_2_is_refused_as_invalid_input`, `http.rs::step_14_not_found_is_a_result`. Checks 3 and 4: see 1.10 and 1.13. Also, unknown operation: `filmology_dispatcher.rs::an_unknown_operation_is_refused_as_unknown`, `http.rs::unknown_operations_and_media_types_are_refused_apart`. Also, failure answer: `http.rs::an_unavailable_store_is_a_failure_with_nothing_in_it` (the body is exactly `{"ending":"failure"}`). A failure undoes changes: `graph_store.rs::a_write_fault_keeps_neither_movie_nor_poster`. | The endings are mapped in `dispatcher.rs:534-552`. `Ending::Unavailable` is a kind of failure. It is encoded as `"ending":"failure"` with a stable `outcome` code, and no stored data (`crates/digitalrust-codecs/src/json.rs:83`). "Not allowed" is not exercised at step 1, where every operation is allowed. |
| 1.15 Actions and action keys | shown | Step 17: `filmology_scenario.rs::filmology_steps_1_to_20_over_http`, `http.rs::step_17_over_http`, `filmology_dispatcher.rs::step_17_reads_the_director_through_the_action_key`. | Look: `read_movie_director` reads the movie and its director's identifier, then raises `read_director` (`filmology_app.rs:76-93`). It does not read the director entity itself. The key has an empty context and method (`filmology_app.rs:16-23`). So `ActionKey::method` gives `read_director` (`crates/digitalrust-core/src/action_key.rs:27-33`), the method of `CatalogueController`. Without the key, the same call fails (same test). |
| 1.16 A rule is a named unit | shown | Steps 4, 7, 11 and 18: the HTTP scenario, and `filmology_rules.rs::step_4_a_silent_era_movie_becomes_black_and_white`, `filmology_rules.rs::steps_7_and_11_a_given_color_stays`, `filmology_rules.rs::steps_18_to_20_short_film_label`. Scope: `filmology_rules.rs::an_out_of_scope_write_is_refused`, `crates/digitalrust-runtime/src/rules.rs::tests::undeclared_reads_and_writes_are_refused`. | Look: each `ProductionRule` has a key, kind, statement, `reads` and `may_change` (`crates/digitalrust-core/src/rule.rs:89-101`). Both Filmology rules declare them (`crates/digitalrust-conformance/src/filmology_rules.rs`). `check_scope` refuses any read or write outside them (`rules.rs:82-98`). |
| 1.17 A rule never changes structure | shown | Look. | Look: a rule's only effect is an `Assignment` of a value (`rule.rs:72-77`). It is applied through `Graph::update` and `Model::set` (`rules.rs:155-157`, `entity.rs:292-302`). `set` refuses a value the type does not have, a wrong type, a read-only value and a value reference. The model is a `&'static Model`, and no rule can reach it to change it. No assignment form exists for a relationship or a type. The rule content of Step 6 (`crates/digitalrust-runtime/src/rule_change.rs`) builds the same `Content`, so it also sets values only. |
| 1.18 Production rules | shown | Steps 4, 7, 11 and 18: as in 1.16. `rules.rs::tests::reads_through_a_role_and_fires_when_the_role_changes`. | `silent_era_color` reads `releaseDate.year` through a relationship (`filmology_rules.rs:18`). Its consequence sets a value. Production is the only kind of rule, which is allowed. |
| 1.19 A rule's changes, all or none | shown | Steps 18, 19 and 20: `filmology_scenario.rs::filmology_steps_1_to_20_over_http`, `filmology_rules.rs::steps_18_to_20_short_film_label`. `rules.rs::tests::one_refused_assignment_keeps_none`. | Each rule change goes through `Model::set`, so it is checked as in 1.3. `evaluate` writes `after` only when every round succeeds (`rules.rs:24-49`). **Written down:** the runtime change of step 20 is **not** stored. The whole request is rolled back. The HTTP test reads M3 before and after and finds it unchanged. The rules test asserts `runtime` is still 0. |
| 1.20 The service is a channel | shown | Check 5 does not apply (see below). Look. | Look: the HTTP channel holds only the dispatcher and the codec registry (`crates/digitalrust-axum/src/lib.rs:58-61`). It finds the codec, decodes, calls `dispatch` and encodes the ending (`lib.rs:106-124`, `lib.rs:336-389`). The description is made from the operation descriptors (`lib.rs:413`). The only other thing in the channel is admission (concurrency limit and load shedding, `lib.rs:95-102`). That is not application logic. |
| 1.21 Networks and descriptions | shown | `http.rs::the_description_lists_every_operation_with_its_types` (OpenAPI 3.1; one path per operation; input types, for example `year` is an integer; `update_movie` has no `directorName`). `filmology_scenario.rs::list_and_find_movies_over_http` (the list output is an array). | Look: the framework states "Networks offered at Step 1: HTTP" (`lib.rs:4`). The README says the same. Filmology's code has no network code, so it does not know which network carries a request. A known limit (`lib.rs:511`, marked `shortcut:`): an entity output is typed by its type name, and its values are not typed one by one. This agrees with the model but is less detailed than the input. |
| 1.22 Endings told apart on the network | shown | `http.rs::step_2_is_refused_as_invalid_input` (422 `invalid_input`), `http.rs::step_14_not_found_is_a_result` (200, `outcome` `not_found`), `http.rs::an_unavailable_store_is_a_failure_with_nothing_in_it` (500 `failure`), `http.rs::input_of_the_wrong_type_is_refused_and_nothing_is_stored` (422 `invalid_input`), `http.rs::unknown_operations_and_media_types_are_refused_apart` (404 `unknown_operation`, 415). | Each ending has its own status and body (`lib.rs:392-410`). Not allowed would be 403. Over HTTP, check 4 shows that nothing was stored. That the method did not run is shown in the dispatcher test (1.13). |

## Reviewer checks (spec §7)

| Check | Result | Evidence |
|---|---|---|
| 1. The 20-step scenario | shown | `filmology_scenario.rs::filmology_steps_1_to_20_over_http`, together with `scenario.rs::filmology` for the results the service cannot read (see "How the scenario is run"). |
| 2. Abstract type and read-only value refused | shown | `filmology_memory.rs::abstract_types_and_read_only_values_are_refused`. |
| 3. Unavailable store is a failure | shown | Memory, dispatcher, HTTP and real SQLite: see 1.10. |
| 4. Wrong input type refused, method not run | shown | `filmology_dispatcher.rs::wrong_input_types_are_refused_before_the_method`, `http.rs::input_of_the_wrong_type_is_refused_and_nothing_is_stored`. |
| 5. One operation through two interfaces | does not apply | DigitalRust offers one interface for operations: HTTP with OpenAPI. `/components/{id}/operations/{name}` is the same HTTP interface. Events have an AsyncAPI description, but no operation is called through it. MCP is not offered. The check applies when a second interface is offered, for example MCP or a Reticulum service. |

## DigitalRust choices recorded

- **Step 20.** A rule's refused change rolls back the whole request, including the runtime change that triggered it. The runtime of M3 stays 0. Over HTTP the request is refused as `invalid_input` (422). This choice is in the implementation specification §1, "Action 20".
- **Refusal kind.** Every refusal from the model or a rule (restriction, multiplicity, composition, value reference, rule scope) is answered as "refused as invalid input" (422). Examples are step 9 and step 20.
- **Steps 12 and 16 over HTTP.** No operation detaches an owned poster, and `update_movie` does not accept `primaryPoster` or `directorName`. So over HTTP both steps are refused at the input check (`unknown_input`). In the store run they are refused by the model (`Composition`, `ValueReference`).
- **Defaults.** A default Date has year 2000. A default runtime is 0, so `short_film_label` does not fire at creation. Default texts are empty.
- **Filmology is hand-written** (`crates/digitalrust-conformance/src/filmology.rs`, `filmology_app.rs`). The sheet allows this at step 1.
- **Busy store.** A busy store is answered 503 with `"ending":"failure"` and `outcome` `contention`.
- **Network.** HTTP only, at step 1.
- **Stores.** The 20 steps run through the service on the memory store. Steps 1 to 16 also run on SQLite and survive a reopen.

## Verdict

**Compliant with step 1.** All 22 rows are shown. No row fails, and none is not checked.

No row fails or is unchecked, so none needs closing. Three gaps do not change the verdict, but tests would make the evidence match the sheet word for word:

1. **1.4 Also.** Add a test that adds a second primary poster to M2 after the scenario.
2. **1.9 Also.** Add a test that calls `create_movie` through the service with `primaryPoster.fileName` and a missing `director`, then checks that no movie or poster is stored.
3. **Scenario through the service.** Steps 17 to 20 are not run on SQLite. A dispatcher run of all 20 steps on `GraphStore` would show the rules on the real store.

## Audit at `438af68`, 31 December 2026

Made by an AI agent, not an independent human review. **The verdict above is unchanged and still belongs to the commit it names.** Every test this sheet cites is present, and the suites pass. The three gaps listed above were not closed. Line numbers in the evidence are those of the reviewed commit. A release needs this sheet filled in again at the release commit ([#22](https://github.com/DafrionTech/DigitalRust/issues/22)). See the [audit](README.md#audit-at-438af68-31-december-2026) for what was and was not checked.
