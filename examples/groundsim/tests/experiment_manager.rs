use digitalrust_simulation_hybrid::{
    ExperimentConfig,
    analysis::{HypothesisOutcome, summarize_independent},
    runs::{ExecutionState, ResourceLimits, SweepAxis, SweepValues},
    templates::{Parameters, TemplateLibrary},
};
use groundsim::experiment_manager::{self, ArchivedRun, FileRunStore, Providers, prepare};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn run_director(root: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hybrid_director"))
        .current_dir(root)
        .args(arguments)
        .output()
        .expect("run Exercise Director binary")
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn paths(output: &str) -> Vec<&str> {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("ARCHIVE|"))
        .collect()
}

#[test]
fn external_templates_preserve_original_default_configs() {
    let root = root();
    let library = TemplateLibrary::discover(&root.join("experiments/templates")).unwrap();
    assert!(library.errors.is_empty(), "{:?}", library.errors);
    assert_eq!(library.templates.len(), 7);
    for (path, template) in library.templates {
        let original: ExperimentConfig =
            serde_json::from_slice(&fs::read(root.join(template.base_config)).unwrap()).unwrap();
        let run = prepare(&root, &path, &Parameters::new()).unwrap();
        assert_eq!(run.definition.config, original, "{}", path.display());
        let providers = Providers {
            red: "utility".into(),
            blue: "utility".into(),
        };
        let mut coordinator =
            experiment_manager::coordinator(&run, &providers, experiment_manager::Silent, true)
                .unwrap();
        let summary = coordinator.run_accelerated().unwrap();
        assert_eq!(summary.total_ticks, original.duration_ticks);
        assert_eq!(summary.seed, original.seed);
    }
}

#[test]
fn a_new_template_is_discovered_and_validated_from_disk() {
    let root = root();
    let directory = tempfile::tempdir().unwrap();
    let original_path = root.join("experiments/templates/experiment_a_baseline.json");
    let mut template: serde_json::Value =
        serde_json::from_slice(&fs::read(original_path).unwrap()).unwrap();
    template["id"] = json!("local-variant");
    let path = directory.path().join("variant.json");
    fs::write(&path, serde_json::to_vec(&template).unwrap()).unwrap();
    let library = TemplateLibrary::discover(directory.path()).unwrap();
    assert_eq!(library.templates[0].1.id, "local-variant");
    let invalid = Parameters::from([("duration_ticks".into(), json!(0))]);
    assert!(prepare(&root, &path, &invalid).is_err());
    let valid = Parameters::from([
        ("duration_ticks".into(), json!(6)),
        ("red_init_food".into(), json!(22.5)),
    ]);
    let run = prepare(&root, &path, &valid).unwrap();
    assert_eq!(run.definition.config.duration_ticks, 6);
    assert_eq!(run.definition.config.initial_inputs["red_init_food"], 22.5);

    let unavailable = Parameters::from([("information_availability".into(), json!("unavailable"))]);
    let f = prepare(
        &root,
        &root.join("experiments/templates/experiment_f_incomplete_info.json"),
        &unavailable,
    )
    .unwrap();
    let providers = Providers {
        red: "utility".into(),
        blue: "utility".into(),
    };
    let mut coordinator =
        experiment_manager::coordinator(&f, &providers, experiment_manager::Silent, true).unwrap();
    coordinator.start().unwrap();
    coordinator.step().unwrap();
    assert!(!f.definition.observations_available);
    assert!(
        coordinator.simulation.world.entities["env"]
            .beliefs
            .contains_key("red_food")
    );
    assert!(
        !coordinator.simulation.world.entities["env"]
            .beliefs
            .contains_key("delayed_red_food")
    );
}

