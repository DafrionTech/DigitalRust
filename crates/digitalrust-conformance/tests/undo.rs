//! Deletes that can be undone, and what a component's watchers are told (ADR-035), on Filmology.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_core::clock::now_ms;
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Level, Manifest, Needs};
use digitalrust_core::operation::{Ending, Input, Output, Refused, View};
use digitalrust_runtime::components::ComponentManager;
use digitalrust_runtime::dispatcher::{Dispatcher, KEEP_DELETED};
use digitalrust_runtime::iam::{AccessFilter, Caller};
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use digitalrust_runtime::watch::{Change, Signal, What};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// Polls a future that is ready at once, as every [`MemoryStore`] request is.
fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("a memory store request never waits"),
    }
}

struct Films(Arc<Dispatcher<MemoryStore>>);

impl Films {
    fn new() -> Self {
        let store = MemoryStore::new(&MODEL);
        Self(Arc::new(filmology_app::undoable_dispatcher(store)))
    }

    fn call(&self, operation: &str, input: &[(&str, Value)]) -> Ending {
        let input: Input = input
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        now(self.0.dispatch(operation, input))
    }

    fn on(&self, operation: &str, id: &Id) -> Ending {
        self.call(operation, &[("id", text(id))])
    }

    fn create(&self, operation: &str, input: &[(&str, Value)]) -> Id {
        match self.call(operation, input) {
            Ending::Result(Output::Id(id)) => id,
            other => panic!("{operation}: {other:?}"),
        }
    }

    fn movie(&self, id: &Id) -> Option<View> {
        match self.on("read_movie", id) {
            Ending::Result(Output::Entity(view)) => view,
            other => panic!("read_movie: {other:?}"),
        }
    }

    /// A movie of 1927 with its director, poster and one actor in its cast.
    fn film_one(&self) -> (Id, Id, Id) {
        let date = self.create("create_date", &[("year", Value::Int(1927))]);
        let director = self.create("create_director", &[("name", Value::text("Director One"))]);
        let actor = self.create("create_actor", &[("name", Value::text("Actor One"))]);
        let movie = self.create(
            "create_movie",
            &[
                ("name", Value::text("Film One")),
                ("primaryPoster.fileName", Value::text("one.png")),
                ("releaseDate", text(&date)),
                ("director", text(&director)),
            ],
        );
        done(self.call(
            "add_cast",
            &[("movie", text(&movie)), ("actor", text(&actor))],
        ));
        (movie, director, actor)
    }
}

fn text(id: &Id) -> Value {
    Value::text(id.as_str())
}

fn done(ending: Ending) {
    assert_eq!(ending, Ending::Result(Output::Nothing));
}

fn refused(ending: Ending) -> &'static str {
    match ending {
        Ending::Refused(Refused::InvalidInput(invalid)) => invalid.check,
        other => panic!("expected a refusal: {other:?}"),
    }
}

#[test]
fn an_undone_delete_brings_everything_back_as_it_was() {
    let films = Films::new();
    let (movie, director, actor) = films.film_one();
    // Its colour came from the rule for silent films; the person emptied it since.
    done(films.call(
        "update_movie",
        &[("id", text(&movie)), ("color", Value::text(""))],
    ));
    let before = films.movie(&movie).unwrap();
    let poster = before.related["primaryPoster"][0].clone();

    done(films.on("delete_movie", &movie));
    assert_eq!(films.movie(&movie), None);
    assert_eq!(
        films.call("list_movie", &[]),
        Ending::Result(Output::Entities(vec![]))
    );
    let of = |id: &Id, role: &str| now(films.0.store().transaction(|g| Ok(g.related(id, role)?)));
    assert_eq!(of(&actor, "appearsIn"), Ok(vec![]));
    assert_eq!(of(&director, "movies"), Ok(vec![]));
    assert_eq!(refused(films.on("delete_movie", &movie)), "no_such_entity");

    done(films.on("undelete_movie", &movie));
    // The poster it owns, the cast, and the empty colour: the rule did not take it for a new movie.
    assert_eq!(films.movie(&movie), Some(before));
    assert_eq!(of(&actor, "appearsIn"), Ok(vec![movie.clone()]));
    let file = now(films
        .0
        .store()
        .transaction(|g| Ok(g.value(&poster, "fileName")?)));
    assert_eq!(file, Ok(Some(Value::text("one.png"))));
    assert_eq!(
        refused(films.on("undelete_movie", &movie)),
        "no_such_entity"
    );
}

