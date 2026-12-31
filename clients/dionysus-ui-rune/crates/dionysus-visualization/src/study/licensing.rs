//! The synthetic municipal licensing study (#237): replace the case system and still decide
//! licences within 14 days by the end of 2028?
//!
//! Every experiment value is stated in issue #237 or read off the lines of its drawings; what
//! those do not give is left missing. The equations, bindings and hypothetical curves are
//! hand-made for this fixture and say so. It is not the output of a simulator.

use super::*;
use crate::architecture::{Component, Scope};
use crate::models::{comp, link};

const DRAWN: &str = "read off the line in the drawings of issue #237";
const STATED: &str = "stated in issue #237";
const BY_HAND: &str = "hand-made for this fixture, not from the experiment";

/// Quarterly medians with P10 and P90, months 0 to 42.
fn quarters(scenario: &str, kpi: &str, v: &[f64; 15], band: Option<(&[f64; 15], &[f64; 15])>, evidence: Evidence) -> Series {
    let sample = |i: usize| Sample { at: i as f64 * 3.0, value: Some(v[i]), evidence, band: band.map(|(a, b)| Band { p10: a[i], p90: b[i], evidence }) };
    Series { scenario: scenario.into(), kpi: kpi.into(), samples: (0..15).map(sample).collect() }
}

fn input(id: &str, name: &str, unit: &str, element: &str, scenario: &str, value: Value) -> Input {
    let some = |x: &str| (!x.is_empty()).then(|| x.to_owned());
    Input { id: id.into(), name: name.into(), unit: unit.into(), element: some(element), scenario: some(scenario), value }
}

fn relation(id: &str, equation: &str, delay: &str) -> Relation {
    Relation { id: id.into(), equation: equation.into(), delay: (!delay.is_empty()).then(|| delay.into()), polarity: None, evidence: Evidence::Assumption, source: BY_HAND.into() }
}

fn reading(id: &str, group: &str, name: &str, unit: &str, value: Value) -> Reading {
    Reading { id: id.into(), group: group.into(), name: name.into(), unit: unit.into(), value }
}

fn open(text: &str) -> Claim {
    Claim { text: text.into(), support: None }
}

fn curve(id: &str, name: &str, points: &[(f64, f64)], directed: bool) -> Curve {
    Curve { id: id.into(), name: name.into(), points: points.to_vec(), form: Form::Sampled, evidence: Evidence::Assumption, directed }
}

fn model() -> Landscape {
    let c = |id: &str, name: &str, kind: &str, note: &str| comp(id, name, kind, "office", "", note);
    // Top row first: what returns runs over it.
    let components = vec![
        c("applicants", "applicants", "cloud", ""),
        c("arrivals", "arrivals", "flow", ""),
        c("backlog", "Licence backlog", "stock", "open cases"),
        c("completions", "completions", "flow", ""),
        c("attempted", "Attempted cases", "stock", "decided or failed"),
        c("rework", "rework", "flow", ""),
        c("decisions", "decisions issued", "flow", ""),
        c("decided", "decided licences", "cloud", ""),
        c("labour-market", "labour market", "cloud", ""),
        c("hiring", "hiring", "flow", ""),
        c("officers", "Licensing officers", "stock", "one pool, two services"),
        c("inspections", "inspections", "auxiliary", ""),
        c("licensees", "Licensees", "stock", "businesses"),
        c("lapses", "licence lapses", "flow", ""),
        c("lapsed", "lapsed licences", "cloud", ""),
        c("posts", "authorized posts", "auxiliary", ""),
    ];
    let links = vec![
        link("in-arrivals", "flow", "applicants", "arrivals", ""),
        link("arrivals-backlog", "flow", "arrivals", "backlog", ""),
        link("backlog-completions", "flow", "backlog", "completions", ""),
        link("completions-attempted", "flow", "completions", "attempted", ""),
        link("attempted-rework", "flow", "attempted", "rework", "failed cases"),
        link("rework-backlog", "flow", "rework", "backlog", "failed cases return"),
        link("attempted-decisions", "flow", "attempted", "decisions", ""),
        link("decisions-out", "flow", "decisions", "decided", ""),
        link("in-hiring", "flow", "labour-market", "hiring", ""),
        link("hiring-officers", "flow", "hiring", "officers", ""),
        link("licensees-lapses", "flow", "licensees", "lapses", ""),
        link("lapses-out", "flow", "lapses", "lapsed", ""),
        link("work-demand", "influence", "backlog", "completions", "work demand"),
        link("casework-capacity", "influence", "officers", "completions", "casework capacity"),
        link("officers-inspections", "influence", "officers", "inspections", "inspection capacity"),
        link("posts-hiring", "influence", "posts", "hiring", "vacancies"),
        link("renewals", "influence", "licensees", "arrivals", "applications by licensees"),
    ];
    Landscape { title: "Municipal licensing".into(), axis: String::new(), scopes: vec![Scope { id: "office".into(), name: "Municipal licensing".into(), kind: "sector".into(), ..Scope::default() }], components, links }
}

