//! DigitalRust #59 on Rune: the class diagram editor, a reusable widget. It draws a
//! [`ClassModel`] the host publishes through the one graph renderer ([`graph_view`]) as UML class
//! boxes, and keeps two kinds of change apart. Presentation (moving, resizing, collapsing, auto
//! layout, zoom and pan, SVG export) stays in this view. Semantic changes (classes, members,
//! relations) are typed [`ClassEdit`] proposals the host answers; nothing changes until a new
//! revision comes back ([`ClassEditor::adopt`]). With no [`Palette`] the editor is read-only.
//! A host's state implements [`HasClassEditor`]; the host itself answers proposals.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::graph_view::{self, GraphView, Hooks, ring};
use crate::render::{Skin, heading};
use dionysus_visualization::class::{self, Class, ClassEdit, ClassModel, ClassStyle, History, Member, Palette, RelEnd, Relation, is_name, over_budget, parse_member, sample, svg};
use dionysus_visualization::edit::{HostAnswer, ItemId, Moves, ProposalId, Proposals, Revision, Snapshot, occurrence, refresh};
use digitalrust_view::{DIAGRAM_DEFINITION_SCHEMA_VERSION, DiagramViewState, DiagramViewStateFields, ViewId, ViewNodeId};
use dionysus_visualization::select::{Dir, Mods, MultiSelection, along};
use dionysus_visualization::{CLASS_HEADER, CLASS_PAD, CLASS_ROW, EdgeKind, EdgeLabel, Graph, Item, Layout, Point, Rect, Viewport, class_rows, hit, labels, layout, pt};
use rune::{Drag, El, Key, KeyEvent, LiveRegion, Phase, Shape, TextEdit, Tx, WheelEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, TextInput};

const STEP: f32 = 40.0;
const NUDGE: f32 = 10.0;
const ZOOM_STEP: f32 = 1.25;

/// A host state that holds a class editor.
pub trait HasClassEditor: 'static {
    fn editor(&self) -> &ClassEditor;
    fn editor_mut(&mut self) -> &mut ClassEditor;
}

/// What an inline edit changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Name,
    /// A member of compartment 0 (attributes) or 1 (operations); a new one when `id` is `None`.
    Member { compartment: usize, id: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    /// The class's id.
    pub class: String,
    pub target: Target,
    /// Why the text was not sent: shown under the field, in words.
    pub error: Option<String>,
}

/// A class's occurrence in a native class diagram: `None` only for an id no IRI can hold.
fn class_occurrence(view: &ViewId, component: &str, class: &str) -> Option<ViewNodeId> {
    occurrence(view, component, CLASS, class)
}

/// The type part of a class's IRI.
const CLASS: &str = "Class";

pub struct ClassEditor {
    /// The model as the host last published it.
    pub model: ClassModel,
    /// The host's revision and the model's graph with nothing collapsed: what proposals and
    /// staleness are judged against.
    pub shown: Snapshot,
    /// What is drawn: `shown` with collapsed classes; same items at the same indices.
    pub graph: Graph,
    base: Layout,
    pub layout: Layout,
    pub labels: Vec<EdgeLabel>,
    /// Relations are drawn and exported without their labels (empty [`Self::labels`]).
    pub hide_labels: bool,
    /// The legend's notation is not shown under the diagram; over-budget notes still are.
    pub hide_legend: bool,
    pub view: Viewport,
    pub size: (f32, f32),
    pub selection: MultiSelection,
    /// Pinned positions: kept by id through every new revision and auto layout.
    pub moves: Moves,
    /// Sizes set by resizing, by id; never below the box's own size.
    pub sizes: BTreeMap<String, (f32, f32)>,
    pub collapsed: BTreeSet<String>,
    /// Classes removed from this diagram, by id; the model keeps them (ADR-023).
    pub hidden: BTreeSet<String>,
    pub proposals: Proposals,
    pub history: History,
    /// What the host offers; `None` makes the editor read-only.
    pub palette: Option<Palette>,
    pub inline: Option<Inline>,
    pub text: TextEdit,
    /// The selected relation's fields: "name {constraint}", and "role multiplicity" per end.
    pub fields: [TextEdit; 3],
    pub as_list: bool,
    /// Rewrites the drawn graph's inspector rows, e.g. with a server's own property view model.
    pub decorate: Option<fn(&mut Graph)>,
    /// UML classes, or the same model as an ER data model (#97).
    pub style: ClassStyle,
    /// The file name an SVG export writes, without ".svg".
    pub export_name: String,
    /// What the last presentation command did, said in the events list.
    pub notice: Option<String>,
    grab: Point,
    before: Option<Point>,
    grab_size: (f32, f32),
}

impl ClassEditor {
    pub fn new(model: ClassModel, revision: Revision, palette: Option<Palette>, size: (f32, f32), decorate: Option<fn(&mut Graph)>) -> ClassEditor {
        let shown = Snapshot { revision, graph: model.graph(&BTreeSet::new()) };
        let mut ed = ClassEditor {
            model,
            shown,
            graph: Graph::default(),
            base: Layout::default(),
            layout: Layout::default(),
            labels: Vec::new(),
            hide_labels: false,
            hide_legend: false,
            view: Viewport { zoom: 1.0, pan: pt(0.0, 0.0), size },
            size,
            selection: MultiSelection::default(),
            moves: Moves::default(),
            sizes: BTreeMap::new(),
            collapsed: BTreeSet::new(),
            hidden: BTreeSet::new(),
            proposals: Proposals::default(),
            history: History::default(),
            palette,
            inline: None,
            text: TextEdit::default(),
            fields: Default::default(),
            as_list: false,
            decorate,
            style: ClassStyle::Uml,
            export_name: "class-diagram".into(),
            notice: None,
            grab: pt(0.0, 0.0),
            before: None,
            grab_size: (0.0, 0.0),
        };
        ed.rebuild();
        ed.fit();
        ed
    }

    /// The same editor drawing its model in `style`.
    pub fn with_style(mut self, style: ClassStyle) -> ClassEditor {
        self.style = style;
        self.rebuild();
        self.fit();
        self
    }

    pub fn editable(&self) -> bool {
        self.palette.is_some()
    }

    /// The drawn graph and a fresh automatic layout; pins and sizes are applied on top.
    fn rebuild(&mut self) {
        self.graph = self.model.graph_as(self.style, &self.collapsed);
        if let Some(f) = self.decorate {
            f(&mut self.graph);
        }
        // Hidden classes leave both graphs, so the drawn one and `shown` keep the same indices.
        self.graph = self.graph.without(&self.hidden);
        self.shown.graph = self.model.graph(&BTreeSet::new()).without(&self.hidden);
        self.base = layout(&self.graph);
        self.relayout();
    }

