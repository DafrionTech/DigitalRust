//! Dialog: a window over the dimmed page with a title and a quiet line, any content, and its
//! actions. Long content scrolls while the title and the actions stay. [`Dialog::confirm`] turns it
//! into an alert that asks to confirm one thing: the focus is on the safe answer, a press outside
//! only nudges it, and the confirm button can wait for work it started.
//!
//! Focus, Escape and the still page behind are Rune's own modal. rune-kit's `Dialog` has a fixed
//! body and no footer, no alert role and no tray, so the panel is drawn here.

use super::{Ask, Busy, Lens, Moment, Style, Weight, card, ease, icon_button, icons::icon, small_button, soft, spinner, tray, ui};
use crate::render::Skin;
use rune::{El, Icon, LiveRegion, ScrollSpec, TextStyle, Transition, Tx, col, el, row, text};
use std::rc::Rc;

icon!(CLOSE, "1.5", r#"<path d="M12 4 4 12M12 12 4 4"/>"#);

/// Whether a dialog is open, and whether it waits for the work its confirm button started.
#[derive(Clone, Debug, Default)]
pub struct DialogState {
    open: bool,
    busy: bool,
    /// How long it has been busy.
    work: Busy,
    /// A press outside that cannot close it makes it swell for a moment.
    nudge: Moment,
    /// The content's height and the height it shows in, as laid out.
    body: [f32; 2],
}

impl DialogState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        *self = DialogState { open: true, ..DialogState::default() };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.set_busy(false);
    }

    /// While busy the dialog cannot be dismissed, and after a second its confirm button turns a
    /// spinner. Set it in the confirm handler to keep the dialog open, then
    /// [`close`](DialogState::close) it when the work is done, or set it back to let the person try
    /// again.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        if !busy {
            self.work.done();
        }
    }

    /// Ends a nudge, and tells when its work is slow.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.busy {
            self.work.start(tx);
        }
        self.nudge.poll(now, tx) | self.work.poll(now, tx)
    }
}

struct Confirm<S> {
    words: String,
    f: Ask<S>,
    danger: bool,
    cancel: String,
    on_cancel: Option<Ask<S>>,
}

/// The dialog for a [`DialogState`]. Put it into the layer mounted over the window.
pub struct Dialog<'a, S> {
    key: String,
    state: &'a DialogState,
    at: Lens<S, DialogState>,
    title: String,
    description: String,
    body: Option<El>,
    foot: Option<El>,
    width: f32,
    outside: bool,
    close: bool,
    sheet: bool,
    style: Style,
    confirm: Option<Confirm<S>>,
}

