use super::*;
use crate::architecture::{Source, svg, tests::assert_clean};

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
    for (at, none, r18, r20) in [(24.0, "23.3 d", "35.0 d", "20.7 d"), (42.0, "24.3 d", "14.5 d", "12.4 d")] {
        // Every scenario can be the selected one.
        for x in ["no-change", "replace-18", "replace-20"] {
            let f = compare(&s, &focus(&s, x, at)).unwrap();
            assert!(f.block(&format!("decision-time/{x}")).unwrap().name.contains(", selected"));
            assert!(f.details.iter().any(|d| d.1.contains(&format!("Selected: {}, month {at}", s.scenario(x).unwrap().name))));
            for (id, want) in [("no-change", none), ("replace-18", r18), ("replace-20", r20)] {
                let got = block(&f, &format!("decision-time/{id}"));
                assert!(got.contains(want), "{id} at {at}: {got}");
            }
        }
    }
    let f = compare(&s, &focus(&s, "replace-18", 12.0)).unwrap();
    assert_eq!(block(&f, "decision-time/replace-18"), "New system · 18 posts 31.7 d 29.3–34.1 d");
    assert!(block(&f, "path-0").contains("Month 12 of 42"));
    let all = said(&f);
    for w in ["31.7 days at month 12 (synthetic), P10–P90 29.3–34.1 days (synthetic)", "New case system, 18 posts: 8.65% at month 12", "approximate), New case system, 18 posts: −€250k at month 12"] {
        assert!(all.contains(w), "{w}: {all}");
    }
    // The deadline is the host's own test, apart from the plotted month 24.
    assert!(all.contains("New case system, 18 posts: not met in any of 200 runs") && all.contains("New case system, 20 posts: not met in any of 200 runs") && all.contains("No change: not reported"));
    assert!(all.contains("Deadline ≈ month 24") && all.contains("14-day goal") && all.contains("target 14.0 days") && all.contains("not read from the nearest plotted month"));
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
    // What is said of each KPI in this scenario: its value at the cursor, and its peak.
    let told = |f: &Figure, k: &str| {
        let line = f.details.iter().map(|d| d.1.as_str()).find(|d| d.starts_with(k) && d.contains("18 posts")).unwrap();
        line.split_once("; whole-run ").map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap()
    };
    const KPIS: [&str; 3] = ["Decision time", "Annual lapse", "Cumulative cash"];
    let mut at = focus(&s, "replace-18", 12.0);
    let a = compare(&s, &at).unwrap();
    at.step(&s, 1);
    assert_eq!(at.at, 15.0);
    let b = compare(&s, &at).unwrap();
    for k in KPIS {
        assert_eq!(told(&a, k).1, told(&b, k).1, "a peak is of the whole run");
        assert_ne!(told(&a, k).0, told(&b, k).0);
    }
    assert!(told(&a, KPIS[0]).1.contains("35.2 days at month 21"));
    assert_ne!(block(&a, "decision-time/replace-18"), block(&b, "decision-time/replace-18"));
    let post = |f: &Figure, id: &str| f.wires.iter().find(|w| w.id == id).unwrap().points[0].x;
    assert!(post(&a, "plot/cursor") < post(&b, "plot/cursor") && post(&a, "plot/deadline") == post(&b, "plot/deadline"));
    // It stands on samples only, and stops at the ends.
    at.seek(&s, 13.0);
    assert_eq!(at.at, 12.0);
    at.step(&s, -99);
    assert_eq!(at.at, 0.0);
    at.step(&s, 99);
    assert_eq!(at.at, 42.0);
    // Every scenario has its band, and they can be hidden.
    let band = |f: &Figure| f.blocks.iter().filter(|b| b.id.contains("/band-")).count();
    at.bands = false;
    assert_eq!((band(&a), band(&compare(&s, &at).unwrap())), (3, 0));
}