    fn relayout(&mut self) {
        self.layout = self.base.clone();
        let mut touched = vec![false; self.layout.nodes.len()];
        for (id, (w, h)) in &self.sizes {
            if let Some(i) = self.graph.node_index(id) {
                let (nw, nh) = self.graph.nodes[i].size;
                (self.layout.nodes[i].w, self.layout.nodes[i].h) = (w.max(nw), h.max(nh));
                touched[i] = true;
            }
        }
        self.moves.apply(&self.graph, &mut self.layout);
        for (e, ends) in self.graph.edges.iter().zip(self.layout.edges.iter_mut()) {
            if touched[e.from] || touched[e.to] {
                let (a, b) = (self.layout.nodes[e.from], self.layout.nodes[e.to]);
                *ends = [a.port(b.center()), b.port(a.center())];
            }
        }
        let l = &self.layout;
        self.layout.bounds = l.nodes.iter().skip(1).fold(l.nodes.first().copied().unwrap_or_default(), |b, r| b.union(r));
        self.place_labels();
    }

    fn place_labels(&mut self) {
        self.labels = if self.hide_labels { Vec::new() } else { labels(&self.graph, &self.layout) };
    }

    pub fn toggle_labels(&mut self) {
        self.hide_labels ^= true;
        self.place_labels();
    }

    /// A new revision from the host: the selection follows its ids, waiting proposals whose
    /// items changed go stale, pins and sizes stay, and the camera stays where it was.
    pub fn adopt(&mut self, revision: Revision, model: ClassModel) {
        let next = Snapshot { revision, graph: model.graph(&BTreeSet::new()).without(&self.hidden) };
        self.selection.items = refresh(&self.shown.graph, &next, &self.selection.items, &mut self.proposals);
        self.shown = next;
        self.model = model;
        if self.inline.as_ref().is_some_and(|i| self.model.class(&i.class).is_none()) {
            self.inline = None;
        }
        self.rebuild();
        self.view.clamp(&self.layout.bounds);
    }

    /// Sends `edit` to the host's queue, remembering its undo.
    pub fn propose(&mut self, edit: ClassEdit) -> ProposalId {
        let id = self.proposals.propose(self.model.proposal(edit.clone()), &self.shown);
        self.history.sent(id, &edit, &self.model);
        id
    }

    /// The host's answer to `id`.
    pub fn answer(&mut self, id: ProposalId, answer: HostAnswer) {
        self.history.answered(id, &answer);
        if let Err(e) = self.proposals.answer(id, answer) {
            // A host answering twice is its bug; said rather than dropped.
            self.notice = Some(format!("Ignored a second answer: {e}."));
        }
    }

    /// Proposes the inverse of the last accepted edit; the host may refuse it like any other.
    pub fn undo(&mut self) {
        if let Some(edit) = self.history.undo.pop() {
            self.propose(edit);
        }
    }

    // ---- What is selected ----

    pub fn node(&self, name: &str) -> Option<usize> {
        self.graph.nodes.iter().position(|n| n.name == name)
    }

    /// An edge by its name and the class at its lower end ("extends" has several).
    pub fn edge(&self, name: &str, to: &str) -> Option<usize> {
        self.graph.edges.iter().position(|e| e.name == name && self.graph.nodes[e.to].name == to)
    }

    pub fn primary_class(&self) -> Option<&Class> {
        match self.selection.primary()? {
            Item::Node(i) => self.model.class(&self.graph.nodes.get(i)?.id),
            Item::Edge(_) => None,
        }
    }

    pub fn primary_relation(&self) -> Option<&Relation> {
        match self.selection.primary()? {
            Item::Edge(i) => self.model.relation(&self.graph.edges.get(i)?.id),
            Item::Node(_) => None,
        }
    }

    /// The first two selected classes' ids, in the order picked.
    fn pair(&self) -> Option<(String, String)> {
        let mut ids = self.selection.items.iter().filter_map(|&it| match it {
            Item::Node(i) => self.graph.nodes.get(i).map(|n| n.id.clone()),
            Item::Edge(_) => None,
        });
        Some((ids.next()?, ids.next()?))
    }

    pub fn select(&mut self, item: Option<Item>, mods: Mods) {
        self.selection.press(item, mods);
        if let Some(i) = item {
            self.reveal(i);
        }
        self.fill_fields();
    }

    /// The relation fields from the selected relation.
    fn fill_fields(&mut self) {
        let Some(r) = self.primary_relation() else { return };
        let end = |e: &RelEnd| format!("{} {}", e.role, e.multiplicity).trim().to_owned();
        let name = if r.constraint.is_empty() { r.name.clone() } else { format!("{} {{{}}}", r.name, r.constraint).trim().to_owned() };
        self.fields = [TextEdit::new(name), TextEdit::new(end(&r.ends.0)), TextEdit::new(end(&r.ends.1))];
    }

    fn world_rect(&self, item: Item) -> Option<Rect> {
        match item {
            Item::Node(i) => self.layout.nodes.get(i).copied(),
            Item::Edge(i) => self.labels.iter().find(|l| l.edge == i).map(|l| l.rect),
        }
    }

    pub fn reveal(&mut self, item: Item) {
        if let Some(r) = self.world_rect(item) {
            self.view.reveal(&r, &self.layout.bounds);
        }
    }

