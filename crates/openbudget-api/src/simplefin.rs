//! Banks connected with a one-time setup token, which the person gets from a
//! provider that speaks SimpleFIN. The bank accounts it reaches are listed by
//! [`Client::bank_feeds`].
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

/// Whether a setup token can be pasted here, and from which providers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimplefinOffer {
	pub available: bool,
	/// The host names whose tokens are accepted.
	pub hosts: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SimplefinStatus {
	/// Everything the provider has is being fetched for the first time.
	Reading,
	Linked,
	/// The person's subscription with the provider is unpaid. It goes on by
	/// itself once it is paid.
	Lapsed,
	/// The provider no longer lets it in, until the person pastes a new
	/// token.
	Ended,
	/// A status this version does not know.
	#[serde(other)]
	Other,
}

/// What stands in the way of one bank or account. The others go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SimplefinProblemKind {
	/// The person has to sign in to this bank again, at the provider.
	SignIn,
	/// The provider cannot read this bank.
	Bank,
	/// This account could not be read.
	Account,
	/// Some of this account's transactions are missing.
	Incomplete,
	/// The provider no longer lists this account.
	Missing,
	/// It is not in a currency OpenBudget keeps, such as reward points.
	Unsupported,
	/// Something else the provider says, about no bank in particular.
	Provider,
	#[serde(other)]
	Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimplefinProblem {
	pub kind: SimplefinProblemKind,
	/// The bank or account it is about, when that is known.
	pub name: Option<String>,
	/// Often the provider's own words. Plain text, never markdown.
	pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimplefinConnection {
	pub id: String,
	pub entity_id: String,
	/// The provider's host name.
	pub host: String,
	pub status: SimplefinStatus,
	/// Whether the signed-in person connected it. Only they can connect it
	/// again.
	pub mine: bool,
	/// How many transactions it has brought so far.
	pub transactions: i64,
	pub problems: Vec<SimplefinProblem>,
	/// Whether the last update did not get through. It is tried again.
	pub failing: bool,
	/// How many more times the provider may be asked today.
	pub requests_left: i64,
	pub last_synced_at: Option<String>,
	/// When it is next read by itself.
	pub next_sync_at: Option<String>,
	pub created_at: String,
}

impl Client {
	pub async fn simplefin_offer(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<SimplefinOffer, Error> {
		self.call(
			"simplefin",
			"offer",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Spends a setup token and starts reading its banks. `connection_id` is
	/// a connection that takes this token in place of the one it had.
	pub async fn simplefin_connect(
		&self,
		token: &str,
		entity_id: &str,
		setup_token: &str,
		connection_id: Option<&str>,
	) -> Result<SimplefinConnection, Error> {
		self.call(
			"simplefin",
			"connect",
			&json!({"entityId": entity_id, "token": setup_token, "connectionId": connection_id}),
			Some(token),
		)
		.await
	}

	pub async fn simplefin_connections(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<SimplefinConnection>, Error> {
		self.call(
			"simplefin",
			"connections",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Updates from the provider now, and answers once it has.
	pub async fn simplefin_sync(
		&self,
		token: &str,
		connection_id: &str,
	) -> Result<SimplefinConnection, Error> {
		self.call(
			"simplefin",
			"sync",
			&json!({"connectionId": connection_id}),
			Some(token),
		)
		.await
	}

	/// Forgets the address the banks are read at. What was imported stays,
	/// and access at the provider is the person's to switch off there.
	pub async fn simplefin_disconnect(
		&self,
		token: &str,
		connection_id: &str,
	) -> Result<(), Error> {
		self.call(
			"simplefin",
			"disconnect",
			&json!({"connectionId": connection_id}),
			Some(token),
		)
		.await
	}
}