/// Eight officers in two offices: who does casework and who inspects, before and after.
fn teams(title: &str, inspects: impl Fn(usize) -> bool) -> Landscape {
    let scopes = [("north", "North office"), ("south", "South office")].map(|(id, name)| Scope { id: id.into(), name: name.into(), ..Scope::default() });
    let officer = |i: usize| comp(&format!("officer-{}", i + 1), &format!("Officer {}", i + 1), "", if i < 4 { "north" } else { "south" }, if inspects(i) { "inspection" } else { "casework" }, "");
    Landscape { title: title.into(), scopes: scopes.into(), components: (0..8).map(officer).collect(), ..Landscape::default() }
}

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

fn treatments() -> Vec<Treatment> {
    let t = |id: &str, concept: Concept, title: &str, standing: Standing, content: Content, claims: Vec<Claim>, notes: &[&str]| Treatment { id: id.into(), concept, title: title.into(), standing, notes: notes.iter().map(|n| (*n).to_owned()).collect(), claims, content };
    let stated = |v: f64| Value::new(v, Evidence::Synthetic, STATED);
    let drawn = |v: f64| Value::new(v, Evidence::Synthetic, "median, completed runs only; in the drawings of issue #237");
    let share = |id: &str, name: &str, v: Option<f64>| reading(id, "Runs that finished within 42 months", name, "%", v.map_or_else(|| Value::missing("issue #237 gives no share for the project alone"), stated));
    // The equation's points, as a host computes them.
    let served: Vec<(f64, f64)> = [0.0].into_iter().chain((10..=25).map(|i| f64::from(i) / 10.0)).map(|x| (x, 100.0 * (1.0 / x).min(1.0))).collect();
    let axes = |x: &str, y: &str, curves: Vec<Curve>, marks: &[(&str, f64)], span: Option<(&str, f64, f64)>| Content::Curves(Curves { x: x.into(), y: y.into(), curves, marks: marks.iter().map(|(n, at)| ((*n).to_owned(), *at)).collect(), span: span.map(|(n, a, b)| (n.to_owned(), a, b)) });
    let made_up = "The curves are drawn by hand on scales of 0 to 100 without a unit. No experiment produced them.";
    use {Concept as C, Standing as S};
    vec![
        t("c01-feedback", C::Feedback, "the rework loop", S::Structure, Content::Loop("rework-loop".into()), vec![], &["Attempted cases is a stock this fixture adds: stock and flow notation has no branch from one flow to another."]),
        t("c02-emergence", C::Emergence, "two projects alone and together", S::Result, Content::Readings(vec![
            reading("case-alone", "Case system: median completion month", "Case system alone", "months", drawn(29.0)),
            reading("case-together", "Case system: median completion month", "Case system with the portal", "months", drawn(38.0)),
            reading("portal-alone", "Portal: median completion month", "Portal alone", "months", drawn(17.0)),
            reading("portal-together", "Portal: median completion month", "Portal with the case system", "months", drawn(37.5)),
            share("case-share-alone", "Case system alone", None),
            share("case-share", "Case system with the portal", Some(56.0)),
            share("portal-share-alone", "Portal alone", None),
            share("portal-share", "Portal with the case system", Some(58.0)),
        ]), vec![open("that the projects' interaction causes the shift. It is a candidate explanation, to be tested separately.")], &["The medians leave out the runs that did not finish, so read them with the shares."]),
        t("c03-self-organisation", C::SelfOrganisation, "officers choose nearby collaborators", S::Hypothesis, Content::Change(Box::new((teams("mixed teams", |i| i % 2 == 1), teams("local clusters", |i| i >= 4)))), vec![open("that such clusters form. No experiment has shown it.")], &["Local rule: an officer takes the kind of case the officers nearby work on. Nobody assigns the work; a scheduled allocation could give the same picture.", "Each officer keeps an ID before and after. Eight officers stand for the pool."]),
        t("c04-levers-and-hubs", C::LeversAndHubs, "one officer pool, two services", S::Structure, Content::Hub("officers".into(), vec![
            reading("peak-load-18", "Peak casework demand / capacity, median (experiment result)", "New case system, 18 posts", "×", Value::new(1.46, Evidence::Synthetic, "in the drawings of issue #237")),
            reading("peak-load-20", "Peak casework demand / capacity, median (experiment result)", "New case system, 20 posts", "×", Value::new(1.02, Evidence::Synthetic, "in the drawings of issue #237")),
        ]), vec![Claim { text: "with the new case system, 20 posts instead of 18 lower the median peak load.".into(), support: Some("200 synthetic runs per scenario.".into()) }, open("that the officer pool is a lever because it has many links. Links alone do not show leverage.")], &["Inspections draw on the same officers. They are not a step of every licence decision."]),
        t("c05-non-linearity", C::NonLinearity, "fixed service capacity", S::Structure, axes("Demand / available capacity (×)", "Share of demand served (%)", vec![Curve { id: "served".into(), name: "Share served".into(), points: served, form: Form::Equation("served = min(1, capacity / demand)".into()), evidence: Evidence::Derived, directed: false }], &[("1×: fully used", 1.0), ("2×: half is served", 2.0)], None), vec![], &["The curve is the model's equation. No point of it was sampled."]),
        t("c06-domains-of-stability", C::DomainsOfStability, "recovery after a shock", S::Hypothesis, axes("Time after the disturbance (no unit)", "Backlog (no unit)", vec![
            curve("from-highest", "Start at 100", &[(0.0, 100.0), (20.0, 98.0), (40.0, 86.0), (60.0, 80.0), (80.0, 79.0), (100.0, 79.0)], true),
            curve("from-high", "Start at 50", &[(0.0, 50.0), (20.0, 51.0), (40.0, 65.0), (60.0, 76.0), (80.0, 79.0), (100.0, 79.0)], true),
            curve("from-low", "Start at 43", &[(0.0, 43.0), (20.0, 42.0), (40.0, 30.0), (60.0, 20.0), (80.0, 17.0), (100.0, 17.0)], true),
            curve("from-lowest", "Start at 2", &[(0.0, 2.0), (20.0, 3.0), (40.0, 9.0), (60.0, 15.0), (80.0, 17.0), (100.0, 17.0)], true),
        ], &[], None), vec![open("that a high and a low queue are stable states. That needs evidence of convergence, and none was supplied.")], &[made_up]),
        t("c07-adaptation", C::Adaptation, "a revised overtime rule", S::Hypothesis, axes("Perceived workload (no unit)", "Overtime response (no unit)", vec![
            curve("rule-before", "Original rule", &[(0.0, 11.0), (66.0, 11.0), (90.0, 85.0), (100.0, 85.0)], false),
            curve("rule-after", "Revised rule", &[(0.0, 11.0), (30.0, 11.0), (54.0, 85.0), (100.0, 85.0)], false),
        ], &[("revised start", 30.0), ("original start", 66.0)], None), vec![open("that the team learns. A late answer under one fixed rule would not be adaptation either.")], &["Both rules use the same scale: at the same workload the revised rule starts overtime earlier.", made_up]),
        t("c08-path-dependency", C::PathDependency, "same final staffing, different history", S::Hypothesis, axes("Time (no unit)", "Open cases (no unit)", vec![
            curve("early-hire", "Early hire", &[(0.0, 37.0), (14.0, 50.0), (28.0, 40.0), (43.0, 26.0), (70.0, 18.0), (98.0, 13.0)], false),
            curve("late-hire", "Late hire", &[(0.0, 37.0), (14.0, 60.0), (28.0, 75.0), (43.0, 80.0), (70.0, 68.0), (98.0, 51.0)], false),
        ], &[("early hire", 14.0), ("late hire", 43.0)], Some(("Same staffing in both", 43.0, 98.0))), vec![open("that the difference stays. It is what is left at the review, not proof of a permanent effect.")], &[made_up]),
        t("c09-tipping-points", C::TippingPoints, "different failure and recovery thresholds", S::Hypothesis, axes("Incoming workload (no unit)", "Queue length (no unit)", vec![
            curve("rising", "Rising workload", &[(0.0, 12.0), (27.0, 20.0), (50.0, 26.0), (72.0, 35.0), (72.0, 91.0), (100.0, 100.0)], true),
            curve("falling", "Falling workload", &[(100.0, 100.0), (72.0, 94.0), (27.0, 82.0), (27.0, 20.0), (0.0, 12.0)], true),
        ], &[("possible recovery", 27.0), ("possible overload", 72.0)], None), vec![open("that the queue tips. Missing a KPI target does not show a change of regime.")], &[made_up]),
        t("c10-change-over-time", C::ChangeOverTime, "decision time in three scenarios", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![], &["No change is the baseline."]),
        t("c11-open-system", C::OpenSystem, "applications from outside and inside", S::Structure, Content::Structure(Notation::Architecture, boundary(), vec![("population".into(), "licensees".into()), ("all-arrivals".into(), "arrivals".into())]), vec![], &["Synthetic inputs of the starting month: 35 external applications and 350 that the opening population of 4,200 licensees generates."]),
        t("c12-unpredictability", C::Unpredictability, "spread across the runs", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![open("that the system is chaotic. The band shows how far runs differ under the model's assumptions.")], &["P10–P90 holds the middle 80% of the runs at each time."]),
        t("c13-unknowns", C::Unknowns, "what the inputs rest on", S::Structure, Content::Inputs, vec![], &[]),
        t("c14-distributed-control", C::DistributedControl, "three delegated decisions", S::Hypothesis, Content::Structure(Notation::Architecture, control(), vec![]), vec![open("how much each decision adds to service capacity. No contribution was measured.")], &[]),
        t("c15-nested-systems", C::NestedSystems, "a goal and its two targets", S::Structure, Content::Structure(Notation::Nested, goals(), vec![("officers-time".into(), "officers".into()), ("officers-lapse".into(), "officers".into())]), vec![], &["A box inside another is a target the goal is made of. The officer pool is drawn in both and is one resource; its place under Annual lapse is this fixture's assumption."]),
        t("c16-multiple-scales", C::MultipleScales, "days, percent and euros on one clock", S::Result, Content::Kpis(vec!["decision-time".into(), "lapse".into(), "cash".into()]), vec![], &["Each row has its own unit and scale. Heights are not comparable between rows."]),
    ]
}

