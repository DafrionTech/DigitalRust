# ADR-019: The Dionysus client is assembled from an application description

- **ID:** ADR-019
- **Date:** 2026-12-01
- **Last reviewed revision:** `d8fd7ef` (main), branch `feat/dionysus-generated-client`
- **Owner/approver:** maintainer (approval pending)
- **Decision status:** Proposed
- **Implementation status:** Partial (see Acceptance)
- **Related:** ADR-001 (generation stays Dafrion's; DigitalRust supplies the infrastructure), ADR-014 (Rune client), DUK §3, §5, §7; issues [#31](https://github.com/FreeTAKTeam/DigitalRust/issues/31), [#36](https://github.com/FreeTAKTeam/DigitalRust/issues/36)

## Problem and constraints

A generator in another repository derives a server application from a DAF model and wants to generate its Dionysus client too. The Rune client `clients/dionysus-ui-rune` could only show Filmology. Its entity types, operation names, page actions, relationship offers, list operations and label attributes were constants in `src/app.rs` and `src/transport.rs`. The inputs that take a call's entity were listed by hand in `src/http.rs`. The client always ran its own in-process Filmology server. Its widgets had no multi-line text, date, fixed choice or link.

Constraints: preserve the portable core and the existing wire contracts (Aphrodites, `digitalrust-client-core`, `digitalrust-core` value types and restrictions). The hand-written Filmology client must behave and evidence exactly as before. Add no dependency. DUK §7 leaves runtime metadata rendering as an open logical decision.

## Options considered

1. **Keep the tables hard-coded.** The generator would patch or fork the client's source for each application. Generated and hand-written code would mix, against ADR-001 and DUK §7.
2. **Build the client at run time from the server's descriptors.** The client would read operations and the model from the server and derive everything. The server publishes no model or per-component descriptors over HTTP today (`digitalrust-axum` serves `/components` and operations only). Labels, page actions and presentation would still need a source. DUK §7 does not assume runtime metadata rendering.
3. **An application description supplied by code (chosen).** One plain data type, written by hand or generated, holds what the model does not say. The client runs from it, in process or against an external server.

## Decision

The client crate exposes `AppDescription`: the model, the server's operation descriptors, per entity type a `Kind` (client controller, server controller, the read/list/create/update/delete operations, the open/pick/new actions and the plural), the page actions, the relationship offers (role actions), the label attribute per type, and presentation hints. `AppDescription::keys()` derives the action keys from it.

`AppDescription::crud` builds a CRUD-only application by one convention: for a type `T`, snake `t`, it uses `TClient`, `read_t`, `list_t`, `create_t`, `update_t`, `delete_t`, `open_t`, `pick_t`, `new_t` and `Ts`. Every operation is on one server controller, and its descriptors are those `Controller::crud` publishes. Each to-one aggregation is selected through `update_*` from either end. The label is `name`, else the type's first value.

A relationship that is to-many at both ends and not a composition has no CRUD field. By the same convention as Dafrion's DigitalRust cartridge, the server has `link_<near>_<role>` and `unlink_<near>_<role>` for it (snake case; the near end is the parent's, unless only the parent's end is navigable; input `id` is the near entity, input `<role>`, the far end's role, the far one; output nothing; one `graph.attach` or `graph.detach`). `AppDescription::crud` adds their descriptors and, from each end that reaches the other, the offers `attach_<role>` and `detach_<role>`. `digitalrust-client-core` offers attach and detach, instead of select, add and clear, on an aggregation that is to-many at both ends (an association already had them). The Rune client shows such a role in the Edit Form of an existing entity too (one request each, at once), and its picker lists only the entities not attached yet.

A composition is not an aggregation. From the parent's end `AppDescription::crud` adds the offer `remove_<role>` (`Offer::Remove`), performed by the child type's `delete_<child>`: a composed child does not outlive its parent link. Its children are created by the child type's `create_<child>`, which `Controller::crud` gives the parent's role as an identifier input; its `update_<child>` has none, so a part never moves to another whole. The Rune client shows the children on the parent's Object Page and Edit Form, each with **Remove…** (a confirmation that says the child is deleted, then one request), and **New <child>…** opening the child's create form with the parent set and not changeable there (`State::fixed`). The parent's delete confirmation counts the children deleted with it when the answer lists them, and says nothing of them when it lists none. `Graph::delete` of `digitalrust-core` already deletes composed children, recursively; deleting the parent of an aggregation or one end of an association only removes links (refused when another entity would lose an end it requires). On the child's page the parent is a link, as every to-one end.

