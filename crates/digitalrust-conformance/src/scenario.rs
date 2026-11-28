//! The Filmology scenario, steps 1–16, one request per step against any [`Store`] (Aphrodites reference §6).
//! It drives the graph directly, without rules. Steps 1–20 through the dispatcher, rules and HTTP
//! are in `crates/digitalrust-axum/tests/filmology_scenario.rs`.
//! A failed expectation panics with the step number.

use digitalrust_core::concept::Value;
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;
use digitalrust_runtime::persistence::{Store, WorkError};

fn text(t: &str) -> Value {
    Value::text(t)
}

/// One request.
async fn run<S: Store, T: Send>(
    store: &S,
    work: impl FnOnce(&mut Graph) -> Result<T, Refusal> + Send,
) -> Result<T, WorkError> {
    store
        .transaction(|g| work(g).map_err(WorkError::from))
        .await
}

/// One request that must succeed.
async fn ok<S: Store, T: Send>(
    store: &S,
    step: u32,
    work: impl FnOnce(&mut Graph) -> Result<T, Refusal> + Send,
) -> T {
    run(store, work)
        .await
        .unwrap_or_else(|e| panic!("step {step}: {e:?}"))
}

fn one(g: &Graph, id: &Id, role: &str) -> Result<Id, Refusal> {
    let related = g.related(id, role)?;
    assert_eq!(related.len(), 1, "{role} of {id}");
    Ok(related[0].clone())
}

fn sorted(mut ids: Vec<Id>) -> Vec<Id> {
    ids.sort();
    ids
}

fn refused(result: Result<impl std::fmt::Debug, WorkError>, step: u32) -> Refusal {
    match result {
        Err(WorkError::Refused(refusal)) => refusal,
        other => panic!("step {step}: expected a refusal, got {other:?}"),
    }
}

