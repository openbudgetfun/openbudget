//! Services the Kit web binary mounts: the read-only intake reader and the
//! invoice mail route.

#![forbid(unsafe_code)]

mod mail;
mod reader;

pub use mail::INVOICE_MAIL_PATH;
pub use mail::InvoiceMail;
pub use mail::MailStartupError;

pub use reader::DOCUMENT_WORKER_ARGUMENT;
pub use reader::Reader;
pub use reader::StartupError;
pub use reader::run_document_worker;
