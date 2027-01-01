//! Entity card: one entity at a glance, on a [`Card`]: its name, what it is, and a few of its values by
//! the names people read. [`EntityCard::of`] makes one from a record and the application's
//! description, with labels in place of identifiers and without what is hidden or secret.

use super::{Card, RichText, Style, small, ui};
use crate::description::{AppDescription, Display, Editor, noun};
use crate::render::Skin;
use crate::transport::{related, show};
use digitalrust_client_core::transport::Record;
use rune::{El, Tx, col, row, text};
use std::rc::Rc;

/// How many values a card made from a record shows.
const FACTS: usize = 4;

/// A named value of an [`EntityCard`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fact {
    caption: String,
    value: String,
    rich: bool,
}

type Open<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// The card; a builder that ends in [`EntityCard::build`]. `key` is unique in the window.
pub struct EntityCard<S> {
    key: String,
    kind: String,
    name: String,
    facts: Vec<Fact>,
    picture: Option<El>,
    action: Option<El>,
    selected: bool,
    style: Style,
    on_open: Option<Open<S>>,
}

impl<S: 'static> EntityCard<S> {
    /// `kind` says what it is ("Pump"), `name` which one.
    pub fn new(key: impl Into<String>, kind: impl Into<String>, name: impl Into<String>) -> Self {
        EntityCard { key: key.into(), kind: kind.into(), name: name.into(), facts: Vec::new(), picture: None, action: None, selected: false, style: Style::default(), on_open: None }
    }

    /// The card of `record`: its label, its type in words, and at most four values: the columns the
    /// description chose for its List Report, else what it points at and holds. An entity without a label is "Unnamed", never its identifier.
    pub fn of(key: impl Into<String>, desc: &AppDescription, record: &Record) -> Self {
        let ty = record.entity_type.as_str();
        let name = desc.label(record).map(|l| desc.short_label(ty, &l)).filter(|l| !l.is_empty()).unwrap_or_else(|| "Unnamed".into());
        let mut card = EntityCard::new(key, sentence(&noun(ty)), name);
        let chosen = desc.columns.iter().find(|(t, _)| *t == ty).map(|(_, names)| names.clone());
        // Without a choice of columns: what it points at, then its own values, as far as there are any.
        let picked = chosen.is_some();
        let names = chosen.unwrap_or_else(|| desc.model.sides(ty).filter(|s| s.far.navigable && s.far.max == Some(1)).map(|s| s.far.role).chain(desc.model.values(ty).map(|v| v.name)).collect());
        for name in names {
            let hint = desc.hint_of(ty, name);
            let editor = hint.and_then(|h| h.editor.as_ref());
            // A picture belongs in its own place, and the host knows how to load it.
            if desc.label_attribute(ty) == Some(name) || desc.hidden(ty, name) || editor == Some(&Editor::Secret) || desc.display_of(ty, name) == Display::Image {
                continue;
            }
            let value = match related(record, name) {
                Some(far) => far.into_iter().map(|(_, label)| label).collect::<Vec<_>>().join(", "),
                None if editor == Some(&Editor::RichText) => record.values.get(name).map(show).unwrap_or_default(),
                None => desc.shown(ty, name, &record.values.get(name).map(show).unwrap_or_default()),
            };
            if value.is_empty() && !picked {
                continue;
            }
            card.facts.push(Fact { caption: desc.caption(ty, name), value, rich: editor == Some(&Editor::RichText) });
            if card.facts.len() == FACTS {
                break;
            }
        }
        card
    }

    /// A value under `caption`; an empty one reads "—".
    pub fn fact(mut self, caption: impl Into<String>, value: impl Into<String>) -> Self {
        self.facts.push(Fact { caption: caption.into(), value: value.into(), rich: false });
        self
    }

    /// What it looks like: an avatar, a thumbnail, an icon, before its name.
    pub fn picture(mut self, e: El) -> Self {
        self.picture = Some(e);
        self
    }

    /// Something at the end of the name's line: a badge, a menu.
    pub fn action(mut self, e: El) -> Self {
        self.action = Some(e);
        self
    }

    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The whole card opens it. What stands in [`EntityCard::action`] keeps its own press.
    pub fn on_open(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_open = Some(Rc::new(f));
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let facts = self.facts.iter().enumerate().map(|(i, f)| {
            let caption = text(f.caption.clone()).font(small(400.0)).color(k.c.text_weak).truncate();
            let words = |t: String, ink| text(t).font(ui(400.0)).color(ink);
            let value = match f.value.as_str() {
                "" => words("—".into(), k.c.text_weak),
                _ if f.rich => RichText::new(&f.value).first(1).build::<S>(k),
                v => words(v.to_owned(), k.c.text_strong).truncate().help_when_truncated(v.to_owned()),
            };
            // Two beside each other where there is room.
            col().key(format!("fact{i}")).w(120.0).grow(1.0).min_w(120.0).gap(1.0).child(caption).child(value)
        });
        let body = (!self.facts.is_empty()).then(|| row().w_full().flex_wrap().gap(12.0).items_start().children(facts));
        let mut card = Card::new(self.key, self.name).description(self.kind).selected(self.selected).style(self.style);
        if let Some(e) = self.picture {
            card = card.icon(e);
        }
        if let Some(e) = self.action {
            card = card.action(e);
        }
        if let Some(e) = body {
            card = card.body(e);
        }
        if let Some(f) = self.on_open {
            card = card.on_press(move |s: &mut S, tx| f(s, tx));
        }
        card.build(k)
    }
}

