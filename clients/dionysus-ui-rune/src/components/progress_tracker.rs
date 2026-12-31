//! Progress tracker: a checklist under its progress bar. Ticking a step fills its ring, draws the
//! tick and strikes the words through; the count rolls and the bar grows with a light passing over
//! it. For a tour it can tick the steps by itself, until a person touches it.

use super::{Ask, Lens, Style, card, ease, figures, glyph, pop, pressable, rise, small, tick, title_font, ui, wash};
use crate::render::Skin;
use dionysus_theme::Appearance;
use rune::{AnimExt, Easing, El, Icon, LoopSpec, Spring, Tx, col, el, row, text};
use rune_kit::{Progress, ProgressMetrics, RollingText};
use std::rc::Rc;

/// One step of the checklist.
#[derive(Clone, Debug)]
pub struct ProgressStep {
    pub id: String,
    pub label: String,
    pub done: bool,
    /// Done from the start, so a tour that starts over leaves it done.
    from_start: bool,
    icon: Option<&'static Icon>,
}

impl ProgressStep {
    pub fn new(id: &str, label: &str) -> ProgressStep {
        ProgressStep { id: id.into(), label: label.into(), done: false, from_start: false, icon: None }
    }

    /// Already done.
    pub fn done(mut self) -> Self {
        (self.done, self.from_start) = (true, true);
        self
    }

    /// A small icon at the step's end, such as the place it belongs to.
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The steps, which the host may add to and take from, and the tour that ticks them.
#[derive(Clone, Debug, Default)]
pub struct ProgressTrackerState {
    pub steps: Vec<ProgressStep>,
    /// Seconds between two steps of the tour; `None` when none runs.
    tour: Option<f64>,
    next: Option<f64>,
}

impl ProgressTrackerState {
    pub fn new(steps: impl IntoIterator<Item = ProgressStep>) -> ProgressTrackerState {
        ProgressTrackerState { steps: steps.into_iter().collect(), ..ProgressTrackerState::default() }
    }

    /// Ticks the open steps one after another, `seconds` apart, then starts over; it ends as soon
    /// as a person presses anything in the tracker.
    pub fn touring(mut self, seconds: f64) -> Self {
        self.tour = Some(seconds.max(0.2));
        self
    }

    /// Steps done.
    pub fn count(&self) -> usize {
        self.steps.iter().filter(|s| s.done).count()
    }

    fn stop(&mut self) {
        (self.tour, self.next) = (None, None);
    }

    /// Moves the tour on; `true` when it ticked a step or started over.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(every) = self.tour else { return false };
        if self.steps.is_empty() {
            return false;
        }
        // The finished list stays twice as long before it starts over.
        let wait = |s: &Self| if s.count() == s.steps.len() { every * 2.0 } else { every };
        let due = *self.next.get_or_insert(now + wait(self));
        if now < due {
            tx.wake_at(due);
            return false;
        }
        match self.steps.iter_mut().find(|s| !s.done) {
            Some(step) => step.done = true,
            None => self.steps.iter_mut().for_each(|s| s.done = s.from_start),
        }
        let next = now + wait(self);
        self.next = Some(next);
        tx.wake_at(next);
        // No input caused this change, so ask for its motion.
        tx.animated();
        true
    }
}

type Changed<S> = Rc<dyn Fn(&mut S, &str, bool, &mut Tx)>;

/// The card for a [`ProgressTrackerState`], up to 340 points wide.
pub struct ProgressTracker<'a, S> {
    key: String,
    state: &'a ProgressTrackerState,
    at: Lens<S, ProgressTrackerState>,
    title: String,
    style: Style,
    on_change: Option<Changed<S>>,
}

