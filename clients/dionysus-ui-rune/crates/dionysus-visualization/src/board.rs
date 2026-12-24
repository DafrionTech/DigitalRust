//! GridCanvas boards: kanban, story map, service blueprint, event model (#77, #95, #96, #115, #116).
//!
//! GridCanvas (#77): fixed row × column boards, drawn as ArchitectureCanvas [`Figure`]s. One
//! typed snapshot, [`Board`] (columns, rows, cards in cells, links between cards), serves the
//! kanban (#115), story map (#116), service blueprint (#95) and event model (#96); each says
//! what its rows and columns are. Cards stack in their cell; links run through the empty gaps
//! between columns and the corridors between rows, never through a card.

use std::collections::{BTreeMap, BTreeSet};

use crate::architecture::{Align, Block, Figure, Head, Notation, Outline, Role, Source, Swatch, Tone, Wire, budget, finish, r, run, text_w, upper, wrap};
use crate::kit::{block, centred, line, measure, pill, titled};
use crate::{Point, Rect, pt};

/// One card of a [`Board`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    /// Not empty and unique among the cards; its block has the same id.
    pub id: String,
    /// Index into [`Board::rows`].
    pub row: usize,
    /// Index into [`Board::columns`].
    pub col: usize,
    /// What the card says.
    pub text: String,
    /// A second, weaker line: an owner, an estimate, a field list.
    pub note: String,
    /// The card that matters: in the accent.
    pub focal: bool,
    /// Blocked (kanban), out of scope or not built yet: dashed, and said.
    pub dashed: bool,
}

/// A link between two cards, by id, with what it means in words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardLink {
    /// The card it leaves, by id.
    pub from: String,
    /// The card it leads to, by id.
    pub to: String,
    /// What it means: said in the wire's name, not drawn. May be empty.
    pub label: String,
    /// The model relationship it shows: the wire's source. `None`: a synthesized `from->to` id.
    pub id: Option<String>,
}

/// A board's snapshot, for [`board`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    /// The figure's title.
    pub title: String,
    /// Column headings, left to right.
    pub columns: Vec<String>,
    /// Row names; a single empty name means no row headers (a plain kanban).
    pub rows: Vec<String>,
    /// In any order; cards of one cell stack in this order.
    pub cards: Vec<Card>,
    /// What leads to what.
    pub links: Vec<CardLink>,
    /// A kanban column's work-in-progress limit, by column.
    pub limits: Vec<Option<usize>>,
    /// A named dashed line under a row (a service blueprint's line of visibility).
    pub lines: Vec<(usize, String)>,
}

const HEAD_H: f32 = 40.0;
const CARD_W: f32 = 150.0;

/// What a board notation calls its rows' cards, and how strongly each row's cards are filled.
fn row_kind(n: Notation, row: usize) -> (&'static str, usize) {
    match (n, row) {
        (Notation::StoryMap, 0) => ("activity", 1),
        (Notation::StoryMap, _) => ("story", 0),
        (Notation::EventModeling, 0) => ("screen", 2),
        (Notation::EventModeling, 1) => ("command", 0),
        (Notation::EventModeling, 2) => ("event", 1),
        (Notation::EventModeling, _) => ("read model", 2),
        (Notation::ServiceBlueprint, 0) => ("customer action", 1),
        (Notation::ServiceBlueprint, _) => ("step", 0),
        _ => ("card", 0),
    }
}