#[test]
fn a_delete_that_can_be_undone_is_refused_as_any_other() {
    let films = Films::new();
    let (movie, director, _) = films.film_one();
    assert_eq!(
        refused(films.on("delete_director", &director)),
        "multiplicity"
    );
    assert!(films.movie(&movie).is_some());
    // An identifier of another type is unknown, deleted or not.
    done(films.on("delete_movie", &movie));
    assert_eq!(
        refused(films.on("undelete_actor", &movie)),
        "no_such_entity"
    );
    done(films.on("undelete_movie", &movie));
}

#[test]
fn what_was_deleted_in_turn_comes_back_in_turn() {
    let films = Films::new();
    let (movie, director, actor) = films.film_one();
    done(films.on("delete_movie", &movie));
    done(films.on("delete_director", &director));
    done(films.on("delete_actor", &actor));

    // The movie needs its director, and changes nothing without it.
    assert_eq!(refused(films.on("undelete_movie", &movie)), "multiplicity");
    assert_eq!(films.movie(&movie), None);
    done(films.on("undelete_director", &director));
    done(films.on("undelete_movie", &movie));
    // It does not need the actor: that link waits for the actor.
    assert!(films.movie(&movie).unwrap().related["cast"].is_empty());
    done(films.on("undelete_actor", &actor));
    assert_eq!(films.movie(&movie).unwrap().related["cast"], vec![actor]);
}

#[test]
fn what_was_deleted_is_erased_after_30_days() {
    let films = Films::new();
    let (movie, _, actor) = films.film_one();
    done(films.on("delete_movie", &movie));
    let keep = KEEP_DELETED.as_millis() as i64;
    assert_eq!(
        now(films.0.erase_deleted(now_ms() + keep - 60_000)),
        Ok(vec![])
    );

    let erased = now(films.0.erase_deleted(now_ms() + keep + 60_000)).unwrap();
    assert_eq!(erased.len(), 1);
    let types: Vec<_> = erased[0].entities.iter().map(|e| e.entity_type()).collect();
    assert_eq!((erased[0].id.clone(), types.len()), (movie.clone(), 2));
    assert!(types.contains(&"Poster"), "its files can be deleted");
    assert_eq!(
        refused(films.on("undelete_movie", &movie)),
        "no_such_entity"
    );
    done(films.on("delete_actor", &actor));
}

/// The manager with Filmology installed, and every change its watcher was told.
fn watched(films: &Films) -> (Arc<ComponentManager>, Arc<Mutex<Vec<Signal>>>) {
    let manager = Arc::new(ComponentManager::default());
    manager.on_warning(|_| {});
    manager.install(manifest(films), films.0.clone()).unwrap();
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = told.clone();
    let watcher = move |s: &Signal| {
        sink.lock().unwrap().push(s.clone());
        true
    };
    assert!(manager.watch("filmology", Box::new(watcher)));
    (manager, told)
}

fn manifest(films: &Films) -> Manifest {
    Manifest {
        id: "filmology".into(),
        name: "Filmology".into(),
        version: "1".into(),
        needs: Needs {
            specification: "3.0".into(),
            level: Level::C,
        },
        operations: films.0.operations().map(|o| o.name.clone()).collect(),
        binding: None,
    }
}

fn changes(told: &Mutex<Vec<Signal>>) -> Vec<(Id, &'static str, What)> {
    std::mem::take(&mut *told.lock().unwrap())
        .into_iter()
        .filter_map(|s| match s {
            Signal::Changed(c) => Some((c.id.clone(), c.types[0], c.what)),
            Signal::Permissions => None,
        })
        .collect()
}

