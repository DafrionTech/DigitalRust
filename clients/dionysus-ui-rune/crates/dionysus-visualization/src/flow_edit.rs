//! Editable flowchart and swimlane linked to the server's model (ADR-023 step 8).
//!
//! ADR-023 step 8: an editable flowchart or swimlane whose every step and arrow is a model
//! element or relationship on the server. A [`FlowBinding`] says how the model reads as a flow:
//! which element types are which step kinds, and in a swimlane which elements are lanes and
//! which steps they own. [`FlowEditor`] keeps the diagram's linked model (the members and the
//! relationships among them, as the server read them), its view edits (cells pinned by a move,
//! steps hidden) and the figure laid out from both.
//!
//! View edits change only the view state: [`FlowEditor::move_to`] snaps a step to a grid cell,
//! [`FlowEditor::hide`] removes it from this diagram. Model edits are never made here: the
//! editor builds a [`ModelProposalRequest`] the host answers, and the caller reads the model
//! again once it accepts.

use std::collections::{BTreeMap, BTreeSet};


use digitalrust_view::{
    BindingDirection, BindingSpec, CustomBinding, DiagramDefinition, RoleName,
    DIAGRAM_DEFINITION_SCHEMA_VERSION, DIAGRAM_WIRE_SCHEMA_VERSION, DiagramModelRead, DiagramViewState, DiagramViewStateFields, ElementId, ModelElementV1, ModelProposalRequest,
    ModelProposalV1, ModelRelationshipV1, Point as ViewPoint, ViewId, ViewNodeId,
};

use crate::architecture::{Figure, Notation};
use crate::flow::{Arrow, Cells, Flow, Step, StepKind, flow_pinned};

/// In a swimlane, who a step's lane is: elements of the `owners` types are lanes, and own the
/// steps they reach by an `owns` link; steps of an `others` type sit in that named lane, and
/// the rest in `other`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaneRule {
    /// Element types whose elements are lanes, by IRI.
    pub owners: Vec<String>,
    /// The relationship type from a lane's element to a step it owns, by IRI.
    pub owns: String,
    /// (element type IRI, lane name) for steps no lane's element owns.
    pub others: Vec<(String, String)>,
    /// The lane of every step left over.
    pub other: String,
}

/// How a model reads as a flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowBinding {
    /// One of the five notations [`flow_pinned`] draws.
    pub notation: Notation,
    /// Element type IRI → step kind; a type not listed is an action.
    pub steps: Vec<(String, StepKind)>,
    /// Lanes, for a swimlane.
    pub lanes: Option<LaneRule>,
    /// The relationship type an arrow drawn between two steps proposes.
    pub new_link_kind: String,
    /// The element type a new step proposes.
    pub new_step_kind: String,
}

/// The role a swimlane's lane elements fill.
pub const LANE_ROLE: &str = "lane";
/// The role of the link from a lane to the steps in it.
pub const IN_LANE_ROLE: &str = "in_lane";
/// The parameter that saves [`FlowBinding::new_link_kind`].
pub const NEW_LINK: &str = "new_link_kind";
/// The parameter that saves [`FlowBinding::new_step_kind`].
pub const NEW_STEP: &str = "new_step_kind";
const LANE_PARAMETER: &str = "lane_";
const OTHER_LANE: &str = "other_lane";

impl FlowBinding {
    /// The saved type of a flow notation: its catalogue key in snake case.
    pub fn diagram_type(n: Notation) -> String {
        n.key().replace('-', "_")
    }

