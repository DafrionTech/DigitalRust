# Dionysus benchmarks

How long `dionysus-visualization` takes to lay out, draw and hit-test diagrams, and how much memory they hold, at three sizes ([#158](https://github.com/DafrionTech/DigitalRust/issues/158)). The benchmark is [`benches/diagrams.rs`](crates/dionysus-visualization/benches/diagrams.rs). It uses no benchmark library. This is evidence, not a conformance claim.

**Frame times in a real window are not measured here.** Nothing below says how many frames a second a client reaches. That needs a display and a GPU, belongs to [#58](https://github.com/DafrionTech/DigitalRust/issues/58), and row DUK-12 of the [certification sheet](../../docs/certification/Dionysus_DUK.md) stays open.

## Run it

From the repository root. Each run takes about a minute; leave the machine idle meanwhile.

```bash
# Measure and print.
cargo bench --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization --bench diagrams

# Measure, then compare with the baseline. Fails when something is worse than allowed.
cargo bench --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization --bench diagrams -- --compare

# Measure, then write a new baseline and the results section of this document.
cargo bench --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml -p dionysus-visualization --bench diagrams -- --save
```

## Diagrams

All input is generated, the same on every run and machine. Every graph has an edge count of 1.5 times its nodes.

| Size | Graph (`fixtures::stress(n, 7)`) | Flowchart (`flow::flow`) |
|---|---|---|
| Small | 100 nodes, 150 edges | 12 steps, 12 arrows |
| Medium | 1,000 nodes, 1,500 edges | 60 steps, 75 arrows |
| Large | 2,000 nodes, 3,000 edges | 250 steps, 322 arrows |

2,000 nodes is the most `layout` accepts. Past 2,000 nodes or 10,000 edges it places every node at the origin, so a larger graph would measure nothing useful. Twelve steps is the flowchart notation's own budget; the larger flowcharts exceed it on purpose, and their figures say so in `notes`.

## What is measured

| Measure | What one call does |
|---|---|
| `layout: graph` | `layout`: positions, edge routes and bounds |
| `render: graph labels` | `labels`: places every edge label clear of nodes and other labels |
| `render: graph SVG` | `class::svg`: writes the placed graph as SVG text |
| `hit: graph, 4,096 points` | `hit` at each point of an even grid of 64 × 64 across the diagram, with a tolerance of 6; divide by 4,096 for one pointer event |
| `layout and figure: flowchart` | `flow`: lays out the steps, routes the arrows and builds the display list a renderer paints |
| `render: flowchart SVG` | `architecture::svg`: writes the figure as SVG text |
| `memory held` | Resident memory one finished diagram keeps: the graph with its layout and labels, or the flowchart's figure |
| `memory peak` | The most resident memory a whole process ever had while it built one such diagram, program code included |

**Times.** Each function runs in five rounds of 0.1 s warm-up and at least 0.4 s and 5 samples. All functions take a turn in every round, so a few busy seconds on the machine spoil part of every function's samples instead of all of one's. A sample repeats a short call until it lasts about 1 ms, so samples of fast calls are averages and their p95 hides single slow calls.

**Memory.** Each figure is the kernel's count (`/proc/self/status`, so Linux only) in a new process per diagram, five processes each; with five samples, p95 is the largest. A count of single allocations would need `unsafe` code, which this crate forbids. The limits of this method:

- *Held* is the growth of a process by at least 48 MiB of copies of the diagram, divided by the number of copies. It includes the allocator's overhead. It leaves out spare capacity in the original's vectors, which a copy does not keep.
- *Peak* counts whole pages of 4 KiB. An almost empty process already uses about 3 MiB, which is most of the figure for the small diagrams, so a change of a few hundred KiB there may not show.

## Results

<!-- results: written by --save -->

| Host | |
|---|---|
| Date | 2026-12-24 12:15 UTC |
| Commit | 12ba615bb639351a10287a85e56883cc0fd94898 |
| CPU | Intel(R) Xeon(R) Processor @ 2.10GHz |
| Cores | 4 |
| Memory | 15.7 GiB |
| System | Ubuntu 24.04.5 LTS, Linux 6.18.44-fc-v5705 |
| Compiler | rustc 1.99.1 (58cf8f9c3 2026-10-13) |
| Profile | bench (optimized as release) |
| Load at the start | 1.44 1.32 0.92 |

| Measure | Size | Median | p95 | Fastest or least | Samples |
|---|---|---:|---:|---:|---:|
| layout: graph | small | 238 µs | 356 µs | 192 µs | 1814 |
| render: graph labels | small | 625 µs | 1.06 ms | 599 µs | 1558 |
| render: graph SVG | small | 465 µs | 637 µs | 401 µs | 1500 |
| hit: graph, 4,096 points | small | 2.31 ms | 5.20 ms | 2.26 ms | 744 |
| layout and figure: flowchart | small | 19.13 µs | 33.98 µs | 16.33 µs | 2015 |
| render: flowchart SVG | small | 62.32 µs | 124 µs | 50.33 µs | 1951 |
| layout: graph | medium | 5.78 ms | 10.39 ms | 5.09 ms | 325 |
| render: graph labels | medium | 57.99 ms | 101 ms | 51.55 ms | 32 |
| render: graph SVG | medium | 4.08 ms | 4.55 ms | 3.62 ms | 496 |
| hit: graph, 4,096 points | medium | 21.85 ms | 24.42 ms | 20.14 ms | 92 |
| layout and figure: flowchart | medium | 150 µs | 166 µs | 139 µs | 1874 |
| render: flowchart SVG | medium | 357 µs | 376 µs | 285 µs | 1707 |
| layout: graph | large | 18.93 ms | 20.06 ms | 16.34 ms | 109 |
| render: graph labels | large | 230 ms | 239 ms | 195 ms | 25 |
| render: graph SVG | large | 8.00 ms | 9.45 ms | 6.92 ms | 246 |
| hit: graph, 4,096 points | large | 51.98 ms | 85.59 ms | 50.17 ms | 35 |
| layout and figure: flowchart | large | 1.46 ms | 2.02 ms | 1.28 ms | 1263 |
| render: flowchart SVG | large | 1.50 ms | 2.08 ms | 1.27 ms | 1263 |
| memory held: graph | small | 121 KiB | 121 KiB | 121 KiB | 5 |
| memory peak: graph | small | 3.25 MiB | 3.27 MiB | 3.21 MiB | 5 |
| memory held: flowchart | small | 8.10 KiB | 8.10 KiB | 8.10 KiB | 5 |
| memory peak: flowchart | small | 3.20 MiB | 3.21 MiB | 3.08 MiB | 5 |
| memory held: graph | medium | 1.19 MiB | 1.19 MiB | 1.19 MiB | 5 |
| memory peak: graph | medium | 4.88 MiB | 4.91 MiB | 4.85 MiB | 5 |
| memory held: flowchart | medium | 44.14 KiB | 44.14 KiB | 44.13 KiB | 5 |
| memory peak: flowchart | medium | 3.23 MiB | 3.29 MiB | 3.23 MiB | 5 |
| memory held: graph | large | 2.36 MiB | 2.36 MiB | 2.36 MiB | 5 |
| memory peak: graph | large | 6.61 MiB | 6.68 MiB | 6.61 MiB | 5 |
| memory held: flowchart | large | 185 KiB | 185 KiB | 185 KiB | 5 |
| memory peak: flowchart | large | 3.57 MiB | 3.65 MiB | 3.56 MiB | 5 |

<!-- end of results -->

The host is a shared cloud virtual machine: other tenants use the same processor, and the CPU's name does not say which share of it this machine gets. Compare the measures with each other and with later runs on the same machine, not with other hardware. The fastest sample is the least disturbed one.

Placing labels is the slowest step. Each label is checked against every node and every label placed before it, so the time grows with the square of the diagram's size: hundreds of milliseconds at 2,000 nodes. A client should place labels when the graph changes, not on every frame.

**How repeatable.** Measured on 2026-12-24 while other builds ran on the same machine. Memory held agreed within 0.1 % and memory peak within 3 % in every run. Times depend on what the machine is doing:

- In a good period, three runs in a row agreed within 9 % on the medians (one row differed by 22 %) and within 13 % on the fastest samples, and `--compare` reported nothing.
- In a bad period a few minutes later, the unchanged code measured 19 to 60 % slower on every median, and `--compare` wrongly reported three of the 18 times. When most times move together like this, the command now warns that the machine changed.

So read a single reported time with care: run `--compare` again, and believe a regression that stays.

## Regressions

There are two checks, because a time depends on the machine and a diagram's shape does not.

- **On every `cargo test`, CI included:** the generated diagrams must have their recorded counts, bounds, SVG lengths and numbers of hits (`SHAPES` in the benchmark). This takes about 4 s in a debug build and measures no time. If it fails, the layout or drawing changed; when that is intended, correct the recorded line in the same commit and take a new baseline.
- **By hand, on one machine:** `--compare` measures again and compares with [`benches/baseline.json`](crates/dionysus-visualization/benches/baseline.json). A time is a regression when both its median and its fastest sample are more than 25 % slower. Other work on the machine delays some samples; slower code delays all of them. Memory is a regression past 10 %, by the same rule. The command warns when the CPU, compiler or profile differs from the baseline's, and when the middle one of all time changes is past 10 %, which points to the machine and not to one function. On another machine, first take a baseline there from the commit before your change with `--save`, and do not commit it.

As a check of the check, a temporary change that ran the layered layout twice per call was reported for the small and medium graph's layout time (+57 % and +31 %) and for the medium and large graph's peak memory (+11 % and +12 %), and for nothing else. The large graph's layout time rose by 16 % and was not reported: a slowdown below the tolerance passes.

CI does not compare times, because its machines differ from run to run.

## Not covered

- Drawing by the Rune client, on screen or headless, and frame times (#58).
- Other catalogue notations, the editors, GalaxyView, ImpactView, MatrixView and the crate map.
- Other processors, operating systems, Raspberry Pi and Android.
