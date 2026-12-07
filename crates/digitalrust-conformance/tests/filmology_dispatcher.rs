//! Filmology through the dispatcher: step 17, reviewer checks 3 and 4, and the endings of 1.14.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::{filmology_app, scenario};
use digitalrust_core::concept::Value;
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, Refused,
};
use digitalrust_core::validation::Refusal;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

/// Polls a future that is ready at once, as every [`MemoryStore`] request is.
fn now<F: Future>(future: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut cx) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("a memory store request never waits"),
    }
}

fn input(pairs: &[(&str, Value)]) -> Input {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn created(ending: Ending) -> Value {
    match ending {
        Ending::Result(Output::Id(id)) => Value::text(id.as_str()),
        other => panic!("expected an identifier, got {other:?}"),
    }
}

#[test]
fn step_17_reads_the_director_through_the_action_key() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let (.., p1, _, m2) = now(scenario::filmology(d.store()));
    let ending = now(d.dispatch(
        "read_movie_director",
        input(&[("movie", Value::text(m2.as_str()))]),
    ));
    let Ending::Result(Output::Entity(Some(director))) = ending else {
        panic!("step 17: {ending:?}");
    };
    assert_eq!(director.id, p1, "step 17");
    assert_eq!(director.entity_type, "Director");
    assert_eq!(
        director.values.get("name"),
        Some(&Value::text("Director One"))
    );
    assert!(director.related["movies"].contains(&m2));

    // Without the action key the movie controller cannot reach the director: it does not read it itself.
    let keyless = Dispatcher::new(MemoryStore::new(&MODEL))
        .controller(filmology_app::movie_controller())
        .controller(filmology_app::catalogue_controller());
    let m = created(now(keyless.dispatch("create_movie", Input::new())));
    let ending = now(keyless.dispatch("read_movie_director", input(&[("movie", m)])));
    assert_eq!(ending, Ending::Failure);
}

#[test]
fn steps_2_and_14_end_as_refused_and_not_found() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let ending = now(d.dispatch("create_date", input(&[("year", Value::Int(927))])));
    assert!(
        matches!(ending, Ending::Refused(Refused::InvalidInput(_))),
        "step 2: {ending:?}"
    );
    let m = created(now(d.dispatch("create_movie", Input::new())));
    let read = || input(&[("id", m.clone())]);
    assert_eq!(
        now(d.dispatch("delete_movie", read())),
        Ending::Result(Output::Nothing)
    );
    assert_eq!(
        now(d.dispatch("read_movie", read())),
        Ending::Result(Output::Entity(None)),
        "step 14"
    );
}

/// A generated operation of one type treats another type's identifier as unknown.
#[test]
fn crud_of_one_type_does_not_reach_another_type() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let date = created(now(d.dispatch("create_date", Input::new())));
    let other = || input(&[("id", date.clone())]);
    assert_eq!(
        now(d.dispatch("read_movie", other())),
        Ending::Result(Output::Entity(None))
    );
    for verb in ["update_movie", "delete_movie"] {
        let ending = now(d.dispatch(verb, other()));
        assert!(matches!(ending, Ending::Refused(_)), "{verb}: {ending:?}");
    }
    assert!(matches!(
        now(d.dispatch("read_date", other())),
        Ending::Result(Output::Entity(Some(_)))
    ));
}

/// Reviewer check 3, and 1.14: the failure carries nothing.
#[test]
fn an_unavailable_store_is_a_failure_not_not_found() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let date = created(now(d.dispatch("create_date", Input::new())));
    d.store().fail_with(Some(StorageFailure::Failed));
    let read = || input(&[("id", date.clone())]);
    assert_eq!(now(d.dispatch("read_date", read())), Ending::Failure);
    d.store().fail_with(None);
    assert!(matches!(
        now(d.dispatch("read_date", read())),
        Ending::Result(Output::Entity(Some(_)))
    ));
}

/// Reviewer check 4: wrong input types are refused and the method does not run.
#[test]
fn wrong_input_types_are_refused_before_the_method() {
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = runs.clone();
    let d =
        Dispatcher::new(MemoryStore::new(&MODEL)).controller(Controller::new("Probe").operation(
            Operation {
                name: "probe".into(),
                input: vec![Field::required("year", FieldType::Integer)],
                output: OutputType::Nothing,
            },
            move |_, _| {
                counted.fetch_add(1, Ordering::SeqCst);
                Ok(Output::Nothing)
            },
        ));
    for wrong in [
        input(&[("year", Value::text("1927"))]),
        input(&[]),
        input(&[("year", Value::Int(1927)), ("extra", Value::Int(1))]),
    ] {
        let ending = now(d.dispatch("probe", wrong));
        assert!(matches!(ending, Ending::Refused(Refused::InvalidInput(_))));
    }
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    now(d.dispatch("probe", input(&[("year", Value::Int(1927))])));
    assert_eq!(runs.load(Ordering::SeqCst), 1);

    let film = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let ending = now(film.dispatch("create_date", input(&[("year", Value::text("1927"))])));
    assert!(matches!(ending, Ending::Refused(Refused::InvalidInput(_))));
    let stored = now(film.store().transaction(|g| Ok(g.entities().count()))).unwrap();
    assert_eq!(stored, 0);
}

