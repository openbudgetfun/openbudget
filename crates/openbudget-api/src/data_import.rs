//! Bringing a budget over from another app: YNAB through its API, or the
//! files YNAB, Monarch, Copilot, Mint, Rocket Money, Lunch Money,
//! Goodbudget, Xero and other apps export.
//!
//! An import starts, takes its files in base64 parts, is previewed without
//! writing anything, and is then applied one step at a time. Each step
//! commits on its own, so a stopped import continues where it left off, and
//! running the same import again adds only what is new.

use serde::Deserialize;
use serde::Serialize;

use crate::AccountKind;
use crate::Client;
use crate::Error;

/// The largest part of a file, before base64, that one request may carry.
pub const DATA_IMPORT_PART_BYTES: usize = 300 * 1024;

/// The most files one import takes.
pub const DATA_IMPORT_MAX_FILES: usize = 12;

/// The app an import reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DataImportSource {
	/// YNAB through its API with a personal access token.
	YnabApi,
	/// YNAB's "Export plan" files.
	YnabExport,
	Monarch,
	Copilot,
	/// Mint's transactions.csv, from before Mint closed in 2024.
	Mint,
	RocketMoney,
	LunchMoney,
	Goodbudget,
	/// Xero's contacts, invoices and bills exports.
	Xero,
	/// Any other app's transactions CSV, read by its column names.
	OtherCsv,
}

/// Where an import stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DataImportStatus {
	Collecting,
	Previewed,
	Applying,
	Applied,
	Failed,
	Discarded,
}

/// Something an import left out or changed, said once with a count.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataImportNote {
	pub code: String,
	pub message: String,
	pub count: i64,
}

/// One account an import will create or reuse.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataImportAccountView {
	pub name: String,
	pub kind: AccountKind,
	pub currency_code: String,
	pub on_budget: bool,
	pub closed: bool,
	pub transaction_count: i64,
	pub source_balance_minor: Option<i64>,
	pub already_imported: bool,
}

/// What a preview found, before anything is written.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataImportSummary {
	pub title: String,
	pub plan_currency_code: Option<String>,
	#[serde(default)]
	pub chart_count: i64,
	#[serde(default)]
	pub trial_balance_count: i64,
	pub accounts: Vec<DataImportAccountView>,
	pub category_count: i64,
	pub envelope_count: i64,
	pub transaction_count: i64,
	pub transfer_count: i64,
	pub allocation_count: i64,
	pub goal_count: i64,
	pub contact_count: i64,
	pub invoice_count: i64,
	#[serde(default)]
	pub first_date: Option<String>,
	#[serde(default)]
	pub last_date: Option<String>,
	pub already_imported_count: i64,
	pub notes: Vec<DataImportNote>,
}

/// How far applying an import has got.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataImportProgress {
	/// accounts, plan, transactions, transfers, allocations, documents,
	/// finish or done.
	pub phase: String,
	pub done: i64,
	pub total: i64,
	pub accounts_created: i64,
	pub envelopes_created: i64,
	pub transactions_created: i64,
	pub transfers_created: i64,
	pub allocations_created: i64,
	pub goals_created: i64,
	pub skipped_duplicates: i64,
	pub contacts_created: i64,
	pub invoices_created: i64,
	pub errors: Vec<String>,
	pub error_count: i64,
}

/// One import, from its first file to the last record written.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataImport {
	pub id: String,
	pub entity_id: String,
	pub source: DataImportSource,
	pub status: DataImportStatus,
	#[serde(default)]
	pub file_names: Vec<String>,
	#[serde(default)]
	pub summary: Option<DataImportSummary>,
	#[serde(default)]
	pub progress: Option<DataImportProgress>,
	/// Why the files could not be read, or why the last step failed.
	#[serde(default)]
	pub error: Option<String>,
	pub created_at: String,
	pub user_id: Option<String>,
	pub updated_at: Option<String>,
	pub applied_at: Option<String>,
}

/// A YNAB plan a token can read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YnabPlanChoice {
	pub id: String,
	pub name: String,
	#[serde(default)]
	pub last_modified_on: Option<String>,
}

/// The plans a YNAB token can read, or why none could be read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YnabPlanList {
	pub plans: Vec<YnabPlanChoice>,
	#[serde(default)]
	pub error: Option<String>,
}

