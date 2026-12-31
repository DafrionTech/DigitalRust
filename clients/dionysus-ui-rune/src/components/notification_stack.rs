//! Notification stack: notices one behind another. Only the front one can be read; up to two more
//! show their edge under it. Dismissing the front one slides it away and the next one comes up.

use super::icons::icon;
use super::{Lens, Style, Weight, card, ease, glyph, icon_button, small_button, title_font, ui, wash};
use crate::render::Skin;
use rune::{El, Icon, LineCap, Shape, Transition, Tx, canvas, col, el, row, text};
use std::rc::Rc;

icon!(CLOSE, r#"<path d="m4 4 8 8M12 4l-8 8"/>"#);
icon!(LEAVE, r#"<path d="M5 11 11 5M6 5h5v5"/>"#);

/// Quiet line art in a notice's top right corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeArt {
    #[default]
    Orbit,
    Grid,
    Rays,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Press(String),
    Link { words: String, url: String },
}

/// One notice.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: String,
    title: String,
    text: String,
    badge: String,
    action: Option<Action>,
    art: NoticeArt,
}

impl Notice {
    pub fn new(id: &str, title: &str, text: &str) -> Notice {
        Notice { id: id.into(), title: title.into(), text: text.into(), badge: String::new(), action: None, art: NoticeArt::default() }
    }

    /// A small label over the title: "Notice".
    pub fn badge(mut self, words: &str) -> Self {
        self.badge = words.into();
        self
    }

    /// A button under the text, answered by [`NotificationStack::on_action`].
    pub fn action(mut self, words: &str) -> Self {
        self.action = Some(Action::Press(words.into()));
        self
    }

    /// A button under the text that opens `url` in the browser.
    pub fn link(mut self, words: &str, url: &str) -> Self {
        self.action = Some(Action::Link { words: words.into(), url: url.into() });
        self
    }

    pub fn art(mut self, art: NoticeArt) -> Self {
        self.art = art;
        self
    }
}

/// How far each card behind shows under the one before it, in points.
const PEEK: f32 = 12.0;
/// Cards behind the front one that show.
const BEHIND: usize = 2;

type Told<S> = Rc<dyn Fn(&mut S, &Notice, &mut Tx)>;

/// The stack for a list of [`Notice`] the host holds, the first in front, up to 380 points wide. A
/// dismissed notice leaves the list, so what the host adds later simply joins at the back.
pub struct NotificationStack<'a, S> {
    key: String,
    notices: &'a [Notice],
    at: Lens<S, Vec<Notice>>,
    style: Style,
    on_dismiss: Option<Told<S>>,
    on_action: Option<Told<S>>,
}

