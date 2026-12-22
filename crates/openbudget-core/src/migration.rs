//! Reads other apps' exports (YNAB, Monarch, Copilot, Xero and more) into one
//! bundle the data import can preview and apply.

mod bundle;
mod files;
mod xero;
mod ynab;
pub use bundle::*;
pub use files::read_files;
pub use ynab::plan_choices;
pub use ynab::read_plan;
