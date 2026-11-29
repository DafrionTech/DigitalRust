//! Opaque identifiers, stable from construction (Aphrodites 1.1, 3.5).

use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// An entity's identifier. Opaque text, kept exactly as given, leading zeros included.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(String);

impl Id {
    pub fn from_text(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// A fresh identifier, assigned when an entity is constructed and before it is stored: a
    /// UUIDv7 (RFC 9562), so identifiers from different machines do not collide (2.10).
    pub fn generate() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        static KEYS: OnceLock<RandomState> = OnceLock::new();
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        // std seeds RandomState from the operating system's randomness; hashing a counter with it
        // gives 64 unpredictable bits per call without a dependency.
        let keys = KEYS.get_or_init(RandomState::new);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let b = keys.hash_one(n);
        // RFC 9562 method 3: the 12 bits after the time count up within a millisecond, so IDs
        // from this process sort in the order they were made, as the old counter did.
        static LAST: Mutex<u64> = Mutex::new(0);
        let stamp = {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            *last = (ms << 12).max(*last + 1);
            *last
        };
        let high = ((stamp >> 12) << 16) | 0x7000 | (stamp & 0x0fff);
        let low = (b & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
        Self(format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            high >> 32,
            (high >> 16) & 0xffff,
            high & 0xffff,
            low >> 48,
            low & 0xffff_ffff_ffff
        ))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Id;

    #[test]
    fn generated_ids_differ_and_given_ids_keep_leading_zeros() {
        assert_ne!(Id::generate(), Id::generate());
        let made: Vec<Id> = (0..10_000).map(|_| Id::generate()).collect();
        assert!(
            made.windows(2).all(|w| w[0] < w[1]),
            "made in order, sorted in order"
        );
        let id = Id::generate();
        let b = id.as_str().as_bytes();
        assert_eq!(
            (b.len(), b[8], b[13], b[14], b[18], b[23]),
            (36, b'-', b'-', b'7', b'-', b'-')
        );
        assert!(
            matches!(b[19], b'8' | b'9' | b'a' | b'b'),
            "RFC 9562 variant"
        );
        assert_eq!(Id::from_text("00042").as_str(), "00042");
    }
}
