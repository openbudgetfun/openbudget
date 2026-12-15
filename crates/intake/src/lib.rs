//! Read-only financial document extraction and budget suggestions.

mod schema;
#[cfg(any(test, feature = "live-eval"))]
pub mod score;
pub mod sentence;
#[cfg(any(test, feature = "backend"))]
pub mod shorthand;

pub use schema::*;