#[test]
fn director_runs_replays_and_batches_with_immutable_local_receipts() {
    let root = root();
    let directory = tempfile::tempdir().unwrap();
    let store = FileRunStore(directory.path().to_owned());
    let store_path = directory.path().to_str().unwrap();
    let template = "experiments/templates/experiment_e_human_intervention.json";
    let baseline = success(run_director(
        &root,
        &[
            "--template",
            template,
            "--parameters",
            r#"{"duration_ticks":16}"#,
            "--run-store",
            store_path,
        ],
    ));
    let first = paths(&baseline)[0];
    let read =
        |path: &str| serde_json::from_slice::<ArchivedRun>(&fs::read(path).unwrap()).unwrap();
    let original = read(first);
    let runner = directory
        .path()
        .join("runners")
        .join(&original.manifest.runtime.executable_sha256);
    assert!(runner.is_file());
    let replay = success(
        Command::new(&runner)
            .current_dir(&root)
            .args(["--reproduce", first, "--run-store", store_path])
            .output()
            .unwrap(),
    );
    let replayed = read(paths(&replay)[0]);
    assert_ne!(original.manifest.run_id, replayed.manifest.run_id);
    assert_eq!(
        original.manifest.report_sha256,
        replayed.manifest.report_sha256
    );
    assert_eq!(original.manifest.interventions.len(), 3);
    assert_eq!(
        original.manifest.interventions,
        replayed.manifest.interventions
    );
    assert!(
        original.result.as_ref().unwrap().measurements["accepted_interventions"]
            .value
            .is_some()
    );

    let template = "experiments/templates/experiment_a_baseline.json";
    let repeated = success(run_director(
        &root,
        &[
            "--template",
            template,
            "--parameters",
            r#"{"duration_ticks":4}"#,
            "--run-store",
            store_path,
            "--batch",
            r#"{"kind":"repeated","seeds":[17,21,30]}"#,
        ],
    ));
    let results: Vec<_> = paths(&repeated).into_iter().map(read).collect();
    assert_eq!(results.len(), 3);
    assert!(
        results
            .iter()
            .all(|r| r.manifest.status == ExecutionState::Completed)
    );
    assert_eq!(
        results
            .iter()
            .map(|r| r.manifest.definition.config.seed)
            .collect::<BTreeSet<_>>(),
        [17, 21, 30].into()
    );
    assert!(
        results
            .iter()
            .all(|run| store.archive_path(&run.manifest.run_id).is_file())
    );

    let model = &original.manifest.definition.artifact_hashes["sd_model"];
    fs::write(directory.path().join("artifacts").join(model), "corrupted").unwrap();
    let refused = run_director(&root, &["--reproduce", first, "--run-store", store_path]);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("artifact hashes")
            || String::from_utf8_lossy(&refused.stderr).contains("immutable manifest")
    );
}

#[test]
fn sweep_counts_products_and_bounds_intervals() {
    let sweep = digitalrust_simulation_hybrid::runs::ParameterSweep {
        axes: vec![
            SweepAxis {
                parameter: "duration_ticks".into(),
                values: SweepValues::Integers {
                    start: 10,
                    end: 20,
                    step: 5,
                },
            },
            SweepAxis {
                parameter: "red_food_replenish_rate".into(),
                values: SweepValues::Decimals {
                    start: 0.1,
                    end: 0.3,
                    step: 0.1,
                },
            },
        ],
    };
    let rows = sweep
        .expand(&Parameters::new(), ResourceLimits::default())
        .unwrap();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[8]["red_food_replenish_rate"], json!(0.3));
    assert!(
        sweep
            .expand(
                &Parameters::new(),
                ResourceLimits {
                    max_runs: 8,
                    ..ResourceLimits::default()
                }
            )
            .is_err()
    );
    let estimate = summarize_independent([None, Some(2.0), Some(4.0), Some(6.0)]);
    assert_eq!(estimate.mean, Some(4.0));
    assert_eq!(estimate.sample_sd, Some(2.0));
    assert_eq!(estimate.missing, 1);
    assert!(estimate.confidence_95.is_some());
    assert_ne!(
        HypothesisOutcome::Supported,
        HypothesisOutcome::Inconclusive
    );
}

#[test]
fn simmanager_profile_archives_and_replays_the_scaled_board() {
    let root = root();
    let temp = tempfile::tempdir().unwrap();
    let store = temp.path().to_str().unwrap();
    let output = success(run_director(
        &root,
        &[
            "--template",
            "experiments/templates/experiment_a_baseline.json",
            "--simmanager-21",
            "--parameters",
            r#"{"duration_ticks":3}"#,
            "--stream",
            "--run-store",
            store,
            "--red-ai",
            "mlp5-21+kinds",
        ],
    ));
    let first = output.lines().next().unwrap();
    assert!(first.contains("grid_w=60|grid_h=43"));
    for side in ["red", "blue"] {
        for (metric, count) in [("units", 10), ("armored", 1), ("aerial", 1)] {
            assert!(first.contains(&format!("abm.{side}_alive_{metric}={count}.000")));
        }
    }
    let path = paths(&output)[0];
    let replay = success(run_director(
        &root,
        &["--reproduce", path, "--run-store", store],
    ));
    let read = |file: &str| {
        serde_json::from_slice::<ArchivedRun>(&fs::read(file).unwrap())
            .unwrap()
            .manifest
    };
    let original = read(path);
    assert!(original.definition.template.id.ends_with("-simmanager21"));
    assert!(
        original
            .runtime
            .decision_providers
            .iter()
            .any(|p| p.id.contains("mlp5-21+kinds") && p.weight_sha256.is_some())
    );
    assert_eq!(
        original.report_sha256,
        read(paths(&replay)[0]).report_sha256
    );
}
