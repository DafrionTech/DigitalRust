# DUK Phase 0: Rune go/no-go evidence

Date: 2026-11-28. Host: Linux x86_64, rustc 1.99.1, 22 cores, Intel Arc (Meteor Lake) GPU, GNOME Wayland.
This is evidence, not the product. It makes no conformance claim.

**Decision (owner, 2026-11-28): go.** Rune at the pinned revision is the primary DUK renderer. The conditions under "Recommendation" stay open and must be met before the platforms or certification they cover are claimed. GPUI stays the secondary renderer (DUK §10, Phase 7).

## What Rune is

- Repository: https://github.com/anomalyco/rune (MIT, © Anomaly). It is the UI framework the spec means.
  It is not the Rune scripting language (rune-rs).
- README: "A native GPU-rendered Rust UI framework for macOS, Windows, Linux, iOS and the web, with its own renderer, text, layout and springs."
- Stack: wgpu (Vulkan on Linux and Android, D3D12 on Windows, Metal on Apple), winit, Taffy layout, Parley text, AccessKit.
- rune-kit is a crate in the same repository (`crates/rune-kit`). It holds themable components (Button, TextField, TextInput, Select, Combobox, Table, List, Field, Dialog, and more) and the `Kit` token schema.
- Status: pre-release (`0.0.1`). Consumers pin a `dev` revision. The project says it does not take pull requests (issues only).

## Pinned revisions

| Item | Revision |
|---|---|
| rune, rune-kit and the 8 patched forks | `c8424ac797a2a7097a3530607c9ecadef37deec6` (`dev` HEAD, 2026-11-28) |
| Patched forks (required in our `[patch.crates-io]`) | winit, sctk-adwaita, parley_engine, wgpu-hal, naga, accesskit_windows, accesskit_macos, accesskit_atspi_common |
| Features | rune defaults; rune-kit `default-features = false` (no syntax highlighter) |
| Toolchain | 1.99.1 (Rune pins the same) |
| GPUI (not evaluated, see below) | zed `ec7624f16526fe9756bcb9e097e6a38c4d919d23`; gpui-kit `1c59d661e04f95ffa6afa7f751675118689bec63` (repository heads, resolved only) |

The spike is its own Cargo workspace with its own `Cargo.lock`. Nothing enters the main workspace.

## Gallery

`src/main.rs`: TextField, read-only TextInput in a Field, Select, Button, Table. Theme "Dafrion" (DUK §5):
`Kit::from_palette` with surface `#111827`, accent `#A78BFA`, foreground `#F3F4F6`.

![gallery](evidence/gallery-dafrion.png)

## Gate table

