//! GalaxyView: a whole graph as clusters of stars, placed stably by id (#61).
//!
//! DigitalRust #61: GalaxyView's renderer-independent half. A whole graph as clusters of stars:
//! each cluster is a sunflower (Vogel's spiral) around its hubs, and clusters spiral out from the
//! first one, never overlapping. Placement is seeded by stable ids, not by graph order, and is
//! incremental: a star keeps its place while it lives, so a refresh moves nothing that was there.
//! The host says which cluster each node is in; this module never decides it.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::{Graph, Point, Rect, Viewport, pt};

/// The golden angle in radians: consecutive slots never line up.
pub const GOLDEN: f32 = 2.399_963_2;
/// World points between neighbouring stars in a cluster.
pub const SPACING: f32 = 26.0;
/// World points between two cluster rims.
pub const GAP: f32 = 48.0;
/// About how many stars [`Frame::visible`] keeps on screen: a graph with more thins out as the
/// view zooms out, and every star shows again as it zooms in.
pub const MOST_VISIBLE: usize = 1500;
/// Most links [`Frame::visible`] keeps: tens of thousands of long lines can hang a GPU.
pub const MOST_LINKS: usize = 3000;
/// The smallest star's radius; busier stars grow with the square root of their links.
pub const STAR: f32 = 4.0;
/// The largest star's radius, so that two hubs side by side never cover each other.
pub const LARGEST_STAR: f32 = 0.45 * SPACING;
/// From this zoom every star is named.
pub const NAMES_FROM_ZOOM: f32 = 1.2;
/// From this zoom to [`NAMES_FROM_ZOOM`] only each cluster's hub is named.
pub const HUBS_FROM_ZOOM: f32 = 0.45;

/// Vogel's spiral: slot `k`'s offset from the cluster centre. Neighbours sit about
/// `SPACING` apart, since √π × (SPACING / 1.77) ≈ SPACING.
fn sunflower(k: usize) -> Point {
    let (r, a) = (SPACING / 1.77 * (k as f32 + 0.5).sqrt(), k as f32 * GOLDEN);
    pt(r * a.cos(), r * a.sin())
}

/// A cluster's rim, sized for the next power of two of its slots (at least 8): a cluster only
/// pushes the ones after it when it doubles, not on every new star.
fn rim(slots: usize) -> f32 {
    let room = slots.max(8).next_power_of_two();
    SPACING / 1.77 * (room as f32).sqrt() + 3.0 * STAR + SPACING / 2.0
}

fn degrees(g: &Graph) -> Vec<usize> {
    let mut d = vec![0; g.nodes.len()];
    for e in &g.edges {
        d[e.from] += 1;
        d[e.to] += 1;
    }
    d
}

/// Where everything is, kept across snapshots by id. Collapsed and hidden clusters are the
/// view's choices (presentation), not the host's.
#[derive(Clone, Debug, Default)]
pub struct Galaxy {
    /// Node id → its cluster and its slot in it.
    stars: HashMap<String, (String, usize)>,
    /// Cluster → slots handed out. Slots are never reused, so no star shifts when one leaves.
    // shortcut: a cluster with heavy churn keeps growing its rim; compact on an explicit
    // "re-layout" gesture if a long-running host needs it.
    slots: HashMap<String, usize>,
    /// Clusters in first-seen order: each centre depends only on the clusters before it.
    order: Vec<String>,
    /// Clusters drawn as one disc, by key.
    pub collapsed: HashSet<String>,
    /// Clusters left out of the frame, by key; they keep their room.
    pub hidden: HashSet<String>,
}

/// A drawn node, in the colour of its cluster ([`Cluster::hue`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Star {
    /// Index into [`Graph::nodes`].
    pub node: usize,
    /// Index into [`Frame::clusters`].
    pub cluster: usize,
    /// Its centre, in world points.
    pub at: Point,
    /// Its radius, in world points.
    pub r: f32,
    /// Whether its name shows at this zoom.
    pub named: bool,
}

/// A shown cluster: its key, centre, rim, member nodes (inner slots first) and whether it is
/// drawn as one disc.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// The host's name for it, as given to [`Galaxy::update`].
    pub key: String,
    /// In world points.
    pub centre: Point,
    /// Its radius, in world points, with room for more stars.
    pub rim: f32,
    /// Indices into [`Graph::nodes`], inner slots first.
    pub members: Vec<usize>,
    /// Drawn as one disc: its members have no [`Star`].
    pub collapsed: bool,
    /// The colour index: its place in first-seen order, so filtering never recolours.
    pub hue: usize,
}

