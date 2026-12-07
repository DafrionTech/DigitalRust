//! Events: publish and subscribe by type, after commit, and across machines (Aphrodites 2.6–2.10).
//!
//! A request stages events with its changes through [`Outbox::transaction_with_events`]. They are
//! stored as outbox rows in the same commit and published in process only after it succeeds
//! ([`transaction`]). A [`relay`] sends committed rows over a [`Network`] at least once, and the
//! receiving machine's [`Bus::receive`] applies each (source, ID) once.

pub use digitalrust_core::event::{Event, EventType};

use crate::persistence::{Outbox, StorageFailure, WorkError};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};

/// Runs one request with event staging, then publishes its events only if it committed (2.7).
pub async fn transaction<S, T, W>(store: &S, bus: &Bus, work: W) -> Result<T, WorkError>
where
    S: Outbox,
    T: Send,
    W: FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError> + Send,
{
    let (out, events) = store.transaction_with_events(work).await?;
    for event in &events {
        bus.publish(event);
    }
    Ok(out)
}

type Subscriber = Arc<dyn Fn(&Event) -> Result<(), String> + Send + Sync>;
/// An event's (source, ID).
type Received = (String, Id);

/// How many received (source, ID) pairs [`Bus::receive`] remembers.
pub const SEEN_WINDOW: usize = 100_000;

/// In-process publish and subscribe by event type (2.6, 2.8), and the receiving end across machines.
pub struct Bus {
    subscribers: Mutex<BTreeMap<String, Vec<Subscriber>>>,
    // shortcut: in memory, so a repeat after a restart is applied again; a receiver that must survive one uses `digitalrust_host::remote::SeenFile`.
    // shortcut: only the newest `SEEN_WINDOW` pairs, so a repeat older than that is applied again; widen it when senders resend that late.
    seen: Mutex<(HashSet<Received>, VecDeque<Received>)>,
    warn: Box<dyn Fn(&str) + Send + Sync>,
}

impl Bus {
    /// `warn` receives a line for every subscriber that failed (2.8).
    pub fn new(warn: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self {
            subscribers: Mutex::default(),
            seen: Mutex::default(),
            warn: Box::new(warn),
        }
    }

    pub fn subscribe(
        &self,
        ty: impl Into<String>,
        subscriber: impl Fn(&Event) -> Result<(), String> + Send + Sync + 'static,
    ) {
        lock(&self.subscribers)
            .entry(ty.into())
            .or_default()
            .push(Arc::new(subscriber));
    }

    /// Delivers to every subscriber of the event's type. A failure or panic is warned about and
    /// stops neither the publisher nor the other subscribers.
    pub fn publish(&self, event: &Event) {
        // Cloned so a subscriber can subscribe without deadlocking.
        let subscribers = lock(&self.subscribers)
            .get(&event.ty)
            .cloned()
            .unwrap_or_default();
        for (n, subscriber) in subscribers.iter().enumerate() {
            let reason = match catch_unwind(AssertUnwindSafe(|| subscriber(event))) {
                Ok(Ok(())) => continue,
                Ok(Err(reason)) => reason,
                Err(_) => "panicked".to_owned(),
            };
            (self.warn)(&format!(
                "subscriber {n} of `{}` failed on event {} from {}: {reason}",
                event.ty, event.id, event.source
            ));
        }
    }

