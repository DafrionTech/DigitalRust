//! Events staged by a method through the dispatcher: published after commit, never after a
//! rollback (Aphrodites 2.6, 2.7; Step 2 reviewer check 4), and kept in the outbox for the relay.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::operation::{Ending, Field, FieldType, Input, Operation, Output, OutputType};
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::events::Bus;
use digitalrust_runtime::persistence::{MemoryStore, Outbox};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("a memory store request never waits"),
    }
}

/// `add_date` stages `date_added` and then creates the date; an invalid year refuses the request.
fn dispatcher(bus: Arc<Bus>) -> Dispatcher<MemoryStore> {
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
    Dispatcher::new(MemoryStore::new(&MODEL))
        .controller(controller)
        .events("filmology", bus)
}

fn year(y: i64) -> Input {
    Input::from([("year".to_owned(), Value::Int(y))])
}

#[test]
fn only_committed_events_reach_subscribers_and_the_outbox() {
    let received = Arc::new(Mutex::new(Vec::new()));
    let bus = Arc::new(Bus::new(|_| {}));
    let sink = received.clone();
    bus.subscribe("date_added", move |e| {
        sink.lock().unwrap().push(e.clone());
        Ok(())
    });
    let d = dispatcher(bus);

    // Check 4: the method staged the event, then the request failed.
    assert!(matches!(
        now(d.dispatch("add_date", year(927))),
        Ending::Refused(_)
    ));
    assert!(received.lock().unwrap().is_empty());
    assert!(now(d.store().pending()).unwrap().is_empty());

    assert!(matches!(
        now(d.dispatch("add_date", year(1927))),
        Ending::Result(_)
    ));
    let got = received.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].source.as_str(), got[0].ty.as_str()),
        ("filmology", "date_added")
    );
    assert_eq!(got[0].data["year"], Value::Int(1927));
    assert_eq!(
        now(d.store().pending()).unwrap(),
        got,
        "the outbox holds it for the relay"
    );
}
