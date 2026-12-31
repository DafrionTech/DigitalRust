//! Accordion: sections one under the other in one card, each a heading that opens its content. Any
//! number can be open, or one at a time. Down and Up go from heading to heading, Home and End to the
//! first and the last, Enter or Space opens. rune-kit's `Accordion` has a title alone, no keys between
//! its headings and no motion, so this is built on [`fold`].

use super::{Lens, Style, card, chevron, fold, glyph, line, pressable, small, tray, ui};
use crate::render::Skin;
use rune::{El, Icon, Key, Mods, Tx, col, row, spacer, text};
use std::collections::BTreeSet;
use std::rc::Rc;

/// Which sections are open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccordionState {
    open: BTreeSet<String>,
}

impl AccordionState {
    /// These sections open.
    pub fn open<T: Into<String>>(sections: impl IntoIterator<Item = T>) -> AccordionState {
        AccordionState { open: sections.into_iter().map(Into::into).collect() }
    }

    pub fn is_open(&self, section: &str) -> bool {
        self.open.contains(section)
    }

    /// Opens or closes one, set by the host.
    pub fn set_open(&mut self, section: &str, open: bool) {
        if open {
            self.open.insert(section.to_owned());
        } else {
            self.open.remove(section);
        }
    }

    /// Turns `section` over; with `single`, the others close as it opens. Whether it is open now.
    fn toggle(&mut self, section: &str, single: bool) -> bool {
        let opens = !self.is_open(section);
        if single {
            self.open.clear();
        }
        self.set_open(section, opens);
        opens
    }
}

/// One section of an [`Accordion`]. Its content is built only while it is open.
pub struct Section<'a> {
    id: String,
    title: String,
    about: String,
    note: String,
    icon: Option<&'static Icon>,
    disabled: bool,
    content: Box<dyn FnOnce() -> El + 'a>,
}