    /// This binding as a saved definition's role bindings and parameters: one role per step
    /// kind, filled by its element types; in a swimlane, the lane role (the owner types) and the
    /// lane-to-step link; the new link's and new step's types, and the named lanes, as
    /// parameters.
    pub fn saved(&self) -> Result<(Vec<CustomBinding>, BTreeMap<String, String>), String> {
        let role = |r: &str| RoleName::new(r).map_err(|e| e.to_string());
        let mut bindings = Vec::new();
        for kind in StepKind::ALL {
            let types: Vec<String> = self.steps.iter().filter(|(_, k)| *k == kind).map(|(t, _)| t.clone()).collect();
            if !types.is_empty() {
                bindings.push(CustomBinding { role: role(kind.role())?, class_iris: types, binding: BindingSpec::Resource {} });
            }
        }
        let mut parameters = BTreeMap::from([(NEW_LINK.to_owned(), self.new_link_kind.clone()), (NEW_STEP.to_owned(), self.new_step_kind.clone())]);
        if let Some(l) = &self.lanes {
            bindings.push(CustomBinding { role: role(LANE_ROLE)?, class_iris: l.owners.clone(), binding: BindingSpec::Resource {} });
            bindings.push(CustomBinding { role: role(IN_LANE_ROLE)?, class_iris: l.owners.clone(), binding: BindingSpec::Relationship { relationship_type: l.owns.clone(), direction: BindingDirection::Outgoing } });
            // Each named lane: a numbered role listing its types, its name a parameter.
            let mut names: Vec<&String> = Vec::new();
            for (_, lane) in &l.others {
                if !names.contains(&lane) {
                    names.push(lane);
                }
            }
            for (i, lane) in names.iter().enumerate() {
                let types: Vec<String> = l.others.iter().filter(|(_, n)| n == *lane).map(|(t, _)| t.clone()).collect();
                bindings.push(CustomBinding { role: role(&format!("{LANE_PARAMETER}{}", i + 1))?, class_iris: types, binding: BindingSpec::Resource {} });
                parameters.insert(format!("{LANE_PARAMETER}{}_name", i + 1), (*lane).clone());
            }
            parameters.insert(OTHER_LANE.into(), l.other.clone());
        }
        Ok((bindings, parameters))
    }

    /// The binding a saved definition holds; refused for a type that is not a flow notation.
    pub fn from_definition(d: &DiagramDefinition) -> Result<FlowBinding, String> {
        let notation = Notation::ALL.into_iter().find(|n| Self::diagram_type(*n) == d.diagram_type().as_str()).filter(|n| matches!(n, Notation::Flowchart | Notation::Swimlane | Notation::Process | Notation::DataFlow | Notation::StateMachine)).ok_or_else(|| format!("{} is not a flow diagram", d.diagram_type().as_str()))?;
        let mut steps = Vec::new();
        let mut lanes: Option<LaneRule> = None;
        for b in d.bindings() {
            let r = b.role.as_str();
            if let Some(kind) = StepKind::ALL.into_iter().find(|k| k.role() == r) {
                steps.extend(b.class_iris.iter().map(|t| (t.clone(), kind)));
            } else if r == LANE_ROLE {
                lanes.get_or_insert_with(LaneRule::default).owners = b.class_iris.clone();
            } else if let (IN_LANE_ROLE, BindingSpec::Relationship { relationship_type, .. }) = (r, &b.binding) {
                lanes.get_or_insert_with(LaneRule::default).owns = relationship_type.clone();
            } else if r.strip_prefix(LANE_PARAMETER).is_some_and(|n| n.parse::<usize>().is_ok()) {
                let name = d.parameters().get(&format!("{r}_name")).cloned().unwrap_or_else(|| r.to_owned());
                lanes.get_or_insert_with(LaneRule::default).others.extend(b.class_iris.iter().map(|t| (t.clone(), name.clone())));
            }
        }
        let p = d.parameters();
        if let Some(l) = &mut lanes {
            l.other = p.get(OTHER_LANE).cloned().unwrap_or_else(|| "Other".into());
        }
        Ok(FlowBinding { notation, steps, lanes, new_link_kind: p.get(NEW_LINK).cloned().unwrap_or_default(), new_step_kind: p.get(NEW_STEP).cloned().unwrap_or_default() })
    }
}

