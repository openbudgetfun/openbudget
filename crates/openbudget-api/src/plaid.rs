//! Bank connection metadata. Access credentials and sync cursors stay on the server.
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaidConnection {
	pub id: String,
	pub entity_id: String,
	pub plaid_item_id: String,
	pub plaid_institution_id: Option<String>,
	pub institution_name: Option<String>,
	pub sync_status: String,
	/// Rows skipped during this import. Absent on connection listings.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub skipped_rows: Option<u32>,
	pub last_synced_at: Option<String>,
	pub last_sync_error: Option<String>,
	pub created_at: String,
	pub updated_at: String,
}

/// Keep the opaque continuation in the originating tab, out of redirect URLs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedLink {
	pub hosted_link_url: String,
	pub continuation: String,
}

impl Client {
	pub async fn plaid_configured(&self, token: &str, entity_id: &str) -> Result<bool, Error> {
		self.call(
			"plaid",
			"configured",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	/// Whether bank linking covers `country_code`, asked before a budget
	/// exists, as budget setup does.
	pub async fn plaid_configured_for_country(
		&self,
		token: &str,
		country_code: &str,
	) -> Result<bool, Error> {
		self.call(
			"plaid",
			"configured",
			&json!({"countryCode":country_code}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_create_link_token(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<HostedLink, Error> {
		self.call(
			"plaid",
			"createLinkToken",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	/// A Hosted Link that comes back to budget setup's money step rather
	/// than the budget's Accounts page.
	pub async fn plaid_create_setup_link_token(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<HostedLink, Error> {
		self.call(
			"plaid",
			"createLinkToken",
			&json!({"entityId":entity_id,"returnTo":"setup"}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_complete_link(
		&self,
		token: &str,
		entity_id: &str,
		continuation: &str,
	) -> Result<PlaidConnection, Error> {
		self.call(
			"plaid",
			"completeLink",
			&json!({"entityId":entity_id,"continuation":continuation}),
			Some(token),
		)
		.await
	}
	/// As [`Client::plaid_complete_link`], for an account the person already
	/// has. The one bank account that suits it updates it, and the others
	/// wait in [`Client::bank_feeds`] for the person to choose.
	pub async fn plaid_complete_link_to(
		&self,
		token: &str,
		entity_id: &str,
		continuation: &str,
		account_id: &str,
	) -> Result<PlaidConnection, Error> {
		self.call(
			"plaid",
			"completeLink",
			&json!({"entityId":entity_id,"continuation":continuation,"accountId":account_id}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_exchange_public_token(
		&self,
		token: &str,
		entity_id: &str,
		public_token: &str,
	) -> Result<PlaidConnection, Error> {
		self.call(
			"plaid",
			"exchangePublicToken",
			&json!({"entityId":entity_id,"publicToken":public_token}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_list_connections(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<PlaidConnection>, Error> {
		self.call(
			"plaid",
			"listConnections",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_sync_connection(
		&self,
		token: &str,
		connection_id: &str,
	) -> Result<PlaidConnection, Error> {
		self.call(
			"plaid",
			"syncConnection",
			&json!({"connectionId":connection_id}),
			Some(token),
		)
		.await
	}
	pub async fn plaid_remove_connection(
		&self,
		token: &str,
		connection_id: &str,
	) -> Result<(), Error> {
		self.request(
			"plaid",
			"removeConnection",
			&json!({"connectionId":connection_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}
	pub async fn plaid_import_sandbox_accounts(
		&self,
		token: &str,
		entity_id: &str,
		plaid_institution_id: Option<&str>,
	) -> Result<PlaidConnection, Error> {
		self.call(
			"plaid",
			"importSandboxAccounts",
			&json!({"entityId":entity_id,"plaidInstitutionId":plaid_institution_id}),
			Some(token),
		)
		.await
	}
}