/// A line between two shown ends; `count` edges when it stands for several (to a collapsed
/// cluster); `across` when it joins two clusters.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// One end: a star's centre, or a collapsed cluster's. Which end is `a` says nothing about the
    /// edge's direction.
    pub a: Point,
    /// The other end.
    pub b: Point,
    /// The edges between these two ends, either way.
    pub count: usize,
    /// Whether it joins two clusters.
    pub across: bool,
}

/// What a renderer draws: stars, clusters and links at one zoom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The members of every shown cluster that is not collapsed.
    pub stars: Vec<Star>,
    /// The clusters shown: those with members and not hidden.
    pub clusters: Vec<Cluster>,
    /// Lines between shown ends; an edge inside a collapsed cluster has none.
    pub links: Vec<Link>,
    /// The union of the shown clusters' rims, in world points.
    pub bounds: Rect,
}

/// The part of a [`Frame`] that a camera sees ([`Frame::visible`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visible {
    /// Every cluster of the whole frame, at the same index, with only the stars and links to draw.
    pub frame: Frame,
    /// Every star on screen is drawn. When false they would crowd each other, so an even share of
    /// each cluster stands for it.
    pub all: bool,
    /// Links that leave the screen are kept. When false they are too many to tell apart, or to
    /// draw in time, and only links between drawn stars are kept.
    pub leaving: bool,
}

/// What a press lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A graph node index.
    Star(usize),
    /// An index into [`Frame::clusters`] (a collapsed one).
    Cluster(usize),
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum End {
    Star(usize),
    Cluster(usize),
}

impl Galaxy {
    /// Takes a new snapshot: `cluster[i]` is node `i`'s cluster. Stars that stay keep their
    /// slot; gone ones leave a gap; new ones (and ones that changed cluster) take the next slots,
    /// busiest first, then by id, so the same snapshot places the same way in any node order.
    pub fn update(&mut self, g: &Graph, cluster: &[String]) {
        assert_eq!(cluster.len(), g.nodes.len(), "one cluster per node");
        let live: HashSet<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        self.stars.retain(|id, _| live.contains(id.as_str()));
        let deg = degrees(g);
        let mut new: Vec<usize> = (0..g.nodes.len()).filter(|&i| self.stars.get(&g.nodes[i].id).is_none_or(|(c, _)| *c != cluster[i])).collect();
        new.sort_by(|&a, &b| deg[b].cmp(&deg[a]).then_with(|| g.nodes[a].id.cmp(&g.nodes[b].id)));
        for i in new {
            let c = &cluster[i];
            if !self.slots.contains_key(c) {
                self.order.push(c.clone());
            }
            let k = self.slots.entry(c.clone()).or_default();
            self.stars.insert(g.nodes[i].id.clone(), (c.clone(), *k));
            *k += 1;
        }
    }

    /// Every cluster ever seen, in first-seen order, with its live member count: the filter list.
    pub fn clusters(&self) -> Vec<(String, usize)> {
        self.order.iter().map(|c| (c.clone(), self.stars.values().filter(|(k, _)| k == c).count())).collect()
    }

    /// Node id's cluster, if it is placed.
    pub fn cluster_of(&self, id: &str) -> Option<&str> {
        self.stars.get(id).map(|(c, _)| c.as_str())
    }

    /// Each cluster's centre, in `order`: on the golden-angle spiral, pushed out until its rim
    /// clears every earlier one. Hidden clusters keep their room, so showing one moves nothing.
    fn centres(&self) -> Vec<(Point, f32)> {
        let mut placed: Vec<(Point, f32)> = Vec::with_capacity(self.order.len());
        for (k, c) in self.order.iter().enumerate() {
            let r = rim(self.slots[c]);
            let (dx, dy) = ((k as f32 * GOLDEN).cos(), (k as f32 * GOLDEN).sin());
            let mut d = 0.0;
            let at = loop {
                let p = pt(d * dx, d * dy);
                if placed.iter().all(|(q, rq)| (p.x - q.x).hypot(p.y - q.y) >= r + rq + GAP) {
                    break p;
                }
                d += SPACING / 2.0;
            };
            placed.push((at, r));
        }
        placed
    }

