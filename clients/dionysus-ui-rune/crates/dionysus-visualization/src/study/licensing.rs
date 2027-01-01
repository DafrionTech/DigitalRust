//! The synthetic municipal licensing study (#237): replace the case system and still decide
//! licences within 14 days by the end of 2028?
//!
//! Every experiment value is stated in issue #237 or read off the lines of its drawings; what
//! those do not give is left missing. The equations, bindings and hypothetical curves are
//! hand-made for this fixture and say so. It is not the output of a simulator.

use super::*;
use crate::architecture::{Component, Scope};
use crate::models::{comp, link};

mod decisions;
mod dynamics;
mod evidence;
mod structure;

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

/// A treatment without anything for its card.
fn t(id: &str, concept: Concept, title: &str, standing: Standing, content: Content, claims: Vec<Claim>, notes: &[&str]) -> Treatment {
    Treatment { id: id.into(), concept, title: title.into(), standing, notes: notes.iter().map(|n| (*n).to_owned()).collect(), claims, content, card: Card::default() }
}

/// Curves with marks on the horizontal axis and a named stretch of it.
fn axes(x: &str, y: &str, curves: Vec<Curve>, marks: &[(&str, f64)], span: Option<(&str, f64, f64)>) -> Content {
    Content::Curves(Curves { x: x.into(), y: y.into(), curves, marks: marks.iter().map(|(n, at)| ((*n).to_owned(), *at)).collect(), span: span.map(|(n, a, b)| (n.to_owned(), a, b)) })
}

const MADE_UP: &str = "The curves are drawn by hand on scales of 0 to 100 without a unit. No experiment produced them.";

fn model() -> Landscape {
    let c = |id: &str, name: &str, kind: &str, note: &str| comp(id, name, kind, "office", "", note);
    // Top row first: what returns runs over it.
    let components = vec![
        c("applicants", "applicants", "cloud", ""),
        c("arrivals", "arrivals", "flow", ""),
        c("backlog", "Backlog", "stock", "open cases"),
        c("completions", "completions", "flow", ""),
        c("rework", "rework", "flow", ""),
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
        link("completions-decided", "flow", "completions", "decided", ""),
        link("completions-rework", "flow", "completions", "rework", ""),
        link("rework-backlog", "flow", "rework", "backlog", "failed cases return"),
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

/// The study.
pub fn study() -> Study {
    let scenario = |id: &str, name: &str| Scenario { id: id.into(), name: name.into(), runs: Some(200), failed: None };
    let kpi = |id: &str, name: &str, unit: &str, decimals: usize, binds: &[&str]| Kpi { id: id.into(), name: name.into(), unit: unit.into(), decimals, binds: binds.iter().map(|b| (*b).to_owned()).collect(), ..Kpi::default() };
    let said = |v: f64, source: &str| Value::new(v, Evidence::Synthetic, source);
    let sheet = |id: &str, title: &str, of: &str, treatments: [&str; 4]| Overview { id: id.into(), title: title.into(), path: format!("Dafrion / Municipal licensing / {of}"), treatments: treatments.map(String::from).to_vec() };
    let mut treatments: Vec<Treatment> = [structure::treatments(), dynamics::treatments(), decisions::treatments(), evidence::treatments()].concat();
    treatments.sort_by_key(|t| t.concept);
    // No experiment stands behind a hypothesis, not even a synthetic one.
    for t in treatments.iter_mut().filter(|t| t.standing == Standing::Hypothesis) {
        t.card.credit = "Municipal licensing / Illustration only".into();
    }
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
            Kpi { target: Some(14.0), ..kpi("decision-time", "Decision time", "days", 1, &["arrivals", "backlog", "completions", "rework", "officers", "hiring", "posts", "inspections"]) },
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
            relation("rework", "rework = the share of completions that fail; the share is not supplied", ""),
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
        loops: vec![Loop { id: "rework-loop".into(), name: "Rework loop".into(), path: ["work-demand", "completions-rework", "rework-backlog"].map(String::from).to_vec(), polarity: None }],
        treatments,
        overviews: vec![
            sheet("sheet-structure", "System structure", "Model structure and synthetic experiment", ["c01-feedback", "c04-levers-and-hubs", "c11-open-system", "c15-nested-systems"]),
            sheet("sheet-dynamics", "Dynamic behaviour", "Service equation and proposed experiments", ["c05-non-linearity", "c06-domains-of-stability", "c08-path-dependency", "c09-tipping-points"]),
            sheet("sheet-decisions", "Collective behaviour and decisions", "Project comparison and proposed mechanisms", ["c02-emergence", "c03-self-organisation", "c07-adaptation", "c14-distributed-control"]),
            sheet("sheet-evidence", "Time, uncertainty and evidence", "{time} of 42 / 200 synthetic runs per scenario", ["c10-change-over-time", "c12-unpredictability", "c13-unknowns", "c16-multiple-scales"]),
        ],
        credit: "Municipal licensing / Synthetic example".into(),
        comparison: Comparison {
            path: "Municipal licensing / {time} of 42 / 200 synthetic runs per scenario".into(),
            card: Card {
                shows: ["replace-18", "replace-20", "no-change"].map(String::from).to_vec(),
                looks: vec![("no-change".into(), 3)],
                short: [
                    ("decision-time", "Time to decide a licence application"),
                    ("decision-time/target", "14-day goal"),
                    ("decision-time/model", "How staffing affects the queue"),
                    ("replace-18", "New system · 18 posts"),
                    ("replace-20", "New system · 20 posts"),
                    ("days", "d"),
                    ("officers", "Officers"),
                ]
                .map(|(id, name)| (id.to_owned(), name.to_owned()))
                .to_vec(),
                ..Card::default()
            },
        },
    }
}
