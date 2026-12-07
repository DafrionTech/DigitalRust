# EuroCom diagram validation: acceptance report

Run 2026-12-07 of the `daf-eurocom-diagram-validation` skill against the EuroCom reference twin, with the DigitalRust native renderer exercised through the diagram catalogue's EuroCom data source. It repeats the first run of 2026-12-03 after the native fixes for defects 3–6 (see "Integration defects").

## Environment

- **Twin:** `eurocom-reference`, model IRI `urn:daf:model:2b098f05-3cc7-4637-9a68-0dad07564747#model`, descriptor `models/instances/eurocom/twin.json`
- **Core:** `dafrion-server 0.1.0` (debug build), built 2026-12-05 from a Dafrion working tree with local changes, so its exact source is not a clean revision. The checkout's HEAD at the run was `e623ca4` (committed 2026-12-07, after the build). HTTP on 127.0.0.1, state root a disposable scratch directory. The first run used Dafrion `584487a`.
- **Source revision:** `1546e5752cacb942680e909072835d47cdb3e293dfc53bd7410178710cc5136c`. It was stable for every preview and its repeat, so no `REVISION_CHANGED`. The first run's revision was `5f120904bb43…`. In between, Dafrion `24b3dd6` swapped the reversed dates of Spare Parts Depot Consolidation, which is not in any selection.
- **Core output versus the first run:** every preview drew the same hits, with the same IRIs, labels, roles, bounds and size. Only the source revision changed. The `architecture` and `dependency` SVGs also gained type-icon glyphs, so their digests changed (`2d8f1b6ddf08` and `1ea654b7cedf`, each equal to its repeat). Every other digest is unchanged. The captures in `core/` and `report.json` are from this run.
- **Catalogue:** `GET /v1/diagrams/types` lists 44 types, all available, at upstream `7a2e221`. Presets: `daf:gantt` and `daf:capability_heatmap`, with no preset findings.
- **Calls used:** only the read-only `POST /v1/diagrams/candidates` and `POST /v1/diagrams/preview`. No `create_diagram` call was made and no view was saved. The Dafrion working tree and `models/` are unchanged. Core startup created its own bootstrap state (three unapproved change plans, broker and notification databases) in the scratch state root; nothing was accepted.
- **Selection:** 3–12 related EuroCom resources per notation, found by walking recorded typed relationships from the seed `Go to Market` capability (`element_4fbf844c…`). The descriptor's process seed `element_d0962d4a…` exists, but its type is `dBusinessProcess` and its label is "Field Services Management", not transmitter restoration.
- **Bindings:** every binding names an asserted DAF property or first-class relationship (see `tools/run.py`, `SPEC`). Where none exists, the row is `INSUFFICIENT_DATA` and nothing was supplied.
- **Native renderer:** `dionysus-visualization` at this branch, through `examples/diagram_catalogue.rs` → `examples/eurocom/`. Native snapshots are generated from the captured Core hits (IRIs, labels, recorded direction) plus asserted values, and every value is checked against Core's printed value with 0 mismatches. The heatmap's `Increments` and `IncrementsToBe` are carried as asserted text, so the native cell is unknown, as in Core.

