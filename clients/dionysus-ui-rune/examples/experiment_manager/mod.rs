//! Rune views for the local Experiment Manager. The director owns run execution and receipts.

use super::{
    ArchitectureView, LiveSession, Page, Skin, StreamMsg, architecture_view, bar, line_chart,
};
use digitalrust_simulation_hybrid::{
    analysis::{ExperimentComparison, ExperimentResult, summarize_independent},
    runs::{
        ExecutionMode, ExecutionState, ParameterSweep, ResourceLimits, RunManifest, RunProgress,
        SweepAxis, SweepValues,
    },
    templates::{
        ExperimentTemplate, MeasurementSource, ParameterDefinition, ParameterType, Parameters,
        TemplateLibrary,
    },
};
use dionysus_visualization::charts::{Chart, Series};
use rune::{El, ScrollSpec, TextEdit, col, row, text};
use rune_kit::{Button, ButtonVariant, TextInput};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Live,
    Library,
    Designer,
    Monitor,
    Results,
    Comparison,
}

const VIEWS: [(View, &str); 6] = [
    (View::Live, "Live Simulation"),
    (View::Library, "Template Library"),
    (View::Designer, "Experiment Designer"),
    (View::Monitor, "Execution Monitor"),
    (View::Results, "Results Explorer"),
    (View::Comparison, "Experiment Comparison"),
];

pub struct SavedResult {
    path: PathBuf,
    manifest: RunManifest,
    result: Option<ExperimentResult>,
}

struct SweepEditor {
    parameter: TextEdit,
    discrete: TextEdit,
    start: TextEdit,
    end: TextEdit,
    step: TextEdit,
}

impl SweepEditor {
    fn new(parameter: &str) -> Self {
        Self {
            parameter: edit(parameter),
            discrete: TextEdit::default(),
            start: edit("10"),
            end: edit("40"),
            step: edit("10"),
        }
    }

    fn axis(&self, template: &ExperimentTemplate) -> Result<SweepAxis, String> {
        let name = self.parameter.text.trim();
        let parameter = template
            .parameters
            .iter()
            .find(|parameter| parameter.id == name)
            .ok_or_else(|| format!("Unknown sweep parameter '{name}'."))?;
        let values = if self.discrete.text.trim().is_empty() {
            let parse_integer = |edit: &TextEdit| {
                edit.text
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "Invalid integer sweep interval.")
            };
            let parse_decimal = |edit: &TextEdit| {
                edit.text
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "Invalid decimal sweep interval.")
            };
            match parameter.kind {
                ParameterType::Integer => SweepValues::Integers {
                    start: parse_integer(&self.start)?,
                    end: parse_integer(&self.end)?,
                    step: self
                        .step
                        .text
                        .trim()
                        .parse()
                        .map_err(|_| "Invalid integer step.")?,
                },
                ParameterType::Decimal => SweepValues::Decimals {
                    start: parse_decimal(&self.start)?,
                    end: parse_decimal(&self.end)?,
                    step: parse_decimal(&self.step)?,
                },
                _ => return Err("Enter discrete values for this parameter type.".into()),
            }
        } else {
            let values = split_values(&self.discrete.text)
                .map(|value| {
                    parse_field(parameter, value)?.ok_or_else(|| "Missing sweep value.".to_owned())
                })
                .collect::<Result<_, _>>()?;
            SweepValues::Discrete { values }
        };
        Ok(SweepAxis {
            parameter: name.into(),
            values,
        })
    }
}

pub struct Manager {
    pub view: View,
    root: PathBuf,
    template_directory: PathBuf,
    store: PathBuf,
    library: TemplateLibrary,
    selected: Option<usize>,
    fields: Vec<TextEdit>,
    source_path: TextEdit,
    definition_path: TextEdit,
    template_id: TextEdit,
    template_version: TextEdit,
    template_name: TextEdit,
    seeds: TextEdit,
    sweep_axes: Vec<SweepEditor>,
    comparison_definition: TextEdit,
    workers: TextEdit,
    schedule_path: TextEdit,
    mode: u8,
    simmanager: bool,
    loaded_definition: Option<PathBuf>,
    pub job: Option<LiveSession>,
    progress: BTreeMap<String, RunProgress>,
    history: Vec<SavedResult>,
    left: Option<usize>,
    right: Option<usize>,
    metric: Option<String>,
    status: String,
}

fn edit(value: impl Into<String>) -> TextEdit {
    TextEdit::new(value)
}

fn path_field(root: &Path, value: &TextEdit) -> PathBuf {
    root.join(value.text.trim())
}

impl Manager {
    pub fn new(root: &Path) -> Self {
        let template_directory = std::env::var_os("R3AKT_TEMPLATE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("experiments/templates"));
        let store = std::env::var_os("R3AKT_RUN_STORE")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("experiments/local"));
        let mut manager = Self {
            view: View::Live,
            root: root.to_path_buf(),
            template_directory,
            store,
            library: TemplateLibrary::default(),
            selected: None,
            fields: Vec::new(),
            source_path: TextEdit::default(),
            definition_path: edit("experiments/local/definitions/experiment.json"),
            template_id: TextEdit::default(),
            template_version: TextEdit::default(),
            template_name: TextEdit::default(),
            seeds: edit("42, 43, 44"),
            sweep_axes: vec![SweepEditor::new("duration_ticks")],
            comparison_definition: TextEdit::default(),
            workers: edit("2"),
            schedule_path: TextEdit::default(),
            mode: 0,
            simmanager: true,
            loaded_definition: None,
            job: None,
            progress: BTreeMap::new(),
            history: Vec::new(),
            left: None,
            right: None,
            metric: None,
            status: String::new(),
        };
        manager.refresh_library();
        manager.refresh_results();
        manager
    }