/// Runs the scenario on an empty store and returns the identifiers it left: (D1, D2, P1, A1, M2).
pub async fn filmology<S: Store>(s: &S) -> (Id, Id, Id, Id, Id) {
    // 1–2: a typed value and its restriction.
    let d1 = ok(s, 1, |g| {
        g.create("Date", [("year", Value::Int(1927))], vec![])
    })
    .await;
    let r = refused(
        run(s, |g| g.create("Date", [("year", Value::Int(927))], vec![])).await,
        2,
    );
    assert!(matches!(r, Refusal::Restriction { .. }), "step 2: {r:?}");
    let dates = ok(s, 2, |g| Ok(g.find("Date", "year", &Value::Int(927)))).await;
    assert!(dates.is_empty(), "step 2: nothing stored");

    // 3: a director has the name it inherits.
    let p1 = ok(s, 3, |g| {
        g.create("Director", [("name", text("Director One"))], vec![])
    })
    .await;

    // 4: the poster is created through the movie and owned by it.
    let (m1, po1) = ok(s, 4, |g| {
        let m1 = g.create(
            "Movie",
            [("name", text("Film One")), ("color", text(""))],
            vec![
                (
                    "primaryPoster",
                    Related::New(vec![("fileName", text("film-one.png"))]),
                ),
                ("releaseDate", Related::Existing(d1.clone())),
                ("director", Related::Existing(p1.clone())),
            ],
        )?;
        let po1 = one(g, &m1, "primaryPoster")?;
        Ok((m1, po1))
    })
    .await;
    ok(s, 4, |g| {
        let poster = g.read(&po1).expect("step 4: poster stored");
        assert_eq!(poster.get("fileName"), Some(&text("film-one.png")));
        assert_eq!(one(g, &po1, "movie")?, m1);
        Ok(())
    })
    .await;

    // 5: everything a movie needs is created by default; deleting it keeps the aggregated defaults.
    let (x, defaults) = ok(s, 5, |g| {
        let x = g.create("Movie", [("name", text("Film X"))], vec![])?;
        let defaults = [
            one(g, &x, "primaryPoster")?,
            one(g, &x, "releaseDate")?,
            one(g, &x, "director")?,
        ];
        Ok((x, defaults))
    })
    .await;
    ok(s, 5, |g| {
        assert_eq!(
            g.read(&defaults[1]).and_then(|d| d.get("year")),
            Some(&Value::Int(2000))
        );
        assert!(g.related(&x, "premiereDate")?.is_empty());
        g.delete(&x)
    })
    .await;
    ok(s, 5, |g| {
        assert!(g.read(&x).is_none() && g.read(&defaults[0]).is_none());
        assert!(g.read(&defaults[1]).is_some() && g.read(&defaults[2]).is_some());
        Ok(())
    })
    .await;

    // 6: a many-to-many association, followed both ways.
    let a1 = ok(s, 6, |g| {
        let a1 = g.create("Actor", [("name", text("Actor One"))], vec![])?;
        g.attach(&m1, "cast", &a1)?;
        Ok(a1)
    })
    .await;
    ok(s, 6, |g| {
        assert_eq!(g.related(&m1, "cast")?, vec![a1.clone()]);
        assert_eq!(g.related(&a1, "appearsIn")?, vec![m1.clone()]);
        Ok(())
    })
    .await;

    // 7
    let (d2, m2) = ok(s, 7, |g| {
        let d2 = g.create("Date", [("year", Value::Int(1984))], vec![])?;
        let m2 = g.create(
            "Movie",
            [("name", text("Film Two")), ("color", text("color"))],
            vec![
                ("primaryPoster", Related::New(vec![])),
                ("releaseDate", Related::Existing(d2.clone())),
                ("director", Related::Existing(p1.clone())),
            ],
        )?;
        Ok((d2, m2))
    })
    .await;

    // 8
    let movies = ok(s, 8, |g| g.related(&p1, "movies")).await;
    assert_eq!(
        sorted(movies),
        sorted(vec![m1.clone(), m2.clone()]),
        "step 8"
    );

    // 9: a delete that would leave movies without a director is refused.
    let r = refused(run(s, |g| g.delete(&p1)).await, 9);
    assert!(matches!(r, Refusal::Multiplicity { .. }), "step 9: {r:?}");
    ok(s, 9, |g| {
        assert!(g.read(&p1).is_some() && g.read(&m1).is_some() && g.read(&m2).is_some());
        Ok(())
    })
    .await;

    // 10: two roles between the same types stay apart.
    ok(s, 10, |g| g.attach(&m2, "premiereDate", &d1)).await;
    ok(s, 10, |g| {
        assert_eq!(g.related(&d1, "released")?, vec![m1.clone()]);
        assert_eq!(g.related(&d1, "premiered")?, vec![m2.clone()]);
        Ok(())
    })
    .await;

    // 11
    ok(s, 11, |g| g.replace(&m2, "releaseDate", &d1)).await;
    ok(s, 11, |g| {
        assert_eq!(
            sorted(g.related(&d1, "released")?),
            sorted(vec![m1.clone(), m2.clone()])
        );
        assert_eq!(
            g.read(&m2).and_then(|m| m.get("color")),
            Some(&text("color"))
        );
        Ok(())
    })
    .await;

    // 12: an owned child cannot be detached.
    let r = refused(run(s, |g| g.detach(&m1, "primaryPoster", &po1)).await, 12);
    assert!(matches!(r, Refusal::Composition { .. }), "step 12: {r:?}");

    // 13: deleting the parent deletes its child; aggregated and associated entities remain.
    ok(s, 13, |g| g.delete(&m1)).await;
    ok(s, 13, |g| {
        assert!(g.read(&m1).is_none() && g.read(&po1).is_none());
        assert!(g.read(&d1).is_some() && g.read(&p1).is_some() && g.read(&a1).is_some());
        assert!(g.related(&a1, "appearsIn")?.is_empty());
        Ok(())
    })
    .await;

    // 14: absent is a result, not an error.
    assert!(ok(s, 14, |g| Ok(g.read(&m1).cloned())).await.is_none());

    // 15–16: the value reference reads through the director and cannot be set.
    let shown = ok(s, 15, |g| g.value(&m2, "directorName")).await;
    assert_eq!(shown, Some(text("Director One")), "step 15");
    let before = ok(s, 16, |g| Ok((g.read(&m2).cloned(), g.read(&p1).cloned()))).await;
    let r = refused(
        run(s, |g| g.update(&m2, "directorName", text("Someone Else"))).await,
        16,
    );
    assert!(
        matches!(r, Refusal::ValueReference { .. }),
        "step 16: {r:?}"
    );
    let after = ok(s, 16, |g| Ok((g.read(&m2).cloned(), g.read(&p1).cloned()))).await;
    assert_eq!(after, before, "step 16: unchanged");

    (d1, d2, p1, a1, m2)
}

/// Certification sheet 1.9: a movie with a poster and a director that does not exist is refused,
/// and neither the movie nor the poster is stored.
pub async fn missing_director_stores_nothing<S: Store>(s: &S) {
    let r = refused(
        run(s, |g| {
            g.create(
                "Movie",
                [("name", text("Orphan"))],
                vec![
                    (
                        "primaryPoster",
                        Related::New(vec![("fileName", text("orphan.png"))]),
                    ),
                    ("director", Related::Existing(Id::from_text("missing"))),
                ],
            )
        })
        .await,
        0,
    );
    assert!(matches!(r, Refusal::NoSuchEntity(_)), "1.9: {r:?}");
    ok(s, 0, |g| {
        assert!(g.find("Movie", "name", &text("Orphan")).is_empty());
        assert!(g.find("Poster", "fileName", &text("orphan.png")).is_empty());
        Ok(())
    })
    .await;
}

/// Rule 1.8: find by the value of a related entity, with no hand-written query.
pub async fn find_by_related_value<S: Store>(s: &S, m2: &Id) {
    let found = ok(s, 0, |g| {
        g.find_related("Movie", "director", "name", &text("Director One"))
    })
    .await;
    assert_eq!(found, vec![m2.clone()], "1.8");
}
