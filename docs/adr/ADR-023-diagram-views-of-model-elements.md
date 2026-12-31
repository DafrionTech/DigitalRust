# ADR-023: Diagrams are views of model elements

- **Date:** 2026-12-02
- **Last reviewed revision:** DigitalRust 51c4bee; Dafrion 1441add
- **Owner/approver:** maintainer. Owner decisions on 2026-12-02: DigitalRust is the home of the shared view types; `oxiri` approved; release order agreed; deleting a model element removes its occurrences from every diagram; layout merge approved. On 2026-12-02 the owner also approved the `urn:digitalrust` reference scheme with occurrence ids, and keeping `external` and `dashed` in the snapshot as model facts. The operations await review
- **Decision status:** Proposed
- **Implementation status:** Partial: `digitalrust-view` exists (step 2) and holds the one shared layout, which Dionysus uses (layout merge); Dafrion uses it and `dafrion-view` is removed (step 3); Dionysus drawn items carry source references, emphasis and pins are the view's (step 4); "Remove from diagram" and "Delete from model" are separate in the class editor and architecture view (step 5, started); view-state store, operations, HTTP and client calls exist (step 6, started)
- **Related:** ADR-001, ADR-011, ADR-014, ADR-019

## Problem and constraints

Every diagram element must refer to a model element, and the drawing must be kept apart from the information it shows. Dafrion already works this way. DigitalRust diagrams should work the same way, in any generated or hand-written application, and Dafrion and Dionysus must be able to read each other's saved diagrams.

Dafrion (`crates/dafrion-view`, contract 4.22.0):