/// `b` drawn as `n`: [`Notation::Kanban`], [`Notation::StoryMap`],
/// [`Notation::ServiceBlueprint`] or [`Notation::EventModeling`]. Refused when a card is
/// outside the grid, an id repeats, or a link names a card that is not there.
pub fn board(n: Notation, b: &Board) -> Result<Figure, String> {
    if !matches!(n, Notation::Kanban | Notation::StoryMap | Notation::ServiceBlueprint | Notation::EventModeling) {
        return Err(format!("a {} is not drawn on a board", n.word()));
    }
    let mut seen = BTreeSet::new();
    for c in &b.cards {
        if c.id.is_empty() || !seen.insert(&c.id) {
            return Err(format!("card id \"{}\" is empty or used twice", c.id));
        }
        if c.row >= b.rows.len() || c.col >= b.columns.len() {
            return Err(format!("card {} is outside the {}×{} board", c.id, b.rows.len(), b.columns.len()));
        }
    }
    let find = |id: &str| b.cards.iter().position(|c| c.id == id);
    let mut ends = Vec::new();
    for l in &b.links {
        let (Some(s), Some(t)) = (find(&l.from), find(&l.to)) else { return Err(format!("a link joins {} and {}, and one is not a card", l.from, l.to)) };
        ends.push((s, t));
    }
    let headed = !(b.rows.len() == 1 && b.rows[0].is_empty());
    let head_w = if headed { b.rows.iter().map(|r| wrap(r, 16).iter().map(|l| text_w(&upper(l), 9.5, true)).fold(0.0, f32::max)).fold(96.0, f32::max) + 28.0 } else { 0.0 };
    let lines: Vec<Vec<crate::kit::Line>> = b.cards.iter().map(|c| titled(&c.text, 20, &c.note)).collect();
    let count = |col: usize| b.cards.iter().filter(|c| c.col == col).count();
    let header = |col: usize| match b.limits.get(col).copied().flatten() {
        Some(max) => format!("{} · {} / {max}", upper(&b.columns[col]), count(col)),
        None if n == Notation::Kanban => format!("{} · {}", upper(&b.columns[col]), count(col)),
        None => upper(&b.columns[col]),
    };
    let over = |col: usize| b.limits.get(col).copied().flatten().is_some_and(|max| count(col) > max);
    let col_w: Vec<f32> = (0..b.columns.len())
        .map(|col| b.cards.iter().enumerate().filter(|(_, c)| c.col == col).map(|(i, _)| measure(&lines[i]).0 + 24.0).fold(CARD_W, f32::max).max(text_w(&header(col), 9.5, true) + 24.0))
        .collect();
    let card_h: Vec<f32> = lines.iter().map(|l| measure(l).1 + 16.0).collect();
    // Cards in a cell, in the order given.
    let mut cell: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, c) in b.cards.iter().enumerate() {
        cell.entry((c.row, c.col)).or_default().push(i);
    }
    let cell_h = |row: usize, col: usize| cell.get(&(row, col)).map_or(0.0, |v| v.iter().map(|&i| card_h[i] + 8.0).sum::<f32>() - 8.0);
    let row_h: Vec<f32> = (0..b.rows.len()).map(|row| (0..b.columns.len()).map(|col| cell_h(row, col)).fold(44.0, f32::max) + 24.0).collect();
    // Which gaps and corridors each link uses: (gap index, lane) and (corridor index, lane).
    let mut gap_lanes = vec![0usize; b.columns.len() + 1];
    let mut corridor_lanes = vec![0usize; b.rows.len() + 1];
    let straight = |s: usize, t: usize| {
        let (cs, ct) = (&b.cards[s], &b.cards[t]);
        cs.col == ct.col && ct.row == cs.row + 1 && cell[&(cs.row, cs.col)].last() == Some(&s) && cell[&(ct.row, ct.col)].first() == Some(&t)
    };
    let mut plan = Vec::new();
    for &(s, t) in &ends {
        let (cs, ct) = (&b.cards[s], &b.cards[t]);
        if straight(s, t) {
            plan.push((None, None));
            continue;
        }
        // Out of the side facing the target (the right for the same column), in through the
        // side facing the gap it arrives by.
        let first = if ct.col >= cs.col { cs.col + 1 } else { cs.col };
        let last = if ct.col > cs.col { ct.col } else { ct.col + 1 };
        let a = (first, gap_lanes[first]);
        gap_lanes[first] += 1;
        let mid = (first != last).then(|| {
            let c = (cs.row + 1, corridor_lanes[cs.row + 1]);
            corridor_lanes[cs.row + 1] += 1;
            let g = (last, gap_lanes[last]);
            gap_lanes[last] += 1;
            (c, g)
        });
        plan.push((Some(a), mid));
    }
    let line_room = |row: usize| if b.lines.iter().any(|(k, _)| *k + 1 == row) { 22.0 } else { 0.0 };
    let gap_w: Vec<f32> = gap_lanes.iter().enumerate().map(|(k, &n)| if k == 0 { 16.0 } else { (20.0 + n as f32 * 10.0).max(24.0) }).collect();
    let corridor_h: Vec<f32> = (0..=b.rows.len()).map(|k| if k == 0 { 12.0 } else { (12.0 + line_room(k) + corridor_lanes[k] as f32 * 10.0).max(14.0) }).collect();
    let mut col_x = Vec::new();
    let mut x = head_w;
    for (col, w) in col_w.iter().enumerate() {
        x += gap_w[col];
        col_x.push(x);
        x += w;
    }
    let right = x + 16.0;
    let mut row_y = Vec::new();
    let mut y = HEAD_H;
    for (row, h) in row_h.iter().enumerate() {
        y += corridor_h[row];
        row_y.push(y);
        y += h;
    }
    let mut blocks: Vec<Block> = Vec::new();
    for (col, name) in b.columns.iter().enumerate() {
        let at = r(col_x[col], 0.0, col_w[col], HEAD_H - 6.0);
        let tone = if over(col) { Tone::Warn } else { Tone::Strong };
        let limit = match b.limits.get(col).copied().flatten() {
            Some(max) => format!(", {} cards, limit {max}{}", count(col), if over(col) { ", over its limit" } else { "" }),
            None if n == Notation::Kanban => format!(", {} cards", count(col)),
            None => String::new(),
        };
        blocks.push(Block { runs: vec![run(r(at.x + 8.0, at.y, at.w - 16.0, at.h), header(col), 9.5, true, Align::Middle, tone)], depth: 1, ..block(format!("column-{col}"), Role::Band, Outline::Box, at, format!("Column {name}{limit}")) });
    }
    for (row, name) in b.rows.iter().enumerate() {
        let at = r(0.0, row_y[row], right, row_h[row]);
        let mut runs = Vec::new();
        if headed {
            let words = wrap(name, 16);
            let top = at.y + (at.h - words.len() as f32 * 15.0) / 2.0;
            for (j, w) in words.iter().enumerate() {
                runs.push(run(r(12.0, top + j as f32 * 15.0, head_w - 24.0, 15.0), upper(w), 9.5, true, Align::Start, Tone::Strong));
            }
        }
        let what = if n == Notation::StoryMap && row > 0 { "Release slice" } else { "Row" };
        blocks.push(Block { runs, depth: row % 2 + 1, ..block(format!("row-{row}"), Role::Scope, Outline::Box, at, format!("{what} {name}")) });
    }
    let mut at: Vec<Rect> = vec![Rect::default(); b.cards.len()];
    for (&(row, col), ids) in &cell {
        let mut y = row_y[row] + 12.0;
        for &i in ids {
            at[i] = r(col_x[col], y, col_w[col], card_h[i]);
            y += card_h[i] + 8.0;
        }
    }
    for (i, c) in b.cards.iter().enumerate() {
        let (kind, depth) = row_kind(n, c.row);
        let where_ = if headed { format!("{}, {}", b.rows[c.row], b.columns[c.col]) } else { b.columns[c.col].clone() };
        let note = if c.note.is_empty() { String::new() } else { format!(", {}", c.note) };
        let flag = if !c.dashed { "" } else if n == Notation::Kanban { ", blocked" } else { ", not built yet" };
        let name = format!("{} {}{note}, in {where_}{flag}{}", upper_first(kind), c.text, if c.focal { ", focal" } else { "" });
        blocks.push(Block { source: Source::Element(c.id.clone()), runs: centred(r(at[i].x + 8.0, at[i].y + 4.0, at[i].w - 16.0, at[i].h - 8.0), &lines[i]), depth, dashed: c.dashed, accent: c.focal, ..block(c.id.clone(), Role::Node, Outline::Box, at[i], name) });
    }
    let gap_x = |k: usize, j: usize| {
        let left = if k == 0 { head_w } else { col_x[k - 1] + col_w[k - 1] };
        left + 10.0 + j as f32 * 10.0
    };
    let corridor_top = |k: usize| if k == 0 { HEAD_H } else { row_y[k - 1] + row_h[k - 1] };
    let corridor_y = |k: usize, j: usize| corridor_top(k) + 6.0 + line_room(k) + j as f32 * 10.0;
    let mut wires: Vec<Wire> = Vec::new();
    for (k, name) in &b.lines {
        if *k + 1 >= b.rows.len() {
            continue;
        }
        let y = corridor_top(k + 1) + 11.0;
        wires.push(Wire { dashed: true, label: headed.then(|| pill(pt(head_w / 2.0, y), name)), ..line(format!("line-{k}"), vec![pt(0.0, y), pt(right, y)], Head::None, upper_first(name)) });
    }
    for (e, l) in b.links.iter().enumerate() {
        let (s, t) = ends[e];
        let (a, z) = (at[s], at[t]);
        let (cs, ct) = (&b.cards[s], &b.cards[t]);
        let points: Vec<Point> = match plan[e] {
            (None, _) => vec![pt(a.center().x, a.y + a.h), pt(z.center().x, z.y)],
            (Some((g, j)), mid) => {
                let out = if g > cs.col { a.x + a.w } else { a.x };
                let mut p = vec![pt(out, a.center().y), pt(gap_x(g, j), a.center().y)];
                let last_gap = match mid {
                    Some(((c, cj), (g2, j2))) => {
                        p.extend([pt(gap_x(g, j), corridor_y(c, cj)), pt(gap_x(g2, j2), corridor_y(c, cj))]);
                        g2
                    }
                    None => g,
                };
                let x = p.last().map_or(0.0, |q| q.x);
                let into = if last_gap > ct.col { z.x + z.w } else { z.x };
                p.extend([pt(x, z.center().y), pt(into, z.center().y)]);
                p.dedup_by(|q, o| (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01);
                p
            }
        };
        let says = if l.label.is_empty() { String::new() } else { format!(", {}", l.label) };
        wires.push(Wire { source: Source::Relationship(l.id.clone().unwrap_or_else(|| format!("{}->{}", l.from, l.to))), ..line(format!("link-{e}"), points, Head::Arrow, format!("{} to {}{says}", cs.text, ct.text)) });
    }
    let mut legend = Vec::new();
    match n {
        Notation::Kanban => {
            legend.push((Swatch::Box, "a card: work in that state; the header counts cards against the limit".to_owned()));
            if b.cards.iter().any(|c| c.dashed) {
                legend.push((Swatch::DashedBox, "blocked".into()));
            }
            if (0..b.columns.len()).any(over) {
                legend.push((Swatch::Box, "a header in the warning colour: over its limit, said in numbers".into()));
            }
        }
        Notation::StoryMap => {
            legend.push((Swatch::StrongBox, "activity: the backbone, left to right in the user's order".into()));
            legend.push((Swatch::Box, "story: under its activity, in the release slice that ships it".into()));
        }
        Notation::ServiceBlueprint => {
            legend.push((Swatch::StrongBox, "customer action".into()));
            legend.push((Swatch::Box, "a step by the service, in the row of who does it".into()));
            legend.push((Swatch::Dashed, "a named line between rows: interaction, visibility, internal interaction".into()));
        }
        _ => {
            legend.push((Swatch::WeakBox, "screen or read model".into()));
            legend.push((Swatch::Box, "command".into()));
            legend.push((Swatch::StrongBox, "event, in time order left to right".into()));
        }
    }
    if !b.links.is_empty() {
        legend.push((Swatch::Line, "leads to".into()));
    }
    if b.cards.iter().any(|c| c.focal) {
        legend.push((Swatch::AccentBox, "the card that matters".into()));
    }
    let mut f = finish(n, &b.title, blocks, wires, legend);
    let notes = &mut f.notes;
    match n {
        Notation::Kanban => {
            budget(notes, "columns", b.columns.len(), 7, "merge states");
            budget(notes, "cards", b.cards.len(), 30, "filter the board");
        }
        Notation::StoryMap => {
            budget(notes, "activities", b.columns.len(), 8, "split the journey");
            budget(notes, "release slices", b.rows.len().saturating_sub(1), 4, "plan fewer releases ahead");
        }
        Notation::ServiceBlueprint => {
            budget(notes, "steps", b.columns.len(), 8, "split the journey into phases");
            budget(notes, "rows", b.rows.len(), 5, "keep the standard rows");
        }
        _ => budget(notes, "slices", b.columns.len(), 8, "split the model by workflow"),
    }
    budget(notes, "accent elements", b.cards.iter().filter(|c| c.focal).count(), 1, "keep the accent for the card that matters");
    Ok(f)
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

// ---- Fixtures ----

fn card(id: &str, row: usize, col: usize, text: &str, note: &str) -> Card {
    Card { id: id.into(), row, col, text: text.into(), note: note.into(), focal: false, dashed: false }
}

fn link(from: &str, to: &str, label: &str) -> CardLink {
    CardLink { from: from.into(), to: to.into(), label: label.into(), id: None }
}

/// A team's board: five states, a limit of three in progress that is exceeded, one blocked card.
pub fn team_board() -> Board {
    let mut cards = vec![
        card("k1", 0, 0, "Export to CSV", "Ana"),
        card("k2", 0, 0, "Dark mode", ""),
        card("k3", 0, 1, "Search filters", "Ben"),
        card("k4", 0, 2, "Invoice PDF", "Ana"),
        card("k5", 0, 2, "Password reset", "Chen"),
        card("k6", 0, 2, "Audit log", "Dev"),
        card("k7", 0, 2, "Rate limits", "Ben"),
        card("k8", 0, 3, "Sign-in page", "Chen"),
        card("k9", 0, 4, "Onboarding email", "Dev"),
    ];
    cards[5].dashed = true;
    cards[5].focal = true;
    Board { title: "Team board".into(), columns: ["Backlog", "Ready", "In progress", "Review", "Done"].map(String::from).to_vec(), rows: vec![String::new()], cards, links: Vec::new(), limits: vec![None, Some(3), Some(3), Some(2), None], lines: Vec::new() }
}

/// Ordering food: four activities, the walking skeleton and one later release.
pub fn food_order_map() -> Board {
    let mut cards = vec![
        card("a1", 0, 0, "Find a restaurant", ""),
        card("a2", 0, 1, "Choose dishes", ""),
        card("a3", 0, 2, "Pay", ""),
        card("a4", 0, 3, "Track delivery", ""),
        card("s1", 1, 0, "Search by name", ""),
        card("s2", 1, 1, "Add to basket", ""),
        card("s3", 1, 2, "Pay by card", ""),
        card("s4", 1, 3, "See order status", ""),
        card("s5", 2, 0, "Filter by cuisine", ""),
        card("s6", 2, 1, "Save favourites", ""),
        card("s7", 2, 2, "Pay with wallet", ""),
        card("s8", 2, 3, "Live map", ""),
        card("s9", 2, 0, "Open now", ""),
    ];
    cards[6].focal = true;
    Board { title: "Food ordering story map".into(), columns: ["Find", "Choose", "Pay", "Track"].map(String::from).to_vec(), rows: ["Backbone", "Release 1: walking skeleton", "Release 2"].map(String::from).to_vec(), cards, links: Vec::new(), limits: Vec::new(), lines: Vec::new() }
}

/// A hotel stay: four moments, five rows, three lines.
pub fn hotel_stay() -> Board {
    let mut cards = vec![
        card("c1", 0, 0, "Book a room", "website"),
        card("c2", 0, 1, "Check in", "lobby"),
        card("c3", 0, 2, "Order room service", "phone"),
        card("c4", 0, 3, "Check out", "lobby"),
        card("f1", 1, 1, "Receptionist hands key", ""),
        card("f2", 1, 2, "Waiter delivers tray", ""),
        card("f3", 1, 3, "Receptionist prints bill", ""),
        card("b1", 2, 0, "Reservation confirmed", ""),
        card("b2", 2, 1, "Room assigned", ""),
        card("b3", 2, 2, "Kitchen cooks order", ""),
        card("p1", 3, 0, "Booking system", ""),
        card("p2", 3, 1, "Housekeeping status", ""),
        card("p3", 3, 3, "Billing system", ""),
    ];
    cards[5].focal = true;
    let links = vec![link("c2", "f1", "asks"), link("f2", "b3", "waits on"), link("b2", "p2", "reads"), link("c1", "b1", "creates")];
    Board {
        title: "Hotel stay blueprint".into(),
        columns: ["Book", "Arrive", "Stay", "Leave"].map(String::from).to_vec(),
        rows: ["Customer", "Frontstage", "Backstage", "Support"].map(String::from).to_vec(),
        cards,
        links,
        limits: Vec::new(),
        lines: vec![(0, "line of interaction".into()), (1, "line of visibility".into()), (2, "line of internal interaction".into())],
    }
}

/// Registering for an event: two slices, screen to command to event to read model.
pub fn event_registration() -> Board {
    let mut cards = vec![
        card("ui1", 0, 0, "Registration form", ""),
        card("cmd1", 1, 0, "Register attendee", "name, email"),
        card("ev1", 2, 1, "Attendee registered", ""),
        card("rm1", 3, 1, "Attendee list", ""),
        card("ui2", 0, 2, "Badge print screen", ""),
        card("cmd2", 1, 2, "Print badge", ""),
        card("ev2", 2, 3, "Badge printed", ""),
    ];
    cards[2].focal = true;
    let links = vec![link("ui1", "cmd1", ""), link("cmd1", "ev1", ""), link("ev1", "rm1", ""), link("rm1", "ui2", ""), link("ui2", "cmd2", ""), link("cmd2", "ev2", "")];
    Board { title: "Event registration model".into(), columns: ["Register", "Confirm", "Arrive", "Badge"].map(String::from).to_vec(), rows: ["Screens", "Commands", "Events", "Read models"].map(String::from).to_vec(), cards, links, limits: Vec::new(), lines: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::{assert_clean, inside};

    fn all() -> Vec<Figure> {
        vec![board(Notation::Kanban, &team_board()).unwrap(), board(Notation::StoryMap, &food_order_map()).unwrap(), board(Notation::ServiceBlueprint, &hotel_stay()).unwrap(), board(Notation::EventModeling, &event_registration()).unwrap()]
    }

    #[test]
    fn boards_are_clean_and_cards_sit_in_their_cells() {
        assert_eq!(all(), all());
        for f in all() {
            assert_clean(&f);
            assert!(f.notes.is_empty(), "{}: {:?}", f.notation.word(), f.notes);
        }
        let f = board(Notation::ServiceBlueprint, &hotel_stay()).unwrap();
        assert!(inside(&f.block("b3").unwrap().rect, &f.block("row-2").unwrap().rect));
        assert_eq!(f.wires.iter().filter(|w| w.dashed && w.head == Head::None).count(), 3, "three named lines");
        // The kanban says an exceeded limit in words and in the warning tone.
        let k = board(Notation::Kanban, &team_board()).unwrap();
        let head = k.block("column-2").unwrap();
        assert!(head.name.ends_with("4 cards, limit 3, over its limit") && head.runs[0].tone == Tone::Warn);
        assert!(k.block("k6").unwrap().name.contains("blocked, focal"));
        let mut bad = team_board();
        bad.cards[0].col = 9;
        assert!(board(Notation::Kanban, &bad).is_err());
    }

    #[test]
    fn a_link_carries_its_relationship() {
        let mut m = hotel_stay();
        m.links[0].id = Some("rel:first".into());
        let f = board(Notation::ServiceBlueprint, &m).unwrap();
        let src = |id: &str| f.wires.iter().find(|w| w.id == id).unwrap().source.clone();
        assert_eq!(src("link-0"), Source::Relationship("rel:first".into()));
        assert_eq!(src("link-1"), Source::Relationship("f2->b3".into()), "no id: synthesized");
    }
}
