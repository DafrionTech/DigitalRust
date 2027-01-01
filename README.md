# DigitalRust

<p align="center">
  <img src="docs/brand/digitalrust-logo.svg" alt="DigitalRust logo: a blue D and an orange R joined by a circuit trace" height="160">
  &nbsp;&nbsp;
  <img src="docs/brand/digitalrust-icon.svg" alt="DigitalRust app icon: a blue D crossed by a trace ending in an orange node" height="160">
</p>

DigitalRust provides Rust infrastructure for both sides of a model-generated application. The native client implements Dionysus and the server implements Aphrodites 3.0. Both specifications are published in the [Digital Architecture Framework (DAF) repository][daf].

## Project structure

| Side | Specification | What DigitalRust provides |
|---|---|---|
| Client | [Dionysus 1.0][dionysus] | The Dionysus UI Kit renders model-defined views with Rune, manages navigation and client state, and calls the server's public operations. |
| Server | [Aphrodites 3.0][aphrodites] | The server runtime dispatches typed operations, enforces permissions, applies business rules, and manages persistence and events. |

![DigitalRust architecture. A native Dionysus client with Rune views calls an Aphrodites server component over HTTP with JSON.](docs/architecture/project-structure.png)

### From DAF model to running application

The DAF model defines the application's entities, relationships, operations, and views. A separate generator, outside this repository, uses the same model to produce client and server code and descriptors. DigitalRust supplies the runtime infrastructure that the generated applications use.

The server can run as a standalone generated application, embed in a twin host, or run inside an R3AKT server. Standalone deployments can use the isolated SeaORM SQLite adapter. Embedded consumers own their runtime and storage adapters. [Server implementation specification](docs/DigitalRust_Implementation_Specification.md)

### A request from the client

A generated view invokes a public operation through the client HTTP transport. Axum hands the request to the dispatcher, which checks permissions and runs the operation and its rules within a unit of work. A successful write commits state and staged outbox entries together, and the client receives the operation's outcome.

![Sequence diagram of a successful write from the Dionysus client through Axum to the Aphrodites dispatcher and Store. The dispatcher applies rules, validates and commits before the outcome returns to the client.](docs/architecture/write-request.png)

## Implementation status

Checked against `438af68` (31 December 2026). "Built" below means that the code and its tests are in this repository. It does not mean certified: for that, read **Certification** at the end of this section.

The standalone SQLite persistence adapter uses SeaORM. Its runnable Filmology example stores the required release date and optional premiere date in distinct relationships. Filmology's nine entity types and five relationships run on the descriptor-driven model (`digitalrust-core::graph`). Each request is one unit of work through the `Store` contract (`digitalrust-runtime::persistence`): in memory, or on SQLite through `GraphStore`, which maps any model's descriptors to tables, role columns and join tables. Requests run through the dispatcher (`digitalrust-runtime::dispatcher`) with typed operations, action keys and production rules (`digitalrust-runtime::rules`). They are served over HTTP with a generated OpenAPI description (`digitalrust-axum`). All 20 Filmology scenario steps pass over HTTP, against the Aphrodites references pinned in `crates/digitalrust-conformance/aphrodites`.

Step 2 is built: components installed, listed and removed while others serve (`ComponentManager`), manifests checked, action keys and references across components, events staged with a request and published only after commit, an outbox relayed between machines at least once with repeats recognised, typed settings with secrets redacted, and the access filter. Customer Inquiry and Policy Inquiry run side by side over HTTP (`/components/{id}/operations/{name}`), and the Policy Inquiry scenario passes. Calls and events also travel between processes over HTTP (`digitalrust-host::remote`): events as CloudEvents to `POST /events`, resent by `relay_every` until acknowledged, repeats recognised after a restart, and described at `GET /asyncapi.json` from the event types the dispatcher declares. Declaring them is optional (`Dispatcher::with_event_types`), and no reference component does. Reticulum is not wired yet.

Step 3 is built: a manifest's binding is read, a component whose binding is missing or invalid runs unbound and says so, and a running instance states its component, version, build and manifest digests, deployment and instance (`GET /components/{id}/identity`). Digests are RFC 8785 and SHA-256 (`digitalrust-codecs::digest`), checked against the schemas' known answers. Every entity type also gets a generated `list_<type>` operation that finds by value, by related entity and by a related entity's value.

The Rune client covers Dionysus steps 1 to 4: Show, Work, Navigate and Stay current, and DUK Phase 5, visual certification: four themes with checked contrast, run-time theme switching, reduced motion, a gallery (`dionysus-gallery`) and reference screenshots with a regression check (`clients/dionysus-ui-rune/EVIDENCE.md`). Over HTTP the server tells a client what it may do and what changed, and an application can make deletes undoable ([ADR-035](docs/adr/ADR-035-client-permissions-updates-and-undo.md)).

Step 4 is built: each execution is counted under its one outcome (`runtime::reporting::Metered`), and closing a period gives measure reports, which travel as events through the outbox. `digitalrust-host::twin::TwinHost` delivers them to the twin host as CloudEvents JSON (`codecs::evidence`), keeps them while the host is unreachable, and reads each receipt back. Lifecycle reports and corrections are made too. The Customer Inquiry T1 scenario runs end to end against a mock twin host; the existing twin host's real routes and credentials are not wired yet. Optional features add OpenTelemetry traces and metrics to a collector the deployer chooses, and an OpenFeature provider over the live settings ([ADR-004](docs/adr/ADR-004-digital-thread.md)).

