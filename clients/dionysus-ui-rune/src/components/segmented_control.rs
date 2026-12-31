//! Segmented control: one of two to six options, always one picked. As chips the fill slides to the
//! picked one, on a track a raised pill does, underlined a line does. Arrow keys, Home and End move and
//! pick; a press dragged across the options picks as it goes. One that does not fit scrolls sideways.
//!
//! rune-kit's segmented control has the track alone, in columns of one width, and hears no drag; this
//! one keeps its look for the track and gives every option the width of its words.

use super::{Size, figures, glide, glyph, rise, small, soft, wash};
use crate::render::Skin;
use rune::{Drag, El, Icon, Orientation, Phase, Spring, TextStyle, Tx, col, el, row, text};
use std::rc::Rc;

/// One option of a [`SegmentedControl`] or a [`super::ToggleGroup`].
#[derive(Clone, Debug)]
pub struct Segment {
    label: String,
    icon: Option<&'static Icon>,
    icon_only: bool,
    count: Option<u64>,
    badge: String,
    pub(crate) disabled: bool,
}

impl Segment {
    pub fn new(label: impl Into<String>) -> Segment {
        Segment { label: label.into(), icon: None, icon_only: false, count: None, badge: String::new(), disabled: false }
    }

    /// An icon before its label.
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon alone; the label names it and is its tooltip.
    pub fn only_icon(mut self, icon: &'static Icon) -> Self {
        (self.icon, self.icon_only) = (Some(icon), true);
        self
    }

    /// A number after the label, such as what waits there.
    pub fn count(mut self, n: u64) -> Self {
        self.count = Some(n);
        self
    }

    /// A small tinted tag after the label: "New".
    pub fn badge(mut self, words: impl Into<String>) -> Self {
        self.badge = words.into();
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub(crate) fn is_icon_only(&self) -> bool {
        self.icon_only
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    /// Its name for a screen reader, the number and tag after it.
    pub(crate) fn name(&self) -> String {
        let count = self.count.map(super::grouped).unwrap_or_default();
        [self.label.as_str(), &count, &self.badge].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    }

    /// The number and the tag.
    fn extras(&self, k: &Skin, on: bool) -> Option<El> {
        if self.count.is_none() && self.badge.is_empty() {
            return None;
        }
        let chip = |key: String, words: String, font: TextStyle, ink| row().key(key).h(16.0).min_w(16.0).px(4.0).center().radius(5.0).child(text(words).font(font.lh(16.0)).color(ink));
        let count = self.count.map(super::grouped).map(|n| chip(n.clone(), n, figures(small(500.0)), if on { k.c.text_strong } else { k.c.text_weak }).fill(wash(k)).transition(rise(k, 2.0)));
        let badge = (!self.badge.is_empty()).then(|| chip("badge".into(), self.badge.clone(), small(500.0), k.link).fill(soft(k, k.link)));
        Some(row().key("extras").gap(6.0).center_y().a11y_hidden().children(count).children(badge))
    }

    /// Icon, label, number and tag, in one weight on or off so nothing shifts.
    pub(crate) fn content(&self, k: &Skin, size: Size, on: bool) -> El {
        let hover = k.c.text_strong;
        let ink = if on { hover } else { k.c.text_weak };
        let icon = self.icon.map(|i| glyph(i, size.button().2, ink).key("icon").group_color(hover));
        let label = (!self.icon_only).then(|| text(self.label.clone()).key("label").font(size.font(500.0)).color(ink).group_color(hover).truncate());
        row().key("content").min_w(0.0).shrink().gap(6.0).center().a11y_hidden().children(icon).children(label).children(self.extras(k, on))
    }
}

/// How a [`SegmentedControl`] shows its options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentLook {
    /// Chips with a hairline, the picked one filled.
    #[default]
    Chips,
    /// A track with a raised pill under the picked one.
    Track,
    /// Words on a line, the picked one underlined.
    Underline,
}

type Pick<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// One option out of a few.
pub struct SegmentedControl<S> {
    key: String,
    name: String,
    options: Vec<Segment>,
    picked: usize,
    look: SegmentLook,
    size: Size,
    fill: bool,
    /// Keys of the panels, when the options are tabs.
    panels: Option<Vec<String>>,
    on_pick: Option<Pick<S>>,
}

impl<S: 'static> SegmentedControl<S> {
    /// `key` is unique in the window; `name` says what is chosen, for a screen reader.
    pub fn new(key: impl Into<String>, name: impl Into<String>, options: impl IntoIterator<Item = Segment>, picked: usize) -> Self {
        SegmentedControl { key: key.into(), name: name.into(), options: options.into_iter().collect(), picked, look: SegmentLook::default(), size: Size::default(), fill: false, panels: None, on_pick: None }
    }

