//! The Filmology client against a fake transport (Dionysus reference client §5–§6; DUK §6).

use digitalrust_client_core::Clock;
use digitalrust_client_core::controller::{Controller, EntityController, Gesture};
use digitalrust_client_core::transport::{
    Answer, Call, Invalid, OperationRef, Outcome, Record, Refused, Transport, Unreachable,
    refused_field,
};
use digitalrust_client_core::view::ViewKind;
use digitalrust_client_runtime::{
    Client, ClientTarget, Dispatched, Ending, Keys, Location, Permission, Reachability, Status,
    Target,
};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const READ_DIRECTOR: OperationRef = OperationRef {
    controller: "MovieController",
    method: "read_movie_director",
};
const UPDATE_MOVIE: OperationRef = OperationRef {
    controller: "MovieController",
    method: "update_movie",
};
const FIND_MOVIES: OperationRef = OperationRef {
    controller: "MovieController",
    method: "find_movies",
};

const MOVIE_CLIENT: EntityController = EntityController {
    name: "MovieClient",
    entity_type: "Movie",
    model: &MODEL,
};

/// Answers each operation with a prepared outcome.
struct Fake(BTreeMap<OperationRef, Result<Outcome, Unreachable>>);

impl Transport for Fake {
    fn call(&self, call: Call) -> impl Future<Output = Result<Outcome, Unreachable>> + Send {
        ready(self.0[&call.operation].clone())
    }
}

/// A fixed time the test moves by hand.
#[derive(Clone)]
struct TestClock(Rc<Cell<SystemTime>>);

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        self.0.get()
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn at(controller: &'static str, view: ViewKind, entity: Option<&Id>) -> Location {
    Location {
        controller,
        view,
        entity: entity.cloned(),
    }
}

fn record(id: &Id, ty: &str, name: &str) -> Record {
    Record {
        id: id.clone(),
        entity_type: ty.into(),
        values: Fields::from([("name".into(), Value::text(name))]),
        related: BTreeMap::new(),
    }
}

fn keys(then_director: bool) -> Keys {
    Keys::from([
        (
            ("MovieClient", "show_director"),
            Target::Server {
                operation: READ_DIRECTOR,
                then: then_director.then_some(ClientTarget {
                    controller: "DirectorClient",
                    view: ViewKind::Detail,
                }),
            },
        ),
        (
            ("MovieClient", "save"),
            Target::Server {
                operation: UPDATE_MOVIE,
                then: None,
            },
        ),
        (
            ("MovieClient", "load"),
            Target::Server {
                operation: FIND_MOVIES,
                then: None,
            },
        ),
    ])
}

fn client(keys: Keys, start: Location) -> (Client<TestClock>, Rc<Cell<SystemTime>>) {
    let time = Rc::new(Cell::new(UNIX_EPOCH + Duration::from_secs(1_000)));
    (Client::new(TestClock(time.clone()), keys, start), time)
}

/// Sends what the runtime dispatched, the way an application's executor would.
fn send(client: &mut Client<TestClock>, transport: &Fake, dispatched: Dispatched) {
    let Dispatched::Call(id, call) = dispatched else {
        panic!("expected a call, got {dispatched:?}")
    };
    let answer = block_on(transport.call(call));
    client.complete(id, answer);
}

