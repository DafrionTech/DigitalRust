//! The evidence sheet's treatments: 10, 12, 13, 16.

use super::*;

pub(super) fn treatments() -> Vec<Treatment> {
    use {Concept as C, Standing as S};
    vec![
        t("c10-change-over-time", C::ChangeOverTime, "Median decision time in days", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![], &["No change is the baseline."]),
        t("c12-unpredictability", C::Unpredictability, "Spread across runs", S::Result, Content::Kpis(vec!["decision-time".into()]), vec![open("that the system is chaotic. The band shows how far runs differ under the model's assumptions.")], &["P10–P90 holds the middle 80% of the runs at each time."]),
        Treatment { card: Card { basis: "Model evidence".into(), ..Card::default() }, ..t("c13-unknowns", C::Unknowns, "Input quality at the start", S::Structure, Content::Inputs, vec![], &[]) },
        t("c16-multiple-scales", C::MultipleScales, "Medians on a shared clock", S::Result, Content::Kpis(vec!["decision-time".into(), "lapse".into(), "cash".into()]), vec![], &["Each row has its own unit and scale. Heights are not comparable between rows."]),
    ]
}
