//! Banks reached through a one-time setup token: the SimpleFIN protocol,
//! which SimpleFIN Bridge and Lunch Flow both speak.
//!
//! The person signs up with the provider, pays it directly and pastes its
//! token here. The token is a web address, so the text someone pastes picks
//! the host this server calls. [`address`] is the guard: only hosts named in
//! `SIMPLEFIN_ALLOWED_HOSTS` are ever called, and an unset list turns the
//! feature off.
//!
//! [`client`] speaks to the provider and stores nothing. [`connection`] is
//! what a person has once they pasted a token: it keeps the address, reads it
//! on a schedule, and gives what it finds to `crate::api::bank_feed`.

pub mod accounts;
pub mod address;
mod amount;
pub mod client;
pub(crate) mod connection;
pub mod history;
mod text;

#[cfg(test)]
mod tests;

/// Why a setup token or a sync did not work.
///
/// A status code is the only thing a variant can carry, so no address,
/// credential or provider text can travel in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SimplefinError {
	#[error("Connecting a bank with a setup token is not available on this server.")]
	Off,
	#[error("This server's settings for setup tokens are not valid.")]
	InvalidSetting,
	#[error(
		"This is not a setup token. Copy the whole token from the provider and paste it again."
	)]
	InvalidToken,
	#[error("This bank data provider is not supported on this server.")]
	UnsupportedProvider,
	#[error(
		"This setup token has already been used or has expired. If it was not used here, someone else may have used it: switch it off at the provider, then create a new one."
	)]
	TokenUsed,
	/// The claim went out and no usable answer came back, so the token may be
	/// spent either way.
	#[error(
		"The provider did not finish answering, so this setup token may be used up. If it does not work again, switch it off at the provider, then create a new one."
	)]
	ClaimInterrupted,
	#[error(
		"The provider returned an address that OpenBudget cannot use. This setup token is now used up: switch it off at the provider, then create a new one."
	)]
	RefusedAddress,
	#[error("The provider no longer accepts this connection. Reconnect it with a new setup token.")]
	Reconnect,
	#[error("The subscription with the provider has lapsed. Renew it there to continue.")]
	SubscriptionLapsed,
	#[error("The provider could not be reached. Try again later.")]
	Unreachable,
	#[error("The provider's answer was incomplete, too large or not understood.")]
	Unreadable,
	#[error("The provider answered with an error ({0}). Try again later.")]
	Status(u16),
}
