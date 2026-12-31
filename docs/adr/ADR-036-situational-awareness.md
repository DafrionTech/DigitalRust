# ADR-036: Situational Awareness template and its map

- **ID:** ADR-036
- **Date:** 2026-12-31
- **Last reviewed revision:** `d2f022f`
- **Owner/approver:** maintainer (approved 2026-12-31)
- **Decision status:** Adopted, owner approved 2026-12-31
- **Implementation status:** Implemented, not verified; no application uses it yet (see Acceptance)
- **Related:** ADR-014 (Rune client), ADR-020 (theme model), ADR-026 (published crate), ADR-033 (components), ADR-034 (unknown permission is not offered; every control answers a press); DUK §4, §8; checklist [#234](https://github.com/DafrionTech/DigitalRust/issues/234)

## Problem and constraints

DUK §4 names Situational Awareness as an optional template and §8 names MapCanvas, but neither says what
it shows and neither existed. Dionysus 1.0 gives an operator's map client as an example of a client and
asks that earlier data is never shown as current and carries its time (rule 4.3).

What it has to show was taken from the owner's public FreeTAKTeam applications: Reticulum Community Hub
(marker catalogue, events by severity, zones, camera sectors, groups when far out) and Reticulum Mobile
Emergency Management (who is live and who fell silent, a call for help with its trail). Both use MECP's
four severities. Neither has a map without the internet: their base maps are online.

Constraints: the pinned Rune revision stays; no new dependency; no map data or tile source without the
owner's word; no event wire, server call or permission decision in a view; no position of a real person
or device in an example; it is used outdoors, in gloves, at night and with the server out of reach.

## Options considered

1. A map library in a web view (MapLibre, as in the hub). Rejected: DUK §1 allows no web view.
2. A Rust map renderer (for example `galileo` or `maplibre-native`'s bindings). Rejected for now: a second
   renderer beside Rune or a C++ engine, and a new dependency tree, for a screen that must first work with
   no map at all.
   *Corrected 2026-12-31: this was the author's proposal, not the owner's wish. The owner decided that Galileo
   draws the real map, as #190 says, and a test shows that it shares Rune's GPU device (ADR-037).*
3. A picture of a map with marks on it. Rejected: no distance, no place and no date line.
4. **A small Web Mercator camera in the portable crate, drawn by Rune, with the ground given by the host
   as shapes, as pictures or not at all (chosen).** The projection and the grid are arithmetic. Real map
   data is a later choice that needs none of this changed.

## Decision

**What the screen shows,** in this order: who calls for help, where everyone is, how old each report is.

- *Needs help* stands on top of the panel: every item the host marks Mayday or Urgent, gravest first and
  then newest. No layer switch, search, group or selection hides a call, in the list or on the map.
- The map has the team (discs), events (diamonds), markers (squares), zones and what sensors see. Shape,
  symbol, word and colour each say it, so none is colour alone.
- Every report has an age. After the time the host sets it is *Silent*: hollow, dashed, with its age beside
  its name. After a second time it leaves the map and stays in the list; a call for help never leaves.
- With the server out of reach the screen says so across its width with the time of the picture; nothing
  counts as live, every mark is hollow, and "no calls" reads "none in the last picture".
- Someone without a position is counted and listed. A sensor's reach that was not measured is dashed and
  says so, and an old report draws no sector.
- Picking something shows its report, its place and what may be done. What is refused or not known to be
  allowed is not offered (ADR-034).

**How it is built.**

- `dionysus_visualization::map`: `Place`, `Camera` (512-point world, the levels MapLibre uses, date line
  included), scale bar, grid, tile addresses, and `BaseMap`, the ground as shapes with its credit.
- `dionysus_visualization::situation`: the host contract. The host gives a `Situation`: items and zones by
  stable id, each with severity, place, time of report and the times it turns old, and whether the server
  is in reach. The module orders, groups and places names. It judges nothing: how grave something is and
  how long a report holds are the host's numbers. Symbols are the hub's 21 marker ids.
- `dionysus_ui_rune::map_view` (MapCanvas) and `situation_view` (the template) draw them. The host holds the
  state, gives the time and does the actions. The view has no clock, server call or permission rule.
- The host gives a new `Situation` whenever it has one. How it arrives (polling, HTTP events, mesh) is not
  part of this decision.
- The ground is one of: shapes from the host; pictures from a function of the host, with their maker's
  credit always on the map; or a grid with coordinates. The framework fetches and ships no map data.
- Everything pressed is at least 44 points (`Size::Touch`, new in the components). Under 860 points of
  width the panel goes below the map.

## Consequences, risks, compatibility

- Additive. New public interface for review: the two modules above in the published crate, which become a
  semver commitment with its next release (ADR-026); in the unpublished Rune client `map_view`,
  `situation_view` and `components::Size::Touch`. No existing screen, wire contract or controller changes.
- Generated applications do not get the template: no DAF model says yet which type is a person, a position
  or an event. That mapping belongs to the description and the cartridge (ADR-019) and is not decided here.
- Safety is drawn green, as MECP and the hub do. Green beside "Tree across the road" can be read as "all is
  well"; its word stands with it everywhere.
- Web Mercator does not reach the poles (85°), and distances in the scale bar hold for the middle of the map.
- Not covered: drawing, moving or editing markers and zones, following a person, a heading-up map, tracks
  over time, elevation, MGRS or other grids, MIL-STD-2525 symbols, alarm sounds.

## Acceptance and evidence

Local, in `clients/dionysus-ui-rune`: unit tests in `map.rs` and `situation.rs` (projection, date line,
clipping, order, ages, groups, names, 2,000 items); behaviour tests in `map_view.rs` and
`situation_view/tests.rs` (no switch hides a call, lost link, permissions, keyboard, narrow window, target
sizes, long lists); the gallery `dionysus-situation-gallery`; pictures in `evidence/situation/` and references in
`evidence/visual/situation-*.png`. All people, places and devices in them are invented.

Building and laying out one frame while the map zooms took 2 ms for the exercise, 10 ms with 400 more
people and 28 ms with 2,000 (median of 120 frames, release build, headless, cloud machine, without the
drawing itself). Past some hundred people on the map it will not hold 60 frames a second.

Not verified: a real server or live data; a real base map in either form; frame times in a window; touch,
gloves and sunlight on a device; a real screen reader; a design review; use by an operator.

## Owner decisions

1. This template, its contract and its rules: approved 2026-12-31.
2. Open: the real base map. Recommended: the offline packs planned for Reticulum Mobile (PMTiles made with
   Protomaps from OpenStreetMap, ODbL, credit shown), so one pack serves phone and desktop. It needs a
   reader, thus a dependency and an ADR of its own. Until then a host can give its own pictures or shapes.
   Answered 2026-12-31: Galileo draws it. [ADR-037](ADR-037-base-map.md) holds the details, approved by the owner the same day.

## Change history

- 2026-12-31: Proposed, with the two modules, the two Rune views, the gallery and the evidence.
- 2026-12-31: Owner approved the ADR. Decision status Adopted; implementation status unchanged. Owner decision 2, the real base map, is still open.
- 2026-12-31: Option 2 corrected: the owner decided for Galileo as the renderer of the real map (ADR-037). The camera, the contract, the rules and the template here are unchanged.
