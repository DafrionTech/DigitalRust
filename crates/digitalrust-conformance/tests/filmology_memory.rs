//! Filmology scenario steps 1–16 in memory, plus the Step 1 checks that need no store or service.
//! Rules (steps 4, 7, 11 colour, 18–20) and the action key (17) arrive with the dispatcher.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_core::concept::Value;
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;

fn text(t: &str) -> Value {
    Value::text(t)
}

fn one(graph: &Graph, id: &Id, role: &str) -> Id {
    let related = graph.related(id, role).unwrap();
    assert_eq!(related.len(), 1, "{role} of {id}");
    related[0].clone()
}

#[test]
fn scenario_in_memory() {
    let mut g = Graph::new(&MODEL);

    // 1–2: typed value and its restriction.
    let d1 = g
        .create("Date", [("year", Value::Int(1927))], vec![])
        .unwrap();
    let before = g.clone().read(&d1).cloned();
    assert!(matches!(
        g.create("Date", [("year", Value::Int(927))], vec![]),
        Err(Refusal::Restriction { .. })
    ));
    assert_eq!(g.find("Date", "year", &Value::Int(927)), Vec::<Id>::new());
    assert_eq!(g.read(&d1).cloned(), before);

    // 3: a director has the name it inherits.
    let p1 = g
        .create("Director", [("name", text("Director One"))], vec![])
        .unwrap();
    assert_eq!(
        g.read(&p1).unwrap().get("name"),
        Some(&text("Director One"))
    );

    // 4: the poster is created through the movie and owned by it.
    let m1 = g
        .create(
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
        )
        .unwrap();
    let po1 = one(&g, &m1, "primaryPoster");
    assert_eq!(
        g.read(&po1).unwrap().get("fileName"),
        Some(&text("film-one.png"))
    );
    assert_eq!(one(&g, &po1, "movie"), m1);

    // 5: everything a movie needs is created by default; deleting it keeps the aggregated defaults.
    let x = g
        .create("Movie", [("name", text("Film X"))], vec![])
        .unwrap();
    let (x_poster, x_date, x_director) = (
        one(&g, &x, "primaryPoster"),
        one(&g, &x, "releaseDate"),
        one(&g, &x, "director"),
    );
    assert_eq!(
        g.read(&x_date).unwrap().get("year"),
        Some(&Value::Int(2000))
    );
    assert!(g.related(&x, "premiereDate").unwrap().is_empty());
    g.delete(&x).unwrap();
    assert!(g.read(&x).is_none() && g.read(&x_poster).is_none());
    assert!(g.read(&x_date).is_some() && g.read(&x_director).is_some());

    // 6: many-to-many association, followed both ways.
    let a1 = g
        .create("Actor", [("name", text("Actor One"))], vec![])
        .unwrap();
    g.attach(&m1, "cast", &a1).unwrap();
    assert_eq!(g.related(&m1, "cast").unwrap(), vec![a1.clone()]);
    assert_eq!(g.related(&a1, "appearsIn").unwrap(), vec![m1.clone()]);

    // 7
    let d2 = g
        .create("Date", [("year", Value::Int(1984))], vec![])
        .unwrap();
    let m2 = g
        .create(
            "Movie",
            [("name", text("Film Two")), ("color", text("color"))],
            vec![
                ("primaryPoster", Related::New(vec![])),
                ("releaseDate", Related::Existing(d2.clone())),
                ("director", Related::Existing(p1.clone())),
            ],
        )
        .unwrap();

    // 8
    let mut movies = g.related(&p1, "movies").unwrap();
    movies.sort();
    let mut expected = vec![m1.clone(), m2.clone()];
    expected.sort();
    assert_eq!(movies, expected);

    // 9: a delete that would leave movies without a director is refused.
    assert!(matches!(g.delete(&p1), Err(Refusal::Multiplicity { .. })));
    assert!(g.read(&p1).is_some() && g.read(&m1).is_some() && g.read(&m2).is_some());

    // 10: two roles between the same types stay apart.
    g.attach(&m2, "premiereDate", &d1).unwrap();
    assert_eq!(g.related(&d1, "released").unwrap(), vec![m1.clone()]);
    assert_eq!(g.related(&d1, "premiered").unwrap(), vec![m2.clone()]);

    // 11
    g.replace(&m2, "releaseDate", &d1).unwrap();
    assert_eq!(g.related(&d1, "released").unwrap().len(), 2);
    assert_eq!(g.read(&m2).unwrap().get("color"), Some(&text("color")));

    // 12: an owned child cannot be detached.
    assert!(matches!(
        g.detach(&m1, "primaryPoster", &po1),
        Err(Refusal::Composition { .. })
    ));

    // 13: deleting the parent deletes its child; aggregated and associated entities remain.
    g.delete(&m1).unwrap();
    assert!(g.read(&m1).is_none() && g.read(&po1).is_none());
    assert!(g.read(&d1).is_some() && g.read(&p1).is_some() && g.read(&a1).is_some());
    assert!(g.related(&a1, "appearsIn").unwrap().is_empty());

    // 14: absent, not an error.
    assert!(g.read(&m1).is_none());

    // 15–16: the value reference reads through the director and cannot be set.
    assert_eq!(
        g.value(&m2, "directorName").unwrap(),
        Some(text("Director One"))
    );
    let snapshot = (g.read(&m2).cloned(), g.read(&p1).cloned());
    assert!(matches!(
        g.update(&m2, "directorName", text("Someone Else")),
        Err(Refusal::ValueReference { .. })
    ));
    assert_eq!((g.read(&m2).cloned(), g.read(&p1).cloned()), snapshot);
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

/// Certification sheet 1.9, in memory: a missing director refuses the movie and its poster together.
#[test]
fn a_missing_director_stores_neither_movie_nor_poster() {
    let mut g = Graph::new(&MODEL);
    let result = g.create(
        "Movie",
        [("name", text("Orphan"))],
        vec![
            (
                "primaryPoster",
                Related::New(vec![("fileName", text("orphan.png"))]),
            ),
            ("director", Related::Existing(Id::from_text("missing"))),
        ],
    );
    assert!(matches!(result, Err(Refusal::NoSuchEntity(_))));
    assert!(g.find("Movie", "name", &text("Orphan")).is_empty());
    assert!(g.find("Poster", "fileName", &text("orphan.png")).is_empty());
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
