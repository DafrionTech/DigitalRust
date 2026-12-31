//! Entity tree: entities under the ones they belong to, as a [`TreeView`]. [`EntityTree`] keeps the rows:
//! filled from records and the role in which each names the one above it, by labels, sorted as
//! people sort names. Filling it again keeps what is open and where the person is. An entity whose
//! parent is not among the records stands at the top, and so does one of a ring of parents, so none is
//! ever lost from view.

use super::{TreeNode, TreeView};
use crate::description::AppDescription;
use crate::render::Skin;
use digitalrust_client_core::transport::Record;
use digitalrust_core::id::Id;
use rune::{El, Icon, Tx};
use rune_kit::search::Fold;
use rune_kit::{TreeModel, natural_cmp};
use std::collections::{HashMap, HashSet};

/// One entity before it is a row.
#[derive(Clone, Debug)]
pub struct EntityRow {
    id: String,
    parent: Option<String>,
    label: String,
    icon: Option<&'static Icon>,
}

impl EntityRow {
    pub fn new(id: impl Into<String>, parent: Option<&str>, label: impl Into<String>) -> EntityRow {
        EntityRow { id: id.into(), parent: parent.map(str::to_owned), label: label.into(), icon: None }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The rows of a tree of entities, what is open, and where the person is.
#[derive(Default)]
pub struct EntityTree {
    rows: TreeModel<TreeNode>,
    query: String,
}

impl EntityTree {
    /// Fills it from `records`. `roles` says for each type the to-one role that names its parent; a
    /// type that is not in it stands at the top.
    pub fn fill<'a>(&mut self, desc: &AppDescription, records: impl IntoIterator<Item = &'a Record>, roles: &[(&str, &str)]) {
        let rows = records.into_iter().map(|r| {
            let role = roles.iter().find(|(ty, _)| *ty == r.entity_type).map(|(_, role)| *role);
            let parent = role.and_then(|role| r.related.get(role)?.first()).map(Id::as_str);
            let label = desc.label(r).map(|l| desc.short_label(&r.entity_type, &l)).filter(|l| !l.is_empty()).unwrap_or_else(|| "Unnamed".into());
            EntityRow::new(r.id.as_str(), parent, label)
        });
        self.set(rows.collect::<Vec<_>>());
    }

    /// Fills it from rows of the host's own making, in any order.
    pub fn set(&mut self, rows: impl IntoIterator<Item = EntityRow>) {
        let mut rows: Vec<EntityRow> = rows.into_iter().collect();
        rows.sort_by(|a, b| natural_cmp(&a.label, &b.label).then_with(|| a.id.cmp(&b.id)));
        let parents: HashMap<&str, Option<&str>> = rows.iter().map(|r| (r.id.as_str(), r.parent.as_deref())).collect();
        // Up from each entity: an unknown parent, or coming round again, ends the way at the top.
        let top: HashSet<&str> = rows
            .iter()
            .filter(|r| {
                let mut at = r.parent.as_deref();
                let mut steps = 0;
                while let Some(id) = at {
                    if id == r.id {
                        return true;
                    }
                    let Some(next) = parents.get(id) else { return steps == 0 };
                    at = *next;
                    steps += 1;
                    if steps > parents.len() {
                        return false;
                    }
                }
                steps == 0
            })
            .map(|r| r.id.as_str())
            .collect();
        let mut under: HashMap<&str, Vec<&EntityRow>> = HashMap::new();
        for r in rows.iter().filter(|r| !top.contains(r.id.as_str())) {
            under.entry(r.parent.as_deref().unwrap_or_default()).or_default().push(r);
        }

        let mut tree = TreeModel::new();
        // Parents before their children, whatever the depth.
        let mut next: Vec<(Option<&str>, &EntityRow)> = rows.iter().filter(|r| top.contains(r.id.as_str())).rev().map(|r| (None, r)).collect();
        while let Some((parent, r)) = next.pop() {
            let inside = under.get(r.id.as_str()).map_or(&[][..], Vec::as_slice);
            let node = TreeNode::new(r.label.clone());
            let node = if let Some(i) = r.icon { node.icon(i) } else { node };
            tree.insert(parent, r.id.clone(), if inside.is_empty() { node } else { node.meta(inside.len().to_string()) });
            next.extend(inside.iter().rev().map(|child| (Some(r.id.as_str()), *child)));
        }
        for r in &rows {
            if self.rows.is_expanded(&r.id) {
                tree.set_expanded(&r.id, true);
            }
        }
        if let Some(at) = self.rows.cursor().filter(|id| tree.contains(id)).map(str::to_owned) {
            tree.select(&at);
        }
        self.rows = tree;
        self.find(&self.query.clone());
    }

    /// Shows the entities whose name holds `query`, with those above them; all for an empty one.
    pub fn find(&mut self, query: &str) {
        self.query = query.trim().to_owned();
        if self.query.is_empty() {
            self.rows.clear_filter();
        } else {
            let query = self.query.clone();
            self.rows.filter(move |n| Fold::default().contains(&n.label, &query));
        }
    }

    /// The entity the person is on.
    pub fn chosen(&self) -> Option<&str> {
        self.rows.cursor()
    }

    /// Goes to entity `id`, with those above it open.
    pub fn choose(&mut self, id: &str) {
        self.rows.expand_to(id);
        self.rows.select(id);
    }

    /// The rows, for [`TreeView`] and to open and close them.
    pub fn rows(&self) -> &TreeModel<TreeNode> {
        &self.rows
    }

    pub fn rows_mut(&mut self) -> &mut TreeModel<TreeNode> {
        &mut self.rows
    }

    /// The tree. `name` says what it holds, `get` and `get_mut` find its rows in the host
    /// ([`EntityTree::rows`]), `on_choose` is told the entity the person went to. Give it a height.
    pub fn view<S: 'static>(s: &S, k: &Skin, name: impl Into<String>, get: fn(&S) -> &TreeModel<TreeNode>, get_mut: fn(&mut S) -> &mut TreeModel<TreeNode>, on_choose: impl Fn(&mut S, &str, &mut Tx) + 'static) -> El {
        TreeView::new(name, get, get_mut).on_select(on_choose).build(s, k)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{skin, window};
    use super::*;
    use digitalrust_core::concept::Value;
    use rune::{Cx, Key};
    use std::collections::BTreeMap;

    fn rows(t: &EntityTree) -> Vec<String> {
        fn go(t: &TreeModel<TreeNode>, parent: Option<&str>, depth: usize, out: &mut Vec<String>) {
            for id in t.children(parent) {
                out.push(format!("{}{}", " ".repeat(depth), t.get(id).unwrap().label));
                go(t, Some(id), depth + 1, out);
            }
        }
        let mut out = Vec::new();
        go(&t.rows, None, 0, &mut out);
        out
    }

    fn sites() -> Vec<EntityRow> {
        vec![EntityRow::new("p10", Some("b"), "Pump 10"), EntityRow::new("p9", Some("b"), "Pump 9"), EntityRow::new("b", Some("s"), "Hall B"), EntityRow::new("a", Some("s"), "Hall A"), EntityRow::new("s", None, "South basin")]
    }

    #[test]
    fn rows_come_in_any_order_and_are_sorted_as_people_do() {
        let mut t = EntityTree::default();
        t.set(sites());
        assert_eq!(rows(&t), ["South basin", " Hall A", " Hall B", "  Pump 9", "  Pump 10"]);
    }

    #[test]
    fn an_unknown_parent_and_a_ring_of_them_lose_nobody() {
        let mut t = EntityTree::default();
        t.set([EntityRow::new("x", Some("gone"), "Left over"), EntityRow::new("1", Some("2"), "One"), EntityRow::new("2", Some("1"), "Two"), EntityRow::new("in", Some("1"), "Inside"), EntityRow::new("me", Some("me"), "Own parent")]);
        assert_eq!(rows(&t), ["Left over", "One", " Inside", "Own parent", "Two"]);
    }

    #[test]
    fn filling_it_again_keeps_what_is_open_and_where_the_person_is() {
        let mut t = EntityTree::default();
        t.set(sites());
        t.choose("p9");
        t.set(sites().into_iter().filter(|r| r.id != "a").chain([EntityRow::new("p1", Some("b"), "Pump 1")]));
        assert_eq!((t.chosen(), t.rows.is_expanded("b"), t.rows.is_expanded("s")), (Some("p9"), true, true));
        t.set(sites().into_iter().filter(|r| r.id != "p9"));
        assert_eq!(t.chosen(), None);
    }

    #[test]
    fn records_hang_under_the_role_that_names_their_parent() {
        let record = |id: &str, ty: &str, name: &str, up: Option<(&str, &str)>| {
            let mut values = digitalrust_core::concept::Fields::new();
            values.insert("name".into(), Value::text(name));
            Record { id: Id::from_text(id), entity_type: ty.into(), values, related: up.map(|(role, id)| BTreeMap::from([(role.to_owned(), vec![Id::from_text(id)])])).unwrap_or_default() }
        };
        let all = [record("m2", "Movie", "Film Two", Some(("director", "d1"))), record("d1", "Director", "Lea Roy", None), record("m1", "Movie", "Film One", Some(("director", "d1")))];
        let mut t = EntityTree::default();
        t.fill(crate::filmology::description(), &all, &[("Movie", "director")]);
        assert_eq!(rows(&t), ["Lea Roy", " Film One", " Film Two"]);
    }

    #[test]
    fn it_is_searched_and_walked() {
        struct Host {
            tree: EntityTree,
            at: String,
        }
        let view: fn(&Host, &mut Cx<Host>) -> El = |s, _| EntityTree::view(s, &skin(), "Sites", |s: &Host| s.tree.rows(), |s| s.tree.rows_mut(), |s, id, _| s.at = id.to_owned()).h(300.0);
        let mut tree = EntityTree::default();
        tree.set(sites());
        tree.find("pump 1");
        let mut w = window(Host { tree, at: String::new() }, view, |_, _, _| false);
        w.wait(0.2);
        assert!(w.shows("Pump 10") && w.shows("Hall B") && !w.shows("Hall A"), "{:?}", w.drawn());
        w.rt.update(|s, _| s.tree.find(""));
        w.wait(0.3);
        w.tab_to("Sites");
        w.key(Key::Home);
        assert_eq!(w.rt.state.at, "s");
    }
}
