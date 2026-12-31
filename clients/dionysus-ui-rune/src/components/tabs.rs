//! Tabs: a few views of one thing in one place, one of them shown. The strip is a
//! [`SegmentedControl`] in its tab role, underlined unless said, so arrow keys, Home and End move and
//! show, and what does not fit scrolls. Only the tab that shows is built, so a tab keeps what it must
//! remember in the host.

use super::{Lens, Segment, SegmentLook, SegmentedControl, Size, ease};
use crate::render::Skin;
use rune::{El, Transition, Tx, col};
use std::rc::Rc;

/// Which tab shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabsState {
    shown: String,
}

impl TabsState {
    pub fn new(tab: impl Into<String>) -> TabsState {
        TabsState { shown: tab.into() }
    }

    /// The id last shown. While no tab has it, the first that can be had shows.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    pub fn show(&mut self, tab: impl Into<String>) {
        self.shown = tab.into();
    }
}

/// One tab: its id, how it looks in the strip, and what it shows.
pub struct Tab<'a> {
    id: String,
    segment: Segment,
    content: Box<dyn FnOnce() -> El + 'a>,
}

impl<'a> Tab<'a> {
    /// `segment` is its label, with an icon, a count or a tag; [`Segment::disabled`] puts it out of reach.
    pub fn new(id: impl Into<String>, segment: Segment, content: impl FnOnce() -> El + 'a) -> Tab<'a> {
        Tab { id: id.into(), segment, content: Box::new(content) }
    }
}

type Told<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// The strip and the tab under it. `key` is unique in the window.
pub struct Tabs<'a, S> {
    key: String,
    name: String,
    state: &'a TabsState,
    at: Lens<S, TabsState>,
    tabs: Vec<Tab<'a>>,
    look: SegmentLook,
    size: Size,
    fill: bool,
    on_show: Option<Told<S>>,
}

impl<'a, S: 'static> Tabs<'a, S> {
    /// `name` says what the tabs are of, for a screen reader.
    pub fn new(key: impl Into<String>, name: impl Into<String>, state: &'a TabsState, at: impl Fn(&mut S) -> &mut TabsState + 'static, tabs: impl IntoIterator<Item = Tab<'a>>) -> Self {
        Tabs { key: key.into(), name: name.into(), state, at: Rc::new(at), tabs: tabs.into_iter().collect(), look: SegmentLook::Underline, size: Size::default(), fill: false, on_show: None }
    }

    pub fn look(mut self, look: SegmentLook) -> Self {
        self.look = look;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// It takes the height of its place, and the content what the strip leaves.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// A person went to another tab, by its id.
    pub fn on_show(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_show = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let known = self.tabs.iter().position(|t| t.id == self.state.shown && !t.segment.disabled);
        let picked = known.or_else(|| self.tabs.iter().position(|t| !t.segment.disabled));
        let ids: Vec<String> = self.tabs.iter().map(|t| t.id.clone()).collect();
        let panel = |id: &str| format!("{}-panel-{id}", self.key);
        let segments: Vec<Segment> = self.tabs.iter().map(|t| t.segment.clone()).collect();
        let (at, told, names) = (self.at, self.on_show, ids.clone());
        // One that is out of the list picks nothing.
        let strip = SegmentedControl::new(format!("{}-strip", self.key), self.name, segments, picked.unwrap_or(usize::MAX)).look(self.look).size(self.size).tabs(ids.iter().map(|id| panel(id))).on_pick(move |s: &mut S, i, tx| {
            at(s).shown = names[i].clone();
            if let Some(f) = &told {
                f(s, &names[i], tx);
            }
        });
        let shown = picked.and_then(|i| self.tabs.into_iter().nth(i)).map(|t| {
            let fade = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::opacity(), Transition::none()) } else { Transition::none() };
            let e = col().key(panel(&t.id)).role("tabpanel").label(t.segment.label().to_owned()).w_full().min_w(0.0).transition(fade).transition_motion(ease(k, 0.2), ease(k, 0.0));
            let e = if self.fill { e.grow(1.0).min_h(0.0) } else { e };
            e.child((t.content)())
        });
        let e = col().key(self.key.clone()).w_full().min_w(0.0).gap(if self.look == SegmentLook::Underline { 16.0 } else { 12.0 }).child(strip.build(k)).children(shown);
        if self.fill { e.h_full().min_h(0.0) } else { e }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key, text};

    struct Host {
        tabs: TabsState,
        told: Vec<String>,
        off: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let tab = |id: &'static str, label: &str| Tab::new(id, Segment::new(label), move || text(format!("This is {id}")));
        let off = Tab::new("log", Segment::new("Log").disabled(s.off), || text("This is log"));
        Tabs::new("t", "Pump 4", &s.tabs, |s: &mut Host| &mut s.tabs, [off, tab("work", "Work"), tab("parts", "Parts")]).on_show(|s, id, _| s.told.push(id.to_owned())).build(&skin())
    }

    fn open(tab: &str) -> Window<Host> {
        window(Host { tabs: TabsState::new(tab), told: Vec::new(), off: true }, view, |_, _, _| false)
    }

    #[test]
    fn one_tab_shows_and_only_it_is_built() {
        let mut w = open("work");
        assert!(w.shows("This is work") && !w.shows("This is parts"));
        w.press("Parts");
        w.wait(0.4);
        assert!(w.shows("This is parts") && !w.shows("This is work"));
        w.press("Log");
        assert_eq!((w.rt.state.tabs.shown(), w.rt.state.told.clone()), ("parts", vec!["parts".to_owned()]));
        assert!(w.read().contains(&"TabPanel Parts".to_owned()), "{:?}", w.read());
    }

    #[test]
    fn an_unknown_or_disabled_tab_gives_way_to_the_first_that_can_be_had() {
        for tab in ["", "gone", "log"] {
            assert!(open(tab).shows("This is work"), "{tab}");
        }
        let mut w = open("log");
        w.rt.update(|s, _| s.off = false);
        w.wait(0.1);
        assert!(w.shows("This is log"), "it comes back when it can be had");
    }

    #[test]
    fn the_arrows_show_the_next_and_go_round() {
        let mut w = open("work");
        w.tab_to("Work");
        w.key(Key::Right);
        w.key(Key::Right);
        assert_eq!(w.rt.state.told, ["parts", "work"]);
    }
}
