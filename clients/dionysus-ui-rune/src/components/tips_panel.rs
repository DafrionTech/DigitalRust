//! Tips panel: short tips in tiles, each with one action. Taking the action marks its tip as done;
//! only the tiles scroll, the heading with its count and the Close row stay in place.

use super::{Ask, Lens, Style, Weight, card, figures, framed, glyph, icons, line, pop, ring, rise, small, small_button, title_font, ui, wash};
use crate::render::Skin;
use rune::{El, LiveRegion, ScrollSpec, SpanBox, Tx, col, row, text};
use std::ops::Range;
use std::rc::Rc;

/// One tip: what it is about, a sentence, and its action in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub id: String,
    title: String,
    text: String,
    action: String,
    keys: Vec<String>,
    done_label: String,
    primary: bool,
    done: bool,
}

impl Tip {
    pub fn new(id: &str, title: &str, text: &str, action: &str) -> Tip {
        Tip { id: id.into(), title: title.into(), text: text.into(), action: action.into(), keys: Vec::new(), done_label: "Done".into(), primary: false, done: false }
    }

    /// Draws `keys` as a keycap wherever the tip's text says it as a word: `.keys("Ctrl K")`.
    pub fn keys(mut self, keys: &str) -> Self {
        self.keys.push(keys.into());
        self
    }

    /// What stands in the action's place once it was taken: "Enabled". "Done" by default.
    pub fn done_label(mut self, words: &str) -> Self {
        self.done_label = words.into();
        self
    }

    /// The most important tip: its action has the accent's fill. For one tip of a panel.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Where the text names one of the tip's keys, and not only a word that contains it.
    fn keycaps(&self) -> impl Iterator<Item = Range<usize>> {
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let named = self.keys.iter().flat_map(|keys| self.text.match_indices(keys.as_str())).map(|(at, m)| at..at + m.len());
        named.filter(move |r| !word(self.text[..r.start].chars().next_back()) && !word(self.text[r.end..].chars().next()))
    }
}

type Taken<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The tiles scroll once they are taller than this.
const TALLEST: f32 = 420.0;

/// The panel for a list of [`Tip`] the host holds, up to 760 points wide.
pub struct TipsPanel<'a, S> {
    key: String,
    tips: &'a [Tip],
    at: Lens<S, Vec<Tip>>,
    title: String,
    style: Style,
    on_action: Option<Taken<S>>,
    close: Option<(String, Ask<S>)>,
}