    /// The frame at `zoom` for `g` (the snapshot last given to [`Galaxy::update`]). `weight`, one
    /// per node, sizes stars instead of their link count.
    pub fn frame(&self, g: &Graph, weight: Option<&[f32]>, zoom: f32) -> Frame {
        let deg = degrees(g);
        let size = |i: usize| weight.map_or(deg[i] as f32, |w| w[i].max(0.0));
        let centres = self.centres();
        let mut members: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.order.len()];
        let index: HashMap<&str, usize> = self.order.iter().enumerate().map(|(k, c)| (c.as_str(), k)).collect();
        for (i, n) in g.nodes.iter().enumerate() {
            if let Some((c, slot)) = self.stars.get(&n.id) {
                members[index[c.as_str()]].push((*slot, i));
            }
        }
        let mut f = Frame::default();
        // Graph node → its end in this frame: its star, its collapsed cluster, or none (hidden).
        let mut end: Vec<Option<End>> = vec![None; g.nodes.len()];
        for (k, c) in self.order.iter().enumerate() {
            let mut m = std::mem::take(&mut members[k]);
            if m.is_empty() || self.hidden.contains(c) {
                continue;
            }
            m.sort_unstable();
            let (centre, rim) = centres[k];
            let ci = f.clusters.len();
            let collapsed = self.collapsed.contains(c);
            let hub = m.iter().map(|&(_, i)| i).max_by(|&a, &b| size(a).total_cmp(&size(b)).then(b.cmp(&a)));
            for &(slot, i) in &m {
                if collapsed {
                    end[i] = Some(End::Cluster(ci));
                    continue;
                }
                end[i] = Some(End::Star(i));
                let o = sunflower(slot);
                let named = zoom >= NAMES_FROM_ZOOM || (zoom >= HUBS_FROM_ZOOM && Some(i) == hub);
                f.stars.push(Star { node: i, cluster: ci, at: pt(centre.x + o.x, centre.y + o.y), r: (STAR + 1.2 * size(i).sqrt()).min(LARGEST_STAR), named });
            }
            let b = Rect { x: centre.x - rim, y: centre.y - rim, w: 2.0 * rim, h: 2.0 * rim };
            f.bounds = if ci == 0 { b } else { f.bounds.union(&b) };
            f.clusters.push(Cluster { key: c.clone(), centre, rim, members: m.into_iter().map(|(_, i)| i).collect(), collapsed, hue: k });
        }
        let at: HashMap<usize, Point> = f.stars.iter().map(|s| (s.node, s.at)).collect();
        let point = |e: End| match e {
            End::Star(i) => at[&i],
            End::Cluster(c) => f.clusters[c].centre,
        };
        // Edges to or within a collapsed cluster merge into one line per pair of ends.
        let mut seen: HashMap<(End, End), usize> = HashMap::new();
        let star_cluster: HashMap<usize, usize> = f.stars.iter().map(|s| (s.node, s.cluster)).collect();
        for e in &g.edges {
            let (Some(a), Some(b)) = (end[e.from], end[e.to]) else { continue };
            if a == b {
                continue;
            }
            let key = if (point(a).x, point(a).y) <= (point(b).x, point(b).y) { (a, b) } else { (b, a) };
            match seen.get(&key) {
                Some(&li) => f.links[li].count += 1,
                None => {
                    let cl = |x: End| match x {
                        End::Star(i) => star_cluster[&i],
                        End::Cluster(c) => c,
                    };
                    seen.insert(key, f.links.len());
                    f.links.push(Link { a: point(key.0), b: point(key.1), count: 1, across: cl(a) != cl(b) });
                }
            }
        }
        f
    }
}