    /// An event from another machine: published once per (source, ID), false for a repeat (2.10).
    pub fn receive(&self, event: &Event) -> bool {
        let key = (event.source.clone(), event.id.clone());
        let mut seen = lock(&self.seen);
        let (set, order) = &mut *seen;
        let first = set.insert(key.clone());
        if first {
            order.push_back(key);
            if order.len() > SEEN_WINDOW {
                if let Some(old) = order.pop_front() {
                    set.remove(&old);
                }
            }
        }
        drop(seen);
        if first {
            self.publish(event);
        }
        first
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Subscribers run outside the locks, so a poisoned lock still holds consistent data.
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A network that carries events between machines (1.21, 2.9).
// shortcut: `MemoryNetwork` and CloudEvents over HTTP (`digitalrust_host::remote::CloudEventsHttp`) exist; RCH's Reticulum/LXMF adapter implements this at the mesh step, carrying type and data in LXMF fields.
pub trait Network {
    /// True when the network acknowledged delivery. That says the event arrived, not that it was processed (2.10).
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send;
}

/// Sends every committed, unsent outbox row once more and marks the acknowledged ones sent.
/// Call it after commits and on a timer: a row without acknowledgement stays for the next call.
/// Stops at the first row without acknowledgement, so a peer that is down costs one attempt per
/// call and rows leave in order. A network acknowledges a refusal a resend cannot change, so such
/// a row does not hold the others back. Returns how many were acknowledged.
pub async fn relay(store: &impl Outbox, network: &impl Network) -> Result<usize, StorageFailure> {
    let mut sent = 0;
    for event in store.pending().await? {
        if !network.send(&event).await {
            break;
        }
        store.mark_sent(&event).await?;
        sent += 1;
    }
    Ok(sent)
}

/// What [`MemoryNetwork`] does to the next sent messages, in order. Without a fault it delivers and acknowledges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Lost, and not acknowledged.
    Drop,
    /// Delivered, but the acknowledgement is lost.
    LoseAck,
    /// Delivered twice, and acknowledged.
    Duplicate,
    /// Held for this many [`MemoryNetwork::take`] calls, and acknowledged.
    Delay(u32),
}

/// An in-memory network for tests. [`MemoryNetwork::take`] hands over what has arrived, newest first,
/// so that order is never what was sent.
#[derive(Debug, Default)]
pub struct MemoryNetwork {
    faults: Mutex<VecDeque<Fault>>,
    /// Each event in flight, with the `take` calls it still waits.
    in_flight: Mutex<Vec<(u32, Event)>>,
}

impl MemoryNetwork {
    pub fn with_faults(faults: impl IntoIterator<Item = Fault>) -> Self {
        Self {
            faults: Mutex::new(faults.into_iter().collect()),
            in_flight: Mutex::default(),
        }
    }

    /// The events that have arrived by now.
    pub fn take(&self) -> Vec<Event> {
        let mut in_flight = lock(&self.in_flight);
        let (arrived, held) = std::mem::take(&mut *in_flight)
            .into_iter()
            .partition::<Vec<_>, _>(|(wait, _)| *wait == 0);
        *in_flight = held.into_iter().map(|(w, e)| (w - 1, e)).collect();
        arrived.into_iter().rev().map(|(_, e)| e).collect()
    }
}

impl Network for MemoryNetwork {
    fn send(&self, event: &Event) -> impl Future<Output = bool> + Send {
        let fault = lock(&self.faults).pop_front();
        let copies = match fault {
            Some(Fault::Drop) => vec![],
            Some(Fault::Duplicate) => vec![(0, event.clone()), (0, event.clone())],
            Some(Fault::Delay(wait)) => vec![(wait, event.clone())],
            Some(Fault::LoseAck) | None => vec![(0, event.clone())],
        };
        lock(&self.in_flight).extend(copies);
        std::future::ready(!matches!(fault, Some(Fault::Drop | Fault::LoseAck)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::MemoryStore;
    use digitalrust_core::concept::{Fields, Value};
    use digitalrust_core::entity::Model;
    use digitalrust_core::validation::Refusal;
    use std::task::{Context, Poll, Waker};

    static MODEL: Model = Model {
        types: &[],
        relationships: &[],
    };

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("memory futures are ready"),
        }
    }

    fn rated(n: i64) -> Event {
        let data = Fields::from([("stars".to_owned(), Value::Int(n))]);
        Event::new("machine-a/filmology", "movie.rated", data)
    }

    /// A bus with one subscriber to `movie.rated`, and what it received.
    fn recording_bus() -> (Bus, Arc<Mutex<Vec<Event>>>) {
        let bus = Bus::new(|w| panic!("unexpected warning: {w}"));
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = got.clone();
        bus.subscribe("movie.rated", move |e| {
            sink.lock().unwrap().push(e.clone());
            Ok(())
        });
        (bus, got)
    }

    #[test]
    fn an_event_of_a_failed_request_reaches_no_subscriber() {
        let store = MemoryStore::new(&MODEL);
        let (bus, got) = recording_bus();
        let failed = block_on(transaction(&store, &bus, |_, events| {
            events.push(rated(1));
            Err::<(), _>(Refusal::UnknownType("Nothing".into()).into())
        }));
        assert!(failed.is_err());
        store.fail_with(Some(StorageFailure::Busy));
        let busy = block_on(transaction(&store, &bus, |_, events| {
            events.push(rated(2));
            Ok(())
        }));
        assert_eq!(busy, Err(WorkError::Storage(StorageFailure::Busy)));
        store.fail_with(None);
        assert!(got.lock().unwrap().is_empty());
        assert!(block_on(store.pending()).unwrap().is_empty());

        let event = rated(3);
        block_on(transaction(&store, &bus, |_, events| {
            events.push(event.clone());
            Ok(())
        }))
        .unwrap();
        assert_eq!(*got.lock().unwrap(), vec![event.clone()]);
        assert_eq!(block_on(store.pending()).unwrap(), vec![event]);
    }

    #[test]
    fn a_failing_subscriber_is_warned_about_and_others_still_receive() {
        let warnings = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = warnings.clone();
        let bus = Bus::new(move |w| sink.lock().unwrap().push(w.to_owned()));
        let got = Arc::new(Mutex::new(0));
        bus.subscribe("movie.rated", |_| Err("disk full".into()));
        bus.subscribe("movie.rated", |_| panic!("subscriber bug"));
        let count = got.clone();
        bus.subscribe("movie.rated", move |_| {
            *count.lock().unwrap() += 1;
            Ok(())
        });
        bus.subscribe("movie.deleted", |_| panic!("wrong type"));

        bus.publish(&rated(4));
        assert_eq!(*got.lock().unwrap(), 1);
        let warnings = warnings.lock().unwrap();
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("disk full"));
        assert!(warnings[1].contains("panicked"));
    }

