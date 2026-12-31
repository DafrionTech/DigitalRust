//! Filter menu: what is filtered by, as chips that can be taken off again, over groups of options
//! to tick. A group folds, and says how many of its options are picked. The arrow keys go through
//! groups and options as through one list, Right and Left open and fold a group, Enter or Space
//! picks. The box an option shows is rune-kit's own checkbox; the rest is drawn here.

use super::dialog::CLOSE;
use super::{Ask, Kbd, Lens, Style, Weight, card, chevron, ease, figures, fold, framed, glide, glyph, line, pop, pressable, ring, says, small, small_button, tray, ui, wash};
use crate::render::Skin;
use rune::{Color, El, Key, Mods, ScrollSpec, TextStyle, Tx, col, el, row, spacer, text};
use rune_kit::Checkbox;
use std::collections::BTreeSet;
use std::rc::Rc;

/// How tall a group's options get before they scroll.
const TALLEST: f32 = 320.0;
/// The widest a chip's words get.
const WORDS: f32 = 180.0;

struct FilterOption {
    id: String,
    label: String,
    dot: Option<Color>,
}

/// Options that belong together; a builder.
pub struct FilterGroup {
    id: String,
    label: String,
    prefix: String,
    options: Vec<FilterOption>,
}

impl FilterGroup {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> FilterGroup {
        FilterGroup { id: id.into(), label: label.into(), prefix: String::new(), options: Vec::new() }
    }

    /// Goes before the option on its chip: "Flow: " for "Flow: low".
    pub fn prefix(mut self, words: impl Into<String>) -> Self {
        self.prefix = words.into();
        self
    }

    pub fn option(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.options.push(FilterOption { id: id.into(), label: label.into(), dot: None });
        self
    }

    /// After [`option`](FilterGroup::option): a dot of this colour before it, a tag's own.
    pub fn dot(mut self, colour: Color) -> Self {
        if let Some(o) = self.options.last_mut() {
            o.dot = Some(colour);
        }
        self
    }
}

/// What is picked and which groups are open.
#[derive(Clone, Debug, Default)]
pub struct FilterState {
    /// Group and option.
    picked: BTreeSet<(String, String)>,
    open: BTreeSet<String>,
    /// The row Tab goes to.
    at: String,
    /// The width of the line of chips, as laid out.
    width: f32,
}

impl FilterState {
    /// Nothing picked, and these groups open.
    pub fn open<T: Into<String>>(groups: impl IntoIterator<Item = T>) -> FilterState {
        FilterState { open: groups.into_iter().map(Into::into).collect(), ..FilterState::default() }
    }

    /// With this option picked too.
    pub fn with(mut self, group: &str, option: &str) -> FilterState {
        self.picked.insert((group.to_owned(), option.to_owned()));
        self
    }

    pub fn is_picked(&self, group: &str, option: &str) -> bool {
        self.picked.contains(&(group.to_owned(), option.to_owned()))
    }

    /// Everything picked, as group and option.
    pub fn picked(&self) -> impl Iterator<Item = (&str, &str)> {
        self.picked.iter().map(|(g, o)| (g.as_str(), o.as_str()))
    }

    pub fn clear(&mut self) {
        self.picked.clear();
    }

    fn toggle(&mut self, group: &str, option: &str) {
        let both = (group.to_owned(), option.to_owned());
        if !self.picked.remove(&both) {
            self.picked.insert(both);
        }
    }

    fn fold(&mut self, group: &str) {
        if !self.open.remove(group) {
            self.open.insert(group.to_owned());
        }
    }
}

struct Chip {
    /// Its key, from the places of its group and option: an id may hold anything.
    key: String,
    group: String,
    option: String,
    words: String,
}

/// The menu for a [`FilterState`]; a builder that ends in [`FilterMenu::build`].
pub struct FilterMenu<'a, S> {
    key: String,
    state: &'a FilterState,
    at: Lens<S, FilterState>,
    groups: &'a [FilterGroup],
    title: String,
    hints: bool,
    style: Style,
    on_change: Option<Ask<S>>,
}

