//! Virtual list: rows of any look over any number of entries, of which only those near the window are
//! built, on Rune's own virtual rows. It has one Tab stop: arrows, Page Up and Page Down, Home and End
//! move the current row, Enter opens it. Where the host holds a part of the entries, the list asks for
//! more before the end is reached, once for each part. For columns use rune-kit's `Table`, which
//! windows its rows too and draws the client's own List Report.

use super::{Lens, ring, small, spinner, wash};
use crate::render::Skin;
use rune::{El, GrowthSpec, Key, LiveRegion, Mods, ScrollSpec, Tx, col, row, text};
use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

/// How many rows before the end the list asks for more.
const AHEAD: usize = 20;

/// The current row of a [`VirtualList`], and what it has asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VirtualListState {
    current: Option<String>,
    /// The rows in the window now.
    seen: Range<usize>,
    /// How many rows there were when more were last asked for.
    asked: Option<usize>,
}

impl VirtualListState {
    /// The current row's id.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Another current row, set by the host. [`VirtualList::reveal`] brings it into the window.
    pub fn set_current(&mut self, id: Option<&str>) {
        self.current = id.map(str::to_owned);
    }

    /// The places of the rows in the window.
    pub fn seen(&self) -> Range<usize> {
        self.seen.clone()
    }

    /// Asks again for the part that did not come: call it when a request for more has failed and the
    /// person wants to try again.
    pub fn ask_again(&mut self) {
        self.asked = None;
    }
}

/// What follows the rows that are there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum More {
    /// Nothing: these are all.
    #[default]
    End,
    /// The host can bring more.
    Waiting,
    /// More are on their way.
    Loading,
}

type Ask<S> = Rc<dyn Fn(&mut S)>;
type Open<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;
type Id<S> = Rc<dyn for<'s> Fn(&'s S, usize) -> Cow<'s, str>>;
type Row<S> = Rc<dyn Fn(&S, usize, bool) -> El>;

/// The list for a [`VirtualListState`]. `key` is unique in the window. Give it a height, or
/// room to grow in: a list as tall as its rows builds all of them.
pub struct VirtualList<'a, S> {
    key: String,
    name: String,
    state: &'a VirtualListState,
    at: Lens<S, VirtualListState>,
    count: usize,
    height: f32,
    id: Id<S>,
    row: Row<S>,
    all: Option<usize>,
    version: Option<u64>,
    more: More,
    empty: Option<El>,
    on_more: Option<Ask<S>>,
    on_open: Option<Open<S>>,
}

