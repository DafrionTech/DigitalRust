# Editing support by diagram type

What you can do with each diagram type in `dionysus-visualization`: navigate, change the layout, change the model, save and undo. There are 53 types: the two class diagram styles and the 51 catalogue notations of `Notation::ALL`. Stock and flow is new in 0.2.0. The [gallery](https://github.com/DafrionTech/DigitalRust/blob/main/clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md) shows what they look like.

A test in `src/editing.rs` opens an editor for every notation and fails when a row here is missing or its derived cells no longer match the code.

## Snapshot or linked

The matrix describes diagrams **linked to model elements**. A figure built from a plain snapshot (`models::example`, `flow::flow`, `charts::bar` and the other builders) is read-only for every type: you can navigate it and export it as SVG, nothing more. To edit, use one of these:

| Editor | Types | What it holds |
|---|---|---|
| `class::ClassModel` with `ClassEdit` and `History` | UML class, entity–relationship | A class model |
| `flow_edit::FlowEditor` | Flowchart, swimlane, process, data flow, state machine | A saved diagram's elements and relationships |
| `editing::LinkedEditor` | Every other notation except the architecture delta | A saved diagram's elements and relationships |
| `canvas` (ArchitectureCanvas) | The 10 notations drawn from one `Landscape` | A `Landscape` and the host's `Metamodel`; separate from `LinkedEditor` |

No editor changes the model itself. A semantic edit is a proposal that your host accepts, refuses or, when it was made against an old revision, reports as stale.

## What the values mean

| Column | yes | partial | no |
|---|---|---|---|
| Navigation (crate / client) | Zoom, pan, hit-testing, selection and keyboard order | Zoom and pan (`Viewport`) and every mark's rectangle, name and source; hit-testing, selection and keyboard are the renderer's | None |
| Layout | Marks can be moved, removed from the diagram and shown again, without changing the model | Only some of that | None |
| Semantic | Add, rename and delete elements, add and delete relationships, and change the values the type shows, each drawn as soon as the host accepts | The same proposals exist, but some leave a gap that the notes explain | None |
| Persistence | The editor reads and writes its layout edits as a `DiagramViewState` | Only some of the layout edits | Nothing to save |
| Undo | Every accepted semantic edit has an inverse proposal | Only in one of the type's editors | None |

*Values* lists the property roles the type reads from its elements. An element's value can be changed when the saved diagram binds that role. *(drag)* means dragging the mark also proposes the new value. *Notes* gives the reason for every partial except the navigation one, which is the same for all 51 notations and is stated above.

| Capability | yes | partial | no |
|---|---|---|---|
| Navigation, this crate | 2 | 51 | 0 |
| Navigation, Rune client | 53 | 0 | 0 |
| Layout edits | 6 | 46 | 1 |
| Semantic edits | 11 | 41 | 1 |
| Persistence | 50 | 2 | 1 |
| Undo | 2 | 10 | 41 |

## Class diagrams

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| UML class | `uml` | yes / yes | yes | yes | partial | yes | members, relation ends, names and constraints | 1 |
| Entity–relationship | `er` | yes / yes | yes | yes | partial | yes | members, relation ends, names and constraints | 1 |

## Structure and architecture

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Architecture | `architecture` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 6 |
| IT current state | `current-state` | partial / yes | partial | yes | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3 |
| High level | `high-level` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 6 |
| Deployment | `deployment` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 6, 7 |
| Nested | `nested` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 6 |
| Layer stack | `layers` | partial / yes | partial | yes | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3 |
| Architecture delta | `delta` | partial / yes | no | no | no | no | none | 8 |
| Medallion | `medallion` | partial / yes | partial | yes | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3 |

## Models and dependencies

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Data platform integration | `integration` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 5, 6 |
| SBGN process description | `sbgn` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 6 |
| Stock and flow | `stock-flow` | partial / yes | partial | partial | yes | partial | `kind`, `tag`, `note`, `group`, `fact` | 2, 3, 4, 6 |
| Database schema | `schema` | partial / yes | partial | partial | yes | no | none | 2, 9 |
| Dependency graph | `dependency` | partial / yes | partial | yes | yes | no | none | 2 |
| Requirement traceability | `trace` | partial / yes | partial | partial | yes | no | `statement`, `text` | 2, 6, 7 |
| Security matrix | `matrix` | partial / yes | partial | partial | yes | no | none | 2, 6 |

## Flow and process

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Flowchart | `flowchart` | partial / yes | yes | partial | yes | no | none | 10 |
| Swimlane | `swimlane` | partial / yes | partial | partial | yes | no | none | 10, 11 |
| Process | `process` | partial / yes | yes | partial | yes | no | none | 10 |
| Data flow | `data-flow` | partial / yes | yes | partial | yes | no | none | 10 |
| Sequence | `sequence` | partial / yes | partial | partial | yes | no | none | 2, 12 |
| State machine | `state-machine` | partial / yes | yes | partial | yes | no | none | 10 |
| Service blueprint | `service-blueprint` | partial / yes | partial | partial | yes | no | `column`, `row` (drag) | 2, 6 |
| Event model | `event-model` | partial / yes | partial | partial | yes | no | `column`, `row` (drag) | 2, 6 |

## Hierarchy and sets

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Tree | `tree` | partial / yes | partial | yes | yes | no | `note` | 2 |
| Org chart | `org-chart` | partial / yes | partial | yes | yes | no | `note` | 2 |
| Pyramid or funnel | `pyramid` | partial / yes | partial | partial | yes | no | `rank` or `value` | 2, 4 |
| Venn | `venn` | partial / yes | partial | partial | yes | no | none | 2, 4, 6, 13 |
| Treemap | `treemap` | partial / yes | partial | partial | yes | no | `value`, `group` | 2, 4 |
| Fishbone | `fishbone` | partial / yes | partial | partial | yes | no | none | 2, 5, 6 |
| Loop | `loop` | partial / yes | partial | partial | yes | no | none | 2, 4, 6, 13 |

## Planning and time

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Timeline | `timeline` | partial / yes | partial | partial | yes | no | `date` | 2, 4 |
| Gantt | `gantt` | partial / yes | partial | partial | yes | no | `start`, `end`, `phase` | 2, 4, 6 |
| Schedule network | `schedule-network` | partial / yes | partial | partial | yes | no | `duration` | 2, 4, 6 |
| Kanban | `kanban` | partial / yes | partial | yes | yes | no | `column`, `row` (drag) | 2 |
| Story map | `story-map` | partial / yes | partial | yes | yes | no | `column`, `row` (drag) | 2 |
| Steps | `steps` | partial / yes | partial | yes | yes | no | `order`, `state` | 2 |
| Git graph | `git-graph` | partial / yes | partial | partial | yes | no | `branch`, `order`, `tag` | 2, 6 |
| User journey | `user-journey` | partial / yes | partial | partial | yes | no | `stage`, `feeling`, `note`, `order` | 2, 4 |

## Data charts

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Bar chart | `bar` | partial / yes | partial | partial | yes | no | `value` (drag), `order` | 2, 4 |
| Line chart | `line` | partial / yes | partial | partial | yes | no | `value` (drag), `order` | 2, 4 |
| Scatter plot | `scatter` | partial / yes | partial | partial | yes | no | `x`, `y` (drag), `group` | 2, 4 |
| Radar chart | `radar` | partial / yes | partial | partial | yes | no | `value` (drag), `order` | 2, 4, 13 |
| Polar chart | `polar` | partial / yes | partial | partial | yes | no | `value` (drag), `order` | 2, 4 |
| Waterfall | `waterfall` | partial / yes | partial | partial | yes | no | `value` (drag), `order` | 2, 4 |
| Heatmap | `heatmap` | partial / yes | partial | partial | yes | no | `value` | 2, 4 |
| Sankey | `sankey` | partial / yes | partial | partial | yes | no | none | 2, 5, 6, 14 |
| Unit grid | `unit-grid` | partial / yes | partial | partial | yes | no | `count` | 2, 4 |

## Strategy and spatial

| Type | Key | Navigation (crate / client) | Layout | Semantic | Persistence | Undo | Values | Notes |
|---|---|---|---|---|---|---|---|---|
| Quadrant | `quadrant` | partial / yes | partial | partial | yes | no | `x`, `y` (drag) | 2, 4 |
| Wardley map | `wardley` | partial / yes | partial | partial | yes | no | `visibility`, `evolution`, `moving_to` | 2, 4 |
| Exploded axonometric | `exploded` | partial / yes | partial | partial | yes | no | `order`, `width`, `depth`, `height` | 2, 4 |
| Axonometric plan | `plan` | partial / yes | partial | partial | yes | no | `x`, `y`, `width`, `depth` | 2, 4 |

## Notes

1. The crate has a text form of the class model (`ClassModel::to_text`, `from_text`) and saves pinned positions (`edit::Moves::pins`, `load_pins`). The Rune client adds collapsed and removed classes to the saved view state. Box sizes are not in that state.
2. The layout is automatic. An element can be removed from the diagram and shown again, but not moved. A drag on a board or chart changes a value in the model, not the layout.
3. Undo exists only in ArchitectureCanvas, which also moves an element into another scope and edits its tag and note and a link's label. It works for all ten notations; the client's own examples and tests use it only with `architecture`. What ArchitectureCanvas removes from the diagram is not saved. `LinkedEditor` saves but has no undo.
4. A new element is proposed with only a type and a name. Until it also has the value or link this type needs, it is a dashed box under the figure, and a "Not placed yet" note says what it lacks. The box can be selected like any mark, to set the value or draw the link. For stock and flow the value is `kind`, needed only when the element type is not itself named stock, flow, cloud or auxiliary. A Venn draws three sets, so a fourth waits too. A value that is there but out of range, such as a negative bar, still leaves the whole figure not drawn.
5. A new element has no mark until it is linked (a fishbone cause, a Sankey node), or has none at all (the source and consumer columns of a data platform integration).
6. Some relationships are drawn as nesting, cells, rows or connectors that do not say which relationship they show. A host can delete one by its id from `DiagramEditor::links`. The Rune client cannot select it.
7. Only the main element types are offered as new elements. Deployment artifacts and the sources, designs and tests a requirement cites must already be in the model.
8. An architecture delta compares two revisions of a model. No editor opens it.
9. A linked schema draws each table's name and its links. It does not read columns from the model, so they are neither shown nor edited.
10. A new step or arrow is offered in one type each, the ones the saved diagram names. A step's kind comes from its element type and cannot be changed. A flow shows no other values.
11. A step moves along its lane. The lane says who performs the step, which is a model fact, and moving it to another lane is not offered.
12. Messages are drawn in the order the host returns the relationships. The order cannot be changed.
13. Removing or deleting can also leave the figure not drawn: a Venn needs at least two sets, a radar three axes, and a loop a closed cycle of three stages. An open loop still shows its stages as dashed boxes (note 4).
14. A flow's amount is a property of the relationship, and no proposal sets one. A flow added through the editor has no amount, so the figure is not drawn until the host supplies it.

## Limits that apply to every type

- No single edit moves a relationship to other ends. Delete it and add a new one. `LinkedEditor` and `FlowEditor` also cannot change an existing relationship's label.
- Layout edits have no undo. Removed elements come back all at once (`show_hidden` in the linked editors).

## Saving

The crate writes no files. `FlowEditor` and `LinkedEditor` turn their layout edits into a `DiagramViewState` and back (`view_state`, `load_view_state`). The diagram's type, members and role bindings are a `DiagramDefinition`. Both serialize as JSON, and the published `digitalrust-view` crate has stores for them in memory (`MemoryDiagramStore`) and in files (`FileDiagramStore`). The model is saved by the host.

## This crate and the Rune client

This crate offers the editors, the proposals, the layout and the view state. The [Rune client](https://github.com/DafrionTech/DigitalRust/tree/main/clients/dionysus-ui-rune) is not published. It adds the parts a person touches:

- For every type: selection by pointer and keyboard, zoom and pan controls, and a list view of the figure.
- For linked catalogue diagrams: the toolbar and value fields, dragging, Save and Reopen against a server, and adding elements the model already has. The `catalogue_editor` example opens all 50 editable notations.
- For class diagrams: editing in place, resizing boxes, laying out again and unpinning.
- For ArchitectureCanvas: the toolbox, quicklinks, dragging between scopes and Ctrl+Z.
