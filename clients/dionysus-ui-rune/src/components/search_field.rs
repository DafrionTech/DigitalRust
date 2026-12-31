//! Search field: a [`TextField`] for what to look for. The query is settled once the typing pauses, or
//! at once on Return and when it is emptied, so a list is asked for a few times and not for every
//! letter. While the answer is on its way the glass turns into a spinner; the number found is read
//! out when it changes.

use super::form_field::FormField;
use super::{Affix, Lens, Size, TextField, TextFieldState, icons, says};
use crate::render::Skin;
use rune::{El, Tx, col};
use std::rc::Rc;

/// How long a pause in the typing settles the query.
pub const PAUSE: f64 = 0.25;

/// What is typed in a [`SearchField`], and what of it is settled.
#[derive(Clone, Default)]
pub struct SearchFieldState {
    field: TextFieldState,
    query: String,
    /// When what is typed becomes the query.
    due: Option<f64>,
}

impl SearchFieldState {
    pub fn new(query: &str) -> SearchFieldState {
        SearchFieldState { field: TextFieldState::new(query), query: query.trim().to_owned(), due: None }
    }

    /// What to look for: the text last settled, without spaces around it.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// What stands in the field, letter by letter.
    pub fn text(&self) -> &str {
        self.field.text()
    }

    /// Another query, set by the host, settled at once.
    pub fn set(&mut self, query: &str) {
        *self = SearchFieldState::new(query);
    }

    /// `true` in the call where the query became another one: look for [`SearchFieldState::query`].
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        match self.due {
            Some(due) if now >= due => {
                self.due = None;
                let query = self.field.text().trim();
                let changed = query != self.query;
                if changed {
                    self.query = query.to_owned();
                }
                changed
            }
            Some(due) => {
                tx.wake_at(due);
                false
            }
            None => false,
        }
    }

    fn settle_in(&mut self, seconds: f64, tx: &mut Tx) {
        let due = tx.clock() + seconds;
        self.due = Some(due);
        tx.wake_at(due);
    }
}

/// The field for a [`SearchFieldState`]. `key` is unique in the window.
pub struct SearchField<'a, S> {
    key: String,
    name: String,
    state: &'a SearchFieldState,
    at: Lens<S, SearchFieldState>,
    placeholder: String,
    size: Size,
    busy: bool,
    found: Option<usize>,
    disabled: bool,
}

impl<'a, S: 'static> SearchField<'a, S> {
    /// `name` says what is searched, "Search pumps"; it is the placeholder too, unless another is set.
    pub fn new(key: impl Into<String>, name: impl Into<String>, state: &'a SearchFieldState, at: impl Fn(&mut S) -> &mut SearchFieldState + 'static) -> Self {
        let name = name.into();
        SearchField { key: key.into(), placeholder: name.clone(), name, state, at: Rc::new(at), size: Size::default(), busy: false, found: None, disabled: false }
    }

    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The answer is on its way.
    pub fn busy(mut self, on: bool) -> Self {
        self.busy = on;
        self
    }

    /// How many were found, read out while there is a query. The number itself is the host's to show.
    pub fn found(mut self, n: usize) -> Self {
        self.found = Some(n);
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let (field, typed, sent) = (self.at.clone(), self.at.clone(), self.at);
        let before = if self.busy { Affix::Busy } else { Affix::Icon(&icons::SEARCH) };
        let input = TextField::new(self.key.clone(), FormField::new(self.name).bare().disabled(self.disabled), &self.state.field, move |s: &mut S| &mut field(s).field)
            .prefix(before)
            .placeholder(self.placeholder)
            .size(self.size)
            .clearable()
            .on_change(move |s, tx| {
                let t = typed(s);
                // Nothing left to wait for once it is empty.
                let pause = if t.field.text().is_empty() { 0.0 } else { PAUSE };
                t.settle_in(pause, tx);
            })
            .on_submit(move |s, tx| sent(s).settle_in(0.0, tx))
            .build(k);
        let words = match self.found {
            _ if self.busy || self.state.query.is_empty() => String::new(),
            Some(0) => "Nothing found".into(),
            Some(n) => format!("{} found", super::grouped(n as u64)),
            None => String::new(),
        };
        col().key(format!("{}-search", self.key)).role("search").w_full().min_w(0.0).child(input).child(says(words))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    #[derive(Default)]
    struct Host {
        search: SearchFieldState,
        asked: Vec<String>,
        busy: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        SearchField::new("q", "Search pumps", &s.search, |s: &mut Host| &mut s.search).busy(s.busy).found(1204).build(&skin())
    }

    fn open(query: &str) -> Window<Host> {
        let poll: fn(&mut Host, f64, &mut Tx) -> bool = |s, now, tx| {
            let changed = s.search.poll(now, tx);
            if changed {
                s.asked.push(s.search.query().to_owned());
            }
            changed
        };
        let mut w = window(Host { search: SearchFieldState::new(query), ..Host::default() }, view, poll);
        w.tab_to("Search pumps");
        w
    }

    fn keys(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
            w.wait(0.05);
        }
    }

    #[test]
    fn it_asks_once_the_typing_pauses() {
        let mut w = open("");
        keys(&mut w, "seal ");
        assert!(w.rt.state.asked.is_empty(), "{:?}", w.rt.state.asked);
        w.wait(0.4);
        assert_eq!(w.rt.state.asked, ["seal"]);
        w.key(Key::Backspace);
        w.wait(0.4);
        assert_eq!(w.rt.state.asked, ["seal"], "a space at the end is no other query");
        assert!(w.shows("1,204 found"));
    }

    #[test]
    fn return_and_emptying_it_do_not_wait() {
        let mut w = open("");
        w.key(Key::Text("p".into()));
        w.key(Key::Enter);
        w.wait(0.05);
        assert_eq!(w.rt.state.asked, ["p"]);
        w.key(Key::Escape);
        w.wait(0.05);
        assert_eq!((w.rt.state.asked.clone(), w.rt.state.search.text()), (vec!["p".to_owned(), String::new()], ""));
    }

    #[test]
    fn a_query_the_host_sets_is_settled_and_a_busy_one_says_no_number() {
        let mut w = open("seal");
        w.wait(0.5);
        assert!(w.rt.state.asked.is_empty() && w.shows("1,204 found"));
        w.rt.update(|s, _| s.busy = true);
        w.wait(0.1);
        assert!(!w.shows("found"));
    }
}