The Edit Form selects every to-one end, of whatever kind, that the type's `update_*` takes (the generic update takes association and aggregation ends, never a composition's). A required to-one end (minimum 1) left empty is a client-side problem on Save, "Choose a <type>", shown and summarised like the other problems, so the server never creates a default entity for it (Aphrodites 1.7 defaults stay a server feature): `AppDescription::choose_required`, true from `crud`, false in the hand-written Filmology, whose work scenario step 5 relies on those defaults.

The input that takes a call's entity is no longer a hand list. It is the operation's first identifier input, as the in-process transport already assumed.

The hand-written Filmology is one instance (`src/filmology.rs`), with exactly the former values.

`dionysus_ui_rune::run(AppDescription, Options) -> Result<(), RunError>` starts the client of a description. `Options::from_args()` reads `--server http://host:port`, and the server is required, and `--config-dir` (ADR-021). The Filmology binary keeps its flags and gains `--server`. Over an external server, a connection failure shows the existing out-of-reach and request states; nothing falls back to an in-process server.

A presentation hint per attribute or role is client-side data:

- the editor kind: text, multiline, rich_text, date, date_time, switch, decimal with its number of places, file, link, secret, choice with its fixed values, or reference;
- an optional picker (lazy or eager);
- the display: text, link or image (the value is the location of an image: a path or a `file://` URL);
- whether it is hidden;
- an optional pattern: a regular expression the whole value must match and the message shown when it does not (`Hint::matching(regex, message)`, `Pattern { regex, message }`). An empty value is not checked against it. An invalid regular expression is a description error: `AppDescription::check` reports it and `run` returns `RunError::Description` before a window opens.

The Rune renderer draws:

