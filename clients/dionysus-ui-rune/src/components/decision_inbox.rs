//! Decision inbox: open decisions with two quick answers each. Answering one confirms it for a
//! moment, then folds it away, opens the next folded one and counts down.

use super::{Lens, Moment, Style, Weight, fold, framed, glide, glyph, grouped, icons, line, pop, rise, small_button, soft, ui, wash};
use crate::render::Skin;
use rune::{El, LiveRegion, Tx, col, row, text};
use std::rc::Rc;

/// Which of a decision's two answers was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Primary,
    Secondary,
}

/// One decision: what is asked, and its two answers in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub id: String,
    pub title: String,
    /// Context under the title; may be empty.
    pub detail: String,
    /// The main answer.
    pub primary: String,
    /// The other answer.
    pub secondary: String,
}

impl Decision {
    pub fn new(id: &str, title: &str, detail: &str, primary: &str, secondary: &str) -> Decision {
        Decision { id: id.into(), title: title.into(), detail: detail.into(), primary: primary.into(), secondary: secondary.into() }
    }
}

/// Where a decision stands in the inbox.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    /// One muted line that opens on a press.
    Folded,
    Open,
    /// Its answer shows for a moment.
    Answered(Answer, Moment),
}

/// How long an answer shows before its decision folds away, in seconds.
const CONFIRM: f64 = 1.1;

/// The decisions that wait, and where each stands. The host adds with [`DecisionInboxState::push`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecisionInboxState {
    rows: Vec<(Decision, Stage)>,
}

impl DecisionInboxState {
    pub const EMPTY: DecisionInboxState = DecisionInboxState { rows: Vec::new() };

    pub fn new(decisions: impl IntoIterator<Item = Decision>) -> DecisionInboxState {
        DecisionInboxState { rows: decisions.into_iter().map(|d| (d, Stage::Open)).collect() }
    }

    pub fn push(&mut self, d: Decision) {
        self.rows.push((d, Stage::Open));
    }

    /// Folds decision `id` to one line, if it still waits.
    pub fn fold(&mut self, id: &str) {
        if let Some((_, stage @ Stage::Open)) = self.rows.iter_mut().find(|(d, _)| d.id == id) {
            *stage = Stage::Folded;
        }
    }

    /// Decisions still without an answer.
    pub fn waiting(&self) -> usize {
        self.rows.iter().filter(|(_, s)| !matches!(s, Stage::Answered(..))).count()
    }

    fn open(&mut self, id: &str) {
        if let Some((_, stage @ Stage::Folded)) = self.rows.iter_mut().find(|(d, _)| d.id == id) {
            *stage = Stage::Open;
        }
    }

    /// Records `answer`; the decision, when it still waited.
    fn answer(&mut self, id: &str, answer: Answer, tx: &mut Tx) -> Option<Decision> {
        let (d, stage) = self.rows.iter_mut().find(|(d, s)| d.id == id && !matches!(s, Stage::Answered(..)))?;
        let mut shown = Moment::default();
        shown.start(CONFIRM, tx);
        *stage = Stage::Answered(answer, shown);
        Some(d.clone())
    }

    /// Folds away the decisions whose answer has shown long enough.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let before = self.rows.len();
        self.rows.retain_mut(|(_, s)| match s {
            Stage::Answered(_, shown) => !shown.poll(now, tx),
            _ => true,
        });
        let gone = before - self.rows.len();
        for _ in 0..gone {
            if let Some((_, s)) = self.rows.iter_mut().find(|(_, s)| *s == Stage::Folded) {
                *s = Stage::Open;
            }
        }
        if gone > 0 {
            // A change made in a poll lands at once unless it asks to be animated.
            tx.animated();
        }
        gone > 0
    }
}

type Decided<S> = Rc<dyn Fn(&mut S, &Decision, Answer, &mut Tx)>;

/// The inbox, up to 440 points wide.
pub struct DecisionInbox<'a, S> {
    key: String,
    state: &'a DecisionInboxState,
    at: Lens<S, DecisionInboxState>,
    style: Style,
    on_decide: Option<Decided<S>>,
}

