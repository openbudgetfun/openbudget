//! Account products, agreed terms, and fees or charges.

pub use openbudget_debt::Charge as AccountChargeKind;
pub use openbudget_debt::Product as AccountProduct;
pub use openbudget_debt::mileage::DistanceUnit;
use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// The terms of one account. Amounts are positive magnitudes in account
/// minor units, rates are basis points, dates are UTC ISO 8601 midnights.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terms {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub lender: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub rate_bps: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub promo_rate_bps: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub promo_ends_on: Option<String>,
	#[serde(default)]
	pub deferred_interest: bool,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub credit_limit_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub minimum_percent_bps: Option<i64>,
	#[serde(default)]
	pub minimum_plus_interest: bool,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub minimum_floor_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub payment_day: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub statement_day: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub scheduled_payment_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub principal_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub deposit_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub term_months: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub first_payment_on: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub final_payment_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub distance_unit: Option<DistanceUnit>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub annual_distance: Option<i64>,
	/// Thousandths of a minor unit per mile or kilometre over.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub excess_distance_milli_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub distance_at_start: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub distance_now: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub distance_now_on: Option<String>,
}

/// What is sent to store an account's terms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountTermsInput {
	#[serde(rename = "__className__")]
	class_name: &'static str,
	pub product: AccountProduct,
	#[serde(flatten)]
	pub terms: Terms,
}

impl AccountTermsInput {
	pub fn new(product: AccountProduct, terms: Terms) -> Self {
		Self {
			class_name: "AccountTermsInput",
			product,
			terms,
		}
	}
}

/// The stored terms of one account.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountTerms {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	pub account_id: String,
	pub product: AccountProduct,
	#[serde(flatten)]
	pub terms: Terms,
}

/// One fee or charge and the transaction that records it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountChargeView {
	pub id: String,
	pub account_id: String,
	pub transaction_id: String,
	pub kind: AccountChargeKind,
	pub date: String,
	/// A positive amount in account minor units.
	pub amount_minor: i64,
	pub description: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
}

impl Client {
	/// The product and terms of one account, or `None` when none are stored.
	pub async fn account_terms(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<Option<AccountTerms>, Error> {
		self.call(
			"account",
			"getTerms",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// The terms of every account of one entity.
	pub async fn list_account_terms(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<AccountTerms>, Error> {
		self.call(
			"account",
			"listTerms",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Replaces one account's product and terms.
	pub async fn set_account_terms(
		&self,
		token: &str,
		account_id: &str,
		terms: &AccountTermsInput,
	) -> Result<AccountTerms, Error> {
		self.call(
			"account",
			"setTerms",
			&serde_json::json!({"accountId": account_id, "terms": terms}),
			Some(token),
		)
		.await
	}

	/// Removes one account's terms.
	pub async fn clear_account_terms(&self, token: &str, account_id: &str) -> Result<(), Error> {
		self.call(
			"account",
			"clearTerms",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Adds a fee or charge of `amount_minor` (positive) to an account on the
	/// UTC ISO 8601 calendar date `date`.
	pub async fn add_account_charge(
		&self,
		token: &str,
		account_id: &str,
		kind: AccountChargeKind,
		amount_minor: i64,
		date: &str,
		memo: Option<&str>,
	) -> Result<AccountChargeView, Error> {
		self.call(
			"account",
			"addCharge",
			&serde_json::json!({
				"accountId": account_id, "kind": kind, "amountMinor": amount_minor,
				"date": date, "memo": memo,
			}),
			Some(token),
		)
		.await
	}

	/// One account's charges, newest first.
	pub async fn list_account_charges(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<Vec<AccountChargeView>, Error> {
		self.call(
			"account",
			"listCharges",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Deletes a charge and its transaction.
	pub async fn delete_account_charge(&self, token: &str, charge_id: &str) -> Result<(), Error> {
		self.call(
			"account",
			"deleteCharge",
			&serde_json::json!({"chargeId": charge_id}),
			Some(token),
		)
		.await
	}
}
