# ADR-020: The Dionysus client follows the Dafrion design: theme model, shell and floorplans

- **ID:** ADR-020
- **Date:** 2026-12-01
- **Last reviewed revision:** `b98cede`, branch `feat/dionysus-generated-client` (uncommitted work)
- **Owner/approver:** maintainer (approval pending)
- **Decision status:** Proposed
- **Implementation status:** Partial (see Acceptance)
- **Related:** ADR-014 (Rune client, `dionysus-theme`), ADR-019 (described client); DUK §3, §4, §5; issue [#36](https://github.com/FreeTAKTeam/DigitalRust/issues/36)

## Problem and constraints

The owner's reference design (the "Dionysus UI Kit — Component Designs" boards, default theme Dafrion) draws an application shell (top bar, sidebar with one entry per type and its count, breadcrumb, status bar) and three floorplans (List Report, Object Page, Edit Form). The client drew a header row of one button per type, captions beside boxed values, and rune-kit's default sizes. Its theme model had one radius, one border and one surface, and no type scale.

Constraints: no change of behaviour, wire contract or controller; renderer-independent tokens stay in `dionysus-theme`; no new dependency; the §5 contrast floors stay enforced.

## Options considered

1. Keep the look and adjust colours only. Rejected: the difference is in layout and type, not colour.
2. A second renderer or a design-specific crate. Rejected: duplicates the Rune renderer (ADR-014).
3. **Extend the theme model and restyle the one renderer (chosen).**

## Decision

- `dionysus-theme`: `Palette` gains `ground`, `chrome`, `raised`, `divider` and `link`; `Geometry` gains `field_radius`, `card_radius` and `dialog_radius` (`radius` stays the controls'); a shared `TYPE` scale (`TypeStep`: size, weight, tracking in em, uppercase), `SPACING`, `TOUCH_TARGET` and `Density::row_height` (40/32). Dafrion takes the design's values. Two deviations: the field border `#4B5563` is below the 3:1 control-edge floor, so `border` is `#6B7280`; the translucent selection is given solid (`#2A2A49`). Other themes take ThemeSwitch's bars, fields and rules; Yara takes yara.css's, its field fill equal to its ground.
- `render.rs`: the shell and floorplans of the boards; fields, selects and secondary buttons on `raised` (rune-kit's `bg_base` and `bg_button_neutral`; diagrams and galleries paint on `c.page`, still the surface); rune-kit metrics for buttons (32–44 pt), fields (40 pt, field radius, 2 pt ring 2 pt out), text areas, select rows and dialogs.
- Depth (2026-12-07): `Look::depth()` gives a `Depth` (`Flat`, `Shadow`, `Glow`): Dafrion dark is `Glow`, Dafrion light `Shadow`, every other theme `Flat`. It adds no colour; the treatment derives from the palette (accent and black or white at low alpha). `render.rs`: `Skin::lit` (a top-lit fill and a soft drop shadow; selected, an accent halo, or a deeper shadow on a light ground), `Skin::card` (`lit` plus, under the pointer or focus, an accent edge and halo, or a lift on light, fading in over the control motion), `Skin::field` (a dot every 24 pt of the drawing, panning and zooming with its viewport, 16 to 48 pt apart on screen, and, on dark, a radial accent glow), `Skin::active` (a kit whose segmented pill is the selection, edged and written in the accent), `Skin::listed` (a kit whose List active row, the selected one, is on the selection with an accent check) and `Skin::lit_chrome` (a host's side columns and bars: a faint sheen, on dark an accent hairline at the edge facing the canvas, a soft shadow cast toward it). Each halo has a tight layer as well as the wide one, so it reads on a box drawn at 25 % zoom; a selected card keeps its accent edge under the pointer. `kit()` sets the hover overlay to the accent at low alpha with eased hover curves. The model diagram's and ArchitectureCanvas's nodes are cards and their canvases fields; a class box's name compartment is banded in the accent; panels are lit; the current sidebar entry is written in the accent. Rune has gradients (linear, radial) but no hover shadow, so the hover halo is an opaque copy of the card under its children, shown by a hover group.
- `AppDescription`: `Hint::label` (the name people read; else the identifier in words) and `columns` (a type's List Report columns). The accessible name of every input stays the attribute's own name.
- `digitalrust-client-runtime`: `Client::navigation()` (read-only) for the breadcrumb.

## Fonts

Inter is already bundled by Rune (Regular, Medium, SemiBold, `crates/rune/assets`), so the interface is set in Inter with no new file. Weight 700 has no face and is drawn with the nearest one. JetBrains Mono is not bundled; code would use Rune's mono slot. No font file is added; bundling Inter Bold and JetBrains Mono (both SIL OFL 1.1) needs this ADR's approval and a licence record.

## Consequences, risks, compatibility

- Wire contracts, controllers and key tables unchanged. Accessible names unchanged; visible captions are words (`directorName` → "Director name"); some actions show shorter visible text inside their accessible name ("Change…" in "Change releaseDate").
- Every Filmology reference screenshot and the ten gallery references changed and were re-blessed (taller buttons, Dafrion palette).
- Element paths changed (`shell/frame/nav/type-<Type>`, `shell/frame/main/...`): click scripts and `evidence/keyboard*.json` Tab counts need updating.
- The Edit Form has no Read-only panel, unlike the MovieEdit board: by the owner's rule read-only values are not part of a form (ADR-019); they stay on the Object Page. The validation summary follows the board ("N problems before this can be sent", one entry per field). The DatePicker's calendar sheet icon is drawn from boxes, not an icon font.
- Visible type names in sentences are the type's name in words (`PosterPrimary` → "New poster primary").
- Not drawn: icons, poster images, search/filter bars (no find operation), avatars, capsule buttons (Aurora), a responsive sidebar below about 600 pt (the narrow layout keeps a 220 pt sidebar).

## Acceptance and evidence

Local `cargo test` in `clients/dionysus-ui-rune`: theme tests `dafrion_is_the_designs_tokens`, `surface_levels_keep_text_and_edges_readable`; `the_shell_lists_every_type_and_follows_the_navigation`, `identifiers_read_as_words`; the existing tests unchanged; `tests/visual.rs` re-blessed. Screenshots of the generated Filmology client against its server: outside the repository (see the slice report). Not verified: design review, screen reader, narrow and touch layouts.

## Change history

- 2026-12-01: Proposed with its first implementation.
- 2026-12-01: Edit Form without the Read-only panel; `dafrion-dark-aggregation.png` re-blessed.
- 2026-12-01: The sidebar ends with the Settings entry of ADR-021 (proposed); every shell reference screenshot re-blessed. The theme options' miniatures follow the ThemeSwitch board; the boards draw no Settings page.
- 2026-12-07: Depth (desktop's glow, gradients and accent active state) for Dafrion; other themes unchanged. Dafrion reference screenshots re-blessed.
- 2026-12-07: Depth polish: the halo reads at low zoom, the canvas dots move with the drawing, a hovered selected card keeps its edge, List selection and host chrome lit (`Skin::listed`, `Skin::lit_chrome`; `Skin::field` takes the viewport). Dafrion dark reference screenshots re-blessed.