- A diagram is a `View` with an IRI id. A `ViewNode` is one occurrence of an element. It holds its own id, an `element_id`, bounds, a z-index and presentation flags, and deliberately carries no name, notes or tags.
- A `ViewConnector` refers to a `relationship_id`. Its ends must match the relationship's ends.
- A native diagram persists only its `DiagramDefinition` (membership selectors, type, layout options) and its `DiagramViewState` (pins by occurrence id, hidden, collapsed). Both are versioned by the SHA-256 of the stored file, compared and swapped on every save. Every open re-renders the diagram from the current model.
- Deleting a model element never edits a view. The member is reported as unresolved instead, and imported views draw it as an "unknown element". The owner rejected this behaviour (see Decision); [Dafrion #328](https://github.com/FreeTAKTeam/Dafrion/issues/328) changes it.
- A rendered drawn item ("hit") names its source: a resource, a relationship, a property, an assertion, a derived value, or a view-only mark (axis, legend, label, annotation, grid, group).
- The desktop keeps no diagram model. It sends only view-state edits (`updateDiagramState`, `addDiagramMembers`). Removing an element from a diagram and deleting it from the model are separate commands.

DigitalRust today (`dionysus-visualization`):

- `Landscape` and `ClassModel` mix model facts (name, kind, note, artifacts) with presentation (`focal`, `external`, `dashed`, `ClassBox::collapsed`).
- A `Block`, `Wire` or `Node` id is the model element's id, so an element cannot appear twice. The before/after delta already produces duplicate UI keys.
- Positions (`Moves`) are keyed by element id and kept only in the client.
- `CanvasEdit::Delete` removes the element from the model. There is no "remove from diagram".
- No diagram is persisted, so there is no view id, no membership and no version.

## Options considered

1. **Keep the current approach.** Rejected: it does not meet the requirement and cannot exchange diagrams with Dafrion.
2. **Copy Dafrion's schema into DigitalRust and keep the two in step with conformance fixtures.** Rejected: it would duplicate logic that the register forbids duplicating, and the copies would drift.
3. **DigitalRust depends on `dafrion-view`.** Rejected: DigitalRust is the generic framework, and Dafrion is one of its consumers (ADR-001).
4. **Move the view model into DigitalRust as one portable crate, and have Dafrion depend on it.** Chosen by the owner for where the types live. The long-term direction is to move Dafrion onto DigitalRust, so either an existing Dafrion crate moves to DigitalRust or Dafrion uses the DigitalRust one; this ADR applies that to the view model.

## Decision (proposed)

- **One crate.** Move `dafrion-view`'s model into DigitalRust as `digitalrust-view`: ids, geometry, `View`, `ViewNode`, `ViewConnector`, presentation, `DiagramDefinition`, `DiagramViewState`, source references and semantic-reference validation. It must keep the existing serde shape byte-compatible with saved `*.view.json` files, and it does not depend on a renderer. Dafrion replaces `dafrion-view` with it. Dafrion-specific content stays in Dafrion: the 44-type catalogue, DAF presets, server-side SVG strategies and AI type selection.
- **References.** Every occurrence refers to a model element, and every connector to a relationship, by IRI. A DigitalRust application without its own IRIs uses `urn:digitalrust:<component>:<type>:<id>`, built from `digitalrust-core` ids.
- **Occurrences.** Each drawn element has its own occurrence id, separate from the element id. Native graph diagrams derive occurrence ids as Dafrion does (`{view}:node:{sha256(element)[..24]}`), so both systems produce the same ids for the same diagram.
- **Dionysus.** `dionysus-visualization` takes the view as input:
  - Model facts stay in the host snapshot.
  - Presentation (focus, collapsed) and pins move to the view. `external` and `dashed` say who owns an element and how a link behaves, so they stay in the snapshot as model facts (owner, 2026-12-02).
  - Every `Block` and `Wire` carries its source reference.
  - Legend, axis and labels are view-only marks.
  - Rendering stays native in Rune. Dafrion's SVG is not adopted.
- **Edits.** View edits (pin, hide, collapse, add member) change only the view. Model edits stay as host-answered proposals (`CanvasEdit`, `ClassEdit`). The client offers "Remove from diagram" and "Delete from model" as separate commands.
- **Operations and storage.** The client and HTTP operations mirror Dafrion's names and shapes: `diagramScene`, `updateDiagramState`, `addDiagramMembers`, each with `expected_version`. Storage sits behind a consumer-owned interface (ADR-003, ADR-011). The version is the SHA-256 from `digitalrust-codecs`.
- **Deleting a model element removes its occurrences from every diagram**, in the same governed change: its nodes and attached connectors, its membership entries and its pins, hidden and collapsed state. The plan lists the affected views before approval, and undo restores them. Deleting a relationship removes only its connectors. This deliberately departs from Dafrion's current behaviour; [Dafrion #328](https://github.com/FreeTAKTeam/Dafrion/issues/328) aligns Dafrion. A reference that is dangling for any other reason (such as an import inconsistency) is reported as unresolved, not removed silently.
- **Layout (approved by the owner, 2026-12-02).** Keep one layered layout in `digitalrust-view`, starting from Dafrion's `layout_graph`. It keys by occurrence id, does not depend on input order, condenses cycles properly (strongly connected components), validates its limits and fails instead of dropping members, and supports two directions and row wrapping. Add Dionysus's strengths to it: barycentre ordering within ranks (Dafrion orders a rank by id, so it does nothing to reduce crossings) and gaps wide enough for edge labels. Which edges rank stays the caller's choice (Dionysus ranks inheritance and composition but not associations). Edge routing stays per notation. Then retire `dionysus_visualization::layout` and the separate rank function in `architecture.rs`. Acceptance for the merge: crossing counts on shared fixtures no worse than either current layout.
- **Box layout (requested by the owner, 2026-12-31).** Elements that nothing links, such as a catalog, are placed by `layout_box`: one box of aligned rows and columns in the caller's order, with the column count that comes closest to a landscape page. The layered layout would leave them in ragged rows. It shares the layered layout's options, limits and errors.

## Consequences and risks

- **New dependency:** `oxiri`, which `dafrion-view` uses to validate IRIs. Approved by the owner on 2026-12-02.
- **One layout:** the merge is done (see Planned work). Dafrion's diagrams get the new ordering when it re-pins, so their placement changes: sources move down next to their successors, and ranks are reordered to cross less.
- **Dafrion gains a dependency on DigitalRust** for its runtime crates, which today use DigitalRust only in fixtures and experiments. Release order agreed by the owner: DigitalRust releases `digitalrust-view` first, then Dafrion switches to it.
- **Wire contract:** DigitalRust adds new operations. Dafrion's contract is unchanged apart from where the types come from, and must stay byte-identical.
- **Untested cases:** Dafrion's native graph diagrams place each element once, so repeated occurrences of one element are not yet exercised on either side. There is no delete-diagram operation on either side.

## Acceptance

- Saved Dafrion `*.view.json` files, `DiagramDefinition`/`DiagramViewState` and preview hits round-trip unchanged through `digitalrust-view`, checked as conformance fixtures.
- Dafrion's existing view tests pass on `digitalrust-view`.
- A Dionysus diagram drawing an element twice produces distinct keys.
- "Remove from diagram" leaves the model unchanged. "Delete from model" removes the element's occurrences from every view in the same change, and undo restores them.
- A view saved by Dafrion opens in Dionysus, and a view saved by Dionysus opens in Dafrion.

These criteria demonstrate compatibility, not certification.

## Planned work

1. Owner review of the remaining parts of this ADR. In parallel, [Dafrion #328](https://github.com/FreeTAKTeam/Dafrion/issues/328) changes Dafrion's delete behaviour.
2. Add `digitalrust-view`, moved from `dafrion-view` with its tests, plus the conformance fixtures. **Done:** `crates/digitalrust-view` is Dafrion's `dafrion-view` at 1441add, with its public API and serialized shape unchanged, only renamed and reformatted. Dafrion's 36 tests pass, and two views saved by Dafrion (an imported view, and a native diagram with its definition and view state) load and save back byte for byte (`tests/dafrion_compat.rs`). The crate builds with Rust 1.85, which CI now checks.
3. Switch Dafrion to `digitalrust-view` and remove `dafrion-view`. **Done:** [Dafrion #329](https://github.com/FreeTAKTeam/Dafrion/pull/329) (merged 2026-12-03) deletes `dafrion-view` and pins this crate to DigitalRust `main` at 7e08a0c, whose crate source is identical to the reviewed commit. Dafrion's 1405 tests passed locally and core contract 4.22.0 is unchanged; #329 merged before its last CI run finished, so Dafrion `main` CI is the remaining check.
   **Layout merge done (ahead of step 4):** `layout_graph_with` in `digitalrust-view` takes edges that rank or do not, each with a label width. On top of Dafrion's layout it adds barycentre sweeps (four, down then up), label gaps between rank neighbours, and Dionysus's tightening (a source sits just above its highest successor; a node joined only by non-ranking edges, just above its highest neighbour). `layout_graph` keeps its signature. `graph_ranks` exposes the cycle-condensed ranks. `dionysus_visualization::layout` now calls `layout_graph_with` and only centres each layer, and `architecture.rs` ranks with `graph_ranks`. Crossings of straight edges (test `shared_layout_crosses_no_more_than_the_layouts_it_replaced`), measured once with each layout:

   | Fixture | Shared layout | Dionysus before | Dafrion before |
   |---|---|---|---|
   | Filmology | 1 | 1 | 4 |
   | `small` | 1 | 1 | 1 |
   | `stress(100, 7)` | 740 | 740 | 1075 |
   | `clustered(300, 6, 7)` | 5630 | 6276 | 8275 |

   "Dafrion before" is Dafrion's ordering inside the Dionysus wiring (same ranking edges and centring), not a Dafrion screen. Dionysus's tests and its 21 reference screenshots (`tests/visual.rs`) pass unchanged. The class and architecture gallery images from `evidence.sh` are not regenerated, so they may show the old placement.
4. Add occurrences, source references and view state to `dionysus-visualization`, and take presentation out of `Landscape` and `ClassModel`.

   **Started:**
   - Every `Block` and `Wire` carries a `Source`: a model element, a relationship, or a view-only mark (frames, bands, ledger lines, the axis). Its `id` is the occurrence key, unique in its figure. The delta draws a retained component under `before/…` and `after/…` with one source (test `the_delta_names_every_change_and_keeps_the_mental_map`). The architecture view drags and drops by source, so every occurrence of an element moves with it.
   - Test `every_drawn_item_refers_to_a_model_element_or_is_view_only` checks every architecture-family figure: each source names something in the host's snapshot. The models-and-dependencies figures (`models.rs`) carry sources, but no test checks them yet.
   - Emphasis is the view's. Hosts can no longer set `focal` on `Scope`, `Component` or `Link`; `figure_with(notation, landscape, focal_ids)` applies it. Fixtures inside the crate still set it directly.
   - `ClassModel` already holds no presentation: collapsed classes, pins and sizes are the class editor's state.

   **Not yet done:**
   - `external` (scopes, components) and `dashed` (links) stay in `Landscape` as model facts, approved by the owner.
   - **Ids.** `ElementId::digitalrust` and `RelationshipId::digitalrust` build `urn:digitalrust:<component>:<type>:<id>`, percent-encoding each part. `ViewNodeId::of_element` and `ViewConnectorId::of_relationship` derive occurrence ids as Dafrion does. Test `native_occurrence_ids_are_derived_as_dafrion_derives_them` re-derives every node and connector id of a native diagram saved by Dafrion and gets the same ids. This adds `sha2` to `digitalrust-view`: it is already in the workspace (`digitalrust-codecs`) and follows from the approved derivation.
   - **Class editor view state.** `ClassEditor::view_state` and `load_view_state` write and read pins and collapsed classes as a `DiagramViewState`, keyed by occurrence (`urn:digitalrust:<component>:Class:<id>`). Sizes have no place in Dafrion's view state, so they stay in the editor's own text. Hidden occurrences are read but not drawn yet.
   - **Model diagram view state.** `Moves::pins` and `Moves::load_pins` convert pins to and from a view state's, by occurrence (`edit::occurrence`). The model diagram (`GraphEditor::view_state`, `load_view_state`) and the class editor share them. The caller names what the nodes are (`EntityType` for a model diagram, `Class` for the class editor). The architecture view keeps no pins: dragging there moves an element into another scope, which is a model edit, and the figure is laid out again.
   - **Not yet:** in memory, `Moves` keys pins by element id, which is the occurrence key while each graph draws an element once. They become occurrence ids only in the view state. Nothing stores a view state yet; that comes with step 6.
5. Split view edits from model edits in the Rune client.

   **Started:**
   - **Class editor.** "Remove from diagram" (`ClassEditor::remove_from_diagram`) hides the selected classes, and their relations, in this diagram only. It is offered read-only too. "Show them" brings them back. The removed classes are saved as the view state's `hidden` occurrences and in the editor's text. The model's delete is now labelled "Delete from model" and stays a proposal the host answers.
   - **Architecture view.** "Remove from diagram" in the toolbar (`ArchitectureView::remove_from_diagram`) hides a component and its links. "Show N removed" brings them back. The inspector's button is now "Delete from model".
   - Both survive a new revision from the host. Tests `remove_from_diagram_leaves_the_model_and_delete_proposes` (class editor and architecture view) check that removing changes neither the model nor the proposals sent, and that delete is a proposal.
   - The class editor's reference screenshot (`class-er.png`) was updated for the new button.

   **Not yet:**
   - Relations, links and scopes cannot be removed on their own. A view state's `hidden` holds node occurrences only, so a relation leaves only with one of its ends.
   - The model diagram (`GraphEditor`) has no "Remove from diagram" yet.
   - The Delete key still proposes a model delete.
   - Delete from model does not yet clear the element from other diagrams' saved view states; that needs storage (step 6).
6. Add client and HTTP operations with a consumer-owned store.

   **Started on the owner's go-ahead (2026-12-02); the operation shapes are still Proposed:**
   - **Store.** `digitalrust_view::DiagramStore` is the consumer-owned interface: it reads bytes and swaps them only if they are still what the caller read. `MemoryDiagramStore` is the in-memory version.
   - **Operations.** `read_diagram_state` and `update_diagram_state` validate the whole request before anything is written. A version is the hex SHA-256 of the stored bytes, and `""` means never saved. A concurrent change is a conflict, never a lost update. The version uses the same SHA-256 hex as `digitalrust-codecs::digest`, but is computed in `digitalrust-view` so the portable crate does not depend on codecs.
   - **Wire.** The types use Dafrion's field names and schema version `1.0`: `DiagramStateUpdateRequest`, `DiagramViewStateV1`, `DiagramPinV1`, `DiagramStateUpdateResult`. A request JSON in Dafrion's shape parses as is. `DiagramStateRead` is DigitalRust's own; Dafrion returns the version with its rendered scene instead.
   - **HTTP.** `digitalrust_axum::diagrams(store, access)` serves `GET /diagrams/state?iri=` and `PUT /diagrams/state`: 200, 409 with `current_version`, 400 or 500.
   - **Access.** Each request is made as the caller its credential proves, through the same `Callers` layer as component operations (Aphrodites 3.5); no credential is anonymous. A bare name, another scheme or an unknown token gets 403, and so does a caller the host's `DiagramAccess(caller, view, write)` refuses. Nothing is read or written then. `named_callers()` is a ready-made access rule: named callers may read and change every diagram, anonymous callers nothing. The client reports 403 as `DiagramCallError::NotAllowed`.
   - **Client.** `digitalrust_client_http::Http::read_diagram_state` and `update_diagram_state`. Test `diagram_state_round_trips_over_http_with_compare_and_swap` saves, reads back, and refuses a stale writer over real HTTP. It also checks that a read-only caller cannot write, and that no token or an unknown token gets nothing.
   - **Rune client.** The model diagram (`diagram_saving.rs`) reads its view state once and saves every view edit: pins, collapsed classes and classes removed from the diagram.
     - Each save sends the version it was read at. One job is in flight at a time, and saves are at least 0.3 s apart during a drag. A save held back by that spacing wakes the window when it is due.
     - A conflict reloads the saved state and says so.
     - In HTTP mode the app's own server serves `/diagrams/state` beside its component routes, with `named_callers()`, and the worker thread saves there. In process the app calls the same operations on its own store. Against `--server` it saves to that server's routes, and a server without them says the diagram is not saved.
     - The app's own store is in memory, as its seeded Filmology data is.
     - Saving lives in its own module, so the drawing module still reaches the app only through its controller's gestures (DUK-04).
     - Tests `the_model_diagram_saves_its_view_state_in_process` and `the_model_diagram_saves_over_http` check this.
   - **Dependencies.** `serde_json` becomes a normal dependency of `digitalrust-view`, which now saves JSON. `digitalrust-axum` and `digitalrust-client-http` now depend on `digitalrust-view`.

   **Not yet:**
   - `diagramScene` and `addDiagramMembers`. Dionysus renders natively and has no membership definition yet.
   - The store is called on the request's task.
   - Delete from model does not yet clear the element from saved states.
7. Cross-check saved views in both directions.
8. **Editable flowchart and swimlane, linked to the server's model (proposed; owner choices of 2026-12-03).** The owner asked for every catalogue diagram to become editable, with each drawn element linked to a model element on the server, starting with the flowchart and swimlane and proven on one real Customer Inquiry diagram before the rest of the catalogue.
   - **Model source (owner's choice).** A consumer-owned `ModelSource` interface beside `DiagramStore` in `digitalrust-view`: read elements and relationships by IRI, search them to add existing ones, and answer model proposals. The host implements it over its real model (Dafrion over its twin); DigitalRust ships a Customer Inquiry source with the GenApp elements and relationships of Dafrion's EuroCom model. Alternative not taken: model elements as entities of a DigitalRust application served by `/operations`.
   - **Membership.** `addDiagramMembers` in Dafrion's request shape (`DiagramMembersAddRequest`): every added IRI must resolve in the model source; versioned and compared like the view state, saved as its own document next to it.
   - **Reading a diagram's model.** The members' elements and the relationships among them, from the model source, so every drawn step and arrow carries its element or relationship IRI. Dafrion's `diagramScene` returns a rendered scene; Dionysus renders natively, so this read returns model facts only.
   - **View edits** change only the saved view state and membership: move (pin), hide and show, add existing elements. Save and reopen restore them.
   - **Move snaps to a grid cell (owner's choice).** Flow diagrams are laid out on a grid whose wires run only through empty gaps; dragging moves a step to another cell and is saved as a pin in cell units (x the column, y the row, whole numbers). Free positioning is not offered: it would let wires cross boxes. In a swimlane a step moves along its lane only: its lane is who performs it, a model fact.
   - **Model edits are host-approved proposals (owner's choice for this slice):** create a relationship (draw an arrow between two steps), create an element (a new step), and edit an element's properties (its label). The host answers each; the diagram changes only after it accepts. Delete from model is not in this slice.
   - **HTTP.** `GET /diagrams/members`, `POST /diagrams/members`, `GET /diagrams/model`, `GET /model/search` and `POST /model/proposals`, with the same caller check as `/diagrams/state`; client calls in `digitalrust-client-http`.

   **Done (first slice, flowchart and swimlane):**
   - `digitalrust-view`: `ModelSource`, `MemoryModelSource` with a host rule (`ModelRule`), `ModelProposalV1` (create element, create relationship, set property) answered `Accepted` or `Refused` with a reason, against an expected model revision; `add_diagram_members`, `read_diagram_members` and `read_diagram_model`. Membership is saved in the same `DiagramStore` under `{view}:members`, versioned by SHA-256 and compared like the view state.
   - `digitalrust-axum::diagram_model` and `ModelAccess`; `Http::{read_diagram_members, add_diagram_members, read_diagram_model, search_model, propose_model_change}`. Test `a_diagram_links_to_the_model_and_the_host_answers_changes` runs over real HTTP.
   - `digitalrust_conformance::customer_inquiry_model`: the GenApp elements and relationships of Dafrion's EuroCom twin (Dafrion 584487a) that the Customer Inquiry PSM view draws. A program's rules are linked by `uml:ownedOperation` assertions, given relationship IRIs derived from the statement.
   - `dionysus_visualization::flow_edit`: `FlowBinding` (element types to step kinds; lanes from owner elements and their `owns` link) and `FlowEditor` (linked model, pins in cells, hidden steps, view state by occurrence, proposals). The grid router keeps pinned cells.
   - Rune `flow_editor`: `FlowSession` over `Local` (in process) or `Remote` (HTTP) with Save, Reopen, Remove from diagram, Show removed, Add existing (search), drag to a cell, Connect from/to selected, Propose new step and Propose label; a stale save reopens and says so. `ArchitectureView::movable` and `HasArchitectureView::dropped_at` let a host take drops on a read-only figure.
   - Proof: `examples/customer_inquiry_flow.rs` serves the Customer Inquiry model and two saved diagrams over HTTP, as a flowchart and a swimlane; its five tests cover linking, save and reopen in a fresh client, host-accepted and host-refused proposals, a stale save, lanes, and a drag through Rune.

   - **Saved in files, so diagrams outlive a restart (proposed, 2026-12-03).** Dafrion keeps each native diagram as one `diagram-<sha256(IRI)>.view.json` under the twin's state root: a rendered `View` whose metadata carries the definition (with its membership) and the view state, published create-new (temporary file, fsync, hard link, directory fsync) and replaced by compare-and-swap on the bytes read, then an atomic rename. Assessment: the durability mechanics are reused in full; the document format is not reused yet. That store lives in `dafrion-server`, which DigitalRust must not depend on, and its document needs Dafrion's provenance (twin, request digest, renderer version) and a rendered view, which Dionysus does not produce; writing Dafrion's format is step 7's cross-check. So `digitalrust-view` gains `FileDiagramStore`, Dafrion's mechanics behind the existing byte-level `DiagramStore`: one `diagram-<hash>.state.json` per key (the view state, and the membership under `{view}:members`), a 16 MiB bound, abandoned temporary files never read. The other suffix keeps either inventory from reading the other's files. Dafrion can later delegate its writes to it, as it did with the view types. `FileModelSource` keeps a host's `MemoryModelSource` in a file and answers an accepted change only once it is on disk, so a restarted server serves the model its diagrams were saved against.
   - The proof keeps both under `$XDG_DATA_HOME/digitalrust/customer-inquiry-flow` (`--data DIR`, or `--memory`) and seeds a diagram only if it was never saved. Test `saved_diagrams_and_accepted_changes_outlive_a_restart` stops the server and client and starts new ones on the same folder over HTTP.

   **Not yet:**
   - Writing and reading Dafrion's `*.view.json` document (step 7); Dafrion delegating to `FileDiagramStore`.
   - The other catalogue diagrams; Delete from model; moving a step to another lane (a model change of who performs it).
   - `Remote` blocks the UI thread for each call (a shortcut, bounded by `Http`'s timeout).
   - The diagram's type and binding are the client's, not saved in a `DiagramDefinition`.
   - Membership is only ever added to; removing a member is "Remove from diagram" (hidden).
9. **Every catalogue diagram editable (proposed; owner choices of 2026-12-03).** The owner asked for the rest of the catalogue to become editable, after the flowchart and swimlane of step 8.
   - **Sequencing (owner's choice).** On top of step 8 (PR #162) and the EuroCom diagram validation, which gives every drawn mark the element, relationship or property it shows and binds the catalogue to the EuroCom twin's asserted facts. Phase A, independent of that work: saved definitions, the new proposals, routes and client calls. Phase B, after it lands: each diagram's bindings and gestures.
   - **What a mark is decides how it is edited.** A mark shows a model element, a relationship, a property value, a derived value or nothing in the model (`SourceReference`). Moving or hiding an element's mark is a view edit. Changing what a property mark shows (a card dragged to another column, a Gantt bar moved, a quadrant dot dragged, a bar's value) is a proposal to set that property. Drawing or removing a link proposes a relationship. Derived marks (totals, float, a funnel's share) and view-only marks (axes, legends) are never edited.
   - **Bindings are saved in the diagram (owner's choice).** A diagram's type, members and role bindings are saved as its `DiagramDefinition`, Dafrion's existing structure: roles filled by the element itself, by one of its properties, or by related elements through a relationship type. The membership moves into the definition (step 8 kept it in a document of its own). This replaces step 8's client-side `FlowBinding`.
   - **New proposals (owner's choice):** delete a relationship (re-parent a tree node, rewire a dependency, take a member out of a set), set several properties of one element at once (a task's start and end, a dot's x and y), and delete an element. Deleting an element removes its occurrences from every saved diagram, as this ADR decided: its membership, pins and hidden state. The host's answer lists the diagrams affected.
   - **Proof data (owner's choice):** the EuroCom twin where it asserts what a diagram needs; otherwise a small fixture model through the same model source, labelled as a fixture wherever it is shown.

   **Phase A done (2026-12-03):**
   - A saved diagram's `DiagramDefinition` (explicit type, fixed membership, role bindings, parameters) is stored under `{view}:definition`; `create_diagram`, `read_diagram`, and membership reads and additions now work on the definition (step 8's separate membership document is gone). `DiagramDefinition::with_membership` rebuilds a definition with new members through the same validation. Saved diagrams are listed in an index document (`urn:digitalrust:diagrams:index`).
   - `ModelProposalV1::{SetProperties, DeleteRelationship, DeleteElement}`. `propose_model_change` now takes the store: an accepted deletion of an element removes it from every indexed diagram (membership, pin, hidden and collapsed state) and the answer's `removed_from` lists them. It is not one transaction: each document is compare-and-swapped in turn after the model change, best effort (2026-12-07, proposed): a diagram that cannot be cleaned is skipped, and a diagram whose only member it was keeps its definition and reports that member as unresolved.
   - HTTP `GET /diagrams/definition` and `POST /diagrams`; `Http::{read_diagram, create_diagram}`.
   - The flowchart and swimlane read their binding from the saved definition (`FlowBinding::{saved, from_definition}`): one role per step kind, `lane` and `in_lane` for a swimlane, numbered lane roles (`lane_1`…) for named lanes, the new link's and step's types as parameters. The Rune session offers Delete from model for a step or an arrow.

   **Phase B done (2026-12-03), on top of phase A and the EuroCom validation (#164):**
   - `dionysus_visualization::linked::build` reads a saved definition's roles (`Roles`) into each notation's snapshot and tags every mark with the element or relationship it shows; a mark the diagram made up (a group from a value, an axis, a total) is view-only. The roles of each notation are tabled in the module. Relationships may carry properties (`ModelRelationshipV1::properties`, a Sankey flow's value). Saved bindings name properties by IRI, as Dafrion requires.
   - `dionysus_visualization::editing::DiagramEditor`: one editing interface, implemented by `FlowEditor` (the five flows, which keep moving to a cell) and `LinkedEditor` (the other 44 notations, laid out automatically). The Rune session is generic (`Session<E>`, `FlowSession`, `LinkedSession`): select a mark, Edit values (the selected element's bound properties) and Propose values (`SetProperties`, all or none); Connect from/to with a chosen relationship role; a new element of a chosen kind; relabel; delete an element or a relationship; hide, show, add existing; save and reopen.
   - `linked_fixtures`: a labelled fixture model and bindings per notation. Tests build all 44 from their fixtures (clean geometry, every role-filling element named on a mark) and open each from a saved definition, hide and restore it, and redraw it after a host-accepted value change. Found and fixed on the way: a value formatter overflow on an empty heatmap range; a high level without phases now refuses to draw instead of drawing bare labels.
   - Proof: `examples/catalogue_editor.rs` serves 49 saved diagrams over HTTP (all but the delta) from one model: the EuroCom twin as captured (18 diagrams: architecture, IT current state, deployment, nested, schema, dependency, flowchart, process, tree, org chart, pyramid, Venn, treemap, timeline, Gantt, kanban, bar, scatter, heatmap, quadrant), Customer Inquiry (swimlane, data flow) and labelled fixtures (the rest, each with the reason EuroCom cannot back it, from #164's report). Tests: every type opens and draws over HTTP; a kanban card changes column with its status; a Gantt bar moves with its dates; a bar grows with its value; a tree loses a parent link; a hidden mark is saved and reopened.

   - **Value dragging on boards and charts (2026-12-03).** Dropping a board card (kanban, story map, service blueprint, event model) proposes the column and row values under it; dragging a chart mark proposes the value its end was dragged to: a bar's, a line point's or a waterfall step's height, a scatter or quadrant dot's two values, a radar point's or a polar wedge's radius (`linked::{drag, anchor}`, `Dropped`). The end moves by as much as the pointer did, whatever part of the mark was pressed; values keep the data's precision (whole numbers stay whole, so a dot snaps to the values the data can hold); a derived mark (a waterfall's end total) changes nothing. A drop is one `SetProperties` proposal the host answers. The canvas reports the dragged mark, its element and the press point (`HasArchitectureView::dropped_at`). Tests: each board and chart mark lands where it was dropped once the values are applied; through Rune, a EuroCom bar dragged up grows and a card dragged to the next column moves there.

   **Not yet:** dragging other values (a Gantt bar's dates, a timeline event, a treemap or funnel value, a Wardley position) — they are edited in the inspector; the class diagrams (UML, ER) on the model source, which have their own editor; the architecture delta, which compares two revisions and is not edited; EuroCom here is a captured model, not a live twin.

## Change history

- 2026-12-02: Proposed after comparing Dafrion core, Dafrion desktop and Dionysus diagrams. The owner chose DigitalRust as the home of the shared view types.
- 2026-12-02: Owner approved `oxiri` and the release order, and decided that deleting a model element removes its occurrences from every diagram ([Dafrion #328](https://github.com/FreeTAKTeam/Dafrion/issues/328)). Layout merge recommended.
- 2026-12-02: Owner approved the layout merge: Dafrion's `layout_graph` as the base, plus Dionysus's barycentre ordering and label gaps; `dionysus_visualization::layout` and `architecture.rs`'s ranking to be retired.
- 2026-12-02: Step 2 implemented: `digitalrust-view` moved from `dafrion-view`, with byte round-trip fixtures from Dafrion. Implementation status Partial.
- 2026-12-02: Step 3 opened as [Dafrion #329](https://github.com/FreeTAKTeam/Dafrion/pull/329).
- 2026-12-02: Layout merge implemented: one layout in `digitalrust-view`, used by Dionysus; its own layout and `architecture.rs`'s ranking retired. Crossing counts no worse than either previous layout on four fixtures.
- 2026-12-02: Step 4 started: Dionysus drawn items carry source references, occurrence keys are distinct, and emphasis moved to the view. `external` and `dashed` kept in the snapshot as model facts.
- 2026-12-02: Owner approved the `urn:digitalrust` reference scheme and occurrence ids, and keeping `external` and `dashed` as model facts.
- 2026-12-02: `urn:digitalrust` ids and Dafrion-compatible occurrence ids added to `digitalrust-view`; the class editor reads and writes its pins and collapsed classes as a `DiagramViewState`.
- 2026-12-02: The model diagram reads and writes its pins as a `DiagramViewState` too, through `Moves`.
- 2026-12-02: Step 5 started: "Remove from diagram" and "Delete from model" are separate commands in the class editor and the architecture view.
- 2026-12-02: Step 6 started on the owner's go-ahead: view-state store, operations, HTTP routes and client calls, in Dafrion's wire shape.
- 2026-12-02: Diagram state routes check the caller: the `Callers` credential plus the host's `DiagramAccess`.
- 2026-12-03: The Rune client's model diagram saves its view state through the diagram state operations, in process and over HTTP.
- 2026-12-03: Step 3 merged: Dafrion pins `digitalrust-view` to DigitalRust `main` and no longer has `dafrion-view`.
- 2026-12-03: Step 8 proposed: editable flowchart and swimlane linked to the server's model. Owner chose a consumer-owned model source, moves that snap to grid cells, and host-approved creation of relationships and elements and property edits for the first slice.
- 2026-12-03: Step 8's first slice implemented and proven on the Customer Inquiry diagram, in process and over HTTP.
- 2026-12-03: Step 8: saved diagrams and the proof's model kept in files (`FileDiagramStore`, `FileModelSource`), with Dafrion's durability mechanics; Dafrion's document format not adopted yet.
- 2026-12-03: Step 9 proposed: every catalogue diagram editable. Owner chose to build on step 8 and the EuroCom validation, to save bindings in the diagram's definition, to add delete relationship, set several properties and delete element, and EuroCom data with labelled fixtures as proof.
- 2026-12-03: Step 9 phase A implemented: saved definitions with bindings, delete relationship, set properties and delete element (removed from every saved diagram), and the flow diagrams on saved bindings.
- 2026-12-03: Step 9 phase B implemented: every catalogue diagram but the delta and the class diagrams edited through one interface, proven on EuroCom, Customer Inquiry and labelled fixtures.
- 2026-12-03: Step 9: value dragging on boards and charts, each drop a host-approved proposal.
- 2026-12-29: Step 9: a new element that lacks a value or link its notation needs no longer blanks its diagram. `linked::build` draws the rest and the element as a dashed box under it, which the Rune client can select to set the value or draw the link (proposed, owner review pending).
- 2026-12-31: `layout_box` added to `digitalrust-view` at the owner's request, with a unit test. Dafrion's catalogs use it once Dafrion re-pins.
