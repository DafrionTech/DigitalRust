//! Tag input: several values in one field, as chips, in a [`FormField`]. Return, a comma or Tab adds
//! what was typed, a pasted list becomes many chips at once, a value that fails the check stays in the
//! field with the reason, and a repeated one lights the chip it repeats. Backspace in the empty field
//! marks the last chip and then takes it out; the arrow keys walk the chips.

use super::form_field::FormField;
use super::icons::icon;
use super::{Lens, Moment, glide, glyph, pop, pressable, small, soft, ui, wash};
use crate::render::Skin;
use rune::{ClipboardContent, El, Icon, Key, KeyEvent, LiveRegion, ScrollSpec, TextEdit, Tx, el, row, text, text_input};
use std::rc::Rc;

icon!(CROSS, "2", r#"<path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/>"#);

/// How long a repeated chip is lit.
const LIT: f64 = 0.7;

/// The tags of a [`TagInput`], and what is being typed.
#[derive(Clone, Default)]
pub struct TagInputState {
    tags: Vec<String>,
    edit: TextEdit,
    /// The words last put into the field, which `problem` is about.
    left: String,
    problem: String,
    /// Backspace marked the last chip; once more takes it out.
    armed: bool,
    lit: String,
    shown: Moment,
}

impl TagInputState {
    pub fn new(tags: impl IntoIterator<Item = impl Into<String>>) -> TagInputState {
        TagInputState { tags: tags.into_iter().map(Into::into).collect(), ..TagInputState::default() }
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// Other tags, set by the host.
    pub fn set_tags(&mut self, tags: Vec<String>) {
        self.tags = tags;
    }

    /// Ends the light on a repeated chip.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.shown.poll(now, tx)
    }

    fn write(&mut self, words: String) {
        self.edit.replace_text(words.clone());
        self.left = words;
    }

    /// Adds every good value in `words`. What fails stays in the field, ahead of `rest`, with the
    /// reason. The number added.
    fn add(&mut self, words: &str, rest: &str, rules: &Rules, tx: &mut Tx) -> usize {
        let before = self.tags.len();
        let (mut left, mut why) = (Vec::new(), String::new());
        for tag in words.split(|c| rules.splits(c)).map(|w| (rules.tidy)(w)).filter(|w| !w.is_empty()) {
            let wrong = match (rules.check)(&tag) {
                Err(why) => why,
                Ok(()) if self.tags.contains(&tag) => {
                    self.lit = tag;
                    self.shown.start(LIT, tx);
                    continue;
                }
                Ok(()) if rules.max.is_some_and(|max| self.tags.len() >= max) => format!("Up to {} at a time", rules.max.unwrap_or_default()),
                Ok(()) => {
                    self.tags.push(tag);
                    continue;
                }
            };
            left.push(tag);
            if why.is_empty() {
                why = wrong;
            }
        }
        left.extend((!rest.is_empty()).then(|| rest.to_owned()));
        self.write(left.join(if rules.on_space { " " } else { ", " }));
        self.problem = why;
        let added = self.tags.len() - before;
        match added {
            0 => {}
            1 => tx.announce(format!("{} added", self.tags[before]), LiveRegion::Polite),
            n => tx.announce(format!("{n} added"), LiveRegion::Polite),
        }
        added
    }

    fn remove(&mut self, i: usize, tx: &mut Tx) {
        let tag = self.tags.remove(i);
        self.armed = false;
        tx.announce(format!("{tag} removed"), LiveRegion::Polite);
    }
}

/// What a tag must be, or why it is not.
type Check = Rc<dyn Fn(&str) -> Result<(), String>>;

/// How typed words become tags.
#[derive(Clone)]
struct Rules {
    check: Check,
    tidy: Rc<dyn Fn(&str) -> String>,
    on_space: bool,
    max: Option<usize>,
}

impl Rules {
    fn splits(&self, c: char) -> bool {
        matches!(c, ',' | ';' | '\n') || (self.on_space && c.is_whitespace())
    }
}

type Change<S> = Rc<dyn Fn(&mut S, &[String], &mut Tx)>;

/// A field for several values. `key` is unique in the window.
pub struct TagInput<'a, S> {
    key: String,
    state: &'a TagInputState,
    at: Lens<S, TagInputState>,
    field: FormField,
    placeholder: String,
    initials: bool,
    rules: Rules,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> TagInput<'a, S> {
    pub fn new(key: impl Into<String>, field: FormField, state: &'a TagInputState, at: impl Fn(&mut S) -> &mut TagInputState + 'static) -> Self {
        let rules = Rules { check: Rc::new(|_| Ok(())), tidy: Rc::new(|w| w.trim().to_owned()), on_space: false, max: None };
        TagInput { key: key.into(), state, at: Rc::new(at), field, placeholder: "Add…".into(), initials: false, rules, on_change: None }
    }

    /// Shown while it holds nothing; "Add…" unless set.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Looks at a value before it becomes a chip; the error says what is wrong with it.
    pub fn check(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.rules.check = Rc::new(f);
        self
    }

    /// Cleans a value before it is checked; trims it unless set.
    pub fn tidy(mut self, f: impl Fn(&str) -> String + 'static) -> Self {
        self.rules.tidy = Rc::new(f);
        self
    }

    /// A space ends a value too: right for addresses and single words, wrong for names.
    pub fn split_on_space(mut self) -> Self {
        self.rules.on_space = true;
        self
    }

    /// At most `n`, with "2/5" under the field.
    pub fn max(mut self, n: usize) -> Self {
        self.rules.max = Some(n);
        self
    }

    /// The first letter of each in a disc before it, for people.
    pub fn initials(mut self) -> Self {
        self.initials = true;
        self
    }

    pub fn on_change(mut self, f: impl Fn(&mut S, &[String], &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    fn chip_key(&self, tag: &str) -> String {
        format!("{}-tag-{tag}", self.key)
    }

    fn input_key(&self) -> String {
        format!("{}-input", self.key)
    }

    /// Tells the host the tags as they are now.
    fn tell(&self) -> impl Fn(&mut S, &mut Tx) + Clone + 'static {
        let (at, told) = (self.at.clone(), self.on_change.clone());
        move |s, tx| {
            if let Some(f) = &told {
                let tags = at(s).tags.clone();
                f(s, &tags, tx);
            }
        }
    }

    pub fn build(self, k: &Skin) -> El {
        let t = self.state;
        let disabled = self.field.is_disabled();
        let field = if t.problem.is_empty() || self.field.is_invalid() { self.field.clone() } else { self.field.clone().error(t.problem.clone()) };
        let field = match self.rules.max {
            Some(max) => field.count(t.tags.len(), max),
            None => field,
        };
        let chips = t.tags.iter().enumerate().map(|(i, tag)| self.chip(k, i, tag, disabled));
        let to = self.input_key();
        let mut boxed = row().key("box").w_full().min_h(32.0).max_h(156.0).scroll(ScrollSpec { stick_bottom: false }).px(4.0).py(4.0).gap(4.0).flex_wrap().center_y().radius(k.geometry.field_radius).fill(k.c.bg_base).motion(glide(k)).children(chips).child(self.input(k, &field));
        let (width, offset) = (k.geometry.focus_width, k.geometry.focus_offset);
        boxed = if field.is_invalid() && !disabled { boxed.outline(width, offset, k.c.danger.fg) } else { k.elevate(boxed, k.elevation.input()).focus_within_ring(width, offset, k.c.border_focus) };
        // Its empty space is part of the field.
        boxed = if disabled { boxed.layer_opacity(0.5) } else { boxed.preserve_focus_on_press(true).on_press_tx(move |_: &mut S, tx| tx.focus(to.clone(), false)) };
        field.around(k, self.key, boxed)
    }

    fn input(&self, k: &Skin, field: &FormField) -> El {
        let t = self.state;
        let full = self.rules.max.is_some_and(|max| t.tags.len() >= max);
        let hint = match () {
            () if full => "",
            () if t.tags.is_empty() => &self.placeholder,
            () => "Add more…",
        };
        let (rules, tell, last) = (self.rules.clone(), self.tell(), t.tags.last().map(|tag| self.chip_key(tag)));
        // Turns `words` into chips, with `rest` left to be typed on.
        let at = self.at.clone();
        let add = move |s: &mut S, words: &str, rest: &str, tx: &mut Tx| {
            let added = at(s).add(words, rest, &rules, tx) > 0;
            if added {
                tell(s, tx);
            }
            added
        };
        let (edit, changed, keyed, pasted, left) = (self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone(), self.at.clone());
        let (typed, entered, dropped, ended, tell) = (add.clone(), add.clone(), add.clone(), add, self.tell());
        let (type_rules, key_rules, paste_rules) = (self.rules.clone(), self.rules.clone(), self.rules.clone());
        text_input(&t.edit, ui(400.0))
            .single_line()
            .key(self.input_key())
            .grow(1.0)
            .min_w(80.0)
            .h(24.0)
            .px(6.0)
            .py(2.0)
            .color(k.c.text_base)
            .placeholder(hint, k.c.text_faint)
            .caret(k.c.text_base, k.selection())
            .no_focus_ring()
            .label(field.name())
            .description(field.about())
            .invalid(field.is_invalid())
            .disabled(field.is_disabled())
            // A full field still hears Backspace and the arrow keys.
            .read_only(full)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_input_change(move |s: &mut S, tx| {
                let t = changed(s);
                // A paste that became chips ends here too, with what it left.
                if t.edit.text == t.left {
                    return;
                }
                t.armed = false;
                t.problem.clear();
                let words = t.edit.text.clone();
                // A separator just typed turns what stands before it into chips; one further off is
                // between refused values, one of which is being corrected.
                let caret = t.edit.range().0;
                if words[..caret].ends_with(|c| type_rules.splits(c))
                    && let Some(i) = words.rfind(|c| type_rules.splits(c))
                {
                    typed(s, &words[..i], words[i..].trim_start_matches(|c| type_rules.splits(c)), tx);
                }
            })
            .on_input_paste(move |s: &mut S, content: &ClipboardContent, tx| {
                let list = content.text().trim();
                let is_list = list.contains(|c| paste_rules.splits(c));
                if is_list {
                    let words = format!("{},{list}", pasted(s).edit.text);
                    dropped(s, &words, "", tx);
                }
                is_list
            })
            .on_input_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let t = keyed(s);
                let armed = std::mem::take(&mut t.armed);
                let words = t.edit.text.clone();
                let typing = !words.trim().is_empty();
                match &ev.key {
                    _ if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || t.edit.is_composing() => return false,
                    // Tab goes on to the next control when it added nothing.
                    Key::Tab if typing && !ev.mods.shift => return entered(s, &words, "", tx),
                    Key::Enter if typing && !ev.mods.shift => {
                        entered(s, &words, "", tx);
                    }
                    Key::Text(c) if c.chars().all(|c| key_rules.splits(c)) => {
                        entered(s, &words, "", tx);
                    }
                    // The first press marks the last chip, the second takes it out.
                    Key::Backspace if words.is_empty() && !t.tags.is_empty() => {
                        if armed {
                            let last = t.tags.len() - 1;
                            t.remove(last, tx);
                            tell(s, tx);
                        } else {
                            t.armed = true;
                        }
                    }
                    Key::Left if t.edit.range() == (0, 0) && last.is_some() => tx.focus(last.clone().unwrap_or_default(), true),
                    Key::Escape if !words.is_empty() => {
                        t.write(String::new());
                        t.problem.clear();
                    }
                    _ => return false,
                }
                true
            })
            .on_focus_change(move |s: &mut S, focused, tx| {
                let t = left(s);
                t.armed = false;
                let words = t.edit.text.clone();
                if !focused && !words.trim().is_empty() {
                    ended(s, &words, "", tx);
                }
            })
    }

    fn chip(&self, k: &Skin, i: usize, tag: &str, disabled: bool) -> El {
        let t = self.state;
        let (marked, lit) = (t.armed && i + 1 == t.tags.len(), t.shown.shows() && t.lit == tag);
        let disc = self.initials.then(|| {
            let first: String = tag.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            el().key("disc").size(18.0, 18.0).radius(9.0).fill(k.c.text_strong.alpha(0.12)).center().child(text(first).font(small(500.0)).color(k.c.text_weak))
        });
        let ground = match () {
            () if lit => soft(k, k.accent).alpha(0.35),
            () if marked => k.c.text_strong.alpha(0.2),
            () => wash(k),
        };
        let mut e = row().key(self.chip_key(tag)).role("listitem").label(tag).h(24.0).max_w(f32::MAX).min_w(0.0).pl(if disc.is_some() { 3.0 } else { 8.0 }).pr(if disabled { 8.0 } else { 3.0 }).gap(5.0).center_y().radius((k.geometry.radius * 0.6).round()).fill(ground).border(1.0, if lit { k.accent } else { k.divider }).motion(glide(k)).transition(pop(k)).children(disc);
        e = super::ring(e, k, 0.0).child(text(tag.to_owned()).key("words").font(ui(400.0)).color(k.c.text_strong).truncate().help_when_truncated(tag).a11y_hidden());
        if disabled {
            return e;
        }
        let (at, tell, back) = (self.at.clone(), self.tell(), self.input_key());
        let cross = pressable(el().key("remove").size(18.0, 18.0).center().radius(4.0), k, format!("Remove {tag}")).focusable(false).preserve_focus_on_press(true).child(glyph(&CROSS, 10.0, k.c.text_weak)).on_press_tx(move |s: &mut S, tx| {
            at(s).remove(i, tx);
            tell(s, tx);
            tx.focus(back.clone(), false);
        });
        let near = |i: Option<usize>| i.and_then(|i| t.tags.get(i)).map(|tag| self.chip_key(tag));
        let (before, after, input) = (near(i.checked_sub(1)), near(Some(i + 1)).unwrap_or_else(|| self.input_key()), self.input_key());
        let (at, tell) = (self.at.clone(), self.tell());
        // Tab goes to the field, and the arrow keys from there to the chips.
        e.focusable(true)
            .tab_index(-1)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx| {
                let to = match ev.key {
                    Key::Left => before.clone(),
                    Key::Right => Some(after.clone()),
                    Key::Backspace | Key::Delete => {
                        at(s).remove(i, tx);
                        tell(s, tx);
                        Some(after.clone())
                    }
                    Key::Escape | Key::End => Some(input.clone()),
                    _ => return false,
                };
                if let Some(to) = to {
                    tx.focus(to, true);
                }
                true
            })
            .child(cross)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, col};

    struct Host {
        to: TagInputState,
        told: usize,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let check = |w: &str| if w.contains('@') { Ok(()) } else { Err(format!("{w} is no address")) };
        let e = TagInput::new("to", FormField::new("Send to"), &s.to, |s: &mut Host| &mut s.to).split_on_space().max(4).check(check).tidy(|w| w.trim().to_lowercase()).on_change(|s, _, _| s.told += 1);
        let k = &skin();
        col().child(e.build(k)).child(super::super::small_button(k, "Next", None, super::super::Weight::Quiet))
    }

    fn open(tags: &[&str]) -> Window<Host> {
        let mut w = window(Host { to: TagInputState::new(tags.iter().copied()), told: 0 }, view, |s, now, tx| s.to.poll(now, tx));
        w.tab_to("Send to");
        w
    }

    fn keys(w: &mut Window<Host>, words: &str) {
        for c in words.chars() {
            w.key(Key::Text(c.to_string()));
        }
    }

    #[test]
    fn return_a_comma_and_leaving_add_what_was_typed() {
        let mut w = open(&[]);
        keys(&mut w, "Lea@x.ca,");
        keys(&mut w, "jo@x.ca");
        w.key(Key::Enter);
        keys(&mut w, "mo@x.ca");
        w.key(Key::Tab);
        assert_eq!(w.rt.state.to.tags(), ["lea@x.ca", "jo@x.ca", "mo@x.ca"]);
        assert_eq!(w.focused(), "Send to", "Tab with words in it adds them and stays");
        keys(&mut w, "si@x.ca");
        w.press("Next");
        w.wait(0.1);
        assert_eq!((w.rt.state.to.tags().len(), w.rt.state.told), (4, 4));
        assert!(w.shows("4/4"));
    }

    #[test]
    fn a_list_is_split_and_what_fails_stays_with_the_reason() {
        let mut w = open(&["jo@x.ca"]);
        w.rt.paste("lea@x.ca; nobody\njo@x.ca, mo@x.ca");
        w.rt.frame(0.0);
        w.wait(0.1);
        assert_eq!(w.rt.state.to.tags(), ["jo@x.ca", "lea@x.ca", "mo@x.ca"]);
        assert_eq!(w.rt.state.to.edit.text, "nobody");
        assert!(w.shows("nobody is no address"), "{:?}", w.drawn());
        assert!(w.rt.state.to.shown.shows(), "and the repeated one is lit");
        w.key(Key::Backspace);
        w.wait(1.0);
        assert!(!w.shows("nobody is no address") && !w.rt.state.to.shown.shows());
        w.key(Key::Escape);
        assert_eq!(w.rt.state.to.edit.text, "");
    }

    #[test]
    fn backspace_marks_then_removes_and_the_arrows_walk_the_chips() {
        let mut w = open(&["a@x.ca", "b@x.ca", "c@x.ca"]);
        w.key(Key::Backspace);
        assert_eq!(w.rt.state.to.tags().len(), 3, "marked, not gone");
        w.key(Key::Backspace);
        assert_eq!(w.rt.state.to.tags(), ["a@x.ca", "b@x.ca"]);
        w.key(Key::Left);
        w.key(Key::Left);
        assert_eq!(w.focused(), "a@x.ca");
        w.key(Key::Delete);
        w.wait(0.1);
        assert_eq!((w.rt.state.to.tags(), w.focused().as_str()), (&["b@x.ca".to_owned()][..], "b@x.ca"));
        w.key(Key::Right);
        assert_eq!(w.focused(), "Send to");
        w.press("Remove b@x.ca");
        assert!(w.rt.state.to.tags().is_empty());
    }

    #[test]
    fn what_was_refused_is_corrected_where_it_stands() {
        let mut w = open(&[]);
        w.rt.paste("nobody nowho");
        w.rt.frame(0.0);
        assert_eq!(w.rt.state.to.edit.text, "nobody nowho");
        w.rt.update(|s, _| s.to.edit.set_caret(6));
        keys(&mut w, "@x.ca");
        assert_eq!((w.rt.state.to.tags().len(), w.rt.state.to.edit.text.as_str()), (0, "nobody@x.ca nowho"));
        w.key(Key::Enter);
        assert_eq!((w.rt.state.to.tags(), w.rt.state.to.edit.text.as_str()), (&["nobody@x.ca".to_owned()][..], "nowho"));
        w.key(Key::Tab);
        assert_eq!(w.focused(), "Next", "Tab goes on when it added nothing");
    }
}
