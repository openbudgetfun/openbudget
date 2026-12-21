//! Money guide turns, usage and the person's own provider settings.
//!
//! The server answers a turn with its whole event list at once; a client
//! that wants a stream replays the list in order.

use serde::Deserialize;

use crate::AgentProposal;
use crate::Client;
use crate::Error;

/// One source the reply cites, as the server resolved it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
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

impl GuideCitation {
	/// The sources a stored message keeps in its `citationsJson`. A message
	/// stored without citations has none.
	///
	/// # Errors
	///
	/// `Error::InvalidPayload` when the JSON is not a list of citations.
	pub fn list_from_json(raw: Option<&str>) -> Result<Vec<Self>, Error> {
		match raw.map(str::trim) {
			None | Some("") => Ok(Vec::new()),
			Some(raw) => serde_json::from_str(raw).map_err(|_| Error::InvalidPayload),
		}
	}
}

/// Why the guide refused a request or could not finish one, read from the
/// error class and the server's fixed wording. The app explains each in its
/// own words; the server's text is never shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideProblem {
	/// The included usage for this period is spent.
	AllowanceExhausted,
	/// OpenBudget's own provider is not available on the server. Nothing was
	/// sent or stored.
	ProviderUnavailable,
	/// The server cannot seal or read provider keys at all.
	KeyStorageUnavailable,
	/// The person's own provider cannot be used as saved: its key cannot be
	/// read, or its host does not resolve to a public address.
	OwnProviderUnusable,
	/// The provider answered with an error or with nothing usable. The
	/// question was stored before the provider was called.
	ProviderFailed,
	/// The turn ended without a reply.
	TurnIncomplete,
	/// The message was empty.
	MessageEmpty,
	/// The message was longer than one turn takes.
	MessageTooLong,
	/// The conversation is too long to continue.
	ConversationTooLong,
	/// Privacy mode is on, so the standard guide refuses.
	PrivacyModeOn,
	/// The base URL is not an HTTPS URL without credentials.
	BaseUrlInvalid,
	/// The base URL names an internal host.
	BaseUrlNotPublic,
	/// No model name.
	ModelMissing,
	/// No API key.
	KeyMissing,
	/// The proposal was already applied or dismissed.
	ProposalResolved,
	/// Another refusal of this class, with wording the app does not know.
	Other,
}

/// The problem an `Agent*` error class names.
pub(crate) fn problem(code: &str, message: Option<&str>) -> GuideProblem {
	match (code, message.unwrap_or_default()) {
		("AgentAllowanceExhaustedException", _) => GuideProblem::AllowanceExhausted,
		("AgentProviderUnavailableException", "agentKeyEncryptionKey is not configured.") => {
			GuideProblem::KeyStorageUnavailable
		}
		(
			"AgentProviderUnavailableException",
			"The saved provider key could not be read."
			| "The agent provider host could not be resolved."
			| "The agent provider host is not a public address.",
		) => GuideProblem::OwnProviderUnusable,
		("AgentProviderUnavailableException", _) => GuideProblem::ProviderUnavailable,
		("AgentProviderException", _) => GuideProblem::ProviderFailed,
		_ => GuideProblem::Other,
	}
}

