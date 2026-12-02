//! Events: the five things a receiver learns about one, and the types a component declares (Aphrodites 2.9, 2.10).

use crate::concept::{Fields, Value};
use crate::entity::ValueType;
use crate::id::Id;
use std::time::{SystemTime, UNIX_EPOCH};

/// The five things a receiver learns about an event (2.9). Data is plain values, and should stay
/// small: one Reticulum packet carries about 290 bytes, so no envelope is added here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Unique per source; a repeat carries the same source and ID (2.10).
    pub id: Id,
    pub source: String,
    pub ty: String,
    /// Milliseconds since the Unix epoch, UTC.
    pub time: i64,
    pub data: Fields,
}

impl Event {
    /// A new event with a fresh ID and the current time.
    pub fn new(source: impl Into<String>, ty: impl Into<String>, data: Fields) -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        Self {
            id: Id::generate(),
            source: source.into(),
            ty: ty.into(),
            time,
            data,
        }
    }
}

/// An event type a component declares, with its data fields, for the AsyncAPI description (2.10).
#[derive(Clone, Copy, Debug)]
pub struct EventType {
    pub name: &'static str,
    pub data: &'static [(&'static str, ValueType)],
}

impl EventType {
    /// Checks one publication against the same required fields that appear in AsyncAPI.
    pub fn accepts(&self, event: &Event) -> bool {
        !event.source.is_empty()
            && self.name == event.ty
            && self.data.len() == event.data.len()
            && self.data.iter().all(|(field, ty)| {
                matches!(
                    (ty, event.data.get(*field)),
                    (ValueType::Text, Some(Value::Text(_)))
                        | (ValueType::Integer, Some(Value::Int(_)))
                )
            })
    }
}
