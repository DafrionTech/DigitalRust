#!/usr/bin/env bash
# Regenerates evidence/ headless (no window): screenshots per scene, the keyboard walk, the trees.
# Needs a Vulkan device (lavapipe is enough). Run from anywhere: bash evidence.sh
# The pictures of a real map (ADR-037) need a pack with Halifax in it: bash evidence.sh PACK.pmtiles
set -euo pipefail
pack=${1:+$(realpath "$1")}
cd "$(dirname "$0")"
cargo build
# Earlier data shows the time it was received; a fixed clock keeps those screenshots' bytes stable.
export DIONYSUS_CLOCK=1795867200
app=target/debug/dionysus-ui-rune
e=evidence
# An empty configuration directory: no saved setting of the person running this changes a capture.
cfg=$(mktemp -d)
snap() { env -u DISPLAY -u WAYLAND_DISPLAY "$app" "$@" --config-dir "$cfg" --settle > /dev/null; }
snap --snap $e/list.png --tree $e/tree-list.json
snap --scene movie --snap $e/movie.png --tree $e/tree-movie.json
snap --scene director --snap $e/director.png
snap --scene empty --snap $e/empty-list.png
snap --scene loading --snap $e/pending-list.png
snap --scene slow --snap $e/pending.png --at 0.5
snap --scene slow --snap $e/pending-answered.png --at 2.5
snap --scene not-found --snap $e/not-found.png
snap --scene failure --snap $e/failure.png
snap --scene not-allowed --snap $e/not-allowed.png
snap --scene unknown-operation --snap $e/unknown-operation.png
# Keyboard only: list -> Film One -> Director -> Director One -> Back.
snap --script $e/keyboard.json --snap $e/keyboard-end.png --tree $e/tree-keyboard-end.json
# Work (Dionysus step 2).
snap --scene refused-field --snap $e/work-refused-field.png --tree $e/tree-work-refused-field.json
snap --scene refused-early --snap $e/work-refused-early.png
snap --scene delete-confirm --snap $e/work-delete-confirm.png --tree $e/tree-work-delete-confirm.json
# ADR-034, ADR-035: a delete the server can undo, and the command palette.
snap --scene undo --snap $e/work-undo.png --tree $e/tree-work-undo.json
snap --scene palette --snap $e/palette.png --tree $e/tree-palette.json
snap --scene saved --snap $e/work-saved.png
snap --scene create-movie --snap $e/work-create-movie.png --tree $e/tree-work-form.json
snap --scene reader --snap $e/work-reader.png
snap --scene reader-delete --snap $e/work-reader-not-allowed.png
# Keyboard only: list -> Film Two -> Edit -> runtime 30 -> Return saves.
snap --script $e/keyboard-edit.json --snap $e/work-keyboard-edit-end.png --tree $e/tree-work-keyboard-edit-end.json
# Navigate (Dionysus step 3): Director in M2 by the action key; the key removed (check 3.a).
snap --scene navigate --snap $e/navigate-director.png --tree $e/tree-navigate-director.json
snap --scene no-key --snap $e/navigate-no-key.png
# Stay current (Dionysus step 4): earlier data marked with its time (4.c); a lost change waiting (4.d).
snap --scene out-of-reach --snap $e/stale-list.png --tree $e/tree-stale-list.json
snap --scene lost-change --snap $e/lost-change.png
# Advanced visualization (Phase 6): fitted, zoomed and node-selected diagrams are reference
# screenshots (evidence/visual/dafrion-dark-diagram*.png); here the edge in dark and the list alternative.
snap --scene diagram-edge --snap $e/diagram-edge.png --tree $e/tree-diagram-edge.json
snap --scene diagram-list --snap $e/diagram-list.png --tree $e/tree-diagram-list.json
# Keyboard only: Model -> 15 Tab to Movie, Return selects -> + + zooms, Up pans -> 15 Tab to R4, Space selects.
snap --script $e/keyboard-diagram.json --snap $e/keyboard-diagram-end.png --tree $e/tree-keyboard-diagram-end.json
# Graph engine gallery (DigitalRust #58): generic fixtures through the shared graph renderer.
mkdir -p $e/graph-gallery
for scene in small-readonly small-editable-events small-editable-stale small-custom stress-100 stress-1000; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-graph-gallery --scene $scene --settle --snap $e/graph-gallery/$scene.png > /dev/null
done
# Class diagram editor gallery (DigitalRust #59, #97, #98): the order-management model through the editor, the read-only UML class diagram and the ER data model.
mkdir -p $e/class-gallery
for scene in order order-events order-inline-error order-stale order-overview order-reopened uml uml-light er er-light stress-100; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-class-gallery --scene $scene --settle --snap $e/class-gallery/$scene.png > /dev/null
done
# GalaxyView (DigitalRust #61): clustered fixtures through galaxy_view.
mkdir -p $e/galaxy
for scene in galaxy-small galaxy-explore galaxy-zoomed galaxy-refresh galaxy-100 galaxy-1000; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-galaxy-gallery --scene $scene --settle --snap $e/galaxy/$scene.png > /dev/null
done
# Impact view gallery (DigitalRust #62): a generic dependency graph explored from a focus.
mkdir -p $e/impact-gallery
for scene in db-inbound web-outbound api-both calls-only truncated compare unknown; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-impact-gallery --scene $scene --settle --snap $e/impact-gallery/$scene.png > /dev/null
done
# SemanticCompass gallery (DigitalRust #60): an invented shelf of papers seen from one of them, under two classifications.
mkdir -p $e/compass-gallery
for scene in relationship relationship-light role role-light expanded-light history filtered-light search connected; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-compass-gallery --scene $scene --settle --snap $e/compass-gallery/$scene.png > /dev/null
done
# Structure and architecture diagrams (DigitalRust #63 read-only, #81-#88) and models and dependencies (#99-#104): one fixture per notation, dark and light.
mkdir -p $e/architecture
for scene in architecture current-state high-level deployment nested layers delta medallion schema dependency trace matrix integration sbgn stock-flow; do
  for look in "" -light; do
    env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-architecture-gallery --scene $scene$look --settle --snap $e/architecture/$scene$look.png > /dev/null
  done
