//! Ported wallet tests. Each file keeps the earlier server's test names as
//! function names, so a reviewer can match them one to one.

mod address;
mod bitcoin;
mod catalog;
mod dispatch;
mod endpoint;
mod lock_order;
mod math;
mod multi_network;
#[cfg(feature = "history-rehearsal")]
mod postgres;
mod preview_rate_window;
mod price_quality;
mod prices;
mod privacy;
mod provider;
mod provider_seam;
mod refresh_cadence;
mod solana;
mod spam;
mod spam_valuation;
mod support;
mod vendor_counter;
mod xrpl;