impl<'a, S: 'static> Dialog<'a, S> {
    /// 480 points wide, or what the window has.
    pub fn new(key: impl Into<String>, state: &'a DialogState, at: impl Fn(&mut S) -> &mut DialogState + 'static, title: impl Into<String>) -> Self {
        Dialog { key: key.into(), state, at: Rc::new(at), title: title.into(), description: String::new(), body: None, foot: None, width: 480.0, outside: true, close: true, sheet: false, style: Style::default(), confirm: None }
    }

    /// A quiet line under the title, read out with it.
    pub fn description(mut self, words: impl Into<String>) -> Self {
        self.description = words.into();
        self
    }

    /// The content. The focus goes to its first control; [`El::autofocus`] picks another.
    pub fn body(mut self, body: El) -> Self {
        self.body = Some(body);
        self
    }

    /// The actions, at the right end.
    pub fn footer(mut self, foot: El) -> Self {
        self.foot = Some(foot);
        self
    }

    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    /// A press outside no longer closes it.
    pub fn stays(mut self) -> Self {
        self.outside = false;
        self
    }

    /// Leaves out the close button in the corner.
    pub fn without_close(mut self) -> Self {
        self.close = false;
        self
    }

    /// Along the bottom edge and as wide as the window, for a narrow one. The host knows the
    /// window's width ([`Cx::size`](rune::Cx)); affectUI turns at 520 points.
    pub fn sheet(mut self, on: bool) -> Self {
        self.sheet = on;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Asks to confirm one thing, 400 points wide: `words` say what happens ("Delete agent"). The
    /// dialog closes after `f`, unless `f` made it busy.
    pub fn confirm(mut self, words: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        (self.width, self.outside, self.close) = (400.0, false, false);
        self.confirm = Some(Confirm { words: words.into(), f: Rc::new(f), danger: false, cancel: "Cancel".into(), on_cancel: None });
        self
    }

    /// After [`confirm`](Dialog::confirm): a red button, for what cannot be undone.
    pub fn danger(mut self) -> Self {
        if let Some(c) = &mut self.confirm {
            c.danger = true;
        }
        self
    }

    /// After [`confirm`](Dialog::confirm): the safe answer's words, and what it does besides closing.
    pub fn cancel(mut self, words: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        if let Some(c) = &mut self.confirm {
            c.cancel = words.into();
            c.on_cancel = Some(Rc::new(f));
        }
        self
    }

    pub fn build(mut self, k: &Skin, layer: &mut Vec<El>) {
        if !self.state.open {
            return;
        }
        let animated = k.motion.overlay > 0.0;
        let fade = |e: El| if animated { e.transition(Transition::opacity()).transition_motion(ease(k, 0.18), ease(k, 0.2)) } else { e.transition(Transition::none()) };
        layer.push(fade(el().key(format!("{}-scrim", self.key)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(k.c.scrim).a11y_hidden()));

        let dismiss: Ask<S> = {
            let (at, told) = (self.at.clone(), self.confirm.as_ref().and_then(|c| c.on_cancel.clone()));
            Rc::new(move |s: &mut S, tx: &mut Tx| {
                if at(s).busy {
                    return;
                }
                at(s).close();
                if let Some(f) = &told {
                    f(s, tx);
                }
            })
        };
        let panel = self.panel(k, &dismiss);
        let (at, outside, on_outside, on_escape) = (self.at.clone(), self.outside, dismiss.clone(), dismiss);
        // The modal is the whole window, so that a press beside the panel is heard here.
        let mut whole = col().key(format!("{}-dialog", self.key)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).role(if self.confirm.is_some() { "alertdialog" } else { "dialog" });
        whole = whole.label(self.title.clone()).description(self.description.clone()).busy(self.state.busy);
        whole = whole.modal_tx(false, move |s: &mut S, tx| on_escape(s, tx)).on_background_press_tx(move |s: &mut S, tx| {
            if outside && !at(s).busy {
                on_outside(s, tx);
            } else {
                at(s).nudge.start(0.12, tx);
            }
        });
        whole = if self.sheet { whole.justify_end().pt(40.0) } else { whole.center().px(16.0).py(24.0) };
        // It leaves as fast as the panel in it.
        whole = if animated { whole.transition(Transition::asymmetric(Transition::identity(), Transition::opacity())).transition_motion(ease(k, 0.0), ease(k, 0.2)) } else { whole.transition(Transition::none()) };
        layer.push(whole.child(panel));
    }

    fn panel(&mut self, k: &Skin, dismiss: &Ask<S>) -> El {
        let on_tray = self.style == Style::Tray;
        let radius = k.geometry.dialog_radius;
        let alert = self.confirm.is_some();
        let head = self.head(k, alert);
        let foot = match &self.confirm {
            Some(c) => Some(self.answers(k, c, dismiss)),
            None => self.foot.take(),
        };
        let has_body = self.body.is_some();
        let body = self.body.take().map(|b| self.scrolling(k, b));
        let has_foot = foot.is_some();
        let foot = foot.map(|f| row().key("foot").w_full().flex_wrap().gap(8.0).center_y().justify_end().child(f));
        let close = self.close.then(|| {
            let (size, f) = (if on_tray { 32.0 } else { 28.0 }, dismiss.clone());
            // Last in the order of Tab and drawn in the corner: the focus opens on the content.
            icon_button(k, &CLOSE, "Close", size).key("close").pin(None, Some(13.0), Some(12.0), None).on_press_tx(move |s: &mut S, tx| f(s, tx))
        });
        let below = if has_body { 0.0 } else { 20.0 };
        let main = col().w_full().shrink().min_h(0.0).child(head.pb(if on_tray || !has_foot { below } else { 0.0 })).children(body);
        let e = if on_tray {
            let main = card(k, "card").w_full().shrink().min_h(0.0).radius(radius - 4.0).child(main);
            tray(k, "panel").fill(k.c.layer_02).radius(radius).child(main).children(foot.map(|f| f.px(4.0).pt(8.0).pb(4.0)))
        } else {
            card(k, "panel").radius(radius).child(main).children(foot.map(|f| f.px(16.0).pt(if !has_body { 20.0 } else if self.more() { 12.0 } else { 0.0 }).pb(16.0)))
        };
        let e = k.elevate(e.children(close).min_h(0.0).shrink(), &k.elevation.overlay).w_full();
        let e = if self.sheet { e.corners([radius, radius, 0.0, 0.0]) } else { e.max_w(self.width) };
        let e = e.scale(if self.state.nudge.shows() { 1.012 } else { 1.0 }).scale_motion(ease(k, 0.12));
        match (k.motion.overlay > 0.0, self.sheet) {
            (false, _) => e.transition(Transition::none()),
            (true, true) => e.transition(Transition::move_edge(rune::Edge::Bottom)).transition_motion(ease(k, 0.32), ease(k, 0.2)),
            (true, false) => e.transition(Transition::asymmetric(Transition::scale(0.97).combined(Transition::offset(0.0, 6.0)), Transition::scale(0.98))).transition_motion(ease(k, 0.24), ease(k, 0.15)),
        }
    }

    fn head(&self, k: &Skin, alert: bool) -> El {
        let title = text(self.title.clone()).key("title").font(TextStyle::new(15.0, 500.0).lh(22.0)).color(k.c.text_strong).wrap().wrap_anywhere().role("heading");
        let words = (!self.description.is_empty()).then(|| text(self.description.clone()).key("description").font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere());
        // The title stops before the close button.
        let e = col().key("head").w_full().gap(4.0).pt(if alert { 20.0 } else { 16.0 }).pl(20.0).pr(if self.close { 52.0 } else { 20.0 });
        e.child(title).children(words)
    }

    /// The content between the title and the actions, scrolling once it is too tall.
    fn scrolling(&self, k: &Skin, body: El) -> El {
        let sized = |i: usize| {
            let at = self.at.clone();
            move |s: &mut S, [_, _, _, h]: [f32; 4], tx: &mut Tx| {
                let held = &mut at(s).body[i];
                if (*held - h).abs() >= 1.0 {
                    *held = h;
                } else {
                    tx.live_only();
                }
            }
        };
        let content = col().key("content").w_full().px(20.0).pt(12.0).pb(20.0).on_layout_tx(sized(0)).child(body);
        let view = col().key("body").w_full().shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(16.0).on_layout_tx(sized(1));
        // A person without a mouse scrolls it with the focus on it, when there is more to see.
        let view = if self.more() { super::ring(view.role("region").label(format!("{}, content", self.title)).focusable(true), k, -k.geometry.focus_width) } else { view };
        k.scroll_bar(view.child(content)).w_full().shrink().min_h(0.0)
    }

    /// Whether the content is taller than its place.
    fn more(&self) -> bool {
        let [content, view] = self.state.body;
        content > view + 1.0
    }

    fn answers(&self, k: &Skin, c: &Confirm<S>, dismiss: &Ask<S>) -> El {
        let (busy, slow) = (self.state.busy, self.state.work.is_slow());
        let (no, at, f) = (dismiss.clone(), self.at.clone(), c.f.clone());
        let cancel = small_button(k, &c.cancel, None, Weight::Secondary).autofocus().opacity(if busy { 0.4 } else { 1.0 }).disabled(busy).on_press_tx(move |s: &mut S, tx| no(s, tx));
        let ink = if c.danger { k.c.danger.fg } else { k.c.text_contrast };
        let ground = if c.danger { soft(k, ink) } else { k.accent };
        let yes = row().key("confirm").min_h(28.0).px(10.0).center().radius((k.geometry.radius - 2.0).max(4.0)).fill(ground).press_scale(if busy { 1.0 } else { 0.97 });
        let yes = super::ring(k.interactive_with(yes, ink.alpha(0.12), ink.alpha(0.2)), k, k.geometry.focus_offset).role("button").label(c.words.clone()).focusable(true).press_on_return().busy(busy).aria_disabled(busy);
        // The words keep the button's width while the spinner turns in their place.
        let yes = yes.child(text(c.words.clone()).font(ui(500.0)).color(ink).opacity(if slow { 0.0 } else { 1.0 }).a11y_hidden()).children(slow.then(|| el().key("busy").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(spinner(k, 14.0, ink))));
        let yes = yes.on_press_tx(move |s: &mut S, tx| {
            if at(s).busy {
                return;
            }
            f(s, tx);
            let d = at(s);
            if !d.busy {
                d.close();
            }
        });
        let waits = slow.then(|| el().key("says").size(0.0, 0.0).role("status").live_region(LiveRegion::Polite).label("Working"));
        row().gap(8.0).child(cancel).child(yes).children(waits)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        plain: DialogState,
        alert: DialogState,
        slow: bool,
        lines: usize,
        said: Vec<&'static str>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let page = col().child(small_button(k, "Open", None, Weight::Secondary).on_press(|s: &mut Host| s.plain.open())).child(small_button(k, "Delete", None, Weight::Secondary).on_press(|s: &mut Host| s.alert.open()));
        let lines = col().child(small_button(k, "Inside", None, Weight::Secondary)).children((0..s.lines).map(|i| text(format!("Line {i}")).key(format!("l{i}"))));
        Dialog::new("d", &s.plain, |s: &mut Host| &mut s.plain, "Rename the pump").body(lines).footer(small_button(k, "Save", None, Weight::Primary).on_press(|s: &mut Host| s.plain.close())).build(k, &mut layer);
        Dialog::new("a", &s.alert, |s: &mut Host| &mut s.alert, "Delete the agent?")
            .confirm("Delete agent", |s, _| {
                s.said.push("yes");
                let slow = s.slow;
                s.alert.set_busy(slow);
            })
            .danger()
            .cancel("Keep it", |s, _| s.said.push("no"))
            .build(k, &mut layer);
        rune_kit::root(page, layer)
    }

    fn open(host: Host, button: &str) -> Window<Host> {
        let mut w = window(host, view, |s, now, tx| s.plain.poll(now, tx) | s.alert.poll(now, tx));
        w.tab_to(button);
        w.key(Key::Enter);
        w.wait(0.5);
        w
    }

    fn outside(w: &mut Window<Host>) {
        w.rt.pointer_move(10.0, 690.0);
        w.rt.pointer_down(10.0, 690.0);
        w.rt.pointer_up(10.0, 690.0);
        w.rt.frame(0.0);
    }

    #[test]
    fn the_focus_goes_to_the_content_stays_inside_and_comes_back() {
        let mut w = open(Host::default(), "Open");
        assert_eq!(w.focused(), "Inside");
        let mut order = Vec::new();
        for _ in 0..4 {
            w.key(Key::Tab);
            order.push(w.focused());
        }
        assert_eq!(order, ["Save", "Close", "Inside", "Save"]);
        w.key(Key::Escape);
        w.wait(0.5);
        assert!(!w.rt.state.plain.is_open() && !w.shows("Rename the pump"), "{:?}", w.read());
        assert_eq!(w.focused(), "Open");
    }

    #[test]
    fn a_press_outside_closes_a_dialog_and_only_nudges_an_alert() {
        let mut w = open(Host::default(), "Open");
        w.press("Inside");
        assert!(w.rt.state.plain.is_open());
        outside(&mut w);
        assert!(!w.rt.state.plain.is_open());
        let mut w = open(Host::default(), "Delete");
        assert_eq!(w.focused(), "Keep it", "the safe answer has the focus");
        outside(&mut w);
        assert!(w.rt.state.alert.is_open() && w.rt.state.alert.nudge.shows());
        w.wait(0.5);
        assert!(!w.rt.state.alert.nudge.shows());
        w.key(Key::Escape);
        assert_eq!((w.rt.state.alert.is_open(), w.rt.state.said.as_slice()), (false, ["no"].as_slice()));
    }

    #[test]
    fn a_busy_alert_waits_and_answers_once() {
        let mut w = open(Host { slow: true, ..Host::default() }, "Delete");
        let turns = |w: &Window<Host>| w.rt.elements().iter().any(|e| e.key.as_deref() == Some("spinner"));
        w.press("Delete agent");
        w.wait(0.2);
        assert!(!turns(&w));
        w.wait(1.0);
        assert!(turns(&w), "it says it is busy after a second");
        w.press("Delete agent");
        w.press("Keep it");
        w.key(Key::Escape);
        outside(&mut w);
        assert!(w.rt.state.alert.is_open());
        assert_eq!(w.rt.state.said, ["yes"]);
        w.rt.update(|s, _| s.alert.close());
        w.wait(0.5);
        assert!(!w.shows("Delete the agent?"));
    }

    #[test]
    fn long_content_scrolls_and_the_actions_stay() {
        let mut w = open(Host { lines: 80, ..Host::default() }, "Open");
        w.wait(0.2);
        let save = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Save")).unwrap().rect;
        assert!(save[1] + save[3] < 700.0, "{save:?}");
        w.tab_to("Rename the pump, content");
    }
}
