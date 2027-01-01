//! System dynamics studies: scenario results over time linked to the model behind them (#237, ADR-039).
//!
//! A host gives one [`Study`]: scenarios, KPI series with medians and P10–P90 bands, the stock and
//! flow model as a [`Landscape`], which KPI is bound to which model element, the equations and
//! assumptions, and the [`Treatment`]s that show one complexity concept each. Every value carries
//! its [`Evidence`]; a missing value has no number. The host simulates; this module computes
//! nothing but the peak of a supplied series and the difference of two supplied curves.
//!
//! [`compare`], [`treatment`] and [`overview`] lay a study out for a [`Focus`] (scenario, time,
//! KPI, element, width) as an ordinary [`Figure`]. A treatment is a card: number, title, what it
//! claims to be ("Hypothesis"), a small picture, and a line at its foot that says the data is
//! synthetic; an overview is several cards on one sheet. What a reader must be able to look up
//! (scenario, time, caveats, claims, sources, what the marks mean) is in [`Figure::details`]: a
//! view shows it beside the card and [`crate::architecture::svg`] puts it in the description.
//!
//! ```
//! use dionysus_visualization::architecture::svg;
//! use dionysus_visualization::study::{self, Focus, licensing};
//!
//! let study = licensing::study();
//! let mut focus = Focus::new(&study);
//! focus.pick(&study, "replace-18");
//! focus.seek(&study, 12.0);
//! assert_eq!(study.sample("replace-18", "decision-time", 12.0).and_then(|s| s.value), Some(31.7));
//! assert!(svg(&study::compare(&study, &focus)?).contains("31.7 days"));
//! # Ok::<(), String>(())
//! ```

use std::collections::BTreeSet;

use crate::architecture::{Figure, Landscape, Notation};

mod card;
mod comparison;
mod decisions;
mod draw;
mod dynamics;
mod evidence;
pub mod licensing;
pub mod reservoir;
mod structure;

pub use comparison::compare;
pub use draw::{overview, treatment};

/// Where a value comes from. Always said in words beside the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Evidence {
    /// Measured in the real system.
    Observation,
    /// Produced by an experiment on invented or simulated data.
    Synthetic,
    /// Chosen by a person.
    Assumption,
    /// The tool's own setting, nobody's choice.
    Default,
    /// Computed from other values.
    Derived,
    /// Not supplied: it has no number, and none is drawn.
    Missing,
}

impl Evidence {
    /// Every status.
    pub const ALL: [Evidence; 6] = [Evidence::Observation, Evidence::Synthetic, Evidence::Assumption, Evidence::Default, Evidence::Derived, Evidence::Missing];

    /// "observation", "synthetic", …
    pub fn word(self) -> &'static str {
        match self {
            Evidence::Observation => "observation",
            Evidence::Synthetic => "synthetic",
            Evidence::Assumption => "assumption",
            Evidence::Default => "default",
            Evidence::Derived => "derived",
            Evidence::Missing => "missing",
        }
    }
}

/// What a figure claims to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// How the model is built.
    Structure,
    /// What an experiment gave.
    Result,
    /// A pattern to look for, not found by any experiment.
    Hypothesis,
}

impl Standing {
    /// The words on screen and in every export.
    pub fn word(self) -> &'static str {
        match self {
            Standing::Structure => "MODEL STRUCTURE",
            Standing::Result => "EXPERIMENT RESULT",
            Standing::Hypothesis => "ILLUSTRATIVE HYPOTHESIS, NOT A FINDING",
        }
    }

    /// The words under a card's title.
    pub fn short(self) -> &'static str {
        match self {
            Standing::Structure => "Model structure",
            Standing::Result => "Experiment",
            Standing::Hypothesis => "Hypothesis",
        }
    }
}

/// A pictogram a card draws for an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Picture {
    /// A person.
    Person,
    /// A document.
    Document,
    /// A document with a check: a case decided.
    Done,
    /// A check on a disc: a value that is known.
    Check,
    /// A span with a mark on it: a value known only as a range.
    Range,
    /// A question mark in a ring: unknown.
    Unknown,
}

/// How an axis of a card's plot is labelled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    /// The labelled values, rising; an empty list: no labels, as on an axis without a unit.
    /// `None`: round values of its own. An axis of curves takes in every label and value, and 0. The
    /// value axis of KPIs over time starts at the lowest label or value instead, wherever 0 is.
    pub ticks: Option<Vec<f64>>,
    /// Written after each label but 0: "%", "×".
    pub unit: String,
}

/// A direction on a plot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Along {
    /// The horizontal axis.
    #[default]
    X,
    /// The vertical axis.
    Y,
}