impl<'a, S: 'static> DecisionInbox<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a DecisionInboxState, at: impl Fn(&mut S) -> &mut DecisionInboxState + 'static) -> Self {
        DecisionInbox { key: key.into(), state, at: Rc::new(at), style: Style::default(), on_decide: None }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host each answer, as it is given.
    pub fn on_decide(mut self, f: impl Fn(&mut S, &Decision, Answer, &mut Tx) + 'static) -> Self {
        self.on_decide = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let waiting = self.state.waiting();
        let (mark, ink, words) = match waiting {
            0 => (&icons::DONE, k.c.success.fg, "All caught up".to_owned()),
            1 => (&icons::ALERT, k.c.warning.fg, "1 needs your input".to_owned()),
            n => (&icons::ALERT, k.c.warning.fg, format!("{} need your input", grouped(n as u64))),
        };
        let head = row()
            .key("head")
            .w_full()
            .h(if self.style == Style::Clean { 44.0 } else { 38.0 })
            .px(16.0)
            .gap(8.0)
            .center_y()
            .role("status")
            .live_region(LiveRegion::Polite)
            .label(words.clone())
            .child(glyph(mark, 16.0, ink).key(if waiting == 0 { "done" } else { "alert" }).transition(pop(k)))
            .child(text(words.clone()).key(words).font(ui(500.0)).color(k.c.text_strong).transition(rise(k, 3.0)).a11y_hidden());
        let mut body = col().key("rows").w_full().motion(glide(k));
        for (i, (d, stage)) in self.state.rows.iter().enumerate() {
            let item = col().key(d.id.clone()).w_full().clip_soft(0.0).motion(glide(k)).transition(rise(k, 0.0));
            body = body.child(item.children((i > 0).then(|| line(k))).child(self.decision(d, stage, k)));
        }
        if waiting == 0 {
            body = body.child(row().key("empty").w_full().px(16.0).py(14.0).transition(rise(k, 3.0)).child(text("Nothing waiting on you. New decisions show up here.").font(ui(400.0)).color(k.c.text_weak).wrap()));
        }
        framed(k, self.key, self.style, head, body).max_w(440.0).motion(glide(k))
    }

    fn decision(&self, d: &Decision, stage: &Stage, k: &Skin) -> El {
        let open = *stage != Stage::Folded;
        let title = text(d.title.clone()).key("title").font(ui(if open { 500.0 } else { 400.0 })).color(if open { k.c.text_strong } else { k.c.text_weak });
        if !open {
            let (at, id) = (self.at.clone(), d.id.clone());
            let e = row().key("folded").w_full().px(16.0).py(14.0).role("button").expanded(false).label(d.title.clone()).focusable(true).press_on_return();
            let e = super::ring(k.interactive_with(e, wash(k), k.c.text_strong.alpha(0.1)), k, -k.geometry.focus_width);
            return e.on_press(move |s: &mut S| at(s).open(&id)).child(title.truncate().a11y_hidden());
        }
        let actions = match stage {
            Stage::Answered(answer, _) => {
                let words = if *answer == Answer::Primary { &d.primary } else { &d.secondary };
                let ink = k.c.success.fg;
                // It takes the keyboard's focus from the button it replaces, so a second Return does not
                // answer the next decision.
                row().key(self.answer_key(&d.id)).focusable(true).tab_index(-1).no_focus_ring().min_h(28.0).pl(8.0).pr(10.0).py(4.0).gap(6.0).center_y().radius((k.geometry.radius - 2.0).max(4.0)).fill(soft(k, ink)).transition(rise(k, 3.0)).role("status").live_region(LiveRegion::Polite).label(words.clone()).child(glyph(&icons::DONE, 16.0, ink)).child(text(words.clone()).font(ui(500.0)).color(ink).a11y_hidden())
            }
            _ => row().key("answers").flex_wrap().gap(8.0).child(self.button(d, Answer::Primary, k)).child(self.button(d, Answer::Secondary, k)),
        };
        let detail = (!d.detail.is_empty()).then(|| text(d.detail.clone()).key("detail").font(ui(400.0)).color(k.c.text_weak).wrap());
        col()
            .key("decision")
            .w_full()
            .role("group")
            .label(d.title.clone())
            .px(16.0)
            .pt(14.0)
            .pb(16.0)
            .child(title.wrap())
            .child(fold(k, "body", true, || col().w_full().gap(12.0).children(detail).child(row().child(actions))))
    }

    fn answer_key(&self, id: &str) -> String {
        format!("{}-{id}-answer", self.key)
    }

    fn button(&self, d: &Decision, answer: Answer, k: &Skin) -> El {
        let (words, weight) = match answer {
            Answer::Primary => (&d.primary, Weight::Primary),
            Answer::Secondary => (&d.secondary, Weight::Secondary),
        };
        let (at, id, told, shown) = (self.at.clone(), d.id.clone(), self.on_decide.clone(), self.answer_key(&d.id));
        // The question goes with the answer, so "Renew" alone is never all a screen reader says.
        small_button(k, words, None, weight).description(d.title.clone()).on_press_tx(move |s: &mut S, tx| {
            let Some(d) = at(s).answer(&id, answer, tx) else { return };
            tx.focus_when_shown(shown.clone(), tx.focus_visible());
            if let Some(f) = &told {
                f(s, &d, answer, tx);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        inbox: DecisionInboxState,
        told: Vec<(String, Answer)>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        DecisionInbox::new("inbox", &s.inbox, |s: &mut Host| &mut s.inbox).on_decide(|s, d, a, _| s.told.push((d.id.clone(), a))).build(&skin())
    }

    fn open() -> Window<Host> {
        let mut inbox = DecisionInboxState::new([
            Decision::new("roll", "Roll out the new onboarding?", "Test won with +8% activation", "Roll out", "Keep testing"),
            Decision::new("renew", "Renew the drawing tool for the design team?", "12 seats", "Renew", "Change seats"),
            Decision::new("access", "Give Lea access to billing?", "", "Allow", "Deny"),
        ]);
        inbox.fold("access");
        window(Host { inbox, told: Vec::new() }, view, |s, now, tx| s.inbox.poll(now, tx))
    }

    #[test]
    fn an_answer_shows_then_its_decision_folds_away() {
        let mut w = open();
        assert!(w.shows("3 need your input") && !w.shows("Allow"), "{:?}", w.read());
        w.press("Roll out");
        assert_eq!(w.rt.state.told, [("roll".to_owned(), Answer::Primary)]);
        assert!(w.shows("2 need your input") && w.shows("Roll out"), "the answer stays for a moment: {:?}", w.read());
        assert!(!w.shows("Keep testing"), "it cannot be answered twice");
        w.wait(2.0);
        assert!(!w.shows("Roll out the new onboarding?"));
        assert!(w.shows("Allow"), "the next folded decision opens");
    }

    #[test]
    fn the_keyboard_answers_everything() {
        let mut w = open();
        w.tab_to("Give Lea access to billing?");
        w.key(Key::Enter);
        for name in ["Keep testing", "Change seats", "Deny"] {
            w.tab_to(name);
            w.key(Key::Enter);
        }
        assert_eq!(w.rt.state.told.iter().map(|(id, a)| (id.as_str(), *a)).collect::<Vec<_>>(), [("roll", Answer::Secondary), ("renew", Answer::Secondary), ("access", Answer::Secondary)]);
        w.wait(2.0);
        assert!(w.shows("All caught up") && w.shows("Nothing waiting on you"), "{:?}", w.read());
    }

    #[test]
    fn a_second_return_does_not_answer_the_next_decision() {
        let mut w = open();
        w.tab_to("Roll out");
        w.key(Key::Enter);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.told.len(), 1, "{:?}", w.rt.state.told);
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Renew", "Tab goes on from the answer");
    }
}