impl<'a, S: 'static> TipsPanel<'a, S> {
    pub fn new(key: impl Into<String>, tips: &'a [Tip], at: impl Fn(&mut S) -> &mut Vec<Tip> + 'static) -> Self {
        TipsPanel { key: key.into(), tips, at: Rc::new(at), title: "Tips".into(), style: Style::default(), on_action: None, close: None }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host the id of a tip whose action was taken.
    pub fn on_action(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    /// Shows a button under the tiles that asks the host to close the panel: `words` is "Close", say.
    pub fn on_close(mut self, words: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.close = Some((words.into(), Rc::new(f)));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let count = format!("{}/{} done", self.tips.iter().filter(|t| t.done).count(), self.tips.len());
        let head = row()
            .key("head")
            .w_full()
            .px(16.0)
            .py(if self.style == Style::Clean { 11.0 } else { 8.0 })
            .gap(12.0)
            .center_y()
            .child(text(self.title.clone()).key("title").font(title_font()).color(k.c.text_strong).wrap().grow(1.0).min_w(0.0).role("heading"))
            .child(text(count.clone()).key("count").font(figures(small(400.0))).color(k.c.text_weak).role("status").live_region(LiveRegion::Polite).label(count));
        // Three columns at the panel's full width, two under about 580 points, one under 390.
        let tiles = col().key("tiles").w_full().role("list").auto_fill_columns(180.0).gap(8.0).padding(12.0).children((0..self.tips.len()).map(|i| self.tile(i, k)));
        let body = k.scroll_bar(col().key(format!("{}-tiles", self.key)).w_full().max_h(TALLEST).scroll(ScrollSpec { stick_bottom: false }).child(tiles));
        let mut e = framed(k, self.key.clone(), self.style, head, body).max_w(760.0).role("region").label(self.title.clone());
        if let Some((words, close)) = self.close.clone() {
            let button = small_button(k, &words, None, Weight::Secondary).description(self.title.clone()).on_press_tx(move |s: &mut S, tx| close(s, tx));
            let foot = row().key("foot").w_full().child(button);
            e = match self.style {
                Style::Clean => e.child(line(k).key("foot-line")).child(foot.padding(8.0).justify_end()),
                Style::Tray => e.child(foot.px(8.0).pt(8.0).pb(4.0)),
            };
        }
        e
    }

    fn tile(&self, i: usize, k: &Skin) -> El {
        let t = &self.tips[i];
        // Two tips with one id still get a tile each.
        let again = self.tips[..i].iter().filter(|other| other.id == t.id).count();
        let key = if again == 0 { t.id.clone() } else { format!("{}#{again}", t.id) };
        let cap = SpanBox::new().bg(k.raised).border(k.divider, 1.0).radius(4.0).pad(4.0);
        let words = text(t.text.clone()).key("text").font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere();
        let words = words.span_boxes(t.keycaps().map(|r| (r, cap)));
        // The words that take the action's place take the keyboard's focus too, so Tab goes on from
        // here rather than past the next tip.
        let done_key = format!("{}-{key}-done", self.key);
        let action = if t.done {
            let ink = k.c.success.fg;
            ring(row(), k, k.geometry.focus_offset)
                .key(done_key)
                .focusable(true)
                .tab_index(-1)
                .radius(4.0)
                .pr(4.0)
                .min_h(28.0)
                .gap(6.0)
                .center_y()
                .transition(pop(k))
                .role("status")
                .live_region(LiveRegion::Polite)
                .label(t.done_label.clone())
                .child(glyph(&icons::DONE, 16.0, ink))
                .child(text(t.done_label.clone()).font(ui(500.0)).color(ink).wrap().shrink().min_w(0.0).a11y_hidden())
        } else {
            let (at, told, id) = (self.at.clone(), self.on_action.clone(), t.id.clone());
            // The tip's title goes with its action, so "Turn on" alone is never all a screen reader says.
            small_button(k, &t.action, None, if t.primary { Weight::Primary } else { Weight::Secondary }).description(t.title.clone()).on_press_tx(move |s: &mut S, tx| {
                if let Some(t) = at(s).get_mut(i).filter(|t| t.id == id) {
                    t.done = true;
                    tx.focus_when_shown(done_key.clone(), tx.focus_visible());
                    if let Some(f) = &told {
                        f(s, &id, tx);
                    }
                }
            })
        };
        let e = card(k, key).radius(k.geometry.radius).padding(12.0);
        if t.done { e.fill(wash(k)) } else { e }
            .role("listitem")
            .label(t.title.clone())
            // The stagger stops after twelve tiles, so a long list is all there at once.
            .transition(rise(k, 4.0))
            .enter_delay(if k.motion.overlay > 0.0 { 0.08 + i.min(12) as f32 * 0.05 } else { 0.0 })
            .child(text(t.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere().a11y_hidden())
            .child(col().key("why").w_full().grow(1.0).pt(2.0).pb(12.0).child(words))
            .child(row().key("action").w_full().child(action))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        tips: Vec<Tip>,
        taken: Vec<String>,
        closed: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        TipsPanel::new("tips", &s.tips, |s: &mut Host| &mut s.tips).on_action(|s, id, _| s.taken.push(id.into())).on_close("Close", |s, _| s.closed = true).build(&skin())
    }

    fn open(tips: Vec<Tip>) -> Window<Host> {
        window(Host { tips, taken: Vec::new(), closed: false }, view, |_, _, _| false)
    }

    #[test]
    fn an_action_marks_its_own_tip_even_where_two_share_an_id() {
        let mut w = open(vec![Tip::new("a", "Search", "Press Ctrl K.", "Try it").keys("Ctrl K"), Tip::new("a", "Alerts", "By mail.", "Turn on").done_label("Enabled")]);
        assert!(w.shows("0/2 done") && w.shows("Press Ctrl K."), "{:?}", w.read());
        w.press("Turn on");
        w.wait(0.5);
        assert!(w.shows("1/2 done") && w.shows("Status Enabled") && w.shows("Button Try it") && !w.shows("Turn on"), "{:?}", w.read());
        assert_eq!(w.rt.state.taken, ["a"]);
        assert_eq!(w.rt.state.tips.iter().map(Tip::is_done).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn the_keyboard_takes_an_action_and_closes_the_panel() {
        let mut w = open(vec![Tip::new("a", "Search", "Find anything.", "Try it"), Tip::new("b", "Alerts", "By mail.", "Turn on")]);
        w.tab_to("Try it");
        w.key(Key::Enter);
        w.wait(0.5);
        assert_eq!(w.focused(), "Done", "focus stays with the tip");
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Turn on", "and goes on to the next one");
        w.tab_to("Close");
        w.key(Key::Enter);
        assert!(w.rt.state.closed);
    }

    #[test]
    fn only_the_tiles_scroll() {
        let mut w = open((0..30).map(|i| Tip::new(&format!("t{i}"), &format!("Tip {i}"), "A sentence about it.", &format!("Do {i}"))).collect());
        let close = |w: &Window<Host>| w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Close")).expect("Close").rect;
        let before = close(&w);
        assert!(before[1] < 520.0, "Close stands under the capped list: {before:?}");
        w.tab_to("Do 29");
        w.wait(1.0);
        assert_eq!(close(&w), before);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.taken, ["t29"]);
    }

    #[test]
    fn a_keycap_is_a_word_of_its_own() {
        let t = Tip::new("k", "", "Keep K held, or (Ctrl K). OK?", "").keys("K").keys("Ctrl K");
        assert_eq!(t.keycaps().map(|r| &t.text[r]).collect::<Vec<_>>(), ["K", "K", "Ctrl K"]);
    }

    #[test]
    fn no_tips_is_an_empty_panel_that_still_closes() {
        let mut w = open(Vec::new());
        assert!(w.shows("0/0 done"));
        w.press("Close");
        assert!(w.rt.state.closed);
    }
}
