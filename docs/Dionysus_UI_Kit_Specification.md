# Dionysus UI Kit 1.0 — DigitalRust implementation specification

Status: proposed implementation design, 28 November 2026. Owner-approved selection: Rune first, GPUI + GPUI Kit second. No client implementation or certification is claimed.

## 1. Scope and authority

DUK is DigitalRust's reusable presentation subsystem for native, model-generated Rust clients. [Dionysus 1.0 revision 2](https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Dionysus/Dionysus_1_Specification.md) defines logical requirements; [Filmology](https://github.com/FreeTAKTeam/DigitalArchitectureFramework/blob/master/Dionysus/Dionysus_1_Reference_Filmology_Client.md) defines acceptance evidence. [Aphrodites 3](https://github.com/FreeTAKTeam/DigitalArchitectureFramework/tree/master/Aphrodites) remains authoritative for server contracts. See also [DigitalRust server design](DigitalRust_Implementation_Specification.md). This implementation document does not settle Dionysus open decisions.

The application, UI definitions and rendering engine must be Rust-native. No WebView, JavaScript runtime, GTK or Skia C++ engine; OS APIs, GPU drivers and shader languages are permitted boundary exceptions. Audit target-specific transitive dependencies, build scripts, native libraries and licenses before adoption; do not assume compliance from marketing. Prefer Rust UI definitions and reusable native GPU components. Visual quality is a deliverable, not an optional customization.