#[test]
fn a_kpi_and_its_part_of_the_model_select_each_other() {
    let s = licensing::study();
    let mut f = focus(&s, "replace-18", 12.0);
    assert!(f.pick(&s, "decision-time"));
    let fig = compare(&s, &f).unwrap();
    for id in ["backlog", "arrivals", "completions", "rework", "officers", "hiring", "posts", "inspections"] {
        // Inspections share the officers and stand beside the drawing, as they decide no licence.
        assert!(fig.block(id).is_some() || id == "inspections", "{id} is not in the fragment");
        assert!(f.highlighted(&s).contains(id) && s.linked(id).contains("decision-time"), "{id}");
    }
    assert!(fig.block("lapses").is_none(), "only what matters to the selection");
    assert_eq!((block(&fig, "posts").as_str(), block(&fig, "hiring").as_str()), ("18 or 20 posts", "Hiring lag · 3–6 months"));
    assert!(said(&fig).contains("Licensing officers serves: completions, inspections."));
    // One pool serves both, and no decision waits for an inspection.
    let from = |id: &str| s.model.links.iter().filter(|l| l.from == id).map(|l| l.to.as_str()).collect::<Vec<_>>();
    assert_eq!(from("officers"), ["completions", "inspections"]);
    assert!(from("inspections").is_empty());
    // What was pressed in the figure picks the same thing again.
    for id in ["backlog", "rework-backlog"] {
        let hit = fig.blocks.iter().map(|b| &b.source).chain(fig.wires.iter().map(|w| &w.source)).find(|x| x.id() == Some(id)).unwrap();
        assert!(f.pick(&s, hit.id().unwrap()));
        let marked = compare(&s, &f).unwrap();
        assert!(marked.block("decision-time").unwrap().accent && marked.block("decision-time").unwrap().name.contains("linked to the selected element"));
        assert!(said(&marked).contains("Linked KPIs: Decision time. ID: "));
        assert!(marked.block(id).map(|b| b.accent).or(marked.wires.iter().find(|w| w.id == id).map(|w| w.accent)).unwrap(), "{id} is marked");
    }
    f.pick(&s, "hiring");
    let one = said(&compare(&s, &f).unwrap());
    assert!(one.contains("Delay: 3 to 6 months") && one.contains("range 3 to 6 months") && one.contains("assumption"), "{one}");
    assert!(one.contains("no level is shown"));
    // A KPI's title and a scenario's readout lead back too.
    assert_eq!(fig.block("decision-time").unwrap().source, Source::Element("decision-time".into()));
    assert_eq!(fig.block("decision-time/no-change").unwrap().source, Source::Element("no-change".into()));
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
                        let most = width.max(card::CARD_W + 48.0);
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
    // A KPI without a value has a readout that says so, and no line or mark.
    let fig = compare(&s, &Focus { kpi: Some("fee-income".into()), ..f.clone() }).unwrap();
    assert!(block(&fig, "fee-income/unknown").contains("Unknown") && fig.block("fee-income/unknown").unwrap().dashed);
    assert!(block(&fig, "fee-income/replace-20").ends_with("Unknown") && !fig.blocks.iter().any(|b| b.id.ends_with("/now")));
    let lapse = compare(&s, &Focus { kpi: Some("lapse".into()), ..f.clone() }).unwrap();
    assert!(block(&lapse, "lapse/replace-20").ends_with("Unknown") && lapse.block("lapse/replace-20/now").is_none() && lapse.block("lapse/replace-18/now").is_some());
    let inputs = treatment(&s, "c13-unknowns", &f).unwrap();
    assert_eq!((block(&inputs, "fee-baseline/value").as_str(), block(&inputs, "fee-baseline/evidence").as_str()), ("Unknown", "Missing baseline"));
    assert!(block(&inputs, "fee-baseline/bar") == "?");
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
    assert!(block(&fig, "decision-time/replace-18").ends_with("Unknown"));
    assert_eq!(fig.wires.iter().filter(|w| w.id.starts_with("decision-time/replace-18/line-")).count(), 2);
}

