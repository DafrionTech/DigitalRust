//! Multi-selection and keyboard navigation.
//!
//! DUK §8: multi-selection, rubber-band selection and deterministic keyboard navigation. The
//! single-item [`Selection`](crate::Selection) stays for views that need no more.

use crate::{Graph, Item, Layout, Point, Rect};

/// Modifier keys held during a press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Adds to the selection.
    pub shift: bool,
    /// Toggles one item; ignored while Shift is held.
    pub ctrl: bool,
}

/// Selected items in the order they were added, without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiSelection {
    /// The last one is the primary item.
    pub items: Vec<Item>,
}

impl MultiSelection {
    /// The last item added: what the inspector shows.
    pub fn primary(&self) -> Option<Item> {
        self.items.last().copied()
    }

    /// Whether `item` is selected.
    pub fn contains(&self, item: Item) -> bool {
        self.items.contains(&item)
    }

    /// Selects nothing.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// A plain press replaces (nothing clears); Ctrl toggles; Shift adds, making the item primary.
    /// Ctrl or Shift on empty space keeps the selection, so a slip does not lose it.
    pub fn press(&mut self, item: Option<Item>, mods: Mods) {
        let Some(item) = item else {
            if !mods.ctrl && !mods.shift {
                self.clear();
            }
            return;
        };
        let at = self.items.iter().position(|&i| i == item);
        if let Some(at) = at {
            self.items.remove(at);
        }
        if mods.ctrl && !mods.shift {
            if at.is_none() {
                self.items.push(item);
            }
        } else if mods.shift {
            self.items.push(item);
        } else {
            self.items = vec![item];
        }
    }

    /// Every node, then every edge, in index order.
    pub fn select_all(&mut self, g: &Graph) {
        self.items = (0..g.nodes.len()).map(Item::Node).chain((0..g.edges.len()).map(Item::Edge)).collect();
    }
}

/// `r` with a non-negative width and height: a drag up or left gives a negative one.
fn normalised(r: Rect) -> Rect {
    Rect { x: r.x.min(r.x + r.w), y: r.y.min(r.y + r.h), w: r.w.abs(), h: r.h.abs() }
}

/// What a rubber band over `world` selects: nodes wholly inside, then edges with both ends
/// inside, each in index order.
pub fn rubber_band(l: &Layout, world: Rect) -> Vec<Item> {
    let b = normalised(world);
    let nodes = l.nodes.iter().enumerate().filter(|(_, r)| b.contains(Point { x: r.x, y: r.y }) && b.contains(Point { x: r.x + r.w, y: r.y + r.h })).map(|(i, _)| Item::Node(i));
    let edges = l.edges.iter().enumerate().filter(|(_, [a, z])| b.contains(*a) && b.contains(*z)).map(|(i, _)| Item::Edge(i));
    nodes.chain(edges).collect()
}

/// Tab order: nodes in reading order (top to bottom, left to right, ties by index), then edges
/// in index order. The same order the view lays its elements out in.
pub fn tab_order(g: &Graph, l: &Layout) -> Vec<Item> {
    let mut nodes: Vec<usize> = (0..g.nodes.len()).collect();
    // A stable sort keeps index order on ties.
    nodes.sort_by(|&a, &b| l.nodes[a].y.total_cmp(&l.nodes[b].y).then(l.nodes[a].x.total_cmp(&l.nodes[b].x)));
    nodes.into_iter().map(Item::Node).chain((0..g.edges.len()).map(Item::Edge)).collect()
}

/// The item after `current` in `order` (before it when `backwards`), wrapping round; with no
/// current item, or one not in `order`, the first (or last).
pub fn next_in(order: &[Item], current: Option<Item>, backwards: bool) -> Option<Item> {
    let n = order.len();
    let at = current.and_then(|c| order.iter().position(|&i| i == c));
    let i = match (at, backwards) {
        (None, false) => 0,
        (None, true) => n.checked_sub(1)?,
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
    };
    order.get(i).copied()
}

/// Which way to go on screen, for [`along`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Toward smaller y.
    Up,
    /// Toward larger y.
    Down,
    /// Toward smaller x.
    Left,
    /// Toward larger x.
    Right,
}

