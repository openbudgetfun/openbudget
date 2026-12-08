//! Money Guide proposals and their typed actions.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentProposalKind {
	MoveMoney,
	SetTransactionTaxCategory,
	SetEnvelopeTaxCategory,
	RememberPreference,
	SetGoal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentProposalStatus {
	Pending,
	Applied,
	Dismissed,
}

/// A Money Guide proposal and its resolution state.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "__className__")]
pub struct AgentProposal {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	pub user_id: String,
	pub entity_id: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub conversation_id: Option<String>,
	pub kind: AgentProposalKind,
	payload_json: String,
	pub summary: String,
	pub status: AgentProposalStatus,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub rules_version: Option<String>,
	pub created_at: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub resolved_at: Option<String>,
}

/// The proposed change, decoded from its action arguments.
#[derive(Clone, Debug)]
pub enum AgentProposalPayload {
	MoveMoney(ProposalMoveMoney),
	SetTransactionTaxCategory(ProposalTransactionTaxCategory),
	SetEnvelopeTaxCategory(ProposalEnvelopeTaxCategory),
	RememberPreference(ProposalRememberPreference),
	SetGoal(ProposalSetGoal),
}

/// Something the person said matters to them, to keep once they apply it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalRememberPreference {
	pub topic: crate::LifePreferenceTopic,
	pub statement: String,
	pub importance: i32,
}

/// The stored shape of a goal proposal: the plan request it saves.
#[derive(Deserialize)]
struct SetGoalPayload {
	request: ProposalSetGoal,
}

/// A life goal to save once the person applies it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalSetGoal {
	pub kind: crate::LifeGoalKind,
	#[serde(default)]
	pub title: Option<String>,
	#[serde(default)]
	pub target_minor: Option<i64>,
	#[serde(default)]
	pub months: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalMoveMoney {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub entity_id: Option<String>,
	pub from_envelope_id: String,
	pub to_envelope_id: String,
	pub amount_minor: i64,
	pub month: i32,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalTransactionTaxCategory {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub entity_id: Option<String>,
	pub transaction_line_id: String,
	pub code: String,
	pub business_use_percent: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalEnvelopeTaxCategory {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub entity_id: Option<String>,
	pub envelope_id: String,
	pub code: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reason: Option<String>,
}

impl AgentProposal {
	/// Decodes the action for a detail view. A malformed action returns
	/// `Error::InvalidPayload` while the proposal can still be listed or dismissed.
	pub fn payload(&self) -> Result<AgentProposalPayload, Error> {
		let payload = &self.payload_json;
		match self.kind {
			AgentProposalKind::MoveMoney => {
				serde_json::from_str(payload).map(AgentProposalPayload::MoveMoney)
			}
			AgentProposalKind::SetTransactionTaxCategory => {
				serde_json::from_str(payload).map(AgentProposalPayload::SetTransactionTaxCategory)
			}
			AgentProposalKind::SetEnvelopeTaxCategory => {
				serde_json::from_str(payload).map(AgentProposalPayload::SetEnvelopeTaxCategory)
			}
			AgentProposalKind::RememberPreference => {
				serde_json::from_str(payload).map(AgentProposalPayload::RememberPreference)
			}
			AgentProposalKind::SetGoal => serde_json::from_str::<SetGoalPayload>(payload)
				.map(|wrapped| AgentProposalPayload::SetGoal(wrapped.request)),
		}
		.map_err(|_| Error::InvalidPayload)
	}
}

impl Client {
	/// Lists proposals for one entity, newest first. Set `pending_only` to false
	/// to include applied and dismissed proposals.
	pub async fn list_agent_proposals(
		&self,
		token: &str,
		entity_id: &str,
		pending_only: bool,
	) -> Result<Vec<AgentProposal>, Error> {
		self.call(
			"agent",
			"listProposals",
			&serde_json::json!({"entityId": entity_id, "pendingOnly": pending_only}),
			Some(token),
		)
		.await
	}

	/// Applies a pending proposal through the plan or tax service and returns
	/// the resolved proposal. The server rejects already resolved proposals.
	pub async fn apply_agent_proposal(
		&self,
		token: &str,
		proposal_id: &str,
	) -> Result<AgentProposal, Error> {
		self.call(
			"agent",
			"applyProposal",
			&serde_json::json!({"proposalId": proposal_id}),
			Some(token),
		)
		.await
	}

	/// Dismisses a pending proposal without writing the proposed budget or
	/// tax change.
	pub async fn dismiss_agent_proposal(
		&self,
		token: &str,
		proposal_id: &str,
	) -> Result<AgentProposal, Error> {
		self.call(
			"agent",
			"dismissProposal",
			&serde_json::json!({"proposalId": proposal_id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_a_goal_proposal_from_its_request() {
		let proposal: AgentProposal = serde_json::from_value(serde_json::json!({
			"__className__": "AgentProposal",
			"id": "p", "userId": "u", "entityId": "e", "kind": "setGoal",
			"payloadJson": "{\"request\":{\"kind\":\"travel\",\"title\":\"See 10 countries\",\"answers\":{\"trips\":10},\"months\":12}}",
			"summary": "Set the goal", "status": "pending",
			"createdAt": "2026-12-06T00:00:00.000Z"
		}))
		.unwrap();
		let Ok(AgentProposalPayload::SetGoal(goal)) = proposal.payload() else {
			panic!("not a goal");
		};
		assert_eq!(goal.kind, crate::LifeGoalKind::Travel);
		assert_eq!(goal.title.as_deref(), Some("See 10 countries"));
		assert_eq!(goal.months, Some(12));
	}
}
