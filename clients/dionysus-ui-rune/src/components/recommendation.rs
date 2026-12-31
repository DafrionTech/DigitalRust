//! Smart recommendation: one suggestion with its reason, how strong the signal for it is, the
//! alternatives in a menu, and one press to accept it. Accepting can be undone.

use super::icons::icon;
use super::{Lens, Style, Weight, card, chevron, fold, glyph, line, pop, ring, rise, small, small_button, soft, tick, tray, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, LiveRegion, Tx, col, el, row, text};
use rune_kit::{Menu, MenuItem, Placement};
use std::rc::Rc;

/// A large sparkle with a small one beside it.
static SPARK: Icon = Icon {
    name: "affect-SPARK",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M6.5 2.2c.2 0 .36.14.4.33.53 2.6 1.4 3.48 4 4.02a.4.4 0 0 1 0 .79c-2.6.53-3.47 1.4-4 4a.4.4 0 0 1-.8 0c-.53-2.6-1.4-3.47-4-4a.4.4 0 0 1 0-.79c2.6-.54 3.47-1.42 4-4.02a.4.4 0 0 1 .4-.33Z"/><path fill="currentColor" d="M12 9.6c.12 0 .22.08.25.2.28 1.3.72 1.75 2.03 2.03a.25.25 0 0 1 0 .49c-1.31.28-1.75.72-2.03 2.03a.25.25 0 0 1-.5 0c-.28-1.31-.72-1.75-2.03-2.03a.25.25 0 0 1 0-.49c1.31-.28 1.75-.73 2.03-2.03a.25.25 0 0 1 .25-.2Z"/>"#,
};
icon!(SWAP, "1.3", r#"<path d="M5 12.5v-9M2.75 5.75 5 3.5l2.25 2.25M11 3.5v9M8.75 10.25 11 12.5l2.25-2.25"/>"#);
icon!(UNDO, "1.3", r#"<path d="M3.5 6.5h6.25a2.75 2.75 0 0 1 0 5.5H8M5.75 4.25 3.5 6.5l2.25 2.25"/>"#);

/// How much speaks for an option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Signal {
    #[default]
    None,
    Weak,
    Good,
    Strong,
}

impl Signal {
    fn words(self) -> &'static str {
        match self {
            Signal::None => "No signal",
            Signal::Weak => "Weak signal",
            Signal::Good => "Good signal",
            Signal::Strong => "Strong signal",
        }
    }

    /// Three bars, as many lit as the signal is strong.
    fn bars(self, k: &Skin) -> El {
        let (lit, ink) = match self {
            Signal::None => (0, k.c.text_weak),
            Signal::Weak => (1, k.c.warning.fg),
            Signal::Good => (2, k.accent),
            Signal::Strong => (3, k.c.success.fg),
        };
        let off = k.c.text_strong.alpha(0.16);
        row().key("bars").gap(2.0).items_end().a11y_hidden().children([5.0, 8.0, 11.0].into_iter().enumerate().map(|(i, h)| {
            // With no signal the first bar is grey rather than off, so the mark is still seen.
            let fill = if i < lit || (lit == 0 && i == 0) { ink } else { off };
            el().key(format!("bar{i}")).size(3.0, h).radius(1.0).fill(fill)
        }))
    }
}

/// One option: its short name, as the accept button says it, and why.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recommendation {
    pub id: String,
    pub label: String,
    pub reason: String,
    pub signal: Signal,
}

impl Recommendation {
    pub fn new(id: &str, label: &str, reason: &str, signal: Signal) -> Recommendation {
        Recommendation { id: id.into(), label: label.into(), reason: reason.into(), signal }
    }
}

/// The options, which one shows, and whether it was accepted.
#[derive(Clone, Debug, Default)]
pub struct RecommendationState {
    options: Vec<Recommendation>,
    chosen: usize,
    accepted: bool,
    open: bool,
    menu: bool,
}

impl RecommendationState {
    /// The first option is the recommendation, the rest are offered as alternatives.
    pub fn new(options: impl IntoIterator<Item = Recommendation>) -> RecommendationState {
        RecommendationState { options: options.into_iter().collect(), open: true, ..RecommendationState::default() }
    }