impl Client {
	/// Reads a saved import, including its current step.
	pub async fn data_import(&self, token: &str, import_id: &str) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"get",
			&serde_json::json!({"importId": import_id}),
			Some(token),
		)
		.await
	}

	/// Starts an import of `source` into a budget the person owns.
	pub async fn start_data_import(
		&self,
		token: &str,
		entity_id: &str,
		source: DataImportSource,
	) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"start",
			&serde_json::json!({"entityId": entity_id, "source": source}),
			Some(token),
		)
		.await
	}

	/// Sends one part of one file, base64 encoded. Each part holds at most
	/// [`DATA_IMPORT_PART_BYTES`] before encoding. Parts of a file are
	/// numbered from 0.
	pub async fn add_data_import_file_part(
		&self,
		token: &str,
		import_id: &str,
		file_name: &str,
		part_index: usize,
		base64_part: &str,
	) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"addFilePart",
			&serde_json::json!({
				"importId": import_id,
				"fileName": file_name,
				"partIndex": part_index,
				"base64Part": base64_part,
			}),
			Some(token),
		)
		.await
	}

	/// Reads the files and summarises what would come over. `day_first`
	/// settles dates like 01/02/2026 when the files cannot. When the files
	/// cannot be read, the import comes back with `error` saying why.
	pub async fn preview_data_import(
		&self,
		token: &str,
		import_id: &str,
		day_first: Option<bool>,
	) -> Result<DataImport, Error> {
		let mut args = serde_json::json!({"importId": import_id});
		if let Some(day_first) = day_first {
			args["dayFirst"] = day_first.into();
		}
		self.call("dataImport", "preview", &args, Some(token)).await
	}

	/// Lists the YNAB plans a personal access token can read. The server
	/// does not keep the token.
	pub async fn ynab_plans(&self, token: &str, ynab_token: &str) -> Result<YnabPlanList, Error> {
		self.call(
			"dataImport",
			"ynabPlans",
			&serde_json::json!({"token": ynab_token}),
			Some(token),
		)
		.await
	}

	/// Reads one YNAB plan and summarises what would come over. The server
	/// does not keep the token.
	pub async fn preview_ynab_plan(
		&self,
		token: &str,
		import_id: &str,
		ynab_token: &str,
		plan_id: &str,
	) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"previewYnab",
			&serde_json::json!({
				"importId": import_id,
				"token": ynab_token,
				"planId": plan_id,
			}),
			Some(token),
		)
		.await
	}

	/// Writes the next batch. Call again while the status is `Applying`.
	pub async fn apply_data_import_step(
		&self,
		token: &str,
		import_id: &str,
	) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"applyStep",
			&serde_json::json!({"importId": import_id}),
			Some(token),
		)
		.await
	}

	/// Throws away an import that has not started writing.
	pub async fn discard_data_import(
		&self,
		token: &str,
		import_id: &str,
	) -> Result<DataImport, Error> {
		self.call(
			"dataImport",
			"discard",
			&serde_json::json!({"importId": import_id}),
			Some(token),
		)
		.await
	}

	/// A budget's imports, newest first.
	pub async fn data_imports(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<DataImport>, Error> {
		self.call(
			"dataImport",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_an_import_as_the_server_sends_it() {
		let import: DataImport = serde_json::from_value(serde_json::json!({
			"id": "0193a3c2-0000-7000-8000-000000000001",
			"entityId": "0193a3c2-0000-7000-8000-000000000002",
			"userId": "0193a3c2-0000-7000-8000-000000000003",
			"source": "rocketMoney",
			"status": "previewed",
			"fileNames": ["transactions.csv"],
			"summary": {
				"title": "transactions.csv",
				"accounts": [{
					"name": "Checking",
					"kind": "checking",
					"currencyCode": "USD",
					"onBudget": true,
					"closed": false,
					"transactionCount": 3,
					"alreadyImported": false
				}],
				"categoryCount": 2,
				"envelopeCount": 4,
				"transactionCount": 3,
				"transferCount": 0,
				"allocationCount": 0,
				"goalCount": 0,
				"contactCount": 0,
				"invoiceCount": 0,
				"firstDate": "2026-11-01T00:00:00.000Z",
				"lastDate": "2026-11-03T00:00:00.000Z",
				"alreadyImportedCount": 0,
				"notes": [{"code": "flipped", "message": "Spending was positive.", "count": 3}]
			},
			"createdAt": "2026-12-06T12:00:00.000Z",
			"updatedAt": "2026-12-06T12:00:00.000Z"
		}))
		.expect("an import");
		assert_eq!(import.source, DataImportSource::RocketMoney);
		assert_eq!(import.status, DataImportStatus::Previewed);
		let summary = import.summary.expect("a summary");
		assert_eq!(summary.accounts[0].kind, AccountKind::Checking);
		assert_eq!(summary.notes[0].count, 3);
		assert!(import.progress.is_none());
	}

	#[test]
	fn names_sources_as_the_server_does() {
		assert_eq!(
			serde_json::to_value(DataImportSource::YnabApi).unwrap(),
			"ynabApi"
		);
		assert_eq!(
			serde_json::to_value(DataImportSource::OtherCsv).unwrap(),
			"otherCsv"
		);
	}
}
