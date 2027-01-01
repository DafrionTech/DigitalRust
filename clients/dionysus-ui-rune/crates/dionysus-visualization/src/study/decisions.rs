//! The cards of the decisions sheet: 02 Emergence, 03 Self-organisation, 07 Adaptation, 14
//! Distributed control.

use super::card::Sheet;
use super::*;

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(_k: &mut Sheet, _s: &Study, _t: &Treatment, _f: &Focus) -> Result<bool, String> {
    Ok(false)
}