    pub fn zoom(&mut self, factor: f32) {
        self.view.zoom_at(factor, pt(self.size.0 / 2.0, self.size.1 / 2.0), &self.layout.bounds);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.layout.bounds);
    }

    pub fn fit(&mut self) {
        let rows = if self.hide_legend { 0 } else { class::legend(self.style).len() };
        self.view = graph_view::fit_above_legend(self.size, &self.layout.bounds, rows);
    }

    // ---- Presentation commands: never sent to the host ----

    /// Collapses the selected classes, or expands them when the first is collapsed.
    pub fn toggle_collapse(&mut self) {
        let ids: Vec<String> = self.selection.items.iter().filter_map(|&it| if let Item::Node(i) = it { self.graph.nodes.get(i).map(|n| n.id.clone()) } else { None }).collect();
        let expand = ids.first().is_some_and(|id| self.collapsed.contains(id));
        for id in ids {
            if expand {
                self.collapsed.remove(&id);
            } else {
                self.collapsed.insert(id);
            }
        }
        self.rebuild();
    }

    /// Lays out again; pinned classes stay where they were put.
    pub fn auto_layout(&mut self) {
        self.rebuild();
        let pinned = self.moves.0.len();
        self.notice = Some(format!("Laid out again; {pinned} pinned {} kept {}.", if pinned == 1 { "class" } else { "classes" }, if pinned == 1 { "its place" } else { "their places" }));
    }

    /// Unpins the selected classes, so auto layout places them again.
    pub fn unpin(&mut self) {
        for &it in &self.selection.items {
            if let Item::Node(i) = it
                && let Some(n) = self.graph.nodes.get(i)
            {
                self.moves.0.remove(&n.id);
                self.sizes.remove(&n.id);
            }
        }
        self.relayout();
    }

    pub fn move_node(&mut self, id: &str, to: Point) {
        if let Some(ev) = self.moves.move_node(&self.graph, id, to) {
            self.proposals.log.push(ev);
        }
        self.relayout();
    }

    /// Resizes class `id` to `w` × `h` world points, never below its own size.
    pub fn resize(&mut self, id: &str, w: f32, h: f32) {
        self.sizes.insert(id.to_owned(), (w, h));
        self.relayout();
    }

    pub fn svg(&self) -> String {
        svg(&self.graph, &self.layout, &self.labels)
    }

    /// Writes [`ClassEditor::svg`] to `<export_name>.svg` in the working directory.
    pub fn export_svg(&mut self) {
        let path = std::env::current_dir().unwrap_or_default().join(format!("{}.svg", self.export_name));
        self.notice = Some(match std::fs::write(&path, self.svg()) {
            Ok(()) => format!("Exported the diagram as SVG to {}.", path.display()),
            Err(e) => format!("Could not export to {}: {e}.", path.display()),
        });
    }

    /// Pins, sizes and collapsed classes as text, by id, so a reopened diagram looks the same.
    pub fn presentation_text(&self) -> String {
        let mut out = String::new();
        for (id, p) in &self.moves.0 {
            let _ = writeln!(out, "pin\t{id}\t{:.2}\t{:.2}", p.x, p.y);
        }
        for (id, (w, h)) in &self.sizes {
            let _ = writeln!(out, "size\t{id}\t{w:.2}\t{h:.2}");
        }
        for id in &self.collapsed {
            let _ = writeln!(out, "collapsed\t{id}");
        }
        for id in &self.hidden {
            let _ = writeln!(out, "hidden\t{id}");
        }
        out
    }

    /// Reads [`ClassEditor::presentation_text`]; lines it does not understand are skipped, ids
    /// no longer in the model are kept harmlessly.
    pub fn load_presentation(&mut self, text: &str) {
        let hidden_before = self.hidden.len();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let num = |i: usize| f.get(i).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
            match (f.first().copied(), f.get(1)) {
                (Some("pin"), Some(id)) => {
                    if let (Some(x), Some(y)) = (num(2), num(3)) {
                        self.moves.0.insert((*id).to_owned(), pt(x, y));
                    }
                }
                (Some("size"), Some(id)) => {
                    if let (Some(w), Some(h)) = (num(2), num(3)) {
                        self.sizes.insert((*id).to_owned(), (w, h));
                    }
                }
                (Some("collapsed"), Some(id)) => {
                    self.collapsed.insert((*id).to_owned());
                }
                (Some("hidden"), Some(id)) => {
                    self.hidden.insert((*id).to_owned());
                }
                _ => {}
            }
        }
        // As in `load_view_state`: removed classes change which index is which class.
        if self.hidden.len() != hidden_before {
            (self.selection, self.inline) = (MultiSelection::default(), None);
        }
        self.rebuild();
    }

    /// Pins and collapsed classes as a diagram view state in Dafrion's format (ADR-023), keyed
    /// by each class's occurrence in `view` (pins, collapsed and removed classes); a class's IRI is
    /// `urn:digitalrust:<component>:Class:<id>`. Sizes have no place there and stay in
    /// [`ClassEditor::presentation_text`]. Fails only on more entries than a view state holds.
    pub fn view_state(&self, view: &ViewId, component: &str) -> Result<DiagramViewState, String> {
        let pins = self.moves.pins(view, component, CLASS);
        let collapsed = self.collapsed.iter().filter_map(|id| class_occurrence(view, component, id)).collect();
        let hidden = self.hidden.iter().filter_map(|id| class_occurrence(view, component, id)).collect();
        DiagramViewState::new(DiagramViewStateFields { schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION, pins, collapsed, hidden }).map_err(|e| e.to_string())
    }

    /// Replaces the pins, collapsed and hidden classes with [`ClassEditor::view_state`]'s, for
    /// this model's classes. Occurrences of anything else are skipped; sizes stay.
    pub fn load_view_state(&mut self, state: &DiagramViewState, view: &ViewId, component: &str) {
        let hidden_before = std::mem::take(&mut self.hidden);
        (self.moves.0, self.collapsed) = Default::default();
        self.moves.load_pins(state.pins(), self.model.classes.iter().map(|c| c.id.as_str()), view, component, CLASS);
        for c in &self.model.classes {
            let at = class_occurrence(view, component, &c.id);
            if at.as_ref().is_some_and(|at| state.collapsed().contains(at)) {
                self.collapsed.insert(c.id.clone());
            }
            if at.as_ref().is_some_and(|at| state.hidden().contains(at)) {
                self.hidden.insert(c.id.clone());
            }
        }
        // Other hidden classes change which index is which class: a kept selection would point
        // at another class, or past the end.
        if self.hidden != hidden_before {
            self.selection = MultiSelection::default();
            self.inline = None;
        }
        self.rebuild();
    }

    // ---- Semantic commands: proposals ----

    pub fn add_class(&mut self) {
        let n = (1..).find(|n| !self.model.classes.iter().any(|c| c.name == format!("Class{n}"))).unwrap_or(1);
        let class = Class { id: self.model.fresh("class"), name: format!("Class{n}"), ..Class::default() };
        self.propose(ClassEdit::AddClass { class });
    }

    /// Relates the first two selected classes. Inheritance makes the second the supertype,
    /// realization the interface; a dependency has the first use the second.
    pub fn connect(&mut self, kind: EdgeKind) {
        let Some((a, b)) = self.pair() else { return };
        let (from, to, ends) = match kind {
            EdgeKind::Inheritance | EdgeKind::Realization => (b, a, Default::default()),
            EdgeKind::Dependency => (a, b, Default::default()),
            _ => (a, b, (RelEnd { multiplicity: "1".into(), ..RelEnd::default() }, RelEnd { multiplicity: "0..*".into(), ..RelEnd::default() })),
        };
        let relation = Relation { id: self.model.fresh("relation"), kind, from, to, name: String::new(), ends, constraint: String::new(), keys: Default::default() };
        self.propose(ClassEdit::Relate { relation });
    }

    /// Removes the selected classes from this diagram only: the model, and every other diagram,
    /// keep them (ADR-023). Their relations go with them. Undone by [`ClassEditor::show_hidden`].
    pub fn remove_from_diagram(&mut self) {
        let ids: Vec<String> = self.selection.items.iter().filter_map(|&i| if let Item::Node(i) = i { self.graph.nodes.get(i).map(|n| n.id.clone()) } else { None }).collect();
        if ids.is_empty() {
            return;
        }
        let names: Vec<String> = ids.iter().filter_map(|id| self.graph.node_index(id).map(|i| self.graph.nodes[i].name.clone())).collect();
        self.hidden.extend(ids);
        self.selection = MultiSelection::default();
        self.inline = None;
        self.rebuild();
        self.notice = Some(format!("Removed {} from this diagram; the model still has {}.", names.join(", "), if names.len() == 1 { "it" } else { "them" }));
    }

    /// Draws every class removed from this diagram again.
    pub fn show_hidden(&mut self) {
        let n = std::mem::take(&mut self.hidden).len();
        (self.selection, self.inline) = (MultiSelection::default(), None);
        self.rebuild();
        self.notice = Some(format!("Showing {n} removed {} again.", if n == 1 { "class" } else { "classes" }));
    }

    /// Proposes deleting the primary class or relation from the model: the host decides, and
    /// every diagram loses it.
    pub fn delete(&mut self) {
        if let Some(item) = self.selection.primary().and_then(|i| ItemId::of(i, &self.graph)) {
            self.propose(ClassEdit::Delete { item });
        }
    }

    pub fn toggle_abstract(&mut self) {
        if let Some(c) = self.primary_class() {
            let edit = ClassEdit::SetAbstract { class: c.id.clone(), is_abstract: !c.is_abstract };
            self.propose(edit);
        }
    }

    /// The selected relation with `change` applied, proposed.
    fn change_relation(&mut self, change: impl FnOnce(&mut Relation)) {
        if let Some(mut r) = self.primary_relation().cloned() {
            change(&mut r);
            self.propose(ClassEdit::SetRelation { relation: r });
        }
    }

    /// The next kind the palette allows (never to or from inheritance or realization).
    pub fn cycle_kind(&mut self) {
        let kinds: Vec<EdgeKind> = self.palette.iter().flat_map(|p| p.kinds.iter().copied()).filter(|k| !k.generalizes()).collect();
        self.change_relation(|r| {
            if let Some(i) = kinds.iter().position(|k| *k == r.kind) {
                r.kind = kinds[(i + 1) % kinds.len()];
            }
        });
    }

    /// Flips whether the selected relation can be followed to its `from` end (or `to` end).
    pub fn toggle_navigable(&mut self, to_end: bool) {
        self.change_relation(|r| {
            let e = if to_end { &mut r.ends.1 } else { &mut r.ends.0 };
            e.navigable = !e.navigable;
        });
    }

    /// The relation fields as a proposal: "name {constraint}", then "role multiplicity" per
    /// end. Either word of an end may be left out.
    pub fn apply_fields(&mut self) {
        let parse_end = |s: &str, old: &RelEnd| {
            let words: Vec<&str> = s.split_whitespace().collect();
            let is_mult = |w: &str| w.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '*');
            let (role, mult) = match words.as_slice() {
                [] => ("", ""),
                [one] if is_mult(one) => ("", *one),
                [one] => (*one, ""),
                [role, mult, ..] => (*role, *mult),
            };
            RelEnd { role: role.into(), multiplicity: mult.into(), navigable: old.navigable }
        };
        let name = self.fields[0].text.as_str().to_owned();
        let (from, to) = (self.fields[1].text.as_str().to_owned(), self.fields[2].text.as_str().to_owned());
        self.change_relation(|r| {
            let (n, c) = match name.split_once('{') {
                Some((n, c)) => (n.trim(), c.trim_end().trim_end_matches('}').trim()),
                None => (name.trim(), ""),
            };
            if !r.kind.generalizes() {
                (r.name, r.constraint) = (n.to_owned(), c.to_owned());
            }
            if !r.kind.generalizes() && r.kind != EdgeKind::Dependency {
                r.ends = (parse_end(&from, &r.ends.0), parse_end(&to, &r.ends.1));
            }
        });
    }

    // ---- Inline editing ----

    /// Starts editing node `i`'s name, or member row (compartment, row) — or a new member of a
    /// compartment with `row` past its end. Read-only editors do nothing.
    pub fn open(&mut self, i: usize, at: Option<(usize, usize)>) {
        let Some(class) = self.graph.nodes.get(i).and_then(|n| self.model.class(&n.id)).cloned() else { return };
        if !self.editable() {
            return;
        }
        self.selection.press(Some(Item::Node(i)), Mods::default());
        let (target, text) = match at {
            None => (Target::Name, class.name.clone()),
            Some((c, r)) => {
                let members: Vec<Member> = class.members().filter(|m| matches!(m, Member::Attribute(_)) == (c == 0)).collect();
                match members.get(r) {
                    Some(m) => (Target::Member { compartment: c, id: Some(m.id().to_owned()) }, m.uml()),
                    None => (Target::Member { compartment: c, id: None }, if c == 0 { "+ name: String".into() } else { "+ name()".into() }),
                }
            }
        };
        // Editing a member shows the rows.
        if at.is_some() && self.collapsed.remove(&class.id) {
            self.rebuild();
        }
        self.text = TextEdit::new(text);
        // Focused through its model, so typing goes straight to the field.
        self.text.focused = true;
        self.inline = Some(Inline { class: class.id, target, error: None });
    }

    /// Starts adding a member to the primary class's compartment `c` (0 attributes, 1 operations).
    pub fn add_member(&mut self, c: usize) {
        if let Some(Item::Node(i)) = self.selection.primary() {
            self.open(i, Some((c, usize::MAX)));
        }
    }

    pub fn cancel_inline(&mut self) {
        self.inline = None;
    }

    /// The inline text as a proposal, or a reason under the field (nothing sent). An emptied
    /// member is removed.
    pub fn commit_inline(&mut self) {
        let Some(inline) = self.inline.clone() else { return };
        let t = self.text.text.as_str().trim().to_owned();
        let edit = match &inline.target {
            Target::Name if is_name(&t) => Ok(ClassEdit::RenameClass { class: inline.class.clone(), to: t }),
            Target::Name => Err(format!("\"{t}\" is not a class name: use letters, digits and _, starting with a letter")),
            Target::Member { id: Some(id), .. } if t.is_empty() => Ok(ClassEdit::RemoveMember { class: inline.class.clone(), member: id.clone() }),
            Target::Member { compartment, id } => {
                let id = id.clone().unwrap_or_else(|| self.model.fresh(&inline.class));
                parse_member(&t, &id).and_then(|m| match (&m, compartment) {
                    (Member::Attribute(_), 1) => Err("an operation needs parentheses, as in \"+ total(): Money\"".into()),
                    (Member::Operation(_), 0) => Err("an attribute has no parentheses, as in \"+ total: Money\"".into()),
                    _ => Ok(ClassEdit::SetMember { class: inline.class.clone(), member: m, at: None }),
                })
            }
        };
        match edit {
            Ok(e) => {
                let unchanged = self.model.inverse(&e).as_ref() == Some(&e);
                if !unchanged {
                    self.propose(e);
                }
                self.inline = None;
            }
            Err(why) => self.inline = Some(Inline { error: Some(why), ..inline }),
        }
    }

    /// Where the inline field goes, in world points.
    fn inline_rect(&self) -> Option<Rect> {
        let inline = self.inline.as_ref()?;
        let i = self.graph.node_index(&inline.class)?;
        let (r, class) = (self.layout.nodes[i], self.graph.nodes[i].class.as_ref()?);
        let field = |y: f32| Rect { x: r.x + 4.0, y, w: r.w.max(260.0) - 8.0, h: 28.0 };
        Some(match &inline.target {
            Target::Name => field(r.y + (CLASS_HEADER - 28.0) / 2.0),
            Target::Member { compartment, id } => {
                let (rows, dividers) = class_rows(&r, class);
                let mine: Vec<&(usize, usize, Rect)> = rows.iter().filter(|(c, _, _)| c == compartment).collect();
                let at = id.as_ref().and_then(|id| {
                    let members: Vec<Member> = self.model.class(&inline.class)?.members().filter(|m| matches!(m, Member::Attribute(_)) == (*compartment == 0)).collect();
                    members.iter().position(|m| m.id() == id)
                });
                let y = match (at, mine.last()) {
                    (Some(k), _) => mine.get(k).map_or(r.y, |x| x.2.y),
                    (None, Some(last)) => last.2.y + CLASS_ROW,
                    (None, None) => dividers.get(*compartment).copied().unwrap_or(r.y + CLASS_HEADER) + CLASS_PAD,
                };
                field(y - 6.0)
            }
        })
    }

    // ---- Keys, wheel and drags ----

    /// Keys on the drawing: arrows pan; Shift+arrows move the selected classes and
    /// Ctrl+Shift+arrows resize the primary one (presentation); Alt+arrows follow a relation;
    /// plus and minus zoom, 0 fits, Escape clears. Editable: F2 renames the primary class, Insert
    /// adds an attribute (Shift+Insert an operation), Delete proposes deleting it, Ctrl+Z undoes.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let dir = match &ev.key {
            Key::Left => Some((Dir::Left, -1.0, 0.0)),
            Key::Right => Some((Dir::Right, 1.0, 0.0)),
            Key::Up => Some((Dir::Up, 0.0, -1.0)),
            Key::Down => Some((Dir::Down, 0.0, 1.0)),
            _ => None,
        };
        let primary = match self.selection.primary() {
            Some(Item::Node(i)) => Some(i),
            _ => None,
        };
        if let Some((d, dx, dy)) = dir {
            if ev.mods.alt {
                if let Some(j) = primary.and_then(|n| along(&self.graph, &self.layout, n, d)) {
                    self.select(Some(Item::Node(j)), Mods::default());
                    tx.focus(format!("node-{}", self.graph.nodes[j].id), true);
                }
            } else if ev.mods.shift && (ev.mods.ctrl || ev.mods.cmd) {
                if let Some(i) = primary {
                    let (r, id) = (self.layout.nodes[i], self.graph.nodes[i].id.clone());
                    self.resize(&id, r.w + dx * NUDGE, r.h + dy * NUDGE);
                }
            } else if ev.mods.shift {
                let nodes: Vec<usize> = self.selection.items.iter().filter_map(|&it| if let Item::Node(i) = it { Some(i) } else { None }).collect();
                for i in nodes {
                    let (r, id) = (self.layout.nodes[i], self.graph.nodes[i].id.clone());
                    self.move_node(&id, pt(r.x + dx * NUDGE, r.y + dy * NUDGE));
                }
            } else {
                self.pan(-dx * STEP, -dy * STEP);
            }
            return true;
        }
        match &ev.key {
            Key::Escape if self.inline.is_some() => self.inline = None,
            Key::Escape if !self.selection.items.is_empty() => self.selection.clear(),
            Key::Text(t) if t == "+" || t == "=" => self.zoom(ZOOM_STEP),
            Key::Text(t) if t == "-" => self.zoom(1.0 / ZOOM_STEP),
            Key::Text(t) if t == "0" => self.fit(),
            Key::Function(2) if self.editable() && primary.is_some() => self.open(primary.unwrap_or_default(), None),
            Key::Insert if self.editable() && primary.is_some() => self.add_member(usize::from(ev.mods.shift)),
            Key::Delete if self.editable() && self.selection.primary().is_some() => self.delete(),
            Key::Command('z') if self.editable() => self.undo(),
            _ => return false,
        }
        true
    }
}