    /// Starts with the reason folded away.
    pub fn folded(mut self) -> Self {
        self.open = false;
        self
    }

    /// The option that shows.
    pub fn current(&self) -> Option<&Recommendation> {
        self.options.get(self.chosen)
    }

    pub fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// Shows option `i` and its reason, as picking it from the menu does.
    pub fn choose(&mut self, i: usize) {
        if i < self.options.len() {
            (self.chosen, self.accepted, self.menu, self.open) = (i, false, false, true);
        }
    }

    /// Records `accepted`; the option, when that is news.
    fn answer(&mut self, accepted: bool) -> Option<Recommendation> {
        if self.accepted == accepted {
            return None;
        }
        (self.accepted, self.menu) = (accepted, false);
        self.current().cloned()
    }
}

/// "Incremental sync" to "incremental sync", while "AWS backup" and "S3 sync" keep their capitals.
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase() => a.to_lowercase().chain(s.chars().skip(1)).collect(),
        _ => s.to_owned(),
    }
}

type Told<S> = Rc<dyn Fn(&mut S, &Recommendation, &mut Tx)>;

/// The card for a [`RecommendationState`], up to 440 points wide.
pub struct SmartRecommendation<'a, S> {
    key: String,
    state: &'a RecommendationState,
    at: Lens<S, RecommendationState>,
    title: String,
    style: Style,
    on_accept: Option<Told<S>>,
    on_undo: Option<Told<S>>,
}

