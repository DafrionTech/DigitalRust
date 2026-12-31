//! A described lookup floorplan inside the Dionysus application shell (ADR-022).
use crate::app::State as AppState;
use crate::render::{Skin, Ui, title};
use crate::{AppDescription, Options, RunError, authority};
use digitalrust_client_core::transport::{
    Answer, Call, OperationRef, Outcome, Record, Refused, Unreachable,
};
use digitalrust_client_http::{Http, LookupOutcome};
use digitalrust_core::concept::Value;
use dionysus_theme::TYPE;
use rune::{AppSpec, El, LiveRegion, TextEdit, Tx, col, row, text};
use rune_kit::{Button, TextInput};
use std::sync::{Arc, OnceLock, mpsc};

/// Lookup presentation, supplied alongside the generated Dionysus application skeleton.
pub struct LookupDescription {
    pub app: AppDescription,
    pub title: &'static str,
    pub component: &'static str,
    pub operation: &'static str,
    pub input: &'static str,
    pub input_label: &'static str,
    pub fields: &'static [(&'static str, &'static str)],
    pub data_notice: Option<&'static str>,
    /// Synthetic preview entries only: (lookup key, display label), never a server listing.
    pub samples: &'static [(&'static str, &'static str)],
}

static START: OnceLock<(LookupDescription, String, Options)> = OnceLock::new();

/// Opens the lookup in the generated application's Dionysus shell.
pub fn run_lookup(description: LookupDescription, options: Options) -> Result<(), RunError> {
    let server = authority(options.server.as_deref().ok_or(RunError::NoServer)?)?;
    let path_name = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    };
    let mut names = std::collections::BTreeSet::new();
    if !path_name(description.component)
        || !path_name(description.operation)
        || description.input.is_empty()
        || description.title != description.app.title
        || description.component != description.app.component
        || !description.app.kinds.is_empty()
        || description
            .fields
            .iter()
            .any(|(name, _)| name.is_empty() || !names.insert(*name))
    {
        return Err(RunError::Description("lookup requires matching application title and component, no CRUD kinds, and valid operation, input and fields".into()));
    }
    description.app.check().map_err(RunError::Description)?;
    let title = description.title;
    START
        .set((description, server, options))
        .map_err(|_| RunError::AlreadyRunning)?;
    rune::run(AppSpec {
        poll: Some(crate::render::poll),
        on_key: Some(crate::commands::key),
        setup: Some(|s: &mut Ui, wake| {
            s.app.set_wake(wake.clone());
            if let Some(lookup) = &mut s.lookup {
                lookup.wake = Some(wake.clone());
            }
            s.pictures = crate::picture::Pictures::new(wake);
        }),
        ..AppSpec::new(title, (1000.0, 760.0), init, crate::render::view)
    });
    Ok(())
}

fn init() -> Ui {
    let (desc, server, options) = START
        .get()
        .expect("run_lookup initializes before the window opens");
    let mut ui = Ui::new(AppState::external(&desc.app, server));
    crate::start_look(&mut ui, options.config_dir.clone(), options.default_theme);
    ui.lookup = Some(Lookup::new(desc, server));
    ui
}

#[derive(Debug)]
enum Ending {
    Idle,
    Pending,
    Found(Record),
    NotFound,
    Refused(String),
    Unavailable {
        outcome: String,
        retry_after: Option<u64>,
    },
    Failed,
    Unreachable,
}

pub(crate) struct Lookup {
    description: &'static LookupDescription,
    server: &'static str,
    input: TextEdit,
    filter: TextEdit,
    state: Ending,
    answers: Option<mpsc::Receiver<Result<LookupOutcome, Unreachable>>>,
    submitted: String,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    pub(crate) open: bool,
}

impl Lookup {
    fn new(description: &'static LookupDescription, server: &'static str) -> Self {
        Self {
            description,
            server,
            input: TextEdit::default(),
            filter: TextEdit::default(),
            state: Ending::Idle,
            answers: None,
            submitted: String::new(),
            wake: None,
            open: true,
        }
    }