#[test]
fn show_director_goes_through_the_server_then_to_the_director() {
    let (m2, p1) = (Id::from_text("M2"), Id::from_text("P1"));
    let movie = at("MovieClient", ViewKind::Detail, Some(&m2));
    let (mut c, _) = client(keys(true), movie.clone());

    let action = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "show_director",
            entity: Some(m2.clone()),
        })
        .unwrap();
    let dispatched = c.dispatch(action);
    let Dispatched::Call(id, call) = dispatched else {
        panic!("{dispatched:?}")
    };
    assert_eq!(call.operation, READ_DIRECTOR);
    assert_eq!(call.entity.as_ref(), Some(&m2));
    // In flight, the person is still on the movie and sees the request pending.
    assert_eq!(c.current(), &movie);
    assert!(matches!(c.status(&movie), Status::Pending(p) if p.call.operation == READ_DIRECTOR));

    let fake = Fake(BTreeMap::from([(
        READ_DIRECTOR,
        Ok(Outcome::Found(Answer::One(record(
            &p1,
            "Director",
            "Director One",
        )))),
    )]));
    c.complete(id, block_on(fake.call(call)));

    let director = at("DirectorClient", ViewKind::Detail, Some(&p1));
    assert_eq!(c.current(), &director);
    assert_eq!(c.status(&director), Status::Ended(&Ending::Found));
    assert_eq!(
        c.entity(&p1).unwrap().data.values["name"],
        Value::text("Director One")
    );
    assert!(c.back());
    assert_eq!(c.current(), &movie);
    assert!(!c.back(), "the first view stays");
}

#[test]
fn without_the_key_to_the_director_the_movie_view_stays() {
    let (m2, p1) = (Id::from_text("M2"), Id::from_text("P1"));
    let movie = at("MovieClient", ViewKind::Detail, Some(&m2));
    let (mut c, _) = client(keys(false), movie.clone());
    let fake = Fake(BTreeMap::from([(
        READ_DIRECTOR,
        Ok(Outcome::Found(Answer::One(record(
            &p1,
            "Director",
            "Director One",
        )))),
    )]));
    let action = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "show_director",
            entity: Some(m2),
        })
        .unwrap();
    let dispatched = c.dispatch(action);
    send(&mut c, &fake, dispatched);
    assert_eq!(c.current(), &movie);

    let unkeyed = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "no_such_key",
            entity: None,
        })
        .unwrap();
    assert_eq!(c.dispatch(unkeyed), Dispatched::Stay);
}

#[test]
fn a_refusal_keeps_the_draft_and_names_the_check() {
    let m3 = Id::from_text("M3");
    let edit = at("MovieClient", ViewKind::Edit, Some(&m3));
    let (mut c, _) = client(keys(true), edit.clone());
    c.draft_mut(&edit).insert("runtime".into(), Value::Int(30));

    let refusal = Invalid {
        check: "restriction".into(),
        field: Some("alias".into()),
        message: "`alias` breaks MaxChars(20)".into(),
    };
    let fake = Fake(BTreeMap::from([(
        UPDATE_MOVIE,
        Ok(Outcome::Refused(Refused::InvalidInput(refusal.clone()))),
    )]));
    let action = MOVIE_CLIENT
        .raise(Gesture::Submit {
            action: "save",
            entity: Some(m3),
            draft: c.draft(&edit).unwrap().clone(),
        })
        .unwrap();
    let dispatched = c.dispatch(action);
    send(&mut c, &fake, dispatched);

    let Status::Ended(Ending::Refused(Refused::InvalidInput(found))) = c.status(&edit) else {
        panic!("{:?}", c.status(&edit))
    };
    assert_eq!(found, &refusal);
    assert_eq!(c.draft(&edit).unwrap()["runtime"], Value::Int(30));
}

#[test]
fn an_early_check_refuses_before_anything_is_sent() {
    let date_client = EntityController {
        name: "DateClient",
        entity_type: "Date",
        model: &MODEL,
    };
    let refused = date_client.raise(Gesture::Submit {
        action: "save",
        entity: None,
        draft: Fields::from([("year".into(), Value::Int(927))]),
    });
    assert!(matches!(refused, Err(Refusal::Restriction { ref value, .. }) if value == "year"));
    assert_eq!(refused_field(&refused.unwrap_err()), Some("year"));
    let runtime = MOVIE_CLIENT.raise(Gesture::Submit {
        action: "save",
        entity: None,
        draft: Fields::from([("runtime".into(), Value::text("thirty"))]),
    });
    assert!(matches!(runtime, Err(Refusal::WrongType { .. })));
}

