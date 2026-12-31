//! Form field: the frame around any control. Its label, a required mark or "Optional", a quiet hint,
//! an error that takes the hint's place, and a count. Every field in this module takes one.

use super::{figures, rise, small, ui};
use crate::render::Skin;
use rune::{Beat, El, LiveRegion, Sequence, col, row, text};

/// What stands around one control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormField {
    label: String,
    hint: String,
    error: String,
    required: bool,
    optional: bool,
    bare: bool,
    disabled: bool,
    marked: bool,
    /// The count, and whether it is over its limit.
    counter: Option<(String, bool)>,
}

impl FormField {
    /// `label` stands over the control and names it.
    pub fn new(label: impl Into<String>) -> FormField {
        FormField { label: label.into(), ..FormField::default() }
    }

    /// The label only names the control for a screen reader, for a field whose place says what it is.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// A quiet line under the control.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// What is wrong, in place of the hint; empty when nothing is.
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = error.into();
        self
    }

    /// A star after the label.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// "Optional" beside the label, for a form where most fields are required.
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// A count under the control, at the end: "3 of 5".
    pub fn counter(mut self, words: impl Into<String>) -> Self {
        self.counter = Some((words.into(), false));
        self
    }

    /// `n` of at most `max`, in the danger colour past it.
    pub(crate) fn count(mut self, n: usize, max: usize) -> Self {
        self.counter = Some((format!("{}/{}", super::grouped(n as u64), super::grouped(max as u64)), n > max));
        self
    }

    /// The control takes no input. Its own disabled state is the control's to set.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// The control's name for a screen reader.
    pub fn name(&self) -> &str {
        &self.label
    }

    pub fn is_invalid(&self) -> bool {
        self.marked || !self.error.is_empty()
    }

    /// Looks wrong without saying why: a part of a field that says it.
    pub(crate) fn marked(mut self, on: bool) -> Self {
        self.marked = on;
        self
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    /// The control's description for a screen reader: what stands under it, and that it is required.
    pub fn about(&self) -> String {
        let message = if self.is_invalid() { &self.error } else { &self.hint };
        let count = self.counter.as_ref().map_or("", |(words, _)| words);
        [if self.required { "Required" } else { "" }, message, count].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ")
    }

    /// `control` in this frame. Give it [`FormField::name`], [`FormField::about`] and
    /// [`FormField::is_invalid`] first.
    pub fn around(self, k: &Skin, key: impl Into<String>, control: El) -> El {
        let dim = |e: El| if self.disabled { e.layer_opacity(0.55) } else { e };
        let invalid = self.is_invalid();
        // The row is a paragraph with its mark in it, so a wrapped label keeps the star at its last word.
        let head = (!self.bare).then(|| {
            let label = if self.required { rune::rich(format!("{} *", self.label), vec![rune::Span::new(self.label.len(), self.label.len() + 2).color(k.c.text_weak)]) } else { text(self.label.clone()) };
            let optional = (self.optional && !self.required).then(|| text("Optional").font(small(400.0)).color(k.c.text_weak).pb(1.0));
            dim(row().key("head").w_full().gap(6.0).items_end().a11y_hidden().child(label.key("label").font(ui(500.0)).color(k.c.text_strong).wrap().shrink().min_w(0.0)).children(optional))
        });
        let message = if invalid { &self.error } else { &self.hint };
        let foot = (!message.is_empty() || self.counter.is_some()).then(|| {
            let ink = if invalid { k.c.danger.fg } else { k.c.text_weak };
            let words = text(message.clone()).key(if invalid { "error" } else { "hint" }).font(small(400.0)).color(ink).wrap().grow(1.0).min_w(0.0).transition(rise(k, -3.0));
            // An error is read out as it appears; a hint only with its control.
            let words = if invalid { words.live_region(LiveRegion::Polite) } else { words.a11y_hidden() };
            let count = self.counter.as_ref().map(|(words, over)| text(words.clone()).key("count").font(figures(small(400.0))).color(if *over { k.c.danger.fg } else { k.c.text_weak }).a11y_hidden());
            dim(row().key("foot").w_full().gap(12.0).items_start().child(words).children(count))
        });
        // An error nudges the control once, as it appears.
        let control = col().key("control").w_full().child(control);
        let control = if invalid && k.motion.overlay > 0.0 { control.sequence(Sequence::new(&NUDGE).release()) } else { control };
        col().key(key).w_full().min_w(0.0).gap(6.0).children(head).child(control).children(foot)
    }
}

static NUDGE: [Beat; 4] = [Beat::new(0.0), Beat::new(0.1).translate(-3.0, 0.0), Beat::new(0.2).translate(2.0, 0.0), Beat::new(0.32)];

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use rune::{Cx, el};

    fn view(s: &FormField, _: &mut Cx<FormField>) -> El {
        let f = s.clone();
        let control = el().h(20.0).w_full().role("textbox").label(f.name()).description(f.about()).focusable(true);
        f.around(&skin(), "field", control)
    }

    #[test]
    fn an_error_takes_the_hints_place_and_nothing_below_moves() {
        let mut w = window(FormField::new("Work email").hint("For receipts only").required(), view, |_, _, _| false);
        let height = |w: &super::super::testing::Window<FormField>| w.rt.elements().iter().find(|e| e.label.as_deref() == Some("Work email")).map(|e| e.rect[1]).unwrap();
        let (top, about) = (height(&w), w.rt.state.about());
        assert!(w.drawn().contains(&"Work email *".to_owned()) && about == "Required. For receipts only", "{:?} {about}", w.drawn());
        w.rt.update(|s, _| *s = s.clone().error("This address has no @"));
        w.wait(0.6);
        assert!(w.drawn().contains(&"This address has no @".to_owned()) && !w.drawn().contains(&"For receipts only".to_owned()), "{:?}", w.drawn());
        assert_eq!(height(&w), top);
    }

    #[test]
    fn a_bare_field_is_named_but_draws_no_label() {
        let w = window(FormField::new("Search").bare().counter("3 of 5"), view, |_, _, _| false);
        assert!(w.read().iter().any(|t| t.contains("Search")), "{:?}", w.read());
        assert_eq!(w.drawn().iter().filter(|t| !t.is_empty()).collect::<Vec<_>>(), ["3 of 5"]);
    }
}