/// A shaded stretch of a plot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    /// What it stands for; said, not drawn (a [`Note`] draws words).
    pub name: String,
    /// The axis `from` and `to` are on; it spans the other.
    pub along: Along,
    /// Its start.
    pub from: f64,
    /// Its end.
    pub to: f64,
    /// The look it shares with a curve ([`Card::looks`]); `None` is grey.
    pub look: Option<usize>,
}

/// Words on a plot, centred on a point of its axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// One line.
    pub words: String,
    /// On the horizontal axis.
    pub x: f64,
    /// On the vertical axis.
    pub y: f64,
}

/// What a card needs beyond the data. Everything is optional: a card without it is still drawn.
/// Write it with `..Card::default()`, so a field added later does not break the code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// What the figure rests on, under the title, instead of [`Standing::short`]: "Model
    /// equation". Not used for a hypothesis, which always says so.
    pub basis: String,
    /// The scenarios or inputs the card draws, by id, in order; empty: all. What it leaves out is
    /// in the figure's details.
    pub shows: Vec<String>,
    /// Shorter names on this card, by id of whatever it draws.
    pub short: Vec<(String, String)>,
    /// Pictograms, by id of the element drawn.
    pub pictures: Vec<(String, Picture)>,
    /// The horizontal axis of its curves.
    pub x: Axis,
    /// The vertical axis of its curves.
    pub y: Axis,
    /// Shaded stretches behind its curves.
    pub zones: Vec<Zone>,
    /// Words on its plot.
    pub words: Vec<Note>,
    /// Which look (colour, dash and mark, 0 to 3) a curve has, by id; the others count on from 0
    /// in order. Curves that mean the same share one.
    pub looks: Vec<(String, usize)>,
    /// A second plot above the curves on the same horizontal axis.
    pub above: Option<Curves>,
    /// The line at its foot, with the placeholders of [`Treatment::title`]. Empty: [`Study::credit`].
    pub credit: String,
}

impl Card {
    /// The name `id` has on this card: its short one, else `name`.
    pub fn name<'a>(&'a self, id: &str, name: &'a str) -> &'a str {
        self.short.iter().find(|s| s.0 == id).map_or(name, |s| &s.1)
    }

    /// The pictogram of element `id`.
    pub fn picture(&self, id: &str) -> Option<Picture> {
        self.pictures.iter().find(|p| p.0 == id).map(|p| p.1)
    }

    /// The look of curve `id`, the `i`th.
    pub fn look(&self, id: &str, i: usize) -> usize {
        self.looks.iter().find(|l| l.0 == id).map_or(i, |l| l.1) % 4
    }
}

/// Several treatments on one sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    /// Stable; unique in the study.
    pub id: String,
    /// The sheet's title.
    pub title: String,
    /// The line under it, with the placeholders of [`Treatment::title`]: "Dafrion / Municipal
    /// licensing / {time} of 42".
    pub path: String,
    /// The treatments on it, by id, in reading order.
    pub treatments: Vec<String>,
}

/// What [`compare`] needs beyond the data. Everything is optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    /// The line under its title, with the placeholders of [`Treatment::title`]. Empty: the model's
    /// title, the time and [`Study::caution`].
    pub path: String,
    /// Scenarios in the order drawn (`shows`), their looks, and shorter names: of a scenario, a
    /// unit, a model element; `KPI` is the figure's title, `KPI/target` the words on the target's
    /// line and `KPI/model` the heading over the KPI's part of the model. The rest is not used.
    pub card: Card,
}

/// One value with its evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    /// `None` exactly when the evidence is [`Evidence::Missing`].
    pub amount: Option<f64>,
    /// Its evidence.
    pub evidence: Evidence,
    /// Who or what says so.
    pub source: String,
    /// The lowest and highest plausible value, where given.
    pub range: Option<(f64, f64)>,
}

impl Value {
    /// `amount` on the word of `source`.
    pub fn new(amount: f64, evidence: Evidence, source: impl Into<String>) -> Value {
        Value { amount: Some(amount), evidence, source: source.into(), range: None }
    }

    /// Nobody supplied it; `why` says what is known about that.
    pub fn missing(why: impl Into<String>) -> Value {
        Value { amount: None, evidence: Evidence::Missing, source: why.into(), range: None }
    }
}

/// The P10–P90 band at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    /// The tenth percentile.
    pub p10: f64,
    /// The ninetieth percentile.
    pub p90: f64,
    /// The band's own evidence: it may differ from the median's.
    pub evidence: Evidence,
}

/// One series at one time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// In the study's [`Clock::unit`]s.
    pub at: f64,
    /// The median; `None` exactly when the evidence is [`Evidence::Missing`].
    pub value: Option<f64>,
    /// The median's evidence.
    pub evidence: Evidence,
    /// The spread around it, where given.
    pub band: Option<Band>,
}

/// The study's time axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    /// "month".
    pub unit: String,
    /// The date of time 0, in words.
    pub start: String,
    /// The last time simulated.
    pub horizon: f64,
}