| Gate | Result | Evidence |
|---|---|---|
| DUK-01 dependency, build-script, native-lib and license audit | **Shown** | `audit.sh` → `evidence/audit/`. Unique crates: Linux x86_64 300, Linux aarch64 300, Windows msvc 207, Android aarch64 222. Build scripts listed per target in `summary.md`. **Corrected 2026-11-28:** an earlier version said no `cc` crate is in the tree and no C or C++ is compiled. That was wrong: `evidence/audit/crates-x86_64-unknown-linux-gnu.txt` lists `cc 1.12.0`, a build dependency of `blake3`, `psm`/`stacker` and `wayland-backend`; on Linux `blake3` assembled SIMD objects and `psm` its stack-switching assembly. This audit also covers this spike only; the client's audit, with the exceptions it keeps, is in `../dionysus-ui-rune/EVIDENCE.md` (DUK-01). Only `yeslogic-fontconfig-sys` declares `links` (fontconfig, Linux). The built binary links only libc and libm (`ldd`). At run time it opens system libraries: libvulkan, libfontconfig, libxkbcommon(-x11), libwayland-client, libXi (X11). These are OS APIs and GPU drivers, the spec's allowed exceptions. |
| DUK-01 licenses | **Shown** | All permissive (MIT, Apache-2.0, Zlib, BSD, ISC, BSL-1.0, Unicode-3.0) except MPL-2.0 `spellbook` (Rune default feature `hunspell`, Linux). MPL-2.0 is file-level copyleft and works with EPL-2.0; it can be dropped by disabling `hunspell`. `r-efi` is tri-licensed; take MIT. Notices are still needed for MIT/Apache. |
| DUK-02 no WebView, JS runtime, GTK, Skia C++ | **Shown** for the four targets | No webview, wry, webkit, gtk, glib, cairo, v8, deno, quickjs, mlua or luau crate. The name scan hits `tiny-skia`: that is a pure-Rust port with no build script, not Skia C++. `js-sys`/`wasm-bindgen` appear only for `wasm32` (web target, out of scope). Keep `rune-luau` (C++ Luau) out: it is in Rune's repo but not in our tree. Note: Rune's `dbus` feature talks to xdg-desktop-portal over D-Bus; on GNOME that service starts its own GTK backend process. It is out of process, not linked. |
| Keyboard operation (DUK-10, part 1) | **Shown** | `cargo test` (5 pass, `evidence/tests.txt`). Tab visits Title → Film id (read-only) → Genre → Save → Films table, then wraps. Space presses Save. Space opens the Select; Down and Return choose. Typing does not change the read-only field. Headless script `evidence/keyboard.json` does the same; see `keyboard-select-open.png` and `keyboard-end.png` (focus ring visible). Caveat: Rune follows AppKit. Return presses the default button, not the focused one, unless the control sets `.press_on_return()`. Windows users expect Return to press the focused button. |
| Screen reader exposure (DUK-10, part 2) | **Partly shown** | `Runtime::accessibility_tree()` gives an AccessKit tree with named roles (test `accesskit_tree_names_the_controls`). `a11y_probe.sh` ran the real window under Xvfb with a private D-Bus and a11y bus and read it over AT-SPI, the interface Orca uses: frame, entry "Title", entry "Film id", combo box "Genre", button "Save", table "Films" with rows, column headers and cells (`evidence/atspi-tree.txt`). Gap: the read-only entry is reachable by Tab but AT-SPI does not mark it `focusable`. |
| Real screen-reader check | **Not checked** | Needs a person with Orca, NVDA/Narrator, VoiceOver and TalkBack. Rune ships UIA, NSAccessibility, AT-SPI and Android adapters, but adapters are not proof. |
| DUK-13 headless capture | **Shown** | With `DISPLAY` and `WAYLAND_DISPLAY` unset, `--snap` writes a PNG (`evidence/gallery-*.png`), `--tree` writes the element tree (`evidence/tree.json`), and `--script` drives keys. Two runs give byte-identical PNGs. On software Vulkan (lavapipe) the PNG differs from the Intel GPU one in 89 of 4.66 M raw bytes, so cross-machine regression needs a tolerance or one pinned rasterizer. It needs a Vulkan device; lavapipe is enough for CI. |
| DUK-12 build, size, startup | **Partly shown** | Cold release build 2 min 22 s (peak RSS 3.0 GB); cold debug about 2 min; incremental release 2.4 s. `target/` reaches 5.3 GB with debug and release. Release binary 36.7 MB (34.2 MB with Rune defaults trimmed to accessibility, fonts, png). Headless: GPU init 0.26 to 0.67 s, first frame about 60 ms (debug). Windowed, debug, Wayland: 120 frames, frame interval p50 16.6 ms, p95 18.8 ms, max 23.8 ms; CPU per frame p50 3.3 ms; RSS 170 MB; about 0.4 s to first frame (estimated from wall time). Not done: release-mode frame-time distribution at a named workload, Raspberry Pi, Android. |
| Windows and Android builds | **Not checked** | Only `cargo tree` resolved. Nothing was compiled or run for those targets. macOS and iOS not resolved. |
| Runtime integration (DigitalRust client core) | **Not checked** | The client-core crates are being built in parallel. Rune offers `Tx` timers and handlers; async server calls are untested. |
| Representative graphics | **Not checked** | Rune has rune-fx, rune-mermaid and canvas input; not exercised. |
| Second theme, light mode, reduced motion | **Not checked** | One dark theme only. |

## Recommendation: go, with conditions

Rune passes the strict Rust-native gate on the targets resolved and shows a real accessibility tree over AT-SPI.
Neither failure condition in DUK §10 is met, so the GPUI fallback is not triggered, and GPUI was not tested.
Proceed to Phase 1 on Rune, with these conditions:

1. A person runs Orca (Linux) and NVDA or Narrator (Windows) on this gallery before Phase 1 ends.
2. Build and run the gallery on Windows and Android before claiming those targets.
3. Decide the Return-key policy (set `press_on_return()` in DUK buttons, or accept the AppKit rule).
4. File an upstream issue for the read-only entry not being `focusable` in AT-SPI.
5. Keep Rune in a separate workspace. Its eight `[patch.crates-io]` forks must sit in the workspace root, so they would patch winit, naga and others for every crate in a shared workspace.

## Open risks

- Pre-release, single vendor, no outside pull requests, daily commits on `dev`. We own upgrades: bump `rev` in all ten places in `Cargo.toml` together and re-run `audit.sh`, the tests and the snapshots.
- Eight patched forks (including AccessKit adapters). Accessibility fixes live in Rune's forks, not upstream AccessKit.
- Toolchain coupling: Rune pins rustc 1.99.1. A Rune bump may force a toolchain bump for the client workspace.
- Binary size of about 35 MB per app.
- Cross-GPU pixel differences need a tolerance policy for screenshot regression.
- Default features pull D-Bus portal use, spell check (MPL-2.0) and media; trim them per app.

## Reproduce

```sh
cargo test -- --nocapture --test-threads 1            # keyboard and AccessKit tests
cargo run -- --snap evidence/gallery-dafrion.png --settle
cargo run -- --script evidence/keyboard.json --snap evidence/keyboard-end.png --at 1.5
bash audit.sh                                          # DUK-01/02 audit
dbus-run-session -- bash a11y_probe.sh target/debug/dionysus-rune-spike   # AT-SPI probe (needs Xvfb, python3-gi)
```
