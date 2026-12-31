//! Multi select: any number of options out of a list, in a [`FormField`]. It opens a list with a box
//! before each option and stays open while they are ticked; a long list has a field to find one in. The
//! focus stays on that field, or on the list where there is none: arrows, Home and End move, Enter or
//! Space ticks, ⌘A (Ctrl A) ticks them all, Escape closes. [`MultiSelect::compact`] is the same as
//! a button for a row of filters.

use super::form_field::FormField;
use super::select::{SelectOption, opener};
use super::{Lens, Size, chevron, figures, glyph, icons, line, pressable, small, tick, ui};
use crate::render::Skin;
use rune::{AutoComplete, Chord, El, HasPopup, Key, KeyEvent, LiveRegion, TextEdit, Tx, col, el, row, spacer, text};
use rune_kit::search::Fold;
use rune_kit::{Placement, TextInput, popover};
use std::rc::Rc;

/// From how many options on a list has a field to find one in.
const MANY: usize = 9;

/// What a [`MultiSelect`] has chosen, and its open list.
#[derive(Clone, Default)]
pub struct MultiSelectState {
    chosen: Vec<String>,
    open: bool,
    /// The place in the options that show which the keys and the pointer are on.
    active: usize,
    edit: TextEdit,
    /// The field's width, which the list takes.
    width: f32,
}

impl MultiSelectState {
    pub fn new(chosen: impl IntoIterator<Item = impl Into<String>>) -> MultiSelectState {
        MultiSelectState { chosen: chosen.into_iter().map(Into::into).collect(), ..MultiSelectState::default() }
    }

    /// The chosen options' ids, in the order they were chosen.
    pub fn chosen(&self) -> &[String] {
        &self.chosen
    }

    pub fn is_chosen(&self, id: &str) -> bool {
        self.chosen.iter().any(|c| c == id)
    }

    /// Other choices, set by the host.
    pub fn choose(&mut self, ids: impl IntoIterator<Item = impl Into<String>>) {
        self.chosen = ids.into_iter().map(Into::into).collect();
    }