/// One alternative.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scenario {
    /// Stable; unique in the study.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// The number of runs, where known.
    pub runs: Option<u32>,
    /// How many of them failed; `None` is drawn as "not reported", not as none.
    pub failed: Option<u32>,
}

/// Which end of a series is its peak.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Peak {
    /// The highest value.
    #[default]
    High,
    /// The lowest value.
    Low,
}

/// One measure of the outcome, and what in the model it depends on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kpi {
    /// Stable; unique in the study.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// "days". A unit that starts with a currency sign is written round the number: "€k" as €250k.
    pub unit: String,
    /// The decimals its values are given with.
    pub decimals: usize,
    /// A short remark beside its name, such as "approximate"; may be empty.
    pub note: String,
    /// The model's components and links it is bound to, by id.
    pub binds: Vec<String>,
    /// The value to reach.
    pub target: Option<f64>,
    /// Which end of the series is reported as its peak.
    pub peak: Peak,
}

impl Kpi {
    /// `v` with this KPI's decimals and unit: "31.7 days", "−€250k".
    pub fn say(&self, v: f64) -> String {
        say(v, self.decimals, &self.unit)
    }
}

/// `v` with `decimals` and `unit`; a leading currency sign goes before the number, "%" and "×" against it.
pub(crate) fn say(v: f64, decimals: usize, unit: &str) -> String {
    let n = format!("{:.decimals$}", v.abs());
    let minus = if v < 0.0 && n.chars().any(|c| ('1'..='9').contains(&c)) { "−" } else { "" };
    match unit.chars().next() {
        Some(c @ ('€' | '$' | '£')) => format!("{minus}{c}{n}{}", &unit[c.len_utf8()..]),
        Some('%' | '×') => format!("{minus}{n}{unit}"),
        Some(_) => format!("{minus}{n} {unit}"),
        None => format!("{minus}{n}"),
    }
}

/// A KPI's course in one scenario.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    /// The scenario, by id.
    pub scenario: String,
    /// The KPI, by id.
    pub kpi: String,
    /// In time order. An empty series is unknown.
    pub samples: Vec<Sample>,
}

/// The level of a stock, or the rate of a flow, over time in one scenario. Only an element with
/// a level shows a number that follows the cursor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    /// The model component, by id.
    pub element: String,
    /// The scenario, by id.
    pub scenario: String,
    /// "applications".
    pub unit: String,
    /// In time order.
    pub samples: Vec<Sample>,
}

/// A date to meet a KPI's target by, judged by the host on its own runs and never on the nearest
/// plotted time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deadline {
    /// The test in words: "within 14 days by the end of 2028".
    pub name: String,
    /// The KPI it is about, by id.
    pub kpi: String,
    /// When, on the study's clock; it need not be a plotted time.
    pub at: f64,
    /// Whether `at` is only approximate; drawn as "≈".
    pub about: bool,
    /// Per scenario id, how many runs met it; `None` or no entry: not reported.
    pub met: Vec<(String, Option<u32>)>,
}

/// The sign of an influence or a loop, only where the host supplies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polarity {
    /// More gives more; a loop of this kind reinforces.
    Positive,
    /// More gives less; a loop of this kind balances.
    Negative,
}

/// What is known about one element or link of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// The component or link of the model, by id.
    pub id: String,
    /// The equation or binding, as text; it is shown, not evaluated.
    pub equation: String,
    /// The delay in it, in words.
    pub delay: Option<String>,
    /// Its sign, where supplied.
    pub polarity: Option<Polarity>,
    /// The evidence for all of this.
    pub evidence: Evidence,
    /// Who or what says so.
    pub source: String,
}

/// An input of the model: a setting, an assumption, a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    /// Stable; unique in the study.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// Its unit; may be empty.
    pub unit: String,
    /// The model component it sets, by id.
    pub element: Option<String>,
    /// The scenario it holds in, by id; `None`: all of them.
    pub scenario: Option<String>,
    /// The value.
    pub value: Value,
}

/// A feedback loop of the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loop {
    /// Stable; unique in the study.
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// Its links by id, in order; each shares an end with the next, the last with the first.
    pub path: Vec<String>,
    /// Whether it reinforces or balances and who says so; `None` is drawn as not supplied.
    pub polarity: Option<(Polarity, String)>,
}

/// One of the 16 concepts of complexity a [`Treatment`] shows (#237).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[allow(missing_docs)] // Each is its own name; `Concept::name` says it.
pub enum Concept {
    Feedback,
    Emergence,
    SelfOrganisation,
    LeversAndHubs,
    NonLinearity,
    DomainsOfStability,
    Adaptation,
    PathDependency,
    TippingPoints,
    ChangeOverTime,
    OpenSystem,
    Unpredictability,
    Unknowns,
    DistributedControl,
    NestedSystems,
    MultipleScales,
}

