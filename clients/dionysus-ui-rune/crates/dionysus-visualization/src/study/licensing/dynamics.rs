//! The behaviour sheet's treatments: 05, 06, 08, 09.

use super::*;

pub(super) fn treatments() -> Vec<Treatment> {
    // The equation's points, as a host computes them.
    let served: Vec<(f64, f64)> = (0..=80).map(|i| f64::from(i) / 40.0).map(|x| (x, 100.0 * (1.0 / x).min(1.0))).collect();
    use {Concept as C, Standing as S};
    vec![
        Treatment {
            card: Card {
                basis: "Model equation".into(),
                x: Axis { ticks: Some(vec![0.0, 1.0, 2.0]), unit: "×".into() },
                y: Axis { ticks: Some(vec![50.0, 100.0]), unit: "%".into() },
                zones: vec![Zone { name: "Overloaded".into(), from: 1.0, to: 2.0, look: Some(1), ..Zone::default() }],
                words: vec![Note { words: "Fully served".into(), x: 0.49, y: 83.0 }, Note { words: "Overloaded".into(), x: 1.64, y: 97.5 }],
                ..Card::default()
            },
            ..t("c05-non-linearity", C::NonLinearity, "Fixed service capacity", S::Structure, axes("Demand / capacity", "Share of demand served", vec![Curve { id: "served".into(), name: "Share served".into(), points: served, form: Form::Equation("served = min(1, capacity / demand)".into()), evidence: Evidence::Derived, directed: false }], &[("all capacity used", 1.0), ("half of demand served", 2.0)], None), vec![], &["Capacity is the service capacity available. The curve is the model's equation. No point of it was sampled."])
        },
        t("c06-domains-of-stability", C::DomainsOfStability, "Recovery after a shock", S::Hypothesis, axes("Time after the disturbance (no unit)", "Backlog (no unit)", vec![
            curve("from-highest", "Start at 100", &[(0.0, 100.0), (20.0, 98.0), (40.0, 86.0), (60.0, 80.0), (80.0, 79.0), (100.0, 79.0)], true),
            curve("from-high", "Start at 50", &[(0.0, 50.0), (20.0, 51.0), (40.0, 65.0), (60.0, 76.0), (80.0, 79.0), (100.0, 79.0)], true),
            curve("from-low", "Start at 43", &[(0.0, 43.0), (20.0, 42.0), (40.0, 30.0), (60.0, 20.0), (80.0, 17.0), (100.0, 17.0)], true),
            curve("from-lowest", "Start at 2", &[(0.0, 2.0), (20.0, 3.0), (40.0, 9.0), (60.0, 15.0), (80.0, 17.0), (100.0, 17.0)], true),
        ], &[], None), vec![open("that a high and a low queue are stable states. That needs evidence of convergence, and none was supplied.")], &[MADE_UP]),
        t("c08-path-dependency", C::PathDependency, "Same final staffing policy", S::Hypothesis, axes("Time (no unit)", "Open cases (no unit)", vec![
            curve("early-hire", "Early hire", &[(0.0, 37.0), (14.0, 50.0), (28.0, 40.0), (43.0, 26.0), (70.0, 18.0), (98.0, 13.0)], false),
            curve("late-hire", "Late hire", &[(0.0, 37.0), (14.0, 60.0), (28.0, 75.0), (43.0, 80.0), (70.0, 68.0), (98.0, 51.0)], false),
        ], &[("early hire", 14.0), ("late hire", 43.0)], Some(("Same staffing in both", 43.0, 98.0))), vec![open("that the difference stays. It is what is left at the review, not proof of a permanent effect.")], &[MADE_UP]),
        t("c09-tipping-points", C::TippingPoints, "Different failure and recovery thresholds", S::Hypothesis, axes("Incoming workload (no unit)", "Queue length (no unit)", vec![
            curve("rising", "Rising workload", &[(0.0, 12.0), (27.0, 20.0), (50.0, 26.0), (72.0, 35.0), (72.0, 91.0), (100.0, 100.0)], true),
            curve("falling", "Falling workload", &[(100.0, 100.0), (72.0, 94.0), (27.0, 82.0), (27.0, 20.0), (0.0, 12.0)], true),
        ], &[("possible recovery", 27.0), ("possible overload", 72.0)], None), vec![open("that the queue tips. Missing a KPI target does not show a change of regime.")], &[MADE_UP]),
    ]
}
