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
        Treatment {
            card: Card {
                zones: vec![Zone { name: "High queue".into(), along: Along::Y, from: 74.4, to: 84.3, look: Some(1) }, Zone { name: "Low queue".into(), along: Along::Y, from: 11.6, to: 21.5, look: Some(0) }],
                words: vec![Note { words: "High queue".into(), x: 124.0, y: 91.4 }, Note { words: "Low queue".into(), x: 124.0, y: 28.6 }],
                looks: [("from-highest", 1), ("from-raised", 1), ("from-high", 1), ("from-low", 0), ("from-reduced", 0), ("from-lowest", 0)].map(|(id, l)| (id.to_owned(), l)).to_vec(),
                ..plain()
            },
            ..t("c06-domains-of-stability", C::DomainsOfStability, "Recovery after a shock", S::Hypothesis, axes("Time after disturbance", "Backlog", vec![
                settles("from-highest", 100.0, 79.3),
                settles("from-raised", 61.2, 79.3),
                settles("from-high", 50.4, 79.3),
                settles("from-low", 43.0, 16.5),
                settles("from-reduced", 29.8, 16.5),
                settles("from-lowest", 2.5, 16.5),
            ], &[], None), vec![open("that a high and a low queue are stable states. That needs evidence of convergence, and none was supplied.")], &[MADE_UP])
        },
        Treatment {
            card: Card {
                above: Some(Curves {
                    x: "Time".into(),
                    y: "Posts allowed".into(),
                    curves: vec![
                        curve("early-hire", "Early hire", &[(0.0, 24.4), (14.5, 24.4), (14.5, 100.0), (100.0, 100.0)], false),
                        curve("late-hire", "Late hire", &[(0.0, 24.4), (43.5, 24.4), (43.5, 100.0), (100.0, 100.0)], false),
                    ],
                    ..Curves::default()
                }),
                ..plain()
            },
            ..t("c08-path-dependency", C::PathDependency, "Same final staffing policy", S::Hypothesis, axes("Time", "Open cases", vec![
                curve("early-hire", "Early hire", &[(0.0, 37.3), (4.8, 44.7), (9.1, 49.3), (12.9, 51.3), (16.1, 50.7), (24.7, 42.7), (38.3, 26.7), (48.2, 18.3), (61.8, 13.3), (79.1, 11.7), (100.0, 13.3)], false),
                curve("late-hire", "Late hire", &[(0.0, 37.3), (10.0, 55.5), (20.6, 68.7), (31.8, 76.8), (43.5, 80.0), (56.1, 78.7), (69.8, 73.3), (84.4, 64.0), (100.0, 50.7)], false),
            ], &[("early hire", 14.5), ("late hire", 43.5)], Some(("Same staffing", 43.5, 100.0))), vec![open("that the difference stays. It is what is left at the review, not proof of a permanent effect.")], &[MADE_UP])
        },
        Treatment {
            card: Card {
                zones: vec![Zone { name: "Between the two thresholds".into(), from: 27.1, to: 71.5, look: Some(1), ..Zone::default() }],
                words: vec![Note { words: "Jammed".into(), x: 11.8, y: 99.4 }, Note { words: "Flowing".into(), x: 86.5, y: 15.7 }],
                short: [("possible recovery", "Recovery"), ("possible overload", "Overload")].map(|(a, b)| (a.to_owned(), b.to_owned())).to_vec(),
                looks: vec![("rising".into(), 1), ("falling".into(), 0)],
                ..plain()
            },
            ..t("c09-tipping-points", C::TippingPoints, "Different failure and recovery thresholds", S::Hypothesis, axes("Incoming workload", "Queue length", vec![
                curve("rising", "Rising workload", &[(0.0, 12.5), (8.7, 13.0), (16.1, 14.4), (22.3, 16.8), (27.1, 20.2), (39.1, 22.9), (50.5, 26.2), (61.3, 30.1), (71.5, 34.6), (71.5, 91.3), (85.1, 96.4), (100.0, 100.0)], true),
                curve("falling", "Falling workload", &[(100.0, 100.0), (84.0, 96.0), (71.5, 92.9), (47.5, 86.8), (27.1, 81.7), (27.1, 20.2), (22.3, 16.8), (16.1, 14.4), (8.7, 13.0), (0.0, 12.5)], true),
            ], &[("possible recovery", 27.1), ("possible overload", 71.5)], None), vec![open("that the queue tips. Missing a KPI target does not show a change of regime.")], &[MADE_UP])
        },
    ]
}

/// A card whose axes have no unit, so no labels.
fn plain() -> Card {
    let none = || Axis { ticks: Some(Vec::new()), unit: String::new() };
    Card { x: none(), y: none(), ..Card::default() }
}

/// A backlog that goes from one level to another, all at the same hand-made pace.
fn settles(id: &str, from: f64, to: f64) -> Curve {
    let pace = [(0.0, 0.0), (2.6, 0.0), (9.8, 0.020), (16.0, 0.074), (21.6, 0.156), (26.8, 0.259), (32.0, 0.376), (37.5, 0.500), (43.7, 0.624), (50.8, 0.741), (59.3, 0.844), (69.4, 0.926), (81.4, 0.980), (95.8, 1.0), (100.0, 1.0)];
    curve(id, &format!("Start at {from}"), &pace.map(|(at, share)| (at, from + (to - from) * share)), true)
}