impl Concept {
    /// All 16, in number order.
    pub const ALL: [Concept; 16] = [
        Concept::Feedback,
        Concept::Emergence,
        Concept::SelfOrganisation,
        Concept::LeversAndHubs,
        Concept::NonLinearity,
        Concept::DomainsOfStability,
        Concept::Adaptation,
        Concept::PathDependency,
        Concept::TippingPoints,
        Concept::ChangeOverTime,
        Concept::OpenSystem,
        Concept::Unpredictability,
        Concept::Unknowns,
        Concept::DistributedControl,
        Concept::NestedSystems,
        Concept::MultipleScales,
    ];

    /// 1 to 16.
    pub fn number(self) -> usize {
        self as usize + 1
    }

    /// "Feedback", "Levers and hubs", …
    pub fn name(self) -> &'static str {
        ["Feedback", "Emergence", "Self-organisation", "Levers and hubs", "Non-linearity", "Domains of stability", "Adaptation", "Path dependency", "Tipping points", "Change over time", "Open system", "Unpredictability", "Unknowns", "Distributed control", "Nested systems", "Multiple scales and levels"][self as usize]
    }
}

/// Something a reader may conclude from a figure, and whether they may.
#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    /// The conclusion: "the recovered state is stable".
    pub text: String,
    /// What supports it. `None`: it is drawn as not established.
    pub support: Option<String>,
}

/// How a curve is known.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Its points were sampled; the line between them only guides the eye.
    Sampled,
    /// An equation, as text; the points were computed from it by the host.
    Equation(String),
}

/// A line through (x, y) points in the order given.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    /// Stable; unique in its [`Curves`].
    pub id: String,
    /// What a person calls it.
    pub name: String,
    /// Finite values.
    pub points: Vec<(f64, f64)>,
    /// How it is known.
    pub form: Form,
    /// The points' evidence.
    pub evidence: Evidence,
    /// Drawn with an arrowhead: the order of the points is a direction, as in a sweep.
    pub directed: bool,
}

/// Curves on named axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curves {
    /// The horizontal axis with its unit.
    pub x: String,
    /// The vertical axis with its unit.
    pub y: String,
    /// At most eight, in at most four looks ([`Card::looks`]).
    pub curves: Vec<Curve>,
    /// Named places on the horizontal axis: a possible threshold, a point to read off.
    pub marks: Vec<(String, f64)>,
    /// A named interval of the horizontal axis. Where the first two curves both have a point at
    /// its end, their difference there is said.
    pub span: Option<(String, f64, f64)>,
}

/// One row of [`Content::Readings`].
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Stable; unique among the readings.
    pub id: String,
    /// The heading it stands under; rows of one group share a scale.
    pub group: String,
    /// What it is a reading of.
    pub name: String,
    /// Its unit.
    pub unit: String,
    /// The value.
    pub value: Value,
}

/// What a [`Treatment`] draws. The variants are the reusable components; no concept has its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A [`Loop`] by id: its part of the model, each step numbered.
    Loop(String),
    /// A model component by id: everything it is linked to, the inputs on those elements, and
    /// readings that compare scenarios.
    Hub(String, Vec<Reading>),
    /// A structure of its own in a [`Landscape`] notation. The pairs say that an occurrence (a
    /// component or scope drawn) is the element of the second id: one resource in two places.
    Structure(Notation, Landscape, Vec<(String, String)>),
    /// Two snapshots compared: the same ids before and after.
    Change(Box<(Landscape, Landscape)>),
    /// Response curves, trajectories, sweeps or decision rules.
    Curves(Curves),
    /// These KPIs over time, by id, with the cursor.
    Kpis(Vec<String>),
    /// Values compared by length, a missing one as a gap.
    Readings(Vec<Reading>),
    /// The study's inputs, all of them, with source and range.
    Inputs,
}

/// One concept shown on this study.
#[derive(Clone, Debug, PartialEq)]
pub struct Treatment {
    /// Stable; unique in the study.
    pub id: String,
    /// The concept.
    pub concept: Concept,
    /// What is shown, after the standing in the line under the card's title: "Rework loop". It
    /// follows the focus: `{scenario}` becomes the selected scenario's name on the card and `{time}`
    /// the time read: "Month 12".
    pub title: String,
    /// What it claims to be.
    pub standing: Standing,
    /// Remarks a reader needs, one paragraph each.
    pub notes: Vec<String>,
    /// What may and may not be concluded.
    pub claims: Vec<Claim>,
    /// What is drawn.
    pub content: Content,
    /// What the card needs beyond the data.
    pub card: Card,
}