    pub fn look(mut self, look: SegmentLook) -> Self {
        self.look = look;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// As wide as its place, the options sharing it equally.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// The options are tabs; `panels` are the keys of what each shows.
    pub fn tabs(mut self, panels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.panels = Some(panels.into_iter().map(Into::into).collect());
        self
    }

    /// Another option was picked, by its place in the list.
    pub fn on_pick(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }

    /// Picks option `i`, unless it is picked already or cannot be.
    fn picks(&self) -> impl Fn(&mut S, usize, &mut Tx) + Clone + 'static {
        let (f, picked) = (self.on_pick.clone(), self.picked);
        let free: Vec<bool> = self.options.iter().map(|o| !o.disabled).collect();
        move |s, i, tx| {
            if i != picked
                && free.get(i) == Some(&true)
                && let Some(f) = &f
            {
                f(s, i, tx);
            }
        }
    }

    pub fn build(self, k: &Skin) -> El {
        let options = self.options(k);
        // The scrolled box reaches 4 points past its place, so a focus ring in it is not cut.
        let e = col().key(self.key).mx(-4.0).my(-4.0).padding(4.0).max_w(f32::MAX).min_w(0.0).scroll_x().scroll_edge_fade(20.0).child(options);
        if self.fill { e.self_stretch() } else { e }
    }