Step 5 is built: a change package is read (`codecs::package`) and checked five ways before it is applied (`runtime::change::ChangeEngine`): the proof, the approval digest, the component, manifest and expected revision, validity, and what the manifest's `control` allows. Settings change live (`LiveSettings`), whole or not at all and at most once, under one revision per component, and every package gives a change report. `POST /components/{id}/changes` takes packages (`digitalrust_axum::change_handler`). The Customer Inquiry T2 scenario runs over HTTP: the reference's own package sets `Retry-After` to 30. The proof is the schemas' example HMAC; the real signature is undecided.

Step 6 is built: a rule listed in the manifest's `control.rules` can be changed at run time by a class L2 package, checked like a setting change and moving the same revision. DigitalRust writes rule content as JSON (`{"if": [...], "set": {...}}`, see `runtime::rule_change`); new content must stay within what the rule may read and change. Step 7 is built: a class L3 package replaces a component by a verified build from the host's artifact store (`host::installation`), keeping its data, settings, rule contents and revision, and falling back to the old build when the new one fails to start. The Customer Inquiry T3 scenario runs over HTTP. Replacement runs in process; the specification's supervised-process design is not built yet.

For steps 4 to 7 only tests put the parts together: no program in this repository starts a change engine, a report relay or a replacement host.

The Rune client also includes the `dionysus-visualization` diagram engine (DUK Phase 6), and every aggregation widget offers a selection among all existing candidates and the creation of a new element, from either end. The plan is in [docs/DigitalRust_Implementation_Specification.md](docs/DigitalRust_Implementation_Specification.md).

Concepts coordinated by declarative synchronization rules also work. The engine keeps its ledger in memory and is not connected to the dispatcher. They are described in [docs/Concepts_and_Synchronization.md](docs/Concepts_and_Synchronization.md).

