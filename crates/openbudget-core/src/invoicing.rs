//! Exact integer-minor-unit invoice arithmetic, VAT rounding (`perLine` and
//! `perInvoice` with largest-line residue), numbering, and derived status.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;

pub const MAX_INVOICE_QUANTITY_THOUSANDTHS: i64 = 1_000_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceTaxKind {
	Standard,
	ZeroRated,
	Exempt,
	ReverseCharge,
	NoTax,
}

impl InvoiceTaxKind {
	pub fn parse(s: &str) -> Self {
		match s {
			"zeroRated" | "zero_rated" => Self::ZeroRated,
			"exempt" => Self::Exempt,
			"reverseCharge" | "reverse_charge" => Self::ReverseCharge,
			"noTax" | "no_tax" => Self::NoTax,
			_ => Self::Standard,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceTaxRounding {
	PerLine,
	PerInvoice,
}

impl InvoiceTaxRounding {
	pub fn parse(s: &str) -> Self {
		match s {
			"perInvoice" | "per_invoice" => Self::PerInvoice,
			_ => Self::PerLine,
		}
	}
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineInput {
	pub quantity_thousandths: i64,
	pub unit_price_minor: i64,
	pub discount_basis_points: i32,
	pub tax_rate_basis_points: i32,
	pub tax_kind: InvoiceTaxKind,
}

impl InvoiceLineInput {
	#[must_use]
	pub const fn effective_rate_bps(&self) -> i32 {
		match self.tax_kind {
			InvoiceTaxKind::Standard => self.tax_rate_basis_points,
			_ => 0,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineAmounts {
	pub net_minor: i64,
	pub tax_minor: i64,
	pub gross_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTaxSummaryRow {
	pub tax_kind: InvoiceTaxKind,
	pub rate_basis_points: i32,
	pub net_minor: i64,
	pub tax_minor: i64,
	pub gross_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTotals {
	pub lines: Vec<InvoiceLineAmounts>,
	pub summary: Vec<InvoiceTaxSummaryRow>,
	pub subtotal_minor: i64,
	pub tax_minor: i64,
	pub total_minor: i64,
}

fn round_half_up_signed(numerator: i128, denominator: i128) -> i64 {
	let mag = (numerator.abs() * 2 + denominator) / (denominator * 2);
	let signed = if numerator < 0 { -mag } else { mag };
	signed as i64
}

fn check_line(input: &InvoiceLineInput) -> Result<(), String> {
	if !(0..=MAX_INVOICE_QUANTITY_THOUSANDTHS).contains(&input.quantity_thousandths) {
		return Err("quantity_thousandths out of range".into());
	}
	if !(0..=10_000).contains(&input.discount_basis_points) {
		return Err("discount_basis_points must be between 0 and 10000".into());
	}
	if !(0..=10_000).contains(&input.tax_rate_basis_points) {
		return Err("tax_rate_basis_points must be between 0 and 10000".into());
	}
	Ok(())
}

pub fn line_amount_minor(input: &InvoiceLineInput) -> Result<i64, String> {
	check_line(input)?;
	let num = i128::from(input.quantity_thousandths)
		* i128::from(input.unit_price_minor)
		* i128::from(10_000 - input.discount_basis_points);
	if num.abs() >= 9_007_199_254_740_992i128 * 10_000_000 - 5_000_000 {
		return Err("Invoice amount exceeds the safe minor-unit range.".into());
	}
	Ok(round_half_up_signed(num, 1_000 * 10_000))
}

fn tax_on(amount_minor: i64, rate_bps: i32, tax_inclusive: bool) -> i64 {
	if rate_bps == 0 || amount_minor == 0 {
		return 0;
	}
	let amount = i128::from(amount_minor);
	let rate = i128::from(rate_bps);
	if tax_inclusive {
		round_half_up_signed(amount * rate, 10_000 + rate)
	} else {
		round_half_up_signed(amount * rate, 10_000)
	}
}

/// Computes exact integer-minor-unit invoice line totals and tax summary.
pub fn compute_invoice_totals(
	inputs: &[InvoiceLineInput],
	tax_inclusive: bool,
	rounding: InvoiceTaxRounding,
) -> Result<InvoiceTotals, String> {
	let mut magnitude = 0i128;
	let mut amounts = Vec::with_capacity(inputs.len());
	let mut line_tax = Vec::with_capacity(inputs.len());
	let mut groups: BTreeMap<(InvoiceTaxKind, i32), Vec<usize>> = BTreeMap::new();

	for (i, input) in inputs.iter().enumerate() {
		let amt = line_amount_minor(input)?;
		magnitude += i128::from(amt).abs();
		if magnitude > i128::from(i64::MAX) / 4 {
			return Err("Invoice total overflow.".into());
		}
		let rate = input.effective_rate_bps();
		amounts.push(amt);
		line_tax.push(tax_on(amt, rate, tax_inclusive));
		groups.entry((input.tax_kind, rate)).or_default().push(i);
	}

	if rounding == InvoiceTaxRounding::PerInvoice {
		for (&(_, rate), indexes) in &groups {
			let group_amt: i64 = indexes.iter().map(|&i| amounts[i]).sum();
			let group_tax = tax_on(group_amt, rate, tax_inclusive);
			let line_sum: i64 = indexes.iter().map(|&i| line_tax[i]).sum();
			let residue = group_tax - line_sum;
			if residue != 0 {
				let largest = *indexes
					.iter()
					.rev()
					.max_by_key(|&&i| amounts[i].abs())
					.expect("non-empty group");
				line_tax[largest] += residue;
			}
		}
	}

	let lines: Vec<InvoiceLineAmounts> = (0..inputs.len())
		.map(|i| {
			let net = if tax_inclusive {
				amounts[i] - line_tax[i]
			} else {
				amounts[i]
			};
			let tax = line_tax[i];
			InvoiceLineAmounts {
				net_minor: net,
				tax_minor: tax,
				gross_minor: net + tax,
			}
		})
		.collect();

	let summary: Vec<InvoiceTaxSummaryRow> = groups
		.into_iter()
		.map(|((tax_kind, rate_basis_points), indexes)| {
			let net: i64 = indexes.iter().map(|&i| lines[i].net_minor).sum();
			let tax: i64 = indexes.iter().map(|&i| lines[i].tax_minor).sum();
			InvoiceTaxSummaryRow {
				tax_kind,
				rate_basis_points,
				net_minor: net,
				tax_minor: tax,
				gross_minor: net + tax,
			}
		})
		.collect();

	let subtotal_minor: i64 = lines.iter().map(|l| l.net_minor).sum();
	let tax_minor: i64 = lines.iter().map(|l| l.tax_minor).sum();

	Ok(InvoiceTotals {
		lines,
		summary,
		subtotal_minor,
		tax_minor,
		total_minor: subtotal_minor + tax_minor,
	})
}

/// Formats sequential invoice number (e.g. `INV-0001`).
#[must_use]
pub fn format_invoice_number(prefix: &str, width: i32, sequence: i64) -> String {
	let w = width.clamp(1, 12) as usize;
	format!("{prefix}{sequence:0>w$}")
}

/// Derives invoice display status from stored status, totals, paid amount, and due date.
#[must_use]
pub fn derive_invoice_status(
	stored_status: &str,
	total_minor: i64,
	paid_minor: i64,
	due_date: NaiveDate,
	today: NaiveDate,
) -> &'static str {
	match stored_status {
		"draft" => "draft",
		"voided" => "voided",
		_ => {
			if total_minor > 0 && paid_minor >= total_minor {
				"paid"
			} else if paid_minor > 0 {
				if due_date < today {
					"overdue"
				} else {
					"partiallyPaid"
				}
			} else if due_date < today {
				"overdue"
			} else if stored_status == "sent" {
				"sent"
			} else {
				"issued"
			}
		}
	}
}

/// A scheduler advances past missed steps together, without sending a backlog.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ReminderStep {
	pub offset_days: i64,
	pub sent_count_after: usize,
	pub send: bool,
}
pub fn due_invoice_reminder(
	issue: NaiveDate,
	due: NaiveDate,
	today: NaiveDate,
	sent: usize,
) -> Option<ReminderStep> {
	let offsets = [-3, 0, 7, 14, 28];
	let reached = offsets.partition_point(|&d| d <= (today - due).num_days());
	if reached <= sent {
		return None;
	}
	let offset_days = offsets[reached - 1];
	Some(ReminderStep {
		offset_days,
		sent_count_after: reached,
		send: offset_days > (issue - due).num_days(),
	})
}

/// Match a prefix independently of the series' current padding width.
pub fn number_floor<'a>(prefix: &str, numbers: impl Iterator<Item = &'a str>) -> i64 {
	numbers
		.filter_map(|n| n.trim().strip_prefix(prefix))
		.filter(|s| s.len() <= 15 && s.bytes().all(|b| b.is_ascii_digit()))
		.filter_map(|s| s.parse::<i64>().ok())
		.max()
		.unwrap_or(0)
		+ 1
}

/// Version of the invoice rules carried forward from the December 2026 profile.
/// The date identifies the rules snapshot, not the date of a legislative change.
pub struct VatInvoiceRules {
	pub country: &'static str,
	pub tax_currency: &'static str,
	pub effective_on: &'static str,
	pub simplified_limit_minor: i64,
	pub issue_within_days: i64,
	pub reverse_charge_note: &'static str,
	pub sources: &'static [(&'static str, &'static str)],
}
pub const UK_VAT: VatInvoiceRules = VatInvoiceRules {
	country: "GB",
	tax_currency: "GBP",
	effective_on: "2026-12-06",
	simplified_limit_minor: 25_000,
	issue_within_days: 30,
	reverse_charge_note: "Reverse charge: customer to pay the VAT to HMRC",
	sources: &[
		(
			"primary",
			"https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec5010",
		),
		(
			"primary",
			"https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec16042",
		),
		(
			"primary",
			"https://www.gov.uk/guidance/record-keeping-for-vat-notice-70021",
		),
		(
			"primary",
			"https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec6010",
		),
	],
};
pub struct InvoiceFacts<'a> {
	pub country_code: &'a str,
	pub currency_code: &'a str,
	pub supplier_name: Option<&'a str>,
	pub customer_name: Option<&'a str>,
	pub supplier_address: Option<&'a str>,
	pub customer_address: Option<&'a str>,
	pub supplier_tax_number: Option<&'a str>,
	pub tax_registered: bool,
	pub issue_date: NaiveDate,
	pub supply_date: Option<NaiveDate>,
	pub total_minor: i64,
	pub tax_minor: i64,
	pub tax_currency_known: bool,
	pub total_in_tax_currency_minor: Option<i64>,
}
pub struct InvoiceLineFacts<'a> {
	pub description: &'a str,
	pub tax_kind: &'a str,
	pub tax_rate_basis_points: i32,
}
#[derive(Debug, Serialize)]
pub struct InvoiceCheck {
	pub form: &'static str,
	pub missing: Vec<&'static str>,
	pub warnings: Vec<&'static str>,
	pub notes: Vec<&'static str>,
}
pub fn check_invoice(i: &InvoiceFacts<'_>, rows: &[InvoiceLineFacts<'_>]) -> InvoiceCheck {
	let mut missing = vec![];
	let mut warnings = vec![];
	let mut notes = vec![];
	let blank = |s: Option<&str>| s.is_none_or(|s| s.trim().is_empty());
	if blank(i.supplier_name) {
		missing.push("supplierName")
	}
	if blank(i.customer_name) {
		missing.push("customerName")
	}
	if rows.is_empty() {
		missing.push("lines")
	}
	if rows.iter().any(|l| l.description.trim().is_empty()) {
		missing.push("lineDescription")
	}
	if i.total_minor <= 0 {
		missing.push("positiveTotal")
	}
	let mut form = "plain";
	if !i.tax_registered
		&& rows
			.iter()
			.any(|l| l.tax_kind == "standard" && l.tax_rate_basis_points > 0)
	{
		warnings.push("taxWithoutRegistration")
	}
	if i.tax_registered && i.country_code.eq_ignore_ascii_case(UK_VAT.country) {
		if blank(i.supplier_address) {
			missing.push("supplierAddress")
		}
		if blank(i.supplier_tax_number) {
			missing.push("supplierTaxNumber")
		}
		if i.currency_code != UK_VAT.tax_currency && i.tax_minor != 0 && !i.tax_currency_known {
			missing.push("sterlingTax")
		}
		let value = if i.currency_code == UK_VAT.tax_currency {
			Some(i.total_minor)
		} else {
			i.total_in_tax_currency_minor
		};
		if value.is_some_and(|n| n <= UK_VAT.simplified_limit_minor)
			&& blank(i.customer_address)
			&& !rows.iter().any(|l| l.tax_kind == "exempt")
		{
			form = "simplifiedVat"
		} else {
			form = "fullVat";
			if blank(i.customer_address) {
				missing.push("customerAddress")
			}
		}
		if i.supply_date
			.is_some_and(|d| i.issue_date - d > chrono::Duration::days(UK_VAT.issue_within_days))
		{
			warnings.push("issuedLate")
		}
		if rows.iter().any(|l| l.tax_kind == "reverseCharge") {
			notes.push(UK_VAT.reverse_charge_note)
		}
	}
	InvoiceCheck {
		form,
		missing,
		warnings,
		notes,
	}
}
#[cfg(test)]
mod tests {
	#[test]
	fn sterling_threshold_exemptions_and_late_tax_points() {
		let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
		let mut facts = InvoiceFacts {
			country_code: "GB",
			currency_code: "GBP",
			issue_date: day,
			supply_date: Some(day - chrono::Duration::days(31)),
			supplier_name: Some("Test"),
			supplier_address: Some("Test"),
			supplier_tax_number: Some("Test"),
			customer_name: Some("Company"),
			customer_address: None,
			tax_registered: true,
			total_minor: 25_000,
			tax_minor: 4_167,
			tax_currency_known: false,
			total_in_tax_currency_minor: None,
		};
		let mut lines = [InvoiceLineFacts {
			description: "Work",
			tax_kind: "standard",
			tax_rate_basis_points: 2000,
		}];
		let a = check_invoice(&facts, &lines);
		assert_eq!(a.form, "simplifiedVat");
		assert_eq!(a.warnings, ["issuedLate"]);
		assert!(a.missing.is_empty());
		facts.total_minor += 1;
		assert_eq!(check_invoice(&facts, &lines).missing, ["customerAddress"]);
		facts.currency_code = "EUR";
		assert_eq!(
			check_invoice(&facts, &lines).missing,
			["sterlingTax", "customerAddress"]
		);
		facts.tax_currency_known = true;
		facts.total_in_tax_currency_minor = Some(24_999);
		assert_eq!(check_invoice(&facts, &lines).form, "simplifiedVat");
		lines[0].tax_kind = "exempt";
		assert_eq!(check_invoice(&facts, &lines).form, "fullVat");
	}
	#[test]
	fn missed_reminders_advance_without_backlog_and_skip_issue_day() {
		let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
		assert!(!due_invoice_reminder(day, day, day, 0).unwrap().send);
		assert_eq!(
			due_invoice_reminder(day, day, day + chrono::Duration::days(28), 2),
			Some(ReminderStep {
				offset_days: 28,
				sent_count_after: 5,
				send: true
			})
		);
		assert!(due_invoice_reminder(day, day, day + chrono::Duration::days(29), 5).is_none());
	}

	use super::*;

	#[test]
	fn per_invoice_rounding_places_residue_on_largest_line() {
		let lines = vec![
			InvoiceLineInput {
				quantity_thousandths: 1000,
				unit_price_minor: 333,
				discount_basis_points: 0,
				tax_rate_basis_points: 2000,
				tax_kind: InvoiceTaxKind::Standard,
			},
			InvoiceLineInput {
				quantity_thousandths: 1000,
				unit_price_minor: 333,
				discount_basis_points: 0,
				tax_rate_basis_points: 2000,
				tax_kind: InvoiceTaxKind::Standard,
			},
			InvoiceLineInput {
				quantity_thousandths: 1000,
				unit_price_minor: 334,
				discount_basis_points: 0,
				tax_rate_basis_points: 2000,
				tax_kind: InvoiceTaxKind::Standard,
			},
		];
		let per_inv =
			compute_invoice_totals(&lines, false, InvoiceTaxRounding::PerInvoice).unwrap();
		assert_eq!(per_inv.subtotal_minor, 1_000);
		assert_eq!(per_inv.tax_minor, 200);
		assert_eq!(per_inv.total_minor, 1_200);
		assert_eq!(format_invoice_number("INV-", 4, 7), "INV-0007");
	}
}
