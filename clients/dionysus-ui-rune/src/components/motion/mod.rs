//! Things that move by themselves, after affectUI's motion items.

pub mod grid_background;
pub mod number_ticker;
pub(super) mod run;
pub mod shimmer_loader;
pub mod text_reveal;

pub use grid_background::{Drift, GridBackground, GridState};
pub use number_ticker::{NumberTicker, NumberTickerState};
pub use shimmer_loader::{Block, ShimmerLoader};
pub use text_reveal::{TextReveal, TextRevealState};