/// A host's system dynamics study.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Study {
    /// Stable: the model's id.
    pub id: String,
    /// The model's or experiment's version.
    pub version: String,
    /// The figure's title.
    pub title: String,
    /// The first thing a reader must know: "Synthetic data, not a forecast".
    pub caution: String,
    /// Where the data comes from.
    pub provenance: String,
    /// When it was made, as text.
    pub made: String,
    /// The time axis.
    pub clock: Clock,
    /// At least one, at most four.
    pub scenarios: Vec<Scenario>,
    /// The outcomes.
    pub kpis: Vec<Kpi>,
    /// One per scenario and KPI at most; an absent one is unknown.
    pub series: Vec<Series>,
    /// The test of the outcome.
    pub deadline: Option<Deadline>,
    /// The model as a stock and flow diagram.
    pub model: Landscape,
    /// Stocks and flows with evidence over time.
    pub levels: Vec<Level>,
    /// Equations, delays and signs.
    pub relations: Vec<Relation>,
    /// Settings, assumptions and gaps.
    pub inputs: Vec<Input>,
    /// Feedback loops.
    pub loops: Vec<Loop>,
    /// The concepts shown.
    pub treatments: Vec<Treatment>,
    /// Sheets of several treatments.
    pub overviews: Vec<Overview>,
    /// The line at the foot of a card: what the study is about and that its data is synthetic,
    /// if it is, with the placeholders of [`Treatment::title`]. Empty: the model's title and
    /// [`Study::caution`].
    pub credit: String,
    /// What the comparison needs beyond the data.
    pub comparison: Comparison,
}