- `multiline` as a text area. `rich_text` is edited and shown with its formatting, stored as simple HTML in the text value (ADR-038).
- `date` as a DatePicker: a `YYYY-MM-DD` text field with a calendar popover (month grid, Monday first, previous/next month, today and the chosen day marked; arrows by day and week, Page Up/Down by month, Return chooses, Escape closes and focus returns to the field). The popover is in the window's top layer, so neighbouring fields do not move. Civil-date arithmetic is the client's own (`src/civil.rs`), no date library.
- `date_time` as a DateTimePicker, on a Text value: `YYYY-MM-DDTHH:MM`, with no time zone. Pages show a space in place of the `T`.
- `switch` as a Switch with the word Yes or No beside it, on a Text value (`true`, `false`) or an Integer value (`1`, `0`). Pages show Yes or No. A new entity's switch stands at the model's default, or at no, and that is sent when nobody turns it.
- `decimal` as a NumberInput, on a Text value: digits with a `.`, and as many places as the hint says. The field works with about 15 significant digits. A stored value with more digits or places keeps them until someone edits it.
- `choice` as a rune-kit `Select`.
- a `link` display as a link the system browser opens, on the Object Page, in List Report cells and under its field in a form.
- an `image` display as the image (`src/picture.rs`): on the Object Page fitted into 240 × 180 points with the location as its description and caption; in a List Report cell as a thumbnail inside the row height (32 points, 24 dense) with the location beside it; in a relationship row beside the label, when the far type is known by an image value; under its field in a form as a 96 × 72 preview. The file is read on a thread of its own, at most 10 MiB, and decoded by Rune's `ImageCache` with `ImageLimits` of 4096 pixels a side and 16 megapixels; one entry per location for the session. While it loads a skeleton (busy); when it cannot be shown (no such file, a folder, too large, not a decodable image, a web address) a dashed broken-image box whose description says why, and the location as text. Web addresses (`http`, `https`) are not fetched in this slice: the client's HTTP transport only calls operations and has no TLS (`shortcut:`). Entity pickers and the breadcrumb show no thumbnail.
- `file` as a text field with **Browse…**, which opens the operating system's file chooser through Rune's `Tx::open_file` (the XDG desktop portal's FileChooser on Linux, the system dialogs on macOS and Windows) without blocking the window; the chosen file's absolute path fills the field, a cancellation leaves it unchanged, a chooser that cannot open says why under the field, and **Clear** empties it. The field stays typeable. The chooser sits behind `render::FileChooser` (`Ui::chooser`, default `native_chooser`; tests put a fake there) and answers through `Ui::chosen`. Only the path is stored: the file is not uploaded, because the generated server has no upload operation (`shortcut:`).
- `secret` as a masked text field.
- hidden values: not shown, edited or sent.
- read-only values (the model's `read_only` flag, whatever their hint) and value references: shown on the Object Page only; never a field of an Edit Form or a create form, never sent.

Client-side validation (Dionysus 2.4): before sending, every editable value of a form is checked by one pure function per rule (`src/validation.rs`): whole number, `MaxChars`, `Digits`, a real ISO date, a date with its time, a decimal, a yes or no, one of a choice's values, and the hint's pattern. A date without its time (or the reverse) counts as unfinished: it is not shown as a problem until a Save attempt. A field shows its problem (red edge and message) once edited or after a Save attempt; the validation summary then lists the problems, each entry moving focus to its field; Save is disabled while a problem shows, the reason in its description and beside it. Server refusals are shown as before.

These three hints choose a control and nothing else: the model keeps its two value types, and the wire, the stores and the server see the same text or whole number as before. So the server does not check that a text is a number or a moment, and it sorts and compares them as text. A stored value that does not fit its hint is shown as it is, and the form says what is wrong with it. `AppDescription::check` refuses a `decimal` or `date_time` hint on an Integer value.

Without a hint, the widget follows the model type as before.

The Dionysus themes gain Yara (DUK §5), mapped from REM's Night ops tokens.

## Consequences, risks, compatibility

- **Unchanged:** wire contracts, the portable core, `digitalrust-client-core`'s `Component` set, and the Filmology client's scenes, evidence and tests (one theme-count assertion grows from 5 to 6 looks).
- **Names:** the runtime names controllers and actions as `&'static str`, so derived names and a `run` description are leaked once per process (`shortcut:` in `description.rs`).
- **Labels over an external server:** related entities' labels are read with one `read_*` per related entity. This is slow for large lists (`shortcut:` in `http.rs`) until `Record` carries labels.
- **Not supported yet:**
  - The `picker` hint is carried but not acted on: pickers always list when opened.
  - Only Filmology's diagram inspector carries the server's property rows.
  - An external server is called anonymously. There is no bearer token option and no TLS.

## Physical components and boundaries

`clients/dionysus-ui-rune`:

- `src/description.rs`: the type, the convention, `Hint::matching` and `AppDescription::check`.
- `src/validation.rs`: the client's checks, one pure function per rule.
- `src/civil.rs`: civil dates for the date check and the calendar.
- `src/filmology.rs`: the Filmology description.
- `src/lib.rs`: `run`, `Options`, `RunError` and `authority`.
- `src/app.rs`, `src/render.rs`, `src/http.rs` and `src/diagram.rs`: read the description.
- `examples/crud_client.rs`: the generator template.
- `crates/dionysus-theme`: Yara.

There is no new crate. Proposed, pending owner approval (2026-12-02): Rune's `native-file-dialog` feature for the file chooser. On Linux it adds no crate (the FileChooser portal over the `zbus` Rune already links for its `dbus` feature); on macOS and Windows it adds `rfd` 0.17.2 (MIT, 57 KB source; its own dependencies `objc2-app-kit`, `block2`, `dispatch2`, `windows-sys` are already in the lock file), one package and three edges in `Cargo.lock`. Alternatives: an `ashpd` or `rfd` dependency of the client itself (rejected: Rune already wraps both and owns the window handle the dialog needs); shelling out to `zenity`/`kdialog` (rejected: not portable, no sandbox portal); no chooser (rejected: the owner asked for it). Images need no new dependency: `rune::ImageCache` already decodes PNG, JPEG, GIF, WebP, BMP, ICO and SVG.

One new dependency, approved by the owner on 2026-12-01: `regex` 1.x (`default-features = false`, `std` and `unicode`), for `Hint::pattern`. Alternatives considered: a hand-written matcher for a subset of regular-expression syntax (rejected: a second, partial regex dialect that generated patterns could silently exceed); no pattern support (rejected: the owner asked for it). The client workspace had no regular-expression crate before.

## Acceptance and evidence

Local `cargo test` in `clients/dionysus-ui-rune`, `src/described_tests.rs`:

- the Filmology description equals the former key table and entries;
- a synthetic two-type description with every hint does list, create, read, update and delete through `--server` against a server on an ephemeral port, and shows each new widget with its error and disabled states;
- a refused connection shows out of reach;
- Yara is selectable and painted from its tokens;
- the template compiles and describes its types;
- `a_crud_description_links_many_to_many_from_both_ends` and `many_to_many_is_attached_and_detached_over_http` (attach from a picker of the entities not attached yet, the far end's page, detach, the Edit Form's panel), and `a_many_to_many_aggregation_attaches_and_detaches` in `digitalrust-client-core`;
- `a_file_field_is_filled_by_the_file_chooser` (a fake chooser: a chosen path, a cancellation, a chooser that cannot open, keyboard Tab and Return, typing, Clear), `values_are_shown_by_their_display_type` (text, link and image in the List Report, on the Object Page and in the Edit Form; loaded, loading and failed), `an_entity_known_by_an_image_shows_it_in_relationship_rows`, and the unit tests in `picture.rs` (locations, a missing, a too large, a broken file and a folder);
- `a_crud_description_removes_composed_children_by_their_delete`, `a_composition_is_owned_from_the_parent_and_deleted_with_it` (over HTTP against the generic CRUD: a required association chosen on the forms and checked before sending; children added with the parent fixed, linked back, removed after a confirmation, and deleted with their parent while the association's and the aggregation's far entities stay) and `a_delete_without_composed_children_says_nothing_about_them`;
- `forms_are_checked_before_sending`, `an_invalid_pattern_is_a_description_error`, `the_date_field_has_a_calendar`, and the unit tests in `validation.rs` and `civil.rs`; read-only values are absent from forms (`a_described_client_does_crud_on_an_external_server`, `work_scenario_as_editor` steps 15–16).

Not verified:

- Yara's reference screenshots;
- a screen reader on the new widgets;
- a design review;
- a generator emitting a description (DUK-03 and DUK-15 stay "not checked"); Dafrion's generated Filmology client was run against its generated server outside this repository (Dafrion `ci-evidence/issue-315-2026-12-01/dionysus-client-run/many-to-many/`), which is not certification evidence here.
- The real file chooser on a desktop (headless runs answer Rune's dialog by script), and images on the web.
- The design's MultiSelect with chips for many-to-many roles in the Edit Form: the form shows the Object Page's panel instead, and Save does not batch attach and detach.

## Change history

- 2026-12-01: Proposed with its first implementation.
- 2026-12-01: Many to many by convention: `link_`/`unlink_` descriptors and attach/detach offers in `AppDescription::crud`, attach/detach on a to-many-at-both-ends aggregation in `digitalrust-client-core`, the panel in the Edit Form, the picker without the entities already attached. No new dependency or wire change; `dafrion-dark-aggregation.png` re-blessed (the Edit Form now shows Cast).
- 2026-12-01: Read-only values and value references leave the forms; DatePicker with a calendar popover; client-side validation with `Hint::pattern`; `regex` added as a dependency (owner approval 2026-12-01).
- 2026-12-01: `AppDescription` gains `standard` and `Options` gains `config_dir` and `default_theme` (ADR-021, proposed); a description with no entity type starts on the model diagram.
- 2026-12-02: `Display::Image` and `AppDescription::display_of`; the file editor opens the system file chooser (`render::{FileChooser, native_chooser}`, `Ui::{chooser, chosen, pictures, file_problem}`, `picture::{Pictures, Shown, Picture, path_of, MAX_BYTES, LIMITS}`); links in List Report cells and under fields. Rune's `native-file-dialog` feature proposed, approval pending. No reference screenshot changed.
- 2026-12-02: Composition from the parent's end: `Offer::Remove` and `remove_<role>` by the child's `delete_*` in `AppDescription::crud`; children panels with Remove and New in the Object Page and Edit Form; the child's create form with the parent fixed (`State::{fixed, removing}`, `ask_remove`, `confirm_remove`); the delete confirmation counts the composed children. To-one ends of any kind that the update takes are selected in the Edit Form; required to-one ends are checked before sending (`AppDescription::choose_required`, new field). No new dependency or wire change; no reference screenshot changed.
- 2027-01-01: Hints for a switch, a decimal and a date with a time, at the owner's request; the model is unchanged. The `rich_text` line corrected to what ADR-038 built.
