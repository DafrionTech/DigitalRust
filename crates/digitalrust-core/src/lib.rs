//! Portable DigitalRust contracts. Plain Rust values and typed errors only:
//! no async runtime, database, transport or foreign-language binding (spec §4, boundary rule 1).

pub mod action_key;
pub mod clock;
pub mod concept;
pub mod entity;
pub mod event;
pub mod graph;
pub mod id;
pub mod manifest;
pub mod operation;
pub mod rule;
pub mod sync_rule;
pub mod validation;