impl Study {
    /// The scenario with this id.
    pub fn scenario(&self, id: &str) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.id == id)
    }

    /// The KPI with this id.
    pub fn kpi(&self, id: &str) -> Option<&Kpi> {
        self.kpis.iter().find(|k| k.id == id)
    }

    /// The treatment with this id.
    pub fn treatment(&self, id: &str) -> Option<&Treatment> {
        self.treatments.iter().find(|t| t.id == id)
    }

    /// The overview with this id.
    pub fn overview(&self, id: &str) -> Option<&Overview> {
        self.overviews.iter().find(|o| o.id == id)
    }

    /// The samples of `kpi` in `scenario`; empty when unknown.
    pub fn samples(&self, scenario: &str, kpi: &str) -> &[Sample] {
        self.series.iter().find(|s| s.scenario == scenario && s.kpi == kpi).map_or(&[], |s| &s.samples)
    }

    /// The sample exactly at time `at`; nothing is interpolated.
    pub fn sample(&self, scenario: &str, kpi: &str, at: f64) -> Option<Sample> {
        at_time(self.samples(scenario, kpi), at)
    }

    /// The peak of the whole series, wherever the cursor is.
    pub fn peak(&self, scenario: &str, kpi: &Kpi) -> Option<(f64, f64)> {
        let known = self.samples(scenario, &kpi.id).iter().filter_map(|s| s.value.map(|v| (s.at, v)));
        // The first of equal values.
        known.reduce(|a, b| if (kpi.peak == Peak::High && b.1 > a.1) || (kpi.peak == Peak::Low && b.1 < a.1) { b } else { a })
    }

    /// The level of `element` in `scenario` exactly at `at`, with its unit.
    pub fn level(&self, element: &str, scenario: &str, at: f64) -> Option<(Sample, &str)> {
        let l = self.levels.iter().find(|l| l.element == element && l.scenario == scenario)?;
        at_time(&l.samples, at).map(|s| (s, l.unit.as_str()))
    }

    /// Every time a KPI series has a sample at, in order: where the cursor may stand.
    pub fn times(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.series.iter().flat_map(|s| s.samples.iter().map(|p| p.at)).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    }

    /// The KPIs bound to a model component or link: named in [`Kpi::binds`], or a link between
    /// two components that are.
    pub fn kpis_of(&self, element: &str) -> Vec<&Kpi> {
        let ends = self.model.links.iter().find(|l| l.id == element).map(|l| [&l.from, &l.to]);
        self.kpis.iter().filter(|k| k.binds.iter().any(|b| b == element) || ends.is_some_and(|e| e.iter().all(|x| k.binds.contains(x)))).collect()
    }

    /// What selecting `id` highlights on the other side: a KPI's model elements, or a model
    /// element's KPIs, by id. Empty for anything else.
    pub fn linked(&self, id: &str) -> BTreeSet<String> {
        match self.kpi(id) {
            Some(k) => k.binds.iter().cloned().collect(),
            None => self.kpis_of(id).into_iter().map(|k| k.id.clone()).collect(),
        }
    }

    fn in_model(&self, id: &str) -> bool {
        self.model.component(id).is_some() || self.model.links.iter().any(|l| l.id == id)
    }

    /// The part of the model with these components and links: the clouds their flows come from or
    /// go to are kept, and every link between two kept components.
    pub fn fragment(&self, ids: &BTreeSet<String>) -> Landscape {
        let m = &self.model;
        let mut keep: BTreeSet<&str> = m.components.iter().map(|c| c.id.as_str()).filter(|c| ids.contains(*c)).collect();
        for l in m.links.iter().filter(|l| ids.contains(&l.id)) {
            keep.extend([l.from.as_str(), l.to.as_str()]);
        }
        let cloud = |id: &str| m.component(id).is_some_and(|c| c.kind == "cloud");
        let clouds: Vec<&str> = m.links.iter().flat_map(|l| [(&l.from, &l.to), (&l.to, &l.from)]).filter(|(a, b)| cloud(a) && keep.contains(b.as_str())).map(|(a, _)| a.as_str()).collect();
        keep.extend(clouds);
        let mut out = m.clone();
        out.components.retain(|c| keep.contains(c.id.as_str()));
        out.links.retain(|l| keep.contains(l.from.as_str()) && keep.contains(l.to.as_str()));
        out
    }

    /// A host's study is outside data: ids unique and known, numbers finite, a missing value
    /// without a number and every other with one. The reason of a refusal is for a person.
    pub fn check(&self) -> Result<(), String> {
        self.model.check()?;
        for (what, text) in [("id", &self.id), ("version", &self.version), ("caution", &self.caution), ("provenance", &self.provenance), ("time unit", &self.clock.unit)] {
            if text.trim().is_empty() {
                return Err(format!("the study has no {what}"));
            }
        }
        if self.scenarios.is_empty() || self.scenarios.len() > 4 {
            return Err(format!("a study compares one to four scenarios, not {}", self.scenarios.len()));
        }
        let mut seen = BTreeSet::new();
        let m = &self.model;
        let own = self.scenarios.iter().map(|s| &s.id).chain(self.kpis.iter().map(|k| &k.id)).chain(self.inputs.iter().map(|i| &i.id)).chain(self.loops.iter().map(|l| &l.id)).chain(self.treatments.iter().map(|t| &t.id)).chain(self.overviews.iter().map(|o| &o.id));
        for id in own.chain(m.scopes.iter().map(|s| &s.id)).chain(m.components.iter().map(|c| &c.id)).chain(m.links.iter().map(|l| &l.id)) {
            if id.is_empty() || !seen.insert(id) {
                return Err(format!("the id \"{id}\" is empty or used twice in the study"));
            }
        }
        let known = |what: &str, id: &str, ok: bool| if ok { Ok(()) } else { Err(format!("{what} \"{id}\" is not in the study")) };
        for k in &self.kpis {
            for b in &k.binds {
                known(&format!("{}'s model element", k.name), b, self.in_model(b))?;
            }
            if k.target.is_some_and(|t| !t.is_finite()) {
                return Err(format!("{}'s target is not a number", k.name));
            }
        }
        let mut pairs = BTreeSet::new();
        for s in &self.series {
            known("the scenario", &s.scenario, self.scenario(&s.scenario).is_some())?;
            known("the KPI", &s.kpi, self.kpi(&s.kpi).is_some())?;
            if !pairs.insert((&s.scenario, &s.kpi)) {
                return Err(format!("{} has two series in {}", s.kpi, s.scenario));
            }
            check_samples(&format!("{} in {}", s.kpi, s.scenario), &s.samples)?;
        }
        for l in &self.levels {
            known("the scenario", &l.scenario, self.scenario(&l.scenario).is_some())?;
            known("the model element", &l.element, m.component(&l.element).is_some())?;
            check_samples(&format!("{} in {}", l.element, l.scenario), &l.samples)?;
        }
        if let Some(d) = &self.deadline {
            known("the deadline's KPI", &d.kpi, self.kpi(&d.kpi).is_some())?;
            if !d.at.is_finite() {
                return Err("the deadline's time is not a number".into());
            }
            for (s, met) in &d.met {
                let runs = self.scenario(s).ok_or_else(|| format!("the deadline's scenario \"{s}\" is not in the study"))?.runs;
                if let (Some(met), Some(runs)) = (met, runs)
                    && *met > runs
                {
                    return Err(format!("{met} runs of {s} met the deadline, of {runs}"));
                }
            }
        }
        for x in &self.relations {
            known("the relation", &x.id, self.in_model(&x.id))?;
        }
        for i in &self.inputs {
            if let Some(e) = &i.element {
                known(&format!("{}'s element", i.name), e, m.component(e).is_some())?;
            }
            if let Some(s) = &i.scenario {
                known(&format!("{}'s scenario", i.name), s, self.scenario(s).is_some())?;
            }
            check_value(&i.name, &i.value)?;
        }
        for l in &self.loops {
            steps(m, l)?;
        }
        for o in &self.overviews {
            if o.treatments.is_empty() {
                return Err(format!("the sheet {} has no treatments", o.title));
            }
            o.treatments.iter().try_for_each(|id| known("the treatment", id, self.treatment(id).is_some()))?;
        }
        self.comparison.card.shows.iter().try_for_each(|id| known("the scenario compared", id, self.scenario(id).is_some()))?;
        for t in &self.treatments {
            check_card(t)?;
            t.card.shows.iter().try_for_each(|id| known("what the card shows", id, self.scenario(id).is_some() || self.inputs.iter().any(|i| i.id == *id)))?;
            match &t.content {
                Content::Loop(id) => known("the loop", id, self.loops.iter().any(|l| l.id == *id))?,
                Content::Hub(id, v) => {
                    known("the hub", id, m.component(id).is_some())?;
                    v.iter().try_for_each(|x| check_value(&x.name, &x.value))?;
                }
                Content::Kpis(ids) => ids.iter().try_for_each(|id| known("the KPI", id, self.kpi(id).is_some()))?,
                Content::Readings(v) => v.iter().try_for_each(|x| check_value(&x.name, &x.value))?,
                Content::Curves(c) => check_curves(t, c)?,
                Content::Structure(n, l, same) => {
                    if !n.of_landscape() {
                        return Err(format!("{}: a {} is not drawn from a landscape", t.title, n.word()));
                    }
                    same.iter().try_for_each(|(o, _)| known("the occurrence", o, l.component(o).is_some() || l.scope(o).is_some()))?;
                }
                Content::Change(_) | Content::Inputs => {}
            }
        }
        Ok(())
    }
}