/// The guide's validation refusals, by the server's fixed wording.
pub(crate) fn validation_problem(message: &str) -> Option<GuideProblem> {
	Some(match message {
		"Message must not be empty." => GuideProblem::MessageEmpty,
		"Message is too long." => GuideProblem::MessageTooLong,
		"This conversation is too long to continue. Start a new one." => GuideProblem::ConversationTooLong,
		"baseUrl must be an HTTPS URL without credentials." => GuideProblem::BaseUrlInvalid,
		"baseUrl must point at a public host." => GuideProblem::BaseUrlNotPublic,
		"model must not be empty." => GuideProblem::ModelMissing,
		"apiKey must not be empty." => GuideProblem::KeyMissing,
		"This proposal has already been resolved." => GuideProblem::ProposalResolved,
		message if message.starts_with("Privacy mode is on") => GuideProblem::PrivacyModeOn,
		_ => return None,
	})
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

	fn refusal(code: &str, message: &str) -> Option<crate::ServerException> {
		let body = serde_json::to_vec(&serde_json::json!({"code": code, "message": message})).unwrap();
		crate::parse_server_exception("agent", Some("application/json"), &body)
	}

	/// Each refusal body exactly as `api/guide/errors.rs`, `provider.rs`,
	/// `egress.rs`, `turn.rs` and `billing/errors.rs` write it.
	#[test]
	fn every_guide_refusal_is_recognised() {
		use crate::ServerException::Guide;
		let cases = [
			("AgentAllowanceExhaustedException", "The included OpenBudget Plus agent usage is used up", Guide(GuideProblem::AllowanceExhausted)),
			("AgentProviderUnavailableException", "The built-in agent provider is not configured.", Guide(GuideProblem::ProviderUnavailable)),
			("AgentProviderUnavailableException", "agentKeyEncryptionKey is not configured.", Guide(GuideProblem::KeyStorageUnavailable)),
			("AgentProviderUnavailableException", "The saved provider key could not be read.", Guide(GuideProblem::OwnProviderUnusable)),
			("AgentProviderUnavailableException", "The agent provider host could not be resolved.", Guide(GuideProblem::OwnProviderUnusable)),
			("AgentProviderUnavailableException", "The agent provider host is not a public address.", Guide(GuideProblem::OwnProviderUnusable)),
			("AgentProviderException", "The assistant returned an empty reply.", Guide(GuideProblem::ProviderFailed)),
			("StateError", "Assistant turn ended before completion.", Guide(GuideProblem::TurnIncomplete)),
			("ValidationException", "Message must not be empty.", Guide(GuideProblem::MessageEmpty)),
			("ValidationException", "Message is too long.", Guide(GuideProblem::MessageTooLong)),
			("ValidationException", "This conversation is too long to continue. Start a new one.", Guide(GuideProblem::ConversationTooLong)),
			("ValidationException", "Privacy mode is on, so the guide runs on your device. Turn privacy mode off to use the standard guide.", Guide(GuideProblem::PrivacyModeOn)),
			("ValidationException", "baseUrl must be an HTTPS URL without credentials.", Guide(GuideProblem::BaseUrlInvalid)),
			("ValidationException", "baseUrl must point at a public host.", Guide(GuideProblem::BaseUrlNotPublic)),
			("ValidationException", "model must not be empty.", Guide(GuideProblem::ModelMissing)),
			("ValidationException", "apiKey must not be empty.", Guide(GuideProblem::KeyMissing)),
			("ValidationException", "This proposal has already been resolved.", Guide(GuideProblem::ProposalResolved)),
			("ValidationException", "Something the app has not seen.", crate::ServerException::Validation),
			("EntitlementRequiredException", "OpenBudget Plus is required", crate::ServerException::EntitlementRequired),
			("NotFoundException", "Conversation not found", crate::ServerException::NotFound),
		];
		for (code, message, expected) in cases {
			assert_eq!(refusal(code, message), Some(expected), "{code}: {message}");
		}
	}

	/// The same class names from another endpoint keep their old meaning, and
	/// a name hidden in a message is never read as a class.
	#[test]
	fn guide_wording_is_read_only_for_the_guide() {
		let body = serde_json::to_vec(&serde_json::json!({"code": "ValidationException", "message": "Message is too long."})).unwrap();
		assert_eq!(
			crate::parse_server_exception("tax", Some("application/json"), &body),
			Some(crate::ServerException::Validation)
		);
		assert_eq!(
			refusal("Exception", "EntitlementRequiredException"),
			Some(crate::ServerException::Other)
		);
	}

	/// A turn's proposal event carries the row as `proposals::json` writes it.
	#[test]
	fn a_proposal_event_decodes_with_the_server_row() {
		let raw = serde_json::json!([
			{"kind": "proposal", "conversationId": "c", "proposal": {
				"id": "p", "userId": "u", "entityId": "e", "conversationId": "c",
				"kind": "moveMoney",
				"payloadJson": "{\"entityId\":\"e\",\"fromEnvelopeId\":\"a\",\"toEnvelopeId\":\"b\",\"amountMinor\":5000,\"month\":202612}",
				"summary": "Move 50.00 GBP", "status": "pending", "rulesVersion": null,
				"createdAt": "2026-12-03T09:00:00+00:00", "resolvedAt": null
			}},
			{"kind": "textDelta", "conversationId": "c", "text": "Done.", "viewsJson": null, "citations": [], "touchesTaxOrInvestment": false},
			{"kind": "done", "conversationId": "c"},
		]);
		let events: Vec<GuideEvent> = serde_json::from_value(raw).unwrap();
		let GuideEvent::Proposal { proposal, .. } = &events[0] else {
			panic!("not a proposal");
		};
		assert_eq!(proposal.id.as_deref(), Some("p"));
		assert!(matches!(proposal.payload(), Ok(crate::AgentProposalPayload::MoveMoney(_))));
	}

	/// Conversations and messages carry their times, as `turn.rs` writes them.
	#[test]
	fn conversations_and_messages_keep_their_times() {
		let conversation: crate::AgentConversation = serde_json::from_value(serde_json::json!({
			"id": "c", "userId": "u", "entityId": "e", "title": "Holiday money",
			"createdAt": "2026-12-01T09:00:00+00:00", "updatedAt": "2026-12-02T09:00:00+00:00"
		}))
		.unwrap();
		assert_eq!(conversation.updated_at.as_deref(), Some("2026-12-02T09:00:00+00:00"));
		let message: crate::AgentMessage = serde_json::from_value(serde_json::json!({
			"id": "m", "conversationId": "c", "role": "assistant", "content": "Hi",
			"viewsJson": null, "citationsJson": "[{\"key\":\"a\",\"title\":\"A\",\"url\":\"https://www.gov.uk/a\",\"authority\":\"gov.uk\",\"verifiedOn\":\"2026-11-02\",\"grade\":\"secondary\",\"announced\":true}]",
			"touchesTaxOrInvestment": true, "createdAt": "2026-12-02T09:00:00+00:00"
		}))
		.unwrap();
		assert_eq!(message.created_at.as_deref(), Some("2026-12-02T09:00:00+00:00"));
		let sources = GuideCitation::list_from_json(message.citations_json.as_deref()).unwrap();
		assert_eq!(sources[0].grade.as_deref(), Some("secondary"));
		assert!(sources[0].announced);
		assert_eq!(sources[0].verified_on.as_deref(), Some("2026-11-02"));
	}

	/// Ported from the earlier app's `assistantSourcesFromJson` tests.
	#[test]
	fn stored_citations_are_a_list_or_nothing() {
		assert!(GuideCitation::list_from_json(None).unwrap().is_empty());
		assert!(GuideCitation::list_from_json(Some("")).unwrap().is_empty());
		assert!(matches!(
			GuideCitation::list_from_json(Some("{\"key\": \"a\"}")),
			Err(Error::InvalidPayload)
		));
	}
}
