//! The decisions sheet's treatments: 02, 03, 07, 14.

use super::*;

/// Eight officers in two offices: who does casework and who inspects, before and after.
fn teams(title: &str, inspects: impl Fn(usize) -> bool) -> Landscape {
    let scopes = [("north", "North office"), ("south", "South office")].map(|(id, name)| Scope { id: id.into(), name: name.into(), ..Scope::default() });
    let officer = |i: usize| comp(&format!("officer-{}", i + 1), &format!("Officer {}", i + 1), "", if i < 4 { "north" } else { "south" }, if inspects(i) { "inspection" } else { "casework" }, "");
    Landscape { title: title.into(), scopes: scopes.into(), components: (0..8).map(officer).collect(), ..Landscape::default() }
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
    let drawn = |v: f64| Value::new(v, Evidence::Synthetic, "median, completed runs only; in the drawings of issue #237");
    let share = |id: &str, name: &str, v: Option<f64>| reading(id, "Runs that finished within 42 months", name, "%", v.map_or_else(|| Value::missing("issue #237 gives no share for the project alone"), |v| Value::new(v, Evidence::Synthetic, STATED)));
    use {Concept as C, Standing as S};
    vec![
        t("c02-emergence", C::Emergence, "Candidate pattern in completion times", S::Result, Content::Readings(vec![
            reading("case-alone", "Case system: median completion month", "Case system alone", "months", drawn(29.0)),
            reading("case-together", "Case system: median completion month", "Case system with the portal", "months", drawn(38.0)),
            reading("portal-alone", "Portal: median completion month", "Portal alone", "months", drawn(17.0)),
            reading("portal-together", "Portal: median completion month", "Portal with the case system", "months", drawn(37.5)),
            share("case-share-alone", "Case system alone", None),
            share("case-share", "Case system with the portal", Some(56.0)),
            share("portal-share-alone", "Portal alone", None),
            share("portal-share", "Portal with the case system", Some(58.0)),
        ]), vec![open("that the projects' interaction causes the shift. It is a candidate explanation, to be tested separately.")], &["The medians leave out the runs that did not finish, so read them with the shares."]),
        t("c03-self-organisation", C::SelfOrganisation, "Officers choose nearby collaborators", S::Hypothesis, Content::Change(Box::new((teams("mixed teams", |i| i % 2 == 1), teams("local clusters", |i| i >= 4)))), vec![open("that such clusters form. No experiment has shown it.")], &["Local rule: an officer takes the kind of case the officers nearby work on. Nobody assigns the work; a scheduled allocation could give the same picture.", "Each officer keeps an ID before and after. Eight officers stand for the pool."]),
        t("c07-adaptation", C::Adaptation, "A revised overtime rule", S::Hypothesis, axes("Perceived workload (no unit)", "Overtime response (no unit)", vec![
            curve("rule-before", "Original rule", &[(0.0, 11.0), (66.0, 11.0), (90.0, 85.0), (100.0, 85.0)], false),
            curve("rule-after", "Revised rule", &[(0.0, 11.0), (30.0, 11.0), (54.0, 85.0), (100.0, 85.0)], false),
        ], &[("revised start", 30.0), ("original start", 66.0)], None), vec![open("that the team learns. A late answer under one fixed rule would not be adaptation either.")], &["Both rules use the same scale: at the same workload the revised rule starts overtime earlier.", MADE_UP]),
        t("c14-distributed-control", C::DistributedControl, "Delegated decisions", S::Hypothesis, Content::Structure(Notation::Architecture, control(), vec![]), vec![open("how much each decision adds to service capacity. No contribution was measured.")], &[]),
    ]
}
