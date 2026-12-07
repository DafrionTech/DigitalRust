//! Calls and events between two processes over real TCP sockets (Aphrodites 2.5, 2.9, 2.10;
//! Step 2 reviewer check 5). The other process is this test binary run again as [`peer`].

use digitalrust_codecs::events::{from_cloudevent, to_cloudevent};
use digitalrust_codecs::{CodecRegistry, JsonCodec};
use digitalrust_conformance::{customer_inquiry, filmology, policy_inquiry};
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::operation::{Ending, Field, FieldType, Input, Operation, Output, OutputType};
use digitalrust_host::remote::{CloudEventsHttp, HttpNetwork, SeenFile, relay_every};
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::events::{self, Bus, Event, Fault, relay};
use digitalrust_runtime::persistence::{MemoryStore, Outbox};
use std::collections::VecDeque;
use std::future::Future;
use std::io::{BufRead, BufReader, Lines};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const ROLE: &str = "DIGITALRUST_PEER";

/// The other process, when a test below runs this binary with [`ROLE`] set; otherwise nothing.
/// `customers` serves Customer Inquiry's component routes; `events:<path>` receives events,
/// remembering them in the file at `path`, and prints each one its subscriber receives.
#[test]
fn peer() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let router = match role.split_once(':') {
            None => {
                let store = MemoryStore::new(&customer_inquiry::MODEL);
                customer_inquiry::seed(&store).await.unwrap();
                let manager = Arc::new(ComponentManager::default());
                let customers = Arc::new(customer_inquiry::component(store));
                manager
                    .install(customer_inquiry::manifest(), customers)
                    .unwrap();
                let codecs = Arc::new(CodecRegistry::default().with(JsonCodec));
                digitalrust_axum::components(manager, codecs, 8)
            }
            Some((_, path)) => {
                let seen = SeenFile::open(path).unwrap();
                let bus = Bus::new(|w| println!("warning {w}"));
                bus.subscribe("date_added", |e| {
                    println!("received {}", to_cloudevent(e));
                    Ok(())
                });
                digitalrust_axum::events(Arc::new(move |e: &Event| {
                    let first = seen.receive(&bus, e).map_err(|e| e.to_string())?;
                    if !first {
                        println!("repeat {}", e.id);
                    }
                    Ok(first)
                }))
            }
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        println!("listening {}", listener.local_addr().unwrap());
        axum::serve(listener, router).await.unwrap();
    });
}

/// A second process running [`peer`] in `role`.
struct Peer {
    child: Child,
    authority: String,
    out: Lines<BufReader<ChildStdout>>,
}

