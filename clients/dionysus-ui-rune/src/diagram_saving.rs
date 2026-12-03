//! Keeping the model diagram's view state saved (ADR-023 step 6): pins, collapsed and removed
//! classes, read once from the store and saved after every view edit, by compare-and-swap. Apart
//! from [`crate::diagram`], which reaches the app only through its controller's gestures: saving
//! view state is no model command, and goes through [`crate::app::State::send_diagram`].

use crate::description::AppDescription;
use crate::http::{DiagramAnswer, DiagramJob};
use crate::render::Ui;
use digitalrust_client_http::DiagramCallError;
use digitalrust_view::{DIAGRAM_WIRE_SCHEMA_VERSION, DiagramStateUpdateRequest, DiagramViewState, DiagramViewStateV1, ViewId};

/// Keeping the model diagram's view state saved (ADR-023): read once, then every view edit saved
/// with the version it was read at. One job is in flight at a time.
#[derive(Clone, Debug, Default)]
pub struct Saving {
    /// The saved version once read; `None` before, or when this client cannot save.
    pub version: Option<String>,
    /// What is saved, as far as this client knows.
    pub saved: Option<DiagramViewState>,
    /// A read or a save is in flight.
    pub pending: bool,
    /// What the save in flight saves.
    pub sending: Option<DiagramViewState>,
    pub requested: bool,
    /// App time of the last save sent, so a drag saves a few times, not every frame.
    pub sent_at: Option<f64>,
    /// Saving stopped: no store, or the store refused.
    pub off: bool,
}

/// Seconds between two saves while the view keeps changing.
const SAVE_EVERY: f64 = 0.3;

/// The model diagram's IRI: `urn:digitalrust:<component>:diagram:model`.
pub fn view_iri(desc: &AppDescription) -> Option<ViewId> {
    ViewId::new(format!("urn:digitalrust:{}:diagram:model", desc.component)).ok()
}

/// Takes diagram answers and saves what changed. Says whether the drawing changed, and when to
/// look again for a save held back by [`SAVE_EVERY`].
pub fn keep_saved(s: &mut Ui) -> (bool, Option<f64>) {
    let Some(view) = view_iri(s.desc()) else { return (false, None) };
    let component = s.desc().component;
    let mut changed = false;
    for answer in s.app.diagram_answers() {
        match answer {
            DiagramAnswer::Read(Ok(read)) => match DiagramViewState::try_from(&read.state) {
                Ok(state) => {
                    let d = &mut s.diagram;
                    (d.moves.0, d.collapsed, d.hidden) = Default::default();
                    d.load_view_state(&state, &view, component);
                    s.diagram_saving.saved = d.view_state(&view, component).ok();
                    s.diagram_saving.version = Some(read.version);
                    s.diagram_saving.pending = false;
                    changed = true;
                }
                Err(e) => stop(s, format!("The saved diagram could not be read: {e}.")),
            },
            DiagramAnswer::Read(Err(e)) => stop(s, format!("The diagram is not saved: {}.", said(&e))),
            DiagramAnswer::Updated(Ok(done)) => {
                let saving = &mut s.diagram_saving;
                saving.version = Some(done.version);
                saving.saved = saving.sending.take();
                saving.pending = false;
            }
            DiagramAnswer::Updated(Err(DiagramCallError::Conflict { .. })) => {
                // Someone else saved first: theirs is shown, and this client goes on from it.
                s.diagram_saving.sending = None;
                s.diagram.notice = Some("The diagram was changed elsewhere; showing the saved one.".into());
                s.app.send_diagram(DiagramJob::Read(view.to_string()));
            }
            DiagramAnswer::Updated(Err(e)) => stop(s, format!("The diagram could not be saved: {}.", said(&e))),
        }
    }
    let saving = &s.diagram_saving;
    if saving.off || saving.pending {
        return (changed, None);
    }
    if !saving.requested {
        s.diagram_saving.requested = true;
        s.diagram_saving.pending = true;
        s.app.send_diagram(DiagramJob::Read(view.to_string()));
        return (changed, None);
    }
    let (Some(version), Ok(now)) = (saving.version.clone(), s.diagram.view_state(&view, component)) else { return (changed, None) };
    if saving.saved.as_ref() == Some(&now) {
        return (changed, None);
    }
    if let Some(next) = saving.sent_at.map(|at| at + SAVE_EVERY).filter(|&next| s.app.now < next) {
        return (changed, Some(next));
    }
    let request = DiagramStateUpdateRequest { schema_version: DIAGRAM_WIRE_SCHEMA_VERSION.into(), iri: view.to_string(), expected_version: version, state: DiagramViewStateV1::from(&now) };
    s.diagram_saving.sending = Some(now);
    s.diagram_saving.pending = true;
    s.diagram_saving.sent_at = Some(s.app.now);
    s.app.send_diagram(DiagramJob::Update(request));
    (changed, None)
}

fn stop(s: &mut Ui, notice: String) {
    s.diagram_saving.off = true;
    s.diagram_saving.pending = false;
    s.diagram_saving.sending = None;
    s.diagram.notice = Some(notice);
}

fn said(e: &DiagramCallError) -> String {
    match e {
        DiagramCallError::Unreachable => "the server is out of reach".into(),
        DiagramCallError::NotAllowed => "not allowed".into(),
        DiagramCallError::Conflict { .. } => "it was changed elsewhere".into(),
        DiagramCallError::Refused(why) => why.clone(),
    }
}

