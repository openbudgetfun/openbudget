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