impl<'a, S: 'static> SmartRecommendation<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a RecommendationState, at: impl Fn(&mut S) -> &mut RecommendationState + 'static) -> Self {
        SmartRecommendation { key: key.into(), state, at: Rc::new(at), title: "Smart recommendation".into(), style: Style::default(), on_accept: None, on_undo: None }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    /// [`Style::Tray`] keeps the suggestion on the card and moves the signal and the buttons under it.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn on_accept(mut self, f: impl Fn(&mut S, &Recommendation, &mut Tx) + 'static) -> Self {
        self.on_accept = Some(Rc::new(f));
        self
    }

    pub fn on_undo(mut self, f: impl Fn(&mut S, &Recommendation, &mut Tx) + 'static) -> Self {
        self.on_undo = Some(Rc::new(f));
        self
    }

    /// The card, with its open menu in `layer`; nothing at all when there is no option.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let Some(now) = self.state.current() else { return el().key(self.key) };
        let body_key = format!("{}-reason", self.key);
        let at = self.at.clone();
        let radius = k.geometry.card_radius;
        let head = row().key("head").w_full().min_h(44.0).pl(16.0).pr(12.0).gap(8.0).center_y().radius(radius).role("button").label(self.title.clone()).focusable(true).press_on_return();
        let mut head = ring(k.interactive_with(head, wash(k), k.c.text_strong.alpha(0.1)), k, -k.geometry.focus_width)
            .expanded(self.state.open)
            .controls(body_key.clone())
            .on_press(move |s: &mut S| {
                let s = at(s);
                s.open = !s.open;
            })
            .child(glyph(&SPARK, 16.0, k.accent))
            .child(text(self.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).truncate().help_when_truncated(self.title.clone()).a11y_hidden());
        if self.state.chosen > 0 {
            let ink = k.c.info.fg;
            head = head.description("Alternative");
            head = head.child(row().key("alternative").px(6.0).py(2.0).radius(5.0).fill(soft(k, ink)).transition(rise(k, 2.0)).a11y_hidden().child(text("Alternative").font(small(500.0)).color(ink)));
        }
        let head = head.child(el().key("gap").grow(1.0)).child(chevron(k, self.state.open));
        let reason = fold(k, body_key, self.state.open, || {
            let words = text(now.reason.clone()).font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere();
            col().key(format!("option{}", self.state.chosen)).w_full().px(16.0).pb(14.0).transition(rise(k, 2.0)).child(words)
        });
        let foot = self.foot(now, k, layer);
        let whole = match self.style {
            Style::Clean => card(k, self.key.clone()).clip_rounded(radius).child(head).child(reason).child(line(k)).child(foot),
            Style::Tray => tray(k, self.key.clone()).child(card(k, "card").w_full().clip_rounded(radius).child(head).child(reason)).child(foot),
        };
        whole.w_full().max_w(440.0).role("region").label(self.title)
    }

    fn foot(&self, now: &Recommendation, k: &Skin, layer: &mut Vec<El>) -> El {
        let signal = row().key("signal").grow(1.0).min_w(100.0).gap(8.0).center_y().child(now.signal.bars(k)).child(text(now.signal.words()).font(small(400.0)).color(k.c.text_weak));
        // The one button gives way to the other, and the keyboard's focus goes with it.
        let (accept_key, undo_key) = (format!("{}-accept", self.key), format!("{}-undo", self.key));
        let answer = |accepted: bool, told: &Option<Told<S>>, next: String| {
            let (at, told) = (self.at.clone(), told.clone());
            move |s: &mut S, tx: &mut Tx| {
                if let Some(option) = at(s).answer(accepted) {
                    tx.focus_when_shown(next.clone(), tx.focus_visible());
                    if let Some(f) = &told {
                        f(s, &option, tx);
                    }
                }
            }
        };
        let actions = row().key("actions").shrink().min_w(0.0).gap(8.0).center_y();
        let actions = if self.state.accepted {
            let (ink, words) = (k.c.success.fg, format!("{} accepted", now.label));
            let done = row()
                .key("accepted")
                .shrink()
                .min_w(0.0)
                .min_h(28.0)
                .pl(8.0)
                .pr(10.0)
                .py(4.0)
                .gap(6.0)
                .center_y()
                .radius((k.geometry.radius - 2.0).max(4.0))
                .fill(soft(k, ink))
                .transition(pop(k))
                .role("status")
                .live_region(LiveRegion::Polite)
                .label(words.clone())
                .child(tick(k, 16.0, 1.6, ink))
                .child(text(words).font(ui(500.0)).color(ink).wrap().wrap_anywhere().shrink().min_w(0.0).a11y_hidden());
            let undo = small_button(k, "Undo", Some(&UNDO), Weight::Secondary).key(undo_key).description(now.label.clone()).on_press_tx(answer(false, &self.on_undo, accept_key));
            actions.child(done).child(row().key("undo").child(undo))
        } else {
            let accept = small_button(k, &format!("Accept {}", lower_first(&now.label)), None, Weight::Primary).key(accept_key).on_press_tx(answer(true, &self.on_accept, undo_key));
            actions.children((self.state.options.len() > 1).then(|| self.alternatives(k, layer))).child(accept)
        };
        // Where the two do not fit side by side, the buttons go under the signal.
        row().key("foot").w_full().min_h(48.0).pl(16.0).pr(10.0).py(10.0).gaps(8.0, 10.0).flex_wrap().center_y().justify_end().child(signal).child(actions)
    }

    fn alternatives(&self, k: &Skin, layer: &mut Vec<El>) -> El {
        let at = self.at.clone();
        let trigger = small_button(k, "Alternatives", Some(&SWAP), Weight::Secondary).on_press(move |s: &mut S| at(s).menu = true);
        let at = self.at.clone();
        let menu = Menu::new(format!("{}-alternatives", self.key)).label("Alternatives").trigger(trigger).open(self.state.menu);
        let mut menu = menu.placement(Placement::TopEnd).min_width(248.0).on_close(move |s: &mut S| at(s).menu = false);
        for (i, o) in self.state.options.iter().enumerate() {
            let at = self.at.clone();
            let item = MenuItem::new(o.label.clone()).a11y_label(format!("{}, {}", o.label, o.signal.words()));
            let mut item = item.lead(o.signal.bars(k)).checked(i == self.state.chosen).on_select(move |s: &mut S| at(s).choose(i));
            if i == 0 {
                item = item.badge("Recommended");
            }
            menu = menu.item(item);
        }
        let below = layer.len();
        let trigger = menu.build(k, layer);
        // rune-kit's menu is as wide as its longest name; here a long name is cut short instead.
        if let Some(surface) = layer[below..].last_mut() {
            surface.set_max_w(360.0);
        }
        trigger
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        state: RecommendationState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let card = SmartRecommendation::new("sync", &s.state, |s: &mut Host| &mut s.state)
            .on_accept(|s, o, _| s.told.push(format!("accept {}", o.id)))
            .on_undo(|s, o, _| s.told.push(format!("undo {}", o.id)))
            .build(&skin(), &mut layer);
        rune_kit::root(col().w_full().h_full().pt(300.0).child(card), layer)
    }

    fn open(options: Vec<Recommendation>) -> Window<Host> {
        window(Host { state: RecommendationState::new(options), told: Vec::new() }, view, |_, _, _| false)
    }

    fn two() -> Vec<Recommendation> {
        vec![Recommendation::new("inc", "Incremental sync", "Moves only what changed.", Signal::Strong), Recommendation::new("s3", "S3 backup", "Keeps a full copy.", Signal::Weak)]
    }

    #[test]
    fn an_alternative_is_picked_with_the_keyboard() {
        let mut w = open(two());
        w.tab_to("Alternatives");
        w.key(Key::Enter);
        w.wait(0.4);
        assert!(w.shows("S3 backup, Weak signal"), "{:?}", w.read());
        w.key(Key::Down);
        w.key(Key::Enter);
        w.wait(0.6);
        assert!(w.shows("Keeps a full copy.") && w.shows("Weak signal") && w.shows("Alternative") && w.shows("Accept S3 backup"), "{:?}", w.read());
        assert!(!w.shows("Moves only what changed."));
        assert_eq!(w.focused(), "Alternatives", "focus goes back to the menu's button");
        w.key(Key::Enter);
        w.key(Key::Escape);
        w.wait(0.4);
        assert!(!w.shows("S3 backup, Weak signal") && w.shows("Accept S3 backup"), "Escape changes nothing");
    }

    #[test]
    fn accepting_can_be_undone_and_focus_follows() {
        let mut w = open(two());
        w.tab_to("Accept incremental sync");
        w.key(Key::Enter);
        w.wait(0.5);
        assert!(w.shows("Status Incremental sync accepted") && !w.shows("Button Alternatives"), "{:?}", w.read());
        assert_eq!(w.focused(), "Undo");
        w.key(Key::Enter);
        w.wait(0.5);
        assert_eq!(w.focused(), "Accept incremental sync");
        assert_eq!(w.rt.state.told, ["accept inc", "undo inc"]);
        w.press("Accept incremental sync");
        assert!(w.rt.state.state.is_accepted());
    }

    #[test]
    fn folding_leaves_the_signal_and_the_buttons() {
        let mut w = open(two());
        w.press("Smart recommendation");
        w.wait(0.6);
        assert!(!w.shows("Moves only what changed.") && w.shows("Strong signal") && w.shows("Accept incremental sync"), "{:?}", w.read());
    }

    #[test]
    fn one_option_has_no_menu_and_none_draws_nothing() {
        let w = open(two()[..1].to_vec());
        assert!(!w.shows("Alternatives") && w.shows("Accept incremental sync"));
        assert!(open(Vec::new()).drawn().is_empty());
        assert_eq!(["Incremental sync", "AWS backup", "S3 sync", "Élan", "X", ""].map(lower_first), ["incremental sync", "AWS backup", "S3 sync", "élan", "X", ""]);
    }

    #[test]
    fn a_long_name_stays_inside_the_card() {
        let w = open(vec![Recommendation::new("a", "Incremental synchronisation of every site's maintenance history", "Why.", Signal::Good), two()[1].clone()]);
        let b = w.rt.elements().into_iter().find(|e| e.label.as_deref().is_some_and(|l| l.starts_with("Accept"))).expect("the button").rect;
        assert!(b[0] >= 16.0 && b[0] + b[2] <= 440.0 - 8.0, "{b:?}");
    }
}
