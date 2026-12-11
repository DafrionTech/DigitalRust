# GroundSim reference application

GroundSim is a synthetic game, not a tactical simulator. Two groups of five units move on a fictional 10 × 10 grid and gain points through an abstract interaction in a shared zone. Units select their highest-priority unblocked active goal and move toward its configured zone; group goals depend on their subordinate unit goals. Goals stop the run when all are resolved, or at the scenario's 300-tick limit (one second per tick by default). Domain behavior and rules are in this application; JSON files hold the external metamodel and initial scenario.

From the repository root:

```sh
cargo run -p groundsim -- --journal /tmp/groundsim.sqlite
cargo run -p groundsim -- --daf --journal /tmp/daf-simulation.sqlite
cargo run -p groundsim -- --fast --journal /tmp/groundsim-fast.sqlite
cargo run -p groundsim -- --console-only
```

The console emits JSON events. Type `pause`, `resume`, or `stop` followed by Enter. A unique run ID and exercise scope are generated automatically. Use `--run-id ID` to specify one (ASCII letters, digits, dot, underscore and hyphen only); use a fresh ID for each run. `--model FILE` and `--scenario FILE` load alternate JSON. `--daf` selects the independent DAF-inspired example's behavior and rules; `--fast` runs without wall-clock delays. `--console-only` publishes to the console without opening a Fabric journal, so it cannot be combined with `--journal` or `--run-id`. If a Fabric publication fails, the app reports the affected sequence and error on stderr when available, then keeps the simulation running in console-only mode. Closing the console output does not stop the simulation. Events from that point are not delivered to Fabric and are not retried.

The journal is a local Fabric broker, not a network service. The runtime does not require a visualization client. See [the architecture and qualification report](../../docs/simulation/README.md) for limitations and the RCH migration plan.

To observe a run from another process through the local broker, start a named run and then launch the observer with the same journal and ID:

```sh
cargo run -p groundsim -- --daf --journal /tmp/daf-observer.sqlite --run-id demonstration
cargo run -p groundsim --bin observe -- /tmp/daf-observer.sqlite demonstration
```

The observer reads from the earliest event still retained, prints events and exits after `simulation.stopped`. Acknowledged events may already have been pruned, so a later observer cannot necessarily reconstruct the initial state. Each invocation creates a durable consumer ID; disconnected consumers can pin the journal and eventually exhaust its capacity. This is a diagnostic observer: it acknowledges a batch before printing, so console output is not a durable processing guarantee.