    fn refresh_library(&mut self) {
        let prior = self.current().map(|(path, _)| path.clone());
        match TemplateLibrary::discover(&self.template_directory) {
            Ok(library) => {
                self.status = library.errors.join("\n");
                let next = prior
                    .and_then(|path| library.templates.iter().position(|entry| entry.0 == path))
                    .or_else(|| (!library.templates.is_empty()).then_some(0));
                let same = self
                    .selected
                    .and_then(|i| self.library.templates.get(i))
                    .zip(next.and_then(|i| library.templates.get(i)))
                    .is_some_and(|(old, new)| {
                        old.0 == new.0
                            && serde_json::to_value(&old.1).ok()
                                == serde_json::to_value(&new.1).ok()
                    });
                self.library = library;
                if let Some(index) = next {
                    if same {
                        self.selected = Some(index);
                    } else {
                        self.select(index);
                    }
                } else {
                    self.selected = None;
                }
            }
            Err(error) => self.status = error,
        }
    }

    fn refresh_results(&mut self) {
        let remembered = self
            .left
            .and_then(|index| self.history.get(index))
            .map(|entry| entry.path.clone());
        let remembered_right = self
            .right
            .and_then(|index| self.history.get(index))
            .map(|entry| entry.path.clone());
        let Ok(directory) = fs::read_dir(self.store.join("runs")) else {
            return;
        };
        let mut paths: Vec<_> = directory
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        paths.sort_by(|a, b| b.cmp(a));
        self.history = paths
            .into_iter()
            .take(256)
            .filter_map(|path| {
                let value: Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
                Some(SavedResult {
                    path,
                    manifest: serde_json::from_value(value["manifest"].clone()).ok()?,
                    result: serde_json::from_value(value["result"].clone()).ok()?,
                })
            })
            .collect();
        self.left = remembered
            .and_then(|path| self.history.iter().position(|entry| entry.path == path))
            .or_else(|| (!self.history.is_empty()).then_some(0));
        self.right = remembered_right
            .and_then(|path| self.history.iter().position(|entry| entry.path == path))
            .or_else(|| (self.history.len() > 1).then_some(1));
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.loaded_definition = None;
        let (_, template) = &self.library.templates[index];
        self.fields = template
            .parameters
            .iter()
            .map(|parameter| {
                edit(
                    parameter
                        .default
                        .as_ref()
                        .map(format_field)
                        .unwrap_or_default(),
                )
            })
            .collect();
        self.template_id = edit(&template.id);
        self.template_version = edit(&template.version);
        self.template_name = edit(&template.name);
    }

    fn current(&self) -> Option<&(PathBuf, ExperimentTemplate)> {
        self.library.templates.get(self.selected?)
    }

    fn parameters(&self) -> Result<Parameters, String> {
        let (_, template) = self.current().ok_or("Select a template.")?;
        template
            .parameters
            .iter()
            .zip(&self.fields)
            .filter_map(
                |(parameter, field)| match parse_field(parameter, &field.text) {
                    Ok(Some(value)) => Some(Ok((parameter.id.clone(), value))),
                    Ok(None) => None,
                    Err(error) => Some(Err(error)),
                },
            )
            .collect()
    }

    fn validate_local(&self) -> Result<Parameters, String> {
        let (_, template) = self.current().ok_or("Select a template.")?;
        let values = self.parameters()?;
        template.instantiate(&template.read_artifacts(&self.root)?, &values)?;
        Ok(values)
    }

    fn standard_scenario(&self) -> bool {
        self.loaded_definition.is_none()
            && self.current().is_some_and(|(_, t)| {
                t.domain == "groundsim"
                    && t.model_references.scenario
                        == "examples/groundsim/data/hybrid/ground-hybrid-scenario.json"
            })
    }

    pub fn arguments(&self, command: &mut Command) -> Result<(), String> {
        command
            .arg("--library-root")
            .arg(&self.root)
            .arg("--run-store")
            .arg(&self.store);
        if let Some(path) = &self.loaded_definition {
            command.arg("--definition").arg(path);
        } else {
            let (path, _) = self.current().ok_or("Select a template.")?;
            let values = self.validate_local()?;
            if self.simmanager && self.standard_scenario() {
                command.arg("--simmanager-21");
            }
            command
                .arg("--template")
                .arg(path)
                .arg("--parameters")
                .arg(serde_json::to_string(&values).map_err(|error| error.to_string())?);
        }
        if !self.schedule_path.text.trim().is_empty() {
            command
                .arg("--schedule")
                .arg(path_field(&self.root, &self.schedule_path));
        }
        Ok(())
    }

    pub fn live_config(
        &self,
    ) -> Result<(String, digitalrust_simulation_hybrid::ExperimentConfig), String> {
        if let Some(path) = &self.loaded_definition {
            let value: Value =
                serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
                    .map_err(|error| error.to_string())?;
            let def = &value["definition"];
            let name = def["template"]["name"]
                .as_str()
                .ok_or("Invalid saved definition.")?;
            let config =
                serde_json::from_value(def["config"].clone()).map_err(|e| e.to_string())?;
            return Ok((name.into(), config));
        }
        let (_, template) = self.current().ok_or("Select a template.")?;
        let values = self.validate_local()?;
        let definition = template.instantiate(&template.read_artifacts(&self.root)?, &values)?;
        Ok((template.name.clone(), definition.config))
    }

    /// The board the next live run plays on, from the scenario the director will load: a saved
    /// definition's archived scenario, the SimManager 2.1 board, or the template's scenario.
    pub fn board(&self) -> Result<(i64, i64), String> {
        let scenario: Vec<u8> = if let Some(path) = &self.loaded_definition {
            let value: Value =
                serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
                    .map_err(|error| error.to_string())?;
            serde_json::from_value(value["artifacts"]["scenario"].clone())
                .map_err(|_| "The saved definition has no scenario artifact.")?
        } else if self.simmanager && self.standard_scenario() {
            fs::read(
                self.root
                    .join("examples/groundsim/data/hybrid/simmanager-21.json"),
            )
            .map_err(|error| error.to_string())?
        } else {
            let (_, template) = self.current().ok_or("Select a template.")?;
            template
                .read_artifacts(&self.root)?
                .remove("scenario")
                .ok_or("The template has no scenario.")?
        };
        board_of(&scenario)
    }

