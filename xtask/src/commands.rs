//! Quality-gate commands, one module per family.

mod cargo_gates;

pub use self::cargo_gates::{clippy, doc, fmt, test};