impl Frame {
    /// What to draw of this frame through `view`: the stars on screen, thinned to about `most`,
    /// and the links with an end among them. `keep` (the selected node) is never thinned out.
    /// A frame of at most `most` stars is returned whole, so that Tab still walks all of it.
    pub fn visible(&self, view: &Viewport, most: usize, keep: Option<usize>) -> Visible {
        if self.stars.len() <= most {
            return Visible { frame: self.clone(), all: true, leaving: true };
        }
        // By zoom and not by what is on screen now, so that panning never changes the share.
        // Powers of two, so that zooming in only adds stars.
        let room = view.size.0 * view.size.1 / (SPACING * view.zoom).powi(2);
        let share = (room.min(self.stars.len() as f32) / most.max(1) as f32).ceil().max(1.0) as usize;
        let share = share.next_power_of_two();
        let on_screen = |p: Point, r: f32| {
            let (s, r) = (view.to_screen(p), r * view.zoom + 24.0);
            s.x > -r && s.y > -r && s.x < view.size.0 + r && s.y < view.size.1 + r
        };
        let (mut cluster, mut place) = (usize::MAX, 0);
        let mut stars = Vec::new();
        for s in &self.stars {
            place = if s.cluster == cluster { place + 1 } else { 0 };
            cluster = s.cluster;
            if (place % share == 0 || keep == Some(s.node)) && on_screen(s.at, s.r) {
                stars.push(s.clone());
            }
        }
        let spot = |p: Point| (p.x.to_bits(), p.y.to_bits());
        let mut ends: HashSet<(u32, u32)> = stars.iter().map(|s| spot(s.at)).collect();
        ends.extend(self.clusters.iter().filter(|c| c.collapsed && on_screen(c.centre, c.rim)).map(|c| spot(c.centre)));
        let on = |l: &Link| (ends.contains(&spot(l.a)), ends.contains(&spot(l.b)));
        let leaving = share == 1 && self.links.iter().filter(|l| on(l).0 || on(l).1).nth(MOST_LINKS).is_none();
        let shown = |l: &&Link| if leaving { on(l).0 || on(l).1 } else { on(l).0 && on(l).1 };
        let links = self.links.iter().filter(shown).take(MOST_LINKS).cloned().collect();
        Visible { frame: Frame { stars, clusters: self.clusters.clone(), links, bounds: self.bounds }, all: share == 1, leaving }
    }

    /// Names the stars for a new zoom, as [`Galaxy::frame`] does without weights for the same
    /// `g`, but without placing them again.
    pub fn name_at(&mut self, g: &Graph, zoom: f32) {
        let deg = degrees(g);
        let mut hubs: Vec<Option<usize>> = vec![None; self.clusters.len()];
        for (i, s) in self.stars.iter().enumerate() {
            let hub = &mut hubs[s.cluster];
            if hub.is_none_or(|h| deg[self.stars[h].node].cmp(&deg[s.node]).then(s.node.cmp(&self.stars[h].node)).is_lt()) {
                *hub = Some(i);
            }
        }
        for (i, s) in self.stars.iter_mut().enumerate() {
            s.named = zoom >= NAMES_FROM_ZOOM || (zoom >= HUBS_FROM_ZOOM && hubs[s.cluster] == Some(i));
        }
    }

    /// The star of graph node `i`, when shown.
    pub fn star(&self, i: usize) -> Option<&Star> {
        self.stars.iter().find(|s| s.node == i)
    }

    /// The nearest star within its radius plus `tolerance`, else the collapsed cluster under `p`.
    pub fn hit(&self, p: Point, tolerance: f32) -> Option<Target> {
        let dist = |q: Point| (p.x - q.x).hypot(p.y - q.y);
        let star = self.stars.iter().filter(|s| dist(s.at) <= s.r + tolerance).min_by(|a, b| dist(a.at).total_cmp(&dist(b.at)));
        star.map(|s| Target::Star(s.node)).or_else(|| self.clusters.iter().position(|c| c.collapsed && dist(c.centre) <= c.rim).map(Target::Cluster))
    }
}

/// A square around a star, for revealing it in a viewport.
pub fn around(s: &Star) -> Rect {
    let r = s.r + 24.0;
    Rect { x: s.at.x - r, y: s.at.y - r, w: 2.0 * r, h: 2.0 * r }
}

/// Nodes whose name or id contains `query`, ignoring case; none for a blank query.
pub fn search(g: &Graph, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    (0..g.nodes.len()).filter(|&i| g.nodes[i].name.to_lowercase().contains(&q) || g.nodes[i].id.to_lowercase().contains(&q)).collect()
}

