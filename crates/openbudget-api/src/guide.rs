//! Money guide turns, usage and the person's own provider settings.
//!
//! The server answers a turn with its whole event list at once; a client
//! that wants a stream replays the list in order.

use serde::Deserialize;

use crate::AgentProposal;
use crate::Client;
use crate::Error;

/// One source the reply cites, as the server resolved it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideCitation {
	pub key: String,
	#[serde(default)]
	pub title: Option<String>,
	#[serde(default)]
	pub url: Option<String>,
	#[serde(default)]
	pub authority: Option<String>,
	#[serde(default)]
	pub verified_on: Option<String>,
	/// `primary`, `secondary` or `inferred`.
	#[serde(default)]
	pub grade: Option<String>,
	/// An announced rule that is not yet law.
	#[serde(default)]
	pub announced: bool,
}

/// One step of a guide turn, in the order the server produced it.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GuideEvent {
	/// The cost of one model call; zero for the person's own provider.
	#[serde(rename_all = "camelCase")]
	Usage { conversation_id: String, cost_micro_usd: i64 },
	/// A tool the model asked for.
	#[serde(rename_all = "camelCase")]
	ToolCall { conversation_id: String, tool_name: String },
	/// A pending change the person can apply or dismiss.
	#[serde(rename_all = "camelCase")]
	Proposal { conversation_id: String, proposal: AgentProposal },
	/// The final reply text.
	#[serde(rename_all = "camelCase")]
	TextDelta {
		conversation_id: String,
		text: String,
		#[serde(default)]
		views_json: Option<String>,
		#[serde(default)]
		citations: Vec<GuideCitation>,
		#[serde(default)]
		touches_tax_or_investment: bool,
	},
	/// The turn finished.
	#[serde(rename_all = "camelCase")]
	Done { conversation_id: String },
}

/// The person's guide usage for the current period.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideUsage {
	/// `zen` for the included provider, `byo` for the person's own.
	pub provider: String,
	pub allowance_micro_usd: i64,
	pub used_micro_usd: i64,
	pub period_end: Option<String>,
	pub conversations_left: Option<i64>,
}

/// The person's own provider. The key itself is never returned.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideProviderSettings {
	pub base_url: String,
	pub model: String,
	pub key_hint: String,
}

impl Client {
	/// Runs one guide turn and returns every event it produced.
	pub async fn guide_chat(
		&self,
		token: &str,
		entity_id: &str,
		conversation_id: Option<&str>,
		message: &str,
	) -> Result<Vec<GuideEvent>, Error> {
		self.call(
			"agent",
			"chat",
			&serde_json::json!({"entityId": entity_id, "conversationId": conversation_id, "message": message}),
			Some(token),
		)
		.await
	}

	/// Deletes one conversation and its messages.
	pub async fn delete_agent_conversation(&self, token: &str, conversation_id: &str) -> Result<(), Error> {
		let _: serde_json::Value = self
			.call(
				"agent",
				"deleteConversation",
				&serde_json::json!({"conversationId": conversation_id}),
				Some(token),
			)
			.await?;
		Ok(())
	}

	/// The person's guide usage for the current period.
	pub async fn guide_usage(&self, token: &str) -> Result<GuideUsage, Error> {
		self.call("agent", "getUsage", &serde_json::json!({}), Some(token)).await
	}

	/// The person's own provider, if one is saved.
	pub async fn guide_provider_settings(&self, token: &str) -> Result<Option<GuideProviderSettings>, Error> {
		self.call("agent", "getProviderSettings", &serde_json::json!({}), Some(token)).await
	}

	/// Saves the person's own provider. The server seals the key.
	pub async fn save_guide_provider_settings(
		&self,
		token: &str,
		base_url: &str,
		model: &str,
		api_key: &str,
	) -> Result<GuideProviderSettings, Error> {
		self.call(
			"agent",
			"saveProviderSettings",
			&serde_json::json!({"baseUrl": base_url, "model": model, "apiKey": api_key}),
			Some(token),
		)
		.await
	}

	/// Removes the person's own provider and its sealed key.
	pub async fn clear_guide_provider_settings(&self, token: &str) -> Result<(), Error> {
		let _: serde_json::Value = self
			.call("agent", "clearProviderSettings", &serde_json::json!({}), Some(token))
			.await?;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn events_decode_in_order() {
		let raw = serde_json::json!([
			{"kind": "usage", "conversationId": "c", "costMicroUsd": 423},
			{"kind": "toolCall", "conversationId": "c", "toolName": "list_envelopes"},
			{"kind": "textDelta", "conversationId": "c", "text": "Hi", "viewsJson": null, "citations": [{"key": "report-2026"}], "touchesTaxOrInvestment": true},
			{"kind": "done", "conversationId": "c"},
		]);
		let events: Vec<GuideEvent> = serde_json::from_value(raw).unwrap();
		assert!(matches!(events[0], GuideEvent::Usage { cost_micro_usd: 423, .. }));
		assert!(matches!(&events[1], GuideEvent::ToolCall { tool_name, .. } if tool_name == "list_envelopes"));
		assert!(matches!(&events[2], GuideEvent::TextDelta { citations, touches_tax_or_investment: true, .. } if citations.len() == 1));
		assert!(matches!(events[3], GuideEvent::Done { .. }));
	}

	#[test]
	fn usage_decodes_both_providers() {
		let zen: GuideUsage = serde_json::from_value(serde_json::json!({
			"provider": "zen", "allowanceMicroUsd": 5_000_000, "usedMicroUsd": 423,
			"periodEnd": "2026-12-31T00:00:00+00:00", "conversationsLeft": 12,
		}))
		.unwrap();
		assert_eq!(zen.conversations_left, Some(12));
		let byo: GuideUsage = serde_json::from_value(serde_json::json!({
			"provider": "byo", "allowanceMicroUsd": 0, "usedMicroUsd": 0, "periodEnd": null, "conversationsLeft": null,
		}))
		.unwrap();
		assert_eq!(byo.provider, "byo");
	}
}
