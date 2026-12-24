//! One editing interface for every catalogue diagram (ADR-023 step 9).
//!
//! ADR-023 step 9: what every editable catalogue diagram offers, whatever its notation. A
//! [`DiagramEditor`] keeps a diagram's linked model and view edits and makes the proposals its
//! host answers. [`crate::flow_edit::FlowEditor`] (flowchart, swimlane, process, data flow,
//! state machine) and [`LinkedEditor`] (the rest) implement it, so one session and one toolbar
//! serve them all.

use std::collections::{BTreeMap, BTreeSet};

use digitalrust_view::{
    DIAGRAM_DEFINITION_SCHEMA_VERSION, DIAGRAM_WIRE_SCHEMA_VERSION, DiagramDefinition, DiagramModelRead, DiagramViewState, DiagramViewStateFields, ElementId, ModelElementV1, ModelProposalRequest,
    ModelProposalV1, ModelRelationshipV1, ViewId, ViewNodeId,
};

use crate::Point;
use crate::architecture::{Figure, Notation, Source};
use crate::linked::{Model, Roles, build};

/// The editing a diagram offers, notation by notation.
pub trait DiagramEditor {
    /// Opens saved diagram `view` from its definition; refused for a notation it does not edit.
    fn open(title: &str, view: ViewId, definition: &DiagramDefinition) -> Result<Self, String>
    where
        Self: Sized;
    /// The saved diagram's IRI.
    fn view(&self) -> &ViewId;
    /// The diagram as laid out now; its notes say when it could not be drawn.
    fn figure(&self) -> &Figure;
    /// The members as last loaded, hidden ones included.
    fn elements(&self) -> &[ModelElementV1];
    /// The relationships among the members, as last loaded.
    fn links(&self) -> &[ModelRelationshipV1];
    /// The model revision read; proposals are made against it.
    fn revision(&self) -> &str;
    /// Members left out of this diagram only, by element IRI.
    fn hidden(&self) -> &BTreeSet<String>;
    /// Takes the members and relationships the server read and lays the diagram out again; view edits
    /// are kept.
    fn load_model(&mut self, read: &DiagramModelRead);
    /// The view edits, to save. `Err` when they do not make a valid view state.
    fn view_state(&self) -> Result<DiagramViewState, String>;
    /// Replaces the view edits with a saved state's. Load the model first: what the state says of
    /// anything but a loaded member is skipped.
    fn load_view_state(&mut self, state: &DiagramViewState);
    /// Leaves member `iri` out of this diagram only; the model keeps it. `false` when it is not a
    /// member or already hidden.
    fn hide(&mut self, iri: &str) -> bool;
    /// Shows every hidden member again; how many there were.
    fn show_hidden(&mut self) -> usize;
    /// Mark `block`, showing element `iri`, was pressed at world point `from` and dropped at
    /// `at`: a flow step moves to the cell there (a view edit); a board card asks for the column
    /// and row there, a chart mark for the value its end was dragged to (a model proposal).
    fn drop_at(&mut self, block: &str, iri: &str, from: Point, at: Point) -> Dropped;
    /// The relationship roles a drawn link may propose: (role, relationship type).
    fn link_kinds(&self) -> Vec<(String, String)>;
    /// The element roles a new element may propose: (role, element type).
    fn element_kinds(&self) -> Vec<(String, String)>;
    /// The bound values of element `iri` an inspector edits: (role, property, value now).
    fn values(&self, iri: &str) -> Vec<(String, String, String)>;

    /// The label of element `iri`, or the IRI when it is not a member.
    fn label(&self, iri: &str) -> String {
        self.elements().iter().find(|e| e.iri == iri).map_or_else(|| iri.to_owned(), |e| e.label.clone())
    }

    /// Any proposal, against the revision read.
    fn propose(&self, proposal: ModelProposalV1) -> ModelProposalRequest {
        ModelProposalRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), expected_revision: self.revision().to_owned(), proposal }
    }

    /// The model element a drawn block shows, or the relationship a drawn link shows.
    fn source_of(&self, drawn: &str) -> Option<Source> {
        let f = self.figure();
        f.block(drawn).map(|b| b.source.clone()).or_else(|| f.wires.iter().find(|w| w.id == drawn).map(|w| w.source.clone())).filter(|s| s.id().is_some())
    }
}

/// What a drop did or asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Dropped {
    /// The drop changes nothing.
    Nothing,
    /// Moved in this diagram only, as said.
    Moved(String),
    /// A model change for the host, and what it is in words.
    Propose(ModelProposalV1, String),
}

/// The occurrence of element `iri` in `view`.
pub(crate) fn occurrence(view: &ViewId, iri: &str) -> Option<ViewNodeId> {
    ElementId::new(iri).and_then(|e| ViewNodeId::of_element(view, &e)).ok()
}