fn mods(tx: &Tx) -> Mods {
    let m = tx.mods();
    Mods { shift: m.shift, ctrl: m.ctrl || m.cmd }
}

fn wheel<S: HasClassEditor>(s: &mut S, e: WheelEvent, _: &mut Tx) -> bool {
    let ed = s.editor_mut();
    if e.precise || e.touch {
        ed.pan(e.dx, e.dy);
    } else {
        ed.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &ed.layout.bounds);
    }
    true
}

/// Dragging the background pans; a press that does not move selects what it hits (Ctrl
/// toggles, Shift adds), or clears on empty space.
fn drag<S: HasClassEditor>(s: &mut S, g: &mut Drag, tx: &mut Tx) {
    let m = mods(tx);
    let ed = s.editor_mut();
    match g.phase {
        Phase::Down => ed.grab = ed.view.pan,
        Phase::Move => {
            ed.view.pan = pt(ed.grab.x + g.dx, ed.grab.y + g.dy);
            ed.view.clamp(&ed.layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            let at = hit(&ed.layout, ed.view.to_world(pt(g.x, g.y)), 6.0 / ed.view.zoom);
            ed.select(at, m);
        }
        Phase::Up => {}
    }
}

/// Dragging class `i` moves it in this view only (a pin); logged when it ends.
fn drag_node<S: HasClassEditor>(s: &mut S, i: usize, g: &mut Drag, _: &mut Tx) {
    let ed = s.editor_mut();
    let (Some(id), Some(r)) = (ed.graph.nodes.get(i).map(|n| n.id.clone()), ed.layout.nodes.get(i).copied()) else { return };
    let z = ed.view.zoom;
    let to = pt(ed.grab.x + g.dx / z, ed.grab.y + g.dy / z);
    match g.phase {
        Phase::Down => (ed.grab, ed.before) = (pt(r.x, r.y), ed.moves.0.get(&id).copied()),
        Phase::Move => {
            ed.moves.0.insert(id, to);
            ed.relayout();
        }
        Phase::Up if g.cancelled() => {
            match ed.before {
                Some(p) => ed.moves.0.insert(id, p),
                None => ed.moves.0.remove(&id),
            };
            ed.relayout();
        }
        Phase::Up if g.dx.abs() >= 4.0 || g.dy.abs() >= 4.0 => ed.move_node(&id, to),
        Phase::Up => {}
    }
}

/// The resize handle of the primary class: dragging it resizes (presentation).
fn drag_resize<S: HasClassEditor>(s: &mut S, g: &mut Drag, _: &mut Tx) {
    let ed = s.editor_mut();
    let Some(Item::Node(i)) = ed.selection.primary() else { return };
    let (Some(id), Some(r)) = (ed.graph.nodes.get(i).map(|n| n.id.clone()), ed.layout.nodes.get(i).copied()) else { return };
    let z = ed.view.zoom;
    match g.phase {
        Phase::Down => ed.grab_size = (r.w, r.h),
        Phase::Move | Phase::Up if !g.cancelled() => {
            let (w, h) = (ed.grab_size.0 + g.dx / z, ed.grab_size.1 + g.dy / z);
            ed.resize(&id, w, h);
        }
        _ => {}
    }
}

// ---- Views ----

fn tool<S: HasClassEditor>(label: impl Into<String>, k: &Skin, on: bool, f: fn(&mut ClassEditor)) -> El {
    Button::new(label).variant(ButtonVariant::Outline).disabled(!on).on_press(move |s: &mut S| f(s.editor_mut())).build(k).press_on_return()
}

/// The tool row: view tools, presentation tools and, when editable, Add class and Undo.
pub fn toolbar<S: HasClassEditor>(ed: &ClassEditor, k: &Skin, title: &str) -> El {
    let any_class = ed.selection.items.iter().any(|i| matches!(i, Item::Node(_)));
    let collapse = match ed.selection.items.iter().find_map(|&i| if let Item::Node(n) = i { ed.graph.nodes.get(n) } else { None }) {
        Some(n) if ed.collapsed.contains(&n.id) => "Expand",
        _ => "Collapse",
    };
    let mut tools = row()
        .w_full()
        .gap(k.s(8.0))
        .center_y()
        .flex_wrap()
        .child(heading(title.to_owned(), k).grow(1.0))
        .child(tool::<S>("Zoom in", k, true, |e| e.zoom(ZOOM_STEP)))
        .child(tool::<S>("Zoom out", k, true, |e| e.zoom(1.0 / ZOOM_STEP)))
        .child(tool::<S>("Fit", k, true, ClassEditor::fit))
        .child(tool::<S>(collapse, k, any_class, ClassEditor::toggle_collapse))
        .child(tool::<S>("Auto layout", k, true, ClassEditor::auto_layout))
        .child(tool::<S>(if ed.hide_labels { "Show connector labels" } else { "Hide connector labels" }, k, true, ClassEditor::toggle_labels))
        .child(tool::<S>(if ed.hide_legend { "Show legend" } else { "Hide legend" }, k, true, |e| e.hide_legend ^= true))
        .child(tool::<S>("Export SVG", k, true, ClassEditor::export_svg));
    if ed.editable() {
        tools = tools.child(tool::<S>("Add class", k, true, ClassEditor::add_class)).child(tool::<S>("Undo", k, !ed.history.undo.is_empty(), ClassEditor::undo));
    }
    tools.child(tool::<S>(if ed.as_list { "Show as diagram" } else { "Show as list" }, k, true, |e| e.as_list ^= true))
}

/// The drawing (key `diagram`) with the inline field and the resize handle over it.
pub fn canvas<S: HasClassEditor>(ed: &ClassEditor, k: &Skin, label: String) -> El {
    let gv = GraphView { graph: &ed.graph, layout: &ed.layout, labels: &ed.labels, view: ed.view, selected: &ed.selection.items, rows: None };
    let open = ed.editable().then_some((|s: &mut S, i: usize, at: Option<(usize, usize)>, _: &mut Tx| s.editor_mut().open(i, at)) as graph_view::Open<S>);
    let hooks = Hooks {
        press: |s: &mut S, item, tx| {
            let m = mods(tx);
            s.editor_mut().select(Some(item), m);
        },
        focus: |s: &mut S, item| s.editor_mut().reveal(item),
        drag_node: Some(drag_node::<S>),
        open,
    };
    let mut drawing = graph_view::drawing(&gv, k, label, hooks).on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| s.editor_mut().key(ev, tx)).on_wheel(wheel::<S>).on_drag(drag::<S>);
    drawing = drawing.children(graph_view::legend_panel("legend", legend_label(ed), legend_rows(ed, k), ed.size.1, k));
    if let Some(Item::Node(i)) = ed.selection.primary()
        && ed.inline.is_none()
        && let Some(r) = ed.layout.nodes.get(i)
    {
        let r = ed.view.rect(r);
        let handle = row().key("resize").absolute(r.x + r.w - 7.0, r.y + r.h - 7.0).size(12.0, 12.0).radius(2.0).fill(k.c.bg_accent).label("Resize handle: drag to resize; Ctrl+Shift+arrows also resize").on_drag(drag_resize::<S>);
        drawing = drawing.child(handle);
    }
    if let (Some(inline), Some(r)) = (&ed.inline, ed.inline_rect()) {
        let r = ed.view.rect(&r);
        let what = match inline.target {
            Target::Name => "Class name".to_owned(),
            Target::Member { compartment: 0, .. } => "Attribute, in UML: visibility name: Type [multiplicity] {readOnly}".to_owned(),
            Target::Member { .. } => "Operation, in UML: visibility name(parameter: Type): ReturnType".to_owned(),
        };
        let input = TextInput::new(&ed.text)
            .label(what)
            .width(Some(r.w.max(240.0)))
            .on_edit(|s: &mut S| &mut s.editor_mut().text)
            .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| match ev.key {
                Key::Enter => {
                    s.editor_mut().commit_inline();
                    true
                }
                Key::Escape => {
                    s.editor_mut().cancel_inline();
                    true
                }
                _ => false,
            })
            .build(k)
            .key("inline")
            .autofocus();
        let mut field = col().absolute(r.x, r.y).gap(2.0).child(input);
        if let Some(e) = &inline.error {
            field = field.child(row().px(6.0).py(3.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.danger.fg).child(text(format!("Not sent: {e}.")).font(k.ty.small).color(k.c.danger.fg).wrap().w(r.w.max(240.0) - 12.0)).live_region(LiveRegion::Assertive));
        }
        drawing = drawing.child(field);
    }
    ring(k, drawing)
}

