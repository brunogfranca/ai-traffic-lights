//! Herdr client: protocol parsing and the session that turns Herdr into core messages.

pub mod protocol;
pub mod session;

#[cfg(unix)]
pub mod unix;
pub mod supervisor;