    /// With its list open, as after a press on the field.
    pub fn opened(mut self) -> MultiSelectState {
        self.show();
        self
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn show(&mut self) {
        (self.open, self.active) = (true, 0);
        self.edit = TextEdit::default();
    }

    /// Turns option `id` over, unless `max` are chosen already; whether it changed.
    fn toggle(&mut self, id: &str, max: Option<usize>) -> bool {
        if let Some(i) = self.chosen.iter().position(|c| c == id) {
            self.chosen.remove(i);
            return true;
        }
        let room = max.is_none_or(|max| self.chosen.len() < max);
        if room {
            self.chosen.push(id.to_owned());
        }
        room
    }

    /// Ticks every one of `ids`, as far as `max` goes, or takes them all off when all are ticked.
    fn toggle_all(&mut self, ids: &[String], max: Option<usize>) {
        if ids.iter().all(|id| self.is_chosen(id)) {
            self.chosen.retain(|c| !ids.contains(c));
            return;
        }
        for id in ids {
            if !self.is_chosen(id) {
                self.toggle(id, max);
            }
        }
    }
}

type Change<S> = Rc<dyn Fn(&mut S, &[String], &mut Tx)>;

/// Changes the choice in the host's state and tells it.
type Turn<S> = dyn Fn(&mut S, &mut Tx, &dyn Fn(&mut MultiSelectState));

/// A field for any number of a list's options. `key` is unique in the window.
pub struct MultiSelect<'a, S> {
    key: String,
    state: &'a MultiSelectState,
    at: Lens<S, MultiSelectState>,
    field: FormField,
    options: Vec<SelectOption>,
    placeholder: String,
    size: Size,
    max: Option<usize>,
    find: Option<bool>,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> MultiSelect<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, options: impl IntoIterator<Item = SelectOption>, state: &'a MultiSelectState, at: impl Fn(&mut S) -> &mut MultiSelectState + 'static) -> Self {
        MultiSelect { key: key.into(), state, at: Rc::new(at), field, options: options.into_iter().collect(), placeholder: "Choose…".into(), size: Size::default(), max: None, find: None, on_change: None }
    }

    /// Shown while nothing is chosen; "Choose…" unless set.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// At most `n`, with "2/5" under the field.
    pub fn max(mut self, n: usize) -> Self {
        self.max = Some(n);
        self
    }

    /// Whether the list has a field to find an option in; a list of nine or more has one unless said.
    pub fn searchable(mut self, on: bool) -> Self {
        self.find = Some(on);
        self
    }

    /// The choices are other ones now: every id chosen.
    pub fn on_change(mut self, f: impl Fn(&mut S, &[String], &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The chosen options' labels, in the list's order. An id with no option has none.
    fn names(&self) -> Vec<&str> {
        self.options.iter().filter(|o| self.state.is_chosen(&o.id)).map(|o| o.label.as_str()).collect()
    }

    /// Opens the list, or closes it.
    fn opens(&self) -> impl Fn(&mut S, &mut Tx) + Clone + 'static {
        let (at, first) = (self.at.clone(), self.focus_key());
        move |s, tx| {
            let t = at(s);
            if std::mem::take(&mut t.open) {
                return;
            }
            t.show();
            tx.focus_when_shown(first.clone(), true);
        }
    }

    fn finds(&self) -> bool {
        self.find.unwrap_or(self.options.len() >= MANY)
    }

    /// What has the focus while the list is open.
    fn focus_key(&self) -> String {
        format!("{}-{}", self.key, if self.finds() { "find" } else { "list" })
    }

    /// The field; its open list goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let names = self.names();
        let shown = (!names.is_empty()).then(|| names.join(", "));
        let field = match self.max {
            Some(max) => self.field.clone().count(self.state.chosen.len(), max),
            None => self.field.clone(),
        };
        let open = self.opens();
        let trigger = opener(k, &self.key, &field, self.size, self.state.open, shown.as_deref(), &self.placeholder, None, open.clone()).has_popup(HasPopup::Listbox);
        let sized = self.at.clone();
        let trigger = trigger.on_layout(move |s: &mut S, [_, _, w, _]| {
            let t = sized(s);
            if (t.width - w).abs() >= 1.0 {
                t.width = w;
            }
        });
        let trigger = if field.is_disabled() {
            trigger
        } else {
            trigger.on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let opens = matches!(ev.key, Key::Down | Key::Up | Key::Enter);
                if opens {
                    open(s, tx);
                }
                opens
            })
        };
        if self.state.open && !field.is_disabled() {
            let width = self.state.width.max(200.0);
            self.list(k, width, layer);
        }
        field.around(k, format!("{}-field", self.key), trigger)
    }

    /// The same as a button as wide as its words, for a row of filters: "Hall", "Hall: Hall A" for
    /// one, "Hall" and a count for more.
    pub fn compact(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let names = self.names();
        let (h, px, _) = self.size.button();
        let (name, n) = (self.field.name().to_owned(), names.len());
        let words = if n == 1 { format!("{name}: {}", names[0]) } else { name.clone() };
        let said = if n == 0 { name } else { format!("{name}: {}", names.join(", ")) };
        let ink = if n > 0 { k.c.text_strong } else { k.c.text_weak };
        let count = (n > 1).then(|| row().key("count").h(16.0).min_w(16.0).px(4.0).center().radius(5.0).fill(super::wash(k)).child(text(n.to_string()).font(figures(small(500.0))).color(k.c.text_strong)).a11y_hidden());
        let open = self.opens();
        let keyed = open.clone();
        let e = row().key(format!("{}-trigger", self.key)).h(h).max_w(260.0).min_w(0.0).shrink().px(px).gap(6.0).center_y().radius(self.size.radius(k)).border(1.0, if n > 0 { k.c.border_strong } else { k.divider });
        let e = pressable(e, k, said).expanded(self.state.open).has_popup(HasPopup::Listbox).child(text(words).key("words").font(self.size.font(500.0)).color(ink).truncate().shrink().min_w(0.0).a11y_hidden()).children(count).child(chevron(k, self.state.open));
        let e = if self.field.is_disabled() {
            e.disabled(true).focusable(false).layer_opacity(0.5)
        } else {
            e.on_press_tx(open).on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let opens = matches!(ev.key, Key::Down | Key::Up);
                if opens {
                    keyed(s, tx);
                }
                opens
            })
        };
        if self.state.open && !self.field.is_disabled() {
            self.list(k, 260.0, layer);
        }
        e
    }

    fn list(&self, k: &Skin, width: f32, layer: &mut Vec<El>) {
        let t = self.state;
        let typed = t.edit.text.trim();
        let shown: Vec<&SelectOption> = self.options.iter().filter(|o| Fold::default().contains(&o.label, typed) || Fold::default().contains(&o.about, typed)).collect();
        let active = t.active.min(shown.len().saturating_sub(1));
        let option_key = |o: &SelectOption| format!("{}-option-{}", self.key, o.id);
        // Changes the choices, and tells the host when they are other ones.
        let (at, told, max) = (self.at.clone(), self.on_change.clone(), self.max);
        let change = Rc::new(move |s: &mut S, tx: &mut Tx, f: &dyn Fn(&mut MultiSelectState)| {
            let t = at(s);
            let before = t.chosen.clone();
            f(t);
            if t.chosen != before {
                let now = t.chosen.clone();
                tx.announce(format!("{} chosen", now.len()), LiveRegion::Polite);
                if let Some(f) = &told {
                    f(s, &now, tx);
                }
            }
        });

        let rows: Rc<Vec<(String, String, bool)>> = Rc::new(shown.iter().map(|o| (o.id.clone(), option_key(o), o.disabled)).collect());
        let (keyed, ticked, moved) = (self.at.clone(), change.clone(), rows.clone());
        let finds = self.finds();
        let keys = move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| -> bool {
            let last = moved.len().saturating_sub(1);
            // While something is typed, the keys select that instead.
            let whole = Chord::parse("mod+a").is_ok_and(|c| c.matches_tx(ev, tx)) && keyed(s).edit.text.is_empty();
            if whole {
                let ids: Vec<String> = moved.iter().filter(|r| !r.2).map(|r| r.0.clone()).collect();
                ticked(s, tx, &|t| t.toggle_all(&ids, max));
                return true;
            }
            if ev.mods.ctrl || ev.mods.cmd || ev.mods.alt {
                return false;
            }
            let t = keyed(s);
            let at = t.active.min(last);
            t.active = match &ev.key {
                Key::Down if at == last => 0,
                Key::Down => at + 1,
                Key::Up => at.checked_sub(1).unwrap_or(last),
                Key::PageDown => (at + 8).min(last),
                Key::PageUp => at.saturating_sub(8),
                Key::Home if !finds => 0,
                Key::End if !finds => last,
                // In the field a space is typed; on the list it ticks.
                Key::Enter => return tick_at(&moved, at, s, tx, &*ticked, max),
                Key::Text(c) if c == " " && !finds => return tick_at(&moved, at, s, tx, &*ticked, max),
                _ => return false,
            };
            if let Some((_, key, _)) = moved.get(t.active) {
                tx.scroll_into_view(key.clone());
            }
            true
        };

        let items = shown.iter().enumerate().map(|(i, o)| {
            let (on, lit) = (t.is_chosen(&o.id), i == active);
            let full = !on && self.max.is_some_and(|max| t.chosen.len() >= max);
            let mark = el().key("box").size(16.0, 16.0).center().radius((k.geometry.radius * 0.5).clamp(3.0, 5.0));
            let mark = if on { mark.fill(k.accent).child(tick(k, 12.0, 1.8, k.c.text_contrast)) } else { mark.border(1.0, k.c.border_strong) };
            let about = (!o.about.is_empty()).then(|| text(o.about.clone()).font(small(400.0)).color(k.c.text_weak).truncate());
            let words = col().grow(1.0).shrink().min_w(0.0).a11y_hidden().child(text(o.label.clone()).font(ui(400.0)).color(k.c.text_strong).truncate().help_when_truncated(o.label.clone())).children(about);
            let e = row().key(option_key(o)).w_full().min_h(32.0).px(8.0).py(4.0).gap(10.0).center_y().radius((k.geometry.radius - 3.0).max(3.0));
            let e = pressable(e, k, o.label.clone()).role("option").checked(on).position_in_set(i + 1, shown.len()).focusable(false).preserve_focus_on_press(true).description(o.about.clone());
            let e = if lit { e.fill(super::wash(k)) } else { e };
            let e = e.child(mark.a11y_hidden()).children(o.icon.map(|i| glyph(i, 16.0, k.c.text_weak))).child(words);
            if o.disabled || full {
                return e.disabled(true).layer_opacity(0.45);
            }
            let (over, ticked, id) = (self.at.clone(), change.clone(), o.id.clone());
            e.on_hover_change(move |s: &mut S, on, _| {
                if on {
                    over(s).active = i;
                }
            })
            .on_press_tx(move |s: &mut S, tx| {
                ticked(s, tx, &|t| {
                    t.toggle(&id, max);
                });
            })
        });
        let none = shown.is_empty().then(|| text(if self.options.is_empty() { "Nothing to choose from" } else { "Nothing found" }).font(ui(400.0)).color(k.c.text_weak).px(8.0).py(8.0).live_region(LiveRegion::Polite));
        let list = col().key(format!("{}-list", self.key)).w_full().padding(4.0).gap(1.0).role("listbox").label(self.field.name()).multiselectable(true).children(items).children(none);
        let on = rows.get(active).map(|r| r.1.clone()).unwrap_or_default();
        let list = if finds { list } else { list.focusable(true).no_focus_ring().active_descendant(on.clone()).on_key(keys.clone()) };

        let find = finds.then(|| {
            let (edit, typed) = (self.at.clone(), self.at.clone());
            let input = TextInput::new(&t.edit).plain().label(format!("Find in {}", self.field.name())).placeholder("Find…").leading_icon(&icons::SEARCH).text_style(ui(400.0)).height(36.0).width(None).auto_complete(AutoComplete::List).active_descendant(rows.get(active).map(|r| r.1.clone())).on_edit(move |s: &mut S| &mut edit(s).edit).on_change(move |s: &mut S, _| typed(s).active = 0).on_key(keys).build(k);
            col().w_full().child(col().key(format!("{}-find", self.key)).w_full().px(4.0).child(input)).child(line(k))
        });
        let n = t.chosen.len();
        let clear = change.clone();
        let foot = (n > 0).then(|| {
            let b = pressable(row().key("clear").h(24.0).px(8.0).center().radius((k.geometry.radius - 3.0).max(3.0)), k, "Clear all").preserve_focus_on_press(true).tab_index(-1).on_press_tx(move |s: &mut S, tx| clear(s, tx, &|t| t.chosen.clear()));
            let words = text(format!("{n} chosen")).font(figures(small(400.0))).color(k.c.text_weak);
            col().key("foot").w_full().child(line(k)).child(row().w_full().h(36.0).pl(12.0).pr(6.0).center_y().child(words).child(spacer()).child(b.child(text("Clear all").font(small(500.0)).color(k.c.text_strong).a11y_hidden())))
        });
        let (home, at) = (format!("{}-trigger", self.key), self.at.clone());
        let all = col().key(format!("{}-content", self.key)).w(width).max_h(360.0).children(find).child(popover::fit_scroll(list)).children(foot).focus_return(home.clone()).modal_tx(true, move |s: &mut S, _| at(s).open = false);
        layer.push(popover::anchored(k, popover::raised(k, all, k.geometry.card_radius), &home, Placement::BottomStart, 6.0));
    }
}