/// The list alternative: every class and relation as a named, pressable row, same selection.
pub fn list<S: HasClassEditor>(ed: &ClassEditor, k: &Skin) -> El {
    let entry = |item: Item, words: String| {
        let on = ed.selection.contains(item);
        Button::new(if on { format!("{words} (selected)") } else { words })
            .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut S| s.editor_mut().select(Some(item), Mods::default()))
            .build(k)
            .press_on_return()
    };
    let g = &ed.graph;
    let classes = g.nodes.iter().enumerate().map(|(i, n)| {
        let parent: String = g.edges.iter().filter(|e| e.kind.generalizes() && e.to == i).map(|e| format!(", {} {}", e.name, g.nodes[e.from].name)).collect();
        let rows: Vec<String> = n.class.iter().flat_map(|c| c.compartments.iter().flatten().cloned()).collect();
        let members = if rows.is_empty() { String::new() } else { format!("; {}", rows.join("; ")) };
        entry(Item::Node(i), format!("{}: {}{parent}{members}", n.name, n.note))
    });
    let edges = g.edges.iter().enumerate().map(|(i, e)| entry(Item::Edge(i), e.title(g)));
    col()
        .key("diagram-list")
        .w(ed.size.0)
        .gap(k.s(6.0))
        .child(text("Classes").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Classes").gap(k.s(2.0)).children(classes))
        .child(text("Inheritance and relationships").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
        .child(col().role("list").label("Inheritance and relationships").gap(k.s(2.0)).children(edges))
}

/// The style's notation ([`class::legend`]: UML's six relation kinds, or ER's line,
/// cardinality, keys and focal entity), each with a drawn sample where it has one, then any
/// [`over_budget`] notes: the whole notation, used or not, under every class diagram.
fn legend_rows(ed: &ClassEditor, k: &Skin) -> Vec<El> {
    let notation = if ed.hide_legend { Vec::new() } else { class::legend(ed.style) };
    let samples = notation.into_iter().map(|(kind, meaning)| {
        // Every head on the right: a dependency's arrow is at `to`, the others at `from`.
        let (l, r) = (pt(2.0, 7.0), pt(40.0, 7.0));
        let sample_el = match kind {
            Some(kind) => {
                let (a, b) = if kind == EdgeKind::Dependency { (l, r) } else { (r, l) };
                rune::canvas(graph_view::edge_onto(Shape::new(), &sample(kind), a, b, 1.5, 6.0, k.c.text_weak, k.c.layer_01)).size(42.0, 14.0).a11y_hidden()
            }
            None => row().size(42.0, 14.0).a11y_hidden(),
        };
        row().gap(k.s(6.0)).center_y().child(sample_el).child(text(meaning).font(k.ty.small).color(k.c.text_strong))
    });
    samples.collect()
}

fn legend_label(ed: &ClassEditor) -> &'static str {
    if ed.style == ClassStyle::Er { "Legend: data model" } else { "Legend: class relations" }
}