/// A diagram linked to the model, with its view edits.
#[derive(Clone, Debug)]
pub struct FlowEditor {
    /// The figure's title.
    pub title: String,
    /// How the model reads as a flow.
    pub binding: FlowBinding,
    /// The saved diagram's IRI.
    pub view: ViewId,
    /// The members as the model has them, in membership order.
    pub elements: Vec<ModelElementV1>,
    /// Relationships among the members.
    pub links: Vec<ModelRelationshipV1>,
    /// The model revision read; proposals are made against it.
    pub revision: String,
    /// Members the model no longer has: reported, never drawn.
    pub unresolved: Vec<String>,
    /// Steps moved to a cell, by element IRI: (column, row) as [`Cells`] numbers them.
    pub pins: BTreeMap<String, (usize, usize)>,
    /// Steps removed from this diagram only, by element IRI.
    pub hidden: BTreeSet<String>,
    /// Laid out again by every method that changes the model or the view edits, but not when a field
    /// is assigned.
    pub figure: Figure,
    /// Where each step landed; empty when the flow could not be drawn.
    pub cells: Cells,
}

impl FlowEditor {
    /// An empty diagram `view`; [`FlowEditor::load_model`] fills it.
    pub fn new(title: impl Into<String>, binding: FlowBinding, view: ViewId) -> FlowEditor {
        let mut ed = FlowEditor { title: title.into(), binding, view, elements: Vec::new(), links: Vec::new(), revision: String::new(), unresolved: Vec::new(), pins: BTreeMap::new(), hidden: BTreeSet::new(), figure: blank(), cells: Cells::default() };
        ed.rebuild();
        ed
    }

    /// Takes the members and relationships the server read; view edits are kept.
    pub fn load_model(&mut self, read: &DiagramModelRead) {
        self.elements = read.elements.clone();
        self.links = read.relationships.clone();
        self.revision = read.revision.clone();
        self.unresolved = read.unresolved.clone();
        self.rebuild();
    }

    fn occurrence(&self, iri: &str) -> Option<ViewNodeId> {
        ElementId::new(iri).and_then(|e| ViewNodeId::of_element(&self.view, &e)).ok()
    }

    /// The view edits as a saved view state: each pin at its cell (x the column, y the row),
    /// each hidden step, by occurrence.
    pub fn view_state(&self) -> Result<DiagramViewState, String> {
        let pins = self.pins.iter().filter_map(|(iri, &(c, r))| Some((self.occurrence(iri)?, ViewPoint::new(c as f64, r as f64).ok()?))).collect();
        let hidden = self.hidden.iter().filter_map(|iri| self.occurrence(iri)).collect();
        DiagramViewState::new(DiagramViewStateFields { schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION, pins, collapsed: BTreeSet::new(), hidden }).map_err(|e| e.to_string())
    }

    /// Replaces the view edits with a saved view state's, for this diagram's members; anything
    /// else in it is skipped.
    pub fn load_view_state(&mut self, state: &DiagramViewState) {
        self.pins.clear();
        self.hidden.clear();
        let members: Vec<String> = self.elements.iter().map(|e| e.iri.clone()).collect();
        for iri in members {
            let Some(at) = self.occurrence(&iri) else { continue };
            if let Some(p) = state.pins().get(&at) {
                self.pins.insert(iri.clone(), (p.x().round().max(0.0) as usize, p.y().round().max(0.0) as usize));
            }
            if state.hidden().contains(&at) {
                self.hidden.insert(iri);
            }
        }
        self.rebuild();
    }

    fn kind_of(&self, e: &ModelElementV1) -> StepKind {
        self.binding.steps.iter().find(|(k, _)| *k == e.kind).map_or(StepKind::Action, |(_, s)| *s)
    }