/// The study.
pub fn study() -> Study {
    let scenario = |id: &str, name: &str| Scenario { id: id.into(), name: name.into(), runs: Some(200), failed: None };
    let kpi = |id: &str, name: &str, unit: &str, decimals: usize, binds: &[&str]| Kpi { id: id.into(), name: name.into(), unit: unit.into(), decimals, binds: binds.iter().map(|b| (*b).to_owned()).collect(), ..Kpi::default() };
    let said = |v: f64, source: &str| Value::new(v, Evidence::Synthetic, source);
    Study {
        id: "municipal-licensing".into(),
        version: "issue-237".into(),
        title: "Can the municipality replace its case system and still decide licences within 14 days?".into(),
        caution: "Synthetic data, not a forecast.".into(),
        provenance: format!("synthetic experiment, 200 runs per scenario, seed 1. Values are stated in issue #237 or {DRAWN}, so the lapse and cash lines are approximate away from month 12. Model structure, equations and bindings are hand-made."),
        made: "fixture made 2026-12-31".into(),
        clock: Clock { unit: "month".into(), start: "date not supplied; the drawings put the end of 2028 at about month 24".into(), horizon: 42.0 },
        scenarios: vec![scenario("no-change", "No change"), scenario("replace-18", "New case system, 18 posts"), scenario("replace-20", "New case system, 20 posts")],
        kpis: vec![
            Kpi { target: Some(14.0), ..kpi("decision-time", "Decision time", "days", 1, &["arrivals", "backlog", "completions", "attempted", "rework", "decisions", "officers", "hiring", "posts", "inspections"]) },
            Kpi { target: Some(7.0), ..kpi("lapse", "Annual lapse", "%", 2, &["licensees", "lapses"]) },
            Kpi { note: "difference from no change, approximate".into(), peak: Peak::Low, ..kpi("cash", "Cumulative cash", "€k", 0, &["officers", "posts"]) },
            kpi("fee-income", "Fee income", "€k", 0, &[]),
        ],
        series: vec![
            quarters("no-change", "decision-time", &[21.0, 21.1, 21.4, 21.7, 22.0, 22.4, 22.7, 23.0, 23.3, 23.5, 23.7, 23.9, 24.0, 24.2, 24.3], Some((&[21.0, 21.1, 21.2, 21.4, 21.6, 21.8, 22.0, 22.1, 22.3, 22.4, 22.5, 22.6, 22.7, 22.8, 22.8], &[21.0, 21.2, 21.6, 22.1, 22.7, 23.3, 23.8, 24.5, 25.1, 25.6, 26.1, 26.6, 27.1, 27.6, 28.0])), Evidence::Synthetic),
            quarters("replace-18", "decision-time", &[21.0, 23.6, 27.5, 29.8, 31.7, 33.1, 34.2, 35.2, 35.0, 33.7, 30.1, 23.6, 19.4, 16.2, 14.5], Some((&[21.0, 22.8, 25.9, 27.8, 29.3, 30.2, 31.1, 31.7, 32.1, 29.3, 22.9, 18.6, 15.5, 14.1, 13.5], &[21.0, 24.3, 29.0, 31.9, 34.1, 35.9, 37.5, 38.3, 38.0, 36.5, 35.0, 33.4, 32.1, 27.4, 22.6])), Evidence::Synthetic),
            quarters("replace-20", "decision-time", &[21.0, 22.8, 24.5, 24.7, 24.2, 23.5, 22.9, 22.1, 20.7, 19.1, 15.9, 13.9, 13.0, 12.6, 12.4], Some((&[21.0, 22.3, 23.2, 23.0, 22.4, 21.7, 21.1, 20.7, 19.4, 15.6, 13.5, 12.7, 12.4, 12.2, 12.1], &[21.0, 23.4, 26.0, 26.5, 26.2, 25.6, 24.9, 23.8, 22.1, 20.8, 20.0, 18.8, 16.4, 14.1, 13.1])), Evidence::Synthetic),
            quarters("replace-18", "lapse", &[8.0, 8.0, 8.12, 8.36, 8.65, 8.94, 9.21, 9.44, 9.62, 9.75, 9.75, 9.6, 9.33, 8.81, 8.26], None, Evidence::Synthetic),
            quarters("replace-18", "cash", &[0.0, -20.0, -100.0, -175.0, -250.0, -325.0, -395.0, -465.0, -540.0, -605.0, -625.0, -635.0, -650.0, -665.0, -680.0], None, Evidence::Synthetic),
            // No change differs from itself by nothing.
            quarters("no-change", "cash", &[0.0; 15], None, Evidence::Derived),
        ],
        deadline: Some(Deadline { name: "decide within 14 days by the end of 2028".into(), kpi: "decision-time".into(), at: 24.0, about: true, met: vec![("no-change".into(), None), ("replace-18".into(), Some(0)), ("replace-20".into(), Some(0))] }),
        model: model(),
        levels: vec![],
        relations: vec![
            relation("completions", "completions = min(work demand, casework capacity)", ""),
            relation("casework-capacity", "casework capacity rises with the officers not on inspections; the split is not supplied", ""),
            relation("hiring", "hiring closes the gap between authorized posts and officers", "3 to 6 months (hiring lag)"),
            relation("rework", "rework = the share of attempted cases that fail; the share is not supplied", ""),
            relation("arrivals", "arrivals = external applications + applications by licensees", ""),
            relation("backlog", "change of backlog = arrivals + rework − completions", ""),
            relation("lapses", "lapses = licensees × annual lapse / 12; what drives the lapse rate is not supplied", ""),
        ],
        inputs: vec![
            input("opening-time", "Decision time at the start", "days", "backlog", "", said(21.0, "specified in the synthetic twin")),
            input("posts-18", "Authorized posts", "posts", "posts", "replace-18", said(18.0, STATED)),
            input("posts-20", "Authorized posts", "posts", "posts", "replace-20", said(20.0, STATED)),
            input("opening-staff-18", "Officers at the start", "officers", "officers", "replace-18", said(18.0, STATED)),
            input("opening-staff-20", "Officers at the start", "officers", "officers", "replace-20", said(18.0, STATED)),
            input("hiring-lag", "Hiring lag", "months", "hiring", "", Value { range: Some((3.0, 6.0)), ..Value::new(4.0, Evidence::Assumption, "low confidence; range in issue #237; the central value is read off its drawing") }),
            input("external-demand", "External applications", "per month", "arrivals", "", said(35.0, "in the drawings of issue #237")),
            input("inside-demand", "Applications by licensees", "per month", "arrivals", "", said(350.0, "in the drawings of issue #237, for the starting month")),
            input("total-demand", "All applications", "per month", "arrivals", "", Value::new(385.0, Evidence::Derived, "35 external + 350 by licensees")),
            input("opening-licensees", "Licensees at the start", "", "licensees", "", said(4200.0, "in the drawings of issue #237")),
            input("seed", "Random seed", "", "", "", said(1.0, STATED)),
            input("fee-baseline", "Fee income baseline", "€k", "", "", Value::missing("no baseline was reported, so fee income is unknown, not zero")),
        ],
        loops: vec![Loop { id: "rework-loop".into(), name: "Rework loop".into(), path: ["work-demand", "completions-attempted", "attempted-rework", "rework-backlog"].map(String::from).to_vec(), polarity: None }],
        treatments: treatments(),
    }
}