/// Over-budget notes, under the drawing.
fn notes(ed: &ClassEditor, k: &Skin) -> El {
    let notes = over_budget(&ed.graph).into_iter().map(|n| text(format!("Over budget: {n}")).font(k.ty.small).color(k.c.warning.fg).wrap());
    col().w(ed.size.0).gap(k.s(2.0)).children(notes).live_region(LiveRegion::Polite)
}

/// The legend and the notes under the list alternative; the drawing holds its own legend.
pub fn legend(ed: &ClassEditor, k: &Skin) -> El {
    col().key("legend").w(ed.size.0).gap(k.s(2.0)).role("list").label(legend_label(ed)).children(legend_rows(ed, k)).child(notes(ed, k))
}

/// The drawing, or its list alternative, and the legend under it.
pub fn main<S: HasClassEditor>(ed: &ClassEditor, k: &Skin, label: String) -> El {
    if ed.as_list { col().gap(k.s(8.0)).child(list::<S>(ed, k)).child(legend(ed, k)) } else { col().gap(k.s(8.0)).child(canvas::<S>(ed, k, label)).child(notes(ed, k)) }
}

fn relation_field<S: HasClassEditor, const I: usize>(s: &mut S) -> &mut TextEdit {
    &mut s.editor_mut().fields[I]
}