/// `words` with its first letter large.
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use crate::description::Hint;
    use crate::transport::pack;
    use digitalrust_core::id::Id;
    use digitalrust_core::concept::Value;
    use rune::Cx;
    use std::collections::BTreeMap;

    fn movie(name: Option<&str>) -> Record {
        let mut values = digitalrust_core::concept::Fields::new();
        if let Some(name) = name {
            values.insert("name".into(), Value::text(name));
        }
        values.insert("runtime".into(), Value::Int(97));
        pack(&mut values, "director", &[(Id::from_text("d-17"), "Lea Roy".into())]);
        Record { id: Id::from_text("m-4"), entity_type: "Movie".into(), values, related: BTreeMap::new() }
    }

    struct Host {
        opened: u32,
        record: Record,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        EntityCard::of("card", crate::filmology::description(), &s.record).on_open(|s: &mut Host, _| s.opened += 1).build(&skin())
    }

    fn open(record: Record) -> Window<Host> {
        window(Host { opened: 0, record }, view, |_, _, _| false)
    }

    #[test]
    fn a_record_shows_by_its_label_with_labels_for_what_it_points_at() {
        let mut w = open(movie(Some("Night Ferry")));
        for words in ["Night Ferry", "Movie", "Lea Roy"] {
            assert!(w.shows(words), "{words}: {:?}", w.drawn());
        }
        assert!(!w.shows("m-4") && !w.shows("d-17"), "no identifiers: {:?}", w.drawn());
        w.press("Night Ferry");
        assert_eq!(w.rt.state.opened, 1);
        assert!(open(movie(None)).shows("Unnamed"));
    }

    #[test]
    fn what_is_secret_or_hidden_stays_out() {
        let desc = AppDescription::crud("Films", "films", crate::filmology::description().model, "Films", &["Movie"]).hint("Movie", "runtime", Hint::editor(Editor::Secret));
        let card: EntityCard<()> = EntityCard::of("card", &desc, &movie(Some("Night Ferry")));
        assert!(card.facts.iter().all(|f| f.value != "97"), "{:?}", card.facts);
        let desc = desc.hint("Movie", "director", Hint::hidden());
        let card: EntityCard<()> = EntityCard::of("card", &desc, &movie(Some("Night Ferry")));
        assert!(card.facts.iter().all(|f| f.value != "Lea Roy"), "{:?}", card.facts);
    }
}