impl<'a, S: 'static> NotificationStack<'a, S> {
    pub fn new(key: impl Into<String>, notices: &'a [Notice], at: impl Fn(&mut S) -> &mut Vec<Notice> + 'static) -> Self {
        NotificationStack { key: key.into(), notices, at: Rc::new(at), style: Style::default(), on_dismiss: None, on_action: None }
    }

    /// [`Style::Tray`] is roomier, with an outlined label and all of its line art grey.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Told of each notice that was dismissed.
    pub fn on_dismiss(mut self, f: impl Fn(&mut S, &Notice, &mut Tx) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }

    pub fn on_action(mut self, f: impl Fn(&mut S, &Notice, &mut Tx) + 'static) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let behind = self.notices.len().saturating_sub(1).min(BEHIND);
        let mut e = col().key(self.key.clone()).w_full().max_w(380.0).pb(behind as f32 * PEEK).role("region").label("Notifications").frame_motion(ease(k, 0.46));
        // The next one waits unseen in the last place, so it fades in where it stands.
        for (depth, n) in self.notices.iter().take(BEHIND + 2).enumerate() {
            e = e.child(self.card(depth, n, k));
        }
        e
    }

    /// The notice `depth` places behind the front. One behind is an empty card as tall as the front
    /// one, whose content comes when it is in front, so nothing has to be measured.
    fn card(&self, depth: usize, n: &Notice, k: &Skin) -> El {
        let place = depth.min(BEHIND) as f32;
        let gone = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::opacity(), Transition::offset(40.0, 0.0).combined(Transition::opacity())) } else { Transition::none() };
        let e = card(k, n.id.clone())
            .clip_rounded(k.geometry.card_radius)
            .paint_order(10 - depth as i16)
            .origin(0.5, 1.0)
            .offset(0.0, place * PEEK)
            .offset_motion(ease(k, 0.46))
            .scale(1.0 - place * 0.05)
            .scale_motion(ease(k, 0.46))
            .frame_motion(ease(k, 0.46))
            .opacity(if depth > BEHIND { 0.0 } else { 1.0 })
            .transition(gone)
            .transition_motion(ease(k, 0.3), ease(k, 0.32));
        if depth > 0 {
            return e.pin(Some(0.0), Some(0.0), Some(0.0), Some(self.notices.len().saturating_sub(1).min(BEHIND) as f32 * PEEK)).a11y_hidden();
        }
        e.w_full().role("article").label(n.title.clone()).child(art(k, n.art, self.style)).child(self.content(n, k))
    }

    fn content(&self, n: &Notice, k: &Skin) -> El {
        let roomy = self.style == Style::Tray;
        let badge = (!n.badge.is_empty()).then(|| {
            let e = row().key("badge").shrink().min_w(0.0).px(if roomy { 9.0 } else { 6.0 }).py(2.0).radius(if roomy { 999.0 } else { 5.0 });
            if roomy { e.fill(k.raised).border(1.0, k.divider) } else { e.fill(wash(k)) }.child(k.overline(&n.badge, k.c.text_weak).truncate())
        });
        let (at, told, id) = (self.at.clone(), self.on_dismiss.clone(), n.id.clone());
        let stack = self.key.clone();
        let close = icon_button(k, &CLOSE, &format!("Dismiss {}", n.title), 28.0).key(format!("{stack}-close-{id}")).on_press_tx(move |s: &mut S, tx| {
            let notices = at(s);
            let Some(i) = notices.iter().position(|n| n.id == id) else { return };
            let gone = notices.remove(i);
            // The next notice's own close button takes the keyboard's focus.
            if let Some(next) = notices.first() {
                tx.focus_when_shown(format!("{stack}-close-{}", next.id), tx.focus_visible());
            }
            if let Some(f) = &told {
                f(s, &gone, tx);
            }
        });
        let action = n.action.as_ref().map(|a| {
            let b = match a {
                Action::Press(words) => {
                    let (told, n) = (self.on_action.clone(), n.clone());
                    small_button(k, words, None, Weight::Secondary).on_press_tx(move |s: &mut S, tx| {
                        if let Some(f) = &told {
                            f(s, &n, tx);
                        }
                    })
                }
                Action::Link { words, url } => small_button(k, words, None, Weight::Secondary).href(url.clone()).child(glyph(&LEAVE, 14.0, k.c.text_weak)),
            };
            row().key("action").w_full().pt(12.0).child(b.description(n.title.clone()))
        });
        let fade = if k.motion.overlay > 0.0 { Transition::opacity() } else { Transition::none() };
        col()
            .key("content")
            .w_full()
            .pl(if roomy { 20.0 } else { 16.0 })
            .pr(if roomy { 14.0 } else { 12.0 })
            .pt(if roomy { 16.0 } else { 12.0 })
            .pb(if roomy { 20.0 } else { 16.0 })
            .transition(fade)
            .child(row().key("top").w_full().min_h(28.0).mb(if roomy { 12.0 } else { 8.0 }).gap(8.0).center_y().children(badge).child(el().key("gap").grow(1.0)).child(close))
            .child(text(n.title.clone()).key("title").font(title_font()).color(k.c.text_strong).wrap().wrap_anywhere().role("heading"))
            .child(text(n.text.clone()).key("text").font(ui(400.0)).color(k.c.text_weak).wrap().wrap_anywhere().mt(2.0).max_w(280.0))
            .children(action)
    }
}