impl<'a> Section<'a> {
    pub fn new(id: impl Into<String>, title: impl Into<String>, content: impl FnOnce() -> El + 'a) -> Section<'a> {
        Section { id: id.into(), title: title.into(), about: String::new(), note: String::new(), icon: None, disabled: false, content: Box::new(content) }
    }

    /// A quiet line under the title.
    pub fn about(mut self, words: impl Into<String>) -> Self {
        self.about = words.into();
        self
    }

    /// Quiet words at the end of the heading: a count, "Not set".
    pub fn note(mut self, words: impl Into<String>) -> Self {
        self.note = words.into();
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// It stays as it is, and the keys pass over it.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
}

type Told<S> = Rc<dyn Fn(&mut S, &str, bool, &mut Tx)>;

/// The sections over an [`AccordionState`]. `key` is unique in the window.
pub struct Accordion<'a, S> {
    key: String,
    state: &'a AccordionState,
    at: Lens<S, AccordionState>,
    sections: Vec<Section<'a>>,
    single: bool,
    style: Style,
    on_toggle: Option<Told<S>>,
}

impl<'a, S: 'static> Accordion<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a AccordionState, at: impl Fn(&mut S) -> &mut AccordionState + 'static, sections: impl IntoIterator<Item = Section<'a>>) -> Self {
        Accordion { key: key.into(), state, at: Rc::new(at), sections: sections.into_iter().collect(), single: false, style: Style::default(), on_toggle: None }
    }

    /// One open at a time: opening one closes the others.
    pub fn single(mut self) -> Self {
        self.single = true;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// A person opened or closed a section, by its id.
    pub fn on_toggle(mut self, f: impl Fn(&mut S, &str, bool, &mut Tx) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    pub fn build(mut self, k: &Skin) -> El {
        let sections = std::mem::take(&mut self.sections);
        // The headings the keys go through, in order.
        let stops: Rc<Vec<String>> = Rc::new(sections.iter().filter(|s| !s.disabled).map(|s| self.head_key(&s.id)).collect());
        let mut rows = Vec::new();
        for (i, s) in sections.into_iter().enumerate() {
            rows.extend((i > 0).then(|| line(k).key(format!("line{i}"))));
            rows.push(self.section(k, s, &stops));
        }
        let all = card(k, if self.style == Style::Tray { "card".to_owned() } else { self.key.clone() }).w_full().clip_rounded(k.geometry.card_radius).children(rows);
        if self.style == Style::Tray { tray(k, self.key).w_full().child(all) } else { all }
    }

    fn head_key(&self, id: &str) -> String {
        format!("{}-head-{id}", self.key)
    }

    fn section(&self, k: &Skin, s: Section<'a>, stops: &Rc<Vec<String>>) -> El {
        let (open, key, panel) = (self.state.is_open(&s.id), self.head_key(&s.id), format!("{}-panel-{}", self.key, s.id));
        let title = text(s.title.clone()).key("title").font(ui(500.0)).color(k.c.text_strong).wrap().wrap_anywhere();
        let about = (!s.about.is_empty()).then(|| text(s.about.clone()).key("about").font(small(400.0)).color(k.c.text_weak).wrap().wrap_anywhere());
        let note = (!s.note.is_empty()).then(|| text(s.note.clone()).key("note").font(small(400.0)).color(k.c.text_weak));
        let words = col().key("words").shrink().min_w(0.0).gap(2.0).child(title).children(about);
        let said = [s.about.as_str(), &s.note].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ");
        let head = pressable(row().key(key.clone()).w_full().min_h(44.0).px(16.0).py(10.0).gap(10.0).center_y(), k, s.title.clone());
        // Inside the edge, as the card cuts what reaches over it.
        let head = super::ring(head, k, -k.geometry.focus_width).description(said).expanded(open).controls(panel.clone());
        let head = head.children(s.icon.map(|i| glyph(i, 16.0, k.c.text_weak))).child(words).child(spacer()).children(note).child(chevron(k, open));
        let head = if s.disabled {
            head.disabled(true).focusable(false).layer_opacity(0.5)
        } else {
            let (at, told, id, single) = (self.at.clone(), self.on_toggle.clone(), s.id.clone(), self.single);
            let stops = stops.clone();
            let head = head.on_press_tx(move |h: &mut S, tx| {
                let open = at(h).toggle(&id, single);
                if let Some(f) = &told {
                    f(h, &id, open, tx);
                }
            });
            head.on_key(move |_: &mut S, e, tx| {
                let Some(i) = stops.iter().position(|s| *s == key).filter(|_| e.mods == Mods::default()) else { return false };
                let last = stops.len() - 1;
                let to = match e.key {
                    // Round the ends, as the pattern for an accordion has it.
                    Key::Down => (i + 1) % (last + 1),
                    Key::Up => i.checked_sub(1).unwrap_or(last),
                    Key::Home => 0,
                    Key::End => last,
                    _ => return false,
                };
                tx.focus(stops[to].clone(), true);
                true
            })
        };
        let content = s.content;
        let body = fold(k, panel, open, || col().w_full().px(16.0).pt(2.0).pb(16.0).child(content()));
        // Closed, it is no place to go to.
        let body = if open { body.role("region").labelled_by(self.head_key(&s.id)) } else { body };
        col().key(format!("section-{}", s.id)).w_full().child(head).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        open: AccordionState,
        single: bool,
        told: Vec<(String, bool)>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let section = |id: &str, title: &str| Section::new(id, title, || text("What is in it"));
        let e = Accordion::new("a", &s.open, |s: &mut Host| &mut s.open, [section("one", "Seals").note("3"), section("two", "Bearings").disabled(true), section("three", "Motor").about("Rated 4 kW")]);
        let e = if s.single { e.single() } else { e };
        e.on_toggle(|s, id, open, _| s.told.push((id.to_owned(), open))).build(&skin())
    }

    fn open(sections: &[&str], single: bool) -> Window<Host> {
        window(Host { open: AccordionState::open(sections.iter().copied()), single, told: Vec::new() }, view, |_, _, _| false)
    }

    #[test]
    fn a_press_opens_and_closes_and_a_disabled_one_stays() {
        let mut w = open(&[], false);
        assert!(!w.shows("What is in it"));
        w.press("Seals");
        w.wait(0.5);
        assert!(w.shows("What is in it") && w.rt.state.open.is_open("one"));
        w.press("Bearings");
        w.press("Motor");
        w.press("Seals");
        w.wait(0.5);
        assert_eq!(w.rt.state.told, [("one".to_owned(), true), ("three".to_owned(), true), ("one".to_owned(), false)]);
        assert_eq!(w.rt.state.open, AccordionState::open(["three"]));
    }

    #[test]
    fn single_keeps_one_open_and_lets_it_close() {
        let mut w = open(&["one"], true);
        w.press("Motor");
        assert_eq!(w.rt.state.open, AccordionState::open(["three"]));
        w.press("Motor");
        assert_eq!(w.rt.state.open, AccordionState::default());
    }

    #[test]
    fn the_keys_go_from_heading_to_heading_past_what_is_disabled() {
        let mut w = open(&["one"], false);
        w.tab_to("Seals");
        for (key, want) in [(Key::Down, "Motor"), (Key::Down, "Seals"), (Key::Up, "Motor"), (Key::Home, "Seals"), (Key::End, "Motor")] {
            w.key(key);
            assert_eq!(w.focused(), want);
        }
        w.key(Key::Enter);
        w.key(Key::Text(" ".into()));
        assert_eq!(w.rt.state.told, [("three".to_owned(), true), ("three".to_owned(), false)]);
    }
}
