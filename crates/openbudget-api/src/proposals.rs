//! Money Guide proposals and their typed actions.

use serde::Deserialize;

use crate::Client;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentProposalKind {
	MoveMoney,
	SetTransactionTaxCategory,
	SetEnvelopeTaxCategory,
	RememberPreference,
	SetGoal,
	SetSpendingCutTarget,
	FilePayments,
	/// A kind this client does not know yet. The proposal still lists and
	/// can be dismissed, and one unknown row never fails a whole list or turn.
	#[serde(other)]
	Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentProposalStatus {
	Pending,
	Applied,
	Dismissed,
}

/// A Money Guide proposal and its resolution state.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProposal {
	pub id: Option<String>,
	pub user_id: String,
	pub entity_id: String,
	pub conversation_id: Option<String>,
	pub kind: AgentProposalKind,
	payload_json: String,
	pub summary: String,
	pub status: AgentProposalStatus,
	/// The connected AI app that made it, matching an
	/// [`AgentConnection`](crate::AgentConnection) id; `None` for the Money
	/// Guide.
	#[serde(default)]
	pub connection_id: Option<String>,
	/// What that app calls itself. Show it as text and trust nothing by it.
	#[serde(default)]
	pub app_name: Option<String>,
}

/// The proposed change, decoded from its action arguments.
#[derive(Clone, Debug)]
pub enum AgentProposalPayload {
	MoveMoney(ProposalMoveMoney),
	SetTransactionTaxCategory(ProposalTransactionTaxCategory),
	SetEnvelopeTaxCategory(ProposalEnvelopeTaxCategory),
	RememberPreference(ProposalRememberPreference),
	SetGoal(ProposalSetGoal),
	SetSpendingCutTarget(ProposalSetSpendingCutTarget),
	FilePayments(ProposalFilePayments),
}

/// Something the person said matters to them, to keep once they apply it.
#[derive(Clone, Debug, Deserialize)]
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
#[derive(Clone, Debug, Deserialize)]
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

/// A monthly spending-cut target to save once the person applies it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalSetSpendingCutTarget {
	#[serde(default)]
	pub entity_id: Option<String>,
	pub monthly_target_minor: i64,
	#[serde(default)]
	pub baseline_window_days: Option<i32>,
	#[serde(default)]
	pub reset_baseline: Option<bool>,
	#[serde(default)]
	pub note: Option<String>,
}

/// Payments to one payee to put in an envelope once the person applies it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalFilePayments {
	/// Whom they were paid to, or what they say when there is no payee.
	pub name: String,
	pub envelope_id: String,
	pub envelope_name: String,
	pub count: i64,
	/// Whether later payments to the payee go there by themselves.
	#[serde(default)]
	pub remember: bool,
	/// The envelope of the payee's rule that remembering replaces.
	#[serde(default)]
	pub replaces_rule_for: Option<String>,
	/// Whether remembering turns on a rule that is off.
	#[serde(default)]
	pub turns_rule_on: bool,
	#[serde(default)]
	pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalMoveMoney {
	pub entity_id: Option<String>,
	pub from_envelope_id: String,
	pub to_envelope_id: String,
	pub amount_minor: i64,
	pub month: i32,
	pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalTransactionTaxCategory {
	pub entity_id: Option<String>,
	pub code: String,
	pub business_use_percent: Option<i32>,
	pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalEnvelopeTaxCategory {
	pub entity_id: Option<String>,
	pub envelope_id: String,
	pub code: String,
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
			AgentProposalKind::SetSpendingCutTarget => {
				serde_json::from_str(payload).map(AgentProposalPayload::SetSpendingCutTarget)
			}
			AgentProposalKind::FilePayments => {
				serde_json::from_str(payload).map(AgentProposalPayload::FilePayments)
			}
			AgentProposalKind::Unknown => return Err(Error::InvalidPayload),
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

	#[test]
	fn reads_a_spending_cut_target_proposal() {
		let proposal: AgentProposal = serde_json::from_value(serde_json::json!({
			"id": "p2", "userId": "u", "entityId": "e", "kind": "setSpendingCutTarget",
			"payloadJson": "{\"entityId\":\"e\",\"monthlyTargetMinor\":25000,\"baselineWindowDays\":90,\"resetBaseline\":true,\"note\":\"Trim subscriptions\"}",
			"summary": "Save £250/month from spending", "status": "pending"
		}))
		.unwrap();
		let Ok(AgentProposalPayload::SetSpendingCutTarget(target)) = proposal.payload() else {
			panic!("not a spending cut target");
		};
		assert_eq!(target.monthly_target_minor, 25_000);
		assert_eq!(target.baseline_window_days, Some(90));
		assert_eq!(target.reset_baseline, Some(true));
		assert_eq!(target.note.as_deref(), Some("Trim subscriptions"));
	}

	#[test]
	fn reads_a_proposal_to_file_payments() {
		let proposal: AgentProposal = serde_json::from_value(serde_json::json!({
			"id": "p4", "userId": "u", "entityId": "e", "kind": "filePayments",
			"payloadJson": "{\"entityId\":\"e\",\"payeeId\":\"t\",\"envelopeId\":\"g\",\"envelopeName\":\"Groceries\",\"name\":\"TESCO\",\"count\":14,\"remember\":true,\"replacesRuleFor\":\"Fun\",\"asOf\":\"2026-12-29T10:00:00Z\",\"reason\":\"You buy food there\"}",
			"summary": "Put 14 payments to TESCO in Groceries, and later ones too.", "status": "pending"
		}))
		.unwrap();
		let Ok(AgentProposalPayload::FilePayments(filing)) = proposal.payload() else {
			panic!("not payments to file");
		};
		assert_eq!((filing.name.as_str(), filing.count), ("TESCO", 14));
		assert_eq!(filing.envelope_name, "Groceries");
		assert!(filing.remember);
		assert_eq!(filing.replaces_rule_for.as_deref(), Some("Fun"));
		assert!(!filing.turns_rule_on);
	}

	#[test]
	fn an_unknown_kind_lists_without_a_payload() {
		let listed: Vec<AgentProposal> = serde_json::from_value(serde_json::json!([{
			"id": "p3", "userId": "u", "entityId": "e", "kind": "somethingNew",
			"payloadJson": "{}", "summary": "A new kind of change", "status": "pending"
		}]))
		.unwrap();
		assert_eq!(listed[0].kind, AgentProposalKind::Unknown);
		assert!(matches!(listed[0].payload(), Err(Error::InvalidPayload)));
	}
}
