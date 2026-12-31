//! Change summary: what moved since last time, a metric a row. A tinted mark says whether the
//! change is good, bad or neither, and its arrow which way the number went; the change itself is in
//! words. In a narrow place each metric stacks above its change.

use super::icons::icon;
use super::{Style, card, framed, glyph, line, rise, small, soft, tray, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, col, el, row, text};

icon!(CHANGES, r#"<path d="M2.5 4h4M2.5 8h8M6.5 12h7M9.5 4h1"/>"#);
icon!(UP, "1.9", r#"<path d="M8 12.7V3.3M4 7.3l4-4 4 4"/>"#);
icon!(DOWN, "1.9", r#"<path d="M8 3.3v9.4M4 8.7l4 4 4-4"/>"#);
icon!(DASH, "1.9", r#"<path d="M4 8h8"/>"#);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Good,
    Bad,
    Neutral,
}

/// One metric and what happened to it, in words: "Up 6.1% to 18.2K".
#[derive(Clone, Debug, PartialEq)]
pub struct MetricChange {
    label: String,
    change: String,
    tone: Tone,
    up: bool,
}

impl MetricChange {
    /// A change for the better: an arrow up, unless [`MetricChange::down`] says otherwise.
    pub fn good(label: &str, change: &str) -> MetricChange {
        MetricChange { label: label.into(), change: change.into(), tone: Tone::Good, up: true }
    }

    /// A change for the worse: an arrow down, unless [`MetricChange::up`] says otherwise.
    pub fn bad(label: &str, change: &str) -> MetricChange {
        MetricChange { tone: Tone::Bad, up: false, ..MetricChange::good(label, change) }
    }

    /// Neither: a dash.
    pub fn neutral(label: &str, change: &str) -> MetricChange {
        MetricChange { tone: Tone::Neutral, ..MetricChange::good(label, change) }
    }

    /// The number rose, as a cost that got worse does.
    pub fn up(mut self) -> Self {
        self.up = true;
        self
    }

    /// The number fell, as an error rate that got better does.
    pub fn down(mut self) -> Self {
        self.up = false;
        self
    }
}

/// The card for a list of [`MetricChange`], up to 480 points wide.
pub struct ChangeSummary<'a> {
    key: String,
    changes: &'a [MetricChange],
    title: String,
    period: String,
    icon: &'static Icon,
    style: Style,
}

impl<'a> ChangeSummary<'a> {
    pub fn new(key: impl Into<String>, changes: &'a [MetricChange]) -> Self {
        ChangeSummary { key: key.into(), changes, title: "What's changed".into(), period: String::new(), icon: &CHANGES, style: Style::default() }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    /// Small words at the heading's end: "This week".
    pub fn period(mut self, period: &str) -> Self {
        self.period = period.into();
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = icon;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let title = text(self.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).truncate().help_when_truncated(self.title.clone()).role("heading");
        let period = (!self.period.is_empty()).then(|| text(self.period.clone()).key("period").font(small(400.0)).color(k.c.text_weak).truncate().help_when_truncated(self.period.clone()));
        let head = row()
            .key("head")
            .w_full()
            .h(if self.style == Style::Clean { 44.0 } else { 38.0 })
            .px(16.0)
            .gap(12.0)
            .center_y()
            .justify_between()
            .child(row().key("what").shrink().min_w(0.0).gap(8.0).center_y().child(glyph(self.icon, 16.0, k.c.text_weak)).child(title))
            .children(period);
        let whole = if self.changes.is_empty() {
            // Nothing moved: the heading alone, with no empty card under it.
            if self.style == Style::Clean { card(k, self.key) } else { tray(k, self.key) }.w_full().child(head)
        } else {
            let mut rows = col().key("rows").w_full().role("list");
            for (i, c) in self.changes.iter().enumerate() {
                rows = rows.children((i > 0).then(|| line(k))).child(metric(k, i, c));
            }
            framed(k, self.key, self.style, head, rows)
        };
        whole.max_w(480.0).role("region").label(self.title)
    }
}

fn metric(k: &Skin, i: usize, c: &MetricChange) -> El {
    let (mark, ink, ground) = match c.tone {
        Tone::Neutral => (&DASH, k.c.text_weak, wash(k)),
        tone => {
            let ink = if tone == Tone::Good { k.c.success.fg } else { k.c.danger.fg };
            (if c.up { &UP } else { &DOWN }, ink, soft(k, ink))
        }
    };
    let mark = el().key("mark").size(20.0, 20.0).center().radius(5.0).fill(ground).child(glyph(mark, 12.0, ink));
    // The least widths decide when the two no longer fit side by side: under about 400 points.
    row()
        .key(format!("{i}-{}", c.label))
        .w_full()
        .min_h(48.0)
        .px(16.0)
        .py(10.0)
        .gaps(4.0, 16.0)
        .flex_wrap()
        .center_y()
        .hover(wash(k))
        .role("listitem")
        .label(format!("{}: {}", c.label, c.change))
        // The stagger stops after twelve rows, so a long list is all there at once.
        .transition(rise(k, 4.0))
        .enter_delay(if k.motion.overlay > 0.0 { 0.12 + i.min(12) as f32 * 0.07 } else { 0.0 })
        .child(text(c.label.clone()).key("label").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere().grow(0.8).min_w(150.0).a11y_hidden())
        .child(
            row()
                .key("change")
                .grow(1.2)
                .min_w(200.0)
                .gap(8.0)
                .items_start()
                .a11y_hidden()
                .child(mark)
                .child(text(c.change.clone()).font(ui(400.0)).color(k.c.text_weak).wrap_anywhere().max_lines(3).grow(1.0).min_w(0.0).help_when_truncated(c.change.clone())),
        )
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        changes: Vec<MetricChange>,
        width: f32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        // The root fills the window, so the width is set on a box inside it.
        col().items_start().child(col().w(s.width).child(ChangeSummary::new("changes", &s.changes).period("This week").build(&skin())))
    }

    fn open(changes: Vec<MetricChange>, width: f32) -> Window<Host> {
        window(Host { changes, width }, view, |_, _, _| false)
    }

    /// Top and left of the text `words`.
    fn at(w: &Window<Host>, words: &str) -> (f32, f32) {
        let r = w.rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| **t == *words)).unwrap_or_else(|| panic!("no {words}")).rect;
        (r[0], r[1])
    }

    #[test]
    fn each_metric_is_read_with_its_change() {
        let w = open(vec![MetricChange::good("Visits", "Up 6.1% to 18.2K"), MetricChange::bad("Refunds", "Down to 3")], 480.0);
        let read = w.read();
        assert!(read.iter().any(|r| r == "ListItem Visits: Up 6.1% to 18.2K") && read.iter().any(|r| r == "ListItem Refunds: Down to 3"), "{read:?}");
        assert!(w.shows("This week"));
    }

    #[test]
    fn a_narrow_card_stacks_a_metric_above_its_change() {
        let one = || vec![MetricChange::good("Visits", "Up 6.1%")];
        let (wide, narrow) = (open(one(), 480.0), open(one(), 320.0));
        assert!((at(&wide, "Visits").1 - at(&wide, "Up 6.1%").1).abs() < 1.0, "side by side");
        assert!(at(&narrow, "Up 6.1%").1 >= at(&narrow, "Visits").1 + 20.0, "one above the other");
        assert!((at(&narrow, "Visits").0 + 28.0 - at(&narrow, "Up 6.1%").0).abs() < 1.0, "only the mark stands before the change");
    }

    #[test]
    fn nothing_changed_leaves_the_heading_alone() {
        let w = open(Vec::new(), 480.0);
        assert!(w.shows("What's changed") && !w.read().iter().any(|r| r.starts_with("List")), "{:?}", w.read());
    }

    #[test]
    fn a_long_change_grows_its_row_and_stays_inside() {
        let long = "Up 6.1% to 18.2K after the spring campaign, with most of it from returning readers in the first week";
        let w = open(vec![MetricChange::good("Visits", long)], 480.0);
        let r = w.rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| t.starts_with("Up 6.1%"))).expect("the change").rect;
        assert!(r[3] > 20.0 && r[3] <= 60.0 && r[0] + r[2] <= 480.0 - 16.0, "{r:?}");
    }
}