/// Any catalogue diagram but the flows, linked to the model through its saved roles. Its layout
/// is automatic, so moving is not a view edit here; changing what a mark shows (a value, a date,
/// a column) is a proposal to set the element's property.
#[derive(Clone, Debug)]
pub struct LinkedEditor {
    /// The figure's title.
    pub title: String,
    /// What it is drawn as.
    pub notation: Notation,
    /// How the model reads as that notation.
    pub roles: Roles,
    /// The saved diagram's IRI.
    pub view: ViewId,
    /// The members as the model has them, in membership order; hidden ones included.
    pub elements: Vec<ModelElementV1>,
    /// Relationships among the members.
    pub links: Vec<ModelRelationshipV1>,
    /// The model revision read; empty before the first load.
    pub revision: String,
    /// Members the model no longer has: reported in the figure's notes, never drawn.
    pub unresolved: Vec<String>,
    /// Members left out of this diagram only, by element IRI.
    pub hidden: BTreeSet<String>,
    /// Laid out again by every method that changes the model or the view edits, but not when a field
    /// is assigned.
    pub figure: Figure,
}

impl LinkedEditor {
    /// A diagram of `notation` with `roles`, empty until [`DiagramEditor::load_model`].
    pub fn new(title: impl Into<String>, notation: Notation, roles: Roles, view: ViewId) -> LinkedEditor {
        let mut e = LinkedEditor { title: title.into(), notation, roles, view, elements: Vec::new(), links: Vec::new(), revision: String::new(), unresolved: Vec::new(), hidden: BTreeSet::new(), figure: crate::architecture::finish(notation, "", Vec::new(), Vec::new(), Vec::new()) };
        e.rebuild();
        e
    }

    fn rebuild(&mut self) {
        let model = Model { elements: self.elements.iter().filter(|e| !self.hidden.contains(&e.iri)).collect(), links: &self.links };
        let empty = model.elements.is_empty();
        self.figure = match build(self.notation, &self.title, &self.roles, &model) {
            Ok(f) => f,
            Err(e) => {
                let mut f = crate::architecture::finish(self.notation, &self.title, Vec::new(), Vec::new(), Vec::new());
                f.notes.push(if empty { "Nothing to draw yet: add elements from the model.".into() } else { format!("Not drawn: {e}.") });
                f
            }
        };
        if !self.unresolved.is_empty() {
            self.figure.notes.push(format!("{} members are no longer in the model and are not drawn: {}.", self.unresolved.len(), self.unresolved.join(", ")));
        }
    }
}

/// The catalogue notation a saved type names: its key in snake case.
pub fn notation_of(d: &DiagramDefinition) -> Option<Notation> {
    Notation::ALL.into_iter().find(|n| n.key().replace('-', "_") == d.diagram_type().as_str())
}