    pub fn set_number(&mut self, parameter: &str, value: u64) {
        if let Some(index) = self
            .current()
            .and_then(|(_, t)| t.parameters.iter().position(|p| p.id == parameter))
        {
            self.fields[index] = edit(value.to_string());
        }
    }

    fn worker_count(&self) -> Result<usize, String> {
        self.workers
            .text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|count| (1..=ResourceLimits::default().max_runs).contains(count))
            .ok_or_else(|| "Enter a positive worker count within the run limit.".into())
    }

    fn mode(&self) -> Result<(ExecutionMode, usize), String> {
        let limits = ResourceLimits {
            max_workers: self.worker_count()?,
            ..ResourceLimits::default()
        };
        match self.mode {
            0 => Ok((ExecutionMode::Single, 1)),
            1 => {
                let seeds = split_values(&self.seeds.text)
                    .map(|seed| {
                        seed.parse::<u64>()
                            .map_err(|_| format!("Invalid random seed '{seed}'."))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if seeds.is_empty()
                    || seeds.len() > limits.max_runs
                    || seeds.iter().collect::<BTreeSet<_>>().len() != seeds.len()
                {
                    return Err("Enter distinct seeds within the batch run limit.".into());
                }
                let count = seeds.len();
                Ok((ExecutionMode::Repeated { seeds }, count))
            }
            2 => {
                let (_, template) = self.current().ok_or("Select a template.")?;
                if self.loaded_definition.is_some() {
                    return Err("Choose a template to run a sweep.".into());
                }
                let sweep = ParameterSweep {
                    axes: self
                        .sweep_axes
                        .iter()
                        .map(|entry| entry.axis(template))
                        .collect::<Result<_, _>>()?,
                };
                let rows = sweep.expand(&self.parameters()?, limits)?;
                let artifacts = template.read_artifacts(&self.root)?;
                let ticks = rows.iter().try_fold(0u64, |ticks, values| {
                    let definition = template.instantiate(&artifacts, values)?;
                    ticks
                        .checked_add(definition.config.duration_ticks)
                        .ok_or_else(|| "Total ticks overflow.".to_owned())
                })?;
                if ticks > limits.max_total_ticks {
                    return Err("Sweep exceeds the total tick limit.".into());
                }
                Ok((ExecutionMode::Sweep { sweep }, rows.len()))
            }
            _ => {
                let count = split_values(&self.comparison_definition.text).count();
                if count == 0 || count >= limits.max_runs {
                    return Err(
                        "Choose one or more comparison definitions within the run limit.".into(),
                    );
                }
                Ok((ExecutionMode::Comparative, count + 1))
            }
        }
    }

    pub fn track_archive(&mut self) {
        self.refresh_results();
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut closed = false;
        let mut archive = false;
        if let Some(job) = &mut self.job {
            while let Ok(message) = job.rx.try_recv() {
                changed = true;
                match message {
                    StreamMsg::Closed => {
                        let status = job.child.wait().ok();
                        if status.is_some_and(|status| status.success()) && self.status.is_empty() {
                            self.status = "Finished.".into();
                        } else if self.status.is_empty() {
                            self.status = "The director exited without a success receipt.".into();
                        }
                        closed = true;
                    }
                    StreamMsg::Stderr(message) => self.status = message,
                    StreamMsg::Line(line) => {
                        if let Some(progress) = line.strip_prefix("RUN|") {
                            if let Ok(progress) = serde_json::from_str::<RunProgress>(progress) {
                                self.progress.insert(progress.id.clone(), progress);
                            }
                        } else if line.starts_with("ARCHIVE|") {
                            archive = true;
                        } else if self.progress.is_empty() && line.starts_with("VALIDATED") {
                            self.status = "Validated.".into();
                        }
                    }
                }
            }
        }
        if closed {
            self.job = None;
        }
        if archive || closed {
            self.refresh_results();
        }
        changed
    }

    fn send(&mut self, command: &str) {
        if let Some(job) = &mut self.job {
            job.send(command);
        }
    }
}

impl Page {
    fn start_manager_command(&mut self, command: Command, view: View) {
        if self.manager.job.is_some() {
            self.manager.status = "Finish the current background command first.".into();
            return;
        }
        self.manager.status.clear();
        match LiveSession::spawn(command) {
            Ok(job) => {
                self.manager.job = Some(job);
                self.manager.view = view;
            }
            Err(error) => self.manager.status = error.to_string(),
        }
    }

    fn run_batch(&mut self) {
        let mut command = self.director_command();
        let run = (|| -> Result<(), String> {
            let (mode, _) = self.manager.mode()?;
            self.manager.arguments(&mut command)?;
            command
                .arg("--batch")
                .arg(serde_json::to_string(&mode).map_err(|error| error.to_string())?);
            command
                .arg("--workers")
                .arg(self.manager.worker_count()?.to_string());
            if matches!(mode, ExecutionMode::Comparative) {
                for path in split_values(&self.manager.comparison_definition.text) {
                    command
                        .arg("--compare-definition")
                        .arg(self.manager.root.join(path));
                }
            }
            Ok(())
        })();
        match run {
            Ok(()) => {
                self.manager.progress.clear();
                self.start_manager_command(command, View::Monitor);
            }
            Err(error) => self.manager.status = error,
        }
    }

    fn save_or_validate_definition(&mut self, save: bool) {
        let mut command = self.director_command();
        match self.manager.arguments(&mut command) {
            Ok(()) => {
                command.arg("--validate-template");
                if save {
                    command.arg("--save-definition").arg(path_field(
                        &self.manager.root,
                        &self.manager.definition_path,
                    ));
                }
                self.start_manager_command(command, View::Designer);
            }
            Err(error) => self.manager.status = error,
        }
    }

    fn reproduce_result(&mut self) {
        let Some(result) = self
            .manager
            .left
            .and_then(|index| self.manager.history.get(index))
        else {
            return;
        };
        let mut command = self.director_command();
        command
            .arg("--reproduce")
            .arg(&result.path)
            .arg("--run-store")
            .arg(&self.manager.store);
        self.manager.progress.clear();
        self.start_manager_command(command, View::Monitor);
    }

    fn export_schedule(&mut self) {
        let manager = &mut self.manager;
        let result = (|| -> Result<(), String> {
            if manager.schedule_path.text.trim().is_empty() {
                return Err("Enter a destination for the intervention schedule.".into());
            }
            let selected = manager
                .left
                .and_then(|index| manager.history.get(index))
                .ok_or("Select a recorded run.")?;
            let accepted: Vec<_> = selected
                .manifest
                .interventions
                .iter()
                .filter(|item| item.accepted)
                .map(|item| digitalrust_simulation_hybrid::HumanIntervention {
                    id: item.id.clone(),
                    tick: item.tick,
                    actor: item.actor.clone(),
                    command: item.command.clone(),
                    note: item.note.clone(),
                })
                .collect();
            let path = path_field(&manager.root, &manager.schedule_path);
            write_new(
                &path,
                &serde_json::to_vec_pretty(&accepted).map_err(|error| error.to_string())?,
            )
        })();
        manager.status = result.map_or_else(|e| e, |_| "Intervention schedule saved.".into());
    }

    fn publish_template(&mut self, import: bool, export: bool) {
        let manager = &mut self.manager;
        let result = (|| -> Result<(), String> {
            let template = if import {
                ExperimentTemplate::from_json(
                    &fs::read(path_field(&manager.root, &manager.source_path))
                        .map_err(|error| error.to_string())?,
                )?
            } else {
                let mut template = manager.current().ok_or("Select a template.")?.1.clone();
                if !export {
                    let values = manager.validate_local()?;
                    template.id = manager.template_id.text.trim().into();
                    template.version = manager.template_version.text.trim().into();
                    template.name = manager.template_name.text.trim().into();
                    for parameter in &mut template.parameters {
                        if let Some(value) = values.get(&parameter.id)
                            && parameter.default.as_ref() != Some(value)
                        {
                            parameter.default = Some(value.clone());
                            for binding in &mut parameter.bindings {
                                binding.use_base_at_default = false;
                            }
                        }
                    }
                }
                template
            };
            template.validate()?;
            if !export
                && manager.library.templates.iter().any(|(_, existing)| {
                    existing.id == template.id && existing.version == template.version
                })
            {
                return Err(
                    "That template ID and version already exist. Choose a new version or ID."
                        .into(),
                );
            }
            let path = if export {
                path_field(&manager.root, &manager.source_path)
            } else {
                manager
                    .template_directory
                    .join(format!("{}@{}.json", template.id, template.version))
            };
            let bytes = serde_json::to_vec_pretty(&template).map_err(|error| error.to_string())?;
            write_new(&path, &bytes)
        })();
        manager.refresh_library();
        manager.status = result.map_or_else(|error| error, |_| "Template saved.".into());
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Missing destination.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or("Missing destination file name.")?;
    let temporary = parent.join(format!(
        ".{}.{}.pending",
        name.to_string_lossy(),
        std::process::id()
    ));
    let mut file = fs::File::create_new(&temporary).map_err(|error| error.to_string())?;
    let operation = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::hard_link(&temporary, path)
    })();
    let _ = fs::remove_file(temporary);
    operation.map_err(|error| error.to_string())
}

