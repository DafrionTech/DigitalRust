# ADR-037: The real base map: Galileo draws offline OpenStreetMap packs inside Rune

- **ID:** ADR-037
- **Date:** 2026-12-31
- **Last reviewed revision:** `438af68`
- **Owner/approver:** maintainer
- **Decision status:** Adopted, owner approved 2026-12-31. Galileo as the renderer and a dark and a light map in
  Dionysus's theme colours are the owner's own decisions; the rest was proposed here and approved the same day
- **Implementation status:** Implemented on Linux, not verified. `dionysus-map-pack`, `dionysus-map-galileo`, packs as
  the ground of MapCanvas and Situational Awareness behind the client's `map` feature, decision 6's states, the
  credit, the packs folder and the Maps section of the settings page (see Implementation notes). Not verified:
  Windows, macOS, Android, a person adding a map in a real window; real map drawing is checked by eye only
- **Requirement:** DUK §1 (Rust-native, no web view or C++ engine), §8 (MapCanvas), DUK-01, DUK-02, DUK-12; [#190](https://github.com/DafrionTech/DigitalRust/issues/190) MAP-01
- **Related:** ADR-036 (answers its owner decision 2 and corrects its option 2), ADR-014 (Rune client), ADR-026 (published crate); checklist [#234](https://github.com/DafrionTech/DigitalRust/issues/234), [#158](https://github.com/DafrionTech/DigitalRust/issues/158) (benchmarks), [#159](https://github.com/DafrionTech/DigitalRust/issues/159) (licensing)

## Problem and constraints

MapCanvas has a camera, a grid and places for a ground, but no real map. #190 selects Galileo to draw it.
Galileo's release 0.2.1 (2025-07-11) needs wgpu 24, and the Rune revision this product keeps, `c8424ac`, has
wgpu 30. Two wgpu versions cannot share a GPU device, so the release cannot draw into a Rune window.

The map must also work with no network, follow the theme at night and in sunlight, and never let a person
read "we have no map here" as "there is nothing here".

## Options considered

**Bringing Galileo and Rune together**

| Route | Finding |
|---|---|
| **1. A pinned commit of Galileo's main branch, drawing into a texture on Rune's own device, shown in one of Rune's effect slots (chosen)** | Main moved to wgpu 30 by itself. Cargo settles on one wgpu, 30.0.2, with Rune's patches. `WgpuRenderer::new_with_device_and_texture` takes a device it did not make, and `El::effect` keeps the map's place among Rune's elements. Works, see Evidence |
| 2. Galileo's surface renderer on the window | Rejected: Rune owns the window's surface, and one of the two would paint over the other |
| 3. Galileo on a device of its own, handed over as a shared texture (`NativeSurface`) | Rejected: one importer for each operating system and a copy on Linux and Windows, to solve what route 1 does not have |
| 4. Galileo to a picture in memory, shown as `El::pixels` | Kept as the fallback for a machine where route 1 fails: portable, but every frame crosses from the GPU and back |
| 5. Release 0.2.1 patched to wgpu 30 | Rejected: it repeats what main already did, and we would own the patch |

**Map data**

1. **Protomaps' basemap of OpenStreetMap, cut into one PMTiles file for each region (chosen).** Vector
   tiles, so one pack serves every theme. Built daily; the planet is about 120 GB at levels 0 to 15, and
   `pmtiles extract` cuts a region out of it ([downloads](https://docs.protomaps.com/basemaps/downloads)).
   Reticulum Mobile's [plan for its #243](https://github.com/FreeTAKTeam/reticulum_mobile_emergency_management/blob/1410f21/docs/plans/offline-vector-maps-243.md)
   chooses the same, so one pack can serve phone and desktop. It is a plan: at `1410f21` that
   application has no code for packs and its base maps are online.
2. MBTiles. Rejected as the format: it needs SQLite in the client. `pmtiles convert` turns such a file
   into PMTiles.
3. Picture tiles. Not first: larger, and one look for each theme. Galileo and the host can both give them.
4. Galileo's own offline mode. Not enough: it replays tiles it once downloaded from a server.

**Drawing the map with Rune's own shapes** was this ADR's first proposal, the author's and not the owner's.
The owner chose Galileo. It stays recorded as an alternative: `Area` and `view_box` in the pinned Rune can
draw a tile, but Rune sends each triangle and line piece as 128 bytes every frame. Central Florence at
level 14 has about 361,000 of them in a 1440 × 900 window, 46 MB a frame. Galileo keeps them on the GPU.

## Decision

1. **Galileo draws the ground,** pinned to `6bd45868da9ba97a4a117b491714a01f1a842da6` (main, 2026-11-06), with
   `default-features = false` and the features `wgpu`, `rustybuzz`, `image` and `fontconfig-dlopen`. Rune stays
   at `c8424ac`. When Galileo releases on wgpu 30, the pin moves to that release.
2. **Two new crates in the client workspace,** neither published:
   - `dionysus-map-pack` opens a pack, says what it is and answers a tile's bytes. No renderer, no socket.
   - `dionysus-map-galileo` is the adapter #190 asks for: Galileo's `VectorTileLoader` over packs, its style
     from the Dionysus theme, and Rune's `Compositor` that fills the slot.

   The Rune client uses them behind a cargo feature that is off by default, so an application without a
   map does not get the dependency.
3. **Who does what.** Dionysus's `Camera` decides where the map looks, and Galileo follows it; Galileo's own
   input handling is not used. Marks, names of people, calls for help, buttons and credit stay Rune
   elements over the ground, so ADR-036's touch sizes, keyboard and screen reader rules hold. Galileo
   draws again only when the camera, the tiles, the style or the size changed.
   No Galileo type appears in `dionysus-visualization` or in MapCanvas's interface.
4. **Data.** PMTiles version 3, vector tiles, Protomaps basemap schema 4, levels 0 to 15 or fewer. Another
   schema is refused by name, not drawn wrongly.
5. **What is drawn:** sea, land, woods, built areas, water, roads by class, tracks, borders and place names.
   Buildings close in. Points of interest are left out: "nearest hospital" needs a searchable list.
6. **No map is said, never implied.** Today MapCanvas fills its background with the colour of water, so a
   place without a map looks like open sea. That changes with this decision:

   | Where | What is shown |
   |---|---|
   | No pack | Neutral ground, grid and coordinates, "No map on this device" |
   | Outside every pack | The same, with "No map here" |
   | Closer in than the pack goes | Its deepest tiles, larger |
   | A tile not read yet | The coarser one it lies in, or neutral ground |
   | A damaged pack or another schema | Refused with its name and reason; other packs go on |

   Marks, calls for help and the grid never wait for a map.
7. **How packs reach a device.** A person with internet access makes one with `pmtiles extract` from a dated
   build, or gets it from the team. The user picks the file (USB stick, local network share, download)
   and the application copies it to its data folder, checks it and lists its area, date and size, with
   a way to remove it. The first version has no catalogue, no download and no transfer over Reticulum.
   The framework ships no pack; an application may bundle a small world overview.
8. **Storage.** The file is read in place, piece by piece, and never unpacked. Galileo bounds the tiles it
   keeps in memory. Packs are public data and not encrypted; which packs a device carries does show where
   a team works, so removing one deletes the file.
9. **Credit and licence.** "© OpenStreetMap contributors" stays on the map, readable, and leads to a page with
   openstreetmap.org/copyright, the ODbL and Protomaps. Where woods and fields come from the landcover
   layer (levels 0 to 7), the credit adds "© ESA WorldCover project / Contains modified Copernicus Sentinel
   data (2020) processed by ESA WorldCover consortium" (CC BY 4.0). Protomaps calls a pack a Produced Work;
   OSMF's FAQ says the same is "likely" for a tile service and is silent on vector tiles. So whoever
   passes a pack on adds the ODbL notice, the build's date and the command that made it. This is a
   reading of public pages, not legal advice; #159 keeps the review.
10. **A dark and a light map, in the theme's own colours.** The owner asked for both, "aligned with the 2 main
    themes of Dionysus", read here as Dafrion dark (the default) and Dafrion light. The adapter computes the map's
    colours from `Look` and its `Palette`, so there is no second list of colours to keep in step, one pack
    serves every look, and R3AKT, Enterprise Light, Aurora and Yara get their map by the same rule.

    | | Dafrion dark | Dafrion light | Made from |
    |---|---|---|---|
    | Land | `#162431` | `#eaebee` | ground, with some surface and muted (dark) or foreground (light) |
    | Water | `#24495c` | `#bfd5de` | accent where it is a blue, else pending (R3AKT's accent is green) |
    | Woods and parks | `#1e3e42` | `#cad8d4` | land and success |
    | Built areas | `#243341` | `#d2d5d9` | land and muted |
    | Roads, main roads | `#2d3c4a`, `#354454` | `#ffffff` | land and muted (dark), raised (light) |
    | Highways | `#3d4d5d` | `#c4c8ce` | land and muted |
    | No map here | `#03070d` | `#c7cacf` | ground, darkened: never the colour of water |

    - Colours are mixed in Oklab. Rune's `Color::mix` blends in linear light, which turns dark mixes grey.
    - Roads are neutral and told apart by width. Amber and red stay for marks, where they mean urgent and Mayday.
    - Names are Inter in the theme's text colour, with a thin edge in the ground's colour. The adapter multiplies
      their size by the screen's scale, which Galileo does for lines but not for names.
    - On every ground, names reach 4.5:1 (R3AKT 7:1) and the theme's mark colours aim for 3:1. A test holds this
      for every look, so a new theme cannot ship an unreadable map.

## What it adds

| | Galileo at the pinned commit | `pmtiles` |
|---|---|---|
| Version | 0.2.1 plus unreleased work | 0.28.1, `default-features = false` |
| Licence | MIT or Apache-2.0 | MIT or Apache-2.0 |
| The client's lockfile | 197 more entries on 509, for all platforms together | 3 more: itself, `fast_hilbert`, `integer-encoding` |
| Licences below it | MIT, Apache-2.0, BSD, Zlib and Unlicense; MPL-2.0 for `dwrote` (Windows) and `option-ext` | MIT |
| Native code | **FreeType, a C library,** through `font-kit` on Linux and Android; OpenSSL's C source on Android through `reqwest` | none |
| Network | `reqwest` is compiled in and not used | none |
| Maintenance | One main author; last commit 2026-11-06, last release July 2025, style types marked experimental | Stadia Maps; last commit 2026-11-16, fuzzed in its CI |

**The C code is the one conflict with our rules** (DUK-01 asks for a Rust-native audit with an exception list).
It is not needed: Galileo already has a second font source in Rust, `fontdb`, for the web, and an offline map
needs no HTTP. Approved: FreeType goes on the exception list for desktop now, and we offer Galileo two
small changes, `fontdb` on every platform and `reqwest` as an option. Android waits for both.

## Evidence

A test program outside the product, run on 2026-12-31 on Linux with Rust 1.100.1: Rune at `c8424ac`, Galileo at
the pinned commit, this repository's lockfile as the base, Dionysus's own `Camera`, and the tiles of
Florence from pmtiles-rs's test file `protomaps(vector)ODbL_firenze.pmtiles` (older schema, 3.9 MB).

| Question | Result |
|---|---|
| Do both build with one wgpu? | Yes, 30.0.2. Two feature settings are required: `fontconfig-dlopen`, because Rune loads fontconfig at run time and `font-kit` fails to compile otherwise, and `image`, without which Galileo's main does not compile |
| Does the map appear among Rune's elements? | Yes, in light and dark styles, clipped to its slot, with Rune's text, ring and panel over and beside it |
| Do Rune's marks and Galileo's ground agree? | Within one device pixel at levels 13.4 and 16.3 |
| And close in? | At level 19 the ground moves up to 3 points against the marks while panning, as Galileo places tiles in 32-bit numbers. That halves with each level out |
| Without a network? | Yes, run with the network cut off |
| Outside the pack? | Neutral ground, by the style's background |
| Dark and light from the theme? | Yes, all six looks drawn from the same tiles. Names on the least favourable ground: Dafrion dark 7.1:1, Dafrion light 8.7:1, R3AKT 9.1:1, the others 6.6:1 or more |
| Do marks stand out? | Accent, failure, warning and success reach 3.1:1 or more on every ground in five looks. In Yara, failure is 2.9:1 on highways. Border lines, one thin line each, are not counted |
| Galileo's own time for a frame, 1760 × 1400 device pixels, moving and zooming over central Florence | 1.5 ms of processor time (median), 1.8 ms at the 95th percentile |

**Not verified:** a window on a real screen, since the test ran headless, through the same compositor call that
a window uses. Speed on a real GPU: this machine has none, and its software renderer took 100 to 160 ms a
frame. Windows, macOS and Android. On macOS Rune's own Metal backend carries only the part of wgpu that Rune
uses, so the map likely needs `GpuBackend::Wgpu` there. Also not verified: `pmtiles` in this build (the tiles
were unpacked first), a schema 4 pack and its size, changing the theme while a map is open (each look was a
run of its own), the colours on a real screen at night or in sunlight, a lost GPU device, memory over hours, and one pack in
both applications. The discussion under Reticulum Mobile's #243 was not read, only its plan.

## Implementation notes (2027-01-01)

Order of work 2 and the start of 1 and 3, in `clients/dionysus-ui-rune/crates/`. Evidence, not certification.

- **`dionysus-map-pack`:** opens a pack and reads the header, metadata and root directory; a cut, damaged or
  hostile pack is refused by name. Limits, packed and unpacked: metadata 1 MiB, a directory 4 MiB, a tile 16 MiB,
  4 directory levels. `pmtiles`' own reader is not used, since it unpacks with no upper limit; its header,
  directory and tile-number types are. 13 tests, one against a real schema 4 pack (Nova Scotia, build
  20270101, basemap 4.15.2, 269 MB) when `DIONYSUS_TEST_PACK` names it. Lockfile: the three entries named above.
- **Owner decision 2027-01-01:** a pack with levels above 15 is refused ("keep the 0 to 15 limit").
- **`dionysus-map-galileo`:** colours from `Look` in Oklab, Galileo's tile loader over packs, the style for
  schema 4, and `MapCompositor` with `MAP_SLOT`; no Galileo type in its interface. One wgpu, 30.0.2; 197
  lockfile entries, as estimated. 5 tests: the contrast floors of decision 10 for every look (Yara's failure
  colour on highways is the one listed exception, 2.89:1) and camera agreement within one pixel, levels 3 to 19.
- **Proof example** `map_proof` on a Dell Precision 3591 laptop, Intel Arc (Meteor Lake-P) and NVIDIA RTX 500 Ada, release
  build, 1280 × 800 points at 60 Hz under X11, 200 marks, Halifax, 8 s a level. Frame intervals, median / 95th
  percentile in ms: level 8 16.67 / 17.23, 12 16.69 / 17.22, 14 16.66 / 17.17, 16 16.67 / 17.12 on Intel Arc, with
  2.0 to 2.4 / 3.0 to 3.6 ms of processor time to build and encode a frame. The map keeps up with the display
  (479 to 480 of 480 frames), but intervals are paced by the display and sit just over 16.7 ms at the 95th
  percentile, and GPU time was not measured. **Owner decision 2027-01-01:** the criterion reads "keeps up with
  60 Hz", no more than 5 of 100 frames missed. By that reading order of work 1 is met on this laptop's Intel Arc. On NVIDIA level 16 drew 423 frames, not looked into. Other builds ran meanwhile.

**Approved by the owner on 2027-01-01** ("approve the dependencies, the Inter copy and the two colours"), beyond
what was approved on 2026-12-31:

1. Three direct dependencies of the adapter, each already locked through Galileo or Rune: `galileo-mvt` at the
   same commit (the loader trait names its tile type), `tokio` with `rt-multi-thread` (Galileo spawns on a
   runtime it does not bring) and `wgpu` `~30.0.1` (Rune's `Compositor` hands out its types).
2. `assets/Inter-Medium.ttf` (417 KB, OFL) copied from the pinned Rune: Galileo needs the font's bytes.
3. Two colours outside decision 10's table, single buildings and borders; dark water computes to `#224b5b`
   against the table's `#24495c`. The mixing weights were fitted to the table.
4. Direct dependencies of the pack reader already locked: `bytes`, `flate2` (`zlib-rs`), `serde_json`; `tempfile` in tests.

**Owner decisions 2027-01-01, on what decision 7 left open:** packs are kept in a data folder of the
application, `$XDG_DATA_HOME` or `~/.local/share`, then `dionysus/<component>/maps`, and `%APPDATA%` on Windows;
adding, listing and removing packs is a "Maps" section of the settings page.

**Owner decisions 2027-01-01, on what decision 6 left open:**

1. The rule for the "no map here" colour moves into `dionysus-theme` as one public function, so a build without
   the `map` feature has the same neutral background.
2. A damaged tile inside an opened pack is said: a notice like a refused pack's, naming the pack. The rest of
   the pack goes on drawing.
3. "No map here" is judged at the middle of the window.
4. Notices stand at the bottom right above the credit. In a narrow window a refused pack's notice is one line
   that opens the full reason, so it does not cover marks.

With a pack as the ground the closest level is 17 (see Consequences). The credit's page is a panel over the map.

**Owner decisions 2027-01-01, on the Maps section:** each application keeps its own packs folder. Adding a file
whose name is already there asks "Replace?"; the old file goes only after the new one is checked and copied. A
file in the folder that cannot be used also has "Remove…". The section shows in every application built with
`map`. Settings are one general Dionysus settings page, and Maps is a section of it. Every Dionysus
program that shows a map, the situation gallery included, must be able to open that page; there is no button for
it on the map itself. When the map fits everything in view it also leaves room for a problem notice, so marks
start clear of it. A tile of which only some layers are bad stays silent: Galileo draws the rest.

**In the client since 2027-01-01** (feature `map`, off by default): `MapCanvas::packs` and `SituationView::packs`,
`map_view::install`, `Look::no_map` in `dionysus-theme`, `map_packs` (folder, add, replace, remove), the Maps
section, and the settings page in the situation gallery through the command palette (Ctrl K). The adapter no
longer drops a pack's last tile at level 5, rebuilds its map when the packs change, and reports a damaged tile
once a pack. Pictures in `evidence/situation/map-*.png` and `evidence/visual/`; those of the real map are for the
eye, the automated ones use packs without tiles. The row "a tile not read yet" of decision 6 has no test or
picture: it relies on Galileo keeping the tiles already shown.

**Owner decisions 2027-01-01, after trying the map in a window ("the widget is good"):** the situation gallery
shows a widget, not an application, so it needs no visible way to Settings beyond the command palette. The
settings page is Dionysus's standard widget for configuration: `settings_page` with its `Host` trait, and the
`settings` and `back` commands, are an official interface of the client crate (unpublished, so no semver
commitment yet). A failed replacement says "was not replaced".

**Differs from the text above:** the pinned commit is dated 2026-11-08, not 2026-11-06. Galileo keeps about 25
tiles a layer, not configurable, so a large window takes coarser tiles. The evidence's "this machine has none"
was another machine; this laptop has two GPUs.

**Not verified:** Windows, macOS, Android; several packs at once; a lost GPU device; a live change of screen
scale or window size; views wider than the world; a notched mouse wheel; names in scripts Inter lacks; memory
over hours. The schema check reads the version number only. A pack's attribution is raw HTML and must be made
plain text before it is shown. Roads stop widening past level 15.

## Consequences, risks, compatibility

- We depend on an unreleased commit. A git dependency cannot go to crates.io, so both crates stay
  unpublished, as `dionysus-ui-rune` is. Moving Rune to another wgpu means moving Galileo with it.
- An application has one Rune compositor. The client installs the map's; one with its own must call it.
- The closest level becomes 17 when a pack is the ground, unless Galileo's precision is improved.
- A pack is as old as its date, and someone has to make and renew packs. Protomaps keeps daily builds for a
  week and asks not to be hotlinked, so a build used for packs is copied to our own storage.
- ADR-036's camera, contract, rules and template stay. Existing `BaseMap` and `tiles` hosts keep working,
  except for the neutral background. No wire contract, server or generated application changes.
- #190 keeps its architecture section. This covers MAP-01's offline vector base map; its raster base maps,
  drawing, editing, live features and exchange formats stay open there.

## Order of work and acceptance: what ticks MapCanvas in #234

1. **First the proof on a real machine:** the test above in a window on a named laptop with a GPU. Panning and
   zooming a dense city at levels 8, 12, 14 and 16 stay within 16.7 ms for 95 of 100 frames, with 200 people on
   the map. If it fails, stop and come back here.
2. The pack reader. Damaged, cut and hostile packs end in a refusal: no panic, no unbounded memory.
3. The adapter in MapCanvas and Situational Awareness: a schema 4 pack, network off, reference pictures of
   Dafrion dark and Dafrion light, the contrast test of decision 10 for every look, and a theme change on an open map. Every row of the table in decision 6 has a test and a picture. The credit is
   on the map down to a phone's width. It runs on Linux and Windows; Android stays marked as not verified.

The #234 line holds two things. Approved: split it into "MapCanvas: a real base map (ADR-037)", ticked when
these three are merged, and "Drawing, editing and exchange on the map (#190)".

## Owner decisions

1. Galileo draws the map: decided 2026-12-31. A dark and a light map in the main themes' colours: decided 2026-12-31.
2. The rest of this ADR: approved 2026-12-31. It includes the pinned commit, the `pmtiles` dependency and FreeType
   as an exception on desktop until Galileo can do without it. Android is not covered by that exception.
3. Later, not needed to start: which regions first, and where packs are kept.

## Change history

- 2026-12-31: Proposed at the owner's request ("Draft the map ADR"), with Rune's own shapes as the renderer.
- 2026-12-31: Owner decided for Galileo. Rewritten on what a test of Galileo inside Rune showed. Documents only.
- 2026-12-31: Decision 10 added at the owner's request ("I need a dark and a light map, aligned with the 2 main
  themes of Dionysus"), with colours tried in the same test. Documents only.
- 2026-12-31: Owner approved the ADR ("Approve ADR-037"). Decision status Adopted; implementation status unchanged.
- 2027-01-01: Implementation started at the owner's request ("start the ADR-037 implementation"): pack reader,
  adapter and proof example. Owner kept the 0 to 15 level limit, approved the adapter's three direct dependencies, the copy of Inter and
  the two colours, read the 16.7 ms criterion as keeping up with 60 Hz, and chose the packs' folder and screen.
- 2027-01-01: Packs are the ground of MapCanvas and Situational Awareness behind the `map` feature, with the
  packs folder and the Maps section of settings, on the owner's decisions of the day recorded above.
- 2027-01-01: Owner tried the map in a window and decided the three points left open: no Settings button in the
  gallery, the settings page as the standard configuration widget, "was not replaced".