impl DiagramEditor for LinkedEditor {
    fn open(title: &str, view: ViewId, definition: &DiagramDefinition) -> Result<LinkedEditor, String> {
        let n = notation_of(definition).ok_or_else(|| format!("{} is not a catalogue diagram", definition.diagram_type().as_str()))?;
        if matches!(n, Notation::Flowchart | Notation::Swimlane | Notation::Process | Notation::DataFlow | Notation::StateMachine | Notation::Delta) {
            return Err(format!("a {} is not edited here", n.word()));
        }
        Ok(LinkedEditor::new(title, n, Roles::from_definition(definition), view))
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
        (self.elements, self.links, self.revision, self.unresolved) = (read.elements.clone(), read.relationships.clone(), read.revision.clone(), read.unresolved.clone());
        self.rebuild();
    }
    fn view_state(&self) -> Result<DiagramViewState, String> {
        let hidden = self.hidden.iter().filter_map(|i| occurrence(&self.view, i)).collect();
        DiagramViewState::new(DiagramViewStateFields { schema_version: DIAGRAM_DEFINITION_SCHEMA_VERSION, pins: BTreeMap::new(), collapsed: BTreeSet::new(), hidden }).map_err(|e| e.to_string())
    }
    fn load_view_state(&mut self, state: &DiagramViewState) {
        self.hidden = self.elements.iter().filter(|e| occurrence(&self.view, &e.iri).is_some_and(|o| state.hidden().contains(&o))).map(|e| e.iri.clone()).collect();
        self.rebuild();
    }
    fn hide(&mut self, iri: &str) -> bool {
        if !self.elements.iter().any(|e| e.iri == iri) || !self.hidden.insert(iri.to_owned()) {
            return false;
        }
        self.rebuild();
        true
    }
    fn show_hidden(&mut self) -> usize {
        let n = self.hidden.len();
        self.hidden.clear();
        self.rebuild();
        n
    }
    fn drop_at(&mut self, block: &str, _: &str, from: Point, at: Point) -> Dropped {
        let model = Model { elements: self.elements.iter().filter(|e| !self.hidden.contains(&e.iri)).collect(), links: &self.links };
        match crate::linked::drag(self.notation, &self.roles, &model, &self.figure, block, from, at) {
            Some(d) => Dropped::Propose(ModelProposalV1::SetProperties { element: d.element, values: d.values }, d.what),
            None => Dropped::Nothing,
        }
    }
    fn link_kinds(&self) -> Vec<(String, String)> {
        self.roles.relationships.iter().flat_map(|(r, v)| v.iter().map(move |(t, _)| (r.clone(), t.clone()))).collect()
    }
    fn element_kinds(&self) -> Vec<(String, String)> {
        self.roles.resources.iter().flat_map(|(r, v)| v.iter().map(move |c| (r.clone(), c.clone()))).collect()
    }
    fn values(&self, iri: &str) -> Vec<(String, String, String)> {
        let Some(e) = self.elements.iter().find(|e| e.iri == iri) else { return Vec::new() };
        self.roles.editable(e).into_iter().map(|(role, p)| {
            let now = e.properties.get(&p).cloned().unwrap_or_default();
            (role, p, now)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linked_fixtures::fixture;
    use digitalrust_view::{DiagramCreateRequest, MemoryDiagramStore, MemoryModelSource, ModelProposalAnswer, ModelSource, allow_all, create_diagram, propose_model_change, read_diagram, read_diagram_model};

    /// Every linked notation, through a saved definition: opened, hidden and restored, its
    /// first element's values edited by an accepted proposal and drawn as the model now says.
    #[test]
    fn every_linked_notation_opens_from_its_definition_and_edits_through_the_host() {
        for n in Notation::ALL {
            let Some(fx) = fixture(n) else { continue };
            let iri = format!("urn:digitalrust:fixture:diagram:{}", n.key());
            let (store, src) = (MemoryDiagramStore::default(), MemoryModelSource::new(fx.model.clone(), "urn:digitalrust:fixture", allow_all));
            let resources = fx.model.elements.iter().map(|e| e.iri.clone()).collect();
            create_diagram(&store, &src, &DiagramCreateRequest { schema_version: "1.0".into(), iri: iri.clone(), diagram_type: n.key().replace('-', "_"), resources, bindings: fx.bindings.clone(), parameters: fx.parameters.clone() }).unwrap_or_else(|e| panic!("{}: {e}", n.word()));
            let def = read_diagram(&store, &iri).unwrap().definition.unwrap();
            let mut ed = LinkedEditor::open(&fx.title, ViewId::new(iri.as_str()).unwrap(), &def).unwrap();
            ed.load_model(&read_diagram_model(&store, &src, &iri).unwrap());
            assert!(ed.figure.notes.iter().all(|x| !x.starts_with("Not drawn")), "{}: {:?}", n.word(), ed.figure.notes);
            let drawn = ed.figure.clone();
            // Hidden and saved, then restored from the state.
            let first = ed.figure.blocks.iter().find_map(|b| b.source.id().filter(|i| ed.elements.iter().any(|e| e.iri == *i)).map(String::from)).unwrap_or_else(|| panic!("{}: an element mark", n.word()));
            assert!(ed.hide(&first));
            let state = ed.view_state().unwrap();
            let mut again = LinkedEditor::open(&fx.title, ed.view.clone(), &def).unwrap();
            again.load_model(&read_diagram_model(&store, &src, &iri).unwrap());
            again.load_view_state(&state);
            assert!(again.hidden.contains(&first), "{}", n.word());
            assert_eq!(again.show_hidden(), 1);
            assert_eq!(again.figure, drawn, "{}: the same drawing once shown again", n.word());
            ed.show_hidden();
            // An element with bound values: one value changed, the drawing follows the host.
            if let Some(e) = ed.elements.iter().find(|e| !ed.values(&e.iri).is_empty()).cloned() {
                let (_, p, now) = ed.values(&e.iri).into_iter().next().unwrap();
                // Down by a tenth: still in range for every notation (a Wardley position, a count, a value).
                let next = match now.parse::<f64>() { Ok(v) if v != 0.0 => format!("{}", v * 0.9), Ok(_) => "0.5".into(), Err(_) => now.clone() };
                let answer = propose_model_change(&store, &src, &ed.propose(ModelProposalV1::SetProperties { element: e.iri.clone(), values: [(p.clone(), next.clone())].into() })).unwrap();
                assert!(matches!(answer, ModelProposalAnswer::Accepted { .. }), "{}: {answer:?}", n.word());
                ed.load_model(&read_diagram_model(&store, &src, &iri).unwrap());
                assert!(ed.values(&e.iri).iter().any(|(_, q, v)| *q == p && *v == next), "{}", n.word());
                assert!(ed.figure.notes.iter().all(|x| !x.starts_with("Not drawn")), "{}: {:?}", n.word(), ed.figure.notes);
            }
            let _ = src.revision();
        }
    }
}