/// Ticks row `i` of `rows`, if it can be had. The key was the list's either way.
fn tick_at<S>(rows: &[(String, String, bool)], i: usize, s: &mut S, tx: &mut Tx, change: &Turn<S>, max: Option<usize>) -> bool {
    if let Some((id, _, false)) = rows.get(i) {
        change(s, tx, &|t| {
            t.toggle(id, max);
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Mods};

    struct Host {
        sites: MultiSelectState,
        told: Vec<String>,
        many: bool,
        compact: bool,
        max: Option<usize>,
    }

    const SITES: [&str; 10] = ["North basin", "South basin", "Main hall", "Stores", "Weir", "Gatehouse", "Workshop", "Laboratory", "Filter house", "Été annex"];

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let options = SITES.iter().take(if s.many { 10 } else { 4 }).map(|l| SelectOption::new(*l, *l).disabled(*l == "Main hall"));
        let mut layer = Vec::new();
        let e = MultiSelect::new("sites", FormField::new("Sites"), options, &s.sites, |s: &mut Host| &mut s.sites).on_change(|s, ids, _| s.told.push(ids.join("+")));
        let e = if let Some(n) = s.max { e.max(n) } else { e };
        let e = if s.compact { row().child(e.compact(&skin(), &mut layer)) } else { e.build(&skin(), &mut layer) };
        rune_kit::root(e, layer)
    }

    fn open(chosen: &[&str]) -> Host {
        Host { sites: MultiSelectState::new(chosen.iter().copied()), told: Vec::new(), many: false, compact: false, max: None }
    }

    fn show(host: Host) -> Window<Host> {
        window(host, view, |_, _, _| false)
    }

    #[test]
    fn the_pointer_ticks_several_and_the_list_stays_open() {
        let mut w = show(open(&[]));
        assert!(w.shows("Choose…"));
        w.press("Sites");
        w.wait(0.3);
        for site in ["Stores", "Main hall", "North basin"] {
            w.press(site);
            w.wait(0.1);
        }
        assert!(w.rt.state.sites.is_open());
        assert_eq!(w.rt.state.told, ["Stores", "Stores+North basin"], "one out of reach does nothing");
        assert!(w.shows("2 chosen") && w.drawn().contains(&"North basin, Stores".to_owned()), "{:?}", w.drawn());
        w.press("Clear all");
        w.wait(0.2);
        assert!(w.rt.state.sites.chosen().is_empty() && !w.shows("2 chosen"));
    }

    #[test]
    fn the_keys_move_tick_and_close() {
        let mut w = show(open(&["Stores"]));
        w.tab_to("Sites");
        w.key(Key::Down);
        w.wait(0.3);
        for key in [Key::Down, Key::Text(" ".into()), Key::Up, Key::Enter, Key::End, Key::Enter] {
            w.key(key);
        }
        assert_eq!(w.rt.state.sites.chosen(), ["South basin", "North basin"]);
        w.key(Key::Escape);
        w.wait(0.3);
        assert_eq!((w.rt.state.sites.is_open(), w.focused().as_str()), (false, "Sites"));
    }

    #[test]
    fn a_long_list_is_searched_without_minding_accents_and_ticked_whole() {
        let mut w = show(Host { many: true, ..open(&[]) });
        w.press("Sites");
        w.wait(0.3);
        for c in ["e", "t", "e"] {
            w.key(Key::Text(c.into()));
        }
        w.wait(0.1);
        assert!(w.shows("Été annex") && !w.shows("Weir"), "{:?}", w.read());
        w.key(Key::Enter);
        for _ in 0..3 {
            w.key(Key::Backspace);
        }
        let all = KeyEvent { key: Key::Command('a'), mods: Mods { cmd: true, ..Mods::default() } };
        w.rt.key(all.clone());
        w.wait(0.1);
        assert_eq!(w.rt.state.sites.chosen().len(), 9, "all but the one out of reach");
        w.rt.key(all);
        w.wait(0.1);
        assert!(w.rt.state.sites.chosen().is_empty());
        w.key(Key::Text("z".into()));
        w.wait(0.1);
        assert!(w.shows("Nothing found"));
        w.key(Key::Enter);
    }

    #[test]
    fn no_more_than_the_limit() {
        let mut w = show(Host { max: Some(2), ..open(&["Stores"]) });
        assert!(w.shows("1/2"));
        w.press("Sites");
        w.wait(0.3);
        w.press("North basin");
        w.wait(0.1);
        w.press("South basin");
        assert_eq!(w.rt.state.sites.chosen(), ["Stores", "North basin"]);
        w.press("Stores");
        assert_eq!(w.rt.state.sites.chosen(), ["North basin"], "what is chosen can be taken off");
    }

    #[test]
    fn compact_says_the_one_or_the_number() {
        let mut w = show(Host { compact: true, ..open(&["Stores"]) });
        assert!(w.drawn().contains(&"Sites: Stores".to_owned()));
        w.press("Sites: Stores");
        w.wait(0.3);
        w.press("North basin");
        w.key(Key::Escape);
        w.wait(0.3);
        assert!(w.drawn().contains(&"Sites".to_owned()) && w.read().contains(&"Button Sites: North basin, Stores".to_owned()), "{:?}", w.read());
    }
}
