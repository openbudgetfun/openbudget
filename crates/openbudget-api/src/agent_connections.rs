//! Connecting outside AI apps (Claude, ChatGPT, Gemini and others) to an
//! OpenBudget account over MCP.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// How much a connected AI app may do. Each level includes the ones before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentAccessLevel {
	/// Read budgets, accounts, transactions and reports.
	Read,
	/// Also suggest changes that wait for the person to apply them.
	Propose,
	/// Also change data directly.
	Write,
}

/// What the connect screen shows before the person approves an app.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOAuthConsent {
	/// The app's own name for itself. Untrusted: show it with the host.
	pub client_name: String,
	/// Where the browser goes back to, such as `claude.ai`.
	pub redirect_host: String,
	/// True when the app only returns to this computer.
	pub loopback_only: bool,
	pub suggested_level: AgentAccessLevel,
	pub expires_at: String,
}

/// Where to send the browser after the person decides.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOAuthDecision {
	pub redirect_url: String,
}

/// One connected AI app.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConnection {
	pub id: String,
	/// `oauth` for apps that signed in, `token` for personal access tokens.
	pub kind: String,
	pub name: String,
	pub access_level: AgentAccessLevel,
	/// When the person let the app in, or made the token.
	#[serde(default)]
	pub created_at: Option<String>,
	/// When the app last asked for something, to the minute; `None` until its
	/// first call.
	#[serde(default)]
	pub last_used_at: Option<String>,
	#[serde(default)]
	pub revoked_at: Option<String>,
}

impl Client {
	/// Reads a pending connection request by the handle in the connect link.
	pub async fn agent_oauth_request(
		&self,
		token: &str,
		handle: &str,
	) -> Result<AgentOAuthConsent, Error> {
		self.call(
			"agentOAuth",
			"describeRequest",
			&serde_json::json!({"handle": handle}),
			Some(token),
		)
		.await
	}

	/// Connects the app at `level` and returns where to send the browser.
	pub async fn agent_oauth_approve(
		&self,
		token: &str,
		handle: &str,
		level: AgentAccessLevel,
	) -> Result<AgentOAuthDecision, Error> {
		self.call(
			"agentOAuth",
			"approveRequest",
			&serde_json::json!({"handle": handle, "accessLevel": level}),
			Some(token),
		)
		.await
	}

	/// Refuses the app and returns where to send the browser.
	pub async fn agent_oauth_deny(
		&self,
		token: &str,
		handle: &str,
	) -> Result<AgentOAuthDecision, Error> {
		self.call(
			"agentOAuth",
			"denyRequest",
			&serde_json::json!({"handle": handle}),
			Some(token),
		)
		.await
	}

	/// Every connected AI app, newest first.
	pub async fn agent_connections(&self, token: &str) -> Result<Vec<AgentConnection>, Error> {
		self.call(
			"agentOAuth",
			"listConnections",
			&serde_json::json!({}),
			Some(token),
		)
		.await
	}

	/// Disconnects one app. `kind` is as listed: `oauth` or `token`.
	pub async fn agent_disconnect(&self, token: &str, kind: &str, id: &str) -> Result<(), Error> {
		self.request(
			"agentOAuth",
			"disconnect",
			&serde_json::json!({"kind": kind, "id": id}),
			Some(token),
		)
		.await?;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::AgentAccessLevel;
	use super::AgentConnection;
	use super::AgentOAuthConsent;

	#[test]
	fn consent_reads_the_server_shape() {
		let consent: AgentOAuthConsent = serde_json::from_value(serde_json::json!({
			"clientName": "Claude",
			"redirectHost": "claude.ai",
			"loopbackOnly": false,
			"requestedLevel": "propose",
			"suggestedLevel": "write",
			"expiresAt": "2026-12-04T12:15:00.000Z"
		}))
		.unwrap();
		assert_eq!(consent.client_name, "Claude");
		assert_eq!(consent.suggested_level, AgentAccessLevel::Write);
	}

	#[test]
	fn levels_go_over_the_wire_by_name() {
		assert_eq!(
			serde_json::to_value(AgentAccessLevel::Propose).unwrap(),
			serde_json::json!("propose")
		);
	}

	#[test]
	fn connections_allow_missing_dates() {
		let connection: AgentConnection = serde_json::from_value(serde_json::json!({
			"id": "0193a000-0000-7000-8000-000000000001",
			"kind": "oauth",
			"name": "ChatGPT",
			"accessLevel": "read",
			"createdAt": "2026-12-04T12:00:00.000Z"
		}))
		.unwrap();
		assert_eq!(connection.last_used_at, None);
		assert_eq!(connection.revoked_at, None);
	}
}
