# ADR-037: The real base map: offline OpenStreetMap packs drawn by Rune

- **ID:** ADR-037
- **Date:** 2026-12-31
- **Last reviewed revision:** `438af68`
- **Owner/approver:** maintainer (approval pending)
- **Decision status:** Proposed
- **Implementation status:** Not started; this ADR adds no code and no dependency
- **Requirement:** DUK §1 (Rust-native, no web view or C++ engine), §8 (MapCanvas), DUK-01, DUK-02, DUK-12; [#190](https://github.com/DafrionTech/DigitalRust/issues/190) MAP-01
- **Related:** ADR-036 (answers its owner decision 2), ADR-014 (Rune client), ADR-026 (published crate); checklist [#234](https://github.com/DafrionTech/DigitalRust/issues/234), [#158](https://github.com/DafrionTech/DigitalRust/issues/158) (benchmarks), [#159](https://github.com/DafrionTech/DigitalRust/issues/159) (licensing)

## Problem and constraints

MapCanvas has a camera, a grid and places for a ground, but no real map. Two records disagree on how to
get one: #190 selects Galileo as the renderer, ADR-036 sets it aside for now.

The map must work with no network, on the pinned Rune revision `c8424ac`, in Rust, and follow the theme
at night and in sunlight. A person must never read "we have no map here" as "there is nothing here".

## Options considered

**Map data**

1. **Protomaps' basemap of OpenStreetMap, cut into one PMTiles file for each region (chosen).** Vector
   tiles, so one pack serves every theme. Built daily; the planet is about 120 GB at levels 0 to 15, and
   `pmtiles extract` cuts a region out of it ([downloads](https://docs.protomaps.com/basemaps/downloads)).
   Reticulum Mobile's [plan for its #243](https://github.com/FreeTAKTeam/reticulum_mobile_emergency_management/blob/1410f21/docs/plans/offline-vector-maps-243.md)
   chooses the same, so one pack can serve phone and desktop. It is a plan: at `1410f21` that
   application has no code for packs and its base maps are online.
2. The same data as MBTiles. Rejected as the format: it needs SQLite in the client. `pmtiles convert`
   turns such a file into PMTiles.
3. Picture tiles. Rejected as the main form: larger, one look for each theme, blurred between levels.
   The host can already give them (ADR-036).
4. OpenFreeMap. Rejected: whole-planet files only, and its tile service limits downloads for offline
   use (both from Reticulum Mobile's plan, not checked again here).
5. Satellite pictures. Not decided here: the provider's terms decide whether they may be kept offline.

**Drawing**

1. **Rune draws the tiles (chosen).** The pinned revision has what a map needs: `Area`, a filled outline
   with holes that is triangulated once and then "redraws (pans, zooms, repaints) without triangulating
   again", and `Shape::view_box`, which stretches a tile's own units to its place on screen. No second
   renderer, one text engine, one theme, and marks and ground move in the same frame.
2. Galileo (#190). Its release, 0.2.1 of 2025-07-11, needs wgpu 24, and Rune has wgpu 30. Its main branch
   moved to wgpu 30 (last commit 2026-11-06), unreleased. It could then draw into Rune's device through
   Rune's `Compositor`, which takes over every frame of the window; nobody has tried. It has no PMTiles
   reader, its readme calls touch "WIP" and basic styling is still on its roadmap. It brings lyon,
   nalgebra, geozero, font-kit, reqwest and a multi-threaded Tokio with it. It is alive and may fit later.
3. MapLibre Native (`maplibre_native` 0.10.0). Rejected: a C++ engine (DUK §1, DUK-02).
4. Walkers 0.68.0. Rejected: made for egui. Its optional features read PMTiles and draw vector tiles in a Rust UI toolkit,
   the same approach as here.
5. `maplibre` in Rust. Rejected: last release 0.0.3, February 2023.

**Reading a pack**

1. **The `pmtiles` crate without its features, and a small decoder of our own for the tiles (chosen).**
2. `pmtiles` with `fast-mvt` 0.8.1 (four new crates: itself, `geo-types`, `buffa`, `usize_cast`) or
   `mvt-reader` 2.5.0 (seven, with `prost` and its macros). Sound, and the second choice. The tile format
   is four messages and has stayed at version 2.1 since 2016; the decoder written in Python for the
   figures below took about 40 lines.
3. Our own reader for the archive too. Rejected: its directories, compression and hostile files are
   what the crate already tests and fuzzes.

## Decision

1. **Data.** Region packs in PMTiles version 3, vector tiles, Protomaps basemap schema 4, levels 0 to 15
   or fewer. Another schema is refused by name, not drawn wrongly.
2. **Drawing.** Rune, through MapCanvas. ADR-036 holds; Galileo stays the named fallback if the frame
   budget below cannot be met. Issue #190 needs its architecture section reworded (text below).
3. **A new crate, `dionysus-map-pack`,** in the client workspace, not published, with no renderer in it. It
   opens a file, says what it is (area, levels, date where the metadata has one, credit) and answers a
   `Tile` with its ground. It blocks, so the host calls it off the UI thread. It never opens a socket.
   Reticulum Mobile weighs a Rust reader with the same `pmtiles` crate and could share it later.
4. **A third form of ground.** `dionysus_visualization::map` gets a tile of ground in tile units: areas with
   holes, lines and names, each with its `Ground`. `BaseMap` stays for small maps: it holds degrees and
   outlines without holes. MapCanvas gets a function of the host's that answers with such a tile, as
   `tiles` does for pictures. Both are additive, and the first is in the published crate (ADR-026).
5. **What is drawn,** chosen by level and kind before triangulation: sea, land, woods, built areas, water,
   roads by class, tracks, borders and names. Buildings from level 15 on. Points of interest are left
   out: "nearest hospital" needs a searchable list, not a picture.
6. **No map is said, never implied.** Today MapCanvas fills its background with the colour of water, so a
   place without a map looks like open sea. That changes with this decision:

   | Where | What is shown |
   |---|---|
   | No pack | Neutral ground, grid and coordinates, "No map on this device" |
   | Outside every pack | The same, with "No map here"; the pack's edge is a line |
   | Closer in than the pack goes | Its deepest tiles, larger, as `Camera::tiles` does now |
   | A tile not read yet | The coarser one it lies in, or neutral ground |
   | A damaged pack or another schema | Refused with its name and reason; other packs go on |

   Marks, calls for help and the grid never wait for a map.
7. **How packs reach a device.** A person with internet access makes one with `pmtiles extract` from a dated
   build, or gets it from the team. The user picks the file (USB stick, local network share, download)
   and the application copies it to its data folder, checks it and lists its area, date and size, with
   a way to remove it. The first version has no catalogue, no download and no transfer over Reticulum.
   The framework ships no pack; an application may bundle a small world overview.
8. **Storage.** The file is read in place, piece by piece, and never unpacked. Memory holds the tiles on
   screen and a bounded number around them. Packs are public data and not encrypted; which packs a
   device carries does show where a team works, so removing one deletes the file.
9. **Credit and licence.** "© OpenStreetMap contributors" stays on the map, readable, and leads to a page with
   openstreetmap.org/copyright, the ODbL and Protomaps. Where woods and fields come from the landcover
   layer (levels 0 to 7), the credit adds "© ESA WorldCover project / Contains modified Copernicus Sentinel
   data (2020) processed by ESA WorldCover consortium" (CC BY 4.0). Protomaps calls a pack a Produced Work;
   OSMF's FAQ says the same is "likely" for a tile service and is silent on vector tiles. So whoever
   passes a pack on adds the ODbL notice, the build's date and the command that made it. This is a
   reading of public pages, not legal advice; #159 keeps the review.

## The dependency

| | `pmtiles` |
|---|---|
| Version | 0.28.1, 2026-11-13; `default-features = false` |
| Licence | MIT or Apache-2.0, compatible with EPL-2.0 |
| New crates in the client's lockfile | three: `pmtiles`, `fast_hilbert` 2.1.0 (MIT), `integer-encoding` 4.1.0 (MIT). `bytes`, `flate2`, `zlib-rs` and `thiserror` 2 are there already |
| Native code, async runtime, network | none in this configuration: `PmTilesReader` reads files or bytes synchronously |
| Minimum Rust | 1.88, the same as `dionysus-visualization`; the portable core (1.85) does not get it |
| Size | 113 kB package; effect on the built client not measured |
| Maintenance | Stadia Maps; 47 releases, last commit 2026-11-16, fuzzed in its CI, 298,000 downloads in 90 days |
| Fit with Rune `c8424ac` | no shared type and no change to Rune or its patches; not built here |

Read on 2026-12-31 at crates.io and in the repositories of [pmtiles-rs](https://github.com/stadiamaps/pmtiles-rs),
[Galileo](https://github.com/galileo-map/galileo) and Rune at `c8424ac`.

## Consequences, risks, compatibility

- **The main risk is drawing speed.** Rune sends each triangle and each piece of line as 128 bytes, every
  frame. Counted in a real pack, Florence, in an older schema (the test file
  `protomaps(vector)ODbL_firenze.pmtiles` of pmtiles-rs), for 4 × 3 tiles, the most that a window
  of 1440 × 900 points touches at a whole level (triangles are a lower estimate, lines count once):

  | Level | All pieces | Without buildings |
  |---|---|---|
  | 12 | 61,500 (7.9 MB a frame) | 52,100 (6.7 MB) |
  | 13 | 121,800 (15.6 MB) | 70,000 (9.0 MB) |
  | 14 | 361,000 (46.2 MB) | 132,400 (17.0 MB) |

  A dense city cannot be drawn as it comes. Hence rule 5, lines simplified to half a point, and a budget
  for each tile. Whether that is enough is only known once it is built, so the first step of the work is
  that measurement.
- If it is not enough, in this order: tiles drawn once to pictures off the UI thread and shown through the
  existing `tiles` (names stay live; some blur between levels), then Galileo. Either comes back here.
- Size: the Florence pack, about 14 × 12 km to level 14, is 3.9 MB. Each further level about doubles a pack.
- Someone has to make packs and renew them. Protomaps keeps daily builds for a week and asks not to be
  hotlinked, so a build used for packs is copied to our own storage.
- A pack is as old as its date. The map shows roads as they were, not whether they are open.
- The new ground and the crate are interfaces for review. No wire contract, server or generated
  application changes. Existing `BaseMap` and `tiles` hosts keep working, except for the neutral background.

## Acceptance: what ticks MapCanvas in #234

The #234 line holds two things. Proposed: split it into "MapCanvas: a real base map (ADR-037)" and "Drawing,
editing and exchange on the map (#190)". The first is ticked when all of this is merged:

1. Measured first, on a named laptop, in a window, with a dense city pack and 200 people on the map:
   panning and zooming at levels 8, 12, 14 and 16 stay within 16.7 ms for 95 of 100 frames.
2. A schema 4 pack is drawn with the network off, in light, dark and sunlight themes, with reference pictures.
3. Every row of the table in decision 6 has a test and a picture, and none of them looks like sea.
4. Damaged, cut and hostile packs end in a refusal: no panic, no unbounded memory.
5. The credit is on the map at every size, down to a phone's width.
6. It runs on Linux and Windows. Android is not needed for the tick and stays marked as not verified.

**Not verified by this ADR:** any of the above. In particular frame times, memory, the size of a schema 4 pack
(Protomaps' server is not reachable from the machine this was written on, so none was read), the build
with `pmtiles` added, Windows and Android, and whether one pack really serves both applications. Reticulum Mobile's plan
was read; the discussion under its #243 was not (GitHub's page could not be fetched), so a later decision
there may be missing.

## Owner decisions

1. Approve the data and format, Rune as the renderer, the `pmtiles` dependency and the two new interfaces.
2. A tile decoder of our own (recommended) or `fast-mvt`.
3. Reword #190. Proposed text for its "Architecture decision" section:

   > **The base map is drawn by Rune from offline PMTiles packs of OpenStreetMap (ADR-037).** Galileo is the
   > fallback: it is reconsidered if ADR-037's frame budget cannot be met, once it has a release on
   > Rune's wgpu version. MapLibre GL JS stays the functional and performance baseline for REM and RCH,
   > not a dependency.

   With it, the title drops "with Galileo", "Implement a Galileo adapter" becomes "Implement the pack reader
   and MapCanvas's ground tiles", and the acceptance line "Native reusable Galileo map" becomes "Native
   reusable map". Raster packs move from the first increment to a later one. Everything else in #190,
   such as editing, live features and exchange formats, stays open and is not decided here.
4. Later, not needed to start: which regions first, and where packs are kept.

## Change history

- 2026-12-31: Proposed at the owner's request ("Draft the map ADR"). Documents only.