Rune and rune-kit ([source](https://github.com/anomalyco/rune)) are the primary renderer and primitives. GPUI ([source](https://github.com/zed-industries/zed/tree/main/crates/gpui)) plus [GPUI Kit](https://github.com/longbridge/gpui-kit) is the secondary implementation and fallback. Pin tested revisions; document feature flags, patches, maintenance ownership and upgrade procedure. DigitalRust remains EPL-2.0; check MIT/Apache notices and all transitive licenses.

## 2. Architecture

```mermaid
flowchart TB
    DAF["DAF 7 approved model"] --> GEN["Dafrion generator"]
    GEN --> C["Generated client controllers, descriptors and views"]
    GEN --> S["Generated Aphrodites server"]
    C --> DUK["Dionysus semantic UI kit"]
    DUK --> R["Rune + rune-kit"]
    DUK --> G["GPUI + GPUI Kit"]
    C --> RT["DigitalRust client runtime"]
    DUK --> RT
    RT --> T["Public interface adapters: HTTP / mesh / MCP where declared"]
    T --> S
    S --> DB["Authoritative data and business rules"]
```

Views emit typed gestures to their governing client controllers; controllers perform only UI flow and syntactical validation. The server decides business rules, authorization and data. No private server access or replicated business rules. Client state separates authoritative snapshots, drafts, navigation and pending requests. Every offered operation is server-authorized; the server rechecks every request.

### Physical crates

| Crate (proposed) | Responsibility |
|---|---|
| digitalrust-client-core | View descriptors, typed actions, controller and transport contracts |
| digitalrust-client-runtime | Dispatch, action keys, navigation, validation, permission state, request lifecycle, cache, events |
| dionysus-ui | Semantic component/view contracts and selection conventions |
| dionysus-ui-rune | Primary renderer and native widgets |
| dionysus-ui-gpui | Secondary renderer, implemented after Rune certification |
| dionysus-theme | Semantic tokens, theme definitions, motion preferences |
| dionysus-visualization | Renderer-independent graph/chart/diagram data and interaction algorithms |
| digitalrust-client-http | Async public API client |
| digitalrust-client-mesh | Reticulum adapter, reuse existing R3AKT/Fabric integration |
| dionysus-conformance | Filmology fixtures, fault injection, functional and visual evidence |
| dionysus-gallery | Runnable component showcase, themes and visual regression fixtures |

```mermaid
flowchart TD
    App["Generated application"] --> Rune["dionysus-ui-rune"]
    App -. alternative .-> GPUI["dionysus-ui-gpui"]
    Rune --> UI["dionysus-ui"]
    GPUI --> UI
    Rune --> Theme["dionysus-theme"]
    GPUI --> Theme
    Rune --> Vis["dionysus-visualization"]
    GPUI --> Vis
    App --> Runtime["digitalrust-client-runtime"]
    UI --> Core["digitalrust-client-core"]
    Runtime --> Core
    Core --> Shared["digitalrust-core"]
    App --> HTTP["digitalrust-client-http"]
    App --> Mesh["digitalrust-client-mesh"]
    HTTP --> Core
    Mesh --> Core
    Rune --> RK["Rune / rune-kit"]
    GPUI --> GK["GPUI / GPUI Kit"]
```

Arrows denote dependencies, not runtime data flow. Keep portable core independent of renderer, Tokio, database and platform bindings; preserve its existing MSRV and host runtime ownership. Adapters may have different MSRVs and platform dependencies; isolate their workspaces if needed. Do not expose renderer-native handles in controller contracts. Avoid designing a lowest-common-denominator rendering API: share semantic descriptors, actions and state, allow renderer-specific custom views and primitives. No simultaneous renderer dependency in a generated application unless explicitly selected.

## 3. Component catalogue

Reuse upstream primitives where available. Record upstream component, wrapper or missing implementation in a maintained mapping.

| Family | Components |
|---|---|
| Input | TextField, TextArea, IntegerField, NumericField, DatePicker, DateTimePicker, Select, MultiSelect, Switch |
| Actions | Button, IconButton, ActionMenu, CommandPalette |
| Containers | Card, Panel, Tabs, Accordion, SplitPane, DockArea |
| Feedback | Toast, ProgressBar, Skeleton, ErrorPanel, Dialog |
| Typography | Heading, Label, RichText, CodeBlock |
| Navigation | Breadcrumb, Sidebar, Menu, TreeView |
| Data | Table, VirtualList, SearchField, FilterBar |

The Rune client has every component of this table. The model's value types are Text and Integer, so a generated form uses NumericField, Switch or DateTimePicker where a presentation hint says so (ADR-019).

| DUK semantic component | Responsibility |
|---|---|
| EntityListView / EntityDetailView / EntityEditView | Conventional generated list, details and forms; inherited attributes |
| EntityCard / EntityPicker / EntityTree | Labels, selection and hierarchy; a card shows at most four facts, a tree orders records by the one they belong to |
| PropertyInspector | Typed properties and restrictions |
| OperationPanel / OperationForm | Every permitted public operation and its parameters |
| RelationshipPanel | Separate role widgets even between identical endpoint types |
| CompositionWidget | Owned children; no detach; add and delete only if permitted and cardinality allows |
| AggregationWidget | From either end: select among all existing candidates, or create a new element that becomes the selection; clear only if optional and permitted |
| AssociationWidget | Attach/detach existing entities within cardinality |
| ValueReferenceWidget / ReadOnlyField | Never editable |
| PermissionGuard | Hide or disable forbidden actions; unknown permission fails closed |
| SettingsPage | A standard function (below): theme, appearance and density, applied at once and kept per application |
| ValidationSummary | Client format checks and server field-specific refusals |
| RequestBoundary | Distinct pending, result, not found, refusal and failure states |
| StaleDataIndicator / ConnectionIndicator | Mark cached snapshots with time and reachability |
| ToolCallCard / ThinkingLoader / DecisionInbox and the other agent components | What an agent does and asks, shown to a person; the host answers (ADR-033; item map in `clients/dionysus-ui-rune/COMPONENTS.md`) |
| Toast / CommandPalette | Say what was done and offer Undo; find every page and action the person may use. The host keeps the data and the permissions (ADR-034) |
| MapCanvas | The ground of a map (host shapes, host pictures or a grid alone), pan and zoom, scale and credit; works offline (ADR-036) |

Widget selection: string/text → TextField/TextArea; integer/decimal → IntegerField/NumericField; boolean → Switch; enumeration → Select; date/datetime → DatePicker/DateTimePicker; URL → LinkField; identifiers → entity label; references and read-only values → noneditable presentation on the Object Page; they are not part of an Edit Form or a create form. Relationship kind, role, direction, multiplicity and permissions refine controls. Unsupported model type is a generation diagnostic, not a silent fallback. Where the model type alone does not choose (a text that is multi-line, a date, a date with a time, a yes or no, a decimal, a fixed choice, a link, a file, a secret, a hidden value), the application description carries a presentation hint per attribute (ADR-019, proposed); without one the widget follows the model type. The Rune client implements TextArea, RichText (shown and edited with its formatting, stored in the text value as simple HTML; ADR-038), DatePicker (a `YYYY-MM-DD` text field with a calendar popover), DateTimePicker (stored as `YYYY-MM-DDTHH:MM`, no time zone), Switch (stored as `true`/`false` in a text or `1`/`0` in a whole number, shown as Yes or No), NumericField (a decimal stored as text), Select, and LinkField; a file is chosen with the operating system's file chooser (its path is stored; nothing is uploaded) and a secret masked. A value whose display hint is `image` is shown as the image it locates (a local path or `file://` URL), with a loading skeleton and a broken-image placeholder that says why; a `link` display is a link in lists and pages alike. Before sending, the client checks every editable value (the model's type and restrictions, a real calendar date, a whole moment, a decimal, a choice's values, and a hint's anchored regular expression with its message) and does not send while one fails; the server still checks. Abstract types have no independent views; types without public reads have no standalone list/detail.

## 4. Templates and layout

Mandatory generated floorplans: List Report (search/filter/sort only as supported by public operations), Object Page (properties, relationships and actions), Edit Form and operation parameter form. Proposed (ADR-021): every client also carries standard functions, whatever its model, supplied by the framework (frozen spots) and listed by the application description (`AppDescription::standard`, all on unless hand-written code turns one off). The first is the Settings page, reached from the foot of the sidebar: the theme among all of `dionysus-theme`'s, light or dark where the theme has both, and density; a choice applies to the whole window at once and is saved per application in the user's configuration directory; command-line flags win for their run. Optional templates: Explorer, Dashboard, Situational Awareness, Dockable Workspace. Situational Awareness (ADR-036; Rune `situation_view`) shows who calls for help, where everyone is and how old each report is, on a MapCanvas with a panel beside it, or below it in a narrow window. Its host gives snapshots by stable id with each report's time and the time it turns old. No switch, search or selection hides a call for help; an old report is drawn hollow with its age; while the server is out of reach nothing is shown as live and the time of the picture stands over it. Template semantics are independent of renderer and theme. Views show labels rather than raw IDs by default. Keyboard-only operation and screen-reader labels are required in all certified views.

```mermaid
flowchart LR
    Shell["Application shell"] --> Nav["Navigation / commands"]
    Shell --> Main["Main view"]
    Shell --> Status["Connection and request feedback"]
    Main --> L["List report"]
    Main --> O["Object page"]
    Main --> F["Edit / operation form"]
    O --> P["Properties"]
    O --> Rel["Relationship roles"]
    O --> A["Permitted actions"]
```

## 5. Design system

Tokens: surface, foreground, accent, border, selection; success/warning/failure/pending/stale; typeface, weight, size, line height; spacing/density; radius and geometry; elevation; motion spring/damping/duration/easing; gradients/transparency/glow; icon semantics and sizes. Themes may change without regenerating controllers or changing behavior. Use upstream token support where possible. Check contrast and focus independently of color.

| Theme | Purpose | Illustrative surface / accent |
|---|---|---|
| Dafrion | Premium enterprise twin tools | #111827 / #A78BFA |
| R3AKT | High-contrast field UI, readable outdoors in direct sunlight | #F5F7F2 / #24591A (brand tint #92CB79) |
| Enterprise Light | Conventional business applications | #F0F3F8 / #355CC9 |
| Aurora | Advanced visual demonstrations | #0A1523 / #4ED9E3 |
| Yara | First adopting application; night-ops field coordination | #06142F / #64BEFF (primary action gradient #00A8FF → #14F0FF) |

Contrast targets (WCAG 2.x ratio): text at least 4.5:1 and borders that identify a control at least 3:1 in every theme. R3AKT is light because glare washes out dark surfaces outdoors; its text, including text on the accent, is at least 7:1, and its field borders are 2 px at at least 4.5:1. Its brand green #92CB79 is only a tint behind dark text, never text or a control boundary on the light surface (1.8:1).

Yara is the first application built on DUK. Its theme maps DUK tokens onto the REM design system's "Night ops" tokens: navy glass panels over a 26 px grid, Rajdhani for headings and labels, Chakra Petch for body text, and the cyan gradient reserved for the one primary action in a region. Like REM it is dark only, so its reference screenshots cover dark states only; outdoor use stays with R3AKT. It departs from REM in two places to meet the contrast targets: control borders are solid #4F78B5 (4.0:1) instead of REM's translucent border, and status pills use dark text on lightened gradients (at least 4.7:1). REM's frosted-glass backdrop blur is not a DUK token; Yara drops it where the renderer cannot draw it.

Motion: spring-based transitions, smooth zoom/pan, responsive charts, overlays and loading feedback. Reduced-motion and energy-saving modes are mandatory for visual certification. Never use animation to delay information or imply unconfirmed success. Reference screenshots: empty/loading/populated/error/forbidden/stale states, both light and dark, dense and narrow layouts. Review typography, alignment, visual hierarchy, contrast and motion recordings; screenshot tests alone cannot certify aesthetic quality.

Feedback (ADR-034): every control changes colour while it is pressed, within a tenth of a second and also under reduced motion. What saves or sends takes one press, shows that it works after one second and can be pressed again after a failure. What can be taken back is done at once with Undo for 5 seconds; what cannot asks first.

## 6. Controller and request flow

```mermaid
sequenceDiagram
    actor Person
    participant View
    participant Controller as MovieClient
    participant Dispatch as Action-key dispatcher
    participant Server as Aphrodites API
    participant State as Client state
    Person->>View: Select Director
    View->>Controller: ShowDirector gesture
    Controller->>Dispatch: Typed action
    Dispatch->>State: Mark request pending
    Dispatch->>Server: read_movie_director (async)
    Note over View,Server: UI remains usable
    Server-->>Dispatch: Typed operation outcome
    Dispatch->>State: Apply result or distinct error
    Dispatch->>State: On success resolve DirectorClient / show
    State-->>View: Reactive update and navigation
```

A view has one governing controller. Action keys route to another client controller or a public server operation. No key means stay in the originating view. Use the Filmology reference convention (method list/show/edit) provisionally for multiple views per controller; do not settle the general open decision. Keep Back available. Every change is a single request to one public operation. On refusal retain draft and surface the failed check; reread or accept returned authoritative state on success. Warn before cascading composition deletion. Separate invalid input, forbidden, unknown operation, not found, failure and pending; never turn a failure into an empty list.

Events identify a change; deduplicate by source and event identifier, reread owner, handle late/out-of-order results and avoid stale response overwrites. Cache scoped by server and authenticated identity; mark earlier data and timestamp on loss of reachability. Preserve pending mutations on lost responses, never retry automatically or claim delivery is completion. No offline writes, conflict merging or automatic mutation retries in 1.0.

## 7. Generation

```mermaid
flowchart TD
    A["One approved DAF input and digest"] --> V["Validate and resolve inheritance, roles, operations, keys"]
    V --> D["Generate typed descriptors and controllers"]
    D --> U["Generate declared and conventional views"]
    U --> R["Bind selected renderer and theme"]
    R --> P["Compile executable"]
    A --> S["Generate matching server"]
    P --> C["Compare model digest and certify"]
    S --> C
    H["Handwritten registered overrides"] --> R
```

Apply G1, G2, G4 and G7. Same input produces identical generated files. Record digest and distinguish explicit dView from conventional views. Fail generation on unresolved references, unsupported types or unavailable public operations needed by views. Generated and handwritten files never mix; explicit custom registration must survive regeneration. Proposed (ADR-019): the generated client is an `AppDescription` handed to `dionysus_ui_rune::run`, connected with `--server` to the generated server; CRUD-only applications follow one naming convention (`AppDescription::crud`). Dafrion's `dionysus` cartridge emits one outside this repository (not certification evidence here). Proposed (ADR-021): generated code is split into a skeleton, generated for every application whatever its model (package, entry point, `generated/application.rs` with the application's identity and its standard functions spelled out), and the model part (entity model and description); turning a standard function off is hand-written (`custom/`). Example output: generated/descriptors/, generated/controllers/, generated/views/, generated/application.rs, generated/model_digest.rs; custom/views/, custom/controllers/, custom/themes/, custom/visualizations/. Renderer choice is a generator parameter. Runtime metadata rendering is not assumed; it remains an open logical decision. Use MVC, Command, Adapter, Strategy, Registry, State, Observer and Composite where useful, without duplicating upstream capabilities.

