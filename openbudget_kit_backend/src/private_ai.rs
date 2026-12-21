//! Privacy mode: the Private plan's sealed conversation with the Money
//! guide through an attested enclave.
//!
//! - [`relay`]: `POST /private-ai/v1/chat/completions` and
//!   `/v1/audio/transcriptions` forward EHBP-sealed bodies to a Tinfoil
//!   enclave and meter them against the guide's usage ledger;
//!   `GET /private-ai/attestation` passes the provider's attestation bundle
//!   through for the device to verify.
//! - [`service`]: `privateAi.status`, `setEnabled`, `guide` and `runTool`.
//!
//! The trust model: the device verifies the enclave's attestation (hardware
//! report and published code) and seals each request to the enclave's key.
//! The relay sees who asks, the model, the size and the reported cost, adds
//! the provider key the device never holds, and passes sealed bytes it
//! cannot open. Tools run here, from the ledger, as they do for the app.
//!
//! Settings, optional; without them every route and method fails closed:
//!
//! - `TINFOIL_API_KEY`: the enclave provider key.

pub mod config;
pub mod metrics;
pub mod relay;
pub mod service;
pub mod transport;

pub use relay::PrivateAiRelay;

#[cfg(test)]
mod tests;
