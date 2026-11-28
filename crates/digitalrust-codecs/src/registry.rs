//! Serialization component: picks the codec by media type; unknown formats are refused (supports Aphrodites 1.13).

use digitalrust_core::operation::Invalid;
use digitalrust_core::operation::{Ending, Input};

/// Turns a request body into operation input, and an ending into an answer body.
pub trait Codec: Send + Sync {
    fn media_type(&self) -> &'static str;
    /// The message says what does not fit; it never repeats the body.
    fn decode(&self, body: &[u8]) -> Result<Input, Invalid>;
    fn encode(&self, ending: &Ending) -> Vec<u8>;
}

#[derive(Default)]
pub struct CodecRegistry {
    codecs: Vec<Box<dyn Codec>>,
}

impl CodecRegistry {
    pub fn with(mut self, codec: impl Codec + 'static) -> Self {
        self.codecs.push(Box::new(codec));
        self
    }

    /// The codec for a `Content-Type` value; parameters such as `charset` are ignored.
    pub fn find(&self, content_type: &str) -> Option<&dyn Codec> {
        let media_type = content_type.split(';').next().unwrap_or("").trim();
        self.codecs
            .iter()
            .find(|c| c.media_type().eq_ignore_ascii_case(media_type))
            .map(|c| c.as_ref())
    }

    /// The first codec registered, for answers to requests whose format is unknown.
    pub fn fallback(&self) -> Option<&dyn Codec> {
        self.codecs.first().map(|c| c.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::JsonCodec;

    #[test]
    fn finds_by_media_type_and_refuses_unknown_ones() {
        let registry = CodecRegistry::default().with(JsonCodec);
        assert!(registry.find("application/json; charset=utf-8").is_some());
        assert!(registry.find("Application/JSON").is_some());
        assert!(registry.find("application/xml").is_none());
        assert!(registry.find("").is_none());
    }
}