The simulation libraries (engine-independent contracts, the C2SIM-aligned metamodel layers, the krABMaga adapter, the Fabric publisher, and hybrid System Dynamics and agent-based simulation with experiment management) moved to [DafrionTech/dafrion-sim](https://github.com/DafrionTech/dafrion-sim) on 18 December 2026 ([ADR-032](docs/adr/ADR-032-simulation-foundation.md)). The SimManager application and GroundSim are in [FreeTAKTeam/r3akt-simmanager](https://github.com/FreeTAKTeam/r3akt-simmanager) ([ADR-031](docs/adr/ADR-031-simmanager-repository.md)).

**Certification.** DigitalRust holds no certified Aphrodites level. Levels are cumulative: level C, the first, needs steps 1 and 2, and T3 needs every step.

- **Step 1** is compliant on the official Aphrodites sheet, as reviewed at `0fff8db`.
- **Steps 2 to 7** have sheets that DigitalRust wrote itself, because Aphrodites publishes none. On them steps 6 and 7 are compliant, steps 4 and 5 are not certified (rules that need the twin host are unchecked), step 2 fails on 2.10 and step 3 on 3.3. A compliant step 6 or 7 is not level T2 or T3 while earlier steps are open.
- **The Dionysus client** is not compliant on its own sheet.
- `LEVEL` in the code says C, which is more than the evidence shows.

The verdicts date from the reviews of 28 and 29 November 2026. An audit by an AI agent compared them with `438af68` on 31 December 2026 and changed none; the independent human review is still open ([#38](https://github.com/DafrionTech/DigitalRust/issues/38)). See [docs/certification](docs/certification/README.md) for the sheets and what closes each gap, and the [release evidence checklist](docs/certification/Release_evidence_checklist.md) for the commands and their results.

## Dionysus widgets

These are the widgets the Rune client has today. Select a picture to see it full size. Widgets take their colours and shapes from the active theme; most pictures show Dafrion dark, the components from affectUI show Yara, and the diagram types show light themes. `run_lookup`, a page that finds one record by its key, has no picture yet.

### Application views

An application description produces these views, with no screen written by hand. To open them, run `cargo run` in [`clients/dionysus-ui-rune`](clients/dionysus-ui-rune).

<table>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-populated-list.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-populated-list.png" alt="List"></a><br><b>List</b><br>Every entity of a type, with its related entities. Arrow keys move, Return opens.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-populated-movie.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-populated-movie.png" alt="Detail"></a><br><b>Detail</b><br>Read-only properties beside one panel per relationship role.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-aggregation.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-aggregation.png" alt="Edit form and relationship widgets"></a><br><b>Edit form and relationship widgets</b><br>Compositions, aggregations and associations each get their own widget. An aggregation selects an existing entity or creates one.</td>
  </tr>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-aggregation-new.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-aggregation-new.png" alt="Create form"></a><br><b>Create form</b><br>Creates the entity a relationship needs, then returns to the form it came from.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/work-refused-field.png"><img src="clients/dionysus-ui-rune/evidence/work-refused-field.png" alt="Validation"></a><br><b>Validation</b><br>Names the refused field and the rule it breaks, and keeps what was typed.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/work-delete-confirm.png"><img src="clients/dionysus-ui-rune/evidence/work-delete-confirm.png" alt="Delete confirmation"></a><br><b>Delete confirmation</b><br>Says what is deleted along with the entity.</td>
  </tr>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-loading.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-loading.png" alt="Loading"></a><br><b>Loading</b><br>The request is in flight and the page stays usable.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-stale.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-stale.png" alt="Stale data"></a><br><b>Stale data</b><br>Marks earlier data with the time it was received while the server is out of reach.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-error.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-error.png" alt="Failure"></a><br><b>Failure</b><br>Kept apart from an empty result, a refusal and a missing entity.</td>
  </tr>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-settings.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-settings.png" alt="Settings"></a><br><b>Settings</b><br>Theme, light or dark, and density, applied at once.</td>
  </tr>
</table>

### Diagram and graph widgets

<table>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-diagram-node.png"><img src="clients/dionysus-ui-rune/evidence/visual/dafrion-dark-diagram-node.png" alt="Model diagram"></a><br><b>Model diagram</b><br>The application’s own model, inside the client.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/graph-gallery/small-editable-events.png"><img src="clients/dionysus-ui-rune/evidence/graph-gallery/small-editable-events.png" alt="Graph editor"></a><br><b>Graph editor</b><br>Move, connect, rename and delete nodes. The host accepts or refuses each change.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/class-gallery/order.png"><img src="clients/dionysus-ui-rune/evidence/class-gallery/order.png" alt="Class diagram editor"></a><br><b>Class diagram editor</b><br>UML classes and entity–relationship models, edited in place.</td>
  </tr>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/create.png"><img src="clients/dionysus-ui-rune/evidence/architecture/create.png" alt="Architecture canvas"></a><br><b>Architecture canvas</b><br>Draws the diagram types below, and creates elements from a toolbox.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/flow-editor.png"><img src="clients/dionysus-ui-rune/evidence/flow-editor.png" alt="Flow and linked diagram editor"></a><br><b>Flow and linked diagram editor</b><br>Edits a diagram linked to a model on the server. A swimlane is shown.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/galaxy/galaxy-small.png"><img src="clients/dionysus-ui-rune/evidence/galaxy/galaxy-small.png" alt="Galaxy view"></a><br><b>Galaxy view</b><br>A whole graph as clusters, with search, folding and hiding.</td>
  </tr>
  <tr>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/impact-api-both.png"><img src="clients/dionysus-ui-rune/evidence/visual/impact-api-both.png" alt="Impact view"></a><br><b>Impact view</b><br>What reaches an element and what it reaches, with a comparison against a proposal.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/matrix/security.png"><img src="clients/dionysus-ui-rune/evidence/matrix/security.png" alt="Matrix view"></a><br><b>Matrix view</b><br>Two sets of elements compared cell by cell.</td>
    <td width="33%" valign="top"><a href="clients/dionysus-ui-rune/evidence/crate-map/digitalrust-crate.png"><img src="clients/dionysus-ui-rune/evidence/crate-map/digitalrust-crate.png" alt="Crate map"></a><br><b>Crate map</b><br>A Cargo workspace by layer, with what a crate uses and what uses it.</td>
  </tr>
</table>

### Agent components

These show a person what an AI agent does and asks. The host application answers. They are rebuilt from [affectUI](https://github.com/flohoeller/affectui) under [ADR-033](docs/adr/ADR-033-affectui-components.md); [COMPONENTS.md](clients/dionysus-ui-rune/COMPONENTS.md) maps all 75 and says how each differs from the original. To try them, run `cargo run --bin dionysus-components-gallery` in the same folder. The same gallery shows the rest of the kit's controls, among them tabs, an accordion, a filter bar, rich text, long lists and a dock area ([ADR-038](docs/adr/ADR-038-catalogue-controls.md)).

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tool-call-card.png"><img src="clients/dionysus-ui-rune/evidence/components/tool-call-card.png" alt="Tool call card and group"></a><br><b>Tool call card and group</b><br>What a tool was asked, what it returned, and a retry when it failed.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/email-draft.png"><img src="clients/dionysus-ui-rune/evidence/components/email-draft.png" alt="Email draft"></a><br><b>Email draft</b><br>Review, change the tone, edit, send or discard.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/smart-recommendation.png"><img src="clients/dionysus-ui-rune/evidence/components/smart-recommendation.png" alt="Smart recommendation"></a><br><b>Smart recommendation</b><br>A suggestion with its reason, strength and alternatives.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tips-panel.png"><img src="clients/dionysus-ui-rune/evidence/components/tips-panel.png" alt="Tips panel"></a><br><b>Tips panel</b><br>Short tips, each with an action.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/change-summary.png"><img src="clients/dionysus-ui-rune/evidence/components/change-summary.png" alt="Change summary"></a><br><b>Change summary</b><br>What moved, by how much, and whether that is good.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/comment-thread.png"><img src="clients/dionysus-ui-rune/evidence/components/comment-thread.png" alt="Comment thread"></a><br><b>Comment thread</b><br>People and an assistant in one thread.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/notification-stack.png"><img src="clients/dionysus-ui-rune/evidence/components/notification-stack.png" alt="Notification stack"></a><br><b>Notification stack</b><br>Notices in a pile, dismissed one at a time.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/progress-tracker.png"><img src="clients/dionysus-ui-rune/evidence/components/progress-tracker.png" alt="Progress tracker"></a><br><b>Progress tracker</b><br>Steps done and steps left.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/decision-inbox.png"><img src="clients/dionysus-ui-rune/evidence/components/decision-inbox.png" alt="Decision inbox"></a><br><b>Decision inbox</b><br>Decisions waiting for a person.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/message-actions.png"><img src="clients/dionysus-ui-rune/evidence/components/message-actions.png" alt="Message actions"></a><br><b>Message actions</b><br>Copy, retry, rate, read aloud and switch version.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/rating.png"><img src="clients/dionysus-ui-rune/evidence/components/rating.png" alt="Rating"></a><br><b>Rating</b><br>Stars and thumbs, to set or only to show.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/reaction-bar.png"><img src="clients/dionysus-ui-rune/evidence/components/reaction-bar.png" alt="Reaction bar"></a><br><b>Reaction bar</b><br>Reactions and their counts.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/thinking-loader.png"><img src="clients/dionysus-ui-rune/evidence/components/thinking-loader.png" alt="Thinking loader"></a><br><b>Thinking loader</b><br>What the agent is doing, then how long it took.</td>
  </tr>
</table>

### Controls

Inputs and buttons from the same source and gallery as the agent components.

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/button.png"><img src="clients/dionysus-ui-rune/evidence/components/button.png" alt="Button"></a><br><b>Button</b><br>Four kinds, with icons, loading and disabled states.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/icon-button.png"><img src="clients/dionysus-ui-rune/evidence/components/icon-button.png" alt="Icon button"></a><br><b>Icon button</b><br>An icon alone, also as an on and off toggle.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/checkbox.png"><img src="clients/dionysus-ui-rune/evidence/components/checkbox.png" alt="Checkbox"></a><br><b>Checkbox</b><br>Single, grouped under a parent, or as a card.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/switch.png"><img src="clients/dionysus-ui-rune/evidence/components/switch.png" alt="Switch"></a><br><b>Switch</b><br>On or off, beside its words or at the end of a row.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/segmented-control.png"><img src="clients/dionysus-ui-rune/evidence/components/segmented-control.png" alt="Segmented control"></a><br><b>Segmented control</b><br>One choice out of a few, as chips, a track or underlined.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/toggle-group.png"><img src="clients/dionysus-ui-rune/evidence/components/toggle-group.png" alt="Toggle group"></a><br><b>Toggle group</b><br>Any number on, or at most one.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/select.png"><img src="clients/dionysus-ui-rune/evidence/components/select.png" alt="Select"></a><br><b>Select</b><br>One choice from a list, with icons and second lines.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/form-field.png"><img src="clients/dionysus-ui-rune/evidence/components/form-field.png" alt="Form field"></a><br><b>Form field</b><br>Label, hint, count and error around any control.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/text-field.png"><img src="clients/dionysus-ui-rune/evidence/components/text-field.png" alt="Text field"></a><br><b>Text field</b><br>One line, with a limit, clear, copy and reveal.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/text-area.png"><img src="clients/dionysus-ui-rune/evidence/components/text-area.png" alt="Text area"></a><br><b>Text area</b><br>Grows with its text, with a count.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/number-input.png"><img src="clients/dionysus-ui-rune/evidence/components/number-input.png" alt="Number input"></a><br><b>Number input</b><br>Steps, limits and units.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tag-input.png"><img src="clients/dionysus-ui-rune/evidence/components/tag-input.png" alt="Tag input"></a><br><b>Tag input</b><br>Several values, checked as they are added.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/otp-input.png"><img src="clients/dionysus-ui-rune/evidence/components/otp-input.png" alt="One-time code input"></a><br><b>One-time code input</b><br>One box per character, checked when full.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/date-picker.png"><img src="clients/dionysus-ui-rune/evidence/components/date-picker.png" alt="Date picker"></a><br><b>Date picker</b><br>A day from a calendar.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/time-picker.png"><img src="clients/dionysus-ui-rune/evidence/components/time-picker.png" alt="Time picker"></a><br><b>Time picker</b><br>Typed or chosen, in 24 or 12 hours.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/color-picker.png"><img src="clients/dionysus-ui-rune/evidence/components/color-picker.png" alt="Color picker"></a><br><b>Color picker</b><br>Area, hue, opacity, code and swatches.</td>
  </tr>
</table>

### Display and overlays

What sits around the controls: labels, panels, trees, and everything that opens over the page. The undo toast and the command palette are Dionysus’s own, under [ADR-034](docs/adr/ADR-034-immediate-feedback.md).

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/avatar.png"><img src="clients/dionysus-ui-rune/evidence/components/avatar.png" alt="Avatar"></a><br><b>Avatar</b><br>A person, a workspace or an agent, with presence, alone or in a group.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/badge.png"><img src="clients/dionysus-ui-rune/evidence/components/badge.png" alt="Badge"></a><br><b>Badge</b><br>A status, a live state or a count.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/breadcrumb.png"><img src="clients/dionysus-ui-rune/evidence/components/breadcrumb.png" alt="Breadcrumb"></a><br><b>Breadcrumb</b><br>The way back up. A long trail folds in the middle.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/card.png"><img src="clients/dionysus-ui-rune/evidence/components/card.png" alt="Card"></a><br><b>Card</b><br>Heading, content and footer, or one large button.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/code-block.png"><img src="clients/dionysus-ui-rune/evidence/components/code-block.png" alt="Code block"></a><br><b>Code block</b><br>Coloured code with line numbers, marked lines and copy.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/empty-state.png"><img src="clients/dionysus-ui-rune/evidence/components/empty-state.png" alt="Empty state"></a><br><b>Empty state</b><br>What a list shows with nothing in it, and a first step.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/kbd.png"><img src="clients/dionysus-ui-rune/evidence/components/kbd.png" alt="Key hint"></a><br><b>Key hint</b><br>A key or a chord, as the platform writes it.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/pagination.png"><img src="clients/dionysus-ui-rune/evidence/components/pagination.png" alt="Pagination"></a><br><b>Pagination</b><br>The range shown, page numbers and rows per page.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/separator.png"><img src="clients/dionysus-ui-rune/evidence/components/separator.png" alt="Separator"></a><br><b>Separator</b><br>A line between groups, with a word if needed.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/skeleton.png"><img src="clients/dionysus-ui-rune/evidence/components/skeleton.png" alt="Skeleton"></a><br><b>Skeleton</b><br>Grey shapes in the place of what loads.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/spinner.png"><img src="clients/dionysus-ui-rune/evidence/components/spinner.png" alt="Spinner"></a><br><b>Spinner</b><br>Something is running, in four sizes.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/scroll-area.png"><img src="clients/dionysus-ui-rune/evidence/components/scroll-area.png" alt="Scroll area"></a><br><b>Scroll area</b><br>A thin bar, or soft edges where there is more.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/resizable.png"><img src="clients/dionysus-ui-rune/evidence/components/resizable.png" alt="Resizable panes"></a><br><b>Resizable panes</b><br>Side by side or stacked, dragged or moved by key.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tree-view.png"><img src="clients/dionysus-ui-rune/evidence/components/tree-view.png" alt="Tree view"></a><br><b>Tree view</b><br>Nested rows that open and close, all by key.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/dropdown-menu.png"><img src="clients/dionysus-ui-rune/evidence/components/dropdown-menu.png" alt="Dropdown menu"></a><br><b>Dropdown menu</b><br>Actions and choices, with submenus and shortcuts.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/context-menu.png"><img src="clients/dionysus-ui-rune/evidence/components/context-menu.png" alt="Context menu"></a><br><b>Context menu</b><br>The same menu on a second-button press. The picture shows the rows it opens on.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/filter-menu.png"><img src="clients/dionysus-ui-rune/evidence/components/filter-menu.png" alt="Filter menu"></a><br><b>Filter menu</b><br>Groups of options to tick, with the picked ones on top.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/profile-menu.png"><img src="clients/dionysus-ui-rune/evidence/components/profile-menu.png" alt="Profile menu"></a><br><b>Profile menu</b><br>Who is signed in, what they can do and what is left to set up.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/dialog.png"><img src="clients/dionysus-ui-rune/evidence/components/dialog.png" alt="Dialog"></a><br><b>Dialog</b><br>A window over the page, or an alert that asks to confirm.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/popover.png"><img src="clients/dionysus-ui-rune/evidence/components/popover.png" alt="Popover"></a><br><b>Popover</b><br>A few settings beside the button that opened them.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/hover-card.png"><img src="clients/dionysus-ui-rune/evidence/components/hover-card.png" alt="Hover card"></a><br><b>Hover card</b><br>A preview of what a name or link points to.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tooltip.png"><img src="clients/dionysus-ui-rune/evidence/components/tooltip.png" alt="Tooltip"></a><br><b>Tooltip</b><br>A label and shortcut for one control. The picture shows the controls that have one.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/toast.png"><img src="clients/dionysus-ui-rune/evidence/components/toast.png" alt="Undo toast"></a><br><b>Undo toast</b><br>What was just done, with Undo for five seconds. A failure stays.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/command-palette.png"><img src="clients/dionysus-ui-rune/evidence/components/command-palette.png" alt="Command palette"></a><br><b>Command palette</b><br>Every page and action the person may use, by ⌘K or Ctrl K.</td>
  </tr>
</table>

### Blocks and motion

Moving parts for a start page or a report. They stand still when the person asks for reduced motion.

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/logo-marquee.png"><img src="clients/dionysus-ui-rune/evidence/components/logo-marquee.png" alt="Logo marquee"></a><br><b>Logo marquee</b><br>An endless row of names and marks.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/testimonial-wall.png"><img src="clients/dionysus-ui-rune/evidence/components/testimonial-wall.png" alt="Testimonial wall"></a><br><b>Testimonial wall</b><br>Quotes in columns that run against each other.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/grid-background.png"><img src="clients/dionysus-ui-rune/evidence/components/grid-background.png" alt="Grid background"></a><br><b>Grid background</b><br>A fine grid that drifts behind content.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/number-ticker.png"><img src="clients/dionysus-ui-rune/evidence/components/number-ticker.png" alt="Number ticker"></a><br><b>Number ticker</b><br>A figure whose digits roll to a new value.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/shimmer-loader.png"><img src="clients/dionysus-ui-rune/evidence/components/shimmer-loader.png" alt="Shimmer loader"></a><br><b>Shimmer loader</b><br>One light across every block that loads.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/text-reveal.png"><img src="clients/dionysus-ui-rune/evidence/components/text-reveal.png" alt="Text reveal"></a><br><b>Text reveal</b><br>Text that arrives word by word or letter by letter.</td>
  </tr>
</table>

### Illustrations

Drawn by the client, with no image files. The host names the marks to show, so no product logos are included.

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/agent-team.png"><img src="clients/dionysus-ui-rune/evidence/components/agent-team.png" alt="Agent team"></a><br><b>Agent team</b><br>A request goes out to three agents.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/cover-flow.png"><img src="clients/dionysus-ui-rune/evidence/components/cover-flow.png" alt="Cover flow"></a><br><b>Cover flow</b><br>Covers in depth, to drag, flick or move by key.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/empty-calendar.png"><img src="clients/dionysus-ui-rune/evidence/components/empty-calendar.png" alt="Empty calendar"></a><br><b>Empty calendar</b><br>Three cards with nothing planned.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/enrichment-orbit.png"><img src="clients/dionysus-ui-rune/evidence/components/enrichment-orbit.png" alt="Enrichment orbit"></a><br><b>Enrichment orbit</b><br>Data nodes travel round a mark.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/frost-cloud.png"><img src="clients/dionysus-ui-rune/evidence/components/frost-cloud.png" alt="Frost cloud"></a><br><b>Frost cloud</b><br>A frosted cloud whose eyes follow the pointer.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/ghosted-chat.png"><img src="clients/dionysus-ui-rune/evidence/components/ghosted-chat.png" alt="Ghosted chat"></a><br><b>Ghosted chat</b><br>Messages read and not answered.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/glow-cloud.png"><img src="clients/dionysus-ui-rune/evidence/components/glow-cloud.png" alt="Glow cloud"></a><br><b>Glow cloud</b><br>The same cloud in colour, with a glowing edge.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/integration-beam.png"><img src="clients/dionysus-ui-rune/evidence/components/integration-beam.png" alt="Integration beam"></a><br><b>Integration beam</b><br>Light runs from the tools that send to those that receive.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/integration-grid.png"><img src="clients/dionysus-ui-rune/evidence/components/integration-grid.png" alt="Integration grid"></a><br><b>Integration grid</b><br>A wall of marks around the product’s own.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/layer-stack.png"><img src="clients/dionysus-ui-rune/evidence/components/layer-stack.png" alt="Layer stack"></a><br><b>Layer stack</b><br>Up to five layers beside a list of what they are.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/lead-sourcing.png"><img src="clients/dionysus-ui-rune/evidence/components/lead-sourcing.png" alt="Lead sourcing"></a><br><b>Lead sourcing</b><br>One product joined to another on either side.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/logo-cluster.png"><img src="clients/dionysus-ui-rune/evidence/components/logo-cluster.png" alt="Logo cluster"></a><br><b>Logo cluster</b><br>Marks spring out of the middle and turn slowly.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/model-orbit.png"><img src="clients/dionysus-ui-rune/evidence/components/model-orbit.png" alt="Model orbit"></a><br><b>Model orbit</b><br>Models on a track around a hub, turned by a drag.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/model-wheel.png"><img src="clients/dionysus-ui-rune/evidence/components/model-wheel.png" alt="Model wheel"></a><br><b>Model wheel</b><br>Names on a drum that rolls on by itself.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/region-dach.png"><img src="clients/dionysus-ui-rune/evidence/components/region-dach.png" alt="Region map"></a><br><b>Region map</b><br>A region lit among its neighbours, with a menu to change it.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/side-folder.png"><img src="clients/dionysus-ui-rune/evidence/components/side-folder.png" alt="Side folder"></a><br><b>Side folder</b><br>A folder that opens under the pointer.</td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/tab-overload.png"><img src="clients/dionysus-ui-rune/evidence/components/tab-overload.png" alt="Tab overload"></a><br><b>Tab overload</b><br>Three browser windows too many.</td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/components/team-invite.png"><img src="clients/dionysus-ui-rune/evidence/components/team-invite.png" alt="Team invite"></a><br><b>Team invite</b><br>A third person joins two others.</td>
  </tr>
</table>

### Diagram types

The class diagram editor draws the first two types and the architecture canvas draws the other 51. The [diagram gallery](clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md) shows them larger, and the [editing matrix](clients/dionysus-ui-rune/crates/dionysus-visualization/EDITING.md) says what can be edited in each.

<details>
<summary>Show all 53 diagram types</summary>

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/class-gallery/uml-light.png"><img src="clients/dionysus-ui-rune/evidence/class-gallery/uml-light.png" alt="UML class"></a><br><b>UML class</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/class-gallery/er-light.png"><img src="clients/dionysus-ui-rune/evidence/class-gallery/er-light.png" alt="Entity–relationship"></a><br><b>Entity–relationship</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/architecture-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/architecture-light.png" alt="Architecture"></a><br><b>Architecture</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/current-state-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/current-state-light.png" alt="IT current state"></a><br><b>IT current state</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/high-level-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/high-level-light.png" alt="High level"></a><br><b>High level</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/deployment-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/deployment-light.png" alt="Deployment"></a><br><b>Deployment</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/nested-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/nested-light.png" alt="Nested"></a><br><b>Nested</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/layers-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/layers-light.png" alt="Layer stack"></a><br><b>Layer stack</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/delta-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/delta-light.png" alt="Architecture delta"></a><br><b>Architecture delta</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/medallion-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/medallion-light.png" alt="Medallion"></a><br><b>Medallion</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/integration-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/integration-light.png" alt="Data platform integration"></a><br><b>Data platform integration</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/sbgn-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/sbgn-light.png" alt="SBGN process description"></a><br><b>SBGN process description</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/stock-flow-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/stock-flow-light.png" alt="Stock and flow"></a><br><b>Stock and flow</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/schema-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/schema-light.png" alt="Database schema"></a><br><b>Database schema</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/dependency-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/dependency-light.png" alt="Dependency graph"></a><br><b>Dependency graph</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/trace-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/trace-light.png" alt="Requirement traceability"></a><br><b>Requirement traceability</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/architecture/matrix-light.png"><img src="clients/dionysus-ui-rune/evidence/architecture/matrix-light.png" alt="Security matrix"></a><br><b>Security matrix</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-flowchart-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-flowchart-light.png" alt="Flowchart"></a><br><b>Flowchart</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-swimlane-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-swimlane-light.png" alt="Swimlane"></a><br><b>Swimlane</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-process-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-process-light.png" alt="Process"></a><br><b>Process</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-data-flow-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-data-flow-light.png" alt="Data flow"></a><br><b>Data flow</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-sequence-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-sequence-light.png" alt="Sequence"></a><br><b>Sequence</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-state-machine-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-state-machine-light.png" alt="State machine"></a><br><b>State machine</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-service-blueprint-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-service-blueprint-light.png" alt="Service blueprint"></a><br><b>Service blueprint</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-event-model-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-event-model-light.png" alt="Event model"></a><br><b>Event model</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-tree-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-tree-light.png" alt="Tree"></a><br><b>Tree</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-org-chart-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-org-chart-light.png" alt="Org chart"></a><br><b>Org chart</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-pyramid-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-pyramid-light.png" alt="Pyramid or funnel"></a><br><b>Pyramid or funnel</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-venn-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-venn-light.png" alt="Venn"></a><br><b>Venn</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-treemap-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-treemap-light.png" alt="Treemap"></a><br><b>Treemap</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-fishbone-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-fishbone-light.png" alt="Fishbone"></a><br><b>Fishbone</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-loop-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-loop-light.png" alt="Loop"></a><br><b>Loop</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-timeline-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-timeline-light.png" alt="Timeline"></a><br><b>Timeline</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-gantt-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-gantt-light.png" alt="Gantt"></a><br><b>Gantt</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-schedule-network-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-schedule-network-light.png" alt="Schedule network"></a><br><b>Schedule network</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-kanban-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-kanban-light.png" alt="Kanban"></a><br><b>Kanban</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-story-map-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-story-map-light.png" alt="Story map"></a><br><b>Story map</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-steps-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-steps-light.png" alt="Steps"></a><br><b>Steps</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-git-graph-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-git-graph-light.png" alt="Git graph"></a><br><b>Git graph</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-user-journey-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-user-journey-light.png" alt="User journey"></a><br><b>User journey</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-bar-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-bar-light.png" alt="Bar chart"></a><br><b>Bar chart</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-line-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-line-light.png" alt="Line chart"></a><br><b>Line chart</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-scatter-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-scatter-light.png" alt="Scatter plot"></a><br><b>Scatter plot</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-radar-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-radar-light.png" alt="Radar chart"></a><br><b>Radar chart</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-polar-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-polar-light.png" alt="Polar chart"></a><br><b>Polar chart</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-waterfall-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-waterfall-light.png" alt="Waterfall"></a><br><b>Waterfall</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-heatmap-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-heatmap-light.png" alt="Heatmap"></a><br><b>Heatmap</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-sankey-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-sankey-light.png" alt="Sankey"></a><br><b>Sankey</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-unit-grid-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-unit-grid-light.png" alt="Unit grid"></a><br><b>Unit grid</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-quadrant-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-quadrant-light.png" alt="Quadrant"></a><br><b>Quadrant</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-wardley-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-wardley-light.png" alt="Wardley map"></a><br><b>Wardley map</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-exploded-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-exploded-light.png" alt="Exploded axonometric"></a><br><b>Exploded axonometric</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/catalogue-plan-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/catalogue-plan-light.png" alt="Axonometric plan"></a><br><b>Axonometric plan</b></td>
  </tr>
</table>

</details>

### System dynamics study

The study view compares scenarios over time, with P10 to P90 bands, and links each KPI to the stocks, flows, delays and assumptions behind it. The host application supplies the study and does the calculation; Dionysus only draws it. Every value says how it is known (observed, synthetic, assumed, default, derived or missing), and a hypothesis is marked as one in the figure and in the exported SVG.

<a href="clients/dionysus-ui-rune/evidence/visual/study-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-light.png" alt="System dynamics study" width="66%"></a>

The same components show 16 concepts of complexity, one card each, drawn as the figures attached to [#237](https://github.com/DafrionTech/DigitalRust/issues/237). The [diagram gallery](clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md#the-16-concepts-of-a-system-dynamics-study-237) shows them larger.

The contract is [ADR-039](docs/adr/ADR-039-system-dynamics-study.md). Its amendment for the cards is proposed and not yet approved. The screenshots use synthetic licensing data, and no application uses the view yet ([evidence](clients/dionysus-ui-rune/EVIDENCE.md#system-dynamics-study-digitalrust-237-adr-039)). To open it, run this from `clients/dionysus-ui-rune`:

```bash
cargo run --bin dionysus-architecture-gallery -- --scene study-light
```

<details>
<summary>Show all 16 concepts</summary>

<table>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-feedback-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-feedback-light.png" alt="Feedback"></a><br><b>01 Feedback</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-emergence-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-emergence-light.png" alt="Emergence"></a><br><b>02 Emergence</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-self-organisation-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-self-organisation-light.png" alt="Self-organisation"></a><br><b>03 Self-organisation</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-levers-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-levers-light.png" alt="Levers and hubs"></a><br><b>04 Levers and hubs</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-non-linearity-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-non-linearity-light.png" alt="Non-linearity"></a><br><b>05 Non-linearity</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-stability-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-stability-light.png" alt="Domains of stability"></a><br><b>06 Domains of stability</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-adaptation-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-adaptation-light.png" alt="Adaptation"></a><br><b>07 Adaptation</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-path-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-path-light.png" alt="Path dependency"></a><br><b>08 Path dependency</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-tipping-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-tipping-light.png" alt="Tipping points"></a><br><b>09 Tipping points</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-change-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-change-light.png" alt="Change over time"></a><br><b>10 Change over time</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-open-system-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-open-system-light.png" alt="Open system"></a><br><b>11 Open system</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-spread-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-spread-light.png" alt="Unpredictability"></a><br><b>12 Unpredictability</b></td>
  </tr>
  <tr>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-unknowns-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-unknowns-light.png" alt="Unknowns"></a><br><b>13 Unknowns</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-control-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-control-light.png" alt="Distributed control"></a><br><b>14 Distributed control</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-nested-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-nested-light.png" alt="Nested systems"></a><br><b>15 Nested systems</b></td>
    <td width="25%" valign="top"><a href="clients/dionysus-ui-rune/evidence/visual/study-scales-light.png"><img src="clients/dionysus-ui-rune/evidence/visual/study-scales-light.png" alt="Multiple scales and levels"></a><br><b>16 Multiple scales and levels</b></td>
  </tr>
</table>

</details>

## Published crates

`digitalrust-core`, `digitalrust-view` and [`dionysus-visualization`](clients/dionysus-ui-rune/crates/dionysus-visualization) are on crates.io ([ADR-026](docs/adr/README.md)). `dionysus-visualization` is Dionysus's renderer-independent diagram engine: layout, hit-testing, selection, zoom and pan, and 53 diagram types as display lists and SVG. Its [README](clients/dionysus-ui-rune/crates/dionysus-visualization/README.md) covers installation and limitations, and its [gallery](clients/dionysus-ui-rune/crates/dionysus-visualization/GALLERY.md) shows every type. [`examples/dionysus-svg`](examples/dionysus-svg) is a standalone project that uses it from crates.io. The other crates and the Rune client are not published.

## Architecture decisions

See the [Architecture Decision Register](docs/adr/README.md) for adopted, proposed and deferred choices, implementation status, evidence and linked issues. Contributors and coding agents must follow the [maintenance instructions](AGENTS.md) and update affected decisions in the same pull request.

## Repository layout

![Nested diagram grouping DigitalRust crates by role. The Dionysus client contains the client contracts, runtime, HTTP transport, Rune renderer, theme and visualization crates. The Aphrodites server contains the HTTP adapter, runtime, host, SQLite adapter and conformance runner. Core, codecs and diagram view state are shared crates.](docs/architecture/crates-and-components.png)

### Server and shared crates

| Crate | Holds | Depends on |
|---|---|---|
| `digitalrust-core` | Identifiers, entity and relationship descriptors, operations and their endings, action keys, rule declarations, validation, events, the manifest's component part, the clock, the concept contract and synchronization rules | nothing outside Rust (minimum Rust 1.85) |
| `digitalrust-runtime` | The dispatcher, persistence and the outbox, rules, events, configuration, network routing, component management, the access filter, the synchronization engine | `digitalrust-core` |
| `digitalrust-axum` | The HTTP adapter (minimum Rust 1.88) | `digitalrust-runtime` |
| `digitalrust-host` | Server assembly and Main, files, telemetry, security, installation | `digitalrust-runtime` |
| `digitalrust-codecs` | Codec registry, the JSON codec, CloudEvents and AsyncAPI, the manifest reader | `digitalrust-core` |
| `digitalrust-conformance` | The Aphrodites conformance runner | `digitalrust-runtime` |
| `digitalrust-view` | Diagram views of model elements: occurrences that refer to model elements by IRI, geometry, presentation, diagram definition and view state, layered layout (ADR-023) | `oxiri`, `serde`, `thiserror` (minimum Rust 1.85) |

Each module's first line names its component and the Aphrodites rules it serves. Phase 4 components (service management, health, translation, other codecs, federation, provisioning) get a module when a consumer needs them. Storage and broker adapters for an existing product are built in that product's own workspace, not here.

### Client crates

| Path | Responsibility |
|---|---|
| [`digitalrust-client-core`](crates/digitalrust-client-core) | Renderer-independent client contracts, views, and operations |
| [`digitalrust-client-runtime`](crates/digitalrust-client-runtime) | Client state and navigation |
| [`digitalrust-client-http`](crates/digitalrust-client-http) | HTTP transport for public server operations |
| [`clients/dionysus-ui-rune`](clients/dionysus-ui-rune) | Native Rune renderer, themes, and diagram engine in a separate Cargo workspace |
| [`dionysus-visualization`](clients/dionysus-ui-rune/crates/dionysus-visualization) | Renderer-independent diagram data and interaction algorithms, in the Rune workspace; published on crates.io |
| [`dionysus-theme`](clients/dionysus-ui-rune/crates/dionysus-theme) | The design system without a renderer: colour, geometry, density and motion tokens per theme, and their contrast checks; in the Rune workspace |

See the [Dionysus UI Kit implementation specification](docs/Dionysus_UI_Kit_Specification.md) and the [client certification sheet](docs/certification/Dionysus_DUK.md). Rune is the primary renderer. GPUI + GPUI Kit is deferred.

## Build

```bash
cargo build --workspace
```

```bash
cargo test --workspace --locked --all-features
```

```bash
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

Check that the portable crates and the HTTP adapter still build at their minimum Rust versions:

```bash
cargo +1.85 check -p digitalrust-core -p digitalrust-codecs -p digitalrust-view
cargo +1.88 check -p digitalrust-axum
```

### Standalone SQLite persistence

The [SeaORM adapter](adapters/seaorm-sqlite) has its own Cargo workspace and lockfile. This keeps its native SQLite dependency out of embedded applications. Generated repositories run their entity operations inside one `SqliteStore::transaction` callback per request. The example bootstraps a fresh database for the two date roles.

```bash
cargo run --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_dates
cargo test --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets
```

The Filmology HTTP host takes typed settings as `name=value` arguments (`digitalrust_host::serving`). A setting that does not work stops the start, with a message naming it. Ctrl-C or SIGTERM gives requests in flight up to 30 seconds to finish before it exits.

```bash
cargo run --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --example filmology_http -- database='sqlite://filmology.db?mode=rwc' address=127.0.0.1:8080
```

### Dionysus diagram engine

`dionysus-visualization` lives in the Rune client's workspace. The external example builds it from crates.io instead.

```bash
cargo test --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization
cargo run --locked --manifest-path examples/dionysus-svg/Cargo.toml -- out
```

### Regenerate the architecture screenshots

The [Rune example](clients/dionysus-ui-rune/examples/readme_architecture.rs) captures all three diagrams in the light theme. Run these commands from the repository root.

```bash
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --snap docs/architecture/project-structure.png
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --scene request --size 800x540 --snap docs/architecture/write-request.png
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example readme_architecture -- --scene crates --size 896x688 --snap docs/architecture/crates-and-components.png
```

## License

[Eclipse Public License 2.0](LICENSE).

[daf]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework
[dionysus]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Dionysus/Dionysus_1_Specification.md
[aphrodites]: https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Aphrodites/Aphrodites_3_Specification.md
