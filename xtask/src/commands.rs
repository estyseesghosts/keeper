//! Quality-gate commands, one module per family.

mod cargo_gates;
mod features;
mod style_gate;

pub(crate) use self::cargo_gates::{clippy, deps, doc, fmt, test};
pub(crate) use self::features::features;
pub(crate) use self::style_gate::style;
