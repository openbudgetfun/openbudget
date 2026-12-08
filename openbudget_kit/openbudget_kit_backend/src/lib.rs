//! Services the Kit web binary mounts beside the app: the read-only intake
//! reader, the invoice mail route, the MCP server for outside AI apps and
//! privacy mode's relay.

#![forbid(unsafe_code)]

mod mail;
pub mod mcp;
mod private_ai;
mod reader;

pub use mail::INVOICE_MAIL_PATH;
pub use mail::InvoiceMail;
pub use mail::MailStartupError;

pub use private_ai::PrivateAiRelay;
pub use private_ai::PrivateAiStartupError;

pub use reader::DOCUMENT_WORKER_ARGUMENT;
pub use reader::Reader;
pub use reader::StartupError;
pub use reader::run_document_worker;
