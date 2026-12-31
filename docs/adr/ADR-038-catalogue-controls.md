# ADR-038: The missing controls of the component catalogue

- **ID:** ADR-038
- **Date:** 2026-12-31
- **Last reviewed revision:** `438af68`
- **Owner/approver:** maintainer (approved 2026-12-31)
- **Decision status:** Adopted, owner approved 2026-12-31
- **Implementation status:** Implemented in the Rune client; not verified. Paging a server's list and
  choosing a control from the model's type are not decided here (see *Open for the owner*)

## Context

The Dionysus UI Kit specification (§3) lists controls that the Rune client did not have: Accordion,
DockArea, DateTimePicker, MultiSelect as a form field, FilterBar, SearchField, VirtualList, Tabs, RichText,
EntityTree and EntityCard. The owner asked for them on 2026-12-31 (checklist
[#234](https://github.com/DafrionTech/DigitalRust/issues/234), section 3).

Most follow ADR-033 as it stands: one file each, state and a lens from the host, tests at the foot, a
gallery page. Some needed a choice that outlives the control, because it decides what is stored or who
does the work. Those are recorded here.

## Decision

1. **Rich text is a text value that holds simple HTML.** Paragraphs, line breaks, bold, italic, underlined,
   struck, code, colour, links, bulleted and numbered lists, and quotes. No new value type, codec or wire
   change: the model's `Text` carries it, and `Hint::editor(Editor::RichText)` says so. Text without any of
   these tags stays exactly as it is, also after an edit that adds no formatting. Unknown tags lose
   their brackets and keep their words. The notes that Enterprise Architect exports, with lines broken by
   newlines, are read the same way. A value is rewritten in Rune's own spelling (`<strong>`, `<em>`) only
   when a person edits that field.
2. **Links open only `http`, `https`, `mailto` and `tel` addresses**, when they are typed and when they are
   pressed. Nothing in the text runs, loads or styles the page around it.
3. **An arrangement of panels is plain data.** `DockLayout` and `DockFloat` say which panels are tabs of one
   group, what lies beside what, with shares and not points, and what floats where. The host stores it as it
   likes. A saved arrangement that is broken or names panels that are gone is put right, not refused.
4. **Search and filters are told to the host.** The controls keep what was typed and chosen and say when
   it changed, after a pause of a quarter second in typing. The host narrows its data or asks its server.
5. **A date with a time has no zone.** `DateTime` is ISO 8601 without an offset (`2027-01-14T09:30`). The
   host says in words whose clock it is, and converts.
6. **A long list asks for more once.** `VirtualList` builds the rows in sight. Within 20 rows of the end
   it asks the host, once for each number of rows it has. How the host gets more is not its business.

Every control works from the keyboard, the dock area too: a menu in each group moves, floats and closes a
panel without a drag.

## Alternatives

- **Markdown for rich text.** Readable as it is stored, but it has no underline or colour, which imported
  notes use, and needs a parser and a writer of our own. Rune already reads and writes HTML.
- **A rich text value type in the model.** Clearer, but it changes the core, every codec and store and DAF
  for something a hint says as well.
- **Keep the plain text beside the formatted.** Easier to search, but two copies can disagree.
- **Let the dock area save itself.** Then a component would know about files; ADR-033 keeps that with the host.

## Consequences, risks, compatibility

- Additive in the unpublished Rune client. No new dependency, wire contract or change to the published
  crates. Rune stays at `c8424ac`.
- Existing screens change in one way: a field with the RichText hint is now shown and edited with its
  formatting. In a list, its words stand without it. A server or a report that shows the raw value now sees
  tags where a person used formatting; without formatting nothing changes.
- A pattern or a length in a hint counts the stored text with its tags.
- Not covered: pictures and tables in rich text, more than one window for the dock area, touch.

## Open for the owner

- **Paging.** `list_*` answers with everything. The List Report builds only the rows in sight, and 10,000
  entities work, but the server still sends them all. Paging needs a change to the operation contract.
- **Controls from the model.** The model's value types are Text and Integer, so Switch, NumericField and
  DateTimePicker can be used by a host but are never chosen for a generated form. That needs boolean,
  decimal, date and date-time in the core, the codecs, the stores and DAF.

## Acceptance and evidence

Local, in `clients/dionysus-ui-rune`: tests at the foot of each file in `src/components/` (`accordion.rs`,
`date_time_picker.rs`, `dock_area.rs`, `entity_card.rs`, `entity_tree.rs`, `filter_bar.rs`,
`multi_select.rs`, `rich_text.rs`, `search_field.rs`, `tabs.rs`, `virtual_list.rs`);
`rich_text_keeps_its_formatting` in `src/described_tests.rs` over HTTP;
`a_list_report_of_ten_thousand_builds_the_rows_in_sight` in `src/tests.rs`; gallery pages, pictures in
`evidence/components/` and references in `evidence/visual/`. A real screen reader, touch and a design review
are not checked.