fn field<S: HasClassEditor, const I: usize>(label: &'static str, ed: &ClassEditor, k: &Skin) -> El {
    TextInput::new(&ed.fields[I]).label(label).placeholder(label).width(None).on_edit(relation_field::<S, I>).build(k)
}

/// The selection's properties and, when editable, the edits it offers.
pub fn edit_panel<S: HasClassEditor>(ed: &ClassEditor, k: &Skin) -> El {
    let line = |name: &'static str, value: String| col().gap(1.0).child(text(name).font(k.ty.small).color(k.c.text_weak)).child(text(value).color(k.c.text_strong).wrap());
    let act = |label: String, f: fn(&mut ClassEditor)| tool::<S>(label, k, true, f);
    let mut body = col().gap(k.s(8.0));
    let title = match ed.selection.primary() {
        None => {
            body = body.child(text(if ed.editable() { "Select a class or a relation. Ctrl or Shift adds to the selection; select two classes to relate them." } else { "Select a class or a relation to see its properties." }).color(k.c.text_weak).wrap());
            "Nothing selected".to_owned()
        }
        Some(item) => {
            // The stable id the model knows it by (Dafrion's rule: every element has one).
            let id = match item {
                Item::Node(i) => ed.graph.nodes[i].id.clone(),
                Item::Edge(i) => ed.graph.edges[i].id.clone(),
            };
            body = body.child(line("ID", id).key("class-id"));
            for p in ed.graph.properties(item) {
                body = body.child(line(p.name, p.value.clone()));
            }
            match item {
                Item::Node(i) => format!("{} {}", if ed.style == ClassStyle::Er { "Entity" } else { "Class" }, ed.graph.nodes[i].name),
                Item::Edge(i) => ed.graph.edges[i].title(&ed.graph),
            }
        }
    };
    if let Some(i) = ed.selection.primary().and_then(|i| if let Item::Node(i) = i { Some(i) } else { None })
        && ed.moves.0.contains_key(&ed.graph.nodes[i].id)
    {
        body = body.child(row().gap(k.s(8.0)).center_y().child(text("Pinned here: auto layout leaves it.").color(k.c.text_weak)).child(act("Unpin".into(), ClassEditor::unpin)));
    }
    // A view edit, so offered read-only too.
    if ed.selection.items.iter().any(|i| matches!(i, Item::Node(_))) {
        body = body.child(row().child(act("Remove from diagram".into(), ClassEditor::remove_from_diagram)));
    }
    if !ed.hidden.is_empty() {
        body = body.child(row().gap(k.s(8.0)).center_y().child(text(format!("{} removed from this diagram.", ed.hidden.len())).color(k.c.text_weak)).child(act("Show them".into(), ClassEditor::show_hidden)));
    }
    if let Some(p) = &ed.palette {
        if let Some(c) = ed.primary_class() {
            body = body
                .child(text("Double-press the name or a row to edit it in place; F2 renames, Insert adds an attribute, Shift+Insert an operation. Empty a row to remove it.").font(k.ty.small).color(k.c.text_weak).wrap())
                .child(
                    row()
                        .gap(k.s(8.0))
                        .flex_wrap()
                        .child(tool::<S>("Rename", k, true, |e| {
                            if let Some(Item::Node(i)) = e.selection.primary() {
                                e.open(i, None);
                            }
                        }))
                        .child(act("Add attribute".into(), |e| e.add_member(0)))
                        .child(act("Add operation".into(), |e| e.add_member(1)))
                        .child(act(if c.is_abstract { "Make concrete" } else { "Make abstract" }.into(), ClassEditor::toggle_abstract))
                        .child(act("Delete from model".into(), ClassEditor::delete)),
                );
        }
        if ed.pair().is_some() {
            let kinds = p.kinds.iter().map(|&kind| {
                let label = match kind {
                    EdgeKind::Inheritance => "Inherit (first extends second)".to_owned(),
                    EdgeKind::Realization => "Implement (first implements second)".to_owned(),
                    EdgeKind::Dependency => "Depend (first uses second)".to_owned(),
                    _ => format!("Relate: {}", kind.word()),
                };
                Button::new(label).variant(ButtonVariant::Outline).on_press(move |s: &mut S| s.editor_mut().connect(kind)).build(k).press_on_return()
            });
            body = body.child(row().gap(k.s(8.0)).flex_wrap().children(kinds));
        }
        if let Some(r) = ed.primary_relation() {
            if !r.kind.generalizes() {
                let nav = |to_end: bool, e: &RelEnd| format!("{} end: {}", if to_end { "Second" } else { "First" }, if e.navigable { "navigable" } else { "not navigable" });
                body = body.child(field::<S, 0>("Name {constraint}", ed, k));
                // A dependency has no ends to label or follow.
                if r.kind != EdgeKind::Dependency {
                    body = body.child(field::<S, 1>("First end: role multiplicity", ed, k)).child(field::<S, 2>("Second end: role multiplicity", ed, k));
                }
                body = body.child(row().gap(k.s(8.0)).flex_wrap().child(act("Apply".into(), ClassEditor::apply_fields)).child(act(format!("Kind: {} (next)", r.kind.word()), ClassEditor::cycle_kind)));
                if r.kind != EdgeKind::Dependency {
                    body = body.child(row().gap(k.s(8.0)).flex_wrap().child(act(nav(false, &r.ends.0), |e| e.toggle_navigable(false))).child(act(nav(true, &r.ends.1), |e| e.toggle_navigable(true))));
                }
            }
            body = body.child(act("Delete from model".into(), ClassEditor::delete));
        }
        let types = p.types.join(", ");
        body = body.child(text(format!("Types this host offers: {types}, and any class.")).font(k.ty.small).color(k.c.text_weak).wrap());
    }
    if ed.selection.items.len() > 1 {
        body = body.child(text(format!("{} selected; this is the last one picked.", ed.selection.items.len())).font(k.ty.small).color(k.c.text_weak));
    }
    Card::new().title("Inspector", None).child(text(title).font(k.ty.body_medium).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite)).child(body).build(k).key("inspector").w(380.0)
}