/// Alt+arrows move along relationships: the node joined to `node` by any edge whose centre lies
/// within ±45° of `dir` from `node`'s centre, nearest first, ties by index.
pub fn along(g: &Graph, l: &Layout, node: usize, dir: Dir) -> Option<usize> {
    let c = l.nodes.get(node)?.center();
    g.edges
        .iter()
        .filter_map(|e| if e.from == node { Some(e.to) } else if e.to == node { Some(e.from) } else { None })
        .filter(|&j| j != node)
        .filter_map(|j| {
            let p = l.nodes.get(j)?.center();
            let (dx, dy) = (p.x - c.x, p.y - c.y);
            // World axes as drawn: y grows downward.
            let (ahead, across) = match dir {
                Dir::Right => (dx, dy),
                Dir::Left => (-dx, dy),
                Dir::Down => (dy, dx),
                Dir::Up => (-dy, dx),
            };
            (ahead > 0.0 && across.abs() <= ahead).then_some((dx * dx + dy * dy, j))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, j)| j)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edge, EdgeKind, Node};

    fn node(id: &str) -> Node {
        Node { id: id.into(), name: id.into(), note: String::new(), size: (10.0, 10.0), properties: Vec::new(), class: None }
    }

    fn edge(from: usize, to: usize) -> Edge {
        Edge { id: format!("{from}-{to}"), from, to, kind: EdgeKind::Link, name: String::new(), ends: None, properties: Vec::new() }
    }

    /// Nodes as 10×10 boxes at the given top-left corners; edges centre to centre.
    fn world(at: &[(f32, f32)], links: &[(usize, usize)]) -> (Graph, Layout) {
        let g = Graph { nodes: (0..at.len()).map(|i| node(&i.to_string())).collect(), edges: links.iter().map(|&(a, b)| edge(a, b)).collect() };
        let nodes: Vec<Rect> = at.iter().map(|&(x, y)| Rect { x, y, w: 10.0, h: 10.0 }).collect();
        let edges = links.iter().map(|&(a, b)| [nodes[a].center(), nodes[b].center()]).collect();
        (g, Layout { nodes, edges, bounds: Rect::default() })
    }

    const PLAIN: Mods = Mods { shift: false, ctrl: false };
    const CTRL: Mods = Mods { shift: false, ctrl: true };
    const SHIFT: Mods = Mods { shift: true, ctrl: false };

    #[test]
    fn press_replaces_toggles_and_adds() {
        let mut s = MultiSelection::default();
        s.press(Some(Item::Node(0)), PLAIN);
        s.press(Some(Item::Node(1)), PLAIN);
        assert_eq!(s.items, vec![Item::Node(1)]);
        s.press(Some(Item::Edge(0)), SHIFT);
        s.press(Some(Item::Node(2)), CTRL);
        assert_eq!(s.items, vec![Item::Node(1), Item::Edge(0), Item::Node(2)]);
        assert_eq!(s.primary(), Some(Item::Node(2)));
        // Shift on a selected item makes it primary without duplicating it.
        s.press(Some(Item::Node(1)), SHIFT);
        assert_eq!(s.items, vec![Item::Edge(0), Item::Node(2), Item::Node(1)]);
        s.press(Some(Item::Node(2)), CTRL);
        assert!(!s.contains(Item::Node(2)));
        assert_eq!(s.primary(), Some(Item::Node(1)));
        s.press(None, CTRL);
        assert_eq!(s.items.len(), 2);
        s.press(None, PLAIN);
        assert_eq!(s.primary(), None);
        let (g, _) = world(&[(0.0, 0.0), (20.0, 0.0)], &[(0, 1)]);
        s.select_all(&g);
        assert_eq!(s.items, vec![Item::Node(0), Item::Node(1), Item::Edge(0)]);
        s.clear();
        assert!(s.items.is_empty());
    }

    #[test]
    fn rubber_band_takes_whole_nodes_and_edges_even_reversed() {
        let (_, l) = world(&[(0.0, 0.0), (20.0, 0.0), (100.0, 0.0)], &[(0, 1), (1, 2)]);
        // Dragged from bottom right to top left.
        let band = Rect { x: 35.0, y: 15.0, w: -40.0, h: -20.0 };
        assert_eq!(rubber_band(&l, band), vec![Item::Node(0), Item::Node(1), Item::Edge(0)]);
        // Cutting through node 1 leaves it and its edge out.
        assert_eq!(rubber_band(&l, Rect { x: -5.0, y: -5.0, w: 20.0, h: 20.0 }), vec![Item::Node(0)]);
    }

    #[test]
    fn tab_order_reads_top_down_left_right_and_wraps() {
        // Node 0 below; nodes 2 and 1 on the top row; node 3 shares node 1's place, after it by index.
        let (g, l) = world(&[(0.0, 50.0), (40.0, 0.0), (0.0, 0.0), (40.0, 0.0)], &[(0, 1)]);
        let order = tab_order(&g, &l);
        assert_eq!(order, vec![Item::Node(2), Item::Node(1), Item::Node(3), Item::Node(0), Item::Edge(0)]);
        assert_eq!(next_in(&order, None, false), Some(Item::Node(2)));
        assert_eq!(next_in(&order, None, true), Some(Item::Edge(0)));
        assert_eq!(next_in(&order, Some(Item::Edge(0)), false), Some(Item::Node(2)));
        assert_eq!(next_in(&order, Some(Item::Node(2)), true), Some(Item::Edge(0)));
        assert_eq!(next_in(&order, Some(Item::Node(1)), false), Some(Item::Node(3)));
        assert_eq!(next_in(&[], None, false), None);
    }

    #[test]
    fn along_follows_edges_in_each_direction() {
        // Node 0 in the middle; linked neighbours above, below, left and two to the right; node 6
        // to the right but not linked.
        let (g, l) = world(
            &[(100.0, 100.0), (100.0, 40.0), (100.0, 160.0), (40.0, 110.0), (200.0, 130.0), (150.0, 90.0), (300.0, 100.0)],
            &[(0, 1), (2, 0), (0, 3), (0, 4), (5, 0)],
        );
        assert_eq!(along(&g, &l, 0, Dir::Up), Some(1));
        assert_eq!(along(&g, &l, 0, Dir::Down), Some(2));
        assert_eq!(along(&g, &l, 0, Dir::Left), Some(3));
        // Node 5 is nearer than node 4.
        assert_eq!(along(&g, &l, 0, Dir::Right), Some(5));
        assert_eq!(along(&g, &l, 1, Dir::Up), None);
        assert_eq!(along(&g, &l, 6, Dir::Left), None);
    }
}
