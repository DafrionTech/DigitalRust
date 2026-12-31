//! Select: one option out of a list, in a [`FormField`]. rune-kit's select field opens rune-kit's popup
//! list; options have an icon, a quiet second line and can be out of reach. The arrow keys, Home and End
//! move, letters jump to what starts with them, and the focus stays on the field throughout.

use super::form_field::FormField;
use super::{Lens, Size, glyph, small, tick, ui};
use crate::render::Skin;
use rune::{Align, El, HasPopup, Icon, Key, KeyEvent, Side, Tx, col, row, text};
use rune_kit::{PopupItem, PopupList, PopupRowMetrics, SelectAppearance};
use std::rc::Rc;

/// One option of a [`Select`] or a [`super::MultiSelect`].
#[derive(Clone, Debug)]
pub struct SelectOption {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) about: String,
    pub(super) icon: Option<&'static Icon>,
    pub(super) disabled: bool,
}

impl SelectOption {
    /// `id` is what the host knows it by.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> SelectOption {
        SelectOption { id: id.into(), label: label.into(), about: String::new(), icon: None, disabled: false }
    }

    /// A quiet second line under the label.
    pub fn about(mut self, words: impl Into<String>) -> Self {
        self.about = words.into();
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }
}

/// Letters typed within this many seconds of each other are one word.
const WORD: f64 = 0.7;

/// What a [`Select`] has chosen, and its open list.
#[derive(Clone, Debug, Default)]
pub struct SelectState {
    chosen: Option<String>,
    open: bool,
    /// The option the keys and the pointer are on.
    active: Option<usize>,
    typed: String,
    typed_at: f64,
    /// The field's width, which the list takes.
    width: f32,
}

/// What of an option moving about needs: its label and whether it can be had.
type Rows = Rc<Vec<(String, String, bool)>>;

impl SelectState {
    pub fn new(chosen: Option<&str>) -> SelectState {
        SelectState { chosen: chosen.map(str::to_owned), ..SelectState::default() }
    }

    /// The chosen option's id.
    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// Another choice, set by the host.
    pub fn choose(&mut self, id: Option<&str>) {
        self.chosen = id.map(str::to_owned);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn show(&mut self, rows: &Rows) {
        let free = |i: &usize| !rows[*i].2;
        self.active = self.place(rows).filter(free).or_else(|| (0..rows.len()).find(free));
        self.open = !rows.is_empty();
    }

    fn place(&self, rows: &Rows) -> Option<usize> {
        rows.iter().position(|(id, ..)| Some(id) == self.chosen.as_ref())
    }

    /// Takes option `i` and closes the list; whether the choice changed.
    fn take(&mut self, i: Option<usize>, rows: &Rows) -> bool {
        self.open = false;
        let Some((id, _, false)) = i.and_then(|i| rows.get(i)) else { return false };
        let changed = self.chosen.as_ref() != Some(id);
        self.chosen = Some(id.clone());
        changed
    }

    /// The option the typed letters lead to: the next one that starts with them.
    fn jump(&mut self, letter: &str, rows: &Rows, now: f64) -> Option<usize> {
        if now - self.typed_at > WORD {
            self.typed.clear();
        }
        self.typed.push_str(&letter.to_lowercase());
        self.typed_at = now;
        let from = if self.open { self.active } else { self.place(rows) };
        // One letter goes on from where it stands, more letters may still mean that one.
        let from = from.map_or(0, |i| i + usize::from(self.typed.chars().count() == 1));
        (0..rows.len()).map(|n| (from + n) % rows.len()).find(|&i| !rows[i].2 && rows[i].1.to_lowercase().starts_with(&self.typed))
    }

    /// One key on the field: whether it was the select's, and whether the choice changed.
    fn key(&mut self, ev: &KeyEvent, rows: &Rows, now: f64) -> (bool, bool) {
        if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
            return (false, false);
        }
        // The host may have taken options away since.
        self.active = self.active.filter(|&i| i < rows.len());
        let typing = !self.typed.is_empty() && now - self.typed_at < WORD;
        match &ev.key {
            Key::Text(t) if t != " " || typing => {
                let hit = self.jump(t, rows, now);
                if self.open {
                    self.active = hit.or(self.active);
                    return (true, false);
                }
                return (true, hit.is_some() && self.take(hit, rows));
            }
            Key::Down | Key::Up | Key::Enter | Key::Text(_) if !self.open => self.show(rows),
            _ if !self.open => return (false, false),
            Key::Enter | Key::Text(_) => return (true, self.take(self.active, rows)),
            Key::Down => self.active = (self.active.map_or(0, |i| i + 1)..rows.len()).find(|&i| !rows[i].2).or(self.active),
            Key::Up => self.active = (0..self.active.unwrap_or(rows.len())).rfind(|&i| !rows[i].2).or(self.active),
            Key::Home | Key::PageUp => self.active = (0..rows.len()).find(|&i| !rows[i].2),
            Key::End | Key::PageDown => self.active = (0..rows.len()).rfind(|&i| !rows[i].2),
            Key::Escape => self.open = false,
            Key::Tab => {
                self.open = false;
                return (false, false);
            }
            _ => return (false, false),
        }
        (true, false)
    }
}