impl<'a, S: 'static> VirtualList<'a, S> {
    /// `count` rows, `height` points tall or as much more as their content needs; `id` gives each one's own id, `row` draws it and is told
    /// whether it is the current one. Both read the host's state, and without a
    /// [`version`](Self::version) `id` is asked for every row, so it must be quick. A row's words are
    /// what a screen reader is given.
    #[allow(clippy::too_many_arguments)] // every list says all of it
    pub fn new(
        key: impl Into<String>,
        name: impl Into<String>,
        state: &'a VirtualListState,
        at: impl Fn(&mut S) -> &mut VirtualListState + 'static,
        count: usize,
        height: f32,
        id: impl for<'s> Fn(&'s S, usize) -> Cow<'s, str> + 'static,
        row: impl Fn(&S, usize, bool) -> El + 'static,
    ) -> Self {
        VirtualList { key: key.into(), name: name.into(), state, at: Rc::new(at), count, height, id: Rc::new(id), row: Rc::new(row), all: None, version: None, more: More::End, empty: None, on_more: None, on_open: None }
    }

    /// How many entries there are in all, where the host knows it and holds fewer.
    pub fn of(mut self, all: usize) -> Self {
        self.all = Some(all);
        self
    }

    /// For thousands of rows: a number the host changes when rows are sorted, narrowed or replaced. While
    /// it stays the same, and rows are only added at the end, `id` is asked for the rows in sight alone,
    /// so a list of a million costs no more than one of a hundred.
    pub fn version(mut self, version: u64) -> Self {
        self.version = Some(version);
        self
    }

    /// What follows the last row. `on_more` is called near the end while it is [`More::Waiting`], once
    /// for each number of rows; the host asks for more and sets [`More::Loading`].
    pub fn more(mut self, more: More, on_more: impl Fn(&mut S) + 'static) -> Self {
        self.more = more;
        self.on_more = Some(Rc::new(on_more));
        self
    }

    /// Shown in place of the rows while there are none.
    pub fn empty(mut self, e: El) -> Self {
        self.empty = Some(e);
        self
    }

    /// Enter on the current row, or a double press on any.
    pub fn on_open(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    /// Brings row `id` of list `key` into the window, built or not.
    pub fn reveal(key: &str, id: &str, tx: &mut Tx) {
        tx.scroll_into_view(row_key(key, id));
    }

    pub fn build(self, k: &Skin) -> El {
        let count = self.count;
        if count == 0 && self.more == More::End {
            return col().key(self.key).w_full().min_h(0.0).role("list").label(self.name).children(self.empty);
        }
        let (of, waiting) = (self.all.unwrap_or(count).max(count), self.more == More::Waiting);
        let (id, key) = (self.id.clone(), self.key.clone());
        let row_id = move |s: &S, i: usize| -> String { row_key(&key, &id(s, i)) };
        // Virtual rows borrow their keys from the state or make them; these are made.
        let keyed = row_id.clone();
        let (current, over, inset, radius) = (self.at.clone(), wash(k), k.geometry.focus_width, (k.geometry.radius - 2.0).max(4.0));
        let (ids, draw, opens, look, height) = (self.id.clone(), self.row.clone(), self.on_open.clone(), k.look, self.height);
        let now = self.state.current.clone();
        let build = move |s: &S, i: usize| {
            let k = &Skin::new(look);
            let id = ids(s, i).into_owned();
            let is_current = now.as_deref() == Some(&*id);
            let e = row().w_full().min_h(height).center_y().radius(radius).role("listitem").position_in_set(i + 1, of);
            let e = if is_current { e.fill(k.selection) } else { k.interactive_with(e, over, k.c.text_strong.alpha(0.1)) };
            let (at, held) = (current.clone(), id.clone());
            let e = e.on_press(move |s: &mut S| at(s).current = Some(held.clone()));
            let e = match &opens {
                Some(f) => {
                    let f = f.clone();
                    e.on_double_press_tx(move |s: &mut S, tx| f(s, &id, tx))
                }
                None => e,
            };
            e.child(col().w_full().min_w(0.0).child(draw(s, i, is_current)))
        };
        let (seen, ask) = (self.at.clone(), self.on_more.clone());
        let rows = col().key(format!("{}-rows", self.key)).w_full().growth(GrowthSpec::default()).virtual_rows(count, self.height, move |s: &S, i| Cow::Owned(keyed(s, i)), build).on_visible_rows(move |s: &mut S, range| {
            let t = seen(s);
            t.seen = range.clone();
            let near = waiting && range.end + AHEAD >= count && t.asked != Some(count);
            if near {
                t.asked = Some(count);
                if let Some(ask) = &ask {
                    ask(s);
                }
            }
            near
        });
        let rows = match self.version {
            Some(version) => rows.virtual_rows_version(version).virtual_rows_append_only(),
            None => rows,
        };
        let tail = match self.more {
            More::End => None,
            More::Waiting | More::Loading => {
                let words = match self.all {
                    Some(all) => format!("{} of {}", super::grouped(count as u64), super::grouped(all as u64)),
                    None => "Loading more".to_owned(),
                };
                let turning = (self.more == More::Loading).then(|| spinner(k, 14.0, k.c.text_weak));
                Some(row().key("tail").w_full().h(36.0).gap(8.0).center().children(turning).child(text(words).font(small(400.0)).color(k.c.text_weak)).live_region(LiveRegion::Polite))
            }
        };

        let place = {
            let (id, current) = (self.id.clone(), self.at.clone());
            move |s: &mut S| -> Option<usize> {
                let held = current(s).current.clone()?;
                (0..count).find(|i| *id(s, *i) == *held)
            }
        };
        let (at, ids, key, open) = (self.at.clone(), self.id, self.key.clone(), self.on_open);
        let active = self.state.current.as_deref().map(|id| row_key(&self.key, id)).unwrap_or_default();
        let list = col().key(self.key).w_full().min_h(0.0).radius(radius).role("list").label(self.name).focusable(true).active_descendant(active).scroll(ScrollSpec { stick_bottom: false }).scroll_margin(4.0).child(col().w_full().child(rows).children(tail));
        // The bar goes round the list, so the keys are heard here and not on what it wraps.
        let list = ring(list, k, -inset).on_key(move |s: &mut S, e, tx| {
            if e.mods != Mods::default() || count == 0 {
                return false;
            }
            let (from, last) = (place(s), count - 1);
            let page = at(s).seen.len().saturating_sub(1).max(1);
            // With no current row, the first key takes the first one in the window.
            let first = at(s).seen.start.min(last);
            let to = match (&e.key, from) {
                (Key::Home, _) => 0,
                (Key::End, _) => last,
                (Key::Down | Key::Up | Key::PageDown | Key::PageUp, None) => first,
                (Key::Down, Some(i)) => (i + 1).min(last),
                (Key::Up, Some(i)) => i.saturating_sub(1),
                (Key::PageDown, Some(i)) => (i + page).min(last),
                (Key::PageUp, Some(i)) => i.saturating_sub(page),
                (Key::Enter, Some(i)) => {
                    let id = ids(s, i).into_owned();
                    if let Some(f) = &open {
                        f(s, &id, tx);
                    }
                    return open.is_some();
                }
                _ => return false,
            };
            let id = ids(s, to).into_owned();
            tx.scroll_into_view(row_key(&key, &id));
            at(s).current = Some(id);
            true
        });
        k.scroll_bar(list)
    }
}

