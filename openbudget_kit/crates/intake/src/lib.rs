//! Read-only financial document extraction and budget suggestions.

pub mod account;
pub mod account_eval;
mod schema;
pub mod score;
pub mod sentence;
pub mod shorthand;

pub use account::AccountProduct;
pub use account::ChargeKind;
pub use account::Terms;
pub use schema::*;