#[test]
fn each_ending_stays_distinct_and_a_failure_is_not_an_empty_list() {
    let list = at("MovieClient", ViewKind::List, None);
    for (outcome, expected) in [
        (Outcome::Failed, Ending::Failed),
        (Outcome::NotFound, Ending::NotFound),
        (
            Outcome::Refused(Refused::NotAllowed),
            Ending::Refused(Refused::NotAllowed),
        ),
        (
            Outcome::Refused(Refused::UnknownOperation),
            Ending::Refused(Refused::UnknownOperation),
        ),
    ] {
        let (mut c, _) = client(keys(true), list.clone());
        let fake = Fake(BTreeMap::from([(FIND_MOVIES, Ok(outcome))]));
        let action = MOVIE_CLIENT
            .raise(Gesture::Choose {
                action: "load",
                entity: None,
            })
            .unwrap();
        let dispatched = c.dispatch(action);
        send(&mut c, &fake, dispatched);
        assert_eq!(c.status(&list), Status::Ended(&expected));
        assert!(c.list(&list).is_none(), "{expected:?} shown as a list");
    }
}

#[test]
fn unknown_permission_fails_closed() {
    let (mut c, _) = client(keys(true), at("MovieClient", ViewKind::List, None));
    assert_eq!(c.permission("MovieClient", "save"), Permission::Unknown);
    assert!(!c.permission("MovieClient", "save").offered());
    c.set_permission(UPDATE_MOVIE, false);
    assert!(!c.permission("MovieClient", "save").offered());
    c.set_permission(UPDATE_MOVIE, true);
    assert!(c.permission("MovieClient", "save").offered());

    // The server's whole answer: what it does not name is forbidden, not unknown (ADR-035).
    c.set_permissions(|method| method == "list_movie");
    assert_eq!(c.permission("MovieClient", "save"), Permission::Forbidden);
    c.set_permissions(|method| method == "update_movie");
    assert!(c.permission("MovieClient", "save").offered());
}

#[test]
fn out_of_reach_marks_earlier_data_and_keeps_the_change_waiting() {
    let m1 = Id::from_text("M1");
    let list = at("MovieClient", ViewKind::List, None);
    let (mut c, time) = client(keys(true), list.clone());
    let loaded = time.get();
    let fake = Fake(BTreeMap::from([
        (
            FIND_MOVIES,
            Ok(Outcome::Found(Answer::Many(vec![record(
                &m1, "Movie", "Film One",
            )]))),
        ),
        (UPDATE_MOVIE, Err(Unreachable)),
    ]));
    let load = MOVIE_CLIENT
        .raise(Gesture::Choose {
            action: "load",
            entity: None,
        })
        .unwrap();
    let dispatched = c.dispatch(load);
    send(&mut c, &fake, dispatched);
    assert!(!c.list(&list).unwrap().earlier);

    time.set(loaded + Duration::from_secs(60));
    let save = MOVIE_CLIENT
        .raise(Gesture::Submit {
            action: "save",
            entity: Some(m1.clone()),
            draft: Fields::from([("runtime".into(), Value::Int(95))]),
        })
        .unwrap();
    let dispatched = c.dispatch(save);
    send(&mut c, &fake, dispatched);

    let shown = c.list(&list).unwrap();
    assert_eq!(shown.data, vec![m1.clone()]);
    assert!(shown.earlier && shown.received == loaded);
    assert!(c.entity(&m1).unwrap().earlier);
    assert_eq!(
        c.reachability(),
        Reachability::Unreachable { since: time.get() }
    );
    assert_eq!(c.pending().len(), 1, "waiting, never done");
    assert!(matches!(c.status(&list), Status::Pending(_)));
}

