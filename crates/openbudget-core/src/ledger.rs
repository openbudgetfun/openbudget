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
/// - debits == credits in the functional currency, in a journal's only
///   currency when that is foreign, and in every currency used on both sides
///
/// Balance failures are all reported at once, each as `code: message` and
/// joined with `"; "`, with the side totals per currency so the person can see
/// which side is short and by how much (`unbalancedTransactionCurrency`,
/// `unbalancedFunctional`), in the earlier server's wording.
pub fn validate_journal_lines(
	lines: &[JournalLineDraft],
	functional_currency: &str,
) -> Result<(), String> {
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

	let mut issues = Vec::new();
	let unbalanced = |ccy: &str, d: i128, c: i128| {
		format!("unbalancedTransactionCurrency: Lines in {ccy} do not balance: {d} Dr vs {c} Cr.")
	};
	// One foreign currency throughout must balance natively, so a rate cannot
	// hide an imbalance.
	let only_foreign = match by_ccy.iter().collect::<Vec<_>>().as_slice() {
		[(ccy, (d, c))] if **ccy != functional_currency && d != c => Some(unbalanced(ccy, *d, *c)),
		_ => None,
	};
	let flagged = only_foreign.is_some();
	issues.extend(only_foreign);
	if base_debit != base_credit {
		issues.push(format!(
			"unbalancedFunctional: Journal does not balance in {functional_currency}: {base_debit} Dr vs {base_credit} Cr."
		));
	}
	// Then any currency used on both sides must balance in that currency,
	// the functional one included, in the earlier server's order.
	if !flagged {
		for (ccy, (d, c)) in &by_ccy {
			if *d > 0 && *c > 0 && d != c {
				issues.push(unbalanced(ccy, *d, *c));
			}
		}
	}
	if issues.is_empty() {
		Ok(())
	} else {
		Err(issues.join("; "))
	}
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

	fn line(ccy: &str, debit: bool, amount: i64, base: i64) -> JournalLineDraft {
		JournalLineDraft {
			ledger_account_id: "a".into(),
			currency_code: ccy.into(),
			debit_minor: if debit { amount } else { 0 },
			credit_minor: if debit { 0 } else { amount },
			base_debit_minor: if debit { base } else { 0 },
			base_credit_minor: if debit { 0 } else { base },
		}
	}

	fn gbp(debit: bool, amount: i64) -> JournalLineDraft {
		line("GBP", debit, amount, amount)
	}

	/// Earlier server: "rejects debits that do not equal credits (T1)".
	#[test]
	fn rejects_debits_that_do_not_equal_credits_naming_each_side() {
		let error = validate_journal_lines(&[gbp(true, 10_000), gbp(false, 9_999)], "GBP")
			.expect_err("unbalanced");
		assert_eq!(
			error,
			"unbalancedFunctional: Journal does not balance in GBP: 10000 Dr vs 9999 Cr.; \
			 unbalancedTransactionCurrency: Lines in GBP do not balance: 10000 Dr vs 9999 Cr."
		);
	}

	/// Earlier server: "rejects when the opening journal does not balance".
	#[test]
	fn rejects_when_the_opening_journal_does_not_balance() {
		let lines = [
			gbp(true, 500_000),
			gbp(true, 200_000),
			gbp(false, 150_000),
			gbp(false, 10_000),
			gbp(false, 540_001),
		];
		assert_eq!(
			validate_journal_lines(&lines, "GBP").expect_err("unbalanced"),
			"unbalancedFunctional: Journal does not balance in GBP: 700000 Dr vs 700001 Cr.; \
			 unbalancedTransactionCurrency: Lines in GBP do not balance: 700000 Dr vs 700001 Cr."
		);
		let balanced = [
			gbp(true, 500_000),
			gbp(true, 200_000),
			gbp(false, 150_000),
			gbp(false, 10_000),
			gbp(false, 540_000),
		];
		assert_eq!(validate_journal_lines(&balanced, "GBP"), Ok(()));
	}

	/// Earlier server: "rejects a single foreign currency that does not
	/// balance" reports both the currency and the functional imbalance.
	#[test]
	fn rejects_a_single_foreign_currency_that_does_not_balance() {
		let lines = [line("USD", true, 5_000, 4_000), line("USD", false, 4_000, 3_200)];
		assert_eq!(
			validate_journal_lines(&lines, "GBP").expect_err("unbalanced"),
			"unbalancedTransactionCurrency: Lines in USD do not balance: 5000 Dr vs 4000 Cr.; \
			 unbalancedFunctional: Journal does not balance in GBP: 4000 Dr vs 3200 Cr."
		);
		let balanced = [line("USD", true, 5_000, 4_000), line("USD", false, 5_000, 4_000)];
		assert_eq!(validate_journal_lines(&balanced, "GBP"), Ok(()));
	}

	/// A rate cannot hide a native imbalance: the functional sides agree, the
	/// one foreign currency does not.
	#[test]
	fn rejects_a_single_foreign_currency_hidden_by_its_rates() {
		let lines = [line("USD", true, 10_000, 8_000), line("USD", false, 9_900, 8_000)];
		assert_eq!(
			validate_journal_lines(&lines, "GBP").expect_err("unbalanced"),
			"unbalancedTransactionCurrency: Lines in USD do not balance: 10000 Dr vs 9900 Cr."
		);
	}

	/// Earlier server: "accepts the T6.1 realised-loss journal" and "accepts
	/// the T6.4 three-line rounding split" (mixed journals owe only the
	/// functional balance where a currency sits on one side).
	#[test]
	fn accepts_mixed_currency_settlements_that_balance_in_the_functional_currency() {
		let loss = [
			line("USD", true, 100_000, 76_923),
			gbp(true, 3_077),
			line("USD", false, 100_000, 80_000),
		];
		assert_eq!(validate_journal_lines(&loss, "GBP"), Ok(()));
		let split = [
			line("USD", true, 3_333, 2_666),
			line("USD", true, 3_333, 2_666),
			line("USD", true, 3_333, 2_666),
			gbp(false, 7_998),
		];
		assert_eq!(validate_journal_lines(&split, "GBP"), Ok(()));
	}

	/// The earlier server's mixed-journal rule: a currency used on both sides
	/// must balance in that currency, even when the functional total does.
	#[test]
	fn rejects_a_currency_on_both_sides_of_a_mixed_journal_that_does_not_balance() {
		let lines = [
			line("USD", true, 10_000, 8_000),
			line("USD", false, 9_000, 7_200),
			gbp(false, 800),
		];
		assert_eq!(
			validate_journal_lines(&lines, "GBP").expect_err("unbalanced"),
			"unbalancedTransactionCurrency: Lines in USD do not balance: 10000 Dr vs 9000 Cr."
		);
	}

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
		], "GBP");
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
		], "GBP");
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
