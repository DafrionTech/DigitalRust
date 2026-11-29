#!/usr/bin/env bash
# DUK-01/02 dependency audit. Writes <dir>/evidence/audit/. Uses only cargo tree/metadata and python3 stdlib.
# Usage: audit.sh [dir]   (default: this spike; the client is ../dionysus-ui-rune)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "${1:-$here}"
out=evidence/audit
mkdir -p "$out"
for t in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-linux-android; do
  cargo tree -e normal,build --target "$t" > "$out/tree-$t.txt"
  cargo tree -e normal,build --target "$t" --prefix none --format '{p}' | sed 's/ (\*)//; s/ (proc-macro)//' | sort -u > "$out/crates-$t.txt"
  echo "$t: $(wc -l < "$out/crates-$t.txt") unique crates"
done
cargo metadata --format-version 1 --locked > "$out/metadata.json"
python3 -I "$here/audit.py" "$out"