fn at_time(samples: &[Sample], at: f64) -> Option<Sample> {
    samples.iter().find(|s| (s.at - at).abs() < 1e-9).copied()
}

fn check_value(name: &str, v: &Value) -> Result<(), String> {
    if v.amount.is_some() == (v.evidence == Evidence::Missing) {
        return Err(format!("{name}: a missing value has no number, and any other has one"));
    }
    if v.amount.into_iter().chain(v.range.into_iter().flat_map(|(a, b)| [a, b])).any(|x| !x.is_finite()) || v.range.is_some_and(|(a, b)| a > b) {
        return Err(format!("{name} has a value or range that is not a number"));
    }
    Ok(())
}

fn check_samples(name: &str, samples: &[Sample]) -> Result<(), String> {
    if samples.windows(2).any(|w| w[0].at >= w[1].at) || samples.iter().any(|s| !s.at.is_finite()) {
        return Err(format!("{name}: the samples are not in time order"));
    }
    for s in samples {
        check_value(&format!("{name} at {}", s.at), &Value { amount: s.value, evidence: s.evidence, source: String::new(), range: s.band.map(|b| (b.p10, b.p90)) })?;
        if s.band.is_some_and(|b| b.evidence == Evidence::Missing || s.value.is_none_or(|v| v < b.p10 || v > b.p90)) {
            return Err(format!("{name} at {}: the median is outside its band", s.at));
        }
    }
    Ok(())
}

fn check_card(t: &Treatment) -> Result<(), String> {
    let c = &t.card;
    let ticks = || [&c.x, &c.y].into_iter().filter_map(|a| a.ticks.as_ref());
    if ticks().any(|v| v.windows(2).any(|w| w[0] >= w[1])) {
        return Err(format!("{}: the labels of an axis do not rise", t.title));
    }
    let numbers = ticks().flatten().copied().chain(c.zones.iter().flat_map(|z| [z.from, z.to])).chain(c.words.iter().flat_map(|w| [w.x, w.y]));
    if numbers.into_iter().any(|v| !v.is_finite()) || c.zones.iter().any(|z| z.from >= z.to) {
        return Err(format!("{}: a label, zone or note is not at a number", t.title));
    }
    match &c.above {
        Some(a) => check_curves(t, a),
        None => Ok(()),
    }
}

fn check_curves(t: &Treatment, c: &Curves) -> Result<(), String> {
    let looks: BTreeSet<usize> = c.curves.iter().enumerate().map(|(i, x)| t.card.looks.iter().find(|l| l.0 == x.id).map_or(i, |l| l.1)).collect();
    if c.curves.is_empty() || c.curves.len() > 8 || looks.iter().any(|l| *l > 3) || c.curves.iter().any(|x| x.points.is_empty()) {
        return Err(format!("{}: one to eight curves with points, in at most four looks", t.title));
    }
    let numbers = c.curves.iter().flat_map(|x| x.points.iter().flat_map(|p| [p.0, p.1])).chain(c.marks.iter().map(|m| m.1)).chain(c.span.iter().flat_map(|s| [s.1, s.2]));
    if numbers.into_iter().any(|v| !v.is_finite()) {
        return Err(format!("{} has a value that is not a number", t.title));
    }
    if c.curves.iter().any(|x| x.evidence == Evidence::Missing) {
        return Err(format!("{}: a curve with points is not missing", t.title));
    }
    // A late answer of an unchanged rule is not learning.
    if t.concept == Concept::Adaptation && Some(c) != t.card.above.as_ref() && (c.curves.len() < 2 || c.curves.windows(2).all(|w| w[0].points == w[1].points)) {
        return Err(format!("{}: adaptation needs a decision rule before and a different one after", t.title));
    }
    Ok(())
}