    /// Reviewer check 5 under drops, lost acknowledgements, duplicates, delays and reordering.
    #[test]
    fn events_cross_machines_once_each_despite_faults() {
        use Fault::*;
        let machine_a = MemoryStore::new(&MODEL);
        let network = MemoryNetwork::with_faults([Drop, Duplicate, LoseAck, Delay(2), Drop]);
        let (machine_b, got) = recording_bus();
        let sent: Vec<Event> = (0..4).map(rated).collect();
        for event in &sent {
            let event = event.clone();
            block_on(machine_a.transaction_with_events(|_, events| {
                events.push(event);
                Ok(())
            }))
            .unwrap();
        }

        let mut repeats = 0;
        for _ in 0..5 {
            block_on(relay(&machine_a, &network)).unwrap();
            for event in network.take() {
                repeats += usize::from(!machine_b.receive(&event));
            }
        }
        assert!(block_on(machine_a.pending()).unwrap().is_empty());
        assert!(
            repeats >= 2,
            "the duplicate and the resent unacknowledged event"
        );
        let mut got = got.lock().unwrap().clone();
        got.sort_by_key(|e| e.data["stars"].clone());
        assert_eq!(got, sent);
    }

    #[test]
    fn a_relay_stops_at_the_first_unacknowledged_event() {
        let store = MemoryStore::new(&MODEL);
        for n in 0..3 {
            block_on(store.transaction_with_events(|_, events| {
                events.push(rated(n));
                Ok(())
            }))
            .unwrap();
        }
        let network = MemoryNetwork::with_faults([Fault::Drop]);
        assert_eq!(block_on(relay(&store, &network)).unwrap(), 0);
        assert!(
            network.take().is_empty(),
            "nothing after the failure was sent"
        );
        assert_eq!(block_on(relay(&store, &network)).unwrap(), 3);
    }

    #[test]
    fn the_bus_remembers_a_bounded_window_of_received_events() {
        let bus = Bus::new(|_| {});
        let first = rated(0);
        assert!(bus.receive(&first));
        assert!(!bus.receive(&first));
        for _ in 0..SEEN_WINDOW {
            bus.receive(&Event::new(
                "machine-a/filmology",
                "movie.deleted",
                Fields::default(),
            ));
        }
        assert_eq!(lock(&bus.seen).0.len(), SEEN_WINDOW);
        assert!(
            bus.receive(&first),
            "a repeat older than the window is applied again"
        );
    }
}
