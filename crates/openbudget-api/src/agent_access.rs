//! Personal access tokens for MCP clients, the person's signed-in devices,
//! and which sign-in methods their account has.

use serde::Deserialize;

use crate::AgentAccessLevel;
use crate::Client;
use crate::Error;

/// A personal access token, without its secret.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccessToken {
	pub id: String,
	pub name: String,
	/// The token's first 12 characters, so the person can recognise it.
	pub token_prefix: String,
	pub can_propose: bool,
	#[serde(default)]
	pub can_write: bool,
	pub created_at: String,
	#[serde(default)]
	pub last_used_at: Option<String>,
	#[serde(default)]
	pub revoked_at: Option<String>,
}

/// A new token and its secret, which is shown this once.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccessTokenCreated {
	pub token: String,
	pub view: AgentAccessToken,
}

/// One device the person is signed in on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedInDevice {
	pub id: String,
	/// Whether this is the device making the request.
	pub current: bool,
	#[serde(default)]
	pub browser: Option<String>,
	#[serde(default)]
	pub os: Option<String>,
	#[serde(default)]
	pub last_seen_at: Option<String>,
}

#[derive(Deserialize)]
struct Ended {
	ended: u64,
}

impl Client {
	/// Creates a token at `level`; its secret is returned only here.
	pub async fn agent_token_create(
		&self,
		token: &str,
		name: &str,
		level: AgentAccessLevel,
	) -> Result<AgentAccessTokenCreated, Error> {
		self.call(
			"agentToken",
			"createAccessTokenWithLevel",
			&serde_json::json!({"name": name, "accessLevel": level}),
			Some(token),
		)
		.await
	}

	/// Every token the person owns, newest first.
	pub async fn agent_tokens(&self, token: &str) -> Result<Vec<AgentAccessToken>, Error> {
		self.call("agentToken", "listAccessTokens", &serde_json::json!({}), Some(token))
			.await
	}

	/// Revokes one token. Revoking twice is harmless.
	pub async fn agent_token_revoke(&self, token: &str, id: &str) -> Result<AgentAccessToken, Error> {
		self.call(
			"agentToken",
			"revokeAccessToken",
			&serde_json::json!({"id": id}),
			Some(token),
		)
		.await
	}

	/// The devices the person is signed in on, most recently used first.
	pub async fn signed_in_devices(&self, token: &str) -> Result<Vec<SignedInDevice>, Error> {
		self.call("auth", "listSessions", &serde_json::json!({}), Some(token))
			.await
	}

	/// Signs one device out.
	pub async fn sign_out_device(&self, token: &str, session_id: &str) -> Result<(), Error> {
		self.request(
			"auth",
			"revokeSession",
			&serde_json::json!({"sessionId": session_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}

	/// Signs every other device out and returns how many were.
	pub async fn sign_out_other_devices(&self, token: &str) -> Result<u64, Error> {
		let ended: Ended = self
			.call("auth", "signOutOthers", &serde_json::json!({}), Some(token))
			.await?;
		Ok(ended.ended)
	}

	/// Signs every device out, this one included.
	pub async fn sign_out_everywhere(&self, token: &str) -> Result<u64, Error> {
		let ended: Ended = self
			.call("auth", "signOutEverywhere", &serde_json::json!({}), Some(token))
			.await?;
		Ok(ended.ended)
	}

	/// Whether the person's account can sign in with `provider`: `email`,
	/// `google` or `apple`.
	pub async fn has_sign_in(&self, token: &str, provider: &str) -> Result<bool, Error> {
		let endpoint = match provider {
			"google" => "googleIdp",
			"apple" => "appleIdp",
			_ => "emailIdp",
		};
		self.call(endpoint, "hasAccount", &serde_json::json!({}), Some(token))
			.await
	}
}

#[cfg(test)]
mod tests {
	use super::AgentAccessTokenCreated;
	use super::SignedInDevice;

	#[test]
	fn created_tokens_and_devices_read_the_server_shape() {
		let created: AgentAccessTokenCreated = serde_json::from_value(serde_json::json!({
			"id": "1", "name": "Claude Code", "token": "obk_secret", "tokenPrefix": "obk_secret12",
			"canPropose": true, "canWrite": false, "createdAt": "2026-12-20T00:00:00Z",
			"lastUsedAt": null, "revokedAt": null,
			"view": {
				"id": "1", "name": "Claude Code", "tokenPrefix": "obk_secret12",
				"canPropose": true, "canWrite": false, "createdAt": "2026-12-20T00:00:00Z",
				"lastUsedAt": null, "revokedAt": null
			}
		}))
		.unwrap();
		assert_eq!(created.token, "obk_secret");
		assert_eq!(created.view.name, "Claude Code");
		let device: SignedInDevice = serde_json::from_value(serde_json::json!({
			"id": "s1", "current": true, "browser": "Firefox", "os": "Linux",
			"lastSeenAt": "2026-12-20T00:00:00Z", "kind": "desktop", "ipAddress": "203.0.113.1"
		}))
		.unwrap();
		assert!(device.current);
	}
}