fn row_key(list: &str, id: &str) -> String {
    format!("{list}-row-{id}")
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;
    use std::cell::Cell;

    struct Host {
        list: VirtualListState,
        names: Vec<String>,
        more: More,
        asked: u32,
        opened: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let list = VirtualList::new("l", "Readings", &s.list, |s: &mut Host| &mut s.list, s.names.len(), 28.0, |s: &Host, i| s.names[i].as_str().into(), |s: &Host, i, _| text(s.names[i].clone()).font(super::super::ui(400.0)).py(4.0));
        let list = list.of(100_000).more(s.more, |s: &mut Host| s.asked += 1).on_open(|s, id, _| s.opened.push(id.to_owned())).empty(text("No readings yet"));
        col().w_full().child(list.build(&skin()).h(280.0))
    }

    fn open(n: usize, more: More) -> Window<Host> {
        let names = (0..n).map(|i| format!("Reading {i}")).collect();
        let mut w = window(Host { list: VirtualListState::default(), names, more, asked: 0, opened: Vec::new() }, view, |_, _, _| false);
        w.wait(0.1);
        w
    }

    fn built(w: &Window<Host>) -> usize {
        w.drawn().iter().filter(|t| t.starts_with("Reading ")).count()
    }

    #[test]
    fn a_hundred_thousand_rows_build_only_those_near_the_window() {
        let mut w = open(100_000, More::End);
        assert!((10..80).contains(&built(&w)), "{}", built(&w));
        w.tab_to("Readings");
        w.key(Key::End);
        w.wait(1.0);
        assert!(w.shows("Reading 99999") && built(&w) < 80, "{} {:?}", built(&w), w.rt.state.list);
        assert_eq!(w.rt.state.list.current(), Some("Reading 99999"));
        assert!(w.rt.state.list.seen().contains(&99_999));
    }

    #[test]
    fn with_a_version_only_rows_in_sight_are_asked_for_their_id() {
        struct Long(VirtualListState, Cell<usize>);
        fn id(s: &Long, i: usize) -> Cow<'_, str> {
            s.1.set(s.1.get() + 1);
            i.to_string().into()
        }
        fn view(s: &Long, _: &mut Cx<Long>) -> El {
            let list = VirtualList::new("l", "Readings", &s.0, |s: &mut Long| &mut s.0, 100_000, 28.0, id, |_: &Long, i, _| text(format!("Reading {i}"))).version(1);
            col().w_full().child(list.build(&skin()).h(280.0))
        }
        let mut w = window(Long(VirtualListState::default(), Cell::new(0)), view, |_, _, _| false);
        w.wait(0.1);
        w.rt.state.1.set(0);
        w.wait(0.5);
        assert!(w.rt.state.1.get() < 5_000, "asked {} times in 30 frames", w.rt.state.1.get());
    }

    #[test]
    fn the_keys_move_the_current_row_and_enter_opens_it() {
        let mut w = open(500, More::End);
        w.tab_to("Readings");
        for (key, want) in [(Key::Down, "Reading 0"), (Key::Down, "Reading 1"), (Key::Up, "Reading 0"), (Key::Up, "Reading 0"), (Key::End, "Reading 499"), (Key::Down, "Reading 499"), (Key::Home, "Reading 0")] {
            w.key(key.clone());
            w.wait(0.5);
            assert_eq!(w.rt.state.list.current(), Some(want), "{key:?}");
        }
        w.key(Key::PageDown);
        w.wait(0.5);
        let page = w.rt.state.list.current().unwrap().trim_start_matches("Reading ").parse::<usize>().unwrap();
        assert!((7..=11).contains(&page), "{page}");
        w.key(Key::Enter);
        assert_eq!(w.rt.state.opened, [format!("Reading {page}")]);
    }

    #[test]
    fn more_are_asked_for_once_for_each_part_and_again_when_told() {
        let mut w = open(100, More::Waiting);
        assert_eq!(w.rt.state.asked, 0, "the end is far");
        w.tab_to("Readings");
        w.key(Key::End);
        w.wait(1.0);
        assert_eq!(w.rt.state.asked, 1);
        w.key(Key::Home);
        w.wait(1.0);
        w.key(Key::End);
        w.wait(1.0);
        assert_eq!(w.rt.state.asked, 1);
        w.rt.update(|s, _| s.names.extend((100..200).map(|i| format!("Reading {i}"))));
        w.wait(0.2);
        w.key(Key::End);
        w.wait(1.0);
        assert_eq!(w.rt.state.asked, 2);
        w.rt.update(|s, _| s.list.ask_again());
        w.key(Key::Home);
        w.wait(1.0);
        w.key(Key::End);
        w.wait(1.0);
        assert_eq!(w.rt.state.asked, 3);
        assert!(w.shows("200 of 100,000"));
    }

    #[test]
    fn a_short_first_part_asks_at_once_and_an_empty_list_says_so() {
        assert_eq!(open(5, More::Waiting).rt.state.asked, 1);
        assert!(open(0, More::End).shows("No readings yet"));
    }
}