type Change<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// One choice out of a list. `key` is unique in the window.
pub struct Select<'a, S> {
    key: String,
    state: &'a SelectState,
    at: Lens<S, SelectState>,
    field: FormField,
    options: Vec<SelectOption>,
    placeholder: String,
    size: Size,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> Select<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, options: impl IntoIterator<Item = SelectOption>, state: &'a SelectState, at: impl Fn(&mut S) -> &mut SelectState + 'static) -> Self {
        Select { key: key.into(), state, at: Rc::new(at), field, options: options.into_iter().collect(), placeholder: "Choose…".into(), size: Size::default(), on_change: None }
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

    /// Another option was chosen, by its id.
    pub fn on_change(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// The field; its open list goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let disabled = self.field.is_disabled();
        let rows: Rows = Rc::new(self.options.iter().map(|o| (o.id.clone(), o.label.clone(), o.disabled)).collect());
        let chosen = self.options.iter().find(|o| Some(&o.id) == t.chosen.as_ref());
        let told = self.on_change.clone();
        let tell = Rc::new(move |s: &mut S, id: &str, tx: &mut Tx| {
            if let Some(f) = &told {
                f(s, id, tx);
            }
        });

        let (at, toggled) = (self.at.clone(), rows.clone());
        let mut trigger = opener(k, &self.key, &self.field, self.size, t.open, chosen.map(|o| o.label.as_str()), &self.placeholder, chosen.and_then(|o| o.icon), move |s: &mut S, _: &mut Tx| {
            let t = at(s);
            if t.open { t.open = false } else { t.show(&toggled) }
        })
        .has_popup(HasPopup::Listbox);
        let active = t.active.filter(|&i| i < rows.len());
        if let (true, Some(i)) = (t.open, active) {
            trigger = trigger.active_descendant(format!("{}-option-{}", self.key, rows[i].0));
        }
        if !disabled {
            let (at, sized, keys, tell) = (self.at.clone(), self.at.clone(), rows.clone(), tell.clone());
            trigger = trigger
                .on_layout(move |s: &mut S, [_, _, w, _]| {
                    let t = sized(s);
                    if (t.width - w).abs() >= 1.0 {
                        t.width = w;
                    }
                })
                .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                    let t = at(s);
                    let (ours, changed) = t.key(ev, &keys, tx.clock());
                    if changed && let Some(id) = t.chosen.clone() {
                        tell(s, &id, tx);
                    }
                    ours
                });
        }

        if t.open && !disabled {
            let mut kit = k.kit.clone();
            let two = self.options.iter().any(|o| !o.about.is_empty());
            kit.metrics.popup_row = Some(PopupRowMetrics { height: if two { 44.0 } else { 32.0 }, radius: (k.geometry.radius - 3.0).max(3.0) });
            let items = self.options.iter().map(|o| {
                let about = (!o.about.is_empty()).then(|| text(o.about.clone()).font(small(400.0)).color(k.c.text_weak).truncate());
                let words = col().min_w(0.0).child(text(o.label.clone()).font(ui(400.0)).color(k.c.text_strong).truncate()).children(about);
                let item = PopupItem::new(o.id.clone(), o.label.clone()).label_with(words).disabled(o.disabled);
                let item = if let Some(i) = o.icon { item.leading(glyph(i, 16.0, k.c.text_weak)) } else { item };
                if Some(&o.id) == t.chosen.as_ref() { item.trailing(tick(k, 14.0, 1.8, k.accent)) } else { item }
            });
            let (hover, close, pick) = (self.at.clone(), self.at.clone(), self.at.clone());
            PopupList::new(self.key.clone(), format!("{}-trigger", self.key))
                .anchored(format!("{}-trigger", self.key), Side::Bottom, Align::Start, 6.0)
                .label(self.field.name())
                .width(t.width.max(180.0))
                .max_height(288.0)
                .items(items.collect::<Vec<_>>())
                .active(active)
                .on_active(move |s: &mut S, i| hover(s).active = Some(i))
                .on_close(move |s: &mut S| close(s).open = false)
                .on_choose(move |s: &mut S, id, tx| {
                    let i = rows.iter().position(|(o, ..)| o == id);
                    if pick(s).take(i, &rows) {
                        tell(s, id, tx);
                    }
                })
                .build(&kit, layer);
        }
        self.field.around(k, format!("{}-field", self.key), trigger)
    }
}

