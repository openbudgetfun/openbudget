//! Pure Rust domain logic for OpenBudget: envelope budgeting math, spending-cuts
//! analysis ("saved from spending"), tax-planning guardrails, fines & fees
//! schedules, double-entry ledger, invoicing, jurisdiction tax engines (GB, US,
//! DE, NG), life goals / purchase / imagine / what-if forecasting, and bank /
//! YNAB / Xero migration parsers.
//!
//! Zero database, HTTP, or UI dependencies — compiles anywhere and executes in
//! microseconds on integer minor units.

#![forbid(unsafe_code)]

pub mod budgeting;
pub mod guidance;
pub mod invoicing;
pub mod ledger;
pub mod migration;
pub mod notices;
pub mod planning;
pub mod project;
pub mod sorting;
pub mod spending_cuts;
pub mod tax;
pub mod what_if;