fn split_values(text: &str) -> impl Iterator<Item = &str> {
    text.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Width and height of a scenario's `Environment` piece.
fn board_of(scenario: &[u8]) -> Result<(i64, i64), String> {
    let value: Value = serde_json::from_slice(scenario).map_err(|error| error.to_string())?;
    value["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|entity| entity["kind"] == "Environment")
        .and_then(|entity| {
            let p = &entity["properties"];
            Some((p["width"].as_i64()?, p["height"].as_i64()?))
        })
        .ok_or_else(|| "The scenario has no Environment board size.".into())
}

fn format_field(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn parse_field(spec: &ParameterDefinition, text: &str) -> Result<Option<Value>, String> {
    let text = text.trim();
    if text.is_empty() {
        return if spec.required {
            Err(format!("{} is required.", spec.label))
        } else {
            Ok(None)
        };
    }
    let error = || format!("{} has an invalid value.", spec.label);
    let value = match spec.kind {
        ParameterType::Integer => text
            .parse::<u64>()
            .map(Value::from)
            .or_else(|_| text.parse::<i64>().map(Value::from))
            .map_err(|_| error())?,
        ParameterType::Decimal => Value::from(text.parse::<f64>().map_err(|_| error())?),
        ParameterType::Boolean => Value::from(text.parse::<bool>().map_err(|_| error())?),
        ParameterType::String | ParameterType::Enum => Value::from(text),
    };
    spec.validate(&value)?;
    Ok(Some(value))
}

fn label(message: impl Into<String>, skin: &Skin) -> El {
    text(message.into())
        .font(skin.ty.body)
        .color(skin.c.text_strong)
        .wrap()
}

fn title(message: impl Into<String>, skin: &Skin) -> El {
    dionysus_ui_rune::render::heading(message.into(), skin)
}

fn action(label: impl Into<String>, callback: impl Fn(&mut Page) + 'static, skin: &Skin) -> El {
    Button::new(label.into()).on_press(callback).build(skin)
}

pub fn field(
    label_text: &str,
    value: &TextEdit,
    project: impl Fn(&mut Page) -> &mut TextEdit + 'static,
    skin: &Skin,
) -> El {
    col().gap(4.0).child(label(label_text, skin)).child(
        TextInput::new(value)
            .label(label_text)
            .on_edit(project)
            .build(skin),
    )
}

pub fn navigation(page: &Page, skin: &Skin) -> El {
    row()
        .gap(6.0)
        .children(VIEWS.into_iter().map(|(view, name)| {
            Button::new(name)
                .variant(if page.manager.view == view {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |page: &mut Page| {
                    page.manager.view = view;
                    if view == View::Results || view == View::Comparison {
                        page.manager.refresh_results();
                    }
                })
                .build(skin)
        }))
}

pub fn view(page: &Page, skin: &Skin) -> El {
    let manager = &page.manager;
    let body = match manager.view {
        View::Library => library(manager, skin),
        View::Designer => designer(manager, skin),
        View::Monitor => monitor(manager, skin),
        View::Results | View::Comparison => results(page, skin),
        View::Live => col(),
    };
    col()
        .w_full()
        .h_full()
        .padding(18.0)
        .gap(12.0)
        .fill(skin.c.page)
        .child(title("R3AKT Experiment Manager", skin))
        .child(navigation(page, skin))
        .child(
            body.grow(1.0)
                .min_h(0.0)
                .key(format!("manager-{:?}", manager.view))
                .scroll(ScrollSpec {
                    stick_bottom: false,
                }),
        )
        .child(label(&manager.status, skin))
}

fn library(manager: &Manager, skin: &Skin) -> El {
    col()
        .gap(12.0)
        .child(
            row()
                .gap(8.0)
                .child(action(
                    "Refresh templates",
                    |p| p.manager.refresh_library(),
                    skin,
                ))
                .child(action(
                    "Import template",
                    |p| p.publish_template(true, false),
                    skin,
                ))
                .child(action(
                    "Export selected",
                    |p| p.publish_template(false, true),
                    skin,
                )),
        )
        .child(field(
            "Import or export template path",
            &manager.source_path,
            |p| &mut p.manager.source_path,
            skin,
        ))
        .children(
            manager
                .library
                .templates
                .iter()
                .enumerate()
                .map(|(index, (_, template))| {
                    col()
                        .gap(4.0)
                        .padding(10.0)
                        .fill(skin.c.layer_01)
                        .child(title(
                            format!("{} · {}", template.name, template.version),
                            skin,
                        ))
                        .child(label(
                            format!("{} · {}", template.category, template.domain),
                            skin,
                        ))
                        .child(label(&template.description, skin))
                        .child(label(&template.hypothesis.description, skin))
                        .child(
                            row().child(
                                action(
                                    "Configure experiment",
                                    move |p| {
                                        p.manager.select(index);
                                        p.manager.view = View::Designer;
                                    },
                                    skin,
                                )
                                .key(format!("configure-{}", template.id)),
                            ),
                        )
                }),
        )
}

fn designer(manager: &Manager, skin: &Skin) -> El {
    let Some((_, template)) = manager.current() else {
        return col().child(label("Choose a template in Template Library.", skin));
    };
    let validation = if manager.loaded_definition.is_some() {
        Ok(Parameters::new())
    } else {
        manager.validate_local()
    };
    let validation_text = validation.as_ref().err().cloned().unwrap_or_default();
    let body = col()
        .gap(10.0)
        .child(title(&template.name, skin))
        .child(
            Button::new(if !manager.standard_scenario() {
                "Scenario from definition"
            } else if manager.simmanager {
                "Board · SimManager 2.1 (60×43)"
            } else {
                "Board · Original template"
            })
            .disabled(!manager.standard_scenario())
            .on_press(|p: &mut Page| p.manager.simmanager = !p.manager.simmanager)
            .build(skin)
            .key("board-profile"),
        )
        .child(label(&template.hypothesis.description, skin))
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("Start live")
                        .disabled(validation.is_err())
                        .on_press(|p: &mut Page| p.start_experiment())
                        .build(skin)
                        .key("start-live"),
                )
                .child(
                    Button::new("Validate")
                        .disabled(validation.is_err())
                        .on_press(|p: &mut Page| p.save_or_validate_definition(false))
                        .build(skin),
                )
                .child(
                    Button::new("Save definition")
                        .disabled(validation.is_err() || manager.loaded_definition.is_some())
                        .on_press(|p: &mut Page| p.save_or_validate_definition(true))
                        .build(skin),
                )
                .child(action(
                    "Import saved definition",
                    |p| {
                        let path = path_field(&p.manager.root, &p.manager.definition_path);
                        if path.is_file() {
                            p.manager.loaded_definition = Some(path);
                        } else {
                            p.manager.status = "Definition file was not found.".into();
                        }
                    },
                    skin,
                )),
        )
        .child(label(validation_text, skin))
        .child(field(
            "Definition file",
            &manager.definition_path,
            |p| &mut p.manager.definition_path,
            skin,
        ))
        .child(field(
            "Optional intervention schedule file",
            &manager.schedule_path,
            |p| &mut p.manager.schedule_path,
            skin,
        ))
        .child(if let Some(path) = &manager.loaded_definition {
            label(format!("Loaded definition: {}", path.display()), skin)
        } else {
            col().gap(8.0).children(
                template
                    .parameters
                    .iter()
                    .zip(&manager.fields)
                    .enumerate()
                    .map(|(index, (parameter, value))| {
                        let heading = parameter.unit.as_ref().map_or_else(
                            || parameter.label.clone(),
                            |unit| format!("{} ({unit})", parameter.label),
                        );
                        let validation = parse_field(parameter, &value.text)
                            .err()
                            .unwrap_or_default();
                        let help = if !validation.is_empty() {
                            validation
                        } else if !parameter.choices.is_empty() {
                            parameter.choices.join(", ")
                        } else {
                            String::new()
                        };
                        row()
                            .gap(12.0)
                            .center_y()
                            .child(label(heading, skin).w(278.0))
                            .child(
                                TextInput::new(value)
                                    .label(&parameter.label)
                                    .on_edit(move |p: &mut Page| &mut p.manager.fields[index])
                                    .build(skin)
                                    .key(format!("parameter-{}", parameter.id)),
                            )
                            .child(label(help, skin))
                    }),
            )
        });
    body.child(title("Measurements", skin))
        .children(template.measurements.iter().map(|item| {
            label(
                format!("{} · {}", item.id.replace('_', " "), item.unit),
                skin,
            )
        }))
        .child(title("Publish a template version", skin))
        .child(
            row()
                .gap(8.0)
                .child(field(
                    "Template ID",
                    &manager.template_id,
                    |p| &mut p.manager.template_id,
                    skin,
                ))
                .child(field(
                    "Version",
                    &manager.template_version,
                    |p| &mut p.manager.template_version,
                    skin,
                ))
                .child(field(
                    "Name",
                    &manager.template_name,
                    |p| &mut p.manager.template_name,
                    skin,
                )),
        )
        .child(row().child(action(
            "Publish with edited defaults",
            |p| p.publish_template(false, false),
            skin,
        )))
}

fn monitor(manager: &Manager, skin: &Skin) -> El {
    let plan = manager.mode();
    let count = plan.as_ref().map_or_else(
        |error| error.clone(),
        |(_, count)| format!("{count} planned run{}", if *count == 1 { "" } else { "s" }),
    );
    let options = match manager.mode {
        1 => field(
            "Independent seeds, comma separated",
            &manager.seeds,
            |p| &mut p.manager.seeds,
            skin,
        ),
        2 => col()
            .gap(10.0)
            .children(manager.sweep_axes.iter().enumerate().map(|(index, axis)| {
                col()
                    .gap(8.0)
                    .child(
                        row()
                            .gap(8.0)
                            .child(field(
                                "Parameter ID",
                                &axis.parameter,
                                move |p| &mut p.manager.sweep_axes[index].parameter,
                                skin,
                            ))
                            .child(field(
                                "Discrete values, comma separated",
                                &axis.discrete,
                                move |p| &mut p.manager.sweep_axes[index].discrete,
                                skin,
                            ))
                            .child(
                                Button::new("Remove axis")
                                    .disabled(manager.sweep_axes.len() < 2)
                                    .on_press(move |p: &mut Page| {
                                        p.manager.sweep_axes.remove(index);
                                    })
                                    .build(skin),
                            ),
                    )
                    .child(
                        row()
                            .gap(8.0)
                            .child(field(
                                "Interval start",
                                &axis.start,
                                move |p| &mut p.manager.sweep_axes[index].start,
                                skin,
                            ))
                            .child(field(
                                "Interval end",
                                &axis.end,
                                move |p| &mut p.manager.sweep_axes[index].end,
                                skin,
                            ))
                            .child(field(
                                "Step",
                                &axis.step,
                                move |p| &mut p.manager.sweep_axes[index].step,
                                skin,
                            )),
                    )
            }))
            .child(action(
                "Add sweep axis",
                |p| p.manager.sweep_axes.push(SweepEditor::new("")),
                skin,
            )),
        3 => field(
            "Comparison definition files, comma separated",
            &manager.comparison_definition,
            |p| &mut p.manager.comparison_definition,
            skin,
        ),
        _ => col(),
    };
    col()
        .gap(10.0)
        .child(title("Execution Monitor", skin))
        .child(
            row().gap(8.0).children(
                ["Single", "Repeated", "Parameter sweep", "Comparative"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, name)| {
                        Button::new(name)
                            .variant(if manager.mode as usize == index {
                                ButtonVariant::Contrast
                            } else {
                                ButtonVariant::Ghost
                            })
                            .on_press(move |p: &mut Page| p.manager.mode = index as u8)
                            .build(skin)
                    }),
            ),
        )
        .child(options)
        .child(field(
            "Worker count",
            &manager.workers,
            |p| &mut p.manager.workers,
            skin,
        ))
        .child(label(count, skin))
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("Run accelerated")
                        .disabled(plan.is_err() || manager.job.is_some())
                        .on_press(|p: &mut Page| p.run_batch())
                        .build(skin),
                )
                .child(action("Pause batch", |p| p.manager.send("pause all"), skin))
                .child(action(
                    "Resume batch",
                    |p| p.manager.send("resume all"),
                    skin,
                ))
                .child(action(
                    "Cancel batch",
                    |p| p.manager.send("cancel all"),
                    skin,
                )),
        )
        .children(manager.progress.values().map(|run| {
            let id = run.id.clone();
            row()
                .gap(8.0)
                .child(label(
                    format!(
                        "{} · {:?} · {}/{} ticks{}",
                        run.id,
                        run.state,
                        run.tick,
                        run.total_ticks,
                        run.error
                            .as_ref()
                            .map_or_else(String::new, |error| format!(" · {error}"))
                    ),
                    skin,
                ))
                .child(
                    Button::new("Cancel")
                        .disabled(run.elapsed_ms.is_some())
                        .on_press(move |p: &mut Page| p.manager.send(&format!("cancel {id}")))
                        .build(skin),
                )
        }))
}