## 8. Advanced visualization (post-conformance)

Shared algorithms and renderer-independent data for GraphCanvas, DiagramEditor, ProcessCanvas (BPMN), StockFlowCanvas, MapCanvas, RadarCanvas, Timeline, ChartPanel, MatrixView, TopologyView, ImpactGraph and SimulationPlayer. First prove a DAF diagram editor: zoom/pan, node/edge selection, property inspection and model-driven commands. Reuse existing Dafrion/R3AKT algorithms after checking interfaces; no requirement to port existing product frontends. Handwritten views may use renderer-native graphics but must obey controller rules. The diagram catalogue (#74) is implemented as typed host snapshots laid out onto ArchitectureCanvas's renderer-independent display list (boxes, stadiums, diamonds, ellipses, polygons, data marks, wires), one module per catalogue group in `dionysus-visualization`; the separate ChartView, TimeView, GridCanvas, MatrixView, SequenceView and IsoView widgets are served by that display list (ADR-014, approved by the owner on 2026-12-03). MatrixView (#78) is since a widget of its own drawn on that display list (`dionysus_visualization::matrix`, Rune `matrix_view`), at the owner's request on 2026-12-05. MapCanvas (`dionysus_visualization::map`, Rune `map_view`) is a Web Mercator camera drawn on Rune with no map engine; it ships and fetches no map data (ADR-036). Its real ground is drawn by Galileo from offline OpenStreetMap packs, with FreeType as an exception to DUK-01 on desktop (ADR-037, approved by the owner on 2026-12-31, not built yet). SemanticCompass (#60, `dionysus_visualization::compass`, Rune `compass_view`) shows one focus and its neighbours in directional groups; the host supplies the groups, relationship labels and depth, and navigation never writes to the host's graph.

## 9. Certification matrix

| ID | Acceptance evidence |
|---|---|
| DUK-01 | Rust-native dependency/source audit, exception list, licenses and pinned builds |
| DUK-02 | No WebView/JS runtime or non-Rust rendering engine |
| DUK-03 | Identical generation, G7 shared digest, overrides preserved |
| DUK-04 | Architecture tests: no renderer dependency in client controllers; one controller per view |
| DUK-05 | Delayed/faulted server, distinct outcomes, no blocked UI |
| DUK-06 | Filmology Editor/Reader; every allowed operation accessible; server rejects forbidden |
| DUK-07 | Inheritance, role identity, multiplicity and relationship operations |
| DUK-08 | Duplicate events, authoritative rereads, stale timestamps and pending mutation |
| DUK-09 | Theme switching without controller or semantics changes |
| DUK-10 | Keyboard and actual screen-reader checks |
| DUK-11 | Reviewed screenshot gallery for every reference state; design review evidence |
| DUK-12 | Target 60 FPS at named resolution/hardware/workload; record frame-time distribution, startup, RSS and binary size |
| DUK-13 | Headless scripted interactions and stable screenshot regression |
| DUK-14 | Same generated controller and semantic descriptor sources on Rune and GPUI; independent certification |
| DUK-15 | Handwritten custom view survives regeneration |

Dionysus step 1 Show uses Aphrodites step 1; step 2 Work requires access (Aphrodites step 2); step 3 Navigate requires Aphrodites step 1; step 4 Stay current requires Aphrodites step 2 events. Use all reference Filmology checks, not just screenshot demonstrations. Record failed and unchecked rules separately. No conformance claims before evidence. Windows/Linux/Raspberry Pi/Android are target candidates, not verified platforms. Android/iOS require separate validation; do not force a common renderer if unsupported.

## 10. Delivery sequence

```mermaid
flowchart TD
    P0["0: Rune dependency and visual baseline"] --> P1["1: Show"]
    P1 --> P2["2: Work"]
    P2 --> P3["3: Navigate"]
    P3 --> P4["4: Stay current"]
    P0 --> GEN["Generator integration and G7"]
    GEN --> P1
    P0 --> VIS["Design tokens and gallery foundation"]
    VIS --> P5["5: Visual certification"]
    P4 --> P5
    P5 --> P6["6: Advanced visualization"]
    P5 --> P7["7: GPUI secondary renderer"]
```

Phase 0 is a go/no-go gate: pin and audit Rune; build gallery, keyboard and screen-reader proof, headless capture, runtime integration and representative graphics. If the strict Rust-native or accessibility gate fails, document evidence and test GPUI before changing the decision. Phase 1–4 certify the Rune reference client. Start visual design early; complete its evidence at Phase 5. Advanced diagrams and GPUI follow independently. Maintain issue links and evidence per stage.

The permission response, live updates and the undo of a delete have their shape in ADR-035.

Open implementation choices: exact input restriction representation, multi-view key routing beyond Filmology, client manifest and runtime metadata generation remain subject to the DAF specification. Do not invent wire formats. Resolve with DAF owners when needed.
