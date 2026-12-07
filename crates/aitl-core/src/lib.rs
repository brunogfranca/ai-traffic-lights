//! Pure core of AI Traffic Lights. Time enters only as `now_ms`; no I/O.

mod light;
mod types;

pub use light::*;

pub use types::*;
