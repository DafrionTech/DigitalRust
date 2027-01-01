//! Galileo draws offline map packs inside Rune (ADR-037).

mod colours;
mod ground;
mod style;
mod tiles;

pub use colours::Colours;
pub use ground::{Cover, MAP_SLOT, MapCompositor, cover};
pub use tiles::damaged;
#[cfg(test)]
#[path = "../../../tests/common/tiny_pack.rs"]
mod tiny_pack;