/// The frame as text, two decimals, so two runs compare byte for byte.
pub fn canonical(g: &Graph, f: &Frame) -> String {
    let mut out = String::new();
    for c in &f.clusters {
        let _ = writeln!(out, "cluster\t{}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}", c.key, c.centre.x, c.centre.y, c.rim, c.members.len(), c.collapsed);
    }
    for s in &f.stars {
        let _ = writeln!(out, "star\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{}", g.nodes[s.node].id, s.cluster, s.at.x, s.at.y, s.r, s.named);
    }
    for l in &f.links {
        let _ = writeln!(out, "link\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}", l.a.x, l.a.y, l.b.x, l.b.y, l.count, l.across);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::clustered;
    use std::time::Instant;

    fn galaxy(g: &Graph, c: &[String]) -> Galaxy {
        let mut x = Galaxy::default();
        x.update(g, c);
        x
    }

    #[test]
    fn same_snapshot_same_frame_in_any_node_order() {
        let (g, c) = clustered(200, 6, 7);
        let f = galaxy(&g, &c).frame(&g, None, 1.0);
        assert_eq!(canonical(&g, &f), canonical(&g, &galaxy(&g, &c).frame(&g, None, 1.0)));
        // Reverse the nodes (and remap the edges): every star lands where it did, by id.
        let n = g.nodes.len();
        let mut r = g.clone();
        r.nodes.reverse();
        for e in &mut r.edges {
            (e.from, e.to) = (n - 1 - e.from, n - 1 - e.to);
        }
        let rc: Vec<String> = c.iter().rev().cloned().collect();
        let rf = galaxy(&r, &rc).frame(&r, None, 1.0);
        let by_id = |g: &Graph, f: &Frame| f.stars.iter().map(|s| (g.nodes[s.node].id.clone(), (s.at.x, s.at.y))).collect::<HashMap<_, _>>();
        assert_eq!(by_id(&g, &f), by_id(&r, &rf));
    }

    #[test]
    fn clusters_never_overlap_and_stars_stay_inside() {
        let (g, c) = clustered(1000, 12, 3);
        let f = galaxy(&g, &c).frame(&g, None, 1.0);
        assert_eq!(f.stars.len(), 1000);
        for (i, a) in f.clusters.iter().enumerate() {
            for b in &f.clusters[i + 1..] {
                assert!((a.centre.x - b.centre.x).hypot(a.centre.y - b.centre.y) >= a.rim + b.rim + GAP - 0.01);
            }
        }
        for s in &f.stars {
            let k = &f.clusters[s.cluster];
            assert!((s.at.x - k.centre.x).hypot(s.at.y - k.centre.y) + s.r <= k.rim, "{s:?} leaves {}", k.key);
        }
    }

    #[test]
    fn a_refresh_moves_no_star_that_stays() {
        let (mut g, mut c) = clustered(120, 5, 9);
        let mut x = galaxy(&g, &c);
        let before = x.frame(&g, None, 1.0);
        let pos = |g: &Graph, f: &Frame, id: &str| f.stars.iter().find(|s| g.nodes[s.node].id == id).map(|s| s.at);
        // One new node in an existing cluster, linked to the first node; one node gone.
        let mut extra = g.nodes[0].clone();
        extra.id = "n-new".into();
        g.nodes.push(extra);
        c.push(c[0].clone());
        let mut link = g.edges[0].clone();
        (link.id, link.from, link.to) = ("e-new".into(), 0, g.nodes.len() - 1);
        g.edges.push(link);
        let gone = g.nodes.remove(5).id;
        c.remove(5);
        g.edges.retain(|e| e.from != 5 && e.to != 5);
        for e in &mut g.edges {
            e.from -= usize::from(e.from > 5);
            e.to -= usize::from(e.to > 5);
        }
        x.update(&g, &c);
        let after = x.frame(&g, None, 1.0);
        let (g0, _) = clustered(120, 5, 9);
        for n in g0.nodes.iter().filter(|n| n.id != gone) {
            assert_eq!(pos(&g0, &before, &n.id), pos(&g, &after, &n.id), "{} moved", n.id);
        }
        assert!(pos(&g, &after, "n-new").is_some());
    }

    #[test]
    fn collapse_merges_links_and_hit_finds_the_disc() {
        let (g, c) = clustered(100, 4, 1);
        let mut x = galaxy(&g, &c);
        let open = x.frame(&g, None, 1.0);
        let key = open.clusters[0].key.clone();
        x.collapsed.insert(key.clone());
        let f = x.frame(&g, None, 1.0);
        let k = f.clusters.iter().position(|k| k.key == key).expect("still shown");
        assert!(f.clusters[k].collapsed && f.stars.iter().all(|s| s.cluster != k));
        assert!(f.links.len() < open.links.len());
        let total = |f: &Frame| f.links.iter().map(|l| l.count).sum::<usize>();
        let inside = g.edges.iter().filter(|e| c[e.from] == key && c[e.to] == key).count();
        assert_eq!(total(&f), total(&open) - inside, "every edge is still counted, bar those inside");
        assert_eq!(f.hit(f.clusters[k].centre, 0.0), Some(Target::Cluster(k)));
        let s = &f.stars[0];
        assert_eq!(f.hit(s.at, 0.0), Some(Target::Star(s.node)));
        x.hidden.insert(key);
        let h = x.frame(&g, None, 1.0);
        assert!(h.clusters.iter().all(|k| !k.collapsed));
        assert_eq!(h.clusters[0].hue, 1, "hiding never recolours");
    }

    #[test]
    fn names_follow_the_zoom_and_search_ignores_case() {
        let (g, c) = clustered(60, 3, 2);
        let x = galaxy(&g, &c);
        let named = |z| x.frame(&g, None, z).stars.iter().filter(|s| s.named).count();
        assert_eq!(named(0.3), 0);
        assert_eq!(named(0.6), 3, "one hub per cluster");
        assert_eq!(named(NAMES_FROM_ZOOM), 60);
        assert_eq!(search(&g, "  STAR 1"), (0..60).filter(|&i| g.nodes[i].name.starts_with("Star 1")).collect::<Vec<_>>());
        assert!(search(&g, " ").is_empty());
    }

    #[test]
    fn a_new_zoom_names_as_a_new_frame_does() {
        let (mut g, c) = clustered(200, 6, 5);
        // Two hubs of one cluster, both past the largest star's size.
        let same: Vec<usize> = (0..200).filter(|&i| c[i] == c[0]).collect();
        let link = g.edges[0].clone();
        let to = |from: usize, n: usize| (0..n).map(move |i| (from, 199 - i));
        for (from, to) in to(same[0], 60).chain(to(same[1], 90)) {
            g.edges.push(crate::Edge { from, to, ..link.clone() });
        }
        let x = galaxy(&g, &c);
        let mut f = x.frame(&g, None, 1.0);
        for z in [0.2, 0.6, 2.0] {
            f.name_at(&g, z);
            assert_eq!(f, x.frame(&g, None, z), "at {z}");
        }
    }

    #[test]
    fn only_what_the_camera_sees_is_visible() {
        let (g, c) = clustered(8000, 3, 7);
        let f = galaxy(&g, &c).frame(&g, None, 1.0);
        let size = (800.0, 600.0);
        let far = Viewport::fit(size, &f.bounds);
        let far = Viewport { zoom: 0.05, pan: pt(400.0 - f.bounds.center().x * 0.05, 300.0 - f.bounds.center().y * 0.05), ..far };
        let last = f.stars.last().expect("stars").node;
        let v = f.visible(&far, 500, Some(last));
        assert!(!v.all && v.frame.stars.len() <= 510 && v.frame.stars.len() > 200, "{}", v.frame.stars.len());
        assert_eq!(v.frame.clusters, f.clusters, "every galaxy still shows");
        assert!(v.frame.star(last).is_some(), "the selected star is never thinned out");
        let at: HashSet<(u32, u32)> = v.frame.stars.iter().map(|s| (s.at.x.to_bits(), s.at.y.to_bits())).collect();
        assert!(v.frame.links.iter().all(|l| at.contains(&(l.a.x.to_bits(), l.a.y.to_bits())) && at.contains(&(l.b.x.to_bits(), l.b.y.to_bits()))));

        let c0 = f.clusters[0].centre;
        let near = Viewport { zoom: 1.5, pan: pt(400.0 - c0.x * 1.5, 300.0 - c0.y * 1.5), size };
        let v = f.visible(&near, 1500, None);
        let inside = |s: &&Star| {
            let p = near.to_screen(s.at);
            p.x >= 0.0 && p.y >= 0.0 && p.x <= size.0 && p.y <= size.1
        };
        assert!(v.all && f.stars.iter().filter(inside).all(|s| v.frame.stars.contains(s)), "close up, every star on screen shows");
        assert!(v.frame.stars.len() < f.stars.len() / 4);
        assert_eq!(f.visible(&near, 8000, None).frame, f, "a small graph stays whole");
        assert!(v.leaving && v.frame.links.len() <= MOST_LINKS);

        // A hub with more links than can be drawn: only those between stars on screen.
        let mut hub = f.clone();
        let centre = hub.stars[0].at;
        hub.links = hub.stars[1..].iter().map(|s| Link { a: centre, b: s.at, count: 1, across: false }).collect();
        let v = hub.visible(&near, 1500, None);
        assert!(!v.leaving && !v.frame.links.is_empty() && v.frame.links.len() < v.frame.stars.len());
    }

    #[test]
    fn large_frames_are_timed() {
        for n in [100, 1000] {
            let (g, c) = clustered(n, 12, 7);
            let t = Instant::now();
            let x = galaxy(&g, &c);
            let f = x.frame(&g, None, 1.0);
            eprintln!("galaxy({n}): update + frame {:?}, {} links", t.elapsed(), f.links.len());
            assert_eq!(f.stars.len(), n);
        }
    }
}
