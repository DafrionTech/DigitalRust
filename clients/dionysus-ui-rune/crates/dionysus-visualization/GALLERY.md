# Dionysus diagram gallery

Screenshots of every diagram type `dionysus-visualization` builds, drawn by the Rune client in this repository in its dark theme. Each figure is the notation's built-in example (`models::example`), so you can reproduce it, or its SVG, with the commands in the [README](README.md). A light-theme screenshot sits beside each one in the same folder, named `<key>-light.png`.

What you can edit in each type is in the [editing matrix](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/crates/dionysus-visualization/EDITING.md).

The two class diagram styles are built by the class model (`class`), not by `Notation`; the 51 catalogue notations follow them.

## Class diagrams (#59, #97, #98)

| UML class | Entity–relationship |
|---|---|
| ![UML class diagram](../../evidence/class-gallery/uml.png) | ![Entity–relationship diagram](../../evidence/class-gallery/er.png) |

## Structure and architecture (#81–#88)

| Notation | Key | Screenshot |
|---|---|---|
| Architecture | `architecture` | ![architecture](../../evidence/architecture/architecture.png) |
| IT current state | `current-state` | ![IT current state](../../evidence/architecture/current-state.png) |
| High level | `high-level` | ![high level](../../evidence/architecture/high-level.png) |
| Deployment | `deployment` | ![deployment](../../evidence/architecture/deployment.png) |
| Nested | `nested` | ![nested](../../evidence/architecture/nested.png) |
| Layer stack | `layers` | ![layer stack](../../evidence/architecture/layers.png) |
| Architecture delta | `delta` | ![architecture delta](../../evidence/architecture/delta.png) |
| Medallion | `medallion` | ![medallion](../../evidence/architecture/medallion.png) |

## Models and dependencies (#97–#104)

| Notation | Key | Screenshot |
|---|---|---|
| Data platform integration | `integration` | ![data platform integration](../../evidence/architecture/integration.png) |
| SBGN process description | `sbgn` | ![SBGN process description](../../evidence/architecture/sbgn.png) |
| Stock and flow | `stock-flow` | ![stock and flow](../../evidence/architecture/stock-flow.png) |
| Database schema | `schema` | ![database schema](../../evidence/architecture/schema.png) |
| Dependency graph | `dependency` | ![dependency graph](../../evidence/architecture/dependency.png) |
| Requirement traceability | `trace` | ![requirement traceability](../../evidence/architecture/trace.png) |
| Security matrix | `matrix` | ![security matrix](../../evidence/architecture/matrix.png) |

## Flow and process (#89–#96)

| Notation | Key | Screenshot |
|---|---|---|
| Flowchart | `flowchart` | ![flowchart](../../evidence/catalogue/flowchart.png) |
| Swimlane | `swimlane` | ![swimlane](../../evidence/catalogue/swimlane.png) |
| Process | `process` | ![process](../../evidence/catalogue/process.png) |
| Data flow | `data-flow` | ![data flow](../../evidence/catalogue/data-flow.png) |
| Sequence | `sequence` | ![sequence](../../evidence/catalogue/sequence.png) |
| State machine | `state-machine` | ![state machine](../../evidence/catalogue/state-machine.png) |
| Service blueprint | `service-blueprint` | ![service blueprint](../../evidence/catalogue/service-blueprint.png) |
| Event model | `event-model` | ![event model](../../evidence/catalogue/event-model.png) |

## Hierarchy and sets (#105–#111)

| Notation | Key | Screenshot |
|---|---|---|
| Tree | `tree` | ![tree](../../evidence/catalogue/tree.png) |
| Org chart | `org-chart` | ![org chart](../../evidence/catalogue/org-chart.png) |
| Pyramid or funnel | `pyramid` | ![pyramid or funnel](../../evidence/catalogue/pyramid.png) |
| Venn | `venn` | ![Venn](../../evidence/catalogue/venn.png) |
| Treemap | `treemap` | ![treemap](../../evidence/catalogue/treemap.png) |
| Fishbone | `fishbone` | ![fishbone](../../evidence/catalogue/fishbone.png) |
| Loop | `loop` | ![loop](../../evidence/catalogue/loop.png) |

## Planning and time (#112–#119)

| Notation | Key | Screenshot |
|---|---|---|
| Timeline | `timeline` | ![timeline](../../evidence/catalogue/timeline.png) |
| Gantt | `gantt` | ![Gantt](../../evidence/catalogue/gantt.png) |
| Schedule network | `schedule-network` | ![schedule network](../../evidence/catalogue/schedule-network.png) |
| Kanban | `kanban` | ![kanban](../../evidence/catalogue/kanban.png) |
| Story map | `story-map` | ![story map](../../evidence/catalogue/story-map.png) |
| Steps | `steps` | ![steps](../../evidence/catalogue/steps.png) |
| Git graph | `git-graph` | ![git graph](../../evidence/catalogue/git-graph.png) |
| User journey | `user-journey` | ![user journey](../../evidence/catalogue/user-journey.png) |

## Data charts (#120–#128)