/// A loop's steps: (link index, the end it leaves, the end it reaches).
pub(crate) fn steps<'a>(m: &'a Landscape, l: &Loop) -> Result<Vec<(usize, &'a str, &'a str)>, String> {
    let broken = || format!("{} is not a closed path of the model's links", l.name);
    let at: Vec<usize> = l.path.iter().map(|id| m.links.iter().position(|k| k.id == *id).ok_or_else(broken)).collect::<Result<_, _>>()?;
    if at.len() < 2 {
        return Err(broken());
    }
    let ends = |i: usize| [m.links[i].from.as_str(), m.links[i].to.as_str()];
    // The first step leaves by the end the second does not touch; with two links, by its own `from`.
    let start = if at.len() > 2 && !ends(at[1]).contains(&ends(at[0])[1]) { ends(at[0])[1] } else { ends(at[0])[0] };
    let mut here = start;
    let mut out = Vec::new();
    for i in at {
        let [a, b] = ends(i);
        let next = if a == here { b } else if b == here { a } else { return Err(broken()) };
        out.push((i, here, next));
        here = next;
    }
    if here == start { Ok(out) } else { Err(broken()) }
}

/// What a view looks at: its whole state, plain data the view owns. The same study and focus
/// give the same figure.
#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    /// The scenario read in detail, by id. The others stay drawn.
    pub scenario: String,
    /// The KPI whose part of the model is shown, by id.
    pub kpi: Option<String>,
    /// The selected model component or link, by id.
    pub element: Option<String>,
    /// The cursor: one of [`Study::times`].
    pub at: f64,
    /// Whether the scenario's P10–P90 band is drawn.
    pub bands: bool,
    /// Whether the whole model is shown instead of the KPI's part.
    pub full: bool,
    /// Whether nested goals are opened.
    pub expanded: bool,
    /// The width to lay out for, in world points. Cards, sheets and the comparison keep the size of
    /// their design and a renderer scales them; under [`NARROW`] a sheet puts its cards, and the
    /// comparison its readouts, under each other, and the model is a list.
    pub width: f32,
}

/// The [`Focus::width`] under which figures take their narrow form.
pub const NARROW: f32 = 640.0;

impl Focus {
    /// The first scenario and KPI, at the first time, bands on, laid out 940 points wide.
    pub fn new(s: &Study) -> Focus {
        Focus {
            scenario: s.scenarios.first().map(|x| x.id.clone()).unwrap_or_default(),
            kpi: s.kpis.first().map(|k| k.id.clone()),
            element: None,
            at: s.times().first().copied().unwrap_or(0.0),
            bands: true,
            full: false,
            expanded: true,
            width: 940.0,
        }
    }

    /// Selects whatever `id` is: a scenario, a KPI (its part of the model is shown) or a model
    /// component or link (its KPIs are marked). `false`, and no change, for anything else.
    pub fn pick(&mut self, s: &Study, id: &str) -> bool {
        if s.scenario(id).is_some() {
            self.scenario = id.to_owned();
        } else if s.kpi(id).is_some() {
            (self.kpi, self.element) = (Some(id.to_owned()), None);
        } else if s.in_model(id) {
            self.element = Some(id.to_owned());
        } else {
            return false;
        }
        true
    }

    /// Moves the cursor to the sampled time nearest `at`.
    pub fn seek(&mut self, s: &Study, at: f64) {
        if let Some(t) = s.times().into_iter().min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())) {
            self.at = t;
        }
    }

    /// Moves the cursor `by` samples, stopping at either end.
    pub fn step(&mut self, s: &Study, by: isize) {
        let times = s.times();
        if let Some(i) = times.iter().position(|t| *t == self.at) {
            self.at = times[i.saturating_add_signed(by).min(times.len() - 1)];
        }
    }

    /// What the selection highlights: the selected element's KPIs or the KPI's elements, by id.
    pub fn highlighted(&self, s: &Study) -> BTreeSet<String> {
        self.element.as_ref().or(self.kpi.as_ref()).map(|id| s.linked(id)).unwrap_or_default()
    }
}

/// Every figure of a study: the comparison, its treatments in order, then its overviews.
pub fn figures(s: &Study, f: &Focus) -> Result<Vec<Figure>, String> {
    std::iter::once(compare(s, f)).chain(s.treatments.iter().map(|t| treatment(s, &t.id, f))).chain(s.overviews.iter().map(|o| overview(s, &o.id, f))).collect()
}

#[cfg(test)]
mod tests;
