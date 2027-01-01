//! The cards of the evidence sheet: 10 Change over time, 12 Unpredictability, 13 Unknowns, 16
//! Multiple scales and levels.

use super::card::Sheet;
use super::*;

/// Draws treatment `t`'s picture; `false`, with nothing drawn, where it has none of its own yet
/// or its data does not fit it.
pub(super) fn draw(_k: &mut Sheet, _s: &Study, _t: &Treatment, _f: &Focus) -> Result<bool, String> {
    Ok(false)
}