done
for scene in create create-quicklink create-after create-light; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-architecture-gallery --scene $scene --settle --snap $e/architecture/$scene.png > /dev/null
done
# The rest of the diagram catalogue (DigitalRust #74: #89-#96, #105-#132): one fixture per notation, dark and light.
mkdir -p $e/catalogue
for scene in flowchart swimlane process data-flow sequence state-machine service-blueprint event-model tree org-chart pyramid venn treemap fishbone loop timeline gantt schedule-network kanban story-map steps git-graph user-journey bar line scatter radar polar waterfall heatmap sankey unit-grid quadrant wardley exploded plan; do
  for look in "" -light; do
    env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-architecture-gallery --scene $scene$look --settle --snap $e/catalogue/$scene$look.png > /dev/null
  done
done
# Crate map (DigitalRust #177, #178): the fixture map with its busiest crate selected, then in function deep view with its busiest function selected, dark and light, and its SVG export.
cargo build --example crate_map
mkdir -p $e/crate-map
for scene in crate crate-light deep deep-light; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/examples/crate_map --scene $scene --settle --snap $e/crate-map/$scene.png > /dev/null
done
target/debug/examples/crate_map --svg $e/crate-map/crate-map.svg
# The same for DigitalRust's own map, generated by `cargo xtask crate-map` (#176).
for scene in crate crate-light deep deep-light; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/examples/crate_map ../../docs/crate-map.json --scene $scene --settle --snap $e/crate-map/digitalrust-$scene.png > /dev/null
done
target/debug/examples/crate_map ../../docs/crate-map.json --svg $e/crate-map/digitalrust.svg
# MatrixView (#78): security, heatmap, dependency and transposed heatmap examples, a cell selected, dark and light, and the dependency matrix's SVG export.
cargo build --example matrix
mkdir -p $e/matrix
for scene in security heatmap dependencies transposed; do
  for s in $scene $scene-light; do
    env -u DISPLAY -u WAYLAND_DISPLAY target/debug/examples/matrix --scene $s --settle --snap $e/matrix/$s.png > /dev/null
  done