impl<'a, S: 'static> FilterMenu<'a, S> {
    pub fn new(key: impl Into<String>, state: &'a FilterState, at: impl Fn(&mut S) -> &mut FilterState + 'static, groups: &'a [FilterGroup]) -> Self {
        FilterMenu { key: key.into(), state, at: Rc::new(at), groups, title: "Filters".into(), hints: true, style: Style::default(), on_change: None }
    }

    /// "Filters" unless said.
    pub fn title(mut self, words: impl Into<String>) -> Self {
        self.title = words.into();
        self
    }

    /// Leaves out the line about the keys, on a device without any.
    pub fn without_hints(mut self) -> Self {
        self.hints = false;
        self
    }

    /// Something was picked or taken off; the state holds what is.
    pub fn on_change(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Changes what is picked, and tells the host.
    fn change(&self, f: impl Fn(&mut FilterState) + 'static) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (at, told) = (self.at.clone(), self.on_change.clone());
        move |s, tx| {
            f(at(s));
            if let Some(told) = &told {
                told(s, tx);
            }
        }
    }

    /// The key of a group's row, or of an option's in it.
    fn row_key(&self, group: usize, option: Option<usize>) -> String {
        match option {
            Some(o) => format!("{}-g{group}-o{o}", self.key),
            None => format!("{}-g{group}", self.key),
        }
    }

    fn chips(&self) -> Vec<Chip> {
        let all = self.groups.iter().enumerate().flat_map(|(gi, g)| g.options.iter().enumerate().map(move |(oi, o)| (gi, g, oi, o)));
        let picked = all.filter(|(_, g, _, o)| self.state.is_picked(&g.id, &o.id));
        picked.map(|(gi, g, oi, o)| Chip { key: format!("{}-off{gi}-{oi}", self.key), group: g.id.clone(), option: o.id.clone(), words: format!("{}{}", g.prefix, o.label) }).collect()
    }

    pub fn build(self, k: &Skin) -> El {
        let on_tray = self.style == Style::Tray;
        let chips = self.chips();
        let none = chips.is_empty();
        let count = match chips.len() {
            0 => "No filters".to_owned(),
            1 => "1 filter".to_owned(),
            n => format!("{n} filters"),
        };
        let title = text(self.title.clone()).key("title").font(TextStyle::new(15.0, 500.0).lh(24.0)).color(k.c.text_strong).truncate().shrink().min_w(0.0).role("heading");
        let clear = small_button(k, "Clear all", None, Weight::Quiet).key("clear");
        let clear = if none { clear.disabled(true).opacity(0.5) } else { clear.on_press_tx(self.change(FilterState::clear)) };
        let head = row().key("head").w_full().gap(12.0).center_y().pl(16.0).pr(8.0).pt(10.0).pb(6.0).child(title).child(spacer()).child(clear).child(says(count));
        let chips = col().key("chips").w_full().px(16.0).child(fold(k, "line", !none, || self.chip_line(k, chips)));
        let list = self.list(k);
        let hints = self.hints.then(|| hints(k, self.style));
        let e = if on_tray {
            let inside = card(k, "card").w_full().clip_rounded(k.geometry.card_radius).child(head).child(chips).child(list.px(6.0).pb(6.0));
            tray(k, self.key).child(inside).children(hints.map(|h| h.px(8.0).pt(8.0).pb(4.0)))
        } else {
            let foot = hints.map(|h| col().w_full().child(line(k)).child(h.h(32.0).px(12.0)));
            framed(k, self.key, Style::Clean, col().w_full().child(head).child(chips), col().w_full().child(list.padding(4.0)).children(foot))
        };
        e.w_full().max_w(if on_tray { 420.0 } else { 400.0 }).role("group").label(self.title)
    }

    fn chip_line(&self, k: &Skin, chips: Vec<Chip>) -> El {
        let wraps = self.style == Style::Tray;
        let font = small(500.0);
        let wide = |words: &str| rune::text::measure(words, &[], font, None).0.ceil();
        // On one line show those that fit, with room for the number of the rest.
        let room = if self.state.width > 0.0 { self.state.width } else { 360.0 };
        let more = wide("+99") + 16.0;
        let (mut used, mut fit) = (0.0, 0);
        for (i, c) in chips.iter().enumerate() {
            let w = wide(&c.words).min(WORDS) + 31.0;
            let rest = if i + 1 < chips.len() { 4.0 + more } else { 0.0 };
            if !wraps && used + w + rest > room {
                break;
            }
            used += w + 4.0;
            fit = i + 1;
        }
        let rest: Vec<&str> = chips[fit..].iter().map(|c| c.words.as_str()).collect();
        let rest = (!rest.is_empty()).then(|| {
            let (n, names) = (rest.len(), rest.join(", "));
            let e = row().key("more").h(24.0).px(8.0).center_y().radius((k.geometry.radius - 2.0).max(4.0)).fill(wash(k)).role("img").label(format!("{n} more: {names}")).help(names);
            e.child(text(format!("+{n}")).key(format!("n{n}")).font(figures(font)).color(k.c.text_weak).a11y_hidden().transition(pop(k)))
        });
        // The key's Enter that takes a chip off leaves the focus on the one after it.
        let after: Vec<Option<String>> = (0..fit).map(|i| chips.get(i + 1).or(i.checked_sub(1).and_then(|i| chips.get(i))).map(|c| c.key.clone())).collect();
        let first = self.row_key(0, None);
        let shown = chips.into_iter().take(fit).zip(after).map(|(c, after)| {
            let (key, label, after) = (c.key, format!("Remove {}", c.words), after.unwrap_or_else(|| first.clone()));
            let off = self.change(move |f| f.toggle(&c.group, &c.option));
            let x = pressable(el().key(key.clone()).size(18.0, 18.0).center().radius(3.0), k, label).on_press_tx(move |s: &mut S, tx| {
                if tx.by_keys() {
                    tx.focus(after.clone(), true);
                }
                off(s, tx);
            });
            let words = text(c.words.clone()).font(font).color(k.c.text_strong).truncate().help_when_truncated(c.words).max_w(WORDS).min_w(0.0);
            let e = row().key(format!("{key}-chip")).h(if wraps { 28.0 } else { 24.0 }).pl(8.0).pr(3.0).gap(2.0).center_y().radius((k.geometry.radius - 2.0).max(4.0)).fill(wash(k));
            e.transition(pop(k)).transition_motion(ease(k, 0.26), ease(k, 0.12)).motion(glide(k)).child(words).child(x.child(glyph(&CLOSE, 10.0, k.c.text_weak)))
        });
        let at = self.at.clone();
        let e = row().key("all").w_full().gap(4.0).pb(12.0).on_layout_tx(move |s: &mut S, [_, _, w, _], tx: &mut Tx| {
            let held = &mut at(s).width;
            if (*held - w).abs() >= 1.0 {
                *held = w;
            } else {
                tx.live_only();
            }
        });
        let e = if wraps { e.flex_wrap() } else { e };
        e.children(shown).children(rest)
    }

    fn list(&self, k: &Skin) -> El {
        let open = |g: &FilterGroup| self.state.open.contains(&g.id);
        // Every row the arrows reach, top to bottom, each with its group.
        let mut rows = Vec::new();
        for (gi, g) in self.groups.iter().enumerate() {
            rows.push((gi, self.row_key(gi, None)));
            if open(g) {
                rows.extend((0..g.options.len()).map(|o| (gi, self.row_key(gi, Some(o)))));
            }
        }
        // A row that folded away leaves Tab to the first one.
        let stop = rows.iter().find(|(_, key)| *key == self.state.at).or(rows.first()).map(|(_, key)| key.clone()).unwrap_or_default();
        let groups = self.groups.iter().enumerate().map(|(gi, g)| self.group(k, g, gi, open(g), &stop));
        let ids: Vec<(String, bool, String)> = self.groups.iter().enumerate().map(|(gi, g)| (g.id.clone(), open(g), self.row_key(gi, None))).collect();
        let at = self.at.clone();
        col().key("list").w_full().children(groups).on_key_preview(move |s: &mut S, e, tx| {
            let Some(i) = rows.iter().position(|(_, key)| tx.focus_within(key)).filter(|_| e.mods == Mods::default()) else {
                return false;
            };
            let (id, open, head) = &ids[rows[i].0];
            let to = match e.key {
                Key::Down => &rows[(i + 1).min(rows.len() - 1)].1,
                Key::Up => &rows[i.saturating_sub(1)].1,
                Key::Home => &rows[0].1,
                Key::End => &rows[rows.len() - 1].1,
                Key::Right => {
                    at(s).open.insert(id.clone());
                    return true;
                }
                Key::Left => {
                    if *open {
                        at(s).open.remove(id);
                    }
                    head
                }
                _ => return false,
            };
            tx.focus(to.clone(), true);
            true
        })
    }

    /// What every row has: its look, its place in the order of Tab, and that it remembers the focus.
    fn row(&self, k: &Skin, key: String, stop: &str, label: String) -> El {
        let e = row().key(key.clone()).w_full().h(32.0).px(8.0).gap(8.0).center_y().radius((k.geometry.radius - 2.0).max(4.0));
        let at = self.at.clone();
        ring(pressable(e, k, label), k, -k.geometry.focus_width).tab_index(if key == stop { 0 } else { -1 }).on_focus_change(move |s: &mut S, on, _| {
            if on {
                at(s).at = key.clone();
            }
        })
    }

    fn group(&self, k: &Skin, g: &FilterGroup, gi: usize, open: bool, stop: &str) -> El {
        let picked = g.options.iter().filter(|o| self.state.is_picked(&g.id, &o.id)).count();
        let count = match picked {
            0 => String::new(),
            1 => "1 filter".to_owned(),
            n => format!("{n} filters"),
        };
        let (key, panel) = (self.row_key(gi, None), format!("{}-p{gi}", self.key));
        let (at, id) = (self.at.clone(), g.id.clone());
        let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
        let said = if count.is_empty() { format!("{}, {} options", g.label, g.options.len()) } else { format!("{}, {} options, {count}", g.label, g.options.len()) };
        let head = self
            .row(k, key, stop, said)
            .expanded(open)
            .controls(panel.clone())
            .on_press(move |s: &mut S| at(s).fold(&id))
            .child(chevron(k, false).rotate(turn).rotate_motion(ease(k, 0.26)))
            .child(text(g.label.clone()).font(ui(500.0)).color(k.c.text_strong).truncate().help_when_truncated(g.label.clone()).shrink().min_w(0.0).a11y_hidden())
            .child(text(g.options.len().to_string()).font(figures(small(400.0))).color(k.c.text_weak).a11y_hidden())
            .child(spacer())
            .children((picked > 0).then(|| text(count).key(format!("n{picked}")).font(figures(small(400.0))).color(k.c.text_weak).a11y_hidden().transition(super::rise(k, 6.0))));
        let options = || {
            let all = g.options.iter().enumerate().map(|(oi, o)| self.option(k, g, o, self.row_key(gi, Some(oi)), stop));
            let all = col().w_full().pb(4.0).children(all);
            k.scroll_bar(col().key("scroll").w_full().max_h(TALLEST).scroll(ScrollSpec { stick_bottom: false }).child(all)).w_full()
        };
        col().key(format!("group{gi}")).w_full().child(head).child(fold(k, panel, open, options).role("group").label(g.label.clone()))
    }

    fn option(&self, k: &Skin, g: &FilterGroup, o: &FilterOption, key: String, stop: &str) -> El {
        let on = self.state.is_picked(&g.id, &o.id);
        let (group, option) = (g.id.clone(), o.id.clone());
        let mark = Checkbox::new(on).build(k).key("box").focusable(false).a11y_hidden();
        let dot = o.dot.map(|c| el().key("dot").size(8.0, 8.0).radius(3.0).fill(c).a11y_hidden());
        let words = text(o.label.clone()).font(ui(400.0)).color(k.c.text_strong).truncate().help_when_truncated(o.label.clone()).shrink().min_w(0.0).a11y_hidden();
        // The box is under the group's words.
        self.row(k, key, stop, o.label.clone()).pl(30.0).role("checkbox").checked(on).on_press_tx(self.change(move |f| f.toggle(&group, &option))).child(mark).children(dot).child(words)
    }
}