impl Peer {
    fn start(role: &str) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["peer", "--exact", "--nocapture", "--test-threads=1"])
            .env(ROLE, role)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
        let authority = out
            .by_ref()
            .find_map(|l| Some(l.ok()?.split_once("listening ")?.1.to_owned()))
            .expect("the peer says where it listens");
        Self {
            child,
            authority,
            out,
        }
    }

    /// Stops the process and gives back what it printed since it started listening.
    fn stop(mut self) -> Vec<String> {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        self.out.by_ref().map_while(Result::ok).collect()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

async fn inquire_policy(manager: &ComponentManager, number: &str) -> Ending {
    let input = Input::from([("policyNumber".to_owned(), Value::text(number))]);
    manager
        .call(policy_inquiry::COMPONENT, "inquire_policy", input)
        .await
}

/// Rule 2.5: a key decorated `http` reaches Customer Inquiry in another process; once that
/// process is gone the owner is unavailable, never "not found".
#[tokio::test]
async fn a_decorated_key_reaches_a_component_in_another_process() {
    let there = Peer::start("customers");
    let here = Arc::new(ComponentManager::default());
    let store = MemoryStore::new(&policy_inquiry::MODEL);
    policy_inquiry::seed(&store).await.unwrap();
    let policies = Dispatcher::new(store)
        .controller(policy_inquiry::policy_controller())
        .action_key(ActionKey {
            decorator: "http",
            ..policy_inquiry::INQUIRE_HOLDER
        })
        .network(&here);
    here.install(policy_inquiry::manifest(), Arc::new(policies))
        .unwrap();
    here.connect("http", Arc::new(HttpNetwork::new(&there.authority)));

    let Ending::Result(Output::Entity(Some(policy))) = inquire_policy(&here, "0000000301").await
    else {
        panic!("the holder answers from the other process");
    };
    assert_eq!(policy.values["holder.lastName"], Value::text("Lovelace"));
    assert_eq!(
        inquire_policy(&here, "0000000999").await,
        Ending::Result(Output::Entity(None))
    );

    there.stop();
    assert_eq!(
        inquire_policy(&here, "0000000301").await,
        Ending::Unavailable("holder_unavailable".into())
    );
}

/// Sends over HTTP, doing to each next event what its fault says. The relay stops at the first
/// unacknowledged event, so a drop or a lost acknowledgement delays the later ones, never reorders them.
struct Faulty {
    http: CloudEventsHttp,
    faults: Mutex<VecDeque<Fault>>,
}

impl events::Network for Faulty {
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send {
        let fault = self.faults.lock().unwrap().pop_front();
        async move {
            match fault {
                Some(Fault::Drop) => false,
                Some(Fault::LoseAck) => {
                    self.http.send(event).await;
                    false
                }
                Some(Fault::Duplicate) => {
                    self.http.send(event).await && self.http.send(event).await
                }
                Some(Fault::Delay(_)) | None => self.http.send(event).await,
            }
        }
    }
}

/// `add_date` stages `date_added` with the year, as in `dispatcher_events.rs`.
fn dates() -> Dispatcher<MemoryStore> {
    let operation = Operation {
        name: "add_date".into(),
        input: vec![Field::required("year", FieldType::Integer)],
        output: OutputType::Nothing,
    };
    let controller = Controller::new("Catalogue").operation(operation, |work, input: &Input| {
        let year = input["year"].clone();
        work.publish(
            "date_added",
            Fields::from([("year".to_owned(), year.clone())]),
        );
        work.graph.create("Date", [("year", year)], vec![])?;
        Ok(Output::Nothing)
    });
    Dispatcher::new(MemoryStore::new(&filmology::MODEL))
        .controller(controller)
        .events("machine-a/filmology", Arc::new(Bus::new(|_| {})))
        .with_event_types(&[events::EventType {
            name: "date_added",
            data: &[("year", digitalrust_core::entity::ValueType::Integer)],
        }])
}

async fn add_date(d: &Dispatcher<MemoryStore>, year: i64) -> Event {
    let input = Input::from([("year".to_owned(), Value::Int(year))]);
    assert!(matches!(
        d.dispatch("add_date", input).await,
        Ending::Result(_)
    ));
    d.store().pending().await.unwrap().pop().unwrap()
}

fn received(lines: &[String]) -> Vec<Event> {
    lines
        .iter()
        .filter_map(|l| l.strip_prefix("received "))
        .map(|ce| from_cloudevent(ce.as_bytes()).unwrap())
        .collect()
}

fn repeats(lines: &[String]) -> Vec<String> {
    let repeat = |l: &String| Some(l.strip_prefix("repeat ")?.to_owned());
    lines.iter().filter_map(repeat).collect()
}

/// Rules 2.9 and 2.10, and reviewer check 5: committed events go from this process's outbox to a
/// subscriber in another, each once and in order, despite drops, lost acknowledgements and
/// duplicates; the receiver learns all five things. After it restarts it still knows a repeat.
#[tokio::test]
async fn events_reach_another_process_once_each_and_repeats_survive_its_restart() {
    use Fault::*;
    let path = std::env::temp_dir().join(format!(
        "digitalrust-seen-{}-{:?}.jsonl",
        std::process::id(),
        std::time::SystemTime::now()
    ));
    let role = format!("events:{}", path.display());
    let machine_a = dates();
    let mut sent = Vec::new();
    for year in [1927, 1931, 1941, 1958] {
        sent.push(add_date(&machine_a, year).await);
    }

    let machine_b = Peer::start(&role);
    let network = Faulty {
        http: CloudEventsHttp::new(&machine_b.authority),
        faults: Mutex::new([Drop, Duplicate, LoseAck].into()),
    };
    // The host's relay loop resends until every event is acknowledged; the test only waits.
    let delivered = async {
        while !machine_a.store().pending().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let relaying = relay_every(
        machine_a.store(),
        &network,
        Duration::from_millis(10),
        |w| panic!("{w}"),
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        tokio::select! {
            () = relaying => unreachable!("the relay loop runs until dropped"),
            () = delivered => {}
        }
    })
    .await
    .expect("every event acknowledged within 10 s");
    let lines = machine_b.stop();
    assert_eq!(
        received(&lines),
        sent,
        "each once and in order, with id, source, type, time and data"
    );
    assert_eq!(
        repeats(&lines),
        [sent[0].id.to_string(), sent[1].id.to_string()],
        "the duplicate and the resent unacknowledged event"
    );

    let machine_b = Peer::start(&role);
    let http = CloudEventsHttp::new(&machine_b.authority);
    assert!(
        events::Network::send(&http, &sent[2]).await,
        "a repeat is acknowledged"
    );
    let later = add_date(&machine_a, 1968).await;
    assert_eq!(relay(machine_a.store(), &http).await.unwrap(), 1);
    let lines = machine_b.stop();
    assert_eq!(received(&lines), [later]);
    assert_eq!(repeats(&lines), [sent[2].id.to_string()]);
    std::fs::remove_file(path).unwrap();
}

/// A receiver behind `Callers` refuses an event without a token (403); the sender keeps it in the
/// outbox with a warning, and the same event goes through once the sender has a known token.
#[tokio::test]
async fn a_receiver_behind_callers_takes_events_only_with_a_known_token() {
    let received = Arc::new(Mutex::new(Vec::new()));
    let sink = received.clone();
    let router: axum::Router = digitalrust_axum::events(Arc::new(move |e: &Event| {
        sink.lock().unwrap().push(e.clone());
        Ok(true)
    }))
    .layer(axum::Extension(
        digitalrust_axum::Callers::default().with("s3cret", "machine-a"),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let authority = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let machine_a = dates();
    let sent = add_date(&machine_a, 1927).await;
    let warned = Arc::new(Mutex::new(Vec::<String>::new()));
    let warnings = warned.clone();
    let anonymous = CloudEventsHttp::new(&authority)
        .on_warning(move |w| warnings.lock().unwrap().push(w.to_owned()));
    assert_eq!(relay(machine_a.store(), &anonymous).await.unwrap(), 0);
    assert_eq!(
        machine_a.store().pending().await.unwrap(),
        std::slice::from_ref(&sent)
    );
    assert!(received.lock().unwrap().is_empty());
    assert!(warned.lock().unwrap()[0].contains("403"));

    let named = CloudEventsHttp::new(&authority).with_token("s3cret");
    assert_eq!(relay(machine_a.store(), &named).await.unwrap(), 1);
    assert!(machine_a.store().pending().await.unwrap().is_empty());
    assert_eq!(*received.lock().unwrap(), [sent]);
}

/// The events' machine-readable description is served (2.10): each type with the CloudEvents
/// envelope the receiver requires and its `POST /events` binding.
#[tokio::test]
async fn the_event_description_is_served() {
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use digitalrust_runtime::persistence::Store;
    use tower::ServiceExt;

    let dispatcher = Arc::new(dates());
    let codecs =
        Arc::new(digitalrust_codecs::CodecRegistry::default().with(digitalrust_codecs::JsonCodec));
    let router: axum::Router = digitalrust_axum::router(dispatcher.clone(), codecs, 1);
    let request = Request::get("/asyncapi.json").body(Body::empty()).unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert!(response.status().is_success());
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let payload = &doc["components"]["messages"]["date_added"]["payload"];
    assert_eq!(
        payload["properties"]["data"]["required"],
        serde_json::json!(["year"])
    );
    assert_eq!(
        doc["operations"]["send_date_added"]["bindings"]["http"]["method"],
        "POST"
    );
    let event = add_date(&dispatcher, 1927).await;
    let wire = digitalrust_codecs::events::to_cloudevent(&event);
    assert_eq!(
        digitalrust_codecs::events::from_cloudevent(wire.as_bytes()).unwrap(),
        event
    );
    let wire: serde_json::Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(payload["properties"]["type"]["const"], wire["type"]);
    assert_eq!(wire["data"]["year"], 1927);

    for types in [
        &[] as &'static [events::EventType],
        &[events::EventType {
            name: "date_added",
            data: &[("year", digitalrust_core::entity::ValueType::Text)],
        }],
    ] {
        let invalid = dates().with_event_types(types);
        let input = Input::from([("year".to_owned(), Value::Int(1927))]);
        assert_eq!(invalid.dispatch("add_date", input).await, Ending::Failure);
        assert!(invalid.store().pending().await.unwrap().is_empty());
        assert_eq!(
            invalid
                .store()
                .transaction(|graph| Ok(graph.entities().count()))
                .await
                .unwrap(),
            0,
            "a bad publication rolls back the operation"
        );
    }
}
