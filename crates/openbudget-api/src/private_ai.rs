//! Privacy mode: the Money guide runs on the device and talks to an
//! attested enclave through OpenBudget's relay, which cannot read it.

use serde::Deserialize;

use crate::Client;
use crate::Error;

/// Whether privacy mode can be offered, is paid for and is on.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateAiStatus {
	/// The server has an enclave provider configured.
	pub available: bool,
	/// The person's plan includes privacy mode.
	pub entitled: bool,
	/// The person turned privacy mode on.
	pub enabled: bool,
	/// The chat model the app asks for by default. Empty from a server
	/// that does not say.
	#[serde(default)]
	pub default_model: String,
	/// Chat models the relay forwards.
	pub models: Vec<String>,
	/// The speech-to-text model for spoken notes.
	#[serde(default)]
	pub transcription_model: String,
	/// The most output tokens one request may ask for.
	pub max_output_tokens: i32,
	/// Path of the relay on the web server, such as `/private-ai`.
	pub relay_path: String,
	/// The provider's domain, for display. The device does not check the
	/// enclave against it: the bridge verifies the enclave named in the
	/// attestation bundle, and the relay forwards only to that enclave.
	#[serde(default)]
	pub enclave_host: String,
}

/// What the device needs to run the guide itself.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateGuide {
	/// The system messages, a JSON array of chat messages.
	pub system_messages_json: String,
	/// The function tools, a JSON array in the chat completions format.
	pub tools_json: String,
	/// Whether the caller's role lets the guide propose changes.
	pub can_propose: bool,
	/// The chat model to ask for unless the person picked another.
	pub model: String,
}

impl PrivateAiStatus {
	/// The relay's base URL for the enclave client, `<origin><relayPath>/v1/`,
	/// and its attestation bundle URL, `<origin><relayPath>`. The relay lives
	/// on the web server, whose origin the app already knows.
	pub fn relay_urls(&self, web_origin: &str) -> (String, String) {
		let origin = web_origin.trim_end_matches('/');
		let path = self.relay_path.trim_end_matches('/');
		(format!("{origin}{path}/v1/"), format!("{origin}{path}"))
	}
}

impl Client {
	/// Whether privacy mode is available, paid for and on.
	pub async fn private_ai_status(&self, token: &str) -> Result<PrivateAiStatus, Error> {
		self.call("privateAi", "status", &serde_json::json!({}), Some(token))
			.await
	}

	/// Turns privacy mode on or off. Turning it on needs the Private plan.
	pub async fn set_private_ai(
		&self,
		token: &str,
		enabled: bool,
	) -> Result<PrivateAiStatus, Error> {
		self.call(
			"privateAi",
			"setEnabled",
			&serde_json::json!({"enabled": enabled}),
			Some(token),
		)
		.await
	}

	/// The guide's rules, brief and tools for one budget.
	pub async fn private_guide(&self, token: &str, entity_id: &str) -> Result<PrivateGuide, Error> {
		self.call(
			"privateAi",
			"guide",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Runs one tool the enclave's model asked for and returns its JSON
	/// result, to send back in the next sealed request.
	pub async fn private_run_tool(
		&self,
		token: &str,
		entity_id: &str,
		name: &str,
		arguments_json: &str,
	) -> Result<String, Error> {
		self.call(
			"privateAi",
			"runTool",
			&serde_json::json!({
				"entityId": entity_id,
				"name": name,
				"argumentsJson": arguments_json,
			}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::PrivateAiStatus;
	use super::PrivateGuide;

	fn status() -> PrivateAiStatus {
		serde_json::from_value(serde_json::json!({
			"available": true,
			"entitled": false,
			"enabled": false,
			"defaultModel": "deepseek-v4-1-flash",
			"models": ["deepseek-v4-1-flash", "gpt-oss-120b"],
			"transcriptionModel": "whisper-large-v3-turbo",
			"maxOutputTokens": 8192,
			"relayPath": "/private-ai",
			"enclaveHost": "tinfoil.sh"
		}))
		.unwrap()
	}

	#[test]
	fn status_reads_the_server_shape() {
		let status = status();
		assert!(status.available);
		assert_eq!(status.models.len(), 2);
		assert_eq!(status.default_model, "deepseek-v4-1-flash");
		assert_eq!(status.transcription_model, "whisper-large-v3-turbo");
		assert_eq!(status.enclave_host, "tinfoil.sh");
	}

	#[test]
	fn a_status_without_the_model_and_host_names_still_reads() {
		let status: PrivateAiStatus = serde_json::from_value(serde_json::json!({
			"available": false, "entitled": false, "enabled": false, "models": [],
			"maxOutputTokens": 0, "relayPath": "/private-ai"
		}))
		.unwrap();
		assert!(!status.available);
		assert_eq!(status.enclave_host, "");
	}

	#[test]
	fn guide_reads_the_server_shape() {
		let guide: PrivateGuide = serde_json::from_value(serde_json::json!({
			"systemMessagesJson": "[]",
			"toolsJson": "[]",
			"canPropose": false,
			"model": "deepseek-v4-1-flash"
		}))
		.unwrap();
		assert_eq!(guide.model, "deepseek-v4-1-flash");
		assert!(!guide.can_propose);
	}

	#[test]
	fn relay_urls_join_the_origin_and_path() {
		let (base, attestation) = status().relay_urls("https://app.openbudget.app/");
		assert_eq!(base, "https://app.openbudget.app/private-ai/v1/");
		assert_eq!(attestation, "https://app.openbudget.app/private-ai");
	}
}