    /// Lanes (id, name) and each visible element's lane id.
    fn lanes(&self, shown: &[&ModelElementV1]) -> (Vec<(String, String)>, BTreeMap<String, String>) {
        let Some(rule) = &self.binding.lanes else { return (Vec::new(), BTreeMap::new()) };
        let mut lanes: Vec<(String, String)> = shown.iter().filter(|e| rule.owners.contains(&e.kind)).map(|e| (e.iri.clone(), e.label.clone())).collect();
        let mut of = BTreeMap::new();
        for e in shown {
            let lane = if rule.owners.contains(&e.kind) {
                e.iri.clone()
            } else if let Some(owner) = self.links.iter().find(|l| l.kind == rule.owns && l.target == e.iri && lanes.iter().any(|(id, _)| *id == l.source)) {
                owner.source.clone()
            } else {
                let name = rule.others.iter().find(|(k, _)| *k == e.kind).map_or(rule.other.as_str(), |(_, n)| n.as_str());
                let id = format!("lane:{name}");
                if !lanes.iter().any(|(l, _)| *l == id) {
                    lanes.push((id.clone(), name.to_owned()));
                }
                id
            };
            of.insert(e.iri.clone(), lane);
        }
        (lanes, of)
    }

    /// The flow drawn: visible members as steps, their relationships as arrows, lanes in a
    /// swimlane. A step's id is its element IRI, an arrow's its relationship IRI.
    pub fn flow(&self) -> Flow {
        let shown: Vec<&ModelElementV1> = self.elements.iter().filter(|e| !self.hidden.contains(&e.iri)).collect();
        let (lanes, lane_of) = self.lanes(&shown);
        let in_lane = |e: &ModelElementV1| lane_of.get(&e.iri).cloned().unwrap_or_default();
        let is_lane = |e: &ModelElementV1| self.binding.lanes.as_ref().is_some_and(|r| r.owners.contains(&e.kind));
        let steps = shown.iter().map(|e| Step { id: e.iri.clone(), label: e.label.clone(), kind: self.kind_of(e), lane: in_lane(e), note: String::new(), focal: false }).collect();
        let visible: BTreeSet<&str> = shown.iter().map(|e| e.iri.as_str()).collect();
        // In a swimlane the owning link is the lane itself, not an arrow.
        let owns = self.binding.lanes.as_ref().map(|r| r.owns.as_str());
        let arrows = self
            .links
            .iter()
            .filter(|l| visible.contains(l.source.as_str()) && visible.contains(l.target.as_str()))
            .filter(|l| !(Some(l.kind.as_str()) == owns && shown.iter().any(|e| e.iri == l.source && is_lane(e))))
            .map(|l| Arrow { id: l.iri.clone(), from: l.source.clone(), to: l.target.clone(), label: l.label.clone(), dashed: false, focal: false })
            .collect();
        Flow { title: self.title.clone(), lanes, steps, arrows }
    }

    fn rebuild(&mut self) {
        let flow = self.flow();
        match flow_pinned(self.binding.notation, &flow, &self.pins) {
            Ok((mut fig, cells)) => {
                if !self.unresolved.is_empty() {
                    fig.notes.push(format!("{} members are no longer in the model and are not drawn: {}.", self.unresolved.len(), self.unresolved.join(", ")));
                }
                (self.figure, self.cells) = (fig, cells);
            }
            Err(e) => {
                self.figure = Figure { notes: vec![e], ..blank() };
                self.cells = Cells::default();
            }
        }
    }

    /// Where step `iri` is now.
    pub fn cell_of(&self, iri: &str) -> Option<(usize, usize)> {
        self.cells.at.get(iri).copied()
    }

