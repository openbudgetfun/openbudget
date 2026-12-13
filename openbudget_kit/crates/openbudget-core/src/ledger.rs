//! Double-entry general ledger validation, trial balance, financial statements
//! (P&L and balance sheet), and starter chart-of-accounts templates per country.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LedgerAccountType {
	Asset,
	Liability,
	Equity,
	Income,
	Expense,
}

impl LedgerAccountType {
	pub fn parse(s: &str) -> Option<Self> {
		match s {
			"asset" => Some(Self::Asset),
			"liability" => Some(Self::Liability),
			"equity" => Some(Self::Equity),
			"income" | "revenue" => Some(Self::Income),
			"expense" => Some(Self::Expense),
			_ => None,
		}
	}

	/// Debit-normal accounts: Assets and Expenses.
	#[must_use]
	pub const fn is_debit_normal(self) -> bool {
		matches!(self, Self::Asset | Self::Expense)
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalLineDraft {
	pub ledger_account_id: String,
	pub currency_code: String,
	pub debit_minor: i64,
	pub credit_minor: i64,
	pub base_debit_minor: i64,
	pub base_credit_minor: i64,
}

/// Validates double-entry invariants:
/// - at least 2 lines
/// - no negative or zero-only lines, and no line with both debit and credit
/// - debits == credits in functional currency AND per transaction currency
pub fn validate_journal_lines(lines: &[JournalLineDraft]) -> Result<(), String> {
	if lines.len() < 2 {
		return Err("a journal must have at least two lines".into());
	}
	let mut base_debit = 0i64;
	let mut base_credit = 0i64;
	let mut by_ccy: BTreeMap<&str, (i64, i64)> = BTreeMap::new();

	for (idx, line) in lines.iter().enumerate() {
		if line.debit_minor < 0
			|| line.credit_minor < 0
			|| line.base_debit_minor < 0
			|| line.base_credit_minor < 0
		{
			return Err(format!("line {} has a negative amount", idx + 1));
		}
		if line.debit_minor > 0 && line.credit_minor > 0 {
			return Err(format!("line {} cannot have both debit and credit", idx + 1));
		}
		if line.debit_minor == 0 && line.credit_minor == 0 {
			return Err(format!("line {} must have a non-zero debit or credit", idx + 1));
		}
		base_debit += line.base_debit_minor;
		base_credit += line.base_credit_minor;
		let entry = by_ccy.entry(line.currency_code.as_str()).or_insert((0, 0));
		entry.0 += line.debit_minor;
		entry.1 += line.credit_minor;
	}

	if base_debit != base_credit {
		return Err(format!(
			"journal does not balance in functional currency (debits {base_debit} != credits {base_credit})"
		));
	}
	for (ccy, (d, c)) in by_ccy {
		if d != c {
			return Err(format!(
				"journal does not balance in {ccy} (debits {d} != credits {c})"
			));
		}
	}
	Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalanceEntry {
	pub account_code: String,
	pub account_name: String,
	pub account_type: LedgerAccountType,
	pub functional_debit_minor: i64,
	pub functional_credit_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalanceRow {
	pub account_code: String,
	pub account_name: String,
	pub account_type: LedgerAccountType,
	pub debit_minor: i64,
	pub credit_minor: i64,
	pub net_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalance {
	pub rows: Vec<TrialBalanceRow>,
	pub total_debit_minor: i64,
	pub total_credit_minor: i64,
	pub is_balanced: bool,
}

/// Computes trial balance over posted journal entries, ordered by account code.
#[must_use]
pub fn compute_trial_balance(entries: &[TrialBalanceEntry]) -> TrialBalance {
	let mut acc: BTreeMap<String, (String, LedgerAccountType, i64, i64)> = BTreeMap::new();
	let mut total_debit = 0i64;
	let mut total_credit = 0i64;
	for e in entries {
		let slot = acc.entry(e.account_code.clone()).or_insert_with(|| {
			(e.account_name.clone(), e.account_type, 0, 0)
		});
		slot.2 += e.functional_debit_minor;
		slot.3 += e.functional_credit_minor;
		total_debit += e.functional_debit_minor;
		total_credit += e.functional_credit_minor;
	}
	let rows = acc
		.into_iter()
		.map(|(code, (name, kind, d, c))| TrialBalanceRow {
			account_code: code,
			account_name: name,
			account_type: kind,
			debit_minor: d,
			credit_minor: c,
			net_minor: d - c,
		})
		.collect();
	TrialBalance {
		rows,
		total_debit_minor: total_debit,
		total_credit_minor: total_credit,
		is_balanced: total_debit == total_credit,
	}
}

/// Starter account seed entry keyed by stable `system_role` (never hardcoding
/// SKR03/SKR04 numbers as keys).
#[derive(Clone, Copy, Debug)]
pub struct StarterLedgerAccount {
	pub code: &'static str,
	pub name: &'static str,
	pub kind: &'static str,
	pub system_role: Option<&'static str>,
}

/// Starter chart of accounts suitable for small sole traders and companies.
#[must_use]
pub fn starter_chart_of_accounts(country_code: &str) -> Vec<StarterLedgerAccount> {
	let tax_label = match country_code {
		"GB" | "NG" | "DE" => "VAT Control",
		"US" => "Sales Tax Payable",
		_ => "Sales Tax / VAT Control",
	};
	vec![
		StarterLedgerAccount { code: "1000", name: "Business Bank Account", kind: "asset", system_role: Some("bank") },
		StarterLedgerAccount { code: "1100", name: "Accounts Receivable", kind: "asset", system_role: Some("accounts_receivable") },
		StarterLedgerAccount { code: "1200", name: "Equipment & Fixed Assets", kind: "asset", system_role: None },
		StarterLedgerAccount { code: "2000", name: "Accounts Payable", kind: "liability", system_role: Some("accounts_payable") },
		StarterLedgerAccount { code: "2100", name: tax_label, kind: "liability", system_role: Some("vat_control") },
		StarterLedgerAccount { code: "2200", name: "Payroll Liabilities", kind: "liability", system_role: Some("payroll_liability") },
		StarterLedgerAccount { code: "2300", name: "Director's Loan Account", kind: "liability", system_role: Some("directors_loan") },
		StarterLedgerAccount { code: "3000", name: "Owner's Equity / Share Capital", kind: "equity", system_role: Some("equity") },
		StarterLedgerAccount { code: "3100", name: "Retained Earnings", kind: "equity", system_role: Some("retained_earnings") },
		StarterLedgerAccount { code: "3200", name: "Historical Adjustment", kind: "equity", system_role: Some("historical_adjustment") },
		StarterLedgerAccount { code: "4000", name: "Sales Revenue", kind: "income", system_role: Some("sales") },
		StarterLedgerAccount { code: "4100", name: "Other Income", kind: "income", system_role: None },
		StarterLedgerAccount { code: "5000", name: "Cost of Goods Sold", kind: "expense", system_role: Some("cogs") },
		StarterLedgerAccount { code: "6000", name: "Software & Subscriptions", kind: "expense", system_role: None },
		StarterLedgerAccount { code: "6100", name: "Office & Supplies", kind: "expense", system_role: None },
		StarterLedgerAccount { code: "6200", name: "Travel & Subsistence", kind: "expense", system_role: None },
		StarterLedgerAccount { code: "6300", name: "Professional Fees", kind: "expense", system_role: None },
		StarterLedgerAccount { code: "6400", name: "Bank Fees & Charges", kind: "expense", system_role: None },
		StarterLedgerAccount { code: "6990", name: "Rounding", kind: "expense", system_role: Some("rounding") },
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn enforces_double_entry_balance_and_computes_trial_balance() {
		let ok = validate_journal_lines(&[
			JournalLineDraft {
				ledger_account_id: "a".into(),
				currency_code: "GBP".into(),
				debit_minor: 10_000,
				credit_minor: 0,
				base_debit_minor: 10_000,
				base_credit_minor: 0,
			},
			JournalLineDraft {
				ledger_account_id: "b".into(),
				currency_code: "GBP".into(),
				debit_minor: 0,
				credit_minor: 10_000,
				base_debit_minor: 0,
				base_credit_minor: 10_000,
			},
		]);
		assert!(ok.is_ok());

		let unbalanced = validate_journal_lines(&[
			JournalLineDraft {
				ledger_account_id: "a".into(),
				currency_code: "GBP".into(),
				debit_minor: 10_000,
				credit_minor: 0,
				base_debit_minor: 10_000,
				base_credit_minor: 0,
			},
			JournalLineDraft {
				ledger_account_id: "b".into(),
				currency_code: "GBP".into(),
				debit_minor: 0,
				credit_minor: 9_900,
				base_debit_minor: 0,
				base_credit_minor: 9_900,
			},
		]);
		assert!(unbalanced.is_err());

		let tb = compute_trial_balance(&[
			TrialBalanceEntry {
				account_code: "1000".into(),
				account_name: "Bank".into(),
				account_type: LedgerAccountType::Asset,
				functional_debit_minor: 10_000,
				functional_credit_minor: 0,
			},
			TrialBalanceEntry {
				account_code: "4000".into(),
				account_name: "Sales".into(),
				account_type: LedgerAccountType::Income,
				functional_debit_minor: 0,
				functional_credit_minor: 10_000,
			},
		]);
		assert!(tb.is_balanced);
		assert_eq!(tb.total_debit_minor, 10_000);
	}
}