/// The line art, fading out towards the text.
fn art(k: &Skin, art: NoticeArt, style: Style) -> El {
    let ink = k.c.text_strong.alpha(0.1);
    let (mark, tint) = if style == Style::Clean { (k.accent, k.accent.alpha(0.08)) } else { (k.c.text_strong.alpha(0.25), k.c.text_strong.alpha(0.04)) };
    let line = |s: Shape, d: &str| s.stroke_svg(d, 1.0, LineCap::Butt, ink);
    let circle = |x: f32, y: f32, r: f32| format!("M{} {y}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0Z", x - r, 2.0 * r, -2.0 * r);
    let mut s = Shape::new();
    let [x, y] = match art {
        NoticeArt::Orbit => {
            for r in [46.0, 86.0, 128.0] {
                s = line(s, &circle(190.0, 10.0, r));
            }
            s = line(s, "M60 160 220 0M0 58h220M150 0v160");
            [150.0, 58.0]
        }
        NoticeArt::Grid => {
            for i in 0..7 {
                s = line(s, &format!("M{} 0v160", 30 + 30 * i));
            }
            for i in 0..5 {
                s = line(s, &format!("M0 {}h220", 20 + 30 * i));
            }
            s = s.rect([150.0, 50.0, 30.0, 30.0], tint);
            [180.0, 50.0]
        }
        NoticeArt::Rays => {
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::PI / 16.0).sin_cos();
                s = s.line([210.0, 6.0], [210.0 - cos * 230.0, 6.0 + sin * 230.0], 1.0, LineCap::Butt, ink);
            }
            s = line(s, "M120 6a90 90 0 0 0 90 90");
            [146.0, 70.0]
        }
    };
    s = s.rounded_rect([x - 3.5, y - 3.5, 7.0, 7.0], 3.5, mark);
    el().key("art").pin(None, Some(0.0), Some(0.0), None).size(220.0, 160.0).clip_fade(190.0, 0.0, 0.0, 110.0).a11y_hidden().child(canvas(s).size(220.0, 160.0))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        notices: Vec<Notice>,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let stack = NotificationStack::new("stack", &s.notices, |s: &mut Host| &mut s.notices);
        let stack = stack.on_dismiss(|s, n, _| s.told.push(format!("gone {}", n.id))).on_action(|s, n, _| s.told.push(format!("act {}", n.id))).build(&skin());
        col().w_full().child(stack).child(text("under"))
    }

    fn open(n: usize) -> Window<Host> {
        let notices = (0..n).map(|i| Notice::new(&format!("n{i}"), &format!("Notice {i}"), "Read me.").badge("News").action(&format!("Open {i}"))).collect();
        window(Host { notices, told: Vec::new() }, view, |_, _, _| false)
    }

    /// Where the text under the stack starts.
    fn under(w: &Window<Host>) -> f32 {
        w.rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| &**t == "under")).expect("the text under it").rect[1]
    }

    #[test]
    fn one_notice_is_read_at_a_time() {
        let mut w = open(5);
        assert!(w.shows("Article Notice 0") && !w.shows("Notice 1"), "{:?}", w.read());
        w.press("Open 0");
        w.press("Dismiss Notice 0");
        w.wait(0.8);
        assert!(!w.shows("Notice 0") && w.shows("Article Notice 1") && !w.shows("Notice 2"), "{:?}", w.read());
        assert_eq!(w.rt.state.told, ["act n0", "gone n0"]);
    }

    #[test]
    fn the_keyboard_dismisses_them_all_in_place() {
        let mut w = open(3);
        w.tab_to("Dismiss Notice 0");
        for i in 0..3 {
            assert_eq!(w.focused(), format!("Dismiss Notice {i}"), "focus is on the next one's button");
            w.key(Key::Enter);
            w.wait(0.8);
        }
        assert_eq!(w.rt.state.told, ["gone n0", "gone n1", "gone n2"]);
        assert!(under(&w).abs() < 1.0, "an empty stack takes no room");
        w.rt.update(|s, _| s.notices.push(Notice::new("late", "One more", "").link("Notes", "https://example.com/notes")));
        w.wait(0.8);
        assert!(w.shows("Article One more") && w.shows("Link Notes"), "{:?}", w.read());
    }

    #[test]
    fn at_most_two_edges_show_under_the_front_card() {
        let one = under(&open(1));
        for (n, edges) in [(2, 1.0), (3, 2.0), (9, 2.0)] {
            assert!((under(&open(n)) - one - edges * PEEK).abs() < 1.0, "{n} notices");
        }
    }
}