`eurocom_pages_draw_core_facts_or_say_why` asserts the following for each page:
- every native source reference is an element or relationship Core drew;
- every relationship Core drew is drawn natively, by IRI (for example schema 4/4 and high-level 8/8), or, for deployment and nested, by nesting the target inside the source (a deployment node's further hosting locations are wires by IRI), or, for venn, by position: each membership is recorded member → set, and each member's mark lies wholly inside the circle of every set it belongs to and wholly outside every other, so no further membership is drawn;
- tree and org-chart wires carry the recorded relationship IRI and start at its recorded source;
- there are no known omissions (0 on every page). Screenshots are in `native/` (Dafrion dark theme). This is a captured snapshot, not a live host integration.

## Totals (52 catalogue keys)

PASS 26, INSUFFICIENT_DATA 16, UNINTEGRATED 7, OUT_OF_SCOPE 3, CORE_PASS_NATIVE_UNVERIFIED 0, FAILED 0.

First run (2026-12-03): INSUFFICIENT_DATA 16, PASS 13, CORE_PASS_NATIVE_UNVERIFIED 10, UNINTEGRATED 7, FAILED 3, OUT_OF_SCOPE 3.

Status rules: `PASS` means Core and native both verified by IRI. `FAILED` here always means a native defect; every Core preview in scope passed. `CORE_PASS_NATIVE_UNVERIFIED` means the native renderer either has no faithful drawing or draws marks without element identity.

## Diagram by diagram

| Key | Core type | Class | Status | Selected | Core preview | Native evidence / reason | Core diagnostics |
|---|---|---|---|---|---|---|---|
| `architecture` | `architecture` | A | **PASS** | 12 | dafrion-graph/1.0.0, 1466×866, hits {'relationship': 16, 'resource': 12}, digest `2d8f1b6ddf08` = repeat | 12/12 elements, 16/16 relationships by IRI; budget note: 12 components > 8 |  |
| `current-state` | `it_current_state` | AB | **PASS** | 12 | dafrion-structure/1.0.0, 580×474, hits {'relationship': 15, 'resource': 12}, digest `af48bb4db793` = repeat | 12/12 elements, 15/15 relationships; groups = asserted ApplicationType; budget note: 12 in Custom > 5 |  |
| `high-level` | `high_level` | A | **PASS** | 9 | dafrion-structure/1.0.0, 352×654, hits {'relationship': 8, 'resource': 9}, digest `7c98737e258b` = repeat | 9/9 elements, 8/8 relationships by IRI; drawn without phases (EuroCom asserts none), so no phase bars |  |
| `deployment` | `deployment` | A | **PASS** | 12 | dafrion-structure/1.0.0, 2120×220, hits {'relationship': 12, 'resource': 13}, digest `e9ad7327f591` = repeat | 12/12 elements, 12/12 relationships: elements by IRI, with hosted applications as artifact chips carrying their own IRI; 9 hosting links shown by nesting, 3 as wires by IRI in recorded direction (1 node-to-node link, and `ss3 Server`'s 2 further `dLocationHostsNode` locations as dashed "hosts" wires from Bologna and London, each short and straight across the gap into `ss3 Server`; the node stays nested in Frankfurt, its first; the node-to-node wire runs under the zones and crosses neither). The first run's PASS had missed the 2. Budget note: 7 nodes > 6 |  |
| `nested` | `nested` | AC | **PASS** | 5 | dafrion-hierarchy/1.0.0, 652×196, hits {'relationship': 4, 'resource': 5}, digest `4011a4dc117b` = repeat | 5/5 elements; containment shown by nesting |  |
| `layers` | `layer_stack` | BC | **INSUFFICIENT_DATA** | 12 |  | No asserted layer classification on dApplicationComponent or dLogicalAppComponent. |  |
| `delta` | `architecture_delta` | B | **INSUFFICIENT_DATA** | 15 |  | No explicit baseline revision or change assertions; a same-revision before_revision would be a fabricated delta. |  |
| `medallion` | `medallion` | AC | **INSUFFICIENT_DATA** | 12 |  | No asserted bronze/silver/gold (or other) data tier on dTable or dDataEntity. |  |
| `flowchart` | `flowchart` | AD | **PASS** | 3 | dafrion-process/1.0.0, 327×356, hits {'relationship': 3, 'resource': 3}, digest `024be545c984` = repeat | 3/3 elements, 3/3 relationships |  |
| `swimlane` | `swimlane` | AC | **INSUFFICIENT_DATA** | 8 |  | No typed role-to-process allocation; dRole relates only to dCapability, dOrganizationUnit and unresolved generic connectors. |  |
| `process` | `process` | A | **PASS** | 12 | dafrion-process/1.0.0, 940×472, hits {'relationship': 12, 'resource': 12}, digest `7e3c75fd827f` = repeat | 12/12 elements, 12/12 relationships; budget note: 12 steps > 9 |  |
| `data-flow` | `data_flow` | AD | **PASS** | 8 | dafrion-structure/1.0.0, 1016×192, hits {'relationship': 7, 'resource': 8}, digest `132510fbaaf0` = repeat | 8/8 elements, 7/7 relationships by IRI; drawn without trust boundaries (EuroCom asserts none) |  |
| `sequence` | `sequence` | AD | **INSUFFICIENT_DATA** | 3 |  | No asserted interaction order and no typed message relationships between dController and dAPIOperation. |  |
| `state-machine` | `state_machine` | D | **OUT_OF_SCOPE** | – |  | Class D only; outside the requested A/B scope |  |
| `service-blueprint` | `-` | ACD | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `event-model` | `-` | AD | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `integration` | `dp_integration` | AD | **INSUFFICIENT_DATA** | 14 |  | dp_integration needs distinct source/platform/consumer classes; EuroCom application-to-application links cannot be split into source and consumer by class without inventing roles. Notation equivalence of dp_integration to DigitalRust integration is also unverified. |  |
| `sbgn` | `-` | C | **OUT_OF_SCOPE** | – |  | Excluded by the skill |  |
| `schema` | `database_schema` | A | **PASS** | 8 | dafrion-structure/1.0.0, 1736×192, hits {'relationship': 4, 'resource': 8}, digest `60151de43464` = repeat | 8/8 tables, 4/4 foreign_key relationships by IRI, as header-to-header links labelled "cardinality unknown"; budget note. Rendering problem: the 4 labels overlap (see Rendering problems) | no column or constraint values are bound; physical schema detail is missing; 4 relationship(s) carry no modeled cardinality; it is shown as unknown, not assumed |
| `dependency` | `dependency_graph` | AB | **PASS** | 12 | dafrion-graph/1.0.0, 1174×1284, hits {'relationship': 14, 'resource': 12}, digest `1ea654b7cedf` = repeat | 12/12 elements, 14/14 relationships; budget note: 12 > 9 |  |
| `trace` | `-` | AB | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `matrix` | `-` | B | **UNINTEGRATED** | – |  | No Dafrion Core type mapped (catalogue has no exact equivalent; dp_security_matrix is not a substitute for matrix) |  |
| `uml` | `uml_class` | A | **PASS** | 12 | dafrion-structure/1.0.0, 776×624, hits {'relationship': 20, 'resource': 12}, digest `db6ff1d117a2` = repeat | Class editor: 12 classes, 20 associations by IRI | 21 relationship(s) carry no modeled cardinality; it is shown as unknown, not assumed; 1 relationship(s) connect participants that are not drawn as boxes or are self-links |
| `er` | `er` | A | **PASS** | 10 | dafrion-structure/1.0.0, 536×624, hits {'relationship': 9, 'resource': 10}, digest `4749d7b42fb0` = repeat | Class editor (ER style): 10 entities, 9 associations by IRI | 9 relationship(s) carry no modeled cardinality; it is shown as unknown, not assumed |
| `tree` | `tree` | B | **PASS** | 9 | dafrion-hierarchy/1.0.0, 1488×280, hits {'relationship': 8, 'resource': 9}, digest `9ef890e0f240` = repeat | 9/9 elements, 8/8 relationships by IRI, recorded child → aggregate, as Core draws them (MISSION, then VISION, then 7 goals). Correction: the first run's adapter took the source as the parent and drew only 2 wires in a wrong hierarchy; its PASS was not supported |  |
| `org-chart` | `org_chart` | A | PASS | 4 | dafrion-hierarchy/1.0.0, 624×184, hits {'relationship': 3, 'resource': 4}, digest `8942e7da1aeb` = repeat | Native fidelity: 4/4 elements and 3/3 relationships by IRI; wires carry the recorded `dRoleisAssociatedToOrganization` IRIs, role → unit. Role `Customer support` is laid out under its first unit (IT); its association to the second unit is a dashed "also reports to" wire with its own IRI, role → unit | 3 `reporting` link(s) lead outside the selection and are not drawn |
| `pyramid` | `pyramid_funnel` | BC | **PASS** | 9 | dafrion-sets/1.0.0, 864×586, hits {'resource': 9, 'property': 9}, digest `c4a5767111d2` = repeat | 9/9 levels by IRI (bar and text); priority values match Core; budget note | widths show rank order, not measured quantities (not every level has a non-negative quantity) |
| `venn` | `venn` | BC | **PASS** | 6 | dafrion-sets/1.0.0, 724×604, hits {'relationship': 3, 'resource': 6}, digest `69c5a99ed91b` = repeat | 6/6 elements (3 sets and 3 members) by IRI; 3/3 memberships verified by position, as hosting is for deployment: each member's mark lies wholly inside its recorded set's circle and outside the other two, in recorded direction (member → set), and no further membership is drawn. A membership has no relationship IRI on the drawing | regions are schematic: their sizes do not represent member counts |
| `treemap` | `treemap` | B | **PASS** | 12 | dafrion-chart/1.0.0, 888×488, hits {'resource': 12, 'property': 12}, digest `b0300b7690a9` = repeat | 12/12 FTE parts by IRI; values match Core. Rendering: 8 small parts have no visible label (see Rendering problems) |  |
| `fishbone` | `fishbone` | AD | **INSUFFICIENT_DATA** | 8 |  | No dRisk instances and no asserted causal relationships for dIssue. |  |
| `loop` | `loop` | AB | **PASS** | 8 | dafrion-process/1.0.0, 1039×799, hits {'relationship': 1, 'resource': 8}, digest `bbb2a2e9aff8` = repeat | 8/8 stages by IRI, 1/1 relationship by IRI; only the recorded link is drawn and the open loop is noted; budget note | the stage links do not form one closed cycle; only actual links are drawn and no feedback edge is added |
| `timeline` | `timeline` | B | **PASS** | 8 | dafrion-board/1.0.0, 1104×212, hits {'resource': 8, 'property': 8}, digest `3f773f7b96a0` = repeat | 8/8 events by IRI (card and dot); note: 2 events too close |  |
| `gantt` | `gantt` | ABD | **PASS** | 8 | dafrion-temporal/1.0.0, 1427×488, hits {'resource': 14, 'property': 16}, digest `4ee7cafe6ee8` = repeat | 14/14 elements by IRI: 8 initiatives, and 6 capability lanes on their lane bands. The 8 lane memberships are shown by position, as in Core (each initiative has one lane in this selection) | lane `Customer Management` is shown because `Customer Improvement` is linked to it; it was not selected; lane `Marketing` is shown because `5G Program` is linked to it; it was not selected; lane `Go to Market` is shown because `Next gen Web Portal` is linked to it; it was not selected; lane `Workforce Strategy` is shown because `Account Setup and Verification` is linked to it; it was not selected; lane `Call Center Management` is shown because `Integrate Field with Call Center` is linked to it; it was not selected; lane `Finance` is shown because `Virtual Routing` is linked to it; it was not selected; 8 lane membership(s) come from first-class relationships and are shown by position; actuals unavailable: no item has usable bound planned and actual date ranges; missing dates stay unavailable, and health never establishes completion |
| `schedule-network` | `-` | AD | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `kanban` | `kanban` | AB | **PASS** | 8 | dafrion-board/1.0.0, 264×506, hits {'resource': 8, 'property': 8}, digest `87675bda26a7` = repeat | 8/8 elements; columns = asserted status |  |
| `story-map` | `story_map` | AC | **PASS** | 3 | dafrion-board/1.0.0, 566×228, hits {'relationship': 2, 'resource': 3}, digest `ff50dbe8144d` = repeat | 3/3 elements, 2/2 relationships by IRI (links previously carried a synthesized `from->to` id) |  |
| `steps` | `-` | AC | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `git-graph` | `-` | BC | **OUT_OF_SCOPE** | – |  | External Git evidence, not a EuroCom DAF model |  |
| `user-journey` | `user_journey` | AD | **INSUFFICIENT_DATA** | 12 |  | No explicit journey stage ordering on dActor/dBusinessUseCase. |  |
| `bar` | `bar` | B | **PASS** | 12 | dafrion-chart/1.0.0, 964×400, hits {'resource': 12, 'property': 12}, digest `436dbeb86632` = repeat | 12/12 bars by IRI; values match Core |  |
| `line` | `line` | B | **INSUFFICIENT_DATA** | 8 |  | No ordered observation series for any dMeasurementIndicator; dFinancialPeriod has no instances. |  |
| `scatter` | `scatter` | B | **PASS** | 8 | dafrion-chart/1.0.0, 924×444, hits {'resource': 8, 'property': 16}, digest `8408d5116210` = repeat | 8/8 dots by IRI; values match Core |  |
| `radar` | `radar` | B | **INSUFFICIENT_DATA** | 8 |  | Core requires at least three comparable numeric value bindings per series; dCapability asserts only two numeric properties (Criticality, Risk) and dMeasurementIndicator levels are single dQuantityValue amounts. |  |
| `polar` | `polar` | BC | **INSUFFICIENT_DATA** | 8 |  | No angular or cyclical values asserted. |  |
| `waterfall` | `waterfall` | B | **INSUFFICIENT_DATA** | – |  | No dFinancialPeriod, dCostPeriod or dRevenuePeriod instances; no signed components. |  |
| `heatmap` | `heatmap` | B | **PASS** | 8 | dafrion-chart/1.0.0, 724×318, hits {'resource': 8, 'property': 16}, digest `4fe365592b5c` = repeat | 8/8 rows by IRI (label and cells); Criticality and Risk match Core; the 16 non-numeric Increments cells are unknown, drawn "?", not zero, as in Core | `Employees Security Management` has no usable Increments: `None` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Employees Security Management` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Enterprise` has no usable Increments: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Enterprise` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Go to Market` has no usable Increments: `Defined` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Go to Market` has no usable Increments To Be: `Defined` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `HR` has no usable Increments: `Under Development` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `HR` has no usable Increments To Be: `Under Development` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `IT Service Provisioning` has no usable Increments: `None` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `IT Service Provisioning` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Repair` has no usable Increments: `Defined` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Repair` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Sales Planning` has no usable Increments: `None` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Sales Planning` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Technical Infrastructure Services` has no usable Increments: `None` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; `Technical Infrastructure Services` has no usable Increments To Be: `Initial` has datatype http://www.w3.org/2001/XMLSchema#string, not a number; 16 cell(s) are unknown and drawn as '?', not as zero |
| `sankey` | `sankey` | BD | **INSUFFICIENT_DATA** | 8 |  | No quantified directed flows between dResource and dBusinessProcess. |  |
| `unit-grid` | `-` | B | **UNINTEGRATED** | – |  | No Dafrion Core type mapped; no exact equivalent among the 44 registered types |  |
| `quadrant` | `quadrant` | B | **PASS** | 8 | dafrion-chart/1.0.0, 924×464, hits {'resource': 8, 'property': 16}, digest `ad30be0e957a` = repeat | 8/8 items by IRI; positioned relative to the data range (derived; no thresholds asserted) | quadrant thresholds were not declared; the dividing lines are drawn at the data midpoint as view-only guides |
| `wardley` | `wardley` | AD | **INSUFFICIENT_DATA** | 8 |  | No asserted visibility or evolution stage on dCapability/dBusinessService. |  |
| `exploded` | `exploded_axonometric` | AC | **INSUFFICIENT_DATA** | 8 |  | No asserted part order or offset; dContainer has no instances. |  |
| `plan` | `axonometric_plan` | AC | **INSUFFICIENT_DATA** | 12 |  | No asserted placement (x, y, width, depth) for dLocation or dDeploymentNode. |  |

## Findings by kind

### Missing mappings
- Seven keys have no Core type and no exact equivalent among the 44: `service-blueprint`, `event-model`, `trace`, `matrix`, `schedule-network`, `steps`, `unit-grid`. `dp_security_matrix` exists but is not a substitute for `matrix`.
- Two candidate aliases have unverified notation equivalence: `integration` → `dp_integration` (data-platform source, platform and consumer roles), and `schema` → `database_schema` (rendered, but only physical-schema semantics were checked).
- `radar`: Core requires at least three numeric value bindings per series (`invalid_request`). The mapping roots offer at most two (`dCapability` Criticality and Risk).

### Integration defects
1. **Core (Dafrion), severe:** a `scatter` or `quadrant` preview whose x (or y) values are all equal, such as a single item, never returns. The HTTP layer answers `504 read_timeout` after 15 s, but the worker thread keeps spinning at 100 % CPU until the process is restarted; 8 threads were stuck during this run. Reproduce: one `dCapability` with x = `dCapability__Criticality` and y = `dCapability__Risk`. Root cause: `crates/dafrion-server/src/diagram/chart.rs` `ticks()`. With `min == max` the span becomes `f64::EPSILON`, the step falls below one ULP of `min`, so `value += step` never advances. When `start < min` nothing is pushed, so the 64-tick cap never trips. **Fixed in Dafrion [`6f10d71`](https://github.com/FreeTAKTeam/Dafrion/commit/6f10d71)** (2026-12-03): an axis with no width gets a single tick at its value, and the tick walk is index-based and bounded. Regression tests `a_single_item_scatter_or_quadrant_renders` and `ticks_cover_the_range_and_finish_when_it_has_no_width`. Replaying the request above on a rebuilt Core returns in about 0.3 s, with no thread left busy. The 26 previews of the first run were captured before the fix; none of them hit the hang. The 2026-12-07 binary was built after the fix was committed, but from a tree with local changes, so whether it contains the fix was not checked. None of its previews hit the hang either.
2. **Native (DigitalRust), fixed on this branch:** `planning::timeline` looped forever when two events on one side fell within a card's width (EuroCom: three initiatives start 2018-01-02). The tier search is now bounded and the crossing is noted. Regression test: `events_on_one_date_are_placed_and_noted`.
3. **Native, fixed on this branch:** org chart and tree wires now carry the recorded relationship IRI (`TreeNode.link`) and run from the recorded source (`link_up`), and the EuroCom tree is drawn as Core draws it. A node's further parents (`TreeNode.also`: parent, relationship IRI, direction) are drawn as dashed second-line wires with their own IRI in the recorded direction, so the org chart's role associated to two units now draws all 3 of 3 relationships. The tree is still laid out by the first parent. Tests: `eurocom_pages_draw_core_facts_or_say_why`, which checks every IRI and the start point (0 omissions), and `a_second_parent_is_a_dashed_wire_with_its_relationship`.
4. **Native, fixed on this branch:** pyramid levels, Venn sets and regions, treemap parts, timeline events, bars, scatter dots, quadrant items, heatmap rows, loop stages, gantt lane bands and deployment artifact chips now carry their element IRI (ADR-023). Library tests: `bars_and_dots_carry_their_elements`, `an_event_carries_its_element`, `a_lane_carries_its_element`, `an_item_carries_its_element`, `an_artifact_carries_its_element_id`, `an_open_loop_draws_only_its_links_and_is_noted` (stage ids), and the pyramid, Venn and treemap id test in `hierarchy.rs`. The EuroCom test asserts every reference. Story-map links had no identity until `CardLink.id` was added on this branch (test `a_link_carries_its_relationship`). Venn membership is shown by position, as nesting shows hosting, so it carries no relationship IRI. A region's mark carries its member element, and one mark can stand for several memberships. The EuroCom test now checks each recorded membership geometrically (library test `a_region_sits_inside_exactly_its_sets`). Remaining: in a three-set Venn, a two-set region's padded label box can reach just inside the third circle; its centre is always clear (`skills`: corners 123 and 127 from the centre, radius 130). EuroCom has only one-set regions.
5. **Native, fixed on this branch:** heatmap cells can be unknown (`?`, not zero; library heatmap tests), the loop draws only the recorded links and notes the open loop (`an_open_loop_draws_only_its_links_and_is_noted`), and a data flow may have no trust boundaries (`a_data_flow_without_trust_boundaries_draws_its_steps_and_flows`). All three are now drawn natively from EuroCom. **Still open in `linked.rs`:** the linked-model heatmap adapter still refuses a row with a non-numeric value instead of drawing it as unknown, and its story-map links pass no relationship id.
6. **Native, fixed on this branch:** `schema` draws a relation with no column keys as a header-to-header link with its IRI and "cardinality unknown" (`a_relation_without_column_keys_is_a_table_link_with_its_id`), so all 4 are drawn. `high-level` with no phase scopes draws its components and connections (`a_high_level_without_phases_draws_components_and_connections`), so all 8 are drawn. A high level (or current state) that has phases now draws a link to or from an unscoped component, which is drawn as a cross-cutting bar, with its relationship IRI and in its recorded direction. The wire meets the top bar straight down at the other end's column, or meets a lower bar on its outer side. A link that still cannot be drawn, for example to an in-house phase drawn only as a banner, is noted on the figure (test `a_high_level_with_phases_draws_links_to_its_bars`). EuroCom asserts no phases, so this case is covered by the library test only.
7. **Binding semantics (documentation):** a `nested` containment relationship must be bound on the member class with direction `incoming`. Binding it on the container is accepted, but nothing is nested (diagnostic only).
8. **Native, fixed on this branch:** `deployment` places a node in one zone, so `ss3 Server`'s second and third hosting locations (2 recorded links) were omitted. A zone is now a valid link end, so each further hosting location is drawn as a dashed "hosts" wire from that zone to the node, with its relationship IRI and in its recorded direction, and its own dashed legend entry, apart from the solid network path. A wire to a neighbouring column now runs directly from either side, so the zone leaves by the side facing the node (test `a_zone_to_node_hosting_link_is_drawn_with_its_id_and_direction`; the EuroCom test now expects 0 omissions). The first run reported deployment as PASS without checking each hosting relationship.

### Rendering problems
- Core SVGs have no background and use dark-theme text (`#D8E4EE`), which is unreadable on a light page. Embedding hosts must supply the dark surface.
- Core `gantt`: the first axis label "Jan 2021" is clipped at the SVG edge. No other Core SVG has clipped or overlapping text (checked in a browser on all 26).
- Core `quadrant`: the "Enterprise…" label sits on the midpoint guide (thresholds not asserted).
- Native complexity-budget notes (renderer advice, not failures) on architecture, current-state, deployment, schema, dependency, process, pyramid, loop and timeline.
- Native screenshots of 2026-12-07 (all 26 pages were re-captured; the catalogue's toolbar has changed since the first run):
  - `schema`: the four "cardinality unknown" labels of the keyless links into Transmitter are drawn on top of each other, so only one is readable.
  - `loop`: the open-loop note names all 7 missing links with the full stage labels, and it runs past the bottom of the 1280 × 900 window.
  - `treemap`: the 8 smallest parts are too thin for a label. Their names are only in the accessible names.
  - `timeline`: the cards stacked over 2018-01-02 touch each other (the crossing note says so).
  - `quadrant`: the "Technical Infrastructure Services" label is struck through by the midpoint guide, as in Core.
  - `bar`: some value labels touch a grid line.
  - `deployment`: both dashed "hosts" wires are short and straight, London's into `ss3 Server`'s left side and Bologna's into its right side. The node-to-node wire, whose ends both sit in the lower half, runs under the zones instead of over the top, so no wires cross and none run alongside another; no wire passes through a box, icon, heading or label pill. Remaining: the under-the-bottom lane is used only in deployment (zones framed) and only when both ends are in the lower half; a zone spanning several columns still registers its last column, which deployment (one column per zone) never meets.
  - The catalogue prefixes every figure note with "Over budget:", including notes that are not budget advice (open loop, omitted links, close events). This is in `src/architecture_view.rs` and was not changed.

### Insufficient EuroCom model data (no data was added)
- Layers, medallion tiers, a delta baseline, swimlane role allocation, sequence order, journey order, causal (fishbone) links, angular (polar) values, financial periods (waterfall), quantified flows (sankey), Wardley evolution, and exploded or plan geometry are all unasserted. See the rows above.
- Data quality seen in passing:
  - `dCapability__Increments` and `IncrementsToBe` hold text ("Initial", "Under Development"), so the heatmap preset shows them as unknown.
  - `dGoal__Priority` mixes `xsd:int` with plain literals.
  - Some `dQuantityValue` named "Count of …" carry unit `FTE`, and some amounts (99.95) are untyped.
  - The `dTable` names `covers` and `Activity` are duplicated.
  - Several relationship types are recorded opposite to their names (for example, `dApplicationRunsInNode` has the node as source). Their direction was kept as recorded.
  - 8 `dafi:ExternalElement` capabilities were excluded from selections.

## Reproduce

1. Start Core: `dafrion-server --address 127.0.0.1:8099 --twin models/instances/eurocom/twin.json --state-root <scratch>`.
2. Index the model: `python3 -I tools/index_ttl.py eurocom.ttl flagship-overlay.ttl index.json`.
3. Run the previews: `python3 -I tools/run.py mapping.tsv index.json out`.
4. Regenerate the native data: `python3 -I tools/emit_rust.py out index.json ../../examples/eurocom/data.rs`.
5. Open the catalogue: `cargo run --example diagram_catalogue`, then choose "Data: EuroCom twin", or pass `--scene eurocom-KEY --snap out.png` to render one page headless.

## Legacy (Sparx EA) views converted to the new engine

All 160 legacy `models/instances/eurocom/views/*.view.json` files were checked with `dafrion graphical-view validate`.

- **36 pass** with no errors. Only these were converted, as requested.
- **124 fail**, all for one reason: nodes reference Sparx objects that are absent from the model (`urn:dafrion:sparx-object:…`). They are listed in `legacy/skipped.json`.
- The 11 `views/*.ttl` files are semantic memberships, not drawn diagrams, so they were not converted.

**Conversion.** It follows `digitalrust_view::NativeDiagram::migrate_legacy`:

- The fixed membership is the saved occurrences' elements and the connectors' relationships.
- Each EA origin becomes a view-only pin. All 261 occurrences landed on their EA coordinates.
- An element that EA drew twice keeps its first position.
- The type is `architecture` for every view. It is the only type Core rated ready for all 36, and it is the box-and-line equivalent of an EA diagram. Views were not reinterpreted by name, so "Kanban" and "Road Map" views stay box-and-line.

The saved diagrams were created in a scratch Core state root, and the model was not written. Outputs:

- New-format saved views: `legacy/converted/`
- Core SVGs: `legacy/svg/`
- Gallery: `legacy/index.html`
- Per-view report: `legacy/report.json`
- Converter: `tools/convert_legacy.py`

**Core results.** All 36 rendered with every element and relationship drawn. Core also drew recorded relationships between members that the EA diagram omitted: 1 in EuroCom Location / Node, 9 in Eurocom KPIs, 5 in Multi Channel Impact.

**Native results.** The catalogue's "EuroCom legacy views" group has one page per view, plus `--scene eurocom-legacy-N` for headless runs. Screenshots are in `legacy/native/`. The test `legacy_views_draw_their_own_elements` asserts that each page draws exactly its view's elements and relationships, by IRI.

**Native limits found:**

- EA positions are deliberately not used natively. The native architecture canvas lays out unscoped components with the shared engine (`digitalrust_view::layout_graph_with`):
  - Columns are the engine's ranks, and the order down each column is its crossing-reduced order.
  - A view with no links wraps into a near-square block.
  - Before this change, each unscoped component was its own column, so these views drew as one long row.
  - Links that skip a rank still route over the top, because the engine has no dummy nodes yet (the existing shortcut in `lib.rs`).
  - Built-in examples, which have at most one unscoped component, are unchanged; the visual regression references pass.
- 9 views exceed the native 8-component budget and are noted on their pages.

## DAF type decorators (ADR-024)

Every EuroCom page, the 26 notations and the 36 legacy views, is drawn with the ADR-024 type decorators and the **DAF 7 icon set**. The icons are the 24 × 24 vector icons Dafrion imported from DAF 7.0.0 Beta 10 (`assets/icons/vector`, Dafrion `a5c0355`), vendored as path data in `dionysus-visualization`'s `daf_icons.rs` (all 78 DAF 7 icons, given out by `decorate::daf_types`) by `tools/emit_icons.py`. All 34 EuroCom classes have one. Each icon is drawn as vectors, 16 points square, in a rounded frame of its own domain colour with a transparent inside, as Dafrion draws it.

Each diagram has two switches, Icons and Type names (Auto / Always / Never). Auto applies the rule below, and each switch says what Auto decided for that diagram.

- **Where they appear:** decorators appear only where a page mixes types (`Decorate::Auto`). Each element of a known type carries its 16 × 16 DAF icon in its top-right corner, and each type is named once in the legend with its icon.
- **Type tags:** the decorated elements' type tags are dropped, because the icon, the legend and the accessible name already say the type.
- **One-type pages:** a page that draws a single type (for example the capability catalogs, or the kanban of initiatives) is not decorated.
- **Decorated pages:**
  - Notations: architecture, deployment, nested, dependency, process, org chart, story map.
  - Legacy views: every view that mixes types, such as EuroCom Location / Node, Eurocom KPIs, Functional requirements and Multi Channel Impact. Multi Channel Impact shows eight types.
- **Test:** `eurocom_pages_show_daf_type_icons_only_where_types_mix` checks that every type drawn has a DAF icon and is in the legend, and that no decorated element still names its type.
- **Screenshots:** `native/` and `legacy/native/` were re-captured with decorators (Dafrion dark theme).
- **Not decorated:** chart marks (bars, dots, wedges) and the UML/ER class editor pages are not decorated (ADR-024 "Not yet" and its chart rule).

