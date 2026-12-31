# ADR-033: Agent and application components in the Rune client, rebuilt from affectUI

- **ID:** ADR-033
- **Date:** 2026-12-31
- **Last reviewed revision:** `b2142cd`
- **Owner/approver:** maintainer (approved 2026-12-31)
- **Decision status:** Adopted, owner approved 2026-12-31
- **Implementation status:** Implemented, not verified (see Acceptance)
- **Related:** ADR-014 (Rune client), ADR-020 (theme model and floorplans); DUK §3, §5

## Problem and constraints

Dionysus has forms, lists, diagrams and a shell, but nothing for what an AI agent does: a tool call, a
running thought, a decision waiting for a person, a draft to send. It also lacks a set of small
components a host can use outside the floorplans. On 2026-12-31 the owner asked for affectUI's
components to be reproduced in Dionysus. affectUI is a public React library, MIT licensed.

Constraints: colours, radii and type stay in `dionysus-theme`; no new dependency; the pinned Rune
revision stays; no wire contract, controller or portable crate changes; the §5 contrast floors hold.

## Options considered

1. Embed the React components in a web view. Rejected: a second renderer beside Rune (ADR-014), a
   browser engine in a native client, and a second place for colours.
2. A new crate for them. Rejected for now: they need `Skin`, which lives in the Rune client, and no
   other crate would use them. They can move out later without changing how they are called.
3. Only use rune-kit's components. Rejected as the whole answer: it has the controls, not the agent
   components. Where it has the control it is used, not rebuilt.
4. **A `components` module in the Rune client, drawn through `Skin` on rune-kit (chosen).**

## Decision

- `dionysus_ui_rune::components` holds one file per item. A component is a builder that ends in
  `build(k)`; one that remembers something keeps it in a plain state struct the host owns. State that
  changes with time has `poll(now, tx)`. A component reads no clock, calls no server and decides
  nothing: an answer, a retry or an edit is handed to the host.
- States, keys, timings and icon drawings follow the original; the look comes from the theme. Both of
  affectUI's looks are kept as `Style::Clean` (default) and `Style::Tray`.
- `components::colorizer` colours JSON and shell text in tool calls. The alternative, rune-kit's
  highlighter, is a feature that brings more dependencies than two small grammars need.
- affectUI's notice ships beside the code. No third-party logo or brand name is brought over, and
  drawings from icon sets with their own licence are redrawn.
- affectUI's Pro items are not in its public repository and are out of scope.
- `clients/dionysus-ui-rune/COMPONENTS.md` maps every item to its file, what it is built on and what
  differs. It is the maintained mapping DUK §3 asks for, for these components.

## Consequences, risks, compatibility

- Additive: no existing screen, wire contract or controller changes. The one change of an existing
  part is that the client's date fields share the date picker's key movement and gain four keys.
- New public interface of the unpublished Rune client, for review: the `components` module.
- affectUI moves on; this follows revision `c4ca5e1f` and is not synchronised with it.
- Rune has no blur on an entering element, no larger control size for touch and no right-to-left key
  handling of its own, so those parts of the original are missing.

## Acceptance and evidence

Local, in `clients/dionysus-ui-rune`: behaviour tests at the foot of each component's file (pointer,
keyboard, timing, empty and long content), a contrast test of text on soft grounds in every theme, the
gallery `dionysus-components-gallery`, pictures of every item in `evidence/components/`, and one
regression reference per item in `evidence/visual/component-*-light.png`. Not verified: a real screen
reader, a design review, touch devices, use in a product.

## Change history

- 2026-12-31: Proposed, with the module and its first 13 items.
- 2026-12-31: The 16 controls (buttons, choices, fields, date, time and colour pickers), 29 of 75 items. The client's own date fields take their key movement from the new date picker, so they also move by Home, End and Shift with Page Up or Down.
- 2026-12-31: The 22 display items and overlays (cards, code, menus, dialogs, popovers, tree, panes), 51 of 75 items. Scroll area and spinner need no component of their own.
- 2026-12-31: The 2 blocks, 4 motion items and 18 illustrations, 75 of 75 items. The region map's outlines are Natural Earth's, public domain; its China and India maps are left out (see the item map).
- 2026-12-31: Owner approved the ADR. Decision status Adopted; implementation status unchanged: implemented, not verified.
