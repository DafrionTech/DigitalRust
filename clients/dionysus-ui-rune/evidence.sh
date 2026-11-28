#!/usr/bin/env bash
# Regenerates evidence/ headless (no window): screenshots per scene, the keyboard walk, the trees.
# Needs a Vulkan device (lavapipe is enough). Run from anywhere: bash evidence.sh
set -euo pipefail
cd "$(dirname "$0")"
cargo build
app=target/debug/dionysus-ui-rune
e=evidence
snap() { env -u DISPLAY -u WAYLAND_DISPLAY "$app" "$@" --settle > /dev/null; }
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
