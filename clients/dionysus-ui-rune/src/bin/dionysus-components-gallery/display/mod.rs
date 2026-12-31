//! What is shown and how it is laid out: badges, cards, code, trees, panes.

mod arrange;
mod place;
mod show;

use super::Item;
use dionysus_ui_rune::components::{BreadcrumbState, CodeBlockState, PageState, Pane, Panes, TreeNode, empty_branch, icons};
use rune::{Pixels, Tx};
use rune_kit::{TreeModel, glyphs};

pub const ITEMS: &[Item] = &[
    Item { slug: "accordion", name: "Accordion", draw: arrange::accordion },
    Item { slug: "avatar", name: "Avatar", draw: show::avatars },
    Item { slug: "badge", name: "Badge", draw: show::badges },
    Item { slug: "breadcrumb", name: "Breadcrumb", draw: place::breadcrumbs },
    Item { slug: "card", name: "Card", draw: show::cards },
    Item { slug: "code-block", name: "Code block", draw: show::code },
    Item { slug: "dock-area", name: "Dock area", draw: arrange::dock_area },
    Item { slug: "empty-state", name: "Empty state", draw: show::empty },
    Item { slug: "entity-card", name: "Entity card", draw: arrange::entity_card },
    Item { slug: "entity-tree", name: "Entity tree", draw: arrange::entity_tree },
    Item { slug: "kbd", name: "Kbd", draw: show::keys },
    Item { slug: "pagination", name: "Pagination", draw: place::pages },
    Item { slug: "resizable", name: "Resizable", draw: place::panes },
    Item { slug: "scroll-area", name: "Scroll area", draw: place::scrolling },
    Item { slug: "separator", name: "Separator", draw: place::separators },
    Item { slug: "skeleton", name: "Skeleton", draw: show::skeletons },
    Item { slug: "spinner", name: "Spinner", draw: show::spinners },
    Item { slug: "tabs", name: "Tabs", draw: arrange::tabs },
    Item { slug: "tree-view", name: "Tree view", draw: show::tree },
    Item { slug: "virtual-list", name: "Virtual list", draw: arrange::virtual_list },
];

pub struct Demo {
    arrange: arrange::Demo,
    /// The picked card.
    picked: usize,
    code: [CodeBlockState; 4],
    trails: [BreadcrumbState; 4],
    /// Where the last crumb led.
    went: String,
    tree: TreeModel<TreeNode>,
    pages: [PageState; 4],
    beside: Panes,
    stacked: Panes,
    /// A portrait's stand-in: a sky over a field.
    picture: Pixels,
}

impl Default for Demo {
    fn default() -> Demo {
        let mut tree = TreeModel::new();
        let hall = |name: &str, pumps: usize| TreeNode::new(name).icon(&glyphs::FOLDER).open_icon(&glyphs::FOLDER_OPEN).meta(pumps.to_string());
        let pump = |name: &str, flow: &str| TreeNode::new(name).icon(&icons::WRENCH).meta(flow);
        tree.insert(None, "a", hall("Hall A", 2));
        tree.insert(Some("a"), "a1", pump("Pump 1", "64 %"));
        tree.insert(Some("a"), "a2", pump("Pump 2", "stopped"));
        tree.insert(None, "b", hall("Hall B", 3));
        tree.insert(Some("b"), "b0", hall("Cooling loop", 2));
        tree.insert(Some("b0"), "b3", pump("Pump 3", "71 %"));
        tree.insert(Some("b0"), "b4", pump("Pump 4, moved here from hall A in the spring of last year and not yet renamed", "82 %"));
        tree.insert(Some("b"), "b5", pump("Pump 5", "12 %"));
        empty_branch(&mut tree, None, "c", hall("Hall C", 0));
        for open in ["b", "b0", "c"] {
            tree.set_expanded(open, true);
        }
        tree.select("b3");
        let picture = Pixels::new();
        picture.set(4, 4, [[120u8, 170, 230, 255], [170, 205, 240, 255], [120, 160, 90, 255], [80, 125, 70, 255]].map(|c| c.repeat(4)).concat());
        Demo { arrange: arrange::Demo::default(), picked: 0, code: Default::default(), trails: Default::default(), went: "Nowhere yet".into(), tree, pages: [PageState::new(4, 20), PageState::new(1, 20), PageState::new(3, 10), PageState::new(2, 20)], beside: Panes::new([Pane::new(28.0).between(20.0, 45.0).folds_to(0.0), Pane::rest().between(30.0, 100.0)]), stacked: Panes::new([Pane::rest(), Pane::new(40.0).between(20.0, 80.0)]), picture }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        // `|`, so every one of them is told the time.
        self.code.iter_mut().fold(self.arrange.poll(now, tx), |changed, c| changed | c.poll(now, tx))
    }
}
