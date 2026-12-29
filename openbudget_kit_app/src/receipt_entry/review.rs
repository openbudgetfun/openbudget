use crate::components::number_field;
use crate::components::number_field::Kind;
use chrono::NaiveDate;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::Sign;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_units;
use openbudget_api::ledger::JournalLineInput;
use openbudget_api::ledger::LedgerAccount;
use openbudget_api::receipt::ReceiptReview;
use openbudget_api::receipt::ReceiptSuggestions;

#[derive(Clone)]
pub(super) struct Chart {
	pub(super) currency: String,
	pub(super) today: Option<NaiveDate>,
	pub(super) accounts: Vec<LedgerAccount>,
}

pub(super) const INVALID_AMOUNTS: &str = "Check the subtotal and tax.";
pub(super) const UNBALANCED_AMOUNTS: &str = "The subtotal and tax must add up to the total.";

#[derive(Clone, Default)]
pub(super) struct Review {
	pub(super) supplier: String,
	pub(super) date: Option<NaiveDate>,
	pub(super) currency: String,
	pub(super) net: String,
	pub(super) tax: String,
	pub(super) total: String,
	pub(super) lines: String,
	pub(super) rate: String,
	pub(super) payment: String,
	pub(super) category: String,
}

pub(super) struct DraftInput {
	pub(super) date: String,
	pub(super) details: ReceiptReview,
	pub(super) lines: [JournalLineInput; 2],
}

impl Review {
	pub(super) fn suggested(suggestions: ReceiptSuggestions) -> Self {
		let details = suggestions.details;
		let currency = details.currency_code.unwrap_or_default();
		let minor = |amount: Option<i64>| -> String {
			currency_for_code(&currency)
				.and_then(|code| amount.map(|value| format_minor_units(value, code.decimals)))
				.unwrap_or_default()
		};
		Self {
			date: suggestions
				.date
				.and_then(|date| NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok()),
			supplier: details.supplier.unwrap_or_default(),
			net: minor(details.net_minor),
			tax: minor(details.tax_minor),
			total: minor(details.total_minor),
			lines: details.lines.unwrap_or_default().join("\n"),
			currency,
			..Self::default()
		}
	}

	pub(super) fn prepare(&self, chart: &Chart) -> Result<DraftInput, &'static str> {
		let civil_date = self
			.date
			.or(chart.today)
			.ok_or("The date is unavailable. Try opening this receipt again.")?;
		let currency = currency_for_code(self.currency_code(chart))
			.ok_or("Check the receipt currency in Optional details.")?;
		let base = currency_for_code(&chart.currency)
			.ok_or("The currency for these books is unavailable.")?;
		let total = receipt_amount(&self.total, currency.decimals)
			.filter(|n| (1..=MAX_SAFE_MINOR).contains(n))
			.ok_or("Enter the total paid using the receipt currency’s decimal places.")?;
		let optional_amount = |amount: &str| -> Result<Option<i64>, &'static str> {
			if amount.trim().is_empty() {
				return Ok(None);
			}
			receipt_amount(amount, currency.decimals)
				.filter(|n| *n <= total)
				.map(Some)
				.ok_or(INVALID_AMOUNTS)
		};
		let net = optional_amount(&self.net)?;
		let tax = optional_amount(&self.tax)?;
		if let (Some(net), Some(tax)) = (net, tax)
			&& net != total - tax
		{
			return Err(UNBALANCED_AMOUNTS);
		}
		if !chart
			.accounts
			.iter()
			.any(|account| eligible(account, true) && account.id.as_deref() == Some(&self.payment))
		{
			return Err("Choose the account you paid from.");
		}
		if !chart.accounts.iter().any(|account| {
			eligible(account, false) && account.id.as_deref() == Some(&self.category)
		}) {
			return Err("Choose a spending category.");
		}
		let identity = currency == base;
		let (rate, base_total) = if identity {
			("1".to_owned(), total)
		} else {
			let rate = number_field::worked_out(&self.rate, &rate_kind());
			let value = convert_minor_units(total, &rate, currency.decimals, base.decimals)
				.filter(|n| *n > 0)
				.ok_or("Enter the exchange rate in the books’ currency.")?;
			(rate, value)
		};
		let line = |id: String, debit: bool| {
			JournalLineInput {
				ledger_account_id: id,
				description: None,
				debit_minor: if debit { total } else { 0 },
				credit_minor: if debit { 0 } else { total },
				currency_code: currency.code.into(),
				base_debit_minor: if debit { base_total } else { 0 },
				base_credit_minor: if debit { 0 } else { base_total },
				fx_rate: rate.as_str().into(),
				fx_rate_date: None,
				fx_rate_source: if identity { "identity" } else { "manual" }.into(),
				tax_code: None,
			}
		};
		let supplier = self.supplier.trim();
		let lines: Vec<_> = self
			.lines
			.lines()
			.map(str::trim)
			.filter(|line| !line.is_empty())
			.map(str::to_owned)
			.collect();
		if supplier.encode_utf16().count() > 200
			|| lines.len() > 50
			|| lines.iter().any(|line| line.encode_utf16().count() > 240)
		{
			return Err("Shorten the supplier or receipt notes before saving.");
		}
		Ok(DraftInput {
			date: format!("{civil_date}T00:00:00.000Z"),
			details: ReceiptReview {
				supplier: (!supplier.is_empty()).then(|| supplier.to_owned()),
				currency_code: Some(currency.code.into()),
				net_minor: net,
				tax_minor: tax,
				total_minor: Some(total),
				lines: (!lines.is_empty()).then_some(lines),
			},
			lines: [
				line(self.category.clone(), true),
				line(self.payment.clone(), false),
			],
		})
	}

	pub(super) fn currency_code<'a>(&'a self, chart: &'a Chart) -> &'a str {
		let currency = self.currency.trim();
		if currency.is_empty() {
			&chart.currency
		} else {
			currency
		}
	}
}

pub(super) fn eligible(account: &LedgerAccount, payment: bool) -> bool {
	if account.id.is_none()
		|| account.archived_at.is_some()
		|| matches!(
			account.system_role.as_deref(),
			Some("accountsReceivable" | "accountsPayable" | "vatControl" | "payrollLiabilities")
		) {
		return false;
	}
	if payment {
		matches!(account.account_type.as_str(), "asset" | "liability")
	} else {
		account.account_type == "expense"
	}
}

/// An exchange rate, to more places than any provider quotes.
pub(super) fn rate_kind() -> Kind {
	Kind::number(10, Sign::Unsigned, "")
}

/// Decimal-keyboard separators may be periods or commas. Do not reinterpret
/// a misplaced separator as thousands grouping and record a different total.
fn receipt_amount(text: &str, decimals: u8) -> Option<i64> {
	let text = text.trim();
	if text.contains(' ') && !openbudget_money::is_calculation(text, Sign::Unsigned)
		|| text.contains('.') && text.contains(',') {
		return None;
	}
	number_field::amount(&text.replace(',', "."), decimals, false)
}

#[cfg(test)]
mod tests {
	use super::receipt_amount;

	#[test]
	fn preserves_decimal_keyboard_input_and_currency_precision() {
		assert_eq!(receipt_amount("12,34", 2), Some(1234));
		assert_eq!(receipt_amount("1,234", 3), Some(1234));
		assert_eq!(receipt_amount("125", 0), Some(125));
		assert_eq!(receipt_amount("1,234", 2), None);
		assert_eq!(receipt_amount("1,234.56", 2), None);
		assert_eq!(receipt_amount("1 234,56", 2), None);
	}
}
