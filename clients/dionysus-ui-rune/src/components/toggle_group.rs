//! Toggle group: a row of toggles, any number of them on, or at most one. As chips that wrap, or on a
//! track with the pressed ones raised. One Tab stop for the group; arrow keys move between its toggles.

use super::segmented_control::Segment;
use super::{Size, ease, wash};
use crate::render::Skin;
use rune::{El, Transition, Tx, el, row};
use std::rc::Rc;

type Change<S> = Rc<dyn Fn(&mut S, Vec<bool>, &mut Tx)>;

/// Toggles that belong together: filters, formatting, columns to show.
pub struct ToggleGroup<'a, S> {
    key: String,
    name: String,
    items: Vec<Segment>,
    on: &'a [bool],
    size: Size,
    single: bool,
    track: bool,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> ToggleGroup<'a, S> {
    /// `on` says which of `items` are on; past its end they are off. `key` is unique in the window and
    /// `name` says what the toggles are for, for a screen reader.
    pub fn new(key: impl Into<String>, name: impl Into<String>, items: impl IntoIterator<Item = Segment>, on: &'a [bool]) -> Self {
        ToggleGroup { key: key.into(), name: name.into(), items: items.into_iter().collect(), on, size: Size::default(), single: false, track: false, on_change: None }
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// At most one is on; pressing it again turns it off.
    pub fn single(mut self) -> Self {
        self.single = true;
        self
    }

    /// On one track, the pressed ones raised.
    pub fn track(mut self) -> Self {
        self.track = true;
        self
    }

    /// One was pressed: which are on now.
    pub fn on_change(mut self, f: impl Fn(&mut S, Vec<bool>, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (h, px, _) = self.size.button();
        let (h, radius) = if self.track { (h - 4.0, self.size.radius(k) - 1.0) } else { (h, self.size.radius(k)) };
        let on: Vec<bool> = (0..self.items.len()).map(|i| self.on.get(i) == Some(&true)).collect();
        // Tab comes to the first one that is on, else to the first.
        let stop = (0..on.len()).find(|&i| on[i] && !self.items[i].disabled);
        let items = self.items.iter().enumerate().map(|(i, item)| {
            let pressed = on[i];
            // The fill grows in from the middle of its toggle.
            let fill = pressed.then(|| {
                let e = el().key("fill").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius).a11y_hidden();
                let e = if self.track { super::raised(k, e, radius) } else { e.fill(k.selection) };
                let grow = if k.motion.overlay > 0.0 { Transition::scale(0.88).combined(Transition::opacity()) } else { Transition::none() };
                e.transition(grow).transition_motion(ease(k, 0.2), ease(k, 0.12))
            });
            let mut e = row().key(format!("{}-{i}", self.key)).role("button").label(item.name()).checked(pressed).focusable(!item.disabled).focus_selected(stop == Some(i)).h(h).min_w(h).max_w(f32::MAX).center().radius(radius).hover_group();
            e = if item.is_icon_only() { e.w(h).help(item.name()) } else { e.px(px).min_w(0.0) };
            e = super::ring(e, k, if self.track { -k.geometry.focus_width } else { k.geometry.focus_offset });
            if !self.track {
                e = e.border(1.0, k.divider);
                if !pressed && !item.disabled {
                    e = k.interactive_with(e, wash(k), k.c.text_strong.alpha(0.1));
                }
            }
            if self.track || pressed {
                e = k.held(e);
            }
            let (single, before, told) = (self.single, on.clone(), self.on_change.clone());
            e = if item.disabled {
                e.disabled(true).layer_opacity(0.4)
            } else {
                e.press_scale(0.96).press_on_return().on_press_tx(move |s: &mut S, tx| {
                    let mut now = if single { vec![false; before.len()] } else { before.clone() };
                    now[i] = !before[i];
                    if let Some(f) = &told {
                        f(s, now, tx);
                    }
                })
            };
            e.children(fill).child(item.content(k, self.size, pressed))
        });
        // "toolbar" is the role whose arrows move and wrap in Rune, as this group's do.
        let e = row().key(self.key.clone()).role("toolbar").label(self.name).focus_group().max_w(f32::MAX);
        let e = if self.track { super::track(k, e, radius + 2.0) } else { e.flex_wrap().gap(8.0) };
        e.children(items)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        on: Vec<bool>,
        single: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let g = ToggleGroup::new("cols", "Columns shown", ["Site", "Hours", "Cost", "Notes"].map(|l| Segment::new(l).disabled(l == "Cost")), &s.on).on_change(|s: &mut Host, on, _| s.on = on);
        if s.single { g.single() } else { g }.build(&skin())
    }

    fn open(on: &[bool], single: bool) -> Window<Host> {
        window(Host { on: on.to_vec(), single }, view, |_, _, _| false)
    }

    #[test]
    fn any_number_can_be_on_and_only_one_when_single() {
        let mut w = open(&[true], false);
        w.press("Hours");
        w.press("Cost");
        assert_eq!(w.rt.state.on, [true, true, false, false]);
        w.press("Site");
        assert_eq!(w.rt.state.on, [false, true, false, false]);
        let mut w = open(&[true], true);
        w.press("Notes");
        assert_eq!(w.rt.state.on, [false, false, false, true]);
        w.press("Notes");
        assert_eq!(w.rt.state.on, [false; 4], "pressing it again turns it off");
    }

    #[test]
    fn one_tab_stop_and_arrows_between() {
        let mut w = open(&[false, true], false);
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Hours", "the first that is on");
        w.key(Key::Right);
        assert_eq!(w.focused(), "Notes", "past the disabled one");
        w.key(Key::Right);
        assert_eq!((w.focused().as_str(), w.rt.state.on.clone()), ("Site", vec![false, true]), "it wraps, and moving turns nothing on");
        w.key(Key::Text(" ".into()));
        assert_eq!(w.rt.state.on, [true, true, false, false]);
    }
}