done
target/debug/examples/matrix --svg $e/matrix/dependencies.svg
# Components (ADR-033 after affectUI, ADR-034, COMPONENTS.md): every item's states, dark (Yara) and light (Enterprise).
mkdir -p $e/components
for item in $(target/debug/dionysus-components-gallery --list); do
  # What opens is shown open, and what moves some seconds in.
  case $item in
    dialog) more="--open dialog" ;;
    command-palette) more="--open palette" ;;
    toast) more="--open toasts" ;;
    dropdown-menu) more="--open menu" ;;
    hover-card) more="--open card" ;;
    popover) more="--open popover" ;;
    multi-select) more="--open sites" ;;
    dock-area) more="--open float" ;;
    logo-marquee|testimonial-wall|grid-background|number-ticker|shimmer-loader|text-reveal|integration-beam|logo-cluster|model-orbit|agent-team|ghosted-chat) more="--at 4" ;;
    *) more="" ;;
  esac
  for look in "yara:" "enterprise:-light"; do
    env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-components-gallery --item $item --look ${look%%:*} $( [ "${look##*:}" ] && echo --light ) $more --size 640x900 --settle --snap $e/components/$item${look##*:}.png > /dev/null
  done
done
# Situational Awareness (ADR-036): every scene of the invented exercise, and two in a narrow window.
mkdir -p $e/situation
for scene in exercise exercise-r3akt exercise-dafrion mayday mayday-r3akt silent drone out-of-reach out-of-reach-r3akt waiting empty grid layers search crowd; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-situation-gallery --scene $scene --bare --still --config-dir "$cfg" --settle --snap $e/situation/$scene.png > /dev/null
done
for scene in exercise out-of-reach; do
  env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-situation-gallery --scene $scene --bare --still --size 420x860 --config-dir "$cfg" --settle --snap $e/situation/$scene-narrow.png > /dev/null
done
# System dynamics study (#237, ADR-039): every figure as SVG, wide and narrow, and the comparison as a high-resolution PNG. The screens themselves are reference screenshots (evidence/visual/study-*.png).
mkdir -p $e/study
cargo run -p dionysus-visualization --example catalogue_svg -- target/study-svg > /dev/null
cp target/study-svg/study-*.svg $e/study/
env -u DISPLAY -u WAYLAND_DISPLAY target/debug/dionysus-architecture-gallery --scene study-light --size 1180x1500 --scale 3 --crop architecture --settle --at 1 --snap $e/study/comparison-3x.png > /dev/null
# The offline map (ADR-037): an invented exercise over the real Halifax, far out, close in and with the credit's page, dark and light, and on a phone. Tiles take real time to come. Last, as this build takes the place of the default one.
if [ "$pack" ]; then
  cargo build --features map --bin dionysus-situation-gallery
  # Its data folder is empty: no pack of the person running this is on the map.
  map() { out=$1; shift; env -u DISPLAY -u WAYLAND_DISPLAY XDG_DATA_HOME="$cfg" target/debug/dionysus-situation-gallery "$pack" --bare --still --realtime --at 8 --config-dir "$cfg" "$@" --settle --snap $e/situation/map-$out.png > /dev/null; }
  for look in "" -light; do
    map halifax$look --scene halifax$look
    map far-out$look --scene far-out$look
    map close-in$look --scene halifax$look --script $e/situation/map-close-in.json
    map phone$look --scene halifax$look --size 375x812
    map phone-far-out$look --scene far-out$look --size 375x812
  done
  map credit --scene halifax --script $e/situation/map-credit.json
  map phone-credit-light --scene halifax-light --size 375x812 --script $e/situation/map-credit.json
  echo "not a map pack" > "$cfg/cut.pmtiles"
  map refused --scene halifax "$cfg/cut.pmtiles"
fi
# Visual certification (Phase 5): the reference screenshots in evidence/visual/ (tests/visual.rs).
DUK_BLESS=1 cargo test --test visual
# The same with the map feature: what the map says about its ground, and the Settings page's Maps section.
DUK_BLESS=1 cargo test --features map --test visual
cargo test 2>&1 | grep -E '^test |test result' > $e/tests.txt
