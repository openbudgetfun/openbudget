//! Tests ported from the earlier server's `private_ai_test` and
//! `private_ai_rules_test`, under their old group names, and the relay's
//! security properties. The enclave is a scripted fake; only the transport
//! tests open connections, to a listener on this machine.

mod attestation;
mod fake;
// These need the disposable PostgreSQL that `recovery/rehearse.py` starts.
#[cfg(feature = "history-rehearsal")]
mod postgres;
mod relay;
mod service;
mod transport;
