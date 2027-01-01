//! The structure sheet's treatments: 01, 04, 11, 15.

use super::*;

fn boundary() -> Landscape {
    let scopes = vec![
        Scope { id: "outside".into(), name: "Outside the model".into(), external: true, ..Scope::default() },
        Scope { id: "inside".into(), name: "Licensing model".into(), ..Scope::default() },
    ];
    let c = |id: &str, name: &str, scope: &str, note: &str, external: bool| Component { external, ..comp(id, name, "", scope, "", note) };
    let components = vec![
        c("newcomers", "External applicants", "outside", "35 per month", true),
        c("population", "Licensees", "inside", "4,200 at the start", false),
        c("all-arrivals", "Arrivals", "inside", "385 per month", false),
    ];
    let links = vec![link("from-outside", "", "newcomers", "all-arrivals", "35 / month"), link("from-inside", "", "population", "all-arrivals", "350 / month")];
    Landscape { title: "Applications in the starting month".into(), scopes, components, links, ..Landscape::default() }
}

fn goals() -> Landscape {
    let goal = |id: &str, name: &str, parent: &str, note: &str| Scope { id: id.into(), name: name.into(), parent: (!parent.is_empty()).then(|| parent.into()), note: note.into(), ..Scope::default() };
    let scopes = vec![
        goal("reliable", "Reliable business licensing", "", ""),
        goal("goal-time", "Decision time", "reliable", "≤ 14 days, end of 2028"),
        goal("goal-lapse", "Annual lapse", "reliable", "≤ 7%, mid-2029"),
    ];
    let pool = |id: &str, scope: &str| comp(id, "Licensing officers", "", scope, "shared", "the same pool");
    Landscape { title: "Goal and targets".into(), scopes, components: vec![pool("officers-time", "goal-time"), pool("officers-lapse", "goal-lapse")], ..Landscape::default() }
}

pub(super) fn treatments() -> Vec<Treatment> {
    use {Concept as C, Standing as S};
    vec![
        Treatment {
            card: Card { pictures: vec![("decided".into(), Picture::Done)], ..Card::default() },
            ..t("c01-feedback", C::Feedback, "Rework loop", S::Structure, Content::Loop("rework-loop".into()), vec![], &["Completions counts attempts. The part that fails branches off as rework and is work again; the rest are decided licences."])
        },
        Treatment { card: Card { basis: "Model + experiment".into(), ..Card::default() }, ..t("c04-levers-and-hubs", C::LeversAndHubs, "Shared staff", S::Structure, Content::Hub("officers".into(), vec![
            reading("peak-load-18", "Peak casework demand / capacity, median (experiment result)", "New case system, 18 posts", "×", Value::new(1.46, Evidence::Synthetic, "in the drawings of issue #237")),
            reading("peak-load-20", "Peak casework demand / capacity, median (experiment result)", "New case system, 20 posts", "×", Value::new(1.02, Evidence::Synthetic, "in the drawings of issue #237")),
        ]), vec![Claim { text: "with the new case system, 20 posts instead of 18 lower the median peak load.".into(), support: Some("200 synthetic runs per scenario.".into()) }, open("that the officer pool is a lever because it has many links. Links alone do not show leverage.")], &["Inspections draw on the same officers. They are not a step of every licence decision."]) },
        Treatment { card: Card { basis: "Model inputs".into(), ..Card::default() }, ..t("c11-open-system", C::OpenSystem, "Starting month", S::Structure, Content::Structure(Notation::Architecture, boundary(), vec![("population".into(), "licensees".into()), ("all-arrivals".into(), "arrivals".into())]), vec![], &["Synthetic inputs of the starting month: 35 external applications and 350 that the opening population of 4,200 licensees generates."]) },
        Treatment { card: Card { basis: "DAF structure".into(), ..Card::default() }, ..t("c15-nested-systems", C::NestedSystems, "Goal hierarchy", S::Structure, Content::Structure(Notation::Nested, goals(), vec![("officers-time".into(), "officers".into()), ("officers-lapse".into(), "officers".into())]), vec![], &["A box inside another is a target the goal is made of. The officer pool is drawn in both and is one resource; its place under Annual lapse is this fixture's assumption."]) },
    ]
}
