//! OpenBudget's native LeptosKit backend services:
//! - Full RPC & LKW v1 API (`api`) backed by `openbudget-db`, `openbudget-core`,
//!   `leptoskit_auth`, and `leptoskit_idp`
//! - Native in-process MCP server (`mcp`) for Claude, ChatGPT, Gemini, and Grok
//! - Read-only document intake reader (`reader`)
//! - Branded invoice mail delivery (`mail`)
//! - Privacy mode sealed enclave relay (`private_ai`)
//! - Paid plans and entitlements across billing rails (`billing`)
//! - Linked bank accounts (`plaid`), and a person's own Monzo (`monzo`)
//! - Banks reached through a pasted setup token (`simplefin`)
//! - What people are told outside the app, and what they want to be (`notifications`)
//! - Read-only blockchain wallets (`wallets`)

#![forbid(unsafe_code)]
#![recursion_limit = "256"]

pub mod api;
pub mod background;
pub mod billing;
mod mail;
pub mod mcp;
mod monzo;
pub mod notifications;
pub mod plaid;
mod provider_body;
mod private_ai;
mod reader;
pub mod secret_box;
pub mod simplefin;
pub mod wallets;

pub use api::state::BackendState;

pub use mail::INVOICE_MAIL_PATH;
pub use mail::InvoiceMail;
pub use mail::MailStartupError;

pub use private_ai::PrivateAiRelay;

pub use reader::DOCUMENT_WORKER_ARGUMENT;
pub use reader::Reader;
pub use reader::StartupError;
pub use reader::run_document_worker;