    fn options(&self, k: &Skin) -> El {
        let (h, px, _) = self.size.button();
        let (chips, track, under) = (self.look == SegmentLook::Chips, self.look == SegmentLook::Track, self.look == SegmentLook::Underline);
        let (tabs, n, radius) = (self.panels.is_some(), self.options.len(), self.size.radius(k));
        // The edge that faces the picked option runs ahead of the other, so the fill stretches on its way.
        let (lead, trail) = if k.motion.overlay > 0.0 { (Spring::new(0.18, 0.0), Spring::new(0.26, 0.0)) } else { (Spring::NONE, Spring::NONE) };
        let mut e = row().key("options").role(if tabs { "tablist" } else { "radiogroup" }).label(self.name.clone()).focus_group();
        e = match self.look {
            SegmentLook::Chips => e.gap(8.0),
            SegmentLook::Track => super::track(k, e, radius + 1.0),
            SegmentLook::Underline => e.gap(20.0).border_sides([0.0, 0.0, 1.0, 0.0], k.divider),
        };
        if tabs {
            e = e.orientation(Orientation::Horizontal);
        }
        let pick = self.picks();
        for (i, o) in self.options.iter().enumerate() {
            let on = i == self.picked;
            let mark = on.then(|| {
                let mark = el().key("mark").matched(format!("{}-mark", self.key)).matched_in_place().lead(lead, trail).a11y_hidden();
                let whole = |mark: El| mark.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
                match self.look {
                    SegmentLook::Chips => whole(mark).radius(radius).fill(k.selection),
                    SegmentLook::Track => super::raised(k, whole(mark), radius - 1.0),
                    SegmentLook::Underline => mark.pin(Some(0.0), None, Some(0.0), Some(0.0)).h(2.0).radius(1.0).fill(k.accent),
                }
            });
            let mut b = row()
                .key(format!("segment{i}"))
                .role(if tabs { "tab" } else { "radio" })
                .label(o.name())
                .focusable(!o.disabled)
                .focus_selected(on)
                .position_in_set(i + 1, n)
                .center()
                .motion(glide(k))
                .hover_group();
            b = match self.look {
                SegmentLook::Chips => b.h(h).px(px).radius(radius).border(1.0, k.divider),
                SegmentLook::Track => b.h(h - 4.0).px(px).radius(radius - 1.0),
                SegmentLook::Underline => b.h(h + 6.0).px(2.0),
            };
            b = super::ring(b, k, if chips { k.geometry.focus_offset } else { -k.geometry.focus_width });
            if self.fill {
                b = b.grow(1.0);
            }
            if o.icon_only {
                b = b.help(o.label.clone());
            }
            if let Some(panel) = self.panels.as_ref().and_then(|p| p.get(i)) {
                b = b.controls(panel.clone());
            }
            b = if o.disabled {
                b.disabled(true).layer_opacity(0.4)
            } else {
                let (pressed, dragged, group) = (pick.clone(), pick.clone(), self.key.clone());
                k.held(b).press_on_return().on_press_tx(move |s: &mut S, tx| pressed(s, i, tx)).on_drag(move |_: &mut S, d: &mut Drag, tx| {
                    if d.phase == Phase::Move && d.dx.hypot(d.dy) > 3.0 {
                        let (pick, [x, y]) = (dragged.clone(), d.window_point());
                        tx.element_at_in(group.clone(), x, y, move |s: &mut S, at, tx| {
                            if let Some(i) = at.and_then(|p| p.path().split('/').find_map(|part| part.strip_prefix("segment")?.parse().ok())) {
                                pick(s, i, tx);
                            }
                        });
                    }
                })
            };
            if !under && !track && !on && !o.disabled {
                b = k.interactive_with(b, wash(k), k.c.text_strong.alpha(0.1));
            }
            e = e.child(b.children(mark).child(o.content(k, self.size, on)));
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        picked: usize,
        look: SegmentLook,
        tabs: bool,
        picks: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let options = [Segment::new("All").count(1284), Segment::new("Open"), Segment::new("Planned").disabled(true), Segment::new("Closed")];
        let e = SegmentedControl::new("view", "Orders shown", options, s.picked).look(s.look).on_pick(|s: &mut Host, i, _| (s.picked, s.picks) = (i, s.picks + 1));
        row().child(if s.tabs { e.tabs(["a", "b", "c", "d"]) } else { e }.build(&skin()))
    }

    fn open(look: SegmentLook) -> Window<Host> {
        window(Host { look, ..Host::default() }, view, |_, _, _| false)
    }

    #[test]
    fn a_press_picks_once_and_a_disabled_option_never() {
        for look in [SegmentLook::Chips, SegmentLook::Track, SegmentLook::Underline] {
            let mut w = open(look);
            w.press("Open");
            w.wait(0.4);
            w.press("Open");
            w.press("Planned");
            assert_eq!((w.rt.state.picked, w.rt.state.picks), (1, 1), "{look:?}");
        }
    }

    #[test]
    fn arrows_home_and_end_move_and_pick_past_what_is_disabled() {
        for look in [SegmentLook::Chips, SegmentLook::Track, SegmentLook::Underline] {
            let mut w = open(look);
            w.rt.key(rune::KeyEvent { key: Key::Tab, mods: Default::default() });
            w.rt.frame(0.0);
            for (key, want) in [(Key::Right, 1), (Key::Right, 3), (Key::Right, 0), (Key::End, 3), (Key::Home, 0), (Key::Left, 3)] {
                w.key(key.clone());
                assert_eq!(w.rt.state.picked, want, "{look:?} {key:?} {}", w.focused());
            }
        }
    }

    #[test]
    fn a_dragged_press_picks_as_it_goes() {
        let mut w = open(SegmentLook::Chips);
        let at = |w: &Window<Host>, name: &str| w.rt.elements().iter().find(|e| e.label.as_deref() == Some(name)).map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + 10.0)).unwrap();
        let (from, to) = (at(&w, "All, 1,284"), at(&w, "Closed"));
        w.rt.pointer_move(from.0, from.1);
        w.rt.pointer_down(from.0, from.1);
        for i in 1..=10 {
            w.rt.pointer_move(from.0 + (to.0 - from.0) * i as f32 / 10.0, from.1);
            w.wait(0.02);
        }
        w.rt.pointer_up(to.0, to.1);
        w.wait(0.1);
        assert_eq!((w.rt.state.picked, w.rt.state.picks), (3, 2), "through Open to Closed");
        let open = at(&w, "Open");
        w.rt.pointer_move(open.0, open.1);
        w.rt.pointer_down(open.0, open.1);
        w.rt.pointer_move(open.0, open.1 + 5.0);
        w.rt.pointer_up(open.0, open.1 + 5.0);
        w.wait(0.1);
        assert_eq!(w.rt.state.picked, 1, "a hand that slips a little still picks");
    }

    #[test]
    fn tabs_say_what_they_show() {
        let mut w = open(SegmentLook::Underline);
        w.rt.update(|s, _| s.tabs = true);
        w.wait(0.1);
        assert!(w.read().contains(&"Tab Open".to_owned()) && w.read().contains(&"TabList Orders shown".to_owned()), "{:?}", w.read());
    }
}
