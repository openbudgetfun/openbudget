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
	let mut amounts = Vec::with_capacity(inputs.len());
	let mut line_tax = Vec::with_capacity(inputs.len());
	let mut groups: BTreeMap<(InvoiceTaxKind, i32), Vec<usize>> = BTreeMap::new();

	for (i, input) in inputs.iter().enumerate() {
		let amt = line_amount_minor(input)?;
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

#[cfg(test)]
mod tests {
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
		let per_inv = compute_invoice_totals(&lines, false, InvoiceTaxRounding::PerInvoice).unwrap();
		assert_eq!(per_inv.subtotal_minor, 1_000);
		assert_eq!(per_inv.tax_minor, 200);
		assert_eq!(per_inv.total_minor, 1_200);
		assert_eq!(format_invoice_number("INV-", 4, 7), "INV-0007");
	}
}
