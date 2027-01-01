//! The decisions sheet's treatments: 02, 03, 07, 14.

use super::*;

/// Sixteen officers, four to a row: who does casework, who inspects and who works together.
fn teams(title: &str, inspects: impl Fn(usize, usize) -> bool, together: impl Fn(usize, usize) -> bool) -> Landscape {
    let scopes = [("north", "North office"), ("south", "South office")].map(|(id, name)| Scope { id: id.into(), name: name.into(), ..Scope::default() });
    let officer = |i: usize| comp(&format!("officer-{}", i + 1), &format!("Officer {}", i + 1), "", if i < 8 { "north" } else { "south" }, if inspects(i % 4, i / 4) { "inspection" } else { "casework" }, "");
    let works = |a: usize, b: usize| link(&format!("with-{}-{}", a + 1, b + 1), "", &format!("officer-{}", a + 1), &format!("officer-{}", b + 1), "works with");
    let beside = (0..16).filter(|i| i % 4 < 3).map(|i| (i, i + 1));
    let links = beside.chain((0..12).map(|i| (i, i + 4))).filter(|(a, b)| together(*a, *b)).map(|(a, b)| works(a, b)).collect();
    Landscape { title: title.into(), scopes: scopes.into(), components: (0..16).map(officer).collect(), links, ..Landscape::default() }
}

fn control() -> Landscape {
    let mut l = Landscape { title: "Who sees what and moves what".into(), ..Landscape::default() };
    for (id, name) in [("signals", "Signals"), ("makers", "Decision makers"), ("outcome", "Shared outcome")] {
        l.scopes.push(Scope { id: id.into(), name: name.into(), ..Scope::default() });
    }
    for (signal, seen, who, name, does) in [("vacancies", "Vacancies", "hr", "HR", "recruit"), ("queue", "Queue", "operations", "Operations", "add shifts"), ("it-load", "IT load", "it", "IT", "reschedule")] {
        l.components.extend([comp(signal, seen, "", "signals", "", ""), comp(who, name, "", "makers", "", "")]);
        l.links.extend([link(&format!("{signal}-{who}"), "", signal, who, "sees"), link(&format!("{who}-capacity"), "", who, "capacity", does)]);
    }
    l.components.push(comp("capacity", "Service capacity", "", "outcome", "", ""));
    l
}

pub(super) fn treatments() -> Vec<Treatment> {
    let median = |id: &str, name: &str, v: f64| reading(id, "Median month · completed runs only", name, "months", Value::new(v, Evidence::Synthetic, "in the drawings of issue #237"));
    let share = |id: &str, name: &str, v: Option<f64>| reading(id, "Runs that finished within 42 months", name, "%", v.map_or_else(|| Value::missing("issue #237 gives no share for the project alone"), |v| Value::new(v, Evidence::Synthetic, STATED)));
    let named = |ids: [&str; 4], name: &str| ids.map(|id| (id.to_owned(), name.to_owned()));
    use {Concept as C, Standing as S};
    vec![
        Treatment { card: Card {
            short: [named(["case-alone", "portal-alone", "case-share-alone", "portal-share-alone"], "Alone"), named(["case-together", "portal-together", "case-share", "portal-share"], "Together")].concat(),
            x: Axis { ticks: Some(vec![0.0, 10.0, 20.0, 30.0, 40.0]), ..Axis::default() },
            ..Card::default()
        }, ..t("c02-emergence", C::Emergence, "Candidate pattern in completion times", S::Result, Content::Readings(vec![
            median("case-alone", "Case system", 29.0),
            median("case-together", "Case system", 38.0),
            median("portal-alone", "Portal", 17.0),
            median("portal-together", "Portal", 37.5),
            share("case-share-alone", "Case system", None),
            share("case-share", "Case system", Some(56.0)),
            share("portal-share-alone", "Portal", None),
            share("portal-share", "Portal", Some(58.0)),
        ]), vec![open("that the projects' interaction causes the shift. It is a candidate explanation, to be tested separately.")], &["The medians leave out the runs that did not finish, so read them with the shares."]) },
        t("c03-self-organisation", C::SelfOrganisation, "Officers choose nearby collaborators", S::Hypothesis, Content::Change(Box::new((teams("mixed teams", |x, y| (x + y) % 2 == 1, |_, _| false), teams("local clusters", |x, y| (x / 2 + y / 2) % 2 == 1, |a, b| (a % 4 / 2, a / 8) == (b % 4 / 2, b / 8))))), vec![open("that such clusters form. No experiment has shown it.")], &["Local rule: an officer takes the kind of case the officers nearby work on. Nobody assigns the work; a scheduled allocation could give the same picture.", "Each officer keeps an ID before and after. Sixteen officers stand for the pool."]),
        Treatment { card: Card {
            short: vec![("rule-before".into(), "Original".into()), ("rule-after".into(), "Revised".into())],
            x: Axis { ticks: Some(vec![]), ..Axis::default() },
            y: Axis { ticks: Some(vec![]), ..Axis::default() },
            zones: vec![Zone { name: "the revised rule already answers, the original does not".into(), from: 30.0, to: 66.0, look: Some(0), ..Zone::default() }],
            looks: vec![("rule-before".into(), 1), ("rule-after".into(), 0)],
            ..Card::default()
        }, ..t("c07-adaptation", C::Adaptation, "A revised overtime rule", S::Hypothesis, axes("Perceived workload", "Overtime response", vec![
            curve("rule-before", "Original rule", &[(0.0, 11.0), (66.0, 11.0), (90.0, 85.0), (100.0, 85.0)], false),
            curve("rule-after", "Revised rule", &[(0.0, 11.0), (30.0, 11.0), (54.0, 85.0), (100.0, 85.0)], false),
        ], &[("revised start", 30.0), ("original start", 66.0)], None), vec![open("that the team learns. A late answer under one fixed rule would not be adaptation either.")], &["Both rules use the same scale: at the same workload the revised rule starts overtime earlier.", MADE_UP]) },
        t("c14-distributed-control", C::DistributedControl, "Delegated decisions", S::Hypothesis, Content::Structure(Notation::Architecture, control(), vec![]), vec![open("how much each decision adds to service capacity. No contribution was measured.")], &[]),
    ]
}