impl<'a, S: 'static> ProgressTracker<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a ProgressTrackerState, at: impl Fn(&mut S) -> &mut ProgressTrackerState + 'static) -> Self {
        ProgressTracker { key: key.into(), state, at: Rc::new(at), title: "Getting started".into(), style: Style::default(), on_change: None }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    /// [`Style::Tray`] is roomier: a thicker bar, larger rings, and marks in the text's ink.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host a step's id and whether it is done now, as a person presses it.
    pub fn on_change(mut self, f: impl Fn(&mut S, &str, bool, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let roomy = self.style == Style::Tray;
        let (count, total) = (self.state.count(), self.state.steps.len());
        let digits = figures(small(500.0));
        let number = row()
            .key("count")
            .a11y_hidden()
            .child(RollingText::new(format!("{}-count", self.key), count.to_string()).value(count as f64).font(digits).color(k.c.text_strong).build(k))
            .child(text(format!("/{total}")).font(digits).color(k.c.text_weak));
        let title = text(self.title.clone()).key("title").font(title_font()).color(k.c.text_strong).truncate().help_when_truncated(self.title.clone()).role("heading");
        let head = row().key("head").w_full().px(10.0).gap(12.0).center_y().justify_between().child(title).child(number);
        let steps = self.state.steps.iter().enumerate().map(|(i, s)| self.step(i, s, k));
        let stop = |at: &Lens<S, ProgressTrackerState>| -> Ask<S> {
            let at = at.clone();
            Rc::new(move |s, _| at(s).stop())
        };
        let (pressed, typed) = (stop(&self.at), stop(&self.at));
        let mut e = card(k, self.key.clone())
            .w_full()
            .max_w(if roomy { 360.0 } else { 340.0 })
            .px(if roomy { 10.0 } else { 6.0 })
            .pt(if roomy { 20.0 } else { 14.0 })
            .pb(if roomy { 12.0 } else { 6.0 })
            .role("group")
            .label(self.title.clone());
        if self.state.tour.is_some() {
            // Observers only: the press and the key still do what they do.
            e = e
                .on_any_press(move |s: &mut S, _, p, tx| {
                    if (0.0..=p.w).contains(&p.x) && (0.0..=p.h).contains(&p.y) {
                        pressed(s, tx);
                    }
                })
                .on_key_preview(move |s: &mut S, _, tx| {
                    typed(s, tx);
                    false
                });
        }
        e.child(head).child(self.bar(count, total, k)).child(col().key("steps").w_full().role("list").gap(if roomy { 2.0 } else { 0.0 }).children(steps))
    }

    fn bar(&self, count: usize, total: usize, k: &Skin) -> El {
        let roomy = self.style == Style::Tray;
        let share = if total == 0 { 0.0 } else { count as f32 / total as f32 };
        let height = if roomy { 8.0 } else { 4.0 };
        let mut kit = k.kit.clone();
        kit.metrics.progress = Some(ProgressMetrics { height, border_width: 0.0, fill_radius: height / 2.0 });
        (kit.c.border_active, kit.c.surface_base) = (if roomy { k.c.text_strong } else { k.accent }, k.c.text_strong.alpha(0.1));
        let bar = Progress::new(Some(share)).build(&kit).label(self.title.clone()).range_value(count as f64, 0.0, total as f64).a11y_value(format!("{count} of {total} done"));
        let bar = bar.motion(if k.motion.overlay > 0.0 { Spring::new(0.8, 0.0) } else { Spring::NONE });
        // A light crosses the bar once as the count changes: a new key replays it. A bar in the
        // text's ink gets a fainter one, which on a dark ground is a shade.
        let shine = (count > 0 && k.motion.overlay > 0.0).then(|| {
            let (lit, most) = if roomy { (k.surface, 0.3) } else if k.look.appearance == Appearance::Dark { (k.c.text_strong, 0.8) } else { (k.surface, 0.8) };
            let light = el()
                .key("light")
                .w_full()
                .h_full()
                .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.3, lit.alpha(0.0)), (0.5, lit.alpha(most)), (0.7, lit.alpha(0.0))])
                .looping(LoopSpec::slide(1.4, [-1.0, 0.0], [1.0, 0.0]).easing(Easing::EASE_OUT))
                .loop_times(1);
            el().key(format!("shine{count}")).absolute(0.0, 0.0).w_frac(share).h(height).clip_soft(0.0).a11y_hidden().child(light)
        });
        col().key("bar").self_stretch().mx(10.0).mt(if roomy { 14.0 } else { 10.0 }).mb(if roomy { 10.0 } else { 8.0 }).child(bar).children(shine)
    }

    fn step(&self, i: usize, s: &ProgressStep, k: &Skin) -> El {
        let roomy = self.style == Style::Tray;
        let (size, full, ink) = if roomy { (20.0, k.c.text_strong, k.surface) } else { (16.0, k.accent, k.c.text_contrast) };
        let ring = el().key("ring").size(size, size).radius(size / 2.0).border(if roomy { 1.5 } else { 1.0 }, k.c.border_strong);
        let ring = ring.children(s.done.then(|| el().key("full").absolute(0.0, 0.0).size(size, size).center().radius(size / 2.0).fill(full).transition(pop(k)).child(tick(k, size * 0.8, 1.7, ink))));
        let words = text(s.label.clone()).key("label").font(ui(400.0)).color(if s.done { k.c.text_weak } else { k.c.text_strong }).truncate().help_when_truncated(s.label.clone());
        // The line follows the tick across the words, and leaves faster than it came.
        let line = match (k.motion.control > 0.0, s.done) {
            (true, true) => ease(k, 0.62).delay(0.22),
            _ => ease(k, 0.38),
        };
        let line = el().key("strike").absolute(0.0, 10.5).h(1.0).w_frac(if s.done { 1.0 } else { 0.0 }).fill(k.c.text_weak.alpha(0.6)).frame_motion(line);
        let (at, id, told) = (self.at.clone(), s.id.clone(), self.on_change.clone());
        let e = row().key("step").w_full().gap(if roomy { 12.0 } else { 10.0 }).px(10.0).py(if roomy { 8.0 } else { 6.0 }).center_y().radius((k.geometry.radius * 0.6).round());
        let e = super::ring(pressable(e, k, s.label.clone()), k, -k.geometry.focus_width).hover(wash(k)).role("checkbox").checked(s.done);
        let e = e.on_press_tx(move |host: &mut S, tx| {
            // A press through a screen reader reaches neither observer of the card.
            at(host).stop();
            let Some(step) = at(host).steps.iter_mut().find(|s| s.id == id) else { return };
            step.done = !step.done;
            let done = step.done;
            if let Some(f) = &told {
                f(host, &id, done, tx);
            }
        });
        let e = e
            .child(ring.a11y_hidden())
            .child(row().key("words").grow(1.0).min_w(0.0).min_h(20.0).a11y_hidden().child(row().key("line").shrink().min_w(0.0).child(words).child(line)))
            .children(s.icon.map(|i| glyph(i, 16.0, k.c.text_weak).opacity(if s.done { 0.45 } else { 1.0 }).opacity_motion(ease(k, 0.3))));
        // The stagger stops after twelve rows, so a long list is all there at once.
        let delay = if k.motion.overlay > 0.0 { 0.18 + i.min(12) as f32 * 0.09 } else { 0.0 };
        row().key(s.id.clone()).w_full().role("listitem").transition(rise(k, 8.0)).enter_delay(delay).child(e)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        tracker: ProgressTrackerState,
        told: Vec<(String, bool)>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        ProgressTracker::new("tracker", &s.tracker, |s: &mut Host| &mut s.tracker).on_change(|s, id, done, _| s.told.push((id.into(), done))).build(&skin())
    }

    fn open(tracker: ProgressTrackerState) -> Window<Host> {
        window(Host { tracker, told: Vec::new() }, view, |s, now, tx| s.tracker.poll(now, tx))
    }

    /// How the bar reads: "1 of 3 done".
    fn bar(w: &Window<Host>) -> String {
        w.rt.accessibility_tree().nodes.iter().find(|(_, n)| format!("{:?}", n.role()) == "ProgressIndicator").and_then(|(_, n)| n.value().map(str::to_owned)).expect("the bar")
    }

    fn three() -> ProgressTrackerState {
        ProgressTrackerState::new([ProgressStep::new("site", "Add a site").done(), ProgressStep::new("pump", "Connect a pump"), ProgressStep::new("team", "Invite the team")])
    }

    #[test]
    fn pointer_and_keyboard_tick_and_untick() {
        let mut w = open(three());
        assert_eq!(bar(&w), "1 of 3 done");
        w.press("Connect a pump");
        assert_eq!(bar(&w), "2 of 3 done");
        w.tab_to("Add a site");
        w.key(Key::Text(" ".into()));
        w.key(Key::Tab);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.told, [("pump".to_owned(), true), ("site".to_owned(), false), ("pump".to_owned(), false)]);
        assert_eq!(bar(&w), "0 of 3 done");
    }

    #[test]
    fn a_tour_ticks_every_step_then_starts_over() {
        let mut w = open(three().touring(1.0));
        w.wait(2.1);
        assert_eq!(w.rt.state.tracker.count(), 3);
        w.wait(1.5);
        assert_eq!(w.rt.state.tracker.count(), 3, "the finished list stays twice as long");
        w.wait(0.6);
        assert_eq!(w.rt.state.tracker.count(), 1, "what was done from the start stays done");
        assert!(w.rt.state.told.is_empty(), "the tour is no answer of a person's");
    }

    #[test]
    fn a_touch_ends_the_tour() {
        for by_key in [false, true] {
            let mut w = open(three().touring(1.0));
            w.wait(0.5);
            if by_key {
                w.tab_to("Invite the team");
                w.key(Key::Enter);
            } else {
                w.press("Invite the team");
            }
            w.wait(3.0);
            assert_eq!(w.rt.state.tracker.count(), 2, "only the person's own tick was added");
        }
    }

    #[test]
    fn a_step_added_later_counts_and_an_empty_list_is_no_error() {
        let mut w = open(ProgressTrackerState::default().touring(1.0));
        w.wait(1.5);
        assert_eq!(bar(&w), "0 of 0 done");
        w.rt.update(|s, _| s.tracker.steps.push(ProgressStep::new("late", "").done()));
        w.wait(0.1);
        assert_eq!(bar(&w), "1 of 1 done");
        let row = w.rt.elements().into_iter().find(|e| e.key.as_deref().is_some_and(|k| k.ends_with("step"))).expect("the row").rect;
        assert!(row[3] >= 30.0, "an empty label keeps the row's height");
    }
}
