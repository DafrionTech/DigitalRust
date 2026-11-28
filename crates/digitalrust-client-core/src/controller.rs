//! Gestures, actions and the client controller contract (Dionysus 2.4, 3.1–3.4).

use digitalrust_core::concept::Fields;
use digitalrust_core::entity::Model;
use digitalrust_core::id::Id;
use digitalrust_core::validation::{Refusal, check_value};

/// What a person does in a view. The view does not know what happens next (Dionysus 3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Choose an action, optionally on one entity: open, *Director*, delete.
    Choose {
        action: &'static str,
        entity: Option<Id>,
    },
    /// Send a filled form.
    Submit {
        action: &'static str,
        entity: Option<Id>,
        draft: Fields,
    },
}

/// Raised on a governing controller; the runtime routes it by action key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub controller: &'static str,
    pub name: &'static str,
    pub entity: Option<Id>,
    pub input: Fields,
}

/// A client controller: UI flow and syntactic checks only, never a business rule (Dionysus 3.4).
pub trait Controller {
    fn name(&self) -> &'static str;

    /// Turns a gesture into an action, or refuses input early so nothing is sent (Dionysus 2.4).
    fn raise(&self, gesture: Gesture) -> Result<Action, Refusal>;
}

/// The conventional controller generated for one entity type.
pub struct EntityController {
    pub name: &'static str,
    pub entity_type: &'static str,
    pub model: &'static Model,
}

impl Controller for EntityController {
    fn name(&self) -> &'static str {
        self.name
    }

    fn raise(&self, gesture: Gesture) -> Result<Action, Refusal> {
        let (name, entity, input) = match gesture {
            Gesture::Choose { action, entity } => (action, entity, Fields::new()),
            Gesture::Submit {
                action,
                entity,
                draft,
            } => {
                // Type and declared restrictions only; anything else is the server's to decide.
                for (field, value) in &draft {
                    if let Some(d) = self
                        .model
                        .values(self.entity_type)
                        .find(|d| d.name == field)
                    {
                        check_value(d, value)?;
                    }
                }
                (action, entity, draft)
            }
        };
        Ok(Action {
            controller: self.name,
            name,
            entity,
            input,
        })
    }
}