fn hints(k: &Skin, style: Style) -> El {
    let key = |keys: &str| Kbd::new(keys).style(style).build(k);
    let words = |t: &'static str| text(t).font(small(400.0)).color(k.c.text_weak);
    let go = row().gap(4.0).center_y().child(key("up")).child(key("down")).child(words("to move"));
    row().key("hints").w_full().center_y().child(go).child(spacer()).child(row().gap(4.0).center_y().child(key("enter")).child(words("to pick"))).a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        filter: FilterState,
        changes: usize,
        style: Style,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let groups = [
            FilterGroup::new("hall", "Hall").option("a", "Hall A").option("b", "Hall B"),
            FilterGroup::new("flow", "Flow").prefix("Flow: ").option("low", "Low").option("high", "High").option("none", "None at all"),
        ];
        let menu = FilterMenu::new("f", &s.filter, |s: &mut Host| &mut s.filter, &groups).on_change(|s, _| s.changes += 1).style(s.style);
        rune_kit::root(row().child(row().w(300.0).child(menu.build(&skin()))), Vec::new())
    }

    fn open(filter: FilterState, style: Style) -> Window<Host> {
        let mut w = window(Host { filter, changes: 0, style }, view, |_, _, _| false);
        w.wait(0.5);
        w
    }

    fn picked(w: &Window<Host>) -> Vec<(&str, &str)> {
        w.rt.state.filter.picked().collect()
    }

    #[test]
    fn the_keyboard_goes_through_groups_and_options_as_one_list() {
        let mut w = open(FilterState::open(["hall"]), Style::Clean);
        w.tab_to("Hall, 2 options");
        let mut seen = Vec::new();
        for _ in 0..4 {
            w.key(Key::Down);
            seen.push(w.focused());
        }
        assert_eq!(seen, ["Hall A", "Hall B", "Flow, 3 options", "Flow, 3 options"], "it stops at the end");
        w.key(Key::Right);
        w.wait(0.5);
        w.key(Key::End);
        assert_eq!(w.focused(), "None at all");
        w.key(Key::Enter);
        w.key(Key::Up);
        w.key(Key::Text(" ".into()));
        assert_eq!((picked(&w), w.rt.state.changes), (vec![("flow", "high"), ("flow", "none")], 2));
        w.key(Key::Left);
        w.wait(0.5);
        assert_eq!(w.focused(), "Flow, 3 options, 2 filters");
        assert!(!w.drawn().iter().any(|t| t == "High"), "{:?}", w.drawn());
        w.key(Key::Home);
        assert_eq!(w.focused(), "Hall, 2 options");
    }

    #[test]
    fn a_chip_takes_its_filter_off_and_clear_all_takes_every_one() {
        let mut w = open(FilterState::open(["hall"]).with("hall", "a").with("flow", "low"), Style::Clean);
        w.press("Remove Flow: Low");
        assert_eq!(picked(&w), [("hall", "a")]);
        w.press("Hall B");
        w.wait(0.4);
        w.tab_to("Remove Hall A");
        w.key(Key::Enter);
        w.wait(0.4);
        assert_eq!((w.focused().as_str(), picked(&w)), ("Remove Hall B", vec![("hall", "b")]));
        w.press("Clear all");
        w.wait(0.5);
        assert!(picked(&w).is_empty() && !w.shows("Remove"));
        assert_eq!(w.rt.state.changes, 4);
    }

    #[test]
    fn chips_that_do_not_fit_are_a_number_on_the_clean_card_alone() {
        let all = || [("hall", "a"), ("hall", "b"), ("flow", "low"), ("flow", "high"), ("flow", "none")].into_iter().fold(FilterState::default(), |f, (g, o)| f.with(g, o));
        let w = open(all(), Style::Clean);
        assert!(w.shows("Remove Hall A") && !w.shows("Remove Flow: None at all"));
        let more = w.read().into_iter().find(|t| t.contains(" more: ")).unwrap();
        assert!(more.ends_with("Flow: None at all"), "{more}");
        assert!(open(all(), Style::Tray).shows("Remove Flow: None at all"));
    }
}