/// The edit events, newest last, and the last presentation notice.
pub fn events<S: HasClassEditor>(ed: &ClassEditor, k: &Skin) -> El {
    let mut body = col().gap(k.s(6.0));
    let lines: Vec<El> = ed.proposals.log.iter().map(|e| text(e.describe()).color(k.c.text_strong).wrap()).collect();
    body = if lines.is_empty() {
        body.child(text(if ed.editable() { "No edits yet. Drag a class, or select one and change it." } else { "Read-only: move, resize and collapse classes; the model itself does not change here." }).color(k.c.text_weak).wrap())
    } else {
        body.child(col().role("list").label("Edit events").gap(k.s(4.0)).children(lines).live_region(LiveRegion::Polite))
    };
    if let Some(n) = &ed.notice {
        body = body.child(text(n.clone()).font(k.ty.small).color(k.c.text_weak).wrap());
    }
    body
}

#[cfg(test)]
mod view_state_tests {
    use super::*;

    #[test]
    fn hidden_relation_labels_stay_hidden_after_a_relayout() {
        let mut ed = ClassEditor::new(class::order_management(), Revision(1), None, (800.0, 600.0), None);
        assert!(!ed.labels.is_empty());
        ed.toggle_labels();
        assert!(ed.labels.is_empty());
        ed.relayout();
        assert!(ed.labels.is_empty(), "a relayout keeps them hidden");
        ed.toggle_labels();
        assert!(!ed.labels.is_empty());
    }

    #[test]
    fn pins_and_collapsed_classes_round_trip_through_a_view_state() {
        let model = class::order_management();
        let new = || ClassEditor::new(model.clone(), Revision(1), None, (800.0, 600.0), None);
        let (view, component) = (ViewId::new("urn:digitalrust:orders:diagram:classes").unwrap(), "orders");
        let mut ed = new();
        let (a, b) = (model.classes[0].id.clone(), model.classes[1].id.clone());
        ed.moves.0.insert(a.clone(), pt(10.0, 20.5));
        ed.collapsed.insert(b.clone());
        let state = ed.view_state(&view, component).unwrap();
        let occurrence = class_occurrence(&view, component, &a).unwrap();
        assert!(occurrence.as_str().starts_with("urn:digitalrust:orders:diagram:classes:node:"));
        assert_eq!(state.pins()[&occurrence].x(), 10.0);
        let mut again = new();
        again.load_view_state(&state, &view, component);
        assert_eq!((again.moves.0.get(&a), again.collapsed.contains(&b)), (Some(&pt(10.0, 20.5)), true));
        ed.hidden.insert(b.clone());
        let mut hid = new();
        hid.load_view_state(&ed.view_state(&view, component).unwrap(), &view, component);
        assert!(hid.hidden.contains(&b) && hid.graph.node_index(&b).is_none());
        // A selection made before the load would point past the end now that a class is hidden.
        let mut selected = new();
        let last = selected.graph.nodes.len() - 1;
        selected.selection.items = vec![Item::Node(last)];
        selected.load_view_state(&ed.view_state(&view, component).unwrap(), &view, component);
        assert!(selected.selection.items.is_empty() && selected.graph.nodes.len() == last);
        // Loading the same hidden classes keeps the selection; showing one again clears it.
        selected.selection.items = vec![Item::Node(0)];
        selected.load_view_state(&ed.view_state(&view, component).unwrap(), &view, component);
        assert_eq!(selected.selection.items, vec![Item::Node(0)]);
        selected.load_view_state(&new().view_state(&view, component).unwrap(), &view, component);
        assert!(selected.selection.items.is_empty() && selected.hidden.is_empty(), "replaced, not merged");
        // Another view's state is another diagram's: nothing of it applies here.
        let mut other = new();
        other.load_view_state(&state, &ViewId::new("urn:digitalrust:orders:diagram:other").unwrap(), component);
        assert!(other.moves.0.is_empty() && other.collapsed.is_empty());
    }
}

#[cfg(test)]
mod remove_tests {
    use super::*;

    // ADR-023 step 5: removing from a diagram is a view edit; deleting is a model proposal.
    #[test]
    fn remove_from_diagram_leaves_the_model_and_delete_proposes() {
        let model = class::order_management();
        let mut ed = ClassEditor::new(model.clone(), Revision(1), None, (800.0, 600.0), None);
        let i = (0..ed.graph.nodes.len()).find(|&i| ed.graph.edges.iter().any(|e| e.from == i || e.to == i)).unwrap();
        let id = ed.graph.nodes[i].id.clone();
        let (nodes, edges) = (ed.graph.nodes.len(), ed.graph.edges.len());
        let touching = ed.graph.edges.iter().filter(|e| e.from == i || e.to == i).count();
        ed.selection.items = vec![Item::Node(i)];
        ed.remove_from_diagram();
        assert_eq!(ed.model, model, "the model is unchanged");
        assert!(ed.proposals.log.is_empty(), "nothing was sent to the host");
        assert_eq!((ed.graph.nodes.len(), ed.graph.edges.len()), (nodes - 1, edges - touching));
        assert!(ed.graph.node_index(&id).is_none() && ed.shown.graph.node_index(&id).is_none());
        assert_eq!(ed.shown.graph.nodes.len(), ed.graph.nodes.len(), "drawn and shown keep the same indices");
        assert!(ed.notice.as_deref().is_some_and(|n| n.contains("the model still has it")));
        // A new revision keeps it removed; showing brings it back.
        ed.adopt(Revision(2), model.clone());
        assert!(ed.graph.node_index(&id).is_none());
        ed.selection.items = vec![Item::Node(i)];
        ed.show_hidden();
        assert_eq!((ed.graph.nodes.len(), ed.graph.edges.len()), (nodes, edges));
        assert!(ed.selection.items.is_empty(), "the kept index would name another class now");
        // Delete from model is a proposal the host answers.
        let mut editable = ClassEditor::new(model.clone(), Revision(1), Some(Palette::default()), (800.0, 600.0), None);
        editable.selection.items = vec![Item::Node(i)];
        editable.delete();
        assert_eq!(editable.proposals.log.len(), 1);
        assert_eq!(editable.model, model, "nothing changes until the host answers");
    }
}
