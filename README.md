# DigitalRust

DigitalRust is a Rust framework intended to conform to [Aphrodites 3.0](https://github.com/FreeTAKTeam/DigitalArchitectureFramework/tree/master/Aphrodites). You write a component once. It can then run as a standalone generated application, embedded in a twin host, or inside an R3AKT server.

**Status: structure only.** The crates and modules are in place. No Aphrodites component is implemented yet, and nothing here conforms to anything. Step 1 (Filmology) is next. The plan is in [docs/DigitalRust_Implementation_Specification.md](docs/DigitalRust_Implementation_Specification.md).

The first working part is concepts coordinated by declarative synchronization rules. It is described in [docs/Concepts_and_Synchronization.md](docs/Concepts_and_Synchronization.md).

## Layout

| Crate | Holds | Depends on |
|---|---|---|
| `digitalrust-core` | Identifiers, entity and relationship descriptors, operations and their endings, action keys, rule declarations, validation, the clock, the concept contract and synchronization rules | nothing outside Rust (minimum Rust 1.85) |
| `digitalrust-runtime` | The dispatcher, persistence, queries, configuration, network routing, component management, the access filter, the synchronization engine | `digitalrust-core` |
| `digitalrust-axum` | The HTTP adapter (minimum Rust 1.88) | `digitalrust-runtime` |
| `digitalrust-host` | Server assembly and Main, files, telemetry, security, installation | `digitalrust-runtime` |
| `digitalrust-codecs` | Codec registry and the JSON codec | `digitalrust-core` |
| `digitalrust-conformance` | The Aphrodites conformance runner | `digitalrust-runtime` |

Each module's first line names its component and the Aphrodites rules it serves. Phase 4 components (service management, health, translation, other codecs, federation, provisioning) get a module when a consumer needs them. Storage and broker adapters for an existing product are built in that product's own workspace, not here.

## Build

```bash
cargo build --workspace
```

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Check that the portable crates still build at their minimum Rust version:

```bash
cargo +1.85 check -p digitalrust-core -p digitalrust-codecs
```

## License

[Eclipse Public License 2.0](LICENSE).
