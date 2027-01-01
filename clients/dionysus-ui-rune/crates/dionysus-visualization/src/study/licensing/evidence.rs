//! The evidence sheet's treatments: 10, 12, 13, 16.

use super::*;

/// The foot of a card that is read at one time.
const TIMED: &str = "Municipal licensing / Synthetic example / {time}";

pub(super) fn treatments() -> Vec<Treatment> {
    use {Concept as C, Standing as S};
    let short = |v: &[(&str, &str)]| v.iter().map(|(id, name)| ((*id).to_owned(), (*name).to_owned())).collect::<Vec<_>>();
    let posts = [("replace-18", "18 posts"), ("replace-20", "20 posts"), ("days", "d")];
    let days = Axis { ticks: Some(vec![10.0, 20.0, 30.0, 40.0]), ..Axis::default() };
    let over_time = Card { short: short(&posts), y: days, looks: vec![("no-change".into(), 3)], credit: TIMED.into(), ..Card::default() };
    vec![
        Treatment { card: Card { shows: vec!["replace-18".into(), "replace-20".into()], ..over_time.clone() }, ..t("c10-change-over-time", C::ChangeOverTime, "Median decision time in days", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![], &["No change is the baseline."]) },
        Treatment { card: over_time, ..t("c12-unpredictability", C::Unpredictability, "Spread across runs with {scenario}", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![open("that the system is chaotic. The band shows how far runs differ under the model's assumptions.")], &["P10–P90 holds the middle 80% of the runs at each time."]) },
        Treatment {
            card: Card {
                basis: "Model evidence".into(),
                shows: ["opening-time", "hiring-lag", "fee-baseline"].map(String::from).to_vec(),
                short: short(&[("opening-time", "Decision time"), ("hiring-lag", "Hiring delay"), ("fee-baseline", "Fee income"), ("fee-baseline/evidence", "Missing baseline")]),
                ..Card::default()
            },
            ..t("c13-unknowns", C::Unknowns, "Input quality at the start", S::Structure, Content::Inputs, vec![], &[])
        },
        Treatment { card: Card { short: short(&[&posts[..], &[("cash", "Cash vs base")]].concat()), credit: TIMED.into(), ..Card::default() }, ..t("c16-multiple-scales", C::MultipleScales, "{scenario} · Medians on a shared clock", S::Result, Content::Kpis(vec!["decision-time".into(), "lapse".into(), "cash".into()]), vec![], &["Each row has its own unit and scale. Heights are not comparable between rows."]) },
    ]
}