#[test]
fn levels_follow_the_cursor_only_with_a_time_series() {
    let s = reservoir::study();
    let at = |t: f64| block(&compare(&s, &focus(&s, "as-usual", t)).unwrap(), "storage");
    // Numbers nobody measured or simulated are no experiment's result.
    let f = compare(&s, &Focus::new(&s)).unwrap();
    assert!(f.title.starts_with("Hypothesis: ") && block(&f, "path-0").starts_with("Hypothesis · ") && said(&f).contains("NOT A FINDING"));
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

/// The comparison in the form of the pilot drawing, and its words in the export.
#[test]
fn the_comparison_is_the_pilot_drawing() {
    let s = licensing::study();
    let f = compare(&s, &focus(&s, "replace-18", 24.0)).unwrap();
    assert_eq!((f.bounds.w, f.bounds.h), (756.0, 678.0));
    assert_eq!(block(&f, "path-0"), "Municipal licensing / Month 24 of 42 / 200 synthetic runs per scenario");
    assert_eq!(block(&f, "plot/caption-0"), "Quarterly medians in days / Shading shows the 10th–90th percentiles / Time in months");
    let ticks: Vec<String> = (0..4).map(|i| block(&f, &format!("plot/ytick-{i}"))).collect();
    assert_eq!(ticks, ["10", "20", "30", "40"]);
    let c = f.block("decision-time/replace-18/now").unwrap().rect.center();
    assert!((c.x - 433.4).abs() < 0.1 && (c.y - 191.9).abs() < 0.3, "{c:?}");
    for w in ["solid, dashed and dotted line", "two triangles, a flow", "‖, a delay"] {
        assert!(said(&f).contains(w) && svg(&f).contains(w), "{w}");
    }
    // A level the host gives is shown at its stock, and a model of another shape in its notation.
    let mut more = s.clone();
    more.levels = vec![Level { element: "backlog".into(), scenario: "replace-18".into(), unit: "cases".into(), samples: vec![Sample { at: 24.0, value: Some(310.0), evidence: Evidence::Synthetic, band: None }] }];
    assert_eq!(block(&compare(&more, &focus(&s, "replace-18", 24.0)).unwrap(), "backlog/level"), "310 cases (synthetic)");
    more.model.links.retain(|l| l.id != "casework-capacity");
    more.relations.retain(|x| x.id != "casework-capacity");
    let f = compare(&more, &focus(&s, "replace-18", 24.0)).unwrap();
    assert!(f.block("inspections").is_some() && f.block("casework-capacity/label").is_none());
}

/// A card's foot, its line under the title and a sheet's path follow the focus.
#[test]
fn placeholders_follow_the_focus() {
    let s = licensing::study();
    let at = |id: &str, scenario: &str, month: f64, part: &str| block(&treatment(&s, id, &focus(&s, scenario, month)).unwrap(), part);
    assert_eq!(at("c12-unpredictability", "replace-18", 12.0, "card/standing"), "Experiment · Spread across runs with 18 posts");
    assert_eq!(at("c12-unpredictability", "no-change", 24.0, "card/standing"), "Experiment · Spread across runs with No change");
    assert_eq!(at("c16-multiple-scales", "replace-20", 12.0, "card/standing"), "Experiment · 20 posts · Medians on a shared clock");
    for t in &s.treatments {
        let end = match t.concept.number() {
            3 | 6 | 7 | 8 | 9 | 14 => "Illustration only",
            10 | 12 | 16 => "Synthetic example / Month 12",
            _ => "Synthetic example",
        };
        assert_eq!(at(&t.id, "replace-18", 12.0, "card/credit"), format!("Municipal licensing / {end}"));
    }
    let sheet = |month: f64| block(&overview(&s, "sheet-evidence", &focus(&s, "replace-18", month)).unwrap(), "sheet/path-0");
    assert_eq!(sheet(12.0), "Dafrion / Municipal licensing / Month 12 of 42 / 200 synthetic runs per scenario");
    assert!(sheet(15.0).contains("Month 15 of 42"));
    // Nothing is shrunk that has room.
    assert_eq!(treatment(&s, "c09-tipping-points", &Focus::new(&s)).unwrap().block("card/standing").unwrap().runs[0].size, 12.5);
}

/// What is selected on a card is framed in its export, whatever it is drawn as.
#[test]
fn a_selected_element_is_marked_on_a_card() {
    let s = licensing::study();
    for (id, element) in [("c04-levers-and-hubs", "officers"), ("c11-open-system", "licensees"), ("c13-unknowns", "backlog")] {
        let mut f = focus(&s, "replace-18", 12.0);
        assert!(!svg(&treatment(&s, id, &f).unwrap()).contains("#c4502f"), "{id}");
        assert!(f.pick(&s, element));
        let fig = treatment(&s, id, &f).unwrap();
        assert!(fig.blocks.iter().any(|b| b.accent && b.source.id() == Some(element)) && svg(&fig).contains("#c4502f"), "{id}");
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
