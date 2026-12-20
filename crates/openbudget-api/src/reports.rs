//! Reporting currency views and daily USD exchange rates.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;
use crate::NetWorthHistory;
use crate::WalletNetwork;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxLatestSnapshot {
	pub base_currency_code: String,
	pub rate_date: String,
	pub fetched_at: String,
	pub is_stale: bool,
	pub rates: Vec<FxRateQuote>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxRateQuote {
	pub currency_code: String,
	pub rate: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthView {
	pub currency_code: String,
	pub as_of: String,
	pub assets_minor: i64,
	pub liabilities_minor: i64,
	pub net_worth_minor: i64,
	pub is_complete: bool,
	pub missing_currency_codes: Vec<String>,
	pub has_stale_rates: bool,
	pub currencies: Vec<NetWorthCurrencyRow>,
	pub entities: Vec<NetWorthEntityRow>,
	pub accounts: Vec<NetWorthAccountRow>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthCurrencyRow {
	pub currency_code: String,
	pub native_minor: i64,
	pub converted_minor: Option<i64>,
	pub fx_rate: Option<String>,
	pub fx_rate_date: Option<String>,
	pub fx_rate_source: Option<String>,
	pub is_stale: bool,
	pub account_count: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthEntityRow {
	pub entity_id: String,
	pub name: String,
	pub kind: String,
	pub assets_minor: i64,
	pub liabilities_minor: i64,
	pub net_worth_minor: i64,
	pub is_complete: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthAccountRow {
	pub account_id: String,
	pub entity_id: String,
	pub name: String,
	pub kind: String,
	pub is_liability: bool,
	pub currency_code: String,
	pub balance_minor: i64,
	pub converted_minor: Option<i64>,
	pub valuation_date: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CryptoBreakdownGrouping {
	ByChain,
	ByAsset,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NetWorthGranularity {
	Day,
	Week,
	Month,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CryptoBreakdownView {
	pub currency_code: String,
	pub as_of: String,
	pub grouping: CryptoBreakdownGrouping,
	pub total_minor: i64,
	pub wallet_count: usize,
	pub is_complete: bool,
	pub missing_currency_codes: Vec<String>,
	pub has_stale_rates: bool,
	pub rows: Vec<CryptoBreakdownRow>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CryptoBreakdownRow {
	pub key: String,
	pub networks: Vec<WalletNetwork>,
	pub symbol: Option<String>,
	pub name: Option<String>,
	pub asset_id: Option<String>,
	pub is_other: bool,
	pub holding_count: usize,
	pub value_minor: i64,
	pub share_basis_points: i32,
}

impl Client {
	pub async fn fx_latest(&self, token: &str) -> Result<FxLatestSnapshot, Error> {
		self.call("fxRate", "latest", &json!({}), Some(token)).await
	}

	pub async fn fx_refresh(&self, token: &str) -> Result<FxLatestSnapshot, Error> {
		self.call("fxRate", "refresh", &json!({}), Some(token))
			.await
	}

	pub async fn report_age_of_money(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Option<i32>, Error> {
		self.call(
			"report",
			"ageOfMoney",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn report_crypto_breakdown(
		&self,
		token: &str,
		entity_id: &str,
		grouping: CryptoBreakdownGrouping,
		currency_code: Option<&str>,
	) -> Result<CryptoBreakdownView, Error> {
		self.call(
			"report",
			"cryptoBreakdown",
			&json!({"entityId":entity_id,"grouping":grouping,"currencyCode":currency_code}),
			Some(token),
		)
		.await
	}

	/// Omitted entity IDs select active included budgets. An empty list selects none.
	pub async fn report_net_worth(
		&self,
		token: &str,
		entity_ids: Option<&[String]>,
		currency_code: Option<&str>,
		as_of: Option<&str>,
	) -> Result<NetWorthView, Error> {
		self.call(
			"report",
			"netWorth",
			&json!({"entityIds":entity_ids,"currencyCode":currency_code,"asOf":as_of}),
			Some(token),
		)
		.await
	}

	pub async fn report_net_worth_history_for_entities(
		&self,
		token: &str,
		entity_ids: Option<&[String]>,
		currency_code: Option<&str>,
		from: &str,
		to: &str,
		granularity: NetWorthGranularity,
	) -> Result<NetWorthHistory, Error> {
		self.call(
			"report",
			"netWorthHistory",
			&json!({
				"entityIds": entity_ids,
				"currencyCode": currency_code,
				"fromDate": from,
				"toDate": to,
				"granularity": granularity,
			}),
			Some(token),
		)
		.await
	}
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportingSettings {
	pub reporting_currency_code: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorthPreference {
	pub id: String,
	pub include_in_net_worth: bool,
}

impl Client {
	pub async fn reporting_settings(&self, token: &str) -> Result<ReportingSettings, Error> {
		self.call("settings", "get", &json!({}), Some(token)).await
	}

	pub async fn update_reporting_currency(
		&self,
		token: &str,
		code: &str,
	) -> Result<ReportingSettings, Error> {
		self.call(
			"settings",
			"update",
			&json!({"reportingCurrencyCode":code}),
			Some(token),
		)
		.await
	}

	pub async fn worth_preference(
		&self,
		token: &str,
		id: &str,
		include: Option<bool>,
	) -> Result<WorthPreference, Error> {
		let (method, body) = match include {
			Some(value) => ("update", json!({"entityId":id,"includeInNetWorth":value})),
			None => ("get", json!({"entityId":id})),
		};
		let row: WorthPreference = self.call("entity", method, &body, Some(token)).await?;
		if row.id != id || include.is_some_and(|value| value != row.include_in_net_worth) {
			return Err(Error::InvalidPayload);
		}
		Ok(row)
	}
}