    /// Moves step `iri` to `cell` and pins it there. A swimlane step stays in its lane: only its
    /// column changes. A step already in that cell takes the moved step's old one. `false` when
    /// nothing moved.
    pub fn move_to(&mut self, iri: &str, cell: (usize, usize)) -> bool {
        let Some(from) = self.cell_of(iri) else { return false };
        let to = if self.cells.lanes { (cell.0, from.1) } else { cell };
        if to == from {
            return false;
        }
        let occupant = self.cells.at.iter().find(|(id, at)| **at == to && id.as_str() != iri).map(|(id, _)| id.clone());
        if let Some(other) = occupant {
            self.pins.insert(other, from);
        }
        self.pins.insert(iri.to_owned(), to);
        self.rebuild();
        true
    }

    /// Removes step `iri` from this diagram only; the model keeps it.
    pub fn hide(&mut self, iri: &str) -> bool {
        if !self.elements.iter().any(|e| e.iri == iri) || !self.hidden.insert(iri.to_owned()) {
            return false;
        }
        self.rebuild();
        true
    }

    /// Shows every hidden step again; how many.
    pub fn show_hidden(&mut self) -> usize {
        let n = self.hidden.len();
        self.hidden.clear();
        self.rebuild();
        n
    }

    /// The label of element `iri`, or the IRI.
    pub fn label(&self, iri: &str) -> String {
        self.elements.iter().find(|e| e.iri == iri).map_or_else(|| iri.to_owned(), |e| e.label.clone())
    }

    /// Any proposal, against the revision read.
    pub fn propose(&self, proposal: ModelProposalV1) -> ModelProposalRequest {
        self.request(proposal)
    }

    fn request(&self, proposal: ModelProposalV1) -> ModelProposalRequest {
        ModelProposalRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), expected_revision: self.revision.clone(), proposal }
    }

    /// The proposal for an arrow from `from` to `to`: a new relationship of the binding's type.
    pub fn propose_link(&self, from: &str, to: &str, label: &str) -> ModelProposalRequest {
        self.request(ModelProposalV1::CreateRelationship { relationship_kind: self.binding.new_link_kind.clone(), source: from.into(), target: to.into(), label: label.trim().into() })
    }

    /// The proposal for a new step: a new element of the binding's type.
    pub fn propose_step(&self, label: &str) -> ModelProposalRequest {
        self.request(ModelProposalV1::CreateElement { element_kind: self.binding.new_step_kind.clone(), label: label.trim().into() })
    }

    /// The proposal to relabel element `iri`.
    pub fn propose_label(&self, iri: &str, label: &str) -> ModelProposalRequest {
        self.request(ModelProposalV1::SetProperty { element: iri.into(), property: "label".into(), value: label.trim().into() })
    }
}

fn blank() -> Figure {
    crate::architecture::finish(Notation::Flowchart, "", Vec::new(), Vec::new(), Vec::new())
}