/// A field that opens something: rune-kit's select field, keyed `{key}-trigger`, with an icon before
/// its value and the ring every other field has. `{key}-content` is what it opens.
#[allow(clippy::too_many_arguments)] // every opening field says all of it
pub(crate) fn opener<S: 'static>(k: &Skin, key: &str, field: &FormField, size: Size, open: bool, value: Option<&str>, placeholder: &str, icon: Option<&'static Icon>, toggle: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let mut kit = k.kit.clone();
    kit.ty.ui_compact = ui(400.0);
    let e = rune_kit::Select::new::<&str>(key, &[]).label(field.name()).placeholder(placeholder).current(value).appearance(SelectAppearance::Field).fill().open(open && !field.is_disabled()).invalid(field.is_invalid()).disabled(field.is_disabled()).on_toggle_tx(toggle).trigger(&kit);
    let e = e.h(size.button().0 + 4.0).radius(k.geometry.field_radius).description(field.about()).invalid(field.is_invalid()).controls(format!("{key}-content"));
    let (width, offset) = (k.geometry.focus_width, k.geometry.focus_offset);
    let e = if field.is_invalid() && !field.is_disabled() { e.outline(width, offset, k.c.danger.fg) } else { e.focus_visible_within_ring(width, offset, k.c.border_focus) };
    match icon {
        Some(i) => e.pl(26.0).child(row().key("icon").pin(Some(11.0), Some(0.0), None, Some(0.0)).center_y().a11y_hidden().child(glyph(i, 16.0, k.c.text_weak))),
        None => e.pl(4.0),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        site: SelectState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let options = [("nb", "North basin"), ("sb", "South basin"), ("mh", "Main hall"), ("ne", "New extension"), ("st", "Stores")].map(|(id, l)| SelectOption::new(id, l).about("Site").disabled(id == "mh"));
        let mut layer = Vec::new();
        let e = Select::new("site", FormField::new("Site"), options, &s.site, |s: &mut Host| &mut s.site).on_change(|s, id, _| s.told.push(id.into())).build(&skin(), &mut layer);
        rune_kit::root(e, layer)
    }

    fn open(chosen: Option<&str>) -> Window<Host> {
        window(Host { site: SelectState::new(chosen), told: Vec::new() }, view, |_, _, _| false)
    }

    #[test]
    fn the_pointer_opens_it_and_chooses() {
        let mut w = open(None);
        assert!(w.shows("Choose…"));
        w.press("Site");
        w.wait(0.3);
        w.press("Main hall");
        assert!(w.rt.state.site.is_open(), "one out of reach does nothing");
        w.press("South basin");
        w.wait(0.3);
        assert_eq!((w.rt.state.site.chosen(), w.rt.state.site.is_open(), w.rt.state.told.clone()), (Some("sb"), false, vec!["sb".to_owned()]));
        assert!(w.shows("South basin"));
    }

    #[test]
    fn the_keys_move_past_what_is_out_of_reach_and_escape_keeps_the_choice() {
        let mut w = open(Some("sb"));
        w.tab_to("Site");
        for key in [Key::Enter, Key::Down, Key::Down] {
            w.key(key);
        }
        w.key(Key::Escape);
        assert_eq!((w.rt.state.site.chosen(), w.rt.state.site.is_open(), w.focused().as_str()), (Some("sb"), false, "Site"));
        for key in [Key::Down, Key::Down, Key::Enter] {
            w.key(key);
        }
        assert_eq!(w.rt.state.site.chosen(), Some("ne"));
        for key in [Key::Text(" ".into()), Key::Home, Key::Up, Key::Enter] {
            w.key(key);
        }
        assert_eq!((w.rt.state.site.chosen(), w.rt.state.told.clone()), (Some("nb"), vec!["ne".to_owned(), "nb".to_owned()]));
    }

    #[test]
    fn letters_jump_open_or_closed() {
        let mut w = open(None);
        w.tab_to("Site");
        w.key(Key::Text("n".into()));
        assert_eq!(w.rt.state.site.chosen(), Some("nb"));
        w.wait(1.0);
        w.key(Key::Text("n".into()));
        assert_eq!(w.rt.state.site.chosen(), Some("ne"), "the same letter goes on to the next");
        w.key(Key::Text("o".into()));
        assert_eq!(w.rt.state.site.chosen(), Some("nb"), "typed at once, they are one word");
        w.wait(1.0);
        w.key(Key::Enter);
        w.key(Key::Text("s".into()));
        w.key(Key::Text("t".into()));
        w.key(Key::Enter);
        assert_eq!(w.rt.state.site.chosen(), Some("st"));
    }

    #[test]
    fn a_list_that_gets_shorter_while_it_is_open_does_no_harm() {
        fn short(s: &Host, _: &mut Cx<Host>) -> El {
            let options = ["North basin", "South basin", "Main hall", "Stores"].into_iter().take(if s.told.is_empty() { 4 } else { 2 }).map(|l| SelectOption::new(l, l));
            let mut layer = Vec::new();
            let e = Select::new("site", FormField::new("Site"), options, &s.site, |s: &mut Host| &mut s.site).build(&skin(), &mut layer);
            rune_kit::root(e, layer)
        }
        let mut w = window(Host { site: SelectState::new(None), told: Vec::new() }, short, |_, _, _| false);
        w.tab_to("Site");
        w.key(Key::Enter);
        w.key(Key::End);
        assert_eq!(w.rt.state.site.active, Some(3));
        w.rt.update(|s, _| s.told.push("shorter".into()));
        w.wait(0.1);
        w.key(Key::Up);
        w.key(Key::Enter);
        assert_eq!(w.rt.state.site.chosen(), Some("South basin"), "up from past the end is the last");
    }
}
