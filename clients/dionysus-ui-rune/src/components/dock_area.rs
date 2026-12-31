//! Dock area: a workspace of panels beside, over and behind each other. A group of panels shows one at
//! a time under tabs; groups share the place by lines that can be dragged. A tab dragged onto the
//! middle of a group joins it, onto a side splits it, onto the area's own edge takes that whole side.
//! A panel can also float over the others, fill the area for a while, or be closed and come back.
//! All of it is in each group's menu too, so nothing needs a pointer. rune-kit's `SplitView` is a
//! window's own frame with fixed places; this has none.
//!
//! The host keeps a [`DockState`] and gives the panels' content. [`DockState::layout`] is plain data
//! to be saved, and [`DockState::set_layout`] brings it back.

use super::icons::icon;
use super::{ActionMenu, Ask, Lens, MenuState, Pane, Panes, Resizable, glyph, pressable, ring, small, soft, ui, wash};
use crate::render::Skin;
use rune::{Cursor, Drag, El, Icon, Key, Orientation, Phase, Tx, col, el, row, text};
use rune_kit::MenuItem;
use std::collections::BTreeMap;
use std::rc::Rc;

icon!(DOTS, "2", r#"<path d="M3.5 8h.01M8 8h.01M12.5 8h.01"/>"#);
icon!(GRIP, "1.8", r#"<path d="M6 4.5h.01M10 4.5h.01M6 8h.01M10 8h.01M6 11.5h.01M10 11.5h.01"/>"#);
icon!(CORNER, "1.3", r#"<path d="M13 7 7 13M13 11l-2 2"/>"#);

/// How tall a group's tabs are.
const STRIP: f32 = 34.0;
/// How near the area's own edge a panel is dropped to take that whole side. At the top the tabs of the
/// uppermost groups are, so little is left there.
const EDGE: f32 = 18.0;
const TOP: f32 = 6.0;
/// The share of a group's width or height at each side that splits it.
const BESIDE: f32 = 0.27;
/// How far a tab moves before it is a drag.
const SLIP: f32 = 5.0;
/// The smallest a floating group gets.
const LEAST: [f32; 2] = [180.0, 120.0];

/// A side of a group or of the whole area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl DockSide {
    const ALL: [(DockSide, &'static str); 4] = [(DockSide::Left, "Left"), (DockSide::Right, "Right"), (DockSide::Top, "Top"), (DockSide::Bottom, "Bottom")];

    /// Whether what lies at it is over or under the rest.
    fn stacked(self) -> bool {
        matches!(self, DockSide::Top | DockSide::Bottom)
    }

    fn first(self) -> bool {
        matches!(self, DockSide::Left | DockSide::Top)
    }

    /// The `share` of `r` that lies at it.
    fn part(self, [x, y, w, h]: [f32; 4], share: f32) -> [f32; 4] {
        match self {
            DockSide::Left => [x, y, w * share, h],
            DockSide::Right => [x + w * (1.0 - share), y, w * share, h],
            DockSide::Top => [x, y, w, h * share],
            DockSide::Bottom => [x, y + h * (1.0 - share), w, h * share],
        }
    }
}

/// A saved arrangement: plain data.
#[derive(Clone, Debug, PartialEq)]
pub enum DockLayout {
    /// Panels under tabs, by id, and the one that shows.
    Tabs { panels: Vec<String>, shown: usize },
    /// Parts side by side, or one under the other when `stacked`, each with its share in percent.
    Split { stacked: bool, parts: Vec<(f32, DockLayout)> },
}

impl DockLayout {
    /// Panels under tabs, the first showing.
    pub fn tabs(panels: impl IntoIterator<Item = impl Into<String>>) -> DockLayout {
        DockLayout::Tabs { panels: panels.into_iter().map(Into::into).collect(), shown: 0 }
    }

    /// Side by side.
    pub fn beside(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout {
        DockLayout::Split { stacked: false, parts: parts.into_iter().collect() }
    }

    /// One under the other.
    pub fn stacked(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout {
        DockLayout::Split { stacked: true, parts: parts.into_iter().collect() }
    }
}

/// A saved group that floats: its panels, and its place in the area in points, `[x, y, w, h]`.
#[derive(Clone, Debug, PartialEq)]
pub struct DockFloat {
    pub panels: Vec<String>,
    pub shown: usize,
    pub place: [f32; 4],
}

#[derive(Clone, Debug)]
struct Group {
    id: u32,
    panels: Vec<String>,
    shown: String,
}

impl Group {
    /// Takes `panel` out; the one beside it shows next.
    fn remove(&mut self, panel: &str) {
        let Some(i) = self.panels.iter().position(|p| p == panel) else { return };
        self.panels.remove(i);
        if self.shown == panel {
            self.shown = self.panels.get(i).or(self.panels.last()).cloned().unwrap_or_default();
        }
    }

    fn place(&self) -> usize {
        self.panels.iter().position(|p| *p == self.shown).unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
enum Node {
    Group(Group),
    Split { id: u32, stacked: bool, parts: Vec<Node>, panes: Panes },
}

/// The panes for parts of these shares. Each can be pushed shut and pulled open again.
fn panes(shares: &[f32]) -> Panes {
    let mut p = Panes::new(shares.iter().map(|_| Pane::rest().between(10.0, 100.0).folds_to(0.0)));
    p.set_sizes(shares);
    p
}

impl Node {
    fn groups<'n>(&'n self, out: &mut Vec<&'n Group>) {
        match self {
            Node::Group(g) => out.push(g),
            Node::Split { parts, .. } => parts.iter().for_each(|p| p.groups(out)),
        }
    }

    fn group_mut(&mut self, wanted: &dyn Fn(&Group) -> bool) -> Option<&mut Group> {
        match self {
            Node::Group(g) => wanted(g).then_some(g),
            Node::Split { parts, .. } => parts.iter_mut().find_map(|p| p.group_mut(wanted)),
        }
    }

    fn panes_mut(&mut self, wanted: u32) -> Option<&mut Panes> {
        match self {
            Node::Group(_) => None,
            Node::Split { id, panes, .. } if *id == wanted => Some(panes),
            Node::Split { parts, .. } => parts.iter_mut().find_map(|p| p.panes_mut(wanted)),
        }
    }

    /// Without `panel`: an empty group goes, and what is left of a split takes its place.
    fn without(self, panel: &str) -> Option<Node> {
        match self {
            Node::Group(mut g) => {
                g.remove(panel);
                (!g.panels.is_empty()).then_some(Node::Group(g))
            }
            Node::Split { id, stacked, parts, panes: held } => {
                let (n, sizes) = (parts.len(), held.sizes().to_vec());
                let left: Vec<(f32, Node)> = sizes.into_iter().zip(parts).filter_map(|(size, p)| Some((size, p.without(panel)?))).collect();
                Node::joined(id, stacked, left, n, held)
            }
        }
    }

    /// A split of `parts`, or the one part it has. A split inside it that lies the same way becomes parts
    /// of its own. `held` are its panes while it had `n` parts.
    fn joined(id: u32, stacked: bool, parts: Vec<(f32, Node)>, n: usize, held: Panes) -> Option<Node> {
        let mut flat = Vec::new();
        for (share, p) in parts {
            match p {
                Node::Split { stacked: s, parts, panes, .. } if s == stacked => flat.extend(panes.sizes().iter().map(|size| size * share / 100.0).zip(parts)),
                p => flat.push((share, p)),
            }
        }
        match flat.len() {
            0 | 1 => flat.pop().map(|(_, p)| p),
            now => {
                let (shares, parts): (Vec<f32>, Vec<Node>) = flat.into_iter().unzip();
                Some(Node::Split { id, stacked, parts, panes: if now == n { held } else { panes(&shares) } })
            }
        }
    }

    /// With `new` beside group `at`, which gives it half of its place.
    fn beside(self, at: u32, side: DockSide, new: &mut Option<Node>, id: u32) -> Node {
        match self {
            Node::Group(g) if g.id == at => match new.take() {
                Some(new) => {
                    let parts = if side.first() { vec![new, Node::Group(g)] } else { vec![Node::Group(g), new] };
                    Node::Split { id, stacked: side.stacked(), parts, panes: panes(&[50.0, 50.0]) }
                }
                None => Node::Group(g),
            },
            Node::Group(g) => Node::Group(g),
            Node::Split { id: own, stacked, parts, panes: held } => {
                let (n, sizes) = (parts.len(), held.sizes().to_vec());
                let parts = sizes.into_iter().zip(parts).map(|(size, p)| (size, p.beside(at, side, new, id))).collect();
                Node::joined(own, stacked, parts, n, held).expect("a split with parts stays one")
            }
        }
    }

    fn layout(&self) -> DockLayout {
        match self {
            Node::Group(g) => DockLayout::Tabs { panels: g.panels.clone(), shown: g.place() },
            Node::Split { stacked, parts, panes, .. } => DockLayout::Split { stacked: *stacked, parts: panes.sizes().iter().copied().zip(parts.iter().map(Node::layout)).collect() },
        }
    }
}

#[derive(Clone, Debug)]
struct Float {
    group: Group,
    place: [f32; 4],
}

/// Where a dragged panel would go.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drop {
    /// Into a group, before the tab at this place.
    Into(u32, usize),
    Beside(u32, DockSide),
    /// The whole side of the area.
    Edge(DockSide),
}

#[derive(Clone, Debug)]
struct Dragged {
    panel: String,
    at: [f32; 2],
    to: Option<Drop>,
}

/// Which panels are where. The panels themselves are the host's.
#[derive(Clone, Debug, Default)]
pub struct DockState {
    root: Option<Node>,
    /// The last lies on top.
    floats: Vec<Float>,
    /// The group that fills the area for now.
    whole: Option<u32>,
    /// Where closed panels were.
    homes: BTreeMap<String, u32>,
    next: u32,
    dragged: Option<Dragged>,
    /// The area, each group and each tab as laid out, in window points.
    area: [f32; 4],
    rects: BTreeMap<u32, [f32; 4]>,
    tabs: BTreeMap<String, [f32; 4]>,
    /// The open menu, and its group.
    menu: MenuState,
    menu_of: u32,
    /// Where a floating group was when it was taken by its handle.
    taken: Option<[f32; 4]>,
    /// Answers for a split that has gone while its line was held.
    spare: Option<Panes>,
}

impl DockState {
    pub fn new(layout: &DockLayout) -> DockState {
        let mut s = DockState::default();
        s.set_layout(Some(layout), &[]);
        s
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// The arrangement of what is docked, to be saved; none while nothing is.
    pub fn layout(&self) -> Option<DockLayout> {
        self.root.as_ref().map(Node::layout)
    }

    /// What floats, to be saved with it, the topmost last.
    pub fn floating(&self) -> Vec<DockFloat> {
        self.floats.iter().map(|f| DockFloat { panels: f.group.panels.clone(), shown: f.group.place(), place: f.place }).collect()
    }

    /// Brings a saved arrangement back in place of this one. A panel named twice stays where it is named
    /// first; groups without panels are left out.
    pub fn set_layout(&mut self, layout: Option<&DockLayout>, floating: &[DockFloat]) {
        let mut seen = Vec::new();
        self.root = layout.and_then(|l| self.node(l, &mut seen));
        self.floats.clear();
        for f in floating {
            if let Some(Node::Group(group)) = self.node(&DockLayout::Tabs { panels: f.panels.clone(), shown: f.shown }, &mut seen) {
                self.floats.push(Float { group, place: f.place });
            }
        }
        (self.whole, self.dragged) = (None, None);
        self.homes.clear();
    }

    fn node(&mut self, layout: &DockLayout, seen: &mut Vec<String>) -> Option<Node> {
        match layout {
            DockLayout::Tabs { panels, shown } => {
                let wanted = panels.get(*shown).cloned();
                let mut mine = Vec::new();
                for p in panels {
                    if !seen.contains(p) {
                        seen.push(p.clone());
                        mine.push(p.clone());
                    }
                }
                let shown = wanted.filter(|w| mine.contains(w)).or_else(|| mine.first().cloned())?;
                Some(Node::Group(Group { id: self.id(), panels: mine, shown }))
            }
            DockLayout::Split { stacked, parts } => {
                let id = self.id();
                let parts: Vec<(f32, Node)> = parts.iter().filter_map(|(share, p)| Some((if share.is_finite() { share.max(0.0) } else { 0.0 }, self.node(p, seen)?))).collect();
                let shares: Vec<f32> = parts.iter().map(|p| p.0).collect();
                // Shares that add up to something else than 100 are of their sum.
                let held = panes(&shares);
                let parts: Vec<(f32, Node)> = held.sizes().to_vec().into_iter().zip(parts.into_iter().map(|p| p.1)).collect();
                Node::joined(id, *stacked, parts, shares.len(), held)
            }
        }
    }

    fn groups(&self) -> Vec<&Group> {
        let mut all = Vec::new();
        if let Some(root) = &self.root {
            root.groups(&mut all);
        }
        all.extend(self.floats.iter().map(|f| &f.group));
        all
    }

    fn group_mut(&mut self, wanted: impl Fn(&Group) -> bool) -> Option<&mut Group> {
        self.root.as_mut().and_then(|r| r.group_mut(&wanted)).or_else(|| self.floats.iter_mut().map(|f| &mut f.group).find(|g| wanted(g)))
    }

    fn of(&self, panel: &str) -> Option<&Group> {
        self.groups().into_iter().find(|g| g.panels.iter().any(|p| p == panel))
    }

    /// Whether `panel` is in the area, shown or behind another.
    pub fn is_open(&self, panel: &str) -> bool {
        self.of(panel).is_some()
    }

    /// Whether `panel` is the one that shows in its group.
    pub fn is_shown(&self, panel: &str) -> bool {
        self.of(panel).is_some_and(|g| g.shown == panel && self.whole.is_none_or(|w| w == g.id))
    }

    pub fn is_floating(&self, panel: &str) -> bool {
        self.floats.iter().any(|f| f.group.panels.iter().any(|p| p == panel))
    }

    /// Brings `panel` to the front of its group. A closed one opens where it was, or in the first group.
    pub fn open(&mut self, panel: &str) {
        if self.of(panel).is_none() {
            let home = self.homes.remove(panel);
            let to = self.groups().iter().find(|g| Some(g.id) == home).or(self.groups().first()).map(|g| g.id);
            match to {
                Some(id) => {
                    if let Some(g) = self.group_mut(|g| g.id == id) {
                        g.panels.push(panel.to_owned());
                    }
                }
                None => {
                    let id = self.id();
                    self.root = Some(Node::Group(Group { id, panels: vec![panel.to_owned()], shown: panel.to_owned() }));
                }
            }
        }
        let mut id = 0;
        if let Some(g) = self.group_mut(|g| g.panels.iter().any(|p| p == panel)) {
            g.shown = panel.to_owned();
            id = g.id;
        }
        self.raise(id);
        if self.whole.is_some_and(|w| w != id) {
            self.whole = None;
        }
    }

    pub fn close(&mut self, panel: &str) {
        if let Some(id) = self.take(panel) {
            self.homes.insert(panel.to_owned(), id);
        }
    }

    /// Takes `panel` out of the area; the group it was in.
    fn take(&mut self, panel: &str) -> Option<u32> {
        let id = self.of(panel)?.id;
        self.root = self.root.take().and_then(|r| r.without(panel));
        for f in &mut self.floats {
            f.group.remove(panel);
        }
        self.floats.retain(|f| !f.group.panels.is_empty());
        self.tabs.remove(panel);
        if !self.groups().iter().any(|g| g.id == id) {
            self.rects.remove(&id);
            self.whole = self.whole.filter(|w| *w != id);
        }
        Some(id)
    }

    /// Puts `panel` in a group of its own beside the group of panel `next_to`.
    pub fn move_beside(&mut self, panel: &str, next_to: &str, side: DockSide) {
        if let Some(id) = self.of(next_to).map(|g| g.id) {
            self.drop(panel, Drop::Beside(id, side));
        }
    }

    /// Puts `panel` under the same tabs as `other`.
    pub fn move_into(&mut self, panel: &str, other: &str) {
        if let Some((id, n)) = self.of(other).map(|g| (g.id, g.panels.len())) {
            self.drop(panel, Drop::Into(id, n));
        }
    }

    /// Gives `panel` a whole side of the area.
    pub fn move_to_edge(&mut self, panel: &str, side: DockSide) {
        self.drop(panel, Drop::Edge(side));
    }

    /// Lets `panel` float over the others, a third of the area large.
    pub fn float(&mut self, panel: &str) {
        let alone = self.floats.iter().any(|f| f.group.panels == [panel]);
        if alone || self.take(panel).is_none() {
            return;
        }
        let [_, _, w, h] = self.area;
        let step = 24.0 * self.floats.len() as f32;
        let id = self.id();
        let place = [w * 0.5 + step, 48.0 + step, w * 0.4, h * 0.45];
        self.floats.push(Float { group: Group { id, panels: vec![panel.to_owned()], shown: panel.to_owned() }, place: self.held(place) });
        self.whole = None;
    }

    /// `place` large enough and inside the area, once that is known.
    fn held(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [_, _, aw, ah] = self.area;
        let (w, h) = (w.max(LEAST[0]), h.max(LEAST[1]));
        if aw <= 0.0 || ah <= 0.0 {
            return [x, y, w, h];
        }
        let (w, h) = (w.min(aw), h.min(ah));
        [x.clamp(0.0, aw - w), y.clamp(0.0, ah - h), w, h]
    }

    /// Lets the group of `panel` fill the area, or puts it back.
    pub fn fill(&mut self, panel: &str, on: bool) {
        self.whole = self.of(panel).map(|g| g.id).filter(|_| on);
    }

    fn raise(&mut self, id: u32) {
        if let Some(i) = self.floats.iter().position(|f| f.group.id == id) {
            let f = self.floats.remove(i);
            self.floats.push(f);
        }
    }

    /// Moves `panel`; whether anything did.
    fn drop(&mut self, panel: &str, to: Drop) -> bool {
        let Some(from) = self.of(panel) else { return false };
        let (from_id, alone, was) = (from.id, from.panels.len() == 1, from.panels.iter().position(|p| p == panel).unwrap_or(0));
        let own = |id: u32| id == from_id;
        match to {
            Drop::Into(id, i) if own(id) => {
                // Its place among its own tabs, counted without it.
                let i = if i > was { i - 1 } else { i };
                let Some(g) = self.group_mut(|g| g.id == id).filter(|_| i != was) else { return false };
                let p = g.panels.remove(was);
                let i = i.min(g.panels.len());
                g.panels.insert(i, p);
                g.shown = panel.to_owned();
                return true;
            }
            Drop::Beside(id, _) if own(id) && alone => return false,
            Drop::Edge(_) if alone && matches!(&self.root, Some(Node::Group(g)) if g.id == from_id) => return false,
            _ => {}
        }
        // A floating group is not split: what is dropped at its side joins it.
        let to = match to {
            Drop::Beside(id, _) if self.floats.iter().any(|f| f.group.id == id) => Drop::Into(id, usize::MAX),
            to => to,
        };
        if matches!(to, Drop::Into(id, _) | Drop::Beside(id, _) if !self.groups().iter().any(|g| g.id == id)) {
            return false;
        }
        self.take(panel);
        self.whole = None;
        if let Drop::Into(id, i) = to {
            if let Some(g) = self.group_mut(|g| g.id == id) {
                g.panels.insert(i.min(g.panels.len()), panel.to_owned());
                g.shown = panel.to_owned();
            }
            self.raise(id);
            return true;
        }
        let (group, split) = (self.id(), self.id());
        let new = Node::Group(Group { id: group, panels: vec![panel.to_owned()], shown: panel.to_owned() });
        self.root = Some(match (self.root.take(), to) {
            (Some(root), Drop::Beside(id, side)) => root.beside(id, side, &mut Some(new), split),
            (Some(root), Drop::Edge(side)) => {
                let (parts, shares) = if side.first() { (vec![new, root], [28.0, 72.0]) } else { (vec![root, new], [72.0, 28.0]) };
                Node::joined(split, side.stacked(), shares.into_iter().zip(parts).collect(), 2, panes(&shares)).expect("two parts")
            }
            (root, _) => root.unwrap_or(new),
        });
        true
    }

    /// Where a panel let go at `p`, in window points, would go.
    fn target(&self, [x, y]: [f32; 2]) -> Option<Drop> {
        let inside = |[l, t, w, h]: [f32; 4]| x >= l && y >= t && x < l + w && y < t + h;
        if !inside(self.area) {
            return None;
        }
        let float = self.floats.iter().rev().map(|f| &f.group).find(|g| self.rects.get(&g.id).is_some_and(|r| inside(*r)));
        let [ax, ay, aw, ah] = self.area;
        if float.is_none() && self.root.is_some() {
            let near = [(DockSide::Left, x - ax), (DockSide::Right, ax + aw - x), (DockSide::Top, y - ay), (DockSide::Bottom, ay + ah - y)];
            if let Some((side, _)) = near.into_iter().filter(|n| n.1 < if n.0 == DockSide::Top { TOP } else { EDGE }).min_by(|a, b| a.1.total_cmp(&b.1)) {
                return Some(Drop::Edge(side));
            }
        }
        let mut docked = Vec::new();
        if let Some(root) = &self.root {
            root.groups(&mut docked);
        }
        let Some(g) = float.or_else(|| docked.into_iter().find(|g| self.rects.get(&g.id).is_some_and(|r| inside(*r)))) else {
            // Nothing is docked: the whole place is free.
            return self.root.is_none().then_some(Drop::Edge(DockSide::Left));
        };
        let [gx, gy, gw, gh] = self.rects[&g.id];
        if y < gy + STRIP {
            let before = g.panels.iter().filter(|p| self.tabs.get(*p).is_some_and(|t| x > t[0] + t[2] / 2.0)).count();
            return Some(Drop::Into(g.id, before));
        }
        let near = [(DockSide::Left, (x - gx) / gw), (DockSide::Right, 1.0 - (x - gx) / gw), (DockSide::Top, (y - gy) / gh), (DockSide::Bottom, 1.0 - (y - gy) / gh)];
        let side = near.into_iter().filter(|n| n.1 < BESIDE && float.is_none()).min_by(|a, b| a.1.total_cmp(&b.1));
        Some(side.map_or(Drop::Into(g.id, g.panels.len()), |(side, _)| Drop::Beside(g.id, side)))
    }

    /// The place [`DockState::target`] would give it, in points of the area.
    fn preview(&self, to: Drop) -> [f32; 4] {
        let [ax, ay, aw, ah] = self.area;
        let r = match to {
            Drop::Into(id, _) => self.rects.get(&id).copied().unwrap_or_default(),
            Drop::Beside(id, side) => side.part(self.rects.get(&id).copied().unwrap_or_default(), 0.5),
            Drop::Edge(_) if self.root.is_none() => [ax, ay, aw, ah],
            Drop::Edge(side) => side.part(self.area, 0.28),
        };
        [r[0] - ax, r[1] - ay, r[2], r[3]]
    }
}

/// One panel of a [`DockArea`]. Its content is built only while it shows.
pub struct DockPanel<'a> {
    id: String,
    title: String,
    icon: Option<&'static Icon>,
    fixed: bool,
    content: Box<dyn FnOnce() -> El + 'a>,
}

impl<'a> DockPanel<'a> {
    /// `id` is what the layout knows it by.
    pub fn new(id: impl Into<String>, title: impl Into<String>, content: impl FnOnce() -> El + 'a) -> DockPanel<'a> {
        DockPanel { id: id.into(), title: title.into(), icon: None, fixed: false, content: Box::new(content) }
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// It can be moved but not closed: what the workspace is about.
    pub fn stays(mut self) -> Self {
        self.fixed = true;
        self
    }
}

/// The area for a [`DockState`]. It fills its place. `key` is unique in the window.
pub struct DockArea<'a, S> {
    key: String,
    state: &'a DockState,
    at: Lens<S, DockState>,
    panels: BTreeMap<String, DockPanel<'a>>,
    /// Every panel's title, also once its content is drawn.
    titles: BTreeMap<String, String>,
    empty: Option<El>,
    on_layout: Option<Ask<S>>,
}

impl<'a, S: 'static> DockArea<'a, S> {
    /// Every panel there is, closed ones too. One that the layout names and the host does not give is
    /// left out of the tabs.
    pub fn new(key: impl Into<String>, state: &'a DockState, at: impl Fn(&mut S) -> &mut DockState + 'static, panels: impl IntoIterator<Item = DockPanel<'a>>) -> Self {
        let panels: BTreeMap<String, DockPanel<'a>> = panels.into_iter().map(|p| (p.id.clone(), p)).collect();
        let titles = panels.iter().map(|(id, p)| (id.clone(), p.title.clone())).collect();
        DockArea { key: key.into(), state, at: Rc::new(at), panels, titles, empty: None, on_layout: None }
    }

    /// Shown while every panel is closed: how to open one.
    pub fn empty(mut self, e: El) -> Self {
        self.empty = Some(e);
        self
    }

    /// A person has changed the arrangement: save it.
    pub fn on_layout(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_layout = Some(Rc::new(f));
        self
    }

    /// Changes the arrangement, then tells the host.
    fn change(&self, f: impl Fn(&mut DockState) + 'static) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (at, told) = (self.at.clone(), self.on_layout.clone());
        move |s, tx| {
            f(at(s));
            if let Some(told) = &told {
                told(s, tx);
            }
        }
    }

    /// The area; an open menu goes into `layer`, which the host mounts over the window.
    pub fn build(mut self, k: &Skin, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let at = self.at.clone();
        let area = col().key(self.key.clone()).role("group").label("Workspace").w_full().h_full().min_w(0.0).min_h(0.0).clip_soft(0.0).on_layout(move |s: &mut S, r| {
            let d = at(s);
            d.area = r;
            // A smaller window keeps what floats in reach.
            for i in 0..d.floats.len() {
                d.floats[i].place = d.held(d.floats[i].place);
            }
        });
        if let Some(whole) = t.whole.and_then(|w| t.groups().into_iter().find(|g| g.id == w)) {
            return area.child(self.group(k, whole, false, layer).grow(1.0).min_h(0.0));
        }
        let docked = match &t.root {
            Some(root) => self.node(k, root, layer),
            None => col().w_full().h_full().center().children(self.empty.take()),
        };
        let mut area = area.child(col().key("docked").w_full().grow(1.0).min_h(0.0).child(docked));
        for f in &t.floats {
            area = area.child(self.float(k, f, layer));
        }
        area.children(self.ghost(k))
    }

    /// Where the dragged panel would go, and its name at the pointer.
    fn ghost(&self, k: &Skin) -> Option<El> {
        let d = self.state.dragged.as_ref()?;
        let place = d.to.map(|to| {
            let [x, y, w, h] = self.state.preview(to);
            el().key("place").absolute(x + 3.0, y + 3.0).size((w - 6.0).max(0.0), (h - 6.0).max(0.0)).radius(k.geometry.card_radius).fill(soft(k, k.accent)).border(2.0, k.accent)
        });
        let title = self.titles.get(&d.panel).cloned().unwrap_or_default();
        let [ax, ay, ..] = self.state.area;
        let chip = row().key("chip").absolute(d.at[0] - ax + 12.0, d.at[1] - ay + 10.0).h(26.0).px(10.0).center().radius(k.geometry.radius).fill(k.raised).border(1.0, k.c.border_strong).child(text(title).font(small(500.0)).color(k.c.text_strong));
        Some(el().key("ghost").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert().a11y_hidden().raise().children(place).child(chip))
    }

    fn node(&mut self, k: &Skin, node: &Node, layer: &mut Vec<El>) -> El {
        match node {
            Node::Group(g) => self.group(k, g, false, layer),
            Node::Split { id, stacked, parts, panes } => {
                let content: Vec<El> = parts.iter().map(|p| self.node(k, p, layer)).collect();
                let (at, id) = (self.at.clone(), *id);
                let e = Resizable::new(format!("{}-split{id}", self.key), panes, move |s: &mut S| {
                    let d = at(s);
                    // Asked twice, as a borrow that is given back cannot be tried first.
                    if d.root.as_mut().is_some_and(|r| r.panes_mut(id).is_some()) {
                        return d.root.as_mut().and_then(|r| r.panes_mut(id)).expect("it was just there");
                    }
                    d.spare.get_or_insert_with(|| self::panes(&[]))
                });
                let e = if *stacked { e.stacked() } else { e };
                let told = self.on_layout.clone();
                e.on_layout(move |s, tx| {
                    if let Some(f) = &told {
                        f(s, tx);
                    }
                })
                .build(k, content)
            }
        }
    }

    fn group(&mut self, k: &Skin, g: &Group, floats: bool, layer: &mut Vec<El>) -> El {
        let id = g.id;
        let known: Vec<String> = g.panels.iter().filter(|p| self.panels.contains_key(*p)).cloned().collect();
        let shown = known.iter().find(|p| **p == g.shown).or(known.first()).cloned();
        let panel_key = format!("{}-panel{id}", self.key);
        let tabs: Vec<El> = known.iter().enumerate().map(|(i, p)| self.tab(k, p, Some(p) == shown.as_ref(), (i, known.len()), &panel_key)).collect();
        // The box reaches past its place, so a focus ring in it is not cut.
        let tabs = col().key("tabs").min_w(0.0).shrink().scroll_x().scroll_edge_fade(16.0).child(row().key("list").role("tablist").label("Panels").orientation(Orientation::Horizontal).focus_group().gap(2.0).px(4.0).children(tabs));
        let menu = shown.as_ref().map(|p| self.menu(k, g, p, layer));
        let grip = floats.then(|| self.grip(k, id, shown.as_deref().unwrap_or_default()));
        let strip = row().key("strip").w_full().h(STRIP).center_y().fill(k.chrome).border_sides([0.0, 0.0, 1.0, 0.0], k.divider).children(grip).child(tabs).child(self.rest(id, floats)).children(menu.map(|m| m.mr(4.0)));
        let body = shown.and_then(|p| self.panels.remove(&p)).map(|p| col().key(format!("body-{}", p.id)).role("tabpanel").label(p.title).w_full().h_full().min_h(0.0).min_w(0.0).child((p.content)()));
        let at = self.at.clone();
        col().key(format!("{}-group{id}", self.key)).w_full().h_full().min_w(0.0).min_h(0.0).fill(k.surface).child(strip).child(col().key(panel_key).w_full().grow(1.0).min_h(0.0).clip_soft(0.0).children(body)).on_layout(move |s: &mut S, r| {
            at(s).rects.insert(id, r);
        })
    }

    /// What is left of the strip beside the tabs: a floating group is moved by it.
    fn rest(&self, id: u32, floats: bool) -> El {
        let e = el().key("rest").grow(1.0).h_full().min_w(8.0);
        if floats { self.moves(e, id).cursor(Cursor::Grab) } else { e }
    }

    fn tab(&self, k: &Skin, panel: &str, on: bool, (i, n): (usize, usize), body: &str) -> El {
        let p = &self.panels[panel];
        let ink = if on { k.c.text_strong } else { k.c.text_weak };
        let (show, close) = (panel.to_owned(), panel.to_owned());
        let e = row().key(format!("{}-tab-{panel}", self.key)).role("tab").label(p.title.clone()).focusable(true).focus_selected(on).press_on_return().controls(body.to_owned()).position_in_set(i + 1, n).h(26.0).max_w(200.0).pl(10.0).pr(if on && !p.fixed { 4.0 } else { 10.0 }).gap(6.0).center_y().radius((k.geometry.radius - 2.0).max(4.0));
        let e = ring(k.interactive_with(e, wash(k), k.c.text_strong.alpha(0.1)), k, -k.geometry.focus_width);
        let e = if on { e.fill(k.selection) } else { e };
        let e = e.children(p.icon.map(|i| glyph(i, 14.0, ink))).child(text(p.title.clone()).font(ui(if on { 500.0 } else { 400.0 })).color(ink).truncate().shrink().min_w(0.0).a11y_hidden());
        let cross = (on && !p.fixed).then(|| {
            let off = self.change(move |d| d.close(&close));
            pressable(el().key("close").size(18.0, 18.0).center().radius(4.0), k, format!("Close {}", p.title)).tab_index(-1).on_press_tx(off).child(glyph(&super::dialog::CLOSE, 11.0, k.c.text_weak))
        });
        let off = panel.to_owned();
        let e = if p.fixed { e } else { e.on_middle_press(self.change(move |d| d.close(&off))) };
        let at = self.at.clone();
        let e = e.on_press(move |s: &mut S| at(s).open(&show));
        let (whole, was) = (panel.to_owned(), self.state.whole.is_some());
        let at = self.at.clone();
        let e = e.on_double_press(move |s: &mut S| at(s).fill(&whole, !was));
        let (at, told, moved) = (self.at.clone(), self.on_layout.clone(), panel.to_owned());
        let e = e.on_drag(move |s: &mut S, d: &mut Drag, tx| {
            let t = at(s);
            match d.phase {
                Phase::Down => {}
                Phase::Move => {
                    // While a group fills the area there is nowhere else to go.
                    if (t.dragged.is_some() || d.dx.hypot(d.dy) > SLIP) && t.whole.is_none() {
                        let p = d.window_point();
                        t.dragged = Some(Dragged { panel: moved.clone(), at: p, to: t.target(p) });
                    }
                }
                Phase::Up => {
                    let to = t.dragged.take().and_then(|g| g.to).filter(|_| !d.cancelled());
                    if to.is_some_and(|to| t.drop(&moved, to))
                        && let Some(f) = &told
                    {
                        f(s, tx);
                    }
                }
            }
        });
        let (at, name) = (self.at.clone(), panel.to_owned());
        e.children(cross).on_layout(move |s: &mut S, r| {
            at(s).tabs.insert(name.clone(), r);
        })
    }

    /// Everything the pointer can do with `panel`, and the closed panels to bring back.
    fn menu(&self, k: &Skin, g: &Group, panel: &str, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let (id, title) = (g.id, self.panels[panel].title.clone());
        let closed_menu = MenuState::default();
        let state = if t.menu_of == id { &t.menu } else { &closed_menu };
        let at = self.at.clone();
        let mut m = ActionMenu::new(format!("{}-menu{id}", self.key), state, move |s: &mut S| {
            let d = at(s);
            if std::mem::replace(&mut d.menu_of, id) != id {
                d.menu = MenuState::default();
            }
            &mut d.menu
        })
        .title(title.clone())
        .end();
        let act = |f: fn(&mut DockState, &str)| {
            let p = panel.to_owned();
            self.change(move |d| f(d, &p))
        };
        let whole = t.whole == Some(id);
        m = if whole { m.item(MenuItem::new("Back to its place"), act(|d, p| d.fill(p, false))) } else { m.item(MenuItem::new("Fill the workspace"), act(|d, p| d.fill(p, true))) };
        let docked = t.root.as_ref().map_or(0, |r| {
            let mut all = Vec::new();
            r.groups(&mut all);
            all.len()
        });
        if !whole {
            // Beside the panels it shares its tabs with, or beside another group.
            if g.panels.len() > 1 && !t.is_floating(panel) {
                m = m.more(MenuItem::new("Split off to the"), "split", |mut m| {
                    for (side, words) in DockSide::ALL {
                        let p = panel.to_owned();
                        m = m.item(MenuItem::new(words), self.change(move |d| {
                            d.drop(&p, Drop::Beside(id, side));
                        }));
                    }
                    m
                });
            }
            if docked > 1 || t.is_floating(panel) || (docked == 1 && g.panels.len() > 1) {
                m = m.more(MenuItem::new("Move to the edge"), "edge", |mut m| {
                    for (side, words) in DockSide::ALL {
                        let p = panel.to_owned();
                        m = m.item(MenuItem::new(words), self.change(move |d| d.move_to_edge(&p, side)));
                    }
                    m
                });
            }
            let others: Vec<(u32, String)> = t.groups().into_iter().filter(|o| o.id != id).filter_map(|o| Some((o.id, self.titles.get(&o.shown)?.clone()))).collect();
            if !others.is_empty() {
                m = m.more(MenuItem::new("Move to the tabs of"), "into", |mut m| {
                    for (to, name) in others {
                        let p = panel.to_owned();
                        m = m.item(MenuItem::new(name), self.change(move |d| {
                            d.drop(&p, Drop::Into(to, usize::MAX));
                        }));
                    }
                    m
                });
            }
            if !t.floats.iter().any(|f| f.group.id == id && f.group.panels.len() == 1) {
                m = m.item(MenuItem::new("Let it float"), act(|d, p| d.float(p)));
            }
        }
        let away: Vec<(&String, &String)> = self.titles.iter().filter(|(id, _)| !t.is_open(id)).collect();
        if !away.is_empty() {
            m = m.line().more(MenuItem::new("Open"), "open", |mut m| {
                for (id, name) in away {
                    let id = id.clone();
                    m = m.item(MenuItem::new(name.clone()), self.change(move |d| d.open(&id)));
                }
                m
            });
        }
        if !self.panels[panel].fixed {
            m = m.line().item(MenuItem::new(format!("Close {title}")), act(|d, p| d.close(p)));
        }
        m.dropdown(super::icon_button(k, &DOTS, &format!("Arrange {title}"), 24.0), k, layer)
    }

    fn float(&mut self, k: &Skin, f: &Float, layer: &mut Vec<El>) -> El {
        let ([x, y, w, h], id) = (f.place, f.group.id);
        let name = self.titles.get(&f.group.shown).cloned().unwrap_or_default();
        let at = self.at.clone();
        let inside = self.group(k, &f.group, true, layer);
        let corner = ring(el().key("size").pin(None, None, Some(1.0), Some(1.0)).size(18.0, 18.0).center().radius(4.0), k, -k.geometry.focus_width).role("button").label(format!("Size of {name}")).description("Arrow keys change it").focusable(true).cursor(Cursor::ResizeNwse);
        let corner = self.sizes(k.interactive_with(corner, wash(k), k.c.text_strong.alpha(0.1)), id).child(glyph(&CORNER, 14.0, k.c.text_weak));
        let e = col().key(format!("{}-float{id}", self.key)).absolute(x, y).size(w, h).radius(k.geometry.card_radius).fill(k.c.bg_base).border(1.0, k.c.border_strong).padding(1.0).raise().child(col().key("held").w_full().h_full().clip_rounded(k.geometry.card_radius - 1.0).child(inside)).child(corner);
        k.elevate(e, &k.elevation.md).on_any_press(move |s: &mut S, _, p, _| {
            if p.x >= 0.0 && p.y >= 0.0 && p.x <= p.w && p.y <= p.h {
                at(s).raise(id);
            }
        })
    }

    /// The handle a floating group is moved by, with the pointer or the arrow keys.
    fn grip(&self, k: &Skin, id: u32, panel: &str) -> El {
        let name = self.titles.get(panel).cloned().unwrap_or_default();
        let e = pressable(el().key("grip").size(22.0, 24.0).ml(4.0).center().radius(4.0), k, format!("Move {name}")).description("Arrow keys move it").cursor(Cursor::Grab);
        self.moves(e, id).child(glyph(&GRIP, 14.0, k.c.text_weak))
    }

    fn moves(&self, e: El, id: u32) -> El {
        self.placed(e, id, |[x, y, w, h], dx, dy| [x + dx, y + dy, w, h])
    }

    fn sizes(&self, e: El, id: u32) -> El {
        self.placed(e, id, |[x, y, w, h], dx, dy| [x, y, w + dx, h + dy])
    }

    /// `e` changes the place of floating group `id` by `f`, dragged or by the arrow keys.
    fn placed(&self, e: El, id: u32, f: fn([f32; 4], f32, f32) -> [f32; 4]) -> El {
        let put = move |d: &mut DockState, place: [f32; 4]| {
            let place = d.held(place);
            if let Some(g) = d.floats.iter_mut().find(|g| g.group.id == id) {
                g.place = place;
            }
        };
        let of = move |d: &DockState| d.floats.iter().find(|g| g.group.id == id).map(|g| g.place);
        let (at, told) = (self.at.clone(), self.on_layout.clone());
        let tell = Rc::new(move |s: &mut S, tx: &mut Tx| {
            if let Some(f) = &told {
                f(s, tx);
            }
        });
        let (keyed, spoken) = (self.at.clone(), tell.clone());
        e.on_drag(move |s: &mut S, d: &mut Drag, tx| {
            let t = at(s);
            match d.phase {
                Phase::Down => t.taken = of(t),
                Phase::Move => {
                    if let Some(from) = t.taken {
                        put(t, f(from, d.dx, d.dy));
                    }
                }
                Phase::Up => {
                    let from = t.taken.take();
                    if let (true, Some(from)) = (d.cancelled(), from) {
                        put(t, from);
                    } else if from != of(t) {
                        tell(s, tx);
                    }
                }
            }
        })
        .on_key(move |s: &mut S, e, tx| {
            let step = if e.mods.shift { 40.0 } else { 10.0 };
            let (dx, dy) = match e.key {
                Key::Left => (-step, 0.0),
                Key::Right => (step, 0.0),
                Key::Up => (0.0, -step),
                Key::Down => (0.0, step),
                _ => return false,
            };
            let t = keyed(s);
            if let Some(from) = of(t) {
                put(t, f(from, dx, dy));
                spoken(s, tx);
            }
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::Cx;

    /// The arrangement in a line: `a*b` are tabs with a shown, `( | )` lie side by side, `( / )` over
    /// each other, with whole percents, and what floats after a tilde.
    fn drawn(s: &DockState) -> String {
        fn tabs(panels: &[String], shown: usize) -> String {
            panels.iter().enumerate().map(|(i, p)| format!("{p}{}", if i == shown { "*" } else { "" })).collect::<Vec<_>>().join(" ")
        }
        fn go(l: &DockLayout) -> String {
            match l {
                DockLayout::Tabs { panels, shown } => tabs(panels, *shown),
                DockLayout::Split { stacked, parts } => format!("({})", parts.iter().map(|(share, p)| format!("{:.0}:{}", share, go(p))).collect::<Vec<_>>().join(if *stacked { " / " } else { " | " })),
            }
        }
        let floats: String = s.floating().iter().map(|f| format!(" ~{}", tabs(&f.panels, f.shown))).collect();
        s.layout().map(|l| go(&l)).unwrap_or_default() + &floats
    }

    fn work() -> DockState {
        DockState::new(&DockLayout::beside([(25.0, DockLayout::tabs(["tree"])), (75.0, DockLayout::stacked([(70.0, DockLayout::tabs(["map", "table"])), (30.0, DockLayout::tabs(["log"]))]))]))
    }

    #[test]
    fn a_layout_goes_out_and_comes_back_the_same() {
        let mut s = work();
        assert_eq!(drawn(&s), "(25:tree* | 75:(70:map* table / 30:log*))");
        s.float("log");
        let (layout, floats) = (s.layout().unwrap(), s.floating());
        let mut again = DockState::default();
        again.set_layout(Some(&layout), &floats);
        assert_eq!((drawn(&again), again.layout()), ("(25:tree* | 75:map* table) ~log*".to_owned(), Some(layout)));
    }

    #[test]
    fn a_broken_layout_is_put_right() {
        let tabs = |panels: &[&str], shown| DockLayout::Tabs { panels: panels.iter().map(|p| (*p).to_owned()).collect(), shown };
        for (layout, want) in [
            (DockLayout::beside([]), ""),
            (tabs(&[], 0), ""),
            (tabs(&["a", "a", "b"], 9), "a* b"),
            (DockLayout::beside([(f32::NAN, tabs(&["a"], 0)), (-5.0, tabs(&["b"], 0))]), "(50:a* | 50:b*)"),
            (DockLayout::beside([(10.0, tabs(&["a"], 0)), (30.0, tabs(&["a"], 0))]), "a*"),
            (DockLayout::beside([(1.0, tabs(&["a"], 0)), (3.0, DockLayout::beside([(1.0, tabs(&["b"], 0)), (2.0, tabs(&["c"], 0))]))]), "(25:a* | 25:b* | 50:c*)"),
        ] {
            assert_eq!(drawn(&DockState::new(&layout)), want, "{layout:?}");
        }
    }

    #[test]
    fn panels_split_join_and_leave_nothing_empty_behind() {
        let mut s = work();
        s.move_beside("table", "map", DockSide::Right);
        assert_eq!(drawn(&s), "(25:tree* | 75:(70:(50:map* | 50:table*) / 30:log*))");
        s.close("log");
        assert_eq!(drawn(&s), "(25:tree* | 38:map* | 38:table*)", "what is left joins the row above it");
        s.move_into("tree", "table");
        assert_eq!(drawn(&s), "(50:map* | 50:table tree*)");
        s.move_to_edge("table", DockSide::Top);
        assert_eq!(drawn(&s), "(28:table* / 72:(50:map* | 50:tree*))");
        s.open("log");
        assert!(s.is_open("log") && s.is_shown("log"));
        for p in ["map", "table", "tree", "log"] {
            s.close(p);
        }
        assert_eq!((drawn(&s).as_str(), s.layout()), ("", None));
        s.open("map");
        assert_eq!(drawn(&s), "map*");
    }

    #[test]
    fn a_closed_panel_comes_back_where_it_was() {
        let mut s = work();
        s.close("table");
        s.open("table");
        assert_eq!(drawn(&s), "(25:tree* | 75:(70:map table* / 30:log*))");
        s.close("log");
        s.open("log");
        assert_eq!(drawn(&s), "(25:tree log* | 75:map table*)", "its group has gone, so the first takes it");
    }

    #[test]
    fn moves_that_mean_nothing_do_nothing() {
        let mut s = work();
        let before = drawn(&s);
        s.move_beside("log", "log", DockSide::Left);
        s.move_beside("log", "nobody", DockSide::Left);
        s.move_into("nobody", "log");
        s.move_into("log", "log");
        s.close("nobody");
        assert!(!s.drop("log", Drop::Into(999, 0)));
        assert_eq!(drawn(&s), before);
        let mut one = DockState::new(&DockLayout::tabs(["map"]));
        one.move_to_edge("map", DockSide::Left);
        assert_eq!(drawn(&one), "map*");
    }

    #[test]
    fn random_moves_never_lose_or_double_a_panel() {
        let mut s = work();
        s.area = [0.0, 0.0, 800.0, 600.0];
        let panels = ["tree", "map", "table", "log"];
        // A small generator, so every run is the same.
        let mut seed = 7u32;
        let mut pick = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        for step in 0..2000 {
            let (a, b) = (panels[pick(4) as usize], panels[pick(4) as usize]);
            let side = DockSide::ALL[pick(4) as usize].0;
            match pick(5) {
                0 => s.move_beside(a, b, side),
                1 => s.move_into(a, b),
                2 => s.move_to_edge(a, side),
                3 => s.float(a),
                _ => {
                    s.close(a);
                    s.open(a);
                }
            }
            let mut all: Vec<String> = s.groups().iter().flat_map(|g| g.panels.clone()).collect();
            all.sort();
            assert_eq!(all, ["log", "map", "table", "tree"], "step {step}: {}", drawn(&s));
            assert!(s.groups().iter().all(|g| g.panels.contains(&g.shown)), "step {step}");
            fn sound(l: &DockLayout) -> bool {
                match l {
                    DockLayout::Tabs { panels, .. } => !panels.is_empty(),
                    DockLayout::Split { parts, stacked } => parts.len() > 1 && (parts.iter().map(|p| p.0).sum::<f32>() - 100.0).abs() < 0.1 && parts.iter().all(|(_, p)| sound(p) && !matches!(p, DockLayout::Split { stacked: s, .. } if s == stacked)),
                }
            }
            assert!(s.layout().is_none_or(|l| sound(&l)), "step {step}: {}", drawn(&s));
        }
    }

    struct Host {
        dock: DockState,
        told: u32,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let panels = [("tree", "Sites"), ("map", "Map"), ("table", "Readings"), ("log", "Log")].map(|(id, title)| {
            let p = DockPanel::new(id, title, move || text(format!("This is {id}")));
            if id == "map" { p.stays() } else { p }
        });
        let e = DockArea::new("dock", &s.dock, |s: &mut Host| &mut s.dock, panels).on_layout(|s, _| s.told += 1).empty(text("Every panel is closed")).build(&skin(), &mut layer);
        rune_kit::root(col().w_full().h(600.0).child(e), layer)
    }

    fn open(dock: DockState) -> Window<Host> {
        let mut w = window(Host { dock, told: 0 }, view, |_, _, _| false);
        w.wait(0.3);
        w
    }

    fn middle(w: &Window<Host>, name: &str) -> [f32; 2] {
        let r = w.rt.elements().into_iter().find(|e| e.role == "tab" && e.label.as_deref() == Some(name)).unwrap_or_else(|| panic!("no tab {name}: {:?}", w.read())).rect;
        [r[0] + 12.0, r[1] + r[3] / 2.0]
    }

    fn drag(w: &mut Window<Host>, name: &str, to: [f32; 2], let_go: bool) {
        let [x, y] = middle(w, name);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        for i in 1..=8 {
            let part = i as f32 / 8.0;
            w.rt.pointer_move(x + (to[0] - x) * part, y + (to[1] - y) * part);
            w.wait(0.02);
        }
        if let_go {
            w.rt.pointer_up(to[0], to[1]);
            w.wait(0.6);
        }
    }

    #[test]
    fn a_tab_is_dragged_beside_into_and_to_the_edge() {
        let mut w = open(work());
        // The window is 520 by 600: the map's group begins at a quarter of it.
        drag(&mut w, "Readings", [480.0, 200.0], true);
        assert_eq!((drawn(&w.rt.state.dock).as_str(), w.rt.state.told), ("(25:tree* | 75:(70:(50:map* | 50:table*) / 30:log*))", 1));
        drag(&mut w, "Log", [200.0, 200.0], true);
        assert_eq!(drawn(&w.rt.state.dock), "(25:tree* | 38:map log* | 38:table*)");
        let foot = w.rt.state.dock.area[1] + w.rt.state.dock.area[3] - 4.0;
        drag(&mut w, "Sites", [300.0, foot], true);
        assert_eq!(drawn(&w.rt.state.dock), "(72:(50:map log* | 50:table*) / 28:tree*)");
        assert!(w.shows("This is log") && !w.shows("This is map"));
    }

    #[test]
    fn a_drag_shows_where_it_goes_and_escape_gives_it_up() {
        let mut w = open(work());
        let before = drawn(&w.rt.state.dock);
        drag(&mut w, "Readings", [480.0, 200.0], false);
        assert!(w.rt.elements().iter().any(|e| e.key.as_deref() == Some("place")));
        w.key(Key::Escape);
        w.rt.pointer_up(480.0, 200.0);
        w.wait(0.3);
        assert_eq!((drawn(&w.rt.state.dock), w.rt.state.told), (before, 0));
        assert!(!w.rt.elements().iter().any(|e| e.key.as_deref() == Some("place") && !e.exiting));
    }

    #[test]
    fn tabs_change_their_order_under_the_pointer() {
        let mut w = open(DockState::new(&DockLayout::tabs(["tree", "map", "table"])));
        let end = middle(&w, "Readings");
        drag(&mut w, "Sites", [end[0] + 60.0, end[1]], true);
        assert_eq!(drawn(&w.rt.state.dock), "map table tree*");
        drag(&mut w, "Sites", [EDGE + 2.0, end[1]], true);
        assert_eq!(drawn(&w.rt.state.dock), "tree* map table");
    }

    #[test]
    fn the_menu_does_all_of_it_from_the_keyboard() {
        let mut w = open(work());
        w.tab_to("Arrange Map");
        w.key(Key::Enter);
        w.wait(0.4);
        assert!(!w.shows("Close Map"), "what stays cannot be closed: {:?}", w.read());
        w.press("Fill the workspace");
        w.wait(0.4);
        assert!(w.shows("This is map") && !w.shows("This is tree"));
        w.tab_to("Arrange Map");
        w.key(Key::Enter);
        w.wait(0.4);
        w.press("Back to its place");
        w.wait(0.4);
        assert!(w.shows("This is tree"));
        w.press("Arrange Log");
        w.wait(0.4);
        w.press("Let it float");
        w.wait(0.6);
        assert_eq!(drawn(&w.rt.state.dock), "(25:tree* | 75:map* table) ~log*");
        let place = w.rt.state.dock.floats[0].place;
        w.tab_to("Move Log");
        w.key(Key::Left);
        w.tab_to("Size of Log");
        w.key(Key::Down);
        let now = w.rt.state.dock.floats[0].place;
        assert_eq!([now[0] - place[0], now[1] - place[1], now[2] - place[2], now[3] - place[3]], [-10.0, 0.0, 0.0, 10.0]);
        w.press("Arrange Log");
        w.wait(0.4);
        w.press("Close Log");
        w.wait(0.6);
        assert!(!w.rt.state.dock.is_open("log"));
    }

    #[test]
    fn with_everything_closed_the_host_says_what_to_do() {
        let mut s = DockState::new(&DockLayout::tabs(["log"]));
        s.close("log");
        let w = open(s);
        assert!(w.shows("Every panel is closed"));
    }

    #[test]
    fn a_floating_group_is_dragged_and_stays_in_the_area() {
        let mut s = work();
        s.area = [0.0, 0.0, 520.0, 600.0];
        s.float("log");
        let mut w = open(s);
        let r = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Move Log")).unwrap().rect;
        let (x, y) = (r[0] + 8.0, r[1] + 8.0);
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.pointer_move(x + 900.0, y + 40.0);
        w.wait(0.05);
        w.rt.pointer_up(x + 900.0, y + 40.0);
        w.wait(0.2);
        let [px, py, pw, _] = w.rt.state.dock.floats[0].place;
        assert_eq!((px + pw, py, w.rt.state.told), (520.0, 88.0, 1));
    }
}