impl crate::editing::DiagramEditor for FlowEditor {
    fn open(title: &str, view: ViewId, definition: &DiagramDefinition) -> Result<FlowEditor, String> {
        Ok(FlowEditor::new(title, FlowBinding::from_definition(definition)?, view))
    }
    fn view(&self) -> &ViewId {
        &self.view
    }
    fn figure(&self) -> &Figure {
        &self.figure
    }
    fn elements(&self) -> &[ModelElementV1] {
        &self.elements
    }
    fn links(&self) -> &[ModelRelationshipV1] {
        &self.links
    }
    fn revision(&self) -> &str {
        &self.revision
    }
    fn hidden(&self) -> &BTreeSet<String> {
        &self.hidden
    }
    fn load_model(&mut self, read: &DiagramModelRead) {
        FlowEditor::load_model(self, read);
    }
    fn view_state(&self) -> Result<DiagramViewState, String> {
        FlowEditor::view_state(self)
    }
    fn load_view_state(&mut self, state: &DiagramViewState) {
        FlowEditor::load_view_state(self, state);
    }
    fn hide(&mut self, iri: &str) -> bool {
        FlowEditor::hide(self, iri)
    }
    fn show_hidden(&mut self) -> usize {
        FlowEditor::show_hidden(self)
    }
    fn drop_at(&mut self, _: &str, iri: &str, _: crate::Point, at: crate::Point) -> crate::editing::Dropped {
        let cell = self.cells.cell_at(at);
        if !self.move_to(iri, cell) {
            return crate::editing::Dropped::Nothing;
        }
        let (c, r) = self.cell_of(iri).unwrap_or(cell);
        crate::editing::Dropped::Moved(format!("Moved {} to column {}, row {}. Save keeps it.", self.label(iri), c + 1, r + 1))
    }
    fn link_kinds(&self) -> Vec<(String, String)> {
        vec![("flow".into(), self.binding.new_link_kind.clone())]
    }
    fn element_kinds(&self) -> Vec<(String, String)> {
        vec![("step".into(), self.binding.new_step_kind.clone())]
    }
    fn values(&self, _: &str) -> Vec<(String, String, String)> {
        Vec::new()
    }
    fn label(&self, iri: &str) -> String {
        FlowEditor::label(self, iri)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::architecture::tests::assert_clean;

    const CTRL: &str = "urn:t:Controller";
    const RULE: &str = "urn:t:Rule";
    const OWNS: &str = "urn:t:owns";
    const CALL: &str = "urn:t:calls";

    fn el(iri: &str, kind: &str, label: &str) -> ModelElementV1 {
        ModelElementV1 { iri: iri.into(), kind: kind.into(), label: label.into(), properties: BTreeMap::new() }
    }

    fn link(iri: &str, kind: &str, s: &str, t: &str) -> ModelRelationshipV1 {
        ModelRelationshipV1 { iri: iri.into(), kind: kind.into(), source: s.into(), target: t.into(), label: String::new(), properties: BTreeMap::new() }
    }

    fn read() -> DiagramModelRead {
        DiagramModelRead {
            schema_version: "1.0".into(),
            view_iri: "urn:t:diagram:flow".into(),
            members_version: "v".into(),
            revision: "1".into(),
            elements: vec![el("urn:t:a", CTRL, "A"), el("urn:t:ra", RULE, "Rule of A"), el("urn:t:b", CTRL, "B"), el("urn:t:table", "urn:t:Table", "Table")],
            relationships: vec![link("urn:t:a-ra", OWNS, "urn:t:a", "urn:t:ra"), link("urn:t:a-b", CALL, "urn:t:a", "urn:t:b"), link("urn:t:b-t", CALL, "urn:t:b", "urn:t:table")],
            unresolved: Vec::new(),
        }
    }

    fn editor(n: Notation) -> FlowEditor {
        let binding = FlowBinding {
            notation: n,
            steps: vec![(RULE.into(), StepKind::Decision), ("urn:t:Table".into(), StepKind::Store)],
            lanes: (n == Notation::Swimlane).then(|| LaneRule { owners: vec![CTRL.into()], owns: OWNS.into(), others: vec![("urn:t:Table".into(), "Data".into())], other: "Other".into() }),
            new_link_kind: CALL.into(),
            new_step_kind: CTRL.into(),
        };
        let mut ed = FlowEditor::new("Test", binding, ViewId::new("urn:t:diagram:flow").unwrap());
        ed.load_model(&read());
        ed
    }

    #[test]
    fn steps_and_arrows_are_the_models_and_moves_snap_and_survive_reopening() {
        let mut ed = editor(Notation::Flowchart);
        assert_clean(&ed.figure);
        assert_eq!(ed.figure.block("urn:t:ra").unwrap().shape, crate::architecture::Outline::Diamond);
        assert!(ed.figure.wires.iter().any(|w| w.source.id() == Some("urn:t:a-b")), "an arrow is its relationship");
        let before = ed.cell_of("urn:t:b").unwrap();
        // Moving B into the table's cell swaps them.
        let table = ed.cell_of("urn:t:table").unwrap();
        assert!(ed.move_to("urn:t:b", table));
        assert_eq!((ed.cell_of("urn:t:b"), ed.cell_of("urn:t:table")), (Some(table), Some(before)));
        assert_clean(&ed.figure);
        assert!(ed.hide("urn:t:ra"));
        assert!(ed.figure.block("urn:t:ra").is_none());
        // Save and reopen: the same cells, the same hidden step.
        let state = ed.view_state().unwrap();
        let mut again = editor(Notation::Flowchart);
        again.load_view_state(&state);
        assert_eq!((again.cell_of("urn:t:b"), again.cell_of("urn:t:table")), (Some(table), Some(before)));
        assert!(again.hidden.contains("urn:t:ra") && again.figure == ed.figure);
        assert_eq!(again.show_hidden(), 1);
    }

    #[test]
    fn swimlane_steps_sit_in_their_owners_lane_and_move_along_it() {
        let mut ed = editor(Notation::Swimlane);
        assert_clean(&ed.figure);
        let lane = |ed: &FlowEditor, id: &str| ed.cell_of(id).unwrap().1;
        assert_eq!(lane(&ed, "urn:t:ra"), lane(&ed, "urn:t:a"), "a rule is in its owner's lane");
        assert!(ed.figure.wires.iter().all(|w| w.source.id() != Some("urn:t:a-ra")), "owning is the lane, not an arrow");
        assert!(ed.figure.block("lane-lane:Data").is_some());
        let (c, r) = ed.cell_of("urn:t:table").unwrap();
        assert!(ed.move_to("urn:t:table", (c + 2, 0)));
        assert_eq!(ed.cell_of("urn:t:table"), Some((c + 2, r)), "same lane, new column");
    }

    #[test]
    fn a_binding_round_trips_through_a_saved_definition() {
        use digitalrust_view::{DiagramCreateRequest, MemoryDiagramStore, MemoryModel, MemoryModelSource, allow_all, create_diagram};
        for n in [Notation::Flowchart, Notation::Swimlane] {
            let binding = editor(n).binding;
            let (bindings, parameters) = binding.saved().unwrap();
            let model = MemoryModel { elements: read().elements, relationships: read().relationships };
            let (store, src) = (MemoryDiagramStore::default(), MemoryModelSource::new(model, "urn:digitalrust:t", allow_all));
            let request = DiagramCreateRequest { schema_version: "1.0".into(), iri: "urn:t:diagram:flow".into(), diagram_type: FlowBinding::diagram_type(n), resources: vec!["urn:t:a".into()], bindings, parameters };
            let saved = create_diagram(&store, &src, &request).unwrap().definition.unwrap();
            let mut back = FlowBinding::from_definition(&saved).unwrap();
            let mut want = binding.clone();
            back.steps.sort_by_key(|(t, k)| (t.clone(), k.role()));
            want.steps.sort_by_key(|(t, k)| (t.clone(), k.role()));
            if let (Some(a), Some(b)) = (&mut back.lanes, &mut want.lanes) {
                a.others.sort();
                b.others.sort();
            }
            assert_eq!(back, want, "{}", n.word());
        }
    }

    #[test]
    fn model_edits_are_proposals_against_the_revision_read() {
        let ed = editor(Notation::Flowchart);
        let p = ed.propose_link("urn:t:b", "urn:t:a", " back ");
        assert_eq!(p.expected_revision, "1");
        assert_eq!(p.proposal, ModelProposalV1::CreateRelationship { relationship_kind: CALL.into(), source: "urn:t:b".into(), target: "urn:t:a".into(), label: "back".into() });
        assert!(matches!(ed.propose_step("C").proposal, ModelProposalV1::CreateElement { ref element_kind, .. } if element_kind == CTRL));
        assert!(matches!(ed.propose_label("urn:t:a", "Alpha").proposal, ModelProposalV1::SetProperty { ref property, .. } if property == "label"));
        assert_eq!(ed.elements.len(), 4, "nothing changed locally");
    }
}
