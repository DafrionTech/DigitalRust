# ADR-034: Immediate feedback in the Rune client: undo, presses and commands

- **ID:** ADR-034
- **Date:** 2026-12-31
- **Last reviewed revision:** `d2f022f`
- **Owner/approver:** maintainer (approved 2026-12-31)
- **Decision status:** Adopted, owner approved 2026-12-31
- **Implementation status:** Implemented as components, not verified; no Dionysus screen uses the toast or the palette yet (see Acceptance)
- **Related:** ADR-014 (Rune client), ADR-020 (theme model and floorplans), ADR-033 (components); DUK §3, §5

## Problem and constraints

On 2026-12-31 the owner gave three design cards for Dionysus: undo in place of a question, a press
that shows within a tenth of a second, and a command palette. DUK §3 names Toast and CommandPalette,
but neither existed. A press existed, but in lit themes, the default one among them, its colour was
fainter than the hover's, so a press under the pointer showed nothing. A form's Save button went grey
while it sent.

Constraints: no new dependency; the pinned Rune revision stays; no wire contract or portable crate
changes; a component decides nothing and keeps no data (ADR-033).

## Options considered

1. rune-kit's `Toast` as it is. Rejected: it has a fixed width, its actions on a row of their own and
   no sign of the time left. Its `ToastStack`, which keeps the toasts and their time, is used.
2. The toast deletes when it goes. Rejected: closing the application or a fault in those five seconds
   would decide what happens to data. The toast only tells and asks.
3. The palette reads permissions itself. Rejected: the host already has the access filter, and the
   server checks each action.
4. **Three small parts in `components`, on rune-kit's stack, list and search (chosen).**

## Decision

- **Undo, not a question.** What can be taken back is done at once, with `Toast::undo` for 5 seconds.
  The host hides the item and marks it deleted with the time; it removes nothing, so an undo brings
  back attachments and links too. The toast's end does nothing. The host erases what has been marked
  for 30 days. What cannot be taken back still asks, with `Dialog::confirm` and `danger`, and has no
  toast.
- **Every control answers a press while it is held,** by a change of colour that is on its way within
  a tenth of a second, also under reduced motion. A test presses every control of the client's scenes
  and of the gallery.
- **What saves or sends takes one press.** `Busy` ignores more until the work has ended, shows a
  spinner and "Saving" after one second, and lets the person press again after a failure. The button
  keeps the focus. The client's forms do this now.
- **Command palette.** ⌘K or Ctrl K opens it. The host gives the commands with their keys; one that is
  not allowed, or whose permission is unknown, is neither listed nor reached by its keys. A command
  that cannot be undone asks first. At most 50 answers are drawn, with the number of the rest.

## Consequences, risks, compatibility

- Existing screens: presses are stronger in lit themes; Save and Create stay as they are while they
  send, and turn a spinner after a second instead of going grey at once; a dialog's confirm button
  does the same.
- New public interface of the unpublished Rune client, for review: `components::{busy, toast,
  command_palette}`, `Button::works`, `Skin::held`, `State::sending`.
- The mark, the undo and the erasure after 30 days need server operations that no DigitalRust
  contract has. ADR-035 adds them; where a server has none, the client's own Delete keeps asking first.
- Not covered: the rows of rune-kit's popup list, which the palette uses, are lit under the pointer and
  do not show the press; rune-kit's tree rows and the elements of a drawn diagram change when a press ends, not
  before; the email draft shows "Sending" at once.

## Acceptance and evidence

Local, in `clients/dionysus-ui-rune`: tests at the foot of `busy.rs`, `button.rs`, `toast.rs` and
`command_palette.rs`; `every_control_changes_colour_while_it_is_pressed` in the client and in the
gallery; `a_form_is_sent_once_and_its_button_says_it_is_busy`; gallery pages `toast`,
`command-palette` and `button`; pictures in `evidence/components/` and `evidence/visual/`. Not
verified: a real screen reader, touch devices, macOS and Windows, use in a product.

## Owner decisions

1. The four rules above as Dionysus's behaviour: approved 2026-12-31.
2. The client itself gets the palette, and deletes that are marked and undone: approved 2026-12-31 with
   [ADR-035](ADR-035-client-permissions-updates-and-undo.md), which holds the decision.

## Change history

- 2026-12-31: Proposed, with the components and the client's forms.
- 2026-12-31: Owner approved the ADR and its four rules. Decision status Adopted; implementation status unchanged. Owner decision 2 is still open.
- 2026-12-31: The client uses the toast and the palette (ADR-035). The four rules are unchanged.
- 2026-12-31: Owner decision 2 approved with ADR-035.