#[test]
fn an_unknown_operation_is_refused_as_unknown() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    assert_eq!(
        now(d.dispatch("launch_movie", Input::new())),
        Ending::Refused(Refused::UnknownOperation("launch_movie".into()))
    );
}

#[test]
fn a_refusing_rule_rolls_back_the_whole_request() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL)).rules(|before, after| {
        match after.entities().count() > before.entities().count() {
            true => Err(Refusal::UnknownType("refused by a rule".into())),
            false => Ok(()),
        }
    });
    let ending = now(d.dispatch(
        "create_movie",
        input(&[("primaryPoster.fileName", Value::text("p.png"))]),
    ));
    assert!(matches!(ending, Ending::Refused(Refused::InvalidInput(_))));
    let stored = now(d.store().transaction(|g| Ok(g.entities().count()))).unwrap();
    assert_eq!(stored, 0);
}

#[test]
fn every_operation_of_reference_section_5_is_public() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let names: Vec<&str> = d.operations().map(|o| o.name.as_str()).collect();
    let mut expected = vec![
        "add_cast",
        "remove_cast",
        "set_premiere_date",
        "clear_premiere_date",
        "read_movie_director",
    ];
    let crud = ["movie", "date", "director", "actor"]
        .map(|t| ["create", "read", "list", "update", "delete"].map(move |v| format!("{v}_{t}")));
    expected.extend(crud.iter().flatten().map(String::as_str));
    for name in expected {
        assert!(names.contains(&name), "missing {name}");
    }
    assert_eq!(names.len(), 25);
}

#[test]
fn create_takes_related_entities_and_update_cannot_set_a_value_reference() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let date = created(now(
        d.dispatch("create_date", input(&[("year", Value::Int(1927))]))
    ));
    let director = created(now(d.dispatch(
        "create_director",
        input(&[("name", Value::text("Director One"))]),
    )));
    let m = created(now(d.dispatch(
        "create_movie",
        input(&[
            ("name", Value::text("Film One")),
            ("primaryPoster.fileName", Value::text("film-one.png")),
            ("releaseDate", date.clone()),
            ("director", director),
        ]),
    )));
    let Ending::Result(Output::Entity(Some(movie))) =
        now(d.dispatch("read_movie", input(&[("id", m.clone())])))
    else {
        panic!("movie stored");
    };
    assert_eq!(
        movie.values.get("directorName"),
        Some(&Value::text("Director One"))
    );
    assert_eq!(
        movie.related["releaseDate"][0].as_str(),
        match &date {
            Value::Text(t) => t.as_str(),
            _ => unreachable!(),
        }
    );
    let ending = now(d.dispatch(
        "update_movie",
        input(&[("id", m), ("directorName", Value::text("Someone Else"))]),
    ));
    assert!(matches!(ending, Ending::Refused(Refused::InvalidInput(_))));
}

/// Scenario step 5: the default poster a movie owns is completed through `update_movie`, in place.
#[test]
fn update_changes_the_poster_a_movie_owns() {
    let d = filmology_app::dispatcher(MemoryStore::new(&MODEL));
    let m = created(now(d.dispatch("create_movie", Input::new())));
    let poster = || {
        now(d.store().transaction(|g| {
            let movie = digitalrust_core::operation::id(&input(&[("m", m.clone())]), "m").unwrap();
            let poster = g.related(&movie, "primaryPoster").unwrap().remove(0);
            let file = g.read(&poster).and_then(|p| p.get("fileName")).cloned();
            Ok((poster, file))
        }))
        .unwrap()
    };
    let (before, _) = poster();
    let ending = now(d.dispatch(
        "update_movie",
        input(&[
            ("id", m.clone()),
            ("primaryPoster.fileName", Value::text("film-one.png")),
        ]),
    ));
    assert_eq!(ending, Ending::Result(Output::Nothing));
    assert_eq!(poster(), (before, Some(Value::text("film-one.png"))));
}