    fn submit(&mut self) {
        if matches!(self.state, Ending::Pending) {
            return;
        }
        let value = self.input.text.as_str().to_owned();
        if value.trim().is_empty() {
            self.state = Ending::Refused(format!("Enter {}.", self.description.input_label));
            return;
        }
        self.submitted = value.clone();
        let call = Call {
            operation: OperationRef {
                controller: "",
                method: self.description.operation,
            },
            entity: None,
            input: [(self.description.input.to_owned(), Value::text(value))]
                .into_iter()
                .collect(),
        };
        let http = Http::new(self.server).component(self.description.component);
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.clone();
        let started = std::thread::Builder::new()
            .name("dionysus-lookup".into())
            .spawn(move || {
                let answer = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(http.lookup(call)),
                    Err(_) => Err(Unreachable),
                };
                if tx.send(answer).is_ok()
                    && let Some(wake) = wake
                {
                    wake();
                }
            });
        if started.is_ok() {
            self.answers = Some(rx);
            self.state = Ending::Pending;
        } else {
            self.state = Ending::Unreachable;
        }
    }

    fn choose(&mut self, key: &str) {
        if matches!(self.state, Ending::Pending) {
            return;
        }
        self.input = TextEdit::new(key);
        self.submit();
    }
}

pub(crate) fn poll(s: &mut Ui) -> bool {
    let Some(s) = &mut s.lookup else {
        return false;
    };
    let Some(receiver) = &s.answers else {
        return false;
    };
    match receiver.try_recv() {
        Ok(answer) => {
            s.answers = None;
            if s.input.text.as_str() != s.submitted {
                s.state = Ending::Idle;
                return true;
            }
            s.state = match answer {
                Err(_) => Ending::Unreachable,
                Ok(LookupOutcome::Unavailable {
                    outcome,
                    retry_after,
                }) => Ending::Unavailable {
                    outcome,
                    retry_after,
                },
                Ok(LookupOutcome::Answer(Outcome::Found(Answer::One(record)))) => {
                    Ending::Found(record)
                }
                Ok(LookupOutcome::Answer(Outcome::NotFound)) => Ending::NotFound,
                Ok(LookupOutcome::Answer(Outcome::Refused(Refused::InvalidInput(invalid)))) => {
                    Ending::Refused(invalid.message)
                }
                Ok(LookupOutcome::Answer(Outcome::Refused(Refused::NotAllowed))) => {
                    Ending::Refused("You are not allowed to make this inquiry.".into())
                }
                Ok(LookupOutcome::Answer(Outcome::Refused(Refused::UnknownOperation))) => {
                    Ending::Refused("The server does not offer this inquiry.".into())
                }
                _ => Ending::Failed,
            };
            true
        }
        Err(mpsc::TryRecvError::Empty) => false,
        Err(mpsc::TryRecvError::Disconnected) => {
            s.answers = None;
            s.state = Ending::Unreachable;
            true
        }
    }
}

pub(crate) fn status(s: &Lookup) -> (&'static str, &'static str) {
    match s.state {
        Ending::Pending => ("Searching", "1 request in flight"),
        Ending::Unreachable => ("Server out of reach", "No request in flight"),
        Ending::Idle => ("Ready", "No request in flight"),
        _ => ("Server responded", "No request in flight"),
    }
}

