//! A second study in another domain (#237): a drinking-water reservoir in a dry year, with and
//! without use restrictions. It shares no word, id or unit with licensing, has levels over time
//! and a loop whose sign is supplied. Every number is hand-made and marked an assumption.

use super::*;
use crate::architecture::Scope;
use crate::models::{comp, link};

const BY_HAND: &str = "invented for this example";

fn months(v: &[f64; 13]) -> Vec<Sample> {
    v.iter().enumerate().map(|(i, x)| Sample { at: i as f64, value: Some(*x), evidence: Evidence::Assumption, band: None }).collect()
}

/// The study.
pub fn study() -> Study {
    let c = |id: &str, name: &str, kind: &str, note: &str| comp(id, name, kind, "basin", "", note);
    let storage = [("as-usual", [60.0, 57.0, 53.0, 48.0, 42.0, 35.0, 28.0, 22.0, 18.0, 17.0, 20.0, 26.0, 33.0]), ("restricted", [60.0, 57.0, 53.0, 49.0, 45.0, 41.0, 37.0, 34.0, 32.0, 32.0, 35.0, 41.0, 48.0])];
    let use_ = [("as-usual", [5.0, 5.0, 6.0, 7.0, 8.0, 9.0, 9.0, 8.0, 6.0, 5.0, 5.0, 5.0, 5.0]), ("restricted", [5.0, 5.0, 6.0, 6.0, 6.0, 6.0, 6.0, 5.0, 4.0, 4.0, 4.0, 5.0, 5.0])];
    let series = |kpi: &str, v: &[(&str, [f64; 13]); 2]| v.iter().map(|(s, v)| Series { scenario: (*s).into(), kpi: kpi.into(), samples: months(v) }).collect::<Vec<_>>();
    let level = |element: &str, unit: &str, v: &[(&str, [f64; 13]); 2]| v.iter().map(|(s, v)| Level { element: element.into(), scenario: (*s).into(), unit: unit.into(), samples: months(v) }).collect::<Vec<_>>();
    let scenario = |id: &str, name: &str| Scenario { id: id.into(), name: name.into(), runs: None, failed: None };
    let relation = |id: &str, equation: &str, delay: Option<&str>, polarity: Option<Polarity>| Relation { id: id.into(), equation: equation.into(), delay: delay.map(String::from), polarity, evidence: Evidence::Assumption, source: BY_HAND.into() };
    let input = |id: &str, name: &str, unit: &str, element: Option<&str>, value: Value| Input { id: id.into(), name: name.into(), unit: unit.into(), element: element.map(String::from), scenario: None, value };
    let t = |id: &str, concept: Concept, title: &str, standing: Standing, content: Content| Treatment { id: id.into(), concept, title: title.into(), standing, notes: vec![], claims: vec![], content, card: Card::default() };
    Study {
        id: "dry-year-reservoir".into(),
        version: "1".into(),
        title: "Do use restrictions keep the reservoir above its reserve in a dry year?".into(),
        caution: "Invented numbers, not a forecast.".into(),
        provenance: "hand-made example; no reservoir and no simulation behind it.".into(),
        made: "fixture made 2026-12-31".into(),
        clock: Clock { unit: "month".into(), start: "the start of an invented dry year".into(), horizon: 12.0 },
        scenarios: vec![scenario("as-usual", "Use as usual"), scenario("restricted", "Use restrictions")],
        kpis: vec![
            Kpi { id: "stored".into(), name: "Stored water".into(), unit: "hm³".into(), binds: ["inflow", "storage", "withdrawals"].map(String::from).to_vec(), target: Some(25.0), peak: Peak::Low, note: "the target is the reserve to stay above".into(), ..Kpi::default() },
            Kpi { id: "complaints".into(), name: "Complaints".into(), unit: "per month".into(), binds: vec!["withdrawals".into()], ..Kpi::default() },
        ],
        series: series("stored", &storage),
        deadline: None,
        model: Landscape {
            title: "Reservoir".into(),
            scopes: vec![Scope { id: "basin".into(), name: "Reservoir and its users".into(), kind: "sector".into(), ..Scope::default() }],
            components: vec![c("catchment", "catchment", "cloud", ""), c("inflow", "inflow", "flow", ""), c("storage", "Water in storage", "stock", ""), c("withdrawals", "withdrawals", "flow", ""), c("users", "users", "cloud", "")],
            links: vec![link("rain-in", "flow", "catchment", "inflow", ""), link("fill", "flow", "inflow", "storage", ""), link("drain", "flow", "storage", "withdrawals", ""), link("supply", "flow", "withdrawals", "users", ""), link("restriction-rule", "influence", "storage", "withdrawals", "restriction rule")],
            ..Landscape::default()
        },
        levels: level("storage", "hm³", &storage).into_iter().chain(level("withdrawals", "hm³ per month", &use_)).collect(),
        relations: vec![
            relation("restriction-rule", "withdrawals fall as storage falls below 50 hm³", Some("one month to announce"), Some(Polarity::Positive)),
            relation("storage", "change of storage = inflow − withdrawals", None, None),
        ],
        inputs: vec![
            input("capacity", "Usable capacity", "hm³", Some("storage"), Value::new(80.0, Evidence::Assumption, BY_HAND)),
            input("step", "Time step", "month", None, Value::new(1.0, Evidence::Default, "the example's own setting")),
            input("leakage", "Leakage", "hm³ per month", Some("storage"), Value::missing("nobody measured it")),
        ],
        loops: vec![Loop { id: "restriction-loop".into(), name: "Restriction loop".into(), path: vec!["restriction-rule".into(), "drain".into()], polarity: Some((Polarity::Negative, "less water, less use, more water left; supplied with the example".into())) }],
        treatments: vec![
            t("r01-feedback", Concept::Feedback, "Storage limits its own use", Standing::Structure, Content::Loop("restriction-loop".into())),
            t("r05-non-linearity", Concept::NonLinearity, "Evaporation and surface", Standing::Hypothesis, Content::Curves(Curves {
                x: "Water in storage (hm³)".into(),
                y: "Evaporation (hm³ per month)".into(),
                curves: vec![Curve { id: "evaporation".into(), name: "Evaporation".into(), points: vec![(0.0, 0.0), (20.0, 0.9), (40.0, 1.4), (60.0, 1.7), (80.0, 1.9)], form: Form::Sampled, evidence: Evidence::Assumption, directed: false }],
                ..Curves::default()
            })),
            t("r10-change-over-time", Concept::ChangeOverTime, "Storage through the year", Standing::Hypothesis, Content::Kpis(vec!["stored".into()])),
            t("r13-unknowns", Concept::Unknowns, "What the example rests on", Standing::Structure, Content::Inputs),
        ],
        overviews: vec![Overview { id: "sheet-reservoir".into(), title: "A reservoir in a dry year".into(), path: "Invented example / Loop, curve, course and inputs".into(), treatments: ["r01-feedback", "r05-non-linearity", "r10-change-over-time", "r13-unknowns"].map(String::from).to_vec() }],
        credit: "Dry-year reservoir / Invented example".into(),
        comparison: Comparison::default(),
    }
}
