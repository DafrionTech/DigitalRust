#!/usr/bin/env bash
# AT-SPI probe in an isolated session: private D-Bus, private a11y bus, Xvfb. Touches no user setting.
# Run: dbus-run-session -- bash a11y_probe.sh target/debug/dionysus-rune-spike
set -euo pipefail
app=$1
Xvfb :93 -screen 0 800x600x24 >/dev/null 2>&1 &
xvfb=$!
/usr/libexec/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
sleep 1
busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true
DISPLAY=:93 WAYLAND_DISPLAY= VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json "$app" >/dev/null 2>&1 &
pid=$!
sleep 4
python3 -I "$(dirname "$0")/a11y_probe.py" || echo "probe failed"
kill "$pid" "$xvfb" 2>/dev/null || true
