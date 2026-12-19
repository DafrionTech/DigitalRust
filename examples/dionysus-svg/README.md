# dionysus-svg

A standalone Cargo project that uses [`dionysus-visualization`](https://crates.io/crates/dionysus-visualization) from crates.io, the way a project outside DigitalRust would. It builds nothing from this repository.

It draws a flowchart from its own data, writes it as SVG, then lays out a small graph and reports what a click at a node's centre selects.

```bash
cd examples/dionysus-svg
cargo run --locked -- out
```

It writes `out/release-approval.svg`. Requires Rust 1.88 or later.

This example has no window. The interactive Rune client that draws the same display lists is in [`clients/dionysus-ui-rune`](../../clients/dionysus-ui-rune) and is not published on crates.io.