fn results(page: &Page, skin: &Skin) -> El {
    let manager = &page.manager;
    let comparison = manager.view == View::Comparison;
    let selected = manager.left.and_then(|index| manager.history.get(index));
    let second = manager.right.and_then(|index| manager.history.get(index));
    let list = col()
        .gap(5.0)
        .children(
            manager
                .history
                .iter()
                .enumerate()
                .take(24)
                .map(|(index, item)| {
                    row()
                        .gap(5.0)
                        .child(action(
                            format!(
                                "{} · {}",
                                item.manifest.definition.template.name,
                                item.manifest.definition.config.seed
                            ),
                            move |p| p.manager.left = Some(index),
                            skin,
                        ))
                        .child(if comparison {
                            action("Compare with", move |p| p.manager.right = Some(index), skin)
                        } else {
                            col()
                        })
                }),
        );
    let detail = if let Some(first) = selected {
        if comparison {
            if let Some(second) = second {
                compare_reports(first, second, manager, skin)
            } else {
                col().child(label("Select a second run.", skin))
            }
        } else {
            report_view(first, manager, skin)
        }
    } else {
        col().child(label("No archived experiments.", skin))
    };
    let measures = selected
        .map(|run| {
            let current = chosen_measurement(run, manager).map(|spec| spec.id.as_str());
            col()
                .gap(4.0)
                .children(
                    run.manifest
                        .definition
                        .template
                        .measurements
                        .iter()
                        .map(|spec| {
                            let id = spec.id.clone();
                            Button::new(spec.id.replace('_', " "))
                                .variant(if current == Some(spec.id.as_str()) {
                                    ButtonVariant::Contrast
                                } else {
                                    ButtonVariant::Ghost
                                })
                                .on_press(move |page: &mut Page| {
                                    page.manager.metric = Some(id.clone())
                                })
                                .build(skin)
                        }),
                )
        })
        .unwrap_or_else(col);
    col()
        .gap(10.0)
        .child(title(
            if comparison {
                "Experiment Comparison"
            } else {
                "Results Explorer"
            },
            skin,
        ))
        .child(
            row()
                .gap(8.0)
                .child(action(
                    "Refresh results",
                    |p| p.manager.refresh_results(),
                    skin,
                ))
                .child(
                    Button::new("Reproduce selected")
                        .disabled(
                            selected.is_none_or(|r| r.manifest.status != ExecutionState::Completed)
                                || manager.job.is_some(),
                        )
                        .on_press(|p: &mut Page| p.reproduce_result())
                        .build(skin),
                )
                .child(
                    Button::new("Save intervention schedule")
                        .disabled(selected.is_none())
                        .on_press(|p: &mut Page| p.export_schedule())
                        .build(skin),
                ),
        )
        .child(field(
            "Intervention schedule path",
            &manager.schedule_path,
            |p| &mut p.manager.schedule_path,
            skin,
        ))
        .child(
            row()
                .gap(22.0)
                .child(list.child(measures))
                .child(detail.grow(1.0)),
        )
}

