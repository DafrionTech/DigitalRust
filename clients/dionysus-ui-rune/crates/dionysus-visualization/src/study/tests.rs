use super::*;
use crate::architecture::{Role, Source, svg, tests::assert_clean};

/// Everything a figure says, on one line.
fn words(f: &Figure) -> String {
    f.blocks.iter().map(|b| b.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" | ")
}

/// Everything a card says: on it, and beside it.
fn said(f: &Figure) -> String {
    format!("{} | {}", words(f), f.details.iter().map(|d| d.1.as_str()).collect::<Vec<_>>().join(" | "))
}

/// The words of one block.
fn block(f: &Figure, id: &str) -> String {
    f.block(id).unwrap_or_else(|| panic!("no block {id}")).runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn focus(s: &Study, scenario: &str, at: f64) -> Focus {
    let mut f = Focus::new(s);
    assert!(f.pick(s, scenario));
    f.seek(s, at);
    f
}

#[test]
fn the_licensing_numbers_are_the_issues() {
    let s = licensing::study();
    s.check().unwrap();
    for (at, none, r18, r20) in [(24.0, "23.3 days", "35.0 days", "20.7 days"), (42.0, "24.3 days", "14.5 days", "12.4 days")] {
        // Every scenario can be the selected one.
        for x in ["no-change", "replace-18", "replace-20"] {
            let f = compare(&s, &focus(&s, x, at)).unwrap();
            assert!(block(&f, &format!("scenario/{x}")).contains("(selected)"));
            for (id, want) in [("no-change", none), ("replace-18", r18), ("replace-20", r20)] {
                let got = block(&f, &format!("decision-time/{id}"));
                assert!(got.contains(want), "{id} at {at}: {got}");
            }
        }
    }
    let f = compare(&s, &focus(&s, "replace-18", 12.0)).unwrap();
    let time = block(&f, "decision-time/replace-18");
    assert!(time.contains("31.7 days (synthetic), P10–P90 29.3–34.1"), "{time}");
    assert!(block(&f, "lapse/replace-18").contains("8.65%"));
    assert!(block(&f, "cash/replace-18").contains("−€250k"));
    assert!(block(&f, "cash").contains("approximate"));
    // The deadline is the host's own test, apart from the plotted month 24.
    let all = words(&f);
    assert!(all.contains("New case system, 18 posts: not met in any of 200 runs") && all.contains("New case system, 20 posts: not met in any of 200 runs") && all.contains("No change: not reported"));
    assert!(all.contains("deadline ≈ month 24") && all.contains("target 14.0 days"));
    let served = |x: f64| match &s.treatment("c05-non-linearity").unwrap().content {
        Content::Curves(c) => c.curves[0].points.iter().find(|p| p.0 == x).unwrap().1,
        _ => unreachable!(),
    };
    assert_eq!((served(1.0), served(2.0)), (100.0, 50.0));
    let two = said(&treatment(&s, "c02-emergence", &Focus::new(&s)).unwrap());
    assert!(two.contains("56%") && two.contains("58%") && two.contains("NOT ESTABLISHED"));
}

#[test]
fn the_cursor_moves_every_readout_and_no_peak() {
    let s = licensing::study();
    let peaks = |f: &Figure| {
        let of = |k: &str| f.block(&format!("{k}/replace-18")).unwrap().runs.iter().map(|r| r.text.clone()).collect::<Vec<_>>().join(" ").split("whole-run").nth(1).unwrap().to_owned();
        ["decision-time", "lapse", "cash"].map(of)
    };
    let mut at = focus(&s, "replace-18", 12.0);
    let a = compare(&s, &at).unwrap();
    at.step(&s, 1);
    assert_eq!(at.at, 15.0);
    let b = compare(&s, &at).unwrap();
    assert_eq!(peaks(&a), peaks(&b));
    assert!(peaks(&a)[0].contains("35.2 days at month 21"), "{:?}", peaks(&a));
    let cursor = |f: &Figure, k: &str| f.wires.iter().find(|w| w.id == format!("{k}/cursor")).unwrap().points[0].x;
    for k in ["decision-time", "lapse", "cash"] {
        assert_ne!(block(&a, &format!("{k}/replace-18")), block(&b, &format!("{k}/replace-18")));
        assert!(cursor(&a, k) < cursor(&b, k) && cursor(&a, k) == cursor(&a, "decision-time"));
    }
    // It stands on samples only, and stops at the ends.
    at.seek(&s, 13.0);
    assert_eq!(at.at, 12.0);
    at.step(&s, -99);
    assert_eq!(at.at, 0.0);
    at.step(&s, 99);
    assert_eq!(at.at, 42.0);
    // The band belongs to the selected scenario and can be hidden.
    let band = |f: &Figure| f.blocks.iter().filter(|b| b.id.contains("/band-")).count();
    at.bands = false;
    assert_eq!((band(&a), band(&compare(&s, &at).unwrap())), (1, 0));
}

#[test]
fn a_kpi_and_its_part_of_the_model_select_each_other() {
    let s = licensing::study();
    let mut f = focus(&s, "replace-18", 12.0);
    assert!(f.pick(&s, "decision-time"));
    let fig = compare(&s, &f).unwrap();
    for id in ["backlog", "arrivals", "completions", "rework", "officers", "inspections"] {
        assert!(fig.block(id).is_some(), "{id} is not in the fragment");
        assert!(f.highlighted(&s).contains(id) && s.linked(id).contains("decision-time"), "{id}");
    }
    assert!(fig.block("lapses").is_none(), "only what matters to the selection");
    // One pool serves both, and no decision waits for an inspection.
    let from = |id: &str| s.model.links.iter().filter(|l| l.from == id).map(|l| l.to.as_str()).collect::<Vec<_>>();
    assert_eq!(from("officers"), ["completions", "inspections"]);
    assert!(from("inspections").is_empty());
    // What was pressed in the figure picks the same thing again.
    for id in ["backlog", "rework-backlog"] {
        let hit = fig.blocks.iter().map(|b| &b.source).chain(fig.wires.iter().map(|w| &w.source)).find(|x| x.id() == Some(id)).unwrap();
        assert!(f.pick(&s, hit.id().unwrap()));
        let marked = compare(&s, &f).unwrap();
        assert!(marked.block("decision-time").unwrap().accent && block(&marked, "decision-time").contains("linked to the selected element"));
        assert!(marked.block("lapse").is_some_and(|b| !b.accent));
    }
    f.pick(&s, "hiring");
    let one = words(&compare(&s, &f).unwrap());
    assert!(one.contains("Delay: 3 to 6 months") && one.contains("range 3 to 6 months") && one.contains("assumption"), "{one}");
    assert!(one.contains("no level is shown"));
    // A KPI's own block and a scenario's readout lead back too.
    assert_eq!(fig.block("lapse").unwrap().source, Source::Element("lapse".into()));
    assert!(f.pick(&s, "lapse") && f.element.is_none() && f.kpi.as_deref() == Some("lapse"));
    assert!(!f.pick(&s, "nobody"));
    f.full = true;
    let whole = compare(&s, &f).unwrap();
    assert!(s.model.components.iter().all(|c| whole.block(&c.id).is_some()));
}

#[test]
fn every_concept_has_an_example_that_lays_out_cleanly() {
    let s = licensing::study();
    let shown: Vec<Concept> = s.treatments.iter().map(|t| t.concept).collect();
    assert_eq!(shown, Concept::ALL);
    for s in [licensing::study(), reservoir::study()] {
        for width in [360.0, 420.0, 640.0, 940.0] {
            for full in [false, true] {
                let f = Focus { width, full, element: s.model.components.iter().find(|c| c.kind == "stock").map(|c| c.id.clone()), ..Focus::new(&s) };
                for fig in figures(&s, &f).unwrap() {
                    assert_clean(&fig);
                    assert!(fig.notes.is_empty(), "{}: {:?}", fig.title, fig.notes);
                    let ids: BTreeSet<&str> = fig.blocks.iter().map(|b| b.id.as_str()).chain(fig.wires.iter().map(|w| w.id.as_str())).collect();
                    assert_eq!(ids.len(), fig.blocks.len() + fig.wires.len(), "{}: an id is used twice", fig.title);
                    if width < NARROW {
                        // A card keeps its size and a sheet stacks its cards: renderers scale them.
                        let most = if fig.details.is_empty() { width } else { width.max(card::CARD_W + 48.0) };
                        assert!(fig.bounds.w <= most + 1.0, "{} is {} wide", fig.title, fig.bounds.w);
                    }
                    assert!(fig.legend.is_empty(), "{}: a floating legend would hide part of the sheet", fig.title);
                }
            }
        }
    }
}

#[test]
fn exports_keep_what_the_screen_says() {
    let s = licensing::study();
    let mut f = focus(&s, "replace-18", 12.0);
    for width in [420.0, 940.0] {
        f.width = width;
        for t in &s.treatments {
            let fig = treatment(&s, &t.id, &f).unwrap();
            // Wrapped lines are joined again.
            let (out, said) = (svg(&fig), said(&fig));
            assert!(out.starts_with("<svg") && !out.contains("href="));
            assert!(said.contains(t.standing.word()) && said.contains("New case system, 18 posts") && said.contains("month 12") && said.contains("Synthetic data, not a forecast"), "{}: {said}", t.id);
            // The card itself shows its standing, and the export carries what stands beside it.
            assert_eq!(block(&fig, "card/standing").starts_with("Hypothesis · "), t.standing == Standing::Hypothesis, "{}", t.id);
            assert!(fig.details.iter().all(|d| out.contains(&crate::fixtures::esc(&d.1))), "{}", t.id);
            assert_eq!(t.standing == Standing::Hypothesis, fig.title.starts_with("Hypothesis: "));
            if t.standing == Standing::Hypothesis {
                assert!(out.contains("Hypothesis: ") && out.contains("ILLUSTRATIVE HYPOTHESIS") && said.contains("NOT ESTABLISHED"), "{}", t.id);
            }
        }
    }
    let hypotheses: Vec<usize> = s.treatments.iter().filter(|t| t.standing == Standing::Hypothesis).map(|t| t.concept.number()).collect();
    assert_eq!(hypotheses, [3, 6, 7, 8, 9, 14]);
}

#[test]
fn what_is_missing_is_unknown_and_never_zero() {
    let s = licensing::study();
    let f = focus(&s, "replace-20", 12.0);
    let fig = compare(&s, &f).unwrap();
    assert!(block(&fig, "fee-income/unknown").contains("Unknown") && fig.block("fee-income/unknown").unwrap().dashed);
    assert!(!fig.blocks.iter().any(|b| b.id.starts_with("fee-income/") && b.role == Role::Mark));
    assert!(block(&fig, "lapse/replace-20").contains("unknown at month 12"));
    let inputs = treatment(&s, "c13-unknowns", &f).unwrap();
    assert!(block(&inputs, "fee-baseline/value").starts_with("unknown · missing"));
    assert!(fig.block("fee-baseline/bar").is_none() && block(&inputs, "fee-baseline/bar") == "?");
    for e in [Evidence::Synthetic, Evidence::Assumption, Evidence::Derived, Evidence::Missing] {
        assert!(said(&inputs).contains(e.word()), "{}", e.word());
    }
    // A sign only where the host gave one.
    assert!(said(&treatment(&s, "c01-feedback", &f).unwrap()).contains("Loop polarity: not supplied"));
    let r = reservoir::study();
    assert!(said(&treatment(&r, "r01-feedback", &Focus::new(&r)).unwrap()).contains("balancing, B"));
    // A gap in a series breaks the line instead of falling to zero.
    let mut gap = s.clone();
    let p = &mut gap.series[1].samples[4];
    (p.value, p.evidence, p.band) = (None, Evidence::Missing, None);
    let fig = compare(&gap, &focus(&gap, "replace-18", 12.0)).unwrap();
    assert!(block(&fig, "decision-time/replace-18").contains("unknown at month 12"));
    assert_eq!(fig.wires.iter().filter(|w| w.id.starts_with("decision-time/line-replace-18")).count(), 2);
}

#[test]
fn levels_follow_the_cursor_only_with_a_time_series() {
    let s = reservoir::study();
    let at = |t: f64| block(&compare(&s, &focus(&s, "as-usual", t)).unwrap(), "storage");
    // Numbers nobody measured or simulated are no experiment's result.
    let f = compare(&s, &Focus::new(&s)).unwrap();
    assert!(f.title.starts_with("Hypothesis: ") && words(&f).contains("NOT A FINDING"));
    assert!(at(0.0).contains("60 hm³ (assumption)") && at(9.0).contains("17 hm³"), "{}", at(9.0));
    let l = licensing::study();
    assert!(!block(&compare(&l, &focus(&l, "replace-18", 12.0)).unwrap(), "backlog").chars().any(|c| c.is_ascii_digit()));
}

#[test]
fn a_study_that_does_not_add_up_is_refused() {
    let bad = |change: fn(&mut Study), why: &str| {
        let mut s = licensing::study();
        change(&mut s);
        let e = compare(&s, &Focus::new(&s)).unwrap_err();
        assert!(e.contains(why), "{e}");
    };
    bad(|s| s.kpis[0].binds.push("nobody".into()), "is not in the study");
    bad(|s| s.kpis[1].id = "decision-time".into(), "used twice");
    bad(|s| s.inputs[0].value.amount = None, "a missing value has no number");
    bad(|s| s.series[0].samples[3].value = Some(f64::NAN), "not a number");
    bad(|s| s.series[0].samples.swap(1, 2), "not in time order");
    bad(|s| s.series[1].samples[4].value = Some(99.0), "outside its band");
    bad(|s| s.loops[0].path.truncate(2), "not a closed path");
    bad(|s| s.deadline.as_mut().unwrap().met[1].1 = Some(201), "met the deadline");
    bad(|s| s.caution.clear(), "has no caution");
    bad(|s| {
        if let Content::Curves(c) = &mut s.treatments[6].content {
            c.curves[1].points = c.curves[0].points.clone();
        }
    }, "adaptation needs");
}

/// The legend is part of the sheet, so a picture of it and the SVG say what the marks mean.
#[test]
fn the_legend_is_on_the_sheet() {
    let s = licensing::study();
    let f = compare(&s, &Focus::new(&s)).unwrap();
    let said = words(&f);
    for w in ["Legend", "shaded area: P10–P90 of the selected scenario", "‖ on a line: a delay", "dashed arrow: an influence on a rate"] {
        assert!(said.contains(w), "{w}");
        assert!(crate::architecture::svg(&f).contains(w), "{w}");
    }
}

/// 01 and 05 are the design's pictures, and come from the study's own data.
#[test]
fn the_reference_cards_are_drawn_from_the_data() {
    let s = licensing::study();
    let card = |s: &Study, id: &str| {
        let fig = treatment(s, id, &Focus::new(s)).unwrap();
        assert_eq!((fig.bounds.w, fig.bounds.h), (380.0, 285.0), "{id}");
        fig
    };
    let f = card(&s, "c01-feedback");
    assert_eq!(f.blocks.iter().filter(|b| b.name.starts_with("Stock ")).count(), 1);
    for id in ["backlog", "completions", "rework", "decided", "work-demand", "backlog-completions", "completions-rework", "rework-backlog", "completions-decided"] {
        assert!(f.ink.contains_key(id), "{id}");
    }
    assert_eq!(f.types[f.decorations[0].kind].kind, "picture/Done");
    // A mark at a zone's edge is a threshold, another is read off the curve.
    let f = card(&s, "c05-non-linearity");
    assert!(f.ink["mark-0"].fill == crate::ink::Fill::Paper && f.ink["mark-1"].fill == crate::ink::Fill::Solid);
    assert!(f.ink.contains_key("post-0") && !f.ink.contains_key("post-1"));
    let mut moved = s.clone();
    if let Content::Curves(c) = &mut moved.treatments[4].content {
        c.curves[0].points.iter_mut().for_each(|p| p.1 /= 2.0);
    }
    assert!(card(&moved, "c05-non-linearity").block("mark-1").unwrap().rect.y > f.block("mark-1").unwrap().rect.y + 20.0);
    let r = reservoir::study();
    assert!(card(&r, "r01-feedback").block("storage").is_some());
    assert!(card(&r, "r05-non-linearity").block("x-title").is_some());
}

#[test]
fn a_sheet_holds_its_cards_with_their_standing() {
    let s = licensing::study();
    for o in &s.overviews {
        let wide = overview(&s, &o.id, &Focus::new(&s)).unwrap();
        let narrow = overview(&s, &o.id, &Focus { width: 360.0, ..Focus::new(&s) }).unwrap();
        for f in [&wide, &narrow] {
            assert!(words(f).contains(&o.title) && f.block("sheet/path-0").is_some());
            for id in &o.treatments {
                let t = s.treatment(id).unwrap();
                let under = block(f, &format!("{id}/card/standing"));
                assert_eq!(under.starts_with("Hypothesis · "), t.standing == Standing::Hypothesis, "{id}: {under}");
                assert!(t.notes.iter().all(|n| said(f).contains(n.as_str())), "{id}");
            }
        }
        assert!(wide.bounds.w == 765.0 && narrow.bounds.w < 400.0);
    }
}
