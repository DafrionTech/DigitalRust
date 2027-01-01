# Release evidence checklist

What to run before a release, what to expect, and what is still open. A passing run is evidence, not certification (ADR-017). The verdicts are in the [certification index](README.md).

**Recorded run:** commit `438af685c318684113f4824319c385397f4fa925`, 31 December 2026, by an AI agent, on Linux x86_64 with Rust 1.99.1, and 1.85.1 and 1.88.0 for the minimum-version checks.
**CI at the same commit:** [run 53042933781](https://github.com/DafrionTech/DigitalRust/actions/runs/53042933781), success. GitHub deletes run logs after its retention period, so copy the results here for each release.

## 1. Commands

Run them from the repository root, on a clean checkout of the release commit. The commands are those of `.github/workflows/ci.yml`; the recorded run also set `CARGO_BUILD_JOBS=4`.

| # | Command | Expected | Recorded at `438af68` |
|---|---|---|---|
| 1 | `cargo fmt --all --check` | exit 0 | exit 0 |
| 2 | `cargo clippy --workspace --all-targets --all-features -- -D warnings` | exit 0 | exit 0 |
| 3 | `cargo test --workspace --locked --all-features` | exit 0, 0 failed | exit 0; 305 passed, 0 failed, 1 ignored (the collector test) |
| 4 | `cargo +1.85 check -p digitalrust-core -p digitalrust-codecs -p digitalrust-view` | exit 0 | exit 0 |
| 5 | `cargo +1.88 check -p digitalrust-axum` | exit 0 | exit 0 |
| 6 | `cargo test --locked --manifest-path adapters/seaorm-sqlite/Cargo.toml --all-targets` | exit 0, 0 failed | exit 0; 17 passed, 0 failed, 0 ignored |
| 7 | `cargo test --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --all-targets` | exit 0, 0 failed | exit 0; 662 passed, 0 failed, 0 ignored |
| 8 | `cargo test --locked --manifest-path clients/dionysus-rune-spike/Cargo.toml --all-targets` | exit 0, 0 failed | exit 0; 5 passed, 0 failed, 0 ignored |
| 9 | `cargo run --locked --manifest-path examples/dionysus-svg/Cargo.toml -- target/dionysus-svg` | exit 0 | exit 0 |
| 10 | `python3 crates/digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/check_examples.py` | exit 0, every line `ok` | exit 0, 18 lines `ok` |
| 11 | In `crates/digitalrust-conformance/aphrodites`: `while read h f; do [ "$(git hash-object "$f")" = "$h" ] \|\| echo "$f"; done < BLOBS` | prints nothing | **Fails:** prints `Aphrodites_3_Reference_Customer_Inquiry.md` |

Known baseline: `cargo fmt --check` fails in `clients/dionysus-ui-rune`, which is deliberately not formatted ([#205](https://github.com/DafrionTech/DigitalRust/issues/205)). CI does not run it there.

Not part of CI: the collector test, `otel_collector.rs::exports_http_context_and_operations_to_a_collector`. It needs a running OpenTelemetry Collector ([how to run it](ADR-004-standards-evidence.md#reproduce)). It was not run for this record.

## 2. Before a release

- [ ] Every command above gives its expected result at the release commit, and CI is green there.
- [ ] The step 1 sheet is filled in again at the release commit, by a person who did not write the code.
- [ ] Each changed row in the [audit](README.md#audit-at-438af68-31-december-2026) has been judged by a reviewer.
- [ ] The release notes claim no level above the cumulative certified level. Today that is none.
- [ ] Active ADRs agree with the code (register policy, rule 5).
- [ ] The owner has reviewed the evidence and chosen the tag. `v0.1.0` and `v0.1.1` exist already; they do not record a server certification.

## 3. Open gaps

| Gap | Blocks | Issue |
|---|---|---|
| Independent human review of these verdicts | any claim beyond the reviewed commits | [#38](https://github.com/DafrionTech/DigitalRust/issues/38) |
| 2.10: declaring event types is optional and no reference component does it; the 500 answer of `POST /events` is untested | step 2, so level C and every level above | none; related [#48](https://github.com/DafrionTech/DigitalRust/issues/48) |
| 2.14: an absent component on a live peer is not reported as unreachable | no verdict | none |
| 3.3: a mismatched build is refused, not run unbound | step 3 | none, owner decision |
| 3.4, 3.5: the digest test compares with itself; empty and duplicate tokens accepted | no verdict | none; related [#49](https://github.com/DafrionTech/DigitalRust/issues/49) |
| 3.2 and the generator gate G1 to G7 | step 3, generated applications | [#31](https://github.com/DafrionTech/DigitalRust/issues/31) |
| Real twin host; collector run repeated by a reviewer (4.7) | step 4, T1 | [#32](https://github.com/DafrionTech/DigitalRust/issues/32), [#48](https://github.com/DafrionTech/DigitalRust/issues/48) |
| Real signature and trust | step 5 | [#33](https://github.com/DafrionTech/DigitalRust/issues/33) |
| Supervised replacement and rollback | the specified design of step 7 | [#34](https://github.com/DafrionTech/DigitalRust/issues/34) |
| Reticulum mesh in a real consumer | mesh claims | [#35](https://github.com/DafrionTech/DigitalRust/issues/35) |
| Versioned schema migrations | upgrades that keep data | [#51](https://github.com/DafrionTech/DigitalRust/issues/51) |
| Durable synchronization ledger, connected to the dispatcher | production use of concepts | [#52](https://github.com/DafrionTech/DigitalRust/issues/52) |
| Pinned Customer Inquiry reference drifted; no archgraph gate | release 0.1 of the server | [#22](https://github.com/DafrionTech/DigitalRust/issues/22) |
| Client protocol, platforms, screen reader, design review, frame rate | the client sheet | [#36](https://github.com/DafrionTech/DigitalRust/issues/36), [#37](https://github.com/DafrionTech/DigitalRust/issues/37), [#11](https://github.com/DafrionTech/DigitalRust/issues/11) |