fn report_view(selected: &SavedResult, manager: &Manager, skin: &Skin) -> El {
    let Some(result) = &selected.result else {
        return col().child(label(
            selected
                .manifest
                .failure
                .as_deref()
                .unwrap_or("No completed observations."),
            skin,
        ));
    };
    let definition = &selected.manifest.definition;
    let Some(spec) = chosen_measurement(selected, manager) else {
        return col();
    };
    let measure_name = spec.id.replace('_', " ");
    let heading = format!(
        "{} · {} · {:?}",
        definition.template.name, selected.manifest.run_id, selected.manifest.status
    );
    let mut body = col()
        .gap(9.0)
        .child(title(heading, skin))
        .child(label(
            format!(
                "Hypothesis: {:?}. {}",
                result.hypothesis, definition.template.hypothesis.description
            ),
            skin,
        ))
        .child(chart(selected, None, manager, skin));
    for (id, measurement) in &result.measurements {
        let units = definition
            .template
            .measurements
            .iter()
            .find(|item| item.id == *id)
            .map_or("", |item| &item.unit);
        body = body.child(label(
            format!(
                "{} · {} {units} · {}/{} observed",
                id.replace('_', " "),
                pretty_value(measurement.value),
                measurement.observed,
                measurement.expected
            ),
            skin,
        ));
    }
    let peers: Vec<_> = manager
        .history
        .iter()
        .filter(|item| {
            item.manifest.batch_id == selected.manifest.batch_id
                && item.manifest.definition.parameters == definition.parameters
                && item.manifest.definition.config.initial_inputs
                    == definition.config.initial_inputs
        })
        .collect();
    if peers.len() > 1 {
        let mut seeds = BTreeSet::new();
        let values: Vec<_> = peers
            .iter()
            .filter(|run| seeds.insert(run.manifest.definition.config.seed))
            .map(|run| {
                run.result
                    .as_ref()
                    .and_then(|result| result.measurements.get(&spec.id))
                    .and_then(|m| m.value)
            })
            .collect();
        let statistics = summarize_independent(values.iter().copied());
        body = body.child(label(
            format!(
                "{measure_name} across seeds · mean {} · 95% CI {} · {} missing",
                pretty_value(statistics.mean),
                statistics
                    .confidence_95
                    .map_or("unavailable".into(), |[a, b]| format!("[{a:.2}, {b:.2}]")),
                statistics.missing
            ),
            skin,
        ));
        let (categories, samples): (Vec<_>, Vec<_>) = values
            .iter()
            .enumerate()
            .filter_map(|(index, value)| value.map(|value| (format!("{}", index + 1), value)))
            .unzip();
        if !samples.is_empty() {
            let figure = bar(&Chart {
                title: format!("{measure_name} by independent run"),
                unit: spec.unit.clone(),
                categories,
                series: vec![Series {
                    name: measure_name.clone(),
                    values: samples,
                    focal: true,
                }],
                ..Chart::default()
            });
            if let Ok(figure) = figure {
                body = body.child(architecture_view::drawing::<Page>(
                    &ArchitectureView::new(figure, (720.0, 290.0)),
                    skin,
                    format!("{measure_name} distribution"),
                ));
            }
        }
    }
    body.child(title("Intervention history", skin)).children(
        result.report.interventions.iter().map(|item| {
            label(
                format!(
                    "Tick {} · {} · {}{}",
                    item.tick,
                    item.id,
                    if item.accepted {
                        "accepted"
                    } else {
                        "rejected"
                    },
                    item.reason
                        .as_ref()
                        .map_or_else(String::new, |reason| format!(" · {reason}"))
                ),
                skin,
            )
        }),
    )
}

