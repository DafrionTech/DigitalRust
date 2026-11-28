//! Filmology on the memory store, plus the Step 1 checks that need no service.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::scenario;
use digitalrust_core::concept::Value;
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store, WorkError};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

fn text(t: &str) -> Value {
    Value::text(t)
}

fn one(graph: &Graph, id: &Id, role: &str) -> Id {
    let related = graph.related(id, role).unwrap();
    assert_eq!(related.len(), 1, "{role} of {id}");
    related[0].clone()
}

/// Polls a future that is ready at once, as every [`MemoryStore`] request is.
fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("a memory store request never waits"),
    }
}

#[test]
fn scenario_on_the_memory_store() {
    let store = MemoryStore::new(&MODEL);
    let (.., m2) = now(scenario::filmology(&store));
    now(scenario::missing_director_stores_nothing(&store));
    now(scenario::find_by_related_value(&store, &m2));
}

/// Reviewer check 3: an unavailable store is a failure, never "not found".
#[test]
fn an_unavailable_store_fails_and_keeps_its_data() {
    let store = MemoryStore::new(&MODEL);
    let date = now(store.transaction(|g| Ok(g.create("Date", [], vec![])?))).unwrap();
    for failure in [StorageFailure::Failed, StorageFailure::Busy] {
        store.fail_with(Some(failure));
        let read = now(store.transaction(|g| Ok(g.read(&date).cloned())));
        assert_eq!(read, Err(WorkError::Storage(failure)));
    }
    store.fail_with(None);
    assert!(now(store.transaction(|g| Ok(g.read(&date).is_some()))).unwrap());
}

#[test]
fn identifiers_are_stable_from_construction() {
    let entity = MODEL
        .construct("Date", [("year", Value::Int(1999))])
        .unwrap();
    let id = entity.id().clone();
    let mut copy = entity.clone();
    MODEL.set(&mut copy, "year", Value::Int(2001)).unwrap();
    assert_eq!(copy.id(), &id);
}

#[test]
fn an_invalid_change_leaves_the_entity_unchanged() {
    let mut g = Graph::new(&MODEL);
    let m = g.create("Movie", [("name", text("Film"))], vec![]).unwrap();
    let before = g.read(&m).cloned();
    assert!(matches!(
        g.update(&m, "alias", text("an alias longer than twenty")),
        Err(Refusal::Restriction { .. })
    ));
    assert!(matches!(
        g.update(&m, "runtime", text("long")),
        Err(Refusal::WrongType { .. })
    ));
    assert_eq!(g.read(&m).cloned(), before);
}

/// Reviewer check 2: an abstract type and a read-only value after construction.
#[test]
fn abstract_types_and_read_only_values_are_refused() {
    assert!(matches!(
        MODEL.construct("Person", []),
        Err(Refusal::AbstractType(_))
    ));
    let mut movie = MODEL
        .construct("Movie", [("created", text("today"))])
        .unwrap();
    assert!(matches!(
        MODEL.set(&mut movie, "created", text("tomorrow")),
        Err(Refusal::ReadOnly { .. })
    ));
    assert_eq!(movie.get("created"), Some(&text("today")));
}

/// Certification sheet 1.4: a second primary poster is refused.
#[test]
fn a_second_primary_poster_is_refused() {
    let mut g = Graph::new(&MODEL);
    let m = g.create("Movie", [], vec![]).unwrap();
    assert!(matches!(
        g.create("Poster", [], vec![("movie", Related::Existing(m.clone()))]),
        Err(Refusal::Multiplicity { .. })
    ));
    assert_eq!(g.related(&m, "primaryPoster").unwrap().len(), 1);
}

#[test]
fn existing_entities_cannot_be_attached_as_owned_children() {
    let mut g = Graph::new(&MODEL);
    let m = g.create("Movie", [], vec![]).unwrap();
    let poster = one(&g, &m, "primaryPoster");
    assert!(matches!(
        g.create(
            "Movie",
            [],
            vec![("primaryPoster", Related::Existing(poster))]
        ),
        Err(Refusal::Composition { .. })
    ));
    assert!(matches!(
        g.create("Movie", [], vec![("cast", Related::New(vec![]))]),
        Err(Refusal::NotCreatable { .. })
    ));
}