/// DUK-08: an answer to an older request that arrives late never replaces newer data or its ending.
#[test]
fn a_late_answer_to_an_older_request_overwrites_nothing() {
    let m2 = Id::from_text("M2");
    let list = at("MovieClient", ViewKind::List, None);
    let (mut c, _) = client(keys(true), list.clone());
    let load = || {
        MOVIE_CLIENT
            .raise(Gesture::Choose {
                action: "load",
                entity: None,
            })
            .unwrap()
    };
    let id = |d| match d {
        Dispatched::Call(id, _) => id,
        other => panic!("expected a call, got {other:?}"),
    };
    let (older, newer) = (id(c.dispatch(load())), id(c.dispatch(load())));
    let with_runtime = |runtime| {
        let mut r = record(&m2, "Movie", "Film Two");
        r.values.insert("runtime".into(), Value::Int(runtime));
        Ok(Outcome::Found(Answer::Many(vec![r])))
    };
    c.complete(newer, with_runtime(95));
    c.complete(older, with_runtime(0));
    assert_eq!(
        c.entity(&m2).unwrap().data.values["runtime"],
        Value::Int(95)
    );
    assert_eq!(c.list(&list).unwrap().request, newer);
    assert!(matches!(c.status(&list), Status::Ended(Ending::Found)));

    // A late failure of an older request does not turn the newer answer into a failure either.
    let (older, newer) = (id(c.dispatch(load())), id(c.dispatch(load())));
    c.complete(newer, with_runtime(96));
    c.complete(older, Ok(Outcome::Failed));
    assert!(matches!(c.status(&list), Status::Ended(Ending::Found)));
    assert_eq!(
        c.entity(&m2).unwrap().data.values["runtime"],
        Value::Int(96)
    );

    // In arrival order, the later request's answer still wins.
    let (older, newer) = (id(c.dispatch(load())), id(c.dispatch(load())));
    c.complete(older, with_runtime(1));
    c.complete(newer, with_runtime(97));
    assert_eq!(
        c.entity(&m2).unwrap().data.values["runtime"],
        Value::Int(97)
    );
}

#[test]
fn a_lost_change_stays_waiting_and_an_abandoned_read_is_gone() {
    let m1 = Id::from_text("M1");
    let list = at("MovieClient", ViewKind::List, None);
    let (mut c, _) = client(keys(true), list.clone());
    let Dispatched::Call(save, _) = c.dispatch(
        MOVIE_CLIENT
            .raise(Gesture::Submit {
                action: "save",
                entity: Some(m1),
                draft: Fields::from([("runtime".into(), Value::Int(95))]),
            })
            .unwrap(),
    ) else {
        panic!("save is a call")
    };
    c.complete(save, Err(Unreachable));
    assert!(matches!(c.status(&list), Status::Pending(p) if p.lost));
    let Dispatched::Call(read, _) = c.dispatch(
        MOVIE_CLIENT
            .raise(Gesture::Choose {
                action: "load",
                entity: None,
            })
            .unwrap(),
    ) else {
        panic!("load is a call")
    };
    c.complete(read, Err(Unreachable));
    assert!(c.abandon(read).is_some());
    assert_eq!(c.pending().keys().copied().collect::<Vec<_>>(), vec![save]);
}

#[test]
fn a_repeated_event_is_taken_once() {
    let (mut c, _) = client(keys(true), at("MovieClient", ViewKind::List, None));
    assert!(c.event("MovieController", "movie_changed-1"));
    assert!(!c.event("MovieController", "movie_changed-1"));
    assert!(c.event("MovieController", "movie_changed-2"));
}