fn compare_reports(
    first: &SavedResult,
    second: &SavedResult,
    manager: &Manager,
    skin: &Skin,
) -> El {
    let (Some(left), Some(right)) = (&first.result, &second.result) else {
        return col().child(label("Both runs need recorded results.", skin));
    };
    let comparison = match ExperimentComparison::new(
        &first.manifest.definition,
        left,
        &second.manifest.definition,
        right,
    ) {
        Ok(comparison) => comparison,
        Err(error) => return col().child(label(error, skin)),
    };
    col()
        .gap(9.0)
        .child(title(
            format!("{} / {}", first.manifest.run_id, second.manifest.run_id),
            skin,
        ))
        .child(chart(first, Some(second), manager, skin))
        .children(comparison.left_measurements.iter().map(|(id, left)| {
            label(
                format!(
                    "{} · {} / {}",
                    id.replace('_', " "),
                    pretty_value(left.value),
                    pretty_value(
                        comparison
                            .right_measurements
                            .get(id)
                            .and_then(|measurement| measurement.value)
                    )
                ),
                skin,
            )
        }))
        .children(
            comparison
                .left_parameters
                .keys()
                .chain(comparison.right_parameters.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|id| {
                    let first = comparison.left_parameters.get(id);
                    let second = comparison.right_parameters.get(id);
                    (first != second).then(|| {
                        label(
                            format!(
                                "Parameter {id} · {} / {}",
                                first.map_or("—".into(), format_field),
                                second.map_or("—".into(), format_field)
                            ),
                            skin,
                        )
                    })
                }),
        )
        .children(
            comparison
                .left_inputs
                .keys()
                .chain(comparison.right_inputs.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|id| {
                    let left = comparison.left_inputs.get(id).copied();
                    let right = comparison.right_inputs.get(id).copied();
                    (left != right).then(|| {
                        label(
                            format!(
                                "Initial input {id} · {} / {}",
                                pretty_value(left),
                                pretty_value(right)
                            ),
                            skin,
                        )
                    })
                }),
        )
        .children(
            comparison
                .left_model_hashes
                .keys()
                .chain(comparison.right_model_hashes.keys())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|id| {
                    let left = comparison.left_model_hashes.get(id);
                    let right = comparison.right_model_hashes.get(id);
                    (left != right).then(|| {
                        label(
                            format!(
                                "Artifact {id} · {} / {}",
                                left.map_or("missing", |hash| &hash[..12.min(hash.len())]),
                                right.map_or("missing", |hash| &hash[..12.min(hash.len())])
                            ),
                            skin,
                        )
                    })
                }),
        )
}