| Notation | Key | Screenshot |
|---|---|---|
| Bar chart | `bar` | ![bar chart](../../evidence/catalogue/bar.png) |
| Line chart | `line` | ![line chart](../../evidence/catalogue/line.png) |
| Scatter plot | `scatter` | ![scatter plot](../../evidence/catalogue/scatter.png) |
| Radar chart | `radar` | ![radar chart](../../evidence/catalogue/radar.png) |
| Polar chart | `polar` | ![polar chart](../../evidence/catalogue/polar.png) |
| Waterfall | `waterfall` | ![waterfall](../../evidence/catalogue/waterfall.png) |
| Heatmap | `heatmap` | ![heatmap](../../evidence/catalogue/heatmap.png) |
| Sankey | `sankey` | ![Sankey](../../evidence/catalogue/sankey.png) |
| Unit grid | `unit-grid` | ![unit grid](../../evidence/catalogue/unit-grid.png) |

## Strategy and spatial (#129–#132)

| Notation | Key | Screenshot |
|---|---|---|
| Quadrant | `quadrant` | ![quadrant](../../evidence/catalogue/quadrant.png) |
| Wardley map | `wardley` | ![Wardley map](../../evidence/catalogue/wardley.png) |
| Exploded axonometric | `exploded` | ![exploded axonometric](../../evidence/catalogue/exploded.png) |
| Axonometric plan | `plan` | ![axonometric plan](../../evidence/catalogue/plan.png) |

## Interactive views

These are widgets of their own rather than catalogue notations.

| View | Screenshot |
|---|---|
| GalaxyView, a whole graph as clusters (`galaxy`, #61) | ![GalaxyView](../../evidence/galaxy/galaxy-small.png) |
| ImpactView, dependency traversal (`impact`, #62) | ![ImpactView](../../evidence/impact-gallery/api-both.png) |
| SemanticCompass, one focus and its neighbours by direction (`compass`, #60) | ![SemanticCompass](../../evidence/compass-gallery/relationship.png) |
| MatrixView (`matrix`, #78) | ![MatrixView](../../evidence/matrix/security.png) |
| Crate map (`crate_map`, #177) | ![Crate map](../../evidence/crate-map/crate.png) |
| StudyView, scenarios over time and the model behind them (`study`, #237) | ![StudyView](../../evidence/visual/study-light.png) |
| ArchitectureCanvas creation from a toolbox (`canvas`, #63) | ![ArchitectureCanvas creation](../../evidence/architecture/create.png) |

### The 16 concepts of a system dynamics study (#237)

All are cards drawn from the same components on synthetic licensing data, in the form of the drawings of #237. A card's second line says whether it shows the model, an experiment or a hypothesis.

| Concept | Screenshot |
|---|---|
| 01 Feedback | ![Feedback](../../evidence/visual/study-feedback-light.png) |
| 02 Emergence | ![Emergence](../../evidence/visual/study-emergence-light.png) |
| 03 Self-organisation | ![Self-organisation](../../evidence/visual/study-self-organisation-light.png) |
| 04 Levers and hubs | ![Levers and hubs](../../evidence/visual/study-levers-light.png) |
| 05 Non-linearity | ![Non-linearity](../../evidence/visual/study-non-linearity-light.png) |
| 06 Domains of stability | ![Domains of stability](../../evidence/visual/study-stability-light.png) |
| 07 Adaptation | ![Adaptation](../../evidence/visual/study-adaptation-light.png) |
| 08 Path dependency | ![Path dependency](../../evidence/visual/study-path-light.png) |
| 09 Tipping points | ![Tipping points](../../evidence/visual/study-tipping-light.png) |
| 10 Change over time | ![Change over time](../../evidence/visual/study-change-light.png) |
| 11 Open system | ![Open system](../../evidence/visual/study-open-system-light.png) |
| 12 Unpredictability | ![Unpredictability](../../evidence/visual/study-spread-light.png) |
| 13 Unknowns | ![Unknowns](../../evidence/visual/study-unknowns-light.png) |
| 14 Distributed control | ![Distributed control](../../evidence/visual/study-control-light.png) |
| 15 Nested systems | ![Nested systems](../../evidence/visual/study-nested-light.png) |
| 16 Multiple scales and levels | ![Multiple scales and levels](../../evidence/visual/study-scales-light.png) |
| Sheet: System structure (01, 04, 11, 15) | ![System structure](../../evidence/visual/study-structure-sheet-light.png) |
| Sheet: Dynamic behaviour (05, 06, 08, 09) | ![Dynamic behaviour](../../evidence/visual/study-dynamics-sheet-light.png) |
| Sheet: Collective behaviour and decisions (02, 03, 07, 14) | ![Collective behaviour and decisions](../../evidence/visual/study-decisions-sheet-light.png) |
| Sheet: Time, uncertainty and evidence (10, 12, 13, 16) | ![Time, uncertainty and evidence](../../evidence/visual/study-evidence-sheet-light.png) |
| Another domain: a reservoir | ![Reservoir](../../evidence/visual/study-reservoir-light.png) |
