//! Tree view: a nested list of folders and files, or of any hierarchy, that opens and closes. It is
//! rune-kit's `Tree` (one Tab stop, arrows, Home and End, type-ahead, guides, only the rows on
//! screen built) with affectUI's quiet rows, and what that adds: an icon for an open branch, quiet
//! text at a row's end, a line in a branch with nothing in it, and `*`, which opens every branch
//! beside the current row.

use super::ui;
use crate::render::Skin;
use rune::{El, Icon, Key, Tx, col};
use rune_kit::{Tree, TreeItem, TreeModel, TreeStyle};

/// One row: its name, and what stands around it.
#[derive(Clone, Debug, Default)]
pub struct TreeNode {
    pub label: String,
    icon: Option<&'static Icon>,
    open_icon: Option<&'static Icon>,
    meta: String,
    quiet: bool,
}

impl TreeNode {
    pub fn new(label: impl Into<String>) -> TreeNode {
        TreeNode { label: label.into(), ..TreeNode::default() }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon while the branch is open.
    pub fn open_icon(mut self, icon: &'static Icon) -> Self {
        self.open_icon = Some(icon);
        self
    }

    /// Quiet text at the end of the row: a count, a size.
    pub fn meta(mut self, words: impl Into<String>) -> Self {
        self.meta = words.into();
        self
    }

    fn label(&self) -> &str {
        &self.label
    }
}

/// Adds a branch with nothing in it to `tree`: open, it says so. rune-kit's
/// model takes no row out again, so once the branch has rows the host builds the model anew.
pub fn empty_branch(tree: &mut TreeModel<TreeNode>, parent: Option<&str>, id: &str, node: TreeNode) {
    tree.insert(parent, id, node);
    tree.insert(Some(id), format!("{id}/nothing"), TreeNode { quiet: true, ..TreeNode::new("Empty") });
}

type Picked<S> = Box<dyn Fn(&mut S, &str, &mut Tx)>;

/// The tree over a [`TreeModel`] of [`TreeNode`]s in the host's state. Give it a height.
pub struct TreeView<S> {
    get: fn(&S) -> &TreeModel<TreeNode>,
    get_mut: fn(&mut S) -> &mut TreeModel<TreeNode>,
    name: String,
    guides: bool,
    on_select: Option<Picked<S>>,
}

impl<S: 'static> TreeView<S> {
    /// `name` says what the tree holds, for a screen reader.
    pub fn new(name: impl Into<String>, get: fn(&S) -> &TreeModel<TreeNode>, get_mut: fn(&mut S) -> &mut TreeModel<TreeNode>) -> Self {
        TreeView { get, get_mut, name: name.into(), guides: true, on_select: None }
    }

    /// Leaves out the thin lines that show each level.
    pub fn without_guides(mut self) -> Self {
        self.guides = false;
        self
    }

