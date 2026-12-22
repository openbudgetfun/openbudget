//! Payee management, category history and automatic categorisation.

use serde_json::json;

use crate::Client;
use crate::Error;
use crate::Payee;
use crate::TransactionRule;

impl Client {
	/// Returns the most recent coded envelope for this payee, if any. For a
	/// split, the largest absolute coded line wins, then envelope and line ID.
	pub async fn last_used_envelope_id(
		&self,
		token: &str,
		entity_id: &str,
		payee_id: &str,
	) -> Result<Option<String>, Error> {
		self.call(
			"payee",
			"lastUsedEnvelopeId",
			&json!({"entityId": entity_id, "payeeId": payee_id}),
			Some(token),
		)
		.await
	}

	pub async fn create_payee(
		&self,
		token: &str,
		entity_id: &str,
		name: &str,
	) -> Result<Payee, Error> {
		self.call(
			"payee",
			"create",
			&json!({"entityId":entity_id,"name":name}),
			Some(token),
		)
		.await
	}
	pub async fn get_payee(&self, token: &str, payee_id: &str) -> Result<Payee, Error> {
		self.call("payee", "get", &json!({"payeeId":payee_id}), Some(token))
			.await
	}
	pub async fn update_payee(
		&self,
		token: &str,
		payee_id: &str,
		name: Option<&str>,
	) -> Result<Payee, Error> {
		self.call(
			"payee",
			"update",
			&json!({"payeeId":payee_id,"name":name}),
			Some(token),
		)
		.await
	}
	pub async fn merge_payees(
		&self,
		token: &str,
		source_payee_id: &str,
		target_payee_id: &str,
	) -> Result<usize, Error> {
		self.call(
			"payee",
			"merge",
			&json!({"sourcePayeeId":source_payee_id,"targetPayeeId":target_payee_id}),
			Some(token),
		)
		.await
	}
	pub async fn delete_payee(&self, token: &str, payee_id: &str) -> Result<Payee, Error> {
		self.call("payee", "delete", &json!({"payeeId":payee_id}), Some(token))
			.await
	}
	pub async fn create_transaction_rule(
		&self,
		token: &str,
		entity_id: &str,
		payee_id: &str,
		envelope_id: &str,
	) -> Result<TransactionRule, Error> {
		self.call(
			"transactionRule",
			"create",
			&json!({"entityId":entity_id,"payeeId":payee_id,"envelopeId":envelope_id}),
			Some(token),
		)
		.await
	}
	/// Creates the payee's rule, or points its existing rule at `envelope_id`
	/// with the given enabled state. A payee has at most one rule, so this is
	/// how a payee's default category is set.
	pub async fn upsert_transaction_rule(
		&self,
		token: &str,
		entity_id: &str,
		payee_id: &str,
		envelope_id: &str,
		enabled: bool,
	) -> Result<TransactionRule, Error> {
		self.call(
			"transactionRule",
			"upsert",
			&json!({"entityId":entity_id,"payeeId":payee_id,"envelopeId":envelope_id,"enabled":enabled}),
			Some(token),
		)
		.await
	}
	pub async fn get_transaction_rule(
		&self,
		token: &str,
		rule_id: &str,
	) -> Result<TransactionRule, Error> {
		self.call(
			"transactionRule",
			"get",
			&json!({"ruleId":rule_id}),
			Some(token),
		)
		.await
	}
	/// Each payee with transactions in the last year, and what they add up
	/// to in the budget's own currency.
	pub async fn payee_stats(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<crate::PayeeStats>, Error> {
		self.call("payee", "stats", &json!({"entityId": entity_id}), Some(token))
			.await
	}
	pub async fn suggest_transaction_rules(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<crate::RuleSuggestion>, Error> {
		self.call(
			"transactionRule",
			"suggest",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	pub async fn list_transaction_rules(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<TransactionRule>, Error> {
		self.call(
			"transactionRule",
			"list",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	pub async fn update_transaction_rule(
		&self,
		token: &str,
		rule_id: &str,
		envelope_id: Option<&str>,
		enabled: Option<bool>,
	) -> Result<TransactionRule, Error> {
		self.call(
			"transactionRule",
			"update",
			&json!({"ruleId":rule_id,"envelopeId":envelope_id,"enabled":enabled}),
			Some(token),
		)
		.await
	}
	pub async fn delete_transaction_rule(
		&self,
		token: &str,
		rule_id: &str,
	) -> Result<TransactionRule, Error> {
		self.call(
			"transactionRule",
			"delete",
			&json!({"ruleId":rule_id}),
			Some(token),
		)
		.await
	}
	pub async fn find_matching_envelope(
		&self,
		token: &str,
		entity_id: &str,
		payee_id: &str,
	) -> Result<Option<String>, Error> {
		self.call(
			"transactionRule",
			"findMatchingEnvelope",
			&json!({"entityId":entity_id,"payeeId":payee_id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_payees_and_rules_with_the_server_field_names() {
		let payee: Payee = serde_json::from_value(json!({
			"id": "p", "entityId": "b", "name": "Tesco", "createdAt": "2026-12-01T00:00:00+00:00"
		}))
		.unwrap();
		assert_eq!(payee.name, "Tesco");
		let rule: TransactionRule = serde_json::from_value(json!({
			"id": "r", "entityId": "b", "payeeId": "p", "envelopeId": "e",
			"enabled": false, "createdAt": "2026-12-01T00:00:00+00:00"
		}))
		.unwrap();
		assert_eq!(
			(rule.payee_id.as_str(), rule.envelope_id.as_str(), rule.enabled),
			("p", "e", false)
		);
	}
}
