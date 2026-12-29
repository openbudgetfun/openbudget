//! Monzo, linked through a developer client of the person's own. The bank
//! accounts it shows are listed by [`Client::bank_feeds`].
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

/// Whether this person can link Monzo, and what they need to begin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonzoOffer {
	pub available: bool,
	/// The redirect URL their developer client is made with.
	pub redirect_url: String,
}

/// Where the person signs in to Monzo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonzoSignIn {
	pub connection_id: String,
	/// The page at Monzo. It comes back to [`MonzoOffer::redirect_url`].
	pub url: String,
	pub expires_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MonzoStatus {
	/// The person has not signed in at Monzo yet.
	New,
	/// Monzo waits for them to approve it in the Monzo app.
	Approving,
	/// Every transaction Monzo has is being fetched.
	Reading,
	Linked,
	/// Monzo no longer lets it in, until the person connects again.
	Ended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonzoConnection {
	pub id: String,
	pub entity_id: String,
	pub status: MonzoStatus,
	/// Whether the signed-in person connected it. Only they can sign it in
	/// again.
	pub mine: bool,
	/// How many transactions it has brought so far.
	pub transactions: i64,
	/// Whether Monzo has older transactions that connecting again fetches.
	pub partial: bool,
	/// Whether the last update did not get through. It is tried again.
	pub failing: bool,
	pub last_synced_at: Option<String>,
	pub created_at: String,
}

impl Client {
	pub async fn monzo_offer(&self, token: &str, entity_id: &str) -> Result<MonzoOffer, Error> {
		self.call(
			"monzo",
			"offer",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Keeps the person's developer client and answers where they sign in.
	/// `account_id` is the account they want Monzo to update, and
	/// `connection_id` a connection that takes this client instead of its own.
	pub async fn monzo_start(
		&self,
		token: &str,
		entity_id: &str,
		client_id: &str,
		client_secret: &str,
		account_id: Option<&str>,
		connection_id: Option<&str>,
	) -> Result<MonzoSignIn, Error> {
		self.call(
			"monzo",
			"start",
			&json!({
				"entityId": entity_id, "clientId": client_id, "clientSecret": client_secret, "accountId": account_id,
				"connectionId": connection_id,
			}),
			Some(token),
		)
		.await
	}

	/// Signs a connection in again, with the client it already has.
	pub async fn monzo_reconnect(
		&self,
		token: &str,
		entity_id: &str,
		connection_id: &str,
	) -> Result<MonzoSignIn, Error> {
		self.call(
			"monzo",
			"start",
			&json!({"entityId": entity_id, "connectionId": connection_id}),
			Some(token),
		)
		.await
	}

	/// Finishes a sign-in with what Monzo put in the address it came back to.
	pub async fn monzo_complete(
		&self,
		token: &str,
		state: &str,
		code: &str,
	) -> Result<MonzoConnection, Error> {
		self.call(
			"monzo",
			"complete",
			&json!({"state": state, "code": code}),
			Some(token),
		)
		.await
	}

	pub async fn monzo_connections(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<MonzoConnection>, Error> {
		self.call(
			"monzo",
			"connections",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Updates from Monzo now, and answers once it has.
	pub async fn monzo_sync(
		&self,
		token: &str,
		connection_id: &str,
	) -> Result<MonzoConnection, Error> {
		self.call(
			"monzo",
			"sync",
			&json!({"connectionId": connection_id}),
			Some(token),
		)
		.await
	}

	/// Logs out of Monzo and forgets the client. What it imported stays.
	pub async fn monzo_disconnect(&self, token: &str, connection_id: &str) -> Result<(), Error> {
		self.call(
			"monzo",
			"disconnect",
			&json!({"connectionId": connection_id}),
			Some(token),
		)
		.await
	}
}
