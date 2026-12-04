//! Read-only intake service mounted by the Kit web binary.

#![forbid(unsafe_code)]

mod reader;

#[cfg(feature = "live-eval")]
pub use reader::eval;
pub use reader::DOCUMENT_WORKER_ARGUMENT;
pub use reader::Reader;
pub use reader::StartupError;
pub use reader::run_document_worker;
