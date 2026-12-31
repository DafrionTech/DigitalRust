//! Filter bar: one row over a list with a [`SearchField`], a button for each thing to filter by, and
//! the number that is left. It wraps where there is no room. The host filters: the bar tells it when
//! the query has settled and when a filter changed. [`FilterMenu`](super::FilterMenu) is the panel
//! for the same work beside a list.

use super::{Ask, Lens, MultiSelect, MultiSelectState, SearchField, SearchFieldState, SelectOption, Size, Weight, figures, form_field::FormField, small, small_button};
use crate::render::Skin;
use rune::{El, Tx, col, row, spacer, text};
use std::collections::BTreeMap;
use std::rc::Rc;

/// What is looked for and filtered by.
#[derive(Clone, Default)]
pub struct FilterBarState {
    search: SearchFieldState,
    filters: BTreeMap<String, MultiSelectState>,
}

impl FilterBarState {
    /// With `options` of `filter` chosen too.
    pub fn with(mut self, filter: &str, options: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.filters.insert(filter.to_owned(), MultiSelectState::new(options));
        self
    }

    /// The settled query, empty for none.
    pub fn query(&self) -> &str {
        self.search.query()
    }

    /// The options of `filter` that are chosen; none means it filters nothing.
    pub fn chosen(&self, filter: &str) -> &[String] {
        self.filters.get(filter).map_or(&[], |f| f.chosen())
    }

    /// Whether `value` passes `filter`: it is chosen, or nothing is.
    pub fn passes(&self, filter: &str, value: &str) -> bool {
        self.chosen(filter).is_empty() || self.chosen(filter).iter().any(|c| c == value)
    }

    /// Whether anything is looked for or filtered by.
    pub fn is_active(&self) -> bool {
        !self.query().is_empty() || !self.search.text().is_empty() || self.filters.values().any(|f| !f.chosen().is_empty())
    }

    pub fn clear(&mut self) {
        *self = FilterBarState::default();
    }

    /// `true` in the call where the query became another one.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.search.poll(now, tx)
    }
}

/// The bar for a [`FilterBarState`]. `key` is unique in the window.
pub struct FilterBar<'a, S> {
    key: String,
    name: String,
    state: &'a FilterBarState,
    at: Lens<S, FilterBarState>,
    filters: Vec<(String, String, Vec<SelectOption>)>,
    count: Option<(usize, usize, String)>,
    busy: bool,
    end: Option<El>,
    on_change: Option<Ask<S>>,
}