/// A saved form gives way to the entity it saved, and Back skips the form (DUK §6).
#[test]
fn a_saved_form_opens_its_entity_and_back_skips_it() {
    let m1 = Id::from_text("M1");
    let detail = at("MovieClient", ViewKind::Detail, Some(&m1));
    let edit = at("MovieClient", ViewKind::Edit, Some(&m1));
    let list = at("MovieClient", ViewKind::List, None);
    let mut keys = keys(true);
    let open = |view| {
        Target::Client(ClientTarget {
            controller: "MovieClient",
            view,
        })
    };
    keys.insert(("MovieClient", "open"), open(ViewKind::Detail));
    keys.insert(("MovieClient", "edit"), open(ViewKind::Edit));
    keys.insert(
        ("MovieClient", "save"),
        Target::Server {
            operation: UPDATE_MOVIE,
            then: Some(ClientTarget {
                controller: "MovieClient",
                view: ViewKind::Detail,
            }),
        },
    );
    let (mut c, _) = client(keys, list.clone());
    assert!(!c.can_go_back());
    for action in ["open", "edit"] {
        let a = MOVIE_CLIENT.raise(Gesture::Choose {
            action,
            entity: Some(m1.clone()),
        });
        assert_eq!(c.dispatch(a.unwrap()), Dispatched::Navigated);
    }
    assert_eq!(c.current(), &edit);
    let save = MOVIE_CLIENT.raise(Gesture::Submit {
        action: "save",
        entity: Some(m1.clone()),
        draft: Fields::from([("runtime".into(), Value::Int(30))]),
    });
    let Dispatched::Call(id, call) = c.dispatch(save.unwrap()) else {
        panic!()
    };
    assert!(matches!(c.status(&edit), Status::Pending(p) if p.call.operation == UPDATE_MOVIE));
    let done = Fake(BTreeMap::from([(
        UPDATE_MOVIE,
        Ok(Outcome::Found(Answer::Done)),
    )]));
    c.complete(id, block_on(done.call(call)));
    assert_eq!(
        c.current(),
        &detail,
        "the update's answer names no entity: the call's opens"
    );
    assert!(c.back());
    assert_eq!(c.current(), &list, "Back skips the saved form");
    assert!(!c.can_go_back());
}

#[test]
fn an_attach_from_a_form_keeps_what_was_typed() {
    let (m1, p1) = (Id::from_text("M1"), Id::from_text("P1"));
    let edit = at("MovieClient", ViewKind::Edit, Some(&m1));
    let link = OperationRef {
        controller: "MovieController",
        method: "link_movie_actors",
    };
    let mut keys = keys(false);
    keys.insert(
        ("MovieClient", "link_actors"),
        Target::Server {
            operation: link,
            then: None,
        },
    );
    keys.insert(
        ("MovieClient", "save"),
        Target::Server {
            operation: UPDATE_MOVIE,
            then: Some(ClientTarget {
                controller: "MovieClient",
                view: ViewKind::Detail,
            }),
        },
    );
    let (mut c, _) = client(keys, edit.clone());
    c.draft_mut(&edit).insert("runtime".into(), Value::Int(30));
    let attach = MOVIE_CLIENT.raise(Gesture::Submit {
        action: "link_actors",
        entity: Some(m1.clone()),
        draft: Fields::from([("actor".into(), Value::text(p1.as_str()))]),
    });
    let done = Fake(BTreeMap::from([
        (link, Ok(Outcome::Found(Answer::Done))),
        (UPDATE_MOVIE, Ok(Outcome::Found(Answer::Done))),
    ]));
    let dispatched = c.dispatch(attach.unwrap());
    send(&mut c, &done, dispatched);
    assert_eq!(c.current(), &edit);
    let save = MOVIE_CLIENT.raise(Gesture::Submit {
        action: "save",
        entity: Some(m1.clone()),
        draft: c.draft(&edit).cloned().unwrap_or_default(),
    });
    let Dispatched::Call(id, call) = c.dispatch(save.unwrap()) else {
        panic!()
    };
    assert_eq!(
        call.input["runtime"],
        Value::Int(30),
        "Save sends what was typed before the attach"
    );
    c.complete(id, block_on(done.call(call)));
    assert_eq!(c.draft(&edit), None, "a saved form's draft is gone");
}