fn pretty_value(value: Option<f64>) -> String {
    value.map_or_else(|| "missing".into(), |value| format!("{value:.3}"))
}

fn chosen_measurement<'a>(
    run: &'a SavedResult,
    manager: &Manager,
) -> Option<&'a digitalrust_simulation_hybrid::templates::MeasurementDefinition> {
    let measurements = &run.manifest.definition.template.measurements;
    manager
        .metric
        .as_ref()
        .and_then(|id| measurements.iter().find(|m| m.id == *id))
        .or_else(|| measurements.iter().find(|m| m.id == "peak_backlog"))
        .or_else(|| measurements.first())
}

fn chart(first: &SavedResult, second: Option<&SavedResult>, manager: &Manager, skin: &Skin) -> El {
    let Some(spec) = chosen_measurement(first, manager) else {
        return col();
    };
    if matches!(spec.source, MeasurementSource::Summary { .. }) {
        return col();
    }
    let series = |run: &SavedResult| -> Option<BTreeMap<u64, f64>> {
        let report = &run.result.as_ref()?.report;
        Some(
            report
                .series
                .iter()
                .filter(|row| row.tick >= spec.start_tick)
                .filter_map(|row| {
                    let value = match &spec.source {
                        MeasurementSource::Sd { key } => row.sd_values.get(key),
                        MeasurementSource::Abm { key } => row.abm_metrics.get(key),
                        MeasurementSource::Summary { .. } => None,
                    }?;
                    Some((row.simulation_time_ms, *value))
                })
                .collect(),
        )
    };
    let Some(left) = series(first) else {
        return col();
    };
    let right = second.and_then(series);
    let timestamps: Vec<_> = left
        .keys()
        .filter(|tick| right.as_ref().is_none_or(|right| right.contains_key(*tick)))
        .copied()
        .collect();
    if timestamps.len() < 2 {
        return col().child(label("Too few matching observations to plot.", skin));
    }
    let stride = timestamps.len().div_ceil(20);
    let times: Vec<_> = timestamps.into_iter().step_by(stride).collect();
    let mut series = vec![Series {
        name: first.manifest.run_id.clone(),
        values: times.iter().map(|time| left[time]).collect(),
        focal: true,
    }];
    if let Some(right) = right {
        series.push(Series {
            name: second.unwrap().manifest.run_id.clone(),
            values: times.iter().map(|time| right[time]).collect(),
            focal: false,
        });
    }
    let chart = Chart {
        title: format!("{} by elapsed simulation time", spec.id.replace('_', " ")),
        unit: spec.unit.clone(),
        categories: times
            .iter()
            .map(|milliseconds| format!("{:.1}s", *milliseconds as f64 / 1000.0))
            .collect(),
        series,
        ..Chart::default()
    };
    match line_chart(&chart) {
        Ok(figure) => architecture_view::drawing::<Page>(
            &ArchitectureView::new(figure, (720.0, 280.0)),
            skin,
            chart.title,
        ),
        Err(error) => label(error, skin),
    }
}
