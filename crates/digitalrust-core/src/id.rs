//! Opaque identifiers, stable from construction (Aphrodites 1.1, 3.5).

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// An entity's identifier. Opaque text, kept exactly as given, leading zeros included.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(String);

impl Id {
    pub fn from_text(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// A fresh identifier, assigned when an entity is constructed and before it is stored.
    // shortcut: process start time plus a counter, not a UUID; switch to UUIDv7 when IDs must be unique across machines (Step 2 events).
    pub fn generate() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        static START: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
        let start = START.get_or_init(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        });
        Self(format!(
            "{start:x}-{:x}",
            NEXT.fetch_add(1, Ordering::Relaxed)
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
        assert_eq!(Id::from_text("00042").as_str(), "00042");
    }
}