    /// The row the person is on, by a press or a key.
    pub fn on_select(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    pub fn build(self, s: &S, k: &Skin) -> El {
        let mut style = TreeStyle::from_kit(k);
        (style.row_height, style.indent) = (28.0, 16.0);
        (style.guides, style.guide, style.selected) = (self.guides, k.divider, k.selection);
        let style = style.radius((k.geometry.radius * 0.6).round()).label(ui(400.0), k.c.text_strong, k.c.text_strong).chevron_colors(k.c.text_weak, k.c.text_weak);
        let (ink, strong) = (k.c.text_weak, k.c.text_strong);
        let mut tree = Tree::new(self.get, self.get_mut, TreeNode::label).name(self.name).style(style).scroll_bar(true).row(move |n: &TreeNode, r| {
            let item = TreeItem::new(n.label.clone()).icon_color(if r.selected { strong } else { ink });
            let item = if n.quiet { item.label_color(ink) } else { item };
            let item = match n.open_icon.filter(|_| r.expanded == Some(true)).or(n.icon) {
                Some(i) => item.icon(i),
                None => item,
            };
            if n.meta.is_empty() { item } else { item.badge(n.meta.clone()) }
        });
        if let Some(f) = self.on_select {
            let get = self.get;
            // The line that says "Empty" is a row to the tree, and nothing to the host.
            tree = tree.on_select(move |s: &mut S, id: &str, tx: &mut Tx| {
                if !get(s).get(id).is_some_and(|n| n.quiet) {
                    f(s, id, tx);
                }
            });
        }
        let get = self.get_mut;
        // Before the tree itself, which would take the star for the start of a name.
        col().w_full().on_key_preview(move |s: &mut S, e, _| {
            if e.key != Key::Text("*".into()) || e.mods.cmd || e.mods.ctrl || e.mods.alt {
                return false;
            }
            let t = get(s);
            let parent = t.cursor().and_then(|c| t.parent(c)).map(str::to_owned);
            let beside: Vec<String> = t.children(parent.as_deref()).filter(|id| t.is_branch(id)).map(str::to_owned).collect();
            for id in beside {
                t.set_expanded(&id, true);
            }
            true
        }).child(tree.build(s, k).grow(1.0).min_h(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    struct Host {
        tree: TreeModel<TreeNode>,
        at: String,
    }

    fn open() -> Window<Host> {
        let mut tree = TreeModel::new();
        tree.insert(None, "a", TreeNode::new("Hall A"));
        tree.insert(Some("a"), "a1", TreeNode::new("Pump 1").meta("82 %"));
        tree.insert(None, "b", TreeNode::new("Hall B"));
        tree.insert(Some("b"), "b1", TreeNode::new("Pump 2"));
        empty_branch(&mut tree, None, "c", TreeNode::new("Hall C"));
        let view: fn(&Host, &mut Cx<Host>) -> El = |s, _| TreeView::new("Halls", |s: &Host| &s.tree, |s| &mut s.tree).on_select(|s, id, _| s.at = id.to_owned()).build(s, &skin()).h(400.0);
        window(Host { tree, at: String::new() }, view, |_, _, _| false)
    }

    #[test]
    fn a_star_opens_every_branch_beside_the_row() {
        let mut w = open();
        w.tab_to("Halls");
        w.key(Key::Down);
        w.wait(0.1);
        assert!(!w.shows("Pump 1"));
        w.key(Key::Text("*".into()));
        w.wait(0.5);
        assert!(w.shows("Pump 1") && w.shows("Pump 2") && w.shows("Empty"), "{:?}", w.read());
        assert!(w.drawn().iter().any(|t| t == "82 %"));
    }

    #[test]
    fn keys_and_presses_say_where_the_person_is() {
        let mut w = open();
        w.press("Hall B");
        w.wait(0.5);
        assert_eq!(w.rt.state.at, "b");
        w.press("Pump 2");
        assert_eq!(w.rt.state.at, "b1");
        w.tab_to("Halls");
        w.key(Key::Left);
        assert_eq!(w.rt.state.at, "b", "to the branch it is in");
        w.key(Key::Text("h".into()));
        w.key(Key::Text("a".into()));
        w.key(Key::Text("l".into()));
        assert!(w.rt.state.tree.cursor().is_some());
        w.key(Key::Home);
        assert_eq!(w.rt.state.at, "a");
    }

    #[test]
    fn a_tree_without_rows_takes_its_keys_quietly() {
        let mut w = open();
        w.rt.update(|s, _| s.tree.clear());
        w.wait(0.1);
        w.tab_to("Halls");
        for key in [Key::Down, Key::End, Key::Right, Key::Text("*".into())] {
            w.key(key);
        }
        assert_eq!(w.rt.state.at, "");
    }

    #[test]
    fn the_empty_line_is_never_the_hosts_row() {
        let mut w = open();
        w.press("Hall C");
        w.wait(0.5);
        w.press("Empty");
        w.tab_to("Halls");
        w.key(Key::End);
        assert_eq!(w.rt.state.at, "c");
    }
}
