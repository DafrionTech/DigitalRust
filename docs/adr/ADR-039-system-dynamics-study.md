# ADR-039: System dynamics study contract and KPI to model binding

- **ID:** ADR-039
- **Date:** 2026-12-31
- **Last reviewed revision:** `438af68`
- **Owner/approver:** maintainer (approved 2027-01-01)
- **Decision status:** Adopted, owner approved 2027-01-01
- **Implementation status:** Implemented, not verified; no application uses it
- **Related:** ADR-014 (Rune client, display list on ArchitectureCanvas), ADR-023 (references by stable id), ADR-026 (published crate, additive changes), ADR-027 to ADR-032 (simulation stays in the host); issue [#237](https://github.com/DafrionTech/DigitalRust/issues/237)

## Problem and constraints

Issue #237 asks that a planner selects a KPI, compares scenarios over time and traces the result to the
stocks, flows, delays and assumptions behind it, and that 16 concepts of complexity are shown with the
same components. The crate draws charts and stock and flow diagrams, but nothing says which KPI depends
on which model element, what evidence a value has, or what time is selected.

Constraints: no new dependency, wire contract or simulator; the host owns calculation and business
meaning; `dionysus-visualization` is published, so changes are additive; a hypothesis or an unknown must
still be recognisable in an exported file.

## Options considered

1. A widget per concept. Rejected: 16 state models for what is four kinds of drawing, and #237 asks for
   treatments of shared components.
2. New fields on `Chart` and `Landscape` for scenario, evidence and binding. Rejected: it breaks
   published struct literals and gives every diagram fields that only a study uses.
3. A new `Notation` variant for the study. Rejected: `Notation` can be matched exhaustively, so a variant
   is a breaking change (as 0.2.0 was), and a study is a composition, not a notation.
4. One typed study that composes the existing layouts into an ordinary `Figure`. Chosen.

## Decision

- `dionysus_visualization::study::Study` is the host's input: id, version, provenance, clock, scenarios,
  KPIs, series with medians and P10–P90 bands, a deadline test, the model as a `Landscape`, levels over
  time, relations (equation, delay, sign), inputs, loops and treatments. `Study::check` refuses one that
  does not add up.
- **Binding.** `Kpi::binds` lists model component and link ids. It is the only source of the link between
  a KPI and the model, read in both directions. Nothing is inferred from names or from connectivity.
- **Evidence.** Each value is an observation, synthetic, an assumption, a default, derived or missing. A
  missing value has no number, and it is drawn as unknown. A treatment says whether it is model
  structure, an experiment's result or a hypothesis; a conclusion without support is drawn as not
  established; a loop's sign is drawn only where the host supplies it.
- **Figure.** `compare` and `treatment` return a `Figure` for a `Focus` (scenario, time, KPI, element,
  width). Title, standing, scenario, time, units and evidence are blocks in the figure, not chrome of a
  view, so the existing SVG export and a screenshot carry them.
- **Time.** The cursor stands on supplied samples only; nothing is interpolated. Stocks and flows show a
  number only where the host gives a level over time. The deadline test is the host's count of runs.
- **Rune.** `dionysus_ui_rune::study_view` holds a study and a focus over the existing ArchitectureCanvas.

## Consequences, risks, compatibility

- Additive to the published crate; not released. No dependency, wire or stored format changes. `Study` has
  no serde form: whether a server sends one, and in what shape, is a separate decision.
- `stock_flow` now lays out material that returns (a cycle). Acyclic diagrams keep their layout, except an
  auxiliary that influences nothing, which moves to the right of what sets it.
- Once released, the study's structs are semver commitments. They have public fields, so a new field is a
  breaking change.
- PNG comes from Rune's headless capture. The view has an *Export SVG* button and no PNG button.
- A study has at most four scenarios and four curves per plot: more could not be told apart without colour.

## Acceptance and evidence

Unit tests in `study/tests.rs` and `study_view.rs`, screenshots `evidence/visual/study-*.png` and exports in
`evidence/study/`; what they do and do not show is in
[EVIDENCE.md](../../clients/dionysus-ui-rune/EVIDENCE.md#system-dynamics-study-digitalrust-237-adr-039).
Not a certification: no screen reader, person's design review or real host has been involved.

## Owner decisions

1. Approve, change or reject this contract before it is released. Approved 2027-01-01.
2. Open: whether a real study may replace the synthetic licensing fixture, and who supplies it.

## Change history

- 2026-12-31: proposed with its implementation (#237).
- 2027-01-01: Owner approved the ADR. Decision status Adopted; implementation status unchanged. Owner decision 2, a real study in place of the synthetic fixture, is still open.
