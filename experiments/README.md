# R3AKT Experiment Manager

From the DigitalRust repository root, build the director and open the Rune client.

```sh
cargo build --locked -p groundsim --bin hybrid_director
cargo run --locked --manifest-path clients/dionysus-ui-rune/Cargo.toml --example groundsim_hybrid
```

## Design and execute

1. Open **Template Library** and choose **Configure experiment**. The library includes A–F and the 2.1 mixed scenario I. Select a runtime version from the library. Use **Refresh templates** to discover a new file without rebuilding.
2. In **Experiment Designer**, edit parameter values, inspect measurements, and validate. You can save the resolved definition to a new file or import an earlier saved definition. To publish revised defaults, choose a new version of the same ID. Use a new ID to duplicate the template.
3. Choose **Start live** to use the existing map, time series, stock-and-flow and causal diagrams, and Director controls. Or open **Execution Monitor** and choose single, repeated, sweep or comparative execution. Repeated runs take distinct seeds. Each sweep axis accepts discrete values or a start, end and step. Add axes to explore several parameters together. The client displays the run count before enqueue. The monitor lets you set the worker count. Comparative execution accepts saved definitions with compatible measures and the same initial model, scenario, inputs and seed.
4. In **Results Explorer**, select a run to inspect its report, hypothesis outcome and intervention history. Save accepted interventions as a schedule, then supply that schedule in the Designer. **Experiment Comparison** pairs compatible runs, overlays observations at matching elapsed times and shows changed parameter values, inputs and artifact hashes.

The template library is under `experiments/templates`. Set `R3AKT_TEMPLATE_DIR` to use an additional library directory in the Rune app. Template artifact paths resolve from the repository root. Templates are declarative and use the [v1 schema](schemas/experiment-template-v1.schema.json). Saved definitions embed the resolved model bytes and are independent of revisions to the library. The Rune publisher uses a new file for each version and refuses overwrites.

## GroundSim 2.1

The Designer opens A–F on **SimManager 2.1 (60×43)**, matching the live board in PR #203. Use the board button to switch to **Original template** for the original A–F scenarios. Experiment I uses the 2.1 board with shared observation and authoritative scoring. The 2.1 fixture in `examples/groundsim/data/hybrid/simmanager-21.json` was produced from the existing armor scenario using `apply_composition` with the upstream 10/1/1 roster on both sides, then `scale_board` to 60×43. Definitions freeze the selected scenario, metamodel layers and duration. Imported definitions and replay always use their archived settings.

The live view includes the floating side panels, full-page diagrams, Help, and Red, Blue or Both Director targets. The application opens on **Live Simulation** with the simulation idle. Select **Template Library** to configure a run. For the original command-line experiments A–O, use `hybrid_director --experiment <letter>`. Mirrored arms stay in `bench_hybrid`.

## Command line

Add `--simmanager-21` when starting a standard A–F template to match the Designer’s 2.1 preset. Omitting the flag keeps the original template scenario.

Run the Baseline template with one parameter overridden:

```sh
target/debug/hybrid_director --template experiments/templates/experiment_a_baseline.json \
  --parameters '{"duration_ticks":20}'
```

To preview a multi-axis sweep, pass the batch specification and `--batch-preview`. Remove `--batch-preview` to run it.

```sh
target/debug/hybrid_director --template experiments/templates/experiment_a_baseline.json \
  --batch '{"kind":"sweep","sweep":{"axes":[{"parameter":"duration_ticks","values":{"kind":"integers","start":10,"end":30,"step":10}},{"parameter":"red_food_replenish_rate","values":{"kind":"discrete","values":[0.4,0.8]}}]}}' \
  --batch-preview
```

`--workers`, `--max-runs` and `--max-total-ticks` configure local batch limits. Defaults are two workers, 64 runs, 1,000 ticks per run and 16,000 total ticks. For scripted use, `--definition` opens a saved definition, `--save-definition FILE --validate-template` saves a resolved definition without running it, and `--schedule FILE` imports a recorded schedule. Existing `--config` remains the legacy entry point.

## Provenance and measurement

The app stores local data under `experiments/local` unless `R3AKT_RUN_STORE` is set. The CLI accepts the same path explicitly via `--run-store`. Each recorded run creates an immutable receipt under `runs`, preserved model bytes under `artifacts`, and a retained copy of the exact director build under `runners` once per executable hash.

Use `--reproduce RUN.json --run-store DIRECTORY` to verify the artifact and provider identities and create a new run whose report digest must match the original. After an upgrade, invoke the retained local director build explicitly. Reproduction reissues the accepted commands in recorded order and preserves rejected attempts. Repeated runs use different seeds to estimate variability.

Time-series elapsed time is in simulation seconds. SD time is the XMILE clock. Each measurement declares where sampling starts and requires complete coverage after that point. GroundSim service availability starts at tick one, after Simlin has computed its service auxiliary. Duration metrics use the preceding sample over each interval, recovery uses the first crossing back to the threshold, integrals use trapezoidal interpolation, and percentiles interpolate between adjacent ranked samples. The 95% interval is a seed-level Student-t interval. A confidence interval requires at least two independent values. Missing results stay missing. A simulated hypothesis outcome is evidence about the model and configuration.

Batch admission requires one-tick coordination and one-tick bindings. GroundSim recovery and conservation depend on the tested resource conditions. [Qualification evidence](../docs/simulation/experiment-manager-plan.md#engine-qualification-and-admission)

## Dafrion reuse

The hybrid crate owns template resolution, execution planning and measurement analysis. A host supplies model artifacts, domain rules, provider identity, intervention permissions, and storage. The service desk pilot has no dependency on GroundSim. It compares restoration at two and six ticks using the same template and report types:

```sh
cargo run --locked -p digitalrust-simulation-hybrid --example service_management
```

The pilot uses a single service desk and a request backlog. A future Dafrion host can supply DAF-derived metamodels and XMILE capacity or inventory models to the same interfaces. Integration with Dafrion Core, host authorization, and enterprise model validation are separate integration work. [ADR-030](../docs/adr/ADR-030-experiment-manager.md)