#[test]
fn a_watcher_is_told_each_entity_a_committed_request_changed() {
    let films = Films::new();
    let (movie, director, actor) = films.film_one();
    let (_manager, told) = watched(&films);

    // A value: the movie shows it by a value reference, so both changed.
    done(films.call(
        "update_director",
        &[("id", text(&director)), ("name", Value::text("D"))],
    ));
    let mut got = changes(&told);
    got.sort_by_key(|(_, ty, _)| *ty);
    assert_eq!(
        got,
        [
            (director.clone(), "Director", What::Updated),
            (movie.clone(), "Movie", What::Updated)
        ]
    );
    // A link: both ends.
    done(films.call(
        "remove_cast",
        &[("movie", text(&movie)), ("actor", text(&actor))],
    ));
    let got = changes(&told);
    assert_eq!(got.len(), 2);
    assert!(got.contains(&(actor.clone(), "Actor", What::Updated)));
    // A delete takes the poster along, and its undo brings both back.
    done(films.on("delete_movie", &movie));
    assert!(changes(&told).contains(&(movie.clone(), "Movie", What::Deleted)));
    done(films.on("undelete_movie", &movie));
    assert!(changes(&told).contains(&(movie.clone(), "Movie", What::Created)));

    // Nothing for a read, a refusal, a change to the same value, or a store that fails.
    assert!(films.movie(&movie).is_some());
    refused(films.on("delete_director", &director));
    done(films.call(
        "update_director",
        &[("id", text(&director)), ("name", Value::text("D"))],
    ));
    films.0.store().fail_with(Some(StorageFailure::Failed));
    assert_eq!(films.on("delete_movie", &movie), Ending::Failure);
    assert_eq!(changes(&told), []);
}

#[test]
fn a_caller_sees_the_changes_of_types_it_may_read() {
    let films = Films::new();
    let (manager, told) = watched(&films);
    let all = manager
        .permissions(&Caller::Anonymous, "filmology")
        .unwrap();
    assert!(all.unrestricted);
    assert_eq!(all.operations.len(), films.0.operations().count());

    let reader = Caller::named("Reader");
    let access = AccessFilter::new()
        .grant(reader.clone(), "filmology", "list_movie")
        .grant(reader.clone(), "filmology", "delete_actor");
    manager.set_access(access);
    assert!(matches!(told.lock().unwrap()[..], [Signal::Permissions]));

    let reads = manager.permissions(&reader, "filmology").unwrap();
    assert!(!reads.unrestricted);
    assert_eq!(reads.operations, ["list_movie", "delete_actor"]);
    let change = |types: &[&'static str]| Change {
        id: Id::generate(),
        types: types.to_vec(),
        what: What::Updated,
    };
    assert!(reads.sees(&change(&["Movie", "EntityBaseExtended"])));
    assert!(
        !reads.sees(&change(&["Actor", "Person"])),
        "it may delete one, not read one"
    );
    let other = manager
        .permissions(&Caller::Anonymous, "filmology")
        .unwrap();
    assert!(other.operations.is_empty() && !other.sees(&change(&["Movie"])));
    assert_eq!(manager.permissions(&reader, "nothing"), None);
}

#[test]
fn a_watch_ends_with_its_component_and_at_shutdown() {
    let films = Films::new();
    let (manager, told) = watched(&films);
    let count = || Arc::strong_count(&told);
    assert_eq!(count(), 2);
    assert!(manager.remove("filmology"));
    assert_eq!(count(), 1, "the watcher is dropped");
    films.create("create_actor", &[]);
    assert!(changes(&told).is_empty());

    manager.install(manifest(&films), films.0.clone()).unwrap();
    manager.end_watches();
    assert!(!manager.watch("filmology", Box::new(|_| true)));
    films.create("create_actor", &[]);
}
