# Rune's NodeGraph as an RDO graph viewer: evaluation

2026-12-30. Asked: can Rune's own `NodeGraph` carry a read-only, Obsidian-style viewer of Reticulum Distributed Objects (RDO), tested apart from the product, which stays on Rune `c8424ac`? The viewer meant here is the Knowledge Explorer of [RDO #3](https://github.com/FreeTAKTeam/ReticulumDistributedObject/issues/3) and [#4](https://github.com/FreeTAKTeam/ReticulumDistributedObject/issues/4), a deferred backlog item, and [SemanticCompass, #60](https://github.com/DafrionTech/DigitalRust/issues/60).

This crate is a test, not a product component. It has its own workspace and lockfile, nothing depends on it and CI does not build it. The data is generated; there is no RDO code and no network in it.

## Recommendation: extend what Dionysus has, do not adopt NodeGraph now

1. **Whole graph: keep GalaxyView.** At 1,000 objects it pans about five times faster than NodeGraph on the same Rune, and about eleven times faster on the product's.
2. **One object's neighbourhood: use Dionysus's own graph renderer (`graph_view`), on `c8424ac`.** It already draws a role at each end of a relationship, gives each relationship its own button for keyboard and screen reader, and has the product's theme. NodeGraph has one label per relationship.
3. **Two faults found here** (below) are fixed in #226. Next, add a neighbourhood layout and box zoom to `dionysus-visualization`, where RDO #4 wants the layout anyway.
4. **Look at NodeGraph again when the product moves to a newer Rune for its own reasons.** It is good at a few hundred objects, and its box zoom, arrow keys and culling are worth having then.

### The two faults in `dionysus-visualization`

Both draw several relationships between the same two objects on top of each other. Found by running the code at 31fcfef, fixed in #226. The table and the pictures below show the state before that.

- **Opposite directions:** `route` (`src/lib.rs`) shifts each parallel edge sideways relative to its own direction, so A → B and B → A get the same line.
- **Moved nodes:** `Moves::apply` (`src/edit.rs`) re-ports every edge of a moved node from centre to centre and drops the shift.

## Comparison

| | NodeGraph (Rune 81485f63) | Dionysus today (Rune c8424ac) |
|---|---|---|
| Layout | None: the caller gives every position | Galaxy clusters, stable by id; layered graph. No neighbourhood layout |
| Several relationships between two objects | Separate, each selectable | `graph_view`: separate buttons, lines overlap (faults above). GalaxyView: merged into one line with a count |
| UML role at each end | No: one label at the middle, cut at 160 points | `graph_view`: yes |
| Owner of a relationship | Colour or dashes per edge | Not drawn; `graph_view` dashes by edge kind only |
| Box zoom | Yes, past 100 %, also from on top of a node | No |
| Search | None; selecting and revealing a node are there | GalaxyView: yes |
| Neighbourhood focus | None; double-click and Return call the host | None ready-made |
| Keyboard | Tab, arrows to the nearest node, brackets | Tab and Return; the view adds the rest |
| Off-screen objects | Not drawn, so Tab and screen readers do not reach them; arrows and brackets do | Always in the tree |
| Theme | All colours can come from Dionysus's tokens | Built on them |
| Lines from centre to centre | Needs a custom router (here, about 15 lines) | Yes |

Not tested: a screen reader, a touch screen, GPU time, input latency, a real window, real RDO data.

## Frame times

Milliseconds of processor time to build, lay out and paint one frame, median, in a 1200 × 800 view, without a GPU. Release builds, Linux, 4 virtual cores (Xeon 2.1 GHz), one after another on an otherwise idle machine. A 60 Hz frame is 16.7 ms. Medians of repeated runs agreed within about 15 % up to 1,000 objects.

| Panning, all objects on screen | 100 | 300 | 1,000 | 2,000 |
|---|---:|---:|---:|---:|
| NodeGraph, with arrows, dashes and centre-to-centre lines | 2.9 | 9.2 | 62 | 160 |
| NodeGraph, Rune's own straight lines, no arrows | | | 19 | |
| GalaxyView on 81485f63 | 3.4 | | 11.5 | 13.2 |
| GalaxyView on c8424ac | 0.9 | | 5.4 | 12.5 |

- Zoomed in on 153 of 1,000 objects, NodeGraph takes 11 ms.
- **The graphs differ:** NodeGraph draws every relationship with its direction (1,950 at 1,000 objects); GalaxyView draws 1,500 plain links. So the comparison favours GalaxyView.
- **Loading:** NodeGraph takes 0.6 s for 1,000 objects and 3 s for 2,000. Its state has no bulk load, and each `add_node` and `add_edge` redraws every edge. GalaxyView takes about 0.01 s and 0.02 s.

## Moving the product to this Rune

Tried on a copy: `compare/rune-upgrade.patch`, without the lockfile.

- **Code:** 16 changed lines in five files (mostly `on_press_tx` renamed `on_press`), and the `table` feature.
- **Tests:** everything passes except `forms_are_checked_before_sending`, which looks for the word "invalid" in a debug text that now always holds `invalid: None`. The screenshot regression test did not run: it needs a GPU driver, which this machine lacks. Expect the reference screenshots to need review.
- **Gain:** 509 locked packages become 168, the eight patched forks go, and building needs no xkbcommon development package.
- **Cost:** GalaxyView pans slower up to 1,000 objects, as above. The revision is 7,261 commits further on, with no release or tag. ADR-014's dependency audit and evidence would have to be redone.

## SVG text in other scripts (#13539)

It works, under two conditions: Rune's `svg-text` feature, off by default, and a font file the app supplies in `AppSpec::fonts`. Then Cyrillic comes from the app's font, and Arabic and Japanese from the system's. With Rune's built-in font alone, SVG text does not draw at all, Latin included.

Dionysus supplies no font and does not turn the feature on, and it draws its diagrams' text itself. So the fix would change nothing for it today. It would matter for SVG files shown as pictures (`Display::Image`).

## Run it

```bash
cargo test
cargo run -- --scene overview-100     # or overview, zoomed, focus; add --snap out.png for a picture
cargo run --release --bin frames      # add 1000 plain for Rune's own lines
cargo run --features svg-text --bin svgtext -- --snap /tmp/x.png
```

`compare/` holds the GalaxyView timing and the neighbourhood drawn by `graph_view`. To run one, copy it to `../dionysus-ui-rune/examples/`, replace `ENV` with `Env { system_dark: true, scale: 1.0 }`, and `MODEL` with the path of `src/model.rs`.

## Pictures

NodeGraph, 100 objects; a dashed line is a relationship owned by another twin than its source's:

![100 objects as coloured dots in clusters, joined by arrows](evidence/nodegraph-overview-100.png)

NodeGraph, one object's neighbourhood:

![Six cards round Halifax hub, with labelled curved arrows](evidence/nodegraph-neighbourhood.png)

The same neighbourhood by Dionysus's own `graph_view`, with a role at each end. The three lines to Object 92, and to Object 82, lie on top of each other: the faults above. Drawn on the upgraded copy, since this machine cannot take pictures with the product's Rune:

![The same cards in Dionysus's theme, role names at the ends](evidence/dionysus-neighbourhood.png)
