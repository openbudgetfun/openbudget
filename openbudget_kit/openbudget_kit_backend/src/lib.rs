//! Services the Kit web binary mounts beside the app: the read-only intake
//! reader, the invoice mail route and the MCP server for outside AI apps.

#![forbid(unsafe_code)]

mod mail;
pub mod mcp;
mod reader;

pub use mail::INVOICE_MAIL_PATH;
pub use mail::InvoiceMail;
pub use mail::MailStartupError;

pub use reader::DOCUMENT_WORKER_ARGUMENT;
pub use reader::Reader;
pub use reader::StartupError;
pub use reader::run_document_worker;
