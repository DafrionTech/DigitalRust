//! Filmology's production rules on the in-memory graph: scenario steps 4, 7, 11, 18, 19 and 20.

use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_rules::{RULES, SILENT_ERA_COLOR};
use digitalrust_core::concept::Value;
use digitalrust_core::entity::Literal;
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::id::Id;
use digitalrust_core::rule::{Assignment, Expression, ProductionRule, Scope};
use digitalrust_core::validation::Refusal;
use digitalrust_runtime::rules::evaluate;

fn text(t: &str) -> Value {
    Value::text(t)
}

/// One request: the change and the rules it triggers are kept together, or nothing is (spec "Action 20").
fn request<T>(
    graph: &mut Graph,
    change: impl FnOnce(&mut Graph) -> Result<T, Refusal>,
) -> Result<T, Refusal> {
    let mut after = graph.clone();
    let out = change(&mut after)?;
    evaluate(&RULES, graph, &mut after)?;
    *graph = after;
    Ok(out)
}

fn get(graph: &Graph, id: &Id, name: &str) -> Value {
    graph.value(id, name).unwrap().unwrap()
}

fn movie(
    g: &mut Graph,
    values: Vec<(&'static str, Value)>,
    date: &Id,
    director: &Id,
) -> Result<Id, Refusal> {
    request(g, |g| {
        g.create(
            "Movie",
            values,
            vec![
                ("primaryPoster", Related::New(vec![])),
                ("releaseDate", Related::Existing(date.clone())),
                ("director", Related::Existing(director.clone())),
            ],
        )
    })
}

struct Store {
    g: Graph,
    d1: Id,
    d2: Id,
    p1: Id,
}

fn store() -> Store {
    let mut g = Graph::new(&MODEL);
    let d1 = request(&mut g, |g| {
        g.create("Date", [("year", Value::Int(1927))], vec![])
    })
    .unwrap();
    let d2 = request(&mut g, |g| {
        g.create("Date", [("year", Value::Int(1984))], vec![])
    })
    .unwrap();
    let p1 = request(&mut g, |g| {
        g.create("Director", [("name", text("Director One"))], vec![])
    })
    .unwrap();
    Store { g, d1, d2, p1 }
}

#[test]
fn step_4_a_silent_era_movie_becomes_black_and_white() {
    let Store { mut g, d1, p1, .. } = store();
    let m1 = movie(
        &mut g,
        vec![("name", text("Film One")), ("color", text(""))],
        &d1,
        &p1,
    )
    .unwrap();
    assert_eq!(get(&g, &m1, "color"), text("black and white"));
}

#[test]
fn steps_7_and_11_a_given_color_stays() {
    let Store {
        mut g, d1, d2, p1, ..
    } = store();
    let m2 = movie(
        &mut g,
        vec![("name", text("Film Two")), ("color", text("color"))],
        &d2,
        &p1,
    )
    .unwrap();
    assert_eq!(get(&g, &m2, "color"), text("color"), "step 7");

    request(&mut g, |g| g.replace(&m2, "releaseDate", &d1)).unwrap();
    assert_eq!(g.related(&m2, "releaseDate").unwrap(), vec![d1]);
    assert_eq!(get(&g, &m2, "color"), text("color"), "step 11");
}

#[test]
fn steps_18_to_20_short_film_label() {
    let Store { mut g, d2, p1, .. } = store();
    let m2 = movie(&mut g, vec![("name", text("Film Two"))], &d2, &p1).unwrap();

    // 18: both assignments of one firing are kept.
    request(&mut g, |g| g.update(&m2, "runtime", Value::Int(30))).unwrap();
    assert_eq!(get(&g, &m2, "description"), text("short film"));
    assert_eq!(get(&g, &m2, "alias"), text("Film Two (short)"));

    // 19: the default runtime is 0, so the rule does not apply at creation.
    let empty = vec![
        ("name", text("The Longest Film Name")),
        ("description", text("")),
        ("alias", text("")),
    ];
    let m3 = movie(&mut g, empty, &d2, &p1).unwrap();
    assert_eq!(get(&g, &m3, "description"), text(""));
    assert_eq!(get(&g, &m3, "alias"), text(""));

    // 20: the alias would be 29 characters, more than 20, so neither change is kept.
    let r = request(&mut g, |g| g.update(&m3, "runtime", Value::Int(30))).unwrap_err();
    assert!(
        matches!(&r, Refusal::Restriction { value, .. } if value == "alias"),
        "{r:?}"
    );
    assert_eq!(get(&g, &m3, "description"), text(""));
    assert_eq!(get(&g, &m3, "alias"), text(""));
    // DigitalRust choice (spec "Action 20"): the triggering runtime change is rolled back too.
    assert_eq!(get(&g, &m3, "runtime"), Value::Int(0));
}

#[test]
fn an_unrelated_change_fires_nothing() {
    let Store { mut g, d1, p1, .. } = store();
    let m1 = movie(&mut g, vec![("name", text("Film One"))], &d1, &p1).unwrap();
    request(&mut g, |g| g.update(&m1, "color", text(""))).unwrap();

    // The release year is still before 1930 and the color empty, but the release date did not change.
    let before = g.clone();
    let mut after = g.clone();
    after.update(&m1, "plot", text("A plot.")).unwrap();
    evaluate(&RULES, &before, &mut after).unwrap();
    assert_eq!(get(&after, &m1, "color"), text(""));
}

#[test]
fn an_out_of_scope_write_is_refused() {
    static WRITES_THE_DATE: [ProductionRule; 1] = [ProductionRule {
        assignments: &[Assignment {
            on: Scope::Role("releaseDate"),
            value: "year",
            to: Expression::Literal(Literal::Integer(1929)),
        }],
        ..SILENT_ERA_COLOR
    }];
    let Store { g, d1, p1, .. } = store();
    let mut after = g.clone();
    let m = after
        .create(
            "Movie",
            [("name", text("Film"))],
            vec![
                ("releaseDate", Related::Existing(d1.clone())),
                ("director", Related::Existing(p1)),
            ],
        )
        .unwrap();
    let r = evaluate(&WRITES_THE_DATE, &g, &mut after).unwrap_err();
    assert_eq!(
        r,
        Refusal::OutOfScope {
            rule: "silent_era_color".into(),
            entity: "releaseDate".into()
        }
    );
    assert_eq!(get(&after, &d1, "year"), Value::Int(1927));
    assert_eq!(get(&after, &m, "color"), text(""));
}
