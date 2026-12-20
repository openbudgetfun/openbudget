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
/// - debits == credits in functional currency and in currencies used on both sides
pub fn validate_journal_lines(lines: &[JournalLineDraft]) -> Result<(), String> {
	if lines.len() < 2 {
		return Err("a journal must have at least two lines".into());
	}
	let mut base_debit = 0i128;
	let mut base_credit = 0i128;
	let mut by_ccy: BTreeMap<&str, (i128, i128)> = BTreeMap::new();

	for (idx, line) in lines.iter().enumerate() {
		if line.debit_minor < 0
			|| line.credit_minor < 0
			|| line.base_debit_minor < 0
			|| line.base_credit_minor < 0
		{
			return Err(format!("line {} has a negative amount", idx + 1));
		}
		if line.debit_minor > 0 && line.credit_minor > 0 {
			return Err(format!(
				"line {} cannot have both debit and credit",
				idx + 1
			));
		}
		if line.debit_minor == 0 && line.credit_minor == 0 {
			return Err(format!(
				"line {} must have a non-zero debit or credit",
				idx + 1
			));
		}
		if (line.base_debit_minor > 0) != (line.debit_minor > 0)
			|| (line.base_credit_minor > 0) != (line.credit_minor > 0)
		{
			return Err(format!("line {} has inconsistent base amounts", idx + 1));
		}
		base_debit += i128::from(line.base_debit_minor);
		base_credit += i128::from(line.base_credit_minor);
		let entry = by_ccy.entry(line.currency_code.as_str()).or_insert((0, 0));
		entry.0 += i128::from(line.debit_minor);
		entry.1 += i128::from(line.credit_minor);
	}

	if base_debit != base_credit {
		return Err(format!(
			"journal does not balance in functional currency (debits {base_debit} != credits {base_credit})"
		));
	}
	for (ccy, (d, c)) in by_ccy {
		if d > 0 && c > 0 && d != c {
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
		let slot = acc
			.entry(e.account_code.clone())
			.or_insert_with(|| (e.account_name.clone(), e.account_type, 0, 0));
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

/// The budget creation path defaults to a company chart.
#[must_use]
pub fn starter_chart_of_accounts(country_code: &str) -> Vec<StarterLedgerAccount> {
	chart_for_books(country_code, "company").unwrap_or_default()
}

/// Only the jurisdictions with a supported book template can enable accounting.
pub fn chart_for_books(country: &str, kind: &str) -> Option<Vec<StarterLedgerAccount>> {
	let rows: &[(&str, &str, &str, Option<&str>)] =
		match (country.to_ascii_uppercase().as_str(), kind) {
			("GB", "company") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Bank current account", "asset", Some("bank")),
				("1100", "Trade debtors", "asset", Some("accountsReceivable")),
				(
					"2100",
					"Trade creditors",
					"liability",
					Some("accountsPayable"),
				),
				("2200", "VAT control", "liability", Some("vatControl")),
				(
					"2300",
					"PAYE, NIC and pension liabilities",
					"liability",
					Some("payrollLiabilities"),
				),
				("2400", "Corporation tax liability", "liability", None),
				(
					"2500",
					"Directors' loan account",
					"asset",
					Some("directorsLoan"),
				),
				("3000", "Share capital", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				("3300", "Dividends declared", "equity", None),
				("4000", "Sales", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Wages and salaries", "expense", None),
				("5200", "Employer NIC and pension costs", "expense", None),
				("5300", "Rent and utilities", "expense", None),
				("5400", "Software subscriptions", "expense", None),
				("5500", "Professional fees", "expense", None),
				("5600", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange differences",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange differences",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("GB", "soleTrader") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Business bank account", "asset", Some("bank")),
				("1100", "Trade debtors", "asset", Some("accountsReceivable")),
				(
					"2100",
					"Trade creditors",
					"liability",
					Some("accountsPayable"),
				),
				("2200", "VAT control", "liability", Some("vatControl")),
				(
					"2300",
					"Staff PAYE, NIC and pension liabilities",
					"liability",
					Some("payrollLiabilities"),
				),
				("3000", "Owner's capital", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				("3300", "Owner's drawings", "equity", Some("ownerDrawings")),
				("4000", "Sales", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Wages", "expense", None),
				("5200", "Rent and utilities", "expense", None),
				("5300", "Software subscriptions", "expense", None),
				("5400", "Professional fees", "expense", None),
				("5500", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange differences",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange differences",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("US", "company") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Operating bank account", "asset", Some("bank")),
				(
					"1100",
					"Accounts receivable",
					"asset",
					Some("accountsReceivable"),
				),
				(
					"2100",
					"Accounts payable",
					"liability",
					Some("accountsPayable"),
				),
				("2200", "Sales tax payable", "liability", Some("vatControl")),
				(
					"2300",
					"Payroll liabilities (withholding, FICA)",
					"liability",
					Some("payrollLiabilities"),
				),
				(
					"2500",
					"Shareholder loan account",
					"asset",
					Some("directorsLoan"),
				),
				("3000", "Common stock", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				("3300", "Shareholder distributions", "equity", None),
				("4000", "Sales revenue", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Officer compensation", "expense", None),
				("5200", "Payroll wages", "expense", None),
				("5300", "Rent and utilities", "expense", None),
				("5400", "Software subscriptions", "expense", None),
				("5500", "Professional fees", "expense", None),
				("5600", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange gain or loss",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange gain or loss",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("US", "soleTrader") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Business bank account", "asset", Some("bank")),
				(
					"1100",
					"Accounts receivable",
					"asset",
					Some("accountsReceivable"),
				),
				(
					"2100",
					"Accounts payable",
					"liability",
					Some("accountsPayable"),
				),
				("2200", "Sales tax payable", "liability", Some("vatControl")),
				(
					"2300",
					"Payroll liabilities (withholding, FICA)",
					"liability",
					Some("payrollLiabilities"),
				),
				("3000", "Owner's equity", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				(
					"3300",
					"Owner distributions",
					"equity",
					Some("ownerDrawings"),
				),
				("4000", "Sales revenue", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Wages", "expense", None),
				("5200", "Rent and utilities", "expense", None),
				("5300", "Software subscriptions", "expense", None),
				("5400", "Professional fees", "expense", None),
				("5500", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange gain or loss",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange gain or loss",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("NG", "company") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Bank current account", "asset", Some("bank")),
				("1100", "Trade debtors", "asset", Some("accountsReceivable")),
				("1150", "Withholding tax receivable", "asset", None),
				(
					"2100",
					"Trade creditors",
					"liability",
					Some("accountsPayable"),
				),
				("2150", "Withholding tax payable", "liability", None),
				(
					"2200",
					"VAT control (7.5%)",
					"liability",
					Some("vatControl"),
				),
				(
					"2300",
					"PAYE, pension (PenCom) and NSITF liabilities",
					"liability",
					Some("payrollLiabilities"),
				),
				("2400", "Company income tax liability", "liability", None),
				(
					"2500",
					"Directors loan account",
					"asset",
					Some("directorsLoan"),
				),
				("3000", "Share capital", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				("4000", "Sales", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Wages and salaries", "expense", None),
				("5200", "Rent and utilities", "expense", None),
				("5300", "Software subscriptions", "expense", None),
				("5400", "Professional fees", "expense", None),
				("5500", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange differences",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange differences",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("NG", "soleTrader") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1000", "Business bank account", "asset", Some("bank")),
				("1100", "Trade debtors", "asset", Some("accountsReceivable")),
				("1150", "Withholding tax receivable", "asset", None),
				(
					"2100",
					"Trade creditors",
					"liability",
					Some("accountsPayable"),
				),
				("2150", "Withholding tax payable", "liability", None),
				(
					"2200",
					"VAT control (7.5%)",
					"liability",
					Some("vatControl"),
				),
				(
					"2300",
					"PAYE, pension (PenCom) and NSITF liabilities",
					"liability",
					Some("payrollLiabilities"),
				),
				("3000", "Owner's capital", "equity", None),
				(
					"3100",
					"Retained earnings",
					"equity",
					Some("retainedEarnings"),
				),
				(
					"3200",
					"Opening balance equity",
					"equity",
					Some("openingBalanceEquity"),
				),
				("3300", "Owner's drawings", "equity", Some("ownerDrawings")),
				("4000", "Sales", "income", None),
				("4100", "Other income", "income", None),
				("5000", "Cost of sales", "expense", None),
				("5100", "Wages", "expense", None),
				("5200", "Rent and utilities", "expense", None),
				("5300", "Software subscriptions", "expense", None),
				("5400", "Professional fees", "expense", None),
				("5500", "Bank charges", "expense", None),
				(
					"5800",
					"Realised exchange differences",
					"expense",
					Some("realisedFx"),
				),
				(
					"5810",
					"Unrealised exchange differences",
					"expense",
					Some("unrealisedFx"),
				),
				("9900", "Rounding", "expense", Some("rounding")),
				("9990", "Suspense", "liability", Some("suspense")),
			],
			("DE", "company") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1800", "Bank", "asset", Some("bank")),
				(
					"1200",
					"Forderungen aus Lieferungen und Leistungen",
					"asset",
					Some("accountsReceivable"),
				),
				(
					"3300",
					"Verbindlichkeiten aus Lieferungen und Leistungen",
					"liability",
					Some("accountsPayable"),
				),
				(
					"3806",
					"Umsatzsteuer-Kontrolle",
					"liability",
					Some("vatControl"),
				),
				(
					"0810",
					"Lohnsteuer und Sozialabgaben",
					"liability",
					Some("payrollLiabilities"),
				),
				(
					"1500",
					"Verbindlichkeiten gegenüber Gesellschaftern",
					"liability",
					Some("directorsLoan"),
				),
				("2900", "Stammkapital", "equity", None),
				("2925", "Gewinnvortrag", "equity", Some("retainedEarnings")),
				(
					"9000",
					"Eröffnungsbilanzkonto",
					"equity",
					Some("openingBalanceEquity"),
				),
				("4400", "Erlöse 19 %", "income", None),
				("4300", "Erlöse 7 %", "income", None),
				("4100", "Steuerfreie Umsätze §4 UStG", "income", None),
				("6000", "Löhne", "expense", None),
				("6800", "Gehälter", "expense", None),
				("7250", "Miete", "expense", None),
				("6480", "Software", "expense", None),
				("6300", "Rechts- und Steuerberatung", "expense", None),
				("6560", "Bankgebühren", "expense", None),
				(
					"6860",
					"Realisierte Kursdifferenzen",
					"expense",
					Some("realisedFx"),
				),
				(
					"6865",
					"Unrealisierte Kursdifferenzen",
					"expense",
					Some("unrealisedFx"),
				),
				("9995", "Rundung", "expense", Some("rounding")),
				("9990", "Verrechnungskonto", "liability", Some("suspense")),
			],
			("DE", "soleTrader") => &[
				("1099", "Bank clearing", "asset", Some("bankClearing")),
				("1800", "Bank", "asset", Some("bank")),
				(
					"1200",
					"Forderungen aus Lieferungen und Leistungen",
					"asset",
					Some("accountsReceivable"),
				),
				(
					"3300",
					"Verbindlichkeiten aus Lieferungen und Leistungen",
					"liability",
					Some("accountsPayable"),
				),
				(
					"3806",
					"Umsatzsteuer-Kontrolle",
					"liability",
					Some("vatControl"),
				),
				(
					"0810",
					"Lohnsteuer und Sozialabgaben",
					"liability",
					Some("payrollLiabilities"),
				),
				("1950", "Privateinlagen", "equity", None),
				("2925", "Gewinnvortrag", "equity", Some("retainedEarnings")),
				(
					"9000",
					"Eröffnungsbilanzkonto",
					"equity",
					Some("openingBalanceEquity"),
				),
				("1900", "Privatentnahmen", "equity", Some("ownerDrawings")),
				("4400", "Erlöse 19 %", "income", None),
				("4300", "Erlöse 7 %", "income", None),
				("4100", "Steuerfreie Umsätze §4 UStG", "income", None),
				("6000", "Löhne", "expense", None),
				("6800", "Gehälter", "expense", None),
				("7250", "Miete", "expense", None),
				("6480", "Software", "expense", None),
				("6300", "Rechts- und Steuerberatung", "expense", None),
				("6560", "Bankgebühren", "expense", None),
				(
					"6860",
					"Realisierte Kursdifferenzen",
					"expense",
					Some("realisedFx"),
				),
				(
					"6865",
					"Unrealisierte Kursdifferenzen",
					"expense",
					Some("unrealisedFx"),
				),
				("9995", "Rundung", "expense", Some("rounding")),
				("9990", "Verrechnungskonto", "liability", Some("suspense")),
			],
			_ => return None,
		};
	Some(
		rows.iter()
			.map(|&(code, name, kind, system_role)| StarterLedgerAccount {
				code,
				name,
				kind,
				system_role,
			})
			.collect(),
	)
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
