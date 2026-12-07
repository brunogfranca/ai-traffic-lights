//! Pure core of AI Traffic Lights. Time enters only as `now_ms`; no I/O.

mod core;
mod light;
mod types;

pub use crate::core::Core;
pub use light::*;

pub use types::*;
