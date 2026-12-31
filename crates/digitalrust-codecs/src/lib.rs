//! Codec registry and codecs. XML, Protobuf and KML wait for a consumer (spec §3, Phase 4).

pub mod deleted;
pub mod digest;
pub mod events;
pub mod evidence;
pub mod json;
pub mod manifest;
pub mod package;
pub mod registry;

pub use json::JsonCodec;
pub use registry::{Codec, CodecRegistry};