pub(crate) fn page(s: &Ui, k: &Skin) -> El {
    let lookup = s
        .lookup
        .as_ref()
        .expect("lookup page is selected only for a lookup application");
    let d = lookup.description;
    let mut page = col().w_full().gap(k.s(20.0)).child(title(d.title, k));
    if let Some(notice) = d.data_notice {
        page = page.child(k.caption(notice).wrap());
    }
    let status = |message: String| {
        text(message)
            .font(k.ty(TYPE.body))
            .color(k.c.text_strong)
            .wrap()
            .live_region(LiveRegion::Polite)
    };
    page = match &lookup.state {
        Ending::Idle => page,
        Ending::Pending => page.child(status("Searching…".into())),
        Ending::NotFound => page.child(status("No record found.".into())),
        Ending::Refused(message) => page.child(status(message.clone())),
        Ending::Unavailable {
            outcome,
            retry_after,
        } => {
            let hint =
                retry_after.map_or(String::new(), |n| format!(" Try again after {n} seconds."));
            page.child(status(format!(
                "Temporarily unavailable ({outcome}).{hint}"
            )))
            .child(
                Button::new("Retry")
                    .on_press(|s: &mut Ui| {
                        if let Some(lookup) = &mut s.lookup {
                            lookup.submit();
                        }
                    })
                    .build(k)
                    .press_on_return(),
            )
        }
        Ending::Failed => page.child(status("The inquiry failed. Please try again.".into())),
        Ending::Unreachable => page.child(status(
            "The server could not be reached. Please try again.".into(),
        )),
        Ending::Found(record) => {
            let mut panel = k.panel("result", "Result");
            for pair in d.fields.chunks(2) {
                let mut line = row().w_full().flex_wrap().gap(k.s(20.0));
                for (name, label) in pair {
                    let shown = match record.values.get(*name) {
                        Some(Value::Text(v)) => v.clone(),
                        Some(Value::Int(v)) => v.to_string(),
                        Some(Value::Bool(v)) => v.to_string(),
                        None => "Not returned".to_owned(),
                    };
                    line = line.child(
                        col()
                            .grow(1.0)
                            .min_w(220.0)
                            .gap(4.0)
                            .child(k.overline(label, k.c.text_weak))
                            .child(
                                text(shown)
                                    .font(k.ty(TYPE.body))
                                    .color(k.c.text_strong)
                                    .wrap(),
                            ),
                    );
                }
                panel = panel.child(line);
            }
            page.child(panel)
        }
    };
    if !d.samples.is_empty() {
        let filter = TextInput::new(&lookup.filter)
            .label("Search sample names")
            .placeholder("Search by name")
            .width(None)
            .on_edit(|s: &mut Ui| &mut s.lookup.as_mut().expect("lookup page").filter)
            .build(k);
        let term = lookup.filter.text.as_str().trim().to_lowercase();
        let mut samples = k
            .panel("sample-records", "Sample records")
            .child(k.caption("Choose a sample to run the inquiry.").wrap())
            .child(filter);
        let mut count = 0;
        for &(key, label) in d.samples {
            if !label.to_lowercase().contains(&term) {
                continue;
            }
            count += 1;
            samples = samples.child(
                Button::new(label)
                    .on_press(move |s: &mut Ui| {
                        if let Some(lookup) = &mut s.lookup {
                            lookup.choose(key);
                        }
                    })
                    .build(k)
                    .press_on_return(),
            );
        }
        if count == 0 {
            samples = samples.child(k.caption("No matching samples."));
        }
        page = page.child(samples);
    }
    let input = TextInput::new(&lookup.input)
        .label(d.input_label)
        .width(None)
        .on_edit(|s: &mut Ui| &mut s.lookup.as_mut().expect("lookup page").input)
        .on_change(|s: &mut Ui, _: &mut Tx| {
            if let Some(lookup) = &mut s.lookup
                && !matches!(lookup.state, Ending::Pending)
            {
                lookup.state = Ending::Idle;
            }
        })
        .on_submit(|s: &mut Ui, _: &mut Tx| {
            if let Some(lookup) = &mut s.lookup {
                lookup.submit();
            }
        })
        .build(k);
    let button = Button::new("Search by number")
        .on_press(|s: &mut Ui| {
            if let Some(lookup) = &mut s.lookup {
                lookup.submit();
            }
        })
        .build(k)
        .press_on_return();
    page = page.child(
        k.panel("lookup", "Search by number")
            .child(
                text(d.input_label)
                    .font(k.ty(TYPE.label))
                    .color(k.c.text_strong),
            )
            .child(input)
            .child(row().child(button)),
    );
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_core::entity::Model;
    use rune::{Env, Runtime};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static EMPTY: Model = Model {
        types: &[],
        relationships: &[],
    };
    static DESCRIPTION: OnceLock<LookupDescription> = OnceLock::new();
    fn description() -> &'static LookupDescription {
        DESCRIPTION.get_or_init(|| LookupDescription {
            app: AppDescription::crud("Items", "items", &EMPTY, "ItemController", &[]),
            title: "Items",
            component: "items",
            operation: "find_item",
            input: "key",
            input_label: "Item number",
            fields: &[("name", "Name"), ("status", "Status")],
            data_notice: Some("Example data"),
            samples: &[("1", "Alice Sample"), ("2", "Bob Example")],
        })
    }
    fn test_server() -> (String, Arc<AtomicUsize>, tokio::sync::oneshot::Sender<()>) {
        let (address_tx, address_rx) = mpsc::channel();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let requests = Arc::new(AtomicUsize::new(0));
        let calls = requests.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let app = axum::Router::new().route("/components", axum::routing::get(|| async { "[]" }))
                    .route("/components/items/operations/find_item", axum::routing::post(move |body: axum::body::Bytes| {
                        let calls = calls.clone();
                        async move {
                            assert!(String::from_utf8_lossy(&body).contains("\"key\":\"1\""));
                            calls.fetch_add(1, Ordering::SeqCst);
                            r#"{"ending":"result","outcome":"ok","value":{"id":"1","type":"Item","values":{"name":"Alice Sample","status":"Active"},"related":{}}}"#
                        }
                    }));
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                address_tx.send(listener.local_addr().unwrap().to_string()).unwrap();
                axum::serve(listener, app).with_graceful_shutdown(async { let _ = stopped.await; }).await.unwrap();
            });
        });
        (address_rx.recv().unwrap(), requests, stop)
    }
    fn names(rt: &Runtime<Ui>) -> Vec<String> {
        rt.accessibility_tree()
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
            .collect()
    }
    fn click(rt: &mut Runtime<Ui>, label: &str) {
        let element = rt
            .elements()
            .into_iter()
            .find(|e| e.label.as_deref() == Some(label) && e.role == "button")
            .unwrap_or_else(|| panic!("no button {label}: {:?}", names(rt)));
        let (x, y) = (
            element.rect[0] + element.rect[2] / 2.0,
            element.rect[1] + element.rect[3] / 2.0,
        );
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }
    #[test]
    fn shell_filters_samples_runs_lookup_and_opens_settings() {
        let (address, requests, stop) = test_server();
        let server = Box::leak(address.into_boxed_str());
        let mut ui = Ui::new(AppState::external(&description().app, server));
        ui.lookup = Some(Lookup::new(description(), server));
        let mut rt = Runtime::new(
            ui,
            crate::render::view,
            (1000.0, 1000.0),
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        rt.frame(1.0 / 60.0);
        let shown = names(&rt);
        for label in [
            "Items",
            "Inquiry",
            "Settings",
            "Model",
            "Alice Sample",
            "Bob Example",
            "Example data",
        ] {
            assert!(
                shown.iter().any(|s| s.contains(label)),
                "missing {label}: {shown:?}"
            );
        }
        rt.update(|s, _| s.lookup.as_mut().unwrap().filter = TextEdit::new("alice"));
        rt.frame(1.0 / 60.0);
        assert!(names(&rt).iter().any(|s| s.contains("Alice Sample")));
        assert!(!names(&rt).iter().any(|s| s.contains("Bob Example")));
        click(&mut rt, "Alice Sample");
        for _ in 0..200 {
            rt.update(|s, tx| {
                crate::render::poll(s, 0.0, tx);
            });
            rt.frame(1.0 / 60.0);
            if matches!(rt.state.lookup.as_ref().unwrap().state, Ending::Found(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        let found = names(&rt);
        for value in ["Alice Sample", "Active", "NAME", "STATUS"] {
            assert!(
                found.iter().any(|s| s.contains(value)),
                "missing {value}: {found:?}"
            );
        }
        click(&mut rt, "Settings");
        assert!(rt.state.settings.open);
        assert!(names(&rt).iter().any(|s| s.contains("Appearance")));
        click(&mut rt, "Inquiry");
        assert!(!rt.state.settings.open);
        assert!(matches!(
            rt.state.lookup.as_ref().unwrap().state,
            Ending::Found(_)
        ));
        let _ = stop.send(());
    }
    #[test]
    fn blank_input_is_refused_without_a_request() {
        let mut lookup = Lookup::new(description(), "127.0.0.1:1");
        lookup.submit();
        assert!(matches!(lookup.state, Ending::Refused(_)));
        assert!(lookup.answers.is_none());
    }
    #[test]
    fn a_late_answer_cannot_describe_a_different_input() {
        let mut ui = Ui::new(AppState::external(&description().app, "127.0.0.1:1"));
        let mut lookup = Lookup::new(description(), "127.0.0.1:1");
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Ok(LookupOutcome::Answer(Outcome::NotFound)))
            .unwrap();
        lookup.state = Ending::Pending;
        lookup.submitted = "first".into();
        lookup.input = TextEdit::new("second");
        lookup.answers = Some(receiver);
        ui.lookup = Some(lookup);
        assert!(poll(&mut ui));
        assert!(matches!(ui.lookup.as_ref().unwrap().state, Ending::Idle));
    }
}