impl<'a, S: 'static> FilterBar<'a, S> {
    /// `name` says what is searched: "Search pumps".
    pub fn new(key: impl Into<String>, name: impl Into<String>, state: &'a FilterBarState, at: impl Fn(&mut S) -> &mut FilterBarState + 'static) -> Self {
        FilterBar { key: key.into(), name: name.into(), state, at: Rc::new(at), filters: Vec::new(), count: None, busy: false, end: None, on_change: None }
    }

    /// Something to filter by, with its options.
    pub fn filter(mut self, id: impl Into<String>, label: impl Into<String>, options: impl IntoIterator<Item = SelectOption>) -> Self {
        self.filters.push((id.into(), label.into(), options.into_iter().collect()));
        self
    }

    /// "12 of 240 pumps", or "240 pumps" while nothing is filtered.
    pub fn count(mut self, left: usize, all: usize, noun: impl Into<String>) -> Self {
        self.count = Some((left, all, noun.into()));
        self
    }

    /// The answer is on its way.
    pub fn busy(mut self, on: bool) -> Self {
        self.busy = on;
        self
    }

    /// Something at the end of the row: a view switch, a menu of columns.
    pub fn end(mut self, end: El) -> Self {
        self.end = Some(end);
        self
    }

    /// A filter changed, or everything was cleared. A settled query is told by [`FilterBarState::poll`].
    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The row; an open filter goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let at = self.at.clone();
        let find = SearchField::new(format!("{}-find", self.key), self.name.clone(), &self.state.search, move |s: &mut S| &mut at(s).search).size(Size::Medium).busy(self.busy);
        let find = match self.count {
            Some((left, ..)) => find.found(left),
            None => find,
        };
        let none = MultiSelectState::default();
        let mut e = row().key(self.key.clone()).role("group").label(format!("{}, filters", self.name)).w_full().flex_wrap().gap(8.0).center_y().child(col().key("find").grow(1.0).min_w(200.0).max_w(320.0).child(find.build(k)));
        for (id, label, options) in self.filters {
            let (at, told, held) = (self.at.clone(), self.on_change.clone(), id.clone());
            let state = self.state.filters.get(&id).unwrap_or(&none);
            // The keys of a map's entry are made as they are asked for.
            let select = MultiSelect::new(format!("{}-by-{id}", self.key), FormField::new(label), options, state, move |s: &mut S| at(s).filters.entry(held.clone()).or_default());
            let select = select.size(Size::Large).on_change(move |s, _, tx| {
                if let Some(f) = &told {
                    f(s, tx);
                }
            });
            e = e.child(select.compact(k, layer));
        }
        if self.state.is_active() {
            let (at, told, back) = (self.at, self.on_change, format!("{}-find", self.key));
            e = e.child(small_button(k, "Clear", None, Weight::Quiet).key("clear").help("Clear the search and every filter").on_press_tx(move |s: &mut S, tx| {
                at(s).clear();
                // The button goes, so the focus has to.
                tx.focus(back.clone(), tx.by_keys());
                if let Some(f) = &told {
                    f(s, tx);
                }
            }));
        }
        let count = self.count.map(|(left, all, noun)| {
            let words = if self.state.is_active() { format!("{} of {} {noun}", super::grouped(left as u64), super::grouped(all as u64)) } else { format!("{} {noun}", super::grouped(all as u64)) };
            text(words).key("count").font(figures(small(400.0))).color(k.c.text_weak)
        });
        e.child(spacer()).children(count).children(self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        bar: FilterBarState,
        asked: u32,
    }

    const PUMPS: [(&str, &str); 4] = [("Feed pump", "a"), ("Seal pump", "a"), ("Drain pump", "b"), ("Seal flush", "b")];

    fn left(s: &FilterBarState) -> usize {
        PUMPS.iter().filter(|(name, hall)| name.contains(s.query()) && s.passes("hall", hall)).count()
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let halls = [SelectOption::new("a", "Hall A"), SelectOption::new("b", "Hall B")];
        let e = FilterBar::new("bar", "Search pumps", &s.bar, |s: &mut Host| &mut s.bar).filter("hall", "Hall", halls).count(left(&s.bar), PUMPS.len(), "pumps").on_change(|s, _| s.asked += 1).build(&skin(), &mut layer);
        rune_kit::root(e, layer)
    }

    fn open() -> Window<Host> {
        window(Host::default(), view, |s, now, tx| {
            let changed = s.bar.poll(now, tx);
            s.asked += u32::from(changed);
            changed
        })
    }

    #[test]
    fn a_query_and_a_filter_narrow_together_and_clear_takes_both_off() {
        let mut w = open();
        assert!(w.shows("4 pumps") && !w.shows("Clear"));
        w.tab_to("Search pumps");
        for c in "Seal".chars() {
            w.key(Key::Text(c.to_string()));
        }
        w.wait(0.4);
        assert!(w.shows("2 of 4 pumps"));
        w.press("Hall");
        w.wait(0.3);
        w.press("Hall B");
        w.key(Key::Escape);
        w.wait(0.3);
        assert!(w.shows("1 of 4 pumps") && w.shows("Hall: Hall B"), "{:?}", w.read());
        assert_eq!((w.rt.state.asked, w.rt.state.bar.chosen("hall")), (2, &["b".to_owned()][..]));
        w.tab_to("Clear");
        w.key(Key::Enter);
        w.wait(0.4);
        assert!(w.shows("4 pumps") && !w.rt.state.bar.is_active());
        assert_eq!((w.rt.state.asked, w.focused().as_str()), (3, "Search pumps"));
    }

    #[test]
    fn a_filter_with_nothing_chosen_lets_all_through() {
        let bar = FilterBarState::default();
        assert!(bar.passes("hall", "a") && !bar.is_active());
        let bar = bar.with("hall", ["b"]);
        assert!(!bar.passes("hall", "a") && bar.passes("hall", "b") && bar.is_active());
    }
}
